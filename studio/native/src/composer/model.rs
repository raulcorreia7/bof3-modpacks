//! Version-one scene files retain the field names and units of existing projects.
use super::catalog::Asset;
use crate::sprites::data::Sheet;
use serde::{Deserialize, Serialize};

pub(super) const SIZES: [&str; 6] = [
    "1280x960",
    "640x480",
    "1280x720",
    "1920x1080",
    "1080x1080",
    "1080x1920",
];
pub(super) const BLENDS: [&str; 6] = [
    "source-over",
    "lighter",
    "multiply",
    "screen",
    "overlay",
    "difference",
];
pub(super) const ENDS: [&str; 3] = ["loop", "hold", "stop"];

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Layer {
    pub asset: String,
    pub hidden: bool,
    pub clip: i32,
    pub left: String,
    pub right: String,
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    pub angle: f64,
    pub opacity: f64,
    pub flip: bool,
    pub mirror: bool,
    pub blend: String,
    pub start: f64,
    pub length: f64,
    pub offset: f64,
    pub rate: f64,
    pub fade_in: f64,
    pub fade_out: f64,
    pub volume: f64,
    pub end: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Scene {
    pub version: u8,
    pub resolution: String,
    pub color: String,
    pub duration: f64,
    pub layers: Vec<Layer>,
    pub view: String,
    pub split: f64,
    #[serde(rename = "loop")]
    pub repeat: bool,
    pub smooth: bool,
    #[serde(default)]
    pub time: f64,
    #[serde(default = "none")]
    pub selected: i32,
}
fn none() -> i32 {
    -1
}
impl Default for Scene {
    fn default() -> Self {
        Self {
            version: 1,
            resolution: SIZES[0].into(),
            color: "#22282c".into(),
            duration: 6.,
            layers: vec![],
            view: "B".into(),
            split: 50.,
            repeat: true,
            smooth: false,
            time: 0.,
            selected: -1,
        }
    }
}
pub(super) fn rgb(text: &str) -> Option<[u8; 4]> {
    let code = text.strip_prefix('#')?;
    if code.len() != 6 || !code.bytes().all(|v| v.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(code, 16).ok()?.to_be_bytes();
    Some([r, g, b, 255])
}

impl Scene {
    pub fn size(&self) -> [u32; 2] {
        let (w, h) = self.resolution.split_once('x').unwrap_or_default();
        [w.parse().unwrap_or(1280), h.parse().unwrap_or(960)]
    }
    pub fn current(&self) -> Option<&Layer> {
        self.layers.get(self.selected as usize)
    }
    pub fn validate(&mut self) -> Result<(), String> {
        if self.version != 1
            || !SIZES.contains(&self.resolution.as_str())
            || rgb(&self.color).is_none()
            || !(0.1..=3600.).contains(&self.duration)
            || !(0.0..=100.).contains(&self.split)
            || !matches!(self.view.as_str(), "A" | "B" | "split")
        {
            return Err("Invalid scene format, size, background or duration.".into());
        }
        self.time = self.time.clamp(0., self.duration);
        if self.current().is_none() {
            self.selected = self.layers.len() as i32 - 1;
        }
        for l in &self.layers {
            if l.clip < -1
                || !BLENDS.contains(&l.blend.as_str())
                || !ENDS.contains(&l.end.as_str())
                || PARAMETERS
                    .iter()
                    .any(|p| !(p.min..=p.max).contains(&(p.read)(l)))
            {
                return Err(format!("Invalid layer settings for {}", l.asset));
            }
        }
        Ok(())
    }
}

pub(super) struct Parameter {
    pub label: &'static str,
    pub min: f64,
    pub max: f64,
    pub read: fn(&Layer) -> f64,
    pub write: fn(&mut Layer, f64),
}
macro_rules! number {
    ($field:ident,$label:literal,$min:literal,$max:literal) => {
        Parameter {
            label: $label,
            min: $min,
            max: $max,
            read: |l| l.$field,
            write: |l, n| l.$field = n,
        }
    };
}
pub(super) const PARAMETERS: [Parameter; 12] = [
    number!(x, "X · px", -10000., 10000.),
    number!(y, "Y · px", -10000., 10000.),
    number!(scale, "Scale · %", 1., 3000.),
    number!(angle, "Angle · °", -360., 360.),
    number!(opacity, "Opacity · %", 0., 100.),
    number!(volume, "Volume · %", 0., 100.),
    number!(start, "Start · s", 0., 3599.),
    number!(length, "Length · s", 0., 3600.),
    number!(offset, "Offset · s", 0., 3600.),
    number!(rate, "Rate · ×", 0.25, 4.),
    number!(fade_in, "Fade in · s", 0., 3600.),
    number!(fade_out, "Fade out · s", 0., 3600.),
];

impl Layer {
    pub fn new(key: &str, a: &Asset) -> Self {
        let options = a.variants();
        let prefer = |ids: &[&str]| {
            ids.iter()
                .find(|id| options.contains(id))
                .copied()
                .or_else(|| options.first().copied())
                .unwrap_or_default()
                .to_owned()
        };
        let left = prefer(&["original", "control", "plain"]);
        let alternate = options.iter().rev().copied().find(|&id| id != left);
        Self {
            asset: key.into(),
            hidden: false,
            clip: if a.motions().is_empty() { -1 } else { 0 },
            left,
            right: prefer(&[
                "revamp",
                "enhanced",
                "modern",
                "master",
                "bicubic",
                alternate.unwrap_or_default(),
            ]),
            x: 0.,
            y: 0.,
            scale: 100.,
            angle: 0.,
            opacity: 100.,
            flip: false,
            mirror: false,
            blend: BLENDS[0].into(),
            start: 0.,
            length: 0.,
            offset: 0.,
            rate: 1.,
            fade_in: 0.,
            fade_out: 0.,
            volume: if a.audio() { 80. } else { 0. },
            end: if a.audio() { "stop" } else { "loop" }.into(),
        }
    }
    pub fn until(&self, duration: f64) -> f64 {
        if self.length == 0. {
            duration
        } else {
            duration.min(self.start + self.length)
        }
    }
    pub fn gain(&self, time: f64, duration: f64) -> f64 {
        let end = self.until(duration);
        if self.hidden || time < self.start || time > end {
            return 0.;
        }
        let mut f = 1f64;
        if self.fade_in > 0. {
            f = f.min((time - self.start) / self.fade_in);
        }
        if self.fade_out > 0. {
            f = f.min((end - time) / self.fade_out);
        }
        f
    }
    pub fn alpha(&self, time: f64, duration: f64) -> u8 {
        (self.gain(time, duration) * self.opacity * 255. / 100.).round() as u8
    }
    pub fn source_time(&self, time: f64, duration: f64, loop_from: f64) -> Option<f64> {
        let t = (time - self.start).max(0.) * self.rate + self.offset;
        if duration <= 0. || t < duration {
            return Some(t);
        }
        match self.end.as_str() {
            "loop" if duration > loop_from => {
                Some(loop_from + (t - loop_from) % (duration - loop_from))
            }
            "hold" => Some((duration - 0.001).max(0.)),
            _ => None,
        }
    }
}

pub(super) struct Sequence {
    pub from: usize,
    pub times: Vec<f64>,
    pub duration: f64,
    pub repeat: f64,
}
impl Sequence {
    pub fn new(sheet: &Sheet, clip: i32) -> Self {
        let tag = sheet.tags.get(clip as usize);
        let from = tag.map_or(0, |t| t.from);
        let end = tag.map_or(sheet.frames.len(), |t| t.to + 1);
        let mut duration = 0;
        let times = sheet.frames[from..end]
            .iter()
            .map(|frame| {
                let t = duration;
                duration += u64::from(frame.duration);
                t as f64 / 1000.
            })
            .collect::<Vec<_>>();
        let repeat = tag
            .and_then(|t| t.loop_from)
            .map_or(0., |i| times[i - from]);
        Self {
            from,
            times,
            duration: duration as f64 / 1000.,
            repeat,
        }
    }
    pub fn pose(&self, l: &Layer, t: f64) -> Option<usize> {
        let time = l.source_time(t, self.duration, self.repeat)?;
        Some(
            self.from
                + self
                    .times
                    .partition_point(|&v| v <= time + 1e-6)
                    .saturating_sub(1),
        )
    }
}

pub(super) fn round(n: f64) -> f64 {
    (n * 1000.).round() / 1000.
}

impl Scene {
    pub fn changed(&self, other: &Self) -> bool {
        // Selecting a layer or seeking is a navigation action.
        self.layers != other.layers
            || self.resolution != other.resolution
            || self.color != other.color
            || self.duration != other.duration
            || self.view != other.view
            || self.split != other.split
            || self.repeat != other.repeat
            || self.smooth != other.smooth
    }
    pub fn resize(&mut self, seconds: f64) {
        self.duration = round(seconds).clamp(0.1, 3600.);
        self.time = self.time.min(self.duration);
    }
    pub fn insert(&mut self, layer: Layer, library: &super::catalog::Catalog) {
        use super::catalog::Group;
        let asset = &library[&layer.asset];
        let index = if asset.group.backdrop() {
            self.layers
                .iter()
                .position(|l| !library[&l.asset].group.backdrop())
                .unwrap_or(self.layers.len())
        } else {
            self.layers.len()
        };
        self.selected = index as i32;
        self.layers.insert(index, layer);
        if asset.seconds > 0.
            && (self.layers.len() == 1
                || (asset.group == Group::Spell && asset.seconds > self.duration))
        {
            self.resize(asset.seconds);
        }
    }
    pub fn select_frame(&mut self, sequence: &Sequence, index: usize) {
        let Some(&seconds) = sequence.times.get(index.wrapping_sub(sequence.from)) else {
            return;
        };
        let Some(layer) = self.layers.get_mut(self.selected as usize) else {
            return;
        };
        self.time = self.time.max(layer.start).min(layer.until(self.duration));
        if seconds < (self.time - layer.start) * layer.rate {
            self.time = layer.start.min(self.duration);
        }
        layer.offset = (seconds - (self.time - layer.start).max(0.) * layer.rate).clamp(0., 3600.);
    }
}
