use super::{Cell, Document, GameData, Target, Workspace};
#[cfg(not(target_arch = "wasm32"))]
use crate::Tab;
use crate::{Studio, ui::*};
use rune::{Color, El, GrowthSpec, ScrollSpec, col, el, row, spacer};
use std::{collections::BTreeSet, rc::Rc};

fn update(s: &mut Studio, f: impl FnOnce(&mut Workspace)) {
    if let Some(page) = &mut s.data.page {
        f(page);
    }
}

fn change(target: Target, key: &str, text: &str, hint: &str) -> El {
    search(key, text, hint, move |s, value| {
        s.data.edit(|d| d.change(target, value))
    })
}

fn list(key: impl Into<String>) -> El {
    col()
        .key(key.into())
        .w_full()
        .grow(1.)
        .min_h(0.)
        .scroll(ScrollSpec::default())
}

fn history(key: &str, label: &str, enabled: bool, action: fn(&mut Document)) -> El {
    if enabled {
        button(key, label, false, move |s| s.data.edit(action)).w(58.)
    } else {
        col().size(58., 30.).center().child(txt(label, 13., MUTED))
    }
}

fn empty(message: &str) -> El {
    col()
        .w_full()
        .grow(1.)
        .padding(14.)
        .center()
        .child(txt(message, 13., MUTED).wrap())
}

impl GameData {
    fn actions(&self, doc: &Document) -> El {
        toolbar()
            .child(txt("Pack", 13., MUTED))
            .child(
                change(Target::Name, "data.name", &doc.draft.name, "Pack name")
                    .grow(1.)
                    .min_w(84.),
            )
            .child(txt("ID", 13., MUTED))
            .child(change(Target::Id, "data.id", &doc.draft.id, "my-mod").w(160.))
            .child(button("data.new", "New", false, |s| s.data.new_draft()))
            .child(button("data.open", "Open JSON", false, |s| {
                if let Err(e) = s.data.import() {
                    s.data.fail(e);
                }
            }))
            .child(button("data.save", "Save JSON", false, |s| {
                if let Err(e) = s.data.export(&s.project, false) {
                    s.data.fail(e);
                }
            }))
            .child(primary(
                "data.pack",
                if self.task.is_some() {
                    "Building…"
                } else {
                    "Export PK4"
                },
                |s| {
                    if let Err(e) = s.data.export(&s.project, true) {
                        s.data.fail(e);
                    }
                },
            ))
    }

    pub fn view(&self) -> El {
        let Some(page) = &self.page else {
            return panel()
                .grow(1.)
                .h_full()
                .center()
                .gap(12.)
                .padding(20.)
                .child(txt("Game data catalog", 20., TEXT))
                .child(
                    txt(
                        if self.message.is_empty() {
                            "Loading tables…"
                        } else {
                            &self.message
                        },
                        13.,
                        MUTED,
                    )
                    .wrap_anywhere(),
                )
                .child(button("data.reload", "Reload index", false, |s| {
                    s.data.load(&s.project)
                }));
        };
        #[cfg(target_arch = "wasm32")]
        if self.task.is_some() {
            return panel()
                .grow(1.)
                .h_full()
                .center()
                .gap(12.)
                .child(txt(&self.message, 16., ACCENT))
                .child(button("data.cancel", "Stop waiting", false, |s| {
                    s.data.task = None;
                    s.data.message.clear();
                }));
        }
        let mut status = toolbar();
        let note = if self.message.is_empty() {
            if cfg!(target_arch = "wasm32") {
                "Save JSON downloads a draft. Export PK4 sends only the edited records and pack metadata to this Studio server."
            } else {
                "Save JSON to keep editing. Export PK4 creates a separate mod and leaves the source files untouched."
            }
        } else {
            &self.message
        };
        status = status.child(
            txt(note, 12., if self.error { DANGER } else { MUTED })
                .min_w(0.)
                .grow(1.)
                .truncate_fade(),
        );
        #[cfg(not(target_arch = "wasm32"))]
        if self.recipe.is_some() && !self.dirty() {
            status = status.child(button("data.play", "Use in Play", false, |s| {
                match s
                    .data
                    .play_source()
                    .and_then(|path| s.play.set_game_data(path))
                {
                    Ok(()) => s.switch(Tab::Play),
                    Err(error) => s.data.fail(error),
                }
            }));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = self.output.as_deref().and_then(std::path::Path::parent) {
            let dir = dir.to_owned();
            status = status.child(button("data.folder", "Show folder", false, move |s| {
                s.open(&dir)
            }));
        }
        col()
            .grow(1.)
            .min_w(0.)
            .h_full()
            .gap(9.)
            .child(self.actions(&page.doc))
            .child(
                row()
                    .w_full()
                    .min_h(0.)
                    .grow(1.)
                    .gap(12.)
                    .child(page.browser())
                    .child(page.details()),
            )
            .child(status)
    }
}

impl Workspace {
    fn entry(&self, i: usize) -> El {
        let row_id = self.visible[i];
        let item = &self.doc.tables[self.table].rows[row_id];
        let active = self.selected == Some(row_id) && !self.review;
        let edited = self.doc.row_edited(self.table, row_id);
        let detail = item.location();
        let mut line = row()
            .key(format!("data.item.{}.{row_id}", self.table))
            .role("button")
            .label(&item.name)
            .w_full()
            .h(46.)
            .px(8.)
            .radius(6.)
            .items_center()
            .gap(8.)
            .fill(Color::srgb(if active { BORDER } else { PANEL }))
            .hover_fill(Color::srgb(RAISED))
            .on_press(move |s: &mut Studio| {
                update(s, |p| {
                    p.selected = Some(row_id);
                    p.review = false;
                })
            })
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .gap(3.)
                    .child(txt(&item.name, 14., if active { ACCENT } else { TEXT }).truncate_fade())
                    .child(txt(detail, 11.5, MUTED)),
            );
        if edited {
            line = line.child(el().size(7., 7.).radius(4.).fill(Color::srgb(GOLD)));
        }
        line
    }

    fn browser(&self) -> El {
        let table = &self.doc.tables[self.table];
        let choices = self
            .doc
            .tables
            .iter()
            .enumerate()
            .map(|(i, t)| (i.to_string(), format!("{} · {}", t.label, t.rows.len())))
            .collect::<Vec<_>>();
        let current = choices[self.table].1.clone();
        let mut browser = panel().w(264.).h_full().padding(10.).gap(8.).child(
            select("data.table", current, choices, |s, value| {
                if let Ok(table) = value.parse() {
                    update(s, |p| p.choose(table, None));
                }
            })
            .w_full(),
        );
        let areas = table
            .rows
            .iter()
            .filter_map(|row| row.area)
            .collect::<BTreeSet<_>>();
        if !areas.is_empty() {
            let mut options = vec![(String::new(), "All areas".to_string())];
            options.extend(
                areas
                    .into_iter()
                    .map(|id| (id.to_string(), format!("Area {id:03}"))),
            );
            let name = self
                .area
                .map_or_else(|| "All areas".into(), |id| format!("Area {id:03}"));
            browser = browser.child(
                select("data.area", name, options, |s, value| {
                    update(s, |p| {
                        p.area = value.parse().ok();
                        p.filter();
                    })
                })
                .w_full(),
            );
        }
        let mut rows = list(format!("data.rows.{}", self.generation));
        if self.visible.is_empty() {
            rows = rows.child(empty("No matching rows."));
        } else {
            rows = rows.child(
                col()
                    .w_full()
                    .gap(3.)
                    .growth(GrowthSpec::default())
                    .virtual_rows(
                        self.visible.len(),
                        49.,
                        |s: &Studio, i| {
                            let p = s.data.page.as_ref().unwrap();
                            format!("data.result.{}.{}", p.table, p.visible[i]).into()
                        },
                        |s: &Studio, i| s.data.page.as_ref().unwrap().entry(i),
                    ),
            );
        }
        browser
            .child(
                search("data.query", &self.query, "Name or row ID", |s, q| {
                    update(s, |p| {
                        p.query = q;
                        p.filter();
                    })
                })
                .w_full(),
            )
            .child(
                toolbar()
                    .child(button("data.edited", "Edited", self.edited_only, |s| {
                        update(s, |p| {
                            p.edited_only = !p.edited_only;
                            p.filter();
                        })
                    }))
                    .child(button("data.clear", "Clear", false, |s| {
                        update(s, |p| p.choose(p.table, None))
                    }))
                    .child(spacer())
                    .child(txt(
                        format!("{} / {}", self.visible.len(), table.rows.len()),
                        12.,
                        MUTED,
                    )),
            )
            .child(rows)
    }

    fn details(&self) -> El {
        let controls = toolbar()
            .child(button("data.properties", "Properties", !self.review, |s| {
                update(s, |p| p.review = false)
            }))
            .child(button(
                "data.changes",
                format!("Changes · {}", self.doc.draft.values.len()),
                self.review,
                |s| update(s, |p| p.review = true),
            ))
            .child(spacer())
            .child(history(
                "data.undo",
                "Undo",
                self.doc.can_undo(),
                Document::undo,
            ))
            .child(history(
                "data.redo",
                "Redo",
                self.doc.can_redo(),
                Document::redo,
            ));
        let controls = if self.review && !self.doc.draft.values.is_empty() {
            controls.child(button("data.revert.all", "Revert all", false, |s| {
                s.data.edit(|d| d.revert(None))
            }))
        } else if !self.review
            && let Some(i) = self.selected
            && self.doc.row_edited(self.table, i)
        {
            let table = self.table;
            controls.child(button("data.revert.row", "Revert row", false, move |s| {
                s.data.edit(|d| d.revert(Some((table, i))))
            }))
        } else {
            controls
        };
        let body = panel()
            .grow(1.)
            .min_w(0.)
            .h_full()
            .padding(15.)
            .gap(9.)
            .child(controls);
        if self.review {
            return body.child(self.changes());
        }
        let Some(index) = self.selected else {
            return body.child(empty("Choose a row to edit its properties."));
        };
        let table = &self.doc.tables[self.table];
        let current = &table.rows[index];
        let mut fields = list(format!("data.cells.{}.{}", self.table, index)).gap(5.);
        for field in 0..table.fields.len() {
            fields = fields.child(self.property(Cell {
                table: self.table,
                row: index,
                field,
            }));
        }
        body.child(
            row()
                .w_full()
                .gap(10.)
                .items_center()
                .child(txt(&current.name, 20., TEXT).grow(1.).min_w(0.).wrap())
                .child(txt(current.location(), 13., GOLD)),
        )
        .child(
            row()
                .w_full()
                .gap(10.)
                .px(10.)
                .child(txt("Field", 12., MUTED).grow(1.))
                .child(txt("Original", 12., MUTED).w(65.))
                .child(txt("Draft", 12., MUTED).w(94.))
                .child(txt("Range", 12., MUTED).w(86.))
                .child(el().w(62.)),
        )
        .child(fields)
    }

    fn property(&self, cell: Cell) -> El {
        let (_, _, field) = self.doc.source(cell);
        let text = self.doc.text(cell);
        let original = self.doc.original(cell);
        let changed = self.doc.draft.values.contains_key(&cell);
        let maximum = self.doc.maximum(&self.doc.draft, cell);
        let valid = text
            .parse::<i64>()
            .is_ok_and(|v| (field.min..=maximum).contains(&v));
        let color = if !valid {
            DANGER
        } else if changed {
            GOLD
        } else {
            TEXT
        };
        let key = format!("data.value.{}.{}.{}", cell.table, cell.row, cell.field);
        let mut description = col()
            .min_w(0.)
            .grow(1.)
            .gap(3.)
            .child(txt(&field.label, 14., color));
        if let Some(help) = &field.description {
            description = description.child(txt(help, 11.5, MUTED).wrap());
        }
        let revert = if changed {
            button(format!("{key}.reset"), "Reset", false, move |s| {
                s.data.edit(|d| d.reset(cell))
            })
            .w(62.)
        } else {
            el().w(62.)
        };
        row()
            .key(format!("{key}.row"))
            .w_full()
            .min_h(54.)
            .py(7.)
            .px(10.)
            .radius(6.)
            .items_center()
            .gap(10.)
            .fill(Color::srgb(if changed { RAISED } else { BG }))
            .child(description)
            .child(txt(original.to_string(), 14., MUTED).w(65.))
            .child(
                change(Target::Value(cell), &key, &text, "Integer")
                    .w(94.)
                    .border(1., Color::srgb(if valid { BORDER } else { DANGER })),
            )
            .child(
                txt(
                    format!("{}–{maximum}", field.min),
                    12.,
                    if valid { MUTED } else { DANGER },
                )
                .w(86.),
            )
            .child(revert)
    }

    fn changes(&self) -> El {
        if self.doc.draft.values.is_empty() {
            return empty("No changes yet. Edit a property to add it here.");
        }
        let cells = Rc::new(self.doc.draft.values.keys().copied().collect::<Vec<_>>());
        let keys = Rc::clone(&cells);
        list("data.edits").child(
            col()
                .w_full()
                .gap(5.)
                .growth(GrowthSpec::default())
                .virtual_rows(
                    cells.len(),
                    60.,
                    move |_: &Studio, i| {
                        let c = keys[i];
                        format!("data.edit.{}.{}.{}", c.table, c.row, c.field).into()
                    },
                    move |s: &Studio, i| s.data.page.as_ref().unwrap().difference(cells[i]),
                ),
        )
    }

    fn difference(&self, cell: Cell) -> El {
        let text = self.doc.text(cell);
        let (table, item, field) = self.doc.source(cell);
        let valid = text
            .parse::<i64>()
            .is_ok_and(|v| (field.min..=self.doc.maximum(&self.doc.draft, cell)).contains(&v));
        let key = format!("data.diff.{}.{}.{}", cell.table, cell.row, cell.field);
        row()
            .gap(7.)
            .items_center()
            .w_full()
            .child(
                row()
                    .key(&key)
                    .role("button")
                    .label(&item.name)
                    .grow(1.)
                    .min_w(0.)
                    .radius(6.)
                    .gap(9.)
                    .h(55.)
                    .items_center()
                    .px(10.)
                    .fill(Color::srgb(BG))
                    .hover_fill(Color::srgb(RAISED))
                    .on_press(move |s: &mut Studio, tx: &mut rune::Tx| {
                        update(s, |p| {
                            p.focus(cell);
                            if let Some(i) = p.visible.iter().position(|&id| id == cell.row) {
                                tx.scroll_to_instant(
                                    format!("data.rows.{}", p.generation),
                                    0.,
                                    i as f32 * 49.,
                                );
                            }
                        });
                        tx.scroll_to_instant(
                            format!("data.cells.{}.{}", cell.table, cell.row),
                            0.,
                            cell.field as f32 * 59.,
                        );
                    })
                    .child(
                        col()
                            .grow(1.)
                            .min_w(0.)
                            .gap(4.)
                            .child(txt(&item.name, 14., TEXT).truncate_fade())
                            .child(txt(
                                format!("{} · {}", table.label, item.location()),
                                11.5,
                                MUTED,
                            )),
                    )
                    .child(txt(&field.label, 13., TEXT).w(130.))
                    .child(
                        txt(
                            format!("{} → {text}", self.doc.original(cell)),
                            14.,
                            if valid { ACCENT } else { DANGER },
                        )
                        .w(128.)
                        .truncate_fade(),
                    ),
            )
            .child(button(format!("{key}.reset"), "Reset", false, move |s| {
                s.data.edit(|d| d.reset(cell))
            }))
    }
}
