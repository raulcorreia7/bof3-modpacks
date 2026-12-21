//! One audible side at a time. Switches follow source seconds, including
//! between native WAVs and FLAC masters with different sample rates.
use super::{Compare, Lane, Side};
use crate::{
    audio::Player,
    media::{Volume, recording::Samples},
    ui::*,
};
use rune::{El, Pixels, Tx, col, spacer};
use std::time::Duration;

pub(super) struct Clip {
    audio: Samples,
    waveform: Pixels,
}

impl Clip {
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        Samples::decode(bytes).map(Self::from_samples)
    }

    pub fn from_samples(audio: Samples) -> Self {
        let mut pixels = image::RgbaImage::new(480, 108);
        let width = audio.pcm.len() as u64;
        for x in 0..480 {
            let start = (x * width / 480) as usize;
            let end = ((x + 1) * width).div_ceil(480) as usize;
            let peak = audio.pcm[start..end]
                .iter()
                .map(|s| s.unsigned_abs())
                .max()
                .unwrap_or_default();
            let height = (u32::from(peak) * 54 / 32768).max(1);
            for y in 54 - height..54 + height {
                pixels.put_pixel(x as u32, y, image::Rgba([188, 179, 255, 255]));
            }
        }
        Self {
            audio,
            waveform: Pixels::from_rgba(480, 108, pixels.into_raw()),
        }
    }

    pub fn view(&self) -> El {
        let clip = &self.audio;
        let info = format!(
            "{} Hz · {} ch · {:.2} s",
            clip.rate,
            clip.channels,
            clip.duration()
        );
        col()
            .w_full()
            .min_h(0.)
            .gap(6.)
            .items_center()
            .child(picture(&self.waveform).w_full().h(104.))
            .child(txt(info, 13., TEXT))
    }

    pub(super) fn slice(&self, seconds: f64) -> &[i16] {
        let clip = &self.audio;
        let frame = (seconds * f64::from(clip.rate)).round() as usize;
        &clip.pcm[(frame * clip.channels).min(clip.pcm.len())..]
    }

    fn rate(&self, speed: f64) -> u32 {
        (f64::from(self.audio.rate) * speed).round() as u32
    }
}

pub(super) struct Audition {
    player: Player,
    side: Side,
    offset: f64,
    running: bool,
    repeat: bool,
    speed: f64,
    volume: Volume,
}

impl Default for Audition {
    fn default() -> Self {
        Self {
            player: Player::default(),
            side: Side::A,
            offset: 0.,
            running: false,
            repeat: false,
            speed: 1.,
            volume: Volume::new(60),
        }
    }
}

impl Audition {
    pub fn reset(&mut self) {
        self.player.stop();
        self.offset = 0.;
        self.running = false;
        self.side = Side::A;
        self.speed = 1.;
    }

    fn position(&self) -> f64 {
        self.offset + self.player.position() * self.speed
    }

    fn cue(&mut self, second: f64) {
        self.player.stop();
        self.running = false;
        self.offset = second.max(0.);
    }

    fn play(&mut self, clip: &Clip) -> Result<(), String> {
        if clip.slice(self.offset).is_empty() {
            self.offset = 0.;
        }
        self.player.start(
            clip.slice(self.offset),
            clip.rate(self.speed),
            clip.audio.channels as u16,
            self.volume.percent(),
        )?;
        self.running = true;
        Ok(())
    }

    pub fn poll(&mut self, lanes: &[Lane; 2], tx: &mut Tx) -> Result<bool, String> {
        let Some(clip) = lanes[self.side as usize].preview.audio() else {
            if let Some(side) = Side::BOTH
                .into_iter()
                .find(|&side| lanes[side as usize].preview.audio().is_some())
            {
                self.side = side;
                return Ok(true);
            }
            return Ok(false);
        };
        if !self.running {
            return Ok(false);
        }
        if self.player.finished() {
            self.cue(clip.audio.duration());
            if self.repeat {
                self.play(clip)?;
            }
        }
        tx.wake_after(Duration::from_millis(40));
        Ok(true)
    }
}

impl Compare {
    fn listen(&mut self, side: Side, speed: f64, start: bool) {
        let Some(clip) = self.lanes[side as usize].preview.audio() else {
            return;
        };
        let a = &mut self.audio;
        a.cue(a.position().min(clip.audio.duration()));
        a.side = side;
        a.speed = speed;
        if start && let Err(e) = a.play(clip) {
            self.message = e;
        }
    }

    pub(super) fn transport(&self, compact: bool) -> Option<El> {
        let a = &self.audio;
        let side = a.side;
        let clip = self.lanes[side as usize].preview.audio()?;
        let duration = clip.audio.duration();
        let pos = a.position().min(duration);
        let mut bar = toolbar().child(primary(
            "compare.audio.play",
            if a.running { "Pause" } else { "Play" },
            |s| {
                let a = &s.compare.audio;
                s.compare.listen(a.side, a.speed, !a.running);
            },
        ));
        if self.lanes.iter().all(|l| l.preview.audio().is_some()) {
            bar = bar.child(segments(
                "compare.audio.side",
                "Listen to recording",
                &["A", "B"],
                side as usize,
                |s, i| {
                    let a = &s.compare.audio;
                    s.compare.listen(Side::BOTH[i], a.speed, a.running);
                },
            ));
        }
        let rates = [0.5, 0.75, 1., 1.25, 1.5, 2.]
            .into_iter()
            .filter(|&rate| {
                self.lanes
                    .iter()
                    .filter_map(|l| l.preview.audio())
                    .all(|c| (8000..=96000).contains(&c.rate(rate)))
            })
            .map(|r| (r.to_string(), format!("{r}×")))
            .collect();
        bar = bar
            .child(button("compare.audio.repeat", "Loop", a.repeat, |s| {
                s.compare.audio.repeat = !s.compare.audio.repeat;
            }))
            .child(
                select(
                    "compare.audio.speed",
                    format!("{}×", a.speed),
                    rates,
                    |s, r| {
                        let a = &s.compare.audio;
                        s.compare.listen(a.side, r.parse().unwrap_or(1.), a.running);
                    },
                )
                .w(82.),
            )
            .child(spacer());
        let seek = slider(
            "compare.audio.position",
            (pos / duration) as f32,
            0.,
            1.,
            move |s, t| {
                s.compare.audio.cue(f64::from(t) * duration);
            },
        )
        .grow(1.)
        .help("Pause and seek the recording");
        let text = format!("{pos:.2} / {duration:.2} s");
        let sound = a.volume.controls("compare.audio", |s, level| {
            let a = &mut s.compare.audio;
            a.volume.set_level(level);
            a.player.set_volume(level);
        });
        let controls = if compact {
            col().w_full().gap(3.).child(bar).child(sound)
        } else {
            bar.child(sound)
        };
        Some(
            col()
                .w_full()
                .gap(4.)
                .child(toolbar().child(seek).child(txt(text, 12., TEXT)))
                .child(controls),
        )
    }
}
