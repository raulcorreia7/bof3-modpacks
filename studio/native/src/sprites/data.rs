//! Source timelines, search and fixed-canvas frames shared by both sides of the comparison.
use crate::{EDITIONS, label, storage};
use image::{GenericImage, RgbaImage};
use rune::Pixels;
use serde::Deserialize;
use serde_json::{Value, json};
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    path::{Path, PathBuf},
};

pub(crate) const ORIGINAL: &str = "original";
pub(crate) const BICUBIC: &str = "bicubic";

pub(crate) fn editions() -> impl Iterator<Item = &'static str> {
    [ORIGINAL, BICUBIC]
        .into_iter()
        .chain(EDITIONS.into_iter().filter(|&id| id != BICUBIC))
}

pub(crate) fn name(id: &str) -> &str {
    match id {
        ORIGINAL => "Legacy 1×",
        BICUBIC => "Bicubic 4×",
        _ => label(id),
    }
}

pub(crate) struct Source {
    pub(crate) edition: &'static str,
    pub(crate) folder: PathBuf,
}

impl Source {
    pub(crate) fn available(&self) -> bool {
        // The public folder index lists rendered editions only.
        (cfg!(target_arch = "wasm32") && self.edition == ORIGINAL) || storage::is_dir(&self.folder)
    }

    pub(crate) fn new(root: &Path, bank: &str, edition: &'static str) -> Result<Self, String> {
        let folder = match edition {
            ORIGINAL => {
                let (id, section) = bank.rsplit_once("-s").ok_or("Invalid bank name")?;
                root.join("work/t2-prepared/sprites")
                    .join(id)
                    .join(format!("s{section}_frames"))
            }
            BICUBIC => root.join("frames").join(bank),
            _ => root.join("sprite-editions").join(edition).join(bank),
        };
        Ok(Self { edition, folder })
    }

    pub(crate) fn path(&self, frame: &Frame, index: usize) -> PathBuf {
        if self.edition == ORIGINAL {
            self.folder.join(format!("{index:04}.png"))
        } else {
            self.folder.join(&frame.file)
        }
    }

    pub(crate) fn layout(&self, frame: &Frame, scale: u32) -> ([u32; 2], [u32; 2]) {
        if self.edition == ORIGINAL {
            (frame.size.map(|v| v / scale), [0, 0])
        } else {
            (frame.size, frame.offset)
        }
    }

    pub(crate) fn draw(
        &self,
        frame: &Frame,
        index: usize,
        scale: u32,
        target: &mut RgbaImage,
        x: u32,
    ) -> Result<(), String> {
        let path = self.path(frame, index);
        let image = storage::image(&path)
            .map_err(|e| format!("{} · {} · {e}", name(self.edition), path.display()))?
            .into_rgba8();
        let ([w, h], [dx, dy]) = self.layout(frame, scale);
        if image.width() > w.saturating_sub(dx)
            || image.height() > h.saturating_sub(dy)
            || (self.edition == ORIGINAL && image.dimensions() != (w, h))
        {
            return Err(format!("Invalid size or offset in {}", path.display()));
        }
        target
            .copy_from(&image, x + dx, dy)
            .map_err(|e| e.to_string())
    }
}

// One cache per bank. Keep the two visible frames resident, then nearby frames for scrubbing.
#[derive(Default)]
pub(crate) struct FrameCache {
    recent: VecDeque<(&'static str, usize, Pixels)>,
}

impl FrameCache {
    pub(crate) fn get(
        &mut self,
        source: &Source,
        sheet: &Sheet,
        index: usize,
    ) -> Result<Pixels, String> {
        if let Some(position) = self
            .recent
            .iter()
            .position(|&(edition, i, _)| edition == source.edition && i == index)
            && let Some(entry) = self.recent.remove(position)
        {
            let handle = entry.2.clone();
            self.recent.push_front(entry);
            return Ok(handle);
        }
        let frame = &sheet.frames[index];
        let ([w, h], _) = source.layout(frame, sheet.scale);
        let mut pixels = RgbaImage::new(w, h);
        source.draw(frame, index, sheet.scale, &mut pixels, 0)?;
        let texture = Pixels::from_rgba(w, h, pixels.into_raw());
        self.recent
            .push_front((source.edition, index, texture.clone()));
        let mut bytes = 0;
        let count = self
            .recent
            .iter()
            .take_while(|(_, _, t)| {
                let (w, h) = t.size();
                bytes += w * h * 4;
                bytes <= 48 * 1024 * 1024
            })
            .count()
            .clamp(2, 96);
        self.recent.truncate(count);
        Ok(texture)
    }
}

#[derive(Deserialize)]
pub(crate) struct Bank {
    pub(crate) folder: String,
    #[serde(default)]
    pub(crate) id: String,
    #[serde(skip)]
    pub(crate) info: Option<Character>,
    #[serde(skip)]
    pub(crate) title: String,
}

#[derive(Deserialize)]
pub(crate) struct Motion {
    pub(crate) name: String,
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) canonical: String,
    pub(crate) aliases: usize,
}

impl Motion {
    pub(crate) fn family(&self) -> &str {
        let prefix = self.name.split(" · ").next().unwrap_or(&self.name);
        match prefix.split_once(' ') {
            Some((kind, number)) if number.parse::<u32>().is_ok() => kind,
            _ => prefix,
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct Character {
    pub(crate) character: String,
    pub(crate) group: String,
    pub(crate) bank: String,
    pub(crate) animations: Vec<Motion>,
}

#[derive(Deserialize)]
pub(crate) struct Index {
    pub(crate) version: u32,
    pub(crate) sheets: HashMap<String, Character>,
}

#[derive(Default)]
pub(super) struct Directory {
    pub(super) group: String,
    pub(super) character: String,
    pub(super) family: String,
    pub(super) search: String,
    pub(super) all: bool,
    pub(super) groups: Vec<String>,
    pub(super) people: Vec<String>,
    pub(super) motions: Vec<String>,
    pub(super) rows: Vec<(usize, usize)>,
}

fn choices<'a>(items: impl Iterator<Item = &'a str>) -> Vec<String> {
    items
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

impl Directory {
    pub(super) fn filter(&mut self, banks: &[Bank]) {
        // Refresh choices only when the query changes, never during playback.
        let info = banks.iter().filter_map(|b| b.info.as_ref());
        self.groups = choices(info.clone().map(|c| c.group.as_str()));
        let group = info.filter(|c| self.group.is_empty() || self.group == c.group);
        self.people = choices(group.clone().map(|c| c.character.as_str()));
        self.motions = choices(
            group
                .filter(|c| self.character.is_empty() || self.character == c.character)
                .flat_map(|c| c.animations.iter().map(Motion::family)),
        );
        self.rows.clear();

        let query = self.search.trim().to_lowercase();
        let copies = query.strip_prefix("copies:");
        let terms: Vec<_> = query.split_whitespace().collect();
        let (sheet_id, tag) = query
            .rsplit_once('#')
            .and_then(|(id, n)| n.parse::<usize>().ok().map(|n| (id, Some(n))))
            .unwrap_or((&query, None));
        let exact = banks
            .iter()
            .position(|b| !sheet_id.is_empty() && (b.folder == sheet_id || b.id == sheet_id));
        let mut canonical = HashMap::new();
        for (i, bank) in banks.iter().enumerate() {
            if exact.is_some_and(|target| target != i) {
                continue;
            }
            let Some(info) = &bank.info else {
                if exact == Some(i)
                    || (self.group.is_empty()
                        && self.family.is_empty()
                        && self.character.is_empty()
                        && (bank.folder.contains(&query)
                            || bank.title.to_lowercase().contains(&query)))
                {
                    self.rows.push((i, 0));
                }
                continue;
            };
            if exact.is_none()
                && ((!self.group.is_empty() && info.group != self.group)
                    || (!self.character.is_empty() && info.character != self.character))
            {
                continue;
            }
            let mut sheet = None;
            for (j, motion) in info.animations.iter().enumerate() {
                if exact.is_some() && tag.is_some_and(|n| n != j) {
                    continue;
                }
                if exact.is_none() && !self.family.is_empty() && self.family != motion.family() {
                    continue;
                }
                if let Some(key) = copies {
                    if motion.canonical != key {
                        continue;
                    }
                } else if exact.is_none() && !terms.is_empty() {
                    let sheet = sheet.get_or_insert_with(|| {
                        format!(
                            "{} {} {} {} {}",
                            info.group, info.character, info.bank, bank.folder, bank.id
                        )
                        .to_lowercase()
                    });
                    let name = format!("{} {}#{}", motion.name, bank.folder, j).to_lowercase();
                    if !terms
                        .iter()
                        .all(|word| sheet.contains(word) || name.contains(word))
                    {
                        continue;
                    }
                }
                // Prefer the canonical sheet when it passes the current character filters.
                if exact.is_none() && !self.all && motion.aliases > 1 {
                    if let Some(&slot) = canonical.get(motion.canonical.as_str()) {
                        if motion.canonical == format!("{}#{j}", bank.folder) {
                            self.rows[slot] = (i, j);
                        }
                        continue;
                    }
                    canonical.insert(motion.canonical.as_str(), self.rows.len());
                }
                self.rows.push((i, j));
            }
        }
        self.rows.sort_unstable();
    }
}
pub(super) fn thumbnail(root: &Path, bank: &str, tick: usize) -> Option<Pixels> {
    let source = Source::new(root, bank, ORIGINAL).ok()?;
    let image = storage::image(source.folder.join(format!("{tick:04}.png")))
        .ok()?
        .into_rgba8();
    let (mut x, mut y) = image.dimensions();
    let (mut right, mut bottom) = (0, 0);
    for (px, py, p) in image.enumerate_pixels() {
        if p[3] != 0 {
            x = x.min(px);
            y = y.min(py);
            right = right.max(px + 1);
            bottom = bottom.max(py + 1);
        }
    }
    if right <= x || bottom <= y {
        return None;
    }
    let sprite = image::imageops::crop_imm(&image, x, y, right - x, bottom - y);
    let scaled = image::DynamicImage::ImageRgba8(sprite.to_image())
        .resize(36, 36, image::imageops::FilterType::Nearest)
        .into_rgba8();
    let (w, h) = scaled.dimensions();
    Some(Pixels::from_rgba(w, h, scaled.into_raw()))
}

#[derive(Clone, Deserialize)]
pub(crate) struct Frame {
    pub(crate) file: String,
    pub(crate) name: String,
    pub(crate) duration: u32,
    pub(crate) offset: [u32; 2],
    pub(crate) size: [u32; 2],
}

#[derive(Clone, Deserialize)]
pub(crate) struct Tag {
    #[serde(rename = "loopFrom", default)]
    pub(crate) loop_from: Option<usize>,
    pub(crate) name: String,
    pub(crate) from: usize,
    pub(crate) to: usize,
}

#[derive(Clone, Deserialize)]
pub(crate) struct Sheet {
    pub(crate) id: String,
    pub(crate) scale: u32,
    pub(crate) frames: Vec<Frame>,
    pub(crate) tags: Vec<Tag>,
}

pub(crate) fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let file = storage::read(path).map_err(|e| format!("{} • {e}", path.display()))?;
    serde_json::from_slice(&file).map_err(|e| format!("{} • {e}", path.display()))
}

pub(super) fn bank_names(root: &Path) -> Result<HashMap<String, String>, String> {
    let path = root.join("work/t1-extracted/disc_catalog.json");
    let mut names = HashMap::new();
    if storage::exists(&path) {
        let catalog: Value = read(&path)?;
        for unit in catalog["groups"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|group| group["sections"].as_array().into_iter().flatten())
            .flat_map(|section| section["units"].as_array().into_iter().flatten())
        {
            if let (Some(archive), Some(title)) = (unit["archive"].as_str(), unit["title"].as_str())
            {
                names.insert(archive.to_ascii_lowercase(), title.to_owned());
            }
        }
    }
    Ok(names)
}

impl Bank {
    pub(crate) fn load(&self, root: &Path) -> Result<Sheet, String> {
        let mut sheet = Sheet::load(&root.join("frames").join(&self.folder))?;
        if let Some(info) = &self.info {
            if sheet.tags.len() != info.animations.len()
                || sheet
                    .tags
                    .iter()
                    .zip(&info.animations)
                    .any(|(tag, m)| tag.from != m.from || tag.to != m.to)
            {
                return Err(format!("Rebuild the character index for {}.", self.folder));
            }
            for (tag, motion) in sheet.tags.iter_mut().zip(&info.animations) {
                tag.name.clone_from(&motion.name);
            }
        }
        Ok(sheet)
    }
}

impl Sheet {
    pub(crate) fn load(folder: &Path) -> Result<Self, String> {
        let sheet: Self = read(&folder.join("frames.json"))?;
        if sheet.scale == 0
            || sheet.tags.is_empty()
            || sheet.tags.iter().any(|t| {
                t.from > t.to
                    || t.to >= sheet.frames.len()
                    || t.loop_from.is_some_and(|x| !(t.from..=t.to).contains(&x))
            })
            || sheet.frames.iter().any(|f| {
                f.duration == 0
                    || f.size.contains(&0)
                    || f.size
                        .iter()
                        .any(|&v| v > 4096 || !v.is_multiple_of(sheet.scale))
            })
        {
            return Err(format!("Invalid sprite metadata in {}", folder.display()));
        }
        Ok(sheet)
    }

    pub(super) fn strip(&self, source: &Source, tag: &Tag) -> Result<(RgbaImage, Value), String> {
        let frames = &self.frames[tag.from..=tag.to];
        let ([w, h], _) = source.layout(&frames[0], self.scale);
        let width = u32::try_from(frames.len())
            .ok()
            .and_then(|n| w.checked_mul(n))
            .filter(|&x| u64::from(x) * u64::from(h) <= 64 * 1024 * 1024)
            .ok_or("Animation strip is too large")?;
        let mut strip = RgbaImage::new(width, h);
        let mut records = Vec::new();
        for (i, frame) in frames.iter().enumerate() {
            let (size, offset) = source.layout(frame, self.scale);
            if size != [w, h] {
                return Err("Inconsistent sprite canvas sizes".into());
            }
            let x = i as u32 * w;
            source.draw(frame, tag.from + i, self.scale, &mut strip, x)?;
            records.push(json!({
                "filename":frame.name, "frame":{"x":x,"y":0,"w":w,"h":h},
                "rotated":false,"trimmed":false,"spriteSourceSize":{"x":0,"y":0,"w":w,"h":h},
                "sourceSize":{"w":w,"h":h}, "duration":frame.duration,
                "sourceOffset":offset, "sourceFrame":tag.from+i
            }));
        }
        let doc = json!({"frames":records,"meta":{
            "image":"strip.png","size":{"w":width,"h":h},"source":self.id,"sourceScale":if source.edition==ORIGINAL{1}else{self.scale},"edition":source.edition,
            "frameTags":[{"name":tag.name,"from":0,"to":frames.len()-1,"direction":"forward","loopFrom":tag.loop_from.unwrap_or(tag.from) - tag.from}]
        }});
        Ok((strip, doc))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn export(
        &self,
        source: &Source,
        tag: &Tag,
        edits: &Path,
    ) -> Result<PathBuf, String> {
        let (strip, doc) = self.strip(source, tag)?;
        fs::create_dir_all(edits).map_err(|e| e.to_string())?;
        let dest = tempfile::Builder::new()
            .prefix("sprite-")
            .tempdir_in(edits)
            .map_err(|e| e.to_string())?;
        strip
            .save(dest.path().join("strip.png"))
            .map_err(|e| e.to_string())?;
        fs::write(
            dest.path().join("strip.json"),
            serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        Ok(dest.keep())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    #[test]
    fn directory_filters_and_prefers_matching_canonical_sheets() {
        let bank = |folder: &str, group: &str, name: &str| {
            let motion = |label: &str, canonical: &str, aliases| Motion {
                name: label.into(),
                canonical: canonical.into(),
                aliases,
                from: 0,
                to: 0,
            };
            Bank {
                folder: folder.to_owned(),
                title: name.into(),
                id: format!("sprite:{folder}"),
                info: Some(Character {
                    character: name.into(),
                    group: group.into(),
                    bank: folder.into(),
                    animations: vec![
                        motion("Walk", "b-s1#0", 2),
                        motion("Jump", &format!("{folder}#1"), 1),
                    ],
                }),
            }
        };
        let banks = [bank("a-s1", "Field", "Ryu"), bank("b-s1", "Battle", "Ryu")];
        let mut dir = Directory::default();
        dir.filter(&banks);
        assert!(dir.rows.contains(&(1, 0)));
        assert!(!dir.rows.contains(&(0, 0)));
        dir.family = "Jump".into();
        dir.filter(&banks);
        assert_eq!(dir.rows, [(0, 1), (1, 1)]);
        dir.family.clear();
        dir.all = true;
        dir.filter(&banks);
        assert_eq!(dir.rows.len(), 4);
        dir.all = false;
        dir.search = "RYU walk".into();
        dir.group = "Field".into();
        dir.filter(&banks);
        assert_eq!(dir.rows, [(0, 0)]);
        dir.character = "Nina".into();
        dir.filter(&banks);
        assert!(dir.rows.is_empty());
        dir.search = "sprite:b-s1".into();
        dir.filter(&banks);
        assert_eq!(dir.rows, [(1, 0), (1, 1)]);
        dir.search = "a-s1#1".into();
        dir.filter(&banks);
        assert_eq!(dir.rows, [(0, 1)]);
        dir = Directory {
            search: "copies:b-s1#0".into(),
            all: true,
            ..Default::default()
        };
        dir.filter(&banks);
        assert_eq!(dir.rows, [(0, 0), (1, 0)]);
        assert_eq!(dir.people, ["Ryu"]);
        assert_eq!(dir.groups, ["Battle", "Field"]);
    }

    #[test]
    fn strip_restores_offsets_and_renumbers_tags() -> Result<(), String> {
        let base = tempfile::tempdir().map_err(|e| e.to_string())?;
        let folder = base.path();
        let source = Source {
            edition: BICUBIC,
            folder: folder.into(),
        };
        RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 255]))
            .save(folder.join("red.png"))
            .map_err(|e| e.to_string())?;
        let mut sheet = Sheet {
            id: "demo".into(),
            scale: 4,
            tags: vec![Tag {
                loop_from: None,
                name: "walk".into(),
                from: 1,
                to: 2,
            }],
            frames: (0..3)
                .map(|i| Frame {
                    name: i.to_string(),
                    duration: 33 + i * 10,
                    file: "red.png".into(),
                    offset: [i, 1],
                    size: [4, 4],
                })
                .collect(),
        };
        let output = sheet.export(&source, &sheet.tags[0], folder)?;
        let strip = image::open(output.join("strip.png"))
            .map_err(|e| e.to_string())?
            .into_rgba8();
        assert_eq!(strip.dimensions(), (8, 4));
        assert_eq!(strip.get_pixel(0, 1)[3], 0);
        assert_eq!(strip.get_pixel(1, 1)[3], 255);
        assert_eq!(strip.get_pixel(6, 1)[3], 255);
        let doc: Value = read(&output.join("strip.json"))?;
        assert_eq!(doc["frames"][1]["duration"], 53);
        assert_eq!(doc["meta"]["frameTags"][0]["from"], 0);
        sheet.frames[1].offset = [4, 0];
        assert!(sheet.export(&source, &sheet.tags[0], folder).is_err());
        Ok(())
    }

    #[test]
    fn original_and_editions_preserve_offsets_and_share_the_timeline() -> Result<(), String> {
        let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let root = temp.path();
        let sheet = Sheet {
            id: "test".into(),
            scale: 4,
            tags: vec![Tag {
                loop_from: None,
                name: "idle".into(),
                from: 0,
                to: 0,
            }],
            frames: vec![Frame {
                file: "0009.png".into(),
                name: "idle".into(),
                duration: 67,
                offset: [4, 0],
                size: [8, 4],
            }],
        };
        let mut cache = FrameCache::default();

        let source = |id| Source::new(root, "bank-s1", id);
        let original = source(ORIGINAL)?;
        let bicubic = source(BICUBIC)?;
        let hd = source("hd")?;
        assert_eq!(editions().filter(|&id| id == BICUBIC).count(), 1);
        assert!(
            original
                .path(&sheet.frames[0], 0)
                .ends_with("bank/s1_frames/0000.png")
        );
        assert!(
            bicubic
                .path(&sheet.frames[0], 0)
                .ends_with("frames/bank-s1/0009.png")
        );
        assert!(
            hd.path(&sheet.frames[0], 0)
                .ends_with("sprite-editions/hd/bank-s1/0009.png")
        );
        assert!(cache.get(&hd, &sheet, 0).is_err());
        for (src, w, h) in [(&original, 2, 1), (&hd, 4, 4)] {
            fs::create_dir_all(&src.folder).map_err(|e| e.to_string())?;
            RgbaImage::from_pixel(w, h, image::Rgba([90, 40, 30, 255]))
                .save(src.path(&sheet.frames[0], 0))
                .map_err(|e| e.to_string())?;
            let dest = sheet.export(src, &sheet.tags[0], root)?;
            let doc: Value = read(&dest.join("strip.json"))?;
            assert_eq!(doc["meta"]["edition"], src.edition);
            assert_eq!(doc["frames"][0]["duration"], 67);
            let strip = image::open(dest.join("strip.png"))
                .map_err(|e| e.to_string())?
                .into_rgba8();
            assert_eq!(strip.dimensions(), (h * 2, h));
            assert_eq!(
                strip[(0, 0)][3],
                if src.edition == ORIGINAL { 255 } else { 0 }
            );
            assert_eq!(strip[(h, 0)][3], 255);
        }
        let a = cache.get(&original, &sheet, 0)?;
        let b = cache.get(&hd, &sheet, 0)?;
        assert_eq!(a.size(), (2, 1));
        assert_eq!(b.size(), (8, 4));

        assert_eq!(cache.get(&original, &sheet, 0)?.size(), a.size());
        assert_eq!(cache.recent.len(), 2);
        Ok(())
    }
}
