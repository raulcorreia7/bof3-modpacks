//! Session-scoped pin tray. Only the two displayed sources have preview jobs.
pub(crate) mod adapters;
mod audition;
mod export;
mod loader;
mod model;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
mod view;

use crate::{Project, canvas::Canvas, media};
use loader::Preview;
use model::View;
pub(crate) use model::{Origin, Pin, Side, Source};
use rune::Tx;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::Duration,
};

#[cfg(target_arch = "wasm32")]
type LocalFile = (PathBuf, web_sys::Blob);
#[cfg(not(target_arch = "wasm32"))]
type LocalFile = PathBuf;

struct Row {
    pin: Pin,
    included: bool,
}

#[derive(Default)]
struct Lane {
    index: Option<usize>,
    view: View,
    preview: Preview,
}

#[derive(Default)]
pub(crate) struct Compare {
    rows: Vec<Row>,
    lanes: [Lane; 2],
    canvas: Canvas,
    movie: media::Player,
    audio: audition::Audition,
    export: export::Export,
    #[cfg(target_arch = "wasm32")]
    picker: Option<crate::web::Job<Vec<LocalFile>>>,
    message: String,
    tray_open: Option<bool>,
    listen_only: bool,
}

impl Compare {
    pub fn new(_project: &Project) -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn dirty(&self) -> bool {
        self.export.busy()
    }

    fn active(&self, side: Side) -> Option<&Pin> {
        self.rows
            .get(self.lanes[side as usize].index?)
            .map(|r| &r.pin)
    }

    fn selected(&self) -> Vec<&Pin> {
        let mut pins: Vec<_> = self
            .rows
            .iter()
            .filter(|r| r.included)
            .map(|r| &r.pin)
            .collect();
        if pins.is_empty() {
            for pin in Side::BOTH.into_iter().filter_map(|side| self.active(side)) {
                if !pins.iter().any(|p| p.id == pin.id) {
                    pins.push(pin);
                }
            }
        }
        pins
    }

    pub(crate) fn pin(
        &mut self,
        side: Side,
        pins: impl IntoIterator<Item = Pin>,
    ) -> Result<(), String> {
        let pins: Vec<_> = pins.into_iter().collect();
        if pins.is_empty() || pins.iter().any(|p| p.id.is_empty() || p.label.is_empty()) {
            return Err("Choose an asset to pin.".into());
        }
        let mut positions = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| (r.pin.id.clone(), i))
            .collect::<HashMap<_, _>>();
        let mut first = None;
        for pin in pins {
            let i = *positions.entry(pin.id.clone()).or_insert_with(|| {
                self.rows.push(Row {
                    pin,
                    included: false,
                });
                self.rows.len() - 1
            });
            first.get_or_insert(i);
        }
        self.assign(side, first);
        self.message.clear();
        Ok(())
    }

    fn assign(&mut self, side: Side, index: Option<usize>) {
        let lane = &mut self.lanes[side as usize];
        if lane.index == index {
            return;
        }
        let pin = index.and_then(|i| self.rows.get(i));
        *lane = Lane {
            index: index.filter(|_| pin.is_some()),
            view: pin.map(|r| r.pin.initial()).unwrap_or_default(),
            ..Lane::default()
        };
        self.stop();
    }

    fn display(&mut self, side: Side, view: View) {
        if self.active(side).and_then(|pin| pin.source(view)).is_none() {
            return;
        }
        let lane = &mut self.lanes[side as usize];
        if lane.view != view {
            lane.view = view;
            lane.preview = Preview::default();
            self.stop();
        }
    }

    fn swap(&mut self) {
        self.lanes.swap(0, 1);
        self.stop();
    }

    fn remove(&mut self, index: usize) {
        if index >= self.rows.len() || self.export.busy() {
            return;
        }
        self.rows.remove(index);
        for side in Side::BOTH {
            let lane = &mut self.lanes[side as usize];
            match lane.index {
                Some(i) if i == index => self.assign(side, None),
                Some(i) if i > index => lane.index = Some(i - 1),
                _ => {}
            }
        }
    }

    fn stop(&mut self) {
        self.canvas.stop_motion();
        self.canvas.fit();
        self.movie.clear();
        self.audio.reset();
        self.listen_only = false;
    }

    pub fn hide(&mut self) {
        self.stop();
        for lane in &mut self.lanes {
            lane.preview = Preview::default();
        }
    }

    fn import(&mut self) {
        #[cfg(target_arch = "wasm32")]
        if self.picker.is_none() {
            self.picker = Some(crate::web::Job::spawn(crate::web::select_files("", true)));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(files) = rfd::FileDialog::new()
            .set_title("Compare local files")
            .pick_files()
        {
            self.import_files(files);
        }
    }

    fn import_files(&mut self, files: Vec<LocalFile>) {
        // Versions of one asset often have the same basename. Only the tray
        // label needs a suffix. The source keeps its original export name.
        let mut labels: HashSet<_> = self.rows.iter().map(|r| r.pin.label.clone()).collect();
        let pins: Vec<_> = files
            .into_iter()
            .filter_map(|path| {
                #[cfg(target_arch = "wasm32")]
                let (path, blob) = path;
                let name = path.file_name()?.to_string_lossy().into_owned();
                let id = format!("import:{}", path.display());
                #[cfg(target_arch = "wasm32")]
                let file = Source::Blob(name.clone(), blob);
                #[cfg(not(target_arch = "wasm32"))]
                let file = Source::File(path);
                let mut label = name.clone();
                let mut version = 2;
                while !labels.insert(label.clone()) {
                    label = format!("{name} ({version})");
                    version += 1;
                }
                Some(Pin::new(id, label, Origin::Import, file.clone()).original(file))
            })
            .collect();
        let side = if self.lanes[0].index.is_none() {
            Side::A
        } else {
            Side::B
        };
        let second = (self.lanes[1].index.is_none())
            .then_some(pins.get(1))
            .flatten()
            .map(|p| p.id.clone());
        if let Err(e) = self.pin(side, pins) {
            self.message = e;
        } else if side == Side::A
            && let Some(id) = second
        {
            self.assign(Side::B, self.rows.iter().position(|r| r.pin.id == id));
        }
    }

    pub fn poll(&mut self, active: bool, tx: &mut Tx) -> bool {
        let mut changed = self.export.poll();
        #[cfg(target_arch = "wasm32")]
        if let Some(result) = self.picker.as_mut().and_then(crate::web::Job::take) {
            self.picker = None;
            match result {
                Ok(files) => self.import_files(files),
                Err(message) => self.message = message,
            }
            changed = true;
        }
        if !active {
            return changed;
        }
        for lane in &mut self.lanes {
            if let Some(row) = lane.index.and_then(|i| self.rows.get(i))
                && let Some(source) = row.pin.source(lane.view)
            {
                changed |= lane.preview.poll(source, tx);
            }
        }
        if self
            .lanes
            .iter()
            .any(|lane| matches!(lane.preview, Preview::Loading(_)))
        {
            return changed;
        }
        if !self.movie.active() {
            let mut videos = self.lanes.iter().filter_map(|l| l.preview.video());
            if let Some(path) = videos.next() {
                self.movie.cast(
                    path.to_owned(),
                    videos.next().map(|p| p.to_owned()),
                    None,
                    None,
                );
                changed = true;
            }
        }
        if self.movie.active() && !self.listen_only {
            changed |= self.movie.poll_review(&mut self.canvas);
            if self.movie.busy() {
                tx.wake_after(Duration::from_millis(16));
            }
        } else {
            match self.audio.poll(&self.lanes, tx) {
                Ok(redraw) => changed |= redraw,
                Err(error) => {
                    self.message = error;
                    changed = true;
                }
            }
        }
        changed
    }
}
