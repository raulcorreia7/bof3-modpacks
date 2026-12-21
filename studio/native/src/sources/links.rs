//! Prepared art is optional. Encounter visuals belong to area actors and
//! their drawing scripts. The similarly named BENEMY banks contain audio.
use super::{
    catalog::folder,
    readers::{self, Job},
};
use crate::storage;
use rune::Tx;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Default)]
pub(super) struct Cast {
    pub sheets: Vec<(String, String)>,
    pub same: Vec<(String, String)>,
    pub missing: Vec<String>,
}

type Areas = BTreeMap<String, Cast>;

#[derive(Default)]
pub(super) struct Links {
    pub sprites: bool,
    pub music: bool,
    pub model: Option<PathBuf>,
    pub data: bool,
    pub movies: bool,
    pub audio: bool,
    maps: bool,
    areas: Option<Areas>,
    job: Option<Job<Areas>>,
}

impl Links {
    pub fn new(project: &crate::Project) -> Self {
        Self {
            sprites: project.has("frames/index.json"),
            music: project.has("music/tracks.json"),
            data: project.has("data/index.json") || project.has("data/index.js"),
            movies: project.has("movies/index.json"),
            audio: project.has("audio/tracks.json"),
            maps: project.has("maps/index.json"),
            ..Default::default()
        }
    }

    pub fn open(&mut self, root: &Path, file: &str) {
        let Some(id) = crate::field::area_number(file) else {
            return;
        };
        let world = folder(file).to_ascii_lowercase();
        let path = root.join(format!("work/t2-prepared/meshes/{world}_area{id:03}.glb"));
        self.model = (self.maps && storage::is_file(&path)).then_some(path);
        let index = root.join("enemy-sources.json");
        if self.sprites && self.job.is_none() && self.areas.is_none() && storage::is_file(&index) {
            self.job = Some(readers::project_file(index, parse));
        }
    }

    pub fn poll(&mut self, tx: &mut Tx) -> Result<bool, String> {
        if self.job.is_none() {
            return Ok(false);
        }
        let Some(result) = readers::take(&mut self.job) else {
            tx.wake_after(Duration::from_millis(32));
            return Ok(false);
        };
        match result {
            Ok(areas) => self.areas = Some(areas),
            Err(error) => {
                self.areas = Some(Areas::new());
                return Err(format!("Enemy links unavailable · {error}"));
            }
        }
        Ok(true)
    }

    pub fn cast(&self, path: &str) -> Option<&Cast> {
        self.areas.as_ref()?.get(path)
    }
}

#[derive(Deserialize)]
struct Report {
    sheets: BTreeMap<String, Enemy>,
    unmapped: Vec<Missing>,
}
#[derive(Deserialize)]
struct Enemy {
    name: String,
    enemy_id: u16,
    origins: Vec<Origin>,
}
#[derive(Deserialize)]
struct Origin {
    archive: String,
    #[serde(default)]
    index: Option<u32>,
}
#[derive(Deserialize)]
struct Missing {
    archive: String,
    enemy_id: u16,
    name: String,
    #[serde(default, rename = "sameRecords")]
    same: Vec<SameRecord>,
}
#[derive(Deserialize)]
struct SameRecord {
    archive: String,
    index: u32,
    sheet: String,
}

fn variant(bank: &str, id: u16) -> Result<(String, &str), String> {
    let prefix = format!("enemy_{id:03}_");
    let variant = bank
        .strip_prefix(&prefix)
        .filter(|s| s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit()))
        .ok_or("Invalid enemy sheet ID.")?;
    Ok((format!("{bank}-s0"), variant))
}

pub(super) fn parse(bytes: &[u8]) -> Result<Areas, String> {
    let report: Report = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let mut areas = Areas::new();
    for (bank, enemy) in &report.sheets {
        let id = enemy.enemy_id;
        let (sheet, variant) = variant(bank, id)?;
        let label = format!("{} · #{id:03} · variant {variant}", enemy.name);
        for origin in &enemy.origins {
            let cast = areas.entry(origin.archive.clone()).or_default();
            if !cast.sheets.iter().any(|(s, _)| s == &sheet) {
                cast.sheets.push((sheet.clone(), label.clone()));
            }
        }
    }
    for entry in &report.unmapped {
        let cast = areas.entry(entry.archive.clone()).or_default();
        cast.missing
            .push(format!("{} · #{:03}", entry.name, entry.enemy_id));
        for record in &entry.same {
            let enemy = report
                .sheets
                .get(&record.sheet)
                .ok_or("Unknown same-record enemy sheet.")?;
            if enemy.enemy_id != entry.enemy_id {
                return Err("Same-record enemy ID mismatch.".into());
            }
            let origin_matches = enemy
                .origins
                .iter()
                .any(|o| o.archive == record.archive && o.index == Some(record.index));
            if !origin_matches {
                return Err("Same-record origin not found.".into());
            }
            let (sheet, variant) = variant(&record.sheet, enemy.enemy_id)?;
            let label = format!(
                "{} · {} #{} · variant {variant}",
                entry.name,
                record.archive.rsplit('/').next().unwrap_or(&record.archive),
                record.index
            );
            if !cast.same.iter().any(|(s, l)| s == &sheet && l == &label) {
                cast.same.push((sheet, label));
            }
        }
    }
    Ok(areas)
}

#[test]
fn enemy_links_group_repeated_origins_and_keep_unresolved_actors() {
    let valid=br#"{"sheets":{"enemy_012_00":{"enemy_id":12,"name":"Worker","origins":[{"archive":"A"},{"archive":"A"},{"archive":"B"}]}},"unmapped":[{"archive":"B","name":"Worker","enemy_id":12}]}"#;
    let areas = parse(valid).unwrap();
    assert_eq!(areas["A"].sheets.len(), 1);
    assert_eq!(areas["A"].sheets[0].0, "enemy_012_00-s0");
    assert_eq!(areas["B"].missing, ["Worker · #012"]);
    let bad = String::from_utf8_lossy(valid).replace("enemy_012_00", "../../bad");
    assert!(parse(bad.as_bytes()).is_err());
}

#[test]
fn same_record_choices_validate_origin_identity_without_marking_local_art() {
    use serde_json::json;
    let valid = json!({
        "sheets": {"enemy_012_00": {
            "enemy_id": 12, "name": "Worker", "origins": [{"archive": "A", "index": 4}]
        }},
        "unmapped": [{
            "archive": "B", "enemy_id": 12, "name": "Worker",
            "sameRecords": [{"archive": "A", "index": 4, "sheet": "enemy_012_00"}]
        }]
    });
    let areas = parse(&serde_json::to_vec(&valid).unwrap()).unwrap();
    assert_eq!(areas["A"].sheets.len(), 1);
    assert!(areas["B"].sheets.is_empty());
    assert_eq!(areas["B"].missing, ["Worker · #012"]);
    assert_eq!(areas["B"].same.len(), 1);
    assert_eq!(areas["B"].same[0].0, "enemy_012_00-s0");
    assert!(areas["B"].same[0].1.contains("A #4"));
    assert!(areas["B"].same[0].1.contains("variant 00"));
    for (field, value) in [
        ("sheet", json!("enemy_099_00")),
        ("index", json!(5)),
        ("archive", json!("C")),
    ] {
        let mut bad = valid.clone();
        bad["unmapped"][0]["sameRecords"][0][field] = value;
        assert!(parse(&serde_json::to_vec(&bad).unwrap()).is_err());
    }
    let mut bad = valid;
    bad["sheets"]["enemy_012_00"]["enemy_id"] = json!(13);
    assert!(parse(&serde_json::to_vec(&bad).unwrap()).is_err());
}
