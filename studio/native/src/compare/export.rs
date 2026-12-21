//! Frozen file selections have their own ZIP. Editable history and playable
//! packs stay with their existing builders so imports and masks round-trip.
#[cfg(target_arch = "wasm32")]
mod browser;
mod bundle;
#[cfg(not(target_arch = "wasm32"))]
mod desktop;

use super::{Origin, Pin, Source};
use crate::{Studio, Tab, ui::*};
use bundle::{Batch, Mode};
use rune::{El, col, row};

#[cfg(target_arch = "wasm32")]
type Job = crate::web::Job<String>;
#[cfg(not(target_arch = "wasm32"))]
type Job = std::thread::JoinHandle<Result<String, String>>;

#[derive(Default)]
pub(super) struct Export {
    job: Option<Job>,
    result: Option<Result<String, String>>,
}

impl Export {
    pub(super) fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub(super) fn poll(&mut self) -> bool {
        #[cfg(target_arch = "wasm32")]
        let Some(result) = self.job.as_mut().and_then(Job::take) else {
            return false;
        };
        #[cfg(not(target_arch = "wasm32"))]
        let result = {
            let Some(job) = self.job.take_if(|job| job.is_finished()) else {
                return false;
            };
            job.join()
                .unwrap_or_else(|_| Err("Export worker stopped.".into()))
        };
        self.job = None;
        self.result = Some(result);
        true
    }

    fn files(s: &mut Studio, mode: Mode) {
        if s.compare.export.busy() {
            return;
        }
        let root = &s.project.root;
        let batch = Batch::plan(root, &s.compare.selected(), mode);
        #[cfg(target_arch = "wasm32")]
        let result = batch.map(|batch| Some(browser::start(batch)));
        #[cfg(not(target_arch = "wasm32"))]
        let result = batch.and_then(desktop::start);
        let export = &mut s.compare.export;
        match result {
            Ok(job) => {
                export.job = job;
                export.result = None;
            }
            Err(error) => export.result = Some(Err(error)),
        }
    }

    fn project(s: &mut Studio, runtime: bool) {
        let pins = s.compare.selected();
        match s.projects.export_pins(&s.project, &pins, runtime) {
            Ok(true) => s.switch(Tab::Projects),
            Ok(false) => (),
            Err(error) => s.compare.export.result = Some(Err(error)),
        }
    }

    fn playable(s: &mut Studio) {
        let pins = s.compare.selected();
        if pins.is_empty() || pins.iter().any(|pin| pin.draws.is_empty()) {
            return s.error("Select artwork with installed render keys.");
        }
        let draws = pins
            .iter()
            .flat_map(|pin| pin.draws.iter().cloned())
            .collect();
        match s.play.export_draws(&s.project, draws) {
            Ok(()) => s.compare.export.result = None,
            Err(error) => s.compare.export.result = Some(Err(error)),
        }
    }

    pub(super) fn view(&self, pins: &[&Pin]) -> El {
        if self.busy() {
            return toolbar().child(txt("Building indexed ZIP…", 13., ACCENT));
        }
        if pins.is_empty() {
            return toolbar().child(txt("Choose pins to export.", 13., MUTED));
        }
        let ids = pins.iter().map(|pin| &pin.id).collect::<Vec<_>>();
        rune::memo("compare.exports", (ids, &self.result), || {
            self.actions(pins)
        })
    }

    fn actions(&self, pins: &[&Pin]) -> El {
        let count = pins.len();
        let originals = pins
            .iter()
            .filter(|pin| Mode::Original.source(pin).is_some())
            .count();
        let modern = pins
            .iter()
            .filter(|pin| Mode::Modern.source(pin).is_some())
            .count();
        let projects = pins.iter().all(|pin| pin.revision.is_some());
        let bound = projects
            && pins
                .iter()
                .all(|pin| matches!(&pin.revision, Some((_, _, Some(_)))));
        let draws = pins.iter().all(|pin| !pin.draws.is_empty());
        let all = pins
            .iter()
            .all(|pin| Mode::Original.source(pin).is_some() || Mode::Modern.source(pin).is_some());
        let mut line =
            row()
                .items_center()
                .h(34.)
                .gap(8.)
                .child(txt(format!("Export · {count}"), 13., TEXT));
        if originals == count {
            line = line.child(button("compare.original", "Original ZIP", false, |s| {
                Self::files(s, Mode::Original)
            }));
        }
        if modern == count {
            line = line.child(button("compare.modern", "Modern ZIP", false, |s| {
                Self::files(s, Mode::Modern)
            }));
        }
        if all && originals > 0 && modern > 0 {
            line = line.child(primary("compare.all", "All files ZIP", |s| {
                Self::files(s, Mode::All)
            }));
        }
        if projects {
            line = line.child(button("compare.editable", "Editable ZIP", false, |s| {
                Self::project(s, false)
            }));
        }
        if bound {
            let label = if cfg!(target_arch = "wasm32") {
                "Exact PK4 via server"
            } else {
                "Exact PK4"
            };
            line = line.child(button(
                "compare.runtime",
                format!("{label} ({count})"),
                false,
                |s| Self::project(s, true),
            ));
        } else if draws {
            let keys = pins
                .iter()
                .flat_map(|pin| pin.draws.iter().map(|(key, _)| key))
                .collect::<std::collections::HashSet<_>>();
            line = line.child(button(
                "compare.playable",
                format!("Exact PK4 ({})", keys.len()),
                false,
                Self::playable,
            ));
        }
        let (message, color) = match &self.result {
            Some(Ok(message)) => (message.clone(), ACCENT),
            Some(Err(message)) => (message.clone(), DANGER),
            None if bound && cfg!(target_arch = "wasm32") => (
                "Editable keeps history · PK4 sends linked images to this Studio server.".into(),
                MUTED,
            ),
            None if bound => (
                "Editable keeps history · PK4 uses linked artwork and the Projects base edition."
                    .into(),
                MUTED,
            ),
            None if projects => (
                "Editable keeps revision history. Link active artwork in Projects to build a PK4."
                    .into(),
                MUTED,
            ),
            None if !all && !draws => (
                "No common export. Choose pins with original or modern files.".into(),
                GOLD,
            ),
            None if !all => (
                "PK4 uses the selected render keys and pinned editions.".into(),
                MUTED,
            ),
            None => (
                format!(
                    "{originals} original · {modern} modern · File ZIPs include a content index."
                ),
                MUTED,
            ),
        };
        col()
            .w_full()
            .gap(3.)
            .child(toolbar().scroll_x().child(line))
            .child(txt(&message, 12., color).truncate().help(message))
    }
}
