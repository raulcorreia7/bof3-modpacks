//! Top-down editor for the game's area archives. A tab change leaves each
//! modified area in memory until its edits have been exported or reset.
mod canvas;
#[cfg(not(target_arch = "wasm32"))]
mod check;
mod document;
mod inspector;
mod model;
mod motion;
mod scene;
mod view;

use self::{
    canvas::{Camera, Gesture},
    document::{Disc, Document, Job, Output},
    inspector::Number,
    model::{Edit, Layers},
};
use crate::{
    Project,
    sources::files::{self, Picker},
};
pub(crate) use model::area_number;
use rune::{Pixels, Tx};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Pane {
    #[default]
    Cell,
    Tile,
    Actor,
    Scene,
    Battle,
    Exit,
}

enum Site {
    Exit(usize),
    Motion(Pane, usize, Option<usize>),
    Landing(u16, u16),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Brush {
    Code(u8),
    Grid(u16),
    Battle(u8),
    Raise(i8),
}

impl Brush {
    fn stroke(self, i: usize) -> Edit {
        match self {
            Self::Code(byte) => Edit::Code(i, byte),
            Self::Grid(index) => Edit::Grid(i, index),
            Self::Battle(value) => Edit::Battle(i, value),
            Self::Raise(delta) => Edit::Raise(i, delta),
        }
    }

    fn label(self) -> String {
        match self {
            Self::Code(byte) => format!("Code 0x{byte:02X}"),
            Self::Grid(index) => format!("Tile {index}"),
            Self::Battle(value) => format!("Battle {value}"),
            Self::Raise(delta) => format!("Height {delta:+}"),
        }
    }
}

enum Confirmation {
    Reset,
    Replace(String, Vec<u8>),
}

#[derive(Default)]
pub(crate) struct Field {
    root: PathBuf,
    index: Option<Job<Disc>>,
    disc: Option<Arc<Disc>>,
    loading: Option<Job<Document>>,
    #[cfg(not(target_arch = "wasm32"))]
    checking: Option<Job<check::Capture>>,
    target: Option<usize>,
    site: Option<Site>,
    return_exit: Option<(usize, usize)>,
    loaded: Option<Document>,
    parked: BTreeMap<usize, Document>,
    attempted: bool,
    picker: Option<Picker>,
    confirmation: Option<Confirmation>,
    help: bool,
    inspecting: bool,
    pixels: Option<Pixels>,
    layers: Layers,
    grid: bool,
    exits: Vec<usize>,
    exit: Option<usize>,
    change_count: usize,
    camera: Camera,
    cursor: Option<usize>,
    cell: usize,
    motion: motion::Motion,
    scene3d: scene::Scene,
    actor: usize,
    scene: usize,
    formation: usize,
    pane: Pane,
    brush: Option<Brush>,
    gesture: Option<Gesture>,
    draft: Option<(Number, String)>,
    message: String,
    error: bool,
}

impl Field {
    pub fn new(project: &Project) -> Self {
        Self {
            root: project.root.clone(),
            ..Self::default()
        }
    }

    pub fn route(&mut self, query: &str) {
        let param = |name: &str| {
            query
                .trim_start_matches('?')
                .split('&')
                .find_map(|q| q.strip_prefix(name))
        };
        let Some(value) = param("area=") else {
            return;
        };
        let motion = param("scene=")
            .map(|s| (Pane::Scene, s))
            .or_else(|| param("actor=").map(|s| (Pane::Actor, s)));
        let site = if let Some((pane, index)) = motion {
            let Ok(index) = index.parse() else {
                self.fail("Choose a numbered scene or actor.");
                return;
            };
            let Ok(clip) = param("clip=").map(str::parse).transpose() else {
                self.fail("Choose a numbered clip.");
                return;
            };
            Some(Site::Motion(pane, index, clip))
        } else if param("clip=").is_some() {
            self.fail("Clip links need an actor or a scene.");
            return;
        } else {
            param("exit=")
                .and_then(|s| s.parse().ok())
                .map(Site::Exit)
                .or_else(|| {
                    Some(Site::Landing(
                        param("x2=")?.parse().ok()?,
                        param("y2=")?.parse().ok()?,
                    ))
                })
        };
        match crate::navigation::area_number(value) {
            Ok(id) => self.request(id as usize, site),
            Err(message) => self.fail(message),
        }
    }

    fn request(&mut self, id: usize, site: Option<Site>) {
        if self.picker.is_some() || self.confirmation.is_some() {
            return;
        }
        self.commit();
        self.loading = None;
        self.target = Some(id);
        self.site = site;
        self.return_exit = None;
        self.error = false;
        self.message.clear();
        if self.disc.is_none() {
            self.attempted = false;
            return;
        }
        self.load_requested();
    }

    fn load_requested(&mut self) {
        let Some(disc) = &self.disc else { return };
        let Some(&first) = disc.areas.keys().next() else {
            return;
        };
        let id = self.target.take().unwrap_or_else(|| {
            if disc.areas.contains_key(&14) {
                14
            } else {
                first
            }
        });
        if self.loaded.as_ref().is_some_and(|doc| doc.id == id) {
            self.arrive();
            return;
        }
        if let Some(doc) = self.parked.remove(&id) {
            self.install(doc);
        } else if disc.areas.contains_key(&id) {
            self.loading = Some(document::open(self.root.clone(), Arc::clone(disc), id));
            self.notice(format!("Opening area {id:03}…"));
        } else {
            self.fail(format!("Area {id:03} is missing from this disc."));
        }
    }

    fn install(&mut self, doc: Document) {
        if let Some(old) = self.loaded.replace(doc)
            && (old.changed() || old.dirty)
        {
            self.parked.insert(old.id, old);
        }
        self.reset_view();
        self.notice("");
        self.arrive();
    }

    fn reset_view(&mut self) {
        if let Some(doc) = self.loaded.as_ref() {
            let area = &doc.area;
            let (w, h) = (area.width(), area.height());
            self.cell = area
                .bundle
                .grid
                .iter()
                .enumerate()
                .filter(|(_, tile)| **tile != 0)
                .min_by_key(|(i, _)| (i % w).abs_diff(w / 2) + (i / w).abs_diff(h / 2))
                .map_or(0, |(i, _)| i);
        }
        self.motion = motion::Motion::default();
        self.inspecting = false;
        self.actor = 0;
        self.exit = None;
        self.scene = 0;
        self.formation = 0;
        self.pane = Pane::Cell;
        self.brush = None;
        self.draft = None;
        self.gesture = None;
        self.cursor = None;
        self.camera.fit();
        self.scene3d.reset();
        self.update_summary();
        self.redraw();
    }

    fn update_summary(&mut self) {
        if let Some(doc) = &self.loaded {
            self.exits = doc.area.exits();
            self.change_count = doc.area.changed_count();
        }
    }

    fn redraw(&mut self) {
        self.pixels = self.loaded.as_ref().map(|doc| doc.image(self.layers));
        if self.scene3d.active() {
            self.render_scene(false);
        }
    }

    pub(crate) fn pin(&self, _: &Project) -> Result<crate::compare::Pin, String> {
        use crate::compare::{Origin, Pin, Source};
        if self.busy() {
            return Err("Wait for the field to load.".into());
        }
        if matches!(self.pane, Pane::Actor | Pane::Scene) {
            return self.pin_motion();
        }
        let doc = self.loaded.as_ref().ok_or("Open an area to compare.")?;
        let image = self.pixels.as_ref().ok_or("Field preview unavailable.")?;
        let (id, version) = image.signature();
        let (name, rebuilt) = doc.export(Output::Emi, self.layers)?;
        let original: Arc<[u8]> = Arc::from(doc.archive.bytes());
        let (modern, label) = if original.as_ref() == rebuilt.as_slice() {
            (Arc::clone(&original), format!("Area {:03}", doc.id))
        } else {
            (rebuilt.into(), format!("Area {:03} · Edited", doc.id))
        };
        Ok(Pin::new(
            format!("field:{}:{id}:{version}", doc.id),
            label,
            Origin::Archive,
            Source::Pixels(image.clone()),
        )
        .original(Source::Bytes(name.clone(), original))
        .modern(Source::Bytes(name, modern))
        .detail(format!(
            "{} × {} cells · {} actors · {} exit cells",
            doc.area.width(),
            doc.area.height(),
            doc.area.actor_list().len(),
            self.exits.len()
        )))
    }

    pub fn dirty(&self) -> bool {
        self.loaded
            .iter()
            .chain(self.parked.values())
            .any(|d| d.dirty)
    }

    fn busy(&self) -> bool {
        self.index.is_some() || self.loading.is_some() || self.picker.is_some()
    }

    pub fn poll(&mut self, active: bool, tx: &mut Tx) -> bool {
        if !active {
            self.motion.pause();
            return false;
        }
        let mut changed = false;
        if !self.attempted && self.index.is_none() {
            self.attempted = true;
            self.index = Some(document::index(self.root.clone()));
            self.notice("Reading the area index…");
            changed = true;
        }
        if let Some(result) = self.index.as_mut().and_then(|job| job.take()) {
            self.index = None;
            self.attempted = true;
            match result {
                Ok(disc) => {
                    self.disc = Some(Arc::new(disc));
                    self.load_requested();
                }
                Err(e) => self.fail(e),
            }
            changed = true;
        }
        if let Some(result) = self.loading.as_mut().and_then(|job| job.take()) {
            self.loading = None;
            match result {
                Ok(doc) => self.install(doc),
                Err(e) => self.fail(e),
            }
            changed = true;
        }
        if let Some(result) = self.picker.as_mut().and_then(Picker::take) {
            self.picker = None;
            match result {
                Ok(Some((name, bytes))) => {
                    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
                    if matches!(ext.as_str(), "emi" | "zip" | "pk4")
                        && self.loaded.as_ref().is_some_and(|d| d.dirty)
                    {
                        self.confirmation = Some(Confirmation::Replace(name, bytes));
                    } else {
                        self.import(name, bytes);
                    }
                }
                Ok(None) => self.notice("Import canceled."),
                Err(e) => self.fail(e),
            }
            changed = true;
        }
        if self.busy() {
            tx.wake_after(Duration::from_millis(24));
        } else if self.confirmation.is_none() && !self.help {
            changed |= self.poll_motion(tx);
        }
        if self.scene3d.due() {
            self.render_scene(false);
            changed = true;
        } else if let Some(delay) = self.scene3d.wake() {
            tx.wake_after(delay);
        }
        changed
    }

    fn notice(&mut self, message: impl Into<String>) {
        self.message = message.into();
        self.error = false;
    }

    fn fail(&mut self, message: impl Into<String>) {
        self.message = message.into();
        self.error = true;
    }

    fn refresh(&mut self) {
        self.motion.invalidate();
        self.scene3d.invalidate();
        if let Some(doc) = &mut self.loaded {
            doc.compare();
            let area = &doc.area;
            self.cell = self.cell.min(area.bundle.cells.len().saturating_sub(1));
            self.actor = self.actor.min(area.actor_list().len().saturating_sub(1));
            self.scene = self.scene.min(area.scenes.len().saturating_sub(1));
        }
        self.update_summary();
        self.redraw();
        self.notice("");
    }

    fn motion_changed(&mut self) {
        self.motion.invalidate();
        if let Some(doc) = self.loaded.as_mut() {
            doc.compare();
            self.change_count = doc.area.changed_count();
        }
    }

    fn edit(&mut self, change: Edit) {
        let Some(doc) = self.loaded.as_mut() else {
            return;
        };
        match doc.area.edit(change) {
            Ok(()) if matches!(change, Edit::Motion(..)) => {
                self.motion_changed();
                self.notice("Updated the shared area clip.");
            }
            Ok(()) => self.refresh(),
            Err(e) => self.fail(e),
        }
    }

    fn undo(&mut self, redo: bool) {
        self.draft = None;
        if let Some(doc) = &mut self.loaded {
            let done = if redo {
                doc.area.redo()
            } else {
                doc.area.undo()
            };
            if done {
                self.refresh();
                if self.pane == Pane::Actor {
                    self.locate_actor(self.actor);
                }
            }
        }
    }

    fn import(&mut self, name: String, bytes: Vec<u8>) {
        if name.to_ascii_lowercase().ends_with(".json") {
            if let Err(e) = self.import_timing(&bytes) {
                self.fail(e);
            }
            return;
        }
        let (Some(disc), Some(doc)) = (&self.disc, &mut self.loaded) else {
            return;
        };
        match doc.import(disc, &name, bytes) {
            Ok(()) => {
                if name.to_ascii_lowercase().ends_with(".glb") {
                    self.refresh()
                } else {
                    self.reset_view()
                }
                self.notice(format!("Imported {name}"));
            }
            Err(e) => self.fail(e),
        }
    }

    fn confirm(&mut self) {
        match self.confirmation.take() {
            Some(Confirmation::Replace(name, bytes)) => self.import(name, bytes),
            Some(Confirmation::Reset) => {
                if let Some(doc) = &mut self.loaded {
                    doc.area.reset();
                    self.refresh();
                    if self.pane == Pane::Actor {
                        self.locate_actor(self.actor);
                    }
                }
            }
            None => {}
        }
    }

    fn export(&mut self, kind: Output) {
        let pending = self.draft.is_some();
        self.commit();
        if pending && self.error {
            return;
        }
        let Some(doc) = &mut self.loaded else { return };
        let result = doc.export(kind, self.layers).and_then(|(name, data)| {
            let wrote = if kind == Output::Pack {
                files::save_pack(&self.root, &name, &data)?
            } else {
                files::save(&name, &data)?
            };
            Ok((wrote, name))
        });
        match result {
            Ok((true, name)) => {
                if matches!(kind, Output::Pack | Output::Emi) {
                    doc.saved()
                }
                if kind == Output::Pack && cfg!(not(target_arch = "wasm32")) {
                    self.notice(
                        "Exported ZIP · In Mix & play, open Media and refresh the archive list.",
                    );
                } else {
                    self.notice(format!("Exported {name}"));
                }
            }
            Ok((false, _)) => self.notice("Export canceled."),
            Err(e) => self.fail(e),
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
