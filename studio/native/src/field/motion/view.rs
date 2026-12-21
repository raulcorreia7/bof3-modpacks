//! Area sprite transport, comparison and editing controls.
use super::{Clip, Field, Player, Selection, label};
use crate::ui::*;
use rune::{El, col};

impl Player {
    fn transport(&self) -> El {
        if self.tag.to == self.tag.from {
            return toolbar().child(txt("Single step", 12., MUTED));
        }
        self.clock
            .transport("field.motion", &self.tag, |s, command| {
                s.field.motion.control(command)
            })
            .gap(4.)
    }
}

impl Field {
    fn clip_picker(&self, selected: Selection) -> El {
        select_lazy(
            "field.motion.clip",
            self.loaded
                .as_ref()
                .and_then(|d| d.area.scripts(selected.record).ok())
                .map_or_else(
                    || "Clips".to_string(),
                    |s| label(self.motion.index, &s.slots),
                ),
            move |s| {
                let Some(section) = s
                    .field
                    .loaded
                    .as_ref()
                    .and_then(|d| d.area.scripts(selected.record).ok())
                else {
                    return vec![];
                };
                (0..section.records.len())
                    .map(|i| (i.to_string(), label(i, &section.slots)))
                    .collect()
            },
            |s, value| s.field.motion.requested = value.parse().ok(),
        )
    }

    pub(in crate::field) fn motion_stage(&self, narrow: bool) -> Option<El> {
        if !self.motion.expanded {
            return None;
        }
        let (selection, p) = self.current_motion().ok()?;
        let source = self.motion.original.as_ref()?;
        let header = toolbar()
            .child(button("field.motion.close", "Map", false, |s| {
                s.field.motion.expanded = false;
                s.field.motion.canvas.stop_motion();
            }))
            .child(
                txt(
                    format!(
                        "Scene {} · {} · A {} · B {}",
                        selection.scene,
                        p.tag.name,
                        p.head.before + 1,
                        p.clock.frame + 1
                    ),
                    13.,
                    TEXT,
                )
                .grow(1.)
                .min_w(0.)
                .truncate(),
            );
        let header = header
            .child(
                button(
                    "field.motion.align.step",
                    "Same step",
                    !self.motion.by_time,
                    |s| {
                        s.field.motion.by_time = false;
                    },
                )
                .label("Compare the same step number on both sides"),
            )
            .child(
                button(
                    "field.motion.align.time",
                    "Same time",
                    self.motion.by_time,
                    |s| {
                        s.field.motion.by_time = true;
                    },
                )
                .label("Play both timings from the same starting instant"),
            );
        let mut stage = panel()
            .key("field.motion.stage")
            .min_w(0.)
            .h_full()
            .grow(1.)
            .padding(8.)
            .gap(5.)
            .child(header);
        match source {
            Ok(source) => {
                let step = p.clock.frame;
                let Some(before) = source.frames.get(p.head.before) else {
                    return Some(
                        stage.child(
                            txt("No matching source step. Try Same time.", 13., GOLD).wrap(),
                        ),
                    );
                };
                stage = stage.child(self.motion.canvas.view(
                    "field.motion.compare",
                    before,
                    &p.clip.frames[step],
                    |s| &mut s.field.motion.canvas,
                ));
            }
            Err(message) => stage = stage.child(txt(message, 13., GOLD).wrap()),
        }
        if narrow {
            stage = stage.child(p.transport());
        }
        Some(stage)
    }

    pub(in crate::field) fn motion_panel(&self) -> El {
        let mut body = col().w_full().gap(5.);
        let Some(selected) = Selection::new(self) else {
            return body.child(txt("No scene sprite assigned.", 12., MUTED));
        };
        let m = &self.motion;
        if m.requested.is_some() || m.selected != Some(selected) {
            return body;
        }
        let picker = self.clip_picker(selected);
        body = body.child(picker.w_full());
        let Some(player) = &m.player else { return body };
        let p = match player {
            Ok(p) => p,
            Err(e) => return body.child(txt(e, 12., GOLD).wrap().w_full()),
        };
        body = self.playback_controls(body, selected, p);
        self.clip_notes(body, selected, &p.clip)
    }

    fn playback_controls(&self, mut body: El, selected: Selection, p: &Player) -> El {
        let m = &self.motion;
        let frame = p.clock.frame;
        let clip = &p.clip;
        let inspect = |s: &mut crate::Studio| {
            let f = &mut s.field;
            f.motion.expanded = !f.motion.expanded;
            f.inspecting = false;
            f.motion.canvas.stop_motion();
        };
        let picture = picture(&clip.frames[frame])
            .w_full()
            .h(128.)
            .key("field.motion.picture")
            .label("Compare the sprite with its source")
            .role("button")
            .focusable(true)
            .cursor(rune::Cursor::Pointer)
            .on_press(inspect);
        body = body.child(picture).child(p.transport());
        let info = format!(
            "{} × {} · {} ms",
            clip.bounds.width(),
            clip.bounds.height(),
            clip.duration(frame)
        );
        body = body.child(
            toolbar()
                .gap(5.)
                .child(txt(info, 12., MUTED).grow(1.).min_w(0.).truncate())
                .child(button(
                    "field.motion.mirror",
                    "Flip",
                    m.preview.mirror,
                    |s| {
                        let m = &mut s.field.motion;
                        m.preview.mirror = !m.preview.mirror;
                        m.invalidate();
                    },
                ))
                .child(button("field.motion.save", "PNG + timing", false, |s| {
                    s.field.save_motion()
                })),
        );
        body = body
            .child(
                button(
                    "field.motion.expand",
                    if m.expanded {
                        "Return to map"
                    } else {
                        "Compare with original"
                    },
                    m.expanded,
                    inspect,
                )
                .w_full(),
            )
            .child(self.step_editor(selected, p));
        body
    }

    fn clip_notes(&self, mut body: El, selected: Selection, clip: &Clip) -> El {
        if let Some(doc) = &self.loaded {
            let section = selected.record.script_section;
            let shared = doc
                .area
                .scenes
                .iter()
                .filter(|s| s.script_section == section)
                .count();
            if shared > 1 {
                body = body.child(
                    txt(
                        format!("This clip is shared by {shared} scenes."),
                        12.,
                        GOLD,
                    )
                    .wrap(),
                );
            }
        }
        if clip.spill > 0 {
            body = body.child(
                button(
                    "field.motion.vram",
                    format!("VRAM colors · {} outside CLUT", clip.spill),
                    self.motion.preview.vram,
                    |s| {
                        let m = &mut s.field.motion;
                        m.preview.vram = !m.preview.vram;
                        m.invalidate();
                    },
                )
                .w_full(),
            );
        }
        if clip.outside + clip.uncolored > 0 {
            body = body.child(
                txt(
                    format!(
                        "{} off-sheet · {} unresolved colors",
                        clip.outside, clip.uncolored
                    ),
                    12.,
                    GOLD,
                )
                .wrap(),
            );
        }
        body
    }
}
