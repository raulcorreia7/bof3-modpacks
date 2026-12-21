//! FFmpeg pipes are owned by workers. Dropping a bounded receiver cancels a
//! stream on its next send and reaps the child, including a paused decoder.
use serde::Deserialize;
use std::{
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
};

pub(super) const RATE: u32 = 48000;
pub(super) const CHUNK: usize = RATE as usize / 4;
pub(super) type Queue<T> = Receiver<Result<T, String>>;

use super::Info;

#[derive(Deserialize)]
struct Probe {
    streams: Vec<Stream>,
    format: Format,
}
#[derive(Deserialize)]
struct Format {
    duration: Option<String>,
}
#[derive(Deserialize)]
struct Stream {
    codec_type: String,
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    nb_frames: Option<String>,
    duration: Option<String>,
}

fn fraction(text: &str) -> Option<f64> {
    let (a, b) = text.split_once('/')?;
    let fps = a.parse::<f64>().ok()? / b.parse::<f64>().ok()?;
    (0.1..=240.).contains(&fps).then_some(fps)
}

fn inspect(path: &Path, hint: Option<(f64, u32)>) -> Result<Info, String> {
    if !path.is_file() {
        return Err(format!("Missing video · {}", path.display()));
    }
    let output=Command::new("ffprobe")
        .args(["-v","error","-protocol_whitelist","file,pipe","-show_entries",
            "stream=codec_type,width,height,avg_frame_rate,r_frame_rate,nb_frames,duration:format=duration",
            "-of","json","-i"])
        .arg(path).output().map_err(|e|format!("ffprobe · {e}"))?;
    if !output.status.success() {
        return Err("Cannot inspect video".into());
    }
    let probe: Probe = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    let video = probe
        .streams
        .iter()
        .find(|s| s.codec_type == "video")
        .ok_or("Missing video stream")?;
    let width = video.width.unwrap_or_default();
    let height = video.height.unwrap_or_default();
    if !(1..=8192).contains(&width) || !(1..=8192).contains(&height) {
        return Err("Video dimensions outside preview limits".into());
    }
    // Preserve aspect ratio while bounding queued frames to 1280 × 960 RGBA.
    let scale = (1280. / f64::from(width))
        .min(960. / f64::from(height))
        .min(1.);
    let hint = hint.filter(|(fps, n)| (0.1..=240.).contains(fps) && *n > 0);
    let measured_rate = video
        .avg_frame_rate
        .as_deref()
        .and_then(fraction)
        .or_else(|| video.r_frame_rate.as_deref().and_then(fraction));
    let fps = hint
        .map(|h| h.0)
        .or(measured_rate)
        .ok_or("Unknown video frame rate")?;
    let duration = video
        .duration
        .as_ref()
        .or(probe.format.duration.as_ref())
        .and_then(|s| s.parse::<f64>().ok());
    let measured_frames = video
        .nb_frames
        .as_ref()
        .and_then(|n| n.parse::<u32>().ok())
        .or_else(|| duration.map(|s| (s * fps).round() as u32));
    if let Some((rate, count)) = hint
        && (measured_rate.is_some_and(|r| (r - rate).abs() > 0.001)
            || measured_frames.is_some_and(|n| n != count))
    {
        return Err("The recording does not match the cast timeline".into());
    }
    let frames = hint
        .map(|h| h.1)
        .or(measured_frames)
        .filter(|&n| n > 0 && n <= 20_000_000)
        .ok_or("Unknown video length")?;
    Ok(Info {
        width: (f64::from(width) * scale).round().max(1.) as u32,
        height: (f64::from(height) * scale).round().max(1.) as u32,
        audio: probe.streams.iter().any(|s| s.codec_type == "audio"),
        fps,
        frames,
    })
}

fn worker<T: Send + 'static>(
    depth: usize,
    work: impl FnOnce(&SyncSender<Result<T, String>>) -> Result<(), String> + Send + 'static,
) -> Queue<T> {
    let (tx, rx) = mpsc::sync_channel(depth);
    thread::spawn(move || {
        if let Err(e) = work(&tx) {
            let _ = tx.send(Err(e));
        }
    });
    rx
}

pub(super) fn probe(
    path: PathBuf,
    peer: Option<PathBuf>,
    hint: Option<(f64, u32)>,
) -> Queue<(Info, Option<Info>)> {
    worker(1, move |tx| {
        let info = inspect(&path, hint)?;
        let other = peer.map(|path| inspect(&path, hint)).transpose()?;
        if other.is_some_and(|b| info.frames != b.frames || (info.fps - b.fps).abs() > 0.001) {
            return Err("The clips have different time bases".into());
        }
        let _ = tx.send(Ok((info, other)));
        Ok(())
    })
}

/// Only the opening accepts a local double-rate edit, sampled on the original timeline.
pub(super) fn opening(
    a: PathBuf,
    b: PathBuf,
    (fps, frames): (f64, u32),
) -> Queue<(Info, Option<Info>)> {
    worker(1, move |tx| {
        let check = |path: &Path| {
            let mut info = inspect(path, None)?;
            if info.width * 3 != info.height * 4
                || ![1, 2].into_iter().any(|ratio| {
                    info.frames == frames * ratio
                        && (info.fps - fps * f64::from(ratio)).abs() < 0.001
                })
            {
                return Err(format!(
                    "Choose a 4∶3 opening with {frames} frames at {fps} fps or double both."
                ));
            }
            info.audio = true;
            info.frames = frames;
            info.fps = fps;
            Ok(info)
        };
        let _ = tx.send(Ok((check(&a)?, Some(check(&b)?))));
        Ok(())
    })
}

struct Pipe(Child);

impl Drop for Pipe {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn pipe(path: &Path, seconds: f64, args: &[&str]) -> Result<(Pipe, ChildStdout), String> {
    input_pipe(path, seconds, &[], args)
}

fn input_pipe(
    path: &Path,
    seconds: f64,
    format: &[&str],
    args: &[&str],
) -> Result<(Pipe, ChildStdout), String> {
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args([
        "-v",
        "error",
        "-nostdin",
        "-threads",
        "2",
        "-filter_threads",
        "1",
        "-protocol_whitelist",
        "file,pipe",
    ]);
    if seconds > 0. {
        ffmpeg.args(["-ss", &format!("{seconds:.9}")]);
    }
    let child = ffmpeg
        .args(format)
        .args(["-noautorotate", "-i"])
        .arg(path)
        .args(args)
        .args(["-threads", "1", "pipe:1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("ffmpeg · {e}"))?;
    let mut pipe = Pipe(child);
    let stream = pipe.0.stdout.take().ok_or("Unable to read FFmpeg")?;
    Ok((pipe, stream))
}

pub(crate) fn recording(path: &Path, format: &str) -> Result<super::recording::Samples, String> {
    use super::recording::{MAX_SAMPLES, Samples, TOO_LONG};
    let (mut decoder, mut stream) = input_pipe(
        path,
        0.,
        &["-xerror", "-f", format],
        &[
            "-map",
            "0:a:0",
            "-ac",
            "2",
            "-ar",
            &RATE.to_string(),
            "-f",
            "s16le",
        ],
    )?;
    let mut pcm = Vec::new();
    let mut data = vec![0; CHUNK * 4];
    loop {
        let n = read_chunk(&mut stream, &mut data)?;
        if n == 0 {
            break;
        }
        if pcm.len() + n / 2 > MAX_SAMPLES {
            return Err(TOO_LONG.into());
        }
        pcm.extend(
            data[..n]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| i16::from_le_bytes(*p)),
        );
    }
    if !decoder.0.wait().map_err(|e| e.to_string())?.success() {
        return Err("Cannot decode this recording with FFmpeg.".into());
    }
    Samples::new(2, RATE, pcm)
}

fn read_chunk(stream: &mut impl Read, data: &mut [u8]) -> Result<usize, String> {
    let mut size = 0;
    while size < data.len() {
        let n = stream.read(&mut data[size..]).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        size += n;
    }
    if !size.is_multiple_of(4) {
        return Err("Incomplete stereo recording.".into());
    }
    Ok(size)
}

pub(super) fn video(
    path: PathBuf,
    info: Info,
    frame: u32,
    play: bool,
    opening: bool,
) -> Queue<Vec<u8>> {
    worker(3, move |tx| {
        // Seek a fraction early to tolerate WebM's millisecond timestamp grid.
        let seconds = (info.seconds(frame) - 0.25 / info.fps).max(0.);
        let scale = format!("scale={}:{}:flags=area", info.width, info.height);
        let scale = if opening {
            format!("fps={},{}", info.fps, scale)
        } else {
            scale
        };
        let count = if play { info.frames - frame } else { 1 };
        let (_pipe, mut stream) = pipe(
            &path,
            seconds,
            &[
                "-map",
                "0:v:0",
                "-vf",
                &scale,
                "-frames:v",
                &count.to_string(),
                "-fps_mode",
                "passthrough",
                "-pix_fmt",
                "rgba",
                "-f",
                "rawvideo",
            ],
        )?;
        for i in 0..count {
            let mut pixels = vec![0; (info.width * info.height * 4) as usize];
            if let Err(e) = stream.read_exact(&mut pixels) {
                if i > 0 && e.kind() == ErrorKind::UnexpectedEof {
                    break;
                }
                return Err(format!(
                    "Cannot decode video at frame {} · {e}",
                    frame + i + 1
                ));
            }
            if tx.send(Ok(pixels)).is_err() {
                break;
            }
        }
        Ok(())
    })
}

pub(super) fn sound(path: PathBuf, seconds: f64, speed: f32, end: Option<f64>) -> Queue<Vec<i16>> {
    worker(3, move |tx| {
        // Input seeking can discard the first Opus packet even for "-ss 0".
        // Trim after resampling to get the same PCM as a linear decode.
        let start = (seconds * f64::from(RATE)).round() as u64;
        let mut trim = format!("aresample={RATE},atrim=start_sample={start}");
        if let Some(end) = end {
            let stop = (end * f64::from(RATE)).round() as u64;
            trim.push_str(&format!(":end_sample={stop}"));
        }
        // Change tempo without transposing the score. Keep 1× sample-exact.
        if speed == 0.25 {
            trim.push_str(",atempo=0.5,atempo=0.5");
        } else if speed != 1. {
            trim.push_str(&format!(",atempo={speed}"));
        }
        let (_pipe, mut stream) = pipe(
            &path,
            0.,
            &[
                "-map",
                "0:a:0",
                "-af",
                &trim,
                "-ac",
                "2",
                "-ar",
                &RATE.to_string(),
                "-f",
                "s16le",
            ],
        )?;
        let mut data = vec![0; CHUNK * 4];
        loop {
            let size = read_chunk(&mut stream, &mut data)?;
            if size == 0 {
                break;
            }
            let samples = data[..size]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| i16::from_le_bytes(*p))
                .collect();
            if tx.send(Ok(samples)).is_err() || size < data.len() {
                break;
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rational_rates_keep_frame_time() {
        let info = Info {
            fps: fraction("30000/1001").unwrap(),
            frames: 5000,
            width: 320,
            height: 240,
            audio: true,
        };
        assert_eq!(fraction("0/0"), None);
        assert_eq!(info.frame(info.seconds(3775)), 3775);
        assert_eq!(info.frame(50000.), 4999);
    }
}
