//! All dialogue editing and validation stays in this browser.
use super::Dialogue;
use crate::web;

impl Dialogue {
    pub(super) fn pick(&mut self) -> Result<(), String> {
        self.message = "Opening a dialogue project…".into();
        self.task = Some(web::pick(".json"));
        Ok(())
    }

    pub(super) fn poll_task(&mut self) -> bool {
        let Some(result) = self.task.as_mut().and_then(web::Job::take) else {
            return false;
        };
        self.task = None;
        if let Err(e) = result.and_then(|path| self.import_path(path)) {
            self.message = e;
        }
        true
    }

    pub(super) fn save(&mut self) -> Result<(), String> {
        let doc = self.doc.as_mut().ok_or("Load the dialogue index first.")?;
        web::download("dialogue-edits.json", &doc.export()?)?;
        doc.saved.clone_from(&doc.edits);
        self.message = "Requested dialogue-edits.json. Check your downloads before closing.".into();
        Ok(())
    }

    pub(super) fn check(&mut self) {
        let Some(doc) = &self.doc else { return };
        self.message = match doc.validate() {
            Ok(()) => format!(
                "{} messages passed control, character and budget checks. Verify encoding in desktop Dialogue.",
                doc.edits.len()
            ),
            Err(e) => e,
        };
    }
}
