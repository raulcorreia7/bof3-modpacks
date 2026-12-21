//! Composite against one scene palette, preserving transparent sprite cells.
use super::{Bounds, Preview, SpriteSizes, Stage};
use bof3_emi::replay::{Rect, WriteType, Writer};
use bof3_formats::sprite::{Composite, Frame, compose};

pub(super) struct Painter<'a> {
    stage: &'a Stage,
    sizes: &'a SpriteSizes,
    bounds: Bounds,
    preview: Preview,
    palette: [bool; 256],
    pub words: [u16; 256],
    masked: Option<Stage>,
    pub spill: usize,
}

impl<'a> Painter<'a> {
    pub fn new(stage: &'a Stage, sizes: &'a SpriteSizes, bounds: Bounds, preview: Preview) -> Self {
        let clut = stage.placement.clut();
        let (x, y) = (usize::from(clut.x), usize::from(clut.y));
        let palette =
            std::array::from_fn(|i| stage.vram.write_type(x + i, y) == Some(WriteType::Palette));
        let words = std::array::from_fn(|i| {
            if palette[i] || preview.vram {
                stage.vram.word(x + i, y)
            } else {
                0
            }
        });
        Self {
            stage,
            sizes,
            bounds,
            preview,
            palette,
            words,
            masked: None,
            spill: 0,
        }
    }

    pub fn draw(&mut self, pose: &Frame) -> Composite {
        let image = compose(
            self.stage,
            pose,
            self.sizes,
            self.preview.mirror,
            self.bounds,
        );
        let off = image
            .pixels
            .iter()
            .flatten()
            .filter(|p| p.texel.word != 0 && !self.palette[usize::from(p.texel.index)])
            .count();
        self.spill += off;
        if off == 0 || self.preview.vram {
            return image;
        }
        // Nine retail clips reach into terrain uploads past their palette.
        // Clear these entries before drawing so earlier sprite cells still show.
        let stage = self.masked.get_or_insert_with(|| {
            let mut stage = self.stage.clone();
            let clut = stage.placement.clut();
            stage.vram.load_image(
                Rect {
                    x: usize::from(clut.x),
                    y: usize::from(clut.y),
                    width: 256,
                    height: 1,
                },
                &self.words,
                Writer::Named("Scene CLUT".into()),
            );
            stage
        });
        compose(stage, pose, self.sizes, self.preview.mirror, self.bounds)
    }
}
