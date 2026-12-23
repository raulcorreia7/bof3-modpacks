use super::*;
use crate::compare::Side;
use serde_json::json;

fn data() -> serde_json::Value {
    json!({
        "version":1,
        "items":[
            {"id":"a","label":"A","path":"work/t2-prepared/audio/bank/a.wav"},
            {"id":"b","label":"B","path":"work/t2-prepared/audio/bank/b.wav"},
            {"id":"c","label":"Sample 3","path":"work/t2-prepared/audio/bank/c.wav"}
        ],
        "groups":[{"kind":"exact","members":[0,1,2],"width":0,"height":0,"colors":0}]
    })
}

#[test]
fn filtering_a_group_compares_the_actual_hit_and_clears_stale_actions() -> Result<(), String> {
    let mut d = Duplicates {
        section: "audio".into(),
        report: Report::read(data().to_string().as_bytes())?,
        query: "Sample C.wav".into(),
        ..Default::default()
    };
    d.filter();
    assert_eq!(d.hits, [(0, 2)]);
    assert_eq!(d.pair, [2, 0]);
    d.assign(1, 2);
    assert_eq!(d.pair, [0, 2]);
    d.assign(1, 1);
    assert_eq!(d.marked, BTreeSet::from([0, 1]));
    assert_eq!(d.pin(Side::B)?.label, "B");
    d.kind = Some(Kind::Palette);
    d.filter();
    assert!(d.hits.is_empty() && d.marked.is_empty());
    assert!(d.pin(Side::A).is_err());
    Ok(())
}

#[test]
fn malformed_members_and_non_project_paths_are_rejected() {
    for (field, invalid) in [
        ("/groups/0/members", json!([1])),
        ("/groups/0/members", json!([1, 1])),
        ("/groups/0/members", json!([0, 3])),
        ("/items/1/path", json!("/outside.png")),
        ("/items/1/path", json!("work/t2-prepared/../../private.png")),
        ("/items/1/path", json!("private/notes.txt")),
    ] {
        let mut bad = data();
        *bad.pointer_mut(field).unwrap() = invalid;
        assert!(Report::read(bad.to_string().as_bytes()).is_err());
    }
}

#[test]
fn sprite_routes_and_installed_texture_paths_are_exact() -> Result<(), String> {
    let mut sample = data();
    sample["items"][0] = json!({"id":"enemy_023_00-s0#7","label":"Eye Goo","path":"work/t2-prepared/sprites/enemy_023_00/s0_frames/0007.png"});
    sample["items"][1] = json!({"id":"8x8-0123456789abcdef","label":"Panel","path":"originals/faithful-icons-01/8x8-0123456789abcdef.png"});
    let report = Report::read(sample.to_string().as_bytes())?;
    let sprite = &report.items[0];
    assert_eq!(
        sprite.composition("cells").as_deref(),
        Some("composer?sheet=enemy_023_00-s0&clip=-1&frame=7")
    );
    assert_eq!(
        sprite.composition("animations").as_deref(),
        Some("composer?sheet=enemy_023_00-s0&clip=7")
    );
    assert_eq!(
        report.items[1].image("revamp"),
        Some(PathBuf::from(
            "editions/revamp/upscaled/revamp-icons-01/8x8-0123456789abcdef.png"
        ))
    );
    let mut d = Duplicates::default();
    d.route("key=8x8-0123456789abcdef");
    assert_eq!(d.section, "textures");
    assert_eq!(d.query, "8x8-0123456789abcdef");
    Ok(())
}

#[test]
#[ignore = "requires BOF3_MODPACKS_ROOT with installed duplicate reports"]
fn installed_reports_match_their_counts_and_load_real_pairs() -> Result<(), String> {
    let root = crate::test_root();
    let folder = root.join("duplicates");
    let sections = Section::read(&std::fs::read(folder.join("index.json")).unwrap())?;
    for section in sections {
        let report =
            Report::read(&std::fs::read(folder.join(format!("{}.json", section.id))).unwrap())?;
        for kind in Kind::ALL {
            assert_eq!(report.matches(Some(kind), "").len(), section.count(kind));
        }
        for group in report.groups.iter().take(2) {
            for &id in &group.members[..2] {
                if let Some(path) = report.items[id].image("") {
                    crate::ui::load(&root.join(path))?;
                }
            }
        }
    }
    Ok(())
}
