//! Trigger cells live in the map. Their destinations live in the area's
//! program, where the last matching row wins.
use super::*;
use crate::archive::{Exit, ExitTarget};
use crate::field::Site;

fn target_label(t: ExitTarget) -> String {
    let facing = if t.facing < 8 {
        t.facing.to_string()
    } else {
        format!("0x{:02X}", t.facing)
    };
    format!(
        "Area {:03} · {}, {} · Facing {facing}",
        t.area,
        half(t.x2),
        half(t.y2),
    )
}

fn row_label(index: usize, row: &Exit) -> String {
    let dest = if row.conditional {
        "Conditional".into()
    } else if let Some(t) = row.destinations.first() {
        format!("Area {:03}", t.area)
    } else {
        "Unresolved".into()
    };
    format!("#{index} · ({}, {}) → {dest}", row.x, row.y)
}

impl Field {
    pub(in crate::field) fn selected_exit<'a>(&self, area: &'a Area) -> Option<(usize, &'a Exit)> {
        let rows = &area.exit_table().ok()?.rows;
        let (x, y) = area.column_row(self.cell);
        let index = self
            .exit
            .filter(|&i| rows.get(i).is_some_and(|r| r.holds(x, y)))
            .or_else(|| rows.iter().rposition(|r| r.holds(x, y)))?;
        Some((index, &rows[index]))
    }

    fn locate_exit(&mut self, index: usize) {
        let Some(doc) = self.loaded.as_ref() else {
            return;
        };
        let area = &doc.area;
        let Some(row) = area.exit_table().ok().and_then(|t| t.rows.get(index)) else {
            self.fail("Exit row unavailable in this area.");
            return;
        };
        let Some(cell) = area.cell(row.x.into(), row.y.into()) else {
            self.fail("The exit starts outside the map.");
            return;
        };
        self.pick(cell);
        self.exit = Some(index);
    }

    pub(in crate::field) fn arrive(&mut self) {
        let Some(site) = self.site.take() else { return };
        match site {
            Site::Exit(index) => {
                self.locate_exit(index);
                self.show(Pane::Exit);
            }
            Site::Motion(pane, index, clip) => {
                let Some(doc) = &self.loaded else {
                    return;
                };
                match pane {
                    Pane::Scene if index < doc.area.scenes.len() => self.scene = index,
                    Pane::Actor if index < doc.area.actor_list().len() => self.actor = index,
                    _ => {
                        self.fail("The selected actor or scene is absent.");
                        return;
                    }
                }
                self.show(pane);
                self.motion.requested = clip;
            }
            Site::Landing(x, y) => {
                self.show(Pane::Cell);
                if let Some(cell) = self
                    .loaded
                    .as_ref()
                    .and_then(|d| d.area.cell(usize::from(x / 2), usize::from(y / 2)))
                {
                    self.pick(cell);
                    self.notice(format!("Arrival at X {} · Y {}", half(x), half(y)));
                } else {
                    self.fail("The arrival point is outside this map.");
                }
            }
        }
    }

    fn target_link(&self, index: usize, order: usize, t: ExitTarget) -> El {
        let label = target_label(t);
        let id = usize::from(t.area);
        let Some(source) = self.loaded.as_ref().map(|d| d.id) else {
            return small(label);
        };
        if !self
            .disc
            .as_ref()
            .is_some_and(|d| d.areas.contains_key(&id))
        {
            return small(label);
        }
        let route = format!("field?area={id:03}&x2={}&y2={}", t.x2, t.y2);
        button(
            format!("field.exit.go.{order}"),
            format!("Open {label}"),
            false,
            move |s| {
                s.navigate(&route);
                s.field.return_exit = Some((source, index));
            },
        )
        .w_full()
    }

    pub(super) fn exits_panel(&self, area: &Area) -> El {
        let mut body = column().child(heading("Exit destinations"));
        let table = match area.exit_table() {
            Ok(table) => table,
            Err(message) => return body.child(small(message)),
        };
        let options: Vec<_> = table
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.span > 0)
            .map(|(i, r)| (i.to_string(), row_label(i, r)))
            .collect();
        if options.is_empty() {
            return body.child(small("This area has no active exit rows."));
        }
        let active = self.selected_exit(area);
        let caption = active.map_or_else(
            || format!("Find an exit · {} rows", options.len()),
            |(i, r)| row_label(i, r),
        );
        body = body.child(
            select("field.exit.rows", caption, options, |s, name| {
                if let Ok(index) = name.parse() {
                    s.field.locate_exit(index);
                }
            })
            .w_full(),
        );
        let Some((index, row)) = active else {
            return body.child(small("Select a red exit on the map or choose an exit from the list. This cell has no destination row."));
        };
        let axis = if row.vertical {
            "Vertical"
        } else {
            "Horizontal"
        };
        body = body.child(small(format!(
            "{axis} · {} {} from ({}, {})",
            row.span,
            if row.span == 1 { "cell" } else { "cells" },
            row.x,
            row.y
        )));
        let (x, y) = area.column_row(self.cell);
        let mut matches = table
            .rows
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, r)| r.holds(x, y));
        if let Some((winner, _)) = matches.next()
            && matches.next().is_some()
        {
            body = body.child(small(format!(
                "Overlapping exits. The game uses #{winner} here."
            )));
        }
        if row.destinations.is_empty() {
            return body.child(small("This destination could not be decoded."));
        }
        if row.conditional {
            body = body.child(heading("Story conditions")).child(small(
                "The first matching flag decides the destination. These choices are read-only.",
            ));
            for (order, &t) in row.destinations.iter().enumerate() {
                let condition = t.condition.map_or_else(
                    || "Otherwise".to_owned(),
                    |[row, bit]| format!("Flag row {row} · bit {bit}"),
                );
                body = body
                    .child(small(condition))
                    .child(self.target_link(index, order, t));
            }
            return body;
        }
        let current = row.destinations[0];
        body = body.child(heading("Direct exit"));
        if row.editable {
            let mut donors = Vec::new();
            let mut caption = target_label(current);
            for i in 0..table.rows.len() {
                let Some(t) = table.original(i) else { continue };
                let label = if i == index {
                    format!("Original · {}", target_label(t))
                } else {
                    format!("#{i} · {}", target_label(t))
                };
                if t == current && (i == index || table.original(index) != Some(current)) {
                    caption = label.clone();
                }
                donors.push((i.to_string(), label));
            }
            let choose = select("field.exit.destination", caption, donors, move |s, name| {
                if let Ok(donor) = name.parse() {
                    s.field.edit(Edit::Exit(index, donor));
                }
            });
            body = body.child(choose.w_full()).child(small(
                "Choose a destination from another direct exit in this area. The area, position and facing move together. The trigger stays in place.",
            ));
        } else {
            body = body.child(small("This exit is read-only."));
        }
        body.child(self.target_link(index, 0, current))
    }
}
