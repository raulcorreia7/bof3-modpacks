//! Structured-clone compatible browser records. Revision numbers start at one.
use super::{Item, js_error};
use crate::{
    projects::format::{dimensions, extension, filename, hex, inferred_key, kind},
    storage, web,
};
use js_sys::{Array, Uint8Array};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
use web_sys::{Blob, BlobPropertyBag};

#[derive(Clone, Serialize, Deserialize)]
pub(in crate::projects) struct Draft {
    pub id: String,
    pub name: String,
    pub modified: u64,
    pub files: Vec<Asset>,
}
#[derive(Clone, Serialize, Deserialize)]
pub(in crate::projects) struct Asset {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub archived: bool,
    pub revisions: Vec<Revision>,
}
#[derive(Clone, Serialize, Deserialize)]
pub(in crate::projects) struct Revision {
    pub name: String,
    #[serde(with = "serde_wasm_bindgen::preserve")]
    pub body: Blob,
    pub note: String,
    pub at: u64,
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub input: usize,
}

pub(super) fn identity() -> Result<String, String> {
    let mut id = [0; 6];
    web_sys::window()
        .ok_or("Missing window")?
        .crypto()
        .map_err(js_error)?
        .get_random_values_with_u8_array(&mut id)
        .map_err(js_error)?;
    Ok(id.iter().map(|b| format!("{b:02x}")).collect())
}

pub(in crate::projects) use crate::web::bytes;

pub(super) fn blob(data: &[u8], mime: &str) -> Result<Blob, String> {
    let options = BlobPropertyBag::new();
    options.set_type(mime);
    Blob::new_with_u8_array_sequence_and_options(&Array::of1(&Uint8Array::from(data)), &options)
        .map_err(js_error)
}

pub(super) async fn input(path: &Path) -> Result<Vec<u8>, String> {
    if path.starts_with("/imports") {
        let data = storage::read(path).map_err(|e| e.to_string())?;
        storage::remove(path);
        return Ok(data);
    }
    if path.starts_with("/originals") {
        return web::get(path).await;
    }
    Err("Select a local file or a Studio original.".into())
}

impl Draft {
    pub fn new(name: &str) -> Result<Self, String> {
        Ok(Self {
            id: identity()?,
            name: name.into(),
            modified: 0,
            files: Vec::new(),
        })
    }

    pub fn normalize(&mut self) -> Result<(), String> {
        if self.name.trim().is_empty()
            || self.name.chars().count() > 1024
            || self.modified > 8_640_000_000_000_000
        {
            return Err("Invalid project name or date.".into());
        }
        let mut ids = HashSet::new();
        for file in &mut self.files {
            file.normalize()?;
            if !ids.insert(&file.id) {
                return Err("Duplicate project asset.".into());
            }
        }
        Ok(())
    }

    pub fn add(&mut self, revision: Revision, textures: bool) -> Result<(), String> {
        if let Some(file) = self.files.iter_mut().find(|f| f.name == revision.name) {
            file.archived = false;
            return file.replace(revision);
        }
        let key = textures
            .then(|| inferred_key(&revision.name))
            .flatten()
            .filter(|key| !self.files.iter().any(|f| &f.key == key))
            .unwrap_or_default();
        self.files.push(Asset {
            id: identity()?,
            kind: kind(&revision.name).into(),
            name: revision.name.clone(),
            key,
            archived: false,
            revisions: vec![revision],
        });
        Ok(())
    }

    pub fn file(&mut self, id: &str) -> Result<&mut Asset, String> {
        self.files
            .iter_mut()
            .find(|f| f.id == id)
            .ok_or_else(|| "Select a project file.".into())
    }

    pub fn edit(&mut self, id: &str) -> Result<&mut Asset, String> {
        let file = self.file(id)?;
        if file.archived {
            return Err("Restore this file before editing.".into());
        }
        Ok(file)
    }

    pub fn bind(&mut self, id: &str, key: &str) -> Result<(), String> {
        if key != "-"
            && (dimensions(key).is_none()
                || self
                    .files
                    .iter()
                    .any(|f| !f.archived && f.id != id && f.key == key))
        {
            return Err("Choose an unassigned texture key from Textures.".into());
        }
        self.edit(id)?.key = if key == "-" {
            String::new()
        } else {
            key.into()
        };
        Ok(())
    }
}

impl Asset {
    fn normalize(&mut self) -> Result<(), String> {
        filename(&self.name)?;
        if self.id.is_empty() {
            self.id = identity()?;
        }
        if self.kind.is_empty() {
            self.kind = kind(&self.name).into();
        }
        if !hex(&self.id, 12)
            || self.revisions.is_empty()
            || !matches!(
                self.kind.as_str(),
                "image" | "audio" | "video" | "model" | "shader" | "font" | "data" | "other"
            )
            || (!self.key.is_empty() && (self.kind != "image" || dimensions(&self.key).is_none()))
        {
            return Err("Invalid Studio file or texture key.".into());
        }
        for (index, r) in self.revisions.iter_mut().enumerate() {
            filename(&r.name)?;
            if r.method.is_empty() {
                r.method = "original".into();
            }
            if r.input == 0 {
                r.input = index + 1;
            }
            if r.input > index + 1
                || r.method.len() > 64
                || !r
                    .method
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
                || r.at > 8_640_000_000_000_000
                || r.note.chars().count() > 4096
                || r.body.type_().len() > 4096
            {
                return Err("Invalid Studio revision.".into());
            }
        }
        for r in &self.revisions {
            let origin = &self.revisions[r.input - 1];
            if origin.input != r.input || origin.method != "original" {
                return Err("A processed revision must reference an imported source.".into());
            }
        }
        Ok(())
    }

    pub fn current(&self) -> Result<&Revision, String> {
        self.revisions
            .last()
            .ok_or_else(|| "Missing project revision.".into())
    }

    pub fn path(&self, version: usize) -> PathBuf {
        let ext = extension(&self.revisions[version - 1].name);
        PathBuf::from(format!("/imports/preview/{}/{version}.{ext}", self.id))
    }

    pub fn item(&self) -> Result<Item, String> {
        let latest = self.current()?;
        let version = self.revisions.len();
        Ok(Item {
            id: self.id.clone(),
            name: self.name.clone(),
            kind: self.kind.clone(),
            source: self.path(1),
            path: self.path(version),
            key: self.key.clone(),
            method: latest.method.clone(),
            version,
            versions: version,
            removed: self.archived,
            bytes: latest.body.size() as u64,
            blobs: [self.revisions[0].body.clone(), latest.body.clone()],
        })
    }

    pub fn replace(&mut self, mut next: Revision) -> Result<(), String> {
        if kind(&next.name) != self.kind {
            return Err("Import a different type as a new project file.".into());
        }
        next.input = self.revisions.len() + 1;
        self.revisions.push(next);
        Ok(())
    }

    pub fn restore(&mut self, version: usize) -> Result<(), String> {
        let mut row = self
            .revisions
            .get(version.wrapping_sub(1))
            .ok_or("Unknown revision.")?
            .clone();
        row.note = format!("Restored revision {version}");
        row.at = js_sys::Date::now() as u64;
        self.revisions.push(row);
        Ok(())
    }
}

impl Revision {
    pub fn new(name: &str, data: &[u8], note: &str) -> Result<Self, String> {
        filename(name)?;
        let mime = match extension(name).as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            "wav" => "audio/wav",
            "mp3" => "audio/mpeg",
            "flac" => "audio/flac",
            "ogg" | "opus" => "audio/ogg",
            "m4a" => "audio/mp4",
            "aac" => "audio/aac",
            "aiff" | "aif" => "audio/aiff",
            "mp4" => "video/mp4",
            "webm" => "video/webm",
            "json" => "application/json",
            _ => "",
        };
        Ok(Self {
            name: name.into(),
            body: blob(data, mime)?,
            note: note.into(),
            at: js_sys::Date::now() as u64,
            method: "original".into(),
            input: 1,
        })
    }

    pub async fn from_path(path: &Path) -> Result<Self, String> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Missing filename.")?;
        Self::new(name, &input(path).await?, "Imported")
    }
}
