//! CPU compositor shared by the Rune preview, snapshots and video output.
use super::model::{Layer, Scene, rgb};
use image::RgbaImage;

pub(super) fn background(scene: &Scene) -> RgbaImage {
    let [w, h] = scene.size();
    RgbaImage::from_pixel(
        w,
        h,
        image::Rgba(rgb(&scene.color).unwrap_or([0, 0, 0, 255])),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Layout {
    Fit,
    Texture(bool),
    Sprite {
        size: [u32; 2],
        offset: [u32; 2],
        original: bool,
    },
}

impl Layout {
    fn dimensions(self, source: [f32; 2], dest: [f32; 2]) -> [f32; 4] {
        let [w, h] = source;
        let scale = match self {
            Self::Fit => (dest[0] / w).min(dest[1] / h),
            Self::Texture(original) => {
                if original {
                    4.
                } else {
                    1.
                }
            }
            Self::Sprite {
                size,
                offset,
                original,
            } => {
                let [sw, sh] = size.map(|v| v as f32);
                if original {
                    return [-sw / 2., -sh / 2., sw, sh];
                }
                return [offset[0] as f32 - sw / 2., offset[1] as f32 - sh / 2., w, h];
            }
        };
        [-w * scale / 2., -h * scale / 2., w * scale, h * scale]
    }
}

fn composite(dst: &mut [u8], src: &[u8], gain: u32, mode: &str) {
    if src[3] == 0 {
        return;
    }
    let alpha = (u32::from(src[3]) * gain + 127) / 255;
    if alpha == 255 && mode == "source-over" {
        dst.copy_from_slice(src);
        return;
    }
    for i in 0..3 {
        let s = u32::from(src[i]);
        let d = u32::from(dst[i]);
        let v = match mode {
            "lighter" => {
                dst[i] = (d + (s * alpha + 127) / 255).min(255) as u8;
                continue;
            }
            "multiply" => (s * d + 127) / 255,
            "screen" => 255 - ((255 - s) * (255 - d) + 127) / 255,
            "overlay" if d < 128 => (2 * s * d + 127) / 255,
            "overlay" => 255 - (2 * (255 - s) * (255 - d) + 127) / 255,
            "difference" => s.abs_diff(d),
            _ => s,
        };
        dst[i] = ((d * (255 - alpha) + v * alpha + 127) / 255) as u8;
    }
}

fn bilinear(pixels: &[u8], width: usize, height: usize, u: f32, v: f32) -> [u8; 4] {
    let x = (u - 0.5).clamp(0., (width - 1) as f32);
    let y = (v - 0.5).clamp(0., (height - 1) as f32);
    let (a, b) = (x.fract(), y.fract());
    let (i, j) = (x as usize, y as usize);
    let mut total = [0f32; 4];
    for (row, wy) in [(j, 1. - b), ((j + 1).min(height - 1), b)] {
        for (col, wx) in [(i, 1. - a), ((i + 1).min(width - 1), a)] {
            let k = (row * width + col) * 4;
            let alpha = f32::from(pixels[k + 3]) * wx * wy;
            for c in 0..3 {
                total[c] += f32::from(pixels[k + c]) * alpha;
            }
            total[3] += alpha;
        }
    }
    let alpha = total[3];
    if alpha > 0. {
        for c in &mut total[..3] {
            *c /= alpha;
        }
    }
    total.map(|v| v.round() as u8)
}

pub(super) struct Surface<'a> {
    pub data: &'a [u8],
    pub width: u32,
    pub height: u32,
    pub layout: Layout,
}

// Most spell clips cover the canvas at an integer scale. Expand each row once
// and copy it vertically instead of transforming every output pixel.
fn opaque_frame(dest: &mut RgbaImage, source: &Surface<'_>, min_x: u32, max_x: u32) -> bool {
    let scale = dest.width() / source.width;
    if scale == 0
        || source.width * scale != dest.width()
        || source.height.checked_mul(scale) != Some(dest.height())
    {
        return false;
    }
    let pixels = source.data.as_chunks::<4>().0;
    if pixels.iter().any(|p| p[3] != 255) {
        return false;
    }
    let scale = scale as usize;
    let stride = dest.width() as usize;
    let output = dest.as_mut().as_chunks_mut::<4>().0;
    for (row, block) in pixels
        .chunks_exact(source.width as usize)
        .zip(output.chunks_exact_mut(stride * scale))
    {
        let span = min_x as usize..max_x as usize;
        if scale == 1 {
            block[span.clone()].copy_from_slice(&row[span]);
            continue;
        }
        for x in span.clone() {
            block[x] = row[x / scale];
        }
        for i in 1..scale {
            block.copy_within(span.clone(), i * stride + span.start);
        }
    }
    true
}

pub(super) fn draw(
    dest: &mut RgbaImage,
    scene: &Scene,
    l: &Layer,
    source: Surface<'_>,
    left: bool,
) {
    let [width, height] = scene.size();
    let (w, h) = (source.width, source.height);
    if w == 0 || h == 0 || source.data.len() != w as usize * h as usize * 4 {
        return;
    }
    let gain = u32::from(l.alpha(scene.time, scene.duration));
    if gain == 0 {
        return;
    }
    let split = (width as f64 * scene.split / 100.).round() as u32;
    let (min_x, max_x) = match (scene.view.as_str(), left) {
        ("split", true) => (0, split),
        ("split", false) => (split, width),
        _ => (0, width),
    };
    if min_x == max_x {
        return;
    }
    if gain == 255
        && !scene.smooth
        && source.layout == Layout::Fit
        && l.blend == "source-over"
        && l.x == 0.
        && l.y == 0.
        && l.angle == 0.
        && l.scale == 100.
        && !l.flip
        && !l.mirror
        && opaque_frame(dest, &source, min_x, max_x)
    {
        return;
    }
    let [dx, dy, dw, dh] = source
        .layout
        .dimensions([w as f32, h as f32], [width as f32, height as f32]);
    let (s, c) = (l.angle as f32).to_radians().sin_cos();
    let sx = l.scale as f32 / if l.flip { -100. } else { 100. };
    let sy = l.scale as f32 / if l.mirror { -100. } else { 100. };
    let (cx, cy) = (
        width as f32 * 0.5 + l.x as f32,
        height as f32 * 0.5 + l.y as f32,
    );
    let mut x0 = max_x;
    let mut x1 = min_x;
    let mut y0 = height;
    let mut y1 = 0;
    for u in [dx * sx, (dx + dw) * sx] {
        for v in [dy * sy, (dy + dh) * sy] {
            let x = cx + c * u - s * v;
            let y = cy + s * u + c * v;
            x0 = x0.min(x.floor() as u32);
            x1 = x1.max(x.ceil() as u32);
            y0 = y0.min(y.floor() as u32);
            y1 = y1.max(y.ceil() as u32);
        }
    }
    let ax = c / sx * w as f32 / dw;
    let ay = -s / sy * h as f32 / dh;
    let dst = dest.as_mut();
    for y in y0..y1.min(height) {
        let ry = y as f32 + 0.5 - cy;
        let du = (s * ry / sx - dx) * w as f32 / dw;
        let dv = (c * ry / sy - dy) * h as f32 / dh;
        for x in x0.max(min_x)..x1.min(max_x) {
            let rx = x as f32 + 0.5 - cx;
            let u = ax * rx + du;
            let v = ay * rx + dv;
            if u < 0. || v < 0. || u >= w as f32 || v >= h as f32 {
                continue;
            }
            let out = ((y * width + x) * 4) as usize;
            let p = &mut dst[out..out + 4];
            if scene.smooth {
                let sample = bilinear(source.data, w as usize, h as usize, u, v);
                composite(p, &sample, gain, &l.blend);
            } else {
                let start = (v as usize * w as usize + u as usize) * 4;
                composite(p, &source.data[start..start + 4], gain, &l.blend);
            }
        }
    }
}
