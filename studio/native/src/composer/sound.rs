//! Mix the active edition of every sound layer at the timeline sample clock.
use super::{
    catalog::Catalog,
    model::{Layer, Scene},
};

use std::{
    collections::HashMap,
    io::Cursor,
    path::{Path, PathBuf},
};
pub(super) const RATE: u32 = 44100;
pub(super) type Clips = HashMap<PathBuf, Clip>;
pub(super) struct Clip {
    rate: u32,
    channels: usize,
    pcm: Vec<i16>,
}
impl Clip {
    fn wav(bytes: &[u8]) -> Result<Self, String> {
        let mut reader =
            hound::WavReader::new(Cursor::new(bytes)).map_err(|e| format!("WAV · {e}"))?;
        let spec = reader.spec();
        let channels = usize::from(spec.channels);
        if !(1..=2).contains(&channels) || spec.sample_rate == 0 {
            return Err("Use mono or stereo WAV.".into());
        }
        let pcm = if spec.sample_format == hound::SampleFormat::Float {
            reader
                .samples::<f32>()
                .map(|v| v.map(|n| (n * 32768.) as i16))
                .collect::<Result<Vec<_>, _>>()
        } else {
            let shift = 2f32.powi(16 - i32::from(spec.bits_per_sample));
            reader
                .samples::<i32>()
                .map(|v| v.map(|n| (n as f32 * shift) as i16))
                .collect::<Result<Vec<_>, _>>()
        }
        .map_err(|e| e.to_string())?;
        if pcm.is_empty() || pcm.len() % channels != 0 {
            return Err("Empty or incomplete recording.".into());
        }
        Ok(Self {
            rate: spec.sample_rate,
            channels,
            pcm,
        })
    }
    pub fn duration(&self) -> f64 {
        (self.pcm.len() / self.channels) as f64 / f64::from(self.rate)
    }
    fn mix(&self, layer: &Layer, scene_duration: f64, start: f64, out: &mut [f32]) {
        let duration = self.duration();
        let frames = self.pcm.len() / self.channels;
        for (i, pair) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let time = start + i as f64 / f64::from(RATE);
            let gain = (layer.gain(time, scene_duration) * layer.volume / 100.) as f32;
            if gain == 0. {
                continue;
            }
            if layer.end == "hold" && (time - layer.start) * layer.rate + layer.offset >= duration {
                break;
            }
            let Some(t) = layer.source_time(time, duration, 0.) else {
                break;
            };
            let pos = t * f64::from(self.rate);
            let k = (pos as usize).min(frames - 1);
            let frac = pos.fract() as f32;
            for (channel, value) in pair.iter_mut().enumerate() {
                let sample =
                    |j: usize| f32::from(self.pcm[j * self.channels + channel % self.channels]);
                let a = sample(k);
                let b = sample((k + 1).min(frames - 1));
                *value += (a + (b - a) * frac) * gain;
            }
        }
    }
}

pub(super) fn path(root: &Path, library: &Catalog, scene: &Scene, l: &Layer) -> Option<PathBuf> {
    let a = library.get(&l.asset)?;
    if !(a.audio() || a.video()) || l.hidden || l.volume == 0. {
        return None;
    }
    a.path(root, if scene.view == "A" { &l.left } else { &l.right })
}
pub(super) fn mix(
    root: &Path,
    library: &Catalog,
    scene: &Scene,
    clips: &Clips,
    start: f64,
    length: f64,
) -> Result<Vec<i16>, String> {
    let mut buffer = Vec::new();
    for layer in &scene.layers {
        let Some(file) = path(root, library, scene, layer) else {
            continue;
        };
        let clip = clips.get(&file).ok_or("Loading soundtrack…")?;
        if clip.pcm.is_empty() {
            continue;
        }
        if buffer.is_empty() {
            buffer.resize((length * f64::from(RATE)).round() as usize * 2, 0.);
        }
        clip.mix(layer, scene.duration, start, &mut buffer);
    }
    Ok(buffer.into_iter().map(|n| n.round() as i16).collect())
}

impl Clip {
    fn silent() -> Self {
        Self {
            rate: RATE,
            channels: 2,
            pcm: Vec::new(),
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn decode(path: &Path, video: bool) -> Result<Self, String> {
        if !video
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
        {
            return Self::wav(&crate::storage::read(path).map_err(|e| e.to_string())?);
        }
        let output = std::process::Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-protocol_whitelist",
                "file,pipe",
                "-i",
            ])
            .arg(path)
            .args([
                "-vn",
                "-ac",
                "2",
                "-ar",
                &RATE.to_string(),
                "-t",
                "3600",
                "-f",
                "s16le",
                "pipe:1",
            ])
            .output()
            .map_err(|e| format!("FFmpeg · {e}"))?;
        if !output.status.success() || output.stdout.is_empty() {
            if video {
                return Ok(Self::silent());
            }
            return Err(format!("Cannot decode {}", path.display()));
        }
        let pcm = output
            .stdout
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&p| i16::from_le_bytes(p))
            .collect();
        Ok(Self {
            pcm,
            ..Self::silent()
        })
    }

    #[cfg(target_arch = "wasm32")]
    async fn decode(path: &Path, video: bool) -> Result<Self, String> {
        use wasm_bindgen::JsCast;
        let bytes = crate::web::get(path).await?;
        if !video && bytes.starts_with(b"RIFF") {
            return Self::wav(&bytes);
        }
        let context = web_sys::AudioContext::new().map_err(|_| "Web Audio unavailable")?;
        let data = js_sys::Uint8Array::from(bytes.as_slice()).buffer();
        let pending = context
            .decode_audio_data(&data)
            .map_err(|_| "Unsupported audio format")?;
        let decoded = wasm_bindgen_futures::JsFuture::from(pending).await;
        let _ = context.close();
        let buffer = match decoded.and_then(|v| v.dyn_into::<web_sys::AudioBuffer>()) {
            Ok(b) => b,
            Err(_) if video => return Ok(Self::silent()),
            Err(_) => return Err(format!("Browser cannot decode {}", path.display())),
        };
        let channels = buffer.number_of_channels().min(2) as usize;
        let frames = buffer.length() as usize;
        if channels == 0 || frames == 0 {
            return Err("Empty recording".into());
        }
        let mut pcm = vec![0; frames * channels];
        for i in 0..channels {
            let samples = buffer
                .get_channel_data(i as u32)
                .map_err(|_| "Cannot read audio channel")?;
            for (dst, sample) in pcm[i..].iter_mut().step_by(channels).zip(samples) {
                *dst = (sample * 32768.) as i16;
            }
        }
        Ok(Self {
            rate: buffer.sample_rate() as u32,
            channels,
            pcm,
        })
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) struct Load(crate::web::Job<Clip>);
#[cfg(target_arch = "wasm32")]
impl Load {
    pub fn start(path: PathBuf, video: bool) -> Self {
        Self(crate::web::Job::spawn(async move {
            Clip::decode(&path, video).await
        }))
    }
    pub fn take(&mut self) -> Option<Result<Clip, String>> {
        self.0.take()
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub(super) struct Load(std::sync::mpsc::Receiver<Result<Clip, String>>);
#[cfg(not(target_arch = "wasm32"))]
impl Load {
    pub fn start(path: PathBuf, video: bool) -> Self {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(Clip::decode(&path, video));
        });
        Self(receiver)
    }
    pub fn take(&mut self) -> Option<Result<Clip, String>> {
        match self.0.try_recv() {
            Ok(result) => Some(result),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err("Audio decoder stopped".into())),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Mix<'a> {
    pub root: &'a Path,
    pub library: &'a Catalog,
    pub scene: &'a Scene,
    pub clips: &'a Clips,
}
impl Mix<'_> {
    pub fn chunk(&self, start: f64, length: f64) -> Result<Vec<i16>, String> {
        mix(
            self.root,
            self.library,
            self.scene,
            self.clips,
            start,
            length.min(self.scene.duration - start),
        )
    }
}
