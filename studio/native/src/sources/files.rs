//! Shared user-selected input and copy-only output for game file and field editors.
use crate::storage;
use std::path::Path;

type Selection = Result<Option<(String, Vec<u8>)>, String>;

pub(crate) struct Picker {
    #[cfg(target_arch = "wasm32")]
    pending: crate::web::Job<std::path::PathBuf>,
    #[cfg(not(target_arch = "wasm32"))]
    ready: Option<Selection>,
}

impl Picker {
    pub(crate) fn choose(extensions: &[&str]) -> Self {
        #[cfg(target_arch = "wasm32")]
        {
            let accept = extensions
                .iter()
                .map(|s| format!(".{s}"))
                .collect::<Vec<_>>()
                .join(",");
            Self {
                pending: crate::web::pick(&accept),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = rfd::FileDialog::new()
                .add_filter("Studio files", extensions)
                .pick_file();
            Self {
                ready: Some(path.as_deref().map(read).transpose()),
            }
        }
    }

    pub(crate) fn take(&mut self) -> Option<Selection> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.ready.take()
        }
        #[cfg(target_arch = "wasm32")]
        {
            Some(match self.pending.take()? {
                Ok(path) => {
                    let result = read(&path).map(Some);
                    storage::remove(&path);
                    result
                }
                Err(message) if message == "Import canceled" => Ok(None),
                Err(message) => Err(message),
            })
        }
    }
}

fn read(path: &Path) -> Result<(String, Vec<u8>), String> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Select a named file.")?;
    #[cfg(not(target_arch = "wasm32"))]
    {
        let metadata = path.metadata().map_err(|e| format!("{name} · {e}"))?;
        if !metadata.is_file() || metadata.len() > 256 * 1024 * 1024 {
            return Err("Choose a regular file up to 256 MiB.".into());
        }
    }
    let bytes = storage::read(path).map_err(|e| format!("{name} · {e}"))?;
    Ok((name.into(), bytes))
}

pub(crate) fn save(name: &str, data: &[u8]) -> Result<bool, String> {
    export(None, name, data)
}

pub(crate) fn save_pack(root: &Path, name: &str, data: &[u8]) -> Result<bool, String> {
    export(Some(&root.join("edits/archives")), name, data)
}

#[cfg(target_arch = "wasm32")]
fn export(_folder: Option<&Path>, name: &str, data: &[u8]) -> Result<bool, String> {
    validate_name(name)?;
    crate::web::download(name, data)?;
    Ok(true)
}

fn validate_name(name: &str) -> Result<(), String> {
    if name.contains(['/', '\\', '\0']) || matches!(name, "" | "." | "..") {
        return Err("Enter a file name without a path.".into());
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn save_copy(path: &Path, name: &str) -> Result<bool, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    export(None, name, file)
}

#[cfg(not(target_arch = "wasm32"))]
fn export(folder: Option<&Path>, name: &str, data: impl std::io::Read) -> Result<bool, String> {
    validate_name(name)?;
    let extension = name
        .rsplit_once('.')
        .map(|(_, ext)| ext)
        .ok_or("Missing file extension.")?;
    let mut dialog = rfd::FileDialog::new();
    if let Some(dir) = folder {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Cannot prepare the pack folder · {e}"))?;
        dialog = dialog.set_directory(dir);
    }
    let Some(mut path) = dialog
        .set_file_name(name)
        .add_filter(extension, &[extension])
        .save_file()
    else {
        return Ok(false);
    };
    if path.extension().is_none() {
        path.set_extension(extension);
    }
    write_new(&path, data)?;
    Ok(true)
}

#[cfg(not(target_arch = "wasm32"))]
fn write_new(path: &Path, mut data: impl std::io::Read) -> Result<(), String> {
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().ok_or("Choose a folder.")?)
        .map_err(|e| e.to_string())?;
    std::io::copy(&mut data, temp.as_file_mut()).map_err(|e| e.to_string())?;
    temp.persist_noclobber(path)
        .map_err(|e| format!("Choose a new filename · {}", e.error))?;
    Ok(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn export_cannot_overwrite_a_source() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("AREA024.EMI");
    write_new(&path, &b"source"[..]).unwrap();
    assert!(write_new(&path, &b"edit"[..]).is_err());
    assert_eq!(
        read(&path).unwrap(),
        ("AREA024.EMI".into(), b"source".to_vec())
    );
    assert!(save("../outside.pk4", b"").is_err());
}
