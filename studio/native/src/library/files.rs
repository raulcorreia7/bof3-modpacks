use super::catalog::{Catalog, Entry};
use crate::{Project, media::Volume, ui::button};
use rune::El;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

pub(super) type Loading = std::thread::JoinHandle<Result<Catalog, String>>;
pub(super) fn load_catalog(root: &Path) -> Loading {
    let path = root.to_owned();
    std::thread::spawn(move || Catalog::read(&path))
}
pub(super) fn loaded(job: &mut Option<Loading>) -> Option<Result<Catalog, String>> {
    if !job.as_ref()?.is_finished() {
        return None;
    }
    Some(
        job.take()?
            .join()
            .unwrap_or_else(|_| Err("Inventory reader stopped.".into())),
    )
}

pub(super) fn head(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(limit as u64)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub(super) struct Playback {
    sink: rodio::Sink,
    _stream: rodio::OutputStream,
}
impl Playback {
    pub fn start(path: &Path, volume: Volume) -> Result<Self, String> {
        let file = fs::File::open(path).map_err(|e| e.to_string())?;
        let source =
            rodio::Decoder::new_wav(io::BufReader::new(file)).map_err(|e| e.to_string())?;
        let (stream, handle) = rodio::OutputStream::try_default().map_err(|e| e.to_string())?;
        let sink = rodio::Sink::try_new(&handle).map_err(|e| e.to_string())?;
        volume.apply(&sink);
        sink.append(source);
        Ok(Self {
            sink,
            _stream: stream,
        })
    }

    pub fn set_volume(&self, volume: Volume) {
        volume.apply(&self.sink);
    }

    pub fn ended(&mut self) -> Result<bool, String> {
        Ok(self.sink.empty())
    }
}

pub(super) fn actions(mut bar: El, path: &Path, row: &Entry, _: &Project) -> El {
    let folder = path.parent().unwrap_or(path).to_owned();
    if matches!(
        row.kind.as_str(),
        "PNG" | "JSON" | "WAV" | "MKV" | "GLB" | "MID" | "SF2" | "TXT"
    ) {
        let file = path.to_owned();
        bar = bar.child(button("library.open", "Open file", false, move |s| {
            s.open(&file)
        }));
    }
    bar.child(button("library.folder", "Show folder", false, move |s| {
        s.open(&folder)
    }))
}

pub(super) fn local(root: &Path, relative: &str) -> Result<PathBuf, String> {
    if relative.is_empty() {
        return Err("Reserved slot · no file assigned".into());
    }
    let path = root
        .join(relative)
        .canonicalize()
        .map_err(|e| format!("Cannot locate file · {e}"))?;
    if !path.starts_with(root) || !path.is_file() {
        return Err("File unavailable in this workspace.".into());
    }
    Ok(path)
}

fn edits_dir(root: &Path) -> Result<PathBuf, String> {
    let dir = root.join("edits");
    if dir.is_symlink() {
        return Err("The edits folder must be local to this workspace.".into());
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    dir.canonicalize().map_err(|e| e.to_string())
}

fn save_copy(root: &Path, path: &Path, text: &str) -> Result<(), String> {
    // Validate without serializing through floating point or changing key order.
    serde_json::from_str::<serde::de::IgnoredAny>(text).map_err(|e| e.to_string())?;
    let parent = path
        .parent()
        .ok_or("Choose a filename.")?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !parent.starts_with(edits_dir(root)?)
        || path
            .extension()
            .is_none_or(|s| !s.eq_ignore_ascii_case("json"))
    {
        return Err("Choose a new JSON file inside edits.".into());
    }
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    temp.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    temp.persist_noclobber(path).map_err(|e| e.to_string())?;
    Ok(())
}

pub(super) fn export(root: &Path, path: &Path, text: &str) -> Result<String, String> {
    let Some(dest) = rfd::FileDialog::new()
        .set_directory(edits_dir(root)?)
        .set_file_name(path.file_name().unwrap_or_default().to_string_lossy())
        .add_filter("JSON", &["json"])
        .save_file()
    else {
        return Ok(String::new());
    };
    save_copy(root, &dest, text)?;
    Ok(format!("Saved {}", dest.display()))
}

// Mirroring the inventory path keeps repeated filenames in different archives separate.
fn history(root: &Path, relative: &Path, create: bool) -> Result<PathBuf, String> {
    let mut folder = root.join("edits");
    for component in Path::new("library")
        .components()
        .chain(relative.components())
    {
        let Component::Normal(name) = component else {
            return Err("Expected a local inventory path.".into());
        };
        if folder.is_symlink() {
            return Err("Revision folders must be local.".into());
        }
        folder.push(name);
    }
    if folder.is_symlink() {
        return Err("Revision folders must be local.".into());
    }
    if create {
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    }
    Ok(folder)
}

pub(super) fn revisions(root: &Path, relative: &Path) -> Result<Vec<PathBuf>, String> {
    let folder = history(root, relative, false)?;
    if !folder.exists() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for file in fs::read_dir(folder).map_err(|e| e.to_string())? {
        let path = file.map_err(|e| e.to_string())?.path();
        if path.is_file() && !path.is_symlink() && number(&path).is_some() {
            files.push(path);
        }
    }
    files.sort_by_key(|path| number(path));
    Ok(files)
}

fn number(path: &Path) -> Option<u64> {
    path.file_name()?
        .to_str()?
        .strip_prefix('v')?
        .strip_suffix(".json")?
        .parse()
        .ok()
}

pub(super) fn save_revision(root: &Path, relative: &Path, text: &str) -> Result<PathBuf, String> {
    let next = revisions(root, relative)?
        .last()
        .and_then(|path| number(path))
        .unwrap_or(0)
        .checked_add(1)
        .ok_or("Revision number too large.")?;
    let path = history(root, relative, true)?.join(format!("v{next:04}.json"));
    save_copy(root, &path, text)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revisions_are_local_lossless_and_never_clobbered() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let source = Path::new("areas/01.json");
        let text = r#"{"n":1234567890123456789}"#;
        assert!(save_revision(root, source, "[NaN]").is_err());
        assert!(save_revision(root, Path::new("../bad.json"), text).is_err());
        assert!(save_copy(root, &root.join("original.json"), text).is_err());
        let first = save_revision(root, source, text).unwrap();
        assert!(save_copy(root, &first, "[]").is_err());
        let second = save_revision(root, source, "[]").unwrap();
        assert_eq!(fs::read_to_string(&first).unwrap(), text);
        assert_eq!(revisions(root, source).unwrap(), vec![first, second]);
        assert!(
            revisions(root, Path::new("other/01.json"))
                .unwrap()
                .is_empty()
        );
    }
    #[cfg(unix)]
    #[test]
    fn external_links_do_not_escape_workspace() {
        let root = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        fs::write(other.path().join("test.json"), "{}").unwrap();
        std::os::unix::fs::symlink(other.path(), root.path().join("edits")).unwrap();
        assert!(local(root.path(), "edits/test.json").is_err());
        assert!(save_revision(root.path(), Path::new("test.json"), "{}").is_err());
    }
}
