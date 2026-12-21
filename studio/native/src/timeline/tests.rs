use super::*;
use serde_json::{Value, json};

fn quad() -> Value {
    json!({"layer":"effect","texture":0,"mode":2,"sprite":true,
        "vertices":[[0,0,0,0,128,128,128],[2,0,2,0,128,128,128],[0,2,0,2,128,128,128],[2,2,2,2,128,128,128]],
        "indices":[0,1,2,2,1,3]})
}

fn scene() -> Value {
    let key = "2x2-0123456789abcdef";
    json!({"version":1,"id":1,"width":2,"height":2,"firstTick":32,"stride":2,"fps":30,"poster":0,
        "textures":[{"key":key,"pack":"","width":2,"height":2,"stp":"CQ==","source":format!("draw-stream/textures/{key}.png")}],
        "frames":[[quad()],[]]})
}

fn parse(data: &Value) -> Result<Sequence, String> {
    Sequence::parse(1, &serde_json::to_vec(data).unwrap())
}

#[test]
fn rejects_bad_references_before_painting() {
    let mut scene = scene();
    assert!(parse(&scene).is_ok());
    scene["frames"][0][0]["indices"][2] = json!(4);
    assert!(parse(&scene).is_err());
    scene["frames"][0][0] = quad();
    scene["textures"][0]["source"] = json!("draw-stream/../bad.png");
    assert!(parse(&scene).is_err());
    scene["textures"][0]["source"] = json!("draw-stream/textures/2x2-0123456789abcdef.png");
    scene["textures"][0]["stp"] = json!("");
    assert!(parse(&scene).is_err());
    let index = br#"{"version":1,"casts":[{"id":1,"path":"../001.json","draws":1,"frames":2}]}"#;
    assert!(Catalog::parse(index).is_err());
}

#[test]
fn points_and_layer_visibility_restore_the_backdrop() {
    let mut document = scene();
    let points = STANDARD.encode([1, 0, 0, 0, 99, 50, 21]);
    document["frames"][0][0] = json!({"layer":"primitive","mode":0,"texture":null,"points":points,"vertices":[],"indices":[]});
    let stream = parse(&document).unwrap();
    let mut layer = Layer::new(&stream, 4);
    assert!(layer.render(&stream, 0, &[], [true; 3]));
    let rgb = layer.pixels.rgba();
    assert_eq!(&rgb[4 * 4..4 * 5], &[99, 50, 21, 255]);
    assert!(!layer.render(&stream, 0, &[], [true; 3]));
    assert!(layer.render(&stream, 0, &[], [true, true, false]));
    assert_eq!(&layer.pixels.rgba()[4 * 4..4 * 5], &rgb[..4]);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "reads BOF3_DRAW_ROOT with draw-stream and project textures"]
fn prepared_draw_streams_and_sound() {
    use std::{thread, time::Instant};
    let root = std::env::var_os("BOF3_DRAW_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(crate::test_root);
    let catalog =
        Catalog::parse(&std::fs::read(root.join("draw-stream/index.json")).unwrap()).unwrap();
    let mut entries: Vec<_> = catalog.paths.into_iter().collect();
    entries.sort();
    let focus = std::env::var("BOF3_DRAW_ID")
        .ok()
        .and_then(|s| s.parse::<u16>().ok());
    let all = std::env::var_os("BOF3_DRAW_BENCH").is_some();
    for (id, path) in entries {
        if focus.is_some_and(|cast| id != cast) {
            continue;
        }
        let started = Instant::now();
        let data = std::fs::read(root.join("draw-stream").join(path)).unwrap();
        let stream = Sequence::parse(id, &data).unwrap_or_else(|e| panic!("cast {id} · {e}"));
        let mut p = Playback::new(stream, &root);
        while !p.ready() || p.transport.loading() {
            p.poll(&root, "revamp", &[], false, |_| None).unwrap();
            assert!(started.elapsed().as_secs() < 30);
            thread::yield_now();
        }
        let loaded = started.elapsed();
        assert_eq!(
            p.transport.audible(),
            p.stream.audio.is_some(),
            "{}",
            p.transport.note
        );
        assert!(!p.paint());
        let (a, b) = p.pair();
        assert_eq!(a.size(), (320, 240));
        assert_eq!(b.size(), (1280, 960));
        let rgba = b.rgba();
        if id == 93 {
            assert_eq!(p.stream.len(), 321);
            assert_eq!(p.stream.tick(p.stream.poster), 7426);
            assert_eq!(p.keys().len(), 3);
            assert!(rgba.as_chunks::<4>().0.iter().any(|p| p != &rgba[..4]));
        }
        if let Some(dir) = std::env::var_os("BOF3_DRAW_SNAPSHOT") {
            for (name, pixels) in [("legacy", a), ("edition", b)] {
                let (w, h) = pixels.size();
                image::save_buffer(
                    PathBuf::from(&dir).join(format!("{id:03}-{name}.png")),
                    &pixels.rgba(),
                    w,
                    h,
                    image::ColorType::Rgba8,
                )
                .unwrap();
            }
        }
        let mut times = vec![];
        if all {
            for i in 0..p.stream.len() {
                let start = Instant::now();
                p.transport.seek(&p.stream, i);
                p.paint();
                times.push(start.elapsed().as_micros());
            }
        }
        times.sort();
        eprintln!(
            "cast {id:03} · {} frames · {loaded:?} load · {} / {} variants · {} µs mean, {} µs p95",
            p.stream.len(),
            p.replacements(),
            p.stream.textures.len(),
            times.iter().sum::<u128>() / times.len().max(1) as u128,
            times
                .get(times.len() * 95 / 100)
                .copied()
                .unwrap_or_default()
        );
    }
}

#[test]
fn shared_edges_clip_and_signed_winding_have_single_coverage() {
    let mut scene = scene();
    let mut solid = quad();
    solid["texture"] = Value::Null;
    solid["clip"] = json!([0, 0, 1, 2]);
    solid["indices"] = json!([2, 1, 0, 3, 1, 2]);
    scene["frames"][0][0] = solid;
    let stream = parse(&scene).unwrap();
    let mut layer = Layer::new(&stream, 1);
    let bg = layer.pixels.rgba();
    assert!(layer.render(&stream, 0, &[], [true; 3]));
    let rgb = layer.pixels.rgba();
    for row in rgb.as_chunks::<8>().0 {
        assert_eq!(&row[..4], &[bg[0] + 128, bg[1] + 128, bg[2] + 128, 255]);
        assert_eq!(&row[4..], &bg[..4]);
    }
    assert!(layer.render(&stream, 1, &[], [true; 3]));
    assert_eq!(layer.pixels.rgba(), bg);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn stp_holes_and_drafts_are_independent_of_the_legacy_image() {
    use image::{Rgba, RgbaImage};
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let stream = parse(&scene()).unwrap();
    let path = root.join(&stream.textures[0].source);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut native = RgbaImage::from_pixel(2, 2, Rgba([40, 20, 10, 255]));
    native[(0, 1)][3] = 0;
    native.save(path).unwrap();
    let mut p = Playback::new(stream, root);
    let bg = p.pair().0.rgba();
    let open = |p: &mut Playback, edits| {
        let start = std::time::Instant::now();
        p.reload();
        while !p.ready() {
            p.poll(root, "revamp", &[], edits, |_| {
                Some(RgbaImage::from_pixel(8, 8, Rgba([3, 5, 7, 255])))
            })
            .unwrap();
            assert!(start.elapsed().as_secs() < 5);
            std::thread::yield_now();
        }
    };
    open(&mut p, false);
    let left = p.pair().0.rgba();
    let edition = p.pair().1.rgba();
    let signature = p.pair().0.signature();
    assert_eq!(&left[..4], &[bg[0] + 40, bg[1] + 20, bg[2] + 10, 255]);
    assert_eq!(&left[4..8], &[40, 20, 10, 255]);
    assert_eq!(&left[8..12], &bg[..4]);
    assert_eq!(&left[12..16], &left[..4]);
    open(&mut p, true);
    assert_eq!(p.pair().0.signature(), signature);
    assert_eq!(p.edited(), 1);
    assert_eq!(
        &p.pair().1.rgba()[..4],
        &[bg[0] + 3, bg[1] + 5, bg[2] + 7, 255]
    );
    open(&mut p, false);
    assert_eq!(p.pair().0.signature(), signature);
    assert_eq!(p.pair().1.rgba(), edition);
    assert_eq!(p.edited(), 0);
}

#[test]
fn alternate_particle_alphabets_replay_identically() {
    let bytes = [1, 0, 0, 0, 251, 255, 255];
    let mut document = scene();
    for alphabet in [STANDARD, URL_SAFE] {
        let points = alphabet.encode(bytes);
        document["frames"][0][0] = json!({"layer":"primitive","mode":0,"texture":null,"points":points,"vertices":[],"indices":[]});
        let stream = parse(&document).unwrap();
        assert_eq!(stream.frames[0][0].points, bytes);
    }
}

#[test]
fn view_change_carries_frame_loop_rate_and_muted_level() {
    let stream = parse(&scene()).unwrap();
    let mut transport = Transport::new(&stream, Path::new("."));
    assert_eq!(transport.state().frame, None);
    transport.seek(&stream, 1);
    transport.speed(&stream, 0.5);
    transport.volume(0);
    transport.repeat = true;
    let state = transport.state();
    let mut reference = crate::media::Player::default();
    reference.set_preferences(state);
    reference.clear();
    let mut next = reference.state();
    assert_eq!(next.volume.percent(), 0);
    assert_eq!(next.speed, 0.5);
    assert!(next.repeat);
    assert_eq!(next.frame, None);
    next.frame = Some(500);
    let mut live = Transport::new(&stream, Path::new("."));
    live.restore(&stream, next);
    assert_eq!(live.frame, 1);
    assert!(!live.playing());
    assert_eq!(live.state().frame, Some(1));
}
