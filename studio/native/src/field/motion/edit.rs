use super::{Field, Player, Selection};
use crate::{
    field::{Edit, Number},
    ui::*,
};
use bof3_formats::{
    script::program::StepAt,
    sprite::{Step, ticks_of},
};
use rune::{El, col, row};

pub(super) fn delay(ticks: u32) -> Result<u8, String> {
    match ticks {
        1..=127 => Ok(ticks as u8),
        256 => Ok(0),
        _ => Err("Use 1–127 ticks or 256 for the long hold.".into()),
    }
}

impl Field {
    pub(super) fn step_at(&self, selected: Selection, player: &Player) -> StepAt {
        StepAt {
            section: usize::from(selected.record.script_section),
            record: self.motion.index,
            step: player.clip.positions[player.clock.frame],
        }
    }

    fn paused_step(&self, at: StepAt) -> Result<Step, String> {
        let (selected, p) = self.current_motion()?;
        if self.step_at(selected, p) != at || p.clock.deadline.is_some() {
            return Err("Pause on the step you want to edit.".into());
        }
        Ok(p.clip.steps[p.clock.frame])
    }

    pub(in crate::field) fn timing_edit(&self, at: StepAt, ticks: u32) -> Result<Edit, String> {
        let delay = delay(ticks)?;
        Ok(Edit::Motion(
            at,
            Step {
                delay,
                ..self.paused_step(at)?
            },
        ))
    }

    pub(super) fn step_editor(&self, selected: Selection, p: &Player) -> El {
        let step = p.clip.steps[p.clock.frame];
        let note = |label| txt(label, 12., MUTED).w_full().h(48.);
        if p.clock.deadline.is_some() {
            return note("Pause to change this step’s pose or duration.");
        }
        if step.jump().is_some() {
            return note("The game stages this jump as a hold.");
        }
        if usize::from(step.frame) >= p.clip.pose_count {
            return note("Empty cell list · original timing preserved");
        }
        let at = self.step_at(selected, p);
        let ticks = self.number(Number::Ticks(at), "Ticks · 30 Hz", ticks_of(step.delay));
        let count = p.clip.pose_count;
        let poses = select_lazy(
            "field.motion.pose",
            format!("Pose {}", step.frame),
            move |_| {
                (0..count)
                    .map(|i| (i.to_string(), format!("Pose {i}")))
                    .collect()
            },
            move |s, choice| {
                if let Ok(frame) = choice.parse() {
                    match s.field.paused_step(at) {
                        Ok(current) => s.field.edit(Edit::Motion(at, Step { frame, ..current })),
                        Err(e) => s.field.fail(e),
                    }
                }
            },
        );
        let pose = col()
            .gap(3.)
            .child(txt(format!("{count} source poses"), 12., MUTED))
            .child(poses.w_full());
        row()
            .gap(7.)
            .w_full()
            .child(ticks.w(0.).grow(1.))
            .child(pose.w(0.).grow(1.))
    }
}
