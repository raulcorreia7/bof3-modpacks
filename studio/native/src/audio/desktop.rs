//! Local project discovery, asynchronous PCM reads and desktop audio output.
use super::*;
use rodio::{OutputStream, Sink, buffer::SamplesBuffer};
use std::fs;
use std::io::{BufWriter, ErrorKind};

#[derive(Deserialize)]
struct Prepared {
    audio: Vec<Track>,
    #[serde(default)]
    banks: Vec<Track>,
}

#[derive(Deserialize)]
struct Comparison {
    id: String,
}

#[derive(Deserialize)]
struct MasterIndex {
    tracks: BTreeMap<String, Master>,
}

pub(super) fn export(
    folder: &Path,
    name: &str,
    spec: WavSpec,
    samples: &[i16],
) -> Result<PathBuf, String> {
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let mut temp = tempfile::NamedTempFile::new_in(folder).map_err(|e| e.to_string())?;
    write_pcm(BufWriter::new(temp.as_file_mut()), spec, samples)?;
    for index in 1..10000 {
        let target = folder.join(format!("{name}-{index:03}.wav"));
        match temp.persist_noclobber(&target) {
            Ok(_) => return Ok(target),
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => temp = e.file,
            Err(e) => return Err(e.error.to_string()),
        }
    }
    Err("No free export filename".into())
}

#[derive(Deserialize, Default)]
struct Catalog {
    music: Vec<Cue>,
    xa_cues: Vec<Cue>,
}
#[derive(Deserialize)]
struct Cue {
    id: String,
    name: String,
    title: String,
}

pub(super) fn prepared_path(prepared: &Path, path: &Path) -> Result<PathBuf, String> {
    let value = path.to_string_lossy().replace('\\', "/");
    let path = Path::new(&value);
    if path
        .components()
        .any(|c| c == std::path::Component::ParentDir)
    {
        return Err(format!("Invalid prepared audio path {value}"));
    }
    // Older projects retain the original absolute path after moving the library.
    if let Some((_, tail)) = value.rsplit_once("/work/t2-prepared/") {
        let local = prepared.join(tail);
        if local.is_file() {
            return Ok(local);
        }
    }
    Ok(prepared.join(path.strip_prefix("work/t2-prepared").unwrap_or(path)))
}

pub(super) fn library(root: &Path) -> Result<Vec<Track>, String> {
    let prepared = root.join("work/t2-prepared");
    let index = fs::read(prepared.join("prepared.json")).map_err(|e| e.to_string())?;
    let Prepared { mut audio, banks } =
        serde_json::from_slice(&index).map_err(|e| e.to_string())?;
    let catalog: Catalog = fs::read(prepared.join("audio/catalog.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let mut titles: BTreeMap<_, _> = catalog
        .music
        .into_iter()
        .chain(catalog.xa_cues)
        .map(|c| {
            (
                format!("audio:{}", c.id),
                if c.title.is_empty() { c.name } else { c.title },
            )
        })
        .collect();
    for row in &mut audio {
        row.path = prepared_path(&prepared, &row.path)?;
        row.title = titles.remove(&row.id).unwrap_or_else(|| {
            row.path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .replace('_', " ")
        });
        row.group = match row.group.as_str() {
            "music" => "Music",
            "xa" if row.source.contains("S_XA00") => "Scene cues",
            "xa" => "Voices",
            "movie" => "Movie",
            "cdda" => "CD audio",
            other => other,
        }
        .into();
    }
    for bank in banks {
        let path = prepared_path(&prepared, &bank.path)?;
        let Some(parent) = path.parent() else {
            continue;
        };
        let samples = parent.join("samples");
        let archive = Path::new(&bank.source)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        // VAB slots can have gaps. The bank's sample count is not its last slot.
        let Ok(entries) = fs::read_dir(samples) else {
            continue;
        };
        let mut files: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        files.sort_unstable();
        for path in files {
            if let Some(n) = path.file_name().and_then(|v| v.to_str()).and_then(|v| {
                v.strip_prefix("vag")?
                    .strip_suffix(".wav")?
                    .parse::<u32>()
                    .ok()
            }) && path.is_file()
            {
                audio.push(Track {
                    id: format!("{}#{n}", bank.id),
                    group: "Bank samples".into(),
                    title: format!("{archive} · Sample {n:03}"),
                    source: bank.source.clone(),
                    path,
                    search: String::new(),
                });
            }
        }
    }
    for t in &mut audio {
        t.search = format!("{} {} {}", t.title, t.id, t.source).to_lowercase();
    }
    Ok(audio)
}

pub(super) fn recordings(project: &Project) -> Result<Recordings, String> {
    let audio = project.root.join("audio");
    let matched = fs::read(audio.join("metrics.json"))
        .ok()
        .and_then(|raw| serde_json::from_slice::<BTreeMap<String, Comparison>>(&raw).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|(folder, item)| (item.id, audio.join(folder)))
        .collect();
    let tracks = library(&project.root)?;
    let dir = audio.join("masters");
    let mut masters = fs::read(dir.join("index.json"))
        .ok()
        .and_then(|raw| serde_json::from_slice::<MasterIndex>(&raw).ok())
        .map(|index| index.tracks)
        .unwrap_or_default();
    masters.retain(|_, m| m.resolve(&dir));
    Ok(Recordings {
        tracks,
        matched,
        masters,
    })
}

impl Clip {
    pub(super) fn open(path: &Path) -> Result<Self, String> {
        let file = fs::File::open(path).map_err(|e| format!("{} · {e}", path.display()))?;
        Self::decode(std::io::BufReader::new(file))
    }
}
pub(super) struct Load(Option<std::thread::JoinHandle<Result<Clip, String>>>);
impl Load {
    pub(super) fn start(path: PathBuf) -> Self {
        Self(Some(std::thread::spawn(move || Clip::open(&path))))
    }
    pub(super) fn take(&mut self) -> Option<Result<Clip, String>> {
        if !self.0.as_ref()?.is_finished() {
            return None;
        }
        Some(
            self.0
                .take()?
                .join()
                .unwrap_or_else(|_| Err("Audio decoder stopped".into())),
        )
    }
}
pub(super) struct Playback {
    sink: Sink,
    _stream: OutputStream,
}
impl std::ops::Deref for Playback {
    type Target = Sink;
    fn deref(&self) -> &Sink {
        &self.sink
    }
}
impl Audio {
    pub(super) fn start(&mut self) -> Result<Playback, String> {
        let clip = self.clip.as_ref().ok_or("Select a recording")?;
        let samples = clip.selection([self.position, self.range[1]], self.gain)?;
        Playback::new(
            samples.into_owned(),
            clip.spec.sample_rate,
            clip.spec.channels,
            self.volume.percent(),
        )
    }
}
impl Playback {
    pub(super) fn new(
        samples: Vec<i16>,
        rate: u32,
        channels: u16,
        volume: u8,
    ) -> Result<Self, String> {
        let (stream, handle) =
            OutputStream::try_default().map_err(|e| format!("Playback unavailable · {e}"))?;
        let sink = Sink::try_new(&handle).map_err(|e| e.to_string())?;
        sink.set_volume(f32::from(volume) / 100.);
        sink.append(SamplesBuffer::new(channels, rate, samples));
        Ok(Playback {
            sink,
            _stream: stream,
        })
    }
}
