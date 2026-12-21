//! Selected card details, mode controls, previews and edit actions.
#[cfg(not(target_arch = "wasm32"))]
use super::edits;
use super::{Card, Effects, Mode};
#[cfg(not(target_arch = "wasm32"))]
use crate::Studio;
use crate::{Tab, media::comparison, storage, ui::*};
use rune::{Color, El, Pixels, col, row};

impl Effects {
    #[cfg(not(target_arch = "wasm32"))]
    fn edit(s: &mut Studio, editor: Option<&str>) {
        let e = &s.effects;
        let Some(art) = e.current().and_then(|c| c.art.get(e.variant)) else {
            return;
        };
        let result = if let Some(editor) = editor {
            edits::launch(editor, art, e.inventory)
        } else {
            let Some(file) = rfd::FileDialog::new()
                .add_filter("RGBA PNG", &["png"])
                .pick_file()
            else {
                return;
            };
            edits::import(&file, art, e.inventory)
        };
        match result {
            Ok(()) => {
                s.effects.show(Mode::Edited);
                s.notice("Working copy ready. Select Edit again to refresh after saving.");
            }
            Err(err) => s.error(err),
        }
    }

    fn modes(&self, card: &Card) -> El {
        let mut bar = toolbar();
        if self.live.has(card) {
            bar = bar.child(button(
                "effects.live",
                "Live",
                self.mode == Mode::Live,
                |s| s.effects.follow_frame(Mode::Live),
            ));
        }
        if card.clip.is_some() {
            bar = bar.child(button(
                "effects.clip",
                "Video",
                self.mode == Mode::Video,
                |s| s.effects.follow_frame(Mode::Video),
            ));
        }
        if card.capture.is_some() {
            bar = bar.child(button(
                "effects.capture",
                if self.inventory {
                    "Legacy"
                } else {
                    "Game capture"
                },
                self.mode == Mode::Capture,
                |s| s.effects.show(Mode::Capture),
            ));
        }
        if card.faithful.is_some() {
            bar = bar.child(button(
                "effects.faithful",
                "Faithful",
                self.mode == Mode::Faithful,
                |s| s.effects.show(Mode::Faithful),
            ));
        }
        if card.cutout.is_some() {
            bar = bar.child(button(
                "effects.cutout",
                "Cutout",
                self.mode == Mode::Cutout,
                |s| s.effects.show(Mode::Cutout),
            ));
        }
        if let Some(art) = card.art.get(self.variant) {
            if let Some(pair) = art.pair {
                for (idx, title) in [(pair.raw, "Raw"), (pair.draw, "Draw")] {
                    bar = bar.child(button(
                        format!("effects.{title}"),
                        title,
                        self.mode == Mode::Source && !self.compare && self.variant == idx,
                        move |s| s.effects.select_sheet(idx, false),
                    ));
                }
                bar = bar.child(button(
                    "effects.pair",
                    "Raw + draw",
                    self.mode == Mode::Source && self.compare,
                    move |s| s.effects.select_sheet(pair.draw, true),
                ));
                if self.mode == Mode::Source && pair.bounds.is_some() {
                    bar = bar.child(button(
                        "effects.fit",
                        "Fit draw",
                        self.mode == Mode::Source && self.fit_draw,
                        |s| {
                            s.effects.fit_draw = !s.effects.fit_draw;
                            s.effects.show(Mode::Source);
                        },
                    ));
                }
            } else {
                bar = bar.child(button(
                    "effects.source",
                    if self.inventory { "RGBA" } else { "Source" },
                    self.mode == Mode::Source,
                    |s| s.effects.show(Mode::Source),
                ));
            }
            if storage::is_file(&art.edit) {
                bar = bar.child(button(
                    "effects.edited",
                    "Edit",
                    self.mode == Mode::Edited,
                    |s| s.effects.show(Mode::Edited),
                ));
            }
            if card.art.len() > 1 {
                let options = card
                    .art
                    .iter()
                    .enumerate()
                    .map(|(i, a)| (i.to_string(), a.label.clone()))
                    .collect();
                bar = bar.child(
                    select("effects.variant", &art.label, options, |s, v| {
                        s.effects.fit_draw = false;
                        s.effects.select_sheet(v.parse().unwrap_or_default(), false);
                    })
                    .w(if art.pair.is_some() { 164. } else { 249. }),
                );
            }
        }
        bar = bar.child(col().grow(1.));
        if self.inventory && self.reference.is_some() {
            bar = bar.child(button("effects.compare", "Pair", self.compare, |s| {
                s.effects.compare = !s.effects.compare;
            }));
        }
        if self.inventory {
            for (size, caption) in [(0, "Fit"), (32, "32 px"), (8, "8 px")] {
                bar = bar.child(button(
                    format!("effects.size.{size}"),
                    caption,
                    self.size == size,
                    move |s| s.effects.size = size,
                ));
            }
        }
        bar
    }

    pub(super) fn image(&self, preview: Option<&Result<Pixels, String>>) -> El {
        match preview {
            Some(Ok(p)) if self.inventory && self.size > 0 => {
                picture(p).size(self.size as f32, self.size as f32)
            }
            Some(Ok(p)) => picture(p).w_full().h_full().min_h(0.).min_w(0.),
            Some(Err(message)) => txt(message, 13., DANGER).wrap_anywhere(),
            None => col()
                .gap(8.)
                .items_center()
                .child(txt("No image available", 17., TEXT))
                .child(txt(
                    "No recorded cast or dedicated texture sheet for this entry.",
                    13.,
                    MUTED,
                )),
        }
    }

    pub(super) fn details(&self, card: &Card) -> El {
        let video = matches!(self.mode, Mode::Live | Mode::Video);
        let detail = txt(format!("{}   ·   {}", card.family, card.detail), 13., MUTED);
        let mut title = row()
            .items_center()
            .gap(12.)
            .child(txt(&card.name, 23., TEXT))
            .child(txt(&card.code, 15., GOLD));
        let mut pane = panel().grow(1.).min_w(0.).h_full().padding(12.).gap(6.);
        if video {
            title = title.child(detail.min_w(0.).grow(1.).truncate_fade());
            pane = pane.child(title);
        } else {
            pane = pane.child(title).child(detail.wrap_anywhere());
        }
        pane = pane.child(self.modes(card));
        let stage = col()
            .grow(1.)
            .min_h(0.)
            .w_full()
            .center()
            .radius(7.)
            .fill(Color::srgb(BG));
        let art = card.art.get(self.variant);
        let mut caption = toolbar();
        let visible = match self.mode {
            Mode::Live => return pane.child(self.live.view(&self.canvas)),
            Mode::Textures => return self.draw_view(card, pane, stage),
            Mode::Faithful => card
                .faithful
                .as_ref()
                .map(|p| (p, "Faithful · 4× original sprite")),
            Mode::Cutout => card
                .cutout
                .as_ref()
                .map(|p| (p, "Experimental redraw · game cutout")),
            Mode::Video => card.clip.as_ref().map(|clip| {
                (
                    &clip.original,
                    card.capture
                        .as_ref()
                        .map_or("Recorded cast", |(_, title)| title.as_str()),
                )
            }),
            Mode::Capture => card.capture.as_ref().map(|(p, title)| (p, title.as_str())),
            Mode::Source => art.map(|a| (&a.source, a.label.as_str())),
            Mode::Edited => art.map(|a| (&a.edit, "Working copy")),
        };
        pane = if self.player.active() {
            pane.child(self.player.review(
                |s| &mut s.effects.player,
                "effects.canvas",
                &self.canvas,
                |s| &mut s.effects.canvas,
            ))
        } else {
            let mut visual = self.image(self.preview.as_ref());
            if self.compare
                && let Some(base) = &self.reference
                && let Some((_, label)) = visible
            {
                let (baseline, treatment) = if self.inventory {
                    ("Legacy 1×", label)
                } else {
                    ("Raw CLUT", "Recorded draw regions")
                };
                visual = comparison(self.image(Some(base)), visual, baseline, treatment);
            }
            pane.child(stage.child(visual))
        };
        if let Some((path, title)) = visible {
            let path = path.clone();
            caption = caption
                .child(txt(title, 13., ACCENT).grow(1.).min_w(0.).truncate_fade())
                .child(button(
                    "effects.open",
                    if self.mode == Mode::Video {
                        "Open Legacy"
                    } else {
                        "Open PNG"
                    },
                    false,
                    move |s| s.open(&path),
                ));
        }
        if let Some(master) = &card.master {
            let path = master.clone();
            caption = caption.child(button("effects.svg", "SVG sheet", false, move |s| {
                s.open(&path)
            }));
        }
        if matches!(self.mode, Mode::Source | Mode::Edited)
            && let Some(bank) = art.and_then(|a| a.palette)
        {
            caption = caption.child(self.draws.palette_button(card, bank, None));
        }
        if self.mode == Mode::Video
            && let Some(path) = card.clip.as_ref().and_then(|clip| clip.revamp.clone())
        {
            caption = caption.child(button("effects.revamp", "Open Revamp", false, move |s| {
                s.open(&path);
            }));
        }
        if video {
            return pane.child(caption);
        }
        if let Some(art) = art {
            let mut tools = toolbar().child(txt(
                if self.inventory {
                    "Edit redraw"
                } else {
                    "Edit copy"
                },
                13.,
                MUTED,
            ));
            #[cfg(not(target_arch = "wasm32"))]
            for editor in ["Krita", "Aseprite"] {
                let app = editor.to_lowercase();
                tools = tools.child(button(format!("effects.{app}"), editor, false, move |s| {
                    Self::edit(s, Some(&app))
                }));
            }
            #[cfg(target_arch = "wasm32")]
            {
                let artwork = art.clone();
                let png = if storage::is_file(&art.edit) {
                    art.edit.clone()
                } else {
                    art.source.clone()
                };
                tools = tools
                    .child(button("effects.import", "Import PNG", false, move |s| {
                        let e = &mut s.effects;
                        e.edit_note.clear();
                        let original = artwork.source.clone();
                        let item = e.inventory;
                        let job = crate::web::Job::spawn(async move {
                            let path = crate::web::choose(".png").await?;
                            if !item {
                                crate::web::get(&original).await?;
                            }
                            Ok(path)
                        });
                        e.importing = Some((job, artwork.clone(), item));
                    }))
                    .child(button("effects.export", "Download PNG", false, move |s| {
                        let path = png.clone();
                        s.effects.download = Some(crate::web::Job::spawn(async move {
                            let name = path.file_name().unwrap_or_default().to_string_lossy();
                            let bytes = crate::web::get(&path).await?;
                            crate::web::download(&name, &bytes)
                        }));
                    }));
            }
            #[cfg(not(target_arch = "wasm32"))]
            if storage::exists(&art.edit) {
                let folder = art.edit.parent().unwrap().to_owned();
                tools = tools.child(button("effects.folder", "Edit folder", false, move |s| {
                    s.open(&folder)
                }));
            } else {
                tools = tools.child(button("effects.import", "Import PNG", false, |s| {
                    Self::edit(s, None)
                }));
            }
            let source = if self.inventory {
                visible.map_or_else(|| art.source.clone(), |(p, _)| p.clone())
            } else if self.mode == Mode::Edited {
                art.edit.clone()
            } else {
                art.source.clone()
            };
            tools = tools.child(col().grow(1.)).child(button(
                "effects.workflow",
                "Workflows",
                false,
                move |s| {
                    s.workflows.set_input(source.clone());
                    s.switch(Tab::Workflows);
                },
            ));
            pane = pane.child(caption).child(tools);
            let note = if self.inventory {
                "Local 32 × 32 edits apply only to the experimental redraw pack. Legacy and Faithful stay unchanged."
            } else {
                "Edit the selected source sheet. Spell edits stay in the project for inspection."
            };
            #[cfg(target_arch = "wasm32")]
            let note = if self.edit_note.is_empty() {
                note
            } else {
                self.edit_note.as_str()
            };
            pane = pane.child(txt(note, 12., MUTED));
        } else {
            pane = pane.child(caption);
        }
        pane
    }
}
