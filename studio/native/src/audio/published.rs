//! Read only the JSON payload in the public audio catalog.
use super::*;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    wav: String,
    title: String,
    group: String,
    rate: u32,
    frames: u64,
    #[serde(rename = "match")]
    comparison: Option<String>,
    master: Option<String>,
    #[serde(rename = "loop")]
    markers: Option<[u64; 2]>,
    rms: Option<f32>,
    source_rms: Option<f32>,
    master_peak: Option<f32>,
}

pub(super) fn read(root: &Path, data: &[u8]) -> Result<Recordings, String> {
    let payload = crate::storage::json_body(data, b"const studioTracks = ");
    let rows: Vec<Row> = serde_json::from_slice(payload).map_err(|e| e.to_string())?;
    let mut result = Recordings::default();
    let prepared = root.join("work/t2-prepared/audio");
    let audio = root.join("audio");
    for row in rows {
        if !row.wav.ends_with(".wav")
            || row.wav.split('/').any(|part| {
                matches!(part, "" | "." | "..")
                    || !part
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
            })
            || row.rate == 0
            || row.frames == 0
        {
            return Err("Invalid recording in audio catalog".into());
        }
        if let Some(folder) = row.comparison {
            if !matches!(
                folder.as_str(),
                "music" | "movie" | "magic00" | "s_xa00" | "voice"
            ) {
                return Err("Unknown comparison in audio catalog".into());
            }
            result.matched.insert(row.id.clone(), audio.join(folder));
        }
        if let Some(key) = row.master {
            if key.len() != 64 || !key.bytes().all(|c| c.is_ascii_hexdigit()) {
                return Err("Invalid master in audio catalog".into());
            }
            let master = Master {
                engine: audio.join(format!("masters/engine/{key}.wav")),
                master: audio.join(format!("masters/master/{key}.flac")),
                rate: row.rate,
                frames: row.frames,
                markers: row.markers,
                rms: row.rms.ok_or("Missing RMS")?,
                source_rms: row.source_rms.ok_or("Missing source RMS")?,
                master_peak: row.master_peak.ok_or("Missing peak")?,
            };
            result.masters.insert(row.id.clone(), master);
        }
        result.tracks.push(Track {
            search: format!("{} {} {}", row.title, row.id, row.wav).to_lowercase(),
            path: prepared.join(&row.wav),
            id: row.id,
            source: row.wav,
            title: row.title,
            group: row.group,
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    const TRACK: &str = r#"const studioTracks = [{"id":"cue","wav":"music/cue.wav","group":"Music","title":"Chase","rate":44100,"frames":88200,"match":"music","master":"0000000011111111222222223333333344444444555555556666666677777777","loop":[22050,88200],"rms":-12,"sourceRms":-13,"masterPeak":-1}];"#;

    #[test]
    fn public_paths_and_loop_match_engine_samples() {
        let library = read(Path::new("/"), TRACK.as_bytes()).unwrap();
        assert_eq!(
            library.tracks[0].path,
            Path::new("/work/t2-prepared/audio/music/cue.wav")
        );
        assert_eq!(library.matched["cue"], Path::new("/audio/music"));
        let m = &library.masters["cue"];
        assert_eq!(m.range(), Some([0.5, 2.0]));
        assert!(m.engine.starts_with("/audio/masters/engine"));
        assert!(m.master.starts_with("/audio/masters/master"));
    }

    #[test]
    fn public_catalog_cannot_execute_script_or_escape_the_audio_tree() {
        for invalid in [
            format!("{TRACK}console.log(1);"),
            TRACK.replace("music/cue", "../cue"),
            TRACK.replace("0000", "/../"),
            TRACK.replace("music/cue", "%2f/cue"),
        ] {
            assert!(read(Path::new("/"), invalid.as_bytes()).is_err());
        }
    }
}
