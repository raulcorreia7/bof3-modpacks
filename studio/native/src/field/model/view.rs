use super::{Area, is_exit};
use bof3_formats::map::terrain;
use image::{Rgba, RgbaImage};

pub const CELL_PIXELS: u32 = terrain::CELL_PIXELS as u32;
const CORAL: Rgba<u8> = Rgba([255, 104, 87, 255]);
const CYAN: Rgba<u8> = Rgba([94, 242, 255, 255]);
const GOLD: Rgba<u8> = Rgba([255, 222, 90, 255]);
const DARK: Rgba<u8> = Rgba([12, 20, 24, 255]);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Layers {
    pub terrain: bool,
    pub heights: bool,
    pub exits: bool,
    pub codes: bool,
    pub battle: bool,
    pub zones: bool,
    pub actors: bool,
}

impl Default for Layers {
    fn default() -> Self {
        Self {
            terrain: true,
            heights: false,
            exits: true,
            codes: false,
            battle: false,
            zones: false,
            actors: true,
        }
    }
}

impl Area {
    pub(super) fn refresh_terrain(&mut self) {
        let map = terrain::top_down(&self.bundle, &self.stage.vram);
        self.textured = map.textured;
        self.unwritten = map.unwritten;
        // The codec resolves UV, CLUT and depth. Its flat overview omits the
        // descriptor's grey multiplier, which the game applies at draw time.
        let mut pixels = map.rgba();
        for (i, &descriptor) in self.bundle.grid.iter().enumerate() {
            if descriptor == 0 {
                continue;
            }
            let Some(word) = self.bundle.records.get(usize::from(descriptor)) else {
                continue;
            };
            let shade = ((word >> 16) & 0xF8) as u16;
            if shade == 128 {
                continue;
            }
            let (x, y) = self.column_row(i);
            let start = (y * map.width + x) * terrain::CELL_PIXELS;
            shade_tile(&mut pixels[start..], map.width, shade);
        }
        self.terrain =
            RgbaImage::from_raw(map.width as u32, map.height as u32, pixels.into_flattened())
                .expect("one RGBA pixel per top-down texel");
    }

    pub fn image(&self, layers: Layers, picked: Option<usize>) -> RgbaImage {
        let mut image = if layers.terrain {
            self.terrain.clone()
        } else {
            RgbaImage::from_pixel(self.terrain.width(), self.terrain.height(), DARK)
        };
        if layers.heights || layers.exits || layers.codes || layers.battle || layers.zones {
            for i in 0..self.bundle.cells.len() {
                let (x, y) = self.column_row(i);
                let left = x as u32 * CELL_PIXELS;
                let top = y as u32 * CELL_PIXELS;
                let code = self.bundle.codes[i];
                if layers.heights {
                    let heights = self.bundle.cells[i].heights;
                    if self.bundle.grid[i] != 0 || heights != [0; 4] {
                        elevation(&mut image, left, top, heights);
                    }
                }
                if layers.zones
                    && let Ok(zones) = &self.zones
                    && let Some(n) = zones.iter().position(|zone| zone.holds(x as u8, y as u8))
                {
                    tint(
                        &mut image,
                        left,
                        top,
                        &[[85, 142, 255], [218, 112, 249], [255, 175, 85]][n % 3],
                        90,
                    );
                }
                if layers.codes && code != 0 {
                    let colour = match code >> 4 {
                        5 | 10 => [255, 168, 70],
                        8 => [235, 72, 131],
                        15 => [144, 130, 206],
                        _ => [85, 167, 255],
                    };
                    tint(&mut image, left, top, &colour, 150);
                }
                if layers.battle
                    && let Some(value) = self.battle_value(i).filter(|&v| v > 0)
                {
                    let colour = match value {
                        1..=4 => [128, 209, 147],
                        5..=8 => [89, 190, 235],
                        9..=12 => [255, 208, 108],
                        _ => [239, 125, 192],
                    };
                    tint(&mut image, left, top, &colour, 165);
                }
                if layers.exits && is_exit(code) {
                    tint(&mut image, left, top, &[255, 73, 56], 126);
                    border(&mut image, left, top, CORAL);
                }
            }
        }
        if layers.actors {
            for actor in self.actor_list() {
                let placement = actor.placement;
                let center = [placement.x2, placement.y2]
                    .map(|v| (i32::from(v) + 1) * CELL_PIXELS as i32 / 2);
                let direction = placement
                    .facing
                    .and_then(|facing| self.facings.as_ref()?.get(usize::from(facing)));
                marker(&mut image, center, direction.copied());
            }
        }
        if let Some(i) = picked.filter(|&i| i < self.bundle.cells.len()) {
            let (x, y) = self.column_row(i);
            border(
                &mut image,
                x as u32 * CELL_PIXELS,
                y as u32 * CELL_PIXELS,
                GOLD,
            );
        }
        image
    }
}

fn shade_tile(pixels: &mut [[u8; 4]], stride: usize, shade: u16) {
    for row in pixels.chunks_mut(stride).take(terrain::CELL_PIXELS) {
        for pixel in &mut row[..terrain::CELL_PIXELS] {
            for channel in &mut pixel[..3] {
                *channel = (u16::from(*channel) * shade / 128).min(255) as u8;
            }
        }
    }
}

// Match the two triangles of the field surface, including their common NE–SW edge.
// A fixed scale keeps the rest of the map stable while a single corner changes.
fn elevation(image: &mut RgbaImage, x: u32, y: u32, heights: [i8; 4]) {
    let last = CELL_PIXELS as i32 - 1;
    let [nw, ne, sw, se] = heights.map(i32::from);
    for dy in 0..=last {
        for dx in 0..=last {
            let weighted = if dx + dy <= last {
                nw * (last - dx - dy) + ne * dx + sw * dy
            } else {
                se * (dx + dy - last) + ne * (last - dy) + sw * (last - dx)
            };
            let h = weighted * 12 / (last + weighted.abs() / 20);
            let channel = |v: i32| v.clamp(0, 255) as u8;
            let colour = [channel(85 + h), channel(223 - h.abs()), channel(179 - h)];
            blend(
                image.get_pixel_mut(x + dx as u32, y + dy as u32),
                &colour,
                165,
            );
        }
    }
}

fn blend(pixel: &mut Rgba<u8>, colour: &[u8; 3], weight: u16) {
    if pixel[3] == 0 {
        *pixel = DARK;
    }
    for channel in 0..3 {
        pixel[channel] = ((u16::from(pixel[channel]) * (255 - weight)
            + u16::from(colour[channel]) * weight)
            / 255) as u8;
    }
}

fn tint(image: &mut RgbaImage, x: u32, y: u32, colour: &[u8; 3], weight: u16) {
    for dy in 0..CELL_PIXELS {
        for dx in 0..CELL_PIXELS {
            blend(image.get_pixel_mut(x + dx, y + dy), colour, weight);
        }
    }
}

fn border(image: &mut RgbaImage, x: u32, y: u32, colour: Rgba<u8>) {
    for i in 0..CELL_PIXELS {
        for j in [0, 1, CELL_PIXELS - 2, CELL_PIXELS - 1] {
            image.put_pixel(x + i, y + j, colour);
            image.put_pixel(x + j, y + i, colour);
        }
    }
}

fn marker(image: &mut RgbaImage, [x, y]: [i32; 2], direction: Option<[i32; 2]>) {
    let mut dot = |dx: i32, dy: i32, colour| {
        if let Some(pixel) = image.get_pixel_mut_checked((x + dx) as u32, (y + dy) as u32) {
            *pixel = colour;
        }
    };
    for dy in -6..=6 {
        for dx in -6..=6 {
            let distance = dx * dx + dy * dy;
            if distance <= 36 {
                dot(dx, dy, if distance <= 16 { CYAN } else { DARK });
            }
        }
    }
    if let Some([dx, dy]) = direction {
        for step in 0..=8 {
            let unit = |v| (v as f32 * step as f32 / 65536.0).round() as i32;
            dot(unit(dx), unit(dy), Rgba([255, 255, 255, 255]));
        }
    }
}
