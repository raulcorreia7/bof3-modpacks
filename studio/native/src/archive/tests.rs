use super::*;
use bof3_emi::{Payload, TYPE_VRAM, pack_payloads};
use bof3_formats::{
    cells, encounter,
    field::{AREA_LOADS, PROGRAM_ADDRESS},
    map::{Cell, MapBundle},
};
use std::io::Cursor;

const NAME: &str = "BIN/ETC/TEST.EMI";

fn fixture() -> Archive {
    let compressed = lz77::encode(&[9; 100]);
    let payloads = [
        Payload {
            file_type: TYPE_VRAM,
            ram_ptr: 0x0e00_1000,
            bytes: &[0; 2048],
        },
        Payload {
            file_type: TYPE_LZ77,
            ram_ptr: 0x8000_1000,
            bytes: &compressed,
        },
        Payload {
            file_type: 0,
            ram_ptr: 0x8000_2000,
            bytes: b"Unchanged",
        },
    ];
    Archive::parse(NAME, pack_payloads(1, &payloads).unwrap()).unwrap()
}

#[test]
fn malformed_archives_and_duplicate_edits_fail() {
    let archive = fixture();
    assert!(Archive::parse(NAME, vec![0; 2048]).is_err());
    assert!(Archive::parse(NAME, archive.bytes()[..4096].to_vec()).is_err());
    assert!(archive.raw(3).is_err());
    assert!(archive.decoded(3).is_err());
    assert!(archive.patched(&[(1, vec![9; 100]), (1, vec![])]).is_err());
    assert!(archive.patched(&[(99, vec![])]).is_err());
}

#[test]
fn lossless_rebuild_reuses_compressed_stream_and_relocates_later_entries() {
    let archive = fixture();
    assert_eq!(archive.decoded(1).unwrap(), [9; 100]);
    assert_eq!(
        archive.patched(&[(1, vec![9; 100])]).unwrap(),
        archive.bytes()
    );
    let changes = vec![(0, vec![1; 3000]), (1, vec![5; 200])];
    let patched = Archive::parse(NAME, archive.patched(&changes).unwrap()).unwrap();
    assert_eq!(patched.changes_from(&archive).unwrap(), changes);
    assert_eq!(
        patched.entries()[1].offset,
        archive.entries()[1].offset + 2048
    );
    assert_eq!(patched.raw(2), archive.raw(2));
    assert_eq!(patched.decoded(1).unwrap(), [5; 200]);
    let other = Archive::parse("BIN/ETC/OTHER.EMI", patched.bytes().to_vec()).unwrap();
    assert!(other.changes_from(&archive).is_err());
    let mut mismatch = patched.bytes().to_vec();
    mismatch[20] ^= 1;
    assert!(
        Archive::parse(NAME, mismatch)
            .unwrap()
            .changes_from(&archive)
            .is_err()
    );
}

#[test]
fn checked_pk4_is_deterministic_and_rejects_mismatched_originals() {
    let archive = fixture();
    let edits = [(0, vec![8; 2048])];
    let pack = archive.pack(&edits).unwrap();
    assert_eq!(archive.pack(&edits).unwrap(), pack);
    assert_eq!(archive.pack_entries(&pack).unwrap(), edits);
    let zip = zip::ZipArchive::new(Cursor::new(&pack)).unwrap();
    assert_eq!(zip.len(), 3);
    assert!(zip.index_for_name("assets/catalog.json").is_some());
    assert!(zip.index_for_name("assets/entries.toml").is_some());
    assert!(
        zip.index_for_name("assets/entries/bin/etc/test.emi/0.bin")
            .is_some()
    );
    let updated = Archive::parse(NAME, archive.patched(&edits).unwrap()).unwrap();
    assert!(updated.pack_entries(&pack).unwrap_err().contains("hash"));
    let different = Archive::parse("BIN/ETC/OTHER.EMI", archive.bytes().to_vec()).unwrap();
    assert!(different.pack_entries(&pack).is_err());
    assert!(archive.pack(&[(0, vec![1; 128])]).is_err());
    assert!(archive.pack(&[(0, vec![0; 2048])]).is_err());
    assert!(archive.pack(&[(1, vec![1; 100])]).is_err());
    assert!(archive.pack(&[(2, vec![1; 9])]).is_err());
    assert!(archive.pack_entries(b"broken").is_err());
}

#[test]
fn interchange_catalog_checks_replacement_and_remains_optional() {
    let archive = fixture();
    let edits = [(0, vec![8; 2048])];
    let pack = archive.pack(&edits).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(&pack)).unwrap();
    let mut catalog: serde_json::Value =
        serde_json::from_reader(zip.by_name("assets/catalog.json").unwrap()).unwrap();
    let row = &mut catalog["entries"][0];
    assert_eq!(row["archive"], "bin/etc/test.emi");
    assert_eq!(row["address"], archive.entries()[0].ram_ptr);
    assert_eq!(row["type"], TYPE_VRAM);
    assert_eq!(row["size"], 2048);
    assert_eq!(row["replacement_size"], 2048);
    row["replacement_sha256"] = serde_json::json!("0".repeat(64));
    let rebuild = |mut source: zip::ZipArchive<Cursor<&Vec<u8>>>,
                   record: Option<&serde_json::Value>| {
        let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for name in [
            "assets/entries.toml",
            "assets/entries/bin/etc/test.emi/0.bin",
        ] {
            out.raw_copy_file(source.by_name(name).unwrap()).unwrap();
        }
        if let Some(record) = record {
            out.start_file(
                "assets/catalog.json",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            serde_json::to_writer(&mut out, record).unwrap();
        }
        out.finish().unwrap().into_inner()
    };
    assert_eq!(
        archive.pack_entries(&rebuild(zip.clone(), None)).unwrap(),
        edits
    );
    assert!(
        archive
            .pack_entries(&rebuild(zip, Some(&catalog)))
            .unwrap_err()
            .contains("catalog")
    );
}

const SETUP: usize = 68;
const LOAD: usize = 88;

fn area_exe() -> Vec<u8> {
    let mut exe = vec![0; 0x804];
    exe[..8].copy_from_slice(b"PS-X EXE");
    exe[0x18..0x1c].copy_from_slice(&AREA_LOADS.to_le_bytes());
    exe[0x1c..0x20].copy_from_slice(&4u32.to_le_bytes());
    exe[0x800..].copy_from_slice(&(PROGRAM_ADDRESS + LOAD as u32).to_le_bytes());
    exe
}

fn area_fixture() -> Archive {
    let map = MapBundle {
        width: 2,
        height: 2,
        cells: vec![Cell::default(); 4],
        grid: vec![0; 4],
        codes: vec![0; 4],
        records: vec![0],
        ..Default::default()
    }
    .encode();
    let mut program = [0; LOAD + 52];
    program[..4].copy_from_slice(&52u32.to_le_bytes());
    // Two direct exits and one flag-dependent pair of choices.
    program[4..16].copy_from_slice(&[0, 0, 0, 0, 0, 1, 0, 1, 0, 1, 1, 0]);
    program[16..28].copy_from_slice(&[1, 0, 1, 0, 128, 1, 0, 2, 1, 2, 5, 0]);
    program[28..40].copy_from_slice(&[0, 1, 255, 255, 0, 0, 0, 0, 0, 1, 0, 0]);
    program[40..50].copy_from_slice(&[2, 0, 0, 1, 128, 1, 8, 2, 3, 0]);
    program[50..60].copy_from_slice(&[4, 0, 0, 1, 0, 1, 0, 0, 5, 0]);
    program[64] = 1;
    program[SETUP + 17] = 0xff;
    program[LOAD + 0x30] = 2;
    for (at, offset) in [
        (60, 40),
        (LOAD, SETUP as u32),
        (LOAD + 0x20, 4),
        (LOAD + 0x24, 60),
        (LOAD + 0x28, 64),
    ] {
        program[at..at + 4].copy_from_slice(&(PROGRAM_ADDRESS + offset).to_le_bytes());
    }
    let scene = [1, 0, 0, 0, 0, 0, 0, 0, 7, 0, 1, 0];
    let payloads = [
        Payload {
            file_type: 0,
            ram_ptr: MAP,
            bytes: &map,
        },
        Payload {
            file_type: 0,
            ram_ptr: SCENES,
            bytes: &scene,
        },
        Payload {
            file_type: 0,
            ram_ptr: cells::LOAD_ADDRESS,
            bytes: &[0; cells::GRID_BYTES],
        },
        Payload {
            file_type: 0,
            ram_ptr: ENCOUNTERS,
            bytes: &[0; encounter::BLOCK_BYTES],
        },
        Payload {
            file_type: 0,
            ram_ptr: PROGRAM_ADDRESS,
            bytes: &program,
        },
    ];
    Archive::parse(
        "BIN/WORLD00/AREA000.EMI",
        pack_payloads(1, &payloads).unwrap(),
    )
    .unwrap()
    .with_executable(Some(&area_exe()))
}

#[test]
fn field_packs_round_trip_operands_and_reject_unrelated_changes() {
    let archive = area_fixture();
    let change = |(index, at, value)| {
        let mut bytes = archive.raw(index).unwrap().to_vec();
        bytes[at] = value;
        (index, bytes)
    };
    let edits = [
        (0, 48, 1),
        (1, 9, 8),
        (2, 1, 0xff),
        (3, 8, 90),
        (4, SETUP, 7),
    ]
    .map(change);
    let pack = archive.pack(&edits).unwrap();
    assert_eq!(archive.pack_entries(&pack).unwrap(), edits);
    for (index, at, value) in [
        (0, 64, 0x99),      // Undocumented trigger.
        (0, 68, 1),         // Missing descriptor.
        (1, 11, 1),         // Script section.
        (2, 2, 1),          // Inactive grid tail.
        (3, 0, 8),          // Unknown enemy.
        (3, 72, 1),         // Enemy definition.
        (4, SETUP, 8),      // Invalid facing.
        (4, SETUP + 7, 2),  // Position outside the map.
        (4, SETUP + 17, 1), // Setup terminator.
    ] {
        let edit = [change((index, at, value))];
        assert!(archive.pack(&edit).is_err(), "entry {index}, offset {at}");
        assert!(archive.patched(&edit).is_ok());
    }
    let mut half = archive.raw(4).unwrap().to_vec();
    half[SETUP + 6..SETUP + 8].copy_from_slice(&[1, 1]);
    assert!(archive.pack(&[(4, half)]).is_err());
}

#[test]
fn setup_requires_matching_module_and_bounded_aligned_stream() {
    let archive = area_fixture();
    for (at, value) in [
        (0, 53),
        (LOAD, 0),
        (LOAD, 65),
        (LOAD, LOAD as u8),
        (SETUP + 17, 0),
    ] {
        let mut bytes = archive.raw(4).unwrap().to_vec();
        bytes[at] = value;
        let candidate = Archive::parse(archive.path(), archive.patched(&[(4, bytes)]).unwrap())
            .unwrap()
            .with_executable(Some(&area_exe()));
        assert!(!candidate.packable(4), "offset {at} -> {value}");
    }
}

#[test]
fn exits_keep_conditional_choices_and_accept_only_whole_original_destinations() {
    let archive = area_fixture();
    let map = MapBundle::decode(archive.raw(0).unwrap()).unwrap();
    let mut exits = archive.exits(&area_exe(), &map).unwrap();
    assert_eq!(exits.rows.len(), 3);
    assert!(exits.rows[1].holds(1, 1));
    assert!(!exits.rows[1].holds(1, 2));
    let choices = &exits.rows[2].destinations;
    assert_eq!(choices.len(), 2);
    assert_eq!((choices[0].area, choices[0].condition), (2, Some([8, 2])));
    assert_eq!((choices[1].area, choices[1].condition), (4, None));
    let mut bytes = archive.raw(4).unwrap().to_vec();
    assert!(exits.copy(&mut bytes, 2, 0).is_err());
    assert!(exits.copy(&mut bytes, 0, 2).is_err());
    exits.copy(&mut bytes, 0, 1).unwrap();
    let edits = [(4, bytes.clone())];
    assert_eq!(
        archive
            .pack_entries(&archive.pack(&edits).unwrap())
            .unwrap(),
        edits
    );
    // No geometry, arbitrary destination, fractional, direction, flag or pointer changes.
    for at in [4, 5, 6, 8, 12, 13, 14, 15, 28, 40, 46, LOAD + 0x20] {
        let mut bad = bytes.clone();
        bad[at] ^= 1;
        assert!(archive.pack(&[(4, bad)]).is_err(), "offset {at}");
    }
}

#[test]
fn disc_names_must_be_canonical_relative_game_files() {
    for bad in [
        "",
        "/BIN/ETC/A.EMI",
        "BIN/../A.EMI",
        "BIN/ETC/../A.EMI",
        "BIN/ETC/D:A.EMI",
        "BIN/ETC/..\\A.EMI",
        "BIN//A.EMI",
        "BIN/ETC/a.emi",
        "BIN/ETC/A.TXT",
        "SYSTEM.CNF/",
    ] {
        assert!(disc::validate(bad).is_err(), "{bad}");
    }
    for good in [
        NAME,
        "BIN/SCE_XA/S_XA00.STR",
        "SLUS_004.22",
        "SYSTEM.CNF",
        "LOGO/CAPCOM30.STR",
    ] {
        disc::validate(good).unwrap();
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn indexed_project_and_disc_directory_share_file_records() {
    let root = tempfile::tempdir().unwrap();
    let disc = root.path().join("disc");
    std::fs::create_dir_all(disc.join("BIN/ETC/TEST")).unwrap();
    std::fs::write(disc.join(NAME), b"12").unwrap();
    std::fs::write(disc.join("BIN/ETC/TEST/1.bin"), b"unpacked").unwrap();
    let local = files(root.path()).unwrap();
    assert_eq!(
        local,
        [File {
            path: NAME.to_owned(),
            bytes: 2
        }]
    );
    assert_eq!(read(root.path(), NAME).unwrap(), b"12");
    let index = disc.join("index.json");
    std::fs::write(
        &index,
        r#"{"version":1,"files":[{"path":"BIN/ETC/TEST.EMI","bytes":2}]}"#,
    )
    .unwrap();
    assert_eq!(files(root.path()).unwrap(), local);
    std::fs::write(
        &index,
        r#"{"version":1,"files":[{"path":"BIN/../TEST.EMI","bytes":2}]}"#,
    )
    .unwrap();
    assert!(files(root.path()).is_err());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires an extracted disc in BOF3_TREE"]
fn original_disc_decodes_and_all_area_changes_round_trip() {
    let tree = std::env::var_os("BOF3_TREE")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("BOF3_MODPACKS_ROOT")
                .map(|root| std::path::PathBuf::from(root).join("disc"))
        })
        .expect("Provide BOF3_TREE or a prepared BOF3_MODPACKS_ROOT");
    let exe = std::fs::read(tree.join("SLUS_004.22")).unwrap();
    let mut entries = 0;
    let mut compressed = 0;
    let mut areas = 0;
    let (mut exits, mut conditional, mut choices, mut editable) = (0, 0, 0, 0);
    for path in bof3_emi::archives_under(&tree.join("BIN")) {
        let name = path
            .strip_prefix(&tree)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let archive = Archive::parse(&name, std::fs::read(&path).unwrap())
            .unwrap()
            .with_executable(Some(&exe));
        assert_eq!(archive.patched(&[]).unwrap(), archive.bytes());
        for (index, entry) in archive.entries().iter().enumerate() {
            entries += 1;
            let bytes = archive.decoded(index).unwrap();
            if entry.file_type == TYPE_LZ77 {
                compressed += 1;
                assert_eq!(
                    archive.patched(&[(index, bytes.to_vec())]).unwrap(),
                    archive.bytes()
                );
            }
        }
        if bof3_emi::replay::scenes::area_id(&name).is_none() {
            continue;
        }
        areas += 1;
        assert!(
            archive.packable(archive.slot_at(PROGRAM_ADDRESS).unwrap()),
            "{name}"
        );
        let map = archive.slot_at(MAP).unwrap();
        let terrain = MapBundle::decode(archive.raw(map).unwrap()).unwrap();
        for row in archive.exits(&exe, &terrain).unwrap().rows {
            exits += 1;
            editable += usize::from(row.editable);
            if row.conditional {
                conditional += 1;
                choices += row.destinations.len();
            }
        }
        let mut edited = archive.decoded(map).unwrap().to_vec();
        edited[bof3_formats::map::HEADER_BYTES] ^= 1;
        let edits = vec![(map, edited)];
        let pk4 = archive.pack(&edits).unwrap();
        let recovered = archive.pack_entries(&pk4).unwrap();
        assert_eq!(recovered, edits);
        let rebuilt = Archive::parse(&name, archive.patched(&recovered).unwrap()).unwrap();
        assert_eq!(rebuilt.changes_from(&archive).unwrap(), edits);
    }
    assert_eq!((entries, compressed, areas), (6344, 65, 200));
    assert_eq!(
        (exits, conditional, choices, editable),
        (1538, 14, 32, 1492)
    );
}
