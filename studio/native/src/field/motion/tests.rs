use super::super::{Disc, Output};
use super::*;
use std::io::{Cursor, Read};
use std::sync::Arc;

#[test]
#[ignore = "Set BOF3_TREE to an extracted USA disc"]
fn pose_timing_pack_source_wipe_and_undo_follow_the_same_record() -> Result<(), String> {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let disc = Arc::new(Disc::read(root)?);
    let mut f = Field {
        root: root.into(),
        disc: Some(disc.clone()),
        ..Field::default()
    };
    f.install(disc.load(root, 90)?);
    f.route("area=090&scene=2&clip=0");
    let mut tx = Tx::default();
    f.motion.expanded = true;
    assert!(f.poll_motion(&mut tx));
    f.motion.control(Control::Seek(4));
    let (selection, p) = f.current_motion()?;
    let at = f.step_at(selection, p);
    let before = p.clip.frames[4].rgba();
    let raw = f.pin_motion()?;
    let mut step = p.clip.steps[4];
    assert_eq!(step.frame, 4);
    step.frame = 0;
    f.edit(crate::field::Edit::Motion(at, step));
    assert!(f.dirty());
    assert!(f.poll_motion(&mut tx));
    let (_, p) = f.current_motion()?;
    assert_eq!(p.clock.frame, 4);
    assert_ne!(before, p.clip.frames[4].rgba());
    assert_eq!(
        before,
        f.motion.original.as_ref().unwrap().as_ref().unwrap().frames[4].rgba()
    );
    let current = f.pin_motion()?;
    assert_ne!(current.id, raw.id);
    let doc = f.loaded.as_ref().unwrap();
    let (name, bytes) = doc.export(Output::Pack, f.layers)?;
    let edits = doc.archive.pack_entries(&bytes)?;
    assert_eq!(edits.len(), 1);
    let (slot, changed) = &edits[0];
    assert_eq!(doc.archive.slot_at(crate::archive::SCRIPTS)?, *slot);
    let original = doc.archive.raw(*slot)?;
    assert_eq!(
        original.iter().zip(changed).filter(|(a, b)| a != b).count(),
        1
    );
    let mut reopened = disc.load(root, 90)?;
    reopened.import(&disc, &name, bytes)?;
    assert_eq!(
        reopened
            .area
            .motion(selection.record, 0, Preview::default())?
            .frames[4]
            .rgba(),
        p.clip.frames[4].rgba()
    );
    assert_eq!(
        reopened.export(Output::Emi, f.layers)?,
        doc.export(Output::Emi, f.layers)?
    );
    let raw = doc.area.original_clip(selection.scene, 0)?;
    for _ in 0..2 {
        assert_eq!(
            reopened.area.source_motion(selection.scene, 0)?.frames[4].rgba(),
            before
        );
        assert_eq!(reopened.area.original_clip(selection.scene, 0)?, raw);
        let (name, bytes) = reopened.export(Output::Emi, f.layers)?;
        reopened.import(&disc, &name, bytes)?;
    }
    assert!(f.timing_edit(at, 128).is_err());
    f.edit(f.timing_edit(at, 256)?);
    f.poll_motion(&mut tx);
    let (_, p) = f.current_motion()?;
    assert_eq!(p.clip.duration(4), 8542);
    let (_, zip) = f.motion.bundle(90, selection, p)?;
    let mut bundle = zip::ZipArchive::new(Cursor::new(zip)).unwrap();
    assert_eq!(bundle.len(), 2);
    let mut png = Vec::new();
    bundle.by_index(0).unwrap().read_to_end(&mut png).unwrap();
    let mut json = Vec::new();
    bundle.by_index(1).unwrap().read_to_end(&mut json).unwrap();
    let metadata: serde_json::Value = serde_json::from_slice(&json).unwrap();
    assert_eq!(metadata["frames"][4]["duration"], 8542);
    assert_eq!(metadata["meta"]["bof3"]["animations"][0]["poses"][4], 0);
    let psx_formats::gfx::png::Picture::Indexed(sheet) = psx_formats::gfx::png::read(&png).unwrap()
    else {
        panic!("Expected an indexed PNG");
    };
    assert_eq!(sheet.colors, p.clip.colors);
    f.undo(false);
    f.undo(false);
    assert!(!f.dirty());
    f.poll_motion(&mut tx);
    assert_eq!(f.current_motion()?.1.clip.frames[4].rgba(), before);
    f.undo(true);
    f.poll_motion(&mut tx);
    assert!(f.dirty());
    assert_eq!(f.current_motion()?.1.clip.steps[4].frame, 0);
    f.motion.control(Control::Toggle);
    assert!(f.current_motion()?.1.clock.deadline.is_some());
    f.poll(false, &mut tx);
    assert!(f.current_motion()?.1.clock.deadline.is_none());
    Ok(())
}

#[test]
#[ignore = "Set BOF3_TREE to an extracted USA disc"]
fn import_timing_is_atomic_and_shares_an_elapsed_time_with_the_disc() -> Result<(), String> {
    use serde_json::json;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let disc = Arc::new(Disc::read(root)?);
    let mut f = Field {
        root: root.into(),
        disc: Some(disc.clone()),
        ..Field::default()
    };
    f.install(disc.load(root, 61)?);
    f.route("area=061&scene=0&clip=0");
    f.motion.expanded = true;
    let mut tx = Tx::default();
    f.poll_motion(&mut tx);
    let (selection, p) = f.current_motion()?;
    let data = f.motion.metadata(61, selection, p);
    let old = data.to_string();
    f.import_timing(old.as_bytes())?;
    assert!(!f.dirty());
    let mut edited = data.clone();
    edited["frames"][0]["duration"] = json!(834);
    edited["meta"]["bof3"]["animations"][0]["poses"][1] = json!(2);
    for (path, value) in [
        ("/frames/2/frame/x", json!(9999)),
        ("/meta/bof3/recordSha256", json!("old")),
        ("/meta/bof3/area", json!(62)),
        ("/meta/bof3/animations/0/poses/2", json!(255)),
        ("/meta/bof3/animations/0/steps/0", json!(3)),
        ("/meta/bof3/animations/0/ticks/0", json!(3)),
        ("/meta/frameTags/0/loopFrom", json!(1)),
        ("/frames/2/duration", json!(-1)),
    ] {
        let mut bad = edited.clone();
        *bad.pointer_mut(path).unwrap() = value;
        assert!(
            f.import_timing(bad.to_string().as_bytes()).is_err(),
            "{path}"
        );
        assert!(!f.dirty());
    }
    assert!(f.import_timing(&vec![0; 256 * 1024 + 1]).is_err());
    f.motion.control(Control::Toggle);
    assert!(f.import_timing(edited.to_string().as_bytes()).is_err());
    f.motion.control(Control::Seek(0));
    f.import("timing.json".into(), edited.to_string().into_bytes());
    assert!(f.dirty());
    f.poll_motion(&mut tx);
    let (_, p) = f.current_motion()?;
    assert_eq!(p.clip.steps[0].delay, 25);
    assert_eq!(p.clip.steps[1].frame, 2);
    assert!(f.import_timing(old.as_bytes()).is_err());
    f.motion.control(Control::Seek(1));
    f.poll_motion(&mut tx);
    let (_, p) = f.current_motion()?;
    assert_eq!((p.head.before, p.clock.frame), (1, 1));
    f.motion.by_time = true;
    f.poll_motion(&mut tx);
    let (_, p) = f.current_motion()?;
    assert_eq!((p.head.before, p.clock.frame), (2, 1));
    assert!(p.clock.deadline.is_none());
    f.undo(false);
    f.poll_motion(&mut tx);
    let (selection, p) = f.current_motion()?;
    assert_eq!(f.motion.metadata(61, selection, p), data);
    assert_eq!((p.head.before, p.clock.frame), (1, 1));
    assert!(!f.dirty());
    Ok(())
}

#[test]
#[ignore = "Requires Enhanced, Studio CLI, BOF3_TREE and an extracted USA disc"]
fn desktop_draft_replay_opens_the_real_legacy_control_without_saving() -> Result<(), String> {
    use crate::{Project, Studio, Tab, compare::Side};
    use std::time::{Duration, Instant};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let project = Project {
        root: root.into(),
        ..Project::locate()
    };
    let mut s = Studio::with_project(project, "field".into());
    let disc = Arc::new(Disc::read(root)?);
    let mut tx = Tx::default();
    s.field.disc = Some(disc.clone());
    s.field.install(disc.load(root, 61)?);
    s.field.route("area=061&scene=0&clip=0");
    s.field.poll_motion(&mut tx);
    let (selection, p) = s.field.current_motion()?;
    let at = s.field.step_at(selection, p);
    s.field.edit(s.field.timing_edit(at, 25)?);
    assert!(!s.home.available(Tab::Scenes));
    s.field.check(&s.project, false);
    assert!(s.field.checking.is_some(), "{}", s.field.message);
    let start = Instant::now();
    while !s.poll_field_check(&mut tx) {
        assert!(start.elapsed().as_secs() < 450);
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(s.field.dirty());
    assert!(s.current == Tab::Scenes, "{}", s.field.message);
    let raw = s.scenes.pin(&s.project, Side::A)?;
    let edit = s.scenes.pin(&s.project, Side::B)?;
    assert_ne!(raw.id, edit.id);
    let rows = std::fs::read(root.join("scenes/index.json")).unwrap();
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&rows).unwrap();
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row[2], 2920);
    let read = |slot: usize| {
        let path = row[slot].as_str().unwrap();
        image::open(root.join(path)).unwrap().to_rgb8()
    };
    let a = read(7);
    let b = read(8);
    assert_eq!(a.dimensions(), (320, 240));
    assert_eq!(b.dimensions(), a.dimensions());
    assert_eq!(
        a.pixels().zip(b.pixels()).filter(|(l, r)| l != r).count(),
        814
    );
    s.field.undo(false);
    assert!(!s.field.dirty());
    Ok(())
}
