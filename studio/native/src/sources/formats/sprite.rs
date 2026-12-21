//! Reuse the game's placement, palette, timing and shared-texel rules. A
//! painted sheet and a timing edit can be applied independently, in either order.
use super::{Document, Form, Preview};
use bof3_formats::sprite::{self, Bounds, Section, SpriteSizes};
use serde_json::Value;

// Real banks can have 25 MP of poses. Keep those sheets opt-in, bound
// malformed input before the codec allocates a canvas, and never crop exports.
const AUTO_PIXELS: usize = 1_500_000;
const MAX_PIXELS: usize = 40_000_000;

fn sheet_size(section: &Section, sizes: &SpriteSizes) -> Option<usize> {
    let (mut rows, mut columns) = (0usize, 1usize);
    let mut bounds: Option<Bounds> = None;
    for (i, animation) in section.animations.iter().enumerate() {
        let Some(image) = section.image_of(i) else {
            continue;
        };
        section.images.get(image)?;
        rows += 1;
        columns = columns.max(animation.frames.len());
        if let Some(b) = sprite::animation_bounds(animation, sizes, false) {
            bounds = Some(bounds.map_or(b, |a| a.union(b)));
        }
    }
    let b = bounds?;
    rows.checked_mul(columns)?
        .checked_mul(b.width())?
        .checked_mul(b.height())
}

impl Document {
    pub(super) fn sprite_choices(&self) -> Vec<Form> {
        let mut options = vec![Form::SpriteColors];
        let Some(sizes) = self.sizes else {
            return options;
        };
        let Ok(payload) = self.payload(self.slot) else {
            return options;
        };
        let Ok(sprites) = sprite::decode(payload) else {
            return options;
        };
        let mut auto = false;
        for (s, part) in sprites.sections.iter().enumerate() {
            let Some(pixels) = sheet_size(part, &sizes) else {
                continue;
            };
            for p in 0..part.palettes.len() {
                if options.len() == 1 {
                    auto = pixels <= AUTO_PIXELS;
                }
                options.push(Form::Sheet(s, p));
                options.push(Form::Timing(s, p));
            }
        }
        if auto {
            options.rotate_left(1);
        }
        options
    }

    pub(super) fn sprite_palettes(&self, base: &[u8]) -> Result<Preview, String> {
        let bytes = sprite::export_palettes(base).map_err(|e| e.to_string())?;
        let detail = if self.sizes.is_none() {
            "Import SLUS_004.22 from this disc for the sprite sheet sizes."
        } else if self.options.iter().any(|f| matches!(f, Form::Sheet(..))) {
            "Open a sheet for indexed pixels and Aseprite timing."
        } else {
            "No drawable animation cells were found in this section."
        };
        Ok(Preview {
            bytes,
            detail: detail.into(),
            ..Default::default()
        })
    }

    fn emit(&self, section: usize, palette: usize, bytes: &[u8]) -> Result<sprite::Sheet, String> {
        let sizes = self
            .sizes
            .ok_or("Import SLUS_004.22 from this disc for the sprite sizes.")?;
        let sprites = sprite::decode(bytes).map_err(|e| e.to_string())?;
        let part = sprites
            .sections
            .get(section)
            .ok_or("Missing sprite section.")?;
        let pixels = sheet_size(part, &sizes).ok_or("No drawable cells in this section.")?;
        if pixels > MAX_PIXELS {
            return Err("Sprite sheet exceeds 40 megapixels.".into());
        }
        let name = Form::Sheet(section, palette).filename(self);
        sprite::export_section(part, section, palette, &sizes, &name).map_err(|e| e.to_string())
    }

    pub(super) fn sprite_view(&self, form: Form, bytes: &[u8]) -> Result<Preview, String> {
        let (Form::Sheet(s, p) | Form::Timing(s, p)) = form else {
            return Err("Choose a sprite sheet.".into());
        };
        let sheet = self.emit(s, p, bytes)?;
        if matches!(form, Form::Timing(..)) {
            return Ok(Preview {
                bytes: sheet.json,
                companion: Some(sheet.png),
                ..Default::default()
            });
        }
        let original = if self.draft.contains(self.slot) {
            let original = self.emit(s, p, self.source.decoded(self.slot)?)?.png;
            (original != sheet.png).then_some(original)
        } else {
            None
        };
        let used = sprite::Reader::of(self.source.path())
            .palettes()
            .contains(&p);
        let hint = if used {
            "Game palette"
        } else {
            "Alternate palette"
        };
        let (w, h) = Preview::png_size(&sheet.png)?;
        let motion =
            crate::sources::motion::Motion::open(&sheet.json, &sheet.png, original.as_deref())?;
        Ok(Preview {
            bytes: sheet.png,
            companion: Some(sheet.json),
            motion: Some(motion),
            detail: format!(
                "{w} × {h} · {hint} {p} · Keep the 8-bit indexed PNG and cell positions."
            ),
            ..Default::default()
        })
    }

    pub(super) fn import_sprite(&self, data: &[u8], preview: &Preview) -> Result<Vec<u8>, String> {
        let mate = preview
            .companion
            .as_deref()
            .ok_or("Missing sprite sheet companion.")?;
        let (json, png) = match self.form {
            Form::Sheet(..) => {
                preview.check_size(data)?;
                (mate, data)
            }
            Form::Timing(..) => {
                check_timing(&preview.bytes, data)?;
                (data, mate)
            }
            _ => return Err("Choose a sprite sheet.".into()),
        };
        let sizes = self.sizes.ok_or("Missing sprite cell sizes.")?;
        let sprites = sprite::decode(self.payload(self.slot)?).map_err(|e| e.to_string())?;
        sprite::import(&sprites, &sizes, json, png)
            .and_then(|edited| sprite::encode(&edited))
            .map_err(|e| e.to_string())
    }
}

// The sidecar includes placement coordinates used by the codec. A timing edit
// must match the source frame list and can only change each frame's duration.
fn check_timing(expected: &[u8], imported: &[u8]) -> Result<(), String> {
    let parse = |bytes: &[u8]| serde_json::from_slice::<Value>(bytes).map_err(|e| e.to_string());
    let mut expected = parse(expected)?;
    let actual = parse(imported)?;
    let frames = actual["frames"]
        .as_array()
        .ok_or("Missing Aseprite frames.")?;
    let baseline = expected["frames"]
        .as_array_mut()
        .ok_or("Missing frame list.")?;
    for (before, after) in baseline.iter_mut().zip(frames) {
        before["duration"] = after["duration"].clone();
    }
    if expected != actual {
        return Err(
            "Only duration may change. Keep the original frame order, cells and metadata.".into(),
        );
    }
    Ok(())
}

impl Document {
    pub fn sprite_bundle(&self) -> Result<(String, Vec<u8>), String> {
        use std::io::{Cursor, Write};
        use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};
        let preview = self.preview.as_ref().map_err(Clone::clone)?;
        let mate = preview
            .companion
            .as_ref()
            .ok_or("Select a sprite sheet or timing file.")?;
        let (png, json) = match self.form {
            Form::Sheet(..) => (&preview.bytes, mate),
            Form::Timing(..) => (mate, &preview.bytes),
            _ => return Err("Select a sprite sheet or timing file.".into()),
        };
        let name = self.form.filename(self);
        let (stem, _) = name.rsplit_once('.').ok_or("Missing sprite file name.")?;
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (ext, bytes, method) in [
            ("png", png, CompressionMethod::Stored),
            ("json", json, CompressionMethod::Deflated),
        ] {
            let options = SimpleFileOptions::default()
                .compression_method(method)
                .last_modified_time(zip::DateTime::default());
            zip.start_file(format!("{stem}.{ext}"), options)
                .map_err(|e| e.to_string())?;
            zip.write_all(bytes).map_err(|e| e.to_string())?;
        }
        let bytes = zip.finish().map_err(|e| e.to_string())?.into_inner();
        Ok((format!("{stem}.zip"), bytes))
    }
}
