//! The two published EQ auditions share one sample clock.
use super::assets::Load;
use crate::{Project, audio::Player, media::Volume, ui::*};
use rune::{El, Tx, spacer};
use std::time::Duration;

const RATE: u32 = 44_100;
const FRAMES: usize = 12 * RATE as usize;

pub(super) fn decode(bytes: Vec<u8>) -> Result<Vec<i16>, String> {
    let mut reader = hound::WavReader::new(&bytes[..]).map_err(|e| e.to_string())?;
    let spec = reader.spec();
    if spec.channels != 2
        || spec.bits_per_sample != 16
        || spec.sample_rate != RATE
        || reader.duration() as usize != FRAMES
        || spec.sample_format != hound::SampleFormat::Int
    {
        return Err("Expected the matched 12-second stereo excerpt.".into());
    }
    let pcm = reader
        .samples::<i16>()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    if pcm.len() != FRAMES * 2 {
        return Err("Incomplete stereo recording.".into());
    }
    Ok(pcm)
}

pub(super) struct Audition {
    tracks: Load<[Vec<i16>; 2]>,
    player: Player,
    active: Option<usize>,
    offset: usize,
    volume: Volume,
}

impl Default for Audition {
    fn default() -> Self {
        Self {
            tracks: Load::Idle,
            player: Player::default(),
            active: None,
            offset: 0,
            volume: Volume::new(55),
        }
    }
}

impl Audition {
    pub fn stop(&mut self) {
        self.active = None;
        self.player.stop();
        self.offset = 0;
    }
    pub fn poll(&mut self, project: &Project, tx: &mut Tx) -> bool {
        if matches!(self.tracks, Load::Idle) {
            self.tracks
                .start(&project.root, super::FILES.sound.clone(), |[a, b]| {
                    Ok([decode(a)?, decode(b)?])
                });
        }
        if self.active.is_some() {
            if self.player.finished() {
                self.stop();
            } else {
                tx.wake_after(Duration::from_millis(75));
            }
            return true;
        }
        self.tracks.poll(tx)
    }

    fn frame(&self) -> usize {
        (self.offset + (self.player.position() * f64::from(RATE)).round() as usize).min(FRAMES)
    }

    fn hear(&mut self, side: usize) -> Result<(), String> {
        let Load::Ready(tracks) = &self.tracks else {
            return Ok(());
        };
        let position = self.frame();
        let switching = self.player.playing() && Some(side) != self.active && position < FRAMES;
        self.offset = if switching { position } else { 0 };
        self.active = None;
        self.player.start(
            &tracks[side][self.offset * 2..],
            RATE,
            2,
            self.volume.percent(),
        )?;
        self.active = Some(side);
        Ok(())
    }

    pub fn controls(&self, narrow: bool) -> El {
        let mut bar = toolbar();
        match &self.tracks {
            Load::Ready(_) => {}
            Load::Failed(e) => {
                return bar
                    .child(txt(e, 12., DANGER).grow(1.).truncate())
                    .child(button("demo.audio.retry", "Retry audio", false, |s| {
                        s.showcase.audio.tracks = Load::Idle
                    }));
            }
            _ => return bar.child(txt("Loading matched audio…", 12., MUTED)),
        }
        for (i, label) in ["Original", "Presence"].into_iter().enumerate() {
            let active = self.active == Some(i);
            let name = if active {
                format!("Stop {label}")
            } else {
                format!("Hear {label}")
            };
            bar = bar.child(button(format!("demo.audio.{i}"), name, active, move |s| {
                s.showcase.pause();
                if active {
                    s.showcase.audio.stop();
                } else if let Err(e) = s.showcase.audio.hear(i) {
                    s.error(e);
                }
            }));
        }
        let time = if self.active.is_some() {
            self.frame() as f32 / RATE as f32
        } else {
            0.
        };
        let sound = self.volume.controls("demo.audio", |s, level| {
            let a = &mut s.showcase.audio;
            a.volume.set_level(level);
            a.player.set_volume(level);
        });
        bar = bar.child(txt(format!("{time:.1} / 12 s"), 12., MUTED));
        if narrow {
            rune::col().w_full().child(bar).child(sound)
        } else {
            bar.child(spacer()).child(sound)
        }
    }
}
