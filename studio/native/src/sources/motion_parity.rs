//! Optional disc-to-studio parity check. Compare decoded indices and CLUTs,
//! since encoder versions can write different but equivalent PNG streams.
use super::super::{Form, catalog, readers, tests::retail};
use crate::{Project, archive};
use psx_formats::gfx::png::{self, Picture};
use serde_json::Value;
use std::path::Path;

#[derive(Default)]
struct Counts {
    sheets: usize,
    steps: usize,
    pixels: u64,
}

fn verify(root: &Path, file: &str, counts: &mut Counts) -> Result<(), String> {
    let mut doc = retail(root, file, None)?;
    let folder = catalog::folder(file);
    let bank = format!("{folder}_{}", doc.stem()).to_ascii_lowercase();
    let prepared = root.join("work/t2-prepared/sprites").join(&bank);
    for slot in 0..doc.formats.len() {
        if !matches!(
            doc.formats[slot],
            bof3_formats::Format::CharacterSprites | bof3_formats::Format::CharacterSpritesLz77
        ) {
            continue;
        }
        doc.select(slot, None)?;
        for form in doc.options.clone() {
            let Form::Sheet(section, 0) = form else {
                continue;
            };
            if form != doc.form {
                doc.display(form);
            }
            let preview = doc.preview.as_ref().map_err(Clone::clone)?;
            let motion = preview.motion.as_ref().ok_or("Missing motion")?;
            let read = |ext: &str| {
                std::fs::read(prepared.join(format!("s{section}.{ext}"))).map_err(|e| e.to_string())
            };
            let Picture::Indexed(expected) = png::read(&read("png")?).map_err(|e| e.to_string())?
            else {
                return Err("Expected indexed art".into());
            };
            if expected != motion.current {
                return Err(format!(
                    "{bank} s{section} has different palette or indexed art"
                ));
            }
            let expected: Value = serde_json::from_slice(&read("json")?).unwrap();
            let actual: Value =
                serde_json::from_slice(preview.companion.as_ref().unwrap()).unwrap();
            for pointer in [
                "/frames",
                "/meta/frameTags",
                "/meta/bof3/origin",
                "/meta/bof3/animations",
            ] {
                if expected.pointer(pointer) != actual.pointer(pointer) {
                    return Err(format!("{bank} s{section} differs at {pointer}"));
                }
            }
            counts.sheets += 1;
            counts.steps += motion.frames.len();
            counts.pixels += motion.current.indices.len() as u64;
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires the extracted US disc and original prepared party sheets"]
fn every_disc_sprite_matches_the_prepared_indices_palettes_and_timeline() -> Result<(), String> {
    let root = &Project::locate().root;
    let files: Vec<_> = archive::files(root)?
        .into_iter()
        .filter(|f| {
            f.path.ends_with(".EMI")
                && readers::uses_executable(&f.path)
                && crate::field::area_number(&f.path).is_none()
        })
        .collect();
    // Bound the number of large index buffers held concurrently.
    let lanes = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let files = &files;
    let totals = std::thread::scope(|scope| {
        let jobs: Vec<_> = (0..lanes)
            .map(|start| {
                scope.spawn(move || {
                    let mut counts = Counts::default();
                    for file in files.iter().skip(start).step_by(lanes) {
                        verify(root, &file.path, &mut counts)
                            .map_err(|e| format!("{} · {e}", file.path))?;
                    }
                    Ok::<_, String>(counts)
                })
            })
            .collect();
        let mut total = Counts::default();
        for job in jobs {
            let counts = job.join().unwrap()?;
            total.sheets += counts.sheets;
            total.steps += counts.steps;
            total.pixels += counts.pixels;
        }
        Ok::<_, String>(total)
    })?;
    println!(
        "{} matched sheets, {} animation steps, {} indexed pixels",
        totals.sheets, totals.steps, totals.pixels
    );
    assert_eq!((totals.sheets, totals.steps), (273, 52376));
    Ok(())
}
