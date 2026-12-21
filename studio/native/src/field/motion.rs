//! Play a single area script at a time. Cache poses, not the entire cast.
mod edit;
mod export;
mod import;
mod sync;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
mod view;

use super::{
    Field, Pane,
    model::{
        Area, SceneRecord,
        motion::{Clip, Preview},
    },
};
use crate::{
    compare::{Origin, Pin, Source, adapters},
    sources::files,
    sprites::{
        data::Tag,
        playback::{Clock, Control},
    },
};
use rune::Tx;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Selection {
    scene: usize,
    record: SceneRecord,
    facing: Option<[u8; 2]>,
}

impl Selection {
    fn new(field: &Field) -> Option<Self> {
        let area = &field.loaded.as_ref()?.area;
        let (scene, facing) = match field.pane {
            Pane::Scene => (field.scene, None),
            Pane::Actor => {
                let actor = area.actor_list().get(field.actor)?;
                let id = actor.placement.scene?;
                let scene = area.scenes.iter().position(|row| row.id == id)?;
                let face = actor
                    .placement
                    .facing
                    .and_then(|i| area.facing_scripts?.get(usize::from(i)).copied());
                (scene, face)
            }
            _ => return None,
        };
        Some(Self {
            scene,
            record: *area.scenes.get(scene)?,
            facing,
        })
    }
}

struct Player {
    clip: Clip,
    tag: Tag,
    clock: Clock,
    head: sync::Playhead,
}

#[derive(Default)]
pub(super) struct Motion {
    selected: Option<Selection>,
    index: usize,
    pub(super) requested: Option<usize>,
    pub(super) expanded: bool,
    canvas: crate::canvas::Canvas,
    original: Option<Result<Clip, String>>,
    resume: Option<Clock>,
    preview: Preview,
    by_time: bool,
    player: Option<Result<Player, String>>,
}

fn label(index: usize, slots: &[u16]) -> String {
    let aliases = slots
        .iter()
        .enumerate()
        .filter(|&(_, &record)| usize::from(record) == index)
        .map(|(i, _)| i.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    format!("Clip {index:02} · Slots {aliases}")
}

impl Motion {
    pub(super) fn invalidate(&mut self) {
        if let Some(Ok(p)) = self.player.take() {
            self.resume = Some(p.clock);
        }
    }

    pub(super) fn pause(&mut self) {
        if let Some(Ok(p)) = &mut self.player {
            p.clock.deadline = None;
        }
        if let Some(clock) = &mut self.resume {
            clock.deadline = None;
        }
        self.canvas.stop_motion();
    }

    fn build(&self, area: &mut Area, selection: Selection) -> Result<Player, String> {
        let scene = selection.record;
        let clip = area.motion(scene, self.index, self.preview)?;
        let tag = Tag {
            name: label(self.index, &area.scripts(scene)?.slots),
            from: 0,
            to: clip.steps.len() - 1,
            loop_from: Some(clip.loop_from),
        };
        Ok(Player {
            head: Default::default(),
            clip,
            tag,
            clock: Clock {
                frame: 0,
                speed: 1.,
                deadline: None,
            },
        })
    }

    fn poll(&mut self, area: &mut Area, selection: Selection, tx: &mut Tx) -> bool {
        let mut changed = false;
        if self.selected != Some(selection) || self.requested.is_some() {
            let switch = self.selected.is_none_or(|old| {
                old.scene != selection.scene
                    || old.facing != selection.facing
                    || old.record.script_section != selection.record.script_section
            });
            self.selected = Some(selection);
            if switch {
                let [slot, flip] = selection.facing.unwrap_or_default();
                self.index = area
                    .scripts(selection.record)
                    .ok()
                    .and_then(|s| s.slots.get(usize::from(slot)))
                    .copied()
                    .unwrap_or_default()
                    .into();
                self.preview.mirror = flip != 0;
                self.preview.vram = false;
            }
            let requested = self.requested.take();
            if let Some(index) = requested {
                self.index = index;
                self.preview.vram = false;
            }
            if switch || requested.is_some() {
                self.resume = None;
                self.player = None;
                self.original = None;
                self.canvas.fit();
                self.canvas.stop_motion();
            } else {
                self.invalidate();
            }
        }
        if self.player.is_none() {
            let mut player = self.build(area, selection);
            if let (Ok(p), Some(clock)) = (&mut player, self.resume.take()) {
                p.clock.speed = clock.speed;
                p.control(Control::Seek(clock.frame));
                if clock.deadline.is_some() {
                    p.control(Control::Toggle);
                }
            }
            self.player = Some(player);
            changed = true;
        }
        if self.expanded && self.original.is_none() {
            self.original = Some(area.source_motion(selection.scene, self.index));
            changed = true;
        }
        if let Some(Ok(p)) = &mut self.player {
            let source = if self.expanded && self.by_time {
                self.original.as_ref().and_then(|clip| clip.as_ref().ok())
            } else {
                None
            };
            changed |= p.poll(source, tx);
        }
        changed
    }

    fn name(&self, id: usize, scene: usize) -> String {
        let flip = if self.preview.mirror { "-mirror" } else { "" };
        let raw = if self.preview.vram { "-vram" } else { "" };
        format!(
            "area{id:03}-scene{scene:02}-clip{:02}{flip}{raw}",
            self.index
        )
    }

    fn control(&mut self, command: Control) {
        if let Some(Ok(player)) = &mut self.player {
            player.control(command);
        }
    }
}

impl Field {
    pub(super) fn poll_motion(&mut self, tx: &mut Tx) -> bool {
        let Some(selection) = Selection::new(self) else {
            self.motion.pause();
            self.motion.expanded = false;
            return false;
        };
        let Some(doc) = &mut self.loaded else {
            return false;
        };
        self.motion.poll(&mut doc.area, selection, tx)
    }

    fn current_motion(&self) -> Result<(Selection, &Player), String> {
        let selection = Selection::new(self)
            .filter(|s| self.motion.requested.is_none() && Some(*s) == self.motion.selected)
            .ok_or("Choose a scene with a sprite.")?;
        let player = self
            .motion
            .player
            .as_ref()
            .ok_or("Wait for the clip to load.")?
            .as_ref()
            .map_err(Clone::clone)?;
        Ok((selection, player))
    }

    pub(super) fn pin_motion(&self) -> Result<Pin, String> {
        let doc = self.loaded.as_ref().ok_or("Open an area first.")?;
        let (selection, p) = self.current_motion()?;
        let step = p.clock.frame;
        let image = &p.clip.frames[step];
        let name = self.motion.name(doc.id, selection.scene);
        let frame = format!("{name}-{step:03}");
        let bytes = doc.area.original_clip(selection.scene, self.motion.index)?;
        let (id, version) = image.signature();
        Ok(Pin::new(
            format!("{frame}:{id}:{version}"),
            format!(
                "Area {:03} · Scene {} · Clip {} · Step {}",
                doc.id,
                selection.scene,
                self.motion.index,
                step + 1
            ),
            Origin::Archive,
            Source::Pixels(image.clone()),
        )
        .original(Source::Bytes(format!("{name}.bin"), bytes.into()))
        .modern(adapters::png(format!("{frame}.png"), image)?)
        .detail(format!(
            "Scene 0x{:04X} · {} × {} · {} ms{}{}",
            selection.record.id,
            p.clip.bounds.width(),
            p.clip.bounds.height(),
            p.clip.duration(step),
            if self.motion.preview.mirror {
                " · Flipped"
            } else {
                ""
            },
            if self.motion.preview.vram {
                " · VRAM colors"
            } else {
                ""
            }
        )))
    }

    fn save_motion(&mut self) {
        let result = self.current_motion().and_then(|(selection, p)| {
            let doc = self.loaded.as_ref().ok_or("Open an area first.")?;
            let (name, zip) = self.motion.bundle(doc.id, selection, p)?;
            files::save(&name, &zip).map(|wrote| (wrote, name))
        });
        match result {
            Ok((true, name)) => self.notice(format!("Exported {name}")),
            Ok((false, _)) => self.notice("Export canceled."),
            Err(e) => self.fail(e),
        }
    }
}
