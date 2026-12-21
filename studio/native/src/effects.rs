//! Browse ability dispatch, recorded battle effects and illustrated inventory.
mod browser;
mod catalog;
mod details;
mod draws;
mod edits;
mod live;
mod pin;
#[cfg(test)]
mod tests;
mod view;

use crate::{Project, canvas::Canvas, media::Player, storage, ui::load};
use catalog::Card;
pub(crate) use draws::spell_keys;
use rune::{Pixels, Tx};
use std::path::Path;

const PAGE: usize = 8;
const ALL: &str = "All";
const CASTS: &str = "Captured in game";
const LIVE: &str = "Live previews";
const CLIPS: &str = "Playable casts";
const PAIRS: &str = "Legacy and Revamp";
const ART: &str = "Texture sheets";
const KEYS: &str = "Matched textures";
const MISSING: &str = "No preview";

fn sheet(path: &Path, bounds: Option<[u32; 4]>) -> Result<Pixels, String> {
    let Some([x, y, w, h]) = bounds else {
        return load(path);
    };
    let mut image = storage::image(path).map_err(|e| format!("{} · {e}", path.display()))?;
    if w == 0
        || h == 0
        || w > image.width().saturating_sub(x)
        || h > image.height().saturating_sub(y)
    {
        return Err("Recorded draw bounds exceed the sheet".into());
    }
    let crop = image.crop(x, y, w, h).into_rgba8();
    Ok(Pixels::from_rgba(w, h, crop.into_raw()))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Faithful,
    Cutout,
    Live,
    Video,
    Capture,
    Textures,
    Source,
    Edited,
}

pub struct Effects {
    #[cfg(target_arch = "wasm32")]
    pending: Option<Vec<crate::web::Job<Vec<u8>>>>,
    #[cfg(target_arch = "wasm32")]
    images: Option<crate::web::Job<()>>,
    #[cfg(target_arch = "wasm32")]
    download: Option<crate::web::Job<()>>,

    #[cfg(target_arch = "wasm32")]
    thumbs: Vec<Option<crate::web::Job<Pixels>>>,
    spells: Result<Vec<Card>, String>,
    items: Result<Vec<Card>, String>,
    inventory: bool,
    group: String,
    query: String,
    filtered: Vec<usize>,
    thumbnails: Vec<Option<Pixels>>,
    cursor: usize,
    mode: Mode,
    variant: usize,
    size: u32,
    player: Player,
    live: live::Live,
    canvas: Canvas,
    preview: Option<Result<Pixels, String>>,
    reference: Option<Result<Pixels, String>>,
    compare: bool,
    fit_draw: bool,
    draws: draws::Review,
    #[cfg(target_arch = "wasm32")]
    importing: Option<(crate::web::Job<std::path::PathBuf>, catalog::Artwork, bool)>,
    #[cfg(target_arch = "wasm32")]
    edit_note: String,
}

impl Effects {
    pub fn new(project: &Project) -> Self {
        let mut this = Self {
            #[cfg(target_arch = "wasm32")]
            pending: Some(vec![]),
            #[cfg(target_arch = "wasm32")]
            images: None,
            #[cfg(target_arch = "wasm32")]
            download: None,
            #[cfg(target_arch = "wasm32")]
            thumbs: vec![],
            spells: Ok(vec![]),
            items: Ok(vec![]),
            inventory: false,
            group: ALL.into(),
            query: String::new(),
            filtered: vec![],
            thumbnails: vec![],
            cursor: 0,
            mode: Mode::Capture,
            variant: 0,
            size: 0,
            player: Player::default(),
            live: live::Live::new(&project.root),
            canvas: Canvas::default(),
            preview: None,
            reference: None,
            compare: true,
            fit_draw: false,
            draws: draws::Review::empty(),
            #[cfg(target_arch = "wasm32")]
            importing: None,
            #[cfg(target_arch = "wasm32")]
            edit_note: String::new(),
        };
        if !cfg!(target_arch = "wasm32") {
            this.load(project);
        }
        this
    }

    fn load(&mut self, project: &Project) {
        self.live.load();
        self.spells = catalog::spells(&project.root);
        self.items = catalog::items(&project.root);
        self.draws = draws::Review::new(&project.root);
        if self.query.trim().is_empty() && self.spells.is_err() && self.items.is_ok() {
            self.inventory = true;
        }
        self.filter();
    }

    pub(crate) fn open_cast(&mut self, id: usize) {
        self.inventory = false;
        self.query = format!("#{id:03}");
        self.group = ALL.into();
        self.mode = Mode::Video;
        self.filter();
    }

    pub(crate) fn open_item(&mut self, id: &str) {
        self.inventory = true;
        self.query = id.trim().to_owned();
        self.group = ALL.into();
        self.mode = Mode::Faithful;
        self.compare = true;
        self.filter();
    }

    pub(crate) fn open_items(&mut self) {
        self.inventory = true;
        self.query.clear();
        self.group = ALL.into();
        self.mode = Mode::Faithful;
        self.filter();
    }

    pub fn hide(&mut self) {
        self.player.hide();
        self.live.refresh();
    }

    pub fn poll(
        &mut self,
        _project: &Project,
        textures: &crate::textures::Textures,
        _: &mut Tx,
    ) -> bool {
        #[cfg(target_arch = "wasm32")]
        if let Some(jobs) = &mut self.pending {
            if jobs.is_empty() {
                let timeline = _project.root.join("draw-stream/index.json");
                if storage::is_file(&timeline) {
                    jobs.push(crate::web::fetch(&timeline));
                }
                for name in [
                    "spells/index.json",
                    "casts/index.json",
                    "items/index.json",
                    "spells/draws.json",
                    "palettes/spells.json",
                ] {
                    jobs.push(crate::web::fetch(&_project.root.join(name)));
                }
            }
            jobs.retain_mut(|job| match job.take() {
                None => true,
                Some(Ok(_)) => false,
                Some(Err(message)) => {
                    self.edit_note = message;
                    false
                }
            });
            if !jobs.is_empty() {
                return false;
            }
            self.pending = None;
            self.load(_project);
            return true;
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(result) = self.images.as_mut().and_then(crate::web::Job::take) {
            self.images = None;
            match result {
                Err(message) => self.preview = Some(Err(message)),
                Ok(()) if self.mode == Mode::Textures => self.open_draw(self.draws.selected),
                Ok(()) => self.show(self.mode),
            }
            return true;
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(result) = self.download.as_mut().and_then(crate::web::Job::take) {
            self.download = None;
            self.edit_note = result.err().unwrap_or_default();
            return true;
        }
        let changed = if self.mode == Mode::Live {
            let changed = self.live.poll(textures);
            if !self.live.playback.as_ref().is_some_and(|p| p.ready()) {
                self.canvas.stop_motion();
            }
            changed
        } else {
            self.player.poll_review(&mut self.canvas)
        };
        #[cfg(target_arch = "wasm32")]
        let changed = {
            let mut dirty = changed;
            for (slot, job) in self.thumbnails.iter_mut().zip(&mut self.thumbs) {
                if let Some(result) = job.as_mut().and_then(crate::web::Job::take) {
                    *slot = result.ok();
                    *job = None;
                    dirty = true;
                }
            }
            dirty
        };
        #[cfg(target_arch = "wasm32")]
        if let Some((job, art, item)) = &mut self.importing
            && let Some(file) = job.take()
        {
            let dest = art.edit.clone();
            let result = file.and_then(|path| edits::import(&path, art, *item));
            self.importing = None;
            self.edit_note = match result {
                Ok(()) => {
                    if self
                        .current()
                        .and_then(|c| c.art.get(self.variant))
                        .is_some_and(|a| a.edit == dest)
                    {
                        self.show(Mode::Edited);
                    }
                    "Imported into this session. Download the PNG to keep your edit.".into()
                }
                Err(message) => message,
            };
            return true;
        }
        changed
    }

    fn cards(&self) -> &[Card] {
        let data = if self.inventory {
            &self.items
        } else {
            &self.spells
        };
        data.as_deref().unwrap_or_default()
    }

    fn current(&self) -> Option<&Card> {
        self.cards().get(*self.filtered.get(self.cursor)?)
    }

    fn filter(&mut self) {
        let query = self.query.trim().to_lowercase();
        // A numeric search names the ability. Archive numbers can also be
        // shared by unrelated actions or appear as a randomized outcome.
        let id = query
            .strip_prefix('#')
            .unwrap_or(&query)
            .parse::<u16>()
            .ok()
            .filter(|_| !self.inventory)
            .map(|id| format!("#{id:03}"));
        let item_code = self
            .inventory
            .then(|| {
                let (table, id) = query.split_once('/')?;
                let digits =
                    |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
                (digits(table) && digits(id)).then_some(query.as_str())
            })
            .flatten();
        self.filtered = self
            .cards()
            .iter()
            .enumerate()
            .filter(|(_, card)| {
                let matches = match self.group.as_str() {
                    ALL => true,
                    LIVE => self.live.has(card),
                    CLIPS => card.clip.is_some(),
                    PAIRS => card.clip.as_ref().is_some_and(|clip| clip.revamp.is_some()),
                    CASTS => card.capture.is_some(),
                    KEYS => self.draws.cells(card).next().is_some(),
                    ART => !card.art.is_empty(),
                    MISSING => card.thumbnail().is_none(),
                    family => family == card.family,
                };
                let named = match (&id, item_code) {
                    (Some(id), _) => id == &card.code,
                    (_, Some(code)) => code == card.code.as_str(),
                    _ => card.search.contains(&query),
                };
                matches && named
            })
            .map(|(i, _)| i)
            .collect();
        self.thumbnails.clear();
        // Keep archive order while opening on the first available visual.
        let first = self
            .filtered
            .iter()
            .position(|&i| self.live.has(&self.cards()[i]))
            .or_else(|| {
                self.filtered
                    .iter()
                    .position(|&i| self.cards()[i].clip.is_some())
            })
            .or_else(|| {
                self.filtered
                    .iter()
                    .position(|&i| self.cards()[i].capture.is_some())
            })
            .or_else(|| {
                self.filtered
                    .iter()
                    .position(|&i| self.cards()[i].thumbnail().is_some())
            })
            .unwrap_or_default();
        self.choose(first);
    }

    fn choose(&mut self, index: usize) {
        if self.cursor / PAGE != index / PAGE || self.thumbnails.is_empty() {
            let paths = self
                .filtered
                .iter()
                .skip(index / PAGE * PAGE)
                .take(PAGE)
                .map(|&i| self.cards()[i].thumbnail());
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.thumbnails = paths.map(|p| p.and_then(|path| load(path).ok())).collect();
            }
            #[cfg(target_arch = "wasm32")]
            {
                self.thumbs = paths
                    .map(|p| {
                        p.map(|path| {
                            let path = path.to_owned();
                            crate::web::Job::spawn(async move {
                                if !storage::cached(&path) {
                                    crate::web::get(&path).await?;
                                }
                                load(&path)
                            })
                        })
                    })
                    .collect();
                self.thumbnails = self.thumbs.iter().map(|_| None).collect();
            }
        }
        self.cursor = index;
        self.variant = 0;
        self.fit_draw = false;
        if (self.group == KEYS || (self.mode == Mode::Textures && self.group != LIVE))
            && self
                .current()
                .is_some_and(|card| self.draws.cells(card).next().is_some())
        {
            self.open_draw(0);
            return;
        }
        self.show(if self.current().is_some_and(|c| c.faithful.is_some()) {
            Mode::Faithful
        } else if self.current().is_some_and(|c| self.live.has(c)) {
            Mode::Live
        } else if self.current().is_some_and(|c| c.clip.is_some()) {
            Mode::Video
        } else if self.current().is_some_and(|c| c.capture.is_some()) {
            Mode::Capture
        } else {
            Mode::Source
        });
    }

    fn stop_playback(&mut self) {
        if self.mode == Mode::Live
            && let Some(p) = &self.live.playback
        {
            self.player.set_preferences(p.transport.state());
        }
        self.player.clear();
        self.live.pause();
    }

    fn follow_frame(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        let frame = match self.mode {
            Mode::Live => self
                .live
                .playback
                .as_ref()
                .and_then(|p| p.transport.state().frame),
            Mode::Video => self.player.state().frame,
            _ => None,
        };
        self.show_at(mode, frame);
    }

    fn show(&mut self, mode: Mode) {
        self.show_at(mode, None);
    }

    fn show_at(&mut self, mode: Mode, frame: Option<u32>) {
        self.stop_playback();
        self.mode = mode;
        if mode == Mode::Live
            && let Some(card) = self.current()
            && let Some(id) = card.cast_id
        {
            let sheets = live::sheets(&card.art);
            let mut state = self.player.state();
            state.frame = frame;
            self.live.select(id, sheets, state);
        }
        if mode == Mode::Video
            && let Some(clip) = self.current().and_then(|c| c.clip.clone())
        {
            self.player
                .cast_at(clip.original, clip.revamp, clip.timing, clip.ticks, frame);
        }
        let pair = self.current().and_then(|c| c.art.get(self.variant)?.pair);
        let bounds = pair.filter(|_| self.fit_draw).and_then(|p| p.bounds);
        let reference = if self.inventory && mode != Mode::Capture {
            self.current()
                .and_then(|c| c.capture.as_ref().map(|(p, _)| p.clone()))
        } else if mode == Mode::Source
            && self.compare
            && let Some(p) = pair
        {
            self.variant = p.draw;
            self.current().map(|c| c.art[p.raw].source.clone())
        } else {
            None
        };
        let preview = self.current().and_then(|c| match mode {
            Mode::Live | Mode::Video | Mode::Textures => None,
            Mode::Faithful => c.faithful.clone(),
            Mode::Cutout => c.cutout.clone(),
            Mode::Capture => c.capture.as_ref().map(|(p, _)| p.clone()),
            Mode::Source => c.art.get(self.variant).map(|a| a.source.clone()),
            Mode::Edited => c.art.get(self.variant).map(|a| a.edit.clone()),
        });
        #[cfg(target_arch = "wasm32")]
        if self.fetch_images([reference.as_ref(), preview.as_ref()]) {
            return;
        }
        let crop = if mode == Mode::Source { bounds } else { None };
        self.reference = reference.map(|p| sheet(&p, crop));
        self.preview = preview.map(|p| sheet(&p, crop));
    }

    #[cfg(target_arch = "wasm32")]
    fn fetch_images(&mut self, paths: [Option<&std::path::PathBuf>; 2]) -> bool {
        self.images = None;
        let paths = paths
            .into_iter()
            .flatten()
            .filter(|p| !storage::cached(p))
            .cloned()
            .collect::<Vec<_>>();
        if paths.is_empty() {
            return false;
        }
        self.preview = None;
        self.reference = None;
        self.images = Some(crate::web::Job::spawn(async move {
            for path in paths {
                crate::web::get(&path).await?;
            }
            Ok(())
        }));
        true
    }

    fn select_sheet(&mut self, index: usize, compare: bool) {
        self.variant = index;
        self.compare = compare;
        self.show(Mode::Source);
    }
}

#[test]
fn draw_crop_preserves_source_and_coordinates() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("sheet.png");
    let image = image::RgbaImage::from_fn(64, 32, |x, y| image::Rgba([x as u8, y as u8, 17, 255]));
    image.save(&path).unwrap();
    let crop = sheet(&path, Some([17, 7, 5, 3])).unwrap();
    assert_eq!(crop.size(), (5, 3));
    assert_eq!(&crop.rgba()[..4], &[17, 7, 17, 255]);
    assert_eq!(sheet(&path, None).unwrap().size(), (64, 32));
    assert!(sheet(&path, Some([60, 0, 8, 2])).is_err());
    assert!(sheet(&path, Some([u32::MAX, 0, 1, 1])).is_err());
}
