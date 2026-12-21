use super::{Sequence, Texture};
use crate::storage::{self, Load};
use image::{ImageFormat, ImageReader, RgbaImage};
use std::{
    io::Cursor,
    path::{Path, PathBuf},
};

pub(crate) struct Sheet {
    pub slot: u16,
    pub palette: u16,
    pub depth: u8,
    pub clut: [u16; 2],
    pub upload: [u16; 2],
    pub path: PathBuf,
    pub original: PathBuf,
}

impl Sheet {
    fn offset(&self, texture: &Texture) -> Option<[u32; 2]> {
        if !texture.slots.contains(&self.slot)
            || texture.palette_slot != Some(self.palette)
            || texture.palette() != self.clut
            || !matches!(self.depth, 4 | 8 | 16)
            || self.depth != 4u8.checked_shl(u32::from(texture.bpp))?
        {
            return None;
        }
        let [u, v] = texture.origin.map(i32::from);
        let x = (i32::from(texture.page[0]) - i32::from(self.upload[0])) * 16
            / i32::from(self.depth)
            + u;
        let y = i32::from(texture.page[1]) - i32::from(self.upload[1]) + v;
        Some([x.try_into().ok()?, y.try_into().ok()?])
    }
}

pub(super) struct Binding {
    pub legacy: RgbaImage,
    edition: Option<RgbaImage>,
    pub edited: bool,
}

impl Binding {
    pub fn current(&self) -> &RgbaImage {
        self.edition.as_ref().unwrap_or(&self.legacy)
    }

    pub fn replaced(&self) -> bool {
        self.edition.is_some()
    }
}

fn png(bytes: &[u8], expected: Option<(u32, u32)>) -> Result<RgbaImage, String> {
    let reader = || ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png);
    let size = reader().into_dimensions().map_err(|e| e.to_string())?;
    if size.0 > 4096 || size.1 > 2048 || expected.is_some_and(|s| s != size) {
        return Err(format!("Unexpected {} × {} draw texture", size.0, size.1));
    }
    reader()
        .decode()
        .map(|i| i.into_rgba8())
        .map_err(|e| e.to_string())
}

struct Paths {
    native: PathBuf,
    edition: Option<PathBuf>,
    coverage: Option<PathBuf>,
    edited: bool,
}

impl Texture {
    pub(super) fn has_edits(&self, root: &Path, edition: &str, sheets: &[Sheet]) -> bool {
        if sheets.iter().any(|sheet| sheet.offset(self).is_some()) {
            return true;
        }
        self.paths(root, edition, true).edited
    }

    fn paths(&self, root: &Path, edition: &str, edits: bool) -> Paths {
        let name = format!("{}.png", self.key);
        let native = root.join(&self.source);
        let pack = self.pack.replacen("faithful", edition, 1);
        let folder = root.join("editions").join(edition);
        let render = folder.join("upscaled").join(&pack).join(&name);
        let edited = root.join("edits/desktop").join(edition).join(&pack);
        let local = edited.join(&name);
        let coverage = edited.join("coverage").join(&name);
        let custom = edits && storage::is_file(&local);
        let mask = edits && storage::is_file(&coverage);
        let installed = folder.join("coverage").join(&name);
        Paths {
            native,
            edition: if custom {
                Some(local)
            } else if !pack.is_empty() && storage::is_file(&render) {
                Some(render)
            } else {
                None
            },
            coverage: if mask {
                Some(coverage)
            } else {
                storage::is_file(&installed).then_some(installed)
            },
            edited: custom || mask,
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn preview_paths(
        &self,
        root: &Path,
        edition: &str,
        edits: bool,
        draft: bool,
    ) -> impl Iterator<Item = PathBuf> + use<> {
        let paths = self.paths(root, edition, edits);
        let render = paths.edition.filter(|_| !draft);
        let coverage = paths.coverage.filter(|_| render.is_some());
        std::iter::once(paths.native).chain(render).chain(coverage)
    }

    pub(super) fn load(
        &self,
        root: &Path,
        edition: &str,
        sheets: &[Sheet],
        edits: bool,
        draft: Option<RgbaImage>,
    ) -> Load<Binding> {
        let paths = self.paths(root, edition, edits);
        let size = (self.width, self.height);
        let stp = self.stp.clone();
        let scaled = (size.0 * 4, size.1 * 4);
        let mut files = vec![paths.native];
        let mut layers = Vec::new();
        let has_render = paths.edition.is_some() && draft.is_none();
        let has_mask = paths.coverage.is_some() && has_render;
        if has_render {
            files.extend(paths.edition);
            files.extend(paths.coverage);
        }
        if edits && draft.is_none() {
            for sheet in sheets {
                if let Some(offset) = sheet.offset(self) {
                    layers.push(offset);
                    files.extend([sheet.original.clone(), sheet.path.clone()]);
                }
            }
        }
        Load::batch(files, move |bytes| {
            let mut files = bytes.into_iter();
            let mut read = |size| {
                files
                    .next()
                    .ok_or("Missing draw image")?
                    .map(|data| png(&data, size))
                    .transpose()
            };
            let mut legacy = read(Some(size))?.ok_or("Missing native texture")?;
            let mut edited = paths.edited || draft.is_some();
            let mut edition = draft;
            if has_render {
                edition = read(Some(scaled))?;
                let coverage = if has_mask { read(Some(scaled))? } else { None };
                if let Some(image) = &mut edition {
                    apply_coverage(image, &legacy, coverage.as_ref());
                }
            }
            if edition.as_ref().is_some_and(|i| i.dimensions() != scaled) {
                return Err("The active edit does not match this render key".into());
            }
            for origin in layers {
                let raw = read(None)?.ok_or("Missing effect sheet")?;
                let paint = read(Some(raw.dimensions()))?.ok_or("Missing working copy")?;
                let output = edition.get_or_insert_with(|| {
                    image::imageops::resize(
                        &legacy,
                        scaled.0,
                        scaled.1,
                        image::imageops::FilterType::Nearest,
                    )
                });
                edited |= apply_sheet(output, &raw, &paint, origin);
            }
            store_blend(&mut legacy, &stp, 1);
            if let Some(image) = &mut edition {
                store_blend(image, &stp, 4);
            }
            Ok(Binding {
                legacy,
                edition,
                edited,
            })
        })
    }
}

fn apply_coverage(image: &mut RgbaImage, legacy: &RgbaImage, coverage: Option<&RgbaImage>) {
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        pixel[3] = coverage.map_or_else(|| legacy[(x / 4, y / 4)][3], |mask| mask[(x, y)][0]);
    }
}

// Combine the cutout and the native CLUT high bit once. The sampler reads
// this private byte as hole / STP / opaque in the inner loop.
fn store_blend(image: &mut RgbaImage, stp: &[u8], scale: u32) {
    let width = image.width() / scale;
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let i = ((y / scale) * width + x / scale) as usize;
        pixel[3] = if pixel[3] < 128 {
            0
        } else if stp[i / 8] & (1 << (i % 8)) != 0 {
            128
        } else {
            255
        };
    }
}

/// A sheet is an upload, while a render key is a crop of a texture page.
/// Retain the selected edition wherever the source artist left a texel alone.
fn apply_sheet(
    image: &mut RgbaImage,
    raw: &RgbaImage,
    paint: &RgbaImage,
    [x0, y0]: [u32; 2],
) -> bool {
    let w = (image.width() / 4).min(raw.width().saturating_sub(x0));
    let h = (image.height() / 4).min(raw.height().saturating_sub(y0));
    let mut changed = false;
    for y in 0..h {
        for x in 0..w {
            let source = (x + x0, y + y0);
            let pixel = paint[source];
            if raw[source] == pixel {
                continue;
            }
            changed = true;
            paint_block(image, x, y, pixel);
        }
    }
    changed
}

fn paint_block(image: &mut RgbaImage, x: u32, y: u32, pixel: image::Rgba<u8>) {
    for dy in 0..4 {
        for dx in 0..4 {
            image[(4 * x + dx, 4 * y + dy)] = pixel;
        }
    }
}

impl Sequence {
    pub fn load(root: &Path, path: &Path, id: u16) -> Load<Self> {
        Load::file(root.join("draw-stream").join(path), move |bytes| {
            Self::parse(id, &bytes)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn upload_offset_requires_the_actual_palette_bank() {
        let sheet = Sheet {
            slot: 4,
            palette: 5,
            depth: 8,
            clut: [0, 506],
            upload: [768, 256],
            path: "edited.png".into(),
            original: "source.png".into(),
        };
        let mut texture:Texture=serde_json::from_str(r#"{"key":"1x1-0123456789abcdef","source":"draw-stream/textures/1x1-0123456789abcdef.png","pack":"","width":1,"height":1,"stp":"AQ==","slots":[4],"paletteSlot":5,"bpp":1,"clut":32384,"origin":[64,48],"page":[832,256]}"#).unwrap();
        assert_eq!(sheet.offset(&texture), Some([192, 48]));
        texture.palette_slot = Some(6);
        assert!(sheet.offset(&texture).is_none());
        texture.palette_slot = Some(5);
        texture.clut = 32385;
        assert!(sheet.offset(&texture).is_none());
        texture.clut = 32384;
        texture.slots = vec![7];
        assert!(sheet.offset(&texture).is_none());
    }

    #[test]
    fn changed_texels_only_replace_their_four_by_four_crop() {
        let raw = RgbaImage::from_pixel(3, 3, Rgba([0, 0, 0, 255]));
        let mut edit = raw.clone();
        let mut right = RgbaImage::from_pixel(8, 8, Rgba([65, 50, 45, 255]));
        edit[(0, 0)] = Rgba([255, 0, 0, 255]);
        assert!(!apply_sheet(&mut right, &raw, &edit, [1, 1]));
        edit[(2, 1)] = Rgba([100, 50, 0, 255]);
        assert!(apply_sheet(&mut right, &raw, &edit, [1, 1]));
        for (x, y, pixel) in right.enumerate_pixels() {
            if x >= 4 && y < 4 {
                assert_eq!(pixel, &edit[(2, 1)]);
            } else {
                assert_eq!(pixel, &Rgba([65, 50, 45, 255]));
            }
        }
    }
}
