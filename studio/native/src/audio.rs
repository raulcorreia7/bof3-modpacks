//! Compare full legacy and updated recordings, audition EQ excerpts and export edits.

use crate::{Project, Studio, media::Volume, ui::*};
use hound::{WavReader, WavSpec, WavWriter};
use rune::{Color, Cx, El, Phase, Shape, Tx, canvas, col, row, spacer};
use serde::Deserialize;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use web_time::Instant;

#[cfg(not(target_arch = "wasm32"))]
mod desktop;
#[cfg(not(target_arch = "wasm32"))]
use desktop::{Load, Playback, export};
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
use browser::{Load, Playback, export};
mod player;
#[cfg(any(test, target_arch = "wasm32"))]
mod published;
pub(crate) use player::Player;

#[derive(Default)]
struct Recordings {
    tracks: Vec<Track>,
    matched: BTreeMap<String, PathBuf>,
    masters: BTreeMap<String, Master>,
}

#[derive(Deserialize)]
struct Track {
    id: String,
    path: PathBuf,
    #[serde(default)]
    group: String,
    #[serde(skip)]
    title: String,
    #[serde(skip)]
    search: String,
    source: String,
}

#[derive(Deserialize)]
struct Master {
    engine: PathBuf,
    master: PathBuf,
    rate: u32,
    frames: u64,
    #[serde(rename = "loop")]
    markers: Option<[u64; 2]>,
    rms: f32,
    source_rms: f32,
    master_peak: f32,
}

impl Master {
    #[cfg(not(target_arch = "wasm32"))]
    fn resolve(&mut self, root: &Path) -> bool {
        let Some(key) = self.engine.file_stem().and_then(|k| k.to_str()) else {
            return false;
        };
        if key.len() != 64
            || !key.bytes().all(|c| c.is_ascii_hexdigit())
            || self.engine != Path::new(&format!("engine/{key}.wav"))
            || self.master != Path::new(&format!("master/{key}.flac"))
            || self.rate == 0
            || self.frames == 0
        {
            return false;
        }
        self.engine = root.join(&self.engine);
        self.master = root.join(&self.master);
        self.engine.is_file() && self.master.is_file()
    }
    fn range(&self) -> Option<[f64; 2]> {
        self.markers
            .filter(|[a, b]| a < b && *b <= self.frames)
            .map(|p| p.map(|n| n as f64 / f64::from(self.rate)))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Version {
    Legacy,
    Updated,
    Excerpt(&'static str),
}

impl Version {
    fn short(self) -> bool {
        matches!(self, Self::Excerpt(_))
    }
    fn name(self) -> &'static str {
        match self {
            Self::Legacy => "legacy",
            Self::Updated => "updated",
            Self::Excerpt(name) => name,
        }
    }
}

struct Pending {
    job: Load,
    comparing: bool,
    replay: bool,
}

const EXCERPTS: [&str; 3] = ["original", "presence", "warmth"];

struct Clip {
    spec: WavSpec,
    samples: Vec<i16>,
    peaks: Vec<f32>,
}

impl Clip {
    fn decode(reader: impl Read) -> Result<Self, String> {
        let mut reader = WavReader::new(reader).map_err(|e| e.to_string())?;
        let spec = reader.spec();
        if spec.bits_per_sample != 16 || spec.channels == 0 || spec.sample_rate == 0 {
            return Err("Select a 16-bit PCM recording".into());
        }
        let samples = reader
            .samples::<i16>()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        if samples.is_empty() {
            return Err("Empty recording".into());
        }
        let peaks = samples
            .chunks(samples.len().div_ceil(1600))
            .map(|block| {
                f32::from(
                    block
                        .iter()
                        .map(|s| s.unsigned_abs())
                        .max()
                        .unwrap_or_default(),
                ) / 32768.
            })
            .collect();
        Ok(Self {
            spec,
            samples,
            peaks,
        })
    }

    fn duration(&self) -> f64 {
        self.samples.len() as f64 / f64::from(self.spec.channels) / f64::from(self.spec.sample_rate)
    }

    fn selection(&self, range: [f64; 2], gain_db: f32) -> Result<Cow<'_, [i16]>, String> {
        let [start, end] = range.map(|s| {
            (s.clamp(0., self.duration()) * f64::from(self.spec.sample_rate)).round() as usize
                * usize::from(self.spec.channels)
        });
        let input = self
            .samples
            .get(start..end)
            .filter(|v| !v.is_empty())
            .ok_or("Set the end after the start")?;
        if gain_db == 0. {
            return Ok(Cow::Borrowed(input));
        }
        let gain = 10_f32.powf(gain_db / 20.);
        input
            .iter()
            .map(|s| {
                let v = (f32::from(*s) * gain).round();
                if !(-32768.0..=32767.0).contains(&v) {
                    return Err("Lower the gain to prevent clipping".into());
                }
                Ok(v as i16)
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Cow::Owned)
    }
}

fn write_pcm(writer: impl Write + Seek, spec: WavSpec, samples: &[i16]) -> Result<(), String> {
    let mut writer = WavWriter::new(writer, spec).map_err(|e| e.to_string())?;
    for &s in samples {
        writer.write_sample(s).map_err(|e| e.to_string())?;
    }
    writer.finalize().map_err(|e| e.to_string())
}

const GROUPS: [&str; 8] = [
    "All",
    "Matched",
    "Music",
    "Voices",
    "Scene cues",
    "Bank samples",
    "Movie",
    "CD audio",
];
const PAGE: usize = 9;

// A short Hann window and logarithmic Goertzel probes follow the playhead.
fn spectrum(clip: &Clip, seconds: f64) -> [f32; 40] {
    const N: usize = 1024;
    let rate = clip.spec.sample_rate as f32;
    let channels = usize::from(clip.spec.channels);
    let offset = (seconds * f64::from(rate)) as usize;
    let start = offset
        .saturating_sub(N / 2)
        .min((clip.samples.len() / channels).saturating_sub(N))
        * channels;
    let mut signal = [0f32; N];
    for (i, frame) in clip.samples[start..]
        .chunks_exact(channels)
        .take(N)
        .enumerate()
    {
        let window = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (N - 1) as f32).cos();
        signal[i] =
            frame.iter().map(|&x| f32::from(x)).sum::<f32>() * window / (32768. * channels as f32);
    }
    std::array::from_fn(|i| {
        let hz = 60. * ((rate * 0.48).min(16000.) / 60.).powf(i as f32 / 39.);
        let k = 2. * (std::f32::consts::TAU * hz / rate).cos();
        let (mut a, mut b) = (0., 0.);
        for &sample in &signal {
            (a, b) = (sample + k * a - b, a);
        }
        let power = (a * a + b * b - k * a * b).max(0.) / (N as f32 / 4.).powi(2);
        (1. + power.max(1e-7).log10() / 7.).clamp(0., 1.)
    })
}

pub struct Audio {
    tracks: Vec<Track>,
    matched: BTreeMap<String, PathBuf>,
    query: String,
    group: String,
    rows: Vec<usize>,
    page: usize,
    active: usize,
    version: Version,
    masters: BTreeMap<String, Master>,
    repeat: bool,
    previous: Option<(Version, Clip)>,
    clip: Option<Clip>,
    loading: Option<Pending>,
    range: [f64; 2],
    gain: f32,
    volume: Volume,
    playback: Option<Playback>,
    #[cfg(target_arch = "wasm32")]
    web: browser::State,
    message: String,
    position: f64,
    offset: f64,
    chart: [f32; 2],
    tick: Instant,
}

impl Audio {
    pub(crate) fn pin(&self) -> Result<crate::compare::Pin, String> {
        use crate::compare::{Origin, Pin, Source};

        let track = self.tracks.get(self.active).ok_or("Select a recording.")?;
        let source = if self.version.short() {
            Version::Excerpt("original")
        } else {
            Version::Legacy
        };
        let reference = self
            .path_for(track, source)
            .ok_or("Missing source recording.")?;
        let path = self
            .path_for(track, self.version)
            .ok_or("Missing selected recording.")?;
        let version = self.version.name();
        let mut pin = Pin::new(
            format!("audio:{}:{version}", track.id),
            format!("{} · {version}", track.title),
            Origin::Recording,
            Source::File(path.clone()),
        )
        .original(Source::File(reference))
        .detail(track.group.clone());
        if self.version != source {
            pin = pin.modern(Source::File(path));
        }
        Ok(pin)
    }

    pub fn new(project: &Project) -> Self {
        let mut view = Self {
            tracks: vec![],
            matched: BTreeMap::new(),
            query: String::new(),
            group: "All".into(),
            rows: vec![],
            page: 0,
            active: 0,
            version: Version::Legacy,
            masters: BTreeMap::new(),
            previous: None,
            repeat: false,
            clip: None,
            loading: None,
            range: [0., 0.],
            gain: 0.,
            volume: Volume::new(100),
            playback: None,
            #[cfg(target_arch = "wasm32")]
            web: browser::State::default(),
            message: "Loading audio catalog…".into(),
            position: 0.,
            offset: 0.,
            chart: [0., 0.],
            tick: Instant::now(),
        };
        #[cfg(not(target_arch = "wasm32"))]
        view.install(desktop::recordings(project), None);
        #[cfg(target_arch = "wasm32")]
        {
            view.web.root = project.root.clone();
        }
        view
    }

    fn install(&mut self, result: Result<Recordings, String>, target: Option<PathBuf>) {
        let recordings = match result {
            Ok(rows) => rows,
            Err(error) => {
                self.message = error;
                return;
            }
        };
        self.tracks = recordings.tracks;
        self.matched = recordings.matched;
        self.masters = recordings.masters;
        self.message.clear();
        let index = if let Some(path) = target {
            let Some(i) = self.tracks.iter().position(|t| t.path == path) else {
                self.filter();
                self.message = "Recording is outside the prepared audio library".into();
                return;
            };
            i
        } else {
            self.tracks
                .iter()
                .position(|t| t.group == "Music" && self.matched.contains_key(&t.id))
                .unwrap_or_default()
        };
        if !self.tracks.is_empty() {
            self.focus(index);
        }
    }

    pub fn open_path(&mut self, project: &Project, path: &Path) -> Result<(), String> {
        let target = project.root.join(path);
        #[cfg(target_arch = "wasm32")]
        if self.tracks.is_empty() {
            self.web.target = Some(target);
            self.web.request();
            return Ok(());
        }
        let index = self
            .tracks
            .iter()
            .position(|t| t.path == target)
            .ok_or("Recording is outside the prepared audio library")?;
        self.focus(index);
        Ok(())
    }

    fn focus(&mut self, index: usize) {
        self.group = self.tracks[index].group.clone();
        self.query.clear();
        self.filter();
        self.page = self
            .rows
            .iter()
            .position(|i| *i == index)
            .unwrap_or_default()
            / PAGE;
        self.load(index, Version::Legacy);
    }

    fn filter(&mut self) {
        let q = self.query.to_lowercase();
        self.page = 0;
        self.rows = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                (self.group == "All"
                    || r.group == self.group
                    || self.group == "Matched" && self.matched.contains_key(&r.id))
                    && r.search.contains(&q)
            })
            .map(|(i, _)| i)
            .collect();
    }
    pub fn hide(&mut self) {
        if let Some(pending) = &mut self.loading {
            pending.replay = false;
        }
        if let Some(sink) = &self.playback {
            sink.pause();
        }
    }
    fn playing(&self) -> bool {
        self.playback
            .as_ref()
            .is_some_and(|s| !s.empty() && !s.is_paused())
    }
    fn set_volume(&mut self, level: u8) {
        self.volume.set_level(level);
        if let Some(player) = &self.playback {
            player.set_volume(f32::from(self.volume.percent()) / 100.);
        }
    }
    pub fn poll(&mut self, _: &Project, _: &mut Tx) -> bool {
        #[cfg(target_arch = "wasm32")]
        if self.poll_index() {
            return true;
        }
        if let Some(pending) = self.loading.as_mut()
            && let Some(result) = pending.job.take()
        {
            let (comparing, replay) = (pending.comparing, pending.replay);
            self.loading = None;
            self.message.clear();
            self.set_clip(result, comparing, replay);
            return true;
        }
        let Some(sink) = &self.playback else {
            return false;
        };
        if sink.empty() {
            let repeat = self.repeat && !sink.is_paused();
            self.playback = None;
            self.position = self.range[0];
            if repeat {
                self.toggle();
            }
            return true;
        }
        if sink.is_paused() || self.tick.elapsed() < Duration::from_millis(33) {
            return false;
        }
        self.tick = Instant::now();
        self.position = (self.offset + sink.get_pos().as_secs_f64()).min(self.range[1]);
        true
    }
    fn path_for(&self, track: &Track, version: Version) -> Option<PathBuf> {
        Some(match version {
            Version::Legacy => track.path.clone(),
            Version::Updated => self.masters.get(&track.id)?.engine.clone(),
            Version::Excerpt(name) => self.matched.get(&track.id)?.join(format!("{name}.wav")),
        })
    }

    fn load(&mut self, index: usize, version: Version) {
        let Some(row) = self.tracks.get(index) else {
            return;
        };
        let Some(path) = self.path_for(row, version) else {
            return;
        };
        let comparing =
            index == self.active && version.short() == self.version.short() && self.clip.is_some();
        let replay = comparing && self.playing();
        self.playback = None;
        self.loading = None;
        self.message.clear();
        let cached = self
            .previous
            .take()
            .filter(|(v, _)| comparing && *v == version);
        self.previous = self
            .clip
            .take()
            .filter(|_| comparing)
            .map(|c| (self.version, c));
        self.active = index;
        self.version = version;
        if let Some((_, clip)) = cached {
            self.set_clip(Ok(clip), comparing, replay);
        } else {
            self.message = "Loading recording…".into();
            self.loading = Some(Pending {
                job: Load::start(path),
                comparing,
                replay,
            });
        }
    }

    fn set_clip(&mut self, result: Result<Clip, String>, comparing: bool, replay: bool) {
        match result {
            Ok(clip) => {
                if !comparing || self.range[1] > clip.duration() {
                    self.range = [0., clip.duration()];
                    self.position = 0.;
                    self.gain = 0.;
                    self.repeat = false;
                }
                self.clip = Some(clip);
                if replay {
                    self.toggle();
                }
            }
            Err(e) => {
                self.clip = None;
                self.message = e;
            }
        }
    }
    fn toggle(&mut self) {
        if let Some(sink) = &self.playback
            && !sink.empty()
        {
            if sink.is_paused() {
                sink.play()
            } else {
                sink.pause()
            }
            return;
        }
        if self.clip.is_none() {
            return;
        }
        if self.position >= self.range[1] {
            self.position = self.range[0];
        }
        self.offset = self.position;
        match self.start() {
            Ok(player) => {
                self.playback = Some(player);
                self.message.clear();
            }
            Err(e) => self.message = e,
        }
    }

    fn save(&self, project: &Project) -> Result<PathBuf, String> {
        let clip = self.clip.as_ref().ok_or("Select a recording")?;
        let stem = self.tracks[self.active]
            .path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        let name = format!("{stem}-{}", self.version.name());
        export(
            &project.root.join("edits/audio"),
            &name,
            clip.spec,
            &clip.selection(self.range, self.gain)?,
        )
    }

    fn browser(&self) -> El {
        let mut list = panel()
            .w(268.)
            .h_full()
            .gap(5.)
            .px(10.)
            .py(10.)
            .child(
                toolbar()
                    .child(txt("Recordings", 16., TEXT))
                    .child(spacer())
                    .child(txt(self.rows.len().to_string(), 13., ACCENT)),
            )
            .child(
                select(
                    "audio.group",
                    &self.group,
                    GROUPS.iter().map(|&g| (g.into(), g.into())).collect(),
                    |s, id| {
                        let a = &mut s.audio;
                        a.group = id;
                        a.filter();
                        if let Some(&i) = a.rows.first() {
                            a.load(
                                i,
                                if a.group == "Matched" {
                                    Version::Excerpt("original")
                                } else {
                                    Version::Legacy
                                },
                            );
                        }
                    },
                )
                .w_full(),
            )
            .child(
                search(
                    "audio.search",
                    &self.query,
                    "Track, cue or archive",
                    |s, q| {
                        s.audio.query = q;
                        s.audio.filter();
                    },
                )
                .w_full(),
            );
        for &i in self.rows.iter().skip(self.page * PAGE).take(PAGE) {
            let t = &self.tracks[i];
            let active = i == self.active;
            list = list.child(
                col()
                    .key(format!("audio.row.{i}"))
                    .w_full()
                    .h(42.)
                    .px(8.)
                    .py(5.)
                    .radius(5.)
                    .fill(Color::srgb(if active { crate::ui::TINT } else { PANEL }))
                    .hover(Color::srgb(RAISED))
                    .role("button")
                    .label(&t.title)
                    .focusable(true)
                    .on_press(move |s: &mut Studio, _: &mut Tx| {
                        s.audio.load(
                            i,
                            if s.audio.group == "Matched" {
                                Version::Excerpt("original")
                            } else {
                                Version::Legacy
                            },
                        )
                    })
                    .child(txt(&t.title, 13., if active { ACCENT } else { TEXT }).truncate())
                    .child(txt(t.id.trim_start_matches("audio:"), 11., MUTED).truncate()),
            );
        }
        let pages = self.rows.len().div_ceil(PAGE).max(1);
        list.child(spacer()).child(
            toolbar()
                .child(button("audio.prev", "Back", false, |s| {
                    s.audio.page = s.audio.page.saturating_sub(1)
                }))
                .child(spacer())
                .child(txt(format!("{} / {pages}", self.page + 1), 12., MUTED))
                .child(spacer())
                .child(button("audio.next", "Next", false, move |s| {
                    s.audio.page = (s.audio.page + 1).min(pages - 1)
                })),
        )
    }

    fn waveform(&self, clip: &Clip) -> El {
        let [w, h] = self.chart;
        let y = h * 0.32;
        let x = |t: f64| w * (t / clip.duration()) as f32;
        let [a, b] = self.range.map(x);
        let mut shape = Shape::new().rect([a, 0., b - a, y * 2.], Color::srgb(0x312e43));
        let bars = (w / 3.).max(1.) as usize;
        let stride = clip.peaks.len().div_ceil(bars);
        let width = w / clip.peaks.len().div_ceil(stride) as f32;
        for (i, block) in clip.peaks.chunks(stride).enumerate() {
            let peak = block.iter().copied().fold(0., f32::max);
            let height = (peak * y * 0.95).max(0.7);
            let u = width * i as f32;
            let color = if u < a || u > b {
                BORDER
            } else if u < x(self.position) {
                GOLD
            } else {
                ACCENT
            };
            shape = shape.rect(
                [u, y - height, (width - 1.).max(1.), height * 2.],
                Color::srgb(color),
            );
        }
        shape = shape.rect([x(self.position), 0., 2., y * 2.], Color::srgb(TEXT));
        let bins = spectrum(clip, self.position);
        let step = w / bins.len() as f32;
        for (i, v) in bins.iter().enumerate() {
            let height = (v * h * 0.28).max(1.);
            shape = shape.rect(
                [step * i as f32, h - height, (step - 3.).max(1.), height],
                Color::srgb(GOLD),
            );
        }
        let duration = clip.duration();
        canvas(shape)
            .key("audio.wave")
            .w_full()
            .grow(1.)
            .min_h(110.)
            .fill(Color::srgb(BG))
            .on_layout_tx(|s: &mut Studio, [_, _, w, h], _| s.audio.chart = [w, h])
            .on_drag(move |s: &mut Studio, d, _| {
                let a = &mut s.audio;
                a.position = (f64::from(d.x / w.max(1.)) * duration).clamp(a.range[0], a.range[1]);
                if matches!(d.phase, Phase::Up) {
                    let resume = a.playing();
                    a.playback = None;
                    if resume {
                        a.toggle();
                    }
                }
            })
    }

    fn editor(&self) -> El {
        let Some(clip) = &self.clip else {
            let status = panel().grow(1.).center().child(txt(
                if self.message.is_empty() {
                    "No prepared recordings"
                } else {
                    &self.message
                },
                14.,
                MUTED,
            ));
            #[cfg(target_arch = "wasm32")]
            if self.tracks.is_empty() && !self.web.pending() {
                return status.child(button("audio.retry", "Reload catalog", false, |s| {
                    s.audio.message = "Loading audio catalog…".into();
                    s.audio.web.request();
                }));
            }
            return status;
        };
        let row = &self.tracks[self.active];
        let mut mode = toolbar().child(button(
            "audio.full",
            "A · Legacy",
            self.version == Version::Legacy,
            |s| s.audio.load(s.audio.active, Version::Legacy),
        ));
        let master = self.masters.get(&row.id);
        if master.is_some() {
            mode = mode.child(button(
                "audio.updated",
                "B · Updated",
                self.version == Version::Updated,
                |s| s.audio.load(s.audio.active, Version::Updated),
            ));
        }
        if self.matched.contains_key(&row.id) {
            mode = mode.child(txt("Matched", 12., MUTED));
            for name in EXCERPTS {
                mode = mode.child(button(
                    format!("audio.{name}"),
                    name,
                    self.version == Version::Excerpt(name),
                    move |s| s.audio.load(s.audio.active, Version::Excerpt(name)),
                ));
            }
        }
        let path = row.path.clone();
        let length = clip.duration();
        let mut detail = panel()
            .grow(1.)
            .min_w(0.)
            .h_full()
            .px(16.)
            .py(14.)
            .gap(9.)
            .child(
                toolbar()
                    .child(
                        txt(&row.title, 21., TEXT)
                            .min_w(0.)
                            .grow(1.)
                            .truncate_fade(),
                    )
                    .child(button("audio.open", "Source", false, move |s| {
                        s.open(&path)
                    }))
                    .child(button("audio.export", "Export WAV", false, |s| {
                        match s.audio.save(&s.project) {
                            Ok(p) => s.notice(format!("Saved {}", p.display())),
                            Err(e) => s.error(e),
                        }
                    })),
            )
            .child(
                txt(
                    format!(
                        "{}    ·    {} Hz    ·    {} ch    ·    {:.3} s",
                        row.source, clip.spec.sample_rate, clip.spec.channels, length
                    ),
                    12.,
                    MUTED,
                )
                .truncate(),
            )
            .child(mode)
            .child(
                toolbar()
                    .child(txt("Waveform   /   Frequency spectrum", 13., TEXT))
                    .child(spacer())
                    .child(txt(
                        format!("{:.2} / {:.2} s", self.position, length),
                        13.,
                        ACCENT,
                    )),
            )
            .child(self.waveform(clip))
            .child(
                toolbar()
                    .child(txt("60 Hz", 11., MUTED))
                    .child(spacer())
                    .child(txt("Click or drag to seek", 12., MUTED))
                    .child(spacer())
                    .child(txt(
                        format!(
                            "{:.1} kHz",
                            (clip.spec.sample_rate as f32 * 0.00048).min(16.)
                        ),
                        11.,
                        MUTED,
                    )),
            );
        if let Some(master) = master {
            let flac = master.master.clone();
            let mut quality = toolbar().child(txt(format!("48 kHz · 24-bit FLAC    Peak {:.2} dBFS    Native RMS change {:+.2} dB",master.master_peak,master.rms-master.source_rms),12.,MUTED).truncate()).child(spacer());
            if let Some(range) = master.range()
                && !self.version.short()
                && range[1] <= length
            {
                quality = quality.child(button("audio.markers", "Use loop", false, move |s| {
                    let a = &mut s.audio;
                    a.playback = None;
                    a.range = range;
                    a.position = range[0];
                    a.repeat = true;
                }));
            }
            detail = detail.child(quality.child(button(
                "audio.flac",
                "Open FLAC",
                false,
                move |s| s.open(&flac),
            )));
        }
        for (i, label) in ["In", "Out"].iter().enumerate() {
            detail = detail.child(
                toolbar()
                    .child(txt(*label, 13., MUTED).w(42.))
                    .child(
                        slider(
                            format!("audio.clip.{i}"),
                            self.range[i] as f32,
                            0.,
                            length as f32,
                            move |s, t| {
                                let a = &mut s.audio;
                                a.playback = None;
                                let min = 1.
                                    / f64::from(
                                        a.clip.as_ref().map(|c| c.spec.sample_rate).unwrap_or(1),
                                    );
                                a.range[i] = if i == 0 {
                                    f64::from(t).clamp(0., (a.range[1] - min).max(0.))
                                } else {
                                    f64::from(t).clamp((a.range[0] + min).min(length), length)
                                };
                                a.position = a.range[0];
                            },
                        )
                        .grow(1.),
                    )
                    .child(txt(format!("{:.3} s", self.range[i]), 12., TEXT).w(80.)),
            );
        }
        detail = detail.child(
            toolbar()
                .child(txt("Gain", 13., MUTED).w(42.))
                .child(
                    slider("audio.gain", self.gain, -24., 12., |s, v| {
                        s.audio.gain = v;
                        s.audio.playback = None;
                    })
                    .grow(1.),
                )
                .child(txt(format!("{:+.1} dB", self.gain), 12., TEXT).w(80.)),
        );
        detail
            .child(
                toolbar()
                    .child(primary(
                        "audio.play",
                        if self.playing() { "Pause" } else { "Play" },
                        |s| s.audio.toggle(),
                    ))
                    .child(button("audio.stop", "Stop", false, |s| {
                        s.audio.playback = None;
                        s.audio.position = s.audio.range[0];
                    }))
                    .child(button("audio.loop", "Loop", self.repeat, |s| {
                        let audio = &mut s.audio;
                        audio.repeat = !audio.repeat;
                        #[cfg(target_arch = "wasm32")]
                        if let Some(player) = &mut audio.playback {
                            player.set_repeat(audio.repeat);
                        }
                    }))
                    .child(button("audio.reset", "Reset", false, move |s| {
                        let a = &mut s.audio;
                        a.playback = None;
                        a.range = [0., length];
                        a.position = 0.;
                        a.gain = 0.;
                        a.repeat = false;
                    }))
                    .child(spacer())
                    .child(self.volume.controls("audio", |s, level| {
                        s.audio.set_volume(level);
                    })),
            )
            .child(txt(&self.message, 12., DANGER).truncate())
    }

    pub fn view(&self, _cx: &mut Cx<Studio>, _: &Project) -> El {
        row()
            .grow(1.)
            .min_w(0.)
            .min_h(0.)
            .h_full()
            .gap(12.)
            .child(self.browser())
            .child(self.editor())
    }
}
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::desktop::{library, prepared_path};
    use super::*;
    use std::fs;

    fn clip() -> Clip {
        Clip {
            spec: WavSpec {
                channels: 2,
                sample_rate: 8000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
            samples: vec![12000, -12000, 5000, -5000, 100, -100],
            peaks: Vec::new(),
        }
    }

    #[test]
    fn masters_require_paired_files_and_valid_loop_bounds() {
        let dir = tempfile::tempdir().unwrap();
        let key = "a".repeat(64);
        let mut master = Master {
            engine: format!("engine/{key}.wav").into(),
            master: format!("master/{key}.flac").into(),
            rate: 44100,
            frames: 44100,
            markers: Some([22050, 44101]),
            rms: -21.,
            source_rms: -21.,
            master_peak: -1.,
        };
        assert_eq!(master.range(), None);
        master.markers = Some([22050, 44100]);
        assert_eq!(master.range(), Some([0.5, 1.0]));
        for file in [&master.engine, &master.master] {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, []).unwrap();
        }
        let engine = master.engine.clone();
        master.engine = "../other.wav".into();
        assert!(!master.resolve(dir.path()));
        master.engine = engine;
        assert!(master.resolve(dir.path()));
    }

    #[test]
    fn prepared_paths_survive_relocation_and_keep_external_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let prepared = dir.path().join("work/t2-prepared");
        let audio = prepared.join("audio/voice.wav");
        fs::create_dir_all(audio.parent().unwrap()).unwrap();
        fs::write(&audio, []).unwrap();
        for value in [
            "audio/voice.wav",
            "work/t2-prepared/audio/voice.wav",
            "/old/project/work/t2-prepared/audio/voice.wav",
            r"C:\old\project\work\t2-prepared\audio\voice.wav",
        ] {
            assert_eq!(prepared_path(&prepared, Path::new(value)).unwrap(), audio);
        }
        let external = dir.path().join("external.wav");
        assert_eq!(prepared_path(&prepared, &external).unwrap(), external);
        assert!(prepared_path(&prepared, Path::new("../other.wav")).is_err());
    }

    #[test]
    fn sparse_sample_slots_are_searchable() {
        let dir = tempfile::tempdir().unwrap();
        let prepared = dir.path().join("work/t2-prepared");
        let samples = prepared.join("bank/samples");
        fs::create_dir_all(&samples).unwrap();
        for name in ["vag001.wav", "vag012.wav", "notes.wav"] {
            fs::write(samples.join(name), []).unwrap();
        }
        let bank = serde_json::json!({"id":"enemy","source":"enemy.bin","samples":2,"path":prepared.join("bank/bank.sf2")});
        fs::write(
            prepared.join("prepared.json"),
            serde_json::json!({"audio":[], "banks":[bank]}).to_string(),
        )
        .unwrap();
        let tracks = library(dir.path()).unwrap();
        assert_eq!(tracks.len(), 2);
        assert!(tracks[1].search.contains("enemy#12"));
    }

    #[test]
    fn trim_in_frames_preserves_stereo_and_rejects_clipping() {
        let c = clip();
        let range = [0., c.duration()];
        assert_eq!(c.selection(range, 0.).unwrap(), c.samples);
        assert!(c.selection(range, 12.).is_err());
        assert!(c.selection([0., 0.], 0.).is_err());
        assert_eq!(
            c.selection([1. / 8000., 2. / 8000.], -6.).unwrap().as_ref(),
            [2506, -2506]
        );
    }

    #[test]
    fn browser_download_round_trips_frames_without_a_temporary_file() {
        let c = clip();
        let selection = c.selection([1. / 8000., c.duration()], 0.).unwrap();
        assert!(matches!(selection, Cow::Borrowed(_)));
        let mut bytes = std::io::Cursor::new(Vec::new());
        write_pcm(&mut bytes, c.spec, &selection).unwrap();
        bytes.set_position(0);
        let downloaded = Clip::decode(bytes).unwrap();
        assert_eq!(downloaded.spec, c.spec);
        assert_eq!(downloaded.samples, c.samples[2..]);
        assert_eq!(downloaded.duration(), 2. / 8000.);
        assert_eq!(downloaded.peaks[0], 5000. / 32768.);
    }

    #[test]
    fn listening_volume_never_enters_a_wav_export() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project {
            root: dir.path().into(),
            mods: dir.path().into(),
            python: "python".into(),
        };
        let mut audio = Audio::new(&project);
        audio.tracks.push(Track {
            id: "test".into(),
            path: "sample.wav".into(),
            title: "Sample".into(),
            group: "Music".into(),
            source: "test".into(),
            search: "sample".into(),
        });
        audio.set_clip(Ok(clip()), false, false);
        audio.gain = -6.;
        audio.range = [1. / 8000., 2. / 8000.];
        for volume in [37, 0, 100] {
            audio.set_volume(volume);
            let exported = audio.save(&project).unwrap();
            assert_eq!(Clip::open(&exported).unwrap().samples, [2506, -2506]);
        }
    }

    #[test]
    fn wav_export_never_overwrites_a_previous_take() {
        let dir = tempfile::tempdir().unwrap();
        let c = clip();
        let first = export(dir.path(), "theme", c.spec, &c.samples).unwrap();
        let second = export(dir.path(), "theme", c.spec, &c.samples[2..]).unwrap();
        assert_ne!(first, second);
        let full = Clip::open(&first).unwrap();
        assert_eq!(full.samples, c.samples);
        assert_eq!(full.spec, c.spec);
        assert_eq!(Clip::open(&second).unwrap().samples, c.samples[2..]);
    }
}
