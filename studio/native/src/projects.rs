//! Shared project editor for desktop workspaces and browser-local drafts.
mod backend;
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(any(target_arch = "wasm32", test))]
mod format;
mod preview;
mod view;

use crate::{
    Project,
    compare::{Origin, Pin, Source},
};
use backend::{Change, Item, PackScope, Task};
use preview::Preview;
use rune::Tx;
use std::{cell::Cell, path::PathBuf, time::Duration};

#[cfg(not(target_arch = "wasm32"))]
type Worker<T> = std::thread::JoinHandle<Result<T, String>>;
#[cfg(target_arch = "wasm32")]
type Worker<T> = crate::web::Job<T>;

fn completed<T: 'static>(job: &mut Option<Worker<T>>) -> Option<Result<T, String>> {
    #[cfg(target_arch = "wasm32")]
    let result = job.as_mut()?.take()?;
    #[cfg(not(target_arch = "wasm32"))]
    let result = {
        if !job.as_ref()?.is_finished() {
            return None;
        }
        job.take()?
            .join()
            .unwrap_or_else(|_| Err("Project worker stopped".into()))
    };
    *job = None;
    Some(result)
}

struct Job {
    handle: Option<Worker<Change>>,
    label: &'static str,
    refresh: bool,
    imported: bool,
    opened: bool,
}

#[derive(Clone, Copy)]
enum Naming {
    New,
    Rename,
}

#[derive(Default)]
pub struct Projects {
    shown: Cell<bool>,
    draft: String,
    projects: Vec<(String, String)>,
    naming: Option<Naming>,
    name: String,
    items: Vec<Item>,
    rows: Vec<usize>,
    generation: u64,
    selected: Option<usize>,
    archived: bool,
    query: String,
    method: String,
    edition: String,
    scope: PackScope,
    single: bool,
    key: String,
    revision: usize,
    preview: Preview,
    job: Option<Job>,
    incoming: Vec<PathBuf>,
    #[cfg(target_arch = "wasm32")]
    browser: browser::Browser,
    output: Option<PathBuf>,
    status: String,
    error: bool,
}

impl Projects {
    pub fn new(_project: &Project) -> Self {
        Self {
            method: "revamp".into(),
            edition: "revamp".into(),
            ..Self::default()
        }
    }

    pub fn import(&mut self, project: &Project, path: PathBuf) {
        if self.draft.is_empty() && self.job.is_none() {
            self.run(project, Task::List);
        }
        if self.job.is_some() && !self.preview.dirty() {
            self.incoming.push(path);
        } else {
            self.run(project, Task::Import(vec![path]));
        }
    }

    pub fn dirty(&self) -> bool {
        self.preview.dirty()
            || !self.incoming.is_empty()
            || self.job.as_ref().is_some_and(|job| !job.refresh)
    }
    pub fn hide(&mut self) {
        self.preview.hide();
    }

    fn current(&self) -> Option<&Item> {
        self.items.get(self.selected?)
    }

    fn identity(&self, item: &Item) -> String {
        format!(
            "project/{}/{}/{}/{}/{}",
            self.draft, item.id, item.version, item.key, item.removed
        )
    }

    pub(crate) fn pin(&self, project: &Project) -> Result<Pin, String> {
        if self.job.is_some() || self.preview.dirty() {
            return Err("Finish saving or discard your draft before pinning.".into());
        }
        let item = self.current().ok_or("Select a project item.")?;
        #[cfg(not(target_arch = "wasm32"))]
        let (original, current) = (
            Source::File(item.source.clone()),
            Source::File(item.path.clone()),
        );
        #[cfg(target_arch = "wasm32")]
        let (original, current) = (
            Source::Blob(item.name.clone(), item.blobs[0].clone()),
            Source::Blob(
                PathBuf::from(&item.name)
                    .with_extension(item.extension())
                    .to_string_lossy()
                    .into_owned(),
                item.blobs[1].clone(),
            ),
        );
        let runtime_key =
            (project.has_textures() && !item.removed && item.artwork() && item.bound())
                .then(|| item.key.clone());
        let mut pin = Pin::new(
            self.identity(item),
            &item.name,
            Origin::Revision,
            current.clone(),
        )
        .detail(format!("Revision {} · {}", item.version, item.method))
        .original(original)
        .revision(item.id.clone(), item.version, runtime_key);
        if item.version > 1 {
            pin = pin.modern(current);
        }
        Ok(pin)
    }

    pub(crate) fn export_pins(
        &mut self,
        project: &Project,
        pins: &[&Pin],
        runtime: bool,
    ) -> Result<bool, String> {
        if pins.is_empty() {
            return Err("Choose at least one project revision.".into());
        }
        let by_id: std::collections::HashMap<_, _> =
            self.items.iter().map(|item| (&item.id, item)).collect();
        let mut selected = backend::Selection::new();
        let mut bindings = std::collections::HashSet::new();
        for pin in pins {
            let (id, version, key) = pin.revision.as_ref().ok_or("Choose project revisions.")?;
            let item = by_id
                .get(id)
                .filter(|item| item.version == *version && self.identity(item) == pin.id)
                .ok_or("Project selection changed. Refresh and pin it again.")?;
            if runtime && key.as_ref() != Some(&item.key) {
                return Err("Choose active artwork with texture links for a playable pack.".into());
            }
            if runtime && !bindings.insert(&item.key) {
                return Err(format!("Choose only one revision for {}.", item.key));
            }
            selected.insert(item.id.clone(), (item.version, item.key.clone()));
        }
        view::save_zip(
            self,
            project,
            runtime.then_some(PackScope::Exact),
            selected,
            !runtime,
        )
    }

    fn fail(&mut self, message: impl Into<String>) {
        self.error = true;
        self.status = message.into();
    }

    fn ready(&mut self) -> bool {
        #[cfg(target_arch = "wasm32")]
        if self.browser.picking() {
            return false;
        }
        if self.job.is_some() {
            self.fail("Wait for the current operation to finish.");
            return false;
        }
        if self.preview.dirty() {
            self.fail("Save the draft or discard your edits first.");
            return false;
        }
        true
    }

    fn select(&mut self, index: Option<usize>) {
        self.status.clear();
        self.error = false;
        self.selected = index;
        let Some(item) = index.and_then(|i| self.items.get(i)) else {
            self.preview = Preview::default();
            self.single = false;
            return;
        };
        self.revision = if item.version == 1 {
            item.versions
        } else {
            item.version - 1
        };
        self.key.clone_from(&item.key);
        if item.png() && crate::EDITIONS.contains(&item.method.as_str()) {
            self.method.clone_from(&item.method);
        }
        self.preview.load(item);
    }

    fn filter(&mut self) {
        let term = self.query.trim().to_lowercase();
        self.rows = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                item.removed == self.archived
                    && (term.is_empty()
                        || [&item.name, &item.kind, &item.key, &item.method, &item.id]
                            .iter()
                            .any(|field| field.to_lowercase().contains(&term)))
            })
            .map(|(i, _)| i)
            .collect();
        self.generation = self.generation.wrapping_add(1);
    }

    fn run(&mut self, project: &Project, task: Task) {
        if self.job.is_some() {
            self.fail("Wait for the current operation to finish.");
            return;
        }
        if !matches!(task, Task::Edit(..)) && !self.ready() {
            return;
        }
        self.hide();
        self.error = false;
        self.status.clear();
        self.output = None;
        #[cfg(not(target_arch = "wasm32"))]
        let config = Project {
            root: project.root.clone(),
            mods: project.mods.clone(),
            python: project.python.clone(),
        };
        #[cfg(not(target_arch = "wasm32"))]
        let draft = self.draft.clone();
        self.job = Some(Job {
            label: task.label(),
            refresh: matches!(task, Task::List),
            imported: matches!(task, Task::Import(_)),
            opened: matches!(task, Task::Open(_) | Task::New(_) | Task::ImportProject(_)),
            #[cfg(not(target_arch = "wasm32"))]
            handle: Some(std::thread::spawn(move || task.run(&config, &draft))),
            #[cfg(target_arch = "wasm32")]
            handle: Some(self.browser.start(task, project)),
        });
    }

    fn update(&mut self, change: Change, job: Job) {
        let response = match change {
            Change::Copy(path) => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.status = format!(
                        "Saved {}. Choose Replace to bring your edits back.",
                        path.display()
                    );
                    self.output = Some(path);
                }
                #[cfg(target_arch = "wasm32")]
                {
                    self.status = format!("Download requested for {}", path.display());
                }
                return;
            }
            Change::Catalog(c) => c,
        };
        #[cfg(not(target_arch = "wasm32"))]
        let (draft, projects) = (response.draft, response.projects);
        #[cfg(target_arch = "wasm32")]
        let (draft, projects) = {
            let draft = response.workspace.draft.id.clone();
            let projects = response.workspace.projects.clone();
            self.browser.workspace = Some(response.workspace);
            (draft, projects)
        };
        if self.draft != draft {
            self.archived = !response.items.is_empty() && response.items.iter().all(|i| i.removed);
            self.selected = None;
            self.single = false;
            self.key.clear();
            self.query.clear();
            self.preview = Preview::default();
        }
        self.draft = draft;
        self.projects = projects;
        let old = self.current().map(|item| item.id.as_str());
        let next = if job.imported {
            let existing = self
                .items
                .iter()
                .map(|i| (&i.id, i.version))
                .collect::<std::collections::HashMap<_, _>>();
            self.archived = false;
            self.query.clear();
            response
                .items
                .iter()
                .position(|i| !i.removed && existing.get(&i.id) != Some(&i.version))
        } else {
            response
                .items
                .iter()
                .position(|i| Some(i.id.as_str()) == old)
        };
        if let Some(i) = next {
            self.archived = response.items[i].removed;
        }
        self.items = response.items;
        self.filter();
        let index = next.or_else(|| self.items.iter().position(|i| i.removed == self.archived));
        self.select(index);
        if !response.output.as_os_str().is_empty() {
            self.status = format!("Saved {}", response.output.display());
            self.output = Some(response.output);
        } else if job.imported {
            self.status = "Files imported. Previous revisions are preserved.".into();
        } else if job.opened {
            self.status = "Project opened.".into();
        } else if !job.refresh {
            self.status = "Project updated. Previous revisions are preserved.".into();
        }
    }

    pub fn poll(&mut self, project: &Project, tx: &mut Tx) -> bool {
        if self.shown.get() && self.draft.is_empty() && self.job.is_none() && !self.error {
            self.run(project, Task::List);
            return true;
        }
        #[cfg(target_arch = "wasm32")]
        if self.poll_browser(project, tx) {
            return true;
        }
        let changed = self.preview.poll();
        if self.job.is_none() && !self.incoming.is_empty() {
            let files = std::mem::take(&mut self.incoming);
            self.run(project, Task::Import(files));
            return true;
        }
        if self.job.is_some() || self.preview.loading() {
            tx.wake_after(Duration::from_millis(70));
        }
        let Some(result) = self.job.as_mut().and_then(|job| completed(&mut job.handle)) else {
            return changed;
        };
        let Some(job) = self.job.take() else {
            return changed;
        };
        self.error = false;
        self.status.clear();
        match result {
            Ok(change) => self.update(change, job),
            Err(error) => {
                if job.opened || self.draft.is_empty() {
                    self.incoming.clear();
                }
                self.fail(error);
            }
        }
        true
    }
}
