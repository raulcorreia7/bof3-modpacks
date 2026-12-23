use super::*;
use crate::{showcase::tour::Action, storage};
use image::{ImageFormat, Rgba, RgbaImage};
use std::io::Cursor;

fn png(pixels: &RgbaImage) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    pixels.write_to(&mut buffer, ImageFormat::Png).unwrap();
    buffer.into_inner()
}

#[test]
fn tour_stops_on_the_last_chapter_and_manual_navigation_clears_the_timer() {
    let mut demo = Showcase::new(&Project::locate());
    assert!(matches!(demo.frames, Load::Idle));
    demo.toggle();
    let mut now = demo.running.unwrap();
    let period = Duration::from_secs(demo.pace);
    assert!(!demo.advance(now + period - Duration::from_millis(1)));
    for index in 1..TOUR.len() {
        now += period;
        assert!(demo.advance(now));
        assert_eq!(demo.index, index);
    }
    assert!(demo.advance(now + period));
    assert!(demo.running.is_none());
    assert_eq!(demo.index, TOUR.len() - 1);
    demo.toggle();
    assert_eq!(demo.index, 0);
    demo.swap = true;
    demo.detail = true;
    demo.jump(2);
    assert!(!demo.swap && !demo.detail && demo.running.is_none());
    demo.toggle();
    demo.hide();
    assert!(demo.running.is_none());
    assert_eq!(demo.index, 2);
}

#[test]
fn replacement_focus_is_aligned_to_the_original_grid() {
    let stop = TOUR
        .iter()
        .find(|c| matches!(c.sample, Sample::Inferno))
        .unwrap();
    let source = RgbaImage::from_fn(29, 22, |x, y| Rgba([x as u8, y as u8, 0, 255]));
    let scaled = image::imageops::resize(&source, 116, 88, image::imageops::FilterType::Nearest);
    let frame = Frames::decode(stop, [png(&source), png(&scaled)]).unwrap();
    let [a, b] = frame.detail.unwrap();
    assert_eq!(a.size(), (7, 5));
    assert_eq!(b.size(), (28, 20));
    a.with_rgba(|_, _, left| {
        b.with_rgba(|_, _, right| {
            for y in 0..5 {
                for x in 0..7 {
                    let i = (x + y * 7) * 4;
                    let j = (x + y * 28) * 4 * 4;
                    assert_eq!(&left[i..i + 4], &right[j..j + 4]);
                }
            }
        })
    })
    .unwrap()
    .unwrap();
    assert!(Frames::decode(stop, [png(&scaled), png(&source)]).is_err());
    assert!(Frames::decode(stop, [vec![], vec![]]).is_err());
}

#[test]
fn original_sprite_uses_only_the_occupied_rectangle() {
    let stop = TOUR.iter().find(|c| c.sprite()).unwrap();
    let mut source = RgbaImage::new(8, 10);
    let target = png(&RgbaImage::new(12, 20));
    assert!(Frames::decode(stop, [png(&source), target.clone()]).is_err());
    source.put_pixel(1, 2, Rgba([255, 0, 0, 255]));
    source.put_pixel(3, 6, Rgba([255, 0, 0, 255]));
    let frames = Frames::decode(stop, [png(&source), target]).unwrap();
    assert_eq!(frames.full[0].size(), (3, 5));
    assert_eq!(frames.full[1].size(), (12, 20));
    assert!(frames.detail.is_none());
}

#[test]
fn guide_links_use_the_same_chapter_and_editor_ids() {
    let mut titles = std::collections::BTreeSet::new();
    for stop in TOUR {
        assert!(titles.insert(stop.name()));
        assert!(!stop.links.is_empty());
        let [a, b] = stop.images();
        assert_ne!(a, b);
        for (_, action) in stop.links {
            if matches!(action, Action::Compare) {
                assert!(matches!(stop.sample, Sample::Scene(..)));
            }
        }
        if matches!(stop.sample, Sample::Scene("56100", _, "faithful")) {
            assert_eq!(b, "scenes/story/sharp-56100.png");
        }
    }
}

#[test]
fn cast_requires_recorded_timing_and_a_reachable_still() {
    let data=br#"{"casts":[{"id":93,"tick":7426,"firstTick":7172,"fps":29.91,"stride":2,"frames":321}]}"#;
    let (fps, frames, _) = cast::decode([data.to_vec()]).unwrap();
    assert_eq!(fps, 29.91);
    assert_eq!(frames, 321);
    let invalid = String::from_utf8_lossy(data).replace("7426", "12000");
    assert!(cast::decode([invalid.into_bytes()]).is_err());
    assert!(cast::decode([br#"{"casts":[]}"#.to_vec()]).is_err());
    assert!(audition::decode(vec![]).is_err());
}

#[test]
#[ignore = "requires a complete Studio project at BOF3_MODPACKS_ROOT"]
fn verify_installed_tour() {
    let root = Project::locate().root;
    let read =
        |path: &str| storage::read(root.join(path)).unwrap_or_else(|e| panic!("{path} · {e}"));
    let bindings: serde_json::Value = serde_json::from_slice(&read("bindings/index.json")).unwrap();
    let textures: serde_json::Value =
        serde_json::from_slice(&read("originals/textures.json")).unwrap();
    for stop in TOUR {
        let frames = Frames::decode(stop, stop.images().map(|name| read(&name)))
            .unwrap_or_else(|e| panic!("{} · {e}", stop.name()));
        assert_eq!(frames.detail.is_some(), stop.focus.is_some());
        for &(_, action) in stop.links {
            match action {
                Action::Set(id) => assert!(
                    bindings["sets"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|entry| entry["id"] == id),
                    "{id}"
                ),
                Action::Texture(key, edition) => {
                    let row = textures
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|row| row["id"] == key)
                        .unwrap();
                    let pack = row["pack"]
                        .as_str()
                        .unwrap()
                        .replacen("faithful", edition, 1);
                    assert!(storage::is_file(
                        root.join(format!("editions/{edition}/upscaled/{pack}/{key}.png"))
                    ));
                }
                Action::Map => assert!(storage::is_file(root.join(stop.model().unwrap()))),
                _ => {}
            }
        }
    }
    let (_, frames, _) = cast::decode([read("casts/index.json")]).unwrap();
    assert!(frames > 1);
    for filename in ["original", "presence"] {
        assert_eq!(
            audition::decode(read(&format!("audio/music/{filename}.wav")))
                .unwrap()
                .len(),
            44100 * 2 * 12
        );
    }
}

#[test]
fn chapter_links_support_stable_ids_and_one_based_numbers() {
    let mut demo = Showcase::new(&Project::locate());
    for (i, stop) in TOUR.iter().enumerate() {
        assert!(demo.open_chapter(stop.id));
        assert_eq!(demo.index, i);
        assert!(demo.open_chapter(&(i + 1).to_string()));
        assert_eq!(demo.index, i);
    }
    assert!(demo.open_chapter("casts"));
    assert_eq!(demo.stop().id, "inferno");
    for id in ["0", "-1", "unknown", "99999999999999999999999"] {
        assert!(!demo.open_chapter(id));
        assert_eq!(demo.stop().id, "inferno");
    }
}

#[test]
fn timed_playback_reuses_only_the_following_pair() {
    let mut demo = Showcase::new(&Project::locate());
    let pixels = png(&RgbaImage::new(8, 8));
    let frame = || Frames::decode(&TOUR[1], [pixels.clone(), pixels.clone()]).unwrap();
    demo.toggle();
    demo.next = Load::Ready(frame());
    assert!(demo.advance(demo.running.unwrap() + Duration::from_secs(demo.pace)));
    assert!(matches!(demo.frames, Load::Ready(_)));
    assert!(matches!(demo.next, Load::Idle));
    demo.next = Load::Ready(frame());
    demo.jump(4);
    assert!(matches!(demo.frames, Load::Idle));
    assert!(matches!(demo.next, Load::Idle));
}

#[test]
fn missing_files_never_start_the_tour_or_optional_players() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::locate();
    project.root = dir.path().to_owned();
    let mut empty = Showcase::new(&project);
    assert!(!empty.checked);
    empty.initialize(&project);
    assert!(empty.chapters.is_empty());
    assert!(!empty.has_sound && !empty.has_motion);
    assert!(!empty.open_chapter("1"));
    assert!(empty.pin(&project, crate::compare::Side::A).is_err());
    assert!(matches!(empty.frames, Load::Idle));
}

#[test]
fn sparse_tour_keeps_deep_link_ids_and_skips_partial_pairs() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::locate();
    project.root = dir.path().to_owned();
    let add = |name: &str| {
        let path = project.root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"fixture").unwrap();
    };
    add(&TOUR[0].images()[0]);
    add(&FILES.cast[0]);
    add(&FILES.sound[1]);
    for index in [1, 3] {
        for file in TOUR[index].images() {
            add(&file);
        }
    }
    let mut demo = Showcase::new(&project);
    demo.initialize(&project);
    assert_eq!(demo.chapters.len(), 2);
    assert_eq!(demo.stop().id, TOUR[1].id);
    assert!(!demo.open_chapter("1"));
    assert!(demo.open_chapter("2"));
    assert!(!demo.has_sound && !demo.has_motion);
    demo.toggle();
    assert!(demo.advance(demo.running.unwrap() + Duration::from_secs(demo.pace)));
    assert_eq!(demo.stop().id, TOUR[3].id);
    assert!(demo.open_chapter("4"));
    assert!(!demo.open_chapter("3"));
    add(&FILES.cast[1]);
    add(&FILES.sound[0]);
    add("casts/index.json");
    let mut ready = Showcase::new(&project);
    ready.initialize(&project);
    assert!(ready.has_sound && ready.has_motion);
}
