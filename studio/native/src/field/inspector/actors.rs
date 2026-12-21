use super::*;
use crate::field::model::{Actor, SceneRecord};
use std::collections::BTreeSet;

fn actor_label(i: usize, actor: &Actor) -> String {
    let p = actor.placement;
    let scene = p
        .scene
        .map_or_else(|| "No scene".into(), |id| format!("Scene {id:04X}"));
    format!("#{i} · {scene} · {}, {}", half(p.x2), half(p.y2))
}

fn scene_label(row: &SceneRecord) -> String {
    format!(
        "0x{:04X} · Page {} · Script {}",
        row.id, row.texture_page, row.script_section
    )
}

fn direction(area: &Area, index: u8) -> String {
    let Some(&[x, y]) = area.facings.as_ref().and_then(|a| a.get(index as usize)) else {
        return index.to_string();
    };
    let name = match (x.signum(), y.signum()) {
        (0, -1) => "North",
        (1, -1) => "Northeast",
        (1, 0) => "East",
        (1, 1) => "Southeast",
        (0, 1) => "South",
        (-1, 1) => "Southwest",
        (-1, 0) => "West",
        (-1, -1) => "Northwest",
        _ => "Stationary",
    };
    format!("{index} · {name}")
}

impl Field {
    pub(super) fn actors_panel(&self, area: &Area) -> El {
        let actors = area.actor_list();
        let index = self.actor;
        let mut content = column().child(heading(&format!("Actor placements · {}", actors.len())));
        let Some(actor) = actors.get(index) else {
            return content.child(small(
                area.actors
                    .as_ref()
                    .err()
                    .map_or("The setup stream has no actor placements.", String::as_str),
            ));
        };
        let p = actor.placement;
        content = content
            .child(
                select_lazy(
                    "field.actors",
                    actor_label(index, actor),
                    |s| {
                        s.field
                            .loaded
                            .iter()
                            .flat_map(|doc| {
                                doc.area
                                    .actor_list()
                                    .iter()
                                    .enumerate()
                                    .map(|(i, a)| (i.to_string(), actor_label(i, a)))
                            })
                            .collect()
                    },
                    |s, name| {
                        if let Ok(index) = name.parse() {
                            s.field.locate_actor(index);
                        }
                    },
                )
                .w_full(),
            )
            .child(self.motion_panel())
            .child(pair(
                self.number(Number::ActorX, "X · cells", half(p.x2)),
                self.number(Number::ActorY, "Y · cells", half(p.y2)),
            ))
            .child(small(
                "Drag a cyan marker or enter coordinates in half-cell steps.",
            ));
        let (x, y) = area.column_row(self.cell);
        content = content.child(pair(
            button("field.actor.locate", "Locate", false, move |s| {
                s.field.locate_actor(index)
            }),
            button("field.actor.place", "Move to cell", false, move |s| {
                s.field
                    .edit(Edit::ActorPosition(index, x as u16 * 2, y as u16 * 2));
            }),
        ));
        if let Some(facing) = p.facing {
            let options = (0..8)
                .map(|id| (id.to_string(), direction(area, id)))
                .collect();
            content = content.child(labelled(
                "Facing",
                select(
                    "field.actor.facing",
                    direction(area, facing),
                    options,
                    move |s, name| {
                        if let Ok(value) = name.parse() {
                            s.field.edit(Edit::ActorFacing(index, value));
                        }
                    },
                ),
            ));
            if let Some([script, flip]) = area
                .facing_scripts
                .as_ref()
                .and_then(|table| table.get(facing as usize))
            {
                content = content.child(small(format!("Facing script {script} · Flip {flip}")));
            }
        }
        if let Some(id) = p.scene {
            let section = self
                .loaded
                .as_ref()
                .and_then(|d| d.sections.get(&actor.record.at))
                .copied();
            let label = move |row: &SceneRecord| {
                let mut name = scene_label(row);
                if section != Some(row.script_section) {
                    name.push_str(" · EMI only");
                }
                name
            };
            let caption = actor
                .scene
                .as_ref()
                .map_or_else(|| format!("Missing scene 0x{id:04X}"), label);
            content = content.child(labelled(
                "Scene assignment",
                select_lazy(
                    "field.actor.scene",
                    caption,
                    move |s| {
                        let mut ids = BTreeSet::new();
                        s.field
                            .loaded
                            .iter()
                            .flat_map(|d| &d.area.scenes)
                            .filter(|row| ids.insert(row.id))
                            .map(|row| (row.id.to_string(), label(row)))
                            .collect()
                    },
                    move |s, name| {
                        if let Ok(id) = name.parse() {
                            s.field.edit(Edit::ActorScene(index, id));
                            s.field.locate_actor(index);
                        }
                    },
                ),
            ));
            if let Some(n) = area.scenes.iter().position(|row| row.id == id) {
                content = content.child(
                    button(
                        "field.actor.open-scene",
                        "Edit scene record",
                        false,
                        move |s| {
                            s.field.scene = n;
                            s.field.show(Pane::Scene);
                        },
                    )
                    .w_full(),
                );
            }
        }
        content = content.child(heading("Setup record")).child(small(format!(
            "Type {:X} · Program +0x{:04X}",
            actor.record.record_type, actor.record.at
        )));
        for guard in &actor.record.guards {
            content = content.child(small(guard.label()));
        }
        content
    }

    pub(super) fn scenes_panel(&self, area: &Area) -> El {
        let index = self.scene;
        let mut body = column().child(heading(&format!("Scene records · {}", area.scenes.len())));
        let Some(&record) = area.scenes.get(index) else {
            return body.child(small("No scene table in this area."));
        };
        let label = |i: usize, r: &SceneRecord| format!("#{i} · {}", scene_label(r));
        body = body.child(
            select_lazy(
                "field.scenes",
                label(index, &record),
                move |s| {
                    s.field
                        .loaded
                        .iter()
                        .flat_map(|d| &d.area.scenes)
                        .enumerate()
                        .map(|(i, r)| (i.to_string(), label(i, r)))
                        .collect()
                },
                |s, value| {
                    if let Ok(i) = value.parse() {
                        s.field.scene = i;
                    }
                },
            )
            .w_full(),
        );
        body = body.child(self.motion_panel());
        let pages = [7, 9, 11, 13]
            .map(|n| (n.to_string(), n.to_string()))
            .to_vec();
        let page = select(
            "field.scene.page",
            record.texture_page.to_string(),
            pages,
            move |s, value| {
                if let Ok(texture_page) = value.parse() {
                    s.field.edit(Edit::Scene(
                        index,
                        SceneRecord {
                            texture_page,
                            ..record
                        },
                    ));
                }
            },
        );
        body = body.child(pair(
            labelled("Texture page", page),
            self.number(Number::TextureV, "Texture row", record.texture_v),
        ));
        body = body.child(pair(
            self.number(Number::Mode, "Texture mode", record.texture_mode),
            self.number(
                Number::Clut,
                "CLUT selector",
                format!("0x{:04X}", record.clut_select),
            ),
        ));
        body = body.child(labelled(
            "Choose an existing CLUT",
            select_lazy(
                "field.scene.clut",
                format!("0x{:04X}", record.clut_select),
                |s| {
                    s.field
                        .loaded
                        .iter()
                        .flat_map(|d| &d.area.scenes)
                        .map(|r| r.clut_select)
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .map(|v| (v.to_string(), format!("0x{v:04X}")))
                        .collect()
                },
                move |s, v| {
                    if let Ok(clut_select) = v.parse() {
                        s.field.edit(Edit::Scene(
                            index,
                            SceneRecord {
                                clut_select,
                                ..record
                            },
                        ));
                    }
                },
            ),
        ));
        body=body.child(small(format!("Script section {}. For Enhanced, choose an original CLUT, a row divisible by 8 and mode 1–4.",record.script_section)));
        let count = area
            .actor_list()
            .iter()
            .filter(|a| a.placement.scene == Some(record.id))
            .count();
        if count == 0 {
            return body.child(small("No setup placement references this scene."));
        }
        let picker = select_lazy(
            "field.scene.users",
            format!("Locate placement · {count}"),
            move |s| {
                s.field
                    .loaded
                    .iter()
                    .flat_map(|doc| doc.area.actor_list())
                    .enumerate()
                    .filter(|(_, actor)| actor.placement.scene == Some(record.id))
                    .map(|(i, actor)| (i.to_string(), actor_label(i, actor)))
                    .collect()
            },
            |s, name| {
                if let Ok(i) = name.parse() {
                    s.field.actor = i;
                    s.field.show(Pane::Actor);
                }
            },
        );
        body.child(picker.w_full())
    }
}
