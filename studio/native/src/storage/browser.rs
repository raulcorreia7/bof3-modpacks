use super::{Path, PathBuf, cache::Cache};
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io;
use std::sync::Arc;

#[derive(Default, Deserialize)]
struct Manifest {
    #[serde(default)]
    project: Option<Identity>,
    files: HashSet<PathBuf>,
    dirs: HashSet<PathBuf>,
}

#[derive(Deserialize)]
struct Identity {
    id: String,
    name: String,
}

pub(crate) fn identity() -> Option<(String, String)> {
    FILES.with_borrow(|m| m.project.as_ref().map(|p| (p.id.clone(), p.name.clone())))
}

thread_local! {
    static FILES: RefCell<Manifest> = RefCell::default();
    static DRAFTS: RefCell<HashMap<PathBuf, Arc<[u8]>>> = RefCell::default();
    static DOWNLOADS: RefCell<Cache> = RefCell::new(Cache::new(96 * 1024 * 1024));
}

fn key(path: &Path) -> &Path {
    path.strip_prefix("/").unwrap_or(path)
}

pub(crate) fn set_manifest(bytes: &[u8]) -> Result<(), String> {
    let index = serde_json::from_slice(bytes).map_err(|e| format!("Published asset list · {e}"))?;
    FILES.set(index);
    Ok(())
}

pub(crate) fn remember(path: &Path, bytes: &[u8]) {
    DOWNLOADS.with_borrow_mut(|cache| cache.insert(key(path), bytes));
}

pub fn cached(path: impl AsRef<Path>) -> bool {
    let path = key(path.as_ref());
    DRAFTS.with_borrow(|drafts| drafts.contains_key(path))
        || DOWNLOADS.with_borrow(|cache| cache.contains(path))
}

pub(crate) fn draft(path: &Path) -> Option<Arc<[u8]>> {
    DRAFTS.with_borrow(|drafts| drafts.get(key(path)).cloned())
}

pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    let path = key(path.as_ref());
    draft(path)
        .map(|data| data.to_vec())
        .or_else(|| DOWNLOADS.with_borrow_mut(|cache| cache.read(path)))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("{} has not been loaded", path.display()),
            )
        })
}

pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
    String::from_utf8(read(path)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn write(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    let path = key(path.as_ref());
    if !path
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)))
        || path.file_name().is_none()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid project path",
        ));
    }
    DRAFTS.with_borrow_mut(|drafts| drafts.insert(path.to_owned(), Arc::from(bytes.as_ref())));
    Ok(())
}

pub fn remove(path: impl AsRef<Path>) {
    let path = key(path.as_ref());
    DRAFTS.with_borrow_mut(|drafts| drafts.remove(path));
    DOWNLOADS.with_borrow_mut(|cache| cache.remove(path));
}

pub(crate) fn published(path: &Path) -> bool {
    FILES.with_borrow(|index| index.files.contains(key(path)))
}

pub fn is_file(path: impl AsRef<Path>) -> bool {
    let path = key(path.as_ref());
    if cached(path) || published(path) {
        return true;
    }
    // Dense records come from the individual validated catalogs. Listing all 2.7M
    // renders in a second manifest would cost more than the entire application.
    let name = path.to_string_lossy();
    let prefix = name.split('/').next().unwrap_or_default();
    match prefix {
        "editions" => name.contains("/upscaled/") && name.ends_with(".png"),
        "originals" | "frames" | "sprite-editions" | "items" | "casts" | "spells" | "scenes"
        | "toggles" | "maps" | "materials" | "relief" | "work" | "palettes" | "aseprite" => true,
        "audio" => !name.starts_with("audio/packs/"),
        _ => false,
    }
}

pub fn is_dir(path: impl AsRef<Path>) -> bool {
    let path = key(path.as_ref());
    FILES.with_borrow(|index| index.dirs.contains(path))
        || DRAFTS.with_borrow(|drafts| {
            drafts
                .keys()
                .any(|file| file.starts_with(path) && file != path)
        })
}

pub fn exists(path: impl AsRef<Path>) -> bool {
    is_file(&path) || is_dir(path)
}

pub(crate) fn published_models() -> Vec<PathBuf> {
    FILES.with_borrow(|index| {
        index
            .files
            .iter()
            .filter(|path| path.extension().is_some_and(|ext| ext == "glb"))
            .cloned()
            .collect()
    })
}

pub fn files(dir: &Path) -> Vec<PathBuf> {
    let matches = |file: &&PathBuf| file.parent() == Some(key(dir));
    let mut result = FILES.with_borrow(|index| {
        index
            .files
            .iter()
            .filter(matches)
            .cloned()
            .collect::<Vec<_>>()
    });
    DRAFTS.with_borrow(|drafts| result.extend(drafts.keys().filter(matches).cloned()));
    result.sort_unstable();
    result.dedup();
    result
        .into_iter()
        .filter_map(|file| file.file_name().map(|name| dir.join(name)))
        .collect()
}
