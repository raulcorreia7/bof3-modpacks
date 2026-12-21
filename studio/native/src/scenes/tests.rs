use super::*;
fn row(mode: &str, area: &str, file: &str) -> Shot {
    Shot {
        mode: mode.into(),
        area: area.into(),
        tick: 2500,
        asset: String::new(),
        changed: Some(1.0),
        peak: Some(5),
        blank: false,
        left: format!("{area}/plain"),
        right: file.into(),
    }
}
#[test]
fn compares_by_area_and_tick() {
    let all = frames(vec![
        row("field4x-faithful", "area001", "one"),
        row("field4x-hd", "area002", "two"),
        row("field4x-hd", "area001", "three"),
    ]);
    assert_eq!(all.len(), 2);
    let frame = &all[0];
    let pair = frame.pair(["faithful", "hd"]).unwrap();
    assert_eq!(pair.paths, ["one", "three"]);
    assert!(pair.stats.is_none());
    assert_eq!(
        frame.pair(["hd", CONTROL]).unwrap().paths,
        ["three", "area001/plain"]
    );
    assert!(all[1].pair(["faithful", "hd"]).is_none());
}
#[test]
fn keeps_separate_routes_and_matches_story_editions() {
    let mut other = row("field", "area001", "new");
    other.left = "other/shot".into();
    let all = frames(vec![
        row("field", "area001", "original"),
        other,
        row("sharp", "area001", "base"),
        row("rework", "area001", "enhanced"),
    ]);
    assert_eq!(all.len(), 3);
    assert_eq!(
        all[2].pair(["faithful", "rework"]).unwrap().paths,
        ["base", "enhanced"]
    );
}

#[test]
fn every_control_can_be_on_either_side() {
    let modes: Vec<_> = MODES
        .iter()
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect();
    assert_eq!(modes.len(), EDITIONS.len() + 12);
    assert_eq!(title(CONTROL), "MMPX 4×");
    for prefix in ["", "field4x-"] {
        let images = frames(
            modes
                .iter()
                .filter(|&&id| id != CONTROL)
                .map(|&id| row(&format!("{prefix}{id}"), "area009", id))
                .collect(),
        );
        assert_eq!(images.len(), 1);
        for &left in &modes {
            for &right in &modes {
                let pair = images[0].pair([left, right]).unwrap();
                let expected =
                    [left, right].map(|id| if id == CONTROL { "area009/plain" } else { id });
                assert_eq!(pair.paths, expected);
                assert_eq!(pair.stats.is_some(), (left == CONTROL) ^ (right == CONTROL));
            }
        }
    }
}

#[test]
fn retail_shots_only_match_available_story_ticks() {
    let shots = frames(vec![
        row("disc", "area009", "ps1.png"),
        row("sharp", "area009", "matched.png"),
        row("sharp", "area008", "missing.png"),
    ]);
    assert_eq!(shots.len(), 2);
    let sides = ["disc", "faithful"];
    assert!(shots[0].supports(sides));
    assert_eq!(
        shots[0].pair(sides).unwrap().labels[0],
        "Retail PS1 · matched"
    );
    assert!(!shots[1].supports(sides));
}

#[test]
fn distinguishes_fixed_captures_with_shared_baseline() {
    let all = frames(vec![
        row("items", "area009", "art"),
        row("icons", "area009", "icons"),
        row("lamps", "area009", "lamps"),
        row("brightmap", "area009", "palette"),
    ]);
    assert_eq!(all.len(), 4);
    for (frame, label) in all.iter().zip([
        "Revamp + Faithful items",
        "Revamp 4×",
        "Authored lamps",
        "With palette lights",
    ]) {
        let pair = frame.pair([CONTROL, "faithful"]).unwrap();
        assert_eq!(pair.labels[1], label);
        if frame.group == ART {
            assert_eq!(pair.labels[0], "Legacy 1×");
        }
        assert!(pair.stats.is_some());
    }
}

#[test]
fn automatic_comparisons_follow_portraits_and_leave_manual_choices_intact() {
    let mut shots = Vec::new();
    for mode in ["disc", "original", "enhanced", "revamp", "rework"] {
        for (prefix, tick) in [("", 56100), ("", 3500), ("field4x-", 56100)] {
            let mut s = row(&format!("{prefix}{mode}"), "area009", mode);
            s.tick = tick;
            shots.push(s);
        }
    }
    let captures = frames(shots);
    for (frame, expected) in captures.iter().zip(["rework", "revamp", "revamp"]) {
        for (base, _) in PRESETS {
            let before = if base == CONTROL {
                "area009/plain"
            } else {
                base
            };
            assert_eq!(frame.pair([base, NEW]).unwrap().paths, [before, expected]);
            assert_eq!(frame.pair([NEW, base]).unwrap().paths, [expected, before]);
        }
        assert_eq!(
            frame.pair(["revamp", "rework"]).unwrap().paths,
            ["revamp", "rework"]
        );
    }
}

#[test]
fn paths_must_stay_inside_gallery() {
    let frames = frames(vec![
        row("sharp", "area001", "../outside.png"),
        row("hd", "area002", "/absolute.png"),
    ]);
    assert!(frames.is_empty());
}

#[test]
fn separate_retail_routes_never_join_the_story_replay() {
    let a = row("disc-extra", "area001", "retail-camp");
    let mut b = row("disc-extra", "area001", "retail-story");
    b.left = "other/shot".into();
    let all = frames(vec![a, b, row("disc", "area001", "ordinary")]);
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].group, RETAIL);
    assert_eq!(
        all[1].pair([CONTROL, NEW]).unwrap().paths,
        ["retail-story", "other/shot"]
    );
    assert_eq!(all[2].group, STORY);
}

#[test]
fn legacy_is_the_measured_baseline_in_current_galleries() {
    for prefix in ["", "field4x-"] {
        let captures = frames(
            ["original", CONTROL, "enhanced", "revamp"]
                .into_iter()
                .map(|id| {
                    let mut shot = row(&format!("{prefix}{id}"), "area077", id);
                    shot.left = "original".into();
                    shot
                })
                .collect(),
        );
        let frame = &captures[0];
        let legacy = frame.pair(["original", NEW]).unwrap();
        assert_eq!(legacy.paths, ["original", "revamp"]);
        assert_eq!(legacy.labels[0], "Legacy 1×");
        assert_eq!(legacy.stats.unwrap().right, "revamp");
        let reverse = frame.pair([CONTROL, "original"]).unwrap();
        assert_eq!(reverse.paths, ["plain", "original"]);
        assert_eq!(reverse.stats.unwrap().right, "plain");
        assert!(frame.pair([CONTROL, "enhanced"]).unwrap().stats.is_none());
    }
}

#[test]
fn compact_gallery_preserves_all_rooms_and_legacy_pixels() {
    let rows = (0..200)
        .flat_map(|area| {
            let folder = format!("scenes/field4x/area{area:03}");
            ["original", "plain", "revamp"].map(move |mode| {
                serde_json::json!([
                    format!("field4x-{mode}"),
                    format!("area{area:03}"),
                    2500,
                    "world",
                    0.0,
                    0,
                    false,
                    format!("{folder}/original.png"),
                    format!("{folder}/{mode}.png")
                ])
            })
        })
        .collect::<Vec<_>>();
    let gallery = frames(serde_json::from_value(serde_json::Value::Array(rows)).unwrap());
    assert_eq!(gallery.len(), 200);
    for (area, frame) in gallery.iter().enumerate() {
        let pair = frame.pair(["original", NEW]).unwrap();
        assert_eq!(pair.labels[0], "Legacy 1×");
        assert_eq!(
            pair.paths[0],
            format!("scenes/field4x/area{area:03}/original.png")
        );
        assert_eq!(
            pair.paths[1],
            format!("scenes/field4x/area{area:03}/revamp.png")
        );
    }
}

#[test]
fn difference_is_absolute_clamped_and_never_resampled() {
    use rune::Pixels;
    let a = Pixels::from_rgba(2, 1, vec![30, 0, 100, 255, 0, 0, 0, 255]);
    let b = Pixels::from_rgba(2, 1, vec![29, 2, 0, 255, 0, 0, 0, 255]);
    assert_eq!(
        difference(&a, &b, 8).unwrap().rgba(),
        [8, 16, 255, 255, 0, 0, 0, 255]
    );
    assert_eq!(
        difference(&a, &a, 64).unwrap().rgba(),
        [0, 0, 0, 255, 0, 0, 0, 255]
    );
    assert!(difference(&a, &Pixels::from_rgba(1, 2, b.rgba()), 1).is_none());
}

#[test]
fn ignore_browser_paths_that_could_escape_capture_roots() {
    for unsafe_path in [
        "//host/path",
        "data:image/png",
        "images\\..\\secret",
        "a/%2e%2e/b",
        "a?b",
        "a#frag",
    ] {
        assert!(!cache::relative(unsafe_path));
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn late_cache_results_never_replace_the_selected_capture() {
    use std::time::{Duration, Instant};
    let temp = tempfile::tempdir().unwrap();
    let mut cache = cache::Cache::new(temp.path().to_owned());
    let first = Key::Full("missing.png".into());
    let last = Key::Full("last.png".into());
    let thumb = Key::Thumb("last.png".into());
    image::RgbaImage::from_pixel(8, 6, image::Rgba([1, 2, 3, 255]))
        .save(temp.path().join("last.png"))
        .unwrap();
    cache.request(vec![first.clone()]);
    cache.request(vec![last.clone(), thumb.clone()]);
    let wait = |cache: &mut cache::Cache, key: &Key| {
        let start = Instant::now();
        while cache.get(key).is_none() {
            assert!(start.elapsed() < Duration::from_secs(3));
            cache.poll();
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    wait(&mut cache, &thumb);
    assert!(cache.get(&first).is_none());
    assert_eq!(cache.get(&last).unwrap().as_ref().unwrap().size(), (8, 6));
    assert_eq!(
        cache.get(&thumb).unwrap().as_ref().unwrap().size(),
        (133, 100)
    );
    cache.request(vec![first.clone(), last.clone()]);
    wait(&mut cache, &first);
    assert!(cache.get(&first).unwrap().is_none());
    std::fs::copy(
        temp.path().join("last.png"),
        temp.path().join("missing.png"),
    )
    .unwrap();
    cache.retry();
    assert!(cache.get(&last).is_some());
    wait(&mut cache, &first);
    assert!(cache.get(&first).unwrap().is_some());
    cache.request(vec![]);
    assert!(cache.get(&last).is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn opens_the_first_record_with_the_requested_setting() {
    let temp = tempfile::tempdir().unwrap();
    let toggles = temp.path().join("toggles");
    std::fs::create_dir_all(&toggles).unwrap();
    let records = [
        (
            "video.radiance_cascades",
            "images/a.png",
            "images/b.png",
            "first",
        ),
        (
            "video.radiance_other",
            "images/c.png",
            "images/d.png",
            "mentions video.radiance_cascades",
        ),
        (
            "video.radiance_cascades",
            "images/e.png",
            "images/f.png",
            "second",
        ),
    ]
    .map(|(setting, left, right, note)| {
        serde_json::json!({
            "group": "Lighting",
            "setting": setting,
            "label": "Label",
            "before": "off",
            "after": "high",
            "scene": "Camp",
            "tick": 2500,
            "left": left,
            "right": right,
            "leftSize": [320, 240],
            "rightSize": [320, 240],
            "changed": null,
            "peak": null,
            "status": "changed",
            "note": note,
        })
    });
    let index = serde_json::json!({"version": 1, "records": records});
    std::fs::write(toggles.join("index.json"), index.to_string()).unwrap();
    let project = crate::Project {
        root: temp.path().to_owned(),
        mods: temp.path().join("mods"),
        python: "python3".into(),
    };
    assert!(crate::home::Home::new(&project).available(crate::Tab::Scenes));
    let mut scenes = Scenes::new(&project);
    scenes.filters.group = "Stale".into();
    scenes.filters.scene = "Stale".into();
    scenes.filters.status = "resized";
    scenes.filters.revamp = true;
    scenes.search = "stale".into();
    scenes.starred = true;

    assert!(scenes.open_setting(&project, "video.radiance_cascades"));
    assert_eq!(scenes.group, toggles::GROUP);
    assert_eq!(scenes.filters.setting, "video.radiance_cascades");
    assert_eq!(scenes.matched.len(), 2);
    let selected = &scenes.frames[scenes.matched[scenes.position]];
    let record = selected.toggle.as_ref().unwrap();
    assert_eq!(record.setting, "video.radiance_cascades");
    assert_eq!(record.note(), "first");
    let pair = selected.pair(["original", NEW]).unwrap();
    assert_eq!(pair.paths, ["toggles/images/a.png", "toggles/images/b.png"]);
    assert_eq!(pair.labels, ["off", "high"]);

    assert!(scenes.open_setting(&project, "video.radiance_other"));
    assert_eq!(scenes.filters.setting, "video.radiance_other");
    assert_eq!(scenes.matched.len(), 1);
    assert_eq!(
        scenes.frames[scenes.matched[scenes.position]]
            .toggle
            .as_ref()
            .unwrap()
            .setting,
        "video.radiance_other"
    );

    assert!(!scenes.open_setting(&project, "video.missing"));
    assert_eq!(scenes.filters.setting, "video.missing");
    assert!(scenes.matched.is_empty());
}

#[test]
fn exact_links_keep_camera_routes_separate_and_missing_links_have_no_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let project = crate::Project::fixture(dir.path());
    let json = br#"[
        ["field","area090",2500,"Camp",1,2,false,"route1/a.png","route1/b.png"],
        ["field","area090",2500,"Camp",1,2,false,"route2/a.png","route2/b.png"],
        ["brightmap","area090",2500,"Lamp",1,2,false,"light/a.png","light/b.png"],
        ["ultrawide","",2500,"Menu",1,2,false,"wide/a.png","wide/b.png"],
        ["disc-extra","area090",2500,"Retail",1,2,false,"mod/a.png","ps1/b.png"],
        ["icons","area090",2500,"Icons",1,2,false,"icons/a.png","icons/b.png"],
        ["field4x-revamp","area090",2500,"Camp",1,2,false,"base.png","camp.png"],
        ["revamp","area090",2500,"Story",1,2,false,"base.png","story.png"]
    ]"#;
    let folder = dir.path().join("scenes");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("index.json"), json).unwrap();
    let mut scenes = Scenes::new(&project);
    let list: Vec<_> = backdrops(json).unwrap().collect();
    assert_eq!(list.len(), 8);
    assert_eq!(list[4].paths["control"], std::path::Path::new("ps1/b.png"));
    assert_eq!(
        list[4].paths["disc-extra"],
        std::path::Path::new("mod/a.png")
    );
    for entry in list {
        let a = if entry.paths.contains_key("control") {
            "control"
        } else {
            CONTROL
        };
        let b = entry.paths.keys().find(|&v| v != a).unwrap();
        for [left, right] in [[a, b], [b, a]] {
            scenes.open_pair(&project, &entry.id, left, right);
            let selected = &scenes.frames[scenes.matched[scenes.position]];
            assert_eq!(selected.id, entry.id);
            let pair = selected.pair(scenes.sides).unwrap();
            assert_eq!(std::path::Path::new(pair.paths[0]), entry.paths[left]);
            assert_eq!(std::path::Path::new(pair.paths[1]), entry.paths[right]);
        }
    }
    for (subject, group) in [("icons-2500", ART), ("area090", FIELDS), ("2500", STORY)] {
        scenes.open_pair(&project, subject, "original", "revamp");
        assert_eq!(scenes.group, group);
        assert!(scenes.missing.is_none());
    }
    scenes.open_pair(&project, "area190", "original", "revamp");
    assert!(scenes.matched.is_empty());
    assert!(scenes.missing.as_deref().unwrap().contains("area190"));
}

#[test]
#[ignore = "Needs an installed scene gallery"]
fn installed_composer_backdrops_match_scene_files() {
    let root = crate::test_root();
    let data = std::fs::read(root.join("scenes/index.json")).unwrap();
    let shots: Vec<Shot> = serde_json::from_slice(&data).unwrap();
    let total = shots.len();
    let captures = frames(shots);
    assert_eq!(captures.iter().map(|f| f.shots.len()).sum::<usize>(), total);
    let images: HashMap<_, _> = backdrops(&data)
        .unwrap()
        .map(|entry| (entry.id.clone(), entry))
        .collect();
    assert_eq!(images.len(), captures.len());
    for capture in captures {
        let still = &images[&capture.id];
        for (edition, path) in &still.paths {
            assert!(root.join(path).is_file(), "{path:?}");
            let mode = if capture.shots.contains_key("fixed") && edition != "control" {
                "fixed"
            } else {
                edition
            };
            let pair = capture.pair([mode; 2]).unwrap();
            assert_eq!(std::path::Path::new(pair.paths[0]), path);
            assert_eq!(std::path::Path::new(pair.paths[1]), path);
        }
    }
}

#[test]
fn field_edits_keep_the_same_unfiltered_control_across_packs() {
    let patch = |folder: &str| {
        let mut shot = row("patch", "area061", &format!("scenes/{folder}/b-2500.png"));
        shot.left = format!("scenes/{folder}/a-2500.png");
        shot.asset = format!("Area 061 · {folder}");
        shot
    };
    let rows = frames(vec![patch("check-one"), patch("check-two")]);
    assert_eq!(rows.len(), 2);
    assert_ne!(rows[0].id, rows[1].id);
    assert_eq!(rows[0].group, PATCHES);
    assert!(rows[0].search.contains("check-one"));
    let pair = rows[0].pair(["original", NEW]).unwrap();
    assert_eq!(pair.labels, ["Legacy 1×", "Field edit · 1×"]);
    assert_eq!(
        pair.paths,
        ["scenes/check-one/a-2500.png", "scenes/check-one/b-2500.png"]
    );
    assert_eq!(
        rows[0].pair(["fixed", "control"]).unwrap().paths,
        [pair.paths[1], pair.paths[0]]
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn incoming_check_can_open_in_an_empty_gallery_exactly_once() {
    let dir = tempfile::tempdir().unwrap();
    let project = crate::Project::fixture(dir.path());
    let mut scenes = Scenes::new(&project);
    let mut row = serde_json::json!([
        "patch",
        "area061",
        2920,
        "Area 061 · Walk",
        1.0599,
        239,
        false,
        "scenes/check-061/a-2920.png",
        "scenes/check-061/b-2920.png"
    ]);
    let bytes = row.to_string();
    let id = scenes.add_field_capture(bytes.as_bytes()).unwrap();
    assert_eq!(scenes.add_field_capture(bytes.as_bytes()).unwrap(), id);
    for subject in [&id[..], "check-061"] {
        scenes.open_pair(&project, subject, "original", NEW);
        assert_eq!(scenes.group, PATCHES);
        assert_eq!(scenes.matched, [0]);
        assert_eq!(scenes.sides, ["control", "fixed"]);
    }
    row[7] = "../other.png".into();
    assert!(
        scenes
            .add_field_capture(row.to_string().as_bytes())
            .is_err()
    );
    row[7] = "scenes/other.png".into();
    row[0] = "field".into();
    assert!(
        scenes
            .add_field_capture(row.to_string().as_bytes())
            .is_err()
    );
    assert_eq!(scenes.frames.len(), 1);
}
