//! Source-rate samples shared by the listening desk, project browser and music editor.
use std::io::Cursor;

pub(super) const MAX_SAMPLES: usize = 32 * 1024 * 1024;
pub(super) const TOO_LONG: &str = "The decoded recording exceeds 64 MiB.";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Lossless,
    Aiff,
    Compressed(&'static str),
}

pub(crate) fn format(ext: &str) -> Option<Format> {
    Some(match ext {
        "wav" | "flac" => Format::Lossless,
        "aif" | "aiff" => Format::Aiff,
        "ogg" | "opus" => Format::Compressed("ogg"),
        "mp3" => Format::Compressed("mp3"),
        "m4a" => Format::Compressed("mov"),
        "aac" => Format::Compressed("aac"),
        _ => return None,
    })
}

pub(crate) struct Samples {
    pub rate: u32,
    pub channels: usize,
    pub pcm: Vec<i16>,
}

impl Samples {
    pub(super) fn new(channels: usize, rate: u32, pcm: Vec<i16>) -> Result<Self, String> {
        if !matches!(channels, 1 | 2)
            || !(8000..=96000).contains(&rate)
            || pcm.is_empty()
            || !pcm.len().is_multiple_of(channels)
        {
            return Err("Choose a nonempty mono or stereo recording at 8–96 kHz.".into());
        }
        Ok(Self {
            channels,
            rate,
            pcm,
        })
    }

    pub fn decode(data: &[u8]) -> Result<Self, String> {
        if data.starts_with(b"FORM") {
            return aiff(data);
        }
        if data.starts_with(b"fLaC") {
            let mut reader = claxon::FlacReader::new(data).map_err(|e| e.to_string())?;
            let spec = reader.streaminfo();
            let samples = decode_pcm(reader.samples(), spec.bits_per_sample)?;
            return Self::new(spec.channels as usize, spec.sample_rate, samples);
        }
        let mut reader = hound::WavReader::new(Cursor::new(data)).map_err(|e| e.to_string())?;
        let spec = reader.spec();
        let samples = match spec.sample_format {
            hound::SampleFormat::Int => decode_pcm(reader.samples(), spec.bits_per_sample.into())?,
            hound::SampleFormat::Float => bounded(
                reader
                    .samples::<f32>()
                    .map(|s| s.map(|x| (x * 32768.) as i16)),
            )?,
        };
        Self::new(usize::from(spec.channels), spec.sample_rate, samples)
    }

    pub fn duration(&self) -> f64 {
        (self.pcm.len() / self.channels) as f64 / f64::from(self.rate)
    }
}

fn bounded<E: std::fmt::Display>(
    samples: impl Iterator<Item = Result<i16, E>>,
) -> Result<Vec<i16>, String> {
    let mut pcm = Vec::new();
    for sample in samples {
        if pcm.len() >= MAX_SAMPLES {
            return Err(TOO_LONG.into());
        }
        pcm.push(sample.map_err(|e| e.to_string())?);
    }
    Ok(pcm)
}

fn decode_pcm<E: std::fmt::Display>(
    samples: impl Iterator<Item = Result<i32, E>>,
    bits: u32,
) -> Result<Vec<i16>, String> {
    if !(8..=32).contains(&bits) {
        return Err("Unsupported recording depth".into());
    }
    bounded(samples.map(|s| s.map(|value| ((value << (32 - bits)) >> 16) as i16)))
}

fn aiff(bytes: &[u8]) -> Result<Samples, String> {
    use aifc::Sample;
    let message = |e| format!("Cannot read AIFF recording · {e:?}");
    let mut reader = aifc::AifcReader::new(Cursor::new(bytes)).map_err(message)?;
    let info = reader.info();
    if info.sample_len.is_some_and(|n| n > MAX_SAMPLES as u64) {
        return Err(TOO_LONG.into());
    }
    let frames = reader.samples().map_err(message)?;
    let pcm = bounded(frames.map(|s| {
        s.map_err(message).map(|x| match x {
            Sample::U8(v) => (i16::from(v) - 128) << 8,
            Sample::I8(v) => i16::from(v) << 8,
            Sample::I16(v) => v,
            Sample::I24(v) => (v >> 8) as i16,
            Sample::I32(v) => (v >> 16) as i16,
            Sample::F32(v) => (v * 32768.) as i16,
            Sample::F64(v) => (v * 32768.) as i16,
        })
    }))?;
    Samples::new(info.channels as usize, info.sample_rate.round() as u32, pcm)
}

pub fn wav(pcm: &[i16], rate: u32, channels: u16) -> Result<Vec<u8>, String> {
    let mut data = Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(
        &mut data,
        hound::WavSpec {
            sample_rate: rate,
            channels,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .map_err(|e| e.to_string())?;
    for &s in pcm {
        writer.write_sample(s).map_err(|e| e.to_string())?;
    }
    writer.finalize().map_err(|e| e.to_string())?;
    Ok(data.into_inner())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use super::decode::recording as decode_file;

#[cfg(target_arch = "wasm32")]
pub(crate) async fn decode_buffer(data: js_sys::ArrayBuffer) -> Result<Samples, String> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{AudioBuffer, OfflineAudioContext};
    const ERROR: &str = "This browser cannot decode the recording. Try WAV, FLAC or AIFF.";
    let ctx =
        OfflineAudioContext::new_with_number_of_channels_and_length_and_sample_rate(2, 1, 48000.)
            .map_err(|_| ERROR)?;
    let buffer = JsFuture::from(ctx.decode_audio_data(&data).map_err(|_| ERROR)?)
        .await
        .map_err(|_| ERROR)?
        .dyn_into::<AudioBuffer>()
        .map_err(|_| ERROR)?;
    let channels = buffer.number_of_channels() as usize;
    let length = buffer.length() as usize;
    if !(1..=2).contains(&channels) {
        return Err("Choose a mono or stereo recording.".into());
    }
    if length > MAX_SAMPLES / channels {
        return Err(TOO_LONG.into());
    }
    let mut pcm = vec![0; length * channels];
    let mut plane = vec![0.; 16 * 1024];
    let mut slice_start = web_time::Instant::now();
    for start in (0..length).step_by(plane.len()) {
        let n = plane.len().min(length - start);
        for side in 0..channels {
            buffer
                .copy_from_channel_with_start_in_channel(&mut plane[..n], side as i32, start as u32)
                .map_err(|_| ERROR)?;
            for (&value, frame) in plane[..n]
                .iter()
                .zip(pcm[start * channels..].chunks_exact_mut(channels))
            {
                frame[side] = (value * 32768.) as i16;
            }
        }
        if slice_start.elapsed().as_millis() >= 5 {
            gloo_timers::future::TimeoutFuture::new(0).await;
            slice_start = web_time::Instant::now();
        }
    }
    Samples::new(channels, buffer.sample_rate().round() as u32, pcm)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aiff_and_wav_keep_stereo_channels_and_sample_grid() {
        let expected = [i16::MIN, 0, 0x1234, i16::MAX, -312, 4];
        let mut target = Cursor::new(Vec::new());
        let info = aifc::AifcWriteInfo::default();
        {
            let mut writer = aifc::AifcWriter::new(&mut target, &info).unwrap();
            writer.write_samples_i16(&expected).unwrap();
            writer.finalize().unwrap();
        }
        let aiff = target.into_inner();
        let input = Samples::decode(&aiff).unwrap();
        assert_eq!(input.rate, 44100);
        assert_eq!(input.channels, 2);
        assert_eq!(input.pcm, expected);
        let converted = wav(&input.pcm, input.rate, input.channels as u16).unwrap();
        assert_eq!(Samples::decode(&converted).unwrap().pcm, expected);
        assert!(Samples::decode(&aiff[..aiff.len() - 1]).is_err());
    }

    #[test]
    fn invalid_sample_layouts_are_rejected() {
        for (n, hz) in [(0, 44100), (2, 120000), (3, 48000), (2, 48000)] {
            assert!(Samples::new(n, hz, vec![0; 3]).is_err());
        }
        assert!(Samples::new(1, 44100, vec![]).is_err());
        assert_eq!(
            decode_pcm([Ok::<_, String>(0x123400)].into_iter(), 24).unwrap(),
            [0x1234]
        );
        assert!(Samples::decode(b"FORM").is_err());
    }
}
