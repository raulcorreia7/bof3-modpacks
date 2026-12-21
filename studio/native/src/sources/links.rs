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
}
#[derive(Deserialize)]
struct Missing {
    archive: String,
    enemy_id: u16,
    name: String,
}

pub(super) fn parse(bytes: &[u8]) -> Result<Areas, String> {
    let report: Report = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let mut areas = Areas::new();
    for (bank, enemy) in report.sheets {
        let id = enemy.enemy_id;
        let variant = bank
            .strip_prefix(&format!("enemy_{id:03}_"))
            .filter(|s| s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit()))
            .ok_or("Invalid enemy sheet ID.")?;
        let label = format!("{} · #{id:03} · variant {variant}", enemy.name);
        let sheet = format!("{bank}-s0");
        for origin in enemy.origins {
            let cast = areas.entry(origin.archive).or_default();
            if !cast.sheets.iter().any(|(s, _)| s == &sheet) {
                cast.sheets.push((sheet.clone(), label.clone()));
            }
        }
    }
    for entry in report.unmapped {
        let cast = areas.entry(entry.archive).or_default();
        cast.missing
            .push(format!("{} · #{:03}", entry.name, entry.enemy_id));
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
