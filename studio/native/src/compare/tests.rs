use super::{loader::Content, *};
use rune::Pixels;
use std::io::Cursor;

fn item(id: &str) -> Pin {
    let source = Source::File(format!("{id}.png").into());
    Pin::new(id, id, Origin::File, source.clone()).original(source)
}

fn selected(compare: &Compare) -> Vec<&str> {
    compare
        .selected()
        .into_iter()
        .map(|p| p.id.as_str())
        .collect()
}

#[test]
fn pins_are_unique_and_checked_rows_override_active_slots() {
    let mut c = Compare::default();
    c.pin(Side::A, [item("a"), item("b"), item("a")]).unwrap();
    c.pin(Side::B, [item("a")]).unwrap();
    assert_eq!(c.len(), 2);
    assert_eq!(selected(&c), ["a"]);
    c.assign(Side::B, Some(1));
    assert_eq!(selected(&c), ["a", "b"]);
    c.rows[0].included = true;
    c.swap();
    assert_eq!(selected(&c), ["a"]);
    c.rows[0].included = false;
    assert_eq!(selected(&c), ["b", "a"]);
    c.remove(0);
    assert_eq!(selected(&c), ["b"]);
    assert_eq!(c.active(Side::A).unwrap().id, "b");
    assert!(c.active(Side::B).is_none());
    c.remove(0);
    assert!(selected(&c).is_empty());
}

#[test]
fn an_invalid_batch_does_not_change_the_queue() {
    let mut c = Compare::default();
    c.pin(Side::A, [item("kept")]).unwrap();
    assert!(c.pin(Side::A, [item("other"), item("")]).is_err());
    assert!(c.pin(Side::B, []).is_err());
    assert_eq!(selected(&c), ["kept"]);
    assert_eq!(c.len(), 1);
}

#[test]
fn roles_are_independent_even_when_comparing_one_pin_with_itself() {
    let mut c = Compare::default();
    let pin = item("same").modern(Source::Bytes("draft.json".into(), b"{}".as_slice().into()));
    assert_eq!(pin.views(), [View::Original, View::Modern]);
    c.pin(Side::A, [pin.clone()]).unwrap();
    c.pin(Side::B, [pin.clone()]).unwrap();
    c.display(Side::B, View::Modern);
    c.pin(Side::B, [pin]).unwrap();
    assert_eq!(c.lanes[0].view, View::Original);
    assert_eq!(c.lanes[1].view, View::Modern);
    assert_eq!(c.selected().len(), 1);
    c.hide();
    assert_eq!(c.lanes[1].view, View::Modern);
}

#[test]
fn two_files_fill_the_open_slots_and_leave_other_imports_idle() {
    let mut c = Compare::default();
    c.import_files(
        ["left.png", "right.png", "other.png"]
            .map(Into::into)
            .to_vec(),
    );
    assert_eq!(c.len(), 3);
    assert_eq!(selected(&c), ["import:left.png", "import:right.png"]);
    assert!(!c.poll(false, &mut Tx::default()));
    assert!(c.lanes.iter().all(|l| matches!(l.preview, Preview::Empty)));
    c.import_files(vec!["third.webm".into()]);
    assert_eq!(selected(&c), ["import:left.png", "import:third.webm"]);
}

#[test]
fn matching_import_names_have_distinct_captions_and_keep_both_original_paths() {
    let mut c = Compare::default();
    let paths = ["first/093.webm", "second/093.webm", "last/093.webm"].map(PathBuf::from);
    c.import_files(paths[..2].to_vec());
    c.import_files(paths[2..].to_vec());
    let captions = c
        .rows
        .iter()
        .map(|r| r.pin.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(captions, ["093.webm", "093.webm (2)", "093.webm (3)"]);
    for (row, path) in c.rows.iter().zip(paths) {
        assert!(matches!(&row.pin.original, Some(Source::File(p)) if *p == path));
    }
}

#[test]
fn replacing_a_pending_pin_cannot_install_the_late_result() {
    let mut c = Compare::default();
    c.pin(Side::A, [item("old")]).unwrap();
    let (release, wait) = std::sync::mpsc::channel();
    let (done, finish) = std::sync::mpsc::channel();
    c.lanes[0].preview = Preview::Loading(std::thread::spawn(move || {
        wait.recv().unwrap();
        done.send(()).unwrap();
        Ok(Content::Header("old".into()))
    }));
    let image = Pixels::from_rgba(1, 1, vec![0, 255, 0, 255]);
    c.pin(
        Side::A,
        [Pin::new(
            "new",
            "Still",
            Origin::Scene,
            Source::Pixels(image),
        )],
    )
    .unwrap();
    assert!(c.poll(true, &mut Tx::default()));
    release.send(()).unwrap();
    finish.recv().unwrap();
    assert!(!c.poll(true, &mut Tx::default()));
    assert!(matches!(
        c.lanes[0].preview,
        Preview::Ready(Content::Image(_))
    ));
    c.hide();
    assert!(matches!(c.lanes[0].preview, Preview::Empty));
}

fn wav(rate: u32, channels: u16) -> Vec<u8> {
    let mut data = Cursor::new(Vec::new());
    let mut out = hound::WavWriter::new(
        &mut data,
        hound::WavSpec {
            channels,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for frame in 0..rate / 100 {
        for _ in 0..channels {
            out.write_sample(frame as i16).unwrap();
        }
    }
    out.finalize().unwrap();
    data.into_inner()
}

#[test]
fn audition_positions_follow_seconds_in_each_sample_grid() {
    let mono = audition::Clip::decode(&wav(44100, 1)).unwrap();
    let stereo = audition::Clip::decode(&wav(48000, 2)).unwrap();
    assert_eq!(mono.slice(0.005)[0], 221);
    assert_eq!(stereo.slice(0.005)[..2], [240, 240]);
    assert!(mono.slice(0.01).is_empty());
    assert!(stereo.slice(0.01).is_empty());
    assert!(audition::Clip::decode(b"RIFF").is_err());
}

fn inspect(source: Source) -> Result<Content, String> {
    let mut preview = Preview::Empty;
    assert!(preview.poll(&source, &mut Tx::default()));
    match preview {
        Preview::Loading(job) => job.join().unwrap(),
        _ => panic!("Encoded files must load off the main thread"),
    }
}

#[test]
fn gltf_sources_stay_readable_as_text_in_compare() {
    let document = br#"{"asset":{"version":"2.0"},"buffers":[{"uri":"scene.bin"}]}"#;
    let source = Source::Bytes("scene.gltf".into(), document.as_slice().into());
    let Content::Header(header) = inspect(source).unwrap() else {
        panic!()
    };
    assert!(header.contains(r#""buffers""#));
}

#[test]
fn headers_stay_bounded_and_unknown_files_do_not_become_previews() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("large.BIN");
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(96 << 20).unwrap();
    drop(file);
    let Content::Header(header) = inspect(Source::File(path)).unwrap() else {
        panic!()
    };
    assert!(header.contains("100663296 bytes"));
    assert!(header.len() < 1024);
    let text = Source::Bytes("draft.json".into(), b"{\"layer\":3}".as_slice().into());
    let Content::Header(header) = inspect(text).unwrap() else {
        panic!()
    };
    assert!(header.contains("{\"layer\":3}"));
}

#[test]
fn malformed_images_are_rejected_and_valid_uppercase_png_files_decode() {
    let data = image::RgbaImage::from_pixel(40, 12, image::Rgba([1, 2, 3, 200]));
    let mut encoded = Cursor::new(Vec::new());
    data.write_to(&mut encoded, image::ImageFormat::Png)
        .unwrap();
    let source = Source::Bytes("image.PNG".into(), encoded.into_inner().into());
    let Content::Image(image) = inspect(source).unwrap() else {
        panic!()
    };
    assert_eq!(image.size(), (40, 12));
    let broken = Source::Bytes("image.png".into(), b"not an image".as_slice().into());
    assert!(inspect(broken).is_err());
}

#[test]
#[ignore = "requires FFmpeg with MP3, Opus, Vorbis, AIFF, FLAC and AAC"]
fn recordings_preview_from_files_and_in_memory_without_changing_originals() {
    use std::{fs, process::Command};
    let temp = tempfile::tempdir().unwrap();
    for extension in [
        "aif", "aiff", "mp3", "ogg", "opus", "flac", "wav", "aac", "m4a",
    ] {
        let name = format!("tone.{extension}");
        let path = temp.path().join(&name);
        let output = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=44100:duration=1",
            ])
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{name} · {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let raw = fs::read(&path).unwrap();
        let content =
            inspect(Source::File(path.clone())).unwrap_or_else(|e| panic!("{name} · {e}"));
        let Content::Audio(from_file) = content else {
            panic!("{name} expected a recording")
        };
        let Content::Audio(from_bytes) =
            inspect(Source::Bytes(name.clone(), raw.clone().into())).unwrap()
        else {
            panic!("{name} bytes")
        };
        assert_eq!(from_bytes.slice(0.), from_file.slice(0.), "{name}");
        assert!(
            from_file.slice(0.9).iter().any(|v| v.unsigned_abs() > 512),
            "{name}"
        );
        assert!(from_file.slice(1.05).is_empty(), "{name}");
        assert_eq!(fs::read(path).unwrap(), raw);
    }
    assert!(inspect(Source::Bytes("bad.mp3".into(), vec![1, 2].into())).is_err());
}
