//! Encode the preview on a worker and commit the chosen file only after FFmpeg exits.
use super::{
    files,
    sound::{Mix, RATE},
};
use rune::Pixels;
use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
};
use tempfile::NamedTempFile;

const FPS: f64 = 30.;
enum Frame {
    Pixels(u32, Vec<u8>),
    End(u32),
}

pub(super) struct Recorder {
    sender: SyncSender<Frame>,
    finish: Finish,
    sent: u32,
    end: u32,
}
pub(super) struct Finish(Receiver<Result<(), String>>);

impl Finish {
    pub fn take(&mut self) -> Option<Result<(), String>> {
        match self.0.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err("Video encoder stopped".into())),
        }
    }
}

fn audio(mix: Mix<'_>) -> Result<Option<NamedTempFile>, String> {
    let mut time = 0.;
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let temp = NamedTempFile::new().map_err(|e| e.to_string())?;
    let mut writer = hound::WavWriter::create(temp.path(), spec).map_err(|e| e.to_string())?;
    while time < mix.scene.duration {
        let samples = mix.chunk(time, 2.)?;
        if samples.is_empty() {
            return Ok(None);
        }
        let mut block = writer.get_i16_writer(samples.len() as u32);
        for sample in samples {
            block.write_sample(sample);
        }
        block.flush().map_err(|e| e.to_string())?;
        time += 2.;
    }
    writer.finalize().map_err(|e| e.to_string())?;
    Ok(Some(temp))
}

fn write_frames(mut pipe: impl Write, frames: Receiver<Frame>) -> Result<(), String> {
    let mut last = Vec::new();
    let mut count = 0;
    for frame in frames {
        let target = match frame {
            Frame::Pixels(t, _) | Frame::End(t) => t,
        };
        while count < target && !last.is_empty() {
            pipe.write_all(&last).map_err(|e| format!("FFmpeg · {e}"))?;
            count += 1;
        }
        match frame {
            Frame::Pixels(_, pixels) => last = pixels,
            Frame::End(_) => return Ok(()),
        }
    }
    Err("Recording canceled".into())
}

impl Recorder {
    pub fn new(mix: Mix<'_>) -> Result<Self, String> {
        Self::create(mix, files::destination("scene.webm")?)
    }
    pub(super) fn create(mix: Mix<'_>, destination: PathBuf) -> Result<Self, String> {
        let folder = destination.parent().ok_or("Choose a destination folder")?;
        let temp = NamedTempFile::new_in(folder).map_err(|e| e.to_string())?;
        let audio = audio(mix)?;
        let mut command = Command::new("ffmpeg");
        command.args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgba",
            "-video_size",
            &mix.scene.resolution,
            "-framerate",
            "30",
            "-i",
            "pipe:0",
        ]);
        if let Some(track) = &audio {
            command
                .arg("-i")
                .arg(track.path())
                .args(["-c:a", "libopus", "-shortest"]);
        }
        let mut child = command
            .args([
                "-c:v",
                "libvpx-vp9",
                "-deadline",
                "realtime",
                "-cpu-used",
                "6",
                "-threads",
                "4",
                "-row-mt",
                "1",
                "-pix_fmt",
                "yuv420p",
                "-b:v",
                "8M",
                "-f",
                "webm",
                "-y",
            ])
            .arg(temp.path())
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("FFmpeg · {e}"))?;
        let pipe = child.stdin.take().ok_or("Cannot start video pipe")?;
        let (sender, frames) = mpsc::sync_channel(2);
        let (done, result) = mpsc::channel();
        thread::spawn(move || {
            let sent = write_frames(pipe, frames);
            if sent.is_err() {
                let _ = child.kill();
            }
            let status = child.wait();
            let result = sent.and_then(|_| {
                if !status.map_err(|e| e.to_string())?.success() {
                    return Err("FFmpeg could not encode WebM".into());
                }
                temp.persist(destination).map_err(|e| e.to_string())?;
                Ok(())
            });
            drop(audio);
            let _ = done.send(result);
        });
        Ok(Self {
            sender,
            finish: Finish(result),
            sent: 0,
            end: 0,
        })
    }

    pub fn frame(&mut self, pixels: &Pixels, mix: Mix<'_>) -> Result<(), String> {
        let n = (mix.scene.time * FPS).round() as u32;
        self.end = n.max(1);
        if n < self.sent {
            return Ok(());
        }
        let data = pixels
            .with_rgba(|_, _, p| p.to_vec())
            .ok_or("Missing video frame")?;
        match self.sender.try_send(Frame::Pixels(n, data)) {
            Ok(()) => self.sent = n + 1,
            Err(mpsc::TrySendError::Full(_)) => {}
            Err(mpsc::TrySendError::Disconnected(_)) => {
                return Err("FFmpeg stopped recording".into());
            }
        }
        Ok(())
    }

    pub fn finish(self) -> Result<Finish, String> {
        self.sender
            .send(Frame::End(self.end))
            .map_err(|_| "FFmpeg stopped recording")?;
        Ok(self.finish)
    }
}
