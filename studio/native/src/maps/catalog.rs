use super::VARIANTS;
use std::path::{Path, PathBuf};

pub(super) struct Area {
    pub(super) name: String,
    pub(super) paths: [Option<PathBuf>; VARIANTS.len()],
}

const FOLDERS: [&str; 4] = ["work/t2-prepared/meshes", "maps", "materials", "relief"];

#[cfg(target_arch = "wasm32")]
pub(super) fn catalog_areas(root: &Path) -> Vec<Area> {
    areas(root, crate::storage::published_models())
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn discover(root: &Path) -> Vec<Area> {
    let files = FOLDERS.into_iter().flat_map(|folder| {
        root.join(folder)
            .read_dir()
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(move |item| {
                let path = if folder == "maps" {
                    item.path()
                        .join(format!("{}.glb", item.file_name().to_string_lossy()))
                } else {
                    item.path()
                };
                path.is_file()
                    .then(|| path.strip_prefix(root).ok().map(Path::to_owned))
                    .flatten()
            })
    });
    areas(root, files)
}

fn areas(root: &Path, files: impl IntoIterator<Item = PathBuf>) -> Vec<Area> {
    let mut entries = std::collections::BTreeMap::new();
    for file in files {
        if !file.extension().is_some_and(|ext| ext == "glb") {
            continue;
        }
        let Some(variant) = FOLDERS.iter().position(|dir| file.starts_with(dir)) else {
            continue;
        };
        let Some(name) = file
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.rsplit('_').next())
        else {
            continue;
        };
        if !name
            .strip_prefix("area")
            .is_some_and(|n| n.len() == 3 && n.bytes().all(|b| b.is_ascii_digit()))
        {
            continue;
        }
        entries
            .entry(name.to_owned())
            .or_insert_with(|| Area {
                name: name.to_owned(),
                paths: Default::default(),
            })
            .paths[variant] = Some(root.join(&file));
    }
    entries.into_values().collect()
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(super) fn published(root: &Path, script: &str) -> Result<Vec<Area>, String> {
    #[derive(serde::Deserialize)]
    struct Gallery {
        maps: Vec<Row>,
        #[serde(default)]
        materials: bool,
        #[serde(default)]
        relief: bool,
    }
    #[derive(serde::Deserialize)]
    struct Row {
        area: String,
        original: String,
        materials: Option<bool>,
        relief: Option<bool>,
    }

    let json = crate::storage::json_body(script.as_bytes(), b"window.galleryCore=");
    let gallery: Gallery = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    gallery
        .maps
        .into_iter()
        .map(|row| {
            let name = row.area;
            let number = name.strip_prefix("area").ok_or("Invalid area")?;
            let world = row
                .original
                .strip_prefix("work/t2-prepared/meshes/world")
                .and_then(|path| path.strip_suffix(&format!("_{name}.glb")))
                .ok_or("Invalid original GLB path")?;
            if number.len() != 3
                || world.is_empty()
                || !number
                    .bytes()
                    .chain(world.bytes())
                    .all(|b| b.is_ascii_digit())
            {
                return Err("Invalid map index entry".into());
            }
            let paths = [
                Some(root.join(row.original)),
                Some(root.join(format!("maps/{name}/{name}.glb"))),
                row.materials
                    .unwrap_or(gallery.materials)
                    .then(|| root.join(format!("materials/{name}.glb"))),
                row.relief
                    .unwrap_or(gallery.relief)
                    .then(|| root.join(format!("relief/{name}.glb"))),
            ];
            Ok(Area { name, paths })
        })
        .collect()
}
