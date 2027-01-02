//! Validate the subset of area data that Enhanced can mount. A standalone EMI
//! may contain additional changes and is exported by the shared archive codec.
#[path = "field_timing.rs"]
mod timing;
use super::{Archive, ExitTable};
use bof3_emi::replay::scenes::area_id;
use bof3_formats::{
    cells::{self, Grid},
    encounter::{self, EncounterBlock},
    field::{AREAS, Executable, PROGRAM_ADDRESS, setup},
    map::{MapBundle, codes::meaning_of, draw::TileField},
    scene::SceneTable,
};
pub(crate) use timing::check_step;

pub(crate) const MAP: u32 = 0x8010_4000;
pub(crate) const SCENES: u32 = 0x800e_3800;
pub(crate) const ENCOUNTERS: u32 = 0x800e_4000;
pub(crate) const SCRIPTS: u32 = 0x800d_3800;
const FIRST_AREA_MODULE: u32 = 52;

#[derive(Clone, Copy, Debug)]
pub(super) struct AreaLoad {
    pub area: usize,
    pub offset: usize,
    pub setup: usize,
}

pub(super) fn pointer(data: &[u8], at: usize) -> Option<usize> {
    let address = u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?);
    let offset = address.checked_sub(PROGRAM_ADDRESS)? as usize;
    (offset < data.len()).then_some(offset)
}

impl Archive {
    /// Keep the area's data offsets without retaining the whole executable.
    pub fn with_executable(mut self, bytes: Option<&[u8]>) -> Self {
        self.load = bytes.and_then(|exe| self.area_load(exe));
        self
    }

    pub(crate) fn setup_offset(&self, exe: &[u8]) -> Option<usize> {
        self.area_load(exe).map(|load| load.setup)
    }

    fn area_load(&self, exe: &[u8]) -> Option<AreaLoad> {
        let id = area_id(self.path())?;
        let area = usize::from(id);
        let load = Executable::new(exe).ok()?.area_load(area).ok()?;
        let offset = load.checked_sub(PROGRAM_ADDRESS)? as usize;
        let program = self.at_address(PROGRAM_ADDRESS).ok()?;
        let module = u32::from_le_bytes(program.get(..4)?.try_into().ok()?);
        let start = pointer(program, offset)?;
        if module != FIRST_AREA_MODULE + u32::from(id)
            || !(4..offset).contains(&start)
            || !start.is_multiple_of(4)
        {
            return None;
        }
        // Never follow a stream into the area load record, even on import.
        setup::walk(&program[..offset], start).ok()?;
        Some(AreaLoad {
            area,
            offset,
            setup: start,
        })
    }

    pub(crate) fn exits(&self, exe: &[u8], map: &MapBundle) -> Result<ExitTable, String> {
        let load = self
            .area_load(exe)
            .ok_or("Missing area load record for exits")?;
        ExitTable::read(self.at_address(PROGRAM_ADDRESS)?, load, map)
    }

    pub(crate) fn slot_at(&self, address: u32) -> Result<usize, String> {
        let mut matches = self
            .entries()
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.file_type == 0 && entry.ram_ptr == address);
        let (index, _) = matches
            .next()
            .ok_or_else(|| format!("Missing entry at {address:#010x}"))?;
        if matches.next().is_some() {
            return Err(format!("Ambiguous entry at {address:#010x}"));
        }
        Ok(index)
    }

    fn at_address(&self, address: u32) -> Result<&[u8], String> {
        self.raw(self.slot_at(address)?)
    }

    pub(super) fn field_entry(&self, address: u32) -> bool {
        area_id(self.path()).is_some_and(|id| usize::from(id) < AREAS)
            && (matches!(
                address,
                MAP | SCENES | ENCOUNTERS | SCRIPTS | cells::LOAD_ADDRESS
            ) || address == PROGRAM_ADDRESS && self.load.is_some())
            && self
                .at_address(address)
                .is_ok_and(|bytes| address != SCRIPTS || bytes.len() <= timing::MAX_BYTES)
    }

    pub(super) fn validate_field(
        &self,
        address: u32,
        original: &[u8],
        edited: &[u8],
    ) -> Result<(), String> {
        let map = MapBundle::decode(self.at_address(MAP)?).map_err(|e| e.to_string())?;
        match address {
            SCRIPTS => {
                SceneTable::decode(self.at_address(SCENES)?).map_err(|e| e.to_string())?;
                timing::validate(original, edited)
            }
            MAP => validate_map(map, edited),
            SCENES => validate_scenes(original, edited),
            ENCOUNTERS => validate_encounters(original, edited),
            cells::LOAD_ADDRESS => validate_battle(&map, original, edited),
            PROGRAM_ADDRESS => {
                let load = self
                    .load
                    .ok_or("Load the disc executable before packing actors")?;
                let scenes =
                    SceneTable::decode(self.at_address(SCENES)?).map_err(|e| e.to_string())?;
                validate_setup(&map, &scenes, load, original, edited)
            }
            _ => Err("Invalid field entry".into()),
        }
    }
}

fn validate_map(mut allowed: MapBundle, edited: &[u8]) -> Result<(), String> {
    let map = MapBundle::decode(edited).map_err(|e| e.to_string())?;
    if (map.width, map.height) != (allowed.width, allowed.height)
        || map.records.len() != allowed.records.len()
        || map.heights.is_some() != allowed.heights.is_some()
    {
        return Err("Keep the original map dimensions and tile table size for Enhanced".into());
    }
    for (cell, &code) in map.codes.iter().take(map.cells.len()).enumerate() {
        if code != allowed.codes[cell] && meaning_of(code).is_none() {
            return Err(format!(
                "Cell {cell} has an unknown terrain code {code:#04x}"
            ));
        }
        allowed.codes[cell] = code;
    }
    for (cell, &tile) in map.grid.iter().enumerate() {
        if tile != allowed.grid[cell] && tile != 0 && usize::from(tile) >= map.records.len() {
            return Err(format!("Cell {cell} points outside the tile table"));
        }
    }
    for (index, &word) in map.records.iter().enumerate() {
        if word != allowed.records[index] && !valid_reference(&allowed, word) {
            return Err(format!(
                "Tile {index} points outside its rectangle or quad table"
            ));
        }
    }
    allowed.cells = map.cells;
    allowed.grid = map.grid;
    allowed.heights = map.heights;
    allowed.records = map.records;
    if allowed.encode() != edited {
        return Err("Unsupported map layout change. Export a standalone EMI instead.".into());
    }
    Ok(())
}

fn valid_reference(map: &MapBundle, word: u32) -> bool {
    let page = TileField::Page.get(word) as usize;
    let tile = TileField::Tile.get(word) as usize;
    match tile >> 8 {
        0 => true,
        1..=7 => (tile & 0xff) < map.rects[page].len(),
        _ => (tile & 0x7ff) < map.quads[page].len(),
    }
}

fn validate_battle(map: &MapBundle, original: &[u8], edited: &[u8]) -> Result<(), String> {
    let mut allowed = Grid::decode(original).map_err(|e| e.to_string())?;
    let grid = Grid::decode(edited).map_err(|e| e.to_string())?;
    let cells = grid
        .cells(map.width, map.height)
        .map_err(|e| e.to_string())?;
    for (index, &value) in cells.iter().enumerate() {
        allowed
            .set(map.width, map.height, index, value)
            .map_err(|e| e.to_string())?;
    }
    if allowed.encode() != edited {
        return Err("Battle changes must be inside the map".into());
    }
    Ok(())
}

fn validate_scenes(original: &[u8], edited: &[u8]) -> Result<(), String> {
    let table = SceneTable::decode(original).map_err(|e| e.to_string())?;
    let changed = SceneTable::decode(edited).map_err(|e| e.to_string())?;
    for (a, b) in table.records().iter().zip(changed.records()) {
        if a == b {
            continue;
        }
        if a.id != b.id || a.script_section != b.script_section {
            return Err("Keep each scene ID and script section for Enhanced".into());
        }
        if !matches!(b.texture_page, 7 | 9 | 11 | 13)
            || !b.texture_v.is_multiple_of(8)
            || !(1..=4).contains(&b.texture_mode)
            || !table
                .records()
                .iter()
                .any(|row| row.clut_select == b.clut_select)
        {
            return Err(format!(
                "Scene {} needs an existing palette, page 7/9/11/13, V aligned to 8 and mode 1–4",
                a.id
            ));
        }
    }
    Ok(())
}

fn validate_encounters(original: &[u8], edited: &[u8]) -> Result<(), String> {
    let block = EncounterBlock::parse(edited).map_err(|e| e.to_string())?;
    if original[encounter::ENEMY_BASE..] != edited[encounter::ENEMY_BASE..] {
        return Err("Only encounter slots and appearance rates are editable in this pack".into());
    }
    for row in block.encounters {
        if row
            .enemies
            .into_iter()
            .any(|v| v != encounter::EMPTY_SLOT && usize::from(v) >= encounter::ENEMIES)
        {
            return Err("Encounter slots must reference an area enemy or be empty".into());
        }
    }
    Ok(())
}

fn validate_setup(
    map: &MapBundle,
    scenes: &SceneTable,
    load: AreaLoad,
    original: &[u8],
    edited: &[u8],
) -> Result<(), String> {
    // Walk the original, never the imported stream. Reproduce only permitted
    // operands so guards, pointers, control flow and all code remain identical.
    let stream = setup::walk(&original[..load.offset], load.setup).map_err(|e| e.to_string())?;
    let mut allowed = original.to_vec();
    if original[..load.setup] != edited[..load.setup] {
        ExitTable::read(original, load, map)?.apply_destinations(&mut allowed, edited)?;
    }
    for record in stream.records {
        if record.bytes(original) == record.bytes(edited) {
            continue;
        }
        let Some(before) = record.placement(original) else {
            continue;
        };
        let Some(after) = record.placement(edited) else {
            continue;
        };
        if (before.x2, before.y2) != (after.x2, after.y2) {
            // A half-cell blocker also writes to the next grid cell.
            if after.x2.div_ceil(2) >= u16::from(map.width)
                || after.y2.div_ceil(2) >= u16::from(map.height)
            {
                return Err("Keep both halves of an actor's placement inside the map".into());
            }
            allowed = setup::with_position(&allowed, &record, after.x2, after.y2)
                .map_err(|e| e.to_string())?;
        }
        if let Some(facing) = after.facing
            && after.facing != before.facing
        {
            allowed = setup::with_facing(&allowed, &record, facing).map_err(|e| e.to_string())?;
        }
        if let Some(scene) = after.scene
            && after.scene != before.scene
        {
            let section = |id| {
                scenes
                    .records()
                    .iter()
                    .find(|row| row.id == id)
                    .map(|row| row.script_section)
            };
            let target = section(scene);
            if target.is_none() || before.scene.and_then(section) != target {
                return Err(format!(
                    "Scene {scene} must exist in the actor's current script section"
                ));
            }
            allowed = setup::with_scene(&allowed, &record, scene).map_err(|e| e.to_string())?;
        }
    }
    if allowed != edited {
        return Err(
            "Only actor placement, scene IDs and validated direct exit targets may change".into(),
        );
    }
    Ok(())
}
