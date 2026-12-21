//! Experimental 3D field view: the current area's terrain and field entities.
//!
//! Terrain comes from the editable `Area` bundle and its replayed VRAM, so
//! height, tile and entity edits appear immediately. The existing map
//! rasterizer draws the mesh; this module adds projected field overlays.
use super::{
    Field, Pane,
    model::{Area, Edit, Layers, is_exit},
};
use crate::{
    Studio,
    maps::render::{Camera, Frame, Model, Projector, Surface, Vertex},
    ui,
};
use bof3_emi::replay::Vram;
use bof3_formats::{clut::color_rgba, map::draw};
use glam::{Vec2, Vec3, Vec4};
use image::{Rgba, RgbaImage};
use psx_formats::gfx::texture::{Clut, Depth};
use rune::{Color, Cursor, Drag, El, Key, KeyEvent, Phase, Pixels, PointerButton, el};
use std::{
    collections::{BTreeMap, HashMap},
    f32::consts::{FRAC_PI_2, FRAC_PI_4},
    sync::Arc,
    time::Duration,
};
use web_time::Instant;

const WEB: bool = cfg!(target_arch = "wasm32");
const MOTION_LIMIT: f32 = if WEB { 320. } else { 480. };
const STILL_LIMIT: f32 = if WEB { 1024. } else { 1600. };
const REFINE_MS: u64 = 130;
const DEPTH_BIAS: f32 = 0.5;

const CORAL: [u8; 3] = [255, 104, 87];
const CYAN: [u8; 3] = [94, 242, 255];
const GOLD: [u8; 3] = [255, 219, 99];
const ACCENT: [u8; 3] = [188, 179, 255];
const DARK: [u8; 3] = [12, 20, 24];
const ZONE_COLORS: [[u8; 3]; 3] = [[85, 142, 255], [218, 112, 249], [255, 175, 85]];

type TextureKey = (u16, u16, u16, u16, u8);

#[derive(Clone, Copy)]
enum Gesture {
    Orbit,
    Pan,
    Actor {
        index: usize,
        target: Option<(u16, u16)>,
    },
}

pub(super) struct Scene {
    active: bool,
    camera: Camera,
    start: Camera,
    pixels: Option<Pixels>,
    viewport: Vec2,
    dpi: f32,
    model: Option<Arc<Model>>,
    textures: HashMap<TextureKey, Arc<RgbaImage>>,
    gesture: Option<Gesture>,
    refine: Option<Instant>,
}

impl Default for Scene {
    fn default() -> Self {
        let camera = Camera {
            wire: false,
            linear: false,
            light: false,
            ..Camera::default()
        };
        Self {
            active: false,
            camera,
            start: camera,
            pixels: None,
            viewport: Vec2::ONE,
            dpi: 1.,
            model: None,
            textures: HashMap::new(),
            gesture: None,
            refine: None,
        }
    }
}

impl Scene {
    pub(super) fn active(&self) -> bool {
        self.active
    }

    pub(super) fn pixels(&self) -> Option<&Pixels> {
        self.pixels.as_ref()
    }

    pub(super) fn invalidate(&mut self) {
        self.model = None;
        self.pixels = None;
        self.refine = None;
        self.gesture = None;
    }

    pub(super) fn reset(&mut self) {
        self.invalidate();
        self.textures.clear();
        let camera = Camera {
            wire: false,
            linear: false,
            light: false,
            ..Camera::default()
        };
        self.camera = camera;
        self.start = camera;
        self.viewport = Vec2::ONE;
        self.dpi = 1.;
    }

    pub(super) fn due(&mut self) -> bool {
        if self.refine.is_some_and(|at| Instant::now() >= at) {
            self.refine = None;
            true
        } else {
            false
        }
    }

    pub(super) fn wake(&self) -> Option<Duration> {
        self.refine
            .map(|at| at.saturating_duration_since(Instant::now()))
    }

    fn model(&mut self, area: &Area) -> Option<Arc<Model>> {
        if let Some(model) = &self.model {
            return Some(Arc::clone(model));
        }
        let model = Arc::new(build_model(area, &mut self.textures)?);
        self.model = Some(Arc::clone(&model));
        Some(model)
    }

    fn frame_size(&self) -> Option<(u32, u32)> {
        let (w, h) = self.pixels.as_ref()?.size();
        (w > 0 && h > 0).then_some((w, h))
    }

    fn to_frame(&self, point: Vec2) -> Option<(Vec2, u32, u32)> {
        let (w, h) = self.frame_size()?;
        let viewport = self.viewport.max(Vec2::ONE);
        Some((point * Vec2::new(w as f32, h as f32) / viewport, w, h))
    }

    fn projector(&self) -> Option<(Projector, u32, u32)> {
        let model = self.model.as_ref()?;
        let (w, h) = self.frame_size()?;
        Some((model.projector(&self.camera, w, h), w, h))
    }

    fn render(
        &mut self,
        area: &Area,
        layers: Layers,
        cell: usize,
        cursor: Option<usize>,
        actor: usize,
        pane: Pane,
        exit_span: Option<(u8, u8, u8, bool)>,
        grid: bool,
        moving: bool,
    ) -> bool {
        if self.viewport.min_element() < 1. {
            return false;
        }
        let Some(model) = self.model(area) else {
            self.pixels = None;
            return false;
        };
        let limit = if moving { MOTION_LIMIT } else { STILL_LIMIT };
        let size = (self.viewport * (limit / self.viewport.max_element()).min(self.dpi))
            .round()
            .max(Vec2::ONE);
        let (w, h) = (size.x as u32, size.y as u32);
        let mut frame = Frame::render_frame(&model, &self.camera, w, h);
        let projector = model.projector(&self.camera, w, h);
        let drag = match self.gesture {
            Some(Gesture::Actor {
                index,
                target: Some((x2, y2)),
            }) => Some((index, x2, y2)),
            _ => None,
        };
        paint_overlays(
            &mut frame, &projector, area, layers, cell, cursor, actor, pane, exit_span, grid, drag,
        );
        self.pixels = Some(Pixels::from_rgba(w, h, frame.pixels.into_raw()));
        self.refine = moving.then(|| Instant::now() + Duration::from_millis(REFINE_MS));
        true
    }

    fn pick_actor(&self, area: &Area, point: Vec2) -> Option<usize> {
        let (at, _, _) = self.to_frame(point)?;
        let (projector, _, _) = self.projector()?;
        area.actor_list()
            .iter()
            .enumerate()
            .rev()
            .filter_map(|(index, actor)| {
                let p = actor.placement;
                let (screen, _) = projector.project(actor_world(area, p.x2, p.y2));
                let distance = screen.distance(at);
                (distance <= 10.).then_some((index, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
    }

    fn pick_cell(&self, area: &Area, point: Vec2) -> Option<usize> {
        let (at, _, _) = self.to_frame(point)?;
        let (projector, _, _) = self.projector()?;
        let mut hit = None;
        let mut best = f32::NEG_INFINITY;
        for cell in 0..area.bundle.cells.len() {
            let Some(corners) = cell_corners(area, cell) else {
                continue;
            };
            let projected = corners.map(|corner| projector.project(corner));
            let Some(z) = quad_depth(&projected, at) else {
                continue;
            };
            if z > best {
                best = z;
                hit = Some(cell);
            }
        }
        hit
    }

    fn actor_target(&self, area: &Area, index: usize, point: Vec2) -> Option<(u16, u16)> {
        let actor = area.actor_list().get(index)?;
        let (at, w, h) = self.to_frame(point)?;
        let model = self.model.as_ref()?;
        let projector = model.projector(&self.camera, w, h);
        let placement = actor.placement;
        let ground = draw::ground(&area.bundle, placement.x2, placement.y2) as f32 / 128.;
        let world = projector.unproject(at, ground)?;
        let max_x = (area.width() as i32 - 1) * 2;
        let max_y = (area.height() as i32 - 1) * 2;
        let x2 = ((world.x * 2. - 1.).round() as i32).clamp(0, max_x) as u16;
        let y2 = ((world.z * 2. - 1.).round() as i32).clamp(0, max_y) as u16;
        Some((x2, y2))
    }
}

impl Field {
    pub(super) fn scene_active(&self) -> bool {
        self.scene3d.active()
    }

    pub(super) fn toggle_scene(&mut self) {
        self.scene3d.active = !self.scene3d.active;
        if self.scene3d.active {
            self.motion.expanded = false;
            self.motion.pause();
            self.render_scene(false);
        }
    }

    pub(super) fn scene_fit(&mut self) {
        self.scene3d.camera.pan = Vec2::ZERO;
        self.scene3d.camera.zoom = 1.;
        self.render_scene(false);
    }

    pub(super) fn scene_top(&mut self) {
        self.scene3d.camera.yaw = 0.;
        self.scene3d.camera.pitch = FRAC_PI_2;
        self.scene3d.camera.pan = Vec2::ZERO;
        self.scene3d.camera.zoom = 1.;
        self.render_scene(false);
    }

    pub(super) fn scene_iso(&mut self) {
        self.scene3d.camera.yaw = FRAC_PI_4;
        self.scene3d.camera.pitch = (1.0_f32 / 3.).sqrt().asin();
        self.scene3d.camera.pan = Vec2::ZERO;
        self.scene3d.camera.zoom = 1.;
        self.render_scene(false);
    }

    pub(super) fn render_scene(&mut self, moving: bool) {
        let exit_span = self
            .loaded
            .as_ref()
            .and_then(|doc| self.selected_exit(&doc.area))
            .map(|(_, row)| (row.x, row.y, row.span, row.vertical));
        let (layers, cell, cursor, actor, pane, grid) = (
            self.layers,
            self.cell,
            self.cursor,
            self.actor,
            self.pane,
            self.grid,
        );
        let drawn = {
            let Self {
                scene3d, loaded, ..
            } = self;
            let Some(doc) = loaded.as_ref() else { return };
            scene3d.render(
                &doc.area, layers, cell, cursor, actor, pane, exit_span, grid, moving,
            )
        };
        if !drawn && self.scene3d.active() {
            self.notice("No drawable terrain in this area.");
        }
    }

    fn scene_click(&mut self, point: Vec2) {
        let (actor, cell) = {
            let Some(doc) = &self.loaded else { return };
            let area = &doc.area;
            let actor = if self.layers.actors {
                self.scene3d.pick_actor(area, point)
            } else {
                None
            };
            let cell = if actor.is_none() {
                self.scene3d.pick_cell(area, point)
            } else {
                None
            };
            (actor, cell)
        };
        if let Some(index) = actor {
            self.pane = Pane::Actor;
            self.inspecting = true;
            self.locate_actor(index);
            self.render_scene(false);
        } else if let Some(cell) = cell {
            self.pick(cell);
            self.render_scene(false);
        }
    }

    fn scene_zoom(&mut self, point: Vec2, factor: f32) {
        let anchor = point / self.scene3d.viewport.max(Vec2::ONE) - Vec2::splat(0.5);
        let before = self.scene3d.camera.zoom;
        self.scene3d.camera.zoom = (before * factor).clamp(0.25, 32.);
        self.scene3d.camera.pan =
            anchor + (self.scene3d.camera.pan - anchor) * (self.scene3d.camera.zoom / before);
        self.render_scene(true);
    }

    fn scene_drag(&mut self, d: &Drag, primary: bool) {
        let point = Vec2::new(d.x, d.y);
        if d.phase == Phase::Down {
            let Some(doc) = &self.loaded else { return };
            let area = &doc.area;
            self.scene3d.start = self.scene3d.camera;
            if primary && self.layers.actors && self.pane == Pane::Actor {
                if let Some(index) = self.scene3d.pick_actor(area, point) {
                    self.actor = index;
                    self.scene3d.gesture = Some(Gesture::Actor {
                        index,
                        target: None,
                    });
                    return;
                }
            }
            self.scene3d.gesture = Some(if primary {
                Gesture::Orbit
            } else {
                Gesture::Pan
            });
            return;
        }
        let Some(gesture) = self.scene3d.gesture else {
            return;
        };
        let delta = Vec2::new(d.dx, d.dy);
        let moved = delta.length_squared() > 9.;
        match gesture {
            Gesture::Orbit | Gesture::Pan => {
                self.scene3d.camera = self.scene3d.start;
                if !d.cancelled() {
                    if matches!(gesture, Gesture::Orbit) {
                        self.scene3d.camera.yaw -= d.dx * 0.008;
                        self.scene3d.camera.pitch =
                            (self.scene3d.camera.pitch + d.dy * 0.008).clamp(-1.57, 1.57);
                    } else {
                        self.scene3d.camera.pan += delta / self.scene3d.viewport.max(Vec2::ONE);
                    }
                }
                if d.phase == Phase::Up {
                    self.scene3d.gesture = None;
                    if !d.cancelled() && !moved && primary && matches!(gesture, Gesture::Orbit) {
                        self.scene_click(point);
                    }
                    self.render_scene(false);
                } else {
                    self.render_scene(true);
                }
            }
            Gesture::Actor { index, target } => {
                if d.phase == Phase::Up {
                    self.scene3d.gesture = None;
                    if !d.cancelled() && moved {
                        if let Some((x2, y2)) = target {
                            self.edit(Edit::ActorPosition(index, x2, y2));
                            return;
                        }
                    } else if !d.cancelled() && !moved {
                        self.scene_click(point);
                    }
                    self.render_scene(false);
                } else {
                    let next = self
                        .loaded
                        .as_ref()
                        .and_then(|doc| self.scene3d.actor_target(&doc.area, index, point));
                    if next.is_some() {
                        self.scene3d.gesture = Some(Gesture::Actor {
                            index,
                            target: next,
                        });
                    }
                    self.render_scene(true);
                }
            }
        }
    }

    fn scene_key(&mut self, event: &KeyEvent) -> bool {
        match event.key {
            Key::Home => {
                self.scene_fit();
                true
            }
            Key::Escape => {
                self.scene3d.gesture = None;
                self.render_scene(false);
                true
            }
            _ => false,
        }
    }

    pub(super) fn scene_canvas(&self) -> El {
        let mut map = el()
            .key("field.scene")
            .focusable(true)
            .label("Field 3D map · Drag to orbit, right drag to pan, scroll to zoom")
            .cursor(Cursor::Grab)
            .w_full()
            .grow(1.)
            .min_h(0.)
            .fill(Color::srgb(ui::BG))
            .clip_rounded(5.)
            .on_layout_tx(|s: &mut Studio, [_, _, w, h], tx| {
                let f = &mut s.field;
                let viewport = Vec2::new(w, h).max(Vec2::ONE);
                if f.scene3d.viewport != viewport || f.scene3d.dpi != tx.scale() {
                    f.scene3d.viewport = viewport;
                    f.scene3d.dpi = tx.scale();
                    f.render_scene(true);
                    tx.wake_after(Duration::from_millis(16));
                }
            })
            .pointer_buttons([PointerButton::Secondary, PointerButton::Middle])
            .on_drag(|s: &mut Studio, d, tx| {
                if d.phase == Phase::Down {
                    tx.focus("field.scene", false);
                    tx.instant();
                }
                s.field.scene_drag(d, tx.button() == PointerButton::Primary);
                tx.wake_after(Duration::ZERO);
            })
            .on_wheel(|s: &mut Studio, e, tx| {
                tx.instant();
                s.field.scene_zoom(
                    Vec2::new(e.x, e.y),
                    1.2f32.powf(e.ticks.unwrap_or(e.dy / 40.).clamp(-8., 8.)),
                );
                tx.wake_after(Duration::ZERO);
                true
            })
            .on_magnify(|s: &mut Studio, e, tx| {
                tx.instant();
                s.field.scene_zoom(Vec2::new(e.x, e.y), 1. + e.delta);
                tx.wake_after(Duration::ZERO);
                true
            })
            .on_key(|s: &mut Studio, e, _| s.field.scene_key(e));
        if let Some(pixels) = self.scene3d.pixels() {
            map = map.child(ui::picture(pixels).grow(1.).min_h(0.).w_full());
        } else {
            map = map.items_center().justify_center().child(ui::txt(
                "Building 3D field…",
                14.,
                ui::MUTED,
            ));
        }
        map
    }
}

fn build_model(area: &Area, textures: &mut HashMap<TextureKey, Arc<RgbaImage>>) -> Option<Model> {
    let vram = area.vram();
    let mut groups: BTreeMap<TextureKey, Vec<[Vertex; 3]>> = BTreeMap::new();
    for quad in draw::quads(&area.bundle) {
        let Some(tile) = quad.tile else { continue };
        let key = (
            tile.page[0],
            tile.page[1],
            tile.clut.x,
            tile.clut.y,
            tile.depth.bits() as u8,
        );
        if !textures.contains_key(&key) {
            textures.insert(
                key,
                Arc::new(texture(vram, tile.page, tile.clut, tile.depth)),
            );
        }
        let shade = f32::from(tile.shade) / 128.;
        let color = Vec4::new(shade, shade, shade, 1.);
        let corners: [Vertex; 4] = std::array::from_fn(|i| {
            let [x, y, z] = quad.corners[i];
            let [u, v] = tile.uvs[i];
            Vertex {
                position: Vec3::new(x as f32 / 128., y as f32 / 128., z as f32 / 128.),
                uv: Vec2::new(u as f32 / 256., v as f32 / 256.),
                color,
            }
        });
        let list = groups.entry(key).or_default();
        list.push([corners[0], corners[2], corners[1]]);
        list.push([corners[1], corners[2], corners[3]]);
    }
    let surfaces: Vec<Surface> = groups
        .into_iter()
        .map(|(key, triangles)| Surface::textured(triangles, Arc::clone(&textures[&key])))
        .collect();
    Model::from_surfaces(surfaces)
}

fn texture(vram: &Vram, page: [u16; 2], clut: Clut, depth: Depth) -> RgbaImage {
    let mut image = RgbaImage::new(256, 256);
    for v in 0..256u32 {
        for u in 0..256u32 {
            let word = vram.fetch(page, clut, depth, [u as u8, v as u8]);
            image.put_pixel(u, v, Rgba(color_rgba(word)));
        }
    }
    image
}

fn actor_world(area: &Area, x2: u16, y2: u16) -> Vec3 {
    Vec3::new(
        (f32::from(x2) + 1.) / 2.,
        draw::ground(&area.bundle, x2, y2) as f32 / 128.,
        (f32::from(y2) + 1.) / 2.,
    )
}

fn cell_corners(area: &Area, cell: usize) -> Option<[Vec3; 4]> {
    let (column, row) = area.column_row(cell);
    let heights = area.bundle.cells.get(cell)?.heights;
    Some(std::array::from_fn(|i| {
        let (dx, dz) = match i {
            0 => (0., 0.),
            1 => (1., 0.),
            2 => (0., 1.),
            _ => (1., 1.),
        };
        Vec3::new(
            column as f32 + dx,
            f32::from(heights[i]) / 8.,
            row as f32 + dz,
        )
    }))
}

fn paint_overlays(
    frame: &mut Frame,
    projector: &Projector,
    area: &Area,
    layers: Layers,
    selected: usize,
    cursor: Option<usize>,
    actor_index: usize,
    pane: Pane,
    exit_span: Option<(u8, u8, u8, bool)>,
    grid: bool,
    drag: Option<(usize, u16, u16)>,
) {
    let zones = area.zones.as_deref().unwrap_or_default();
    let cell_step = projector
        .project(Vec3::ZERO)
        .0
        .distance(projector.project(Vec3::X).0);
    for cell in 0..area.bundle.cells.len() {
        let Some(corners) = cell_corners(area, cell) else {
            continue;
        };
        let (column, row) = area.column_row(cell);
        if layers.heights {
            let heights = area.bundle.cells[cell].heights;
            let average = heights.iter().map(|&h| i32::from(h)).sum::<i32>() / 4;
            let h = average * 12 / 15;
            let channel = |v: i32| v.clamp(0, 255) as u8;
            overlay_quad(
                frame,
                projector,
                corners,
                [channel(85 + h), channel(223 - h.abs()), channel(179 - h)],
                0.35,
            );
        }
        let code = area.bundle.codes[cell];
        if layers.codes && code != 0 {
            let colour = match code >> 4 {
                5 | 10 => [255, 168, 70],
                8 => [235, 72, 131],
                15 => [144, 130, 206],
                _ => [85, 167, 255],
            };
            overlay_quad(frame, projector, corners, colour, 0.35);
        }
        if layers.battle
            && let Some(value) = area.battle_value(cell).filter(|&v| v > 0)
        {
            let colour = match value {
                1..=4 => [128, 209, 147],
                5..=8 => [89, 190, 235],
                9..=12 => [255, 208, 108],
                _ => [239, 125, 192],
            };
            overlay_quad(frame, projector, corners, colour, 0.4);
        }
        if layers.zones
            && let Some(index) = zones
                .iter()
                .position(|zone| zone.holds(column as u8, row as u8))
        {
            overlay_quad(
                frame,
                projector,
                corners,
                ZONE_COLORS[index % ZONE_COLORS.len()],
                0.3,
            );
        }
        if layers.exits && is_exit(code) {
            overlay_quad(frame, projector, corners, CORAL, 0.3);
        }
    }

    if layers.exits
        && let Ok(table) = area.exit_table()
    {
        for row in &table.rows {
            for step in 0..row.span {
                let (x, y) = if row.vertical {
                    (row.x, row.y.saturating_add(step))
                } else {
                    (row.x.saturating_add(step), row.y)
                };
                if let Some(cell) = area.cell(usize::from(x), usize::from(y))
                    && let Some(corners) = cell_corners(area, cell)
                {
                    overlay_quad(frame, projector, corners, CORAL, 0.22);
                }
            }
        }
    }
    if let Some((x, y, span, vertical)) = exit_span {
        for step in 0..span {
            let (cx, cy) = if vertical {
                (x, y.saturating_add(step))
            } else {
                (x.saturating_add(step), y)
            };
            if let Some(cell) = area.cell(usize::from(cx), usize::from(cy))
                && let Some(corners) = cell_corners(area, cell)
            {
                overlay_quad(frame, projector, corners, CORAL, 0.45);
                outline_cell(frame, projector, corners, CORAL, 2., 0.95);
            }
        }
    }

    if grid && cell_step >= 7. {
        for cell in 0..area.bundle.cells.len() {
            if let Some(corners) = cell_corners(area, cell) {
                outline_cell(frame, projector, corners, DARK, 1., 0.28);
            }
        }
    }

    if let Some(corners) = cell_corners(area, selected) {
        outline_cell(frame, projector, corners, GOLD, 2., 0.95);
    }
    if let Some(cell) = cursor
        && cell != selected
        && let Some(corners) = cell_corners(area, cell)
    {
        outline_cell(frame, projector, corners, ACCENT, 1.5, 0.8);
    }

    if layers.actors {
        for (index, actor) in area.actor_list().iter().enumerate() {
            let placement = actor.placement;
            let (x2, y2) = drag
                .filter(|(dragged, _, _)| *dragged == index)
                .map_or((placement.x2, placement.y2), |(_, x, y)| (x, y));
            let world = actor_world(area, x2, y2);
            let (center, _) = projector.project(world);
            let selected = pane == Pane::Actor && index == actor_index;
            let radius = if selected { 9. } else { 6. };
            ring(frame, center, radius + 1.5, 3., DARK, 0.85);
            ring(frame, center, radius, 2.2, CYAN, 1.);
            if selected {
                ring(frame, center, radius + 4., 1.8, GOLD, 0.95);
            }
            if let Some(facing) = placement.facing
                && let Some(direction) = area
                    .facings
                    .as_ref()
                    .and_then(|facings| facings.get(usize::from(facing)))
            {
                let dx = direction[0] as f32 / 65536.;
                let dy = direction[1] as f32 / 65536.;
                let tip = world + Vec3::new(dx * 0.65, 0., dy * 0.65);
                let (end, _) = projector.project(tip);
                line(frame, center, end, CYAN, 0.95, 2.);
            }
        }
    }
}

fn overlay_quad(
    frame: &mut Frame,
    projector: &Projector,
    corners: [Vec3; 4],
    rgb: [u8; 3],
    alpha: f32,
) {
    let p = corners.map(|corner| projector.project(corner));
    overlay_triangle(frame, [p[0], p[2], p[1]], rgb, alpha);
    overlay_triangle(frame, [p[1], p[2], p[3]], rgb, alpha);
}

fn overlay_triangle(frame: &mut Frame, points: [(Vec2, f32); 3], rgb: [u8; 3], alpha: f32) {
    let [(a, za), (b, zb), (c, zc)] = points;
    let ba = b - a;
    let ca = c - a;
    let det = ba.perp_dot(ca);
    if det.abs() < 0.001 {
        return;
    }
    let min = a.min(b).min(c).floor().max(Vec2::ZERO).as_uvec2();
    let max = a
        .max(b)
        .max(c)
        .ceil()
        .min(Vec2::new(
            frame.pixels.width() as f32,
            frame.pixels.height() as f32,
        ))
        .as_uvec2();
    if min.x >= max.x || min.y >= max.y {
        return;
    }
    for y in min.y..max.y {
        for x in min.x..max.x {
            let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a;
            let u = q.perp_dot(ca) / det;
            let v = ba.perp_dot(q) / det;
            let w = 1. - u - v;
            if w < -0.0001 || u < -0.0001 || v < -0.0001 {
                continue;
            }
            let z = za * w + zb * u + zc * v;
            let i = y as usize * frame.pixels.width() as usize + x as usize;
            if z + DEPTH_BIAS < frame.depth[i] {
                continue;
            }
            blend(frame.pixels.get_pixel_mut(x, y), rgb, alpha);
        }
    }
}

fn quad_depth(points: &[(Vec2, f32); 4], at: Vec2) -> Option<f32> {
    let mut best: Option<f32> = None;
    for tri in [[0, 2, 1], [1, 2, 3]] {
        let p = [points[tri[0]], points[tri[1]], points[tri[2]]];
        let [(a, za), (b, zb), (c, zc)] = p;
        let ba = b - a;
        let ca = c - a;
        let det = ba.perp_dot(ca);
        if det.abs() < 0.001 {
            continue;
        }
        let q = at - a;
        let u = q.perp_dot(ca) / det;
        let v = ba.perp_dot(q) / det;
        let w = 1. - u - v;
        if w >= -0.001 && u >= -0.001 && v >= -0.001 {
            let z = za * w + zb * u + zc * v;
            best = Some(best.map_or(z, |old| old.max(z)));
        }
    }
    best
}

fn outline_cell(
    frame: &mut Frame,
    projector: &Projector,
    corners: [Vec3; 4],
    rgb: [u8; 3],
    width: f32,
    alpha: f32,
) {
    let p: [Vec2; 4] = corners.map(|corner| projector.project(corner).0);
    for i in 0..4 {
        line(frame, p[i], p[(i + 1) % 4], rgb, alpha, width);
    }
}

fn line(frame: &mut Frame, a: Vec2, b: Vec2, rgb: [u8; 3], alpha: f32, width: f32) {
    let steps = (b - a).length().ceil().max(1.) as u32;
    for step in 0..=steps {
        let p = a + (b - a) * (step as f32 / steps as f32);
        dot(frame, p, width * 0.5, rgb, alpha);
    }
}

fn ring(frame: &mut Frame, center: Vec2, radius: f32, thickness: f32, rgb: [u8; 3], alpha: f32) {
    let outer = radius + thickness * 0.5;
    let x0 = (center.x - outer).floor().max(0.) as u32;
    let y0 = (center.y - outer).floor().max(0.) as u32;
    let x1 = (center.x + outer).ceil().min(frame.pixels.width() as f32) as u32;
    let y1 = (center.y + outer).ceil().min(frame.pixels.height() as f32) as u32;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            if (p.distance(center) - radius).abs() <= thickness * 0.5 {
                blend(frame.pixels.get_pixel_mut(x, y), rgb, alpha);
            }
        }
    }
}

fn dot(frame: &mut Frame, center: Vec2, radius: f32, rgb: [u8; 3], alpha: f32) {
    let r = radius.max(1.);
    let x0 = (center.x - r).floor().max(0.) as u32;
    let y0 = (center.y - r).floor().max(0.) as u32;
    let x1 = (center.x + r).ceil().min(frame.pixels.width() as f32) as u32;
    let y1 = (center.y + r).ceil().min(frame.pixels.height() as f32) as u32;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            if p.distance_squared(center) <= r * r {
                blend(frame.pixels.get_pixel_mut(x, y), rgb, alpha);
            }
        }
    }
}

fn blend(pixel: &mut Rgba<u8>, rgb: [u8; 3], alpha: f32) {
    let alpha = alpha.clamp(0., 1.);
    for i in 0..3 {
        pixel[i] = (f32::from(pixel[i]) * (1. - alpha) + f32::from(rgb[i]) * alpha).round() as u8;
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::archive::{Archive, ENCOUNTERS, MAP, SCENES};
    use bof3_emi::{Payload, pack_payloads};
    use bof3_formats::{
        cells,
        encounter::BLOCK_BYTES,
        field::{AREA_LOADS, PROGRAM_ADDRESS},
        map::Cell,
    };

    fn fixture() -> (Archive, Vec<u8>) {
        let map = bof3_formats::map::MapBundle {
            width: 4,
            height: 4,
            cells: vec![
                Cell {
                    heights: [1, 2, 3, 4]
                };
                16
            ],
            codes: vec![0; 16],
            grid: vec![1; 16],
            records: vec![0, 0x0080_0000],
            heights: Some(vec![1; 16]),
            ..Default::default()
        }
        .encode();
        let mut program = vec![0; 0x40];
        program[..4].copy_from_slice(&52u32.to_le_bytes());
        program.extend([0, 0, 11, 0, 0, 1, 0, 1, 0, 2, 1, 0]);
        program.extend([1, 2, 12, 0, 128, 1, 0, 2, 1, 2, 5, 0]);
        program.extend([
            0x02, 0, 42, 0, 0, 0, 0x80, 1, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0xff,
        ]);
        program.resize(0x70 + 52, 0);
        program[0x70..0x74].copy_from_slice(&(PROGRAM_ADDRESS + 0x58).to_le_bytes());
        program[0x90..0x94].copy_from_slice(&(PROGRAM_ADDRESS + 0x40).to_le_bytes());
        program[0xa0] = 1;
        let scenes = [
            2, 0, 0, 0, 42, 0, 128, 0, 7, 0, 2, 0, 43, 0, 129, 0, 9, 8, 2, 0,
        ];
        let entries = [
            (ENCOUNTERS, &[0xff; BLOCK_BYTES][..]),
            (cells::LOAD_ADDRESS, &[0x12; cells::GRID_BYTES]),
            (PROGRAM_ADDRESS, &program),
            (SCENES, &scenes),
            (MAP, &map),
        ];
        let payloads = entries.map(|(ram_ptr, bytes)| Payload {
            file_type: 0,
            ram_ptr,
            bytes,
        });
        let emi = Archive::parse(
            "BIN/WORLD00/AREA000.EMI",
            pack_payloads(1, &payloads).unwrap(),
        )
        .unwrap();
        let mut exe = vec![0u8; 0x804];
        exe[..8].copy_from_slice(b"PS-X EXE");
        exe[0x18..0x1c].copy_from_slice(&AREA_LOADS.to_le_bytes());
        exe[0x1c..0x20].copy_from_slice(&4u32.to_le_bytes());
        exe[0x800..].copy_from_slice(&(PROGRAM_ADDRESS + 0x70).to_le_bytes());
        (emi, exe)
    }

    #[test]
    fn builds_model_from_the_current_area_and_tracks_height_edits() {
        let (archive, exe) = fixture();
        let mut area = Area::read(0, &archive, Some(&exe), None, None).unwrap();
        let mut textures = HashMap::new();
        let model = build_model(&area, &mut textures).expect("terrain model");
        assert!(!textures.is_empty());
        let frame = Frame::render_frame(&model, &Camera::default(), 96, 64);
        assert_eq!(frame.pixels.dimensions(), (96, 64));
        let cell = area.cell(1, 1).unwrap();
        let before = cell_corners(&area, cell).unwrap()[0].y;
        area.edit(Edit::Corner(cell, 0, 20)).unwrap();
        let after = cell_corners(&area, cell).unwrap()[0].y;
        assert!((after - 20. / 8.).abs() < 1e-6);
        assert_ne!(before, after);
        assert!(build_model(&area, &mut textures).is_some());
    }

    #[test]
    fn renders_overlays_and_picks_a_cell() {
        let (archive, exe) = fixture();
        let mut area = Area::read(0, &archive, Some(&exe), None, None).unwrap();
        area.edit(Edit::Code(5, 0xa7)).unwrap();
        let mut scene = Scene::default();
        scene.viewport = Vec2::new(96., 64.);
        scene.dpi = 1.;
        assert!(scene.render(
            &area,
            Layers::default(),
            5,
            Some(6),
            0,
            Pane::Cell,
            None,
            false,
            false
        ));
        assert!(scene.pixels.is_some());
        let model = build_model(&area, &mut scene.textures).unwrap();
        let projector = model.projector(&scene.camera, 96, 64);
        let mut frame = Frame::render_frame(&model, &scene.camera, 96, 64);
        let base = frame.pixels.clone();
        paint_overlays(
            &mut frame,
            &projector,
            &area,
            Layers {
                exits: true,
                codes: true,
                battle: true,
                zones: true,
                actors: true,
                ..Layers::default()
            },
            5,
            Some(6),
            0,
            Pane::Cell,
            None,
            false,
            None,
        );
        assert_ne!(base.as_raw(), frame.pixels.as_raw());
        let corners = cell_corners(&area, 5).unwrap();
        let center = (corners[0] + corners[1] + corners[2] + corners[3]) * 0.25;
        let (screen, _) = projector.project(center);
        assert_eq!(scene.pick_cell(&area, screen), Some(5));
    }

    #[test]
    fn projector_round_trips_and_cell_picking_uses_depth() {
        let (archive, exe) = fixture();
        let area = Area::read(0, &archive, Some(&exe), None, None).unwrap();
        let mut textures = HashMap::new();
        let model = build_model(&area, &mut textures).expect("terrain model");
        let camera = Camera::default();
        let projector = model.projector(&camera, 96, 64);
        let point = Vec3::new(1.5, 0.3, 2.5);
        let (screen, _) = projector.project(point);
        let back = projector.unproject(screen, point.y).expect("unproject");
        assert!((back.x - point.x).abs() < 1e-3);
        assert!((back.z - point.z).abs() < 1e-3);
        let cell = area.cell(1, 1).unwrap();
        let corners = cell_corners(&area, cell).unwrap();
        let projected = corners.map(|corner| projector.project(corner));
        let center = (projected[0].0 + projected[2].0) * 0.5;
        assert!(quad_depth(&projected, center).is_some());
    }
}
