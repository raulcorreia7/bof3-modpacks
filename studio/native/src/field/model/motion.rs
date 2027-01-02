//! Replay a scene record against the same VRAM the field editor uses for terrain.
#[path = "motion_render.rs"]
mod render;

use super::{Archive, Area, SceneRecord};

use bof3_formats::{
    clut::color_rgba,
    formation,
    script::{ScriptSection, ScriptTable, program::StepAt},
    sprite::{
        Animation, Bounds, Playback, Player, SpriteSizes, Stage, Step, animation_bounds,
        duration_ms, ticks_of,
    },
};
use rune::Pixels;
use sha2::{Digest, Sha256};
use std::sync::Arc;

use crate::archive::{SCRIPTS, check_step};

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Bank {
    pub(super) slot: usize,
    sizes: SpriteSizes,
    pub(super) table: ScriptTable,
}

impl Bank {
    pub(super) fn read(archive: &Archive, exe: &[u8]) -> Result<Self, String> {
        let slot = archive.slot_at(SCRIPTS)?;
        let bytes = archive.decoded(slot)?;
        Ok(Self {
            slot,
            sizes: SpriteSizes::from_executable(exe).map_err(|e| e.to_string())?,
            table: ScriptTable::decode(bytes).map_err(|e| e.to_string())?,
        })
    }

    pub(super) fn set_step(&mut self, at: StepAt, step: Step) -> Result<(), String> {
        let bytes = self
            .table
            .sections
            .get_mut(at.section)
            .and_then(|section| section.records.get_mut(at.record))
            .ok_or("Missing animation record.")?;
        let (mut animation, _) = Animation::decode(bytes).map_err(|e| e.to_string())?;
        let current = animation
            .steps
            .get_mut(at.step)
            .ok_or("Missing animation step.")?;
        check_step(*current, step, animation.frames.len())?;
        *current = step;
        let edited = animation.encode();
        bytes[..edited.len()].copy_from_slice(&edited);
        Ok(())
    }

    fn section(&self, scene: SceneRecord) -> Result<&ScriptSection, String> {
        self.table
            .section(usize::from(scene.script_section))
            .ok_or_else(|| format!("Missing script section {}.", scene.script_section))
    }
}

#[derive(Clone, Copy, Default)]
pub(in crate::field) struct Preview {
    pub mirror: bool,
    pub vram: bool,
}

pub(in crate::field) struct Clip {
    pub bounds: Bounds,
    pub frames: Vec<Pixels>,
    pub indices: Vec<Arc<[u8]>>,
    pub colors: [[u8; 4]; 256],
    pub steps: Vec<Step>,
    pub ends: Vec<u32>,
    pub positions: Vec<usize>,
    pub pose_count: usize,
    pub record_sha256: String,
    pub loop_from: usize,
    pub outside: usize,
    pub uncolored: usize,
    pub spill: usize,
}

impl Clip {
    pub fn duration(&self, index: usize) -> u32 {
        duration_ms(self.steps[index].delay)
    }
}

// Script_Seek stages the first step. Script_AnimStepLoop follows one jump
// before staging, including a jump to itself. Resolve just one cycle.
fn timeline(animation: &Animation) -> Result<(Vec<usize>, usize), String> {
    let mut seen = vec![None; animation.steps.len()];
    let mut steps = Vec::new();
    let mut player = Player::start(animation);
    loop {
        let index = player.step();
        let entry = seen.get_mut(index).ok_or("Missing animation step.")?;
        if let Some(first) = *entry {
            return Ok((steps, first));
        }
        *entry = Some(steps.len());
        let step = animation.steps[index];
        steps.push(index);
        for _ in 0..ticks_of(step.delay) {
            player.tick(animation, Playback::Loop);
        }
    }
}

// Script_AnimStageStep uses a word offset into the table. Six retail clips
// read past the declared offsets and select a zero-cell list within the record.
fn empty_list(bytes: &[u8], frame: u8) -> bool {
    let table = 2 + 2 * usize::from(bytes[1]);
    let word = table + 2 * usize::from(frame);
    let Some(offset) = bytes.get(word..word + 2) else {
        return false;
    };
    let at = table + usize::from(u16::from_le_bytes([offset[0], offset[1]]));
    bytes.get(at) == Some(&0)
}

// Reset returns to the imported draft. Compare and Pin always read the disc.
pub(super) struct Reference {
    scenes: Vec<SceneRecord>,
    bank: Result<Arc<Bank>, String>,
    stage: Option<Stage>,
}

impl Reference {
    pub(super) fn from_disc(disc: &super::Contents) -> Self {
        Self {
            scenes: disc.scenes.clone(),
            bank: disc.bank.clone(),
            stage: None,
        }
    }

    fn scene(&self, index: usize) -> Result<SceneRecord, String> {
        self.scenes
            .get(index)
            .copied()
            .ok_or_else(|| "Missing source scene.".into())
    }
}

impl Area {
    pub(in crate::field) fn replace_draft(&mut self, draft: Area, changes: &[(usize, Vec<u8>)]) {
        let old = std::mem::replace(self, draft);
        self.reference = old.reference;
        // Only retain a second VRAM image if the import can affect an upload
        // or a palette. Ordinary field data and script edits share one image.
        let slots = &self.slots;
        let data = [
            slots.map,
            slots.scenes,
            slots.battle,
            slots.encounters,
            slots.program,
        ];
        let script = self.reference.bank.as_ref().ok().map(|b| b.slot);
        if changes
            .iter()
            .any(|(i, _)| Some(*i) != script && !data.contains(i))
        {
            self.reference.stage.get_or_insert(old.stage);
        } else {
            self.reference.stage = None;
        }
    }

    pub(in crate::field) fn scripts(&self, scene: SceneRecord) -> Result<&ScriptSection, String> {
        self.bank.as_ref().map_err(Clone::clone)?.section(scene)
    }

    pub(in crate::field) fn original_clip(
        &self,
        scene: usize,
        record: usize,
    ) -> Result<&[u8], String> {
        self.reference
            .bank
            .as_ref()
            .map_err(Clone::clone)?
            .section(self.reference.scene(scene)?)?
            .records
            .get(record)
            .map(Vec::as_slice)
            .ok_or_else(|| "Missing original clip.".into())
    }

    pub(in crate::field) fn source_motion(
        &mut self,
        scene: usize,
        record: usize,
    ) -> Result<Clip, String> {
        let scene = self.reference.scene(scene)?;
        let bank = self.reference.bank.as_ref().map_err(Clone::clone)?;
        let stage = self.reference.stage.as_mut().unwrap_or(&mut self.stage);
        bank.motion(stage, scene, record, Preview::default())
    }

    pub(in crate::field) fn motion(
        &mut self,
        scene: SceneRecord,
        record: usize,
        preview: Preview,
    ) -> Result<Clip, String> {
        let bank = self.current.bank.as_ref().map_err(Clone::clone)?;
        bank.motion(&mut self.stage, scene, record, preview)
    }
}

impl Bank {
    fn motion(
        &self,
        stage: &mut Stage,
        scene: SceneRecord,
        record: usize,
        preview: Preview,
    ) -> Result<Clip, String> {
        let bytes = self
            .section(scene)?
            .records
            .get(record)
            .ok_or("Missing animation record.")?;
        let (anim, _) = Animation::decode(bytes).map_err(|e| e.to_string())?;
        let sizes = &self.sizes;
        let bounds = animation_bounds(&anim, sizes, preview.mirror)
            .ok_or("No sprite cells in this clip.")?;
        let (positions, loop_from) = timeline(&anim)?;
        let steps: Vec<_> = positions.iter().map(|&i| anim.steps[i]).collect();
        let (w, h) = (bounds.width(), bounds.height());
        if w == 0 || h == 0 || w * h * steps.len() > 8 * 1024 * 1024 {
            return Err(
                "Clip exceeds the 8 megapixel preview budget or has no drawable area.".into(),
            );
        }
        stage.placement = formation::placement(&scene);
        let mut painter = render::Painter::new(stage, sizes, bounds, preview);
        let colors = painter.words.map(color_rgba);
        let empty = painter
            .words
            .iter()
            .position(|&w| w == 0)
            .ok_or("Scene CLUT has no transparent entry.")? as u8;
        let mut poses = vec![None; 256];
        let mut indices = Vec::with_capacity(steps.len());
        let mut outside = 0;
        let mut uncolored = 0;
        let mut frames = Vec::with_capacity(steps.len());
        for step in &steps {
            let frame = usize::from(step.frame);
            if let Some((image, plane)) = &poses[frame] {
                frames.push(Pixels::clone(image));
                indices.push(Arc::clone(plane));
                continue;
            }
            let mut plane = vec![empty; w * h];
            if let Some(pose) = anim.frames.get(frame) {
                let image = painter.draw(pose);
                outside += image.outside;
                uncolored += image.unresolved_colours();
                for (target, pixel) in plane.iter_mut().zip(image.pixels) {
                    if let Some(pixel) = pixel
                        && pixel.texel.in_palette
                    {
                        *target = pixel.texel.index;
                    }
                }
            } else if !empty_list(bytes, step.frame) {
                return Err(format!("Frame {frame} has no supported cell list."));
            }
            let rgba = plane.iter().flat_map(|&i| colors[usize::from(i)]).collect();
            let image = Pixels::from_rgba(w as u32, h as u32, rgba);
            let plane: Arc<[u8]> = plane.into();
            poses[frame] = Some((image.clone(), plane.clone()));
            frames.push(image);
            indices.push(plane);
        }
        let ends = steps
            .iter()
            .scan(0, |ticks, s| {
                *ticks += ticks_of(s.delay);
                Some(*ticks)
            })
            .collect();
        Ok(Clip {
            ends,
            bounds,
            steps,
            positions,
            pose_count: anim.frames.len(),
            record_sha256: format!("{:x}", Sha256::digest(bytes)),
            frames,
            indices,
            colors,
            loop_from,
            outside,
            uncolored,
            spill: painter.spill,
        })
    }
}
