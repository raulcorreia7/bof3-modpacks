use super::EDITIONS;
use super::cache;
use super::toggles;
use crate::label;
use serde::Deserialize;
use std::collections::HashMap;

pub(super) const NEW: &str = "auto";
pub(super) const PAGE: usize = 6;
pub(super) const PRESETS: [(&str, &str); 4] = [
    ("original", "1×"),
    ("disc", "Retail"),
    ("enhanced", "Enhanced"),
    (CONTROL, "MMPX"),
];
pub(super) const STORY: &str = "Story & menus";
pub(super) const FIELDS: &str = "Fields 4×";
pub(super) const PATCHES: &str = "Field edits";
const ROUTES: &str = "Fields 2× · routes";
const LIGHTS: &str = "Lighting";
const WIDE: &str = "Ultrawide";
pub(super) const CONTROL: &str = "plain";
pub(super) const ART: &str = "UI artwork";
pub(super) const RETAIL: &str = "Retail extras";
pub(super) const GROUPS: [&str; 9] = [
    STORY,
    FIELDS,
    RETAIL,
    toggles::GROUP,
    ART,
    LIGHTS,
    WIDE,
    PATCHES,
    ROUTES,
];
pub(super) const MODES: [(&str, &[&str]); 3] = [
    (
        "Renderer",
        &[
            "disc", "original", "raw", CONTROL, "enhanced", "smooth", "modern",
        ],
    ),
    ("Texture editions", &EDITIONS),
    (
        "Radiance",
        &["lit", "balanced", "radiant", "revamp-lit", "rework-lit"],
    ),
];

pub(super) fn modes() -> impl Iterator<Item = &'static str> {
    MODES.iter().flat_map(|(_, m)| m.iter().copied())
}

#[derive(Deserialize)]
pub(super) struct Shot {
    pub(super) mode: String,
    pub(super) area: String,
    pub(super) tick: u32,
    pub(super) asset: String,
    pub(super) changed: Option<f32>,
    pub(super) peak: Option<u8>,
    pub(super) blank: bool,
    pub(super) left: String,
    pub(super) right: String,
}

pub(super) struct Frame {
    pub(super) id: String,
    pub(super) group: &'static str,
    pub(super) title: String,
    pub(super) search: String,
    pub(super) shots: HashMap<String, Shot>,
    pub(super) toggle: Option<Box<toggles::Record>>,
}

fn capture_id(shot: &Shot, group: &str) -> String {
    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    let area = utf8_percent_encode(&shot.area, NON_ALPHANUMERIC);
    let tick = shot.tick;
    match group {
        FIELDS => format!("area:{area}:{tick}"),
        STORY => format!("shot:{area}:{tick}"),
        // A camera route can have exactly the same area, tick and treatment
        // as another one. The control file identifies that route across reorders.
        _ => format!(
            "shot:{area}:{tick}:{}:{}",
            shot.mode,
            utf8_percent_encode(&shot.left, NON_ALPHANUMERIC)
        ),
    }
}

fn story_title(tick: u32) -> &'static str {
    match tick {
        1000 => "Title screen",
        1500 => "New game",
        1850 => "Configuration",
        3500 => "Crystal mine",
        8000 => "Mine bridge",
        16000 => "Loading dock",
        24000 => "Woodland trail",
        32000 => "Fireside",
        44600 => "Yraall map",
        47000 => "Teepo dialogue",
        56100 => "Party menu",
        56700 => "Equipment",
        57250 => "Party stats",
        58700 => "Item shop",
        61000 => "Battle menu",
        61320 => "Battle items",
        61530 => "Battle equipment",
        _ => "Story",
    }
}

pub(super) fn frames(shots: Vec<Shot>) -> Vec<Frame> {
    let mut result = Vec::new();
    let mut indices = HashMap::new();
    for shot in shots {
        if !cache::relative(&shot.left) || !cache::relative(&shot.right) {
            continue;
        }
        let (group, mode) = match shot.mode.as_str() {
            "field" => (ROUTES, "fixed"),
            "patch" => (PATCHES, "fixed"),
            "disc-extra" => (RETAIL, "fixed"),
            "brightmap" | "lamps" => (LIGHTS, "fixed"),
            "items" | "icons" => (ART, "fixed"),
            "ultrawide" => (WIDE, "fixed"),
            "sharp" => (STORY, "faithful"),
            id if id.starts_with("field4x-") => (FIELDS, id.trim_start_matches("field4x-")),
            id if MODES.iter().any(|(_, modes)| modes.contains(&id)) => (STORY, id),
            _ => continue,
        };
        let key = capture_id(&shot, group);
        let index = *indices.entry(key).or_insert_with_key(|id| {
            let name = match shot.mode.as_str() {
                "disc-extra" => shot.asset.split('·').next().unwrap_or("Retail").trim(),
                "items" => "Faithful items",
                "patch" => shot.asset.as_str(),
                "ultrawide" if shot.area.is_empty() => shot.asset.as_str(),
                "icons" => "Redrawn icons",
                "lamps" => "Authored lamps",
                _ => match group {
                    FIELDS | ROUTES => &shot.area,
                    LIGHTS => "Camp",
                    _ => story_title(shot.tick),
                },
            };
            let route = if group == ROUTES {
                shot.left
                    .rsplit('/')
                    .nth(1)
                    .map(|name| format!(" · {name}"))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let title = format!("{name}{route}\nFrame {}", shot.tick);
            let search =
                format!("{title} {} {} {}", shot.area, shot.asset, shot.left).to_lowercase();
            result.push(Frame {
                id: id.clone(),
                group,
                title,
                search,
                shots: HashMap::new(),
                toggle: None,
            });
            result.len() - 1
        });
        if mode == "disc" {
            result[index].search.push(' ');
            result[index].search.push_str(&shot.asset.to_lowercase());
        }
        result[index].shots.insert(mode.to_owned(), shot);
    }
    result
}

pub(super) struct Pair<'a> {
    pub(super) paths: [&'a str; 2],
    pub(super) labels: [&'a str; 2],
    pub(super) stats: Option<&'a Shot>,
}

pub(super) fn description(id: &str) -> &'static str {
    match id {
        "disc" => "Closest matching retail PS1 frame. Timing differs from the Enhanced replay.",
        "original" => "Vanilla preset at 1× (320×240), enlarged with nearest-neighbor sampling.",
        "raw" => "Internal resolution 4×, nearest-neighbor sampling and no texture scaling.",
        CONTROL => "MMPX texture scaling at 4× without replacement packs.",
        "enhanced" => "Enhanced preset at 4×.",
        "smooth" => "Smooth preset at 4×.",
        "modern" => "Modern HD preset at 4×.",
        "lit" => "Enhanced preset at 4× with high radiance.",
        "balanced" => "Faithful textures at 4× with low radiance.",
        "radiant" | "revamp-lit" | "rework-lit" => "Replacement textures at 4× with high radiance.",
        _ => "Replacement textures at 4× with radiance disabled.",
    }
}

pub(super) fn title(id: &str) -> &str {
    match id {
        CONTROL => "MMPX 4×",
        "disc" => "Retail PS1 · matched",
        "original" => "Legacy 1×",
        "raw" => "Nearest 4×",
        "enhanced" => "Enhanced 4×",
        "smooth" => "Smooth 4×",
        "modern" => "Modern HD 4×",
        "lit" => "Enhanced · High",
        "balanced" => "Faithful · Low",
        "radiant" => "Faithful · High",
        "revamp-lit" => "Revamp · High",
        "rework-lit" => "Rework · High",
        _ => label(id),
    }
}

impl Frame {
    // Older indexes stored MMPX in the left column. New ones carry an explicit
    // identity row, making Legacy 1× the reference for their measured deltas.
    pub(super) fn baseline(&self) -> &'static str {
        if self
            .shots
            .get("original")
            .is_some_and(|s| s.left == s.right)
        {
            "original"
        } else {
            CONTROL
        }
    }

    // Match the web gallery. A scene is one entire captured edition, never a composite.
    pub(super) fn resolve<'a>(&self, id: &'a str) -> &'a str {
        if id != NEW {
            return id;
        }
        if self.group == STORY && self.shots.get("rework").is_some_and(|s| s.tick == 56100) {
            return "rework";
        }
        if self.shots.contains_key("revamp") {
            return "revamp";
        }
        EDITIONS
            .into_iter()
            .chain(["enhanced", CONTROL])
            .find(|&e| self.shots.contains_key(e))
            .unwrap_or_else(|| self.baseline())
    }

    pub(super) fn supports(&self, sides: [&str; 2]) -> bool {
        !matches!(self.group, STORY | FIELDS)
            || sides.iter().all(|&id| {
                self.resolve(id) == self.baseline() || self.shots.contains_key(self.resolve(id))
            })
    }

    pub(super) fn pair<'a>(&'a self, [left, right]: [&'a str; 2]) -> Option<Pair<'a>> {
        if let Some(toggle) = &self.toggle {
            return Some(toggle.pair());
        }
        if let Some(shot) = self.shots.get("fixed") {
            let labels = match shot.mode.as_str() {
                "disc-extra" => ["Retail PS1 · matched", "Enhanced 4×"],
                "lamps" => ["Automatic", "Authored lamps"],
                "icons" => ["Legacy 1×", "Revamp 4×"],
                "patch" => ["Legacy 1×", "Field edit · 1×"],
                "items" => ["Legacy 1×", "Revamp + Faithful items"],
                "brightmap" => ["Radiance", "With palette lights"],
                "ultrawide" => ["Pillarboxed", "Ultrawide"],
                _ => ["Field control · 2×", "Replacements · 2×"],
            };
            let paths = if shot.mode == "disc-extra" {
                [shot.right.as_str(), shot.left.as_str()]
            } else {
                [shot.left.as_str(), shot.right.as_str()]
            };
            let lanes = [
                usize::from(left == "fixed"),
                usize::from(right != "control"),
            ];
            return Some(Pair {
                paths: lanes.map(|i| paths[i]),
                labels: lanes.map(|i| labels[i]),
                stats: (lanes[0] != lanes[1]).then_some(shot),
            });
        }
        let [left, right] = [left, right].map(|id| self.resolve(id));
        let baseline = self.baseline();
        let reference = self
            .shots
            .get(right)
            .or_else(|| self.shots.get(left))
            .or_else(|| self.shots.values().min_by_key(|s| &s.mode))?;
        let path = |id: &str| {
            if id == baseline {
                Some(reference.left.as_str())
            } else {
                self.shots.get(id).map(|s| s.right.as_str())
            }
        };
        Some(Pair {
            paths: [path(left)?, path(right)?],
            labels: [title(left), title(right)],
            stats: match (left == baseline, right == baseline) {
                (true, false) => self.shots.get(right),
                (false, true) => self.shots.get(left),
                _ => None,
            },
        })
    }
}

pub(super) fn difference(a: &rune::Pixels, b: &rune::Pixels, gain: u8) -> Option<rune::Pixels> {
    if a.size() != b.size() {
        return None;
    }
    a.with_rgba(|w, h, first| {
        b.with_rgba(|_, _, second| {
            let mut out = Vec::with_capacity(first.len());
            for (p, q) in first
                .as_chunks::<4>()
                .0
                .iter()
                .zip(second.as_chunks::<4>().0)
            {
                for i in 0..3 {
                    out.push(p[i].abs_diff(q[i]).saturating_mul(gain));
                }
                out.push(255);
            }
            rune::Pixels::from_rgba(w, h, out)
        })
    })?
}
