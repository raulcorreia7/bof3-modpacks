//! Browser downloads stay in memory. Desktop uses the same recipe in export.rs.
use super::{
    Source, player,
    project::{Recipe, png},
};
use crate::{Studio, ui::*, web};
use image::RgbaImage;
use rune::{El, spacer};
use std::io::{Cursor, Write};

#[derive(Default)]
pub(super) struct Job {
    pending: Option<web::Job<String>>,
    message: Option<Result<String, String>>,
}

pub(super) fn build_pack(s: &mut Studio) {
    let p = player(s);
    if p.export.pending.is_some() {
        return;
    }
    let Some(recipe) = p.recipe() else {
        p.export.error("A named character is required.".into());
        return;
    };
    p.deadline = None;
    p.export.pack("character.zip".into(), recipe);
}

fn frame(s: &mut Studio) {
    let p = player(s);
    p.deadline = None;
    if p.stream.loading() {
        p.export.error("Wait for the frame to load.".into());
        return;
    }
    let Ok([_, pixels]) = &p.pair else {
        p.export.error("Choose an available frame first.".into());
        return;
    };
    let (w, h) = pixels.size();
    let Some(image) = RgbaImage::from_raw(w, h, pixels.rgba()) else {
        p.export.error("Unable to read the preview.".into());
        return;
    };
    let name = format!(
        "{}-{:04}-{}.png",
        p.banks[p.selected].folder, p.frame, p.sides[1]
    );
    p.export.message = Some(
        png(&image)
            .and_then(|bytes| web::download(&name, &bytes))
            .map(|_| name),
    );
}

fn clip(s: &mut Studio) {
    let root = s.project.root.clone();
    let p = player(s);
    p.deadline = None;
    let sheet = p.sheet.clone();
    let folder = p.banks[p.selected].folder.clone();
    let tag = p.tag;
    let edition = p.sides[1];
    let name = format!("{folder}-{tag}-{edition}.zip");
    // Huge enemy strips can exceed WASM memory. Stream a project ZIP with
    // individual lossless frames and the same timing instead of one large atlas.
    let motion = &sheet.tags[tag];
    let [w, h] = sheet.frames[motion.from].size;
    let count = motion.to - motion.from + 1;
    if edition != super::ORIGINAL
        && u64::from(w) * u64::from(h) * count as u64 > 16 * 1024 * 1024
        && let Some(recipe) = p.source_clip()
    {
        p.export.pack(name, recipe);
        return;
    }
    p.export.pending = Some(web::Job::spawn(async move {
        let source = Source::new(&root, &folder, edition)?;
        let tag = &sheet.tags[tag];
        for (i, frame) in sheet.frames[tag.from..=tag.to].iter().enumerate() {
            web::get(&source.path(frame, tag.from + i)).await?;
        }
        let (strip, doc) = sheet.strip(&source, tag)?;
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let files = [
            ("strip.png", png(&strip)?),
            (
                "strip.json",
                serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?,
            ),
        ];
        for (name, bytes) in files {
            archive
                .start_file(name, options)
                .map_err(|e| e.to_string())?;
            archive.write_all(&bytes).map_err(|e| e.to_string())?;
        }
        let bytes = archive.finish().map_err(|e| e.to_string())?.into_inner();
        web::download(&name, &bytes)?;
        Ok(name)
    }));
}

fn recipe(s: &mut Studio) {
    let p = player(s);
    let Some(recipe) = p.recipe() else {
        p.export.error("A named character is required.".into());
        return;
    };
    let name = "character.json";
    p.export.message = Some(
        recipe
            .payload()
            .and_then(|bytes| web::download(name, &bytes))
            .map(|_| name.into()),
    );
}

impl Job {
    fn pack(&mut self, name: String, recipe: Recipe) {
        self.pending = Some(web::Job::spawn(async move {
            web::send_download(
                "/character-pack",
                "application/json",
                recipe.payload()?,
                &name,
            )
            .await?;
            Ok(name)
        }));
    }

    pub(super) fn error(&mut self, message: String) {
        self.message = Some(Err(message));
    }

    pub(super) fn poll(&mut self) -> bool {
        let Some(result) = self.pending.as_mut().and_then(web::Job::take) else {
            return false;
        };
        self.message = Some(result);
        self.pending = None;
        true
    }

    pub(super) fn view(&self) -> El {
        if self.pending.is_some() {
            return toolbar().child(txt("Preparing download…", 13., GOLD));
        }
        let mut line = toolbar()
            .child(button("sprites.frame_png", "Frame B PNG", false, frame))
            .child(button("sprites.strip", "Source clip ZIP", false, clip))
            .child(button("sprites.recipe", "Save recipe", false, recipe))
            .child(spacer());
        match &self.message {
            Some(Ok(name)) => line = line.child(txt(name, 12., ACCENT).truncate()),
            Some(Err(error)) => {
                return rune::col()
                    .child(line)
                    .child(txt(error, 12., DANGER).truncate());
            }
            None => {}
        }
        line
    }
}
