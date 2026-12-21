use crate::archive::File;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn folder(path: &str) -> &str {
    path.rsplit_once('/')
        .map_or("Disc", |(dir, _)| dir.trim_start_matches("BIN/"))
}

pub(super) fn title(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub(super) fn group(folder: &str) -> &'static str {
    match folder {
        "BATTLE" => "Battle scenes",
        "BENEMY" => "Enemy audio",
        "BGM" => "Music",
        "BMAGIC" => "Spells",
        "BMAG_XA" => "Spell audio",
        "BOSS" => "Bosses",
        "BPLCHAR" => "Battle sprites",
        "ETC" => "Game & menus",
        "PLCHAR" => "Field sprites",
        "SCENARIO" => "Story events",
        "SCE_XA" => "Voice & effects",
        "LOGO" => "Opening",
        f if f.starts_with("WORLD") => "Areas",
        _ => "System",
    }
}

#[derive(Default)]
pub(super) struct Catalog {
    pub files: Vec<File>,
    pub folders: BTreeMap<String, usize>,
    pub collapsed: BTreeSet<String>,
    pub search: String,
    pub rows: Vec<Row>,
    pub filtered: usize,
    pub generation: u64,
    pub edited_only: bool,
    keywords: Vec<String>,
}

pub(super) enum Row {
    Folder(String, usize),
    File(usize),
}

impl Catalog {
    pub fn new(files: Vec<File>) -> Result<Self, String> {
        if files.is_empty() {
            return Err("The extraction contains no supported game files.".into());
        }
        let mut catalog = Self {
            files,
            ..Self::default()
        };
        for file in &catalog.files {
            let folder = folder(&file.path);
            *catalog.folders.entry(folder.to_owned()).or_default() += 1;
            catalog
                .keywords
                .push(format!("{} {}", file.path, group(folder)).to_lowercase());
        }
        catalog.collapsed.extend(catalog.folders.keys().cloned());
        Ok(catalog)
    }

    pub fn filter(&mut self, changed: impl Fn(usize) -> bool) {
        self.generation = self.generation.wrapping_add(1);
        self.rows.clear();
        let lower = self.search.to_lowercase();
        let terms: Vec<_> = lower.split_whitespace().collect();
        let mut groups = BTreeMap::<&str, Vec<usize>>::new();
        self.filtered = 0;
        for (i, file) in self.files.iter().enumerate() {
            if self.edited_only && !changed(i) {
                continue;
            }
            if terms.iter().all(|word| self.keywords[i].contains(word)) {
                groups.entry(folder(&file.path)).or_default().push(i);
                self.filtered += 1;
            }
        }
        for (folder, ids) in groups {
            self.rows.push(Row::Folder(folder.to_owned(), ids.len()));
            if self.expanded(folder) {
                self.rows.extend(ids.into_iter().map(Row::File));
            }
        }
    }

    pub fn expanded(&self, name: &str) -> bool {
        !self.search.trim().is_empty() || self.edited_only || !self.collapsed.contains(name)
    }

    pub fn first(&self) -> Option<usize> {
        self.rows.iter().find_map(|r| match r {
            Row::File(i) => Some(*i),
            _ => None,
        })
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.files
            .iter()
            .position(|f| f.path.eq_ignore_ascii_case(name))
    }
}

pub(super) struct Target {
    pub path: String,
    pub entry: Option<usize>,
}

impl Target {
    pub fn parse(query: &str) -> Result<Self, String> {
        let get = |key| {
            query
                .split('&')
                .filter_map(|s| s.split_once('='))
                .find_map(|(k, v)| (k == key).then_some(v))
        };
        let path = get("file")
            .filter(|p| !p.is_empty())
            .ok_or("Missing source file.")?
            .replace("%2F", "/")
            .replace("%2f", "/");
        let entry = get("entry")
            .map(str::parse)
            .transpose()
            .map_err(|_| "Expected a numeric entry ID.")?;
        Ok(Self { path, entry })
    }
}
