use super::{Document, Form, Preview, fmt};
use fmt::vram::{self, TextureImport};
use image::{ImageFormat, ImageReader};
use std::io::Cursor;

impl Document {
    pub(super) fn textures(&mut self) -> Vec<Form> {
        let entries = self.source.entries();
        let data = (0..entries.len())
            .map(|i| self.source.raw(i))
            .collect::<Result<Vec<_>, _>>();
        if let Ok(payloads) = data {
            // Keep the disc's row as the comparison reference, even while
            // the user is changing the palette entry.
            self.rows = fmt::joins::joined_rows(self.source.path(), entries, &payloads)
                .remove(&self.slot)
                .unwrap_or_default();
            if self.rows.is_empty() {
                self.rows = self.suggested_palettes(&payloads);
                self.suggested = !self.rows.is_empty();
            }
        }
        let mut forms: Vec<_> = (0..self.rows.len()).map(Form::Indexed).collect();
        forms.push(Form::Words);
        forms
    }

    fn suggested_palettes(&self, payloads: &[&[u8]]) -> Vec<vram::RowUse> {
        use bof3_emi::{
            replay::{Vram, Writer},
            texture::suggest,
        };
        let entries = self.source.entries();
        let Ok(grid) = vram::texture_words(entries[self.slot].ram_ptr, payloads[self.slot]) else {
            return vec![];
        };
        if grid.words.iter().all(|w| *w == 0) {
            return vec![];
        }
        let source = self.source.path();
        let mut scene = Vram::new();
        for (i, format) in self.formats.iter().enumerate() {
            if *format == fmt::Format::ClutBlock
                && let Ok(block) = fmt::clut::clut_block(entries[i].ram_ptr, payloads[i])
            {
                scene.load_palette(entries[i].ram_ptr, &block.words, Writer::entry(source, i));
            }
        }
        scene.upload_palette();
        // Keep interactive ranking bounded on large sheets. Every selected
        // row still maps the entire original upload for viewing and export.
        let stride = grid.height.div_ceil(48).max(1);
        let sample: Vec<_> = grid
            .words
            .chunks_exact(grid.width)
            .step_by(stride)
            .flatten()
            .copied()
            .collect();
        let hints = suggest::suggest(
            &scene,
            &sample,
            grid.width,
            sample.len() / grid.width,
            source,
        );
        hints
            .cluts
            .into_iter()
            .filter_map(|row| {
                let (_, palette) = row.palette.as_entry()?;
                let words = scene.clut_words(row.clut, row.depth);
                if words.iter().all(|w| *w == 0) {
                    return None;
                }
                Some(vram::RowUse {
                    palette,
                    palette_archive: source.to_string(),
                    clut: row.clut,
                    depth: row.depth,
                    colors: words.iter().map(|w| fmt::clut::color_rgba(*w)).collect(),
                    words,
                    evidence: format!("Local suggestion · {:.2}", row.score),
                })
            })
            .take(8)
            .collect()
    }

    fn image_bytes(&self, form: Form, bytes: &[u8], original: bool) -> Result<Vec<u8>, String> {
        let load = self.source.entries()[self.slot].ram_ptr;
        match form {
            Form::Indexed(i) => {
                let row = &self.rows[i];
                let edited;
                let palette = if original {
                    &row.words
                } else {
                    edited = self.row_words(i)?;
                    &edited
                };
                vram::texture_row_png(load, bytes, row.depth.bits(), palette)
            }
            Form::Words => vram::texture_view_png(load, bytes),
            Form::Swatch => {
                let block = fmt::clut::clut_block(load, bytes).map_err(|e| e.to_string())?;
                let count = block.colors.len() as u32;
                let width = if count.is_multiple_of(16) { 16 } else { count };
                if width == 0 {
                    return Err("Empty palette.".into());
                }
                Ok(psx_formats::gfx::png::rgba_png(
                    width,
                    count / width,
                    block.colors.as_flattened(),
                ))
            }
            _ => return Err("Choose an image.".into()),
        }
        .map_err(|e| e.to_string())
    }

    fn row_words(&self, i: usize) -> Result<Vec<u16>, String> {
        let row = &self.rows[i];
        let load = self.source.entries()[row.palette].ram_ptr;
        let block = bof3_emi::texture::ResidentClutBlock::new(
            self.source.path(),
            row.palette,
            load,
            self.payload(row.palette)?,
        )
        .ok_or("Missing CLUT location.")?;
        block
            .row(row.clut, row.depth)
            .map(<[u16]>::to_vec)
            .ok_or("Palette no longer covers this texture.".into())
    }

    pub(super) fn picture(&self, form: Form, base: &[u8]) -> Result<Preview, String> {
        let bytes = self.image_bytes(form, base, false)?;
        let recolored =
            matches!(form, Form::Indexed(i) if self.draft.contains(self.rows[i].palette));
        let before = if self.draft.contains(self.slot) || recolored {
            Some(self.image_bytes(form, self.source.decoded(self.slot)?, true)?)
        } else {
            None
        };
        let detail = match form {
            Form::Indexed(i) if self.suggested => format!(
                "Suggested palette · entry {}. Check the game colors before replacing.",
                self.rows[i].palette
            ),
            Form::Indexed(i) => format!(
                "Draw palette · entry {}. Keep the indices and palette order when saving.",
                self.rows[i].palette
            ),
            Form::Words => {
                "16-bit VRAM words. Indexed art needs a matching palette to show its game colors."
                    .into()
            }
            _ => "One pixel per color. Half alpha carries the PlayStation blend bit.".into(),
        };
        Preview::png(bytes, before, detail)
    }

    pub(super) fn import_picture(
        &self,
        bytes: &[u8],
        preview: &Preview,
    ) -> Result<Vec<u8>, String> {
        preview.check_size(bytes)?;
        if self.form == Form::Swatch {
            let rgba = image::load_from_memory_with_format(bytes, ImageFormat::Png)
                .map_err(|e| e.to_string())?
                .into_rgba8();
            return Ok(rgba
                .pixels()
                .flat_map(|p| psx_formats::gfx::clut::view_to_word(p.0).to_le_bytes())
                .collect());
        }
        match (self.form, vram::import(bytes).map_err(|e| e.to_string())?) {
            (Form::Words, TextureImport::Words(payload)) => Ok(payload),
            (Form::Indexed(i), TextureImport::Indexed(texture)) => {
                if texture.depth != self.rows[i].depth || texture.palette != self.row_words(i)? {
                    return Err("Keep the original depth and palette order. Edit colors in the matching palette entry.".into());
                }
                Ok(texture.payload)
            }
            _ => Err("Keep the PNG color type of this view.".into()),
        }
    }
}

impl Preview {
    pub(super) fn png(
        bytes: Vec<u8>,
        original: Option<Vec<u8>>,
        detail: String,
    ) -> Result<Self, String> {
        let decode = |png: &[u8]| {
            let rgba = image::load_from_memory_with_format(png, ImageFormat::Png)
                .map_err(|e| e.to_string())?
                .into_rgba8();
            Ok::<_, String>(rune::Pixels::from_rgba(
                rgba.width(),
                rgba.height(),
                rgba.into_raw(),
            ))
        };

        let after = decode(&bytes)?;
        let before = match original {
            Some(original) => decode(&original)?,
            None => after.clone(),
        };
        Ok(Self {
            bytes,
            images: Some([before, after]),
            detail,
            ..Default::default()
        })
    }

    pub(super) fn png_size(bytes: &[u8]) -> Result<(u32, u32), String> {
        ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png)
            .into_dimensions()
            .map_err(|e| e.to_string())
    }

    pub(super) fn check_size(&self, bytes: &[u8]) -> Result<(), String> {
        let (w, h) = Self::png_size(&self.bytes)?;
        if Self::png_size(bytes)? != (w, h) {
            return Err(format!(
                "This entry requires {w} × {h} pixels. Use Textures for HD overrides."
            ));
        }
        Ok(())
    }
}
