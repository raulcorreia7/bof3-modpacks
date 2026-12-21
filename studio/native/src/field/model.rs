//! Editable field data. Reads only the user's in-memory files and returns changed EMI entries.
//! Based on the area model in bof3-tools' bof3-editor, © 2026 Raúl Correia and BOF3
//! contributors, under the same MITNC-1.0 license (see LICENSE).

mod edit;
mod mesh;
pub(super) mod motion;
mod view;

#[cfg(test)]
mod tests;

pub use self::edit::Edit;
pub use self::view::{CELL_PIXELS, Layers};
use crate::archive::{Archive, ENCOUNTERS, ExitTable, MAP, SCENES};
use bof3_emi::replay::{self, Vram, scenes};
pub use bof3_emi::text::codec::name_text as enemy_name;
use bof3_formats::cells::{self, Grid};
pub use bof3_formats::encounter::EncounterBlock;
pub use bof3_formats::field::Zone;
use bof3_formats::field::setup::{self, Placement, Record};
use bof3_formats::field::{AREAS, Executable, FACINGS, GAME_CODE, PROGRAM_ADDRESS, facing_scripts};
pub use bof3_formats::map::MapBundle;
pub use bof3_formats::map::codes::{battle_meaning, is_exit, meaning_of};
pub use bof3_formats::map::draw::TileField;
pub use bof3_formats::scene::SceneRecord;
use bof3_formats::scene::SceneTable;
use image::RgbaImage;
use std::collections::VecDeque;
use std::ops::Deref;

pub fn area_number(path: &str) -> Option<usize> {
    scenes::area_id(&path.replace('\\', "/").to_ascii_uppercase())
        .map(usize::from)
        .filter(|&id| id < AREAS)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Actor {
    pub record: Record,
    pub placement: Placement,
    pub scene: Option<SceneRecord>,
}

impl Actor {
    fn read(record: Record, program: &[u8], scenes: &[SceneRecord]) -> Option<Self> {
        let placement = record.placement(program)?;
        let scene = placement
            .scene
            .and_then(|id| scenes.iter().find(|row| row.id == id).copied());
        Some(Self {
            record,
            placement,
            scene,
        })
    }
}

/// One revision. A paint stroke is committed as a unit after all its edits validate.
#[derive(Clone, PartialEq, Eq)]
pub struct Contents {
    pub bundle: MapBundle,
    pub scenes: Vec<SceneRecord>,
    pub actors: Result<Vec<Actor>, String>,
    exits: Result<ExitTable, String>,
    battle: Grid,
    encounters: Vec<u8>,
    program: Vec<u8>,
    bank: Result<std::sync::Arc<motion::Bank>, String>,
}

struct Slots {
    map: usize,
    scenes: usize,
    battle: usize,
    encounters: usize,
    program: usize,
}

pub struct Area {
    slots: Slots,
    original: Contents,
    current: Contents,
    past: VecDeque<Contents>,
    future: Vec<Contents>,
    pub zones: Result<Vec<Zone>, String>,
    pub facings: Option<[[i32; 2]; FACINGS]>,
    pub facing_scripts: Option<[[u8; 2]; FACINGS]>,
    pub textured: usize,
    pub unwritten: usize,
    reference: motion::Reference,
    stage: bof3_formats::sprite::Stage,
    terrain: RgbaImage,
}

// Inspectors may read the current revision. Writes go through edit_many so that
// undo, the preview and the exported entries always describe the same revision.
impl Deref for Area {
    type Target = Contents;

    fn deref(&self) -> &Contents {
        &self.current
    }
}

fn replay_archive(archive: &Archive) -> Result<replay::Archive<'_>, String> {
    let entries = archive.entries();
    let payloads = (0..entries.len())
        .map(|slot| archive.raw(slot))
        .collect::<Result<_, _>>()?;
    Ok(replay::Archive { entries, payloads })
}

fn replay_field(archive: &Archive, first: Option<&[u8]>) -> Result<Vram, String> {
    let scene = scenes::field(archive.path());
    let first = first
        .map(|bytes| Archive::parse(scenes::FIRST, bytes.to_vec()))
        .transpose()?;
    let mut startup = first.as_ref().map(replay_archive).transpose()?;
    let mut field = Some(replay_archive(archive)?);
    Ok(Vram::replay(&scene.steps, &mut |path| {
        if path == scenes::FIRST {
            startup.take()
        } else {
            field.take()
        }
    }))
}

fn scripts(bytes: &[u8]) -> Result<[[u8; 2]; FACINGS], String> {
    let game = Archive::parse("BIN/ETC/GAME.EMI", bytes.to_vec())?;
    facing_scripts(game.decoded(game.slot_at(GAME_CODE)?)?).map_err(|error| error.to_string())
}

fn read_actors(
    archive: &Archive,
    exe: &[u8],
    program: &[u8],
    scenes: &[SceneRecord],
) -> Result<Vec<Actor>, String> {
    let start = archive
        .setup_offset(exe)
        .ok_or("The area setup pointer is outside its program")?;
    let stream = setup::walk(program, start).map_err(|error| error.to_string())?;
    Ok(stream
        .records
        .into_iter()
        .filter_map(|record| Actor::read(record, program, scenes))
        .collect())
}

impl Area {
    pub fn read(
        area: usize,
        archive: &Archive,
        exe: Option<&[u8]>,
        game: Option<&[u8]>,
        first: Option<&[u8]>,
    ) -> Result<Self, String> {
        if area_number(archive.path()) != Some(area) {
            return Err(format!("{} is not area {area:03}", archive.path()));
        }
        let slots = Slots {
            map: archive.slot_at(MAP)?,
            scenes: archive.slot_at(SCENES)?,
            battle: archive.slot_at(cells::LOAD_ADDRESS)?,
            encounters: archive.slot_at(ENCOUNTERS)?,
            program: archive.slot_at(PROGRAM_ADDRESS)?,
        };
        let map = archive.decoded(slots.map)?;
        let bundle = MapBundle::decode(map).map_err(|error| error.to_string())?;
        if bundle.encode() != map {
            return Err("The map cannot be encoded without changing its layout".into());
        }
        let battle =
            Grid::decode(archive.decoded(slots.battle)?).map_err(|error| error.to_string())?;
        battle
            .cells(bundle.width, bundle.height)
            .map_err(|error| error.to_string())?;
        let scenes = SceneTable::decode(archive.decoded(slots.scenes)?)
            .map_err(|error| error.to_string())?
            .records()
            .to_vec();
        let program = archive.decoded(slots.program)?.to_vec();
        let encounters = archive.decoded(slots.encounters)?.to_vec();
        EncounterBlock::parse(&encounters).map_err(|error| error.to_string())?;
        let raw = exe.ok_or_else(|| {
            "Choose SLUS_004.22 to load actors, exits and encounter zones".to_owned()
        });
        let exits = raw.clone().and_then(|bytes| archive.exits(bytes, &bundle));
        let actors = raw
            .clone()
            .and_then(|bytes| read_actors(archive, bytes, &program, &scenes));
        let bank = raw.clone().and_then(|exe| motion::Bank::read(archive, exe));
        let exe = raw.and_then(|bytes| Executable::new(bytes).map_err(|error| error.to_string()));
        let zones = exe
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|exe| exe.zones(area).map_err(|error| error.to_string()));
        let current = Contents {
            bundle,
            scenes,
            actors,
            exits,
            battle,
            encounters,
            program,
            bank: bank.map(std::sync::Arc::new),
        };
        let mut field = Self {
            slots,
            reference: motion::Reference::from_disc(&current),
            original: current.clone(),
            current,
            past: VecDeque::new(),
            future: Vec::new(),
            zones,
            facings: exe.ok().and_then(|exe| exe.facing_steps().ok()),
            facing_scripts: game.map(scripts).transpose()?,
            textured: 0,
            unwritten: 0,
            stage: bof3_formats::sprite::Stage::resident(
                replay_field(archive, first)?,
                bof3_formats::sprite::Placement::default(),
            ),
            terrain: RgbaImage::default(),
        };
        field.refresh_terrain();
        Ok(field)
    }

    pub fn width(&self) -> usize {
        usize::from(self.bundle.width)
    }

    pub fn height(&self) -> usize {
        usize::from(self.bundle.height)
    }

    pub fn column_row(&self, cell: usize) -> (usize, usize) {
        (cell % self.width(), cell / self.width())
    }

    pub fn cell(&self, x: usize, y: usize) -> Option<usize> {
        (x < self.width() && y < self.height()).then(|| y * self.width() + x)
    }

    pub(crate) fn exit_table(&self) -> Result<&ExitTable, &str> {
        self.current.exits.as_ref().map_err(String::as_str)
    }

    pub fn exits(&self) -> Vec<usize> {
        (0..self.bundle.cells.len())
            .filter(|&i| is_exit(self.bundle.codes[i]))
            .collect()
    }

    pub fn actor_list(&self) -> &[Actor] {
        self.actors.as_deref().unwrap_or_default()
    }

    pub(in crate::field) fn vram(&self) -> &Vram {
        &self.stage.vram
    }

    pub fn battle_value(&self, cell: usize) -> Option<u8> {
        self.battle
            .cells(self.bundle.width, self.bundle.height)
            .ok()?
            .get(cell)
            .copied()
    }

    pub fn encounter_block(&self) -> Option<EncounterBlock> {
        EncounterBlock::parse(&self.encounters).ok()
    }

    pub fn zones_at(&self, cell: usize) -> Vec<(usize, Zone)> {
        if cell >= self.bundle.cells.len() {
            return Vec::new();
        }
        let (x, y) = self.column_row(cell);
        self.zones
            .as_deref()
            .unwrap_or_default()
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, zone)| zone.holds(x as u8, y as u8))
            .collect()
    }
}
