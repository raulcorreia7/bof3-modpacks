//! Run both 1× captures off the UI thread, using a temporary copy of the
//! draft. Checking a draft never saves it or changes the active play profile.
use super::{Field, Job, Output};
use crate::{Project, Studio, Tab};
use rune::Tx;
use std::{process::Command, time::Duration};

pub(super) struct Capture {
    pack: Vec<u8>,
    row: Vec<u8>,
}

impl Field {
    pub(super) fn check(&mut self, project: &Project, from_cell: bool) {
        if self.checking.is_some() || self.busy() {
            return;
        }
        let pending = self.draft.is_some();
        self.commit();
        if pending && self.error {
            return;
        }
        let Some(doc) = self.loaded.as_ref() else {
            return;
        };
        let (name, pack) = match doc.export(Output::Pack, self.layers) {
            Ok(pair) => pair,
            Err(e) => return self.fail(e),
        };
        let mut command = Command::new(&project.python);
        command
            .current_dir(&project.mods)
            .env("BOF3_MODPACKS_ROOT", &project.root)
            .args(["-Bu", "-m", "studio", "fields", "--json", "--area"])
            .arg(doc.id.to_string())
            .arg("--root")
            .arg(&project.root);
        if from_cell {
            let (x, y) = doc.area.column_row(self.cell);
            command
                .arg("--camera")
                .arg(x.to_string())
                .arg(y.to_string())
                .arg("2500");
        }
        self.motion.pause();
        self.notice(format!("Checking area {:03} at 1× in Enhanced…", doc.id));
        self.checking = Some(Job::spawn(move || {
            let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
            let path = temp.path().join(name);
            std::fs::write(&path, &pack).map_err(|e| e.to_string())?;
            let output = command
                .arg("--test-pack")
                .arg(path)
                .output()
                .map_err(|e| format!("Could not start the field check. {e}"))?;
            if !output.status.success() {
                let error = String::from_utf8_lossy(&output.stderr);
                return Err(error
                    .lines()
                    .rev()
                    .find(|line| !line.trim().is_empty())
                    .unwrap_or("Enhanced could not capture this area.")
                    .to_owned());
            }
            let row = output
                .stdout
                .rsplit(|&b| b == b'\n')
                .find(|line| !line.is_empty())
                .ok_or("Enhanced returned no field comparison.")?
                .to_vec();
            Ok(Capture { pack, row })
        }));
    }

    fn still_showing(&self, capture: &Capture) -> bool {
        !self.busy()
            && self.draft.is_none()
            && self.gesture.is_none()
            && self.confirmation.is_none()
            && !self.help
            && self
                .loaded
                .as_ref()
                .and_then(|doc| doc.export(Output::Pack, self.layers).ok())
                .is_some_and(|(_, pack)| pack == capture.pack)
    }
}

impl Studio {
    pub(crate) fn poll_field_check(&mut self, tx: &mut Tx) -> bool {
        let Some(job) = &self.field.checking else {
            return false;
        };
        let Some(result) = job.take() else {
            tx.wake_after(Duration::from_millis(80));
            return false;
        };
        self.field.checking = None;
        if let Err(e) = result.and_then(|capture| self.show_field_check(capture)) {
            self.field.fail(&e);
            self.error(e);
        }
        true
    }

    fn show_field_check(&mut self, capture: Capture) -> Result<(), String> {
        let id = self.scenes.add_field_capture(&capture.row)?;
        self.home.scenes_ready();
        self.composer.add_field_capture(&capture.row);
        let open = self.current == Tab::Field
            && self.choice.is_none()
            && self.field.still_showing(&capture);
        let message = "1× check saved in Scenes → Field edits.";
        self.field.notice(message);
        if open {
            self.navigate(&format!("scenes?scene={id}"));
        } else {
            self.notice(message);
        }
        Ok(())
    }
}
