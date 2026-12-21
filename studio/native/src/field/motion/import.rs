//! A timing file can change only the pose or duration of an existing normal step.
use super::{Field, edit::delay};
use crate::field::Edit;
use bof3_formats::{
    script::program::StepAt,
    sprite::{Step, TICK_MICROS, duration_ms, ticks_of},
};
use serde_json::Value;

fn changed_delay(old: u8, ticks: u32, millis: u32) -> Result<u8, String> {
    let ticks_changed = ticks != ticks_of(old);
    if millis == duration_ms(old) {
        return if ticks_changed { delay(ticks) } else { Ok(old) };
    }
    let from_time = (f64::from(millis) * 1000. / TICK_MICROS).round() as u32;
    if ticks_changed && ticks != from_time {
        return Err("Tick count and duration disagree.".into());
    }
    delay(from_time)
}

// Restore approved properties before comparing the complete document. This
// checks the source revision, step order, geometry and loop without duplicating
// the export schema.
fn take_number(data: &mut Value, path: &str, old: u32) -> Result<u32, String> {
    let slot = data
        .pointer_mut(path)
        .ok_or_else(|| format!("Missing {path}."))?;
    let value = std::mem::replace(slot, old.into());
    value
        .as_u64()
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| format!("Expected a whole number at {path}."))
}

impl Field {
    fn read_timing(&self, bytes: &[u8]) -> Result<Vec<Edit>, String> {
        if bytes.len() > 256 * 1024 {
            return Err("Timing JSON exceeds 256 KiB.".into());
        }
        let (selection, player) = self.current_motion()?;
        if player.clock.deadline.is_some() {
            return Err("Pause the clip before importing timing.".into());
        }
        let id = self.loaded.as_ref().ok_or("Open an area first.")?.id;
        let mut data: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let clip = &player.clip;
        let target = self.step_at(selection, player);
        let mut edits = Vec::new();
        for (index, &old) in clip.steps.iter().enumerate() {
            let animation = "/meta/bof3/animations/0";
            let pose = take_number(
                &mut data,
                &format!("{animation}/poses/{index}"),
                u32::from(old.frame),
            )?;
            let ticks = take_number(
                &mut data,
                &format!("{animation}/ticks/{index}"),
                ticks_of(old.delay),
            )?;
            let millis = take_number(
                &mut data,
                &format!("/frames/{index}/duration"),
                duration_ms(old.delay),
            )?;
            let new = Step {
                frame: pose.try_into().map_err(|_| "Invalid pose number.")?,
                delay: changed_delay(old.delay, ticks, millis)
                    .map_err(|e| format!("Step {} · {e}", index + 1))?,
            };
            if old != new {
                edits.push(Edit::Motion(
                    StepAt {
                        step: clip.positions[index],
                        ..target
                    },
                    new,
                ));
            }
        }
        if data != self.motion.metadata(id, selection, player) {
            return Err(
                "Export this clip again. Keep the source, layout and loop unchanged.".into(),
            );
        }
        Ok(edits)
    }

    pub(in crate::field) fn import_timing(&mut self, bytes: &[u8]) -> Result<(), String> {
        let edits = self.read_timing(bytes)?;
        if edits.is_empty() {
            self.notice("Timing already matches this clip.");
            return Ok(());
        }
        let count = edits.len();
        let doc = self.loaded.as_mut().ok_or("Open an area first.")?;
        doc.area.edit_many(edits)?;
        self.motion_changed();
        self.notice(format!(
            "Updated {count} steps · Undo restores the previous clip."
        ));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timing_resolves_milliseconds_or_ticks_but_rejects_conflicts() {
        assert_eq!(changed_delay(8, 8, 834).unwrap(), 25);
        assert_eq!(changed_delay(8, 25, 267).unwrap(), 25);
        assert_eq!(changed_delay(8, 25, 834).unwrap(), 25);
        assert_eq!(changed_delay(8, 256, 267).unwrap(), 0);
        assert_eq!(changed_delay(8, 8, 500).unwrap(), 15);
        assert_eq!(changed_delay(128, 128, duration_ms(128)).unwrap(), 128);
        assert!(changed_delay(8, 8, 0).is_err());
        assert!(changed_delay(8, 8, 5000).is_err());
        assert!(changed_delay(8, 23, 834).is_err());
    }
}
