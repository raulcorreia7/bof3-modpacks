mod actors;
mod battle;
mod exits;
mod terrain;
pub(super) use terrain::code_label;

use super::{
    Brush, Field, Pane,
    model::{Area, Edit, TileField},
};
use crate::{Studio, ui::*};
use rune::{El, ScrollSpec, col, row, spacer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Number {
    X,
    Y,
    Code,
    Corner(usize),
    Adjustment,
    Grid,
    Tile(TileField),
    ActorX,
    ActorY,
    Ticks(bof3_formats::script::program::StepAt),
    Rate,
    Clut,
    TextureV,
    Mode,
}

fn half(value: u16) -> String {
    if value % 2 == 1 {
        format!("{}.5", value / 2)
    } else {
        (value / 2).to_string()
    }
}

fn parse_half(text: &str) -> Result<u16, String> {
    let whole = text.strip_suffix(".5").unwrap_or(text);
    whole
        .parse::<u16>()
        .ok()
        .and_then(|n| n.checked_mul(2))
        .map(|n| n + u16::from(text.ends_with(".5")))
        .ok_or_else(|| "Enter a whole or half cell, such as 12 or 12.5.".into())
}

fn heading(text: &str) -> El {
    txt(text, 14., ACCENT)
}
fn small(text: impl Into<String>) -> El {
    txt(text.into(), 12., MUTED).wrap().w_full()
}
fn column() -> El {
    col().gap(7.).w_full()
}
fn pair(left: El, right: El) -> El {
    row()
        .gap(7.)
        .w_full()
        .child(left.w(0.).grow(1.))
        .child(right.w(0.).grow(1.))
}
fn labelled(label: impl Into<String>, control: El) -> El {
    col()
        .gap(3.)
        .w_full()
        .child(txt(label.into(), 12., MUTED))
        .child(control.w_full())
}

impl Field {
    fn apply_number(&mut self, number: Number, input: &str) -> Result<(), String> {
        let Some(doc) = &self.loaded else {
            return Ok(());
        };
        let area = &doc.area;
        let cell = self.cell;
        let text = input.trim();
        let value = || {
            if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
                return u32::from_str_radix(hex, 16)
                    .map_err(|_| "Enter hexadecimal digits after 0x.");
            }
            text.parse::<u32>()
                .map_err(|_| "Enter a nonnegative integer.")
        };
        let byte = || u8::try_from(value()?).map_err(|_| "Enter a value from 0 to 255.");
        let word = || u16::try_from(value()?).map_err(|_| "Enter a value from 0 to 65535.");
        let change = match number {
            Number::X | Number::Y => {
                let (x, y) = area.column_row(cell);
                let n = value()? as usize;
                let (x, y) = if number == Number::X { (n, y) } else { (x, n) };
                let i = area.cell(x, y).ok_or("Cell outside this map.")?;
                self.pick(i);
                self.notice("");
                return Ok(());
            }
            Number::Code => Edit::Code(cell, byte()?),
            Number::Corner(i) => Edit::Corner(
                cell,
                i,
                text.parse::<i8>()
                    .map_err(|_| "Corner height must be −128 to 127.")?,
            ),
            Number::Adjustment => Edit::Adjustment(cell, byte()?),
            Number::Grid => Edit::Grid(cell, word()?),
            Number::Tile(field) => Edit::Tile(area.bundle.grid[cell].into(), field, value()?),
            Number::ActorX | Number::ActorY => {
                let p = area
                    .actor_list()
                    .get(self.actor)
                    .ok_or("Missing actor.")?
                    .placement;
                let n = parse_half(text)?;
                let (x, y) = if number == Number::ActorX {
                    (n, p.y2)
                } else {
                    (p.x2, n)
                };
                Edit::ActorPosition(self.actor, x, y)
            }
            Number::Ticks(at) => self.timing_edit(at, value()?)?,
            Number::Rate => Edit::Encounter(self.formation, 8, byte()?),
            Number::Clut | Number::TextureV | Number::Mode => {
                let mut row = *area.scenes.get(self.scene).ok_or("Missing scene.")?;
                match number {
                    Number::Clut => row.clut_select = word()?,
                    Number::TextureV => row.texture_v = byte()?,
                    _ => row.texture_mode = byte()?,
                }
                Edit::Scene(self.scene, row)
            }
        };
        self.edit(change);
        if matches!(number, Number::ActorX | Number::ActorY) {
            self.locate_actor(self.actor);
        }
        Ok(())
    }

    pub(super) fn commit(&mut self) {
        if let Some((number, text)) = self.draft.take()
            && let Err(e) = self.apply_number(number, &text)
        {
            self.fail(e);
        }
    }

    fn input(&self, number: Number, label: &str, value: impl ToString) -> El {
        let text = self
            .draft
            .as_ref()
            .filter(|(k, _)| *k == number)
            .map_or_else(|| value.to_string(), |(_, s)| s.clone());
        search(
            format!("field.value.{number:?}"),
            &text,
            label,
            move |s, text| {
                s.field.draft = Some((number, text));
            },
        )
        .on_submit(|s: &mut Studio, _| s.field.commit())
        .on_focus_change(move |s: &mut Studio, focused, _| {
            if !focused && s.field.draft.as_ref().is_some_and(|(k, _)| *k == number) {
                s.field.commit();
            }
        })
        .px(6.)
    }

    pub(super) fn number(&self, number: Number, label: &str, value: impl ToString) -> El {
        labelled(label, self.input(number, label, value))
    }

    fn paint(&self, brush: Brush) -> El {
        let active = self.brush == Some(brush);
        let (key, caption) = match brush {
            Brush::Raise(-1) => ("field.paint.lower", "Lower brush".to_string()),
            Brush::Raise(_) => ("field.paint.raise", "Raise brush".to_string()),
            _ => (
                "field.paint",
                format!("Paint {}", brush.label().to_lowercase()),
            ),
        };
        let label = if active {
            "Stop painting".to_string()
        } else {
            caption
        };
        button(key, label, active, move |s| {
            let f = &mut s.field;
            if active {
                f.brush = None;
                return;
            }
            f.brush = Some(brush);
            let visible = match brush {
                Brush::Code(_) => &mut f.layers.codes,
                Brush::Battle(_) => &mut f.layers.battle,
                Brush::Grid(_) => &mut f.layers.terrain,
                Brush::Raise(_) => &mut f.layers.heights,
            };
            if !*visible {
                *visible = true;
                f.redraw();
            }
        })
        .w_full()
    }

    pub(super) fn show(&mut self, pane: Pane) {
        self.commit();
        self.pane = pane;
        self.inspecting = true;
        self.brush = None;
        let layers = self.layers;
        match pane {
            Pane::Actor => {
                self.layers.actors = true;
                self.locate_actor(self.actor);
            }
            Pane::Battle => self.layers.battle = true,
            Pane::Exit => self.layers.exits = true,
            Pane::Tile => self.layers.terrain = true,
            _ => {}
        }
        if self.layers != layers {
            self.redraw();
        }
    }

    pub(super) fn inspector(&self, area: &Area, width: f32) -> El {
        let mut tabs = toolbar().gap(3.);
        for (pane, title, min) in [
            (Pane::Cell, "Cell", 35.),
            (Pane::Tile, "Tiles", 40.),
            (Pane::Actor, "Actors", 51.),
            (Pane::Scene, "Scenes", 55.),
            (Pane::Battle, "Battles", 55.),
            (Pane::Exit, "Exits", 43.),
        ] {
            tabs = tabs.child(
                button(
                    format!("field.pane.{title}"),
                    title,
                    self.pane == pane,
                    move |s| s.field.show(pane),
                )
                .grow(1.)
                .min_w(min)
                .px(2.),
            );
        }
        let (x, y) = area.column_row(self.cell);
        let location = toolbar()
            .gap(5.)
            .child(txt("X", 12., MUTED))
            .child(self.input(Number::X, "Cell X", x).w(49.))
            .child(txt("Y", 12., MUTED))
            .child(self.input(Number::Y, "Cell Y", y).w(49.))
            .child(spacer())
            .child(txt(format!("Cell {}", self.cell), 13., GOLD));
        let controls = match self.pane {
            Pane::Cell => self.cell_panel(area),
            Pane::Tile => self.tiles_panel(area),
            Pane::Actor => self.actors_panel(area),
            Pane::Scene => self.scenes_panel(area),
            Pane::Battle => self.battles_panel(area),
            Pane::Exit => self.exits_panel(area),
        };
        panel()
            .key("field.inspector")
            .h_full()
            .w(width)
            .padding(10.)
            .gap(8.)
            .child(tabs)
            .child(location)
            .child(
                col()
                    .key(format!("field.pane.{}", self.pane as usize))
                    .w_full()
                    .grow(1.)
                    .min_h(0.)
                    .scroll(ScrollSpec::default())
                    .child(controls),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coordinates_round_trip_as_half_cells() {
        for value in [0, 1, 2, 127, 254, 255, 509, u16::MAX] {
            assert_eq!(parse_half(&half(value)), Ok(value));
        }
        for bad in ["-1", "1.2", "NaN", "65536", "32768.5"] {
            assert!(parse_half(bad).is_err());
        }
    }
}
