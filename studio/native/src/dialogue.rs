//! Private edits use the same JSON and disc tool as Studio's browser and CLI.
#[cfg(target_arch = "wasm32")]
mod browser;
mod document;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
mod view;

use crate::{Project, storage};
use document::{Document, Id};
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::{
    fs,
    io::Write,
    path::Path,
    process::Command,
    thread::{self, JoinHandle},
};

const PAGE: usize = 10;
const FILTERS: [&str; 5] = ["Editable", "All messages", "Shared", "Read-only", "Changed"];

#[derive(Default)]
pub struct Dialogue {
    doc: Option<Document>,
    area: Option<u16>,
    target: Option<u32>,
    filter: usize,
    query: String,
    matches: Vec<Id>,
    selected: Option<Id>,
    offset: usize,
    message: String,
    #[cfg(target_arch = "wasm32")]
    index: Option<crate::web::Job<Vec<u8>>>,
    #[cfg(target_arch = "wasm32")]
    task: Option<crate::web::Job<PathBuf>>,
    #[cfg(not(target_arch = "wasm32"))]
    task: Option<JoinHandle<Result<Option<PathBuf>, String>>>,
    #[cfg(not(target_arch = "wasm32"))]
    built: Option<PathBuf>,
}

impl Dialogue {
    pub(crate) fn pin(
        &self,
        project: &Project,
        side: crate::compare::Side,
    ) -> Result<crate::compare::Pin, String> {
        let doc = self.doc.as_ref().ok_or("Wait for the source index.")?;
        let role = if doc.edits.is_empty() {
            crate::compare::Side::A
        } else {
            side
        };
        crate::compare::adapters::document(
            role,
            "dialogue",
            project.root.join("dialogue/index.json"),
            || doc.export(),
        )
    }

    pub fn dirty(&self) -> bool {
        self.task.is_some()
            || self
                .doc
                .as_ref()
                .is_some_and(|d| !d.edits.is_empty() && d.edits != d.saved)
    }

    fn load(&mut self, project: &Project) {
        let path = project.root.join("dialogue/index.json");
        #[cfg(target_arch = "wasm32")]
        {
            self.message = "Loading dialogue…".into();
            self.index = Some(crate::web::fetch(&path));
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.loaded(storage::read(&path).map_err(|e| format!("{} · {e}", path.display())));
    }

    fn loaded(&mut self, data: Result<Vec<u8>, String>) {
        match data.and_then(|bytes| Document::open(&bytes)) {
            Ok(doc) => {
                self.doc = Some(doc);
                self.message.clear();
                if self.target.is_some() {
                    self.open_requested();
                } else {
                    self.filter();
                }
            }
            Err(e) => self.message = e,
        }
    }

    pub(crate) fn open_area(&mut self, area: u32) {
        self.target = Some(area);
        self.open_requested();
    }

    fn open_requested(&mut self) {
        if self.doc.is_none() {
            return;
        }
        let Some(area) = self.target.take() else {
            return;
        };
        let bank = u16::try_from(area).ok().filter(|&a| {
            self.doc
                .as_ref()
                .is_some_and(|doc| doc.banks.contains_key(&a))
        });
        let Some(bank) = bank else {
            self.unavailable(area);
            return;
        };
        self.area = Some(bank);
        self.filter = 0;
        self.query.clear();
        self.message.clear();
        self.filter();
    }

    fn unavailable(&mut self, area: u32) {
        self.area = u16::try_from(area).ok();
        self.matches.clear();
        self.selected = None;
        self.offset = 0;
        self.message = format!("Area {area:03} is missing from the dialogue index.");
    }

    pub fn poll(&mut self, project: &Project, active: bool) -> bool {
        #[cfg(target_arch = "wasm32")]
        if let Some(job) = &mut self.index {
            let Some(data) = job.take() else { return false };
            self.index = None;
            self.loaded(data);
            return true;
        }
        if active && self.doc.is_none() && self.message.is_empty() {
            self.load(project);
            return true;
        }
        self.poll_task()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn poll_task(&mut self) -> bool {
        if !self.task.as_ref().is_some_and(|t| t.is_finished()) {
            return false;
        }
        let task = self.task.take().unwrap();
        self.message = match task
            .join()
            .unwrap_or_else(|_| Err("Dialogue tool stopped.".into()))
        {
            Ok(Some(path)) => {
                self.built = Some(path.clone());
                format!("Built {}", path.display())
            }
            Ok(None) => "Verified the encoded messages, slot aliases and archive sizes.".into(),
            Err(e) => e,
        };
        true
    }

    fn filter(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        let query = self.query.trim().to_lowercase();
        let slot = query.strip_prefix('#').and_then(|n| n.parse::<u16>().ok());
        self.matches = doc
            .rows
            .iter()
            .filter_map(|(&key, row)| {
                let include = match self.filter {
                    0 => row.editable,
                    2 => row.slots.len() > 1,
                    3 => !row.editable,
                    4 => doc.edits.contains_key(&key),
                    _ => true,
                };
                let matches = include
                    && self.area.is_none_or(|a| key.0 == a)
                    && match slot {
                        Some(n) => row.slots.contains(&n),
                        None => {
                            query.is_empty()
                                || doc.text(key).to_lowercase().contains(&query)
                                || row.text.to_lowercase().contains(&query)
                        }
                    };
                matches.then_some(key)
            })
            .collect();
        self.offset = 0;
        self.selected = self.matches.first().copied();
    }

    fn focus(&mut self, key: Id) {
        self.area = Some(key.0);
        self.filter = 0;
        self.query.clear();
        self.filter();
        self.selected = Some(key);
        self.offset = self
            .matches
            .iter()
            .position(|&id| id == key)
            .unwrap_or_default()
            / PAGE
            * PAGE;
    }

    fn step(&mut self, redo: bool) {
        if let Some(key) = self.doc.as_mut().and_then(|d| d.step(redo)) {
            if Some(key) != self.selected {
                self.focus(key);
            }
            self.changed();
        }
    }

    fn changed(&mut self) {
        self.message.clear();
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.built = None;
        }
        if self.filter == 4
            && self.selected.is_some_and(|id| {
                self.doc
                    .as_ref()
                    .is_some_and(|d| !d.edits.contains_key(&id))
            })
        {
            self.filter();
        }
    }

    fn open(&mut self) -> Result<(), String> {
        if self.dirty() {
            return Err("Save your edits or undo them before opening another project.".into());
        }
        self.pick()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn pick(&mut self) -> Result<(), String> {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Dialogue JSON", &["json"])
            .pick_file()
        else {
            return Ok(());
        };
        self.import_path(path)
    }

    fn import_path(&mut self, path: PathBuf) -> Result<(), String> {
        let bytes = storage::read(&path).map_err(|e| e.to_string())?;
        #[cfg(target_arch = "wasm32")]
        {
            storage::remove(path);
            if bytes.len() > 16 * 1024 * 1024 {
                return Err("Choose a draft up to 16 MiB.".into());
            }
        }
        let key = self.doc.as_mut().unwrap().import(&bytes)?;
        self.focus(key);
        self.changed();
        self.message = "Opened dialogue edits.".into();
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn save(&mut self) -> Result<(), String> {
        let doc = self.doc.as_mut().unwrap();
        let bytes = doc.export()?;
        let Some(mut path) = rfd::FileDialog::new()
            .add_filter("Dialogue JSON", &["json"])
            .set_file_name("dialogue-edits.json")
            .save_file()
        else {
            return Ok(());
        };
        if path.extension().is_none() {
            path.set_extension("json");
        }
        save_new(&path, &bytes)?;
        doc.saved.clone_from(&doc.edits);
        self.message = format!("Saved {}", path.display());
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn run(&mut self, project: &Project, build: bool) -> Result<(), String> {
        let bytes = self.doc.as_ref().unwrap().export()?;
        let output = if build {
            let Some(parent) = rfd::FileDialog::new()
                .set_title("Create dialogue-disc in this private folder")
                .pick_folder()
            else {
                return Ok(());
            };
            Some(parent.join("dialogue-disc"))
        } else {
            None
        };
        let mut command = Command::new(&project.python);
        command
            .current_dir(&project.mods)
            .args([
                "-m",
                "studio",
                "dialogue",
                if build { "build" } else { "check" },
            ])
            .arg(&project.root);
        self.task = Some(thread::spawn(move || {
            validate(command, &bytes, output.as_deref())?;
            Ok(output)
        }));
        self.message = if build {
            "Building a separate dialogue-disc folder…"
        } else {
            "Checking dialogue banks…"
        }
        .into();
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn save_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
    {
        return Err("Choose a new JSON filename.".into());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or("Select a folder.")?)
        .map_err(|e| e.to_string())?;
    tmp.write_all(bytes).map_err(|e| e.to_string())?;
    tmp.persist_noclobber(path)
        .map_err(|e| format!("Choose a new filename · {}", e.error))?;
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn validate(mut command: Command, bytes: &[u8], output: Option<&Path>) -> Result<(), String> {
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let input = tmp.path().join("draft.json");
    fs::write(&input, bytes).map_err(|e| e.to_string())?;
    command.arg(input);
    if let Some(path) = output {
        command.arg(path);
    }
    let result = command
        .output()
        .map_err(|e| format!("Check the Studio tools folder and Python installation · {e}"))?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr)
            .lines()
            .last()
            .unwrap_or("Dialogue tool failed.")
            .to_owned());
    }
    if output.is_some_and(|path| !path.join("studio-dialogue.json").is_file()) {
        return Err("Missing dialogue build report.".into());
    }
    Ok(())
}
