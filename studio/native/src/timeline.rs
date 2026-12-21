//! Replay screen-space drawing commands against the current project textures.
//! A sequence owns geometry and timing. Renderers keep separate, replaceable
//! texture bindings so the same command list drives both comparison panes.
mod assets;
mod playback;
mod raster;
#[cfg(test)]
mod tests;
mod transport;

use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE},
};
use serde::Deserialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

pub(crate) use crate::storage::Load;
pub(crate) use assets::Sheet;
pub(crate) use playback::Playback;
use raster::Layer;
pub(crate) use transport::Transport;

#[derive(Default)]
pub(crate) struct Catalog {
    paths: HashMap<u16, PathBuf>,
}

impl Catalog {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Index {
            version: u8,
            casts: Vec<Entry>,
        }
        #[derive(Deserialize)]
        struct Entry {
            id: u16,
            path: PathBuf,
            frames: usize,
            draws: usize,
        }
        let index: Index = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if index.version != 1 {
            return Err("Unsupported draw stream catalog".into());
        }
        let mut paths = HashMap::new();
        for entry in index.casts {
            if entry.path != Path::new(&format!("{:03}.json", entry.id))
                || entry.frames == 0
                || entry.draws == 0
                || paths.insert(entry.id, entry.path).is_some()
            {
                return Err("Invalid draw stream entry".into());
            }
        }
        Ok(Self { paths })
    }

    pub fn path(&self, id: u16) -> Option<&Path> {
        self.paths.get(&id).map(PathBuf::as_path)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Sequence {
    version: u8,
    pub id: u16,
    width: u32,
    height: u32,
    pub first_tick: u32,
    pub stride: u32,
    pub fps: f64,
    pub poster: usize,
    pub textures: Vec<Texture>,
    frames: Vec<Vec<Draw>>,
    audio: Option<PathBuf>,
    #[serde(default)]
    pub omitted_triangles: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Texture {
    pub key: String,
    source: PathBuf,
    pack: String,
    width: u32,
    height: u32,
    #[serde(deserialize_with = "mask")]
    stp: Vec<u8>,
    #[serde(default)]
    slots: Vec<u16>,
    palette_slot: Option<u16>,
    #[serde(default)]
    origin: [u16; 2],
    #[serde(default)]
    page: [u16; 2],
    #[serde(default)]
    bpp: u8,
    #[serde(default)]
    clut: u16,
}

fn mask<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Vec<u8>, D::Error> {
    let encoded = String::deserialize(input)?;
    let alphabet = if encoded.contains(['+', '/']) {
        &STANDARD
    } else {
        &URL_SAFE
    };
    alphabet.decode(encoded).map_err(serde::de::Error::custom)
}

impl Texture {
    fn validate(&self) -> Result<(), String> {
        let group = self.pack.strip_prefix("faithful-").unwrap_or_default();
        let size = format!("{}x{}-", self.width, self.height);
        let hash = self.key.strip_prefix(&size).unwrap_or_default();
        let dir = if self.pack.is_empty() {
            PathBuf::from("draw-stream/textures")
        } else {
            Path::new("originals").join(&self.pack)
        };
        let expected = dir.join(format!("{}.png", self.key));
        if !(1..=1024).contains(&self.width)
            || !(1..=512).contains(&self.height)
            || self.bpp > 2
            || (!self.pack.is_empty() && group.is_empty())
            || !group
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            || hash.len() != 16
            || !hash.bytes().all(|c| c.is_ascii_hexdigit())
            || self.source != expected
            || self.stp.len() != (self.width as usize * self.height as usize).div_ceil(8)
        {
            return Err(format!("Invalid draw texture · {}", self.key));
        }
        Ok(())
    }

    pub fn palette(&self) -> [u16; 2] {
        [(self.clut & 63) * 16, self.clut >> 6]
    }
}

#[derive(Deserialize, PartialEq, Clone, Copy, Debug)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Effect,
    Actor,
    Primitive,
}

impl Kind {
    pub const ALL: [Self; 3] = [Self::Effect, Self::Actor, Self::Primitive];
    pub fn label(self) -> &'static str {
        match self {
            Self::Effect => "Effects",
            Self::Actor => "Actors",
            Self::Primitive => "Shapes",
        }
    }
}

#[derive(Deserialize, PartialEq)]
struct Draw {
    layer: Kind,
    #[serde(default)]
    sprite: bool,
    #[serde(default, deserialize_with = "mask")]
    points: Vec<u8>,
    texture: Option<usize>,
    mode: u8,
    vertices: Vec<[i32; 7]>,
    indices: Vec<usize>,
    clip: Option<[i32; 4]>,
}

impl Draw {
    fn valid(&self, count: usize) -> bool {
        if !self.points.is_empty() {
            return self.points.len().is_multiple_of(7)
                && self.mode <= 4
                && self.texture.is_none()
                && self.vertices.is_empty()
                && self.indices.is_empty();
        }
        self.texture.is_none_or(|i| i < count)
            && self.mode <= 4
            && !self.indices.is_empty()
            && self.indices.len().is_multiple_of(3)
            && self.indices.iter().all(|&i| i < self.vertices.len())
            && self.vertices.iter().all(|v| {
                v[..4].iter().all(|c| (-8192..=8192).contains(c))
                    && v[4..].iter().all(|c| (0..=255).contains(c))
            })
    }
}

impl Sequence {
    pub fn parse(id: u16, bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > 64 * 1024 * 1024 {
            return Err("Draw stream exceeds 64 MiB".into());
        }
        let data: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let n = data.frames.len();
        if data.version != 1
            || data.id != id
            || n == 0
            || n > 10_000
            || data.poster >= n
            || !(1..=32).contains(&data.stride)
            || !(1.0..=240.).contains(&data.fps)
            || data
                .first_tick
                .checked_add((n - 1) as u32 * data.stride)
                .is_none()
            || !(1..=640).contains(&data.width)
            || !(1..=480).contains(&data.height)
            || data
                .audio
                .as_ref()
                .is_some_and(|p| p != Path::new(&format!("draw-stream/{id:03}.flac")))
        {
            return Err("Invalid drawing timeline".into());
        }
        let mut texels = 0u64;
        for texture in &data.textures {
            texture.validate()?;
            texels += u64::from(texture.width) * u64::from(texture.height);
        }
        if texels > 2 * 1024 * 1024
            || data
                .frames
                .iter()
                .flatten()
                .any(|d| !d.valid(data.textures.len()))
        {
            return Err("Invalid texture reference, geometry or drawing budget".into());
        }
        Ok(data)
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn tick(&self, index: usize) -> u32 {
        self.first_tick + index as u32 * self.stride
    }
}
