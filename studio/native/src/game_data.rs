//! Versioned, sparse edits to prepared game tables. The Python builder is
//! authoritative for Enhanced scripts and the PK4 container.
#[cfg(target_arch = "wasm32")]
mod browser;
mod document;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
mod view;

use crate::{Project, storage};
use document::{Cell, Document, Target};
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::{
    fs,
    io::Write,
    path::Path,
    process::Command,
    thread::{self, JoinHandle},
};

struct Workspace {
    doc: Document,
    table: usize,
    area: Option<u32>,
    selected: Option<usize>,
    query: String,
    visible: Vec<usize>,
    generation: u64,
    review: bool,
    edited_only: bool,
}

impl Workspace {
    fn new(doc: Document) -> Self {
        let mut page = Self {
            doc,
            table: 0,
            area: None,
            selected: None,
            query: String::new(),
            visible: vec![],
            generation: 0,
            review: false,
            edited_only: false,
        };
        page.filter();
        page
    }

    fn filter(&mut self) {
        let term = self.query.trim().to_lowercase();
        let id = term.strip_prefix('#').unwrap_or(&term).parse::<u32>().ok();
        self.visible = self.doc.tables[self.table]
            .rows
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.edited_only || self.doc.row_edited(self.table, *i))
            .filter(|(_, r)| self.area.is_none_or(|a| r.area == Some(a)))
            .filter(|(_, r)| {
                if let Some(id) = id {
                    id == r.id
                } else {
                    term.is_empty()
                        || r.name.to_lowercase().contains(&term)
                        || r.location().to_lowercase().contains(&term)
                }
            })
            .map(|(i, _)| i)
            .collect();
        self.selected = self
            .visible
            .iter()
            .copied()
            .find(|&i| self.doc.tables[self.table].rows[i].name != "Nothing")
            .or_else(|| self.visible.first().copied());
        self.generation = self.generation.wrapping_add(1);
        self.review = false;
    }

    fn choose(&mut self, table: usize, area: Option<u32>) {
        self.table = table;
        self.area = area;
        self.query.clear();
        self.edited_only = false;
        self.filter();
    }

    fn focus(&mut self, cell: Cell) {
        let (_, row, _) = self.doc.source(cell);
        self.choose(cell.table, row.area);
        self.selected = Some(cell.row);
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Selection {
    table: String,
    area: Option<u32>,
    id: Option<u32>,
}

#[derive(Default)]
pub struct GameData {
    page: Option<Workspace>,
    requested: Option<Selection>,
    #[cfg(target_arch = "wasm32")]
    index: Option<crate::web::Job<Vec<u8>>>,
    #[cfg(target_arch = "wasm32")]
    task: Option<browser::Task>,
    #[cfg(not(target_arch = "wasm32"))]
    task: Option<JoinHandle<Result<PathBuf, String>>>,
    message: String,
    error: bool,
    #[cfg(not(target_arch = "wasm32"))]
    output: Option<PathBuf>,
    #[cfg(not(target_arch = "wasm32"))]
    recipe: Option<(PathBuf, Vec<u8>)>,
}

impl GameData {
    pub(crate) fn pin(
        &self,
        project: &Project,
        side: crate::compare::Side,
    ) -> Result<crate::compare::Pin, String> {
        let doc = self
            .page
            .as_ref()
            .map(|p| &p.doc)
            .ok_or("Wait for the source index.")?;
        let role = if doc.draft.values.is_empty() {
            crate::compare::Side::A
        } else {
            side
        };
        crate::compare::adapters::document(
            role,
            "data",
            project.root.join("data/index.json"),
            || doc.json(),
        )
    }

    pub fn dirty(&self) -> bool {
        self.task.is_some() || self.page.as_ref().is_some_and(|p| p.doc.dirty())
    }

    fn fail(&mut self, message: String) {
        self.error = true;
        self.message = message;
    }

    fn load(&mut self, project: &Project) {
        let path = project.root.join("data/index.json");
        #[cfg(target_arch = "wasm32")]
        {
            self.message = "Loading tables…".into();
            self.index = Some(crate::web::fetch(&path));
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.loaded(storage::read(&path).map_err(|e| format!("{} · {e}", path.display())));
    }

    fn loaded(&mut self, data: Result<Vec<u8>, String>) {
        match data.and_then(|bytes| Document::open(&bytes)) {
            Ok(doc) => {
                self.page = Some(Workspace::new(doc));
                self.message.clear();
                self.error = false;
                if let Some(selection) = self.requested.take() {
                    self.show(selection);
                }
            }
            Err(error) => self.fail(error),
        }
    }

    fn loading_index(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            self.index.is_some()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            false
        }
    }

    pub fn open_table(&mut self, table: &str, area: Option<u32>, id: Option<u32>) {
        let selection = Selection {
            table: table.to_owned(),
            area,
            id,
        };
        if self.page.is_none() || self.loading_index() {
            self.requested = Some(selection);
            return;
        }
        self.show(selection);
    }

    fn show(&mut self, Selection { table, area, id }: Selection) {
        let Some(page) = self.page.as_mut() else {
            return;
        };
        let Some(index) = page.doc.tables.iter().position(|t| t.id == table) else {
            self.fail(format!("Unknown game data table · {table}"));
            return;
        };
        if let Some(id) = id {
            let Some(row) = page.doc.tables[index]
                .rows
                .iter()
                .position(|row| row.id == id && row.area == area)
            else {
                let location = area.map_or_else(
                    || format!("#{id:03}"),
                    |area| format!("Area {area:03} · #{id:03}"),
                );
                self.fail(format!(
                    "Game data record unavailable · {table} · {location}"
                ));
                return;
            };
            page.choose(index, area);
            page.selected = Some(row);
        } else {
            page.choose(index, area);
        }
        if self.error {
            self.message.clear();
            self.error = false;
        }
    }

    pub fn poll(&mut self, project: &Project, active: bool) -> bool {
        #[cfg(target_arch = "wasm32")]
        if let Some(job) = &mut self.index {
            let Some(data) = job.take() else { return false };
            self.index = None;
            self.loaded(data);
            return true;
        }
        if active && self.page.is_none() && self.message.is_empty() {
            self.load(project);
            return true;
        }
        self.poll_task()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn poll_task(&mut self) -> bool {
        if !self.task.as_ref().is_some_and(|job| job.is_finished()) {
            return false;
        }
        let finished = self
            .task
            .take()
            .unwrap()
            .join()
            .unwrap_or_else(|_| Err("Pack builder stopped.".into()));
        match finished {
            Ok(path) => self.success("Built", path),
            Err(e) => self.fail(e),
        }
        true
    }

    fn edit(&mut self, f: impl FnOnce(&mut Document)) {
        if let Some(page) = &mut self.page {
            let count = page.doc.draft.values.len();
            f(&mut page.doc);
            if page.edited_only && page.doc.draft.values.len() != count {
                let (selected, review) = (page.selected, page.review);
                page.filter();
                page.review = review;
                if selected.is_some_and(|i| page.visible.contains(&i)) {
                    page.selected = selected;
                }
            }
            self.message.clear();
            self.error = false;
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn success(&mut self, label: &str, path: PathBuf) {
        self.message = format!("{label} {}", path.display());
        self.output = Some(path);
        self.error = false;
    }

    fn new_draft(&mut self) {
        self.edit(Document::clear);
        if let Some(page) = &mut self.page {
            page.choose(page.table, None);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.recipe = None;
            self.output = None;
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn play_source(&self) -> Result<PathBuf, String> {
        let Some((path, saved)) = &self.recipe else {
            return Err("Save your draft before using it in Play.".into());
        };
        if self.dirty() {
            return Err("Save the latest changes before using them in Play.".into());
        }
        if storage::read(path).as_ref().ok() != Some(saved) {
            return Err(
                "The draft changed or moved. Open the JSON again before using it in Play.".into(),
            );
        }
        Ok(path.clone())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn import(&mut self) -> Result<(), String> {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Open a game data draft")
            .add_filter("Game data JSON", &["json"])
            .pick_file()
        else {
            return Ok(());
        };
        self.import_path(path)
    }

    fn import_path(&mut self, path: PathBuf) -> Result<(), String> {
        let page = self
            .page
            .as_mut()
            .ok_or("Load the game data catalog first.")?;
        let bytes = storage::read(&path).map_err(|e| e.to_string())?;
        #[cfg(target_arch = "wasm32")]
        {
            storage::remove(path);
            if bytes.len() > 2 * 1024 * 1024 {
                return Err("Choose a draft up to 2 MiB.".into());
            }
        }
        page.doc.import(&bytes)?;
        if let Some(&first) = page.doc.draft.values.keys().next() {
            page.focus(first);
            page.review = true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.recipe = Some((path.clone(), bytes));
            self.success("Opened", path);
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.message = "Opened game data draft.".into();
            self.error = false;
        }
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn export(&mut self, project: &Project, pack: bool) -> Result<(), String> {
        let Some(page) = &mut self.page else {
            return Ok(());
        };
        if self.task.is_some() {
            return Err("A pack is already being built.".into());
        }
        let bytes = page.doc.json()?;
        let (ext, title) = if pack {
            ("pk4", "Export an Enhanced pack")
        } else {
            ("json", "Save a portable draft")
        };
        let mut dialog = rfd::FileDialog::new()
            .set_title(title)
            .add_filter(title, &[ext])
            .set_file_name(format!("{}.{ext}", page.doc.draft.id));
        if let Some(parent) = self.output.as_deref().and_then(Path::parent) {
            dialog = dialog.set_directory(parent);
        }
        let Some(mut path) = dialog.save_file() else {
            return Ok(());
        };
        if path.extension().is_none() {
            path.set_extension(ext);
        }
        if path
            .extension()
            .is_none_or(|e| !e.eq_ignore_ascii_case(ext))
            || path.exists()
        {
            return Err(format!(
                "Choose a new .{ext} filename to keep the existing file intact."
            ));
        }
        if pack {
            let config = Project {
                root: project.root.clone(),
                mods: project.mods.clone(),
                python: project.python.clone(),
            };
            self.task = Some(thread::spawn(move || {
                build(&config, &bytes, &path).map(|()| path)
            }));
        } else {
            write_json(&path, &bytes)?;
            page.doc.saved();
            self.recipe = Some((path.clone(), bytes));
            self.success("Saved", path);
        }
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn write_json(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("Select a destination for the draft.")?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    temp.write_all(bytes).map_err(|e| e.to_string())?;
    temp.persist_noclobber(path).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn build(project: &Project, bytes: &[u8], output: &Path) -> Result<(), String> {
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let input = tmp.path().join("draft.json");
    fs::write(&input, bytes).map_err(|e| e.to_string())?;
    let result = Command::new(&project.python)
        .current_dir(&project.mods)
        .args(["-m", "studio", "game_data", "build"])
        .arg(&project.root)
        .arg(input)
        .arg(output)
        .output()
        .map_err(|e| format!("Cannot start the game data builder · {e}"))?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr)
            .lines()
            .last()
            .unwrap_or("Pack build failed.")
            .to_owned());
    }
    if !output.is_file() {
        return Err("Builder did not create a pack.".into());
    }
    Ok(())
}
