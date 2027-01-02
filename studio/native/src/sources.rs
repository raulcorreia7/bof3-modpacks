//! Indexed original-disc browser. Fetch only the selected container and hold edits in memory.
mod catalog;
mod document;
pub(crate) mod files;
mod formats;
mod links;
mod motion;
mod pin;
mod readers;
mod view;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

use crate::{Project, archive::Archive, audio::Player, canvas::Canvas, media::Volume};
use catalog::{Catalog, Target, folder};
use document::{Document, Draft};
use files::Picker;
use formats::Form;
use readers::Loaded;
use rune::{TextEdit, Tx};
use std::{collections::BTreeMap, path::PathBuf, time::Duration};

#[derive(Clone, Copy)]
enum Import {
    Work,
    Archive,
}

pub(crate) struct Sources {
    root: PathBuf,
    catalog: Catalog,
    links: links::Links,
    pane: view::Pane,
    started: bool,
    target: Option<Target>,
    current: Option<usize>,
    loading: Option<readers::Job>,
    doc: Option<Document>,
    prefix: Vec<u8>,
    executable: Option<Vec<u8>>,
    drafts: BTreeMap<usize, Draft>,
    picker: Option<(Import, Picker)>,
    edit: Option<TextEdit>,
    canvas: Canvas,
    player: Player,
    playing: bool,
    volume: Volume,
    status: String,
    error: bool,
    generation: u64,
}

impl Sources {
    pub fn new(project: &Project) -> Self {
        Self {
            root: project.root.clone(),
            catalog: Catalog::default(),
            links: links::Links::new(project),
            pane: view::Pane::Files,
            started: false,
            target: None,
            current: None,
            loading: None,
            doc: None,
            prefix: vec![],
            executable: None,
            drafts: BTreeMap::new(),
            picker: None,
            edit: None,
            canvas: Canvas::default(),
            player: Player::default(),
            playing: false,
            volume: Volume::new(72),
            status: String::new(),
            error: false,
            generation: 0,
        }
    }

    pub fn dirty(&self) -> bool {
        self.edit.is_some()
            || self.doc.as_ref().is_some_and(|doc| doc.draft.dirty())
            || self.drafts.values().any(Draft::dirty)
    }

    pub fn hide(&mut self) {
        self.canvas.stop_motion();
        if let Some(player) = self.motion() {
            player.clock.deadline = None;
        }
        self.player.stop();
        self.playing = false;
    }

    fn result(&mut self, status: Result<String, String>) {
        self.error = status.is_err();
        self.status = status.unwrap_or_else(|e| e);
    }

    fn filter(&mut self) {
        self.catalog.filter(|i| {
            let draft = if self.current == Some(i) {
                self.doc.as_ref().map(|d| &d.draft)
            } else {
                self.drafts.get(&i)
            };
            draft.is_some_and(|d| d.len() > 0)
        });
    }

    pub fn route(&mut self, query: &str) {
        match Target::parse(query) {
            Ok(target) if self.catalog.files.is_empty() => self.target = Some(target),
            Ok(target) => self.open_target(target),
            Err(error) => self.result(Err(error)),
        }
    }

    fn open_target(&mut self, target: Target) {
        let Some(index) = self.catalog.find(&target.path) else {
            self.result(Err("File not found on the indexed disc.".into()));
            return;
        };
        let name = folder(&self.catalog.files[index].path);
        if !self
            .catalog
            .rows
            .iter()
            .any(|r| matches!(r, catalog::Row::File(i) if *i == index))
        {
            self.catalog.collapsed.remove(name);
            self.catalog.edited_only = false;
            self.catalog.search.clear();
            self.filter();
        }
        self.open(index, target.entry);
    }

    fn open(&mut self, index: usize, entry: Option<usize>) {
        if self.edit.is_some() || self.picker.is_some() {
            self.result(Err("Finish the current edit before changing files.".into()));
            return;
        }
        self.pane = if entry.is_some() || !self.catalog.files[index].path.ends_with(".EMI") {
            view::Pane::Preview
        } else {
            view::Pane::Entries
        };
        if self.current == Some(index) && self.doc.is_some() {
            if let Some(slot) = entry {
                self.select(slot);
            }
            return;
        }
        self.hide();
        if let Some(previous) = self.current
            && let Some(doc) = self.doc.take()
            && (doc.draft.len() > 0 || doc.draft.can_step(true) || doc.draft.can_step(false))
        {
            self.drafts.insert(previous, doc.draft);
        }
        self.current = Some(index);
        self.prefix.clear();
        self.loading = None;
        let file = &self.catalog.files[index];
        self.links.open(&self.root, &file.path);
        let need_exe = self.executable.is_none()
            && readers::uses_executable(&file.path)
            && self.catalog.find(readers::EXE).is_some();
        match readers::fetch(&self.root, file, entry, need_exe) {
            Ok(job) => {
                self.loading = Some(job);
                self.result(Ok(format!("Reading {}…", file.path)));
            }
            Err(error) => self.result(Err(error)),
        }
    }

    fn select(&mut self, slot: usize) {
        if self.edit.is_some() || self.picker.is_some() {
            return;
        }
        self.hide();
        if let Some(doc) = &mut self.doc {
            let result = doc.select(slot, None);
            self.reset_view();
            self.result(result.map(|_| String::new()));
        }
    }

    fn display(&mut self, i: usize) {
        self.hide();
        if let Some(doc) = &mut self.doc
            && let Some(&form) = doc.options.get(i)
        {
            doc.change_view(form);
            self.reset_view();
            self.result(Ok(String::new()));
        }
    }

    fn reset_view(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.canvas.stop_motion();
        self.canvas.fit();
    }

    fn load_index(&mut self) {
        self.started = true;
        self.loading = Some(readers::index(self.root.clone()));
        self.result(Ok("Reading disc index…".into()));
    }

    fn loaded(&mut self, file: Loaded) -> Result<(), String> {
        match file {
            Loaded::Index(files) => {
                self.catalog = Catalog::new(files)?;
                let routed = self.target.is_some();
                let target = self.target.take().unwrap_or_else(|| Target {
                    path: self.catalog.files[0].path.clone(),
                    entry: None,
                });
                self.filter();
                self.open_target(target);
                if !routed {
                    self.pane = view::Pane::Files;
                }
            }
            Loaded::File {
                data,
                entry,
                executable,
            } => {
                if executable.is_some() {
                    self.executable = executable;
                }
                let i = self.current.ok_or("Choose a disc file.")?;
                let path = &self.catalog.files[i].path;
                if path.ends_with(".EMI") {
                    let exe = self.executable.as_deref();
                    let source = Archive::parse(path, data)?.with_executable(exe);
                    if entry.is_some_and(|slot| slot >= source.entries().len()) {
                        return Err("Requested entry is outside the archive.".into());
                    }
                    self.doc = Some(Document::open(
                        source,
                        self.drafts.remove(&i).unwrap_or_default(),
                        entry,
                        exe.and_then(|exe| {
                            bof3_formats::sprite::SpriteSizes::from_executable(exe).ok()
                        }),
                    )?);
                } else if entry.is_some() {
                    return Err("Only EMI files have numbered entries.".into());
                } else {
                    self.prefix = data;
                }
                self.reset_view();
                self.result(Ok(String::new()));
            }
        }
        Ok(())
    }

    pub fn poll(&mut self, active: bool, tx: &mut Tx) -> bool {
        let mut changed = self.links.poll(tx).unwrap_or_else(|e| {
            self.result(Err(e));
            true
        });
        if active && !self.started {
            self.load_index();
            changed = true;
        }
        if let Some(result) = readers::take(&mut self.loading) {
            if let Err(e) = result.and_then(|file| self.loaded(file)) {
                self.result(Err(e));
            }
            changed = true;
        }
        if let Some((kind, job)) = &mut self.picker
            && let Some(result) = job.take()
        {
            let kind = *kind;
            self.picker = None;
            let imported = result.and_then(|file| match file {
                Some((name, data)) => self.import(kind, &name, data),
                None => Ok("Import canceled.".into()),
            });
            self.result(imported);
            changed = true;
        }
        if active && let Some(motion) = self.motion() {
            changed |= motion.poll(tx);
        }
        if self.playing && self.player.finished() {
            self.hide();
            changed = true;
        }
        if self.loading.is_some() || self.picker.is_some() || self.playing {
            tx.wake_after(Duration::from_millis(if self.playing { 50 } else { 16 }));
        }
        changed
    }

    fn pick(&mut self, kind: Import) {
        let Some(doc) = &self.doc else { return };
        let ext = [doc.form.extension()];
        let extensions: &[&str] = match kind {
            Import::Archive => &["emi", "zip", "pk4"],
            Import::Work => &ext,
        };
        self.hide();
        self.picker = Some((kind, Picker::choose(extensions)));
    }

    fn import(&mut self, kind: Import, name: &str, data: Vec<u8>) -> Result<String, String> {
        let doc = self.doc.as_mut().ok_or("Select an archive.")?;
        let ext = name
            .rsplit_once('.')
            .map(|(_, e)| e.to_lowercase())
            .unwrap_or_default();
        let changed = match kind {
            Import::Work if ext == doc.form.extension() => doc.replace(data)?,
            Import::Archive if matches!(ext.as_str(), "emi" | "zip" | "pk4") => {
                doc.merge(data, matches!(ext.as_str(), "zip" | "pk4"))?
            }
            _ => return Err("Choose a file matching the selected format.".into()),
        };
        self.applied(changed)
    }

    fn applied(&mut self, changed: bool) -> Result<String, String> {
        if !changed {
            return Ok("Identical data. No change.".into());
        }
        self.reset_view();
        if self.catalog.edited_only {
            self.filter();
        }
        Ok("Applied to this draft. Export the archive or an Enhanced pack to keep it.".into())
    }

    fn apply_text(&mut self) -> Result<String, String> {
        let data = self
            .edit
            .as_ref()
            .ok_or("Open a text draft.")?
            .text
            .as_bytes()
            .to_vec();
        let changed = self.doc.as_mut().ok_or("Select an entry.")?.replace(data)?;
        self.edit = None;
        self.applied(changed)
    }

    fn undo(&mut self, redo: bool) {
        self.hide();
        if let Some(doc) = &mut self.doc {
            doc.draft.step(redo);
            doc.refresh();
            self.reset_view();
            if self.catalog.edited_only {
                self.filter();
            }
            self.result(Ok(String::new()));
        }
    }

    fn save(&mut self, pack: bool) -> Result<String, String> {
        let doc = self.doc.as_mut().ok_or("Select an archive.")?;
        let extension = if pack { "zip" } else { "EMI" };
        let filename = format!("{}-edited.{extension}", doc.stem());
        let bytes = doc.rebuild(pack)?;
        let saved = if pack {
            files::save_pack(&self.root, &filename, &bytes)?
        } else {
            files::save(&filename, &bytes)?
        };
        if !saved {
            return Ok("Export canceled.".into());
        }
        doc.draft.saved();
        Ok(if pack {
            format!("Exported {filename} · load with Enhanced --asset-pack")
        } else {
            format!("Exported {filename} · source intact")
        })
    }

    fn export_bundle(&self) -> Result<String, String> {
        let doc = self.doc.as_ref().ok_or("Select an entry.")?;
        let (name, bytes) = doc.sprite_bundle()?;
        Ok(if files::save(&name, &bytes)? {
            format!("Exported {name} · unpack and replace the PNG or timing JSON separately.")
        } else {
            "Export canceled.".into()
        })
    }

    fn export_work(&self) -> Result<String, String> {
        let doc = self.doc.as_ref().ok_or("Select an entry.")?;
        let preview = doc.preview.as_ref().map_err(Clone::clone)?;
        let name = doc.form.filename(doc);
        let saved = files::save(&name, &preview.bytes)?;
        Ok(if saved {
            format!("Exported {name}")
        } else {
            "Export canceled.".into()
        })
    }

    fn play(&mut self) {
        if self.playing {
            self.hide();
            return;
        }
        let Some(Ok(preview)) = self.doc.as_ref().map(|d| &d.preview) else {
            return;
        };
        match self.player.start(
            &preview.pcm,
            psx_formats::VAB_SAMPLE_RATE,
            1,
            self.volume.percent(),
        ) {
            Ok(()) => self.playing = true,
            Err(error) => self.result(Err(error)),
        }
    }
}
