//! Decode just the current stop. Each request owns its result, so leaving a
//! chapter cannot replace a newer frame with a late reply.
use super::tour::Stop;
use crate::storage::Load as Task;
use image::{ImageFormat, ImageReader, RgbaImage, imageops::crop_imm};
use rune::{Pixels, Tx};
use std::{io::Cursor, path::Path, time::Duration};

pub(super) enum Load<T> {
    Idle,
    Pending(Task<T>),
    Ready(T),
    Failed(String),
}

impl<T: Send + 'static> Load<T> {
    pub fn start<const N: usize>(
        &mut self,
        root: &Path,
        names: [String; N],
        decode: impl FnOnce([Vec<u8>; N]) -> Result<T, String> + Send + 'static,
    ) {
        let paths = names.map(|name| root.join(name));
        *self = Self::Pending(Task::batch(paths.into(), move |files| {
            let mut chunks = [const { Vec::new() }; N];
            for (file, chunk) in files.into_iter().zip(&mut chunks) {
                *chunk = file.ok_or("Missing showcase asset")?;
            }
            decode(chunks)
        }));
    }

    pub fn poll(&mut self, tx: &mut Tx) -> bool {
        let Self::Pending(job) = self else {
            return false;
        };
        let Some(result) = job.take() else {
            tx.wake_after(Duration::from_millis(32));
            return false;
        };
        *self = match result {
            Ok(data) => Self::Ready(data),
            Err(error) => Self::Failed(error),
        };
        true
    }
}

impl Load<Frames> {
    pub fn request(&mut self, root: &Path, stop: &'static Stop) {
        if matches!(self, Self::Idle) {
            self.start(root, stop.images(), move |bytes| {
                Frames::decode(stop, bytes)
            });
        }
    }
}

pub(super) struct Frames {
    pub full: [Pixels; 2],
    pub detail: Option<[Pixels; 2]>,
}

fn read_png(bytes: Vec<u8>) -> Result<RgbaImage, String> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    reader
        .decode()
        .map(|i| i.into_rgba8())
        .map_err(|e| e.to_string())
}

fn pixels(image: RgbaImage) -> Pixels {
    Pixels::from_rgba(image.width(), image.height(), image.into_raw())
}

// The original sprite has a full transparent canvas. Published replacements
// retain just the occupied rectangle of the corresponding frame.
fn sprite(image: &RgbaImage) -> Result<RgbaImage, String> {
    let (mut x, mut y) = image.dimensions();
    let (mut right, mut bottom) = (0, 0);
    for (u, v, _) in image.enumerate_pixels().filter(|(_, _, p)| p[3] != 0) {
        x = x.min(u);
        y = y.min(v);
        right = right.max(u + 1);
        bottom = bottom.max(v + 1);
    }
    if x >= right || y >= bottom {
        return Err("The sprite frame is empty.".into());
    }
    Ok(crop_imm(image, x, y, right - x, bottom - y).to_image())
}

impl Frames {
    pub fn decode(stop: &Stop, [a, b]: [Vec<u8>; 2]) -> Result<Self, String> {
        let mut left = read_png(a)?;
        if stop.sprite() {
            left = sprite(&left)?;
        }
        let right = read_png(b)?;
        let (w, h) = left.dimensions();
        let scale = right.width() / w;
        if scale == 0 || (w * scale, h * scale) != right.dimensions() {
            return Err("The captures have incompatible dimensions.".into());
        }
        let detail = stop.focus.map(|[x, y]| {
            // Derive both crops on the original pixel grid, including 1×/4× pairs.
            let span = |n: u32, at: u32| {
                let len = (n / 4).max(1);
                let start = (n * at / 100).saturating_sub(len / 2).min(n - len);
                (start, len)
            };
            let (x, width) = span(w, x);
            let (y, height) = span(h, y);
            [(&left, 1), (&right, scale)]
                .map(|(im, m)| pixels(crop_imm(im, x * m, y * m, width * m, height * m).to_image()))
        });
        Ok(Self {
            full: [pixels(left), pixels(right)],
            detail,
        })
    }
}
