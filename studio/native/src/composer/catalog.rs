//! Reuse the published indexes. A scene stores keys and variant IDs, never paths.
use crate::{
    EDITIONS,
    sprites::data::{self, Bank, Index, Motion},
};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Group {
    #[default]
    Sprite,
    Field,
    Scene,
    Spell,
    Palette,
    Audio,
    Texture,
    Import,
}
impl Group {
    pub fn backdrop(self) -> bool {
        matches!(self, Self::Field | Self::Scene)
    }
}
pub(super) const GROUPS: [(Group, &str); 8] = [
    (Group::Sprite, "Sprites"),
    (Group::Spell, "Spells"),
    (Group::Palette, "Spell sheets"),
    (Group::Field, "Area backdrops"),
    (Group::Scene, "Game scenes"),
    (Group::Audio, "Audio"),
    (Group::Texture, "Textures"),
    (Group::Import, "Imports"),
];
pub(super) const INDEXES: [&str; 7] = [
    "characters.json",
    "frames/index.json",
    "scenes/index.json",
    "casts/index.json",
    "spells/index.json",
    "audio/tracks.json",
    "originals/textures.json",
];
pub(super) type Catalog = BTreeMap<String, Asset>;
type Paths = BTreeMap<String, PathBuf>;
pub(super) enum Source {
    Sprite(Box<Bank>),
    Texture,
    Images(Paths),
    Video(Paths, Option<(f64, u32)>),
    Audio(Paths),
}
pub(super) struct Asset {
    pub title: String,
    pub detail: String,
    pub group: Group,
    pub source: Source,
    pub seconds: f64,
}

impl Asset {
    pub fn motions(&self) -> &[Motion] {
        if let Source::Sprite(bank) = &self.source
            && let Some(info) = &bank.info
        {
            return &info.animations;
        }
        &[]
    }
    pub fn audio(&self) -> bool {
        matches!(self.source, Source::Audio(_))
    }
    pub fn video(&self) -> bool {
        matches!(self.source, Source::Video(..))
    }
    pub fn variants(&self) -> Vec<&str> {
        match &self.source {
            Source::Sprite(_) => data::editions().collect(),
            Source::Texture => std::iter::once("original").chain(EDITIONS).collect(),
            Source::Images(paths) | Source::Video(paths, _) | Source::Audio(paths) => {
                paths.keys().map(String::as_str).collect()
            }
        }
    }
    pub fn path(&self, root: &Path, id: &str) -> Option<PathBuf> {
        let path = match &self.source {
            Source::Texture => {
                let file = format!("{}.png", self.title);
                if id == "original" {
                    Path::new("originals").join(&self.detail).join(file)
                } else if EDITIONS.contains(&id) {
                    Path::new("editions")
                        .join(id)
                        .join("upscaled")
                        .join(self.detail.replacen("faithful-", &format!("{id}-"), 1))
                        .join(file)
                } else {
                    return None;
                }
            }
            Source::Images(paths) | Source::Video(paths, _) | Source::Audio(paths) => {
                paths.get(id)?.clone()
            }
            _ => return None,
        };
        if self.group != Group::Import
            && (path.is_absolute()
                || path
                    .components()
                    .any(|c| !matches!(c, std::path::Component::Normal(_))))
        {
            return None;
        }
        Some(root.join(path))
    }
    pub fn imported(title: String, mime: &str, path: PathBuf) -> Self {
        let paths = Paths::from([(String::new(), path)]);
        let source = match mime.split('/').next() {
            Some("video") => Source::Video(paths, None),
            Some("audio") => Source::Audio(paths),
            _ => Source::Images(paths),
        };
        Self {
            title,
            detail: mime.into(),
            source,
            group: Group::Import,
            seconds: 0.,
        }
    }
}
#[derive(Deserialize)]
struct Texture {
    id: String,
    pack: String,
}
#[derive(Deserialize)]
struct Track {
    id: String,
    wav: String,
    title: String,
    group: String,
    rate: f64,
    frames: f64,
    master: Option<String>,
}
#[derive(Deserialize)]
struct Casts {
    casts: Vec<Cast>,
}
#[derive(Deserialize)]
struct Cast {
    id: u32,
    name: String,
    scene: String,
    caster: String,
    path: String,
    clip: Option<String>,
    fps: Option<f64>,
    frames: Option<u32>,
    #[serde(default)]
    variants: BTreeMap<String, String>,
    #[serde(default)]
    ids: Vec<u32>,
}
#[derive(Deserialize)]
struct Spells {
    effects: Vec<Effect>,
}
#[derive(Deserialize)]
struct Effect {
    archive: String,
    abilities: Vec<Ability>,
    textures: Vec<Slot>,
}
#[derive(Deserialize)]
struct Ability {
    id: u32,
    name: String,
}
#[derive(Deserialize)]
struct Slot {
    slot: u32,
    views: Vec<Palette>,
}
#[derive(Deserialize)]
struct Palette {
    path: String,
    depth: u32,
    clut: Vec<u32>,
}
#[derive(Default)]
pub(super) struct Library {
    pub assets: Catalog,
    pub spell_search: BTreeMap<String, String>,
    pub aliases: BTreeMap<u32, u32>,
    pub stills: BTreeMap<String, PathBuf>,
    pub spells: BTreeMap<String, u32>,
    people: Option<Index>,
    pub errors: Vec<String>,
}
impl Library {
    pub fn insert(&mut self, section: &str, bytes: Result<Vec<u8>, String>) {
        if let Err(e) = bytes.and_then(|data| self.parse(section, &data).map_err(|e| e.to_string()))
        {
            self.errors.push(format!("{section} · {e}"));
        }
    }
    fn parse(&mut self, section: &str, bytes: &[u8]) -> serde_json::Result<()> {
        use serde_json::from_slice;
        match section {
            "characters.json" => self.people = Some(from_slice(bytes)?),
            "frames/index.json" => {
                let mut names = self.people.take().map(|p| p.sheets).unwrap_or_default();
                for mut bank in from_slice::<Vec<Bank>>(bytes)? {
                    if !bank
                        .folder
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                    {
                        continue;
                    }
                    bank.info = names.remove(&bank.folder);
                    let title = bank
                        .info
                        .as_ref()
                        .map_or_else(|| bank.folder.clone(), |i| i.character.clone());
                    let group = bank.info.as_ref().map_or("Sprite", |i| i.group.as_str());
                    let detail = format!("{group} · {}", bank.folder);
                    self.assets.insert(
                        format!("sheet:{}", bank.folder),
                        Asset {
                            title,
                            detail,
                            group: Group::Sprite,
                            source: Source::Sprite(Box::new(bank)),
                            seconds: 0.,
                        },
                    );
                }
            }
            "scenes/index.json" => {
                for scene in crate::scenes::backdrops(bytes)? {
                    self.assets.insert(
                        scene.id,
                        Asset {
                            title: scene.title,
                            detail: scene.detail,
                            group: if scene.field {
                                Group::Field
                            } else {
                                Group::Scene
                            },
                            seconds: 0.,
                            source: Source::Images(scene.paths),
                        },
                    );
                }
            }
            "casts/index.json" => {
                for cast in from_slice::<Casts>(bytes)?.casts {
                    let timing = cast
                        .fps
                        .zip(cast.frames)
                        .filter(|(fps, n)| *fps > 0. && *n > 0);
                    let seconds = timing.map_or(0., |(fps, n)| f64::from(n) / fps);
                    let folder = Path::new("casts");
                    let key = format!("spell:{}", cast.id);
                    self.stills.insert(key.clone(), folder.join(&cast.path));
                    self.spells.insert(key.clone(), cast.id);
                    let source = if let Some(clip) = cast.clip {
                        let mut paths: Paths = cast
                            .variants
                            .into_iter()
                            .map(|(id, path)| (id, folder.join(path)))
                            .collect();
                        if paths.len() < 2 {
                            paths.clear();
                            paths.insert(String::new(), folder.join(clip));
                        }
                        Source::Video(paths, timing)
                    } else {
                        Source::Images(Paths::from([(String::new(), folder.join(cast.path))]))
                    };
                    for alias in &cast.ids {
                        self.aliases.insert(*alias, cast.id);
                        self.spell_search
                            .entry(key.clone())
                            .or_default()
                            .push_str(&format!(" #{alias}"));
                    }
                    self.assets.insert(
                        key,
                        Asset {
                            title: cast.name,
                            detail: format!(
                                "#{} · {} · {} · {}",
                                cast.id,
                                cast.caster,
                                cast.scene,
                                if matches!(source, Source::Video(..)) {
                                    "Clip"
                                } else {
                                    "Still"
                                }
                            ),
                            source,
                            group: Group::Spell,
                            seconds,
                        },
                    );
                }
            }
            "spells/index.json" => {
                for effect in from_slice::<Spells>(bytes)?.effects {
                    let family = effect
                        .archive
                        .rsplit('/')
                        .next()
                        .unwrap_or("")
                        .trim_end_matches(".EMI");
                    let ability = effect.abilities.first().map(|a| a.id);
                    let mut names = Vec::new();
                    for entry in effect.abilities {
                        if let Some(id) = self.aliases.get(&entry.id)
                            && let Some(s) = self.spell_search.get_mut(&format!("spell:{id}"))
                        {
                            s.push(' ');
                            s.push_str(&entry.name.to_lowercase());
                        }
                        if !names.contains(&entry.name) {
                            names.push(entry.name);
                        }
                    }
                    let mut title = names.join(" / ");
                    if title.is_empty() {
                        title = family.into();
                    }
                    for slot in effect.textures {
                        for (n, v) in slot.views.into_iter().enumerate() {
                            let detail = format!(
                                "{family} · Slot {} · {} bpp · CLUT {}",
                                slot.slot,
                                v.depth,
                                v.clut
                                    .iter()
                                    .map(u32::to_string)
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            );
                            let paths =
                                Paths::from([(String::new(), Path::new("spells").join(v.path))]);
                            let key = format!("palette:{family}:{}:{n}", slot.slot);
                            if let Some(id) = ability {
                                self.spells.insert(key.clone(), id);
                            }
                            self.assets.insert(
                                key,
                                Asset {
                                    title: title.clone(),
                                    detail,
                                    group: Group::Palette,
                                    source: Source::Images(paths),
                                    seconds: 0.,
                                },
                            );
                        }
                    }
                }
            }
            "audio/tracks.json" => {
                let body = crate::storage::json_body(bytes, b"const studioTracks = ");
                for track in from_slice::<Vec<Track>>(body)? {
                    if !track.id.starts_with("audio:") || track.rate <= 0. || track.frames <= 0. {
                        continue;
                    }
                    let seconds = track.frames / track.rate;
                    let mut paths = Paths::new();
                    let sound = Path::new("work/t2-prepared/audio").join(track.wav);
                    if let Some(master) = track.master {
                        paths.insert("original".into(), sound);
                        paths.insert(
                            "master".into(),
                            format!("audio/masters/engine/{master}.wav").into(),
                        );
                    } else {
                        paths.insert(String::new(), sound);
                    }
                    self.assets.insert(
                        track.id,
                        Asset {
                            title: track.title,
                            detail: format!("{} · {seconds:.2} s", track.group),
                            source: Source::Audio(paths),
                            group: Group::Audio,
                            seconds,
                        },
                    );
                }
            }
            "originals/textures.json" => {
                for t in from_slice::<Vec<Texture>>(bytes)? {
                    self.assets.insert(
                        format!("texture:{}", t.id),
                        Asset {
                            title: t.id,
                            detail: t.pack,
                            group: Group::Texture,
                            source: Source::Texture,
                            seconds: 0.,
                        },
                    );
                }
            }
            _ => {}
        }
        Ok(())
    }
}

impl Library {
    pub fn thumbnail(&self, root: &Path, key: &str) -> Option<PathBuf> {
        let asset = self.assets.get(key)?;
        match &asset.source {
            Source::Sprite(bank) => Some(root.join("frames").join(&bank.folder).join("0000.png")),
            Source::Video(..) => self.stills.get(key).map(|p| root.join(p)),
            Source::Audio(_) => None,
            _ => asset
                .path(root, "original")
                .or_else(|| asset.path(root, "")),
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) struct Loader(crate::web::Job<Library>);

#[cfg(target_arch = "wasm32")]
impl Loader {
    pub fn start(root: &Path) -> Self {
        let root = root.to_owned();
        Self(crate::web::Job::spawn(async move {
            let mut library = Library::default();
            for name in INDEXES {
                let path = crate::storage::catalog(root.join(name));
                if crate::storage::published(&path) {
                    library.insert(name, crate::web::get(&path).await);
                }
            }
            Ok(library)
        }))
    }
    pub fn take(&mut self) -> Option<Result<Library, String>> {
        self.0.take()
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct Loader(std::sync::mpsc::Receiver<Library>);

#[cfg(not(target_arch = "wasm32"))]
impl Loader {
    pub fn start(root: &Path) -> Self {
        let root = root.to_owned();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut library = Library::default();
            for name in INDEXES {
                library.insert(
                    name,
                    crate::storage::read(crate::storage::catalog(root.join(name)))
                        .map_err(|e| e.to_string()),
                );
            }
            let _ = sender.send(library);
        });
        Self(receiver)
    }
    pub fn take(&mut self) -> Option<Result<Library, String>> {
        match self.0.try_recv() {
            Ok(library) => Some(Ok(library)),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err("Composer catalog loader stopped".into())),
        }
    }
}
