use super::*;
use serde_json::json;

fn fixture(root: &Path) -> Project {
    let project = Project {
        root: root.join("data"),
        mods: root.join("mods"),
        python: "python3".into(),
    };
    for edition in ["revamp", "hd", "rework"] {
        let dir = pack_dir(&project.root, edition);
        fs::create_dir_all(&dir).unwrap();
        let packs = json!({"packs":[
            {"file":format!("{edition}-portraits-01.pk4"),"textures":["portrait"]},
            {"file":format!("{edition}-areas-000-01.pk4"),"textures":["40x48-abcd"]},
            {"file":format!("{edition}-balanced.pk4"),"textures":[]}
        ]});
        fs::write(dir.join("catalog.json"), packs.to_string()).unwrap();
        fs::write(dir.join(format!("{edition}-portraits-01.pk4")), b"").unwrap();
    }
    let art = project.mods.join("studio/art");
    fs::create_dir_all(&art).unwrap();
    fs::write(
        art.join("illustrated-items.toml"),
        "id='illustrated-items'\nname='Items'\ndescription='Icons'",
    )
    .unwrap();
    fs::create_dir_all(project.root.join("addons")).unwrap();
    fs::write(project.root.join("addons/illustrated-items.pk4"), b"").unwrap();
    project
}

fn two_area_project(root: &Path) -> Project {
    let project = fixture(root);
    let file = pack_dir(&project.root, "revamp").join("catalog.json");
    let mut catalog: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    catalog["packs"]
        .as_array_mut()
        .unwrap()
        .push(json!({"file":"revamp-areas-010-01.pk4","textures":["8x8-small"]}));
    fs::write(file, catalog.to_string()).unwrap();
    project
}

#[test]
fn imported_setup_rejects_excluded_edits_but_explicit_selection_adds_their_archive()
-> Result<(), String> {
    let temp = tempfile::tempdir().unwrap();
    let project = two_area_project(temp.path());
    let edit = project.root.join("edits/revamp-areas-010-01.pk4");
    fs::create_dir(edit.parent().unwrap()).unwrap();
    fs::write(&edit, []).unwrap();
    let mut play = Play::new(&project);
    play.apply_groups(vec!["areas-000-01".into()])?;
    let before = play.encode(true)?;
    let mut setup: serde_json::Value = serde_json::from_slice(&before).unwrap();
    setup["edits"] = json!(["revamp-areas-010-01.pk4"]);
    assert!(play.import(&project, setup.to_string().as_bytes()).is_err());
    assert_eq!(play.encode(true)?, before);
    play.set_override(edit.clone());
    assert!(play.included("areas-010-01"));
    let mut copy = Play::new(&project);
    copy.import(&project, &play.encode(true)?)?;
    assert_eq!(copy.overrides["revamp-areas-010-01.pk4"], edit);
    let (cmd, _) = copy.command(&project)?;
    assert!(cmd.get_args().any(|a| a == edit.as_os_str()));
    Ok(())
}

#[test]
fn archive_scoped_import_preserves_exact_owners_and_cross_panel_picks() -> Result<(), String> {
    let temp = tempfile::tempdir().unwrap();
    let project = two_area_project(temp.path());
    let mut play = Play::new(&project);
    let recipe = json!({"version":1,"edition":"revamp","profile":"balanced","groups":["areas-000-01"],
        "mix":{},"textures":{"40x48-abcd":"hd"},"addons":[]});
    play.import(&project, recipe.to_string().as_bytes())?;
    assert!(play.included("areas-000-01"));
    assert!(!play.included("areas-010-01"));
    assert_eq!(play.edition_for_key("40x48-abcd"), "hd");
    assert_eq!(play.edition_for_key("8x8-small"), "revamp");
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&play.encode(false)?).unwrap(),
        recipe
    );
    let (cmd, _) = play.command(&project)?;
    assert!(
        cmd.get_args()
            .collect::<Vec<_>>()
            .windows(2)
            .any(|p| p[0] == "--group" && p[1] == "areas-000-01")
    );
    let bindings = project.root.join("bindings");
    fs::create_dir(&bindings).unwrap();
    fs::write(
        bindings.join("index.json"),
        json!({"version":1,"keys":["8x8-small"],"sets":[
            {"id":"area:010","name":"Area 010","kind":"Map","keys":[0],"shared":0}
        ]})
        .to_string(),
    )
    .unwrap();
    assert!(play.open_asset("area:unknown").is_err());
    play.open_asset("area:010")?;
    assert!(play.set_for_zip().is_err());
    assert!(play.assign_set(Some("hd")).is_err());
    play.enable_set_groups();
    assert!(play.included("areas-010-01"));
    assert_eq!(play.set_for_zip()?.0, "area:010");
    play.preview_set("hd");
    assert!(play.portable_artwork().is_err());
    assert!(play.set_for_zip().is_err());
    play.assign_set(Some("hd"))?;
    assert_eq!(play.portable_artwork()?.textures["8x8-small"], "hd");
    Ok(())
}

#[test]
fn archive_selection_can_start_empty_and_limit_a_complete_group() -> Result<(), String> {
    let temp = tempfile::tempdir().unwrap();
    let project = two_area_project(temp.path());
    let mut play = Play::new(&project);
    play.pick_pack("areas-000-01".into());
    assert!(!play.dirty());
    play.toggle_archive();
    assert!(play.dirty());
    assert!(!play.included("areas-000-01"));
    assert!(play.included("areas-010-01"));
    assert_eq!(play.enabled_archives(), 2);
    play.groups.values_mut().for_each(|on| *on = false);
    play.toggle_archive();
    assert_eq!(play.artwork()?.groups, ["areas-000-01"]);
    assert_eq!(play.enabled_archives(), 1);
    play.pick_pack("areas-010-01".into());
    play.toggle_archive();
    assert_eq!(play.artwork()?.groups, ["areas-000-01", "areas-010-01"]);
    Arc::make_mut(&mut play.textures).insert("8x8-small".into(), "hd");
    let saved = play.encode(false)?;
    let mut copy = Play::new(&project);
    copy.import(&project, &saved)?;
    assert!(!copy.dirty());
    assert_eq!(copy.key, "8x8-small");
    assert_eq!(copy.pack, "areas-010-01");
    assert_eq!(copy.effective(), "hd");
    assert_eq!(copy.encode(false)?, saved);
    copy.toggle_archive();
    assert!(copy.dirty());
    assert!(copy.portable_artwork().is_err());
    copy.pick_pack("areas-000-01".into());
    copy.toggle_archive();
    assert!(!copy.groups["areas"]);
    assert_eq!(copy.enabled_archives(), 0);
    assert!(copy.partial.is_empty());
    Ok(())
}

#[test]
fn browser_zip_protocol_contains_only_portable_choices() -> Result<(), String> {
    let temp = tempfile::tempdir().unwrap();
    let project = fixture(temp.path());
    let mut play = Play::new(&project);
    play.disc = temp.path().join("disc");
    play.binary = temp.path().join("engine");
    play.game_data = Some(temp.path().join("private.json"));
    Arc::make_mut(&mut play.textures).insert("40x48-abcd".into(), "rework");
    let artwork = play.portable_artwork()?;
    let portable: serde_json::Value = serde_json::from_slice(&play.encode(false)?).unwrap();
    for (target, path, expected) in [
        (export::Target::Mix, "/mix", portable.clone()),
        (
            export::Target::Set("motion:bank-s0#7".into()),
            "/mix/subset",
            json!({"id":"motion:bank-s0#7","recipe":portable}),
        ),
    ] {
        let (endpoint, bytes) = target.request(&artwork)?;
        assert_eq!(endpoint, path);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
            expected
        );
        assert!(!String::from_utf8_lossy(&bytes).contains(temp.path().to_str().unwrap()));
    }
    Ok(())
}

#[test]
fn set_zip_resolves_only_the_selected_draws_and_preserves_the_full_mix() -> Result<(), String> {
    let temp = tempfile::tempdir().unwrap();
    let project = two_area_project(temp.path());
    let dir = project.root.join("bindings");
    fs::create_dir(&dir).unwrap();
    fs::write(
        dir.join("index.json"),
        json!({"version":1,"keys":["8x8-small","40x48-abcd"],"sets":[
            {"id":"area:010","name":"Area 010","kind":"Map","keys":[0,1],"shared":0}
        ]})
        .to_string(),
    )
    .unwrap();
    let mut play = Play::new(&project);
    play.open_asset("area:010")?;
    play.groups.insert("portraits".into(), false);
    Arc::make_mut(&mut play.textures).insert("portrait".into(), "hd");
    play.mix.insert("areas".into(), "rework");
    play.mix.insert("areas-010-01".into(), "hd");
    play.toggle_addon(ITEMS);
    assert!(play.portable_artwork().is_err());
    let (id, selected) = play.set_for_zip()?;
    assert_eq!(id, "area:010");
    assert_eq!(selected.groups, ["areas-000-01", "areas-010-01"]);
    assert!(selected.addons.is_empty() && selected.mix.is_empty() && selected.media.is_empty());
    assert_eq!(
        serde_json::json!(selected.textures),
        json!({"8x8-small":"hd","40x48-abcd":"rework"})
    );
    Arc::make_mut(&mut play.textures).insert("8x8-small".into(), "revamp");
    assert_eq!(
        serde_json::json!(play.set_for_zip()?.1.textures),
        json!({"40x48-abcd":"rework"})
    );
    assert_eq!(play.textures["portrait"], "hd");
    assert_eq!(play.mix["areas-010-01"], "hd");
    assert!(play.portable_artwork().is_err());
    Ok(())
}

#[test]
#[ignore = "requires BOF3_MODPACKS_ROOT with installed packs and the Studio CLI"]
fn installed_mix_and_single_set_export_verified_non_overwriting_zips() -> Result<(), String> {
    let temp = tempfile::tempdir().unwrap();
    let project = Project {
        root: crate::test_root(),
        mods: Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
        python: std::env::var_os("BOF3_STUDIO_PYTHON")
            .unwrap_or_else(|| "python3".into())
            .into(),
    };
    let mut play = Play::new(&project);
    play.open_asset("icon:panel-8")?;
    play.assign_set(Some("faithful"))?;
    play.apply_groups(vec![play.pack.clone()])?;
    let artwork = play.portable_artwork()?;
    let (id, selection) = play.set_for_zip()?;
    let set = export::Target::Set(id.to_owned());
    for (target, file, artwork) in [
        (set, "set.zip", selection),
        (export::Target::Mix, "mix.zip", artwork),
    ] {
        let output = temp.path().join(file);
        export::build(&project, &target, &artwork, &output)?;
        let saved = fs::read(&output).unwrap();
        assert!(saved.starts_with(b"PK\x03\x04"));
        assert!(saved.windows(11).any(|s| s == b"recipe.json"));
        assert!(saved.windows(5).any(|s| s == b"mods/"));
        assert!(export::build(&project, &target, &artwork, &output).is_err());
        assert_eq!(fs::read(output).unwrap(), saved);
    }
    Ok(())
}

#[test]
fn named_sets_require_explicit_groups_and_round_trip_as_plain_overrides() -> Result<(), String> {
    let temp = tempfile::tempdir().unwrap();
    let project = fixture(temp.path());
    let dir = project.root.join("bindings");
    fs::create_dir(&dir).unwrap();
    let mut play = Play::new(&project);
    assert!(play.bindings.is_none());
    let catalog = json!({"version":1,"keys":["portrait","40x48-abcd"],"sets":[
        {"id":"actor:ryu-young","name":"Ryu (young)","kind":"Character","keys":[0,1],"shared":0}
    ]});
    fs::write(dir.join("index.json"), catalog.to_string()).unwrap();
    play.select_page(Page::Sets);
    play.preview_set("hd");
    assert!(!play.dirty());
    play.preview_set("");
    assert_eq!(play.key, "40x48-abcd");
    assert_eq!(play.pack, "areas-000-01");
    play.groups.insert("areas".into(), false);
    assert!(play.assign_set(Some("hd")).is_err());
    assert!(play.textures.is_empty());
    assert!(!play.groups["areas"]);
    play.enable_set_groups();
    assert!(play.groups["areas"]);
    play.overrides
        .insert("revamp-portraits-01.pk4".into(), "local.pk4".into());
    assert!(play.assign_set(Some("hd")).is_err());
    play.overrides.clear();
    assert!(play.assign_set(Some("uninstalled")).is_err());
    play.assign_set(Some("hd"))?;
    assert!(play.dirty());
    let portable = play.encode(false)?;
    let recipe: serde_json::Value = serde_json::from_slice(&portable).unwrap();
    assert_eq!(
        recipe["textures"],
        json!({"portrait":"hd","40x48-abcd":"hd"})
    );
    assert!(recipe.get("sets").is_none());
    play.groups.insert("areas".into(), false);
    assert!(play.encode(false).is_err());
    assert!(play.command(&project).is_err());
    play.import(&project, &portable)?;
    assert!(!play.dirty());
    assert_eq!(play.encode(false)?, portable);
    assert!(play.bindings.is_none());
    play.select_page(Page::Sets);
    assert_eq!(play.effective(), "hd");
    play.assign_set(None)?;
    assert!(play.dirty());
    assert!(play.textures.is_empty());
    assert_eq!(play.effective(), "revamp");
    assert_eq!(play.mix["portraits"], "rework");
    play.assign_set(Some("hd"))?;
    assert!(!play.dirty());
    assert!(play.open_asset("actor:missing").is_err());
    assert!(!play.bindings.as_ref().unwrap().has_selection());
    assert!(play.set_for_zip().is_err());
    assert!(play.assign_set(Some("rework")).is_err());
    assert!(!play.dirty());
    play.open_asset("actor:ryu-young")?;
    assert_eq!(play.set_for_zip()?.0, "actor:ryu-young");
    Ok(())
}

#[test]
fn large_assignments_use_a_temporary_json_map_instead_of_long_arguments() -> Result<(), String> {
    let mut cmd = Command::new("studio");
    let mut textures = (0..128)
        .map(|i| (format!("8x8-{i:016x}"), "revamp".into()))
        .collect::<BTreeMap<_, _>>();
    assert!(texture_args(&mut cmd, &textures)?.is_none());
    assert_eq!(cmd.get_args().count(), 256);
    textures.insert("12x10-1234567890abcdef".into(), "hd".into());
    let mut cmd = Command::new("studio");
    let temp = texture_args(&mut cmd, &textures)?.unwrap();
    let path = temp.to_path_buf();
    let args = cmd.get_args().collect::<Vec<_>>();
    assert_eq!(args.len(), 2);
    assert_eq!(args[0], "--textures-json");
    assert_eq!(args[1], path);
    assert_eq!(
        serde_json::from_slice::<BTreeMap<String, String>>(&fs::read(&path).unwrap()).unwrap(),
        textures
    );
    drop(temp);
    assert!(!path.exists());
    Ok(())
}

#[test]
fn local_data_only_runs_in_modded_mode_and_stays_out_of_recipes() -> Result<(), String> {
    let temp = tempfile::tempdir().unwrap();
    let project = fixture(temp.path());
    let mut play = Play::new(&project);
    play.disc = temp.path().join("dialogue copy");
    fs::create_dir(&play.disc).unwrap();
    assert!(play.set_game_data(play.disc.clone()).is_err());
    let file = temp.path().join("private changes.json");
    fs::write(&file, b"{}").unwrap();
    play.set_game_data(file.clone())?;
    for mode in ["", "original", "media"] {
        play.control = mode;
        let (cmd, _) = play.command(&project)?;
        let args: Vec<_> = cmd.get_args().collect();
        assert!(
            args.windows(2)
                .any(|p| p[0] == "--disc" && p[1] == play.disc)
        );
        assert_eq!(
            args.windows(2)
                .any(|p| p[0] == "--game-data" && p[1] == file),
            mode.is_empty()
        );
    }
    play.control = "";
    for local in [true, false] {
        let bytes = play.encode(local)?;
        let json = String::from_utf8(bytes).unwrap();
        assert!(!json.contains("private changes") && !json.contains("dialogue copy"));
    }
    fs::remove_file(file).unwrap();
    assert!(play.command(&project).is_err());
    play.import(&project, &play.encode(false)?)?;
    assert!(play.game_data.is_none());
    assert!(play.command(&project).is_ok());
    Ok(())
}

#[test]
fn web_mix_roundtrips_and_launches_all_three_levels() -> Result<(), String> {
    let temp = tempfile::tempdir().unwrap();
    let project = fixture(temp.path());
    let mut play = Play::new(&project);
    assert_eq!(play.effective(), "rework");
    play.binary = std::env::current_exe().unwrap();
    let data = json!({"version":1,"edition":"revamp","profile":"balanced","groups":[],
        "mix":{"portraits":"rework","areas-000-01":"hd"},"addons":["illustrated-items"],"textures":{"40x48-abcd":"rework"}});
    play.import(&project, data.to_string().as_bytes())?;
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&play.encode(false)?).unwrap(),
        data
    );
    play.pick_pack("areas-000-01".into());
    assert_eq!(play.effective(), "rework");
    let dir = project.root.join("edits/items");
    fs::create_dir_all(dir.join("1")).unwrap();
    fs::write(dir.join("1/1.png"), b"").unwrap();
    let (command, _) = play.command(&project)?;
    let args: Vec<_> = command
        .get_args()
        .map(|arg| arg.to_str().unwrap())
        .collect();
    for pair in [
        ["--mix", "portraits=rework"],
        ["--mix", "areas-000-01=hd"],
        ["--texture", "40x48-abcd=rework"],
        ["--addon", ITEMS],
        ["--item-edits", dir.to_str().unwrap()],
    ] {
        assert!(args.windows(2).any(|w| w == pair));
    }
    assert!(!args.contains(&"--group"));
    play.control = "plain";
    play.output_filter = "fsr1";
    let (command, _) = play.command(&project)?;
    let args: Vec<_> = command
        .get_args()
        .map(|arg| arg.to_str().unwrap())
        .collect();
    assert_eq!(
        &args[5..],
        ["--output-filter", "fsr1", "--control", "plain"]
    );
    Ok(())
}

#[test]
fn invalid_mix_is_atomic_and_disabled_groups_are_omitted() -> Result<(), String> {
    let temp = tempfile::tempdir().unwrap();
    let project = fixture(temp.path());
    let mut play = Play::new(&project);
    let before = play.encode(false)?;
    for invalid in [
        json!({"groups":["areas"],"mix":{"portraits":"hd"}}),
        json!({"groups":["areas","areas"]}),
        json!({"mix":{"unknown":"rework"}}),
        json!({"textures":{"portrait":"unknown"}}),
        json!({"binary":"/tmp/path"}),
        json!({"media":null}),
        json!({"media":[]}),
        json!({"textures":{"unknown":"rework"}}),
    ] {
        let mut data = json!({"version":1,"edition":"hd","profile":"4x"});
        data.as_object_mut()
            .unwrap()
            .extend(invalid.as_object().unwrap().clone());
        assert!(play.import(&project, data.to_string().as_bytes()).is_err());
        assert_eq!(play.encode(false)?, before);
    }
    Arc::make_mut(&mut play.textures).insert("portrait".into(), "hd");
    play.groups.insert("portraits".into(), false);
    let art = play.artwork()?;
    assert!(art.mix.is_empty() && art.textures.is_empty());
    assert_eq!(art.groups, ["areas"]);
    play.groups.insert("areas".into(), false);
    assert!(play.encode(false).is_err());
    Ok(())
}

#[test]
fn imports_never_overwrite_an_earlier_choice_in_the_same_object() -> Result<(), String> {
    let temp = tempfile::tempdir().unwrap();
    let project = fixture(temp.path());
    let mut play = Play::new(&project);
    let before = play.encode(false)?;
    for field in [
        r#""mix":{"portraits":"hd","portraits":"rework"}"#,
        r#""textures":{"portrait":"hd","portrait":"revamp"}"#,
        r#""media":{"character":"clear","character":"warm"}"#,
    ] {
        let data = format!(r#"{{"version":1,"edition":"hd","profile":"4x",{field}}}"#);
        assert!(play.import(&project, data.as_bytes()).is_err());
        assert_eq!(play.encode(false)?, before);
    }
    Ok(())
}

#[test]
fn setup_preserves_display_and_local_edit_selection() -> Result<(), String> {
    let temp = tempfile::tempdir().unwrap();
    let project = fixture(temp.path());
    let mut play = Play::new(&project);
    let edits = project.root.join("edits");
    fs::create_dir_all(&edits).unwrap();
    let edit = edits.join("revamp-portraits-01.pk4");
    fs::write(&edit, b"").unwrap();
    play.set_override(edit.clone());
    play.filter = "bilinear";
    play.wide = "21_9";
    play.enable_items();
    assert!(play.dirty());
    play.saved = play.mix_snapshot();
    assert!(play.dirty());
    let setup = play.encode(true)?;
    assert!(!String::from_utf8_lossy(&setup).contains(temp.path().to_str().unwrap()));
    let mut next = Play::new(&project);
    next.import(&project, &setup)?;
    assert!(!next.dirty());
    assert_eq!(next.encode(true)?, setup);
    assert_eq!(next.overrides["revamp-portraits-01.pk4"], edit);
    assert!(next.addons[0].enabled);
    Ok(())
}
#[test]
fn portable_media_omits_local_edits_and_controls_ignore_it() -> Result<(), String> {
    let temp = tempfile::tempdir().unwrap();
    let project = fixture(temp.path());
    for path in [
        "audio/packs/xa/xa-voice-01.pk4",
        "audio/packs/banks/by-bank/bgm_opn.pk4",
        "movies/detail.pk4",
        "edits/music/demo.pk4",
        "edits/archives/AREA024.pk4",
    ] {
        let file = project.root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, []).unwrap();
    }
    let mut play = Play::new(&project);
    play.binary = std::env::current_exe().unwrap();
    let mut setup: serde_json::Value = serde_json::from_slice(&play.encode(true)?).unwrap();
    setup["media"] = json!({"audio":"xa+banks","xa":["voice"],"banks":["bgm"],"movie":"detail","tier":"720","scores":["demo"],"archives":["AREA024"]});
    play.import(&project, setup.to_string().as_bytes())?;
    let (command, _) = play.command(&project)?;
    let args: Vec<_> = command.get_args().map(|s| s.to_str().unwrap()).collect();
    for pair in [
        ["--audio", "xa+banks"],
        ["--xa", "voice"],
        ["--bank", "bgm"],
        ["--movie", "detail"],
        ["--opening-tier", "720"],
    ] {
        assert!(args.windows(2).any(|p| p == pair));
    }
    assert!(args.iter().any(|a| a.ends_with("demo.pk4")));
    assert!(args.windows(2).any(|p| p[0] == "--asset-file"
        && Path::new(p[1]) == project.root.join("edits/archives/AREA024.pk4")));
    let portable = play.encode(false)?;
    let mut mix: serde_json::Value = serde_json::from_slice(&portable).unwrap();
    assert_eq!(
        mix["media"],
        json!({"audio":"xa+banks","xa":["voice"],"banks":["bgm"],"movie":"detail","tier":"720"})
    );
    let mut other = Play::new(&project);
    other.import(&project, &portable)?;
    assert_eq!(portable, other.encode(false)?);
    for bad in [
        json!({"scores":["demo"]}),
        json!({"archives":["AREA024"]}),
        json!({"audio":"banks","xa":["voice"]}),
        json!({"tier":"720"}),
        json!({"audio":"xa","xa":["voice","voice"]}),
    ] {
        mix["media"] = bad;
        assert!(other.import(&project, mix.to_string().as_bytes()).is_err());
        assert_eq!(portable, other.encode(false)?);
    }
    let saved = play.encode(true)?;
    let mut loaded = Play::new(&project);
    loaded.import(&project, &saved)?;
    assert_eq!(saved, loaded.encode(true)?);
    play.control = "media";
    let (command, _) = play.command(&project)?;
    assert!(command.get_args().any(|s| s == "--media-only"));
    assert!(command.get_args().any(|s| s == "--asset-file"));
    assert!(!command.get_args().any(|s| s == "--edition"));
    play.control = "original";
    let (command, _) = play.command(&project)?;
    assert!(
        !command
            .get_args()
            .any(|s| s == "--score" || s == "--audio" || s == "--asset-file")
    );
    setup["media"]["archives"] = json!(["../outside"]);
    assert!(play.import(&project, setup.to_string().as_bytes()).is_err());
    setup["media"]["archives"] = json!([]);
    setup["media"]["scores"] = json!(["../../other"]);
    assert!(play.import(&project, setup.to_string().as_bytes()).is_err());
    Ok(())
}

#[test]
fn faithful_items_and_redraws_are_exclusive() -> Result<(), String> {
    let temp = tempfile::tempdir().unwrap();
    let project = fixture(temp.path());
    fs::write(
        project.mods.join("studio/art/faithful-items.toml"),
        "id='faithful-items'\nname='Faithful'\ndescription='Stock art'",
    )
    .unwrap();
    fs::write(project.root.join("addons/faithful-items.pk4"), []).unwrap();
    let mut p = Play::new(&project);
    p.toggle_addon(FAITHFUL_ITEMS);
    p.enable_items();
    assert_eq!(p.addons.iter().filter(|a| a.enabled).count(), 1);
    assert!(p.addons.iter().any(|a| a.enabled && a.id == ITEMS));
    p.toggle_addon(FAITHFUL_ITEMS);
    assert!(p.addons.iter().any(|a| a.enabled && a.id == FAITHFUL_ITEMS));
    assert_eq!(p.artwork()?.addons, [FAITHFUL_ITEMS]);
    let saved = p.encode(false)?;
    p.import(&project, &saved)?;
    assert_eq!(p.artwork()?.addons, [FAITHFUL_ITEMS]);
    let mut bad: serde_json::Value = serde_json::from_slice(&p.encode(true)?).unwrap();
    bad["artwork"]["addons"] = json!([FAITHFUL_ITEMS, ITEMS]);
    assert!(p.import(&project, bad.to_string().as_bytes()).is_err());
    Ok(())
}
