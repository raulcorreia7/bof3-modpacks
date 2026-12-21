//! Optional, isolated setting changes captured on the same gameplay tick.
use super::{Frame, Pair};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const GROUP: &str = "Setting tests";

#[derive(Deserialize)]
struct Index {
    version: u8,
    records: Vec<Record>,
    #[serde(default)]
    notes: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Record {
    group: String,
    pub(super) setting: String,
    label: String,
    before: String,
    after: String,
    scene: String,
    tick: u32,
    left: String,
    right: String,
    left_size: [u32; 2],
    right_size: [u32; 2],
    changed: Option<f32>,
    peak: Option<u8>,
    status: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    revamp: bool,
}

impl Record {
    fn into_frame(mut self) -> Result<Frame, String> {
        for path in [&mut self.left, &mut self.right] {
            if !super::cache::relative(path) {
                return Err("Invalid setting capture path.".into());
            }
            path.insert_str(0, "toggles/");
        }
        let title = format!("{}\n{}", self.label, self.scene);
        let search = format!(
            "{title} {} {} {} {} {} {} {}",
            self.setting, self.group, self.before, self.after, self.tick, self.status, self.note
        )
        .to_lowercase();
        Ok(Frame {
            id: self.left.clone(),
            group: GROUP,
            title,
            search,
            shots: Default::default(),
            toggle: Some(Box::new(self)),
        })
    }
    pub(super) fn pair(&self) -> Pair<'_> {
        Pair {
            paths: [&self.left, &self.right],
            labels: [&self.before, &self.after],
            stats: None,
        }
    }

    pub(super) fn details(&self) -> String {
        let [w, h] = self.left_size;
        let [rw, rh] = self.right_size;
        let stats = match (self.changed, self.peak) {
            (Some(0.), Some(0)) if self.status == "identical" => {
                "Bit-exact · No changed pixels".into()
            }
            (Some(pct), Some(peak)) => format!("{pct:.4}% changed  ·  Peak Δ {peak}/255"),
            _ => self.status.clone(),
        };
        let size = if self.left_size == self.right_size {
            format!("{w}×{h}")
        } else {
            format!("{w}×{h} → {rw}×{rh}")
        };
        let tag = if self.revamp { "  ·  Revamp" } else { "" };
        format!(
            "{} · {} · Frame {} · {size}{tag} · {stats}",
            self.group, self.setting, self.tick
        )
    }
    pub(super) fn note(&self) -> &str {
        &self.note
    }
}

#[derive(Default)]
pub(super) struct Filters {
    groups: BTreeSet<String>,
    settings: BTreeMap<String, String>,
    pub(super) group: String,
    pub(super) scenes: BTreeSet<String>,
    pub(super) scene: String,
    pub(super) setting: String,
    pub(super) status: &'static str,
    pub(super) revamp: bool,
    pub(super) notes: Vec<String>,
}

impl Filters {
    pub(super) fn load(bytes: &[u8], frames: &mut Vec<Frame>) -> Self {
        if bytes.is_empty() {
            return Self::default();
        }
        Self::parse(bytes, frames).unwrap_or_else(|error| Self {
            notes: vec![format!("Could not load setting tests. {error}")],
            ..Default::default()
        })
    }
    fn parse(bytes: &[u8], frames: &mut Vec<Frame>) -> Result<Self, String> {
        let index: Index = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if index.version != 1 {
            return Err(format!("Unsupported version {}", index.version));
        }
        let settings = index
            .records
            .iter()
            .map(|r| (r.setting.clone(), r.label.clone()))
            .collect();
        let groups = index.records.iter().map(|r| r.group.clone()).collect();
        let scenes = index.records.iter().map(|r| r.scene.clone()).collect();
        let tests = index
            .records
            .into_iter()
            .map(Record::into_frame)
            .collect::<Result<Vec<_>, _>>()?;
        frames.extend(tests);
        Ok(Self {
            groups,
            settings,
            scenes,
            notes: index.notes,
            ..Default::default()
        })
    }
    pub(super) fn title(&self) -> &str {
        if !self.setting.is_empty() {
            return self.settings.get(&self.setting).unwrap_or(&self.setting);
        }
        if self.group.is_empty() {
            "All settings"
        } else {
            &self.group
        }
    }

    pub(super) fn choices(&self) -> Vec<(String, String)> {
        let mut choices = vec![(String::new(), "All settings".into())];
        choices.extend(
            self.groups
                .iter()
                .map(|g| (format!("group/{g}"), g.clone())),
        );
        let mut records: Vec<_> = self
            .settings
            .iter()
            .map(|(key, label)| (key.clone(), label.clone()))
            .collect();
        records.sort_by(|a, b| a.1.cmp(&b.1));
        choices.extend(records);
        choices
    }

    pub(super) fn select(&mut self, value: String) {
        if let Some(group) = value.strip_prefix("group/") {
            self.group = group.to_owned();
            self.setting.clear();
        } else {
            self.group.clear();
            self.setting = value;
        }
    }

    pub(super) fn available(&self) -> bool {
        !self.groups.is_empty() || !self.notes.is_empty()
    }

    pub(super) fn matches(&self, record: &Record) -> bool {
        (self.group.is_empty() || self.group == record.group)
            && (self.scene.is_empty() || self.scene == record.scene)
            && (self.setting.is_empty() || self.setting == record.setting)
            && (self.status.is_empty() || self.status == record.status)
            && (!self.revamp || record.revamp)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resized_pair_and_filters() {
        let json=br#"{"version":1,"records":[{"group":"Lighting","setting":"video.radiance_cascades","label":"Radiance cascades","before":"off","after":"high","scene":"Camp","tick":2500,"left":"images/a.png","right":"images/b.png","leftSize":[320,240],"rightSize":[1280,960],"changed":null,"peak":null,"status":"resized","note":"Example","revamp":true}],"notes":["Intro"]}"#;
        let mut frames = Vec::new();
        let mut filters = Filters::parse(json, &mut frames).unwrap();
        let frame = &frames[0];
        let pair = frame.pair(["", ""]).unwrap();
        assert_eq!(pair.labels, ["off", "high"]);
        assert_eq!(pair.paths, ["toggles/images/a.png", "toggles/images/b.png"]);
        assert!(frame.search.contains("video.radiance_cascades"));
        assert_eq!(filters.title(), "All settings");
        let choices = filters.choices();
        assert_eq!(choices.len(), 3);
        filters.select(choices[2].0.clone());
        assert_eq!(filters.title(), "Radiance cascades");
        assert_eq!(filters.setting, "video.radiance_cascades");
        filters.select(choices[1].0.clone());
        assert_eq!(filters.title(), "Lighting");
        assert!(filters.setting.is_empty());
        filters.select(String::new());
        assert!(filters.group.is_empty());
        filters.revamp = true;
        filters.status = "resized";
        assert!(filters.matches(frame.toggle.as_ref().unwrap()));
        filters.scene = "Party menu".into();
        assert!(!filters.matches(frame.toggle.as_ref().unwrap()));
        filters.scene = "Camp".into();
        assert!(filters.matches(frame.toggle.as_ref().unwrap()));
        filters.status = "identical";
        assert!(!filters.matches(frame.toggle.as_ref().unwrap()));
    }
}
