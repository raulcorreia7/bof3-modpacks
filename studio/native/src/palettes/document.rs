//! Slot indices, rather than RGB values, identify colors throughout a session.
use rune::Pixels;
use serde::Deserialize;
use std::collections::HashMap;

pub use super::catalog::{Index, Source, Swatch};

#[derive(Deserialize)]
pub struct Sample {
    pub name: String,
    pub key: String,
    pub offset: usize,
    #[serde(deserialize_with = "hex::serde::deserialize")]
    pub indices: Vec<u8>,
    #[serde(default)]
    pub upload: usize,
}

impl Sample {
    fn dimensions(&self) -> Option<(u32, u32)> {
        let (w, h) = self.key.split_once('-')?.0.split_once('x')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    }

    pub(super) fn valid(&self, size: usize) -> bool {
        let Some((w, h)) = self.dimensions() else {
            return false;
        };
        let Some(remaining) = size.checked_sub(self.offset) else {
            return false;
        };
        !self.indices.is_empty()
            && (w as usize).checked_mul(h as usize) == Some(self.indices.len())
            && self.upload <= remaining
            && self.indices.iter().all(|&v| usize::from(v) < remaining)
    }

    pub fn label(&self) -> String {
        format!("{} · {}", self.name, self.key)
    }

    fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.indices.iter().map(|&n| self.offset + usize::from(n))
    }

    fn contains(&self, index: usize) -> bool {
        index
            .checked_sub(self.offset)
            .and_then(|i| u8::try_from(i).ok())
            .is_some_and(|i| self.indices.contains(&i))
    }
}

pub fn rgb(n: u16) -> [u8; 3] {
    [0, 5, 10].map(|shift| {
        let v = ((n >> shift) & 31) as u8;
        v << 3 | v >> 2
    })
}

pub fn hex(n: u16) -> u32 {
    let [r, g, b] = rgb(n);
    u32::from_be_bytes([0, r, g, b])
}

pub fn from_hex(text: &str, old: u16) -> Option<u16> {
    let s = text.trim().trim_start_matches('#');
    if s.len() != 6 || !s.is_ascii() {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    let [_, r, g, b] = v.to_be_bytes();
    let result = (r as u16 >> 3) | ((g as u16 >> 3) << 5) | ((b as u16 >> 3) << 10);
    Some(if result == 0 {
        0x8000
    } else {
        result | (old & 0x8000)
    })
}

#[derive(Default)]
pub struct History {
    pub words: Vec<u16>,
    pub saved: Option<Vec<u16>>,
    pub undo: Vec<Vec<u16>>,
    pub redo: Vec<Vec<u16>>,
}

impl History {
    pub fn commit(&mut self, words: Vec<u16>) {
        if self.words == words || self.words.len() != words.len() {
            return;
        }
        self.undo.push(std::mem::replace(&mut self.words, words));
        if self.undo.len() > 64 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
}

pub struct Document {
    pub index: Index<Swatch>,
    pub loaded: HashMap<usize, Source>,
    pub selected: usize,
    drafts: HashMap<usize, History>,
    pub slot: usize,
    pub depth: u8,
    pub sample: Option<usize>,
    pub text: String,
    pub group: String,
}

impl Document {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let full: Index<Source> = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        for source in &full.records {
            source.validate_samples()?;
        }
        let index = Index {
            #[cfg(not(target_arch = "wasm32"))]
            source_sha256: full.source_sha256,
            editions: full.editions,
            records: full.records.iter().map(Swatch::from).collect(),
        };
        let start = index.start(None)?;
        Self::new(index, full.records.into_iter().enumerate().collect(), start)
    }

    pub(super) fn new(
        index: Index<Swatch>,
        loaded: HashMap<usize, Source>,
        start: usize,
    ) -> Result<Self, String> {
        if !loaded.contains_key(&start) {
            return Err("Missing initial palette".into());
        }
        let mut d = Self {
            index,
            loaded,
            selected: 0,
            drafts: HashMap::new(),
            slot: 0,
            depth: 4,
            sample: None,
            text: String::new(),
            group: String::new(),
        };
        d.select(start);
        Ok(d)
    }

    pub fn dirty(&self) -> bool {
        self.drafts.iter().any(|(i, h)| {
            let saved = h.saved.as_ref().unwrap_or(&self.loaded[i].words);
            &h.words != saved
        })
    }

    pub fn source(&self) -> &Source {
        &self.loaded[&self.selected]
    }
    pub fn history(&self) -> &History {
        &self.drafts[&self.selected]
    }
    pub fn history_mut(&mut self, i: usize) -> &mut History {
        self.drafts.entry(i).or_insert_with(|| History {
            words: self.loaded[&i].words.clone(),
            ..Default::default()
        })
    }
    pub fn word(&self) -> u16 {
        self.history().words[self.slot]
    }
    pub fn size(&self) -> usize {
        1 << self.depth
    }
    pub fn base(&self) -> usize {
        self.slot / self.size() * self.size()
    }
    pub fn visible(&self) -> impl Iterator<Item = (usize, &Swatch)> {
        self.index.records.iter().enumerate().filter(|(_, r)| {
            self.group.is_empty()
                || self.group == r.group
                || self.group == "mapped" && r.matches > 0
        })
    }
    pub fn select(&mut self, i: usize) {
        self.selected = i;
        self.slot = 0;
        self.history_mut(i);
        self.depth = self.source().depth;
        self.sample = None;
        self.preview(if self.source().samples.is_empty() {
            None
        } else {
            Some(0)
        });
    }
    pub fn preview(&mut self, sample: Option<usize>) {
        self.sample = sample;
        self.slot = sample
            .and_then(|i| {
                self.source().samples[i]
                    .indices()
                    .find(|&n| self.source().words.get(n).is_some_and(|&n| n != 0))
            })
            .unwrap_or_else(|| self.base().min(self.source().words.len() - 1));
        self.refresh();
    }
    pub fn inspect(&mut self, slot: usize) {
        self.slot = slot.min(self.source().words.len() - 1);
        if !self
            .sample
            .is_some_and(|i| self.source().samples[i].contains(self.slot))
        {
            self.sample = self
                .source()
                .samples
                .iter()
                .position(|s| s.contains(self.slot));
        }
        self.refresh();
    }
    pub fn refresh(&mut self) {
        self.text = format!("#{:06X}", hex(self.word()));
    }
    pub fn set(&mut self, n: u16) {
        if n == self.word() {
            return;
        }
        let mut words = self.history().words.clone();
        words[self.slot] = n;
        self.history_mut(self.selected).commit(words);
        self.refresh();
    }
    pub fn reset(&mut self) {
        let original = self.source().words.clone();
        self.history_mut(self.selected).commit(original);
        self.refresh();
    }
    pub fn undo(&mut self, redo: bool) {
        let h = self.history_mut(self.selected);
        let (from, to) = if redo {
            (&mut h.redo, &mut h.undo)
        } else {
            (&mut h.undo, &mut h.redo)
        };
        if let Some(words) = from.pop() {
            to.push(std::mem::replace(&mut h.words, words));
        }
        self.refresh();
    }
    pub fn stats(&self) -> (usize, usize, bool) {
        let (mut changed, mut mapped, mut flags) = (0, 0, false);
        for (i, (&old, &new)) in self
            .source()
            .words
            .iter()
            .zip(&self.history().words)
            .enumerate()
        {
            if old == new {
                continue;
            }
            changed += 1;
            mapped += usize::from(self.source().usage.contains_key(&i));
            flags |= old == 0 || new == 0 || (old ^ new) & 0x8000 != 0;
        }
        (changed, mapped, flags)
    }
    pub fn pick(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let sample = self.sample.map(|i| &self.source().samples[i]);
        let (cols, rows) = sample
            .and_then(Sample::dimensions)
            .unwrap_or((16, self.size() as u32 / 16));
        // Match the centered, aspect-preserving SurfaceFit::Fit transform.
        let scale = (w / cols as f32).min(h / rows as f32);
        if scale <= 0. {
            return;
        }
        let u = (x - w / 2.) / scale + cols as f32 / 2.;
        let v = (y - h / 2.) / scale + rows as f32 / 2.;
        if !(0. ..cols as f32).contains(&u) || !(0. ..rows as f32).contains(&v) {
            return;
        }
        let pixel = v as usize * cols as usize + u as usize;
        let slot = match sample {
            Some(item) => item.indices().nth(pixel),
            None => Some(self.base() + pixel),
        };
        if let Some(i) = slot.filter(|i| *i < self.source().words.len()) {
            self.slot = i;
            self.refresh();
        }
    }
    pub fn image(&self, words: &[u16]) -> Pixels {
        let preview = self.sample.map(|i| &self.source().samples[i]);
        let pixels = preview.map_or(self.size(), |item| item.indices.len());
        let mut data = Vec::with_capacity(pixels * 4);
        let write = |i: usize| {
            let n = words.get(i).copied().unwrap_or_default();
            let [r, g, b] = rgb(n);
            let battle = preview.is_some_and(|s| i > s.offset && i < s.offset + s.upload);
            data.extend([r, g, b, if n == 0 && !battle { 0 } else { 255 }]);
        };
        let (w, h) = if let Some(item) = preview {
            item.indices().for_each(write);
            item.dimensions().unwrap_or_default()
        } else {
            (self.base()..self.base() + self.size()).for_each(write);
            (16, self.size() as u32 / 16)
        };
        Pixels::from_rgba(w, h, data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_color_round_trip() {
        for n in 1..=u16::MAX {
            assert_eq!(from_hex(&format!("#{:06x}", hex(n)), n), Some(n));
        }
        assert_eq!(from_hex("000000", 0), Some(0x8000));
        assert_eq!(from_hex("zzff00", 31), None);
    }

    #[test]
    fn sample_picker_uses_the_index_and_ignores_letterboxing() {
        let data = serde_json::json!({
           "editions":{}, "records":[{"id":"test","sha256":"sample","source":"BIN/TEST","slot":1,"group":"ui","depth":4,
           "words":vec![31;32],"usage":{},"matches":1,
           "samples":[{"name":"glyph","key":"2x1-example","offset":16,"indices":"0102"}]}]
        });
        let mut d = Document::parse(data.to_string().as_bytes()).unwrap();
        d.pick(75., 50., 100., 100.);
        assert_eq!(d.slot, 18);
        d.pick(25., 5., 100., 100.);
        assert_eq!(d.slot, 18);
        d.pick(25., 50., 100., 100.);
        assert_eq!(d.slot, 17);
    }

    #[test]
    fn edit_a_duplicate_without_changing_its_neighbor() {
        let mut h = History {
            words: vec![0, 31, 31, 0x8000],
            ..Default::default()
        };
        h.commit(vec![0, 1, 31, 0x8000]);
        assert_eq!(h.undo[0], vec![0, 31, 31, 0x8000]);
        assert_eq!(h.words[2], 31);
        h.commit(vec![0]);
        assert_eq!(h.undo.len(), 1);
    }
}
