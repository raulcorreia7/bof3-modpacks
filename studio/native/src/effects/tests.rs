use super::catalog::spells;
use serde_json::{Value, json};
use std::{fs, path::Path};

fn write(root: &Path, path: &str, data: Value) {
    let dest = root.join(path);
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    fs::write(dest, data.to_string()).unwrap();
}

#[test]
fn random_cast_uses_resolved_archive_and_never_its_shared_ids() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(
        root,
        "spells/index.json",
        json!({
            "effects": [
                {"archive":"MAGIC080.EMI", "abilities":[
                    {"id":36, "name":"Recall", "selection":27},
                    {"id":80, "name":"Noting", "selection":27}
                ],"textures":[]},
                {"archive":"MAGIC094.EMI", "abilities":[{"id":94,"name":"Frost","selection":20}],
                 "textures":[{"path":"frost.png","slot":4,"views":[
                     {"path":"frost.png","clut":[0,506],"depth":8}
                 ]}]}
            ],"unassigned":[]
        }),
    );
    write(
        root,
        "casts/index.json",
        json!({
            "casts":[{"id":36,"ids":[36],"sharedIds":[36,80],"name":"Recall","selection":27,
                      "declaredArchive":"MAGIC080.EMI","archive":"MAGIC094.EMI",
                      "resolvedId":94,"resolvedName":"Frost","resolvedSelection":20,
                      "proof":"caster=0 selector=3 ability=36 resolved=94","path":"036.png","tick":7306}],
            "missing":[{"ids":[80],"archive":"MAGIC080.EMI","reason":"Field-only action."}]
        }),
    );
    let cards = spells(root).unwrap();
    let recall = &cards[0];
    assert_eq!(
        recall.capture.as_ref().unwrap().0,
        root.join("casts/036.png")
    );
    assert_eq!(recall.family, "MAGIC094");
    assert!(recall.detail.contains("Frost #094"));
    assert!(recall.search.contains("magic080"));
    assert_eq!(recall.art[0].source, root.join("spells/frost.png"));
    assert!(cards[1].capture.is_none());
    assert!(cards[1].detail.contains("Field-only"));
    assert!(cards[2].capture.is_none());
}

#[test]
fn proof_excludes_aliases_and_wrong_id_archive_or_selection() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(
        root,
        "spells/index.json",
        json!({
            "effects": [{"archive":"MAGIC093.EMI", "abilities":[
                {"id":93,"name":"Inferno","selection":103},{"id":195,"name":"Inferno","selection":103}
            ],"textures":[]}],"unassigned":[]
        }),
    );
    let first = json!({"id":93,"name":"Inferno","selection":103,"archive":"MAGIC093.EMI",
                       "ids":[93,195],"proof":"ability=93","path":"093.png","tick":7426});
    let mut second = json!({"id":195,"name":"Inferno","selection":103,"archive":"MAGIC093.EMI",
                            "ids":[195],"proof":"ability=195","path":"195.png","tick":7418});
    for (field, bad) in [
        ("proof", json!("ability=1950")),
        ("declaredArchive", json!("MAGIC080.EMI")),
        ("selection", json!(102)),
    ] {
        let mut invalid = second.clone();
        invalid[field] = bad;
        write(root, "casts/index.json", json!({"casts":[first,invalid]}));
        assert!(spells(root).unwrap()[1].capture.is_none(), "{field}");
    }
    second["clip"] = json!("195.webm");
    fs::write(root.join("casts/195.webm"), []).unwrap();
    write(root, "casts/index.json", json!({"casts":[first,second]}));
    let cards = spells(root).unwrap();
    assert_eq!(
        cards[1].capture.as_ref().unwrap().0,
        root.join("casts/195.png")
    );
    assert_eq!(
        cards[1].clip.as_ref().unwrap().original,
        root.join("casts/195.webm")
    );
}

#[test]
fn shared_draws_keep_each_direct_id_and_choice_of_installed_editions() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let key = "2x1-0123456789abcdef";
    write(
        root,
        "spells/index.json",
        json!({
            "effects": [{"archive":"MAGIC093.EMI", "abilities":[
                {"id":93,"name":"Inferno","selection":103},{"id":195,"name":"Inferno","selection":103}
            ],"textures":[]}],"unassigned":[]
        }),
    );
    write(
        root,
        "casts/index.json",
        json!({
            "casts":[{"id":93,"name":"Inferno","selection":103,"archive":"MAGIC093.EMI",
                      "proof":"ability=93","path":"093.png","tick":7426},
                     {"id":195,"name":"Inferno","selection":103,"archive":"MAGIC093.EMI",
                      "proof":"ability=195","path":"195.png","tick":7418}]
        }),
    );
    let report = json!({"status":"matched","banks":[{
        "slot":4,"paletteSlot":5,"depth":8,"page":[832,256],"clut":[0,506],
        "draws":[{"key":key,"pack":"faithful-dauna-03","width":2,"height":1,"stp":1,"uv":[64,64]},
                 {"key":key,"pack":"faithful-dauna-03","width":2,"height":1,"stp":1,"uv":[65,64]},
                 {"key":key,"pack":"faithful-../../unrelated","width":2,"height":1,"stp":1,"uv":[0,0]}]
    }]});
    write(
        root,
        "spells/draws.json",
        json!({"casts":{"93":report,"195":report,"999":report}}),
    );
    let aliases = super::spell_keys(root);
    assert_eq!(aliases.len(), 1);
    assert_eq!(
        aliases[key],
        [(93, "Inferno".into()), (195, "Inferno".into())]
    );
    let project = crate::Project {
        root: root.into(),
        mods: root.into(),
        python: "python".into(),
    };
    for (folder, scale, red) in [
        ("originals/faithful-dauna-03", 1, 15),
        ("editions/revamp/upscaled/revamp-dauna-03", 4, 42),
        ("editions/bicubic/upscaled/bicubic-dauna-03", 4, 77),
    ] {
        fs::create_dir_all(root.join(folder)).unwrap();
        image::RgbaImage::from_pixel(2 * scale, scale, image::Rgba([red, 0, 0, 255]))
            .save(root.join(folder).join(format!("{key}.png")))
            .unwrap();
    }
    let mut effects = super::Effects::new(&project);
    for query in ["93", "#093"] {
        effects.query = query.into();
        effects.filter();
        assert_eq!(effects.filtered.len(), 1);
        assert_eq!(effects.current().unwrap().cast_id, Some(93));
    }
    effects.query = "magic093".into();
    effects.group = super::KEYS.into();
    effects.filter();
    assert_eq!(effects.filtered.len(), 2);
    assert_eq!(
        effects.reference.as_ref().unwrap().as_ref().unwrap().size(),
        (2, 1)
    );
    assert_eq!(
        effects.preview.as_ref().unwrap().as_ref().unwrap().rgba()[0],
        42
    );
    effects.select_edition("bicubic".into());
    effects.choose(1);
    let image = effects.preview.as_ref().unwrap().as_ref().unwrap();
    assert_eq!((image.size(), image.rgba()[0]), ((8, 4), 77));
    effects.open_draw(2);
    assert!(matches!(effects.preview, Some(Err(_))));
    assert!(effects.reference.is_none());
}

#[test]
fn changing_between_sheets_and_draws_tracks_slot_and_clut_in_both_directions() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(
        root,
        "spells/index.json",
        json!({
            "effects": [{"archive":"MAGIC120.EMI", "abilities":[
                {"id":120,"name":"Whelp Breath","selection":16}
            ],"textures":[
                {"slot":5,"path":"a.png","views":[
                    {"path":"a.png","depth":4,"palette_slot":7,"clut":[16,506]},
                    {"path":"b.png","depth":4,"palette_slot":7,"clut":[32,506]}
                ]},
                {"slot":6,"path":"c.png","views":[
                    {"path":"c.png","depth":4,"palette_slot":7,"clut":[0,506]},
                    {"path":"d.png","depth":4,"palette_slot":7,"clut":[32,506]}
                ]}
            ]}],"unassigned":[]
        }),
    );
    write(
        root,
        "casts/index.json",
        json!({"casts":[
        {"id":120,"name":"Whelp Breath","selection":16,"archive":"MAGIC120.EMI",
         "proof":"ability=120","path":"120.png","tick":7350}]}),
    );
    let bank = |slot: u16, offset: u16| {
        json!({"slot":slot,"paletteSlot":7,"depth":4,
        "page":[832,256],"clut":[offset,506],"draws":[{"key":"1x1-0123456789abcdef",
            "pack":"faithful-spells-01","width":1,"height":1,"uv":[0,0],"stp":0}]})
    };
    write(
        root,
        "spells/draws.json",
        json!({"casts":{"120":{"status":"matched",
        "banks":[bank(6,0),bank(5,32),bank(5,16)]}}}),
    );
    let project = crate::Project {
        root: root.into(),
        mods: root.into(),
        python: "python".into(),
    };
    let mut effects = super::Effects::new(&project);
    effects.open_draw(0);
    assert_eq!(effects.variant, 2);
    effects.select_sheet(1, false);
    assert_eq!(effects.matching_draw(effects.current().unwrap()), Some(1));
    effects.select_sheet(0, false);
    assert_eq!(effects.matching_draw(effects.current().unwrap()), Some(2));
    effects.select_sheet(3, false);
    assert_eq!(effects.matching_draw(effects.current().unwrap()), None);
}

#[test]
fn item_links_select_exact_codes_and_keep_search_working() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let item = |id: u16, category: usize, name: &str| {
        let original = format!("original/{category}-{id}.png");
        let faithful = format!("faithful/{category}-{id}.png");
        for path in [&original, &faithful] {
            let dest = root.join("items").join(path);
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]))
                .save(dest)
                .unwrap();
        }
        json!({
            "id": id,
            "category": category,
            "name": name,
            "path": format!("source/{category}-{id}.png"),
            "source": format!("master/{category}-{id}.svg"),
            "cell": id,
            "original": original,
            "faithful": faithful
        })
    };
    write(
        root,
        "items/index.json",
        json!([
            item(30, 0, "Clone Long"),
            item(3, 0, "Potion"),
            item(0, 0, "Zero"),
            item(30, 1, "Clone Other")
        ]),
    );
    let project = crate::Project {
        root: root.into(),
        mods: root.into(),
        python: "python".into(),
    };
    let mut effects = super::Effects::new(&project);
    effects.inventory = true;
    effects.query = "0/3".into();
    effects.group = super::ALL.into();
    effects.filter();
    assert_eq!(effects.filtered.len(), 1);
    assert_eq!(effects.current().unwrap().code, "0/3");
    effects.query = "potion".into();
    effects.filter();
    assert_eq!(effects.filtered.len(), 1);
    assert_eq!(effects.current().unwrap().name, "Potion");

    effects.inventory = false;
    effects.open_item("0/3");
    assert!(effects.inventory);
    assert_eq!(effects.query, "0/3");
    assert_eq!(effects.filtered.len(), 1);
    assert_eq!(effects.current().unwrap().code, "0/3");
    assert_eq!(effects.mode, super::Mode::Faithful);
    assert!(effects.compare);
    assert!(matches!(effects.reference, Some(Ok(_))));
    assert!(matches!(effects.preview, Some(Ok(_))));
    effects.open_item("0/0");
    assert_eq!(effects.filtered.len(), 1);
    assert_eq!(effects.current().unwrap().code, "0/0");
    effects.open_item("1/3");
    assert!(effects.filtered.is_empty());
    assert!(effects.current().is_none());

    effects.items = Ok(vec![]);
    effects.open_item("0/3");
    assert!(effects.filtered.is_empty());
    effects.open_item("0/0");
    assert!(effects.current().is_none());
    effects.load(&project);
    assert_eq!(effects.filtered.len(), 1);
    assert_eq!(effects.current().unwrap().code, "0/0");
    assert_eq!(effects.mode, super::Mode::Faithful);

    let mut effects = super::Effects::new(&project);
    assert!(effects.inventory);
    effects.open_cast(93);
    assert!(!effects.inventory);
    assert!(effects.filtered.is_empty());
    effects.load(&project);
    assert!(!effects.inventory);
    assert!(effects.filtered.is_empty());
    assert!(effects.current().is_none());
}

#[test]
fn cast_links_select_exact_codes_after_tab_switches() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(
        root,
        "spells/index.json",
        json!({
            "effects": [{
                "archive": "MAGIC093.EMI",
                "abilities": [
                    {"id": 93, "name": "Inferno", "selection": 103},
                    {"id": 0, "name": "Zero", "selection": 1},
                    {"id": 30, "name": "Clone", "selection": 2}
                ],
                "textures": []
            }],
            "unassigned": []
        }),
    );
    let project = crate::Project {
        root: root.into(),
        mods: root.into(),
        python: "python".into(),
    };
    let mut effects = super::Effects::new(&project);
    assert!(!effects.inventory);
    effects.open_cast(0);
    assert!(!effects.inventory);
    assert_eq!(effects.query, "#000");
    assert_eq!(effects.filtered.len(), 1);
    assert_eq!(effects.current().unwrap().code, "#000");
    effects.open_items();
    assert!(effects.inventory);
    effects.open_cast(93);
    assert!(!effects.inventory);
    assert_eq!(effects.query, "#093");
    assert_eq!(effects.filtered.len(), 1);
    assert_eq!(effects.current().unwrap().code, "#093");
    effects.open_cast(93);
    assert_eq!(effects.current().unwrap().code, "#093");
}
