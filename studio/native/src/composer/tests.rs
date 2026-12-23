use super::*;
#[test]
fn empty_scene_round_trip() {
    let scene = Scene::default();
    let mut library = Library::default();
    let data = files::save_scene(&scene, &library.assets).unwrap();
    let output = Imports::default().open(&data, &mut library.assets).unwrap();
    assert!(scene == output);
}

use crate::sprites::data::{Frame, Sheet, Tag};
use image::{Rgba, RgbaImage};
use std::process::Command;

fn test_layer() -> Layer {
    Layer::new(
        "local:0",
        &catalog::Asset::imported("cue".to_owned(), "image/png", "image.png".into()),
    )
}

fn ready(c: &mut Composer, root: &Path) {
    let start = Instant::now();
    loop {
        c.update(root).unwrap();
        if !c.runtime.loading && !c.busy() {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "timeout waiting for a frame"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn timeline_respects_intro_window_offset_speed_and_fades() {
    let sheet = Sheet {
        id: "demo".into(),
        scale: 1,
        frames: [100, 100, 200, 300]
            .into_iter()
            .map(|duration| Frame {
                file: "0000.png".into(),
                name: "Idle".into(),
                duration,
                size: [4, 4],
                offset: [0, 0],
            })
            .collect(),
        tags: vec![Tag {
            name: "Idle".into(),
            from: 1,
            to: 3,
            loop_from: Some(2),
        }],
    };
    let seq = Sequence::new(&sheet, 0);
    let mut l = test_layer();
    l.start = 1.;
    l.rate = 2.;
    l.offset = 0.1;
    l.length = 3.;
    l.fade_in = 0.5;
    l.fade_out = 1.;
    assert_eq!(l.gain(0.9, 6.), 0.);
    assert_eq!(l.gain(1.25, 6.), 0.5);
    assert_eq!(l.gain(3.75, 6.), 0.25);
    assert_eq!(l.gain(4.1, 6.), 0.);
    assert_eq!(seq.pose(&l, 1.), Some(2));
    assert_eq!(seq.pose(&l, 1.1), Some(3));
    assert_eq!(seq.pose(&l, 1.25), Some(2));
    l.end = "stop".into();
    assert_eq!(seq.pose(&l, 1.25), None);
    l.end = "hold".into();
    assert_eq!(seq.pose(&l, 1.25), Some(3));
    let mut scene = Scene {
        layers: vec![l],
        selected: 0,
        time: 2.,
        ..Scene::default()
    };
    scene.select_frame(&seq, 2);
    assert_eq!(scene.time, 1.);
    assert_eq!(scene.layers[0].offset, 0.1);
}

#[test]
fn original_and_edition_wipe_share_one_canvas_and_png() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let red = Rgba([255, 0, 0, 255]);
    let green = Rgba([0, 255, 0, 255]);
    RgbaImage::from_pixel(4, 3, red)
        .save(root.join("a.png"))
        .unwrap();
    RgbaImage::from_pixel(4, 3, green)
        .save(root.join("b.png"))
        .unwrap();
    let mut c = Composer::default();
    c.library.insert(
        "scenes/index.json",
        Ok(br#"[["revamp","area009",24000,"Clearing",1,2,false,"a.png","b.png"]]"#.to_vec()),
    );
    c.add = Some("shot:area009:24000".into());
    c.scene.resolution = "640x480".into();
    c.scene.view = "split".into();
    c.scene.split = 25.;
    ready(&mut c, root);
    let output = files::png(c.runtime.output.as_ref().unwrap()).unwrap();
    let pin = c.pin(&Project::locate()).unwrap();
    assert_eq!(pin.label, "Scene Wipe · 0.000 s");
    assert!(
        matches!(pin.modern, Some(crate::compare::Source::Bytes(_, data)) if data.as_ref() == output.as_slice())
    );
    let img = image::load_from_memory(&output).unwrap().to_rgba8();
    assert_eq!(img.dimensions(), (640, 480));
    assert_eq!(img[(159, 240)], red);
    assert_eq!(img[(160, 240)], green);
    c.layer(|l| {
        l.hidden = true;
    });
    ready(&mut c, root);
    assert_eq!(
        &c.runtime.output.as_ref().unwrap().rgba()[..4],
        &[34, 40, 44, 255]
    );
}

#[test]
fn opaque_video_scales_rows_without_crossing_the_wipe() {
    let mut scene = Scene {
        view: "split".into(),
        split: 36.2,
        resolution: "640x480".into(),
        ..Scene::default()
    };
    let image = RgbaImage::from_fn(160, 120, |x, y| Rgba([x as u8, y as u8, 24, 255]));
    let surface = || render::Surface {
        data: image.as_raw(),
        width: image.width(),
        height: image.height(),
        layout: render::Layout::Fit,
    };
    let layer = test_layer();
    let mut img = render::background(&scene);
    render::draw(&mut img, &scene, &layer, surface(), false);
    assert_eq!(img[(231, 478)], Rgba([34, 40, 44, 255]));
    assert_eq!(img[(232, 478)], image[(58, 119)]);
    scene.split = 36.1;
    render::draw(&mut img, &scene, &layer, surface(), true);
    assert_eq!(img[(0, 0)], image[(0, 0)]);
    assert_eq!(img[(230, 27)], image[(57, 6)]);
    assert_eq!(img[(231, 27)], Rgba([34, 40, 44, 255]));
    assert_eq!(img[(639, 479)], image[(159, 119)]);
}

#[test]
fn transform_flip_and_blend_preserve_alpha() {
    let pixels = [255, 0, 0, 255, 0, 255, 0, 255];
    let mut l = test_layer();
    l.flip = true;
    l.y = 0.5;
    let scene = Scene {
        resolution: "640x480".into(),
        ..Scene::default()
    };
    let surface = || render::Surface {
        data: &pixels,
        width: 2,
        height: 1,
        layout: render::Layout::Texture(false),
    };
    let mut img = render::background(&scene);
    render::draw(&mut img, &scene, &l, surface(), false);
    assert_eq!(img[(319, 240)], Rgba([0, 255, 0, 255]));
    assert_eq!(img[(320, 240)], Rgba([255, 0, 0, 255]));
    l.flip = false;
    l.blend = "screen".into();
    render::draw(&mut img, &scene, &l, surface(), false);
    assert_eq!(img[(320, 240)], Rgba([255, 255, 0, 255]));
    l.blend = "difference".into();
    render::draw(&mut img, &scene, &l, surface(), false);
    assert_eq!(img[(320, 240)], Rgba([255, 0, 0, 255]));
}

#[test]
fn editable_json_remaps_shared_imports_and_rejects_malformed_layers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local.png");
    RgbaImage::from_pixel(8, 4, Rgba([255, 0, 0, 127]))
        .save(&path)
        .unwrap();
    let mut c = Composer::default();
    c.import(vec![path.clone()]).unwrap();
    c.duplicate();
    c.layer(|l| {
        l.x = 12.;
        l.fade_in = 0.25;
        l.volume = 0.;
    });
    c.scene.time = 1.5;
    let bytes = files::save_scene(&c.scene, &c.library.assets).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["layers"][1]["fadeIn"], 0.25);
    assert_eq!(doc["loop"], true);
    assert_eq!(doc["imports"].as_array().unwrap().len(), 1);
    let next = c.imports.open(&bytes, &mut c.library.assets).unwrap();
    assert_eq!(next.time, 1.5);
    assert_eq!(next.selected, 1);
    assert_ne!(next.layers[0].asset, c.scene.layers[0].asset);
    assert_eq!(next.layers[0].asset, next.layers[1].asset);
    let embedded = c.library.assets[&next.layers[0].asset]
        .path(dir.path(), "")
        .unwrap();
    assert_eq!(
        storage::read(path).unwrap(),
        storage::read(embedded).unwrap()
    );
    for (field, bad) in [
        ("scale", serde_json::json!(0)),
        ("blend", serde_json::json!("bogus")),
        ("left", serde_json::json!("revamp")),
        ("asset", serde_json::json!("local:99")),
    ] {
        let mut broken = doc.clone();
        broken["layers"][0][field] = bad;
        let size = c.library.assets.len();
        let data = serde_json::to_vec(&broken).unwrap();
        assert!(c.imports.open(&data, &mut c.library.assets).is_err());
        assert_eq!(c.library.assets.len(), size);
    }
}

#[test]
fn history_groups_numeric_input_and_restores_selection() {
    let mut c = Composer::default();
    c.scene.layers.push(test_layer());
    c.scene.selected = 0;
    c.clean = c.scene.clone();
    c.seek(2.);
    assert!(!c.dirty());
    for text in ["-", "-1", "-10", "-100"] {
        c.input(edit::Field::Number(0), text.into());
    }
    c.commit();
    assert!(c.dirty());
    assert_eq!(c.undo.len(), 1);
    assert_eq!(c.scene.layers[0].x, -100.);
    c.duplicate();
    c.reorder(-1);
    assert_eq!(c.scene.selected, 0);
    c.history(false);
    assert_eq!(c.scene.selected, 1);
    c.history(false);
    c.history(false);
    assert!(!c.dirty());
    c.history(true);
    assert_eq!(c.scene.layers[0].x, -100.);
    c.remove();
    assert!(c.scene.current().is_none());
    assert!(c.redo.is_empty());
}

fn soundtrack(root: &Path) -> Composer {
    let path = root.join("sample.wav");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 44100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(&path, spec).unwrap();
    for _ in 0..4410 {
        w.write_sample(10_000i16).unwrap();
    }
    w.finalize().unwrap();
    let mut c = Composer::default();
    c.import(vec![path]).unwrap();
    c.scene.resize(0.4);
    c.scene.resolution = "640x480".into();
    ready(&mut c, root);
    c
}

#[test]
fn mix_is_sample_aligned_and_respects_delay_mute_and_repeat() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut c = soundtrack(root);
    c.layer(|l| {
        l.volume = 50.;
        l.start = 0.1;
        l.end = "loop".into();
    });
    c.duplicate();
    c.layer(|l| {
        l.start = 0.;
        l.volume = 100.;
        l.end = "stop".into();
    });
    let samples = sound::mix(
        root,
        &c.library.assets,
        &c.scene,
        &c.runtime.sounds,
        0.,
        0.4,
    )
    .unwrap();
    assert_eq!(samples.len(), 35280);
    assert_eq!(&samples[0..2], &[10000, 10000]);
    assert_eq!(&samples[8820..8822], &[5000, 5000]);
    assert_eq!(&samples[26460..26462], &[5000, 5000]);
    c.layer(|l| l.hidden = true);
    let muted = sound::mix(
        root,
        &c.library.assets,
        &c.scene,
        &c.runtime.sounds,
        0.,
        0.4,
    )
    .unwrap();
    assert_eq!(&muted[0..2], &[0, 0]);
}

#[test]
fn desktop_webm_contains_mixed_audio_and_the_composited_frame() {
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("result.webm");
    let mut c = soundtrack(root);
    let first = RgbaImage::from_pixel(640, 480, Rgba([250, 8, 7, 255]));
    let second = RgbaImage::from_pixel(640, 480, Rgba([7, 8, 250, 255]));
    let mix = |scene| sound::Mix {
        root,
        library: &c.library.assets,
        clips: &c.runtime.sounds,
        scene,
    };
    let mut rec = record::Recorder::create(mix(&c.scene), path.clone()).unwrap();
    rec.frame(&crate::ui::pixels(&first), mix(&c.scene))
        .unwrap();
    let mut midway = c.scene.clone();
    midway.time = 0.2;
    let mut end = midway.clone();
    end.time = 0.4;
    rec.frame(&crate::ui::pixels(&second), mix(&midway))
        .unwrap();
    rec.frame(&crate::ui::pixels(&second), mix(&end)).unwrap();
    let mut finish = rec.finish().unwrap();
    let start = Instant::now();
    loop {
        if let Some(result) = finish.take() {
            result.unwrap();
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(8));
        std::thread::sleep(Duration::from_millis(10));
    }
    let stream = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name,width,height",
            "-of",
            "json",
        ])
        .arg(&path)
        .output()
        .unwrap();
    let data: serde_json::Value = serde_json::from_slice(&stream.stdout).unwrap();
    assert_eq!(data["streams"][0]["codec_name"], "vp9");
    assert_eq!(data["streams"][0]["width"], 640);
    assert_eq!(data["streams"][0]["height"], 480);
    assert_eq!(data["streams"][1]["codec_name"], "opus");
    c.replace(Scene::default());
    c.import(vec![path]).unwrap();
    c.scene.resolution = "640x480".into();
    ready(&mut c, root);
    assert!(c.runtime.output.as_ref().unwrap().rgba()[0] > 210);
    c.seek(0.3);
    ready(&mut c, root);
    assert!(c.runtime.output.as_ref().unwrap().rgba()[2] > 210);
}

#[test]
fn prepared_catalog_starter_and_bookmark() {
    let Some(path) = std::env::var_os("BOF3_MODPACKS_ROOT") else {
        return;
    };
    let root = Path::new(&path);
    let mut c = Composer::default();
    let start = Instant::now();
    while !c.startup(root) {
        assert!(start.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(c.library.errors.is_empty(), "{:?}", c.library.errors);
    for &(group, name) in &catalog::GROUPS {
        if group != Group::Import {
            assert!(
                c.library.assets.values().any(|a| a.group == group),
                "Missing {name}"
            );
        }
    }
    ready(&mut c, root);
    assert_eq!(c.scene.layers.len(), 3);
    assert!(c.runtime.output.is_some());
    assert!(!c.dirty());
    c.open_selection(Some("bplchar_bpld012-s0"), None, Some("0"), Some("3"));
    ready(&mut c, root);
    assert_eq!(c.scene.layers.len(), 1);
    let sheet = &c.runtime.sheets[&c.scene.layers[0].asset];
    assert_eq!(
        Sequence::new(sheet, 0).pose(&c.scene.layers[0], c.scene.time),
        Some(3)
    );
    c.open_selection(None, Some("93"), None, None);
    ready(&mut c, root);
    assert!(c.scene.current().unwrap().asset.starts_with("spell:"));
    assert!(c.scene.duration > 0.1);
    c.edit(|scene| scene.view = "split".into());
    ready(&mut c, root);
    let output = files::save_scene(&c.scene, &c.library.assets).unwrap();
    let opened = c.imports.open(&output, &mut c.library.assets).unwrap();
    assert!(opened == c.scene);
}

#[test]
fn old_camera_keys_require_one_matching_route() {
    let mut library = Library::default();
    library.insert(
        "scenes/index.json",
        Ok(br#"[
            ["lamps","area090",2500,"Camp",1,2,false,"auto.png","lamps.png"],
            ["field","area090",2500,"Camp",1,2,false,"north/a.png","north/b.png"],
            ["field","area090",2500,"Camp",1,2,false,"south/a.png","south/b.png"]
        ]"#
        .to_vec()),
    );
    assert_eq!(library.assets.len(), 3);
    for (key, asset) in &library.assets {
        let layer = Layer::new(key, asset);
        assert_eq!(layer.left, "control");
        assert_ne!(layer.left, layer.right);
    }
    let mut layer = test_layer();
    layer.asset = "shot:area090:2500".into();
    layer.left = "original".into();
    layer.right = "lamps".into();
    let mut scene = Scene {
        layers: vec![layer],
        ..Scene::default()
    };
    let save = |scene: &Scene| {
        let mut serialized = serde_json::to_value(scene).unwrap();
        serialized["imports"] = serde_json::json!([]);
        serde_json::to_vec(&serialized).unwrap()
    };
    let mut imports = Imports::default();
    let migrated = imports.open(&save(&scene), &mut library.assets).unwrap();
    assert_eq!(migrated.layers[0].left, "control");
    assert!(
        migrated.layers[0]
            .asset
            .starts_with("shot:area090:2500:lamps:")
    );
    scene.layers[0].right = "field".into();
    let error = imports
        .open(&save(&scene), &mut library.assets)
        .err()
        .unwrap();
    assert!(error.contains("Multiple camera routes"));
}
