//! Compare synchronized Enhanced captures. Replay ticks repeat across field routes.
//!
//! Select a collection, then a matched frame. Narrow windows replace the
//! filmstrip with a searchable frame title. More toggles the pinned filter,
//! zoom lock and reset controls. The delta menu substitutes a difference
//! image on B without changing either capture or the files opened by A/B.
mod backdrops;
#[path = "scenes/cache.rs"]
mod cache;
pub(crate) use backdrops::backdrops;
mod catalog;
mod navigation;
#[path = "scenes/toggles.rs"]
mod toggles;
mod view;
use crate::{EDITIONS, canvas::Canvas};
use cache::Key;
use catalog::*;
use std::collections::{HashMap, HashSet};

pub struct Scenes {
    frames: Vec<Frame>,
    available: HashMap<&'static str, HashSet<&'static str>>,
    filters: toggles::Filters,
    group: &'static str,
    sides: [&'static str; 2],
    search: String,
    missing: Option<String>,
    matched: Vec<usize>,
    position: usize,
    stars: HashSet<usize>,
    starred: bool,
    strip: bool,
    compact: bool,
    more: bool,
    lock_zoom: bool,
    note: usize,
    cache: cache::Cache,
    canvas: Canvas,
    gain: u8,
    difference: Option<rune::Pixels>,
    #[cfg(target_arch = "wasm32")]
    loading: bool,
    #[cfg(target_arch = "wasm32")]
    pending_pair: Option<[String; 3]>,
    #[cfg(target_arch = "wasm32")]
    pending_setting: Option<String>,
    #[cfg(target_arch = "wasm32")]
    catalogs: Option<crate::web::Job<(Vec<u8>, Vec<u8>)>>,
    #[cfg(target_arch = "wasm32")]
    error: Option<String>,
}

#[cfg(test)]
#[path = "scenes/tests.rs"]
mod tests;
