//! Defer map requests until this panel is visible. The server publishes the
//! original model paths and available variants in one compact gallery index.
use super::{Maps, Model, import::Import, published};
use crate::{Project, web};
use rune::Tx;
use std::{path::PathBuf, time::Duration};

pub(super) enum Pending {
    File(PathBuf),
    Area(String),
}

#[derive(Default)]
pub(super) struct Browser {
    loaded: bool,
    index: Option<web::Job<Vec<u8>>>,
    pub pending: Option<Pending>,
    pick: Option<web::Job<(PathBuf, Model)>>,
    download: Option<web::Job<()>>,
}

impl Browser {
    pub fn loading_library(&self) -> bool {
        !self.loaded
    }
}

impl Maps {
    pub(super) fn pick_model(&mut self) {
        self.message = "Select one model and any companion files…".into();
        self.web.pick = Some(web::Job::spawn(async {
            let mut files =
                web::select_files(".glb,.gltf,.bin,.png,.jpg,.jpeg,.webp", true).await?;
            let models: Vec<_> = files
                .iter()
                .enumerate()
                .filter(|(_, (file, _))| {
                    file.extension().is_some_and(|ext| {
                        ext.eq_ignore_ascii_case("glb") || ext.eq_ignore_ascii_case("gltf")
                    })
                })
                .map(|(i, _)| i)
                .collect();
            let [index] = *models.as_slice() else {
                return Err("Choose exactly one .glb or .gltf file.".into());
            };
            let (path, blob) = files.swap_remove(index);
            Self::read_model(path, blob, files).await
        }));
    }

    pub(crate) fn open_project_model(&mut self, path: PathBuf, blob: web_sys::Blob) {
        self.message = "Opening model…".into();
        self.web.pick = Some(web::Job::spawn(Self::read_model(path, blob, Vec::new())));
    }

    async fn read_model(
        path: PathBuf,
        blob: web_sys::Blob,
        files: Vec<(PathBuf, web_sys::Blob)>,
    ) -> Result<(PathBuf, Model), String> {
        let mut companions = std::collections::BTreeMap::new();
        for (file, item) in files {
            let name = file.file_name().ok_or("Missing resource name")?.to_owned();
            if companions.insert(name, web::bytes(&item).await?).is_some() {
                return Err("Choose distinct companion filenames.".into());
            }
        }
        let source = Import::assemble(&path, web::bytes(&blob).await?, |name, remaining| {
            let key = name.file_name().ok_or("Missing resource name")?;
            let data = companions.get(key).ok_or_else(|| {
                format!(
                    "Also select {} with your glTF, or use a GLB.",
                    name.display()
                )
            })?;
            if data.len() > remaining {
                return Err("Model exceeds 256 MiB.".into());
            }
            Ok(data.as_slice())
        })?;
        Ok((path, Model::from_import(source)?))
    }

    pub(super) fn download(&mut self) {
        let Some(file) = self.path().map(PathBuf::from) else {
            return;
        };
        if self.web.download.is_some() {
            return;
        }
        if let Some(source) = self
            .selected
            .scene
            .as_ref()
            .and_then(|s| s.model.imported.as_ref())
        {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            self.message = web::download(&name, source.content())
                .err()
                .unwrap_or_default();
            return;
        }
        self.message = "Preparing model…".into();
        self.web.download = Some(web::Job::spawn(async move {
            let bytes = web::get(&file).await?;
            let name = file
                .file_name()
                .and_then(|v| v.to_str())
                .unwrap_or("map.glb");
            web::download(name, &bytes)
        }));
    }

    fn initial_area(&mut self, project: &Project) {
        match self.web.pending.take() {
            Some(Pending::File(file)) => return self.open_model(project, file),
            Some(Pending::Area(name)) if self.open_area(&name) => return,
            _ => {}
        }
        // Keep the area picker available after following a stale link.
        if self.local.is_none() && !self.areas.is_empty() {
            let area = self
                .areas
                .iter()
                .position(|a| a.name == "area014")
                .unwrap_or(0);
            self.select(area, 0);
        }
    }

    pub(super) fn browser_poll(&mut self, project: &Project, tx: &mut Tx) -> bool {
        let mut changed = false;
        if !self.web.loaded {
            self.areas = super::catalog_areas(&project.root);
            if !self.areas.is_empty() || !project.has("gallery-core.json") {
                self.web.loaded = true;
                self.initial_area(project);
                changed = true;
            }
        }
        if !self.web.loaded {
            let job = self.web.index.get_or_insert_with(|| {
                web::fetch(&crate::storage::catalog(
                    project.root.join("gallery-core.json"),
                ))
            });
            if let Some(result) = job.take() {
                self.web.index = None;
                self.web.loaded = true;
                changed = true;
                match result.and_then(|bytes| {
                    let script = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
                    published(&project.root, script)
                }) {
                    Ok(areas) => self.areas = areas,
                    Err(message) => self.message = message,
                }
                self.initial_area(project);
            }
        }
        if let Some(result) = self.web.pick.as_mut().and_then(web::Job::take) {
            self.web.pick = None;
            changed = true;
            match result {
                Ok((file, model)) => {
                    self.worker.imported(file.clone(), model);
                    self.web.pending = None;
                    self.message.clear();
                    self.open_model(project, file);
                }
                Err(message) => self.message = message,
            }
        }
        if let Some(result) = self.web.download.as_mut().and_then(web::Job::take) {
            self.web.download = None;
            self.message = result.err().unwrap_or_default();
            changed = true;
        }
        if self.web.index.is_some() || self.web.pick.is_some() || self.web.download.is_some() {
            tx.wake_after(Duration::from_millis(32));
        }
        changed
    }
}
