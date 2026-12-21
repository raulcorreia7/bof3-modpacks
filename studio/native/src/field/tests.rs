use super::*;

#[test]
fn route_is_lazy_and_cannot_address_an_arbitrary_path() {
    let mut field = Field::default();
    field.route("other=value&area=024");
    assert_eq!(field.target, Some(24));
    assert!(field.disc.is_none() && field.index.is_none());
    field.route("area=../../etc");
    assert!(field.error);
    assert_eq!(field.target, Some(24));
    for query in [
        "area=024&actor=foo",
        "area=024&clip=1",
        "area=024&scene=2&clip=-1",
    ] {
        field.route(query);
        assert!(field.error);
    }
    field.route("area=024&actor=3&clip=2");
    assert!(matches!(
        field.site,
        Some(Site::Motion(Pane::Actor, 3, Some(2)))
    ));
    field.route("area=area014");
    assert_eq!(field.target, Some(14));
    assert!(!field.error);
}

#[test]
#[ignore = "Set BOF3_TREE to an extracted USA disc"]
fn follow_exit_restore_archives_and_inspect_conditions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let disc = Arc::new(Disc::read(root).unwrap());
    let mut field = Field {
        root: root.into(),
        disc: Some(disc.clone()),
        ..Field::default()
    };
    field.install(disc.load(root, 14).unwrap());
    field.route("area=014&exit=0");
    let doc = field.loaded.as_ref().unwrap();
    assert!(matches!(field.pane, Pane::Exit));
    assert_eq!(doc.area.column_row(field.cell), (28, 2));
    let target = doc.area.exit_table().unwrap().original(4).unwrap();
    let (index, row) = field.selected_exit(&doc.area).unwrap();
    assert_eq!(index, 0);
    assert_eq!(row.destinations[0].area, 17);
    assert!(row.holds(29, 2));
    assert!(!row.holds(30, 2));
    let input = doc.archive.bytes().to_vec();
    field.edit(Edit::Exit(index, 4));
    let doc = field.loaded.as_ref().unwrap();
    assert_eq!(
        field.selected_exit(&doc.area).unwrap().1.destinations[0],
        target
    );
    let (name, pack) = doc.export(Output::Pack, field.layers).unwrap();
    let (_, bytes) = doc.export(Output::Emi, field.layers).unwrap();
    assert_eq!(input.len(), bytes.len());
    assert_eq!(input.iter().zip(&bytes).filter(|(a, b)| a != b).count(), 6);
    field.undo(false);
    assert!(!field.dirty());
    field.undo(true);
    assert!(field.dirty());
    field.install(disc.load(root, 7).unwrap());
    field.route("area=007&x2=76&y2=49");
    let doc = field.loaded.as_ref().unwrap();
    assert_eq!(doc.area.column_row(field.cell), (38, 24));
    assert!(matches!(field.pane, Pane::Cell));
    field.route("area=014&exit=0");
    let doc = field.loaded.as_ref().unwrap();
    assert_eq!(doc.id, 14);
    assert_eq!(doc.export(Output::Emi, field.layers).unwrap().1, bytes);
    let mut fresh = disc.load(root, 14).unwrap();
    fresh.import(&disc, &name, pack).unwrap();
    assert_eq!(fresh.export(Output::Emi, field.layers).unwrap().1, bytes);
    assert_eq!(
        fresh.area.exit_table().unwrap().rows[0].destinations[0],
        target
    );

    field.install(disc.load(root, 3).unwrap());
    field.route("area=003&exit=7");
    let doc = field.loaded.as_ref().unwrap();
    let (index, row) = field.selected_exit(&doc.area).unwrap();
    assert!(row.conditional && !row.editable);
    assert_eq!(row.destinations.len(), 3);
    assert_eq!(row.destinations[0].condition, Some([2, 32]));
    assert_eq!(row.destinations[2].condition, None);
    field.edit(Edit::Exit(index, 0));
    assert!(field.error);
}

#[test]
#[ignore = "Set BOF3_TREE to an extracted USA disc"]
fn reverting_to_saved_baseline_clears_dirty() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut doc = Disc::read(root).unwrap().load(root, 24).unwrap();
    doc.saved();
    let code = doc.area.bundle.codes[0];
    let new_code = if code == 0xa7 { 0x51 } else { 0xa7 };
    doc.area.edit(Edit::Code(0, new_code)).unwrap();
    doc.compare();
    assert!(doc.dirty);
    doc.area.edit(Edit::Code(0, code)).unwrap();
    doc.compare();
    assert!(doc.area.changes().is_empty());
    assert!(!doc.dirty);
}

#[test]
#[ignore = "Set BOF3_TREE to an extracted USA disc"]
fn real_field_preserves_edits_across_areas_and_archives() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let disc = Arc::new(Disc::read(root).unwrap());
    assert_eq!(disc.areas.len(), 200);
    let id = 24;
    let original = crate::archive::read(root, &disc.areas[&id]).unwrap();
    let doc = disc.load(root, id).unwrap();
    let mut field = Field {
        root: root.into(),
        disc: Some(disc.clone()),
        ..Field::default()
    };
    field.install(doc);
    let cell = field.cell;
    let doc = field.loaded.as_ref().unwrap();
    let old_code = doc.area.bundle.codes[cell];
    let new_code = if old_code == 0xa7 { 0x51 } else { 0xa7 };
    let old_height = doc.area.bundle.cells[cell].heights[0];
    let new_height = old_height ^ 1;
    let battle = doc.area.battle_value(cell).unwrap() ^ 1;
    let rate = doc.area.encounter_block().unwrap().encounters[0].appearance_rate ^ 1;
    let actor = doc
        .area
        .actor_list()
        .iter()
        .enumerate()
        .find_map(|(i, a)| a.placement.facing.map(|v| (i, v ^ 1)));
    let (w, h) = (doc.area.width(), doc.area.height());
    assert!(doc.area.textured > 0);
    assert_eq!(doc.export(Output::Emi, field.layers).unwrap().1, original);
    for edit in [
        Edit::Code(cell, new_code),
        Edit::Corner(cell, 0, new_height),
        Edit::Battle(cell, battle),
        Edit::Encounter(0, 8, rate),
    ] {
        field.edit(edit);
        assert!(!field.error, "{}", field.message);
    }
    if let Some((i, v)) = actor {
        field.edit(Edit::ActorFacing(i, v));
        assert!(!field.error, "{}", field.message);
    }
    assert!(field.dirty());
    field.install(disc.load(root, 14).unwrap());
    assert!(field.dirty());
    field.route("area=024");
    let doc = field.loaded.as_mut().unwrap();
    assert_eq!(doc.id, id);
    let (_, png) = doc.export(Output::Png, field.layers).unwrap();
    let pic = image::load_from_memory(&png).unwrap();
    assert_eq!(
        (pic.width(), pic.height()),
        (w as u32 * model::CELL_PIXELS, h as u32 * model::CELL_PIXELS)
    );
    let (_, mesh) = doc.export(Output::Glb, field.layers).unwrap();
    assert!(mesh.starts_with(b"glTF"));

    let (name, pk4) = doc.export(Output::Pack, field.layers).unwrap();
    assert!(pk4.starts_with(b"PK"));
    let (_, bytes) = doc.export(Output::Emi, field.layers).unwrap();
    assert_ne!(bytes, original);
    doc.saved();
    let pin = field.pin(&Project::locate()).unwrap();
    assert_eq!(pin.label, "Area 024 · Edited");
    assert!(
        matches!(pin.original, Some(crate::compare::Source::Bytes(_, data)) if data.as_ref() == original.as_slice())
    );
    assert!(
        matches!(pin.modern, Some(crate::compare::Source::Bytes(_, data)) if data.as_ref() == bytes.as_slice())
    );
    assert!(!field.dirty());
    field.undo(false);
    assert!(field.dirty());
    field.undo(true);
    assert!(!field.dirty());
    let mut reloaded = disc.load(root, id).unwrap();
    reloaded.import(&disc, &name, pk4).unwrap();
    assert_eq!(reloaded.area.bundle.codes[cell], new_code);
    assert_eq!(reloaded.area.battle_value(cell), Some(battle));
    assert_eq!(
        reloaded.area.encounter_block().unwrap().encounters[0].appearance_rate,
        rate
    );
    assert_eq!(reloaded.export(Output::Emi, field.layers).unwrap().1, bytes);
    reloaded.area.edit(Edit::Code(cell, old_code)).unwrap();
    let second = reloaded.export(Output::Pack, field.layers).unwrap().1;
    reloaded.import(&disc, &name, second).unwrap();
    assert_eq!(reloaded.area.bundle.codes[cell], old_code);
    assert_eq!(reloaded.area.bundle.cells[cell].heights[0], new_height);
    assert_eq!(reloaded.area.battle_value(cell), Some(battle));
    let mut fresh = disc.load(root, id).unwrap();
    fresh.import(&disc, "AREA024.EMI", bytes).unwrap();
    assert_eq!(fresh.area.bundle.codes[cell], new_code);
    let mut fresh = disc.load(root, id).unwrap();
    fresh.import(&disc, "AREA024.glb", mesh).unwrap();
    assert_eq!(fresh.area.bundle.cells[cell].heights[0], new_height);
    assert_eq!(
        crate::archive::read(root, &disc.areas[&id]).unwrap(),
        original
    );
}

#[test]
#[ignore = "Set BOF3_TREE to an extracted USA disc"]
fn all_field_motions() -> Result<(), String> {
    use sha2::{Digest, Sha256};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let disc = Disc::read(root)?;
    let (mut scenes, mut clips, mut steps, mut pixels, mut spills) = (0, 0, 0, 0, 0);
    let mut total = Sha256::new();
    for id in disc.areas.keys().copied() {
        let mut area = disc.load(root, id)?.area;
        for (i, scene) in area.scenes.clone().into_iter().enumerate() {
            scenes += 1;
            for k in 0..area.scripts(scene)?.records.len() {
                let clip = area
                    .motion(scene, k, Default::default())
                    .map_err(|e| format!("{id}/{i}/{k} · {e}"))?;
                let b = clip.bounds;
                let mut sig = Sha256::new();
                for n in [
                    b.left,
                    b.top,
                    b.width() as i32,
                    b.height() as i32,
                    clip.frames.len() as i32,
                    clip.loop_from as i32,
                ] {
                    sig.update(n.to_le_bytes());
                }
                for (j, p) in clip.frames.iter().enumerate() {
                    sig.update(clip.duration(j).to_le_bytes());
                    p.with_rgba(|_, _, rgba| sig.update(rgba)).unwrap();
                }
                total.update(sig.finalize());
                assert_eq!((clip.outside, clip.uncolored), (0, 0));
                if clip.spill > 0 {
                    let raw = area.motion(
                        scene,
                        k,
                        model::motion::Preview {
                            vram: true,
                            ..Default::default()
                        },
                    )?;
                    assert!(
                        raw.frames
                            .iter()
                            .zip(&clip.frames)
                            .any(|(a, b)| a.rgba() != b.rgba())
                    );
                    spills += 1;
                }
                clips += 1;
                steps += clip.frames.len();
                pixels += b.width() * b.height() * clip.frames.len();
            }
        }
    }
    assert_eq!(
        (scenes, clips, steps, pixels, spills),
        (2694, 16045, 80034, 335908055, 9)
    );
    // Independent T1 rasterizer, in area / scene / distinct record order.
    assert_eq!(
        format!("{:x}", total.finalize()),
        "75a95b8315c589765a5b6e72d12f8362949ec189fe75b7083c8c6dedae9b298c"
    );
    Ok(())
}
