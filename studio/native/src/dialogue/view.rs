use super::{
    Dialogue, Document, FILTERS, Id, PAGE,
    document::{parts, preview},
};
#[cfg(not(target_arch = "wasm32"))]
use crate::Tab;
use crate::ui::*;
use rune::{Color, El, ScrollSpec, col, row, spacer};

fn scroll(key: String) -> El {
    col()
        .key(key)
        .gap(7.)
        .min_h(0.)
        .grow(1.)
        .w_full()
        .scroll(ScrollSpec::default())
}

impl Dialogue {
    pub fn view(&self) -> El {
        let Some(doc) = &self.doc else {
            return panel()
                .key("dialogue.loading")
                .grow(1.)
                .h_full()
                .center()
                .gap(12.)
                .child(txt("Dialogue index", 20., TEXT))
                .child(txt(&self.message, 13., MUTED))
                .child(txt(
                    "Generate dialogue/index.json from the prepared message banks.",
                    13.,
                    MUTED,
                ))
                .child(button("dialogue.reload", "Reload index", false, |s| {
                    s.dialogue.load(&s.project)
                }));
        };
        if self.task.is_some() {
            let busy = panel()
                .key("dialogue.busy")
                .grow(1.)
                .h_full()
                .center()
                .child(txt(&self.message, 16., ACCENT));
            #[cfg(target_arch = "wasm32")]
            let busy = busy
                .gap(12.)
                .child(button("dialogue.cancel", "Cancel", false, |s| {
                    s.dialogue.task = None;
                    s.dialogue.message.clear();
                }));
            return busy;
        }
        let actions = toolbar()
            .child(button("dialogue.new", "New", false, |s| {
                if s.dialogue.dirty() {
                    s.error("Save your edits or undo them before starting a new project.");
                } else if let Some(doc) = &mut s.dialogue.doc {
                    doc.clear();
                    s.dialogue.filter = 0;
                    s.dialogue.area = None;
                    s.dialogue.query.clear();
                    s.dialogue.changed();
                    s.dialogue.filter();
                }
            }))
            .child(button("dialogue.open", "Open JSON", false, |s| {
                if let Err(e) = s.dialogue.open() {
                    s.error(e);
                }
            }))
            .child(button("dialogue.save", "Save JSON…", false, |s| {
                if let Err(e) = s.dialogue.save() {
                    s.error(e);
                }
            }))
            .child(button("dialogue.undo", "Undo", false, |s| {
                s.dialogue.step(false)
            }))
            .child(button("dialogue.redo", "Redo", false, |s| {
                s.dialogue.step(true)
            }))
            .child(txt(format!("{} changed", doc.edits.len()), 13., ACCENT))
            .child(spacer());
        #[cfg(target_arch = "wasm32")]
        let actions = actions.child(button(
            "dialogue.validate",
            "Validate locally",
            false,
            |s| s.dialogue.check(),
        ));
        #[cfg(not(target_arch = "wasm32"))]
        let actions = {
            let mut actions = actions;
            if let Some(path) = self.built.clone() {
                actions =
                    actions.child(button(
                        "dialogue.play",
                        "Use in Play",
                        false,
                        move |s| match s.play.set_dialogue_disc(path.clone()) {
                            Ok(()) => s.switch(Tab::Play),
                            Err(e) => s.error(e),
                        },
                    ));
            }
            actions
                .child(button("dialogue.check", "Check", false, |s| {
                    if let Err(e) = s.dialogue.run(&s.project, false) {
                        s.error(e);
                    }
                }))
                .child(primary("dialogue.build", "Build disc…", |s| {
                    if let Err(e) = s.dialogue.run(&s.project, true) {
                        s.error(e);
                    }
                }))
        };
        let issue = (!doc.edits.is_empty())
            .then(|| doc.validate().err())
            .flatten();
        let fallback = if self.message.is_empty() {
            #[cfg(target_arch = "wasm32")]
            {
                "Edits stay in your browser. Save JSON and open it in desktop Dialogue to verify encoding and build a private disc."
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                "Check rebuilds edited banks. Build disc creates a private dialogue-disc folder in the chosen directory."
            }
        } else {
            &self.message
        };
        let detail = match self.selected {
            Some(key) => self.editor(doc, key),
            None => panel().grow(1.).center().child(txt(
                "No matching messages. Try another area or filter.",
                14.,
                MUTED,
            )),
        };
        col()
            .grow(1.)
            .min_h(0.)
            .min_w(0.)
            .h_full()
            .gap(10.)
            .child(actions)
            .child(
                row()
                    .gap(10.)
                    .grow(1.)
                    .min_h(0.)
                    .child(self.navigator(doc))
                    .child(detail),
            )
            .child(
                txt(
                    issue.as_deref().unwrap_or(fallback),
                    13.,
                    if issue.is_some() { DANGER } else { MUTED },
                )
                .wrap_anywhere(),
            )
    }

    fn navigator(&self, doc: &Document) -> El {
        let caption = self
            .area
            .map_or_else(|| "All areas".into(), |a| format!("Area {a:03}"));
        let mut areas = vec![("".into(), "All areas".into())];
        areas.extend(
            doc.banks
                .keys()
                .map(|a| (a.to_string(), format!("Area {a:03}"))),
        );
        let filters = toolbar()
            .child(
                select("dialogue.area", caption, areas, |s, id| {
                    s.dialogue.area = id.parse().ok();
                    s.dialogue.filter();
                })
                .grow(1.),
            )
            .child(
                select(
                    "dialogue.filter",
                    FILTERS[self.filter],
                    FILTERS
                        .iter()
                        .enumerate()
                        .map(|(i, f)| (i.to_string(), f.to_string()))
                        .collect(),
                    |s, id| {
                        s.dialogue.filter = id.parse().unwrap_or_default();
                        s.dialogue.filter();
                    },
                )
                .grow(1.),
            );
        let search = search(
            "dialogue.query",
            &self.query,
            "Find text, commands or #slot",
            |s, q| {
                s.dialogue.query = q;
                s.dialogue.filter();
            },
        )
        .w_full();
        let mut list = scroll(format!("dialogue.rows.{}", self.offset));
        for &key @ (area, slot) in self.matches.iter().skip(self.offset).take(PAGE) {
            let item = &doc.rows[&key];
            let mut label = format!("Area {area:03}    #{slot}");
            if item.slots.len() > 1 {
                label.push_str("   Shared");
            }
            if doc.edits.contains_key(&key) {
                label.push_str("   Edited");
            } else if !item.editable {
                label.push_str("   Locked");
            }
            let active = self.selected == Some(key);
            let line = preview(doc.text(key)).replace('\n', " ");
            list = list.child(
                col()
                    .key(format!("dialogue.row.{area}.{slot}"))
                    .role("button")
                    .label(&label)
                    .focusable(true)
                    .w_full()
                    .h(46.)
                    .px(9.)
                    .gap(2.)
                    .justify_center()
                    .radius(5.)
                    .fill(Color::srgb(if active { crate::ui::TINT } else { RAISED }))
                    .hover_fill(Color::srgb(BORDER))
                    .on_press(move |s: &mut crate::Studio| s.dialogue.selected = Some(key))
                    .child(txt(label, 12., if active { ACCENT } else { MUTED }))
                    .child(
                        txt(
                            if line.trim().is_empty() {
                                &item.text
                            } else {
                                &line
                            },
                            13.,
                            TEXT,
                        )
                        .w_full()
                        .truncate_fade(),
                    ),
            );
        }
        let n = self.matches.len();
        let range = if n == 0 {
            "0 matches".into()
        } else {
            format!("{}–{} of {n}", self.offset + 1, (self.offset + PAGE).min(n))
        };
        let footer = toolbar()
            .child(button("dialogue.prev", "Prev", false, |s| {
                s.dialogue.offset = s.dialogue.offset.saturating_sub(PAGE)
            }))
            .child(spacer())
            .child(txt(range, 12., MUTED))
            .child(spacer())
            .child(button("dialogue.next", "Next", false, |s| {
                if s.dialogue.offset + PAGE < s.dialogue.matches.len() {
                    s.dialogue.offset += PAGE;
                }
            }));
        panel()
            .w(310.)
            .h_full()
            .padding(10.)
            .gap(8.)
            .child(filters)
            .child(search)
            .child(list)
            .child(footer)
    }

    fn editor(&self, doc: &Document, key: Id) -> El {
        let (area, slot) = key;
        let item = &doc.rows[&key];
        let (used, limit) = doc.budget(area);
        let free = limit - used;
        let status = if free < 0 {
            format!("{} over", -free)
        } else {
            format!("{free} free")
        };
        let mut header = toolbar()
            .child(txt(format!("Area {area:03}    #{slot}"), 17., TEXT))
            .child(txt(
                format!("{used} / {limit} bytes · {status}"),
                13.,
                if free < 0 { DANGER } else { MUTED },
            ))
            .child(spacer());
        if doc.edits.contains_key(&key) {
            header = header.child(button("dialogue.revert", "Restore", false, move |s| {
                if let Some(doc) = &mut s.dialogue.doc {
                    doc.edit(key, doc.rows[&key].text.clone());
                }
                s.dialogue.changed();
            }));
        }
        let mut body = scroll(format!("dialogue.editor.{area}.{slot}"));
        if item.slots.len() > 1 {
            body = body.child(
                txt(
                    format!(
                        "Shared · all slots change together. Export uses #{slot}. Slots {:?}",
                        item.slots
                    ),
                    13.,
                    GOLD,
                )
                .wrap_anywhere(),
            );
        }
        let text = doc.text(key);
        if item.editable {
            body = body.child(txt("Edit the text between locked commands", 13., MUTED));
            let original = parts(&item.text);
            for (index, chunk) in parts(text).into_iter().enumerate() {
                if index % 2 == 1 {
                    body = body.child(txt(chunk, 12., ACCENT).wrap_anywhere());
                } else if !chunk.is_empty() || !original[index].is_empty() {
                    body = body.child(
                        search(
                            format!("dialogue.line.{area}.{slot}.{index}"),
                            chunk,
                            "Text",
                            move |s, value| {
                                if value.contains(['{', '}', '\r', '\n']) {
                                    s.error("Enter one line without commands.");
                                    return;
                                }
                                if let Some(doc) = &mut s.dialogue.doc {
                                    let mut chunks = parts(doc.text(key));
                                    chunks[index] = &value;
                                    doc.edit(key, chunks.concat());
                                    s.dialogue.changed();
                                }
                            },
                        )
                        .w_full(),
                    );
                }
            }
        } else {
            body = body
                .child(txt(
                    "Read-only · raw bytes, commands or nonstandard ending",
                    13.,
                    GOLD,
                ))
                .child(txt(text, 13., MUTED).wrap_anywhere());
        }
        let mut proof = col()
            .gap(6.)
            .padding(10.)
            .radius(6.)
            .w_full()
            .fill(Color::srgb(BG))
            .child(txt(
                "Preview · approximate line breaks and substitutions",
                12.,
                MUTED,
            ))
            .child(txt(preview(text), 15., TEXT).wrap_anywhere());
        if text != item.text {
            proof = proof
                .child(txt("Original", 12., MUTED))
                .child(txt(preview(&item.text), 14., MUTED).wrap_anywhere());
        }
        panel()
            .grow(1.)
            .min_w(0.)
            .h_full()
            .padding(14.)
            .gap(10.)
            .child(header)
            .child(body.child(proof))
    }
}
