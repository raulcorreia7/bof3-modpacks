use crate::storage;
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct File {
    pub path: String,
    pub bytes: u64,
}

#[derive(Deserialize)]
struct Index {
    version: u32,
    files: Vec<File>,
}

pub(crate) fn validate(name: &str) -> Result<(), String> {
    let component = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    };
    let mut parts = name.split('/');
    let supported = match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some("BIN"), Some(folder), Some(file), None) => {
            component(folder)
                && file
                    .split_once('.')
                    .is_some_and(|(stem, ext)| component(stem) && matches!(ext, "EMI" | "STR"))
        }
        (Some("LOGO"), Some("CAPCOM30.STR" | "LOGO.EXE"), None, None) => true,
        (Some("SLUS_004.22" | "SYSTEM.CNF"), None, None, None) => true,
        _ => false,
    };
    if supported {
        Ok(())
    } else {
        Err("Expected a canonical game file path relative to the disc".into())
    }
}

fn source(root: &Path) -> PathBuf {
    let disc = root.join("disc");
    #[cfg(not(target_arch = "wasm32"))]
    if !disc.exists()
        && let Some(tree) = std::env::var_os("BOF3_TREE").filter(|tree| !tree.is_empty())
    {
        return PathBuf::from(tree);
    }
    disc
}

pub fn path(root: &Path, name: &str) -> Result<PathBuf, String> {
    validate(name)?;
    let disc = source(root);
    let file = disc.join(name);
    #[cfg(not(target_arch = "wasm32"))]
    if !file
        .canonicalize()
        .map_err(|e| format!("{name} · {e}"))?
        .starts_with(disc.canonicalize().map_err(|e| e.to_string())?)
    {
        return Err("File is outside the extracted disc".into());
    }
    Ok(file)
}

pub fn read(root: &Path, name: &str) -> Result<Vec<u8>, String> {
    storage::read(path(root, name)?).map_err(|e| format!("{name} · {e}"))
}

pub fn files(root: &Path) -> Result<Vec<File>, String> {
    let disc = source(root);
    let index = disc.join("index.json");
    #[cfg(not(target_arch = "wasm32"))]
    if !index.is_file() {
        return scan(&disc);
    }
    let json = storage::read(index).map_err(|e| format!("Disc index · {e}"))?;
    let mut index: Index =
        serde_json::from_slice(&json).map_err(|e| format!("Disc index · {e}"))?;
    if index.version != 1 {
        return Err(format!("Unsupported disc index version {}", index.version));
    }
    for file in &index.files {
        validate(&file.path)?;
    }
    index.files.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    if index
        .files
        .windows(2)
        .any(|pair| pair[0].path == pair[1].path)
    {
        return Err("Duplicate file in disc index".into());
    }
    Ok(index.files)
}

/// Enumerate only retail files at their disc directory depths. Extracted
/// sidecars and unpacked archive directories can contain thousands of files.
#[cfg(not(target_arch = "wasm32"))]
fn scan(disc: &Path) -> Result<Vec<File>, String> {
    fn scan_dir(disc: &Path, dir: &Path, found: &mut Vec<File>) -> std::io::Result<()> {
        for item in dir.read_dir()? {
            let item = item?;
            let kind = item.file_type()?;
            let absolute = item.path();
            let relative = absolute
                .strip_prefix(disc)
                .expect("children stay under the root");
            let name = relative.to_string_lossy().replace('\\', "/");
            if kind.is_dir() && (matches!(name.as_str(), "LOGO" | "BIN") || dir == disc.join("BIN"))
            {
                scan_dir(disc, &absolute, found)?;
            } else if kind.is_file() && validate(&name).is_ok() {
                found.push(File {
                    path: name,
                    bytes: item.metadata()?.len(),
                });
            }
        }
        Ok(())
    }
    let mut found = Vec::new();
    scan_dir(disc, disc, &mut found).map_err(|e| format!("Extracted disc · {e}"))?;
    found.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}
