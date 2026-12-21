//! Prepare only the open cue, keeping transport and editing responsive while
//! the SoundFont voices and the common stereo gain are calculated.
use super::{
    Music, Session,
    render::{self, Mixer},
};
use crate::audio::Player;
use rune::Tx;
use std::time::Duration;
use web_time::Instant;

const SLICE: Duration = Duration::from_millis(4);
const WARM_SECONDS: f64 = 180.;

pub(super) struct Preview {
    mix: Mixer,
    #[cfg(target_arch = "wasm32")]
    buffer: Option<web_sys::AudioBuffer>,
    #[cfg(target_arch = "wasm32")]
    uploaded: usize,
}

impl Preview {
    fn ready(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        return self
            .mix
            .samples(self.mix.origin())
            .is_some_and(|samples| self.uploaded == samples.len());
        #[cfg(not(target_arch = "wasm32"))]
        self.mix.ready()
    }

    fn play(&self, player: &mut Player, from: f64, volume: u8) -> Result<f64, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let buffer = self.buffer.as_ref().ok_or("Missing rehearsal audio")?;
            let elapsed = buffer.duration()
                - self
                    .mix
                    .samples(from)
                    .ok_or("Missing score interval")?
                    .len() as f64
                    / (2. * f64::from(render::RATE));
            player.play_buffer(buffer, elapsed.max(0.), volume)?;
            Ok(self.mix.origin())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let pcm = self.mix.samples(from).ok_or("Missing score interval")?;
            player.start(pcm, render::RATE, 2, volume)?;
            Ok(from)
        }
    }
}

impl Session {
    pub(super) fn warm(&mut self) {
        if self.score.duration <= WARM_SECONDS {
            // Prepared cues start with the game's own bank and tempo.
            let _ = self.prepare(0, 0.);
        }
    }

    fn prepare(&mut self, voice: usize, from: f64) -> Result<(), String> {
        if self
            .preview
            .as_ref()
            .is_none_or(|p| !p.mix.covers(voice, from))
        {
            self.preview = Some(Preview {
                mix: Mixer::new(&self.score, voice, from, None)?,
                #[cfg(target_arch = "wasm32")]
                buffer: None,
                #[cfg(target_arch = "wasm32")]
                uploaded: 0,
            });
        }
        Ok(())
    }

    pub(super) fn cached(&self, voice: usize, from: f64) -> Option<&[i16]> {
        let mix = &self.preview.as_ref()?.mix;
        if !mix.covers(voice, from) {
            return None;
        }
        mix.samples(from)
    }

    pub(super) fn advance(&mut self, _player: &mut Player) -> Result<bool, String> {
        let Some(p) = &mut self.preview else {
            return Ok(false);
        };
        let started = Instant::now();
        while !p.ready() {
            if !p.mix.ready() {
                p.mix.step(&self.score, &self.bank, self.backing.as_ref())?;
            } else {
                #[cfg(target_arch = "wasm32")]
                {
                    let pcm = p
                        .mix
                        .samples(p.mix.origin())
                        .ok_or("Missing rehearsal PCM")?;
                    p.uploaded = _player.stage(&mut p.buffer, pcm, p.uploaded, render::RATE, 2)?;
                }
            }
            if started.elapsed() >= SLICE {
                break;
            }
        }
        Ok(p.ready())
    }
}

impl Music {
    pub(super) fn cancel_preview(&mut self) {
        if self.waiting {
            self.status.clear();
        }
        self.waiting = false;
        if let Some(doc) = &mut self.session
            && doc.preview.as_ref().is_some_and(|p| !p.ready())
        {
            doc.preview = None;
        }
    }

    pub(super) fn rehearse(&mut self) {
        let Some(doc) = &mut self.session else { return };
        #[cfg(target_arch = "wasm32")]
        if let Err(e) = self.player.prime() {
            self.status = e;
            return;
        }
        if let Err(e) = doc.prepare(self.voice, self.cursor) {
            self.status = e;
            return;
        }
        self.waiting = true;
        self.status = "Preparing rehearsal…".into();
        self.start_ready();
    }

    fn start_ready(&mut self) {
        let Some(preview) = self
            .session
            .as_ref()
            .and_then(|d| d.preview.as_ref())
            .filter(|p| p.ready())
        else {
            return;
        };
        self.waiting = false;
        match preview.play(&mut self.player, self.cursor, self.volume.percent()) {
            Ok(offset) => {
                self.offset = offset;
                self.tracking = true;
                self.status.clear();
            }
            Err(e) => self.status = e,
        }
    }

    pub(super) fn poll_preview(&mut self, tx: &mut Tx) -> bool {
        let Some(doc) = &mut self.session else {
            return false;
        };
        if doc.preview.as_ref().is_none_or(|p| p.ready()) {
            return false;
        }
        match doc.advance(&mut self.player) {
            Ok(false) => tx.wake_after(Duration::from_millis(1)),
            Ok(true) if self.waiting => {
                self.start_ready();
                return true;
            }
            Ok(true) => {}
            Err(e) => {
                doc.preview = None;
                if self.waiting {
                    self.waiting = false;
                    self.status = e;
                    return true;
                }
            }
        }
        false
    }
}
