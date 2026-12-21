use super::{Document, Draft, Sources, catalog::title};
use crate::{
    Project,
    archive::{self, Archive},
    compare::{Origin, Pin, Side, Source, adapters::stamp},
};

impl Sources {
    pub(crate) fn pin(&self, project: &Project, side: Side) -> Result<Pin, String> {
        if self.edit.is_some() || self.picker.is_some() {
            return Err("Finish the current edit before pinning.".into());
        }
        if let Some(doc) = &self.doc {
            return doc.pin(side);
        }
        if self.prefix.is_empty() {
            return Err("Open a disc file to pin it.".into());
        }
        let path = &self.catalog.files[self.current.ok_or("Choose a disc file.")?].path;
        let file = Source::File(archive::path(&project.root, path)?);
        Ok(Pin::new(
            format!("disc:{path}"),
            title(path),
            Origin::File,
            file.clone(),
        )
        .original(file)
        .detail(path))
    }
}

impl Document {
    pub(super) fn pin(&self, side: Side) -> Result<Pin, String> {
        // The archive remains the source of truth for A, including edits to
        // companion entries such as palettes, sample banks and instruments.
        let path = self.source.path();
        if side == Side::A && self.draft.len() > 0 {
            let source = Archive::parse(path, self.source.bytes().to_vec())?;
            let mut disc = Document::open(source, Draft::default(), Some(self.slot), self.sizes)?;
            if !disc.options.contains(&self.form) {
                return Err("This view is absent from the source archive.".into());
            }
            if self.form != disc.form {
                disc.display(self.form);
            }
            if let Some(active) = self.preview.as_ref().map_err(Clone::clone)?.motion.as_ref()
                && let Some(original) = disc
                    .preview
                    .as_mut()
                    .map_err(|e| e.clone())?
                    .motion
                    .as_mut()
            {
                original.restore(active.position());
            }
            return disc.pin(Side::A);
        }
        let preview = self.preview.as_ref().map_err(Clone::clone)?;
        let name = self.form.filename(self);
        let source = Source::Bytes(name.clone(), preview.bytes.as_slice().into());
        let shown = preview
            .pictures()
            .map_or_else(|| source.clone(), |pair| Source::Pixels(pair[1].clone()));
        let frame = preview
            .motion
            .as_ref()
            .filter(|motion| !motion.show_sheet && !self.form.text())
            .map(|motion| format!(" · frame {}", motion.clock.frame))
            .unwrap_or_default();
        let ext = bof3_formats::extension(self.formats[self.slot]);
        let raw = Source::Bytes(
            format!("{}-{:02}.{ext}", self.stem(), self.slot),
            self.source.raw(self.slot)?.into(),
        );
        let version = if self.draft.len() > 0 {
            "Draft"
        } else {
            "Disc"
        };
        Ok(Pin::new(
            format!("disc:{path}:{name}{frame}:{:016x}", stamp(&preview.bytes)),
            format!("{name}{frame} · {version}"),
            Origin::Archive,
            shown,
        )
        .original(raw)
        .modern(source)
        .detail(format!(
            "{path} · entry {} · {}",
            self.slot,
            self.form.label(self)
        )))
    }
}
