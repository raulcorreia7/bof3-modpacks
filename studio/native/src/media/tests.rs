use super::*;
use std::process::Command;

fn wait(player: &mut Player, done: impl Fn(&Player) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        player.poll();
        if done(player) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out · {}", player.note);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn probe_and_seek(path: PathBuf) {
    let (info, _) = decode::probe(path.clone(), None, None)
        .recv()
        .unwrap()
        .unwrap();
    let target = info.frames / 2;
    let sequential = decode::video(path.clone(), info, 0, true, false);
    let mut reference = Vec::new();
    for _ in 0..=target {
        reference = sequential.recv().unwrap().unwrap();
    }
    drop(sequential);
    let seeked = decode::video(path.clone(), info, target, false, false)
        .recv()
        .unwrap()
        .unwrap();
    assert!(
        reference == seeked,
        "seek mismatch at {target} · {}",
        path.display()
    );
    let last = decode::video(path.clone(), info, info.frames - 1, false, false)
        .recv()
        .unwrap()
        .unwrap();
    assert_eq!(last.len(), reference.len());
    if info.audio {
        let reference: Vec<_> = decode::sound(path.clone(), 0., 1., None)
            .into_iter()
            .flat_map(|chunk| chunk.unwrap())
            .skip((info.seconds(target) * f64::from(decode::RATE)).round() as usize * 2)
            .take(decode::CHUNK * 2)
            .collect();
        let sound = decode::sound(path.clone(), info.seconds(target), 1., None);
        let samples = sound.recv().unwrap().unwrap();
        assert_eq!(samples.len(), decode::CHUNK * 2);
        assert!(samples == reference, "audio samples drifted after seeking");
        let short: Vec<_> = decode::sound(
            path,
            info.seconds(target),
            1.,
            Some(info.seconds(target + 3)),
        )
        .into_iter()
        .flat_map(|chunk| chunk.unwrap())
        .collect();
        assert_eq!(short.len(), decode::RATE as usize / 10 * 2);
        assert!(
            short == reference[..short.len()],
            "tail cutoff changed audio samples"
        );
    }
}

#[test]
fn webm_frame_seek_audio_and_transition() {
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("clip.webm");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=128x96:r=30:duration=1",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=1100:sample_rate=48000:duration=1",
            "-c:v",
            "libvpx-vp9",
            "-c:a",
            "libopus",
        ])
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    probe_and_seek(path.clone());
    for wrong_timing in [(30., 29), (60., 30)] {
        assert!(
            decode::probe(path.clone(), Some(path.clone()), Some(wrong_timing))
                .recv()
                .unwrap()
                .is_err()
        );
    }
    let mut player = Player::default();
    let ticks = CastTicks::new(7000, 2, 7018, 30, Some(18)).unwrap();
    player.cast(
        path.clone(),
        Some(path.clone()),
        Some((30., 30)),
        Some(ticks),
    );
    wait(&mut player, |p| p.image.is_some());
    assert_eq!(player.view, View::Pair);
    assert!(player.second.is_some());
    assert_eq!(player.frame, 9);
    assert!(!player.playing);
    assert_eq!(player.timeline().unwrap().frames, 18);
    player.toggle();
    assert!(player.playing);
    assert_eq!(player.frame, 0);
    player.toggle();
    assert!(!player.playing);
    player.seek(5, false);
    player.toggle();
    assert_eq!(player.frame, 5);
    player.toggle();
    player.seek(25, false);
    assert_eq!(player.frame, 17);
    player.toggle_recording();
    assert_eq!(player.timeline().unwrap().frames, 30);
    player.seek(25, false);
    assert_eq!(player.frame, 25);
    player.toggle_recording();
    assert_eq!(player.frame, 9);
    assert!(player.poster);
    player.seek(ticks.key, false);
    wait(&mut player, |p| p.stream.is_none() && p.request.is_none());
    assert_eq!(player.frame, 9);
    assert_eq!(ticks.tick(player.frame), 7018);
    let reference = player.image.as_ref().unwrap().rgba();
    assert!(reference == player.second.as_ref().unwrap().rgba());
    let revamp = player.second.as_ref().unwrap().signature();
    player.switch(View::Revamp);
    assert!(player.probe.is_none() && player.request.is_none() && player.stream.is_none());
    assert_eq!(player.image.as_ref().unwrap().signature(), revamp);
    assert_eq!(player.frame, 9);
    assert_eq!(player.view, View::Revamp);
    assert!(player.second.is_none());
    assert!(reference == player.image.as_ref().unwrap().rgba());
    player.switch(View::Legacy);
    wait(&mut player, |p| p.image.is_some());
    assert_eq!(player.frame, 9);
    assert!(reference == player.image.as_ref().unwrap().rgba());
    player.open(path.clone());
    wait(&mut player, |p| p.image.is_some());
    assert_eq!(player.view, View::Legacy);
    assert!(player.second.is_none());
    assert!(player.ticks.is_none());
    assert_eq!(player.frame, 0);
    assert_eq!(player.timeline().unwrap().frames, 30);
    player.clear();
    assert!(!player.active());

    for speed in [0.25, 0.5, 1.5, 2.] {
        let samples: usize = decode::sound(path.clone(), 0., speed, None)
            .into_iter()
            .map(|chunk| chunk.unwrap().len() / 2)
            .sum();
        let seconds = samples as f32 / decode::RATE as f32;
        assert!(
            (seconds * speed - 1.).abs() < 0.05,
            "{speed}× took {seconds} s"
        );
    }
}

#[test]
fn legacy_keeps_the_running_decoder_and_its_waiting_frame() {
    let (left, frames) = std::sync::mpsc::channel();
    let (right, peer) = std::sync::mpsc::channel();
    let info = Info {
        width: 1,
        height: 1,
        fps: 30.,
        frames: 30,
        audio: false,
    };
    let mut player = Player {
        sources: vec!["a.webm".into(), "b.webm".into()],
        view: View::Pair,
        info: Some(info),
        peer: Some(info),
        playing: true,
        stream: Some(Stream {
            frames,
            peer: Some(peer),
            waiting: None,
            audio: None,
            connecting: None,
            first: 0,
            next: 0,
            started: None,
        }),
        ..Player::default()
    };
    left.send(Ok(vec![1, 2, 3, 255])).unwrap();
    assert!(!player.poll());
    player.switch(View::Legacy);
    assert!(right.send(Ok(vec![])).is_err());
    assert!(player.poll());
    assert!(player.playing);
    assert_eq!(player.pixels().unwrap().rgba(), [1, 2, 3, 255]);
    assert!(player.probe.is_none() && player.request.is_none());
}

#[test]
fn paired_frames_wait_for_the_matching_decoder() {
    let (send_a, frames) = std::sync::mpsc::channel();
    let (send_b, peer) = std::sync::mpsc::channel();
    let mut stream = Stream {
        frames,
        peer: Some(peer),
        waiting: None,
        audio: None,
        connecting: None,
        first: 0,
        next: 0,
        started: None,
    };
    send_a.send(Ok(vec![1])).unwrap();
    send_a.send(Ok(vec![2])).unwrap();
    assert_eq!(stream.receive(), Err(TryRecvError::Empty));
    assert_eq!(stream.receive(), Err(TryRecvError::Empty));
    send_b.send(Ok(vec![11])).unwrap();
    send_b.send(Ok(vec![12])).unwrap();
    assert_eq!(
        stream.receive().unwrap().unwrap(),
        (vec![1], Some(vec![11]))
    );
    assert_eq!(
        stream.receive().unwrap().unwrap(),
        (vec![2], Some(vec![12]))
    );
}

#[test]
fn key_frame_requires_valid_tick_bounds() {
    assert!(CastTicks::new(10, 0, 11, 6, None).is_none());
    assert!(CastTicks::new(10, 2, 11, 0, None).is_none());
    assert!(CastTicks::new(10, 2, 9, 6, None).is_none());
    assert!(CastTicks::new(10, 2, 21, 6, None).is_none());
    assert!(CastTicks::new(u32::MAX, 2, u32::MAX, 6, None).is_none());
    assert_eq!(CastTicks::new(10, 2, 11, 6, None).unwrap().key, 1);
    assert_eq!(CastTicks::new(10, 2, 20, 6, None).unwrap().key, 5);
    for boundary in [0, 1, 6, 8] {
        let ticks = CastTicks::new(10, 2, 12, 6, Some(boundary)).unwrap();
        assert!(ticks.effect_frames.is_none());
    }
}

#[test]
fn clips_show_only_the_selected_action_by_default() {
    // Exclude the first Reprisal or Influence title in Unmotivate #010 and Pollen #050.
    for (first, key, next, count) in [(7104, 7354, 7434, 165), (3466, 3670, 3812, 173)] {
        let ticks = CastTicks::new(first, 2, key, 270, Some(count)).unwrap();
        assert!(ticks.tick(count - 1) < next && ticks.tick(count) >= next);
        let mut player = Player {
            ticks: Some(ticks),
            info: Some(Info {
                fps: 29.90867,
                frames: 270,
                width: 320,
                height: 240,
                audio: false,
            }),
            ..Player::default()
        };
        player.seek(269, false);
        assert_eq!(player.frame, count - 1);
        player.toggle();
        assert_eq!(player.frame, 0);
        player.seek(42, true);
        player.toggle_recording();
        assert_eq!(player.frame, 42);
        assert_eq!(player.timeline().unwrap().frames, 270);
        player.seek(269, true);
        player.toggle_recording();
        assert!(player.playing);
        assert_eq!(player.frame, 0);
    }
}

#[test]
fn compact_switch_drops_tail_without_restarting_an_in_range_seek() {
    let ticks = CastTicks::new(7000, 2, 7018, 30, Some(18)).unwrap();
    let mut player = Player {
        sources: vec!["001.webm".into(), "revamp/001.webm".into()],
        ticks: Some(ticks),
        frame: 15,
        full_recording: true,
        view: View::Revamp,
        ..Player::default()
    };
    player.select_format(true);
    assert_eq!(player.primary(), PathBuf::from("revamp/001.mp4"));
    assert_eq!(player.frame, 15);
    assert!(!player.full_recording);
    for playing in [false, true] {
        player.select_format(false);
        assert_eq!(player.primary(), PathBuf::from("revamp/001.webm"));
        player.frame = 22;
        player.playing = playing;
        player.full_recording = true;
        player.select_format(true);
        assert!(!player.full_recording);
        assert_eq!(player.frame, if playing { 0 } else { ticks.key });
        assert_eq!(player.poster, !playing);
    }
}

#[test]
#[ignore = "requires BOF3_MODPACKS_ROOT with published Inferno masters and previews"]
fn inferno_pair_seeks_both_formats() {
    let root = crate::test_root().join("casts");
    let index: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("index.json")).unwrap()).unwrap();
    let cast = index["casts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == 93)
        .unwrap();
    let number = |key: &str| u32::try_from(cast[key].as_u64().unwrap()).unwrap();
    let frames = number("frames");
    let ticks = CastTicks::new(
        number("firstTick"),
        number("stride"),
        number("tick"),
        frames,
        Some(number("effectFrames")),
    )
    .unwrap();
    let mut player = Player::default();
    let path = |field: &str, view: &str| root.join(cast[field][view].as_str().unwrap());
    player.cast(
        path("variants", "original"),
        Some(path("variants", "revamp")),
        Some((cast["fps"].as_f64().unwrap(), frames)),
        Some(ticks),
    );
    assert!(player.has_compact);
    for compact in [false, true] {
        player.set_format(compact);
        let field = if compact { "previews" } else { "variants" };
        assert_eq!(player.primary(), path(field, "original"));
        assert_eq!(player.source(1), path(field, "revamp"));
        wait(&mut player, |p| p.image.is_some() && p.second.is_some());
        assert_eq!(player.frame, ticks.key);
        assert_eq!(player.timeline().unwrap().frames, number("effectFrames"));
        assert!(player.note.is_empty());
    }
}

#[test]
#[ignore = "requires BOF3_MODPACKS_ROOT opening movies"]
fn opening_can_compare_every_preview_and_master_through_last_frame() {
    let root = crate::test_root();
    for (original, extension) in [
        ("catalog/capcom30.webm", "webm"),
        ("work/t2-prepared/fmv/capcom30.mkv", "mkv"),
    ] {
        let original = root.join(original);
        let mut player = Player::default();
        for treatment in ["faithful", "detail", "anime"] {
            let path = root.join(format!("movies/{treatment}.{extension}"));
            player.opening([original.clone(), path], original.clone(), (30., 231), 122);
            wait(&mut player, |p| p.pair().is_some() || !p.note.is_empty());
            assert!(player.note.is_empty(), "{}", player.note);
            let (left, right) = player.pair().unwrap();
            assert_eq!(left.size(), (320, 240));
            assert_eq!(right.size(), (1280, 960));
            assert_eq!(player.duration(), 7.7);
            assert_eq!(player.fps(), 30.);
            assert_eq!(player.frame_index(), 122);
            assert!(!player.has_compact);
            player.seek(230, false);
            wait(&mut player, |p| p.request.is_none() && p.stream.is_none());
            assert!(player.note.is_empty(), "{}", player.note);
            assert!(player.pair().is_some());
        }
    }
}

#[test]
fn local_opening_rejects_mismatches_and_samples_double_rate() {
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let make = |name: &str, size: &str, rate: u32| {
        let path = folder.path().join(name);
        let status = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                &format!("testsrc2=size={size}:rate={rate}:duration=1"),
                "-c:v",
                "ffv1",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        path
    };
    let original = make("original.mkv", "64x48", 30);
    let local = make("local.mkv", "64x48", 60);
    let invalid = make("invalid.mkv", "64x64", 30);
    for (path, frames) in [(invalid, 30), (local.clone(), 31)] {
        assert!(
            decode::opening(original.clone(), path, (30., frames))
                .recv()
                .unwrap()
                .is_err()
        );
    }
    let mut player = Player::default();
    let first = [original.clone(), local.clone()];
    player.opening(first.clone(), original.clone(), (30., 30), 12);
    wait(&mut player, |p| p.pair().is_some());
    assert_eq!(player.frame_index(), 12);
    player.toggle();
    assert_eq!(player.frame_index(), 0, "play starts before the poster");
    player.seek(18, false);
    let mut swapped = first;
    swapped.swap(0, 1);
    player.opening(swapped, original.clone(), (30., 30), player.frame_index());
    wait(&mut player, |p| p.pair().is_some());
    player.toggle();
    assert_eq!(player.frame_index(), 18, "play resumes after a swap");
    player.hide();

    let (_, peer) = decode::opening(original, local.clone(), (30., 30))
        .recv()
        .unwrap()
        .unwrap();
    let info = peer.unwrap();
    let reference = decode::video(local.clone(), info, 0, true, true)
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(reference.len(), 30);
    for frame in [5, 14, 29] {
        let sought = decode::video(local.clone(), info, frame, false, true)
            .recv()
            .unwrap()
            .unwrap();
        assert!(sought == reference[frame as usize], "mismatch at {frame}");
    }
}
