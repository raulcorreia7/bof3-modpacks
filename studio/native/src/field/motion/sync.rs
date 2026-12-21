//! Both sides sample one playhead. Intro steps play once and the tail repeats
//! at each clip's own pace, even when the browser wakes several cycles late.
use super::{Clip, Control, Player};
use bof3_formats::sprite::{TICK_MICROS, ticks_of};
use rune::Tx;
use std::time::Duration;
use web_time::Instant;

const TICK_SECONDS: f64 = TICK_MICROS / 1_000_000.0;

#[derive(Default)]
pub(super) struct Playhead {
    elapsed: f64,
    sampled: Option<Instant>,
    pub(super) before: usize,
}

// End times are cumulative game ticks, including any nonrepeating intro.
fn sample(ends: &[u32], repeat: usize, elapsed: f64) -> (usize, Option<f64>) {
    let end = f64::from(ends[ends.len() - 1]);
    let start = if repeat == 0 {
        0.
    } else {
        f64::from(ends[repeat - 1])
    };
    let phase = if elapsed >= end {
        start + (elapsed - start) % (end - start)
    } else {
        elapsed
    };
    let step = ends
        .partition_point(|&v| f64::from(v) <= phase)
        .min(ends.len() - 1);
    // A one-frame tail is held. The other side may still have work to do.
    let wait = (step + 1 < ends.len() || repeat != step).then(|| f64::from(ends[step]) - phase);
    (step, wait)
}

impl Player {
    fn advance_to(&mut self, now: Instant) {
        if let Some(last) = self.head.sampled.replace(now)
            && self.clock.deadline.is_some()
        {
            let time = now.saturating_duration_since(last).as_secs_f64();
            self.head.elapsed += time * f64::from(self.clock.speed) / TICK_SECONDS;
        }
    }

    pub(super) fn control(&mut self, command: Control) {
        self.advance_to(Instant::now());
        let seek = matches!(command, Control::Seek(_))
            || (matches!(command, Control::Toggle)
                && self.clock.deadline.is_none()
                && self.clock.frame == self.tag.to);
        self.clock
            .control(&self.tag, command, |i| self.clip.duration(i));
        if seek {
            self.head.elapsed = self.clip.steps[..self.clock.frame]
                .iter()
                .map(|s| f64::from(ticks_of(s.delay)))
                .sum();
        }
    }

    pub(super) fn poll(&mut self, source: Option<&Clip>, tx: &mut Tx) -> bool {
        let now = Instant::now();
        self.advance_to(now);
        let (step, mut next) = sample(&self.clip.ends, self.clip.loop_from, self.head.elapsed);
        let mut before = step;
        if let Some(clip) = source {
            let (frame, other) = sample(&clip.ends, clip.loop_from, self.head.elapsed);
            before = frame;
            next = match (next, other) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
        }
        let changed = (self.clock.frame, self.head.before) != (step, before);
        self.clock.frame = step;
        self.head.before = before;
        let playing = self.clock.deadline.is_some();
        if playing {
            self.clock.deadline = next.map(|ticks| {
                let wait =
                    Duration::from_secs_f64(ticks * TICK_SECONDS / f64::from(self.clock.speed));
                tx.wake_after(wait);
                now + wait
            });
        }
        changed || (playing && next.is_none())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_tracks_keep_their_own_intro_and_loop_over_long_pauses() {
        let source = [8, 15, 27, 33, 43];
        let edit = [25, 32, 44, 50, 60];
        assert_eq!(sample(&source, 0, 9.), (1, Some(6.)));
        assert_eq!(sample(&edit, 0, 9.), (0, Some(16.)));
        assert_eq!(sample(&source, 0, 25.), (2, Some(2.)));
        assert_eq!(sample(&edit, 0, 25.), (1, Some(7.)));
        assert_eq!(sample(&source, 2, 43.), (2, Some(12.)));
        assert_eq!(
            sample(&source, 2, 43. + 28. * 100000. + 12.5),
            (3, Some(5.5))
        );
        assert_eq!(sample(&source, 4, 43.), (4, None));
        assert_eq!(sample(&[256], 0, 1234.), (0, None));
    }
}
