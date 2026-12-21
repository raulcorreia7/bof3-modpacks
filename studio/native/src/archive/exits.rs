//! Area_RequestLinkAtCell walks GameLocale records in reverse order. Direct
//! targets are fixed-point positions. Conditional lists end in a fallback.
use super::field::{AreaLoad, pointer};
use bof3_formats::{field::AREAS, map::MapBundle};
use psx_formats::bytes::u16_le;

const ROW: usize = 12;
const CHOICE: usize = 10;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ExitTarget {
    pub area: u16,
    pub x2: u16,
    pub y2: u16,
    pub facing: u8,
    pub condition: Option<[u8; 2]>,
}

impl ExitTarget {
    fn read(bytes: &[u8], condition: Option<[u8; 2]>) -> Self {
        Self {
            area: u16_le(bytes, 0),
            x2: u16_le(bytes, 2) >> 7,
            y2: u16_le(bytes, 4) >> 7,
            facing: bytes[8],
            condition,
        }
    }

    fn supported(self, source: usize, map: &MapBundle) -> bool {
        usize::from(self.area) < AREAS
            && self.facing & 15 < 8
            && (usize::from(self.area) != source
                || (self.x2.div_ceil(2) < u16::from(map.width)
                    && self.y2.div_ceil(2) < u16::from(map.height)))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Exit {
    pub x: u8,
    pub y: u8,
    pub span: u8,
    pub vertical: bool,
    pub conditional: bool,
    pub editable: bool,
    pub destinations: Vec<ExitTarget>,
    original: Option<ExitTarget>,
}

impl Exit {
    pub fn holds(&self, x: usize, y: usize) -> bool {
        let (cx, cy, span) = (self.x as usize, self.y as usize, self.span as usize);
        if self.vertical {
            x == cx && (cy..cy + span).contains(&y)
        } else {
            y == cy && (cx..cx + span).contains(&x)
        }
    }

    fn read(bytes: &[u8; ROW], data: &[u8], load: AreaLoad, map: &MapBundle) -> Self {
        let [x, y, ..] = *bytes;
        let (vertical, span) = (bytes[8] != 0, bytes[9]);
        let conditional = u16_le(bytes, 2) == u16::MAX;
        let mut original = None;
        let destinations = if conditional {
            choices(data, load.offset, u16_le(bytes, 4) as usize).unwrap_or_default()
        } else {
            let target = ExitTarget::read(&bytes[2..], None);
            let inside = x < map.width
                && y < map.height
                && span > 0
                && match bytes[8] {
                    0 => span <= map.width - x,
                    1 => span <= map.height - y,
                    _ => false,
                };
            if inside && (bytes[4] | bytes[6]) & 127 == 0 && target.supported(load.area, map) {
                original = Some(target);
            }
            vec![target]
        };
        Self {
            x,
            y,
            span,
            vertical,
            conditional,
            editable: false,
            destinations,
            original,
        }
    }
}

fn choices(data: &[u8], load: usize, index: usize) -> Option<Vec<ExitTarget>> {
    let pointers = pointer(data, load + 0x24)?;
    let counts = pointer(data, load + 0x28)?;
    let at = pointer(data, pointers + index * 4)?;
    let tested = usize::from(*data.get(counts + index)?);
    let list = data.get(at..at + (tested + 1) * CHOICE)?;
    Some(
        list.as_chunks::<CHOICE>()
            .0
            .iter()
            .enumerate()
            .map(|(i, row)| ExitTarget::read(row, (i < tested).then_some([row[6], row[7]])))
            .collect(),
    )
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct ExitTable {
    pub rows: Vec<Exit>,
    start: usize,
}

impl ExitTable {
    pub(super) fn read(program: &[u8], load: AreaLoad, map: &MapBundle) -> Result<Self, String> {
        let last = program
            .get(load.offset + 0x30)
            .ok_or("Truncated area load record")?;
        let count = usize::from(*last) + 1;
        let Some(start) = pointer(program, load.offset + 0x20) else {
            return Ok(Self::default());
        };
        // Several retail areas point at the setup stream rather than a table.
        if start < 4 || !start.is_multiple_of(4) || start + count * ROW > load.setup {
            return Ok(Self::default());
        }
        let bytes = program
            .get(start..start + count * ROW)
            .ok_or("Truncated exit table")?;
        let mut rows: Vec<_> = bytes
            .as_chunks::<ROW>()
            .0
            .iter()
            .map(|b| Exit::read(b, program, load, map))
            .collect();
        let mut donors = rows.iter().filter_map(|row| row.original);
        let alternatives = donors
            .next()
            .is_some_and(|first| donors.any(|other| other != first));
        for row in &mut rows {
            row.editable = alternatives && row.original.is_some();
        }
        Ok(Self { rows, start })
    }

    pub fn original(&self, index: usize) -> Option<ExitTarget> {
        self.rows.get(index).filter(|row| row.editable)?.original
    }

    pub fn copy(
        &mut self,
        program: &mut [u8],
        recipient: usize,
        donor: usize,
    ) -> Result<(), String> {
        let target = self
            .original(donor)
            .ok_or("Choose a direct exit on this map")?;
        self.original(recipient).ok_or("This exit is read-only")?;
        let at = self.start + recipient * ROW;
        let row = program
            .get_mut(at..at + ROW)
            .ok_or("Truncated exit table")?;
        row[2..4].copy_from_slice(&target.area.to_le_bytes());
        row[4..6].copy_from_slice(&(target.x2 << 7).to_le_bytes());
        row[6..8].copy_from_slice(&(target.y2 << 7).to_le_bytes());
        row[10] = target.facing;
        self.rows[recipient].destinations[0] = target;
        Ok(())
    }

    pub(super) fn apply_destinations(
        mut self,
        allowed: &mut [u8],
        edited: &[u8],
    ) -> Result<(), String> {
        for index in 0..self.rows.len() {
            let at = self.start + index * ROW;
            if allowed[at..at + ROW] == edited[at..at + ROW] {
                continue;
            }
            let target = ExitTarget::read(&edited[at + 2..at + ROW], None);
            let donor = self
                .rows
                .iter()
                .position(|row| row.original == Some(target))
                .ok_or("Choose an existing direct destination on this map")?;
            self.copy(allowed, index, donor)?;
        }
        Ok(())
    }
}
