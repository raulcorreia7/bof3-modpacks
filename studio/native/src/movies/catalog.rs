//! Published opening treatments all share the source frame grid and cues.
use serde::Deserialize;
use std::path::{Component, Path, PathBuf};

#[derive(Deserialize)]
pub(super) struct Variant {
    pub id: String,
    pub description: String,
    pub video: PathBuf,
    pub master: PathBuf,
    pub pack: Option<PathBuf>,
}

impl Variant {
    pub fn name(&self) -> String {
        if self.id == "local" {
            return "Local edit".into();
        }
        let mut name = self.id.clone();
        if let Some(first) = name.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        name
    }
}

#[derive(Deserialize)]
pub(super) struct Catalog {
    pub fps: f64,
    pub frames: u32,
    pub variants: Vec<Variant>,
    pub peaks: Vec<u8>,
    pub audio: PathBuf,
    pub cues: Vec<(f64, f64, String)>,
}

impl Catalog {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let data: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if data.frames < 2
            || data.frames > 1_000_000
            || !(1.0..=120.).contains(&data.fps)
            || data.variants.len() < 2
            || data.variants[0].id != "original"
        {
            return Err("Missing opening timeline or source variant".into());
        }
        let safe = |path: &Path| {
            !path.as_os_str().is_empty()
                && path.components().all(|c| matches!(c, Component::Normal(_)))
        };
        for (i, v) in data.variants.iter().enumerate() {
            if v.id.is_empty()
                || v.id == "local"
                || data.variants[..i].iter().any(|a| a.id == v.id)
                || !safe(&v.video)
                || !safe(&v.master)
                || v.pack.as_ref().is_some_and(|p| !safe(p))
                || !safe(&data.audio)
            {
                return Err("Invalid opening treatment or asset path".into());
            }
        }
        Ok(data)
    }

    pub fn caption(&self, frame: u32) -> &str {
        let t = f64::from(frame) / self.fps;
        self.cues
            .iter()
            .find(|(a, b, _)| *a <= t && t < *b)
            .map_or("", |(_, _, label)| label)
    }
}

#[test]
fn captions_change_on_the_source_frame_and_paths_stay_local() {
    let data = br#"{"fps":30,"frames":231,"peaks":[],"audio":"track.flac",
    "variants":[{"id":"original","video":"a.webm","description":"A","master":"a.mkv"},
                {"id":"detail","video":"b.webm","description":"B","master":"b.mkv"}],
    "cues":[[0,1.9,"One"],[1.9,7.7,"Two"]]}"#;
    let c = Catalog::parse(data).unwrap();
    assert_eq!(c.caption(56), "One");
    assert_eq!(c.caption(57), "Two");
    assert_eq!(c.caption(231), "");
    let bad = std::str::from_utf8(data)
        .unwrap()
        .replace("a.webm", "../a.webm");
    assert!(Catalog::parse(bad.as_bytes()).is_err());
}
