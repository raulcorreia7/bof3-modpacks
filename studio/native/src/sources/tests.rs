use super::*;

#[test]
fn routes_validate_slots_and_accept_escaped_separators() {
    let target = Target::parse("entry=12&file=BIN%2fWORLD00%2FAREA024.EMI").unwrap();
    assert_eq!(target.path, "BIN/WORLD00/AREA024.EMI");
    assert_eq!(target.entry, Some(12));
    assert!(Target::parse("entry=invalid&file=BIN/WORLD00/AREA024.EMI").is_err());
    assert!(Target::parse("entry=1").is_err());
}

use crate::archive::{self, File};
use bof3_formats::Format;
use std::path::Path;

fn index() -> Catalog {
    Catalog::new(
        [
            "BIN/BATTLE/BATL_DRA.EMI",
            "BIN/WORLD00/AREA024.EMI",
            "BIN/WORLD00/AREA035.EMI",
            "BIN/WORLD04/AREA190.EMI",
        ]
        .map(|path| File {
            path: path.to_string(),
            bytes: 2048,
        })
        .to_vec(),
    )
    .unwrap()
}

#[test]
fn folders_search_and_edited_filter_follow_file_ids() {
    let mut list = index();
    list.filter(|_| false);
    assert_eq!(list.filtered, 4);
    assert_eq!(list.rows.len(), 3);
    list.search = "024 areas".into();
    list.filter(|_| false);
    assert_eq!(list.first(), Some(1));
    list.edited_only = true;
    list.filter(|i| i == 2);
    assert_eq!(list.filtered, 0);
    list.search.clear();
    list.filter(|i| i == 2);
    assert_eq!(list.first(), Some(2));
    assert_eq!(list.find("../SYSTEM.CNF"), None);
    assert_eq!(list.find("bin/world00/area035.emi"), Some(2));
}

fn synthetic() -> Document {
    use bof3_emi::{Payload, TYPE_VRAM, pack_payloads};
    let entries = [
        Payload {
            file_type: TYPE_VRAM,
            ram_ptr: 1 << 8,
            bytes: &[0; 2048],
        },
        Payload {
            file_type: 0,
            ram_ptr: 0x8003_3800,
            bytes: &[0x11; 32],
        },
    ];
    let bytes = pack_payloads(1, &entries).unwrap();
    Document::open(
        Archive::parse("BIN/ETC/TEST.EMI", bytes).unwrap(),
        Draft::default(),
        None,
        None,
    )
    .unwrap()
}

#[test]
fn replacement_isolated_from_original_undo_redo_and_reopened_pack() {
    let mut doc = synthetic();
    assert_eq!(doc.form, Form::Words);
    let unchanged = doc.preview.as_ref().unwrap().bytes.clone();
    assert!(!doc.replace(unchanged).unwrap());
    assert!(doc.replace(b"not a PNG".to_vec()).is_err());
    let pixels = vec![255; 32 * 32 * 4];
    let png = psx_formats::gfx::png::rgba_png(32, 32, &pixels);
    assert!(doc.replace(png).unwrap());
    assert_eq!(doc.source.raw(0).unwrap(), [0; 2048]);
    assert!(doc.draft.dirty());
    let pack = doc.rebuild(true).unwrap();
    doc.draft.saved();
    assert!(!doc.draft.dirty());
    doc.draft.step(false);
    assert!(doc.draft.dirty());
    assert_eq!(doc.payload(0).unwrap(), [0; 2048]);
    doc.draft.step(true);
    assert!(!doc.draft.dirty());
    let mut opened = synthetic();
    assert!(opened.merge(pack, true).unwrap());
    assert_eq!(doc.payload(0), opened.payload(0));
    assert_eq!(doc.payload(1), opened.payload(1));
    assert!(doc.restore().unwrap());
    assert_eq!(doc.rebuild(false).unwrap(), doc.source.bytes());
}

#[test]
fn invalid_json_or_wrong_image_dimensions_do_not_change_either_slot() {
    let mut doc = synthetic();
    doc.select(1, Some(Form::Palette)).unwrap();
    assert!(doc.replace(b"{}".to_vec()).is_err());
    doc.display(Form::Swatch);
    let png = psx_formats::gfx::png::rgba_png(1, 1, &[1, 2, 3, 255]);
    assert!(doc.replace(png).is_err());
    assert_eq!(doc.draft.len(), 0);
    assert!(!doc.draft.dirty());
    assert!(doc.select(9, None).is_err());
    assert_eq!(doc.slot, 1);
}

pub(super) fn retail(root: &Path, path: &str, slot: Option<usize>) -> Result<Document, String> {
    let source = Archive::parse(path, archive::read(root, path)?)?;
    let sizes = if readers::uses_executable(path) {
        Some(
            bof3_formats::sprite::SpriteSizes::from_executable(&archive::read(root, readers::EXE)?)
                .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };
    Document::open(source, Draft::default(), slot, sizes)
}

#[test]
#[ignore = "requires an indexed, extracted US disc"]
fn all_archive_slots_have_accessible_bytes_and_previews() -> Result<(), String> {
    let root = Project::locate().root;
    let files = archive::files(&root)?;
    let (mut count, mut slots, mut pictures, mut waves, mut midi) = (0, 0, 0, 0, 0);
    let mut failures = Vec::new();
    let mut sheets = 0;
    let mut views = std::collections::BTreeSet::new();
    for file in files.iter().filter(|f| f.path.ends_with(".EMI")) {
        let mut doc = retail(&root, &file.path, None)?;
        count += 1;
        for i in 0..doc.formats.len() {
            slots += 1;
            doc.select(i, None)?;
            if let Err(e) = &doc.preview {
                failures.push(format!("{} #{i} {:?} {e}", file.path, doc.form));
            }
            for f in &doc.options {
                match f {
                    Form::Sheet(s, _) => {
                        sheets += 1;
                        let folder = catalog::folder(&file.path);
                        let sheet = format!("{folder}_{}-s{s}", doc.stem()).to_lowercase();
                        views.insert(sheet);
                    }
                    Form::Wave(_) => waves += 1,
                    Form::Midi(_) => midi += 1,
                    Form::Indexed(_) => pictures += 1,
                    _ => {}
                }
            }
            if doc.formats[i] == Format::AreaMapBundle {
                let mesh = doc.render(Form::Mesh)?;
                assert_eq!(&mesh.bytes[..4], b"glTF");
            }
            doc.display(Form::Decoded);
            let bytes = doc.source.decoded(i)?;
            assert_eq!(doc.preview.as_ref().map_err(Clone::clone)?.bytes, bytes);
        }
    }
    println!(
        "{count} archives, {slots} entries, {pictures} indexed views, {waves} waves, {midi} MIDI. {} failed previews",
        failures.len()
    );
    for e in failures.iter().take(10) {
        println!("{e}");
    }
    println!("{sheets} sprite renderings · {} sheets", views.len());
    let enemy_path = root.join("enemy-sources.json");
    let frame_index = root.join("frames/index.json");
    if enemy_path.is_file() && frame_index.is_file() {
        let areas = links::parse(&std::fs::read(enemy_path).map_err(|e| e.to_string())?)?;
        for (path, cast) in &areas {
            assert!(files.iter().any(|f| &f.path == path));
            views.extend(cast.sheets.iter().map(|(id, _)| id.clone()));
        }
        let frames: Vec<serde_json::Value> =
            serde_json::from_slice(&std::fs::read(frame_index).unwrap()).unwrap();
        let all: std::collections::BTreeSet<_> = frames
            .into_iter()
            .map(|row| row["folder"].as_str().unwrap().to_string())
            .collect();
        println!(
            "{} areas with actors · {} distinct game and encounter sprite sheets",
            areas.len(),
            views.len()
        );
        assert_eq!(views, all);
    }
    assert!(failures.is_empty());
    assert_eq!((count, slots), (880, 6344));
    Ok(())
}

#[test]
fn compare_pins_freeze_the_disc_and_draft_separately() {
    use crate::compare::{Side, Source};
    let mut doc = synthetic();
    let disc = doc.pin(Side::A).unwrap();
    let png = psx_formats::gfx::png::rgba_png(32, 32, &[255; 32 * 32 * 4]);
    doc.replace(png).unwrap();
    let current = doc.pin(Side::B).unwrap();
    assert_eq!(doc.pin(Side::A).unwrap().id, disc.id);
    assert_ne!(current.id, disc.id);
    let Some(Source::Bytes(_, stored)) = current.original else {
        panic!()
    };
    assert_eq!(&*stored, doc.source.raw(0).unwrap());
    let Some(Source::Bytes(_, work)) = current.modern else {
        panic!()
    };
    doc.restore().unwrap();
    assert_ne!(&*work, doc.preview.unwrap().bytes);
}

#[test]
#[ignore = "requires an indexed, extracted US disc"]
fn retail_repaint_and_timing_rebuild_the_same_sprite_slot() -> Result<(), String> {
    use bof3_formats::sprite;
    use psx_formats::gfx::png::{self, Picture};
    let root = Project::locate().root;
    let path = "BIN/PLCHAR/PL012.EMI";
    let mut doc = retail(&root, path, Some(3))?;
    let timing = Form::Timing(2, 0);
    let sheet = Form::Sheet(2, 0);
    assert!(doc.options.contains(&sheet), "{:?}", doc.options);
    doc.display(timing);
    let bytes = &doc.preview.as_ref().map_err(Clone::clone)?.bytes;
    assert_eq!(sprite::image_name(bytes).unwrap(), sheet.filename(&doc));
    let mut edit: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    let duration = &mut edit["frames"][0]["duration"];
    let ms = if *duration == sprite::duration_ms(4) {
        sprite::duration_ms(3)
    } else {
        sprite::duration_ms(4)
    };
    *duration = ms.into();
    let mut invalid = edit.clone();
    invalid["meta"]["bof3"]["origin"]["x"] = 777.into();
    assert!(doc.replace(serde_json::to_vec(&invalid).unwrap()).is_err());
    assert!(doc.replace(serde_json::to_vec(&edit).unwrap())?);
    doc.display(sheet);
    let Picture::Indexed(mut png) =
        png::read(&doc.preview.as_ref().map_err(Clone::clone)?.bytes).unwrap()
    else {
        panic!()
    };
    let i = png.indices.iter().position(|v| *v > 0 && *v < 32).unwrap();
    let index = if png.indices[i] == 1 { 2 } else { 1 };
    png.indices[i] = index;
    assert!(doc.replace(png::indexed_png(
        png.width,
        png.height,
        8,
        &png.colors,
        &png.indices
    ))?);
    let mut restored = retail(&root, path, Some(3))?;
    assert!(restored.merge(doc.rebuild(false)?, false)?);
    assert_eq!(restored.draft.len(), 1);
    assert_eq!(restored.payload(3)?, doc.payload(3)?);
    let preview = restored.render(sheet)?;
    let Picture::Indexed(png) = png::read(&preview.bytes).unwrap() else {
        panic!()
    };
    assert_eq!(png.indices[i], index);
    let after: serde_json::Value = serde_json::from_slice(&preview.companion.unwrap()).unwrap();
    assert_eq!(after["frames"][0]["duration"], ms);
    Ok(())
}

#[test]
#[ignore = "requires an indexed, extracted US disc"]
fn retail_area_single_cell_edit_roundtrips_as_an_enhanced_pack() -> Result<(), String> {
    let root = Project::locate().root;
    let path = "BIN/WORLD00/AREA024.EMI";
    let mut doc = retail(&root, path, Some(13))?;
    assert_eq!(doc.form, Form::Layout);
    let mut edit: serde_json::Value =
        serde_json::from_slice(&doc.preview.as_ref().map_err(Clone::clone)?.bytes).unwrap();
    let cell = &mut edit["byte_codes"][0][0];
    *cell = if *cell == 0 { 16 } else { 0 }.into();
    assert!(doc.replace(serde_json::to_vec(&edit).unwrap())?);
    let before = doc.source.decoded(13)?;
    let after = doc.payload(13)?;
    assert_eq!(before.len(), after.len());
    assert_eq!(before.iter().zip(after).filter(|(l, r)| l != r).count(), 1);
    let mut reopened = retail(&root, path, Some(13))?;
    assert!(reopened.merge(doc.rebuild(true)?, true)?);
    assert_eq!(reopened.payload(13)?, after);
    assert_eq!(reopened.draft.len(), 1);
    Ok(())
}

#[test]
#[ignore = "requires an indexed, extracted US disc"]
fn retail_wave_and_midi_edits_keep_sample_flags_and_reopen_together() -> Result<(), String> {
    use psx_formats::{adpcm::BLOCK_BYTES, sep::Package};
    let root = Project::locate().root;
    let path = "BIN/BGM/BGM000.EMI";
    let mut doc = retail(&root, path, Some(2))?;
    assert!(matches!(doc.form, Form::Wave(_)));
    let mut pcm = doc.preview.as_ref().map_err(Clone::clone)?.pcm.clone();
    for x in &mut pcm {
        *x /= 2;
    }
    assert!(doc.replace(bof3_formats::vab::vag::pcm_wav(&pcm).unwrap())?);
    assert_eq!(doc.source.decoded(2)?.len(), doc.payload(2)?.len());
    assert!(
        doc.source
            .decoded(2)?
            .as_chunks::<BLOCK_BYTES>()
            .0
            .iter()
            .zip(doc.payload(2)?.as_chunks::<BLOCK_BYTES>().0)
            .all(|(a, b)| a[1] == b[1])
    );
    doc.select(1, Some(Form::Midi(0)))?;
    let mut package = Package::parse(doc.payload(1)?).unwrap();
    let tempo = &mut package.sequences[0].tempo_us;
    *tempo = if *tempo == 500000 { 600000 } else { 500000 };
    assert!(doc.replace(package.to_midi(0).unwrap())?);
    let mut reopened = retail(&root, path, Some(2))?;
    assert!(reopened.merge(doc.rebuild(true)?, true)?);
    assert_eq!(reopened.payload(1)?, doc.payload(1)?);
    assert_eq!(reopened.payload(2)?, doc.payload(2)?);
    assert_eq!(reopened.draft.len(), 2);
    Ok(())
}

#[test]
#[ignore = "requires an indexed, extracted US disc and prepared music"]
fn music_links_match_prepared_cues() -> Result<(), String> {
    use std::collections::BTreeSet;
    let root = Project::locate().root;
    let path = crate::storage::catalog(root.join("music/tracks.json"));
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let list: Vec<serde_json::Value> =
        serde_json::from_slice(crate::storage::json_body(&data, b"const musicCues=")).unwrap();
    let expected: BTreeSet<_> = list
        .iter()
        .map(|v| v["id"].as_str().unwrap().to_string())
        .collect();
    let mut ids = BTreeSet::new();
    for file in archive::files(&root)?
        .into_iter()
        .filter(|f| f.path.ends_with(".EMI"))
    {
        let source = Archive::parse(&file.path, archive::read(&root, &file.path)?)?;
        let Some(slot) = source
            .entries()
            .iter()
            .position(|e| e.file_type == bof3_emi::TYPE_SEP)
        else {
            continue;
        };
        let doc = Document::open(source, Draft::default(), Some(slot), None)?;
        for form in &doc.options {
            if let Form::Midi(_) = form
                && let Some(id) = doc.render(*form)?.cue
            {
                ids.insert(id);
            }
        }
    }
    let unmatched = ids.symmetric_difference(&expected).collect::<Vec<_>>();
    println!(
        "{} musical slots, unmatched {} {:?}",
        ids.len(),
        unmatched.len(),
        unmatched.iter().take(6).collect::<Vec<_>>()
    );
    assert!(unmatched.is_empty());
    Ok(())
}

#[test]
#[ignore = "requires an indexed, extracted US disc"]
fn sprite_bundle_preserves_frame_selection_and_paired_metadata() -> Result<(), String> {
    use crate::sprites::playback::Control;
    use std::io::{Cursor, Read};
    let root = Project::locate().root;
    let mut doc = retail(&root, "BIN/PLCHAR/PL012.EMI", Some(3))?;
    doc.display(Form::Sheet(2, 0));
    let preview = doc.preview.as_mut().unwrap();
    let motion = preview.motion.as_mut().unwrap();
    let tag = motion.selected;
    let end = motion.tags[tag].to;
    motion.control(Control::Seek(end));
    let frame = motion.pictures()[1].signature();
    let png = preview.bytes.clone();
    let (name, bundle) = doc.sprite_bundle()?;
    assert_eq!(name, "PL012-03-s2-p0.zip");
    doc.change_view(Form::Timing(2, 0));
    let timing = doc.preview.as_ref().unwrap();
    assert!(timing.pictures().is_none());
    assert!(!timing.lines.is_empty());
    assert_eq!(bundle, doc.sprite_bundle()?.1);
    let mut zip = zip::ZipArchive::new(Cursor::new(bundle)).unwrap();
    for (name, expected) in [
        ("PL012-03-s2-p0.json", &timing.bytes),
        ("PL012-03-s2-p0.png", &png),
    ] {
        let mut bytes = Vec::new();
        zip.by_name(name).unwrap().read_to_end(&mut bytes).unwrap();
        assert_eq!(&bytes, expected);
    }
    doc.change_view(Form::Sheet(2, 0));
    assert_eq!(
        doc.preview.as_ref().unwrap().pictures().unwrap()[1].signature(),
        frame
    );
    doc.refresh();
    assert_eq!(doc.preview.unwrap().motion.unwrap().clock.frame, end);
    Ok(())
}

#[test]
#[ignore = "requires an indexed, extracted US disc"]
fn retail_glb_height_edit_preserves_grid_and_reopens() -> Result<(), String> {
    use bof3_formats::map::terrain;
    let root = Project::locate().root;
    let path = "BIN/WORLD00/AREA024.EMI";
    let mut doc = retail(&root, path, Some(13))?;
    doc.display(Form::Mesh);
    let mut mesh = terrain::mesh_from_payload(doc.payload(13)?).unwrap();
    mesh.positions[0][0] += 1;
    assert!(
        doc.replace(terrain::glb_of_mesh(&mesh, doc.stem()).unwrap())
            .is_err()
    );
    mesh.positions[0][0] -= 1;
    let y = &mut mesh.positions[0][1];
    *y = if *y == 0 { terrain::HEIGHT_SCALE } else { 0 };
    assert!(doc.replace(terrain::glb_of_mesh(&mesh, doc.stem()).unwrap())?);
    let mut reopened = retail(&root, path, Some(13))?;
    reopened.merge(doc.rebuild(true)?, true)?;
    assert_eq!(
        terrain::mesh_from_payload(reopened.payload(13)?).unwrap(),
        mesh
    );
    Ok(())
}
