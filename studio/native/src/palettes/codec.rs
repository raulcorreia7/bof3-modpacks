//! Slot-preserving interchange shared by the browser and desktop.
use super::document::{Source, rgb};
use image::{DynamicImage, ImageDecoder, ImageFormat, Rgba, RgbaImage, codecs::png::PngDecoder};
use serde::Deserialize;
use std::io::Cursor;

const FORMAT: &str = "bof3-clut-v1";

pub struct Palette {
    pub id: String,
    pub sha256: String,
    original: Vec<u16>,
}

impl From<&Source> for Palette {
    fn from(source: &Source) -> Self {
        Self {
            id: source.id.clone(),
            sha256: source.sha256.clone(),
            original: source.words.clone(),
        }
    }
}

#[derive(Deserialize)]
struct Export {
    format: String,
    id: String,
    sha256: String,
    words: Vec<u16>,
}

impl Palette {
    pub fn encode(&self, words: &[u16], kind: &str) -> Result<Vec<u8>, String> {
        if words.len() != self.original.len() {
            return Err("Palette size changed".into());
        }
        match kind {
            "json" => serde_json::to_vec(&serde_json::json!({
                "format": FORMAT, "id": self.id, "sha256": self.sha256, "words": words
            }))
            .map_err(|e| e.to_string()),
            "clut" => Ok(words.iter().flat_map(|x| x.to_le_bytes()).collect()),
            "png" => {
                let image = RgbaImage::from_fn(16, (words.len() / 16) as u32, |x, y| {
                    let word = words[(16 * y + x) as usize];
                    let [r, g, b] = rgb(word);
                    Rgba([r, g, b, if word == 0 { 0 } else { 255 }])
                });
                let mut out = Cursor::new(Vec::new());
                image
                    .write_to(&mut out, ImageFormat::Png)
                    .map_err(|e| e.to_string())?;
                Ok(out.into_inner())
            }
            "gpl" | "pal" => {
                let mut text = if kind == "gpl" {
                    format!("GIMP Palette\nName: {}\nColumns: 16\n#\n", self.id)
                } else {
                    format!("JASC-PAL\r\n0100\r\n{}\r\n", words.len())
                };
                for (i, &word) in words.iter().enumerate() {
                    let [r, g, b] = rgb(word);
                    if kind == "gpl" {
                        text.push_str(&format!("{r} {g} {b}\tIndex {i:04}\n"));
                    } else {
                        text.push_str(&format!("{r} {g} {b}\r\n"));
                    }
                }
                Ok(text.into_bytes())
            }
            _ => Err("Choose JSON, CLUT, PNG, GPL or PAL".into()),
        }
    }

    pub fn decode(&self, raw: &[u8], kind: &str) -> Result<Vec<u16>, String> {
        let size = self.original.len();
        let words = match kind {
            "json" => {
                let data: Export = serde_json::from_slice(raw).map_err(|e| e.to_string())?;
                if data.format != FORMAT || data.id != self.id || data.sha256 != self.sha256 {
                    return Err("JSON source or palette identity does not match".into());
                }
                data.words
            }
            "clut" => {
                if raw.len() != 2 * size {
                    return Err(format!(
                        "Expected {} bytes of little-endian CLUT data",
                        size * 2
                    ));
                }
                raw.as_chunks::<2>()
                    .0
                    .iter()
                    .copied()
                    .map(u16::from_le_bytes)
                    .collect()
            }
            "png" => {
                let decoder = PngDecoder::new(Cursor::new(raw)).map_err(|e| e.to_string())?;
                if decoder.dimensions() != (16, (size / 16) as u32)
                    || decoder.is_apng().map_err(|e| e.to_string())?
                {
                    return Err(format!("Expected a single 16 × {} swatch PNG", size / 16));
                }
                let image = DynamicImage::from_decoder(decoder)
                    .map_err(|e| e.to_string())?
                    .into_rgba8();
                self.original
                    .iter()
                    .zip(image.pixels())
                    .map(|(&old, p)| {
                        let [r, g, b, a] = p.0;
                        recolor(old, [r, g, b], Some(a))
                    })
                    .collect()
            }
            "gpl" | "pal" => self.text(raw, kind)?,
            _ => return Err("Choose JSON, CLUT, PNG, GPL or PAL".into()),
        };
        if words.len() != size {
            return Err(format!("Expected {size} swatches"));
        }
        Ok(words)
    }

    fn text(&self, raw: &[u8], kind: &str) -> Result<Vec<u16>, String> {
        let text = std::str::from_utf8(raw).map_err(|e| e.to_string())?;
        let mut lines = text
            .trim_start_matches('\u{feff}')
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty());
        match (kind, lines.next()) {
            ("gpl", Some("GIMP Palette")) => {}
            ("pal", Some("JASC-PAL"))
                if lines.next() == Some("0100")
                    && lines.next().and_then(|n| n.parse().ok()) == Some(self.original.len()) => {}
            _ => return Err("Expected GIMP GPL or JASC-PAL 0100".into()),
        }
        let rows = lines.filter(|line| {
            kind != "gpl"
                || !["Name:", "Columns:", "#"]
                    .iter()
                    .any(|s| line.starts_with(s))
        });
        rows.enumerate()
            .map(|(i, row)| {
                let &old = self.original.get(i).ok_or("Too many swatches")?;
                let mut cells = row.split_whitespace();
                let mut channel = || {
                    cells
                        .next()
                        .and_then(|v| v.parse::<u8>().ok())
                        .ok_or_else(|| format!("Invalid RGB at slot {i}"))
                };
                Ok(recolor(old, [channel()?, channel()?, channel()?], None))
            })
            .collect()
    }
}

// RGB-only editors cannot distinguish transparent zero from STP black.
fn recolor(old: u16, [r, g, b]: [u8; 3], alpha: Option<u8>) -> u16 {
    let rgb = u16::from(r >> 3) | (u16::from(g >> 3) << 5) | (u16::from(b >> 3) << 10);
    if alpha == Some(0) || (rgb == 0 && alpha.is_none() && old == 0) {
        0
    } else if rgb == 0 {
        0x8000
    } else {
        old & 0x8000 | rgb
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_words_and_indices_survive_unmodified_round_trips() {
        let p = Palette {
            id: "test".into(),
            sha256: "hash".into(),
            original: (0..=u16::MAX).collect(),
        };
        for (kind, _) in super::super::files::FORMATS {
            let bytes = p.encode(&p.original, kind).unwrap();
            assert_eq!(p.decode(&bytes, kind).unwrap(), p.original);
        }
    }
    #[test]
    fn reject_mismatched_imports_and_report_lossy_flags() {
        let mut p = Palette {
            id: "test".into(),
            sha256: "hash".into(),
            original: vec![0; 16],
        };
        let changed = [0x8000; 16];
        let json = p.encode(&changed, "json").unwrap();
        assert_eq!(p.decode(&json, "json").unwrap(), changed);
        p.sha256.clear();
        assert!(p.decode(&json, "json").is_err());
        assert!(p.decode(&[0; 31], "clut").is_err());
        assert!(p.decode(b"JASC-PAL\n0100\n16\n255 255 256", "pal").is_err());
        for kind in ["pal", "gpl"] {
            assert_eq!(
                p.decode(&p.encode(&changed, kind).unwrap(), kind).unwrap(),
                p.original
            );
        }
        assert_eq!(
            p.decode(&p.encode(&changed, "png").unwrap(), "png")
                .unwrap(),
            changed
        );
    }
}
