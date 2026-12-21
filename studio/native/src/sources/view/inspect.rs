use super::*;
use crate::sources::formats::Preview;
use std::fmt::Write as _;

impl Sources {
    pub(super) fn inspector(&self, doc: &Document, width: f32) -> El {
        let slot = doc.slot;
        let format = doc.formats[slot];
        let entry = &doc.source.entries()[slot];
        let meta = format!(
            "Entry {slot} · type {} · load {:#010X} · offset {:#X}",
            entry.file_type, entry.ram_ptr, entry.offset
        );
        let target = if doc.source.packable(slot) {
            "EMI + PK4"
        } else {
            "EMI only"
        };
        let mut info = panel()
            .grow(1.)
            .min_w(0.)
            .h_full()
            .padding(12.)
            .gap(8.)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(8.)
                    .child(txt(format.name(), 15., TEXT).min_w(0.).grow(1.).truncate())
                    .child(txt(
                        target,
                        12.,
                        if doc.source.packable(slot) {
                            ACCENT
                        } else {
                            MUTED
                        },
                    )),
            )
            .child(txt(meta, 12., MUTED).truncate());
        if let Some(edit) = &self.edit {
            return info.child(self.editor(edit));
        }
        let selector = select_lazy(
            "sources.form",
            doc.form.label(doc),
            |s| {
                let Some(doc) = s.sources.doc.as_ref() else {
                    return vec![];
                };
                doc.options
                    .iter()
                    .enumerate()
                    .map(|(i, f)| (i.to_string(), f.label(doc)))
                    .collect()
            },
            |s, v| {
                if let Ok(i) = v.parse() {
                    s.sources.display(i);
                }
            },
        )
        .grow(1.)
        .min_w(0.);
        let mut bar = toolbar();
        if width < 505. {
            info = info.child(toolbar().child(selector));
        } else {
            bar = bar.child(selector);
        }
        if self.picker.is_some() {
            return info.child(txt("Choosing a local file…", 14., ACCENT));
        }
        if doc.preview.is_ok() {
            bar = bar.child(button("sources.export", "Export", false, |s| {
                let result = s.sources.export_work();
                s.sources.result(result);
            }));
            if doc.form.writable() {
                bar = bar.child(button("sources.replace", "Replace…", false, |s| {
                    s.sources.pick(Import::Work)
                }));
                if doc.form.text() {
                    bar = bar.child(primary("sources.edit", "Edit", |s| {
                        if let Some(Ok(preview)) = s.sources.doc.as_ref().map(|d| &d.preview) {
                            s.sources.edit =
                                Some(TextEdit::new(String::from_utf8_lossy(&preview.bytes)));
                            s.sources.result(Ok(
                                "Apply to validate the text and update this entry.".into(),
                            ));
                        }
                    }));
                }
            }
        }
        if doc.draft.contains(slot) {
            bar = bar.child(button("sources.restore", "Restore", false, |s| {
                let p = &mut s.sources;
                p.hide();
                if let Some(doc) = &mut p.doc {
                    let result = doc.restore().and_then(|changed| p.applied(changed));
                    p.result(result);
                }
            }));
        }
        info = info.child(bar);
        let preview = match &doc.preview {
            Ok(preview) => preview,
            Err(error) => {
                return info
                    .child(txt(
                        format!("Could not open this representation · {error}"),
                        13.,
                        DANGER,
                    ))
                    .child(txt("Select Payload for the entry bytes.", 13., MUTED));
            }
        };
        let name = doc.form.filename(doc);
        let mut footer = row().w_full().items_center().gap(8.).child(
            txt(
                format!("{} · {}", name, size(preview.bytes.len() as u64)),
                12.,
                MUTED,
            )
            .grow(1.)
            .min_w(0.)
            .truncate(),
        );
        if let Some(cast) = self.links.cast(doc.source.path()) {
            if !cast.sheets.is_empty() {
                footer = footer.child(
                    select(
                        "sources.enemies",
                        format!("Enemies · {}", cast.sheets.len()),
                        cast.sheets.clone(),
                        |s, sheet| s.navigate(&format!("sprites?sheet={sheet}")),
                    )
                    .w(156.),
                );
            }
            if !cast.missing.is_empty() {
                let mut missing = row().w_full().gap(8.).items_center().child(
                    txt(
                        format!("Unresolved art · {}", cast.missing.join(", ")),
                        12.,
                        GOLD,
                    )
                    .grow(1.)
                    .min_w(0.)
                    .truncate(),
                );
                if !cast.same.is_empty() {
                    missing = missing.child(
                        select(
                            "sources.sameStats",
                            format!("Same stats · {}", cast.same.len()),
                            cast.same.clone(),
                            |s, sheet| s.navigate(&format!("sprites?sheet={sheet}")),
                        )
                        .w(144.),
                    );
                }
                info = info.child(missing);
            }
        }
        let switch = match doc.form {
            Form::Sheet(s, p) => Some((Form::Timing(s, p), "Timing")),
            Form::Timing(s, p) => Some((Form::Sheet(s, p), "Sheet")),
            Form::SpriteColors => doc
                .options
                .iter()
                .find(|f| matches!(f, Form::Sheet(..)))
                .map(|f| (*f, "Open sheet")),
            _ => None,
        };
        if let Some((form, label)) = switch
            && let Some(i) = doc.options.iter().position(|f| *f == form)
        {
            footer = footer.child(button("sources.companion", label, false, move |s| {
                s.sources.display(i)
            }));
        }
        if preview.companion.is_some() {
            footer = footer.child(button("sources.pair", "PNG + JSON ZIP", false, |s| {
                let p = &mut s.sources;
                let result = p.export_bundle();
                p.result(result);
            }));
        }
        info.child(self.content(preview)).child(footer)
    }

    fn content(&self, preview: &Preview) -> El {
        let mut body = col().w_full().min_h(0.).grow(1.).gap(8.);
        if let Some([before, after]) = preview.pictures() {
            let picture = if before.signature() == after.signature() {
                picture(after)
                    .w_full()
                    .grow(1.)
                    .min_h(0.)
                    .fill(Color::srgb(BG))
            } else {
                self.canvas
                    .view("sources.wipe", before, after, |s| &mut s.sources.canvas)
            };
            if let Some(motion) = &preview.motion {
                body = body.child(motion.tools()).child(picture);
                if !motion.show_sheet {
                    body = body.child(motion.controls());
                }
                if let Some(warning) = &motion.warning {
                    body = body.child(txt(warning, 12., GOLD).truncate());
                }
            } else {
                body = body.child(picture);
            }
            return body.child(txt(&preview.detail, 12., MUTED).wrap());
        }
        if !preview.lines.is_empty() {
            if preview.companion.is_some() {
                body = body.child(
                    txt(
                        "Edit frame durations in milliseconds. Values snap to game ticks.",
                        12.,
                        MUTED,
                    )
                    .wrap(),
                );
            } else if !preview.detail.is_empty() {
                body = body.child(txt(&preview.detail, 12., MUTED).wrap());
            }
            return body.child(self.text_preview(preview));
        }
        if !preview.pcm.is_empty() {
            body = body.child(
                toolbar()
                    .child(primary(
                        "sources.play",
                        if self.playing { "Stop" } else { "Play sample" },
                        |s| s.sources.play(),
                    ))
                    .child(spacer())
                    .child(self.volume.controls("sources.audio", |s, value| {
                        s.sources.volume.set_level(value);
                        s.sources.player.set_volume(value);
                    })),
            );
        }
        if !preview.detail.is_empty() {
            body = body.child(txt(&preview.detail, 13., TEXT).wrap());
        }
        body.child(binary(&preview.bytes))
    }

    fn text_preview(&self, data: &Preview) -> El {
        let rows = col()
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                data.lines.len(),
                21.,
                |s: &Studio, i| format!("sources.{}.line.{i}", s.sources.generation).into(),
                |s: &Studio, i| {
                    let Some(Ok(preview)) = s.sources.doc.as_ref().map(|d| &d.preview) else {
                        return spacer();
                    };
                    let Some(range) = preview.lines.get(i) else {
                        return spacer();
                    };
                    let line = String::from_utf8_lossy(&preview.bytes[range.clone()]);
                    row()
                        .w_full()
                        .h(21.)
                        .items_center()
                        .gap(8.)
                        .child(txt((i + 1).to_string(), 11., MUTED).w(42.))
                        .child(txt(line, 12., TEXT).min_w(0.).grow(1.).truncate())
                },
            );
        col()
            .key(format!("sources.text.{}", self.generation))
            .scroll(ScrollSpec::default())
            .fill(Color::srgb(BG))
            .padding(8.)
            .grow(1.)
            .min_h(0.)
            .w_full()
            .child(rows)
    }

    fn editor(&self, edit: &TextEdit) -> El {
        col()
            .w_full()
            .min_h(0.)
            .grow(1.)
            .gap(8.)
            .child(
                toolbar()
                    .child(txt("Text draft", 14., ACCENT).grow(1.))
                    .child(button("sources.cancel", "Cancel", false, |s| {
                        s.sources.edit = None;
                        s.sources.result(Ok(String::new()));
                    }))
                    .child(primary("sources.apply", "Apply", |s| {
                        let result = s.sources.apply_text();
                        s.sources.result(result);
                    })),
            )
            .child(document_editor(
                "sources.editor",
                "Entry work file",
                edit,
                |s| s.sources.edit.as_mut(),
            ))
    }

    pub(super) fn unpacked(&self) -> El {
        let mut content = panel().grow(1.).min_w(0.).h_full().gap(10.).padding(14.);
        let Some(i) = self.current else {
            return content.child(txt("Choose a source file.", 15., TEXT));
        };
        let file = &self.catalog.files[i];
        if self.loading.is_some() || self.error && self.prefix.is_empty() {
            return content.child(txt(
                &self.status,
                14.,
                if self.error { DANGER } else { MUTED },
            ));
        }
        let kind = match file.path.as_str() {
            "SYSTEM.CNF" => "PlayStation boot configuration",
            "LOGO/CAPCOM30.STR" => "Opening movie",
            name if name.ends_with(".STR") => "Interleaved XA audio",
            _ => "PlayStation executable",
        };
        content = content.child(txt(kind, 16., TEXT)).child(txt(
            format!("{} · read-only source", size(file.bytes)),
            13.,
            MUTED,
        ));
        if file.path == "SYSTEM.CNF" {
            content.child(txt(String::from_utf8_lossy(&self.prefix), 14., TEXT))
        } else {
            content.child(binary(&self.prefix))
        }
    }
}

fn binary(bytes: &[u8]) -> El {
    let count = bytes.len().min(256);
    let mut buffer = String::new();
    for (i, row) in bytes[..count].chunks(16).enumerate() {
        let _ = write!(buffer, "{:04X}    ", i * 16);
        for b in row {
            let _ = write!(buffer, "{b:02X} ");
        }
        buffer.push('\n');
    }
    col()
        .w_full()
        .min_h(0.)
        .grow(1.)
        .scroll(ScrollSpec::default())
        .gap(9.)
        .padding(10.)
        .radius(6.)
        .fill(Color::srgb(BG))
        .child(txt(format!("First {count} bytes"), 12., MUTED))
        .child(txt(buffer, 12., TEXT))
}
