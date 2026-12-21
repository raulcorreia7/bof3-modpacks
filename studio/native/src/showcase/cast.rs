//! Use the recorded clock for both takes and seek to the reviewed still.
use crate::media::{CastTicks, Player};
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
struct Catalog {
    casts: Vec<Cast>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Cast {
    id: u16,
    tick: u32,
    first_tick: Option<u32>,
    stride: Option<u32>,
    fps: Option<f64>,
    frames: Option<u32>,
    effect_frames: Option<u32>,
}

pub(super) fn decode([data]: [Vec<u8>; 1]) -> Result<(f64, u32, CastTicks), String> {
    let catalog: Catalog = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    let cast = catalog
        .casts
        .into_iter()
        .find(|c| c.id == 93)
        .ok_or("Inferno is missing from this capture set.")?;
    let (Some(first), Some(stride), Some(fps), Some(frames)) =
        (cast.first_tick, cast.stride, cast.fps, cast.frames)
    else {
        return Err("Missing recording for Inferno.".into());
    };
    if !(0.1..=240.).contains(&fps) {
        return Err("Invalid frame rate for Inferno.".into());
    }
    let ticks = CastTicks::new(first, stride, cast.tick, frames, cast.effect_frames)
        .ok_or("Invalid recording timeline for Inferno.")?;
    Ok((fps, frames, ticks))
}

pub(super) fn open(root: &Path, player: &mut Player, (fps, frames, ticks): (f64, u32, CastTicks)) {
    player.cast(
        root.join(&super::FILES.cast[0]),
        Some(root.join(&super::FILES.cast[1])),
        Some((fps, frames)),
        Some(ticks),
    );
}
