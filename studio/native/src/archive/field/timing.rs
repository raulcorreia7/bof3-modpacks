//! Keep the directory, aliases, jumps, frame data and record padding intact.
use bof3_formats::{
    animation::{Animation, Step},
    script::ScriptTable,
};

pub(super) const MAX_BYTES: usize = 65_536;

pub(crate) fn check_step(old: Step, new: Step, frames: usize) -> Result<(), String> {
    if [old, new]
        .into_iter()
        .any(|step| step.jump().is_some() || usize::from(step.frame) >= frames)
    {
        return Err("Only normal steps and poses from this clip can be edited.".into());
    }
    Ok(())
}

pub(super) fn validate(original: &[u8], edited: &[u8]) -> Result<(), String> {
    if original.len() != edited.len() || original.len() > MAX_BYTES {
        return Err("Keep the original table length within the 64 KiB area script bank.".into());
    }

    // Follow the original table only. Rebuilding with approved steps also
    // checks unchanged directory words, aliases and padding in one comparison.
    let mut table = ScriptTable::decode(original).map_err(|e| e.to_string())?;
    let mut cursor = table.dir_bytes as usize;
    for (section, part) in table.sections.iter_mut().enumerate() {
        cursor += usize::from(part.table_bytes);
        for (index, record) in part.records.iter_mut().enumerate() {
            let end = cursor + record.len();
            let candidate = edited
                .get(cursor..end)
                .ok_or("Truncated animation record.")?;
            cursor = end;
            if candidate != record {
                copy_steps(record, candidate)
                    .map_err(|e| format!("Section {section} · Clip {index} · {e}"))?;
            }
        }
    }
    if table.encode() != edited {
        return Err("Keep the original script layout, jumps and pose data.".into());
    }
    Ok(())
}

fn copy_steps(record: &mut [u8], candidate: &[u8]) -> Result<(), String> {
    let (anim, _) = Animation::decode(record).map_err(|e| e.to_string())?;
    for (i, &old) in anim.steps.iter().enumerate() {
        let offset = 2 + 2 * i;
        let new = Step {
            delay: candidate[offset],
            frame: candidate[offset + 1],
        };
        if old != new {
            check_step(old, new, anim.frames.len()).map_err(|e| format!("Step {} · {e}", i + 1))?;
            record[offset..offset + 2].copy_from_slice(&candidate[offset..offset + 2]);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bof3_formats::animation::JUMP;
    use bof3_formats::{
        animation::{Cell, Frame, Step, ticks_of},
        script::ScriptSection,
    };

    fn cell(u: u8) -> Cell {
        Cell {
            size: 5,
            x: -8,
            y: -16,
            u,
            v: 0,
        }
    }

    fn record(steps: &[(u8, u8)], frames: usize, padding: &[u8]) -> Vec<u8> {
        let animation = Animation {
            steps: steps
                .iter()
                .map(|&(delay, frame)| Step { delay, frame })
                .collect(),
            frames: (0..frames)
                .map(|index| Frame {
                    cells: vec![cell(index as u8)],
                })
                .collect(),
        };
        let mut bytes = animation.encode();
        bytes.extend_from_slice(padding);
        bytes
    }

    fn table_slots(records: Vec<Vec<u8>>, slots: Vec<u16>) -> Vec<u8> {
        let table_bytes = 2 * slots.len() as u16;
        let mut starts = Vec::with_capacity(records.len());
        let mut at = table_bytes;
        for record in &records {
            starts.push(at);
            at += record.len() as u16;
        }
        let offsets = slots
            .iter()
            .map(|&slot| starts[usize::from(slot)])
            .collect();
        ScriptTable {
            dir_bytes: 4,
            sections: vec![ScriptSection {
                table_bytes,
                offsets,
                slots,
                records,
            }],
        }
        .encode()
    }

    fn table(records: Vec<Vec<u8>>) -> Vec<u8> {
        let slots = (0..records.len() as u16).collect();
        table_slots(records, slots)
    }

    #[test]
    fn timing_and_pose_edits_accept_zero_delay_as_256_ticks() {
        let original = table(vec![record(&[(0, 0), (2, 1), (JUMP, 1)], 2, &[0])]);
        let edited = table(vec![record(&[(4, 1), (0, 0), (JUMP, 1)], 2, &[0])]);
        validate(&original, &edited).unwrap();
        assert_eq!(ticks_of(0), 256);
    }

    #[test]
    fn step_edits_stay_nonjump_and_inside_the_frame_table() {
        let original = table(vec![record(&[(4, 0), (JUMP, 1)], 2, &[])]);
        for edited in [
            record(&[(4, 1), (JUMP, 0)], 2, &[]),
            record(&[(128, 0), (JUMP, 1)], 2, &[]),
            record(&[(4, 2), (JUMP, 1)], 2, &[]),
        ] {
            assert!(validate(&original, &table(vec![edited])).is_err());
        }

        let rare = table(vec![record(&[(4, 2), (JUMP, 1)], 2, &[])]);
        assert!(validate(&rare, &table(vec![record(&[(5, 2), (JUMP, 1)], 2, &[])])).is_err());

        let untouched = table(vec![record(&[(4, 0), (4, 9), (JUMP, 1)], 2, &[])]);
        let edited = table(vec![record(&[(5, 0), (4, 9), (JUMP, 1)], 2, &[])]);
        validate(&untouched, &edited).unwrap();
    }

    #[test]
    fn frames_cells_padding_counts_and_canonical_layout_stay_fixed() {
        let base = record(&[(4, 0), (JUMP, 1)], 2, &[0, 0]);
        let original = table(vec![base.clone()]);

        let mut changed_cell = base.clone();
        let cell_at = 2 + 2 * 2 + 2 * 2 + 1;
        changed_cell[cell_at] ^= 1;
        assert!(validate(&original, &table(vec![changed_cell])).is_err());

        let mut changed_padding = base.clone();
        *changed_padding.last_mut().unwrap() ^= 1;
        assert!(validate(&original, &table(vec![changed_padding])).is_err());

        let mut bad_layout = base.clone();
        let frame_table = 2 + 2 * 2;
        bad_layout[frame_table] = bad_layout[frame_table + 2];
        assert!(validate(&original, &table(vec![bad_layout])).is_err());

        let empty_frames = table(vec![record(&[(4, 0)], 0, &[])]);
        assert!(validate(&empty_frames, &table(vec![record(&[(5, 0)], 0, &[])])).is_err());

        let mut no_steps = Animation {
            steps: Vec::new(),
            frames: vec![Frame {
                cells: vec![cell(0)],
            }],
        }
        .encode();
        no_steps.push(0);
        let mut changed = no_steps.clone();
        *changed.last_mut().unwrap() = 1;
        assert!(validate(&table(vec![no_steps.clone()]), &table(vec![changed])).is_err());
    }

    #[test]
    fn table_offsets_aliases_sizes_and_untouched_raw_records_stay_fixed() {
        let first = record(&[(4, 0), (JUMP, 1)], 2, &[]);
        let second = record(&[(4, 1)], 2, &[]);
        let raw = vec![1, 2, 3];
        let original = table_slots(
            vec![first.clone(), second.clone(), raw.clone()],
            vec![0, 1, 1, 2],
        );

        let edited = table_slots(
            vec![first.clone(), record(&[(5, 1)], 2, &[]), raw.clone()],
            vec![0, 1, 1, 2],
        );
        validate(&original, &edited).unwrap();

        let alias = table_slots(
            vec![first.clone(), second.clone(), raw.clone()],
            vec![0, 1, 0, 2],
        );
        assert!(validate(&original, &alias).is_err());

        let resized = table_slots(
            vec![first.clone(), record(&[(4, 1)], 2, &[0]), raw.clone()],
            vec![0, 1, 1, 2],
        );
        assert!(validate(&original, &resized).is_err());

        let changed_raw = table_slots(vec![first, second, vec![1, 2, 4]], vec![0, 1, 1, 2]);
        assert!(validate(&original, &changed_raw).is_err());
    }
}
