//! A/B viewer. Both images share the edited pixel grid, including when source art is 1×.
mod motion;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) mod raster;
mod toolbar;
use crate::{Studio, ui};
use glam::Vec2;
use rune::{
    Color, Cursor, El, ImageFilter, Phase, Pixels, PixelsWrap, PointerButton, Shape, canvas, col,
    el, row,
};

pub(crate) type Access = fn(&mut Studio) -> &mut Canvas;
type Commit = fn(&mut Studio, Vec<[u32; 2]>);

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Brush {
    pub color: [u8; 4],
    pub size: u32,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Before,
    #[default]
    Wipe,
    Pair,
    After,
}

#[derive(Clone, Copy)]
struct Frame {
    size: Vec2,
    image: Vec2,
    scale: f32,
    mode: Mode,
    split: f32,
    origin: Vec2,
    pane: Vec2,
}

impl Frame {
    fn pane_at(self, p: Vec2) -> Vec2 {
        if self.mode == Mode::Pair && p.x >= self.pane.x {
            Vec2::new(self.pane.x, 0.)
        } else {
            Vec2::ZERO
        }
    }

    fn pixel(self, p: Vec2) -> Option<[u32; 2]> {
        if self.mode == Mode::Before
            || (self.mode == Mode::Wipe && p.x < self.split)
            || (self.mode == Mode::Pair && p.x < self.pane.x)
            || p.min_element() < 0.
            || !p.cmplt(self.size).all()
        {
            return None;
        }
        let uv = (p - self.pane_at(p) - self.origin) / self.scale;
        (uv.min_element() >= 0. && uv.cmplt(self.image).all()).then(|| uv.as_uvec2().to_array())
    }

    fn divider(self, p: Vec2) -> bool {
        self.mode == Mode::Wipe
            && (p.x - self.split).abs()
                <= if (p.y - self.size.y * 0.5).abs() <= 15. {
                    16.
                } else {
                    6.
                }
    }
}

#[derive(Default)]
struct Stroke {
    points: Vec<[u32; 2]>,
    last: Option<[u32; 2]>,
}

impl Stroke {
    fn add(&mut self, next: Option<[u32; 2]>) {
        let start = self.last;
        self.last = next;
        let Some(end) = next else { return };
        let Some([x, y]) = start else {
            self.points.push(end);
            return;
        };
        let steps = x.abs_diff(end[0]).max(y.abs_diff(end[1]));
        for i in 1..=steps {
            let at = |a: u32, b: u32| {
                (a as f32 + (b as f32 - a as f32) * (i as f32 / steps as f32)).round() as u32
            };
            self.points.push([at(x, end[0]), at(y, end[1])]);
        }
    }

    fn preview(&self, frame: Frame, brush: Brush, left: f32) -> El {
        let [r, g, b, a] = brush.color;
        let color = if a == 0 {
            Color::srgb(ui::DANGER).alpha(0.65)
        } else {
            Color::srgb(u32::from_be_bytes([0, r, g, b])).alpha(f32::from(a) / 255.)
        };
        let size = brush.size.max(1);
        let offset = frame.origin - Vec2::new(if frame.mode == Mode::Pair { 0. } else { left }, 0.);
        let mut shape = Shape::new();
        for &[x, y] in &self.points {
            let p = Vec2::new(x as f32, y as f32);
            let start = (p - (size / 2) as f32).max(Vec2::ZERO);
            let end = (p + size.div_ceil(2) as f32).min(frame.image);
            let pos = offset + start * frame.scale;
            let extent = (end - start) * frame.scale;
            shape = shape.rect([pos.x, pos.y, extent.x, extent.y], color);
        }
        canvas(shape).absolute(0., 0.).w_full().h_full()
    }
}

enum Action {
    Pan(Vec2),
    Wipe { previous: f32, origin: f32 },
    Paint((u64, u64), Brush, Stroke),
}

// Keep the previews in place while Rune moves their clipping edges and handle.
// A drag never rebuilds the surrounding inspectors or resamples an image.
struct Wipe {
    before: rune::Live<[f32; 4]>,
    after: rune::Live<[f32; 4]>,
    inverse: rune::Live<[f32; 2]>,
    handle: rune::Live<[f32; 2]>,
}

impl Default for Wipe {
    fn default() -> Self {
        Self {
            before: rune::Live::new([0.; 4]),
            after: rune::Live::new([0.; 4]),
            inverse: rune::Live::new([0.; 2]),
            handle: rune::Live::new([0.; 2]),
        }
    }
}

impl Wipe {
    fn update(&self, size: Vec2, split: f32) {
        let x = (size.x * split).round().clamp(0., size.x);
        self.before.set([0., 0., x, size.y]);
        self.after.set([x, 0., size.x - x, size.y]);
        self.inverse.set([-x, 0.]);
        self.handle.set([x, 0.]);
    }
}

pub struct Canvas {
    size: Vec2,
    image: Vec2,
    dpi: f32,
    mode: Mode,
    split: f32,
    // None continuously fits on resize. Otherwise units are backing pixels per edited texel.
    zoom: Option<f32>,
    offset: Vec2,
    pan: bool,
    motion: motion::Motion,
    wipe: Wipe,
    action: Option<Action>,
    checker: Pixels,
}

impl Default for Canvas {
    fn default() -> Self {
        Self {
            size: Vec2::ZERO,
            image: Vec2::ZERO,
            dpi: 1.,
            mode: Mode::Wipe,
            split: 0.5,
            zoom: None,
            offset: Vec2::ZERO,
            pan: false,
            motion: motion::Motion::default(),
            wipe: Wipe::default(),
            action: None,
            checker: Pixels::from_rgba(
                2,
                2,
                vec![
                    30, 30, 35, 255, 41, 41, 48, 255, 41, 41, 48, 255, 30, 30, 35, 255,
                ],
            ),
        }
    }
}

impl Canvas {
    pub fn fit(&mut self) {
        self.pan = false;
        self.action = None;
        self.zoom = None;
        self.offset = Vec2::ZERO;
    }

    pub fn stop_motion(&mut self) {
        self.motion.stop();
    }

    pub fn after(&mut self) {
        self.stop_motion();
        self.mode = Mode::After;
        self.pan = false;
        self.action = None;
    }

    fn frame(&self, image: Vec2) -> Frame {
        let size = self.size;
        let pane = Vec2::new(
            if self.mode == Mode::Pair {
                size.x * 0.5
            } else {
                size.x
            },
            size.y,
        );
        let scale = self
            .zoom
            .map(|z| z / self.dpi)
            .unwrap_or_else(|| ((pane - 16.).max(Vec2::ONE) / image).min_element());
        let origin = (((pane - image * scale) * 0.5 + self.offset) * self.dpi).round() / self.dpi;
        Frame {
            size,
            image,
            scale,
            mode: self.mode,
            split: (self.split * size.x).round(),
            origin,
            pane,
        }
    }

    fn zoom_at(&mut self, image: Vec2, pointer: Vec2, factor: f32) {
        if self.action.is_some() || !factor.is_finite() || factor <= 0. {
            return;
        }
        let f = self.frame(image);
        let anchor = pointer - f.pane_at(pointer) - f.pane * 0.5;
        let zoom = (f.scale * self.dpi * factor).clamp(0.001, 4096.);
        self.offset = anchor + (self.offset - anchor) * (zoom / (f.scale * self.dpi));
        self.zoom = Some(zoom);
    }

    fn start(&mut self, f: Frame, p: Vec2, primary: bool, brush: Option<Brush>, id: (u64, u64)) {
        self.motion.stop();
        let handle = f.divider(p);
        self.action =
            if primary && (handle || (f.mode == Mode::Wipe && !self.pan && brush.is_none())) {
                let origin = if handle {
                    self.split
                } else {
                    p.x / f.size.x.max(1.)
                };
                Some(Action::Wipe {
                    previous: self.split,
                    origin,
                })
            } else if self.pan {
                Some(Action::Pan(self.offset))
            } else {
                brush
                    .filter(|_| primary && f.pixel(p).is_some())
                    .map(|brush| Action::Paint(id, brush, Stroke::default()))
            };
    }

    fn update(&mut self, f: Frame, p: Vec2, delta: Vec2, brush: Option<Brush>, id: (u64, u64)) {
        match &mut self.action {
            Some(Action::Pan(start)) => self.offset = *start + delta,
            Some(Action::Wipe { origin, .. }) => {
                self.split = (*origin + delta.x / f.size.x.max(1.)).clamp(0., 1.)
            }
            Some(Action::Paint(target, initial, stroke))
                if *target == id && Some(*initial) == brush =>
            {
                stroke.add(f.pixel(p))
            }
            _ => self.action = None,
        }
    }

    fn finish(&mut self, cancelled: bool) -> Option<Vec<[u32; 2]>> {
        match self.action.take()? {
            Action::Pan(start) if cancelled => self.offset = start,
            Action::Wipe { previous, .. } if cancelled => self.split = previous,
            Action::Paint(_, _, stroke) if !cancelled && !stroke.points.is_empty() => {
                return Some(stroke.points);
            }
            _ => {}
        }
        None
    }

    fn layer(&self, f: Frame, pixels: &Pixels, edited: bool) -> El {
        let (left, right) = match (f.mode, edited) {
            (Mode::Pair, true) => (f.pane.x, f.size.x),
            (Mode::Pair, false) => (0., f.pane.x),
            _ => (0., f.size.x),
        };
        let width = f.image.x * f.scale;
        let height = f.image.y * f.scale;
        let x = f.origin.x;
        let mut layer = el()
            .absolute(left, 0.)
            .size(right - left, f.size.y)
            .clip_x();
        if f.mode == Mode::Wipe {
            layer = layer.live_rect(if edited {
                &self.wipe.after
            } else {
                &self.wipe.before
            });
        }
        #[cfg(target_arch = "wasm32")]
        let prepared = raster::surface(
            pixels,
            [
                (width * self.dpi).round() as u32,
                (height * self.dpi).round() as u32,
            ],
            self.dpi,
            edited,
        );
        #[cfg(not(target_arch = "wasm32"))]
        let prepared: Option<Pixels> = None;
        let tile = || {
            let el = el()
                .absolute(x, f.origin.y)
                .size(width, height)
                .image_filter(ImageFilter::Nearest);
            if f.mode == Mode::Wipe && edited {
                el.live_offset(&self.wipe.inverse)
            } else {
                el
            }
        };
        if let Some(display) = prepared {
            let (w, h) = display.size();
            layer = layer.child(
                tile()
                    .size(w as f32 / self.dpi, h as f32 / self.dpi)
                    .pixels(&display),
            );
        } else {
            if !pixels.is_opaque() {
                layer = layer.child(tile().pixels_wrap(
                    &self.checker,
                    [0., 0., 20., 20.],
                    PixelsWrap::Repeat,
                ));
            }
            layer = layer.child(tile().pixels(pixels));
        }
        if edited
            && let Some(Action::Paint(target, brush, stroke)) = &self.action
            && *target == pixels.signature()
        {
            let preview = stroke.preview(f, *brush, left);
            layer = layer.child(if f.mode == Mode::Wipe {
                preview.live_offset(&self.wipe.inverse)
            } else {
                preview
            });
        }
        layer
    }

    fn divider(&self, f: Frame) -> El {
        let pair = f.mode == Mode::Pair;
        if !pair && self.motion.running() {
            let top = (f.origin.y - 5.).max(0.);
            let bottom = (f.origin.y + f.scale * f.image.y + 5.).min(f.size.y);
            return el()
                .absolute(0., top)
                .size(1., (bottom - top).max(0.))
                .fill(Color::srgb(ui::TEXT))
                .live_offset(&self.wipe.handle);
        }
        let x = if pair { f.pane.x } else { 0. };
        let mut line = el()
            .absolute(x - 1., 0.)
            .size(2., f.size.y)
            .fill(Color::srgb(if pair { ui::BORDER } else { ui::TEXT }));
        if !pair {
            let handle = row()
                .absolute(-15., (f.size.y - 24.) * 0.5)
                .size(32., 24.)
                .radius(12.)
                .fill(Color::srgb(ui::PANEL))
                .border(1., Color::srgb(ui::TEXT))
                .center()
                .child(ui::txt("‹  ›", 15., ui::TEXT));
            line = line.live_offset(&self.wipe.handle).child(handle);
        }
        line
    }

    pub fn view(&self, key: &str, before: &Pixels, after: &Pixels, access: Access) -> El {
        self.editable(key, before, after, access, None, |_, _| {})
    }

    pub fn editable(
        &self,
        key: &str,
        before: &Pixels,
        after: &Pixels,
        access: Access,
        brush: Option<Brush>,
        commit: Commit,
    ) -> El {
        let (w, h) = after.size();
        let image = Vec2::new(w.max(1) as f32, h.max(1) as f32);
        let f = self.frame(image);
        let id = after.signature();
        let cursor = match self.action {
            Some(Action::Pan(_)) => Cursor::Grabbing,
            Some(Action::Wipe { .. }) => Cursor::ResizeEw,
            _ if self.pan => Cursor::Grab,
            _ if brush.is_some() && self.mode != Mode::Before => Cursor::Crosshair,
            _ if f.mode == Mode::Wipe => Cursor::ResizeEw,
            _ => Cursor::Default,
        };
        let mut stage = el()
            .key(format!("{key}.stage"))
            .grow(1.)
            .min_h(0.)
            .w_full()
            .clip_soft(0.)
            .fill(Color::srgb(0x101012))
            .cursor(cursor)
            .focusable(true)
            .label(if self.pan {
                "Pan image"
            } else if self.mode == Mode::Wipe {
                "Wipe comparison"
            } else {
                "Image preview"
            })
            .on_key(move |s: &mut Studio, event: &rune::KeyEvent, tx| {
                let c = access(s);
                if c.mode != Mode::Wipe || c.pan || c.action.is_some() {
                    return false;
                }
                let split = match event.key {
                    rune::Key::Left => c.split - 0.02,
                    rune::Key::Right => c.split + 0.02,
                    rune::Key::Home => 0.,
                    rune::Key::End => 1.,
                    _ => return false,
                };
                c.motion.stop();
                tx.instant();
                c.split = split.clamp(0., 1.);
                c.wipe.update(c.size, c.split);
                true
            })
            // Rune emits layout changes per key. A fresh document needs one measurement
            // even when its viewport is exactly as large as the previous document's.
            .child(
                el().key(format!(
                    "{key}.bounds.{}.{w}x{h}",
                    self.checker.signature().0
                ))
                .absolute(0., 0.)
                .w_full()
                .h_full()
                .on_layout_tx(move |s: &mut Studio, [_, _, width, height], tx| {
                    let c = access(s);
                    c.size = Vec2::new(width, height);
                    c.image = image;
                    c.wipe.update(c.size, c.split);
                    c.dpi = tx.scale().max(0.01);
                }),
            )
            .pointer_buttons([PointerButton::Secondary, PointerButton::Middle])
            .on_drag(move |s: &mut Studio, d, tx| {
                tx.instant();
                let c = access(s);
                let frame = c.frame(image);
                let p = Vec2::new(d.x, d.y);
                if matches!(d.phase, Phase::Down) {
                    c.start(frame, p, tx.button() == PointerButton::Primary, brush, id);
                }
                c.update(frame, p, Vec2::new(d.dx, d.dy), brush, id);
                if matches!(d.phase, Phase::Up) {
                    let points = c.finish(d.cancelled());
                    c.wipe.update(c.size, c.split);
                    if let Some(points) = points {
                        commit(s, points);
                    }
                } else if matches!(c.action, Some(Action::Wipe { .. })) {
                    c.wipe.update(c.size, c.split);
                    if !matches!(d.phase, Phase::Down) {
                        tx.live_only();
                    }
                }
            })
            .on_wheel(move |s: &mut Studio, ev, _| {
                let ticks = ev.ticks.unwrap_or(ev.dy / 40.);
                if !access(s).pan || ticks == 0. || ev.cancelled {
                    return false;
                }
                access(s).zoom_at(
                    image,
                    Vec2::new(ev.x, ev.y),
                    1.2f32.powf(ticks.clamp(-8., 8.)),
                );
                true
            })
            .on_magnify(move |s: &mut Studio, ev, _| {
                if !access(s).pan {
                    return false;
                }
                access(s).zoom_at(image, Vec2::new(ev.x, ev.y), 1. + ev.delta);
                true
            });
        if self.size.min_element() > 0. && w > 0 && h > 0 {
            if self.mode != Mode::After {
                stage = stage.child(self.layer(f, before, false));
            }
            if self.mode != Mode::Before {
                stage = stage.child(self.layer(f, after, true));
            }
            if matches!(self.mode, Mode::Wipe | Mode::Pair) {
                stage = stage.child(self.divider(f));
            }
        }
        col()
            .grow(1.)
            .min_h(0.)
            .min_w(0.)
            .h_full()
            .gap(6.)
            .child(self.controls(key, f, before.size(), access))
            .child(stage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ART: Vec2 = Vec2::new(128., 64.);
    const BRUSH: Option<Brush> = Some(Brush {
        color: [31, 66, 27, 255],
        size: 2,
    });
    const TARGET: (u64, u64) = (100, 1);

    fn viewer(mode: Mode) -> Canvas {
        Canvas {
            size: Vec2::new(528., 272.),
            mode,
            ..Canvas::default()
        }
    }

    #[test]
    fn fit_scales_with_view_and_one_to_one_matches_device_pixels() {
        let mut c = viewer(Mode::After);
        c.dpi = 2.;
        assert_eq!(c.frame(ART).scale, 4.);
        c.zoom = Some(1.);
        assert_eq!(c.frame(ART).scale, 0.5);
        c.size.x *= 2.;
        c.size.y *= 2.;
        assert_eq!(c.frame(ART).scale, 0.5);
        c.offset = Vec2::splat(21.);
        c.fit();
        assert_eq!(c.offset, Vec2::ZERO);
        assert!(c.frame(ART).scale > 8.);
    }

    #[test]
    fn zoom_keeps_pixel_at_pointer_in_either_pane() {
        for mode in [Mode::Wipe, Mode::Pair, Mode::After] {
            for x in [142., 360.] {
                let mut c = viewer(mode);
                let pointer = Vec2::new(x, 95.);
                c.offset = Vec2::new(34., -12.);
                let f = c.frame(ART);
                let texel = (pointer - f.pane_at(pointer) - f.origin) / f.scale;
                c.zoom_at(ART, pointer, 2.);
                let g = c.frame(ART);
                let target = g.origin + texel * g.scale + g.pane_at(pointer);
                assert!((target - pointer).abs().max_element() <= 1.);
            }
        }
    }

    #[test]
    fn only_edited_texels_accept_paint() {
        let mut c = viewer(Mode::Before);
        let point = Vec2::new(308., 168.);
        assert_eq!(c.frame(ART).pixel(point), None);
        c.mode = Mode::Wipe;
        let f = c.frame(ART);
        assert_eq!(f.pixel(point), Some([75, 40]));
        assert_eq!(f.pixel(Vec2::new(242., 167.)), None);
        c.mode = Mode::Pair;
        let f = c.frame(ART);
        let right = f.origin + f.pane_at(point) + Vec2::splat(f.scale * 3.5);
        assert_eq!(f.pixel(right), Some([3, 3]));
        assert_eq!(f.pixel(right - Vec2::new(f.pane.x, 0.)), None);
        c.after();
        let f = c.frame(ART);
        assert_eq!(f.pixel(f.origin), Some([0, 0]));
        assert_eq!(f.pixel(f.origin + ART * f.scale), None);
        assert_eq!(f.pixel(Vec2::ZERO), None);
    }

    #[test]
    fn click_and_drag_move_the_wipe_without_moving_either_image() {
        let mut c = viewer(Mode::default());
        let f = c.frame(ART);
        let point = f.size * 0.25;
        c.start(f, point, true, None, TARGET);
        c.update(f, point, Vec2::ZERO, None, TARGET);
        assert_eq!(c.split, 0.25);
        c.update(f, point * 3., point * 2., None, TARGET);
        assert_eq!(c.split, 0.75);
        assert_eq!(c.offset, Vec2::ZERO);
        c.finish(false);
        c.mode = Mode::Pair;
        let f = c.frame(ART);
        c.start(f, point, true, None, TARGET);
        c.update(f, point * 2., point, None, TARGET);
        assert_eq!(c.offset, Vec2::ZERO);
        assert_eq!(c.split, 0.75);
    }

    #[test]
    fn divider_and_pan_are_reversible() {
        let mut c = viewer(Mode::Wipe);
        let f = c.frame(ART);
        let p = f.size / 2.;
        c.start(f, p, true, BRUSH, TARGET);
        c.update(f, p * 3., p * 2., BRUSH, TARGET);
        assert_eq!(c.split, 1.);
        assert_eq!(c.finish(true), None);
        assert_eq!(c.split, 0.5);
        c.pan = true;
        c.start(f, p, false, BRUSH, TARGET);
        c.update(f, p * 2., p, BRUSH, TARGET);
        assert_eq!(c.offset, p);
        assert_eq!(c.finish(true), None);
        assert_eq!(c.offset, Vec2::ZERO);
    }

    #[test]
    fn paint_commits_once_and_cancels_when_document_changes() {
        let mut c = viewer(Mode::After);
        let f = c.frame(ART);
        let p = f.origin;
        let paint = |c: &mut Canvas| {
            c.start(f, p, true, BRUSH, TARGET);
            c.update(f, p, Vec2::ZERO, BRUSH, TARGET);
            c.update(f, p + Vec2::splat(8.), Vec2::splat(8.), BRUSH, TARGET);
        };
        paint(&mut c);
        assert_eq!(c.finish(false), Some(vec![[0, 0], [1, 1], [2, 2]]));
        assert_eq!(c.finish(false), None);
        paint(&mut c);
        c.update(f, p, Vec2::ZERO, BRUSH, (100, 2));
        assert_eq!(c.finish(false), None);
        paint(&mut c);
        assert_eq!(c.finish(true), None);
    }

    #[test]
    fn paint_does_not_bridge_off_image_excursions() {
        let mut stroke = Stroke::default();
        for p in [Some([5, 4]), Some([5, 4]), Some([3, 4]), None, Some([0, 0])] {
            stroke.add(p);
        }
        assert_eq!(stroke.points, vec![[5, 4], [4, 4], [3, 4], [0, 0]]);
    }
}
