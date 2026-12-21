//! Composer reuses the scene gallery's grouping, control and retail orientation.
use super::{FIELDS, Frame, frames};
use std::{collections::BTreeMap, path::PathBuf};

pub(crate) struct Backdrop {
    pub id: String,
    pub field: bool,
    pub title: String,
    pub detail: String,
    pub paths: BTreeMap<String, PathBuf>,
}

fn backdrop(frame: Frame) -> Option<Backdrop> {
    let title = frame.title.replace('\n', " · ");
    let mut paths = BTreeMap::new();
    let detail = if let Some(shot) = frame.shots.get("fixed") {
        let pair = frame.pair(["control", &shot.mode])?;
        paths.insert("control".into(), pair.paths[0].into());
        paths.insert(shot.mode.clone(), pair.paths[1].into());
        format!("{} · {}", frame.group, shot.asset)
    } else {
        let baseline = frame.baseline();
        let control = frame.pair([baseline; 2])?;
        paths.insert(baseline.into(), control.paths[0].into());
        let reference = frame
            .shots
            .get(baseline)
            .or_else(|| frame.shots.values().min_by_key(|s| &s.mode))?;
        let detail = reference.asset.clone();
        for (edition, shot) in frame.shots {
            if edition != baseline {
                paths.insert(edition, shot.right.into());
            }
        }
        detail
    };
    Some(Backdrop {
        id: frame.id,
        field: matches!(frame.group, FIELDS | super::PATCHES),
        title,
        detail,
        paths,
    })
}

pub(crate) fn backdrops(data: &[u8]) -> serde_json::Result<impl Iterator<Item = Backdrop>> {
    Ok(frames(serde_json::from_slice(data)?)
        .into_iter()
        .filter_map(backdrop))
}
