//! Interactive GLB inspection for Studio’s terrain exports.
//!
//! Drag either view to orbit. Right-drag or enable Pan to move the shared
//! camera. Scroll or pinch to zoom at the cursor. A/B locks A to Legacy and
//! applies preview materials to B only. Files reveals import and export on
//! narrow screens. Pick texture opens the game draw behind a Legacy surface.
#[cfg(target_arch = "wasm32")]
#[path = "maps/browser.rs"]
mod browser;
#[path = "maps/camera.rs"]
mod camera;
#[path = "maps/catalog.rs"]
mod catalog;
#[path = "maps/compare.rs"]
mod compare;
#[path = "maps/import.rs"]
mod import;
#[path = "maps/jobs.rs"]
mod jobs;
#[path = "maps/pane.rs"]
mod pane;
#[path = "maps/render.rs"]
pub(crate) mod render;
#[path = "maps/stage.rs"]
mod stage;
#[path = "maps/view.rs"]
mod view;
use crate::Project;
use catalog::Area;
use glam::Vec2;
use pane::Pane;
use render::{Camera, Frame, Model};
use rune::Tx;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use web_time::Instant;

#[cfg(target_arch = "wasm32")]
use catalog::catalog_areas;
#[cfg(not(target_arch = "wasm32"))]
use catalog::discover;
#[cfg(any(test, target_arch = "wasm32"))]
use catalog::published;

const VARIANTS: [&str; 4] = ["Legacy 1×", "4× textures", "PBR", "Relief"];

// Keep a little browser frame time for Rune layout and presentation. Native
// draws both panes in parallel. The web renderer shares the UI thread.
const WEB: bool = cfg!(target_arch = "wasm32");
const MOTION_MAX: f32 = if WEB { 400. } else { 600. };
const MOTION_MIN: f32 = if WEB { 224. } else { 304. };
const MOTION_BUDGET: Duration = Duration::from_millis(if WEB { 6 } else { 10 });

fn motion_limit(limit: f32, elapsed: Duration) -> f32 {
    // Raster cost is roughly quadratic in the long edge. Step down quickly
    // but require headroom before going back up to avoid quality oscillation.
    if elapsed > MOTION_BUDGET {
        (limit * 0.8).round().max(MOTION_MIN)
    } else if elapsed < MOTION_BUDGET / 2 {
        (limit + 24.).min(MOTION_MAX)
    } else {
        limit
    }
}

pub struct Maps {
    areas: Vec<Area>,
    area: usize,
    variant: usize,
    adjust_legacy: bool,
    local: Option<PathBuf>,
    picking: bool,
    panning: bool,
    files: bool,
    camera: Camera,
    start: Camera,
    viewport: Vec2,
    dpi: f32,
    worker: compare::Queue,
    serial: u64,
    revision: u64,
    busy: bool,
    refine: Option<Instant>,
    motion_limit: f32,
    comparing: bool,
    selected: Pane,
    legacy: Pane,
    #[cfg(target_arch = "wasm32")]
    web: browser::Browser,
    #[cfg(not(target_arch = "wasm32"))]
    export: Option<jobs::Export>,
    #[cfg(not(target_arch = "wasm32"))]
    import_revision: Option<u64>,
    #[cfg(not(target_arch = "wasm32"))]
    output: Option<PathBuf>,
    message: String,
}

impl Maps {
    pub(crate) fn pin(&self, side: crate::compare::Side) -> Result<crate::compare::Pin, String> {
        use crate::compare::{Origin, Pin, Side, Source};

        if self.busy || self.refine.is_some() {
            return Err("Wait for the full map frame.".into());
        }
        let reference = self.comparing && side == Side::A;
        let pane = if reference {
            &self.legacy
        } else {
            &self.selected
        };
        let pixels = pane.pixels.clone().ok_or("Choose a rendered map.")?;
        let id = format!("map:{:?}", pixels.signature());
        let view = Source::Pixels(pixels);
        let file = crate::compare::adapters::file;
        if let Some(local) = &self.local {
            let name = local.file_name().unwrap_or_default().to_string_lossy();
            let mut pin = Pin::new(id, name.clone(), Origin::Import, view)
                .detail("Local model · Camera preview");
            if let Some(data) = pane.scene.as_ref().and_then(|s| s.model.imported.as_ref()) {
                pin = pin.original(Source::Bytes(name.to_string(), data.original.clone()));
                if let Some(bundled) = &data.portable {
                    pin = pin.modern(Source::Bytes(name.into_owned(), bundled.clone()));
                }
            } else {
                pin = pin.original(file(local.clone())?);
            }
            return Ok(pin);
        }
        let area = &self.areas[self.area];
        let variant = if reference { 0 } else { self.variant };
        let mut pin = Pin::new(
            id,
            format!("{} · {}", area.name, VARIANTS[variant]),
            Origin::Scene,
            view,
        )
        .detail(format!("GLB preview · {}", pane.details));
        if let Some(path) = &area.paths[0] {
            pin = pin.original(file(path.clone())?);
        }
        if variant != 0
            && let Some(path) = &area.paths[variant]
        {
            pin = pin.modern(file(path.clone())?);
        }
        Ok(pin)
    }

    pub fn new(_project: &Project) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let areas = discover(&_project.root);
        #[cfg(target_arch = "wasm32")]
        let areas = Vec::<Area>::new();
        let area = areas.iter().position(|a| a.name == "area014").unwrap_or(0);
        let mut maps = Self {
            areas,
            area,
            variant: 0,
            adjust_legacy: false,
            local: None,
            picking: false,
            panning: false,
            files: false,
            camera: Camera::default(),
            start: Camera::default(),
            viewport: Vec2::ZERO,
            dpi: 1.,
            worker: compare::Queue::spawn(),
            serial: 0,
            revision: 0,
            busy: false,
            refine: None,
            motion_limit: MOTION_MAX,
            comparing: false,
            selected: Pane::default(),
            legacy: Pane::default(),
            #[cfg(target_arch = "wasm32")]
            web: browser::Browser::default(),
            #[cfg(not(target_arch = "wasm32"))]
            export: None,
            #[cfg(not(target_arch = "wasm32"))]
            import_revision: None,
            #[cfg(not(target_arch = "wasm32"))]
            output: None,
            message: String::new(),
        };
        maps.ensure_variant();
        maps
    }

    fn path(&self) -> Option<&Path> {
        self.local
            .as_deref()
            .or_else(|| self.areas.get(self.area)?.paths[self.variant].as_deref())
    }

    fn ensure_variant(&mut self) {
        if let Some(area) = self.areas.get(self.area)
            && area.paths[self.variant].is_none()
        {
            self.variant = area.paths.iter().position(Option::is_some).unwrap_or(0);
        }
    }

    fn comparison_variant(&self) -> Option<usize> {
        let area = self.areas.get(self.area)?;
        area.paths[0].as_ref()?;
        if self.local.is_some() {
            return None;
        }
        (1..VARIANTS.len()).rev().find(|&i| area.paths[i].is_some())
    }

    fn toggle_compare(&mut self) {
        let Some(preferred) = self.comparison_variant() else {
            return;
        };
        self.comparing ^= true;
        if self.comparing && self.variant == 0 {
            self.variant = preferred;
        }
        self.reload(false);
    }

    fn select(&mut self, area: usize, variant: usize) {
        let reset = self.local.take().is_some() || self.area != area;
        self.area = area;
        self.variant = variant;
        self.ensure_variant();
        self.reload(reset);
    }

    fn step(&mut self, delta: isize) {
        if !self.areas.is_empty() {
            self.select(
                (self.area as isize + delta).rem_euclid(self.areas.len() as isize) as usize,
                self.variant,
            );
        }
    }

    fn reload(&mut self, reset: bool) {
        if reset {
            self.fit();
        }
        self.picking = false;
        self.revision += 1;
        self.comparing &= self.variant != 0 && self.comparison_variant().is_some();
        self.selected = Pane::default();
        self.legacy = Pane::default();
        self.render(false);
    }

    fn render(&mut self, moving: bool) {
        self.refine = None;
        if self.viewport.min_element() < 1. {
            return;
        }
        let Some(path) = self.path().map(Path::to_owned) else {
            return;
        };
        let limit = if moving {
            self.motion_limit
        } else if WEB {
            1280.
        } else {
            2048.
        };
        let size = (self.viewport * (limit / self.viewport.max_element()).min(self.dpi))
            .round()
            .max(Vec2::ONE);
        self.refine = moving.then(|| Instant::now() + Duration::from_millis(130));
        self.serial += 1;
        let request = jobs::Request {
            id: self.serial,
            revision: self.revision,
            #[cfg(not(target_arch = "wasm32"))]
            local: self.local.is_some(),
            path,
            camera: self.camera.presentation(self.locked()),
            size,
        };
        let source = if self.comparing {
            self.areas[self.area].paths[0].clone()
        } else {
            None
        };
        self.busy = self.worker.submit(request, source);
        if !self.busy {
            self.selected.details = "Map renderer unavailable".into();
        }
    }

    pub fn open_area(&mut self, name: &str) -> bool {
        #[cfg(target_arch = "wasm32")]
        if self.web.loading_library() {
            self.web.pending = Some(browser::Pending::Area(name.to_owned()));
            self.message.clear();
            return true;
        }
        let Some(area) = self.areas.iter().position(|row| row.name == name) else {
            self.message = format!("Map area unavailable · {name}");
            return false;
        };
        let paths = &self.areas[area].paths;
        let variant = if self.comparing && (self.variant == 0 || paths[self.variant].is_none()) {
            (1..VARIANTS.len())
                .rev()
                .find(|&index| paths[index].is_some())
                .unwrap_or(self.variant)
        } else {
            self.variant
        };
        self.message.clear();
        self.select(area, variant);
        true
    }

    pub fn open_model(&mut self, _project: &Project, file: PathBuf) {
        #[cfg(target_arch = "wasm32")]
        if self.web.loading_library() && !file.starts_with("/imports") {
            self.web.pending = Some(browser::Pending::File(file));
            return;
        }
        for (area, row) in self.areas.iter().enumerate() {
            if let Some(variant) = row.paths.iter().position(|p| p.as_ref() == Some(&file)) {
                self.select(area, variant);
                return;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if file
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("blend"))
        {
            if self.export.is_some() {
                return;
            }
            self.output = None;
            self.import_revision = Some(self.revision);
            self.message = "Converting Blender scene to a new GLB…".into();
            self.export = Some(jobs::blender(_project, &file, false));
            return;
        }
        self.local = Some(file);
        self.reload(true);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn export(&mut self, project: &Project, open: bool) {
        if self.export.is_some() {
            return;
        }
        if let Some(path) = self.path() {
            self.export = Some(jobs::blender(project, path, open));
            self.message = "Building a packed Blender project…".into();
            self.output = None;
        }
    }

    pub fn poll(&mut self, _project: &Project, tx: &mut Tx) -> bool {
        let mut changed = false;
        if self.refine.is_some_and(|t| Instant::now() >= t) {
            self.render(false);
        }
        if self.busy {
            // A right-only update reuses the most recent completed left frame.
            // Retain that frame even if multiple updates arrived between polls.
            let mut selected = None;
            let mut legacy = None;
            loop {
                match self.worker.receive() {
                    Ok(pair) => {
                        if pair.revision != self.revision
                            || self.path() != Some(&pair.selected.path)
                        {
                            continue;
                        }
                        self.busy = pair.selected.id != self.serial;
                        selected = Some(pair.selected);
                        if pair.legacy.is_some() {
                            legacy = pair.legacy;
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.busy = false;
                        self.selected.details = "Map renderer unavailable".into();
                        changed = true;
                        break;
                    }
                }
            }
            if let Some(frame) = selected {
                if self.refine.is_some()
                    && frame
                        .result
                        .as_ref()
                        .is_ok_and(|(_, _, scene)| scene.size.max_element() == self.motion_limit)
                {
                    let other = legacy.as_ref().map_or(Duration::ZERO, |left| left.elapsed);
                    let elapsed = if WEB {
                        frame.elapsed + other
                    } else {
                        frame.elapsed.max(other)
                    };
                    self.motion_limit = motion_limit(self.motion_limit, elapsed);
                }
                let display = (self.viewport * self.dpi).round().as_uvec2().to_array();
                let moving = self.refine.is_some();
                changed |= self.selected.present(frame, moving, display);
                if let Some(frame) = legacy {
                    changed |= self.legacy.present(frame, moving, display);
                }
            }
            if self.busy {
                tx.wake_after(Duration::from_millis(16));
            }
        }
        if let Some(at) = self.refine {
            tx.wake_after(at.saturating_duration_since(Instant::now()));
        }
        #[cfg(target_arch = "wasm32")]
        {
            changed |= self.browser_poll(_project, tx);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(rx) = &self.export {
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    tx.wake_after(Duration::from_millis(120))
                }
                result => {
                    self.export = None;
                    let imported = self.import_revision.take() == Some(self.revision);
                    match result.unwrap_or_else(|_| Err("Blender export interrupted".into())) {
                        Ok(folder) => {
                            self.message = "Blender scene and GLB saved".into();
                            if imported {
                                self.local = Some(folder.join("scene.glb"));
                                self.reload(true);
                            }
                            self.output = Some(folder);
                        }
                        Err(message) => self.message = message,
                    }
                    changed = true;
                }
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(name: &str, variants: &[usize]) -> Area {
        let paths = std::array::from_fn(|variant| {
            variants
                .contains(&variant)
                .then(|| PathBuf::from(format!("{name}-{variant}.glb")))
        });
        Area {
            name: name.into(),
            paths,
        }
    }

    fn maps_with(areas: Vec<Area>) -> Maps {
        let project = Project::fixture(PathBuf::new());
        let mut maps = Maps::new(&project);
        maps.areas = areas;
        maps.area = 0;
        maps.variant = 0;
        maps.ensure_variant();
        maps
    }

    #[test]
    fn open_area_uses_exact_name_and_preserves_compare_settings() {
        let mut maps = maps_with(vec![
            area("area010", &[0, 1, 2]),
            area("area024", &[0, 1, 2, 3]),
            area("area100", &[0]),
        ]);
        maps.variant = 2;
        maps.comparing = true;
        maps.adjust_legacy = true;
        maps.camera.wire = true;
        maps.camera.sun = 265.;
        maps.camera.linear = false;
        maps.local = Some(PathBuf::from("/imports/user.glb"));
        maps.message = "old status".into();

        assert!(maps.open_area("area024"));
        assert_eq!(maps.area, 1);
        assert_eq!(maps.variant, 2);
        assert!(maps.comparing && maps.adjust_legacy);
        assert!(maps.camera.wire && !maps.camera.linear);
        assert_eq!(maps.camera.sun, 265.);
        assert!(maps.local.is_none());
        assert!(maps.message.is_empty());
        assert_eq!(maps.path(), Some(Path::new("area024-2.glb")));
    }

    #[test]
    fn open_area_missing_keeps_selection_and_reports_status() {
        let mut maps = maps_with(vec![area("area000", &[0]), area("area024", &[0, 1])]);
        maps.local = Some(PathBuf::from("/imports/user.glb"));
        maps.message.clear();

        assert!(!maps.open_area("024"));
        assert_eq!(maps.area, 0);
        assert_eq!(maps.local.as_deref(), Some(Path::new("/imports/user.glb")));
        assert!(maps.message.contains("024"));

        assert!(maps.open_area("area024"));
        assert_eq!(maps.area, 1);
        assert!(maps.local.is_none());
    }

    #[test]
    fn open_area_keeps_comparison_when_current_edition_is_missing() {
        let mut maps = maps_with(vec![
            area("area010", &[0, 1, 2, 3]),
            area("area024", &[0, 1, 3]),
        ]);
        maps.variant = 2;
        maps.comparing = true;

        assert!(maps.open_area("area024"));
        assert_eq!(maps.area, 1);
        assert_eq!(maps.variant, 3);
        assert!(maps.comparing);
        assert_eq!(maps.path(), Some(Path::new("area024-3.glb")));
    }

    #[test]
    fn local_gltf_opens_as_a_local_model_and_library_can_resume() {
        let project = Project::fixture("");
        let mut maps = maps_with(vec![area("area024", &[0])]);
        let file = PathBuf::from("/imports/scene.gltf");
        maps.open_model(&project, file.clone());
        assert_eq!(maps.local.as_deref(), Some(file.as_path()));
        assert_eq!(maps.path(), Some(file.as_path()));
        assert!(maps.open_area("area024"));
        assert!(maps.local.is_none());
        assert_eq!(maps.path(), Some(Path::new("area024-0.glb")));
    }

    #[test]
    fn streaming_an_orbit_never_mutates_a_pinned_still() {
        let mut pane = Pane::default();
        let publish = |p: &mut Pane, x, moving| p.show([1, 1], vec![x, 20, 30, 255], moving);
        assert!(publish(&mut pane, 1, false));
        let frozen = pane.pixels.clone().unwrap();
        assert!(publish(&mut pane, 2, true));
        let live = pane.pixels.clone().unwrap();
        assert!(!publish(&mut pane, 3, true));
        assert_eq!(live.rgba()[0], 3);
        assert!(publish(&mut pane, 4, false));
        assert_eq!(live.rgba()[0], 3);
        assert_eq!(frozen.rgba()[0], 1);
        assert_eq!(pane.pixels.unwrap().rgba()[0], 4);
    }

    #[test]
    fn motion_resolution_is_bounded_and_recovers_with_headroom() {
        let mut limit = MOTION_MAX;
        for _ in 0..20 {
            limit = motion_limit(limit, MOTION_BUDGET * 2);
        }
        assert_eq!(limit, MOTION_MIN);
        assert_eq!(motion_limit(limit, MOTION_BUDGET), limit);
        for _ in 0..20 {
            limit = motion_limit(limit, MOTION_BUDGET / 3);
        }
        assert_eq!(limit, MOTION_MAX);
    }

    #[test]
    fn published_maps_can_have_different_material_previews() {
        let catalog = r#"{"maps":[
            {"area":"area002","original":"work/t2-prepared/meshes/world00_area002.glb","materials":true,"relief":false},
            {"area":"area190","original":"work/t2-prepared/meshes/world02_area190.glb","materials":false,"relief":true}
        ],"materials":true,"relief":true}"#;
        let maps = published(Path::new("/"), catalog).unwrap();
        assert!(maps[0].paths[2].is_some() && maps[0].paths[3].is_none());
        assert!(maps[1].paths[2].is_none() && maps[1].paths[3].is_some());
    }

    #[test]
    fn published_map_paths_are_derived_only_from_library_rows() {
        let root = Path::new("/");
        let script = r#"window.galleryCore={"maps":[{"area":"area024","original":"work/t2-prepared/meshes/world00_area024.glb"}],"relief":true};"#;
        let maps = published(root, script).unwrap();
        assert_eq!(maps.len(), 1);
        assert_eq!(maps[0].name, "area024");
        assert_eq!(
            maps[0].paths[1].as_deref(),
            Some(Path::new("/maps/area024/area024.glb"))
        );
        assert!(maps[0].paths[2].is_none());
        assert_eq!(
            maps[0].paths[3].as_deref(),
            Some(Path::new("/relief/area024.glb"))
        );
        assert!(published(root, &script.replace("world00", "world/../../data")).is_err());
    }
}
