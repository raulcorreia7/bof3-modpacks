//! Shared transport for clips read directly from EMI and prepared sprite frames.
//! Frame numbers are absolute within the sheet. Tags use inclusive endpoints.
use super::data::Tag;
use crate::{Studio, ui::*};
use rune::{El, spacer};
use std::time::Duration;
use web_time::Instant;

#[derive(Clone, Copy)]
pub(crate) struct Clock {
    pub frame: usize,
    pub deadline: Option<Instant>,
    pub speed: f32,
}

pub(crate) enum Control {
    Toggle,
    Seek(usize),
    Speed(f32),
}

pub(super) fn next_frame(tag: &Tag, frame: usize) -> usize {
    if frame == tag.to {
        tag.loop_from.unwrap_or(tag.from)
    } else {
        frame + 1
    }
}

impl Clock {
    pub(super) fn delay(&self, millis: u32) -> Duration {
        Duration::from_millis(millis.into()).div_f32(self.speed)
    }

    pub fn control(&mut self, tag: &Tag, command: Control, duration: impl Fn(usize) -> u32) {
        match command {
            Control::Toggle => {
                if self.deadline.take().is_some() {
                    return;
                }
                if self.frame == tag.to {
                    self.frame = tag.from;
                }
            }
            Control::Seek(frame) => {
                self.frame = frame.clamp(tag.from, tag.to);
                self.deadline = None;
                return;
            }
            Control::Speed(speed) => {
                self.speed = speed;
                if self.deadline.is_none() {
                    return;
                }
            }
        }
        self.deadline = Some(Instant::now() + self.delay(duration(self.frame)));
    }

    pub fn advance(&mut self, tag: &Tag, now: Instant, duration: impl Fn(usize) -> u32) -> bool {
        let Some(mut deadline) = self.deadline else {
            return false;
        };
        if deadline > now {
            return false;
        }
        let before = self.frame;
        // A clip may have a long introduction and a short repeating tail.
        // On a late wake, measure one real cycle and keep its remaining phase.
        let anchor = before.max(tag.loop_from.unwrap_or(tag.from));
        let mut start = None;
        while deadline <= now {
            if self.frame == anchor {
                if let Some(first) = start {
                    let period = deadline.saturating_duration_since(first).as_nanos();
                    if period == 0 {
                        self.deadline = None;
                        return true;
                    }
                    let lag = now.saturating_duration_since(deadline).as_nanos() % period;
                    deadline = now - Duration::from_nanos(lag as u64);
                }
                start = Some(deadline);
            }
            let next = next_frame(tag, self.frame);
            if self.frame == next {
                self.deadline = None;
                return true;
            }
            self.frame = next;
            deadline += self.delay(duration(self.frame));
        }
        self.deadline = Some(deadline);
        before != self.frame
    }

    pub fn poll(&mut self, tag: &Tag, tx: &mut rune::Tx, duration: impl Fn(usize) -> u32) -> bool {
        if self.deadline.is_none() {
            return false;
        }
        let changed = self.advance(tag, Instant::now(), duration);
        if let Some(at) = self.deadline {
            tx.wake_after(at.saturating_duration_since(Instant::now()));
        }
        changed
    }

    pub fn transport(&self, prefix: &str, tag: &Tag, change: fn(&mut Studio, Control)) -> El {
        let count = tag.to - tag.from + 1;
        let previous = if self.frame == tag.from {
            tag.to
        } else {
            self.frame - 1
        };
        let next = if self.frame == tag.to {
            tag.from
        } else {
            self.frame + 1
        };
        let speeds = [0.25, 0.5, 1., 1.5, 2.]
            .map(|v| (v.to_string(), format!("{v}×")))
            .to_vec();
        let scrub = if count > 1 {
            slider(
                format!("{prefix}.frame"),
                self.frame as f32,
                tag.from as f32,
                tag.to as f32,
                move |s, x| change(s, Control::Seek(x.round() as usize)),
            )
            .grow(1.)
            .min_w(0.)
        } else {
            spacer()
        };
        toolbar()
            .child(
                primary(
                    format!("{prefix}.play"),
                    if self.deadline.is_some() {
                        "Pause"
                    } else {
                        "Play"
                    },
                    move |s| change(s, Control::Toggle),
                )
                .w(70.),
            )
            .child(button(
                format!("{prefix}.stepBack"),
                "‹",
                false,
                move |s| change(s, Control::Seek(previous)),
            ))
            .child(scrub)
            .child(button(
                format!("{prefix}.stepForward"),
                "›",
                false,
                move |s| change(s, Control::Seek(next)),
            ))
            .child(txt(
                format!("{} / {count}", self.frame - tag.from + 1),
                13.,
                TEXT,
            ))
            .child(
                select(
                    format!("{prefix}.speed"),
                    format!("{}×", self.speed),
                    speeds,
                    move |s, x| change(s, Control::Speed(x.parse().unwrap_or(1.))),
                )
                .w(82.),
            )
    }
}

#[test]
fn transport_steps_pauses_loops_and_bounds_catch_up() {
    let tag = Tag {
        name: "Cast".into(),
        from: 3,
        to: 6,
        loop_from: Some(5),
    };
    let ms = |_| 100;
    let mut clock = Clock {
        frame: 6,
        deadline: None,
        speed: 1.,
    };
    clock.control(&tag, Control::Toggle, ms);
    assert_eq!(clock.frame, 3);
    let at = clock.deadline.unwrap();
    assert!(clock.advance(&tag, at + Duration::from_millis(300), ms));
    assert_eq!(clock.frame, 5);
    let long = at + Duration::from_secs(8);
    clock.advance(&tag, long, ms);
    assert!(clock.deadline.unwrap() > long);
    clock.control(&tag, Control::Toggle, ms);
    assert!(clock.deadline.is_none());
    clock.control(&tag, Control::Seek(999), ms);
    assert_eq!(clock.frame, 6);
    clock.control(&tag, Control::Speed(2.), ms);
    assert_eq!(clock.delay(100), Duration::from_millis(50));
}

#[test]
fn returning_after_a_stall_keeps_the_phase_of_a_short_loop() {
    let tag = Tag {
        name: "Tail".into(),
        from: 0,
        to: 100,
        loop_from: Some(99),
    };
    let at = Instant::now();
    let mut clock = Clock {
        frame: 98,
        deadline: Some(at),
        speed: 1.,
    };
    let calls = std::cell::Cell::new(0);
    let ms = |frame| {
        calls.set(calls.get() + 1);
        match frame {
            99 => 60,
            100 => 120,
            _ => panic!("intro played twice"),
        }
    };
    let elapsed = Duration::from_millis(180 * 1000 + 105);
    assert!(clock.advance(&tag, at + elapsed, ms));
    assert_eq!(clock.frame, 100);
    assert_eq!(
        clock.deadline,
        Some(at + elapsed + Duration::from_millis(75))
    );
    assert!(calls.get() <= 5);
    assert!(!clock.advance(&tag, at + elapsed + Duration::from_millis(74), ms));
    assert!(clock.advance(&tag, at + elapsed + Duration::from_millis(75), ms));
    assert_eq!(clock.frame, 99);
}
