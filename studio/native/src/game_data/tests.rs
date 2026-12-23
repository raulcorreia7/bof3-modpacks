use super::*;
use serde_json::{Value, json};

fn catalog() -> Value {
    json!({"version":1,"tables":[
        {"id":"items","label":"Items","fields":[{"id":"price","label":"Price","min":0,"max":65535}],
         "rows":[{"id":1,"name":"Apple","values":{"price":5}}]},
        {"id":"enemies","label":"Enemies","fields":[{"id":"hp","label":"HP","min":0,"max":65535}],
         "rows":[{"id":0,"area":2,"name":"Worker","values":{"hp":65535}},
                 {"id":0,"area":32,"name":"Worker","values":{"hp":65535}}]},
        {"id":"shops","label":"Shops","fields":[
            {"id":"count","label":"Count","min":0,"max":1},
            {"id":"category1","label":"Category","min":0,"max":4},
            {"id":"item1","label":"Item","min":0,"max":255}],
         "rows":[{"id":0,"name":"Shop","values":{"count":1,"category1":0,"item1":70}}]}
    ]})
}

fn fixture() -> Document {
    Document::open(&serde_json::to_vec(&catalog()).unwrap()).unwrap()
}

fn cell(table: usize, row: usize, field: usize) -> Cell {
    Cell { table, row, field }
}

#[test]
fn area_disambiguates_identical_enemy_slots_during_navigation_and_round_trip() {
    let mut page = Workspace::new(fixture());
    page.choose(1, None);
    page.query = "worker".into();
    page.filter();
    assert_eq!(page.visible, [0, 1]);
    page.area = Some(32);
    page.filter();
    assert_eq!(page.selected, Some(1));
    let mut doc = page.doc;
    doc.change(Target::Value(cell(1, 1, 0)), "264".into());
    doc.change(Target::Value(cell(0, 0, 0)), "125".into());
    let bytes = doc.json().unwrap();
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        json["changes"],
        json!([
            {"table":"items","id":1,"fields":{"price":125}},
            {"table":"enemies","id":0,"area":32,"fields":{"hp":264}}
        ])
    );
    let mut loaded = fixture();
    loaded.import(&bytes).unwrap();
    assert!(!loaded.dirty());
    assert_eq!(loaded.text(cell(1, 0, 0)), "65535");
    assert_eq!(loaded.text(cell(1, 1, 0)), "264");
    assert_eq!(loaded.json().unwrap(), bytes);
}

#[test]
fn invalid_input_survives_until_correction_and_undo_restores_the_saved_value() {
    let mut doc = fixture();
    let price = cell(0, 0, 0);
    for bad in ["", "-2", "65536", "1.5"] {
        doc.change(Target::Value(price), bad.into());
        assert!(doc.json().is_err());
        assert_eq!(doc.text(price), bad);
    }
    doc.undo();
    assert!(!doc.dirty());
    doc.change(Target::Value(price), "100".into());
    doc.saved();
    doc.reset(price);
    assert!(doc.draft.values.is_empty());
    doc.undo();
    assert!(!doc.dirty());
    doc.redo();
    assert_eq!(doc.text(price), "5");
    doc.change(Target::Value(price), "111".into());
    assert!(!doc.can_redo());
    doc.clear();
    doc.undo();
    assert_eq!(doc.text(price), "111");
}

#[test]
fn an_invalid_import_never_replaces_the_active_draft() {
    let mut doc = fixture();
    doc.change(Target::Value(cell(0, 0, 0)), "17".into());
    let original = doc.json().unwrap();
    for invalid in [
        r#"{"table":"items","id":1,"fields":{"price":1,"price":2}}"#,
        r#"{"table":"items","id":1,"area":null,"fields":{"price":2}}"#,
        r#"{"table":"items","id":1,"fields":{"price":5}}"#,
        r#"{"table":"items","id":1,"fields":{"price":true}}"#,
        r#"{"table":"enemies","id":0,"fields":{"hp":22}}"#,
        r#"{"table":"enemies","id":0,"area":201,"fields":{"hp":22}}"#,
        r#"{"table":"enemies","id":0,"area":2,"fields":{"price":22}}"#,
        r#"{"table":"enemies","id":0,"area":2,"fields":{"hp":-3}}"#,
    ] {
        let input = format!(r#"{{"version":1,"name":"Other","id":"other","changes":[{invalid}]}}"#);
        assert!(doc.import(input.as_bytes()).is_err(), "{input}");
        assert_eq!(doc.json().unwrap(), original);
    }
    doc.change(Target::Id, "../other".into());
    assert!(doc.json().is_err());
    doc.change(Target::Id, "other".into());
    doc.change(Target::Name, " Other".into());
    assert!(doc.json().is_err());
}

#[test]
fn play_uses_only_the_current_saved_json_even_after_exporting_a_pack() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("draft.json");
    let mut doc = fixture();
    let price = cell(0, 0, 0);
    doc.change(Target::Value(price), "100".into());
    let bytes = doc.json().unwrap();
    write_json(&path, &bytes).unwrap();
    doc.saved();
    let mut data = GameData {
        page: Some(Workspace::new(doc)),
        recipe: Some((path.clone(), bytes)),
        ..GameData::default()
    };
    data.success("Built", folder.path().join("draft.pk4"));
    assert_eq!(data.play_source().unwrap(), path);
    data.edit(|d| d.reset(price));
    assert!(data.play_source().is_err());
    data.edit(Document::undo);
    assert_eq!(data.play_source().unwrap(), path);
    fs::write(&path, b"{}").unwrap();
    assert!(data.play_source().is_err());
    data.new_draft();
    assert!(!data.dirty());
    assert!(data.play_source().is_err());
    data.edit(Document::undo);
    assert!(data.dirty());
    assert_eq!(data.page.unwrap().doc.text(price), "100");
}

#[test]
fn category_changes_revalidate_unchanged_stock_only_when_the_slot_is_active() {
    let mut doc = fixture();
    doc.change(Target::Value(cell(2, 0, 1)), "4".into());
    assert!(doc.json().is_err());
    doc.change(Target::Value(cell(2, 0, 0)), "0".into());
    assert!(doc.json().is_ok());
    doc.reset(cell(2, 0, 0));
    doc.change(Target::Value(cell(2, 0, 2)), "15".into());
    assert!(doc.json().is_ok());
    doc.change(Target::Value(cell(2, 0, 2)), "16".into());
    assert!(doc.json().is_err());
}

#[test]
#[ignore = "requires BOF3_MODPACKS_ROOT with the prepared game tables and Studio CLI"]
fn build_uses_the_installed_game_tables_and_protects_existing_files() {
    let folder = tempfile::tempdir().unwrap();
    let project = Project {
        root: crate::test_root(),
        mods: Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
        python: std::env::var_os("BOF3_STUDIO_PYTHON")
            .unwrap_or_else(|| "python3".into())
            .into(),
    };
    let mut doc = Document::open(&fs::read(project.root.join("data/index.json")).unwrap()).unwrap();
    let edits = br#"{"version":1,"name":"Local check","id":"local-check","changes":[
        {"table":"items","id":1,"fields":{"price":125}},
        {"table":"enemies","area":2,"id":0,"fields":{"hp":264}}
    ]}"#;
    doc.import(edits).unwrap();
    let json = folder.path().join("draft.json");
    let pk4 = folder.path().join("draft.pk4");
    write_json(&json, &doc.json().unwrap()).unwrap();
    assert!(write_json(&json, b"{}").is_err());
    build(&project, &fs::read(&json).unwrap(), &pk4).unwrap();
    let contents = fs::read(&pk4).unwrap();
    assert!(contents.starts_with(b"PK\x03\x04"));
    assert!(build(&project, edits, &pk4).is_err());
    assert_eq!(fs::read(pk4).unwrap(), contents);
}

#[test]
fn picked_draft_focuses_the_exact_row_and_cannot_inject_commands() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input.json");
    let mut draft = fixture();
    draft.change(Target::Value(cell(1, 1, 0)), "84".into());
    let bytes = draft.json().unwrap();
    fs::write(&path, &bytes).unwrap();
    let mut data = GameData {
        page: Some(Workspace::new(fixture())),
        ..Default::default()
    };
    data.import_path(path.clone()).unwrap();
    let page = data.page.as_ref().unwrap();
    assert_eq!(
        (page.table, page.area, page.selected),
        (1, Some(32), Some(1))
    );
    assert!(page.review);
    let mut malformed: Value = serde_json::from_slice(&bytes).unwrap();
    malformed["script"] = json!("unexpected");
    fs::write(&path, malformed.to_string()).unwrap();
    assert!(data.import_path(path).is_err());
    let json = data.page.unwrap().doc.json().unwrap();
    assert_eq!(json, bytes);
    assert!(!String::from_utf8(json).unwrap().contains("input.json"));
}

#[test]
fn edited_filter_and_reverts_respect_area_and_undo() {
    let mut data = GameData {
        page: Some(Workspace::new(fixture())),
        ..Default::default()
    };
    data.edit(|d| {
        d.change(Target::Id, "private-edit".into());
        d.change(Target::Value(cell(1, 1, 0)), "49".into());
        d.change(Target::Value(cell(0, 0, 0)), "66".into());
    });
    let page = data.page.as_mut().unwrap();
    page.choose(1, None);
    page.edited_only = true;
    page.filter();
    assert_eq!(page.visible, [1]);
    data.edit(|d| d.revert(Some((1, 1))));
    let page = data.page.as_ref().unwrap();
    assert!(page.visible.is_empty());
    assert!(page.doc.row_edited(0, 0));
    data.edit(Document::undo);
    assert_eq!(data.page.as_ref().unwrap().visible, [1]);
    data.edit(|d| d.revert(None));
    let page = data.page.as_ref().unwrap();
    assert_eq!(page.doc.draft.id, "private-edit");
    assert!(page.doc.draft.values.is_empty());
    data.edit(Document::undo);
    assert_eq!(data.page.unwrap().doc.draft.values.len(), 2);
}

#[test]
fn open_record_uses_exact_table_area_and_id_without_touching_drafts() {
    let mut data = GameData {
        page: Some(Workspace::new(fixture())),
        ..Default::default()
    };
    let price = cell(0, 0, 0);
    data.edit(|d| d.change(Target::Value(price), "125".into()));
    let draft = data.page.as_ref().unwrap().doc.draft.clone();
    data.open_table("enemies", Some(32), Some(0));
    let page = data.page.as_ref().unwrap();
    assert_eq!(
        (page.table, page.area, page.selected),
        (1, Some(32), Some(1))
    );
    data.open_table("enemies", Some(2), Some(0));
    let page = data.page.as_ref().unwrap();
    assert_eq!(
        (page.table, page.area, page.selected),
        (1, Some(2), Some(0))
    );
    data.open_table("items", None, Some(1));
    let page = data.page.as_ref().unwrap();
    assert_eq!((page.table, page.area, page.selected), (0, None, Some(0)));
    assert!(page.doc.draft == draft);
}

#[test]
fn open_record_before_load_keeps_only_the_latest_request() {
    let mut data = GameData::default();
    data.open_table("enemies", Some(2), Some(0));
    data.open_table("enemies", Some(32), Some(0));
    assert!(data.page.is_none());
    assert!(data.message.is_empty());
    assert_eq!(
        data.requested,
        Some(Selection {
            table: "enemies".into(),
            area: Some(32),
            id: Some(0)
        })
    );
    data.loaded(Ok(serde_json::to_vec(&catalog()).unwrap()));
    let page = data.page.as_ref().unwrap();
    assert_eq!(
        (page.table, page.area, page.selected),
        (1, Some(32), Some(1))
    );
    assert!(data.requested.is_none());
    assert!(!data.error);
    assert!(data.message.is_empty());
}

#[test]
fn unavailable_open_record_keeps_the_selection_and_reports_a_location() {
    let mut data = GameData {
        page: Some(Workspace::new(fixture())),
        ..Default::default()
    };
    data.open_table("enemies", Some(32), Some(0));
    let before = {
        let page = data.page.as_ref().unwrap();
        (page.table, page.area, page.selected)
    };
    data.open_table("enemies", None, Some(0));
    let page = data.page.as_ref().unwrap();
    assert_eq!((page.table, page.area, page.selected), before);
    assert!(data.error);
    assert!(data.message.contains("enemies"));
    assert!(data.message.contains("#000"));
    data.open_table("items", None, Some(1));
    assert!(!data.error);
    assert!(data.message.is_empty());
    data.open_table("missing", None, Some(0));
    assert!(data.error);
    assert!(data.message.contains("missing"));
    let page = data.page.as_ref().unwrap();
    assert_eq!((page.table, page.area, page.selected), (0, None, Some(0)));

    let mut pending = GameData::default();
    pending.open_table("enemies", None, Some(0));
    pending.loaded(Ok(serde_json::to_vec(&catalog()).unwrap()));
    assert!(pending.error);
    assert!(pending.message.contains("enemies"));
    assert!(pending.requested.is_none());
}

#[test]
fn table_link_resolves_from_the_current_catalog_without_assuming_slot_zero() {
    let mut data = GameData::default();
    data.open_table("items", None, None);
    data.loaded(Ok(serde_json::to_vec(&catalog()).unwrap()));
    let page = data.page.as_ref().unwrap();
    assert_eq!(page.selected, Some(0));
    assert_eq!(page.doc.tables[page.table].rows[0].id, 1);
    data.open_table("enemies", Some(32), None);
    let page = data.page.as_ref().unwrap();
    assert_eq!(page.visible, [1]);
    assert_eq!(page.selected, Some(1));
    data.open_table("enemies", Some(17), None);
    assert!(data.page.as_ref().unwrap().selected.is_none());
    assert!(!data.error);
}
