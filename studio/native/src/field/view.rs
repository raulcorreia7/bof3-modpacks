use super::{Confirmation, Field, Output, Picker, inspector::code_label, model::Area};
use crate::{Studio, ui::*};
use rune::{Color, El, col, el, row, spacer};

fn action(key: &str, label: &str, enabled: bool, f: impl Fn(&mut Studio) + 'static) -> El {
    if enabled {
        button(key, label, false, f)
    } else {
        control(key, label, false)
            .disabled(true)
            .justify_center()
            .child(txt(label, 13., MUTED))
    }
}
const IMPORTS: &[&str] = &["emi", "zip", "pk4", "glb", "json"];
const LAYERS: [(&str, u32); 8] = [
    ("Terrain", ACCENT),
    ("Heights", 0xf0b661),
    ("Exits", 0xff6857),
    ("Actors", 0x5ef2ff),
    ("Codes", 0xffaa47),
    ("Battle", 0x80d193),
    ("Zones", 0xda70f9),
    ("Grid", MUTED),
];

impl Field {
    fn open_nearby(&self, delta: isize) -> Option<usize> {
        let id = self.loaded.as_ref()?.id;
        let areas = &self.disc.as_ref()?.areas;
        let next = if delta > 0 {
            areas
                .range(id + 1..)
                .next()
                .or_else(|| areas.first_key_value())
        } else {
            areas
                .range(..id)
                .next_back()
                .or_else(|| areas.last_key_value())
        };
        next.map(|(&n, _)| n)
    }
    fn area_label(&self, id: usize) -> String {
        let edited = self
            .loaded
            .as_ref()
            .filter(|doc| doc.id == id)
            .or_else(|| self.parked.get(&id))
            .is_some_and(|doc| doc.dirty);
        if edited {
            format!("Area {id:03} · Edited")
        } else {
            format!("Area {id:03}")
        }
    }
    fn area_picker(&self) -> El {
        let caption = self
            .loaded
            .as_ref()
            .map_or_else(|| "Choose area".to_owned(), |doc| self.area_label(doc.id));
        select_lazy(
            "field.area",
            caption,
            |s| {
                let f = &s.field;
                f.disc
                    .iter()
                    .flat_map(|disc| {
                        disc.areas
                            .keys()
                            .map(|&id| (id.to_string(), f.area_label(id)))
                    })
                    .collect()
            },
            |s, v| {
                if let Ok(id) = v.parse::<usize>() {
                    s.navigate(&format!("field?area={id:03}"));
                }
            },
        )
    }

    fn narrow_header(&self) -> El {
        let mut bar = toolbar()
            .gap(5.)
            .child(self.area_picker().grow(1.).min_w(0.));
        let Some(doc) = &self.loaded else { return bar };
        let area = &doc.area;
        let file = select_lazy(
            "field.actions",
            "File",
            |_| {
                [
                    ("source", "Open source file"),
                    ("import", "Import EMI, ZIP, PK4, GLB or timing JSON"),
                    #[cfg(not(target_arch = "wasm32"))]
                    ("route", "Test 1× · Recorded route"),
                    #[cfg(not(target_arch = "wasm32"))]
                    ("cell", "Test 1× · At selected cell"),
                    ("pack", "Export Enhanced ZIP"),
                    ("emi", "Export archive copy"),
                    ("png", "Export map PNG"),
                    ("glb", "Export field GLB"),
                    ("reset", "Reset area edits"),
                    ("help", "Field editor help"),
                ]
                .into_iter()
                .map(|(key, label)| (key.to_string(), label.to_string()))
                .collect()
            },
            |s, action| {
                let f = &mut s.field;
                match action.as_str() {
                    "source" => {
                        if let Some(doc) = &f.loaded {
                            let route = format!("sources?file={}", doc.archive.path());
                            s.navigate(&route);
                        }
                    }
                    "import" => f.picker = Some(Picker::choose(IMPORTS)),
                    #[cfg(not(target_arch = "wasm32"))]
                    "route" | "cell" => f.check(&s.project, action == "cell"),
                    "pack" => f.export(Output::Pack),
                    "emi" => f.export(Output::Emi),
                    "png" => f.export(Output::Png),
                    "glb" => f.export(Output::Glb),
                    "reset" => {
                        if f.change_count > 0 {
                            f.confirmation = Some(Confirmation::Reset)
                        }
                    }
                    "help" => f.help = true,
                    _ => {}
                }
            },
        );
        bar = bar
            .child(action("field.undo", "Undo", area.can_undo(), |s| {
                s.field.undo(false)
            }))
            .child(action("field.redo", "Redo", area.can_redo(), |s| {
                s.field.undo(true)
            }))
            .child(file.w(69.));
        let toggle = |show: bool| {
            move |s: &mut Studio| {
                let f = &mut s.field;
                f.commit();
                f.inspecting = show;
                f.motion.expanded = false;
                f.motion.pause();
            }
        };
        col().w_full().gap(4.).child(bar).child(
            toolbar()
                .gap(5.)
                .child(
                    button(
                        "field.view.map",
                        "Map",
                        !self.inspecting && !self.motion.expanded,
                        toggle(false),
                    )
                    .grow(1.),
                )
                .child(
                    button(
                        "field.view.inspect",
                        "Inspector",
                        self.inspecting,
                        toggle(true),
                    )
                    .grow(1.),
                )
                .child(
                    primary("field.pk4", "Export ZIP", |s| s.field.export(Output::Pack)).grow(1.),
                ),
        )
    }

    fn header(&self, compact: bool) -> El {
        let mut bar = toolbar().key("field.header").gap(5.);
        let previous = self.open_nearby(-1);
        let next = self.open_nearby(1);
        bar = bar
            .child(
                action("field.prev", "‹", previous.is_some(), move |s| {
                    if let Some(id) = previous {
                        s.navigate(&format!("field?area={id:03}"));
                    }
                })
                .label("Previous area"),
            )
            .child(self.area_picker().w(if compact { 139. } else { 170. }))
            .child(
                action("field.next", "›", next.is_some(), move |s| {
                    if let Some(id) = next {
                        s.navigate(&format!("field?area={id:03}"));
                    }
                })
                .label("Next area"),
            );
        let Some(doc) = &self.loaded else { return bar };
        let area = &doc.area;
        let route = format!("sources?file={}", doc.archive.path());
        bar = bar
            .child(action("field.undo", "Undo", area.can_undo(), |s| {
                s.field.undo(false)
            }))
            .child(action("field.redo", "Redo", area.can_redo(), |s| {
                s.field.undo(true)
            }))
            .child(action("field.reset", "Reset", self.change_count > 0, |s| {
                s.field.confirmation = Some(Confirmation::Reset)
            }))
            .child(spacer());
        #[cfg(not(target_arch = "wasm32"))]
        {
            let checking = self.checking.is_some();
            bar = bar.child(
                select_lazy(
                    "field.check",
                    if checking { "Testing…" } else { "Test 1×" },
                    |_| {
                        vec![
                            ("route".into(), "Recorded route".into()),
                            ("cell".into(), "At selected cell".into()),
                        ]
                    },
                    |s, action| s.field.check(&s.project, action == "cell"),
                )
                .disabled(checking)
                .w(96.)
                .label("Compare the current draft with the disc in Enhanced"),
            );
        }
        bar = bar
            .child(button(
                "field.files",
                if compact { "File" } else { "Source file" },
                false,
                move |s| s.navigate(&route),
            ))
            .child(button("field.import", "Import", false, |s| {
                s.field.picker = Some(Picker::choose(IMPORTS))
            }))
            .child(
                button("field.png", "PNG", false, |s| s.field.export(Output::Png))
                    .label("Export map image"),
            )
            .child(
                button("field.glb", "GLB", false, |s| s.field.export(Output::Glb))
                    .label("Export terrain and placements"),
            )
            .child(
                button(
                    "field.emi",
                    if compact { "EMI" } else { "EMI copy" },
                    false,
                    |s| s.field.export(Output::Emi),
                )
                .label("Export rebuilt area archive"),
            )
            .child(primary(
                "field.pk4",
                if compact {
                    "Export ZIP"
                } else {
                    "Enhanced ZIP"
                },
                |s| s.field.export(Output::Pack),
            ))
            .child(
                button("field.help", "?", false, |s| s.field.help = true)
                    .label("Field editor help"),
            );
        bar
    }
    fn layer_bar(&self) -> El {
        let l = self.layers;
        let mut tools = toolbar().gap(4.);
        for ((label, color), visible) in LAYERS.into_iter().zip([
            l.terrain, l.heights, l.exits, l.actors, l.codes, l.battle, l.zones, self.grid,
        ]) {
            tools = tools.child(
                control(format!("field.layer.{label}"), label, visible)
                    .grow(1.)
                    .gap(5.)
                    .px(6.)
                    .justify_center()
                    .child(el().size(7., 7.).radius(4.).fill(Color::srgb(if visible {
                        color
                    } else {
                        BORDER
                    })))
                    .child(txt(label, 12., if visible { TEXT } else { MUTED }))
                    .on_press(move |s: &mut Studio| {
                        let f = &mut s.field;
                        let flag = match label {
                            "Terrain" => &mut f.layers.terrain,
                            "Heights" => &mut f.layers.heights,
                            "Exits" => &mut f.layers.exits,
                            "Actors" => &mut f.layers.actors,
                            "Codes" => &mut f.layers.codes,
                            "Battle" => &mut f.layers.battle,
                            "Zones" => &mut f.layers.zones,
                            _ => {
                                f.grid = !f.grid;
                                return;
                            }
                        };
                        *flag = !*flag;
                        f.redraw();
                    }),
            );
        }
        tools
    }

    fn tools(&self, area: &Area) -> El {
        let cell = self.cursor.unwrap_or(self.cell);
        let (x, y) = area.column_row(cell);
        let code = if self.layers.heights {
            let [nw, ne, sw, se] = area.bundle.cells[cell].heights;
            format!("Heights {nw}, {ne} / {sw}, {se}")
        } else {
            code_label(area.bundle.codes[cell])
        };
        let mut tools = toolbar().gap(5.);
        if self.scene_active() {
            tools = tools
                .child(button("field.scene.top", "Top", false, |s| {
                    s.field.scene_top()
                }))
                .child(button("field.scene.iso", "Iso", false, |s| {
                    s.field.scene_iso()
                }))
                .child(button("field.scene.fit", "Fit", false, |s| {
                    s.field.scene_fit()
                }));
        } else {
            tools = tools
                .child(button("field.fit", "Fit", false, |s| s.field.camera.fit()))
                .child(
                    button("field.minus", "−", false, |s| {
                        s.field.zoom(s.field.camera.viewport * 0.5, 0.8)
                    })
                    .label("Zoom out"),
                )
                .child(txt(format!("{:.0}%", self.tile_scale(area)), 12., TEXT).w(46.))
                .child(
                    button("field.plus", "+", false, |s| {
                        s.field.zoom(s.field.camera.viewport * 0.5, 1.25)
                    })
                    .label("Zoom in"),
                );
        }
        tools = tools.child(
            button("field.scene.toggle", "3D", self.scene_active(), |s| {
                s.field.toggle_scene()
            })
            .label("Experimental 3D map and field entities"),
        );
        if let Some(brush) = self.brush {
            tools = tools.child(button(
                "field.stop",
                format!("Stop · {}", brush.label()),
                true,
                |s| s.field.brush = None,
            ));
        }
        tools.child(
            txt(format!("X {x}   Y {y}   ·   {code}"), 12., ACCENT)
                .truncate()
                .grow(1.)
                .min_w(0.),
        )
    }

    fn modal(&self, width: f32) -> El {
        let close = |s: &mut Studio| {
            s.field.help = false;
            s.field.confirmation = None;
        };
        let mut body = panel()
            .key("field.dialog")
            .role("dialog")
            .label("Field editor")
            .modal(true, close)
            .w(width.min(504.))
            .padding(18.)
            .gap(12.);
        if self.help {
            body = body.child(
                toolbar()
                    .child(txt("Editing a field", 17., TEXT))
                    .child(spacer())
                    .child(button("field.close", "Close", false, close)),
            );
            for (name, description) in [
                (
                    "Explore",
                    "Click to select a cell. Drag to pan, scroll to zoom, or double-click to zoom in. Arrow keys move one cell. Hold Shift to move ten. Home fits the map.",
                ),
                (
                    "Paint",
                    "Choose a code, height brush, tile or battle value. Start painting, then drag over cells. Undo restores the whole stroke. Escape ends paint mode. The middle or right button pans while painting.",
                ),
                (
                    "Actors and encounters",
                    "Select an actor in the list or on a cyan marker. Drag the marker in Actors to move by half cells. Battle values control reach. Encounter formations use the area's own enemy records.",
                ),
                (
                    "Preview a sprite",
                    "In Actors or Scenes, click a sprite. Compare the same step or elapsed time. Pause to edit. PNG + timing exports an indexed sheet and timing JSON. Import edited JSON on the same paused clip.",
                ),
                (
                    "3D view",
                    "Toggle 3D to orbit the current area's terrain with actors, exits, zones, battle values and cell codes. Drag to orbit, right-drag to pan, scroll to zoom. Click an actor or cell to select it; drag a selected actor in Actors to move it.",
                ),
                (
                    "Export and reopen",
                    "Export ZIP for Enhanced or an EMI copy of the complete archive. Switch to the matching area before importing either file. GLB carries terrain heights and actor positions. PNG includes the visible overlays.",
                ),
            ] {
                body = body.child(
                    col()
                        .w_full()
                        .gap(4.)
                        .child(txt(name, 14., ACCENT))
                        .child(txt(description, 13., MUTED).wrap()),
                );
            }
        } else {
            let (title, action, text) = match self.confirmation {
                Some(Confirmation::Reset) => (
                    "Reset this area?",
                    "Reset",
                    "Return all entries to the version you opened. Undo restores the edits.",
                ),
                _ => (
                    "Replace this area?",
                    "Replace",
                    "Importing replaces this area's unsaved changes and undo history. Cancel to export a copy first.",
                ),
            };
            body = body
                .child(txt(title, 16., TEXT))
                .child(txt(text, 13., MUTED).wrap())
                .child(
                    toolbar()
                        .child(spacer())
                        .child(button("field.cancel", "Cancel", false, close))
                        .child(primary("field.confirm", action, |s| s.field.confirm())),
                );
        }
        el().key("field.scrim")
            .pin(Some(0.), Some(0.), Some(0.), Some(0.))
            .fill(Color::BLACK.alpha(0.6))
            .center()
            .child(body)
    }

    pub fn view(&self, width: f32, height: f32) -> El {
        let test_width = if cfg!(target_arch = "wasm32") {
            0.
        } else {
            101.
        };
        let compact = width < 1080. + test_width;
        let narrow = width < 950. + test_width;
        let mut panel_view = col().min_h(0.).min_w(0.).grow(1.).h_full().gap(7.);
        if self.disc.is_some() {
            panel_view = panel_view.child(if narrow {
                self.narrow_header()
            } else {
                self.header(compact)
            });
        }
        let Some(doc) = &self.loaded else {
            let status = if self.message.is_empty() {
                "Loading field editor…"
            } else {
                &self.message
            };
            let mut empty = panel()
                .key("field.empty")
                .grow(1.)
                .w_full()
                .center()
                .gap(9.)
                .child(txt(status, 15., if self.error { DANGER } else { TEXT }).wrap());
            if !self.busy() {
                empty = empty.child(button("field.retry", "Read disc again", false, |s| {
                    s.field.disc = None;
                    s.field.attempted = false;
                }));
            }
            return panel_view.child(empty);
        };
        let area = &doc.area;
        let inspector = if compact {
            318.
        } else {
            (width * 0.28).clamp(336., 380.)
        };
        let map = || {
            self.motion_stage(narrow).unwrap_or_else(|| {
                panel()
                    .key("field.workspace")
                    .min_w(0.)
                    .h_full()
                    .grow(1.)
                    .padding(8.)
                    .gap(5.)
                    .child(if narrow {
                        row()
                            .h(34.)
                            .w_full()
                            .scroll_x()
                            .child(self.layer_bar().w(596.))
                    } else {
                        self.layer_bar()
                    })
                    .child(if self.scene_active() {
                        self.scene_canvas()
                    } else {
                        self.canvas(area)
                    })
                    .child(self.tools(area))
            })
        };
        let body = row()
            .key("field.content")
            .gap(9.)
            .w_full()
            .grow(1.)
            .min_h(0.);
        let body = if narrow {
            if self.inspecting {
                body.child(self.inspector(area, width))
            } else {
                body.child(map())
            }
        } else {
            body.child(map()).child(self.inspector(area, inspector))
        };
        let stats = format!(
            "{} × {}   ·   {} textured   ·   {} exit cells   ·   {} actors",
            area.width(),
            area.height(),
            area.textured,
            self.exits.len(),
            area.actor_list().len()
        );
        let hint = if narrow || self.motion.expanded {
            ""
        } else if self.brush.is_some() {
            "Drag to paint · Esc stops"
        } else {
            "Drag to pan · Scroll to zoom"
        };
        let mut footer = row()
            .key("field.footer")
            .w_full()
            .gap(10.)
            .items_center()
            .h(if height < 590. { 20. } else { 24. });
        footer = if self.message.is_empty() {
            footer
                .child(txt(stats, 12., MUTED).truncate().grow(1.).min_w(0.))
                .child(txt(hint, 12., MUTED))
        } else {
            footer.child(
                txt(&self.message, 13., if self.error { DANGER } else { ACCENT })
                    .truncate()
                    .grow(1.)
                    .min_w(0.),
            )
        };
        if doc.dirty {
            let caption = match self.change_count {
                0 => "Unsaved reset".into(),
                1 => "1 edited entry".into(),
                n => format!("{n} edited entries"),
            };
            footer = footer.child(txt(caption, 12., GOLD).key("field.unsaved"));
        }
        panel_view = panel_view.child(body).child(footer);
        if self.busy() {
            panel_view = panel_view.child(
                el().key("field.loading")
                    .pin(Some(0.), Some(0.), Some(0.), Some(0.))
                    .modal(false, |_: &mut Studio| {})
                    .fill(Color::BLACK.alpha(0.3)),
            );
        }
        if self.confirmation.is_some() || self.help {
            panel_view = panel_view.child(self.modal(width));
        }
        panel_view
    }
}
