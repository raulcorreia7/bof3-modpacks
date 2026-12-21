//! HTML media elements own range requests and decoding. Only the displayed
//! frame is copied into Rune, and only the primary element supplies audio.
use super::{Info, Player, View};
use crate::web::{self, Job};
use js_sys::Uint8Array;
use rune::Pixels;
use std::path::{Path, PathBuf};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    CanvasRenderingContext2d, HtmlCanvasElement, HtmlVideoElement, VideoFrame,
    VideoFrameCopyToOptions, VideoPixelFormat,
};
use web_time::{Duration, Instant};

struct Track {
    path: PathBuf,
    video: HtmlVideoElement,
    canvas: HtmlCanvasElement,
    context: CanvasRenderingContext2d,
    play: Option<Job<()>>,
    fixed_clock: bool,
    local_url: Option<String>,
}

impl Drop for Track {
    fn drop(&mut self) {
        self.pause();
        self.video.remove();
        let _ = self.video.remove_attribute("src");
        self.video.load();
        if let Some(url) = self.local_url.take() {
            let _ = web_sys::Url::revoke_object_url(&url);
        }
    }
}

fn element<T: JsCast>(tag: &str) -> Result<T, String> {
    web_sys::window()
        .and_then(|window| window.document())
        .and_then(|doc| doc.create_element(tag).ok())
        .and_then(|node| node.dyn_into().ok())
        .ok_or_else(|| format!("Browser {tag} unavailable"))
}

impl Track {
    fn new(path: &Path, recording: bool) -> Result<Self, String> {
        let video: HtmlVideoElement = element("video")?;
        let canvas: HtmlCanvasElement = element("canvas")?;
        let picked = path.to_str().filter(|s| s.starts_with("blob:"));
        let cached = crate::storage::cached(path);
        let options = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&options, &"willReadFrequently".into(), &JsValue::TRUE);
        // The published casts and opening are opaque. Preserve alpha on
        // local edits and library footage, which can include transparency.
        if recording && picked.is_none() && !cached {
            let _ = js_sys::Reflect::set(&options, &"alpha".into(), &JsValue::FALSE);
        }
        let context = canvas
            .get_context_with_context_options("2d", &options)
            .ok()
            .flatten()
            .and_then(|v| v.dyn_into().ok())
            .ok_or("Browser cannot read video frames")?;
        let fixed_clock = js_sys::Reflect::has(
            video.as_ref(),
            &JsValue::from_str("webkitSupportsFullscreen"),
        )
        .unwrap_or(false);
        let _ = video.set_attribute("playsinline", "");
        video.set_preload("auto");
        let mut local_url = None;
        if let Some(url) = picked {
            video.set_src(url);
        } else if cached {
            use js_sys::Array;
            use web_sys::{Blob, BlobPropertyBag, Url};
            let options = BlobPropertyBag::new();
            options.set_type(match path.extension().and_then(|v| v.to_str()) {
                Some("mp4" | "m4v") => "video/mp4",
                Some("mov") => "video/quicktime",
                Some("webm") => "video/webm",
                _ => "",
            });
            let data = crate::storage::read(path).map_err(|e| e.to_string())?;
            let buffer = Array::of1(&Uint8Array::from(data.as_slice()));
            let blob = Blob::new_with_u8_array_sequence_and_options(&buffer, &options)
                .map_err(|_| "Cannot create local video")?;
            let url =
                Url::create_object_url_with_blob(&blob).map_err(|_| "Cannot open local video")?;
            video.set_src(&url);
            local_url = Some(url);
        } else {
            video.set_src(&web::url(path));
        }
        let track = Self {
            path: path.to_owned(),
            video,
            canvas,
            context,
            play: None,
            fixed_clock,
            local_url,
        };
        if fixed_clock {
            // WebKit suspends muted video without a layout box, even while
            // play() succeeds and readyState reports enough data.
            let _ = track.video.set_attribute("aria-hidden", "true");
            let _ = track.video.set_attribute(
                "style",
                "position:fixed;left:0;top:0;width:2px;height:2px;opacity:0;pointer-events:none",
            );
            track
                .video
                .owner_document()
                .and_then(|doc| doc.body())
                .ok_or("Browser document unavailable")?
                .append_child(&track.video)
                .map_err(|_| "Cannot prepare video playback")?;
        }
        Ok(track)
    }

    fn settings(&self, rate: f64, level: u8) {
        if self.video.default_playback_rate() != rate {
            self.video.set_default_playback_rate(rate);
        }
        if self.video.playback_rate() != rate {
            self.video.set_playback_rate(rate);
        }
        self.video.set_volume(f64::from(level) / 100.);
        self.video.set_muted(level == 0);
    }

    fn start(&mut self) -> Result<(), String> {
        let promise = self.video.play().map_err(|_| "Cannot start playback")?;
        self.play = Some(Job::spawn(async move {
            JsFuture::from(promise)
                .await
                .map(|_| ())
                .map_err(|_| "Browser declined playback".to_owned())
        }));
        Ok(())
    }

    fn pause(&mut self) {
        self.play = None;
        let _ = self.video.pause();
    }

    fn check(&mut self, muted: bool) -> Result<(), String> {
        if self.video.error().is_some() {
            return Err("Cannot decode this recording".into());
        }
        // WebKit can reset muted asynchronously after changing playback rate.
        if muted && !self.video.muted() {
            self.video.set_muted(true);
        }
        if let Some(status) = self.play.as_mut().and_then(Job::take) {
            self.play = None;
            status?;
        }
        Ok(())
    }

    fn ready(&self) -> bool {
        !self.video.seeking() && self.video.ready_state() >= 2 && self.video.video_width() > 0
    }

    fn stalled(&self) -> bool {
        !self.video.seeking()
            && self.video.ready_state() < 3
            && self.video.duration() - self.video.current_time() > 0.1
    }

    fn buffered(&self) -> bool {
        let time = self.video.current_time();
        let ranges = self.video.buffered();
        // WebKit needs a longer lead because it cannot correct small drift
        // with rate changes without resetting playback.
        let lead = if self.fixed_clock { 2.5 } else { 1.5 };
        let goal = (time + lead).min(self.video.duration() - 0.1);
        self.video.ready_state() >= 3
            && (0..ranges.length()).any(|i| {
                ranges.start(i).is_ok_and(|s| s <= time + 0.05)
                    && ranges.end(i).is_ok_and(|end| end >= goal)
            })
    }

    fn pixels(&self) -> Result<Pixels, String> {
        let w = f64::from(self.video.video_width());
        let h = f64::from(self.video.video_height());
        let scale = (1280. / w).min(960. / h).min(1.);
        let width = (w * scale).round().max(1.) as u32;
        let height = (h * scale).round().max(1.) as u32;
        if self.canvas.width() != width || self.canvas.height() != height {
            self.canvas.set_width(width);
            self.canvas.set_height(height);
        }
        let (w, h) = (f64::from(width), f64::from(height));
        self.context
            .draw_image_with_html_video_element_and_dw_and_dh(&self.video, 0., 0., w, h)
            .map_err(|_| "Unable to draw video frame")?;
        let rgba = self
            .context
            .get_image_data(0., 0., w, h)
            .map_err(|_| "Unable to read video frame")?;
        Ok(Pixels::from_rgba(width, height, rgba.data().0))
    }
}

struct Sample {
    frame: VideoFrame,
    width: u32,
    height: u32,
}

impl Drop for Sample {
    fn drop(&mut self) {
        self.frame.close();
    }
}

impl Sample {
    fn capture(track: &Track) -> Option<Self> {
        let width = track.video.video_width();
        let height = track.video.video_height();
        if width > 1280 || height > 960 {
            return None;
        }
        let sample = Self {
            frame: VideoFrame::new_with_html_video_element(&track.video).ok()?,
            width,
            height,
        };
        // The native YUV conversion skips a full-size canvas round trip.
        // RGB decoders are faster through the browser's regular canvas path.
        match sample.frame.format()? {
            VideoPixelFormat::I420 | VideoPixelFormat::Nv12 => Some(sample),
            _ => None,
        }
    }

    async fn pixels(self) -> Result<Pixels, String> {
        let options = VideoFrameCopyToOptions::new();
        options.set_format(VideoPixelFormat::Rgba);
        let size = self.width * self.height * 4;
        // Older implementations can ignore format and return planar YUV.
        if self.frame.allocation_size_with_options(&options) != Ok(size) {
            return Err("Direct RGBA conversion unavailable".into());
        }
        let buffer = Uint8Array::new_with_length(size);
        JsFuture::from(
            self.frame
                .copy_to_with_u8_array_and_options(&buffer, &options),
        )
        .await
        .map_err(|_| "Cannot copy video frame")?;
        Ok(Pixels::from_rgba(self.width, self.height, buffer.to_vec()))
    }
}

struct Snapshot {
    index: u32,
    images: Job<(Pixels, Option<Pixels>)>,
}

impl Snapshot {
    fn capture(index: u32, first: &Track, second: Option<&Track>) -> Option<Self> {
        // Freeze both pictures before yielding to the browser. At most one
        // pair is in flight, and seeking discards the entire pending pair.
        let a = Sample::capture(first)?;
        let b = match second {
            Some(track) => Some(Sample::capture(track)?),
            None => None,
        };
        let images = Job::spawn(async move {
            let first = a.pixels().await?;
            let second = match b {
                Some(sample) => Some(sample.pixels().await?),
                None => None,
            };
            Ok((first, second))
        });
        Some(Self { index, images })
    }
}

#[derive(Default)]
pub(super) struct Playback {
    tracks: Vec<Track>,
    parked: Vec<Track>,
    display: [usize; 2],
    posters: Option<Job<Vec<Pixels>>>,
    target: Option<u32>,
    waiting: Option<Instant>,
    align_after: Option<Instant>,
    drawn: Option<u32>,
    copying: Option<Snapshot>,
    canvas_only: bool,
    retried: bool,
    pub(super) failed: bool,
}

fn poster(bytes: &[u8]) -> Result<Pixels, String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| e.to_string())?
        .into_rgba8();
    Ok(Pixels::from_rgba(img.width(), img.height(), img.into_raw()))
}

impl Player {
    pub(super) fn inspect(&mut self) {
        // Keep the buffered ranges when changing panes. Park only tracks
        // belonging to this selection, with no background playback.
        let mut parked = std::mem::take(&mut self.web.parked);
        parked.append(&mut self.web.tracks);
        parked.retain_mut(|track| {
            track.pause();
            track.video.set_muted(true);
            self.opening.as_ref() == Some(&track.path)
                || (0..self.sources.len()).any(|i| self.source(i) == track.path)
        });
        self.web = Playback {
            parked,
            ..Playback::default()
        };
        self.note.clear();
        self.image = None;
        self.second = None;
        self.info = self
            .hint
            .filter(|(fps, n)| (0.1..=240.).contains(fps) && *n > 0)
            .map(|(fps, frames)| Info {
                fps,
                frames,
                audio: true,
            });
        if self.poster && self.ticks.is_some() && self.info.is_some() {
            let first = self.primary().with_extension("png");
            let second = (self.view == View::Pair).then(|| self.source(1).with_extension("png"));
            self.web.posters = Some(Job::spawn(async move {
                let mut pixels = vec![poster(&web::get(&first).await?)?];
                if let Some(second) = second {
                    pixels.push(poster(&web::get(&second).await?)?);
                }
                Ok(pixels)
            }));
        } else {
            self.web.target = Some(self.frame);
        }
    }

    fn settings(&self) {
        for (i, t) in self.web.tracks.iter().enumerate() {
            t.settings(
                f64::from(self.speed),
                if i == 0 { self.volume.percent() } else { 0 },
            );
        }
    }

    pub(crate) fn set_volume(&mut self, level: u8) {
        self.volume.set_level(level);
        self.settings();
    }

    pub(super) fn buffering(&self) -> bool {
        self.playing && (self.web.target.is_some() || self.web.waiting.is_some())
    }

    pub(crate) fn busy(&self) -> bool {
        self.playing
            || self.web.target.is_some()
            || self.web.posters.is_some()
            || self.web.copying.is_some()
            || (!self.web.tracks.is_empty() && self.web.drawn.is_none())
    }

    pub fn hide(&mut self) {
        self.web.copying = None;
        if self.playing {
            // A pause can land between the two decoder clocks. Re-seek both
            // panes to the frame named by the transport for a stable still.
            self.web.target = Some(self.frame);
            self.web.drawn = None;
        }
        self.playing = false;
        self.web.waiting = None;
        for t in &mut self.web.tracks {
            t.pause();
        }
    }

    pub(crate) fn seek(&mut self, frame: u32, play: bool) {
        let Some(info) = self.timeline() else { return };
        self.hide();
        self.poster = false;
        self.frame = frame.min(info.frames - 1);
        self.playing = play;
        self.note.clear();
        self.web.posters = None;
        self.web.target = Some(self.frame);
        self.web.drawn = None;
    }

    fn prepare(&mut self) -> Result<(), String> {
        if self.web.tracks.is_empty() {
            // The original opening owns the soundtrack even when comparing two
            // silent variants. Reuse its video element if it is visible.
            let mut paths = Vec::new();
            if let Some(clock) = &self.opening {
                paths.push(clock.clone());
            }
            for (slot, path) in [
                Some(self.primary()),
                (self.view == View::Pair).then(|| self.source(1)),
            ]
            .into_iter()
            .enumerate()
            {
                if let Some(path) = path {
                    self.web.display[slot] =
                        paths.iter().position(|p| p == &path).unwrap_or_else(|| {
                            paths.push(path);
                            paths.len() - 1
                        });
                }
            }
            let recording = self.ticks.is_some() || self.opening.is_some();
            for path in paths {
                let parked = &mut self.web.parked;
                let track = match parked.iter().position(|t| t.path == path) {
                    Some(index) => parked.swap_remove(index),
                    None => Track::new(&path, recording)?,
                };
                self.web.tracks.push(track);
            }
        }
        self.settings();
        Ok(())
    }

    fn synchronize(&mut self, info: Info) -> Result<(), String> {
        let Some((a, peers)) = self.web.tracks.split_first_mut() else {
            return Ok(());
        };
        let speed = f64::from(self.speed);
        // A silent opening treatment can start behind the soundtrack.
        // WebKit resets its decoder on rate changes. Align only silent
        // peers there, and give each seek time to settle.
        if a.fixed_clock || peers.len() > 1 {
            if self.opening.is_none() || self.web.align_after.is_some_and(|t| t > Instant::now()) {
                return Ok(());
            }
            let now = a.video.current_time();
            let lead = if a.fixed_clock {
                info.seconds(2) * speed
            } else {
                0.
            };
            for peer in peers {
                if peer.video.ended() || (peer.video.current_time() - now).abs() < 0.09 {
                    continue;
                }
                peer.video
                    .set_current_time((now + lead).min(info.seconds(info.frames - 1)));
                self.web.align_after = Some(Instant::now() + Duration::from_secs(1));
            }
            return Ok(());
        }
        let Some(b) = peers.first_mut() else {
            return Ok(());
        };
        if b.video.ended() {
            if a.video.paused() {
                a.start()?;
            }
            return Ok(());
        }
        let shift = b.video.current_time() - a.video.current_time();
        let correction = if shift.abs() < 0.015 {
            0.
        } else if shift.abs() > 0.05 {
            0.20 * shift.signum()
        } else {
            0.08 * shift.signum()
        };
        let rate = (speed * (1. - correction)).max(0.25);
        if b.video.playback_rate() != rate {
            b.video.set_playback_rate(rate);
            b.video.set_muted(true);
        }
        let (ahead, behind) = if shift > 0. { (b, a) } else { (a, b) };
        if !behind.video.ended() && behind.video.paused() {
            behind.start()?;
        }
        if shift.abs() > 0.14 && !ahead.video.paused() {
            ahead.pause();
        } else if shift.abs() < 0.017 && ahead.video.paused() {
            ahead.start()?;
        }
        Ok(())
    }

    fn update(&mut self) -> Result<bool, String> {
        if let Some(result) = self.web.posters.as_mut().and_then(Job::take) {
            self.web.posters = None;
            match result {
                Ok(images) => {
                    let mut iter = images.into_iter();
                    self.image = iter.next();
                    self.second = iter.next();
                    return Ok(true);
                }
                Err(_) => self.web.target = Some(self.frame),
            }
        }
        if self.web.tracks.is_empty() && self.web.target.is_none() {
            return Ok(false);
        }
        if self.web.tracks.is_empty() {
            self.prepare()?;
        }
        for (index, track) in self.web.tracks.iter_mut().enumerate() {
            track.check(index > 0 || self.volume.percent() == 0)?;
        }
        if self.web.tracks.iter().any(|t| t.video.ready_state() == 0) {
            return Ok(false);
        }
        if self.info.is_none() {
            let duration = self.web.tracks[0].video.duration();
            if !duration.is_finite() || duration <= 0. {
                return Err("Unknown video duration".into());
            }
            self.info = Some(Info {
                fps: 30.,
                frames: (duration * 30.).round().max(1.) as u32,
                audio: true,
            });
        }
        let Some(info) = self.timeline() else {
            return Ok(false);
        };
        if let Some(frame) = self.web.target.take() {
            if self.opening.is_some()
                && self.web.tracks.iter().any(|t| {
                    let v = &t.video;
                    v.video_width() * 3 != v.video_height() * 4
                        || !v.duration().is_finite()
                        || (v.duration() - info.seconds(info.frames)).abs() > 0.025
                })
            {
                return Err(format!(
                    "Choose a 4∶3 opening lasting {:.2} seconds.",
                    info.seconds(info.frames)
                ));
            }
            let pos = (f64::from(frame) + 0.1) / info.fps;
            self.settings();
            for track in &self.web.tracks {
                if frame != 0 || track.video.current_time() != 0. {
                    track.video.set_current_time(pos);
                }
            }
            self.web.waiting = self.playing.then(Instant::now);
            return Ok(true);
        }
        // Hold the soundtrack with the picture when either download stalls.
        if self.playing
            && self.view == View::Pair
            && self.web.waiting.is_none()
            && self.web.tracks.iter().any(Track::stalled)
        {
            for track in &mut self.web.tracks {
                track.pause();
            }
            self.web.waiting = Some(Instant::now());
            return Ok(true);
        }
        if !self.web.tracks.iter().all(Track::ready) {
            return Ok(false);
        }
        if let Some(start) = self.web.waiting {
            // The smaller Legacy stream can start seconds before its peer
            // on a slow connection. Prime both before releasing the clock.
            if self.view == View::Pair
                && start.elapsed().as_secs_f64() < 3.6
                && !self.web.tracks.iter().all(Track::buffered)
            {
                return Ok(false);
            }
            for track in &mut self.web.tracks {
                track.start()?;
            }
            self.web.align_after = Some(Instant::now() + Duration::from_millis(250));
            self.web.waiting = None;
        }
        let mut frame = self.frame;
        if self.playing {
            let video = &self.web.tracks[0].video;
            frame = (video.current_time() * info.fps) as u32;
            if video.ended() || video.current_time() >= video.duration() || frame >= info.frames {
                self.frame = info.frames - 1;
                self.finish();
                return Ok(true);
            }
            self.synchronize(info)?;
        }
        self.render(frame)
    }

    fn render(&mut self, frame: u32) -> Result<bool, String> {
        let mut changed = false;
        if let Some(copy) = &mut self.web.copying {
            let Some(result) = copy.images.take() else {
                return Ok(false);
            };
            let index = copy.index;
            self.web.copying = None;
            if let Ok((first, second)) = result {
                self.present(index, first, second);
                changed = true;
            } else {
                self.web.canvas_only = true;
            }
        }
        if self.web.drawn == Some(frame) {
            return Ok(changed);
        }
        let [a, b] = self.web.display;
        let first = &self.web.tracks[a];
        let second = (self.view == View::Pair).then(|| &self.web.tracks[b]);
        if self.playing && !self.web.canvas_only {
            self.web.copying = Snapshot::capture(frame, first, second);
            if self.web.copying.is_some() {
                return Ok(changed);
            }
            self.web.canvas_only = true;
        }
        let first = first.pixels()?;
        let second = second.map(Track::pixels).transpose()?;
        self.present(frame, first, second);
        Ok(true)
    }

    fn present(&mut self, frame: u32, first: Pixels, second: Option<Pixels>) {
        self.frame = frame;
        self.image = Some(first);
        self.second = second;
        self.web.drawn = Some(frame);
        self.note.clear();
    }

    pub fn poll(&mut self) -> bool {
        match self.update() {
            Ok(changed) => changed,
            Err(error) => {
                let fallback = self.has_compact && !self.web.retried;
                self.web = Playback::default();
                if fallback {
                    self.select_format(!self.compact);
                    self.web.retried = true;
                    self.web.target = Some(self.frame);
                    self.note = "Trying alternate video format…".into();
                } else {
                    self.playing = false;
                    self.info = None;
                    self.image = None;
                    self.second = None;
                    self.web.failed = true;
                    self.note = error;
                }
                true
            }
        }
    }
}
