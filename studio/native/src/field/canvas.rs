//! Draw one cached map. Selection, hover and the uncommitted brush stroke are
//! cheap Rune overlays, so pointer motion never decodes terrain or writes data.
use super::{
    Brush, Field, Pane,
    model::{Area, CELL_PIXELS, Edit},
};
use crate::{Studio, ui::*};
use glam::Vec2;
use rune::{Color, Cursor, Drag, El, Key, KeyEvent, Phase, PointerButton, el};
use std::collections::BTreeSet;

const SELECTED: u32 = 0xffdb63;
const ACTOR: u32 = 0x65ece8;

pub(super) struct Camera {
    pub viewport: Vec2,
    pub zoom: f32,
    pan: Vec2,
    dpi: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            viewport: Vec2::ONE,
            pan: Vec2::ZERO,
            zoom: 1.,
            dpi: 1.,
        }
    }
}

#[derive(Clone, Copy)]
struct Layout {
    origin: Vec2,
    extent: Vec2,
    pitch: f32,
}

impl Camera {
    pub fn fit(&mut self) {
        self.zoom = 1.;
        self.pan = Vec2::ZERO;
    }
    fn layout(&self, area: &Area) -> Layout {
        let cells = Vec2::new(area.width() as f32, area.height() as f32);
        let pitch = (self.viewport / cells).min_element() * self.zoom;
        let extent = cells * pitch;
        Layout {
            origin: ((self.viewport - extent) * 0.5 + self.pan).round(),
            extent,
            pitch,
        }
    }
    fn constrain(&mut self, area: &Area) {
        let limits = ((self.layout(area).extent - self.viewport) * 0.5).max(Vec2::ZERO);
        self.pan = self.pan.clamp(-limits, limits);
    }
    fn zoom_to(&mut self, area: &Area, point: Vec2, factor: f32) {
        let zoom = (self.zoom * factor).clamp(1., 24.);
        let offset = point - self.viewport * 0.5;
        self.pan = offset + (self.pan - offset) * (zoom / self.zoom);
        self.zoom = zoom;
        self.constrain(area);
    }
    pub fn reveal(&mut self, area: &Area, cell: usize) {
        let layout = self.layout(area);
        let centre = layout.position(area, cell) + layout.pitch * 0.5;
        if centre.min_element() < layout.pitch
            || (self.viewport - centre).min_element() < layout.pitch
        {
            self.pan += self.viewport * 0.5 - centre;
            self.constrain(area);
        }
    }
}

impl Layout {
    fn position(self, area: &Area, cell: usize) -> Vec2 {
        let (x, y) = area.column_row(cell);
        self.origin + Vec2::new(x as f32, y as f32) * self.pitch
    }
    fn hit(self, area: &Area, point: Vec2) -> Option<usize> {
        let local = (point - self.origin) / self.pitch;
        if local.min_element() < 0. {
            return None;
        }
        area.cell(local.x as usize, local.y as usize)
    }
    fn actor(self, area: &Area, point: Vec2, selected: Option<usize>) -> Option<usize> {
        area.actor_list()
            .iter()
            .enumerate()
            .rev()
            .filter_map(|(i, a)| {
                let p = a.placement;
                let position = self.marker(p.x2, p.y2);
                let d = position.distance(point);
                (d <= (self.pitch * 0.48).clamp(5., 18.)).then_some((i, d))
            })
            .min_by(|a, b| {
                a.1.total_cmp(&b.1)
                    .then_with(|| (Some(b.0) == selected).cmp(&(Some(a.0) == selected)))
            })
            .map(|(i, _)| i)
    }
    fn marker(self, x: u16, y: u16) -> Vec2 {
        self.origin + (Vec2::new(x.into(), y.into()) + Vec2::ONE) * (self.pitch * 0.5)
    }
    fn marker_target(self, area: &Area, point: Vec2) -> Option<(u16, u16)> {
        self.hit(area, point)?;
        let p = ((point - self.origin) * (2. / self.pitch) - Vec2::ONE).round();
        let x = (p.x as u16).min((u16::from(area.bundle.width) - 1) * 2);
        let y = (p.y as u16).min((u16::from(area.bundle.height) - 1) * 2);
        Some((x, y))
    }
    fn square(self, area: &Area, cell: usize, color: u32, alpha: f32) -> El {
        let pos = self.position(area, cell).round();
        let size = self.pitch.ceil();
        el().absolute(pos.x, pos.y)
            .size(size, size)
            .fill(Color::srgb(color).alpha(alpha))
            .border(if size > 9. { 2. } else { 1. }, Color::srgb(color))
    }
}

pub(super) enum Gesture {
    Pan(Vec2),
    Paint {
        brush: Brush,
        last: usize,
        cells: BTreeSet<usize>,
    },
    Actor {
        index: usize,
        target: Option<(u16, u16)>,
    },
}

// Pointer events can be several cells apart at low zoom. Interpolate the
// segment in cell coordinates so a fast stroke has no holes.
fn line(area: &Area, from: usize, to: usize, cells: &mut BTreeSet<usize>) {
    let (a, b) = area.column_row(from);
    let (c, d) = area.column_row(to);
    let steps = a.abs_diff(c).max(b.abs_diff(d)).max(1);
    for n in 0..=steps {
        let at = |x: usize, y: usize| (x * (steps - n) + y * n + steps / 2) / steps;
        if let Some(i) = area.cell(at(a, c), at(b, d)) {
            cells.insert(i);
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
#[ignore = "Set BOF3_TREE to an extracted USA disc"]
fn projection_preserves_overlapping_actors_and_fills_strokes() {
    let root = tempfile::tempdir().unwrap();
    let disc = super::document::Disc::read(root.path()).unwrap();
    let doc = disc.load(root.path(), 24).unwrap();
    let area = &doc.area;
    let mut camera = Camera {
        viewport: Vec2::new(860., 614.),
        ..Camera::default()
    };
    let layout = camera.layout(area);
    let p = area.actor_list()[0].placement;
    let marker = layout.marker(p.x2, p.y2);
    assert_eq!(layout.actor(area, marker, Some(0)), Some(0));
    assert_eq!(layout.marker_target(area, marker), Some((p.x2, p.y2)));
    let edge = layout.origin + layout.extent - layout.pitch * 0.1;
    let max = |len: usize| ((len - 1) * 2) as u16;
    assert_eq!(
        layout.marker_target(area, edge),
        Some((max(area.width()), max(area.height())))
    );
    let cell = area.cell(area.width() / 2, area.height() / 2).unwrap();
    let point = layout.position(area, cell) + layout.pitch * 0.5;
    camera.zoom_to(area, point, 2.);
    assert_eq!(camera.layout(area).hit(area, point), Some(cell));

    let (a, b) = (area.cell(2, 2).unwrap(), area.cell(15, 6).unwrap());
    let mut stroke = BTreeSet::new();
    line(area, a, b, &mut stroke);
    assert_eq!(stroke.len(), 14);
    let mut reversed = BTreeSet::new();
    line(area, b, a, &mut reversed);
    assert_eq!(stroke, reversed);
}

impl Field {
    pub(super) fn zoom(&mut self, point: Vec2, factor: f32) {
        if let Some(d) = &self.loaded {
            self.camera.zoom_to(&d.area, point, factor);
            self.cursor = None;
        }
    }

    pub(super) fn pick(&mut self, cell: usize) {
        let Some(doc) = &self.loaded else { return };
        if cell >= doc.area.bundle.cells.len() {
            return;
        }
        self.cell = cell;
        self.exit = None;
        self.camera.reveal(&doc.area, cell);
    }

    pub(super) fn locate_actor(&mut self, index: usize) {
        let Some(doc) = &self.loaded else { return };
        let Some(actor) = doc.area.actor_list().get(index) else {
            return;
        };
        self.actor = index;
        let p = actor.placement;
        if let Some(scene) = p.scene
            && let Some(index) = doc.area.scenes.iter().position(|row| row.id == scene)
        {
            self.scene = index;
        }
        if let Some(cell) = doc.area.cell((p.x2 / 2).into(), (p.y2 / 2).into()) {
            self.pick(cell);
        }
    }

    fn pointer_down(&mut self, point: Vec2, primary: bool) {
        self.commit();
        let Some(doc) = &self.loaded else { return };
        let area = &doc.area;
        let layout = self.camera.layout(area);
        self.gesture = Some(Gesture::Pan(self.camera.pan));
        if !primary {
            return;
        }
        if let Some(brush) = self.brush
            && let Some(i) = layout.hit(area, point)
        {
            self.gesture = Some(Gesture::Paint {
                brush,
                last: i,
                cells: BTreeSet::from([i]),
            });
            return;
        }
        if self.layers.actors
            && self.pane == Pane::Actor
            && let Some(index) = layout.actor(area, point, Some(self.actor))
        {
            self.locate_actor(index);
            self.gesture = Some(Gesture::Actor {
                index,
                target: None,
            });
        }
    }

    fn drag(&mut self, d: &Drag, primary: bool) {
        let point = Vec2::new(d.x, d.y);
        if d.phase == Phase::Down {
            self.pointer_down(point, primary);
            return;
        }
        let Some(doc) = &mut self.loaded else { return };
        let area = &mut doc.area;
        let Some(gesture) = self.gesture.take() else {
            return;
        };
        if d.cancelled() {
            if let Gesture::Pan(offset) = gesture {
                self.camera.pan = offset;
            }
            return;
        }
        let delta = Vec2::new(d.dx, d.dy);
        let moved = delta.length_squared() > 9.;
        let layout = self.camera.layout(area);
        let hit = layout.hit(area, point);
        self.cursor = hit;
        match gesture {
            Gesture::Pan(offset) => {
                if moved {
                    self.camera.pan = offset + delta;
                    self.camera.constrain(area);
                } else if d.phase == Phase::Up && primary {
                    if let Some(cell) = hit {
                        if self.layers.actors
                            && self.pane == Pane::Cell
                            && let Some(i) = layout.actor(area, point, None)
                        {
                            self.pane = Pane::Actor;
                            self.inspecting = true;
                            self.locate_actor(i);
                        } else {
                            self.cell = cell;
                            self.exit = None;
                        }
                    }
                    if d.clicks == 2 {
                        self.zoom(point, 2.);
                    }
                }
                if d.phase == Phase::Move {
                    self.gesture = Some(Gesture::Pan(offset));
                }
            }
            Gesture::Paint {
                brush,
                last,
                mut cells,
            } => {
                let next = hit.unwrap_or(last);
                line(area, last, next, &mut cells);
                if d.phase == Phase::Up {
                    match area.edit_many(cells.into_iter().map(|i| brush.stroke(i))) {
                        Ok(()) => {
                            self.cell = next;
                            self.refresh();
                        }
                        Err(e) => self.fail(e),
                    }
                } else {
                    self.gesture = Some(Gesture::Paint {
                        brush,
                        last: next,
                        cells,
                    });
                }
            }
            Gesture::Actor { index, .. } => {
                let target = layout.marker_target(area, point);
                if d.phase == Phase::Move {
                    self.gesture = Some(Gesture::Actor { index, target });
                } else if moved && let Some((x, y)) = target {
                    self.edit(Edit::ActorPosition(index, x, y));
                    self.locate_actor(index);
                }
            }
        }
    }

    fn key(&mut self, event: &KeyEvent) -> bool {
        let Some(doc) = &self.loaded else {
            return false;
        };
        let step = if event.mods.shift { 10 } else { 1 };
        let (dx, dy) = match &event.key {
            Key::Left => (-step, 0),
            Key::Right => (step, 0),
            Key::Up => (0, -step),
            Key::Down => (0, step),
            Key::Escape => {
                self.brush = None;
                return true;
            }
            Key::Home => {
                self.camera.fit();
                return true;
            }
            Key::Command('z') => {
                self.undo(event.mods.shift);
                return true;
            }
            _ => return false,
        };
        let area = &doc.area;
        let (x, y) = area.column_row(self.cell);
        let x = x.saturating_add_signed(dx).min(area.width() - 1);
        let y = y.saturating_add_signed(dy).min(area.height() - 1);
        if let Some(i) = area.cell(x, y) {
            self.pick(i);
        }
        true
    }

    pub(super) fn canvas(&self, area: &Area) -> El {
        let layout = self.camera.layout(area);
        let mut map = el()
            .key("field.map")
            .focusable(true)
            .label("Field map · Select a cell or drag to pan")
            .cursor(if self.brush.is_some() {
                Cursor::Crosshair
            } else {
                Cursor::Grab
            })
            .w_full()
            .grow(1.)
            .min_h(0.)
            .fill(Color::srgb(BG))
            .clip_rounded(5.)
            .on_layout_tx(|s: &mut Studio, [_, _, w, h], tx| {
                let f = &mut s.field;
                let viewport = Vec2::new(w, h).max(Vec2::ONE);
                if f.camera.viewport != viewport || f.camera.dpi != tx.scale() {
                    f.camera.viewport = viewport;
                    f.camera.dpi = tx.scale();
                    if let Some(doc) = &f.loaded {
                        f.camera.constrain(&doc.area);
                    }
                    tx.wake_after(std::time::Duration::from_millis(1));
                }
            })
            .pointer_buttons([PointerButton::Secondary, PointerButton::Middle])
            .on_drag(|s: &mut Studio, d, tx| {
                if d.phase == Phase::Down {
                    tx.focus("field.map", false);
                }
                s.field.drag(d, tx.button() == PointerButton::Primary);
            })
            .on_wheel(|s: &mut Studio, e, _| {
                s.field.zoom(
                    Vec2::new(e.x, e.y),
                    1.2f32.powf(e.ticks.unwrap_or(e.dy / 40.).clamp(-8., 8.)),
                );
                true
            })
            .on_magnify(|s: &mut Studio, e, _| {
                s.field.zoom(Vec2::new(e.x, e.y), 1. + e.delta);
                true
            })
            .on_key(|s: &mut Studio, e, _| s.field.key(e))
            .on_pointer_move_local(|s: &mut Studio, p, tx| {
                let f = &mut s.field;
                let Some(doc) = &f.loaded else { return };
                let next = f
                    .camera
                    .layout(&doc.area)
                    .hit(&doc.area, Vec2::new(p.x, p.y));
                if next == f.cursor {
                    tx.live_only();
                } else {
                    f.cursor = next;
                }
            })
            .on_hover_change(|s: &mut Studio, hover, _| {
                if !hover {
                    s.field.cursor = None;
                }
            });
        if let Some(pixels) = &self.pixels {
            #[cfg(target_arch = "wasm32")]
            let resized = crate::canvas::raster::surface(
                pixels,
                (layout.extent * self.camera.dpi)
                    .round()
                    .as_uvec2()
                    .to_array(),
                self.camera.dpi,
                true,
            );
            #[cfg(not(target_arch = "wasm32"))]
            let resized: Option<rune::Pixels> = None;
            let display = resized.as_ref().unwrap_or(pixels);
            map = map.child(
                picture(display)
                    .key("field.image")
                    .absolute(layout.origin.x, layout.origin.y)
                    .size(layout.extent.x, layout.extent.y),
            );
        }
        if self.grid && layout.pitch >= 6. {
            let color = Color::BLACK.alpha(0.35);
            for x in 1..area.width() {
                let at = (layout.origin.x + x as f32 * layout.pitch).round();
                if (0.0..self.camera.viewport.x).contains(&at) {
                    map = map.child(
                        el().absolute(at, layout.origin.y)
                            .size(1., layout.extent.y)
                            .fill(color),
                    );
                }
            }
            for y in 1..area.height() {
                let at = (layout.origin.y + y as f32 * layout.pitch).round();
                if (0.0..self.camera.viewport.y).contains(&at) {
                    map = map.child(
                        el().absolute(layout.origin.x, at)
                            .size(layout.extent.x, 1.)
                            .fill(color),
                    );
                }
            }
        }
        if self.pane == Pane::Exit
            && self.layers.exits
            && let Some((_, row)) = self.selected_exit(area)
            && let Some(start) = area.cell(row.x.into(), row.y.into())
        {
            let origin = layout.position(area, start);
            let span = f32::from(row.span) * layout.pitch;
            let (w, h) = if row.vertical {
                (layout.pitch, span)
            } else {
                (span, layout.pitch)
            };
            map = map.child(
                el().key("field.exit.highlight")
                    .absolute(origin.x, origin.y)
                    .size(w, h)
                    .fill(Color::srgb(0xff6857).alpha(0.35))
                    .border(2., Color::srgb(0xffac89)),
            );
        }
        map = map.child(
            layout
                .square(area, self.cell, SELECTED, 0.12)
                .key("field.selection"),
        );
        if let Some(i) = self.cursor
            && i != self.cell
        {
            map = map.child(layout.square(area, i, ACCENT, 0.1).key("field.hover"));
        }
        if let Some(Gesture::Paint { cells, .. }) = &self.gesture {
            for &i in cells.iter().take(512) {
                map = map.child(layout.square(area, i, ACCENT, 0.4));
            }
        }
        if self.pane == Pane::Actor
            && self.layers.actors
            && let Some(a) = area.actor_list().get(self.actor)
        {
            let p = a.placement;
            let (x, y) = match self.gesture {
                Some(Gesture::Actor {
                    target: Some(target),
                    ..
                }) => target,
                _ => (p.x2, p.y2),
            };
            let center = layout.marker(x, y);
            let r = (layout.pitch * 0.6).clamp(6., 21.);
            map = map.child(
                el().key("field.marker")
                    .absolute(center.x - r, center.y - r)
                    .size(r * 2., r * 2.)
                    .radius(r)
                    .border(2., Color::srgb(ACTOR)),
            );
        }
        map
    }

    pub(super) fn tile_scale(&self, area: &Area) -> f32 {
        100. * self.camera.layout(area).pitch / CELL_PIXELS as f32
    }
}
