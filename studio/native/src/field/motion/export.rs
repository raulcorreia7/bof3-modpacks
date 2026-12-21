//! Indexed atlas and Aseprite timing share a single layout for export and import.
use super::{Clip, Motion, Player, Selection};
use bof3_formats::sprite::ticks_of;
use psx_formats::gfx::png;
use serde_json::{Value, json};

struct Atlas {
    columns: usize,
    w: usize,
    h: usize,
}

impl Atlas {
    fn new(clip: &Clip) -> Self {
        Self {
            columns: (clip.steps.len() - 1).isqrt() + 1,
            w: clip.bounds.width(),
            h: clip.bounds.height(),
        }
    }

    fn tile(&self, index: usize) -> (usize, usize) {
        (index % self.columns * self.w, index / self.columns * self.h)
    }

    fn size(&self, count: usize) -> (usize, usize) {
        (self.columns * self.w, count.div_ceil(self.columns) * self.h)
    }

    fn png(&self, clip: &Clip) -> Result<Vec<u8>, String> {
        let (width, height) = self.size(clip.steps.len());
        let clear = clip
            .colors
            .iter()
            .position(|color| color[3] == 0)
            .ok_or("Missing transparency.")?;
        let mut pixels = vec![clear as u8; width * height];
        for (index, indices) in clip.indices.iter().enumerate() {
            let (x, y) = self.tile(index);
            for (row, line) in indices.chunks_exact(self.w).enumerate() {
                let start = (y + row) * width + x;
                pixels[start..start + self.w].copy_from_slice(line);
            }
        }
        Ok(png::indexed_png(
            width as u32,
            height as u32,
            8,
            &clip.colors,
            &pixels,
        ))
    }
}

impl Motion {
    pub(super) fn metadata(&self, id: usize, selected: Selection, player: &Player) -> Value {
        let name = self.name(id, selected.scene);
        let tag = &player.tag;
        let clip = &player.clip;
        let layout = Atlas::new(clip);
        let (w, h) = (layout.w, layout.h);
        let (width, height) = layout.size(clip.steps.len());
        let mut frames = Vec::with_capacity(clip.steps.len());
        for index in 0..clip.steps.len() {
            let (x, y) = layout.tile(index);
            frames.push(json!({
                "filename": format!("{name}-{index:03}.png"),
                "frame":{"x":x,"y":y,"w":w,"h":h},
                "rotated":false, "trimmed":false,
                "spriteSourceSize":{"x":0,"y":0,"w":w,"h":h},
                "sourceSize":{"w":w,"h":h},
                "duration":clip.duration(index)
            }));
        }
        let bounds = clip.bounds;
        json!({
            "frames":frames,
            "meta":{
                "app":"BOF3 Studio","image":format!("{name}.png"),"format":"I8",
                "size":{"w":width,"h":height},"scale":"1",
                "frameTags":[{"name":tag.name,"from":tag.from,"to":tag.to,"direction":"forward","loopFrom":clip.loop_from}],
                "bof3":{
                    "area":id,"scene":selected.scene,"record":selected.record,"clip":self.index,
                    "recordSha256":clip.record_sha256,
                    "mirror":self.preview.mirror,"vramColors":self.preview.vram,"spill":clip.spill,
                    "origin":[-bounds.left,-bounds.top],"outside":clip.outside,"unresolved":clip.uncolored,
                    "animations":[{
                        "steps":clip.positions,
                        "loop_to":clip.positions[clip.loop_from],
                        "poses":clip.steps.iter().map(|s|s.frame).collect::<Vec<_>>(),
                        "ticks":clip.steps.iter().map(|s|ticks_of(s.delay)).collect::<Vec<_>>()
                    }]
                }
            }
        })
    }

    pub(super) fn bundle(
        &self,
        id: usize,
        selected: Selection,
        player: &Player,
    ) -> Result<(String, Vec<u8>), String> {
        let metadata = self.metadata(id, selected, player);
        let json = serde_json::to_vec_pretty(&metadata).map_err(|e| e.to_string())?;
        let png = Atlas::new(&player.clip).png(&player.clip)?;
        crate::sprites::bundle(&self.name(id, selected.scene), &png, &json)
    }
}
