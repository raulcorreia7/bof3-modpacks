//! Shared video transport for recorded casts and prepared movies.
#[cfg(not(target_arch = "wasm32"))]
mod audio;
#[cfg(target_arch = "wasm32")]
mod browser;
mod controls;
#[cfg(not(target_arch = "wasm32"))]
mod decode;
pub(crate) mod recording;
mod volume;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use audio::Audio;
pub(crate) use controls::comparison;
#[cfg(not(target_arch = "wasm32"))]
use decode::Queue;
use rune::Pixels;
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::{
    sync::mpsc::TryRecvError,
    time::{Duration, Instant},
};
pub(crate) use volume::Volume;

/// Carry audition settings across a recorded and a live view of one action.
#[derive(Clone, Copy)]
pub(crate) struct ReviewState {
    pub volume: Volume,
    pub speed: f32,
    pub repeat: bool,
    pub frame: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum View {
    Legacy,
    Revamp,
    Pair,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CastTicks {
    first: u32,
    stride: u32,
    key: u32,
    effect_frames: Option<u32>,
}

impl CastTicks {
    pub fn new(
        first: u32,
        stride: u32,
        reviewed: u32,
        frames: u32,
        effect_frames: Option<u32>,
    ) -> Option<Self> {
        let last = first.checked_add(stride.checked_mul(frames.checked_sub(1)?)?)?;
        if stride == 0 || !(first..=last).contains(&reviewed) {
            return None;
        }
        let key =
            ((u64::from(reviewed - first) + u64::from(stride / 2)) / u64::from(stride)) as u32;
        let effect_frames = effect_frames.filter(|&n| key < n && n < frames);
        Some(Self {
            first,
            stride,
            key,
            effect_frames,
        })
    }

    fn tick(self, frame: u32) -> u32 {
        self.first.saturating_add(frame.saturating_mul(self.stride))
    }
}

#[derive(Clone, Copy, Debug)]
struct Info {
    #[cfg(not(target_arch = "wasm32"))]
    pub width: u32,
    #[cfg(not(target_arch = "wasm32"))]
    pub height: u32,
    pub fps: f64,
    pub frames: u32,
    pub audio: bool,
}

impl Info {
    pub fn seconds(self, frame: u32) -> f64 {
        f64::from(frame) / self.fps
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn frame(self, seconds: f64) -> u32 {
        ((seconds * self.fps).round() as u32).min(self.frames - 1)
    }
}

#[cfg(not(target_arch = "wasm32"))]
type Frame = (Vec<u8>, Option<Vec<u8>>);

#[cfg(not(target_arch = "wasm32"))]
struct Stream {
    frames: Queue<Vec<u8>>,
    peer: Option<Queue<Vec<u8>>>,
    waiting: Option<Vec<u8>>,
    audio: Option<Audio>,
    connecting: Option<(Queue<Audio>, Instant)>,
    first: u32,
    next: u32,
    started: Option<Instant>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Stream {
    // A faster decoder must never advance a pane on its own. Hold at most one
    // left frame while the matching right frame is still in flight.
    fn receive(&mut self) -> Result<Result<Frame, String>, TryRecvError> {
        let pixels = match self.waiting.take() {
            Some(pixels) => pixels,
            None => match self.frames.try_recv()? {
                Ok(pixels) => pixels,
                Err(error) => return Ok(Err(error)),
            },
        };
        let Some(peer) = &self.peer else {
            return Ok(Ok((pixels, None)));
        };
        match peer.try_recv() {
            Ok(result) => Ok(result.map(|right| (pixels, Some(right)))),
            Err(error) => {
                self.waiting = Some(pixels);
                Err(error)
            }
        }
    }
}

pub struct Player {
    sources: Vec<PathBuf>,
    opening: Option<PathBuf>,
    view: View,
    compact: bool,
    has_compact: bool,
    #[cfg(target_arch = "wasm32")]
    web: browser::Playback,
    hint: Option<(f64, u32)>,
    ticks: Option<CastTicks>,
    #[cfg(not(target_arch = "wasm32"))]
    switch_time: Option<f64>,
    #[cfg(not(target_arch = "wasm32"))]
    probe: Option<Queue<(Info, Option<Info>)>>,
    info: Option<Info>,
    #[cfg(not(target_arch = "wasm32"))]
    peer: Option<Info>,
    image: Option<Pixels>,
    second: Option<Pixels>,
    #[cfg(not(target_arch = "wasm32"))]
    stream: Option<Stream>,
    #[cfg(not(target_arch = "wasm32"))]
    request: Option<Instant>,
    frame: u32,
    poster: bool,
    full_recording: bool,
    playing: bool,
    repeat: bool,
    volume: Volume,
    speed: f32,
    note: String,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            sources: vec![],
            opening: None,
            view: View::Legacy,
            compact: false,
            has_compact: false,
            #[cfg(target_arch = "wasm32")]
            web: browser::Playback::default(),
            hint: None,
            ticks: None,
            #[cfg(not(target_arch = "wasm32"))]
            switch_time: None,
            #[cfg(not(target_arch = "wasm32"))]
            probe: None,
            info: None,
            #[cfg(not(target_arch = "wasm32"))]
            peer: None,
            image: None,
            second: None,
            #[cfg(not(target_arch = "wasm32"))]
            stream: None,
            #[cfg(not(target_arch = "wasm32"))]
            request: None,
            frame: 0,
            poster: false,
            full_recording: false,
            playing: false,
            repeat: false,
            volume: Volume::new(65),
            speed: 1.,
            note: String::new(),
        }
    }
}

impl Player {
    pub(crate) fn state(&self) -> ReviewState {
        ReviewState {
            volume: self.volume,
            speed: self.speed,
            repeat: self.repeat,
            frame: (!self.poster && self.active()).then_some(self.frame),
        }
    }

    pub(crate) fn set_preferences(&mut self, state: ReviewState) {
        self.volume = state.volume;
        self.repeat = state.repeat;
        self.speed = state.speed;
    }

    pub fn clear(&mut self) {
        *self = Self {
            volume: self.volume,
            speed: self.speed,
            repeat: self.repeat,
            ..Self::default()
        };
    }

    pub fn active(&self) -> bool {
        !self.sources.is_empty()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn busy(&self) -> bool {
        self.playing || self.probe.is_some() || self.stream.is_some() || self.request.is_some()
    }

    pub(crate) fn error(&self) -> Option<&str> {
        #[cfg(target_arch = "wasm32")]
        if !self.web.failed {
            return None;
        }
        (self.image.is_none() && !self.note.is_empty()).then_some(self.note.as_str())
    }

    pub(crate) fn pixels(&self) -> Option<&Pixels> {
        self.image.as_ref()
    }
    pub(crate) fn frame_index(&self) -> u32 {
        self.frame
    }
    pub(crate) fn fps(&self) -> f64 {
        self.info.map_or(0., |i| i.fps)
    }
    pub(crate) fn duration(&self) -> f64 {
        self.timeline().map_or(0., |i| i.seconds(i.frames))
    }
    pub(crate) fn set_speed(&mut self, rate: f32) {
        if !rate.is_finite() {
            return;
        }
        let rate = rate.clamp(0.25, 4.);
        if self.speed == rate {
            return;
        }
        self.speed = rate;
        if self.playing {
            self.seek(self.frame, true);
        }
    }

    pub(crate) fn opening(
        &mut self,
        paths: [PathBuf; 2],
        original: PathBuf,
        timing: (f64, u32),
        frame: u32,
    ) {
        let poster = self.opening.is_none() || self.poster;
        #[cfg(target_arch = "wasm32")]
        let web = std::mem::take(&mut self.web);
        self.clear();
        #[cfg(target_arch = "wasm32")]
        {
            self.web = web;
        }
        self.view = View::Pair;
        self.sources = paths.into();
        self.opening = Some(original);
        self.hint = Some(timing);
        self.frame = frame.min(timing.1.saturating_sub(1));
        self.poster = poster;
        self.inspect();
    }

    pub(crate) fn pair(&self) -> Option<(&Pixels, &Pixels)> {
        Some((self.image.as_ref()?, self.second.as_ref()?))
    }

    pub fn open(&mut self, path: PathBuf) {
        self.cast(path, None, None, None);
    }

    pub fn cast(
        &mut self,
        path: PathBuf,
        revamp: Option<PathBuf>,
        timing: Option<(f64, u32)>,
        ticks: Option<CastTicks>,
    ) {
        self.cast_at(path, revamp, timing, ticks, None);
    }

    pub(crate) fn cast_at(
        &mut self,
        path: PathBuf,
        revamp: Option<PathBuf>,
        timing: Option<(f64, u32)>,
        ticks: Option<CastTicks>,
        frame: Option<u32>,
    ) {
        self.clear();
        if revamp.is_some() {
            self.view = View::Pair;
        }
        self.sources.push(path);
        self.sources.extend(revamp);
        self.has_compact = self.sources.iter().all(|path| {
            path.extension().is_some_and(|ext| ext == "webm")
                && crate::storage::is_file(path.with_extension("mp4"))
        });
        self.compact = self.has_compact && cfg!(target_arch = "wasm32");
        self.hint = timing;
        self.ticks = ticks;
        if let Some(frame) = frame {
            self.frame = timing.map_or(frame, |(_, n)| frame.min(n.saturating_sub(1)));
        } else if let Some(ticks) = ticks {
            self.frame = ticks.key;
            self.poster = true;
        }
        self.inspect();
    }

    fn source(&self, index: usize) -> PathBuf {
        if self.compact {
            self.sources[index].with_extension("mp4")
        } else {
            self.sources[index].clone()
        }
    }

    fn set_format(&mut self, compact: bool) {
        if !self.has_compact || self.compact == compact {
            return;
        }
        self.select_format(compact);
        self.inspect();
    }

    fn select_format(&mut self, compact: bool) {
        self.compact = compact;
        if compact {
            self.full_recording = false;
            if let Some(ticks) = self.ticks
                && ticks.effect_frames.is_some_and(|n| self.frame >= n)
            {
                self.frame = if self.playing { 0 } else { ticks.key };
                self.poster = !self.playing;
            }
        }
    }

    fn primary(&self) -> PathBuf {
        self.source(usize::from(self.view == View::Revamp))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn inspect(&mut self) {
        self.stream = None;
        self.request = None;
        self.info = None;
        self.peer = None;
        self.image = None;
        self.second = None;
        self.note.clear();
        let peer = (self.view == View::Pair).then(|| self.source(1));
        let hint = self.hint.map(|(fps, frames)| {
            let trim = self.ticks.and_then(|t| t.effect_frames);
            (
                fps,
                if self.compact {
                    trim.unwrap_or(frames)
                } else {
                    frames
                },
            )
        });
        self.probe = Some(
            if let Some(hint) = hint
                && self.opening.is_some()
            {
                decode::opening(self.primary(), self.source(1), hint)
            } else {
                decode::probe(self.primary(), peer, hint)
            },
        );
    }

    fn switch(&mut self, view: View) {
        if view == self.view || self.sources.len() != 2 {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.view == View::Pair && self.peer.is_some() && self.note.is_empty() {
                self.select_track(view);
                return;
            }
            self.switch_time = self.info.map(|i| i.seconds(self.frame));
        }
        self.view = view;
        self.inspect();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn select_track(&mut self, view: View) {
        // The pair is already probed on one timeline. Legacy can keep its
        // decoder and soundtrack running. Revamp needs its own soundtrack.
        if view == View::Revamp {
            self.info = self.peer;
            self.image = self.second.take();
            if self.stream.take().is_some() {
                self.request = Some(Instant::now());
            }
        } else if let Some(stream) = &mut self.stream {
            stream.peer = None;
        }
        self.view = view;
        self.peer = None;
        self.second = None;
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn set_volume(&mut self, level: u8) {
        let sink = self
            .stream
            .as_ref()
            .and_then(|v| v.audio.as_ref())
            .map(|a| &a.sink);
        self.volume.set(level, sink);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn hide(&mut self) {
        let pending = self.stream.as_ref().is_some_and(|s| s.started.is_none());
        self.playing = false;
        self.stream = None;
        if self.info.is_some() && (self.image.is_none() || pending) && self.note.is_empty() {
            self.request = Some(Instant::now());
        }
    }

    // Keep the probed duration intact. Only the player and its decoders use
    // the exclusive end of the first action.
    fn timeline(&self) -> Option<Info> {
        let mut info = self.info?;
        if !self.full_recording
            && let Some(n) = self.ticks.and_then(|t| t.effect_frames)
        {
            info.frames = info.frames.min(n);
        }
        Some(info)
    }

    fn toggle_recording(&mut self) {
        let Some(ticks) = self.ticks.filter(|t| t.effect_frames.is_some()) else {
            return;
        };
        self.full_recording = !self.full_recording;
        let Some(info) = self.timeline() else { return };
        if self.frame >= info.frames {
            self.seek(if self.playing { 0 } else { ticks.key }, self.playing);
            self.poster = !self.playing;
        } else if self.playing {
            self.seek(self.frame, true);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn seek(&mut self, frame: u32, play: bool) {
        let Some(info) = self.timeline() else { return };
        self.stream = None;
        self.poster = false;
        self.frame = frame.min(info.frames - 1);
        self.playing = play;
        self.note.clear();
        // Coalesce pointer events before launching a seek.
        self.request = Some(Instant::now() + Duration::from_millis(if play { 0 } else { 38 }));
    }

    fn toggle(&mut self) {
        if self.playing {
            self.hide();
            return;
        }
        let Some(info) = self.timeline() else { return };
        self.seek(
            if self.poster || self.frame + 1 >= info.frames {
                0
            } else {
                self.frame
            },
            true,
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn start(&mut self, info: Info) {
        let path = self.primary();
        let frames = decode::video(
            path.clone(),
            info,
            self.frame,
            self.playing,
            self.opening.is_some(),
        );
        let peer = self.peer.map(|mut other| {
            other.frames = info.frames;
            decode::video(
                self.source(1),
                other,
                self.frame,
                self.playing,
                self.opening.is_some(),
            )
        });
        let end = self
            .info
            .filter(|full| info.frames < full.frames)
            .map(|_| info.seconds(info.frames));
        // Use the original score even if both opening previews are silent.
        let path = self.opening.clone().unwrap_or(path);
        let connecting = (self.playing && info.audio).then(|| {
            (
                Audio::at_speed(path, info.seconds(self.frame), self.speed, end),
                Instant::now(),
            )
        });
        self.stream = Some(Stream {
            frames,
            peer,
            waiting: None,
            audio: None,
            connecting,
            first: self.frame,
            next: self.frame,
            started: None,
        });
        self.request = None;
    }

    fn finish(&mut self) {
        if self.playing && self.repeat {
            self.seek(0, true);
        } else {
            self.hide();
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn poll(&mut self) -> bool {
        if let Some(probe) = &self.probe {
            let result = match probe.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => Err("Video probe stopped".into()),
            };
            self.probe = None;
            match result {
                Ok((info, peer)) => {
                    self.info = Some(info);
                    self.peer = peer;
                    self.frame = self
                        .switch_time
                        .take()
                        .map_or_else(|| self.frame.min(info.frames - 1), |t| info.frame(t));
                    self.request = Some(Instant::now());
                }
                Err(e) => {
                    self.note = e;
                    self.image = None;
                    self.playing = false;
                }
            }
            return true;
        }
        let Some(info) = self.timeline() else {
            return false;
        };
        if self.request.is_some_and(|time| time <= Instant::now()) {
            self.start(info);
        }
        let Some(stream) = &mut self.stream else {
            return false;
        };
        if let Some((rx, start)) = &stream.connecting {
            match rx.try_recv() {
                Ok(Ok(audio)) => {
                    self.volume.apply(&audio.sink);
                    stream.audio = Some(audio);
                }
                Ok(Err(e)) => self.note = e,
                Err(TryRecvError::Empty) if start.elapsed() < Duration::from_secs(2) => {
                    return false;
                }
                Err(_) => self.note = "Audio device unavailable".into(),
            }
            stream.connecting = None;
        }
        if let Some(audio) = &mut stream.audio {
            if let Err(e) = audio.fill() {
                self.note = e;
                stream.audio = None;
            } else if !audio.ready() {
                return false;
            }
        }
        let mut target = stream.first;
        if let Some(start) = stream.started {
            let wall = start.elapsed().as_secs_f64();
            let elapsed = stream
                .audio
                .as_ref()
                .and_then(Audio::elapsed)
                // Sink length and position update separately at chunk boundaries.
                .filter(|&t| (wall - t).abs() < 0.1)
                .unwrap_or(wall);
            target = target.saturating_add((elapsed * info.fps * f64::from(self.speed)) as u32);
            if target >= info.frames && stream.next == info.frames {
                self.finish();
                return true;
            }
        }
        let mut newest = None;
        let mut done = false;
        // Never block a UI frame on the decoder, even during heavy seeking.
        for _ in 0..4 {
            if stream.next > target || stream.next >= info.frames {
                break;
            }
            match stream.receive() {
                Ok(Ok(bytes)) => {
                    newest = Some(bytes);
                    stream.next += 1;
                }
                Ok(Err(e)) => {
                    self.note = e;
                    self.playing = false;
                    done = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if stream.peer.is_some() {
                        self.note = "The paired recordings ended at different frames".into();
                        self.playing = false;
                    }
                    done = true;
                    break;
                }
            }
        }
        let changed = newest.is_some();
        if let Some((bytes, other)) = newest {
            self.frame = stream.next - 1;
            self.image = Some(Pixels::from_rgba(info.width, info.height, bytes));
            self.second = self
                .peer
                .zip(other)
                .map(|(i, pixels)| Pixels::from_rgba(i.width, i.height, pixels));
            if stream.started.is_none() {
                if let Some(audio) = &stream.audio {
                    audio.sink.play();
                }
                stream.started = Some(Instant::now());
            }
        }
        if done || (!self.playing && changed) {
            self.finish();
            return true;
        }
        changed
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
