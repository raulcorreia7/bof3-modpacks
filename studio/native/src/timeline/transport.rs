//! An optional PCM clock drives the frame counter. When the source is silent,
//! use elapsed time so a slow paint skips frames without stretching the cast.
use super::{Load, Sequence};
use crate::{
    audio,
    media::{ReviewState, Volume, recording::Samples},
};
use std::path::Path;
use web_time::Instant;

pub(crate) struct Transport {
    pub frame: usize,
    pub repeat: bool,
    pub volume: Volume,
    pub speed: f64,
    pub note: String,
    poster: bool,
    started: Option<(usize, Instant)>,
    pending: Option<Load<Samples>>,
    sound: Option<Samples>,
    player: audio::Player,
}

impl Transport {
    pub(super) fn new(stream: &Sequence, root: &Path) -> Self {
        let duration = stream.len() as f64 / stream.fps;
        let pending = stream
            .audio
            .as_ref()
            .map(|name| Load::file(root.join(name), move |data| decode_sound(&data, duration)));
        Self {
            frame: stream.poster,
            repeat: false,
            volume: Volume::new(65),
            speed: 1.,
            note: String::new(),
            poster: true,
            started: None,
            pending,
            sound: None,
            player: audio::Player::default(),
        }
    }

    pub fn loading(&self) -> bool {
        self.pending.is_some()
    }

    pub fn state(&self) -> ReviewState {
        ReviewState {
            volume: self.volume,
            speed: self.speed as f32,
            repeat: self.repeat,
            frame: (!self.poster).then_some(self.frame as u32),
        }
    }

    pub fn restore(&mut self, stream: &Sequence, state: ReviewState) {
        self.volume = state.volume;
        self.repeat = state.repeat;
        self.speed = f64::from(state.speed);
        if let Some(frame) = state.frame {
            self.seek(stream, frame as usize);
        }
    }

    pub fn audible(&self) -> bool {
        self.sound.is_some()
    }

    pub fn playing(&self) -> bool {
        self.started.is_some()
    }

    pub fn pause(&mut self) {
        self.started = None;
        self.player.stop();
    }

    pub fn volume(&mut self, level: u8) {
        self.volume.set_level(level);
        self.player.set_volume(self.volume.percent());
    }

    pub fn seek(&mut self, stream: &Sequence, frame: usize) {
        self.pause();
        self.poster = false;
        self.frame = frame.min(stream.len() - 1);
    }

    pub fn toggle(&mut self, stream: &Sequence) {
        if self.playing() {
            self.pause();
            return;
        }
        let frame = if self.poster || self.frame + 1 >= stream.len() {
            0
        } else {
            self.frame
        };
        #[cfg(target_arch = "wasm32")]
        if self.loading()
            && let Err(error) = self.player.prime()
        {
            self.note = error;
        }
        self.start(stream, frame);
    }

    pub fn speed(&mut self, stream: &Sequence, speed: f64) {
        self.speed = speed.clamp(0.25, 2.);
        if self.playing() {
            self.start(stream, self.frame);
        }
    }

    fn start(&mut self, stream: &Sequence, frame: usize) {
        self.seek(stream, frame);
        if let Some(sound) = &self.sound {
            let from = sample_offset(frame, stream.fps, sound);
            let rate = (f64::from(sound.rate) * self.speed).round() as u32;
            self.note = if from >= sound.pcm.len() {
                String::new()
            } else {
                self.player
                    .start(
                        &sound.pcm[from..],
                        rate,
                        sound.channels as u16,
                        self.volume.percent(),
                    )
                    .err()
                    .unwrap_or_default()
            };
        }
        self.started = Some((frame, Instant::now()));
    }

    pub(super) fn poll(&mut self, stream: &Sequence) -> bool {
        let changed = self.advance(stream);
        let Some(result) = self.pending.as_mut().and_then(Load::take) else {
            return changed;
        };
        self.pending = None;
        match result {
            Ok(sound) => {
                self.sound = Some(sound);
                // The user can play, scrub or pause before the FLAC arrives.
                // Join the current clock only if playback is still active.
                if self.playing() {
                    self.start(stream, self.frame);
                }
            }
            Err(message) => self.note = format!("Sound unavailable · {message}"),
        }
        true
    }

    fn advance(&mut self, stream: &Sequence) -> bool {
        let Some((frame, start)) = self.started else {
            return false;
        };
        let elapsed = start.elapsed().as_secs_f64();
        let audio = self.player.position();
        let seconds = if self.player.playing() && (audio - elapsed).abs() < 0.25 {
            audio
        } else {
            elapsed
        };
        let next = frame + (seconds * stream.fps * self.speed) as usize;
        if next >= stream.len() {
            if self.repeat {
                self.start(stream, 0);
            } else {
                self.seek(stream, stream.len() - 1);
            }
            return true;
        }
        if next <= self.frame {
            return false;
        }
        self.frame = next;
        true
    }
}

fn decode_sound(data: &[u8], duration: f64) -> Result<Samples, String> {
    let info = claxon::FlacReader::new(data)
        .map_err(|e| e.to_string())?
        .streaminfo();
    let expected = (duration * f64::from(info.sample_rate)).round() as u64;
    let samples = info.samples.ok_or("Missing sound mix duration")?;
    // Both endpoints are rounded to whole SPU samples by the recorder.
    if info.sample_rate != 44100
        || info.channels != 2
        || info.bits_per_sample != 16
        || samples.abs_diff(expected) > 1
    {
        return Err("The sound mix does not match the cast timeline".into());
    }
    let sound = Samples::decode(data)?;
    if (sound.pcm.len() / sound.channels) as u64 != samples {
        return Err("The sound mix ended early".into());
    }
    Ok(sound)
}

fn sample_offset(frame: usize, fps: f64, sound: &Samples) -> usize {
    (frame as f64 / fps * f64::from(sound.rate)).round() as usize * sound.channels
}
