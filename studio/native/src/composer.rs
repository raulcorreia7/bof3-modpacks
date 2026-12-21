//! A shared scene editor. Both hosts use the same timeline, compositor and mix.
mod browser;
mod catalog;
mod edit;
mod files;
mod model;
#[cfg_attr(target_arch = "wasm32", path = "composer/record_web.rs")]
#[cfg_attr(not(target_arch = "wasm32"), path = "composer/record_desktop.rs")]
mod record;
mod render;
mod runtime;
mod sound;
mod view;

use self::{
    catalog::{Group, Library, Loader},
    files::{Imports, Pick, Picker},
    model::{Layer, Scene, Sequence},
    runtime::Runtime,
};
use crate::{Project, audio, storage};
use rune::{Key, KeyEvent, Tx};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    time::Duration,
};
use web_time::Instant;

fn count_label(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

struct Selection {
    key: String,
    clip: Option<i32>,
    frame: Option<usize>,
}

enum Export {
    Png,
    Prepare,
    Recording(record::Recorder),
    Finishing(record::Finish),
}

#[derive(Default)]
pub struct Composer {
    library: Library,
    loader: Option<Loader>,
    started: bool,
    browser: browser::Browser,
    scene: Scene,
    clean: Scene,
    undo: VecDeque<Scene>,
    redo: Vec<Scene>,
    draft: Option<(edit::Field, String)>,
    gesture: Option<Scene>,
    runtime: Runtime,
    refresh: bool,
    playing: bool,
    clock: Option<Instant>,
    player: audio::Player,
    audio_end: f64,
    imports: Imports,
    picker: Option<Picker>,
    add: Option<String>,
    selection: Option<Selection>,
    export: Option<Export>,
    message: String,
    error: bool,
    compact: bool,
    inspector: bool,
    help: bool,
}

impl Composer {
    pub fn new(_: &Project) -> Self {
        Self::default()
    }
    pub(crate) fn pin(&self, _: &Project) -> Result<crate::compare::Pin, String> {
        use crate::compare::{Origin, Pin, Source};
        if self.busy() || self.refresh || self.runtime.loading {
            return Err("Wait for the scene to render.".into());
        }
        let image = self
            .runtime
            .output
            .as_ref()
            .ok_or("Open a scene to compare.")?;
        let (id, version) = image.signature();
        let time = (self.scene.time * 1000.).round() as u32;
        let png = files::png(image)?;
        let view = match self.scene.view.as_str() {
            "split" => "Wipe",
            view => view,
        };
        Ok(Pin::new(
            format!("composer:{id}:{version}:{time}"),
            format!("Scene {view} · {:.3} s", self.scene.time),
            Origin::Scene,
            Source::Pixels(image.clone()),
        )
        .modern(Source::Bytes(format!("scene-{time}.png"), png.into()))
        .detail(format!(
            "{} · {}",
            self.scene.resolution,
            count_label(self.scene.layers.len(), "layer")
        )))
    }

    pub fn dirty(&self) -> bool {
        self.scene.changed(&self.clean)
    }
    pub fn hide(&mut self) {
        self.pause();
        if self.export.is_some() {
            self.stop_export();
        }
    }

    pub fn key(&mut self, event: &KeyEvent) -> bool {
        if self.help && event.key == Key::Escape {
            self.help = false;
            return true;
        }
        if self.help || !self.started || self.busy() {
            return false;
        }
        match &event.key {
            Key::Command('z') => self.history(event.mods.shift),
            Key::Text(s) if s == " " && !event.mods.cmd => self.toggle(),
            _ => return false,
        }
        true
    }

    fn busy(&self) -> bool {
        self.export.is_some()
            || self.picker.is_some()
            || self.add.is_some()
            || self.selection.is_some()
    }
    fn notice(&mut self, message: impl Into<String>) {
        self.message = message.into();
        self.error = false;
    }

    fn failure(&mut self, message: String) {
        self.pause();
        self.export = None;
        self.add = None;
        self.selection = None;
        self.refresh = false;
        self.runtime.loading = false;
        self.error = !message.ends_with("canceled");
        self.message = message;
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn add_field_capture(&mut self, row: &[u8]) {
        if self.started {
            let scenes = [b"[", row, b"]"].concat();
            self.library.insert("scenes/index.json", Ok(scenes));
            self.browser.filter(&self.library);
        }
    }

    fn startup(&mut self, root: &Path) -> bool {
        let loader = self.loader.get_or_insert_with(|| Loader::start(root));
        let Some(result) = loader.take() else {
            return false;
        };
        self.loader = None;
        self.started = true;
        match result {
            Err(e) => self.failure(e),
            Ok(library) => {
                self.library = library;
                self.starter();
                self.browser.filter(&self.library);
                self.clean = self.scene.clone();
                self.refresh = true;
                if let Some(error) = self.library.errors.first() {
                    self.message = format!(
                        "{} · {error}",
                        count_label(self.library.errors.len(), "catalog error")
                    );
                    self.error = true;
                }
            }
        }
        true
    }

    fn starter(&mut self) {
        if self.selection.is_some() {
            return;
        }
        let assets = &self.library.assets;
        let clearing = "shot:area009:24000";
        let backdrop = assets
            .get_key_value(clearing)
            .or_else(|| assets.iter().find(|(k, _)| k.starts_with("area:area047:")));
        if let Some((key, a)) = backdrop {
            let mut l = Layer::new(key, a);
            if key == clearing {
                l.x = 210.;
                l.y = -30.;
                l.scale = 198.;
            }
            self.scene.insert(l, assets);
        }
        for (key, x, y, scale, flip) in [
            ("sheet:bplchar_bpld012-s1", 114., -68., 226., false),
            ("sheet:bplchar_bpld012-s0", -229., -49., 247., true),
        ] {
            let Some(a) = assets.get(key) else {
                continue;
            };
            let mut l = Layer::new(key, a);
            l.x = x;
            l.y = y;
            l.scale = scale;
            l.flip = flip;
            l.right = "ultrasharp".into();
            self.scene.insert(l, assets);
        }
    }

    pub(crate) fn open_selection(
        &mut self,
        sheet: Option<&str>,
        spell: Option<&str>,
        clip: Option<&str>,
        frame: Option<&str>,
    ) {
        if self.export.is_some() {
            return;
        }
        let key = if let Some(spell) = spell.and_then(|s| s.parse::<u32>().ok()) {
            format!("spell:{spell}")
        } else if let Some(sheet) = sheet {
            format!("sheet:{sheet}")
        } else {
            return;
        };
        self.pause();
        self.selection = Some(Selection {
            key,
            clip: clip.and_then(|t| t.parse().ok()),
            frame: frame.and_then(|t| t.parse().ok()),
        });
    }

    fn load_picker(&mut self) -> Result<bool, String> {
        let Some(picker) = &mut self.picker else {
            return Ok(false);
        };
        let Some(result) = picker.take() else {
            return Ok(false);
        };
        let kind = picker.kind;
        self.picker = None;
        let files = result?;
        match kind {
            Pick::Scene => {
                let path = files.first().ok_or("Select a scene")?;
                let data = storage::read(path).map_err(|e| e.to_string())?;
                let scene = self.imports.open(&data, &mut self.library.assets)?;
                self.replace(scene);
                self.clean = self.scene.clone();
                self.notice(format!(
                    "Opened {} · Undo restores the previous scene",
                    count_label(self.scene.layers.len(), "layer")
                ));
            }
            Pick::Media => self.import(files)?,
        }
        self.browser.filter(&self.library);
        Ok(true)
    }

    fn import(&mut self, paths: Vec<PathBuf>) -> Result<(), String> {
        let entries = paths
            .into_iter()
            .map(|path| self.imports.file(path))
            .collect::<Result<Vec<_>, _>>()?;
        let count = entries.len();
        let mut scene = self.scene.clone();
        for (key, asset) in entries {
            let layer = Layer::new(&key, &asset);
            self.library.assets.insert(key, asset);
            scene.insert(layer, &self.library.assets);
        }
        self.replace(scene);
        self.browser.group = Group::Import;
        self.browser.query.clear();
        self.inspector = true;
        self.notice(format!("Imported {}", count_label(count, "media file")));
        Ok(())
    }

    fn add_asset(&mut self, root: &Path) -> Result<bool, String> {
        let Some(key) = self.add.as_ref() else {
            return Ok(false);
        };
        let a = self.library.assets.get(key).ok_or("Missing asset")?;
        if !self.runtime.sheet(root, key, a)? {
            return Ok(false);
        }
        let mut scene = self.scene.clone();
        let layer = self.default_layer(key);
        scene.insert(layer, &self.library.assets);
        let message = if a.group == Group::Spell && a.video() {
            "Spell footage includes the entire battle scene".into()
        } else {
            format!("Added {}", a.title)
        };
        self.add = None;
        self.replace(scene);
        self.inspector = true;
        self.notice(message);
        Ok(true)
    }

    fn default_layer(&self, key: &str) -> Layer {
        let mut layer = Layer::new(key, &self.library.assets[key]);
        if let Some(sheet) = self.runtime.sheets.get(key) {
            layer.scale = (60000. / f64::from(sheet.frames[0].size[1]))
                .round()
                .clamp(40., 380.);
        }
        layer
    }

    fn start_frame(&mut self, root: &Path) -> Result<bool, String> {
        let Some(selection) = &self.selection else {
            return Ok(true);
        };
        let assets = &self.library.assets;
        let mut key = selection.key.clone();
        if !assets.contains_key(&key)
            && let Some(spell) = key.strip_prefix("spell:").and_then(|v| v.parse().ok())
            && let Some(id) = self.library.aliases.get(&spell)
        {
            key = format!("spell:{id}");
        }
        let a = assets
            .get(&key)
            .ok_or_else(|| format!("Unavailable asset {key}"))?;
        if !self.runtime.sheet(root, &key, a)? {
            return Ok(false);
        }
        let mut layer = self.default_layer(&key);
        let mut scene = Scene::default();
        if let Some(clip) = selection
            .clip
            .filter(|&v| v >= -1 && v < a.motions().len() as i32)
        {
            layer.clip = clip;
        }
        if let Some(sheet) = self.runtime.sheets.get(&key) {
            let seq = Sequence::new(sheet, layer.clip);
            scene.resize(seq.duration);
            scene.time = selection
                .frame
                .and_then(|index| seq.times.get(index.wrapping_sub(seq.from)).copied())
                .unwrap_or_default();
        }
        scene.insert(layer, assets);
        self.browser.group = a.group;
        self.browser.query.clear();
        self.browser.filter(&self.library);
        let fresh = self.scene.layers.is_empty() && self.undo.is_empty();
        self.selection = None;
        self.replace(scene);
        if fresh {
            self.undo.clear();
            self.clean = self.scene.clone();
        }
        Ok(true)
    }

    fn save(&mut self) {
        let result = files::save_scene(&self.scene, &self.library.assets)
            .and_then(|data| files::save("scene.json", &data));
        match result {
            Ok(()) => {
                self.clean = self.scene.clone();
                self.notice("Saved the editable scene and its imported media");
            }
            Err(e) => {
                self.message = e;
                self.error = !self.message.ends_with("canceled");
            }
        }
    }

    fn pause(&mut self) {
        self.playing = false;
        self.clock = None;
        self.player.stop();
        self.audio_end = 0.;
        self.runtime.hide();
    }
    fn toggle(&mut self) {
        if self.playing {
            self.pause();
            return;
        }
        if self.scene.time >= self.scene.duration {
            self.scene.time = 0.;
        }
        self.playing = true;
        self.refresh = true;
        self.notice("");
    }
    fn seek(&mut self, time: f64) {
        self.pause();
        self.scene.time = time.clamp(0., self.scene.duration);
        self.refresh = true;
    }

    fn advance(&mut self) {
        if !self.playing {
            return;
        }
        let now = Instant::now();
        let Some(last) = self.clock.replace(now) else {
            return;
        };
        self.scene.time += now.duration_since(last).as_secs_f64();
        if self.scene.time < self.scene.duration {
            return;
        }
        if self.scene.repeat && self.export.is_none() {
            self.scene.time %= self.scene.duration;
            self.audio_end = 0.;
            self.player.stop();
        } else {
            self.scene.time = self.scene.duration;
            self.pause();
        }
    }

    fn audition(&mut self, root: &Path) -> Result<(), String> {
        if self.scene.time < self.audio_end {
            return Ok(());
        }
        let start = self.scene.time;
        let length = (self.scene.duration - start).min(12.);
        let pcm = sound::mix(
            root,
            &self.library.assets,
            &self.scene,
            &self.runtime.sounds,
            start,
            length,
        )?;
        if !pcm.is_empty() {
            self.player.start(&pcm, sound::RATE, 2, 100)?;
        }
        self.audio_end = start + length;
        Ok(())
    }

    fn request_export(&mut self, export: Export) {
        self.pause();
        if matches!(export, Export::Prepare) {
            self.scene.time = 0.;
        }
        self.export = Some(export);
        self.refresh = true;
        self.notice("Preparing media…");
    }

    fn stop_export(&mut self) {
        self.pause();
        match self.export.take() {
            Some(Export::Recording(recorder)) => match recorder.finish() {
                Ok(job) => {
                    self.export = Some(Export::Finishing(job));
                    self.notice("Finishing WebM…");
                }
                Err(e) => self.failure(e),
            },
            Some(Export::Finishing(job)) => self.export = Some(Export::Finishing(job)),
            _ => self.notice("Export canceled"),
        }
    }

    fn export_frame(&mut self, root: &Path) -> Result<(), String> {
        let pixels = self.runtime.output.as_ref().ok_or("Missing frame")?;
        let mix = sound::Mix {
            root,
            library: &self.library.assets,
            clips: &self.runtime.sounds,
            scene: &self.scene,
        };
        match self.export.as_mut() {
            Some(Export::Png) => {
                files::save(
                    &format!("scene-{:.0}.png", self.scene.time * 1000.),
                    &files::png(pixels)?,
                )?;
                self.export = None;
                self.notice("Saved a PNG of the current view");
            }
            Some(Export::Prepare) => {
                let mut recorder = record::Recorder::new(mix)?;
                recorder.frame(pixels, mix)?;
                self.export = Some(Export::Recording(recorder));
                self.playing = true;
                self.clock = Some(Instant::now());
                self.notice("Recording one pass · Keep the editor visible");
            }
            Some(Export::Recording(recorder)) => {
                recorder.frame(pixels, mix)?;
                if !self.playing {
                    self.stop_export();
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, root: &Path) -> Result<bool, String> {
        if let Some(Export::Finishing(job)) = &mut self.export {
            let Some(result) = job.take() else {
                return Ok(false);
            };
            result?;
            self.export = None;
            self.notice("Saved scene.webm");
            return Ok(true);
        }
        let mut changed = self.load_picker()?;
        changed |= self.add_asset(root)?;
        if !self.start_frame(root)? {
            return Ok(changed);
        }
        if !(self.refresh || self.runtime.loading || self.playing || self.export.is_some()) {
            return Ok(changed);
        }
        let was_loading = self.runtime.loading;
        let was_playing = self.playing;
        if self.clock.is_some() {
            self.advance();
        }
        let rendered = self
            .runtime
            .render(root, &self.library, &self.scene, self.playing)?;
        changed |= was_loading != self.runtime.loading || rendered || was_playing;
        self.refresh = false;
        if self.runtime.loading {
            return Ok(changed);
        }
        if self.export.is_some() {
            self.export_frame(root)?;
            return Ok(true);
        }
        if self.playing {
            self.audition(root)?;
            self.clock.get_or_insert_with(Instant::now);
        }
        Ok(changed)
    }

    pub fn poll(&mut self, project: &Project, tx: &mut Tx) -> bool {
        let root = &project.root;
        if !self.started {
            tx.wake_after(Duration::from_millis(32));
            return self.startup(root);
        }
        let mut changed = match self.update(root) {
            Ok(changed) => changed,
            Err(error) => {
                self.failure(error);
                true
            }
        };
        if !self.playing && !self.busy() {
            changed |= self.browser.poll(root, &self.library);
        }
        if self.playing || self.runtime.loading || self.busy() || self.browser.pending() {
            tx.wake_after(Duration::from_millis(16));
        }
        changed
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
