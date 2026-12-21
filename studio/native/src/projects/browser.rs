//! Browser adapter. Projects live in IndexedDB. Only explicit processing and
//! runtime packaging send selected artwork to the same-origin Studio server.
mod archive;
mod database;
pub(super) mod files;
pub(super) mod media;
pub(super) mod process;

use super::{
    Projects,
    backend::{Change, Collection, Item, Task},
};
use crate::{Project, web};
use files::{Asset, Draft, Revision};
use rune::Tx;
use std::{path::PathBuf, time::Duration};
use wasm_bindgen::JsValue;

pub(super) fn js_error(error: JsValue) -> String {
    error
        .as_string()
        .or_else(|| {
            js_sys::Reflect::get(&error, &"message".into())
                .ok()
                .and_then(|v| v.as_string())
        })
        .unwrap_or_else(|| "Browser operation failed".into())
}

#[derive(Clone)]
pub(super) struct Workspace {
    pub draft: Draft,
    pub projects: Vec<(String, String)>,
}

pub(super) enum Import {
    Files,
    Replace(String),
    Backup,
}

#[derive(Default)]
pub(super) struct Browser {
    pub workspace: Option<Workspace>,
    picker: Option<(Import, web::Job<Vec<PathBuf>>)>,
}

impl Browser {
    pub fn picking(&self) -> bool {
        self.picker.is_some()
    }

    pub fn start(&mut self, task: Task, project: &Project) -> web::Job<Change> {
        let textures = project.has_textures();
        let workspace = self.workspace.clone();
        web::Job::spawn(async move {
            match task {
                Task::List => database::load(workspace.as_ref().map(|w| w.draft.id.as_str()))
                    .await?
                    .catalog(),
                Task::Open(id) => database::load(Some(&id)).await?.catalog(),
                task => {
                    workspace
                        .ok_or("Refresh to open browser storage.")?
                        .apply(task, textures)
                        .await
                }
            }
        })
    }
}

impl Projects {
    pub(super) fn pick(&mut self, purpose: Import) {
        if !self.ready() {
            return;
        }
        let accept = if matches!(purpose, Import::Backup) {
            ".zip,.gz,.json"
        } else {
            ""
        };
        self.browser.picker = Some((purpose, web::pick_many(accept)));
    }

    pub(super) fn poll_browser(&mut self, project: &Project, tx: &mut Tx) -> bool {
        let Some((_, job)) = self.browser.picker.as_mut() else {
            return false;
        };
        tx.wake_after(Duration::from_millis(70));
        let Some(result) = job.take() else {
            return false;
        };
        let Some((purpose, _)) = self.browser.picker.take() else {
            return false;
        };
        let files = match result {
            Ok(files) if files.is_empty() => return true,
            Ok(files) => files,
            Err(error) => {
                self.fail(error);
                return true;
            }
        };
        let task = match purpose {
            Import::Files => Task::Import(files),
            _ if files.len() != 1 => {
                self.fail("Choose a single file.");
                return true;
            }
            Import::Backup => Task::ImportProject(files[0].clone()),
            Import::Replace(id) => Task::Replace(id, files[0].clone()),
        };
        self.run(project, task);
        true
    }
}

impl Workspace {
    fn catalog(self) -> Result<Change, String> {
        let items = self
            .draft
            .files
            .iter()
            .map(Asset::item)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Change::Catalog(Collection {
            items,
            output: PathBuf::new(),
            workspace: self,
        }))
    }

    async fn apply(mut self, task: Task, textures: bool) -> Result<Change, String> {
        let draft = &mut self.draft;
        match task {
            Task::List | Task::Open(_) => return Err("Choose a project.".into()),
            Task::New(name) => *draft = Draft::new(&name)?,
            Task::Rename(name) => draft.name = name,
            Task::ImportProject(path) => *draft = archive::read(&files::input(&path).await?)?,
            Task::Import(paths) => {
                for path in paths {
                    let revision = Revision::from_path(&path).await?;
                    draft.add(revision, textures)?;
                }
            }
            Task::Replace(id, path) => {
                let revision = Revision::from_path(&path).await?;
                draft.edit(&id)?.replace(revision)?;
            }
            Task::Edit(id, path, text) => {
                let asset = draft.edit(&id)?;
                if path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
                {
                    serde_json::from_str::<serde::de::IgnoredAny>(&text)
                        .map_err(|e| format!("Invalid JSON · {e}"))?;
                }
                let revision = Revision::new(&asset.current()?.name, text.as_bytes(), "Edited")?;
                asset.replace(revision)?;
            }
            Task::Revert(id, version) => draft.edit(&id)?.restore(version)?,
            Task::Remove(id) => draft.file(&id)?.archived = true,
            Task::Restore(id) => draft.file(&id)?.archived = false,
            Task::Bind(id, key) => draft.bind(&id, &key)?,
            Task::Process(id, method) => {
                process::apply(draft.edit(&id)?, &method, textures).await?
            }
            Task::Copy(path, output) => {
                let item = draft
                    .files
                    .iter()
                    .find(|f| f.path(f.revisions.len()) == path)
                    .ok_or("Select a current revision.")?;
                let data = files::bytes(&item.current()?.body).await?;
                web::download(&output.to_string_lossy(), &data)?;
                return Ok(Change::Copy(output));
            }
            Task::Export {
                output,
                runtime,
                selected: expected,
                include_archived,
            } => {
                let selected: Vec<_> = draft
                    .files
                    .iter()
                    .filter(|file| {
                        (include_archived || !file.archived)
                            && (expected.is_empty()
                                || expected.get(&file.id).is_some_and(|(version, key)| {
                                    file.revisions.len() == *version && file.key == *key
                                }))
                    })
                    .collect();
                if !expected.is_empty() && expected.len() != selected.len() {
                    return Err("Project selection changed. Refresh and pin it again.".into());
                }
                if let Some((edition, scope)) = runtime {
                    process::export(&selected, &edition, scope, &output.to_string_lossy()).await?;
                } else {
                    let data = archive::write(&draft.name, &selected).await?;
                    web::download(&output.to_string_lossy(), &data)?;
                }
                return Ok(Change::Copy(output));
            }
        }
        draft.normalize()?;
        database::save(draft).await?;
        self.projects.retain(|(id, _)| id != &draft.id);
        self.projects
            .insert(0, (draft.id.clone(), draft.name.clone()));
        self.catalog()
    }
}
