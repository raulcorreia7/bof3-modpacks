//! Read the published data as JSON. The JavaScript wrapper is never evaluated.
use serde::Deserialize;
use std::collections::BTreeMap;

pub(super) const RATE: u32 = 48_000;
pub(super) const PRESETS: &[(&str, [&str; 2])] = &[
    ("Studio master", ["source", "studio"]),
    ("FFT cleanup", ["hiss", "hiss-fft"]),
    ("Wavelets", ["hiss", "hiss-wavelet"]),
    ("Voice AI", ["hiss", "hiss-voice-net"]),
    ("20% voice AI", ["hiss", "hiss-voice-blend"]),
    ("General AI", ["hiss", "hiss-general-net"]),
    ("FlashSR", ["bandlimited", "flash"]),
    ("High band", ["bandlimited", "flash-high"]),
    ("ComfyUI codec", ["source", "sa3-codec"]),
];

pub(super) fn method(id: &str) -> (String, String) {
    let (label, detail) = match id.strip_prefix("hiss-").unwrap_or(id) {
        "source" => ("Original", "Original excerpt resampled to 48 kHz."),
        "studio" => (
            "Studio master",
            "Mastering tailored to this recording type.",
        ),
        "hiss" => (
            "Added hiss",
            "White noise added at a 20 dB signal-to-noise ratio.",
        ),
        "fft" => ("FFT cleanup", "FFmpeg spectral noise reduction."),
        "wavelet" => ("Wavelets", "FFmpeg wavelet denoising."),
        "voice-net" => ("Voice AI", "RNNoise speech model at full strength."),
        "voice-blend" => (
            "20% voice AI",
            "One part RNNoise speech output to four parts input.",
        ),
        "general-net" => ("General AI", "RNNoise general model at full strength."),
        "bandlimited" => (
            "16 kHz control",
            "Downsampled to 16 kHz and resampled to 48 kHz.",
        ),
        "flash" => (
            "FlashSR",
            "Neural bandwidth extension from the 16 kHz control.",
        ),
        "flash-high" => (
            "FlashSR blend",
            "Control plus 25% synthesized signal above 9 kHz.",
        ),
        "sa3-codec" => (
            "ComfyUI codec",
            "Stable Audio 3 Small SFX codec without generation.",
        ),
        other => (other, "Published trial treatment."),
    };
    if id.starts_with("hiss-") {
        (
            format!("Hiss + {label}"),
            format!("After adding hiss at 20 dB SNR. {detail}"),
        )
    } else {
        (label.into(), detail.into())
    }
}

#[derive(Deserialize)]
pub(super) struct Metrics {
    pub wave: Vec<u8>,
    pub rms: f32,
    pub peak: f32,
    pub high: f32,
    pub sdr: f32,
}

#[derive(Deserialize)]
pub(super) struct Trial {
    pub key: String,
    pub title: String,
    pub frames: usize,
    pub channels: u16,
    pub rate: u32,
    pub variants: BTreeMap<String, Metrics>,
}

impl Trial {
    pub fn guide(&self) -> (&'static str, &'static str) {
        match self.key.split('-').next() {
            Some("music") => (
                "Music",
                "Follow a sustained note. Check stereo placement and the decay between notes.",
            ),
            Some("xa") => (
                "XA scenes",
                "Listen between louder sounds. Does the quieter background still feel alive?",
            ),
            Some("sfx") => (
                "Effects",
                "Loop the hit. Compare its initial snap, body and tail. Slower playback lowers pitch.",
            ),
            _ => (
                "Voice",
                "Compare consonants and vowels. Listen for clipped attacks, watery syllables or missing breath.",
            ),
        }
    }
    pub fn duration(&self) -> f64 {
        self.frames as f64 / f64::from(RATE)
    }
}

pub(super) fn parse(bytes: Vec<u8>) -> Result<Vec<Trial>, String> {
    let data = crate::storage::json_body(&bytes, b"const listeningTrials=");
    let trials: Vec<Trial> = serde_json::from_slice(data).map_err(|e| e.to_string())?;
    if trials.is_empty() {
        return Err("No listening trials have been prepared.".into());
    }
    for trial in &trials {
        let valid = trial.key.split_once('-').is_some_and(|(group, number)| {
            matches!(group, "music" | "xa" | "voice" | "sfx")
                && !number.is_empty()
                && number.bytes().all(|b| b.is_ascii_digit())
        });
        if !valid
            || !matches!(trial.channels, 1 | 2)
            || !(1..=480_000).contains(&trial.frames)
            || PRESETS[0]
                .1
                .iter()
                .any(|&id| !trial.variants.contains_key(id))
            || trial.variants.iter().any(|(id, m)| {
                id.is_empty()
                    || !id
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                    || m.wave.is_empty()
            })
        {
            return Err("Invalid recording or treatment in listening index".into());
        }
    }
    Ok(trials)
}

pub(super) struct Clip {
    pub pcm: Vec<i16>,
    #[cfg(target_arch = "wasm32")]
    pub flac: Vec<u8>,
}

pub(super) fn decode(bytes: Vec<u8>, frames: usize, channels: u16) -> Result<Clip, String> {
    let mut reader = claxon::FlacReader::new(&bytes[..]).map_err(|e| e.to_string())?;
    let spec = reader.streaminfo();
    if spec.sample_rate != RATE
        || spec.channels != u32::from(channels)
        || spec.samples != Some(frames as u64)
        || !matches!(spec.bits_per_sample, 16 | 24)
    {
        return Err("FLAC layout differs from the matched excerpt".into());
    }
    let count = frames * usize::from(channels);
    let mut pcm = Vec::with_capacity(count);
    for sample in reader.samples().take(count + 1) {
        let sample = sample.map_err(|e| e.to_string())?;
        // Quantize only the audition. The FLAC and published measurements stay intact.
        let sample = if spec.bits_per_sample == 24 {
            (sample + 128) >> 8
        } else {
            sample
        };
        pcm.push(sample.clamp(-32768, 32767) as i16);
    }
    if pcm.len() != count {
        return Err("Unexpected decoded sample count".into());
    }
    Ok(Clip {
        pcm,
        #[cfg(target_arch = "wasm32")]
        flac: bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_paths_and_non_data_scripts() {
        let metrics = r#"{"wave":[1],"peak":0,"rms":0,"high":0,"sdr":0}"#;
        let script = format!(
            r#"const listeningTrials=[{{"key":"music-1","title":"Sample","frames":48,"channels":2,"rate":44100,"variants":{{"source":{metrics},"studio":{metrics}}}}}];"#
        );
        let trials = parse(script.as_bytes().to_vec()).unwrap();
        assert_eq!(trials[0].duration(), 0.001);
        assert!(parse(script.replace("music-1", "../music-1").into_bytes()).is_err());
        assert!(parse(script.replace("studio", "../../studio").into_bytes()).is_err());
        assert!(parse(format!("{script} alert()").into_bytes()).is_err());
        assert!(decode(vec![0; 32], 48, 2).is_err());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires BOF3_LISTENING pointing to a prepared listening directory"]
    fn verify_published_pairs() {
        let root = std::env::var_os("BOF3_LISTENING")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| crate::test_root().join("listening"));
        let trials =
            parse(std::fs::read(crate::storage::catalog(root.join("index.json"))).unwrap())
                .unwrap();
        let mut count = 0;
        for trial in &trials {
            for id in trial.variants.keys() {
                let bytes =
                    std::fs::read(root.join(&trial.key).join(format!("{id}.flac"))).unwrap();
                assert!(decode(bytes.clone(), trial.frames + 1, trial.channels).is_err());
                let clip = decode(bytes, trial.frames, trial.channels).unwrap();
                assert_eq!(clip.pcm.len(), trial.frames * usize::from(trial.channels));
                count += 1;
            }
        }
        println!("{} matched excerpts, {count} FLACs", trials.len());
    }
}
