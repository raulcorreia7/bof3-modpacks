use serde::Deserialize;
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Kind {
    Exact,
    Display,
    Palette,
    Shape,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::Exact, Self::Display, Self::Palette, Self::Shape];

    pub fn label(self) -> &'static str {
        match self {
            Self::Exact => "Exact copies",
            Self::Display => "Same pixels",
            Self::Palette => "Color swaps",
            Self::Shape => "Same shape",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Self::Exact => "The original assets match. Each ID stays independently editable.",
            Self::Display => "The visible pixels match. PlayStation transparency flags differ.",
            Self::Palette => "Colors map one to one and transparency matches.",
            Self::Shape => "Only the coverage matches. The internal artwork can differ.",
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Section {
    pub id: String,
    pub label: String,
    pub total: usize,
    exact: usize,
    palette: usize,
    shape: usize,
    #[serde(default)]
    display: usize,
}

impl Section {
    pub fn count(&self, kind: Kind) -> usize {
        match kind {
            Kind::Exact => self.exact,
            Kind::Palette => self.palette,
            Kind::Shape => self.shape,
            Kind::Display => self.display,
        }
    }

    pub fn read(data: &[u8]) -> Result<Vec<Self>, String> {
        #[derive(Deserialize)]
        struct Index {
            version: u8,
            sections: Vec<Section>,
        }
        let index: Index = serde_json::from_slice(data).map_err(|e| e.to_string())?;
        let mut ids = HashSet::new();
        if index.version != 1
            || index.sections.is_empty()
            || index.sections.iter().any(|s| {
                !matches!(
                    s.id.as_str(),
                    "textures" | "cells" | "animations" | "audio" | "files"
                ) || !ids.insert(&s.id)
            })
        {
            return Err("Expected a version 1 duplicate report with distinct sections.".into());
        }
        Ok(index.sections)
    }
}

#[derive(Deserialize)]
pub(super) struct Item {
    pub id: String,
    pub label: String,
    pub path: String,
    #[serde(default, deserialize_with = "colors")]
    pub swatches: Vec<u32>,
    #[serde(skip)]
    terms: String,
}

// Keep a compact RGB value instead of one heap allocation per swatch.
fn colors<'de, D: serde::Deserializer<'de>>(data: D) -> Result<Vec<u32>, D::Error> {
    Vec::<&str>::deserialize(data)?
        .into_iter()
        .take(12)
        .map(|s| u32::from_str_radix(s, 16).map_err(serde::de::Error::custom))
        .collect()
}

fn local(path: &str) -> bool {
    path.split('/').all(|c| {
        !matches!(c, "" | "." | "..")
            && c.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
    })
}

impl Item {
    pub fn image(&self, edition: &str) -> Option<PathBuf> {
        let path = if self.path.is_empty() {
            &self.id
        } else {
            &self.path
        };
        if !path.ends_with(".png") || !local(path) {
            return None;
        }
        if let Some(draw) = path.strip_prefix("originals/faithful-")
            && !edition.is_empty()
        {
            return Some(format!("editions/{edition}/upscaled/{edition}-{draw}").into());
        }
        Some(path.into())
    }

    pub fn composition(&self, section: &str) -> Option<String> {
        let (sheet, number) = self.id.split_once('#')?;
        if sheet.contains('/') || !local(sheet) {
            return None;
        }
        let frame = number.parse::<usize>().ok()?;
        let parameter = if section == "animations" {
            "clip"
        } else {
            "clip=-1&frame"
        };
        Some(format!("composer?sheet={sheet}&{parameter}={frame}"))
    }
}

#[derive(Deserialize)]
pub(super) struct Group {
    pub kind: Kind,
    pub members: Vec<usize>,
    pub colors: usize,
    pub width: usize,
    pub height: usize,
}

#[derive(Deserialize, Default)]
pub(super) struct Report {
    version: u8,
    pub items: Vec<Item>,
    pub groups: Vec<Group>,
}

impl Report {
    pub fn read(data: &[u8]) -> Result<Self, String> {
        let mut report: Self = serde_json::from_slice(data).map_err(|e| e.to_string())?;
        if report.version != 1 {
            return Err("Unsupported duplicate report version.".into());
        }
        for item in &mut report.items {
            if item.id.is_empty()
                || item.id.contains(['&', '?', '%', '\\'])
                || (item.path.is_empty()
                    && (!local(&item.id) || !item.id.starts_with("work/t2-prepared/")))
                || (!item.path.is_empty()
                    && (!local(&item.path)
                        || !["work/t2-prepared/", "originals/faithful-"]
                            .iter()
                            .any(|prefix| item.path.starts_with(prefix))))
            {
                return Err("Invalid duplicate item path or ID.".into());
            }
            item.terms = if item.path.contains(&item.id) {
                format!("{} {}", item.label, item.path)
            } else {
                format!("{} {} {}", item.id, item.label, item.path)
            }
            .to_lowercase();
        }
        let mut seen = vec![usize::MAX; report.items.len()];
        for (number, group) in report.groups.iter().enumerate() {
            if group.members.len() < 2 {
                return Err("Expected at least two members per group.".into());
            }
            for &i in &group.members {
                if i >= seen.len() || seen[i] == number {
                    return Err("Invalid or repeated group member.".into());
                }
                seen[i] = number;
            }
        }
        Ok(report)
    }

    pub fn matches(&self, kind: Option<Kind>, query: &str) -> Vec<(usize, usize)> {
        let query = query.to_lowercase();
        let words = query.split_whitespace().collect::<Vec<_>>();
        self.groups
            .iter()
            .enumerate()
            .filter(|(_, group)| kind.is_none_or(|k| k == group.kind))
            .filter_map(|(i, group)| {
                let item = group
                    .members
                    .iter()
                    .find(|&&j| words.iter().all(|word| self.items[j].terms.contains(word)))?;
                Some((i, *item))
            })
            .collect()
    }
}
