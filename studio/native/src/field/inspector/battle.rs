use super::*;
use crate::field::model::{battle_meaning, enemy_name};

fn placement(value: u8) -> String {
    if value == 0 {
        return "Battlers cannot stand here.".into();
    }
    let reach = (value - 1) / 4;
    let room = match (value - 1) % 4 {
        0 => "No extra room.",
        1 => "Extra room along X.",
        2 => "Extra room along Y.",
        _ => "Extra room along X and Y.",
    };
    format!("Allows reach {reach} or less. {room}")
}

fn battle_label(value: u8) -> String {
    if value == 0 {
        "0 · No battler".into()
    } else {
        format!("{value} · Reach {}", (value - 1) / 4)
    }
}

impl Field {
    pub(super) fn battles_panel(&self, area: &Area) -> El {
        let cell = self.cell;
        let mut body = column().child(heading("Movement clearance"));
        if let Some(value) = area.battle_value(cell) {
            let options = (0..=15).map(|n| (n.to_string(), battle_label(n))).collect();
            body = body
                .child(
                    select(
                        "field.battle.value",
                        battle_label(value),
                        options,
                        move |s, id| {
                            if let Ok(value) = id.parse() {
                                s.field.edit(Edit::Battle(cell, value));
                            }
                        },
                    )
                    .w_full(),
                )
                .child(small(placement(value)).label(battle_meaning(value)))
                .child(self.paint(Brush::Battle(value)));
        }
        body = body.child(heading("Encounter zones"));
        let zones = area.zones_at(cell);
        if zones.is_empty() {
            body =
                body.child(small(area.zones.as_ref().err().map_or(
                    "This cell is outside the encounter zones.",
                    String::as_str,
                )));
        }
        for (i, zone) in zones {
            let [x, y] = zone.first;
            let [end_x, end_y] = zone.last;
            body = body.child(small(format!(
                "#{i} · ({x}, {y}) to ({end_x}, {end_y}) · Rate {} · Type {} · Music {} / {}",
                zone.rate, zone.zone_type, zone.seed, zone.pick
            )));
        }
        if let Ok(zones) = &area.zones
            && !zones.is_empty()
        {
            let options = zones
                .iter()
                .enumerate()
                .map(|(i, zone)| {
                    let [x, y] = zone.first;
                    (
                        i.to_string(),
                        format!(
                            "#{i} · ({x}, {y}) · Rate {} · Type {}",
                            zone.rate, zone.zone_type
                        ),
                    )
                })
                .collect();
            body = body.child(
                select("field.zones", "Find a zone", options, |s, value| {
                    let f = &mut s.field;
                    let Some(area) = f.loaded.as_ref().map(|d| &d.area) else {
                        return;
                    };
                    let Ok(i) = value.parse::<usize>() else {
                        return;
                    };
                    let Some(z) = area.zones.as_ref().ok().and_then(|v| v.get(i)) else {
                        return;
                    };
                    let [x, y] = z.first;
                    if let Some(cell) = area.cell(x.into(), y.into()) {
                        f.pick(cell);
                        if !f.layers.zones {
                            f.layers.zones = true;
                            f.redraw();
                        }
                    }
                })
                .w_full(),
            );
        }
        let Some(block) = area.encounter_block() else {
            return body;
        };
        let n = self.formation;
        let Some(row) = block.encounters.get(n) else {
            return body;
        };
        let label = |i: usize| format!("Row {}", i + 1);
        let options = (0..block.encounters.len())
            .map(|i| (i.to_string(), label(i)))
            .collect();
        let choose = select("field.formations", label(n), options, |s, value| {
            if let Ok(i) = value.parse() {
                s.field.formation = i;
            }
        });
        body = body
            .child(heading("Encounter formations"))
            .child(pair(
                labelled("Formation", choose),
                self.number(Number::Rate, "Formation weight", row.appearance_rate),
            ))
            .child(small(
                "The game rolls 1–16. It picks the first row whose running total reaches the roll, or row 1 if none does. The total wraps at 256.",
            ));
        let label = |id: u8| {
            if id == 255 {
                return "Empty".to_string();
            }
            let Some(enemy) = block.enemies.get(id as usize) else {
                return format!("Unknown {id}");
            };
            let name = enemy_name(&enemy.name);
            if name.trim().is_empty() {
                format!("{id} · Enemy {}", enemy.enemy_id)
            } else {
                format!("{id} · {name}")
            }
        };
        let enemies = || {
            std::iter::once(255)
                .chain(0..block.enemies.len() as u8)
                .map(|id| (id.to_string(), label(id)))
                .collect()
        };
        let slot = |i: usize| {
            labelled(
                format!("Slot {}", i + 1),
                select(
                    format!("field.enemy.{i}"),
                    label(row.enemies[i]),
                    enemies(),
                    move |s, id| {
                        if let Ok(id) = id.parse() {
                            s.field.edit(Edit::Encounter(n, i, id));
                        }
                    },
                )
                .px(6.),
            )
        };
        for i in (0..row.enemies.len()).step_by(2) {
            body = body.child(pair(slot(i), slot(i + 1)));
        }
        body = body.child(heading("Area enemies"));
        for (i, enemy) in block.enemies.iter().enumerate() {
            body = body.child(small(format!(
                "{} · Lv {} · {} HP · {} XP",
                label(i as u8),
                enemy.level,
                enemy.hp,
                enemy.exp
            )));
        }
        body
    }
}
