//! Shared file operations for native projects and the browser's virtual project.
//! Browser reads never block the UI. Panels fetch remote inputs before decoding them.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) mod images;
mod load;
pub(crate) use load::Load;
use std::path::{Path, PathBuf};

#[cfg(not(target_arch = "wasm32"))]
pub use std::fs::{read, read_to_string, write};

#[cfg(not(target_arch = "wasm32"))]
pub fn is_file(path: impl AsRef<Path>) -> bool {
    path.as_ref().is_file()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn is_dir(path: impl AsRef<Path>) -> bool {
    path.as_ref().is_dir()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn exists(path: impl AsRef<Path>) -> bool {
    path.as_ref().exists()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = dir
        .read_dir()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    files.sort_unstable();
    files
}

#[cfg(not(target_arch = "wasm32"))]
pub fn image(path: impl AsRef<Path>) -> image::ImageResult<image::DynamicImage> {
    image::open(path)
}

#[cfg(any(test, target_arch = "wasm32"))]
mod cache;

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::*;

#[cfg(target_arch = "wasm32")]
pub fn image(path: impl AsRef<Path>) -> image::ImageResult<image::DynamicImage> {
    image::load_from_memory(&read(path)?)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn published(path: &Path) -> bool {
    path.is_file()
}

/// A current catalog wins even if a stale script remains in an upgraded project.
pub(crate) fn catalog(path: PathBuf) -> PathBuf {
    if [
        "audio/tracks.json",
        "music/tracks.json",
        "listening/index.json",
        "gallery-core.json",
    ]
    .iter()
    .any(|name| path.ends_with(name))
        && !published(&path)
    {
        let legacy = path.with_extension("js");
        if published(&legacy) {
            return legacy;
        }
    }
    path
}

/// Strip only the exact old assignment. Serde still validates the entire payload.
pub(crate) fn json_body<'a>(input: &'a [u8], prefix: &[u8]) -> &'a [u8] {
    let input = input.trim_ascii();
    input
        .strip_prefix(prefix)
        .and_then(|b| b.strip_suffix(b";"))
        .unwrap_or(input)
}
