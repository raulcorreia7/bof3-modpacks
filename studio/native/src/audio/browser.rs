//! Lazy catalog and PCM loading, Web Audio transport and local downloads.
use super::*;
use crate::web;
use std::cell::Cell;
use std::io::Cursor;
use wasm_bindgen::JsValue;
use web_sys::{
    AudioBuffer, AudioBufferSourceNode, AudioContext, AudioScheduledSourceNode, GainNode,
};

#[derive(Default)]
pub(super) struct State {
    pub(super) root: PathBuf,
    pub(super) target: Option<PathBuf>,
    catalog: Option<web::Job<Vec<u8>>>,
    requested: bool,
    device: Option<AudioContext>,
}

impl State {
    pub(super) fn pending(&self) -> bool {
        !self.requested || self.catalog.is_some()
    }

    pub(super) fn request(&mut self) {
        if self.catalog.is_none() {
            self.requested = true;
            self.catalog = Some(web::fetch(&crate::storage::catalog(
                self.root.join("audio/tracks.json"),
            )));
        }
    }
}

impl Audio {
    pub(super) fn poll_index(&mut self) -> bool {
        if !self.web.requested {
            self.web.request();
        }
        let Some(result) = self.web.catalog.as_mut().and_then(web::Job::take) else {
            return false;
        };
        self.web.catalog = None;
        let target = self.web.target.take();
        self.install(
            result.and_then(|data| published::read(&self.web.root, &data)),
            target,
        );
        true
    }

    pub(super) fn start(&mut self) -> Result<Playback, String> {
        let clip = self.clip.as_ref().ok_or("Select a recording")?;
        let samples = clip.selection(self.range, self.gain)?;
        if self.web.device.is_none() {
            self.web.device = Some(AudioContext::new().map_err(error)?);
        }
        let device = self.web.device.as_ref().ok_or("Web Audio unavailable")?;
        self.offset = self.range[0];
        let player = Playback::new(
            device,
            &samples,
            clip.spec,
            self.position - self.offset,
            f32::from(self.volume.percent()) / 100.,
            self.repeat,
        )
        .map_err(error)?;
        Ok(player)
    }
}

pub(super) fn error(e: JsValue) -> String {
    format!("Web Audio · {e:?}")
}

pub(super) struct Load(web::Job<Clip>);

impl Load {
    pub(super) fn start(path: PathBuf) -> Self {
        Self(web::Job::spawn(async move {
            let bytes = web::get_uncached(&web::url(&path)).await?;
            Clip::decode(Cursor::new(bytes))
        }))
    }

    pub(super) fn take(&mut self) -> Option<Result<Clip, String>> {
        self.0.take()
    }
}

pub(super) fn export(
    _: &Path,
    name: &str,
    spec: WavSpec,
    samples: &[i16],
) -> Result<PathBuf, String> {
    let mut bytes = Cursor::new(Vec::new());
    write_pcm(&mut bytes, spec, samples)?;
    let name = format!("{name}.wav");
    web::download(&name, bytes.get_ref())?;
    Ok(name.into())
}

pub(super) struct Playback {
    source: AudioBufferSourceNode,
    device: AudioContext,
    volume: GainNode,
    paused: Cell<bool>,
    started: f64,
    duration: f64,
    end: f64,
}

impl Playback {
    pub(super) fn new(
        device: &AudioContext,
        samples: &[i16],
        spec: WavSpec,
        offset: f64,
        level: f32,
        repeat: bool,
    ) -> Result<Self, JsValue> {
        let channels = usize::from(spec.channels);
        let frames = samples.len() / channels;
        let buffer = device.create_buffer(
            u32::from(spec.channels),
            frames as u32,
            spec.sample_rate as f32,
        )?;
        Self::upload(&buffer, samples, 0)?;
        Self::from_buffer(device, &buffer, offset, level, repeat)
    }

    pub(super) fn upload(
        buffer: &AudioBuffer,
        samples: &[i16],
        first_frame: usize,
    ) -> Result<(), JsValue> {
        let channels = buffer.number_of_channels() as usize;
        // Convert in small blocks so long stereo tracks need no full-size float copy.
        const BLOCK: usize = 16384;
        let mut lane = Vec::with_capacity(BLOCK);
        for (i, chunk) in samples.chunks(BLOCK * channels).enumerate() {
            for c in 0..channels {
                lane.clear();
                lane.extend(
                    chunk
                        .chunks_exact(channels)
                        .map(|frame| f32::from(frame[c]) / 32768.),
                );
                buffer.copy_to_channel_with_start_in_channel(
                    &lane,
                    c as i32,
                    (first_frame + i * BLOCK) as u32,
                )?;
            }
        }
        Ok(())
    }

    pub(super) fn from_buffer(
        device: &AudioContext,
        buffer: &AudioBuffer,
        offset: f64,
        level: f32,
        repeat: bool,
    ) -> Result<Self, JsValue> {
        let source = device.create_buffer_source()?;
        let volume = device.create_gain()?;
        volume.gain().set_value(level);
        source.set_buffer(Some(buffer));
        source.set_loop(repeat);
        source.connect_with_audio_node(&volume)?;
        volume.connect_with_audio_node(&device.destination())?;
        drop(device.resume()?);
        let started = device.current_time() - offset;
        source.start_with_when_and_grain_offset(0., offset)?;
        Ok(Self {
            source,
            device: device.clone(),
            volume,
            paused: Cell::new(false),
            started,
            duration: buffer.duration(),
            end: buffer.duration(),
        })
    }

    fn elapsed(&self) -> f64 {
        (self.device.current_time() - self.started).max(0.)
    }

    pub(super) fn empty(&self) -> bool {
        !self.source.loop_() && self.elapsed() >= self.end
    }

    pub(super) fn get_pos(&self) -> Duration {
        Duration::from_secs_f64(self.elapsed() % self.duration)
    }

    pub(super) fn set_repeat(&mut self, repeat: bool) {
        if !repeat {
            self.end = ((self.elapsed() / self.duration).floor() + 1.) * self.duration;
        }
        self.source.set_loop(repeat);
    }

    pub(super) fn set_volume(&self, level: f32) {
        self.volume.gain().set_value(level);
    }

    pub(super) fn is_paused(&self) -> bool {
        self.paused.get()
    }

    pub(super) fn pause(&self) {
        if self.device.suspend().is_ok() {
            self.paused.set(true);
        }
    }

    pub(super) fn play(&self) {
        if self.device.resume().is_ok() {
            self.paused.set(false);
        }
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        let _ = AudioScheduledSourceNode::stop(&self.source);
        let _ = self.source.disconnect();
        let _ = self.volume.disconnect();
    }
}
