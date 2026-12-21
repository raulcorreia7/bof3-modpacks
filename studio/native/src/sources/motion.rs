//! Read the Aseprite metadata emitted by the sprite codec. Keep one byte per
//! texel and expand only the active cell and a bounded sheet overview to RGBA.
use super::{Sources, formats::Preview};
use crate::sprites::{
    data::Tag,
    playback::{Clock, Control},
};
use psx_formats::gfx::png::{self, Indexed, Picture};
use rune::{Pixels, Tx};
use serde::Deserialize;
use web_time::Instant;

#[derive(Clone, Copy, Deserialize)]
struct Rect {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

#[derive(Deserialize)]
struct Frame {
    frame: Rect,
    duration: u32,
}

#[derive(Deserialize)]
struct Loop {
    steps: Vec<usize>,
    loop_to: Option<usize>,
}

#[derive(Deserialize)]
struct Header {
    animations: Vec<Loop>,
    outside: usize,
    unresolved: usize,
}

#[derive(Deserialize)]
struct Meta {
    #[serde(rename = "frameTags")]
    tags: Vec<Tag>,
    bof3: Header,
}

#[derive(Deserialize)]
struct Timeline {
    frames: Vec<Frame>,
    meta: Meta,
}

#[derive(Clone, Copy)]
pub(super) struct Position {
    tag: usize,
    frame: usize,
    atlas: bool,
    speed: f32,
}

pub(super) struct Motion {
    pub tags: Vec<Tag>,
    pub selected: usize,
    pub clock: Clock,
    pub show_sheet: bool,
    pub warning: Option<String>,
    frames: Vec<Frame>,
    current: Indexed,
    original: Option<Indexed>,
    cell: [Pixels; 2],
    overview: [Pixels; 2],
}

fn decode(bytes: &[u8]) -> Result<Indexed, String> {
    let Picture::Indexed(png) = png::read(bytes).map_err(|e| e.to_string())? else {
        return Err("Expected an indexed sprite sheet.".into());
    };
    if png.colors.len() != 256 || png.width == 0 || png.height == 0 {
        return Err("Expected a complete 8-bit sprite palette.".into());
    }
    Ok(png)
}

fn pixels(image: &Indexed, region: Rect, step: u32) -> Pixels {
    let w = region.w.div_ceil(step);
    let h = region.h.div_ceil(step);
    let stride = step as usize;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in (region.y..region.y + region.h).step_by(stride) {
        let at = (y * image.width + region.x) as usize;
        for &idx in image.indices[at..at + region.w as usize]
            .iter()
            .step_by(stride)
        {
            rgba.extend_from_slice(&image.colors[idx as usize]);
        }
    }
    Pixels::from_rgba(w, h, rgba)
}

fn pair(current: &Indexed, original: Option<&Indexed>, region: Rect, step: u32) -> [Pixels; 2] {
    let right = pixels(current, region, step);
    let left = original.map_or_else(|| right.clone(), |source| pixels(source, region, step));
    [left, right]
}

impl Motion {
    pub fn open(json: &[u8], png: &[u8], original: Option<&[u8]>) -> Result<Self, String> {
        let Timeline { frames, meta } = serde_json::from_slice(json).map_err(|e| e.to_string())?;
        let current = decode(png)?;
        let (w, h) = (current.width, current.height);
        let original = original
            .map(decode)
            .transpose()?
            .filter(|p| p.width == w && p.height == h);
        let mut tags = meta.tags;
        let header = meta.bof3;
        if tags.is_empty()
            || tags.len() != header.animations.len()
            || frames.iter().any(|f| {
                let r = f.frame;
                r.w == 0
                    || r.h == 0
                    || r.w > w
                    || r.h > h
                    || r.x > w - r.w
                    || r.y > h - r.h
                    || f.duration == 0
            })
        {
            return Err("Invalid frame geometry in sprite metadata.".into());
        }
        for (tag, clip) in tags.iter_mut().zip(header.animations) {
            if tag.to >= frames.len()
                || tag.from > tag.to
                || tag.to - tag.from + 1 != clip.steps.len()
            {
                return Err("Invalid animation range in sprite metadata.".into());
            }
            tag.loop_from = clip
                .loop_to
                .and_then(|to| clip.steps.iter().position(|&n| n == to))
                .map(|i| tag.from + i);
        }
        let warning = (header.outside + header.unresolved > 0).then(|| {
            format!(
                "{} off-sheet texels · {} unresolved colors. Check in game.",
                header.outside, header.unresolved
            )
        });
        let selected = tags.iter().position(|tag| tag.from < tag.to).unwrap_or(0);
        let frame = tags[selected].from;
        let overview = pair(
            &current,
            original.as_ref(),
            Rect { x: 0, y: 0, w, h },
            w.max(h).div_ceil(2048),
        );
        let cell = pair(&current, original.as_ref(), frames[frame].frame, 1);
        Ok(Self {
            frames,
            tags,
            selected,
            current,
            original,
            cell,
            overview,
            warning,
            clock: Clock {
                frame,
                deadline: None,
                speed: 1.,
            },
            show_sheet: false,
        })
    }

    pub fn position(&self) -> Position {
        Position {
            tag: self.selected,
            frame: self.clock.frame,
            atlas: self.show_sheet,
            speed: self.clock.speed,
        }
    }

    pub fn restore(&mut self, position: Position) {
        if position.tag < self.tags.len() {
            self.selected = position.tag;
            self.control(Control::Seek(position.frame));
            self.show_sheet = position.atlas;
            self.clock.speed = position.speed;
        }
    }

    pub fn pictures(&self) -> &[Pixels; 2] {
        if self.show_sheet {
            &self.overview
        } else {
            &self.cell
        }
    }

    pub fn duration(&self) -> u32 {
        self.frames[self.clock.frame].duration
    }

    pub fn choose(&mut self, tag: usize) {
        let Some(range) = self.tags.get(tag) else {
            return;
        };
        self.selected = tag;
        self.show_sheet = false;
        self.control(Control::Seek(range.from));
    }

    pub fn control(&mut self, command: Control) {
        let before = self.clock.frame;
        self.clock.control(&self.tags[self.selected], command, |i| {
            self.frames[i].duration
        });
        if before != self.clock.frame {
            self.draw();
        }
    }

    fn draw(&mut self) {
        self.cell = pair(
            &self.current,
            self.original.as_ref(),
            self.frames[self.clock.frame].frame,
            1,
        );
    }

    pub fn poll(&mut self, tx: &mut Tx) -> bool {
        if self.clock.deadline.is_none() {
            return false;
        }
        let now = Instant::now();
        let changed = self
            .clock
            .advance(&self.tags[self.selected], now, |i| self.frames[i].duration);
        if changed {
            self.draw();
        }
        if let Some(at) = self.clock.deadline {
            tx.wake_after(at.saturating_duration_since(Instant::now()));
        }
        changed
    }
}

impl Preview {
    pub fn pictures(&self) -> Option<&[Pixels; 2]> {
        if !self.lines.is_empty() {
            return None;
        }
        self.motion
            .as_ref()
            .map(Motion::pictures)
            .or(self.images.as_ref())
    }
}

impl Sources {
    pub(super) fn motion(&mut self) -> Option<&mut Motion> {
        self.doc.as_mut()?.preview.as_mut().ok()?.motion.as_mut()
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod parity;
