//! A swatch has enough identity to select and verify its source independently.
use super::document::Sample;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::ops::Deref;

#[derive(Deserialize)]
pub struct Index<T> {
    #[cfg(not(target_arch = "wasm32"))]
    #[serde(default, rename = "sourceSha256")]
    pub source_sha256: String,
    pub editions: BTreeMap<String, String>,
    pub records: Vec<T>,
}

#[derive(Clone, Deserialize, PartialEq, Eq)]
pub struct Header {
    pub id: String,
    pub source: String,
    pub group: String,
    pub character: Option<String>,
    pub section: Option<usize>,
    pub slot: usize,
    pub depth: u8,
    pub matches: usize,
}

impl Header {
    pub fn title(&self) -> String {
        let archive = self
            .source
            .trim_start_matches("BIN/")
            .trim_end_matches(".EMI");
        let mut label = format!("{archive} · {}", self.slot);
        if let Some(section) = self.section {
            label.push_str(&format!(" · S{section}"));
        }
        if let Some(name) = &self.character {
            label.push_str(" · ");
            label.push_str(name);
        }
        label
    }
}

#[derive(Deserialize)]
pub struct Source {
    #[serde(flatten)]
    header: Header,
    pub sha256: String,
    pub words: Vec<u16>,
    pub usage: HashMap<usize, usize>,
    pub samples: Vec<Sample>,
}

impl Source {
    pub(super) fn validate_samples(&self) -> Result<(), String> {
        if self
            .samples
            .iter()
            .any(|sample| !sample.valid(self.words.len()))
        {
            return Err("Sample dimensions or palette indices are out of range.".into());
        }
        Ok(())
    }
}

impl Deref for Source {
    type Target = Header;
    fn deref(&self) -> &Header {
        &self.header
    }
}

#[derive(Deserialize)]
pub struct Swatch {
    #[serde(flatten)]
    header: Header,
    pub detail: String,
    pub size: usize,
}

impl Deref for Swatch {
    type Target = Header;
    fn deref(&self) -> &Header {
        &self.header
    }
}

impl From<&Source> for Swatch {
    fn from(source: &Source) -> Self {
        Self {
            header: source.header.clone(),
            size: source.words.len(),
            detail: String::new(),
        }
    }
}

impl Swatch {
    pub fn resolve(&self, bytes: &[u8]) -> Result<Source, String> {
        if self.detail != format!("{:x}", Sha256::digest(bytes)) {
            return Err("The palette record does not match the catalog.".into());
        }
        let source: Source = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if source.header != self.header || source.words.len() != self.size {
            return Err("Palette identity or slot count changed.".into());
        }
        source.validate_samples()?;
        Ok(source)
    }
}

impl Index<Swatch> {
    pub fn first(self, start: usize, data: &[u8]) -> Result<super::document::Document, String> {
        let source = self.records[start].resolve(data)?;
        super::document::Document::new(self, HashMap::from([(start, source)]), start)
    }

    pub fn start(&self, requested: Option<&str>) -> Result<usize, String> {
        if self.records.is_empty()
            || self
                .records
                .iter()
                .any(|s| s.size == 0 || !s.size.is_multiple_of(16) || !matches!(s.depth, 4 | 8))
        {
            return Err("Invalid palette library".into());
        }
        let find = |id: &str| self.records.iter().position(|s| s.id == id);
        Ok(requested
            .and_then(find)
            .or_else(|| find("etc_first_slot8"))
            .unwrap_or(0))
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let index: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if index.records.iter().any(|row| {
            row.detail.len() != 64
                || !row
                    .detail
                    .bytes()
                    .all(|c| matches!(c,b'0'..=b'9'|b'a'..=b'f'))
        }) {
            return Err("Invalid palette digest".into());
        }
        Ok(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palettes::document::Document;

    fn sample() -> serde_json::Value {
        serde_json::json!({
            "id": "p", "source": "BIN/TEST.EMI", "group": "TEST",
            "slot": 4, "depth": 4, "sha256": "source", "matches": 1,
            "words": vec![0; 16], "usage": {},
            "samples": [{"name": "a", "key": "2x1-color", "offset": 1, "indices": "000e"}]
        })
    }

    #[test]
    fn only_a_matching_palette_record_can_be_opened() {
        let data = sample();
        let bytes = serde_json::to_vec(&data).unwrap();
        let source: Source = serde_json::from_slice(&bytes).unwrap();
        let mut row = Swatch::from(&source);
        row.detail = format!("{:x}", Sha256::digest(&bytes));
        assert!(row.resolve(&bytes).is_ok());
        let mut altered = bytes.clone();
        altered.push(b' ');
        assert!(row.resolve(&altered).is_err());
        row.size += 16;
        assert!(row.resolve(&bytes).is_err());
        row.size -= 16;
        row.header.id = "different".into();
        assert!(row.resolve(&bytes).is_err());
    }

    #[test]
    fn full_and_compact_loaders_reject_corrupt_indexed_previews() {
        for (field, invalid) in [
            ("indices", serde_json::json!("00zz")),
            ("indices", serde_json::json!("000f")),
            ("offset", serde_json::json!(usize::MAX)),
            ("upload", serde_json::json!(16)),
            ("key", serde_json::json!("3x1-short")),
        ] {
            let mut data = sample();
            let source: Source = serde_json::from_value(data.clone()).unwrap();
            let mut row = Swatch::from(&source);
            data["samples"][0][field] = invalid;
            let bytes = serde_json::to_vec(&data).unwrap();
            row.detail = format!("{:x}", Sha256::digest(&bytes));
            assert!(row.resolve(&bytes).is_err(), "{field}");
            let full = serde_json::json!({"editions":{}, "records":[data]});
            assert!(Document::parse(&serde_json::to_vec(&full).unwrap()).is_err());
        }
    }
}
