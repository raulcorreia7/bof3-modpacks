//! Resolve only the active scene's media. Decoded images are reused while scrubbing.
use super::{
    catalog::{Asset, Catalog, Library, Source},
    model::{Layer, Scene, Sequence},
    render::{self, Layout, Surface},
    sound,
};
use crate::{media::Player, sprites::data};
use rune::Pixels;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
};
use web_time::Instant;

#[derive(Default)]
pub(super) struct Runtime {
    pub sheets: HashMap<String, data::Sheet>,
    images: VecDeque<(PathBuf, Pixels)>,
    movies: HashMap<(usize, bool), Movie>,
    pub sounds: sound::Clips,
    decoding: HashMap<PathBuf, sound::Load>,
    pub output: Option<Pixels>,
    pub loading: bool,
    pub warning: Option<String>,
    #[cfg(target_arch = "wasm32")]
    pending: HashMap<PathBuf, crate::web::Job<Vec<u8>>>,
    stamp: Vec<Stamp>,
    base: Option<image::RgbaImage>,
}
#[derive(PartialEq, Eq)]
struct Stamp {
    index: usize,
    left: bool,
    pixels: (u64, u64),
    layout: Layout,
    alpha: u8,
}

struct Movie {
    file: PathBuf,
    player: Player,
    playing: bool,
    attempt: Option<(u64, u64)>,
    previous: f64,
    requested: Instant,
}

struct LayerImage {
    index: usize,
    left: bool,
    pixels: Pixels,
    layout: Layout,
}
impl LayerImage {
    fn paint(&self, target: &mut image::RgbaImage, scene: &Scene) {
        self.pixels.with_rgba(|width, height, data| {
            render::draw(
                target,
                scene,
                &scene.layers[self.index],
                Surface {
                    width,
                    height,
                    data,
                    layout: self.layout,
                },
                self.left,
            )
        });
    }
}

impl Runtime {
    pub fn invalidate(&mut self) {
        self.base = None;
        self.stamp.clear();
    }
    pub fn hide(&mut self) {
        for movie in self.movies.values_mut() {
            movie.player.hide();
            movie.playing = false;
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn ready(&mut self, path: &Path) -> Result<bool, String> {
        if let Some(job) = self.pending.get_mut(path) {
            let Some(result) = job.take() else {
                return Ok(false);
            };
            self.pending.remove(path);
            result?;
        }
        if crate::storage::cached(path) {
            return Ok(true);
        }
        if self.pending.len() >= 8 {
            self.pending.retain(|_, job| job.take().is_none());
        }
        if self.pending.len() < 8 {
            self.pending.insert(path.into(), crate::web::fetch(path));
        }
        Ok(false)
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn ready(&mut self, _: &Path) -> Result<bool, String> {
        Ok(true)
    }

    pub fn sheet(&mut self, root: &Path, key: &str, asset: &Asset) -> Result<bool, String> {
        if let Source::Sprite(bank) = &asset.source
            && !self.sheets.contains_key(key)
        {
            let path = root.join("frames").join(&bank.folder).join("frames.json");
            if !self.ready(&path)? {
                return Ok(false);
            }
            self.sheets.insert(key.to_owned(), bank.load(root)?);
        }
        Ok(true)
    }
    pub fn duration(&self, root: &Path, library: &Catalog, scene: &Scene) -> Option<f64> {
        let layer = scene.current()?;
        if let Some(sheet) = self.sheets.get(&layer.asset) {
            return Some(Sequence::new(sheet, layer.clip).duration);
        }
        let asset = library.get(&layer.asset)?;
        let key = (scene.selected as usize, scene.view == "A");
        if let Some(movie) = self.movies.get(&key)
            && asset.video()
            && movie.player.duration() > 0.
        {
            return Some(movie.player.duration());
        }
        let path = asset.path(
            root,
            if scene.view == "A" {
                &layer.left
            } else {
                &layer.right
            },
        )?;
        let seconds = self
            .sounds
            .get(&path)
            .map_or(asset.seconds, sound::Clip::duration);
        (seconds > 0.).then_some(seconds)
    }

    fn prepare(&mut self, root: &Path, library: &Catalog, scene: &Scene) -> Result<bool, String> {
        let mut complete = true;
        let mut active = HashSet::new();
        for l in &scene.layers {
            let Some(a) = library.get(&l.asset) else {
                return Err(format!("Missing asset {}", l.asset));
            };
            if l.hidden {
                continue;
            }
            if !self.sheet(root, &l.asset, a)? {
                complete = false;
                continue;
            }
            let Some(path) = sound::path(root, library, scene, l) else {
                continue;
            };
            active.insert(path.clone());
            if self.sounds.contains_key(&path) {
                continue;
            }
            if self.decoding.len() >= 4 && !self.decoding.contains_key(&path) {
                complete = false;
                continue;
            }
            let task = self
                .decoding
                .entry(path.clone())
                .or_insert_with(|| sound::Load::start(path.clone(), a.video()));
            let Some(result) = task.take() else {
                complete = false;
                continue;
            };
            self.decoding.remove(&path);
            self.sounds.insert(path, result?);
        }
        self.decoding.retain(|p, _| active.contains(p));
        self.sounds.retain(|p, _| active.contains(p));
        Ok(complete)
    }

    fn image(&mut self, file: &Path) -> Result<Option<Pixels>, String> {
        if let Some(i) = self.images.iter().position(|(p, _)| p == file) {
            let (_, image) = self.images.remove(i).unwrap();
            self.images.push_front((file.into(), image.clone()));
            return Ok(Some(image));
        }
        if !self.ready(file)? {
            self.loading = true;
            return Ok(None);
        }
        let image = crate::ui::load(file)?;
        self.images.push_front((file.into(), image.clone()));
        let mut bytes = 0;
        let keep = self
            .images
            .iter()
            .take_while(|(_, p)| {
                let (w, h) = p.size();
                bytes += u64::from(w) * u64::from(h) * 4;
                bytes <= 96 * 1024 * 1024
            })
            .count()
            .max(1);
        self.images.truncate(keep);
        Ok(Some(image))
    }

    fn picture(
        &mut self,
        root: &Path,
        a: &Asset,
        layer: &Layer,
        id: &str,
        time: f64,
    ) -> Result<Option<(Pixels, Layout)>, String> {
        if let Source::Sprite(bank) = &a.source {
            let Some(sheet) = self.sheets.get(&layer.asset) else {
                return Ok(None);
            };
            let seq = Sequence::new(sheet, layer.clip);
            let Some(i) = seq.pose(layer, time) else {
                return Ok(None);
            };
            let edition = data::editions()
                .find(|&v| v == id)
                .ok_or("Unknown sprite edition")?;
            let src = data::Source::new(root, &bank.folder, edition)?;
            let frame = &sheet.frames[i];
            let layout = Layout::Sprite {
                size: frame.size,
                offset: frame.offset,
                original: edition == data::ORIGINAL,
            };
            let path = src.path(frame, i);
            #[cfg(target_arch = "wasm32")]
            {
                let next = seq.pose(layer, time + f64::from(frame.duration) / 1000. / layer.rate);
                if let Some(next) = next {
                    let prefetch = src.path(&sheet.frames[next], next);
                    if !self.images.iter().any(|(p, _)| *p == prefetch) {
                        let _ = self.ready(&prefetch);
                    }
                }
            }
            return Ok(self.image(&path)?.map(|p| (p, layout)));
        }
        let path = a.path(root, id).ok_or("Missing variant")?;
        let layout = if matches!(a.source, Source::Texture) {
            Layout::Texture(id == "original")
        } else {
            Layout::Fit
        };
        Ok(self.image(&path)?.map(|p| (p, layout)))
    }

    fn movie(
        &mut self,
        key: (usize, bool),
        file: PathBuf,
        timing: Option<(f64, u32)>,
        scene: &Scene,
        playing: bool,
    ) -> Result<Option<(Pixels, Layout)>, String> {
        let layer = &scene.layers[key.0];
        let movie = self.movies.entry(key).or_insert_with(|| Movie {
            file: PathBuf::new(),
            player: Player::default(),
            playing: false,
            attempt: None,
            previous: 0.,
            requested: Instant::now(),
        });
        if movie.file != file {
            movie.player.cast(file.clone(), None, timing, None);
            // The scene mixer owns timing, fades and volume for all audio streams.
            movie.player.set_volume(0);
            movie.file = file;
            movie.requested = Instant::now();
            movie.playing = false;
            movie.attempt = None;
        }
        let p = &mut movie.player;
        p.poll();
        if let Some(error) = p.error() {
            return Err(error.into());
        }
        if (p.pixels().is_none() || movie.attempt.is_some())
            && movie.requested.elapsed().as_secs() >= 15
        {
            return Err("Timed out waiting for a video frame".into());
        }
        let Some(pixels) = p.pixels().cloned() else {
            self.loading = true;
            return Ok(None);
        };
        let duration = p.duration();
        let Some(t) = layer.source_time(scene.time, duration, 0.) else {
            p.hide();
            movie.playing = false;
            movie.attempt = None;
            return Ok(None);
        };
        let should_play = playing && !(layer.end == "hold" && t >= duration - 0.001);
        let frame = (t * p.fps()).floor() as u32;
        let drift = frame.abs_diff(p.frame_index());
        p.set_speed(layer.rate as f32);
        if movie.attempt.is_some_and(|s| s != pixels.signature()) {
            movie.attempt = None;
        }
        // seek() moves the target immediately, while the actual frame arrives later.
        let wrapped = should_play && t < movie.previous;
        movie.previous = t;
        if should_play != movie.playing
            || wrapped
            || (!should_play && drift > 0)
            || (should_play && f64::from(drift) > p.fps() * 0.22 && movie.attempt.is_none())
        {
            p.seek(frame, should_play);
            movie.playing = should_play;
            movie.attempt = Some(pixels.signature());
            movie.requested = Instant::now();
        }
        if !should_play && movie.attempt.is_some() {
            self.loading = true;
        }
        Ok(Some((pixels, Layout::Fit)))
    }

    pub fn render(
        &mut self,
        root: &Path,
        assets: &Library,
        scene: &Scene,
        playing: bool,
    ) -> Result<bool, String> {
        let library = &assets.assets;
        self.warning = None;
        self.loading = !self.prepare(root, library, scene)?;
        let mut layers = Vec::new();
        let mut active = HashSet::new();
        let mut stamp = Vec::new();
        for (index, l) in scene.layers.iter().enumerate() {
            let a = &library[&l.asset];
            if a.audio() || l.hidden || scene.time < l.start || scene.time > l.until(scene.duration)
            {
                continue;
            }
            for left in [false, true] {
                if scene.view != "split" && (scene.view == "A") != left {
                    continue;
                }
                let id = if left { &l.left } else { &l.right };
                let item = if let Source::Video(_, timing) = &a.source {
                    let file = a.path(root, id).ok_or("Missing video variant")?;
                    active.insert((index, left));
                    match self.movie((index, left), file, *timing, scene, playing) {
                        Ok(item) => item,
                        Err(e) => {
                            let Some(still) = assets.stills.get(&l.asset) else {
                                return Err(e);
                            };
                            self.warning = Some(format!("Showing the {} still · {e}", a.title));
                            self.image(&root.join(still))?.map(|p| (p, Layout::Fit))
                        }
                    }
                } else {
                    self.picture(root, a, l, id, scene.time)?
                };
                if let Some((pixels, layout)) = item {
                    stamp.push(Stamp {
                        index,
                        left,
                        pixels: pixels.signature(),
                        layout,
                        alpha: l.alpha(scene.time, scene.duration),
                    });
                    layers.push(LayerImage {
                        index,
                        left,
                        pixels,
                        layout,
                    });
                }
            }
        }
        self.movies.retain(|key, _| active.contains(key));
        if self.loading {
            return Ok(false);
        }
        if self.output.is_some() && self.base.is_some() && self.stamp == stamp {
            return Ok(false);
        }
        let background = layers.first().is_some_and(|entry| {
            let l = &scene.layers[entry.index];
            let a = &library[&l.asset];
            entry.index == 0
                && matches!(a.source, Source::Images(_) | Source::Texture)
                && l.start == 0.
                && l.length == 0.
                && l.fade_in == 0.
                && l.fade_out == 0.
        });
        let skip = if background {
            if scene.view == "split" { 2 } else { 1 }
        } else {
            0
        };
        if self.base.is_none() {
            let mut canvas = render::background(scene);
            for item in layers.iter().take(skip) {
                item.paint(&mut canvas, scene);
            }
            self.base = Some(canvas);
        }
        let mut canvas = self.base.as_ref().unwrap().clone();
        for item in layers.iter().skip(skip) {
            item.paint(&mut canvas, scene);
        }
        self.output = Some(Pixels::from_rgba(
            canvas.width(),
            canvas.height(),
            canvas.into_raw(),
        ));
        self.stamp = stamp;
        Ok(true)
    }
}
