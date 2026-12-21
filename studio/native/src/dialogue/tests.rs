use super::*;
use serde_json::json;

fn sample() -> Document {
    let source = json!({"version":1,"banks":[{"area":7,"file":"sample.json","entry":1,
        "bankBytes":126,"limit":128,
        "messages":[
            {"slot":0,"slots":[0,3],"text":"{BOX:06}One{NEWLINE}Two{END}","editable":true},
            {"slot":1,"slots":[1],"text":"{RAW:00}","editable":false},
            {"slot":2,"slots":[2],"text":"Short{END}","editable":true}
        ]},{"area":8,"bankBytes":24,"limit":64,"messages":[]}]});
    Document::open(source.to_string().as_bytes()).unwrap()
}

fn draft(slot: u16, value: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({"version":1,"changes":[{"area":7,"slot":slot,"text":value}]}))
        .unwrap()
}

fn bank_index() -> Vec<u8> {
    serde_json::to_vec(&json!({"version":1,"banks":[
        {"area":0,"bankBytes":24,"limit":64,"messages":[
            {"slot":5,"slots":[5],"text":"Zero{END}","editable":true}
        ]},
        {"area":7,"bankBytes":126,"limit":128,"messages":[
            {"slot":0,"slots":[0,3],"text":"{BOX:06}One{NEWLINE}Two{END}","editable":true},
            {"slot":1,"slots":[1],"text":"{RAW:00}","editable":false},
            {"slot":2,"slots":[2],"text":"Short{END}","editable":true}
        ]},
        {"area":8,"bankBytes":24,"limit":64,"messages":[]}
    ]}))
    .unwrap()
}

#[test]
fn shared_slots_and_locked_rows_are_searchable_but_have_one_owner() {
    let mut page = Dialogue {
        doc: Some(sample()),
        query: "#3".into(),
        ..Dialogue::default()
    };
    page.filter();
    assert_eq!(page.matches, [(7, 0)]);
    page.query.clear();
    page.filter = 3;
    page.filter();
    assert_eq!(page.matches, [(7, 1)]);
    page.area = Some(8);
    page.filter();
    assert_eq!(page.selected, None);
    let doc = page.doc.as_mut().unwrap();
    doc.edit((7, 1), "Text{END}".into());
    assert!(doc.edits.is_empty());
    assert!(doc.import(&draft(3, "Alias{END}")).is_err());
    assert!(doc.import(&draft(1, "New{END}")).is_err());
}

#[test]
fn open_area_waits_for_load_and_latest_request_wins() {
    let mut page = Dialogue::default();
    page.open_area(7);
    page.open_area(0);
    page.loaded(Ok(bank_index()));
    assert_eq!(page.area, Some(0));
    assert_eq!(page.matches, [(0, 5)]);
    assert_eq!(page.selected, Some((0, 5)));
    assert!(page.message.is_empty());
    page.open_area(7);
    assert_eq!(page.area, Some(7));
    assert_eq!(page.matches, [(7, 0), (7, 2)]);
    assert_eq!(page.selected, Some((7, 0)));
}

#[test]
fn pending_area_survives_a_failed_load() {
    let mut page = Dialogue::default();
    page.open_area(7);
    page.loaded(Err("offline".into()));
    assert_eq!(page.message, "offline");
    page.loaded(Ok(bank_index()));
    assert_eq!(page.area, Some(7));
    assert_eq!(page.selected, Some((7, 0)));
}

#[test]
fn unavailable_area_clears_selection_instead_of_using_a_fallback() {
    let mut page = Dialogue {
        doc: Some(sample()),
        ..Default::default()
    };
    page.filter();
    assert_eq!(page.selected, Some((7, 0)));
    page.open_area(0);
    assert_eq!(page.area, Some(0));
    assert_eq!(page.selected, None);
    assert!(page.matches.is_empty());
    assert!(page.message.contains("Area 000"));
    page.open_area(7);
    assert_eq!(page.selected, Some((7, 0)));
    assert!(page.message.is_empty());

    let mut loaded = Dialogue::default();
    loaded.open_area(999);
    loaded.loaded(Ok(bank_index()));
    assert_eq!(loaded.selected, None);
    assert!(loaded.matches.is_empty());
    assert!(loaded.message.contains("Area 999"));

    let mut overflow = Dialogue {
        doc: Some(Document::open(&bank_index()).unwrap()),
        ..Default::default()
    };
    overflow.open_area(65536);
    assert_eq!(overflow.selected, None);
    assert!(overflow.message.contains("65536"));
}

#[test]
fn open_area_resets_filters_and_keeps_draft_edits() {
    let mut page = Dialogue {
        doc: Some(sample()),
        ..Default::default()
    };
    page.doc.as_mut().unwrap().edit((7, 2), "Draft{END}".into());
    page.filter = 4;
    page.query = "Short".into();
    page.filter();
    assert_eq!(page.selected, Some((7, 2)));
    page.open_area(7);
    assert_eq!(page.filter, 0);
    assert!(page.query.is_empty());
    assert_eq!(page.selected, Some((7, 0)));
    assert_eq!(page.doc.as_ref().unwrap().text((7, 2)), "Draft{END}");
    assert!(page.dirty());
    page.open_area(8);
    assert_eq!(page.area, Some(8));
    assert_eq!(page.selected, None);
    assert!(page.matches.is_empty());
    assert_eq!(page.doc.as_ref().unwrap().text((7, 2)), "Draft{END}");
}

#[test]
fn project_import_is_atomic_and_preserves_controls() {
    let mut doc = sample();
    doc.import(&draft(2, "New{END}")).unwrap();
    let before = doc.export().unwrap();
    for invalid in [
        "New{PAGE}{END}",
        "Text{END}more",
        "Missing",
        "  {END}",
        "Invalid!#{END}",
    ] {
        assert!(doc.import(&draft(2, invalid)).is_err());
    }
    for invalid in [
        json!({"version":1,"changes":[{"area":7,"slot":2,"text":"Hi{END}","file":"a"}]}),
        json!({"version":1,"changes":[{"area":7,"slot":2,"text":"Hi{END}"},{"area":7,"slot":2,"text":"Bye{END}"}]}),
    ] {
        assert!(doc.import(invalid.to_string().as_bytes()).is_err());
    }
    assert_eq!(doc.export().unwrap(), before);
    assert_eq!(
        document::preview("{BOX:01}Hello{NEWLINE}{VAR:01}{PAGE}Next{END}"),
        "Hello\n[VAR:01]\n—\nNext"
    );
}

#[test]
fn bank_budget_counts_glyphs_and_shared_text_once() {
    let mut doc = sample();
    doc.edit((7, 0), "{BOX:06}One，{NEWLINE}Two：{END}".into());
    assert_eq!(doc.budget(7), (128, 128));
    let bytes = doc.export().unwrap();
    let mut copy = sample();
    assert_eq!(copy.import(&bytes).unwrap(), (7, 0));
    assert_eq!(doc.edits, copy.edits);
    copy.edit((7, 2), "Longer{END}".into());
    assert!(copy.export().unwrap_err().contains("exceeds"));
    copy.edit((7, 2), "Tiny{END}".into());
    assert_eq!(copy.budget(7), (127, 128));
    assert!(copy.export().is_ok());
}

#[test]
fn undo_redo_switches_messages_and_invalidates_play_output() {
    let mut page = Dialogue {
        doc: Some(sample()),
        built: Some("disc".into()),
        ..Dialogue::default()
    };
    page.filter();
    page.doc.as_mut().unwrap().edit((7, 2), "Test{END}".into());
    assert!(page.dirty());
    page.step(false);
    assert_eq!(page.selected, Some((7, 2)));
    assert!(page.built.is_none());
    assert!(!page.dirty());
    page.step(true);
    assert!(page.dirty());
    let doc = page.doc.as_mut().unwrap();
    doc.step(false);
    doc.edit((7, 2), "Retest{END}".into());
    assert_eq!(doc.step(true), None);
}

#[test]
fn keep_existing_files_and_reject_missing_tool_or_build() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("draft.json");
    save_new(&path, b"first").unwrap();
    assert!(save_new(&path, b"second").is_err());
    assert_eq!(fs::read(path).unwrap(), b"first");
    assert!(save_new(&tmp.path().join("invalid.txt"), b"No").is_err());
    assert!(validate(Command::new(tmp.path().join("missing")), b"{}", None).is_err());
    let project = Project {
        root: tmp.path().to_path_buf(),
        mods: tmp.path().into(),
        python: "python".into(),
    };
    let mut play = crate::play::Play::new(&project);
    assert!(play.set_dialogue_disc(tmp.path().into()).is_err());
    for name in ["studio-dialogue.json", "SYSTEM.CNF"] {
        fs::write(tmp.path().join(name), b"").unwrap();
    }
    play.set_dialogue_disc(tmp.path().into()).unwrap();
}

#[test]
fn picked_dialogue_round_trips_locally_without_file_paths() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("private.json");
    let input = draft(0, "{BOX:06}Ab{NEWLINE}，：{END}");
    fs::write(&path, &input).unwrap();
    let mut page = Dialogue {
        doc: Some(sample()),
        ..Default::default()
    };
    page.import_path(path.clone()).unwrap();
    assert_eq!(page.selected, Some((7, 0)));
    assert_eq!(page.area, Some(7));
    assert!(!page.dirty());
    fs::write(&path, draft(3, "Other{END}")).unwrap();
    assert!(page.import_path(path).is_err());
    let mut doc = page.doc.unwrap();
    let output = doc.export().unwrap();
    doc.clear();
    assert!(doc.saved.is_empty() && doc.edits.is_empty());
    assert_eq!(doc.step(false), None);
    assert_eq!(doc.text((7, 0)), "{BOX:06}One{NEWLINE}Two{END}");
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&output).unwrap(),
        serde_json::from_slice::<serde_json::Value>(&input).unwrap()
    );
}
