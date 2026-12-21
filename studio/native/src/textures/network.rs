//! Only the selected texture leaves the browser. The server returns its owning pack.
use super::{Channel, Document, Textures, document::Files};
use crate::{Project, Studio, Tab, web};
use std::path::PathBuf;

pub(super) enum Task {
    Load(web::Job<Selection>),
    Import(Channel, web::Job<PathBuf>),
    Cook(web::Job<Vec<u8>>),
}

pub(super) enum Selection {
    Asset(usize, String),
    Reference(String),
}

impl Task {
    pub(super) fn caption(&self) -> &'static str {
        match self {
            Self::Load(..) => "Loading texture and masks…",
            Self::Import(..) => "Choose an image to import…",
            Self::Cook(_) => "Building a downloadable pack for this texture…",
        }
    }
}

fn request(doc: &Document) -> Result<web::Job<Vec<u8>>, String> {
    let (path, mime, body) = doc.request()?;
    Ok(web::post(&path, mime, body))
}

impl Textures {
    fn poll_catalog(s: &mut Studio) -> bool {
        let t = &mut s.textures;
        if !s.project.has_textures() || !t.error.is_empty() {
            return false;
        }
        if t.catalog.is_none() {
            if !matches!(s.current, Tab::Textures | Tab::Projects | Tab::Workflows) {
                return false;
            }
            t.catalog = Some(web::Job::spawn(super::catalog::load(
                s.project.root.clone(),
            )));
        }
        let Some(result) = t.catalog.as_mut().and_then(web::Job::take) else {
            return false;
        };
        t.catalog = None;
        t.browser = match result {
            Ok(browser) => browser,
            Err(error) => {
                // A failed parse must not poison the next retry.
                crate::storage::remove(s.project.root.join("originals/textures.json"));
                t.error = error;
                return true;
            }
        };
        if let Some(target) = t.requested.take() {
            if Self::open_target(s, target) {
                return true;
            }
            s.error("This texture is unavailable");
        }
        s.textures.open_default(&s.project);
        true
    }

    pub(super) fn load(
        &mut self,
        project: &Project,
        index: usize,
        target: &str,
    ) -> Result<(), String> {
        let asset = &self.browser.items[index];
        let files = Files::new(project, &asset.key, &asset.pack, target)?;
        let other = if self.reference != "Original" && self.reference != target {
            Some(Files::new(
                project,
                &asset.key,
                &asset.pack,
                &self.reference,
            )?)
        } else {
            None
        };
        let edition = target.to_owned();
        self.task = Some(Task::Load(web::Job::spawn(async move {
            files.fetch().await?;
            if let Some(other) = other {
                other.fetch().await?;
            }
            Ok(Selection::Asset(index, edition))
        })));
        Ok(())
    }

    pub(super) fn set_reference(
        &mut self,
        project: &Project,
        edition: String,
    ) -> Result<(), String> {
        if edition == "Original" {
            return self.show_reference(project, edition);
        }
        let asset = &self.browser.items[self.current];
        let files = Files::new(project, &asset.key, &asset.pack, &edition)?;
        self.task = Some(Task::Load(web::Job::spawn(async move {
            files.fetch().await?;
            Ok(Selection::Reference(edition))
        })));
        Ok(())
    }

    pub(super) fn pick_file(s: &mut Studio) {
        let t = &mut s.textures;
        let types = if t.channel == Channel::Color {
            ".png,.webp,.tif,.tiff,.jpg,.jpeg"
        } else {
            ".png"
        };
        t.task = Some(Task::Import(t.channel, web::pick(types)));
    }

    pub(super) fn save_png(s: &mut Studio) {
        let t = &s.textures;
        let Some(doc) = &t.doc else { return };
        let name = format!("{}.png", doc.key);
        match doc
            .png(t.channel, t.adjusting)
            .and_then(|bytes| web::download(&name, &bytes))
        {
            Ok(()) => s.notice(format!("Download started for {name}")),
            Err(error) => s.error(error),
        }
    }

    pub(super) fn build(s: &mut Studio) -> bool {
        let t = &mut s.textures;
        t.commit();
        let Some(doc) = &t.doc else { return false };
        match request(doc) {
            Ok(job) => t.task = Some(Task::Cook(job)),
            Err(error) => s.error(error),
        }
        // Switching is deferred until the request and download both succeed.
        false
    }

    pub fn poll(s: &mut Studio) -> bool {
        if s.textures.browser.items.is_empty() {
            return Self::poll_catalog(s);
        }
        let changed = Self::poll_task(s);
        let t = &mut s.textures;
        // While a document is opening it owns the original PNG request. Once
        // visible, the gallery can read that image from the same cache.
        (s.current == Tab::Textures && t.task.is_none() && t.browser.poll(&s.project)) || changed
    }

    fn poll_task(s: &mut Studio) -> bool {
        let t = &mut s.textures;
        let Some(task) = &mut t.task else {
            return false;
        };
        let result = match task {
            Task::Load(job) => {
                let Some(selection) = job.take() else {
                    return false;
                };
                t.task = None;
                let result = selection.and_then(|selection| match selection {
                    Selection::Asset(index, edition) => t.open(&s.project, index, &edition),
                    Selection::Reference(edition) => t.show_reference(&s.project, edition),
                });
                if let Err(error) = result {
                    if t.doc.is_none() {
                        t.error = error.clone();
                    }
                    s.error(error);
                }
                return true;
            }
            Task::Import(channel, job) => {
                let Some(path) = job.take() else {
                    return false;
                };
                let channel = *channel;
                path.and_then(|path| {
                    let result = t.import(&path, channel);
                    crate::storage::remove(&path);
                    result
                })
                .map(|()| "Imported into the working layer".to_string())
            }
            Task::Cook(job) => {
                let Some(bytes) = job.take() else {
                    return false;
                };
                bytes.and_then(|bytes| {
                    if !bytes.starts_with(b"PK\x03\x04") {
                        return Err("The texture builder did not return a PK4 archive.".into());
                    }
                    let doc = t.doc.as_mut().ok_or("Select a texture")?;
                    let name = format!("{}.pk4", doc.pack);
                    web::download(&name, &bytes)?;
                    doc.mark_saved();
                    Ok(format!("Download started for {name} · one edited texture"))
                })
            }
        };
        t.task = None;
        match result {
            Ok(message) => {
                s.notice(message);
                Self::switch_pending(s, false);
            }
            Err(error) => s.error(error),
        }
        true
    }
}
