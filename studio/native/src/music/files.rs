//! Only public project paths are used for cue lookup. Imports stay local.
use super::{Cue, Session};
use crate::storage;
use std::path::{Path, PathBuf};

pub enum Loaded {
    Catalog(Vec<Cue>),
    Cue(usize, Box<Session>),
    Import(Import, String, Vec<u8>),
}
#[derive(Clone, Copy)]
pub enum Import {
    Midi,
    Bank,
    Sample,
    Backing,
}
pub enum Output {
    SourceMidi,
    SourceBank,
    Midi,
    Bank,
    Sample,
    Mix,
}
#[cfg(target_arch = "wasm32")]
pub type Job = crate::web::Job<Loaded>;
#[cfg(not(target_arch = "wasm32"))]
pub struct Job(Option<Result<Loaded, String>>);
#[cfg(not(target_arch = "wasm32"))]
impl Job {
    pub fn take(&mut self) -> Option<Result<Loaded, String>> {
        self.0.take()
    }
}

pub fn catalog(data: &[u8]) -> Result<Loaded, String> {
    let json = storage::json_body(data, b"const musicCues=");
    let rows: Vec<Cue> = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    if rows.is_empty() {
        return Err("No music cues".into());
    }
    let safe = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
    };
    for r in &rows {
        if !safe(&r.bank)
            || r.sf2 != format!("audio/banks/{}/bank.sf2", r.bank)
            || !r
                .midi
                .strip_prefix("audio/music/BGM/")
                .and_then(|s| s.strip_suffix(".mid"))
                .is_some_and(safe)
            || r.wav != format!("{}.wav", &r.midi[..r.midi.len() - 4])
            || !r
                .id
                .strip_prefix("audio:music:")
                .is_some_and(|s| safe(&s.replace('#', "-")))
        {
            return Err("Invalid cue paths".into());
        }
    }
    Ok(Loaded::Catalog(rows))
}

pub fn index(root: &Path) -> Job {
    let path = storage::catalog(root.join("music/tracks.json"));
    #[cfg(target_arch = "wasm32")]
    {
        Job::spawn(async move { catalog(&crate::web::get(&path).await?) })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Job(Some(read(&path).and_then(|b| catalog(&b))))
    }
}
pub fn cue(root: &Path, index: usize, cue: &Cue) -> Job {
    let base = root.join("work/t2-prepared");
    let midi = base.join(&cue.midi);
    let bank = base.join(&cue.sf2);
    let parse = move |raw: Vec<u8>, sf| Ok(Loaded::Cue(index, Box::new(Session::new(&raw, sf)?)));
    #[cfg(target_arch = "wasm32")]
    {
        Job::spawn(
            async move { parse(crate::web::get(&midi).await?, crate::web::get(&bank).await?) },
        )
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Job(Some(read(&midi).and_then(|raw| parse(raw, read(&bank)?))))
    }
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let data = storage::read(path).map_err(|e| format!("{} · {e}", path.display()))?;
    if data.len() > 64 * 1024 * 1024 {
        return Err("Choose a file up to 64 MiB".into());
    }
    Ok(data)
}
pub fn pick(kind: Import) -> Job {
    let ext = match kind {
        Import::Midi => "mid",
        Import::Bank => "sf2",
        Import::Sample => "wav",
        Import::Backing => "audio",
    };
    let import = move |p: PathBuf| {
        let name = p
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let data = read(&p);
        #[cfg(target_arch = "wasm32")]
        storage::remove(&p);
        data.map(|data| Loaded::Import(kind, name, data))
    };
    #[cfg(target_arch = "wasm32")]
    {
        Job::spawn(async move {
            import(
                crate::web::choose(if ext == "mid" {
                    ".mid,.midi"
                } else if ext == "audio" {
                    ".wav,.flac,.aif,.aiff"
                } else if ext == "sf2" {
                    ".sf2"
                } else {
                    ".wav"
                })
                .await?,
            )
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let filter = if ext == "mid" {
            vec!["mid", "midi"]
        } else if ext == "audio" {
            vec!["wav", "flac", "aif", "aiff"]
        } else {
            vec![ext]
        };
        Job(Some(
            rfd::FileDialog::new()
                .add_filter(ext, &filter)
                .pick_file()
                .ok_or_else(|| "Import canceled".to_string())
                .and_then(import),
        ))
    }
}
#[cfg(target_arch = "wasm32")]
pub fn save(_: &Path, name: &str, data: &[u8]) -> Result<String, String> {
    crate::web::download(name, data)?;
    Ok(format!("Downloaded {name}"))
}
#[cfg(not(target_arch = "wasm32"))]
pub fn save(root: &Path, name: &str, data: &[u8]) -> Result<String, String> {
    use std::{fs, io::Write};
    let dir = root.join("edits/music");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(|e| e.to_string())?;
    tmp.write_all(data).map_err(|e| e.to_string())?;
    for n in 0..10000 {
        let path = dir.join(if n == 0 {
            name.to_string()
        } else {
            format!("{n:03}-{name}")
        });
        match tmp.persist_noclobber(&path) {
            Ok(_) => return Ok(format!("Saved {}", path.display())),
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => tmp = e.file,
            Err(e) => return Err(e.error.to_string()),
        }
    }
    Err("No free filename".into())
}
