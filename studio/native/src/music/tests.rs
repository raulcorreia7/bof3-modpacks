use super::*;
use bank::{Bank, wav};
use midi::{Score, Values};
use std::fs;

fn midi(tracks: &[&[u8]]) -> Vec<u8> {
    let mut bytes = b"MThd\0\0\0\x06\0".to_vec();
    bytes.extend([(tracks.len() > 1) as u8, 0, tracks.len() as u8, 0, 48]);
    for track in tracks {
        bytes.extend(b"MTrk");
        bytes.extend((track.len() as u32).to_be_bytes());
        bytes.extend_from_slice(track);
    }
    bytes
}

fn one_note() -> Vec<u8> {
    midi(&[&[
        0, 255, 81, 3, 7, 161, 32, 0, 144, 60, 110, 48, 128, 60, 40, 0, 255, 47, 0,
    ]])
}

fn chunk(tag: &[u8; 4], bytes: &[u8]) -> Vec<u8> {
    let mut data = tag.to_vec();
    data.extend((bytes.len() as u32).to_le_bytes());
    data.extend(bytes);
    data
}

fn bank() -> Vec<u8> {
    let mut sf = b"sfbk".to_vec();
    let mut sdta = b"sdta".to_vec();
    sdta.extend(chunk(b"smpl", &[0, 96, 0, 160, 0, 96, 0, 160]));
    sf.extend(chunk(b"LIST", &sdta));
    let mut pdta = b"pdta".to_vec();
    let mut ph = [0; 76];
    ph[38 + 24] = 1;
    let mut inst = [0; 44];
    inst[22 + 20] = 1;
    let mut header = [0; 92];
    header[..6].copy_from_slice(b"VAG003");
    header[24] = 4;
    header[32] = 4;
    header[36..40].copy_from_slice(&8000_u32.to_le_bytes());
    header[40] = 60;
    pdta.extend(chunk(b"phdr", &ph));
    pdta.extend(chunk(b"pbag", &[0, 0, 0, 0, 1, 0, 0, 0]));
    pdta.extend(chunk(b"pgen", &[41, 0, 0, 0]));
    pdta.extend(chunk(b"inst", &inst));
    pdta.extend(chunk(b"ibag", &[0, 0, 0, 0, 2, 0, 0, 0]));
    pdta.extend(chunk(b"igen", &[54, 0, 1, 0, 53, 0, 0, 0]));
    pdta.extend(chunk(b"shdr", &header));
    sf.extend(chunk(b"LIST", &pdta));
    chunk(b"RIFF", &sf)
}

#[test]
fn tempo_map_running_status_and_controllers_survive_merge() {
    let midi = midi(&[
        &[
            0, 255, 81, 3, 7, 161, 32, 48, 255, 81, 3, 15, 66, 64, 48, 255, 47, 0,
        ],
        &[
            0, 240, 2, 1, 247, 0, 192, 5, 0, 176, 10, 0, 0, 144, 60, 100, 48, 60, 0, 0, 64, 80, 48,
            64, 0,
        ],
    ]);
    let mut score = Score::parse(&midi).unwrap();
    assert_eq!(score.duration, 1.5);
    assert_eq!(score.notes[1].start, 0.5);
    assert_eq!(score.notes[1].program, 5);
    assert_eq!(score.notes[1].pan, -1.);
    assert_eq!(score.grid(1., 2), (72, 24));
    assert_eq!(score.grid(1.16, 3), (80, 16));
    score.speed = 200;
    score.channels[0].program = Some(2);
    let bytes = score.encode();
    assert!(bytes.windows(4).any(|p| p == [240, 2, 1, 247]));
    let edited = Score::parse(&bytes).unwrap();
    assert_eq!(edited.duration, 0.75);
    assert_eq!(edited.notes[1].program, 2);
    assert_eq!(edited.notes[1].values, score.notes[1].values);
    assert_eq!(edited.encode(), bytes);
}

#[test]
fn roll_index_preserves_long_notes_and_exact_window_edges_across_tempo_changes() {
    let mut track = vec![0, 144, 24, 90];
    for i in 0..420 {
        if i == 180 {
            track.extend([0, 255, 81, 3, 15, 66, 64]);
        }
        track.extend([0, 145, 72, 80, 1, 129, 72, 0]);
    }
    track.extend([1, 128, 24, 0, 0, 255, 47, 0]);
    let score = Score::parse(&midi(&[&track])).unwrap();
    assert_eq!(score.pitch_range, (24, 72));
    assert_eq!(score.note_counts[..2], [1, 420]);
    for n in score.notes.iter().step_by(9) {
        let expected: Vec<_> = score
            .notes
            .iter()
            .enumerate()
            .filter_map(|(i, other)| (other.end >= n.start && other.start <= n.end).then_some(i))
            .collect();
        let actual: Vec<_> = score.notes_in(n.start, n.end).map(|(i, _)| i).collect();
        assert_eq!(actual, expected);
        assert_eq!(actual[0], 0);
    }
}

#[test]
fn native_tempo_edit_changes_only_initial_microseconds() {
    let mut original = one_note();
    let mut score = Score::parse(&original).unwrap();
    score.speed = 125;
    original[26..29].copy_from_slice(&400_000_u32.to_be_bytes()[1..]);
    assert_eq!(score.encode(), original);
    assert_eq!(score.tempo(), 150.);
}

#[test]
fn insert_retrigger_delete_and_history_preserve_channel_settings() {
    let mut doc = Session::new(&one_note(), bank()).unwrap();
    assert!(doc.edit(Edit::Insert).is_err());
    assert!(doc.edit(Edit::Delete).is_err());
    doc.fields[2] = "48".into();
    doc.edit(Edit::Insert).unwrap();
    assert_eq!(doc.selected, 1);
    assert_eq!(doc.score.note_counts[0], 2);
    assert_eq!(doc.score.notes[0].values.duration, 48);
    assert!(doc.dirty());
    doc.history(false);
    assert_eq!(doc.score.note_counts[0], 1);
    assert!(!doc.dirty());
    doc.score.speed = 125;
    doc.score.channels[0].solo = true;
    doc.history(true);
    assert_eq!(doc.score.note_counts[0], 2);
    assert_eq!(doc.score.notes.len(), 2);
    assert_eq!(doc.score.speed, 125);
    assert!(doc.score.channels[0].solo);
    doc.fields[1] = "76".into();
    doc.edit(Edit::Apply).unwrap();
    assert_eq!(
        doc.score.notes[1].values,
        Values {
            key: 60,
            velocity: 76,
            tick: 48,
            duration: 48
        }
    );
    doc.edit(Edit::Delete).unwrap();
    assert_eq!(doc.score.notes.len(), 1);
    assert_eq!(doc.score.note_counts[0], 1);
    doc.fields[0] = "72".into();
    doc.edit(Edit::Apply).unwrap();
    assert_eq!(doc.score.pitch_range, (72, 72));
    assert!(doc.will_discard(Import::Midi));
    assert!(!doc.will_discard(Import::Bank));
    assert!(doc.import(Import::Midi, "bad.mid".into(), vec![]).is_err());
    assert!(doc.dirty());
    doc.import(Import::Midi, "original.mid".into(), one_note())
        .unwrap();
    assert_eq!(doc.score.pitch_range, (60, 60));
    assert!(!doc.dirty());
    assert!(doc.undo.is_empty());
}

#[test]
fn swapping_samples_preserves_bank_structure_and_requires_exact_layout() {
    let mut doc = Session::new(&one_note(), bank()).unwrap();
    assert_eq!(doc.sample_id().unwrap(), 3);
    assert_eq!(doc.bank.samples[0].repeat, Some(0..4));
    let next = [-2000, 3000, 1000, -1000];
    for wrong in [
        wav(&next, 16000, 1),
        wav(&next, 8000, 2),
        wav(&next[..2], 8000, 1),
    ] {
        assert!(
            doc.import(Import::Sample, "bad.wav".into(), wrong.unwrap())
                .is_err()
        );
    }
    assert!(!doc.dirty());
    doc.import(
        Import::Sample,
        "new.wav".into(),
        wav(&next, 8000, 1).unwrap(),
    )
    .unwrap();
    assert!(doc.will_discard(Import::Bank));
    assert!(!doc.will_discard(Import::Midi));
    let reloaded = Bank::parse(doc.bank.bytes.clone()).unwrap();
    assert_eq!(reloaded.samples[0].data, next);
    assert_eq!(reloaded.samples[0].repeat, Some(0..4));
    assert_eq!(reloaded.presets[&0][0].root, 60.);
}

#[test]
fn shared_sample_regions_audition_the_exported_pcm() {
    let mut sf = bank();
    let header = sf.windows(4).position(|w| w == b"shdr").unwrap();
    let mut shared = sf[header + 8..header + 8 + 46].to_vec();
    shared[20] = 2;
    sf.splice(header + 8 + 46..header + 8 + 46, shared);
    for offset in [
        4,
        sf.windows(4).rposition(|w| w == b"LIST").unwrap() + 4,
        header + 4,
    ] {
        let n = u32::from_le_bytes(sf[offset..offset + 4].try_into().unwrap());
        sf[offset..offset + 4].copy_from_slice(&(n + 46).to_le_bytes());
    }
    let mut edited = Bank::parse(sf).unwrap();
    edited
        .replace(1, &wav(&[123, -123], 8000, 1).unwrap())
        .unwrap();
    assert_eq!(&edited.samples[0].data[2..], &[123, -123]);
    let reopened = Bank::parse(edited.bytes).unwrap();
    assert_eq!(edited.samples[0].data, reopened.samples[0].data);
}

fn cue(id: &str, midi: &str, sf2: &str) -> Cue {
    Cue {
        id: id.into(),
        title: id.into(),
        source: "BGM/SEP".into(),
        reference: id.into(),
        detail: String::new(),
        midi: midi.into(),
        sf2: sf2.into(),
        wav: midi.trim_end_matches(".mid").to_string() + ".wav",
        bank: "test".into(),
        slot: 0,
        entry: 0,
        offset: 0,
        length: 0,
        selector: 0,
        header: 0,
        body: 0,
    }
}

#[test]
fn cue_clicked_during_a_load_opens_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let prepared = root.join("work/t2-prepared");
    fs::create_dir_all(prepared.join("audio/music/BGM")).unwrap();
    fs::create_dir_all(prepared.join("audio/banks/test")).unwrap();
    fs::write(prepared.join("audio/music/BGM/a.mid"), one_note()).unwrap();
    fs::write(prepared.join("audio/music/BGM/b.mid"), one_note()).unwrap();
    fs::write(prepared.join("audio/banks/test/bank.sf2"), bank()).unwrap();
    let project = Project::fixture(root);
    let mut music = Music::new(&project);
    music.requested = true;
    music.catalog = vec![
        cue(
            "audio:music:A",
            "audio/music/BGM/a.mid",
            "audio/banks/test/bank.sf2",
        ),
        cue(
            "audio:music:B",
            "audio/music/BGM/b.mid",
            "audio/banks/test/bank.sf2",
        ),
    ];
    music.filter();
    music.session = Some(Box::new(Session::new(&one_note(), bank()).unwrap()));
    music.active = 0;
    music.load(Request::Cue(1));
    music.request(Request::Cue(0));
    let mut tx = rune::Tx::default();
    for _ in 0..4 {
        music.poll(&project, &mut tx);
    }
    assert_eq!(music.active, 0);
    assert!(music.pending.is_none());
}

#[test]
fn prepared_audio_can_be_cancelled_reused_and_invalidated_without_opening_a_device() {
    let dir = tempfile::tempdir().unwrap();
    let mut music = Music::new(&Project::fixture(dir.path()));
    music.session = Some(Box::new(Session::new(&one_note(), bank()).unwrap()));
    music.toggle();
    assert!(music.waiting);
    music.scrub(0.1);
    music.scrub(0.25);
    assert!(music.scrubbed.is_some());
    assert_eq!(music.cursor, 0.25);
    music.toggle();
    assert!(!music.waiting);
    assert!(music.scrubbed.is_none());
    let doc = music.session.as_mut().unwrap();
    assert!(doc.preview.is_none());
    doc.warm();
    while !doc.advance(&mut music.player).unwrap() {}
    let expected = render::render(&doc.score, &doc.bank, 0, 0., None, None).unwrap();
    assert_eq!(doc.cached(0, 0.).unwrap(), expected);
    assert_eq!(doc.cached(0, 0.25).unwrap(), &expected[16_000..]);
    assert!(doc.cached(1, 0.).is_none());
    doc.fields[0] = "61".into();
    doc.edit(Edit::Apply).unwrap();
    assert!(doc.preview.is_none());
    doc.warm();
    doc.history(false);
    assert!(doc.preview.is_none());
    doc.warm();
    doc.import(Import::Midi, "new.mid".into(), one_note())
        .unwrap();
    assert!(doc.preview.is_none());
}

#[test]
fn mix_obeys_mute_tempo_seek_and_backing_levels() {
    let mut doc = Session::new(&one_note(), bank()).unwrap();
    let mix = render::render(&doc.score, &doc.bank, 0, 0., None, None).unwrap();
    assert_eq!(mix.len(), render::RATE as usize);
    assert!(mix.last().unwrap().abs() > 0);
    assert!(mix.as_chunks::<2>().0.iter().all(|p| p[0] == p[1]));
    doc.score.speed = 200;
    let fast = render::render(&doc.score, &doc.bank, 2, 0.25, None, None).unwrap();
    assert_eq!(fast.len(), mix.len() / 4);
    doc.score.channels[0].mute = true;
    assert!(render::render(&doc.score, &doc.bank, 0, 0., None, None).is_err());
    let mut bed = vec![0; 2000];
    bed.extend([16384; 2000]);
    doc.import(
        Import::Backing,
        "bed.wav".into(),
        wav(&bed, 8000, 1).unwrap(),
    )
    .unwrap();
    let bed = doc.backing.as_mut().unwrap();
    bed.mix = 50;
    let with_bed = render::render(&doc.score, &doc.bank, 0, 0.25, None, Some(bed)).unwrap();
    assert!(with_bed.iter().all(|v| *v == 7500));
    assert!(render::render(&doc.score, &doc.bank, 0, 0., Some(0), Some(bed)).is_err());
}

#[test]
fn malformed_assets_fail_without_replacing_a_session() {
    let bytes = one_note();
    for n in 0..bytes.len() {
        assert!(Score::parse(&bytes[..n]).is_err());
    }
    let bytes = bank();
    for n in 0..bytes.len() {
        assert!(Bank::parse(bytes[..n].to_vec()).is_err());
    }
    assert!(Score::parse(&midi(&[&[0x80; 7]])).is_err());
    assert!(files::catalog(b"const musicCues=[];").is_err());
    assert!(files::catalog(b"const musicCues=[];alert(1);").is_err());
}

#[test]
fn repeated_exports_keep_both_edits() {
    let dir = tempfile::tempdir().unwrap();
    files::save(dir.path(), "sample.mid", &[1]).unwrap();
    files::save(dir.path(), "sample.mid", &[2]).unwrap();
    let exports = dir.path().join("edits/music");
    assert_eq!(fs::read(exports.join("sample.mid")).unwrap(), [1]);
    assert_eq!(fs::read(exports.join("001-sample.mid")).unwrap(), [2]);
}

#[test]
#[ignore = "requires BOF3_MODPACKS_ROOT with a prepared music catalog"]
fn prepared_cues_load_and_round_trip_native_events() {
    let root = crate::test_root();
    let Loaded::Catalog(rows) = files::index(&root).take().unwrap().unwrap() else {
        unreachable!()
    };
    eprintln!("Checking {} cues", rows.len());
    for (i, cue) in rows.iter().enumerate() {
        let Loaded::Cue(_, session) = files::cue(&root, i, cue)
            .take()
            .unwrap()
            .unwrap_or_else(|e| panic!("{} · {e}", cue.id))
        else {
            unreachable!()
        };
        let source = fs::read(root.join("work/t2-prepared").join(&cue.midi)).unwrap();
        let score = &session.score;
        assert_eq!(score.note_counts.iter().sum::<usize>(), score.notes.len());
        let start = score.duration / 2.;
        let before: Vec<_> = score
            .notes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| (n.end >= start && n.start <= start + 10.).then_some(i))
            .collect();
        let after: Vec<_> = score.notes_in(start, start + 10.).map(|(i, _)| i).collect();
        assert_eq!(before, after, "{}", cue.id);
        let exported = session.score.encode();
        let mut expected = source.clone();
        if source.ends_with(&[255, 47, 0, 0, 255, 47, 0]) {
            expected.truncate(expected.len() - 4);
            let len = (expected.len() - 22) as u32;
            expected[18..22].copy_from_slice(&len.to_be_bytes());
        }
        assert!(
            exported == expected || exported == source,
            "{} changed events",
            cue.id
        );
        assert!(session.sample_id().is_ok(), "{}", cue.id);
        if i == 0 {
            let at = Instant::now();
            let pcm = render::render(&session.score, &session.bank, 0, 0., None, None).unwrap();
            eprintln!(
                "Rendered {:.2} s to {} stereo frames in {:?}",
                session.score.duration,
                pcm.len() / 2,
                at.elapsed()
            );
        }
    }
}
