//! Small transport for in-memory PCM auditions outside the recording editor.
use super::Playback;

#[derive(Default)]
pub(crate) struct Player {
    playback: Option<Playback>,
    #[cfg(target_arch = "wasm32")]
    device: Option<web_sys::AudioContext>,
}
#[cfg(target_arch = "wasm32")]
impl Player {
    fn context(&mut self) -> Result<&web_sys::AudioContext, String> {
        if self.device.is_none() {
            self.device = Some(web_sys::AudioContext::new().map_err(super::browser::error)?);
        }
        self.device
            .as_ref()
            .ok_or_else(|| "Web Audio unavailable".into())
    }

    /// Activate audio during the click, even if a long score is still mixing.
    pub(crate) fn prime(&mut self) -> Result<(), String> {
        drop(self.context()?.resume().map_err(super::browser::error)?);
        Ok(())
    }

    /// Fill a reusable Web Audio buffer a few frames at a time. Return the
    /// next interleaved sample offset so callers can yield to the UI.
    pub(crate) fn stage(
        &mut self,
        target: &mut Option<web_sys::AudioBuffer>,
        pcm: &[i16],
        offset: usize,
        rate: u32,
        channels: u16,
    ) -> Result<usize, String> {
        let lanes = usize::from(channels);
        if !matches!(channels, 1 | 2)
            || pcm.is_empty()
            || !pcm.len().is_multiple_of(lanes)
            || offset > pcm.len()
            || !offset.is_multiple_of(lanes)
        {
            return Err("Invalid audio buffer range".into());
        }
        let frame_count = pcm.len() / lanes;
        if target.is_none() {
            *target = Some(
                self.context()?
                    .create_buffer(u32::from(channels), frame_count as u32, rate as f32)
                    .map_err(super::browser::error)?,
            );
        }
        let buffer = target.as_ref().ok_or("Missing Web Audio buffer")?;
        let end = (offset + 16_384 * lanes).min(pcm.len());
        Playback::upload(buffer, &pcm[offset..end], offset / lanes)
            .map_err(super::browser::error)?;
        Ok(end)
    }

    pub(crate) fn play_buffer(
        &mut self,
        buffer: &web_sys::AudioBuffer,
        offset: f64,
        volume: u8,
    ) -> Result<(), String> {
        self.stop();
        self.playback = Some(
            Playback::from_buffer(
                self.context()?,
                buffer,
                offset,
                f32::from(volume.min(100)) / 100.,
                false,
            )
            .map_err(super::browser::error)?,
        );
        Ok(())
    }
}
impl Player {
    pub fn start(
        &mut self,
        pcm: &[i16],
        rate: u32,
        channels: u16,
        volume: u8,
    ) -> Result<(), String> {
        if !(8000..=96000).contains(&rate)
            || !matches!(channels, 1 | 2)
            || pcm.is_empty()
            || !pcm.len().is_multiple_of(usize::from(channels))
        {
            return Err("Expected mono or stereo PCM at 8–96 kHz".into());
        }
        self.stop();
        let volume = volume.min(100);
        #[cfg(not(target_arch = "wasm32"))]
        let player = Playback::new(pcm.to_vec(), rate, channels, volume)?;
        #[cfg(target_arch = "wasm32")]
        let player = {
            use super::browser::error;
            let device = self.context()?;
            let spec = hound::WavSpec {
                channels,
                sample_rate: rate,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            };
            Playback::new(device, pcm, spec, 0., f32::from(volume) / 100., false).map_err(error)?
        };
        self.playback = Some(player);
        Ok(())
    }
    pub fn position(&self) -> f64 {
        self.playback
            .as_ref()
            .map_or(0., |p| p.get_pos().as_secs_f64())
    }
    pub fn set_volume(&mut self, volume: u8) {
        if let Some(p) = &self.playback {
            p.set_volume(f32::from(volume.min(100)) / 100.);
        }
    }
    pub fn playing(&self) -> bool {
        self.playback
            .as_ref()
            .is_some_and(|p| !p.empty() && !p.is_paused())
    }
    pub fn finished(&self) -> bool {
        self.playback.as_ref().is_none_or(|p| p.empty())
    }
    pub fn pause(&mut self) {
        if let Some(p) = &self.playback {
            p.pause();
        }
    }
    pub fn resume(&mut self) {
        if let Some(p) = &self.playback {
            p.play();
        }
    }
    pub fn stop(&mut self) {
        self.playback = None;
    }
}
