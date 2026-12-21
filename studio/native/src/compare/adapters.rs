//! Pin the source owned by the active panel. Opening Compare is a separate
//! action so collecting a pair never resets a camera, list position or editor.
use super::{Origin, Pin, Side, Source};
use crate::{Studio, Tab};
use std::path::PathBuf;

pub(crate) fn pin(s: &mut Studio, side: Side) {
    match selection(s, side).and_then(|pin| s.compare.pin(side, [pin])) {
        Ok(()) => s.notice(format!(
            "Pinned to {} · Open Compare to review",
            side.label()
        )),
        Err(error) => s.error(error),
    }
}

fn selection(s: &Studio, side: Side) -> Result<Pin, String> {
    let project = &s.project;
    match s.current {
        Tab::Home => Err("Open a tool or choose files in Compare.".into()),
        Tab::Compare => Err("Choose a queued row and assign it to A or B.".into()),
        Tab::Library => s.library.pin(project),
        Tab::Textures => s.textures.pin(project, side),
        Tab::Projects => s.projects.pin(project),
        Tab::Sources => s.sources.pin(project, side),
        Tab::Composer => s.composer.pin(project),
        Tab::Effects => s.effects.pin(project, side),
        Tab::Field => s.field.pin(project),
        Tab::Play => s.play.pin(project),
        Tab::Duplicates => s.duplicates.pin(side),
        Tab::Sprites => s.sprites.pin(side),
        Tab::Maps => s.maps.pin(side),
        Tab::Scenes => s.scenes.pin(project, side),
        Tab::Audio => s.audio.pin(),
        Tab::Music => s.music.pin(side),
        Tab::Listening => s.listening.pin(side),
        Tab::Movies => s.movies.pin(side),
        Tab::Showcase => s.showcase.pin(project, side),
        Tab::Workflows => s.workflows.pin(project, side),
        Tab::Palettes => s.palettes.pin(side),
        Tab::Dialogue => s.dialogue.pin(project, side),
        Tab::Data => s.data.pin(project, side),
    }
}

// Imported browser files can be removed when the next file is picked.
// Freeze those bytes now, keeping ordinary catalog assets lazy.
pub(crate) fn file(path: PathBuf) -> Result<Source, String> {
    #[cfg(target_arch = "wasm32")]
    if path.starts_with("/imports") || path.starts_with("/edits/workflows") {
        let bytes = crate::storage::draft(&path).ok_or("Missing local file.")?;
        let name = path
            .file_name()
            .ok_or("Missing import name")?
            .to_string_lossy();
        return Ok(Source::Bytes(name.into_owned(), bytes));
    }
    Ok(Source::File(path))
}

// Session-local discriminator for edited bytes. Never used as a render key.
pub(crate) fn stamp(bytes: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut hash = DefaultHasher::new();
    hash.write(bytes);
    hash.finish()
}

pub(crate) fn document(
    side: Side,
    label: &str,
    original: PathBuf,
    draft: impl FnOnce() -> Result<Vec<u8>, String>,
) -> Result<Pin, String> {
    let source = Source::File(original);
    if side == Side::A {
        return Ok(Pin::new(
            format!("index:{label}"),
            format!("{label} · Source index"),
            Origin::File,
            source.clone(),
        )
        .original(source));
    }
    let bytes = draft()?;
    let id = format!("draft:{label}:{:016x}", stamp(&bytes));
    let patch = Source::Bytes(format!("{label}.json"), bytes.into());
    Ok(Pin::new(
        id,
        format!("{label} · Draft changes"),
        Origin::Revision,
        patch.clone(),
    )
    .original(source)
    .modern(patch))
}

pub(crate) fn png(name: String, pixels: &rune::Pixels) -> Result<Source, String> {
    pixels
        .with_rgba(|w, h, bytes| {
            use image::ImageEncoder;
            let mut png = Vec::new();
            image::codecs::png::PngEncoder::new(&mut png)
                .write_image(bytes, w, h, image::ExtendedColorType::Rgba8)
                .map_err(|e| e.to_string())?;
            Ok(Source::Bytes(name, png.into()))
        })
        .ok_or("The preview has no pixel data.")?
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{Project, scenes::Scenes, sprites::Sprites, textures::Textures};
    use image::{Rgba, RgbaImage};
    use std::fs;

    #[test]
    fn texture_pins_preserve_the_native_file_and_freeze_edits()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let project = Project {
            root: temp.path().into(),
            ..Project::locate()
        };
        let key = "2x1-0123456789abcdef";
        let native = project
            .root
            .join(format!("originals/faithful-party-01/{key}.png"));
        let installed = project.root.join(format!(
            "editions/revamp/upscaled/revamp-party-01/{key}.png"
        ));
        for path in [&native, &installed] {
            fs::create_dir_all(path.parent().unwrap())?;
        }
        fs::write(
            project.root.join("originals/textures.json"),
            serde_json::to_vec(&serde_json::json!([
                {"id":key,"width":2,"height":1,"pack":"faithful-party-01"}
            ]))?,
        )?;
        RgbaImage::from_pixel(2, 1, Rgba([40, 90, 120, 255])).save(&native)?;
        RgbaImage::from_pixel(8, 4, Rgba([20, 65, 95, 255])).save(&installed)?;
        let mut editor = Textures::new(&project);
        let source = editor.pin(&project, Side::A)?;
        assert!(matches!(source.original,Some(Source::File(ref path)) if path==&native));
        assert!(source.modern.is_none() && source.draws.is_empty());
        let clean = editor.pin(&project, Side::B)?;
        assert_eq!(clean.draws, [(key.to_string(), "revamp".to_string())]);
        let edit = project.root.join("edit.png");
        RgbaImage::from_pixel(8, 4, Rgba([80, 20, 10, 255])).save(&edit)?;
        editor.import_result(&edit)?;
        let changed = editor.pin(&project, Side::B)?;
        assert!(changed.draws.is_empty() && editor.dirty());
        assert_ne!(clean.id, changed.id);
        assert_eq!(changed.id, editor.pin(&project, Side::B)?.id);
        for (pin, red) in [(&clean, 20), (&changed, 80)] {
            let Some(Source::Bytes(_, bytes)) = &pin.modern else {
                panic!("missing frozen PNG")
            };
            assert_eq!(image::load_from_memory(bytes)?.to_rgba8()[(0, 0)][0], red);
        }
        Ok(())
    }

    #[test]
    fn prepared_scene_and_sprite_pairs_resolve_to_real_files() -> Result<(), String> {
        let Some(root) = std::env::var_os("BOF3_COMPARE_TEST_ROOT") else {
            return Ok(());
        };
        let project = Project {
            root: root.into(),
            ..Project::locate()
        };
        let scenes = Scenes::new(&project);
        let sprites = Sprites::new(&project);
        for pair in [
            [
                scenes.pin(&project, Side::A)?,
                scenes.pin(&project, Side::B)?,
            ],
            [sprites.pin(Side::A)?, sprites.pin(Side::B)?],
        ] {
            assert_ne!(pair[0].id, pair[1].id);
            assert!(pair[0].modern.is_none() && pair[1].modern.is_some());
            assert!(
                pair[0]
                    .original
                    .as_ref()
                    .unwrap()
                    .same(pair[1].original.as_ref().unwrap())
            );
            for pin in pair {
                for source in [pin.original, pin.modern].into_iter().flatten() {
                    let Source::File(path) = source else {
                        panic!("expected a prepared image")
                    };
                    assert!(path.is_file(), "{}", path.display());
                    let (w, h) = image::image_dimensions(path).map_err(|e| e.to_string())?;
                    assert!(w > 0 && h > 0);
                }
            }
        }
        Ok(())
    }
}
