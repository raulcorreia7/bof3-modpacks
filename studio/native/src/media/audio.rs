use super::decode::{self, Queue};
use rodio::{OutputStream, Sink, buffer::SamplesBuffer};
use std::{
    path::PathBuf,
    sync::mpsc::{self, TryRecvError},
};

pub(crate) struct Audio {
    queue: Queue<Vec<i16>>,
    pub sink: Sink,
    _alive: mpsc::Sender<()>,
    submitted: usize,
    ended: bool,
}

impl Audio {
    pub fn ready(&self) -> bool {
        self.submitted > 0 || self.ended
    }

    // Some host drivers wait for a device during setup and teardown. Keep the
    // output stream on its own thread; dropping Audio releases the wait.
    pub fn connect(path: PathBuf, seconds: f64) -> Queue<Self> {
        Self::at_speed(path, seconds, 1., None)
    }

    pub(super) fn at_speed(
        path: PathBuf,
        seconds: f64,
        speed: f32,
        end: Option<f64>,
    ) -> Queue<Self> {
        let (ready, rx) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let (stream, handle) = match OutputStream::try_default() {
                Ok(pair) => pair,
                Err(e) => {
                    let _ = ready.send(Err(format!("Audio unavailable · {e}")));
                    return;
                }
            };
            let (alive, lifetime) = mpsc::channel();
            let device = Sink::try_new(&handle)
                .map(|sink| {
                    sink.pause();
                    Self {
                        queue: decode::sound(path, seconds, speed, end),
                        sink,
                        _alive: alive,
                        submitted: 0,
                        ended: false,
                    }
                })
                .map_err(|e| e.to_string());
            if ready.send(device).is_ok() {
                let _ = lifetime.recv();
            }
            drop(stream);
        });
        rx
    }

    pub fn fill(&mut self) -> Result<(), String> {
        while !self.ended && self.sink.len() < 3 {
            match self.queue.try_recv() {
                Ok(Ok(samples)) => {
                    self.sink
                        .append(SamplesBuffer::new(2, decode::RATE, samples));
                    self.submitted += 1;
                }
                Ok(Err(e)) => return Err(e),
                Err(TryRecvError::Disconnected) => self.ended = true,
                Err(TryRecvError::Empty) => break,
            }
        }
        Ok(())
    }

    pub fn ended(&self) -> bool {
        self.ended && self.sink.empty()
    }

    pub fn elapsed(&self) -> Option<f64> {
        if self.sink.empty() {
            return None;
        }
        // Rodio resets get_pos at each queued buffer boundary.
        let played = self.submitted.saturating_sub(self.sink.len());
        Some(
            played as f64 * decode::CHUNK as f64 / f64::from(decode::RATE)
                + self.sink.get_pos().as_secs_f64(),
        )
    }
}
