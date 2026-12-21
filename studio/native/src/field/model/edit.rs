use super::{Area, Contents, EncounterBlock, SceneRecord, TileField, setup};
use bof3_formats::encounter::{EMPTY_SLOT, ENCOUNTER_BYTES, ENCOUNTER_ENEMIES, put_encounter};
use bof3_formats::{script::program::StepAt, sprite::Step};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Edit {
    Code(usize, u8),
    Corner(usize, usize, i8),
    Raise(usize, i8),
    Adjustment(usize, u8),
    Grid(usize, u16),
    Tile(usize, TileField, u32),
    Battle(usize, u8),
    ActorPosition(usize, u16, u16),
    ActorFacing(usize, u8),
    ActorScene(usize, u16),
    /// Recipient index and an original direct destination on this map.
    Exit(usize, usize),
    Scene(usize, SceneRecord),
    Motion(StepAt, Step),
    /// Slots 0–7 hold enemy indices or 255 for empty. Slot 8 is the formation weight.
    Encounter(usize, usize, u8),
}

impl Contents {
    fn apply(&mut self, edit: Edit, original: &Self) -> Result<(), String> {
        use Edit::*;
        let map = &mut self.bundle;
        let cell = |i: usize| {
            if i < map.cells.len() {
                Ok(i)
            } else {
                Err("Cell outside this map")
            }
        };
        match edit {
            Code(i, value) => map.codes[cell(i)?] = value,
            Corner(i, corner, value) => {
                let item = map.cells.get_mut(i).ok_or("Cell outside this map")?;
                *item
                    .heights
                    .get_mut(corner)
                    .ok_or("Choose a corner from 0 to 3")? = value;
            }
            Raise(i, steps) => {
                let item = map.cells.get_mut(i).ok_or("Cell outside this map")?;
                for height in &mut item.heights {
                    *height = height
                        .checked_add(steps)
                        .ok_or("Corner heights range from -128 to 127")?;
                }
            }
            Adjustment(i, value) => {
                let table = map
                    .heights
                    .as_mut()
                    .ok_or("This area generates its height adjustments at runtime")?;
                table[cell(i)?] = value;
            }
            Grid(i, index) => {
                if index != 0 && usize::from(index) >= map.records.len() {
                    return Err(format!("Missing tile descriptor {index}"));
                }
                map.grid[cell(i)?] = index;
            }
            Tile(index, field, value) => {
                let word = map
                    .records
                    .get_mut(index)
                    .ok_or("Missing tile descriptor")?;
                *word = field.set(*word, value).ok_or_else(|| {
                    format!(
                        "{} requires a value from 0 to {}",
                        field.label(),
                        (1u32 << field.bits().1) - 1
                    )
                })?;
            }
            Battle(i, value) => self
                .battle
                .set(map.width, map.height, i, value)
                .map_err(|error| error.to_string())?,
            ActorPosition(i, _, _) | ActorFacing(i, _) | ActorScene(i, _) => {
                self.place(i, edit, original)?
            }
            Exit(recipient, donor) => self.exits.as_mut().map_err(|error| error.clone())?.copy(
                &mut self.program,
                recipient,
                donor,
            )?,
            Scene(i, row) => self.set_scene(i, row, original)?,
            Motion(at, step) => {
                std::sync::Arc::make_mut(self.bank.as_mut().map_err(|e| e.clone())?)
                    .set_step(at, step)?
            }
            Encounter(i, slot, value) => self.set_encounter(i, slot, value)?,
        }
        Ok(())
    }

    fn place(&mut self, index: usize, edit: Edit, original: &Self) -> Result<(), String> {
        let actor = self
            .actors
            .as_mut()
            .map_err(|e| e.clone())?
            .get_mut(index)
            .ok_or("Missing actor")?;
        let record = &actor.record;
        self.program = match edit {
            Edit::ActorPosition(_, x2, y2) => {
                // Half-cell blockers occupy both adjacent cells at spawn.
                let initial = record
                    .placement(&original.program)
                    .ok_or("This record has no position")?;
                if (x2, y2) != (initial.x2, initial.y2)
                    && (x2.div_ceil(2) >= u16::from(self.bundle.width)
                        || y2.div_ceil(2) >= u16::from(self.bundle.height))
                {
                    return Err("Actor position outside this map".into());
                }
                // A stored half-cell may use any nonzero byte. Base each move on
                // the input coordinates so moving back restores the exact operands.
                for field in record
                    .layout()
                    .position
                    .ok_or("This record has no position")?
                {
                    let at = record.at + field;
                    self.program[at] = original.program[at];
                }
                setup::with_position(&self.program, record, x2, y2)
            }
            Edit::ActorFacing(_, facing) => setup::with_facing(&self.program, record, facing),
            Edit::ActorScene(_, id) => {
                if !self.scenes.iter().any(|row| row.id == id) {
                    return Err(format!("Unknown scene ID {id}"));
                }
                setup::with_scene(&self.program, record, id)
            }
            _ => unreachable!("only placement edits are dispatched here"),
        }
        .map_err(|error| error.to_string())?;
        actor.placement = record
            .placement(&self.program)
            .ok_or("This record has no position")?;
        actor.scene = actor
            .placement
            .scene
            .and_then(|id| self.scenes.iter().find(|row| row.id == id).copied());
        Ok(())
    }

    fn set_scene(&mut self, index: usize, row: SceneRecord, original: &Self) -> Result<(), String> {
        let old = self.scenes.get(index).ok_or("Missing scene")?;
        if old.id != row.id {
            return Err("The scene ID is referenced by the area program".into());
        }
        if !matches!(row.texture_page, 7 | 9 | 11 | 13) {
            return Err("Choose sprite page 7, 9, 11 or 13".into());
        }
        if !original
            .scenes
            .iter()
            .any(|other| other.script_section == row.script_section)
        {
            return Err(format!("Unknown script section {}", row.script_section));
        }
        self.scenes[index] = row;
        // AREA009 repeats a scene ID. The setup stream resolves its first row.
        if self.scenes[..index]
            .iter()
            .any(|earlier| earlier.id == row.id)
        {
            return Ok(());
        }
        if let Ok(actors) = &mut self.actors {
            for actor in actors
                .iter_mut()
                .filter(|actor| actor.placement.scene == Some(row.id))
            {
                actor.scene = Some(row);
            }
        }
        Ok(())
    }

    fn set_encounter(&mut self, index: usize, slot: usize, value: u8) -> Result<(), String> {
        let mut block =
            EncounterBlock::parse(&self.encounters).map_err(|error| error.to_string())?;
        let row = block.encounters.get_mut(index).ok_or("Missing encounter")?;
        if slot == ENCOUNTER_ENEMIES {
            row.appearance_rate = value;
        } else {
            if value != EMPTY_SLOT && usize::from(value) >= block.enemies.len() {
                return Err("Choose an enemy from this area or 255 for an empty slot".into());
            }
            *row.enemies.get_mut(slot).ok_or("Missing enemy slot")? = value;
        }
        let start = index * ENCOUNTER_BYTES;
        put_encounter(&mut self.encounters[start..start + ENCOUNTER_BYTES], row)
    }
}

impl Area {
    pub fn edit(&mut self, edit: Edit) -> Result<(), String> {
        self.edit_many([edit])
    }

    pub fn edit_many(&mut self, edits: impl IntoIterator<Item = Edit>) -> Result<(), String> {
        let mut next = self.current.clone();
        for edit in edits {
            next.apply(edit, &self.original)?;
        }
        self.commit(next);
        Ok(())
    }

    fn swap(&mut self, next: Contents) -> Contents {
        let prior = std::mem::replace(&mut self.current, next);
        if prior.bundle.grid != self.bundle.grid || prior.bundle.records != self.bundle.records {
            self.refresh_terrain();
        }
        prior
    }

    fn commit(&mut self, next: Contents) {
        if next == self.current {
            return;
        }
        let prior = self.swap(next);
        self.past.push_back(prior);
        if self.past.len() > 64 {
            self.past.pop_front();
        }
        self.future.clear();
    }

    pub fn reset(&mut self) {
        self.commit(self.original.clone());
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(prior) = self.past.pop_back() else {
            return false;
        };
        let current = self.swap(prior);
        self.future.push(current);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.future.pop() else {
            return false;
        };
        let prior = self.swap(next);
        self.past.push_back(prior);
        true
    }

    pub fn dirty(&self) -> bool {
        self.current != self.original
    }

    pub fn changed_count(&self) -> usize {
        [
            self.bundle != self.original.bundle,
            self.scenes != self.original.scenes,
            self.battle != self.original.battle,
            self.encounters != self.original.encounters,
            self.program != self.original.program,
            self.bank != self.original.bank,
        ]
        .into_iter()
        .filter(|&changed| changed)
        .count()
    }

    /// The archive slot, independent of the order of the entries on this disc.
    pub fn changes(&self) -> Vec<(usize, Vec<u8>)> {
        let mut changes = Vec::new();
        if self.bundle != self.original.bundle {
            changes.push((self.slots.map, self.bundle.encode()));
        }
        if self.battle != self.original.battle {
            changes.push((self.slots.battle, self.battle.encode()));
        }
        if self.scenes != self.original.scenes {
            let mut bytes = (self.scenes.len() as u32).to_le_bytes().to_vec();
            for row in &self.scenes {
                bytes.extend_from_slice(&row.id.to_le_bytes());
                bytes.extend_from_slice(&row.clut_select.to_le_bytes());
                bytes.extend_from_slice(&[
                    row.texture_page,
                    row.texture_v,
                    row.texture_mode,
                    row.script_section,
                ]);
            }
            changes.push((self.slots.scenes, bytes));
        }
        if self.encounters != self.original.encounters {
            changes.push((self.slots.encounters, self.encounters.clone()));
        }
        if self.program != self.original.program {
            changes.push((self.slots.program, self.program.clone()));
        }
        if self.bank != self.original.bank
            && let Ok(bank) = &self.bank
        {
            changes.push((bank.slot, bank.table.encode()));
        }
        changes.sort_by_key(|(slot, _)| *slot);
        changes
    }
}
