//! A single active comparison asks Rune for paced frames. Hidden tools never tick.
use super::{Access, Canvas, Frame, Mode};
use crate::Studio;
use rune::{Easing, Tx};
use std::time::Duration;
use web_time::Instant;

// Each leg has a short hold at both boundaries. Distances are in logical
// pixels so the same on-screen image keeps its pace on a Retina display.
const HOLD: f32 = 0.16;
const EASE: f32 = 0.32;
const APPROACH: f32 = 0.24;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Sweep {
    left: f32,
    right: f32,
    seconds: f32,
}

impl Frame {
    fn sweep(self) -> Option<Sweep> {
        if !self.scale.is_finite()
            || self.scale <= 0.
            || !self.origin.is_finite()
            || !self.image.is_finite()
            || !self.size.is_finite()
        {
            return None;
        }
        let start = self.origin.max(glam::Vec2::ZERO);
        let end = (self.origin + self.image * self.scale).min(self.size);
        let width = end.x - start.x;
        if width < 1. || end.y <= start.y || self.size.x < 1. {
            return None;
        }
        let edge = (width * 0.025).clamp(2., 14.);
        Some(Sweep {
            left: (start.x - edge).max(0.) / self.size.x,
            right: (end.x + edge).min(self.size.x) / self.size.x,
            seconds: (2. + width / 500.).min(4.2),
        })
    }
}

impl Sweep {
    fn progress(self, split: f32) -> f32 {
        ((split - self.left) / (self.right - self.left)).clamp(0., 1.)
    }

    fn split(self, progress: f32) -> f32 {
        self.left + (self.right - self.left) * progress
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Hash)]
pub(super) enum Direction {
    #[default]
    Bounce,
    Loop,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(super) enum Speed {
    Slow,
    #[default]
    Normal,
    Fast,
}

impl Speed {
    fn factor(self) -> f32 {
        match self {
            Self::Slow => 0.5,
            Self::Normal => 1.,
            Self::Fast => 2.,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Slow => "0.5×",
            Self::Normal => "1×",
            Self::Fast => "2×",
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Slow => Self::Normal,
            Self::Normal => Self::Fast,
            Self::Fast => Self::Slow,
        }
    }
}

#[derive(Clone, Copy)]
struct Approach {
    from: f32,
    target: f32,
    fraction: f32,
}

#[derive(Clone, Copy)]
struct Start {
    time: Instant,
    phase: f32,
    approach: Option<Approach>,
}

enum Sample {
    Approaching(Approach),
    Sweeping(f32),
}

#[derive(Default)]
pub(super) struct Motion {
    start: Option<Start>,
    seconds: f32,
    phase: f32,
    pub(super) direction: Direction,
    pub(super) speed: Speed,
}

impl Motion {
    pub(super) fn running(&self) -> bool {
        self.start.is_some()
    }

    pub(super) fn stop(&mut self) {
        self.start = None;
    }

    pub(super) fn toggle_direction(&mut self) {
        self.toggle_direction_at(Instant::now());
    }

    fn toggle_direction_at(&mut self, now: Instant) {
        self.retime(now);
        self.direction = match self.direction {
            Direction::Bounce => Direction::Loop,
            Direction::Loop => Direction::Bounce,
        };
        if self.phase > 1. {
            self.phase = 2. - self.phase;
            if let Some(start) = self.start.as_mut() {
                start.phase = self.phase;
            }
        }
    }

    pub(super) fn cycle_speed(&mut self) {
        self.cycle_speed_at(Instant::now());
    }

    fn cycle_speed_at(&mut self, now: Instant) {
        self.retime(now);
        self.speed = self.speed.next();
    }

    // Sample the old rate at the event time, even between scheduled frames.
    fn retime(&mut self, now: Instant) {
        let Some(start) = self.start else { return };
        let sample = self.sample(start, now.saturating_duration_since(start.time));
        self.start = Some(Start {
            time: now,
            phase: self.phase,
            approach: match sample {
                Sample::Approaching(step) => Some(step),
                Sample::Sweeping(_) => None,
            },
        });
    }

    fn duration(&self) -> f32 {
        if self.seconds == 0. { 3. } else { self.seconds }
    }

    fn begin(&mut self, sweep: Sweep, split: f32) {
        self.seconds = sweep.seconds;
        let progress = sweep.progress(split);
        self.play(progress);
        let edge = sweep.split(progress);
        if (edge - split).abs() > 0.0001
            && let Some(start) = self.start.as_mut()
        {
            start.approach = Some(Approach {
                from: split,
                target: progress,
                fraction: 0.,
            });
        }
    }

    fn play(&mut self, split: f32) {
        // Swap the Bézier axes to start smoothly from a manual position.
        let hold = HOLD / self.duration();
        let phase = hold + Easing::cubic(0., EASE, 1., 1. - EASE).eval(split) * (1. - 2. * hold);
        self.phase = if self.phase > 1. && self.direction == Direction::Bounce {
            2. - phase
        } else {
            phase
        };
        self.start = Some(Start {
            time: Instant::now(),
            phase: self.phase,
            approach: None,
        });
    }

    fn position(&mut self, elapsed: Duration, start: f32) -> f32 {
        let period = if self.direction == Direction::Bounce {
            2.
        } else {
            1.
        };
        self.phase =
            (start + elapsed.as_secs_f32() * self.speed.factor() / self.duration()) % period;
        let hold = HOLD / self.duration();
        let x = 1. - (self.phase - 1.).abs();
        Easing::cubic(EASE, 0., 1. - EASE, 1.).eval(((x - hold) / (1. - 2. * hold)).clamp(0., 1.))
    }

    fn sample(&mut self, start: Start, mut elapsed: Duration) -> Sample {
        if let Some(mut step) = start.approach {
            let duration = APPROACH / self.speed.factor();
            let remaining = Duration::from_secs_f32(duration * (1. - step.fraction));
            if elapsed < remaining {
                step.fraction = (step.fraction + elapsed.as_secs_f32() / duration).min(1.);
                return Sample::Approaching(step);
            }
            elapsed -= remaining;
        }
        Sample::Sweeping(self.position(elapsed, start.phase))
    }

    fn advance(&mut self, sweep: Sweep, start: Start, elapsed: Duration) -> (f32, Duration) {
        let progress = match self.sample(start, elapsed) {
            Sample::Approaching(step) => {
                let t = Easing::EASE_IN_OUT.eval(step.fraction);
                let edge = sweep.split(step.target);
                return (step.from + (edge - step.from) * t, Duration::ZERO);
            }
            Sample::Sweeping(progress) => progress,
        };
        if (self.duration() - sweep.seconds).abs() > 0.005 {
            self.seconds = sweep.seconds;
            self.play(progress);
        }
        let seconds = self.duration();
        let within = self.phase.fract() * seconds;
        let wait = if within < HOLD {
            HOLD - within
        } else if within >= seconds - HOLD {
            seconds - within
                + if self.direction == Direction::Bounce {
                    HOLD
                } else {
                    0.
                }
        } else {
            0.
        };
        (
            sweep.split(progress),
            Duration::from_secs_f32(wait / self.speed.factor()),
        )
    }
}

impl Studio {
    pub(crate) fn pause_wipe(&mut self) {
        if let Some(access) = self.wipe.take() {
            access(self).motion.stop();
        }
    }

    pub(crate) fn poll_wipe(&mut self, tx: &mut Tx) -> bool {
        let Some(access) = self.wipe else {
            return false;
        };
        if self.choice.is_some() || self.close_pending {
            self.pause_wipe();
            return false;
        }
        let canvas = access(self);
        let Some(start) = canvas.motion.start else {
            self.wipe = None;
            return false;
        };
        let Some(sweep) = canvas.frame(canvas.image).sweep() else {
            self.pause_wipe();
            return true;
        };
        let (next, wait) = canvas.motion.advance(sweep, start, start.time.elapsed());
        canvas.split = next;
        canvas.wipe.update(canvas.size, next);
        tx.wake_after(wait);
        false
    }
}

impl Canvas {
    pub(super) fn animate(studio: &mut Studio, access: Access) {
        let playing = access(studio).motion.running();
        studio.pause_wipe();
        if playing {
            return;
        }
        let c = access(studio);
        c.action = None;
        c.pan = false;
        c.mode = Mode::Wipe;
        let Some(sweep) = c.frame(c.image).sweep() else {
            studio.notice("Move the image into view or choose Fit to animate.");
            return;
        };
        c.motion.begin(sweep, c.split);
        studio.wipe = Some(access);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec2;

    fn displayed(width: f32, height: f32) -> Frame {
        Canvas {
            size: Vec2::new(1200., 720.),
            zoom: Some(1.),
            ..Canvas::default()
        }
        .frame(Vec2::new(width, height))
    }

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 0.0001, "{a} ≠ {b}");
    }

    #[test]
    fn visible_pixels_define_the_route_and_timing() {
        let fit = displayed(400., 600.).sweep().unwrap();
        near(fit.left, 390. / 1200.);
        near(fit.right, 810. / 1200.);
        near(fit.seconds, 2.8);
        let tiny = displayed(16., 16.).sweep().unwrap();
        near(tiny.left, 590. / 1200.);
        near(tiny.right, 610. / 1200.);
        let wide = displayed(1720., 300.).sweep().unwrap();
        assert_eq!(
            wide,
            Sweep {
                left: 0.,
                right: 1.,
                seconds: 4.2
            }
        );
        let mut cropped = displayed(600., 300.);
        cropped.origin.x = -150.;
        let clip = cropped.sweep().unwrap();
        near(clip.left, 0.);
        near(clip.right, 461.25 / 1200.);
        near(clip.seconds, 2.9);
        cropped.origin.x = 1300.;
        assert!(cropped.sweep().is_none());
        cropped.origin = Vec2::new(50., -301.);
        assert!(cropped.sweep().is_none());
        assert!(Canvas::default().frame(Vec2::ZERO).sweep().is_none());
        assert!(displayed(0., 0.).sweep().is_none());
    }

    #[test]
    fn holds_skip_frames_and_rates_preserve_the_geometry() {
        let sweep = displayed(500., 600.).sweep().unwrap();
        for direction in [Direction::Bounce, Direction::Loop] {
            for speed in [Speed::Slow, Speed::Normal, Speed::Fast] {
                let mut motion = Motion {
                    speed,
                    direction,
                    ..Motion::default()
                };
                motion.begin(sweep, sweep.left);
                let start = Start {
                    phase: 0.,
                    ..motion.start.unwrap()
                };
                let mut at = |secs: f32| {
                    motion.advance(sweep, start, Duration::from_secs_f32(secs / speed.factor()))
                };
                let (x, sleep) = at(0.05);
                near(x, sweep.left);
                near(sleep.as_secs_f32(), 0.11 / speed.factor());
                let (x, sleep) = at(1.5);
                near(x, 0.5);
                assert!(sleep.is_zero());
                let (x, sleep) = at(2.95);
                near(x, sweep.right);
                let bounce = direction == Direction::Bounce;
                near(
                    sleep.as_secs_f32(),
                    if bounce { 0.21 } else { 0.05 } / speed.factor(),
                );
                near(at(3.).0, if bounce { sweep.right } else { sweep.left });
                near(at(4.5).0, 0.5);
                near(at(6.).0, sweep.left);
            }
        }
    }

    #[test]
    fn a_resize_keeps_progress_and_a_manual_start_outside_eases_in() {
        let sweep = displayed(320., 580.).sweep().unwrap();
        let mut motion = Motion::default();
        motion.begin(sweep, 0.);
        let start = motion.start.unwrap();
        near(motion.advance(sweep, start, Duration::ZERO).0, 0.);
        let (x, _) = motion.advance(sweep, start, Duration::from_secs_f32(APPROACH * 0.5));
        assert!(x > 0. && x < sweep.left);
        near(
            motion
                .advance(sweep, start, Duration::from_secs_f32(APPROACH))
                .0,
            sweep.left,
        );
        let resized = displayed(960., 420.).sweep().unwrap();
        motion.begin(sweep, sweep.split(0.77));
        let (x, _) = motion.advance(resized, motion.start.unwrap(), Duration::ZERO);
        near(x, resized.split(0.77));
        near(motion.duration(), resized.seconds);
        near(
            motion
                .advance(resized, motion.start.unwrap(), Duration::ZERO)
                .0,
            x,
        );
    }

    #[test]
    fn both_patterns_visit_the_full_extents_and_repeat() {
        let mut motion = Motion::default();
        for (t, expected) in [(0., 0.), (1.5, 0.5), (3., 1.), (4.5, 0.5), (6., 0.)] {
            assert!((motion.position(Duration::from_secs_f32(t), 0.) - expected).abs() < 0.0001);
        }
        motion.toggle_direction();
        assert_eq!(motion.position(Duration::from_millis(2900), 0.), 1.);
        assert_eq!(motion.position(Duration::from_secs(3), 0.), 0.);
        motion.cycle_speed();
        assert!((motion.position(Duration::from_millis(750), 0.) - 0.5).abs() < 0.0001);
    }

    #[test]
    fn resume_at_manual_position_without_jumping() {
        for p in [0., 0.05, 0.17, 0.5, 0.87, 1.] {
            let mut motion = Motion::default();
            motion.play(p);
            assert!((motion.position(Duration::ZERO, motion.phase) - p).abs() < 0.0001);
            motion.stop();
            assert!(!motion.running());
        }
    }
    #[test]
    fn a_resize_during_the_approach_tracks_the_new_edge() {
        let sweep = displayed(320., 580.).sweep().unwrap();
        let mut motion = Motion::default();
        motion.begin(sweep, 0.);
        let resized = displayed(960., 420.).sweep().unwrap();
        let elapsed = Duration::from_secs_f32(APPROACH * 0.75);
        let (x, wait) = motion.advance(resized, motion.start.unwrap(), elapsed);
        let t = Easing::EASE_IN_OUT.eval(0.75);
        near(x, resized.left * t);
        assert!(wait.is_zero());
        assert!(x < resized.left);
        let (end, _) = motion.advance(
            resized,
            motion.start.unwrap(),
            Duration::from_secs_f32(APPROACH),
        );
        near(end, resized.left);
    }

    #[test]
    fn changing_speed_or_direction_mid_approach_keeps_the_divider_in_place() {
        let sweep = displayed(320., 580.).sweep().unwrap();
        for speed in [false, true] {
            let mut motion = Motion::default();
            motion.begin(sweep, 0.);
            let start = motion.start.unwrap();
            let elapsed = Duration::from_secs_f32(APPROACH * 0.5);
            let (before, _) = motion.advance(sweep, start, elapsed);
            assert!(before > 0. && before < sweep.left);
            let now = start.time + elapsed;
            if speed {
                motion.cycle_speed_at(now);
            } else {
                motion.toggle_direction_at(now);
            }
            let (after, _) = motion.advance(sweep, motion.start.unwrap(), Duration::ZERO);
            near(after, before);
            assert!(after < sweep.left);
        }
    }

    #[test]
    fn retiming_keeps_elapsed_time_since_the_last_frame() {
        let sweep = displayed(500., 600.).sweep().unwrap();
        let mut motion = Motion::default();
        motion.begin(sweep, sweep.split(0.5));
        let start = motion.start.unwrap();
        let last = Duration::from_secs_f32(0.5);
        let click = Duration::from_secs_f32(0.7);
        let (last_x, _) = motion.advance(sweep, start, last);
        let mut expected = Motion {
            start: Some(start),
            seconds: motion.seconds,
            phase: motion.phase,
            direction: motion.direction,
            speed: motion.speed,
        };
        let (expected_x, _) = expected.advance(sweep, start, click);
        assert!((expected_x - last_x).abs() > 0.001);
        motion.cycle_speed_at(start.time + click);
        let (x, _) = motion.advance(sweep, motion.start.unwrap(), Duration::ZERO);
        near(x, expected_x);
    }
}
