use super::*;
use crate::field::model::{is_exit, meaning_of};

pub(in crate::field) fn code_label(code: u8) -> String {
    let name = meaning_of(code).map_or("Unknown", |m| {
        m.name
            .split([':', ';', '('])
            .next()
            .unwrap_or(m.name)
            .trim()
    });
    format!("0x{code:02X} · {name}")
}

impl Field {
    pub(super) fn cell_panel(&self, area: &Area) -> El {
        let i = self.cell;
        let code = area.bundle.codes[i];
        let choices = (0..=u8::MAX)
            .filter(|&n| n == code || meaning_of(n).is_some())
            .map(|n| (n.to_string(), code_label(n)))
            .collect();
        let mut body = column();
        if let Some((source, exit)) = self.return_exit {
            body = body.child(
                button(
                    "field.exit.back",
                    format!("‹ Back to area {source:03} · Exit #{exit}"),
                    false,
                    move |s| s.navigate(&format!("field?area={source:03}&exit={exit}")),
                )
                .w_full(),
            );
        }
        body = body.child(heading("Trigger and movement")).child(
            row()
                .w_full()
                .items_center()
                .gap(6.)
                .child(
                    self.input(Number::Code, "Code", format!("0x{code:02X}"))
                        .w(61.),
                )
                .child(
                    select("field.code", code_label(code), choices, move |s, v| {
                        if let Ok(code) = v.parse() {
                            s.field.edit(Edit::Code(i, code));
                        }
                    })
                    .grow(1.),
                ),
        );
        if let Some(meaning) = meaning_of(code) {
            let description = meaning
                .name
                .split_once([':', ';'])
                .map_or(meaning.name, |(_, detail)| detail.trim())
                .replace("; ", ", ")
                .replace(": ", " · ");
            let mut chars = description.chars();
            if let Some(first) = chars.next() {
                let sentence = format!("{}{}.", first.to_ascii_uppercase(), chars.as_str());
                body = body.child(small(sentence).key("field.code.description"));
            }
            if !meaning.matched {
                body = body
                    .child(txt("Provisional interpretation", 11., GOLD).key("field.provisional"));
            }
        } else {
            body = body.child(
                small("No documented behavior. Unknown code changes require an EMI copy.")
                    .key("field.code.description"),
            );
        }
        let exits = &self.exits;
        if !exits.is_empty() {
            let list = exits
                .iter()
                .map(|&index| {
                    let (x, y) = area.column_row(index);
                    (
                        index.to_string(),
                        format!("({x}, {y}) · {}", code_label(area.bundle.codes[index])),
                    )
                })
                .collect();
            let caption = if is_exit(code) {
                let (x, y) = area.column_row(i);
                format!("({x}, {y}) · {}", code_label(code))
            } else {
                format!("Find an exit · {} cells", exits.len())
            };
            body = body.child(
                select("field.exits", caption, list, |s, v| {
                    if let Ok(index) = v.parse() {
                        s.field.pick(index);
                        if !s.field.layers.exits {
                            s.field.layers.exits = true;
                            s.field.redraw();
                        }
                    }
                })
                .w_full(),
            );
        }
        if let Some((index, _)) = self.selected_exit(area) {
            body = body.child(
                button(
                    "field.cell.destination",
                    format!("Inspect exit #{index}"),
                    false,
                    |s| s.field.show(Pane::Exit),
                )
                .w_full(),
            );
        }
        body = body.child(self.paint(Brush::Code(code))).child(
            toolbar()
                .child(heading("Corner heights"))
                .child(spacer())
                .child(
                    button("field.lower", "−1", false, move |s| {
                        s.field.edit(Edit::Raise(i, -1))
                    })
                    .label("Lower all corners by one"),
                )
                .child(
                    button("field.raise", "+1", false, move |s| {
                        s.field.edit(Edit::Raise(i, 1))
                    })
                    .label("Raise all corners by one"),
                ),
        );
        let corner = |n: usize, label: &str| {
            self.number(Number::Corner(n), label, area.bundle.cells[i].heights[n])
        };
        body = body
            .child(pair(corner(0, "Northwest"), corner(1, "Northeast")))
            .child(pair(corner(2, "Southwest"), corner(3, "Southeast")));
        if let Some(value) = area.bundle.heights.as_ref().and_then(|v| v.get(i)) {
            body = body.child(
                self.number(Number::Adjustment, "Height adjustment", value)
                    .key("field.adjustment"),
            );
        }
        body = body.child(pair(
            self.paint(Brush::Raise(-1)),
            self.paint(Brush::Raise(1)),
        ));
        let (x, y) = area.column_row(i);
        let occupants = area.actor_list().iter().enumerate().filter(|(_, a)| {
            usize::from(a.placement.x2 / 2) == x && usize::from(a.placement.y2 / 2) == y
        });
        for (index, a) in occupants {
            body = body.child(
                button(
                    format!("field.occupant.{index}"),
                    format!("Actor {index} · Type {:X}", a.record.record_type),
                    false,
                    move |s| {
                        s.field.actor = index;
                        s.field.show(Pane::Actor);
                    },
                )
                .w_full(),
            );
        }
        let grid = area.bundle.grid[i];
        let battle = area.battle_value(i).unwrap_or_default();
        let tile = button("field.cell.tile", format!("Tile {grid}"), false, |s| {
            s.field.show(Pane::Tile)
        });
        let battle = button(
            "field.cell.battle",
            format!("Battle {battle}"),
            false,
            |s| s.field.show(Pane::Battle),
        );
        body.child(pair(tile, battle)).child(small(
            "Heights run from blue at low points to warm colors at high points. Export a GLB to inspect the mesh.",
        ))
    }

    pub(super) fn tiles_panel(&self, area: &Area) -> El {
        let bundle = &area.bundle;
        let index = bundle.grid[self.cell];
        let id = usize::from(index);
        let mut content = column()
            .child(heading("Tile assignment"))
            .child(pair(
                self.input(Number::Grid, "Tile descriptor", index),
                self.paint(Brush::Grid(index)),
            ))
            .child(small(format!(
                "0 clears this cell. Choose a descriptor up to {}.",
                bundle.records.len().saturating_sub(1)
            )));
        if id == 0 {
            return content;
        }
        let Some(&word) = bundle.records.get(id) else {
            return content.child(small("Missing descriptor."));
        };
        let count = bundle.grid.iter().filter(|&&other| other == index).count();
        content = content
            .child(heading(&format!("Descriptor {index} · 0x{word:08X}")))
            .child(small(if count == 1 {
                "One cell uses this top tile.".into()
            } else {
                format!(
                    "Changing this descriptor updates all {count} cells using it as their top tile."
                )
            }));
        let field = |kind: TileField| {
            let v = kind.get(word);
            if kind.bits().1 == 1 {
                return button(
                    format!("field.tile.{kind:?}"),
                    kind.label(),
                    v != 0,
                    move |s| {
                        s.field.edit(Edit::Tile(id, kind, 1 - v));
                    },
                )
                .px(6.);
            }
            self.number(
                Number::Tile(kind),
                &format!("{} · 0–{}", kind.label(), (1 << kind.bits().1) - 1),
                v,
            )
        };
        let fields = TileField::ALL;
        let mut ordered = fields;
        ordered.sort_by_key(|f| f.bits().1 == 1);
        for pair_fields in ordered.as_chunks::<2>().0 {
            content = content.child(pair(field(pair_fields[0]), field(pair_fields[1])));
        }
        content.child(small("Descriptor edits can affect wall faces too. To copy a single tile, select it, start painting and drag across the map."))
    }
}
