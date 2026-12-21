//! Only prepared inventory rows are addressable over HTTP. Drafts never leave this client.
use super::{
    Library,
    catalog::{Catalog, Entry, public_path},
};
use crate::{Project, media::Volume, storage, ui::button, web};
use rune::El;
use std::{
    io,
    path::{Path, PathBuf},
};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{HtmlAnchorElement, HtmlAudioElement};

pub(super) type Loading = web::Job<Catalog>;
pub(super) fn load_catalog(root: &Path) -> Loading {
    let path = root.join("catalog/inventory.csv");
    web::Job::spawn(async move {
        let bytes = web::get_uncached(&web::url(&path)).await?;
        Catalog::parse(bytes.as_slice(), true)
    })
}
pub(super) fn loaded(job: &mut Option<Loading>) -> Option<Result<Catalog, String>> {
    let result = job.as_mut()?.take()?;
    *job = None;
    Some(result)
}

pub(super) fn local(root: &Path, relative: &str) -> Result<PathBuf, String> {
    if !public_path(relative) {
        return Err("File unavailable in this inventory.".into());
    }
    Ok(root.join(relative))
}

pub(super) fn head(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = storage::read(path)?;
    bytes.truncate(limit);
    Ok(bytes)
}

// Inspect a sample, model or bank without downloading megabytes per selection.
pub(super) type Preview = web::Job<Option<Vec<u8>>>;
impl Library {
    pub(super) fn request_preview(&mut self, root: &Path, index: usize, path: PathBuf) {
        let row = &self.catalog.entries[index];
        let limit = match row.kind.as_str() {
            "WAV" => Some(65536),
            "SF2" | "GLB" | "MID" | "BDF" | "FNT" | "H" => Some(3072),
            _ => None,
        };
        let mut files = vec![];
        if limit.is_none() && !self.drafts.contains_key(&path) {
            files.push(path.clone());
        }
        if let Some((layout, area)) = self.catalog.grid(index) {
            for record in [Some(layout), area].into_iter().flatten() {
                let companion = root.join(&record.path);
                if !files.contains(&companion) {
                    files.push(companion);
                }
            }
        }
        if matches!(row.kind.as_str(), "BDF" | "FNT" | "H")
            && let Some(j) = self.catalog.image(index)
        {
            files.push(root.join(&self.catalog.entries[j].path));
        }
        self.note = "Loading preview…".into();
        self.file = Some(path.clone());
        self.preview = Some(web::Job::spawn(async move {
            for file in files {
                web::get(&file).await?;
            }
            match limit {
                Some(limit) => web::prefix(&path, limit).await.map(Some),
                None => Ok(None),
            }
        }));
    }

    pub(super) fn poll_preview(&mut self, root: &Path) -> bool {
        let Some(result) = self.preview.as_mut().and_then(web::Job::take) else {
            return false;
        };
        self.preview = None;
        self.note.clear();
        let (Some(i), Some(path)) = (self.selected, self.file.clone()) else {
            return false;
        };
        match result {
            Ok(bytes) => self.finish_preview(root, i, path, bytes),
            Err(error) => self.note = error,
        }
        true
    }
}

pub(super) struct Playback {
    audio: HtmlAudioElement,
    started: web::Job<()>,
}
impl Playback {
    pub fn start(path: &Path, volume: Volume) -> Result<Self, String> {
        let audio = HtmlAudioElement::new_with_src(&web::url(path))
            .map_err(|_| "Cannot create browser audio.")?;
        audio.set_volume(f64::from(volume.percent()) / 100.);
        let promise = audio.play().map_err(|_| "Playback blocked by browser.")?;
        let started = web::Job::spawn(async move {
            JsFuture::from(promise)
                .await
                .map(|_| ())
                .map_err(|_| "Could not play this audio.".into())
        });
        Ok(Self { audio, started })
    }
    pub fn set_volume(&self, volume: Volume) {
        self.audio.set_volume(f64::from(volume.percent()) / 100.);
    }
    pub fn ended(&mut self) -> Result<bool, String> {
        if let Some(result) = self.started.take() {
            result?;
        }
        if self.audio.error().is_some() {
            return Err("Audio stream unavailable.".into());
        }
        Ok(self.audio.ended())
    }
}
impl Drop for Playback {
    fn drop(&mut self) {
        let _ = self.audio.pause();
        let _ = self.audio.remove_attribute("src");
        self.audio.load();
    }
}

pub(super) fn actions(bar: El, _: &Path, row: &Entry, project: &Project) -> El {
    let original = project.root.join(&row.path);
    bar.child(button(
        "library.download",
        "Download original",
        false,
        move |s| {
            if let Err(error) = download(&original) {
                s.error(error);
            }
        },
    ))
}

pub(super) fn revisions(root: &Path, relative: &Path) -> Result<Vec<PathBuf>, String> {
    Ok(storage::files(&root.join("edits/library").join(relative)))
}

pub(super) fn save_revision(root: &Path, relative: &Path, text: &str) -> Result<PathBuf, String> {
    serde_json::from_str::<serde::de::IgnoredAny>(text).map_err(|e| e.to_string())?;
    let number = revisions(root, relative)?.len() + 1;
    let saved = root
        .join("edits/library")
        .join(relative)
        .join(format!("revision-{number:06}.json"));
    if storage::is_file(&saved) {
        return Err("Revision already exists.".into());
    }
    storage::write(&saved, text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(saved)
}

pub(super) fn download(path: &Path) -> Result<(), String> {
    let relative = path
        .strip_prefix("/")
        .unwrap_or(path)
        .to_str()
        .unwrap_or_default();
    if relative != "catalog/inventory.csv" && !public_path(relative) {
        return Err("Only prepared inventory downloads are available.".into());
    }
    let name = path
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or("Invalid filename.")?;
    let document = web_sys::window()
        .and_then(|w| w.document())
        .ok_or("No document.")?;
    let link: HtmlAnchorElement = document
        .create_element("a")
        .map_err(|_| "Cannot create download.")?
        .unchecked_into();
    link.set_href(&web::url(path));
    link.set_download(name);
    link.click();
    Ok(())
}

pub(super) fn export(_: &Path, path: &Path, text: &str) -> Result<String, String> {
    serde_json::from_str::<serde::de::IgnoredAny>(text).map_err(|e| e.to_string())?;
    let name = path
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or("Invalid filename.")?;
    web::download(name, text.as_bytes())?;
    Ok(format!("Downloaded {name}"))
}
