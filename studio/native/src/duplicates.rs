//! Browse the offline duplicate catalog without treating matching IDs as aliases.
mod load;
mod report;
#[cfg(test)]
mod tests;
mod view;

use crate::{Project, canvas::Canvas, sources::files};
use load::{Job, Preview};
use report::{Group, Kind, Report, Section};
use rune::Tx;
use std::{collections::BTreeSet, path::PathBuf, time::Duration};

#[derive(Default)]
pub(crate) struct Duplicates {
    root: PathBuf,
    index: Option<Job<Vec<Section>>>,
    loading: Option<Job<Report>>,
    csv: Option<Job<(String, Vec<u8>)>>,
    sections: Vec<Section>,
    section: String,
    report: Report,
    query: String,
    kind: Option<Kind>,
    hits: Vec<(usize, usize)>,
    generation: u64,
    group: usize,
    pair: [usize; 2],
    marked: BTreeSet<usize>,
    edition: String,
    editions: Vec<(String, String)>,
    previews: [Preview; 2],
    canvas: Canvas,
    error: Option<String>,
    status: String,
    show_list: bool,
}

impl Duplicates {
    pub(crate) fn pin(&self, side: crate::compare::Side) -> Result<crate::compare::Pin, String> {
        use crate::compare::{Origin, Pin, Side, Source};
        if self.hits.is_empty() {
            return Err("Select a duplicate group first.".into());
        }
        let item = &self.report.items[self.pair[usize::from(side == Side::B)]];
        let path = if item.path.is_empty() {
            &item.id
        } else {
            &item.path
        };
        let original = Source::File(self.root.join(path));
        let mut pin = Pin::new(
            format!("{}:{}:{}", self.section, item.id, self.edition),
            &item.label,
            Origin::File,
            original.clone(),
        )
        .original(original)
        .detail(&item.id);
        if self.section == "textures" {
            let edition = if self.edition.is_empty() {
                "faithful"
            } else {
                &self.edition
            };
            let path = item.image(edition).ok_or("Missing texture path.")?;
            let modern = Source::File(self.root.join(path));
            if !self.edition.is_empty() {
                pin.preview = modern.clone();
            }
            pin = pin
                .modern(modern)
                .detail(format!("{} · Pack uses {}", item.id, crate::label(edition)))
                .draws(vec![(item.id.clone(), edition.into())]);
        }
        Ok(pin)
    }

    pub fn new(project: &Project) -> Self {
        Self {
            root: project.root.clone(),
            section: "animations".into(),
            ..Self::default()
        }
    }

    pub fn route(&mut self, query: &str) {
        let get = |key| {
            query
                .split('&')
                .filter_map(|s| s.split_once('='))
                .find_map(|(k, v)| (k == key).then_some(v))
        };
        self.query = get("key").unwrap_or_default().chars().take(256).collect();
        self.kind = None;
        let section = get("section").unwrap_or("textures");
        if self.sections.is_empty() {
            self.section = section.into();
        } else if self.section != section && self.sections.iter().any(|entry| entry.id == section) {
            self.load(section.into());
        } else {
            self.filter();
        }
    }

    fn reload(&mut self) {
        self.error = None;
        self.index = Some(load::read(
            self.root.join("duplicates/index.json"),
            |bytes| Section::read(&bytes),
        ));
    }

    fn load(&mut self, section: String) {
        self.error = None;
        self.status.clear();
        self.section = section;
        self.report = Report::default();
        self.hits.clear();
        self.edition.clear();
        if self.section == "textures" {
            self.editions = vec![(String::new(), "Original 1×".to_owned())];
            self.editions.extend(
                crate::EDITIONS
                    .into_iter()
                    .filter(|id| {
                        crate::storage::is_file(
                            self.root.join(format!("editions/{id}/packs/catalog.json")),
                        )
                    })
                    .map(|id| (id.to_owned(), crate::label(id).to_owned())),
            );
        }
        self.previews = Default::default();
        self.canvas.stop_motion();
        let path = self.root.join(format!("duplicates/{}.json", self.section));
        self.loading = Some(load::read(path, |bytes| Report::read(&bytes)));
    }

    pub fn poll(&mut self, active: bool, tx: &mut Tx) -> bool {
        let mut changed = false;
        if let Some(result) = load::take(&mut self.csv) {
            self.status = match result.and_then(|(name, data)| {
                files::save(&name, &data).map(|saved| saved.then_some(name))
            }) {
                Ok(Some(name)) => format!("Exported {name}"),
                Ok(None) => String::new(),
                Err(error) => error,
            };
            changed = true;
        }
        if !active {
            return changed;
        }
        if self.sections.is_empty() && self.index.is_none() && self.error.is_none() {
            self.reload();
            changed = true;
        }
        if let Some(index) = load::take(&mut self.index) {
            match index {
                Ok(sections) => {
                    self.sections = sections;
                    let current = self
                        .sections
                        .iter()
                        .find(|s| s.id == self.section)
                        .unwrap_or(&self.sections[0]);
                    self.load(current.id.clone());
                }
                Err(error) => self.error = Some(error),
            }
            changed = true;
        }
        if let Some(result) = load::take(&mut self.loading) {
            match result {
                Ok(report) => {
                    self.report = report;
                    self.filter();
                }
                Err(error) => self.error = Some(error),
            }
            changed = true;
        }
        for preview in &mut self.previews {
            changed |= preview.poll();
        }
        if self.csv.is_some()
            || self.loading.is_some()
            || self.index.is_some()
            || self.previews.iter().any(Preview::pending)
        {
            tx.wake_after(Duration::from_millis(24));
        }
        changed
    }

    fn export(&mut self) {
        let path = self.root.join(format!("duplicates/{}.csv", self.section));
        let name = format!("bof3-duplicates-{}.csv", self.section);
        self.csv = Some(load::read(path, move |bytes| Ok((name, bytes))));
        self.status.clear();
    }

    fn filter(&mut self) {
        self.hits = self.report.matches(self.kind, &self.query);
        self.generation = self.generation.wrapping_add(1);
        self.show_list = false;
        if self.hits.is_empty() {
            self.previews = Default::default();
            self.canvas.stop_motion();
            self.marked.clear();
        } else {
            self.choose(0);
        }
    }

    fn choose(&mut self, position: usize) {
        let Some(&(group, first)) = self.hits.get(position) else {
            return;
        };
        let members = &self.report.groups[group].members;
        self.group = position;
        self.pair = [first, members[usize::from(members[0] == first)]];
        self.marked = self.pair.into_iter().collect();
        self.show_list = false;
        self.refresh();
    }

    fn assign(&mut self, side: usize, id: usize) {
        let follow = self.marked.len() == 2 && self.pair.iter().all(|i| self.marked.contains(i));
        if self.pair[1 - side] == id {
            self.pair.swap(0, 1);
            self.previews.swap(0, 1);
        } else {
            self.pair[side] = id;
        }
        if follow {
            self.marked = self.pair.into_iter().collect();
        }
        self.refresh();
    }

    fn refresh(&mut self) {
        self.canvas.fit();
        self.canvas.stop_motion();
        for (preview, id) in self.previews.iter_mut().zip(self.pair) {
            let path = self.report.items[id]
                .image(&self.edition)
                .map(|p| self.root.join(p));
            preview.request(path);
        }
    }
}
