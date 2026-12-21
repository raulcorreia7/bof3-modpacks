use super::super::bundle::Mode;
use super::*;
use crate::compare::{Origin, Pin, Source};
use std::{fs, path::PathBuf, sync::Arc};
use zip::ZipArchive;

fn source(name: &str, bytes: &[u8]) -> Source {
    Source::Bytes(name.to_owned(), Arc::from(bytes))
}

#[test]
fn exact_recovery_deduplicates_distinct_representations_and_preserves_relative_names() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let path = root.join("disc").join("color.bin");
    fs::create_dir(path.parent().unwrap()).unwrap();
    let raw = b"\0\xff\x02\t\r\n";
    fs::write(&path, raw).unwrap();
    let original = Source::File(path);
    let revision = source("color.bin", b"modified");
    let a = Pin::new("disc", "Disc entry", Origin::File, revision.clone())
        .original(original.clone())
        .modern(revision);
    let b = Pin::new(
        "archive",
        "Archive member",
        Origin::Archive,
        original.clone(),
    )
    .original(original)
    .modern(source("color.bin", raw));
    let out = root.join("one.zip");
    let second = root.join("two.zip");
    let batch = Batch::plan(&root, &[&a, &b], Mode::All).unwrap();
    assert_eq!(save(&batch, &out).unwrap(), 2);
    assert!(save(&batch, &out).is_err());
    let reverse = Batch::plan(&root, &[&b, &a], Mode::All).unwrap();
    save(&reverse, &second).unwrap();
    assert_eq!(fs::read(&out).unwrap(), fs::read(&second).unwrap());
    let mut zip = ZipArchive::new(File::open(&out).unwrap()).unwrap();
    assert_eq!(zip.len(), 3);
    let index: serde_json::Value =
        serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
    assert!(!index.to_string().contains(&root.to_string_lossy()[..]));
    let files = index["files"].as_array().unwrap();
    assert_eq!(files.len(), 4);
    assert_eq!(files[0]["name"], "disc/color.bin");
    for file in files {
        let mut zipped = zip.by_name(file["path"].as_str().unwrap()).unwrap();
        assert!(zipped.enclosed_name().is_some());
        let mut bytes = vec![];
        zipped.read_to_end(&mut bytes).unwrap();
        let expected: &[u8] = if file["pin"] == 2 && file["role"] == "modern" {
            b"modified"
        } else {
            raw
        };
        assert_eq!(bytes, expected);
        assert_eq!(file["sha256"], format!("{:x}", Sha256::digest(expected)));
        assert_eq!(file["bytes"], expected.len());
    }
}

#[test]
fn never_substitute_previews_or_partially_export() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let path = root.join("missing");
    let preview = source("display.png", b"preview");
    let pin = Pin::new("x", "Test", Origin::Scene, preview.clone());
    assert!(Batch::plan(root, &[&pin], Mode::Original).is_err());
    assert!(Batch::plan(root, &[&pin], Mode::All).is_err());
    assert!(
        Batch::plan(
            root,
            &[&pin.clone().original(Source::Pixels(Default::default()))],
            Mode::Original
        )
        .is_err()
    );
    let missing = pin.clone().modern(Source::File(path));
    let valid = pin.clone().modern(preview);
    let out = root.join("missing.zip");
    let batch = Batch::plan(root, &[&valid, &missing], Mode::Modern).unwrap();
    assert!(save(&batch, &out).is_err());
    assert!(!out.exists());
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    for name in [
        "/tmp/absolute",
        "../other",
        "a/../b",
        "x\\y",
        "C:relative",
        "",
        "a\0b",
    ] {
        let bad = pin.clone().modern(source(name, b"data"));
        assert!(Batch::plan(root, &[&bad], Mode::Modern).is_err());
    }
    let outside = pin.original(Source::File(PathBuf::from("/other/source")));
    assert!(Batch::plan(root, &[&outside], Mode::Original).is_err());
}

#[test]
fn imports_export_basename_only_and_oversize_inputs_leave_no_output() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("studio");
    fs::create_dir(&root).unwrap();
    let local = dir.path().join("short.dat");
    let file = File::create(&local).unwrap();
    let source = Source::File(local);
    let pin = Pin::new("local", "short.dat", Origin::Import, source.clone()).original(source);
    let batch = Batch::plan(&root, &[&pin], Mode::Original).unwrap();
    let out = root.join("empty.zip");
    save(&batch, &out).unwrap();
    let mut zip = ZipArchive::new(File::open(&out).unwrap()).unwrap();
    assert_eq!(zip.by_name("original/0001/short.dat").unwrap().size(), 0);
    file.set_len(super::super::bundle::MAX_FILE as u64 + 1)
        .unwrap();
    let out = root.join("oversize.zip");
    assert_eq!(save(&batch, &out).unwrap_err(), SIZE_ERROR);
    assert!(!out.exists());
}

#[test]
fn project_object_is_checked_and_exported_under_original_name() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let objects = root.join("projects/studio/objects");
    fs::create_dir_all(&objects).unwrap();
    let path = objects.join(format!("{:x}.bin", Sha256::digest(b"original")));
    fs::write(&path, b"original").unwrap();
    let data = Source::File(path.clone());
    let pin = Pin::new("p", "Original.BIN", Origin::Revision, data.clone())
        .revision("abc".into(), 1, None)
        .original(data);
    let batch = Batch::plan(&root, &[&pin], Mode::Original).unwrap();
    let out = root.join("ok.zip");
    save(&batch, &out).unwrap();
    let mut zip = ZipArchive::new(File::open(out).unwrap()).unwrap();
    assert!(zip.by_name("original/0001/Original.BIN").is_ok());
    fs::write(&path, b"changed").unwrap();
    let out = root.join("changed.zip");
    assert!(save(&batch, &out).unwrap_err().contains("outside Studio"));
    assert!(!out.exists());
}
