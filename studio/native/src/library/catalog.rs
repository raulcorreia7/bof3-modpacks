use std::{
    collections::{BTreeSet, HashMap},
    path::Path,
};

#[derive(serde::Deserialize)]
pub(super) struct Entry {
    pub stage: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub section: String,
    #[serde(default)]
    pub asset: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub slot: String,
    #[serde(default)]
    pub format: String,
    pub path: String,
    pub bytes: u64,
    #[serde(skip)]
    pub kind: String,
    #[serde(skip)]
    key: String,
}

impl Entry {
    pub fn file(&self) -> &str {
        self.path
            .rsplit('/')
            .next()
            .filter(|v| !v.is_empty())
            .unwrap_or("Reserved slot")
    }

    pub fn archive(&self) -> Option<&str> {
        if self.stage == "Disc" {
            self.path.strip_prefix("work/t1-extracted/disc/")
        } else {
            (!self.source.is_empty()).then_some(self.source.as_str())
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Filters {
    pub stage: String,
    pub group: String,
    pub kind: String,
    pub query: String,
    pub exact_path: bool,
    pub source: String,
    pub slot: String,
    pub folder: String,
}

type RowIndex = HashMap<String, Vec<usize>>;

fn index(rows: &mut RowIndex, key: &str, i: usize) {
    if let Some(matches) = rows.get_mut(key) {
        matches.push(i);
    } else {
        rows.insert(key.to_owned(), vec![i]);
    }
}

#[derive(Default)]
pub(super) struct Catalog {
    pub entries: Vec<Entry>,
    pub stages: BTreeSet<String>,
    pub groups: BTreeSet<(String, String)>,
    pub kinds: BTreeSet<String>,
    paths: HashMap<String, usize>,
    folders: RowIndex,
    sources: RowIndex,
    stage_rows: RowIndex,
    group_rows: RowIndex,
    kind_rows: RowIndex,
    slot_rows: RowIndex,
}

// The server filters by complete path. Keep links inside the same prepared
// subtree even if an old private CSV is served by mistake.
pub(super) fn public_path(path: &str) -> bool {
    path.strip_prefix("work/t2-prepared/").is_some_and(|tail| {
        tail.split('/').all(|part| {
            !matches!(part, "" | "." | "..")
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
        })
    }) && matches!(
        path.rsplit_once('.').map(|(_, ext)| ext),
        Some("png" | "wav" | "json" | "gpl" | "sf2" | "glb" | "mid" | "bdf" | "fnt" | "h" | "mkv")
    )
}

impl Catalog {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read(root: &Path) -> Result<Self, String> {
        let file = std::fs::File::open(root.join("catalog/inventory.csv"))
            .map_err(|e| format!("Cannot read catalog/inventory.csv · {e}"))?;
        Self::parse(file, false)
    }

    pub fn parse(source: impl std::io::Read, public: bool) -> Result<Self, String> {
        let mut reader = csv::Reader::from_reader(source);
        let mut catalog = Self::default();
        for row in reader.deserialize() {
            let mut item: Entry = row.map_err(|e| e.to_string())?;
            if public && (item.stage != "Prepared" || !public_path(&item.path)) {
                return Err("Unexpected file in public inventory.".into());
            }
            item.kind = if item.path.is_empty() {
                "Reserved".into()
            } else {
                Path::new(&item.path)
                    .extension()
                    .and_then(|v| v.to_str())
                    .unwrap_or("Other")
                    .to_ascii_uppercase()
            };
            item.key = [
                &item.stage,
                &item.group,
                &item.section,
                &item.asset,
                &item.source,
                &item.slot,
                &item.format,
                &item.path,
                &item.kind,
            ]
            .map(String::as_str)
            .join(" ")
            .to_lowercase();
            catalog.stages.insert(item.stage.clone());
            catalog
                .groups
                .insert((item.stage.clone(), item.group.clone()));
            catalog.kinds.insert(item.kind.clone());
            catalog.entries.push(item);
        }
        catalog.entries.sort_by_key(|r| match r.stage.as_str() {
            "Prepared" if r.kind == "PNG" => 0,
            "Prepared" => 1,
            "Extracted" => 2,
            _ => 3,
        });
        for (i, row) in catalog.entries.iter().enumerate() {
            index(&mut catalog.stage_rows, &row.stage, i);
            index(&mut catalog.group_rows, &row.group, i);
            index(&mut catalog.kind_rows, &row.kind, i);
            index(&mut catalog.slot_rows, &row.slot, i);
            if !row.path.is_empty() {
                catalog.paths.insert(row.path.clone(), i);
                index(&mut catalog.folders, row.folder(), i);
            }
        }
        for i in 0..catalog.entries.len() {
            let row = &catalog.entries[i];
            if row.source.is_empty()
                && let Some(sibling) = catalog.source_sibling(i)
            {
                let source = catalog.entries[sibling].source.clone();
                catalog.entries[i]
                    .key
                    .push_str(&format!(" {}", source.to_lowercase()));
                catalog.entries[i].source = source;
            }
            if let Some(source) = catalog.entries[i].archive() {
                index(&mut catalog.sources, source, i);
            }
        }
        Ok(catalog)
    }

    pub fn results(&self, f: &Filters) -> Vec<usize> {
        let query = f.query.to_lowercase();
        let terms: Vec<_> = query.split_whitespace().collect();
        // A single selection already has an ordered result. For combinations,
        // test the other filters only on the narrowest candidate list.
        let mut candidates: Option<&[usize]> = None;
        let mut selected = 0;
        for (value, rows) in [
            (&f.stage, &self.stage_rows),
            (&f.group, &self.group_rows),
            (&f.kind, &self.kind_rows),
            (&f.source, &self.sources),
            (&f.slot, &self.slot_rows),
            (&f.folder, &self.folders),
        ] {
            if value.is_empty() {
                continue;
            }
            let Some(indices) = rows.get(value) else {
                return Vec::new();
            };
            selected += 1;
            if candidates.is_none_or(|current| indices.len() < current.len()) {
                candidates = Some(indices);
            }
        }
        if selected <= 1 && terms.is_empty() {
            return match candidates {
                Some(rows) => rows.to_vec(),
                None => (0..self.entries.len()).collect(),
            };
        }
        let matches = |i: usize| {
            let r = &self.entries[i];
            (f.stage.is_empty() || f.stage == r.stage)
                && (f.group.is_empty() || f.group == r.group)
                && (f.kind.is_empty() || f.kind == r.kind)
                && (f.source.is_empty() || r.archive() == Some(&f.source))
                && (f.slot.is_empty() || r.slot == f.slot)
                && (f.folder.is_empty() || r.folder() == f.folder)
                && terms.iter().all(|term| r.key.contains(term))
        };
        if f.exact_path {
            return self
                .paths
                .get(&f.query)
                .copied()
                .filter(|&i| matches(i))
                .into_iter()
                .collect();
        }
        match candidates {
            Some(rows) => rows.iter().copied().filter(|&i| matches(i)).collect(),
            None => (0..self.entries.len()).filter(|&i| matches(i)).collect(),
        }
    }
}

impl Entry {
    pub fn folder(&self) -> &str {
        self.path.rsplit_once('/').map_or("", |(dir, _)| dir)
    }
    pub(super) fn stem(&self) -> &str {
        let stem = self
            .file()
            .rsplit_once('.')
            .map_or(self.file(), |(stem, _)| stem);
        [".vab", ".seq", ".layout", ".area"]
            .iter()
            .find_map(|s| stem.strip_suffix(s))
            .unwrap_or(stem)
    }
    pub fn sheet_id(&self) -> Option<String> {
        let (bank, file) = self
            .path
            .strip_prefix("work/t2-prepared/sprites/")?
            .split_once('/')?;
        let sheet = file.split(['_', '.']).next()?;
        sheet.strip_prefix('s')?.parse::<usize>().ok()?;
        Some(format!("{bank}-{sheet}"))
    }
    pub fn palette_id(&self) -> Option<String> {
        if self.folder() == "work/t2-prepared/palettes" {
            return Some(self.stem().to_owned());
        }
        if self.kind != "CLUT" && !self.path.contains("/catalog/palette/") {
            return None;
        }
        let bank = self
            .source
            .strip_prefix("BIN/")?
            .strip_suffix(".EMI")?
            .to_lowercase()
            .replace('/', "_");
        Some(format!("{bank}_slot{}", self.slot))
    }
    pub fn movie(&self) -> bool {
        self.kind == "MKV" || self.kind == "STR" && self.archive() == Some("LOGO/CAPCOM30.STR")
    }
}

impl Catalog {
    fn family(&self, i: usize) -> &[usize] {
        self.entries[i]
            .archive()
            .and_then(|k| self.sources.get(k))
            .map_or(&[], Vec::as_slice)
    }
    fn folder(&self, dir: &str) -> &[usize] {
        self.folders.get(dir).map_or(&[], Vec::as_slice)
    }
    fn companion(&self, i: usize, ext: &str) -> Option<usize> {
        let (stem, _) = self.entries[i].path.rsplit_once('.')?;
        self.paths.get(&format!("{stem}.{ext}")).copied()
    }
    fn source_sibling(&self, i: usize) -> Option<usize> {
        let row = &self.entries[i];
        if row.group == "terrain"
            && let Some((page, _)) = row.path.rsplit_once("_clut")
        {
            return self.paths.get(&format!("{page}.png")).copied();
        }
        match row.kind.as_str() {
            "GPL" => self.companion(i, "png"),
            "MID" | "SF2" => self.companion(i, "wav"),
            _ => None,
        }
    }
    pub fn image(&self, i: usize) -> Option<usize> {
        let row = &self.entries[i];
        if row.kind == "CLUT"
            && let Some(id) = row.palette_id()
            && let Some(&j) = self
                .paths
                .get(&format!("work/t2-prepared/palettes/{id}.png"))
        {
            return Some(j);
        }
        self.companion(i, "png")
    }
    pub fn decoded(&self, i: usize) -> Option<&Entry> {
        if !matches!(self.entries[i].kind.as_str(), "EMI0" | "EMI8" | "BIN") {
            return None;
        }
        let j = self
            .companion(i, "txt")
            .or_else(|| self.companion(i, "json"))?;
        Some(&self.entries[j])
    }

    pub fn grid(&self, i: usize) -> Option<(&Entry, Option<&Entry>)> {
        let row = &self.entries[i];
        let cells = row.path.contains("/area-cells/");
        if !cells && !row.path.contains("/area-map/") && row.group != "meshes" {
            return None;
        }
        let find = |suffix: &str| {
            self.family(i)
                .iter()
                .map(|&j| &self.entries[j])
                .find(|other| other.group == "meshes" && other.path.ends_with(suffix))
        };
        let battle = if cells || row.path.ends_with(".area.json") {
            find(".area.json")
        } else {
            None
        };
        Some((find(".layout.json")?, battle))
    }

    pub fn model(&self, i: usize) -> Option<usize> {
        let row = &self.entries[i];
        if row.kind == "GLB" {
            return Some(i);
        }
        self.family(i)
            .iter()
            .copied()
            .find(|&j| self.entries[j].kind == "GLB")
    }
    // A type-7 body follows its type-6 header, sometimes with extra cue slots in between.
    fn bank_header(&self, i: usize) -> Option<usize> {
        let row = &self.entries[i];
        let slot = row.slot.parse::<usize>().ok()?;
        let (_, header) = self
            .family(i)
            .iter()
            .filter_map(|&j| {
                let other = &self.entries[j];
                let candidate = other.slot.parse::<usize>().ok()?;
                (other.kind == "VH" && candidate < slot).then_some((candidate, j))
            })
            .max()?;
        let merged = self.companion(header, "vab")?;
        (self.entries[header].bytes.checked_add(row.bytes) == Some(self.entries[merged].bytes))
            .then_some(header)
    }
    pub fn tracks(&self, i: usize) -> Vec<usize> {
        let row = &self.entries[i];
        if row.kind == "WAV" {
            return vec![i];
        }
        if let Some(wav) = self.companion(i, "wav") {
            return vec![wav];
        }
        match row.kind.as_str() {
            "SF2" | "VAB" | "VH" | "VB" => {
                let mut dir = row.folder();
                if !dir.starts_with("work/t2-prepared/audio/banks/") {
                    let mut banks = self
                        .family(i)
                        .iter()
                        .map(|&j| &self.entries[j])
                        .filter(|r| r.file() == "bank.sf2");
                    let Some(first) = banks.next() else {
                        return vec![];
                    };
                    let slot = if row.kind == "VB" {
                        self.bank_header(i)
                            .map(|h| self.entries[h].slot.as_str())
                            .unwrap_or_default()
                    } else {
                        row.slot.as_str()
                    };
                    let suffix = format!("_slot{slot}");
                    if banks.clone().next().is_none() || first.folder().ends_with(&suffix) {
                        dir = first.folder();
                    } else if let Some(bank) = banks.find(|r| r.folder().ends_with(&suffix)) {
                        dir = bank.folder();
                    } else {
                        return vec![];
                    }
                }
                self.folder(&format!("{dir}/samples"))
                    .iter()
                    .copied()
                    .filter(|&j| self.entries[j].kind == "WAV")
                    .collect()
            }
            "SEQ" | "STR" | "MID" => self
                .family(i)
                .iter()
                .copied()
                .filter(|&j| {
                    let r = &self.entries[j];
                    r.kind == "WAV"
                        && (row.kind == "STR"
                            || r.path.contains("/music/")
                            || r.path.contains("/audio-sequence/"))
                })
                .collect(),
            _ => vec![],
        }
    }
    pub fn related(&self, i: usize) -> Vec<usize> {
        let row = &self.entries[i];
        let mut out = vec![];
        let mut add = |j| {
            if j != i && out.len() < 64 && !out.contains(&j) {
                out.push(j)
            }
        };
        if row.kind == "VB"
            && let Some(h) = self.bank_header(i)
        {
            add(h)
        }
        if let Some(j) = self.source_sibling(i) {
            add(j)
        }
        if row.kind == "CLUT"
            && let Some(j) = self.image(i)
        {
            add(j)
        }
        for &j in self.folder(row.folder()) {
            if self.entries[j].stem() == row.stem() {
                add(j)
            }
        }
        if let Some(sheet) = row.folder().strip_suffix("_frames") {
            for ext in ["png", "json", "gpl"] {
                if let Some(&j) = self.paths.get(&format!("{sheet}.{ext}")) {
                    add(j)
                }
            }
        }
        for &j in self.family(i) {
            let b = &self.entries[j];
            if b.stage == "Disc"
                || matches!(b.kind.as_str(), "GLB" | "MTL")
                || b.file() == "bank.sf2"
                || row.slot.parse::<usize>().is_ok() && row.slot == b.slot
            {
                add(j)
            }
        }
        for &j in self.family(i) {
            let b = &self.entries[j];
            if b.stage == "Prepared"
                && !b.folder().ends_with("_frames")
                && !b.folder().ends_with("/samples")
            {
                add(j)
            }
        }
        out
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    #[test]
    fn file_links_match_the_full_path_even_when_other_names_share_a_prefix() {
        let csv = concat!(
            "stage,path,bytes\n",
            "Prepared,work/t2-prepared/audio/note.wav.bak.wav,16\n",
            "Prepared,work/t2-prepared/audio/note.wav,16\n",
        );
        let catalog = Catalog::parse(csv.as_bytes(), true).unwrap();
        let mut f = Filters {
            query: "work/t2-prepared/audio/note.wav".into(),
            exact_path: true,
            ..Default::default()
        };
        assert_eq!(catalog.results(&f), [1]);
        f.query = "work/t2-prepared/audio/note".into();
        assert!(catalog.results(&f).is_empty());
        f.exact_path = false;
        assert_eq!(catalog.results(&f), [0, 1]);
    }

    #[test]
    fn legacy_inventory_keeps_search_without_companion_columns() {
        let csv = b"stage,path,bytes\nPrepared,work/t2-prepared/audio/voice.wav,42\n";
        let catalog = Catalog::parse(&csv[..], true).unwrap();
        assert_eq!(
            catalog.results(&Filters {
                query: "voice WAV".into(),
                ..Default::default()
            }),
            [0]
        );
        assert!(catalog.related(0).is_empty());
        assert_eq!(catalog.entries[0].archive(), None);
    }

    #[test]
    fn public_inventory_only_accepts_prepared_links() {
        let parse = |stage: &str, path: &str| {
            let csv = format!(
                "stage,group,section,asset,source,slot,format,path,bytes\n{stage},sprites,Battle,Ryu,BPL012.EMI,1,png,{path},1024\n"
            );
            Catalog::parse(csv.as_bytes(), true)
        };
        let path = "work/t2-prepared/sprites/bplchar_bpld012/s0_frames/1.png";
        let catalog = parse("Prepared", path).unwrap();
        assert_eq!(
            catalog.entries[0].sheet_id().as_deref(),
            Some("bplchar_bpld012-s0")
        );
        assert!(parse("Disc", path).is_err());
        for path in [
            "work/t1-extracted/disc/raw.bin",
            "work/t2-prepared/test.bin",
            "work/t2-prepared/../test.png",
            "work/t2-prepared/%2e%2e/test.png",
            "work/t2-prepared/a?b.png",
            "work/t2-prepared//test.png",
            "https://example.org/a.png",
        ] {
            assert!(parse("Prepared", path).is_err());
        }
    }

    #[test]
    fn facet_candidates_keep_catalog_order_and_combined_matches() {
        let csv = concat!(
            "stage,group,section,asset,source,slot,format,path,bytes\n",
            "Extracted,Audio,Samples,Third,BIN/B.EMI,4,wav,work/t1-extracted/disc/BIN/b3.wav,3\n",
            "Prepared,Audio,Samples,First,BIN/A.EMI,1,wav,work/t2-prepared/audio/a1.wav,1\n",
            "Prepared,Audio,Samples,Second,BIN/A.EMI,2,wav,work/t2-prepared/audio/a2.wav,2\n",
            "Prepared,Maps,Data,Area,,1,json,work/t2-prepared/maps/area.json,4\n",
            "Extracted,Reserved,Field,Ryu,PL012.EMI,3,none,,0\n",
        );
        let catalog = Catalog::parse(csv.as_bytes(), false).unwrap();
        let filter = |f: Filters| catalog.results(&f);
        assert_eq!(filter(Filters::default()), [0, 1, 2, 3, 4]);
        assert_eq!(
            filter(Filters {
                group: "Audio".into(),
                ..Default::default()
            }),
            [0, 1, 3]
        );
        assert_eq!(
            filter(Filters {
                stage: "Prepared".into(),
                ..Default::default()
            }),
            [0, 1, 2]
        );
        assert_eq!(
            filter(Filters {
                kind: "WAV".into(),
                ..Default::default()
            }),
            [0, 1, 3]
        );
        assert_eq!(
            filter(Filters {
                source: "BIN/A.EMI".into(),
                ..Default::default()
            }),
            [0, 1]
        );
        assert_eq!(
            filter(Filters {
                slot: "3".into(),
                ..Default::default()
            }),
            [4]
        );
        assert_eq!(
            filter(Filters {
                folder: "work/t2-prepared/audio".into(),
                ..Default::default()
            }),
            [0, 1]
        );
        assert_eq!(
            filter(Filters {
                query: "audio samples".into(),
                ..Default::default()
            }),
            [0, 1, 3]
        );
        assert_eq!(
            filter(Filters {
                query: "ryu 3".into(),
                ..Default::default()
            }),
            [4]
        );
        assert_eq!(
            filter(Filters {
                stage: "Prepared".into(),
                group: "Audio".into(),
                kind: "WAV".into(),
                query: "first".into(),
                ..Default::default()
            }),
            [0]
        );
        assert_eq!(
            filter(Filters {
                source: "BIN/A.EMI".into(),
                slot: "2".into(),
                ..Default::default()
            }),
            [1]
        );
        assert_eq!(
            filter(Filters {
                folder: "work/t2-prepared/audio".into(),
                group: "Audio".into(),
                ..Default::default()
            }),
            [0, 1]
        );
        assert!(
            filter(Filters {
                stage: "Extracted".into(),
                group: "Maps".into(),
                ..Default::default()
            })
            .is_empty()
        );
        assert!(
            filter(Filters {
                group: "Missing".into(),
                ..Default::default()
            })
            .is_empty()
        );
        assert!(
            filter(Filters {
                folder: "missing".into(),
                ..Default::default()
            })
            .is_empty()
        );
    }

    #[test]
    fn resolve_ambiguous_banks_and_palette_companions() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("catalog")).unwrap();
        std::fs::write(dir.path().join("catalog/inventory.csv"),concat!(
            "stage,group,section,asset,source,slot,format,path,bytes\n",
            "Extracted,Audio,Data,VH,BIN/BATTLE/BATTLE.EMI,12,vh,battle.vh,1\n",
            "Prepared,Audio,Banks,Sound,BIN/BATTLE/BATTLE.EMI,,sf2,work/t2-prepared/audio/banks/battle_slot11/bank.sf2,1\n",
            "Prepared,Audio,Banks,Sound,BIN/BATTLE/BATTLE.EMI,,sf2,work/t2-prepared/audio/banks/battle_slot12/bank.sf2,1\n",
            "Prepared,Audio,Banks,Sound,BIN/BATTLE/BATTLE.EMI,,wav,work/t2-prepared/audio/banks/battle_slot12/samples/vag001.wav,1\n",
            "Extracted,Battle,Data,CLUT,BIN/BATTLE/BATTLE.EMI,6,clut,6.clut,1\n",
            "Prepared,Palette,Data,Palette,BIN/BATTLE/BATTLE.EMI,,png,work/t2-prepared/palettes/battle_battle_slot6.png,1\n",
        )).unwrap();
        let catalog = Catalog::read(dir.path()).unwrap();
        let wav = catalog.tracks(catalog.paths["battle.vh"]);
        assert_eq!(wav.len(), 1);
        assert!(
            catalog.entries[wav[0]]
                .path
                .ends_with("slot12/samples/vag001.wav")
        );
        let clut = catalog.paths["6.clut"];
        assert_eq!(catalog.image(clut), Some(0));
        assert_eq!(
            catalog.results(&Filters {
                source: "BIN/BATTLE/BATTLE.EMI".into(),
                slot: "6".into(),
                ..Default::default()
            }),
            [clut]
        );
    }

    #[test]
    #[ignore = "requires BOF3_MODPACKS_ROOT with a complete extracted inventory"]
    fn local_companion_coverage() {
        let root = crate::test_root();
        let catalog = Catalog::read(Path::new(&root)).unwrap();
        let mut totals = std::collections::BTreeMap::new();
        for (i, row) in catalog.entries.iter().enumerate() {
            let matched = match row.kind.as_str() {
                "MID" | "VAG" | "PCM" | "SF2" | "SEQ" | "VAB" | "VH" | "VB" => {
                    !catalog.tracks(i).is_empty()
                }
                "CLUT" | "TIM" | "IMG" | "FNT" | "H" | "BDF" => catalog.image(i).is_some(),
                "GPL" => {
                    catalog.image(i).is_some()
                        && super::super::visual::palette(&Path::new(&root).join(&row.path)).is_ok()
                }
                "OBJ" | "MTL" | "MAP" => catalog.model(i).is_some() && catalog.grid(i).is_some(),
                "EMI8" => catalog.decoded(i).is_some(),
                "GLB" => {
                    let (layout, _) = catalog.grid(i).expect("missing area sidecar");
                    super::super::visual::grid(&Path::new(&root).join(&layout.path), None).is_ok()
                }
                "EMI0" if row.path.contains("/area-cells/") => {
                    let (layout, area) = catalog.grid(i).expect("missing cell layout");
                    let path = Path::new(&root).join(&area.expect("missing area metadata").path);
                    let (_, note) = super::super::visual::grid(
                        &Path::new(&root).join(&layout.path),
                        Some(&path),
                    )
                    .unwrap();
                    note.starts_with("Battle grid")
                }
                _ => continue,
            };
            let pair = totals.entry(row.kind.clone()).or_insert((0usize, 0usize));
            pair.0 += usize::from(matched);
            pair.1 += 1;
        }
        eprintln!("{totals:?}");
        for key in totals.keys() {
            let count = totals[key];
            assert_eq!(count.0, count.1, "Missing {key} companion")
        }
    }
}
