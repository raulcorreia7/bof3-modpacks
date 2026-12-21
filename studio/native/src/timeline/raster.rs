//! Enhanced has already projected and ordered the indexed triangles. Keep that
//! order and interpolate UV and colour in screen space, without a depth pass.
use super::{Draw, Sequence, Texture, assets::Binding};
use image::RgbaImage;
use psx_render::software::{modulate, psx_mix};
use rune::Pixels;

const BACKDROP: [u8; 4] = [56, 59, 66, 255];

#[derive(Clone, Copy)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Rect {
    fn bounds(vertices: &[[i32; 7]]) -> Self {
        let [x, y, ..] = vertices[0];
        let mut r = Self {
            left: x,
            top: y,
            right: x,
            bottom: y,
        };
        for &[x, y, ..] in &vertices[1..] {
            r.left = r.left.min(x);
            r.top = r.top.min(y);
            r.right = r.right.max(x);
            r.bottom = r.bottom.max(y);
        }
        r
    }

    fn intersect(self, other: Self) -> Option<Self> {
        let r = Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        (r.left < r.right && r.top < r.bottom).then_some(r)
    }

    fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    fn scaled(self, k: i32) -> Self {
        Self {
            left: self.left * k,
            top: self.top * k,
            right: self.right * k,
            bottom: self.bottom * k,
        }
    }

    fn xywh(self) -> [u32; 4] {
        [
            self.left,
            self.top,
            self.right - self.left,
            self.bottom - self.top,
        ]
        .map(|n| n as u32)
    }
}

impl Draw {
    fn bounds(&self) -> Option<Rect> {
        let bounds = if self.points.is_empty() {
            Rect::bounds(&self.vertices)
        } else {
            self.points
                .as_chunks::<7>()
                .0
                .iter()
                .map(|p| {
                    let [left, top] = position(p);
                    Rect {
                        left,
                        top,
                        right: left + 1,
                        bottom: top + 1,
                    }
                })
                .reduce(Rect::union)?
        };
        let Some([left, top, right, bottom]) = self.clip else {
            return Some(bounds);
        };
        bounds.intersect(Rect {
            left,
            top,
            right,
            bottom,
        })
    }
}

/// Restore any commands under a moved or removed translucent primitive.
fn damage(
    old: &[Draw],
    next: &[Draw],
    invalidate: &[usize],
    prev: [bool; 3],
    active: [bool; 3],
) -> Option<Rect> {
    let mut damaged = None;
    for i in 0..old.len().max(next.len()) {
        let (a, b) = (
            old.get(i).filter(|d| prev[d.layer as usize]),
            next.get(i).filter(|d| active[d.layer as usize]),
        );
        if a == b
            && !b
                .and_then(|d| d.texture)
                .is_some_and(|t| invalidate.contains(&t))
        {
            continue;
        }
        for r in [a, b].into_iter().flatten().filter_map(Draw::bounds) {
            damaged = Some(damaged.map_or(r, |previous: Rect| previous.union(r)));
        }
    }
    damaged
}

pub(super) struct Layer {
    pub pixels: Pixels,
    rgba: RgbaImage,
    scale: i32,
    last: Option<usize>,
    invalidate: Vec<usize>,
    active: [bool; 3],
}

impl Layer {
    pub fn new(stream: &Sequence, scale: u32) -> Self {
        let (w, h) = (stream.width * scale, stream.height * scale);
        let rgba = RgbaImage::from_pixel(w, h, image::Rgba(BACKDROP));
        Self {
            pixels: Pixels::from_rgba(w, h, rgba.as_raw().clone()),
            rgba,
            scale: scale as i32,
            last: None,
            invalidate: Vec::new(),
            active: [true; 3],
        }
    }

    pub fn invalidate(&mut self, texture: usize) {
        self.invalidate.push(texture);
    }

    pub fn render(
        &mut self,
        stream: &Sequence,
        index: usize,
        bindings: &[Option<Binding>],
        active: [bool; 3],
    ) -> bool {
        if self.last == Some(index) && self.invalidate.is_empty() && self.active == active {
            return false;
        }
        let old = self.last.map_or(&[][..], |i| stream.frames[i].as_slice());
        let next = &stream.frames[index];
        let screen = Rect {
            left: 0,
            top: 0,
            right: stream.width as i32,
            bottom: stream.height as i32,
        };
        let dirty = damage(old, next, &self.invalidate, self.active, active)
            .and_then(|r| r.intersect(screen));
        self.invalidate.clear();
        self.active = active;
        self.last = Some(index);
        let Some(dirty) = dirty else { return false };
        let area = dirty.scaled(self.scale);
        let (width, height) = self.rgba.dimensions();
        let pixels = self.rgba.as_mut().as_chunks_mut::<4>().0;
        for row in pixels
            .chunks_exact_mut(width as usize)
            .take(area.bottom as usize)
            .skip(area.top as usize)
        {
            row[area.left as usize..area.right as usize].fill(BACKDROP);
        }
        for draw in next.iter().filter(|d| active[d.layer as usize]) {
            let Some(rect) = draw.bounds().and_then(|r| dirty.intersect(r)) else {
                continue;
            };
            let source = draw.texture.and_then(|i| {
                let binding = bindings[i].as_ref()?;
                let image = if self.scale == 1 {
                    &binding.legacy
                } else {
                    binding.current()
                };
                Some(Sampler::new(&stream.textures[i], image, draw.sprite))
            });
            if draw.texture.is_some() && source.is_none() {
                continue;
            }
            let mut paint = Paint {
                mode: draw.mode,
                source,
                width: width as usize,
                pixels,
                scale: self.scale,
            };
            if !draw.points.is_empty() {
                paint.points(&draw.points, rect);
            }
            for tri in draw.indices.as_chunks::<3>().0 {
                paint.triangle(tri.map(|i| draw.vertices[i]), rect);
            }
        }
        self.pixels
            .update_rects(width, height, self.rgba.as_raw(), &[area.xywh()]);
        true
    }
}

struct Sampler<'a> {
    texels: &'a [[u8; 4]],
    width: usize,
    height: usize,
    scale: usize,
    bias: f64,
}

impl<'a> Sampler<'a> {
    fn new(info: &'a Texture, image: &'a RgbaImage, sprite: bool) -> Self {
        let (width, height) = image.dimensions();
        Self {
            texels: image.as_raw().as_chunks::<4>().0,
            width: width as usize,
            height: height as usize,
            scale: (width / info.width) as usize,
            bias: if sprite { 0. } else { 0.5 },
        }
    }

    #[inline]
    fn sample(&self, uv: [f64; 2], shade: [u8; 3]) -> Option<([u8; 3], bool)> {
        let [x, y] = uv.map(|v| ((v + self.bias) * self.scale as f64) as usize);
        let (x, y) = (x.min(self.width - 1), y.min(self.height - 1));
        let c = self.texels[y * self.width + x];
        let front = match (c[3], shade) {
            (0, _) => return None,
            (_, [128, 128, 128]) => [c[0], c[1], c[2]],
            _ => std::array::from_fn(|j| modulate(c[j], shade[j])),
        };
        Some((front, c[3] == 128))
    }
}

struct Paint<'a> {
    mode: u8,
    source: Option<Sampler<'a>>,
    width: usize,
    pixels: &'a mut [[u8; 4]],
    scale: i32,
}

type Point = [i64; 2];

fn edge(a: Point, b: Point, p: Point) -> i64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

fn position(p: &[u8; 7]) -> [i32; 2] {
    [
        u16::from_le_bytes([p[0], p[1]]),
        u16::from_le_bytes([p[2], p[3]]),
    ]
    .map(i32::from)
}

#[inline]
fn composite(pixel: &mut [u8; 4], front: [u8; 3], mode: u8) {
    if mode == 2 {
        for i in 0..3 {
            pixel[i] = pixel[i].saturating_add(front[i]);
        }
        return;
    }
    if mode == 0 {
        pixel[..3].copy_from_slice(&front);
        return;
    }
    for i in 0..3 {
        pixel[i] = psx_mix(mode - 1, pixel[i], front[i]);
    }
}

impl Paint<'_> {
    fn points(&mut self, bytes: &[u8], clip: Rect) {
        let scale = self.scale as usize;
        for p in bytes.as_chunks::<7>().0 {
            let [x, y] = position(p);
            if !(clip.left..clip.right).contains(&x) || !(clip.top..clip.bottom).contains(&y) {
                continue;
            }
            let start = (y as usize * self.width + x as usize) * scale;
            for dy in 0..scale {
                let row = &mut self.pixels[start + dy * self.width..][..scale];
                for pixel in row {
                    composite(pixel, [p[4], p[5], p[6]], self.mode);
                }
            }
        }
    }

    fn triangle(&mut self, mut vertices: [[i32; 7]; 3], clip: Rect) {
        let Some(bounds) = Rect::bounds(&vertices).intersect(clip) else {
            return;
        };
        let rect = bounds.scaled(self.scale);
        // Twice the resolution represents sample centres exactly. A shared
        // diagonal must be covered once, even by additive and subtractive quads.
        let mut pts = vertices.map(|[x, y, ..]| [x, y].map(|n| i64::from(n * self.scale * 2)));
        let area = edge(pts[0], pts[1], pts[2]);
        if area == 0 {
            return;
        }
        if area < 0 {
            pts.swap(1, 2);
            vertices.swap(1, 2);
        }
        let edges = [(pts[1], pts[2]), (pts[2], pts[0]), (pts[0], pts[1])];
        let step = edges.map(|(a, b)| 2 * (a[1] - b[1]));
        let limit = edges.map(|(a, b)| i64::from(b[1] > a[1] || (a[1] == b[1] && b[0] < a[0])));
        let width = (rect.right - rect.left) as usize;
        let plane = Plane {
            vertices,
            step,
            inverse: 1. / area.unsigned_abs() as f64,
        };
        for y in rect.top..rect.bottom {
            let p = [i64::from(2 * rect.left + 1), i64::from(2 * y + 1)];
            let weights = edges.map(|(a, b)| edge(a, b, p));
            let Some(range) = span(width, weights, step, limit) else {
                continue;
            };
            let start = y as usize * self.width + rect.left as usize;
            let row = &mut self.pixels[start + range.start..start + range.end];
            let first = std::array::from_fn(|i| weights[i] + range.start as i64 * step[i]);
            plane.shade(row, self.mode, self.source.as_ref(), first);
        }
    }
}

// Intersect each top-left edge with this scan line. A fan of narrow
// triangles should visit only the covered pixels, not each bounding box.
fn span(
    width: usize,
    weight: [i64; 3],
    step: [i64; 3],
    limit: [i64; 3],
) -> Option<std::ops::Range<usize>> {
    let (mut begin, mut end) = (0, width);
    for i in 0..3 {
        let delta = weight[i] - limit[i];
        let dx = step[i];
        if delta < 0 {
            if dx <= 0 {
                return None;
            }
            begin = begin.max(((-delta + dx - 1) / dx) as usize);
        } else if dx < 0 {
            end = end.min((delta / -dx + 1) as usize);
        }
    }
    (begin < end).then_some(begin..end)
}

struct Plane {
    vertices: [[i32; 7]; 3],
    step: [i64; 3],
    inverse: f64,
}

struct Ramp<const N: usize> {
    value: [i64; N],
    step: [i64; N],
    inverse: f64,
}

impl<const N: usize> Ramp<N> {
    #[inline]
    fn next(&mut self) -> [f64; N] {
        std::array::from_fn(|i| {
            let v = self.value[i];
            self.value[i] += self.step[i];
            v as f64 * self.inverse
        })
    }
}

impl Plane {
    fn ramp<const N: usize>(&self, first: [i64; 3], slots: [usize; N]) -> Ramp<N> {
        let [a, b, c] = &self.vertices;
        let at = |[x, y, z]: [i64; 3]| {
            slots.map(|i| x * i64::from(a[i]) + y * i64::from(b[i]) + z * i64::from(c[i]))
        };
        Ramp {
            value: at(first),
            step: at(self.step),
            inverse: self.inverse,
        }
    }

    fn shade(&self, row: &mut [[u8; 4]], mode: u8, source: Option<&Sampler<'_>>, first: [i64; 3]) {
        let mut colour = self.ramp(first, [4, 5, 6]);
        let flat = colour.step == [0; 3];
        let initial = colour.value.map(|n| (n as f64 * self.inverse + 0.5) as u8);
        let mut shade = || {
            if flat {
                initial
            } else {
                colour.next().map(|n| (n + 0.5) as u8)
            }
        };
        let Some(source) = source else {
            for pixel in row {
                composite(pixel, shade(), mode);
            }
            return;
        };
        let mut uv = self.ramp(first, [2, 3]);
        for pixel in row {
            if let Some((front, mix)) = source.sample(uv.next(), shade()) {
                composite(pixel, front, if mix { mode } else { 0 });
            }
        }
    }
}
