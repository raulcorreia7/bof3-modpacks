//! Version-one scene files embed user media as data URLs. Rebind local keys when
//! opening a document so undo can still find the previous document's imports.
use super::{
    catalog::{Asset, Catalog, Group},
    model::Scene,
};
use crate::storage;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

// Early scene files used one area/tick key for every camera. Recover it only
// when the selected editions point at a single capture.
fn resolve_backdrop(layer: &mut super::Layer, library: &Catalog) -> Result<(), String> {
    let key = &mut layer.asset;
    if !key.starts_with("shot:") && !key.starts_with("area:") {
        return Ok(());
    }
    let sides = [&layer.left, &layer.right];
    let matches = |a: &Asset| {
        let options = a.variants();
        sides
            .iter()
            .all(|id| id.as_str() == "original" || options.contains(&id.as_str()))
    };
    if !library.get(key).is_some_and(matches) {
        let prefix = format!("{key}:");
        let mut candidates = library
            .range(prefix.clone()..)
            .take_while(|(k, _)| k.starts_with(&prefix))
            .filter(|(_, asset)| matches(asset));
        if let Some((id, _)) = candidates.next() {
            if candidates.next().is_some() {
                return Err(format!(
                    "Multiple camera routes match {key}. Select a capture in Game scenes."
                ));
            }
            key.clone_from(id);
        }
    }
    if let Some(asset) = library.get(key) {
        let options = asset.variants();
        if !options.contains(&"original") {
            for id in [&mut layer.left, &mut layer.right] {
                if id == "original" {
                    *id = if options.contains(&"control") {
                        "control"
                    } else {
                        "plain"
                    }
                    .into();
                }
            }
        }
    }
    Ok(())
}

#[derive(Deserialize, Serialize)]
struct Document {
    #[serde(flatten)]
    scene: Scene,
    imports: Vec<Part>,
}
#[derive(Deserialize, Serialize)]
struct Part {
    key: String,
    name: String,
    content: String,
}

const TYPES: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("webp", "image/webp"),
    ("wav", "audio/wav"),
    ("wav", "audio/x-wav"),
    ("wav", "audio/wave"),
    ("ogg", "audio/ogg"),
    ("oga", "audio/ogg"),
    ("opus", "audio/opus"),
    ("flac", "audio/flac"),
    ("flac", "audio/x-flac"),
    ("mp3", "audio/mpeg"),
    ("mp3", "audio/mp3"),
    ("m4a", "audio/mp4"),
    ("m4a", "audio/x-m4a"),
    ("aac", "audio/aac"),
    ("weba", "audio/webm"),
    ("aiff", "audio/aiff"),
    ("aif", "audio/x-aiff"),
    ("webm", "video/webm"),
    ("mp4", "video/mp4"),
];

fn mime(path: &Path) -> Result<&'static str, String> {
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    TYPES
        .iter()
        .find(|(e, _)| e.eq_ignore_ascii_case(&ext))
        .map(|(_, m)| *m)
        .ok_or_else(|| "Choose a PNG, JPEG, WebP, audio, WebM or MP4 file.".into())
}

pub(super) fn save_scene(scene: &Scene, library: &Catalog) -> Result<Vec<u8>, String> {
    let locals = scene
        .layers
        .iter()
        .map(|l| &l.asset)
        .filter(|k| k.starts_with("local:"))
        .collect::<BTreeSet<_>>();
    let mut imports = Vec::new();
    for key in locals {
        let asset = library.get(key).ok_or("Missing imported asset")?;
        let path = asset.path(Path::new(""), "").ok_or("Missing import path")?;
        let bytes = storage::read(&path).map_err(|e| format!("{} · {e}", asset.title))?;
        let mut content = format!("data:{};base64,", asset.detail);
        STANDARD.encode_string(bytes, &mut content);
        imports.push(Part {
            key: key.clone(),
            name: asset.title.clone(),
            content,
        });
    }
    serde_json::to_vec_pretty(&Document {
        scene: scene.clone(),
        imports,
    })
    .map_err(|e| e.to_string())
}

#[derive(Default)]
pub(super) struct Imports {
    next: u64,
    #[cfg(not(target_arch = "wasm32"))]
    temp: Option<tempfile::TempDir>,
}

impl Imports {
    fn key(&mut self) -> String {
        let key = format!("local:{}", self.next);
        self.next += 1;
        key
    }
    pub fn file(&mut self, path: PathBuf) -> Result<(String, Asset), String> {
        let name = path
            .file_name()
            .ok_or("Select a media file")?
            .to_string_lossy()
            .into_owned();
        let kind = mime(&path)?;
        if kind.starts_with("image/") {
            storage::image(&path).map_err(|e| format!("{name} · {e}"))?;
        }
        Ok((self.key(), Asset::imported(name, kind, path)))
    }
    fn embedded(&mut self, part: Part) -> Result<(String, Asset), String> {
        let (kind, payload) = part
            .content
            .strip_prefix("data:")
            .and_then(|s| s.split_once(";base64,"))
            .ok_or("Invalid embedded media")?;
        let (ext, mime) = TYPES
            .iter()
            .find(|(_, m)| m.eq_ignore_ascii_case(kind))
            .ok_or_else(|| format!("Unsupported media type {kind}"))?;
        let bytes = STANDARD
            .decode(payload)
            .map_err(|e| format!("{} · {e}", part.name))?;
        if bytes.is_empty() {
            return Err("Empty embedded media".into());
        }
        if mime.starts_with("image/") {
            image::load_from_memory(&bytes).map_err(|e| format!("{} · {e}", part.name))?;
        }
        let name = format!("{}.{}", self.next, ext);
        #[cfg(not(target_arch = "wasm32"))]
        let path = {
            if self.temp.is_none() {
                self.temp = Some(tempfile::tempdir().map_err(|e| e.to_string())?);
            }
            self.temp.as_ref().unwrap().path().join(name)
        };
        #[cfg(target_arch = "wasm32")]
        let path = Path::new("/imports/composer").join(name);
        storage::write(&path, bytes).map_err(|e| e.to_string())?;
        Ok((self.key(), Asset::imported(part.name, mime, path)))
    }
    pub fn open(&mut self, data: &[u8], library: &mut Catalog) -> Result<Scene, String> {
        let Document { mut scene, imports } =
            serde_json::from_slice(data).map_err(|e| format!("Scene JSON · {e}"))?;
        scene.validate()?;
        let mut parts = BTreeMap::new();
        for part in imports {
            let valid = part
                .key
                .strip_prefix("local:")
                .is_some_and(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit()));
            if !valid || parts.insert(part.key.clone(), part).is_some() {
                return Err("Invalid or duplicate import".into());
            }
        }
        let mut media = Catalog::new();
        let mut names = BTreeMap::<String, String>::new();
        for layer in &mut scene.layers {
            resolve_backdrop(layer, library)?;
            let key = &mut layer.asset;
            let asset = if key.starts_with("local:") {
                if !names.contains_key(key) {
                    let part = parts
                        .remove(key)
                        .ok_or_else(|| format!("Missing import {key}"))?;
                    let (id, asset) = self.embedded(part)?;
                    media.insert(id.clone(), asset);
                    names.insert(key.clone(), id);
                }
                key.clone_from(&names[key]);
                &media[key]
            } else {
                library
                    .get(key)
                    .ok_or_else(|| format!("Missing library entry {key}"))?
            };
            if layer.clip >= asset.motions().len() as i32 {
                return Err(format!("Invalid animation for {key}"));
            }
            let variants = asset.variants();
            for side in [&mut layer.left, &mut layer.right] {
                if asset.group == Group::Spell && side.is_empty() && variants.contains(&"original")
                {
                    *side = "original".into();
                }
                if !variants.contains(&side.as_str()) {
                    return Err(format!("Unavailable edition {side} for {key}"));
                }
            }
        }
        library.append(&mut media);
        Ok(scene)
    }
}

pub(super) fn png(pixels: &rune::Pixels) -> Result<Vec<u8>, String> {
    use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
    pixels
        .with_rgba(|w, h, bytes| {
            let mut buffer = Vec::new();
            PngEncoder::new(&mut buffer)
                .write_image(bytes, w, h, ExtendedColorType::Rgba8)
                .map_err(|e| e.to_string())?;
            Ok(buffer)
        })
        .ok_or("Frame unavailable")?
}

pub(super) fn save(name: &str, bytes: &[u8]) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        crate::web::download(name, bytes)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = destination(name)?;
        storage::write(path, bytes).map_err(|e| e.to_string())
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn destination(name: &str) -> Result<PathBuf, String> {
    let ext = name.rsplit_once('.').unwrap().1;
    rfd::FileDialog::new()
        .set_file_name(name)
        .add_filter(ext, &[ext])
        .save_file()
        .ok_or_else(|| "Save canceled".into())
}

#[derive(Clone, Copy)]
pub(super) enum Pick {
    Scene,
    Media,
}
pub(super) struct Picker {
    pub kind: Pick,
    #[cfg(target_arch = "wasm32")]
    pending: crate::web::Job<Vec<PathBuf>>,
    #[cfg(not(target_arch = "wasm32"))]
    pending: Option<Vec<PathBuf>>,
}
impl Picker {
    pub fn new(kind: Pick) -> Self {
        #[cfg(target_arch = "wasm32")]
        let pending = match kind {
            Pick::Media => crate::web::pick_many(
                "image/png,image/jpeg,image/webp,audio/*,video/webm,video/mp4",
            ),
            Pick::Scene => {
                crate::web::Job::spawn(async { Ok(vec![crate::web::choose(".json").await?]) })
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        let pending = match kind {
            Pick::Media => rfd::FileDialog::new()
                .add_filter("Media", &TYPES.iter().map(|t| t.0).collect::<Vec<_>>())
                .pick_files(),
            Pick::Scene => rfd::FileDialog::new()
                .add_filter("Scene", &["json"])
                .pick_file()
                .map(|p| vec![p]),
        };
        Self { kind, pending }
    }
    pub fn take(&mut self) -> Option<Result<Vec<PathBuf>, String>> {
        #[cfg(target_arch = "wasm32")]
        {
            self.pending.take()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Some(self.pending.take().ok_or_else(|| "Import canceled".into()))
        }
    }
}
