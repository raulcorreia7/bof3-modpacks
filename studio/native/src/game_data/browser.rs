//! Drafts are local. Only a deliberate PK4 export sends validated sparse changes.
use super::GameData;
use crate::{Project, web};
use std::path::PathBuf;

pub(super) enum Task {
    Import(web::Job<PathBuf>),
    Export(String, web::Job<Vec<u8>>),
}

impl GameData {
    pub(super) fn import(&mut self) -> Result<(), String> {
        self.message = "Opening a game data draft…".into();
        self.task = Some(Task::Import(web::pick(".json")));
        Ok(())
    }

    pub(super) fn export(&mut self, _: &Project, pack: bool) -> Result<(), String> {
        let page = self
            .page
            .as_mut()
            .ok_or("Load the game data catalog first.")?;
        let bytes = page.doc.json()?;
        let id = &page.doc.draft.id;
        if pack {
            if bytes.len() > 2 * 1024 * 1024 {
                return Err("The pack request exceeds 2 MiB. Export fewer edits at a time.".into());
            }
            self.task = Some(Task::Export(
                format!("{id}.pk4"),
                web::post("/api/game-data", "application/json", bytes),
            ));
            self.message = "Building the selected records into a PK4…".into();
        } else {
            web::download(&format!("{id}.json"), &bytes)?;
            page.doc.saved();
            self.message = "Requested the JSON draft. Check your downloads before closing.".into();
        }
        self.error = false;
        Ok(())
    }

    pub(super) fn poll_task(&mut self) -> bool {
        let result = match &mut self.task {
            Some(Task::Import(job)) => {
                let Some(result) = job.take() else {
                    return false;
                };
                result.and_then(|path| self.import_path(path))
            }
            Some(Task::Export(name, job)) => {
                let Some(result) = job.take() else {
                    return false;
                };
                result.and_then(|bytes| {
                    if !bytes.starts_with(b"PK\x03\x04") {
                        return Err("Studio did not return a PK4 archive.".into());
                    }
                    web::download(name, &bytes)?;
                    self.message = format!("Requested {name}. Check your downloads.");
                    Ok(())
                })
            }
            None => return false,
        };
        self.task = None;
        if let Err(e) = result {
            self.fail(e);
        }
        true
    }
}
