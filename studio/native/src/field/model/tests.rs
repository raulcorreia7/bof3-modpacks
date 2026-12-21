use super::*;
use bof3_emi::{Payload, pack_payloads};
use bof3_formats::encounter::BLOCK_BYTES;
use bof3_formats::field::AREA_LOADS;
use bof3_formats::map::Cell;

fn fixture() -> (Archive, Vec<u8>) {
    let map = MapBundle {
        width: 4,
        height: 4,
        cells: vec![
            Cell {
                heights: [1, 2, 3, 4]
            };
            16
        ],
        codes: vec![0; 16],
        grid: vec![1; 16],
        records: vec![0, 0x0080_0000],
        heights: Some(vec![1; 16]),
        ..MapBundle::default()
    }
    .encode();
    let mut program = vec![0; 0x40];
    program[..4].copy_from_slice(&52u32.to_le_bytes());
    program.extend([0, 0, 11, 0, 0, 1, 0, 1, 0, 2, 1, 0]);
    program.extend([1, 2, 12, 0, 128, 1, 0, 2, 1, 2, 5, 0]);
    program.extend([
        0x02, 0, 42, 0, 0, 0, 0x80, 1, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0xff,
    ]);
    program.resize(0x70 + 52, 0);
    program[0x70..0x74].copy_from_slice(&(PROGRAM_ADDRESS + 0x58).to_le_bytes());
    program[0x90..0x94].copy_from_slice(&(PROGRAM_ADDRESS + 0x40).to_le_bytes());
    program[0xa0] = 1;
    let scenes = [
        2, 0, 0, 0, 42, 0, 128, 0, 7, 0, 2, 0, 43, 0, 129, 0, 9, 8, 2, 0,
    ];
    let entries = [
        (ENCOUNTERS, &[0xff; BLOCK_BYTES][..]),
        (cells::LOAD_ADDRESS, &[0x12; cells::GRID_BYTES]),
        (PROGRAM_ADDRESS, &program),
        (SCENES, &scenes),
        (MAP, &map),
    ];
    let payloads = entries.map(|(ram_ptr, bytes)| Payload {
        file_type: 0,
        ram_ptr,
        bytes,
    });
    let emi = Archive::parse(
        "BIN/WORLD00/AREA000.EMI",
        pack_payloads(1, &payloads).unwrap(),
    )
    .unwrap();

    let mut exe = vec![0u8; 0x804];
    exe[..8].copy_from_slice(b"PS-X EXE");
    exe[0x18..0x1c].copy_from_slice(&AREA_LOADS.to_le_bytes());
    exe[0x1c..0x20].copy_from_slice(&4u32.to_le_bytes());
    exe[0x800..].copy_from_slice(&(PROGRAM_ADDRESS + 0x70).to_le_bytes());
    (emi, exe)
}

fn field() -> Area {
    let (archive, exe) = fixture();
    Area::read(0, &archive, Some(&exe), None, None).unwrap()
}

#[test]
fn picking_and_optional_context() {
    let (archive, _) = fixture();
    assert_eq!(area_number("bin/world04/area199.emi"), Some(199));
    assert_eq!(area_number("BIN/WORLD04/AREA200.EMI"), None);
    assert_eq!(area_number("BIN/ETC/GAME.EMI"), None);
    assert!(Area::read(1, &archive, None, None, None).is_err());
    let mut map = Area::read(0, &archive, None, None, None).unwrap();
    assert!(map.actors.is_err());
    assert!(map.zones.is_err());
    assert_eq!(map.cell(usize::MAX, 0), None);
    assert_eq!(map.cell(2, 1), Some(6));
    assert_eq!(map.column_row(6), (2, 1));
    assert!(map.edit(Edit::ActorPosition(0, 2, 2)).is_err());
    assert!(!map.dirty());
    map.edit(Edit::Code(6, 0xa7)).unwrap();
    assert_eq!(map.exits(), [6]);
    let image = map.image(Layers::default(), None);
    assert_eq!(image.dimensions(), (64, 64));
    let selected = map.image(Layers::default(), Some(6));
    assert_ne!(image.get_pixel(32, 16), selected.get_pixel(32, 16));
}

#[test]
fn height_overlay_tracks_the_edited_corner_and_undo() {
    let mut field = field();
    let layers = Layers {
        heights: true,
        actors: false,
        ..Layers::default()
    };
    let before = field.image(layers, None);
    field.edit(Edit::Corner(0, 0, 20)).unwrap();
    let after = field.image(layers, None);
    assert_ne!(before.get_pixel(0, 0), after.get_pixel(0, 0));
    assert_eq!(before.get_pixel(15, 15), after.get_pixel(15, 15));
    assert_eq!(before.get_pixel(16, 0), after.get_pixel(16, 0));
    assert!(field.undo());
    assert_eq!(before, field.image(layers, None));
}

#[test]
fn paint_is_atomic_and_undo_tracks_restored_input() {
    let mut area = field();
    area.edit_many([
        Edit::Code(2, 0x51),
        Edit::Code(3, 0xA7),
        Edit::Battle(0, 15),
    ])
    .unwrap();
    let changed = area.changes();
    assert_eq!(changed.len(), 2);
    assert_eq!(area.changed_count(), 2);
    assert_eq!((changed[0].0, changed[0].1[0]), (1, 0xf2));
    assert_eq!(area.battle_value(1), Some(2));
    assert_eq!(area.battle_value(16), None);
    assert!(
        area.edit_many([Edit::Corner(2, 0, 20), Edit::Raise(2, 127)])
            .is_err()
    );
    assert_eq!(area.changes(), changed);
    assert!(area.can_undo() && area.undo());
    assert!(!area.dirty() && !area.can_undo());
    assert!(area.can_redo() && area.redo());
    assert_eq!(area.changes(), changed);
    area.reset();
    assert!(area.changes().is_empty());
    assert!(area.undo());
    assert_eq!(area.changes(), changed);
    area.edit(Edit::Grid(1, 0)).unwrap();
    assert!(!area.can_redo());
    area.edit_many([Edit::Tile(1, TileField::Shade, 18), Edit::Adjustment(5, 42)])
        .unwrap();
    assert_eq!(area.bundle.heights.as_ref().unwrap()[5], 42);
    assert_eq!(TileField::Shade.get(area.bundle.records[1]), 18);
}

#[test]
fn half_cell_blockers_must_fit_the_map() {
    let mut field = field();
    assert!(field.edit(Edit::ActorPosition(0, 7, 0)).is_err());
    assert!(field.edit(Edit::ActorPosition(0, 0, 7)).is_err());
    assert!(!field.dirty());
    field.edit(Edit::ActorPosition(0, 6, 6)).unwrap();
}

#[test]
fn returning_to_a_half_cell_restores_the_original_flag_and_keeps_other_edits() {
    let mut field = field();
    field.edit(Edit::ActorPosition(0, 0, 0)).unwrap();
    field.edit(Edit::ActorFacing(0, 5)).unwrap();
    field.edit(Edit::ActorPosition(0, 3, 4)).unwrap();
    assert_eq!(field.actor_list()[0].placement.facing, Some(5));
    field.edit(Edit::ActorFacing(0, 2)).unwrap();
    assert!(!field.dirty());
    assert!(field.changes().is_empty());
}

#[test]
fn changes_target_only_edited_entry_bytes() {
    let (archive, exe) = fixture();
    let mut area = field();
    assert_eq!(area.actor_list()[0].placement.x2, 3);
    area.edit(Edit::ActorPosition(0, 3, 4)).unwrap();
    assert!(!area.dirty());
    let mut row = area.scenes[1];
    row.texture_v = 24;
    area.edit_many([
        Edit::ActorPosition(0, 3, 6),
        Edit::ActorFacing(0, 7),
        Edit::ActorScene(0, 43),
        Edit::Scene(1, row),
        Edit::Corner(7, 3, -12),
        Edit::Battle(1, 10),
        Edit::Encounter(0, 1, 3),
        Edit::Encounter(0, 8, 15),
    ])
    .unwrap();
    assert_eq!(area.actor_list()[0].scene, Some(row));
    let changes = area.changes();
    assert_eq!(changes.len(), 5);
    let modified = changes
        .iter()
        .map(|(index, data)| {
            let old = archive.decoded(*index).unwrap();
            assert_eq!(old.len(), data.len());
            data.iter()
                .zip(old)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .map(|(i, _)| i)
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    assert_eq!(
        modified,
        [
            vec![1, 8],
            vec![0],
            vec![0x58, 0x5a, 0x61],
            vec![17],
            vec![0x30 + 7 * 4 + 3]
        ]
    );
    let output = Archive::parse(archive.path(), archive.patched(&changes).unwrap()).unwrap();
    let reread = Area::read(0, &output, Some(&exe), None, None).unwrap();
    assert!(area.current == reread.current);
    assert_eq!(area.battle_value(1), Some(10));
    assert_eq!(
        area.encounter_block().unwrap().encounters[0].appearance_rate,
        15
    );
}

#[test]
fn exit_edits_copy_the_original_target_and_keep_the_trigger_and_actor() {
    let (archive, exe) = fixture();
    let archive = archive.with_executable(Some(&exe));
    let mut field = Area::read(0, &archive, Some(&exe), None, None).unwrap();
    let first = field.exit_table().unwrap().original(0).unwrap();
    let second = field.exit_table().unwrap().original(1).unwrap();
    field
        .edit_many([Edit::ActorFacing(0, 5), Edit::Exit(0, 1), Edit::Exit(1, 0)])
        .unwrap();
    let table = field.exit_table().unwrap();
    assert_eq!(table.rows[0].destinations, [second]);
    assert_eq!(table.rows[1].destinations, [first]);
    assert!(table.rows[0].holds(1, 0));
    assert!(table.rows[1].holds(1, 3));
    assert_eq!(field.actor_list()[0].placement.facing, Some(5));
    let changes = field.changes();
    assert_eq!(changes.len(), 1);
    let pack = archive.pack(&changes).unwrap();
    assert_eq!(archive.pack_entries(&pack).unwrap(), changes);
    assert!(field.undo());
    assert!(!field.dirty());
    assert_eq!(field.exit_table().unwrap().rows[0].destinations, [first]);
    assert!(
        field
            .edit_many([Edit::Exit(0, 1), Edit::Exit(1, 2)])
            .is_err()
    );
    assert!(!field.dirty());
}

#[test]
fn repeated_scene_ids_resolve_to_the_first_matching_record() {
    let (archive, exe) = fixture();
    let slot = archive.slot_at(SCENES).unwrap();
    let mut table = archive.decoded(slot).unwrap().to_vec();
    table[12..14].copy_from_slice(&42u16.to_le_bytes());
    let bytes = archive.patched(&[(slot, table)]).unwrap();
    let copy = Archive::parse(archive.path(), bytes).unwrap();
    let mut area = Area::read(0, &copy, Some(&exe), None, None).unwrap();
    let first = area.scenes[0];
    let mut second = area.scenes[1];
    second.texture_v = 16;
    area.edit(Edit::Scene(1, second)).unwrap();
    assert_eq!(area.actor_list()[0].scene, Some(first));
    assert_eq!(area.scenes[1], second);
}

#[test]
fn errors_cannot_partially_commit() {
    let mut area = field();
    let mut row = area.scenes[0];
    row.id = 12;
    for edit in [
        Edit::Battle(0, 16),
        Edit::Battle(16, 5),
        Edit::Corner(0, 4, 0),
        Edit::Code(16, 0),
        Edit::ActorFacing(0, 8),
        Edit::ActorScene(0, 100),
        Edit::ActorPosition(0, 8, 4),
        Edit::Grid(0, 2),
        Edit::Tile(1, TileField::Clut, 16),
        Edit::Scene(0, row),
        Edit::Encounter(0, 9, 3),
        Edit::Encounter(0, 2, 8),
        Edit::Encounter(8, 0, 0),
    ] {
        assert!(
            area.edit_many([Edit::Raise(2, 4), edit]).is_err(),
            "{edit:?}"
        );
        assert!(!area.dirty() && !area.can_undo());
    }
}

#[test]
fn glb_round_trip_moves_only_the_mesh_and_actor_positions() {
    let mut edited = field();
    let mut target = field();
    edited
        .edit_many([
            Edit::Raise(1, 2),
            Edit::Code(2, 0xA7),
            Edit::ActorPosition(0, 5, 5),
        ])
        .unwrap();
    let glb = edited.export_glb("AREA000").unwrap();
    target.import_glb(&glb).unwrap();
    assert_eq!(target.bundle.cells, edited.bundle.cells);
    assert_eq!(target.bundle.codes[2], 0);
    assert_eq!(target.actor_list(), edited.actor_list());
    assert!(target.import_glb(b"wrong file").is_err());
    assert!(target.undo());
    assert!(!target.dirty());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "Set BOF3_TREE to an extracted USA disc"]
fn retail_fields() {
    use std::{collections::BTreeSet, fs, path::PathBuf};
    let root = PathBuf::from(std::env::var_os("BOF3_TREE").expect("BOF3_TREE"));
    let exe = fs::read(root.join("SLUS_004.22")).unwrap();
    let game = fs::read(root.join("BIN/ETC/GAME.EMI")).unwrap();
    let first = fs::read(root.join(scenes::FIRST)).unwrap();
    let (mut actors, mut zones, mut exits, mut cells, mut textured, mut unwritten) =
        (0, 0, 0, 0, 0, 0);
    let mut areas = BTreeSet::new();
    let mut rerouted = 0;
    for world in 0..5 {
        let directory = format!("BIN/WORLD{world:02}");
        for entry in fs::read_dir(root.join(&directory)).unwrap() {
            let path = format!(
                "{directory}/{}",
                entry.unwrap().file_name().to_string_lossy()
            );
            let Some(number) = area_number(&path) else {
                continue;
            };
            let archive = Archive::parse(&path, fs::read(root.join(&path)).unwrap())
                .unwrap()
                .with_executable(Some(&exe));
            let mut field = Area::read(number, &archive, Some(&exe), Some(&game), Some(&first))
                .unwrap_or_else(|e| panic!("{path} {e}"));
            assert!(areas.insert(number));
            assert!(field.facings.is_some() && field.facing_scripts.is_some());
            actors += field
                .actors
                .as_ref()
                .unwrap_or_else(|e| panic!("{path} {e}"))
                .len();
            zones += field
                .zones
                .as_ref()
                .unwrap_or_else(|e| panic!("{path} {e}"))
                .len();
            exits += field.exits().len();
            cells += field.bundle.cells.len();
            textured += field.textured;
            unwritten += field.unwritten;
            let source = field.export_glb(&path).unwrap();
            field.import_glb(&source).unwrap();
            assert!(field.changes().is_empty(), "{path}");
            field
                .edit(Edit::Code(
                    0,
                    if field.bundle.codes[0] == 0 { 0xA7 } else { 0 },
                ))
                .unwrap();
            let changes = field.changes();
            assert_eq!(changes.len(), 1);
            let original = archive.decoded(changes[0].0).unwrap();
            assert_eq!(
                original
                    .iter()
                    .zip(&changes[0].1)
                    .filter(|(a, b)| a != b)
                    .count(),
                1
            );
            let mut scene = field.scenes[0];
            scene.texture_page = if scene.texture_page == 7 { 9 } else { 7 };
            let rate = field.encounter_block().unwrap().encounters[0].appearance_rate;
            field
                .edit_many([
                    Edit::Scene(0, scene),
                    Edit::Battle(0, field.battle_value(0).unwrap() ^ 1),
                    Edit::Encounter(0, 8, rate ^ 1),
                ])
                .unwrap();
            if let Some(first) = field.actor_list().first() {
                let x2 = u16::from(first.placement.x2 == 0);
                field.edit(Edit::ActorPosition(0, x2, 0)).unwrap();
            }
            let table = field.exit_table().unwrap();
            if let Some(recipient) = table.rows.iter().position(|row| row.editable) {
                let donor = (0..table.rows.len())
                    .find(|&i| {
                        table.original(i).is_some()
                            && table.original(i) != table.original(recipient)
                    })
                    .unwrap();
                field.edit(Edit::Exit(recipient, donor)).unwrap();
                rerouted += 1;
            }
            let changes = field.changes();
            let pack = archive
                .pack(&changes)
                .unwrap_or_else(|e| panic!("{path} {e}"));
            assert_eq!(archive.pack_entries(&pack).unwrap(), changes, "{path}");
        }
    }
    assert_eq!(areas.len(), AREAS);
    assert_eq!(rerouted, 162);
    assert_eq!(
        (cells, actors, zones, exits, textured, unwritten),
        (1_263_531, 5_280, 666, 5_235, 688_118, 0)
    );
    eprintln!(
        "{AREAS} areas, {cells} cells, {actors} placements, {zones} zones, {exits} exits, {textured} textured, {unwritten} unresolved"
    );
}
