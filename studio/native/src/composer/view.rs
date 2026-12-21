use super::{
    Composer, Export, Layer, Sequence,
    catalog::Group,
    edit::Field,
    files::{Pick, Picker},
    model::{self, BLENDS, ENDS, PARAMETERS, SIZES},
};
use crate::{Project, Studio, Tab, ui::*};
use rune::{Color, Cursor, Cx, El, Phase, ScrollSpec, col, el, row, spacer};
use std::path::Path;

fn name(id: &str) -> String {
    match id {
        "original" => "Original",
        "control" => "Control",
        "plain" => "MMPX 4×",
        "disc-extra" => "Enhanced 4×",
        "source-over" => "Normal",
        "lighter" => "Add",
        "hold" => "Hold last frame",
        "stop" => "Hide",
        "loop" => "Loop",
        "master" => "Master",
        other => crate::label(other),
    }
    .to_owned()
}

fn options(ids: &[&str]) -> Vec<(String, String)> {
    ids.iter().map(|&id| (id.into(), name(id))).collect()
}

fn heading(label: &str) -> El {
    txt(label, 13., ACCENT).h(20.)
}

impl Composer {
    fn field(&self, field: Field, value: String, label: &str) -> El {
        let text = self
            .draft
            .as_ref()
            .filter(|(k, _)| *k == field)
            .map_or(value.as_str(), |(_, text)| text);
        search(
            format!("composer.{field:?}"),
            text,
            label,
            move |s, text| s.composer.input(field, text),
        )
        .on_focus_change(move |s: &mut Studio, focused, _| {
            let c = &mut s.composer;
            if !focused && c.draft.as_ref().is_some_and(|(key, _)| *key == field) {
                c.commit();
            }
        })
        .on_submit(|s: &mut Studio, _| s.composer.commit())
        .px(7.)
    }

    fn numbers(&self, l: &Layer, a: usize, b: usize) -> El {
        let mut pair = row().gap(8.).w_full();
        for id in [a, b] {
            let p = &PARAMETERS[id];
            let value = model::round((p.read)(l)).to_string();
            pair = pair.child(
                col()
                    .grow(1.)
                    .w(0.)
                    .gap(3.)
                    .child(txt(p.label, 11., MUTED))
                    .child(self.field(Field::Number(id), value, p.label).w_full()),
            );
        }
        pair
    }

    fn percent(&self, l: &Layer, id: usize) -> El {
        let parameter = &PARAMETERS[id];
        let value = (parameter.read)(l);
        toolbar()
            .gap(5.)
            .child(
                txt(
                    parameter.label.split(' ').next().unwrap_or_default(),
                    12.,
                    MUTED,
                )
                .w(49.),
            )
            .child(
                slider(
                    format!("composer.level.{id}"),
                    value as f32,
                    0.,
                    100.,
                    move |s, v| {
                        s.composer
                            .layer(|layer| (PARAMETERS[id].write)(layer, f64::from(v.round())));
                    },
                )
                .label(parameter.label)
                .grow(1.),
            )
            .child(txt(format!("{value:.0}%"), 12., TEXT).w(37.))
    }

    fn related(&self, root: &Path, l: &Layer) -> Option<El> {
        let a = &self.library.assets[&l.asset];
        let data = l.asset.split_once(':')?.1;
        let (label, route) = match a.group {
            Group::Sprite => (
                "Open Sprites",
                format!("sprites?sheet={data}&clip={}", l.clip),
            ),
            Group::Texture => (
                "Open Textures",
                format!("textures?key={data}&edition={}", l.right),
            ),
            Group::Spell | Group::Palette => (
                "Open Effects",
                format!("effects?spell={}", self.library.spells.get(&l.asset)?),
            ),
            Group::Field | Group::Scene => (
                "Open Scenes",
                format!("scenes?scene={}&a={}&b={}", l.asset, l.left, l.right),
            ),
            Group::Audio => {
                let path = a.path(root, "original").or_else(|| a.path(root, ""))?;
                return Some(button(
                    "composer.related",
                    "Open Audio",
                    false,
                    move |s| match s.audio.open_path(&s.project, &path) {
                        Ok(()) => s.switch(Tab::Audio),
                        Err(error) => s.error(error),
                    },
                ));
            }
            Group::Import => return None,
        };
        Some(button("composer.related", label, false, move |s| {
            s.navigate(&route)
        }))
    }

    fn animation(&self, l: &Layer) -> El {
        let Some(sheet) = self.runtime.sheets.get(&l.asset) else {
            return txt("Loading sprite frames…", 12., MUTED);
        };
        let seq = Sequence::new(sheet, l.clip);
        let pose = seq.pose(l, self.scene.time);
        let frame = pose.unwrap_or(seq.from);
        let last = seq.from + seq.times.len() - 1;
        let mut clips = vec![("-1".to_owned(), "Whole sheet".to_owned())];
        clips.extend(
            self.library.assets[&l.asset]
                .motions()
                .iter()
                .enumerate()
                .map(|(i, m)| {
                    (
                        i.to_string(),
                        format!("{} · {}f", m.name, m.to - m.from + 1),
                    )
                }),
        );
        let label = clips
            .get((l.clip + 1) as usize)
            .unwrap_or(&clips[0])
            .1
            .clone();
        let info = pose.map_or_else(
            || "Clip complete".to_owned(),
            |i| {
                format!(
                    "{} / {} · {} ms · Frame {}",
                    i - seq.from + 1,
                    seq.times.len(),
                    sheet.frames[i].duration,
                    i + 1
                )
            },
        );
        col()
            .gap(3.)
            .w_full()
            .child(heading("Animation"))
            .child(
                select("composer.clip", label, clips, |s, v| {
                    if let Ok(i) = v.parse() {
                        s.composer.clip(i);
                    }
                })
                .w_full(),
            )
            .child(
                toolbar()
                    .child(
                        button("composer.frame.back", "‹", false, move |s| {
                            s.composer.frame(frame.saturating_sub(1))
                        })
                        .label("Previous frame"),
                    )
                    .child(
                        slider(
                            "composer.frame",
                            frame as f32,
                            seq.from as f32,
                            last as f32,
                            |s, v| s.composer.frame(v.round() as usize),
                        )
                        .grow(1.),
                    )
                    .child(
                        button("composer.frame.next", "›", false, move |s| {
                            s.composer.frame((frame + 1).min(last))
                        })
                        .label("Next frame"),
                    ),
            )
            .child(txt(info, 11., MUTED).truncate())
    }

    fn inspector(&self, root: &Path) -> El {
        let card = panel()
            .key("composer.inspector-card")
            .h_full()
            .w(if self.compact { 254. } else { 268. })
            .padding(10.)
            .gap(6.);
        let Some(l) = self.scene.current() else {
            return card
                .child(txt("Inspector", 16., TEXT))
                .child(txt("Select a layer or add one from the library.", 13., MUTED).wrap());
        };
        let a = &self.library.assets[&l.asset];
        let mut controls = col()
            .key(format!(
                "composer.inspector.{}.{}",
                self.scene.selected, l.asset
            ))
            .w_full()
            .grow(1.)
            .min_h(0.)
            .scroll(ScrollSpec::default())
            .gap(8.)
            .child(txt(&a.title, 15., TEXT).truncate())
            .child(txt(&a.detail, 12., MUTED).wrap());
        if a.group == Group::Sprite {
            controls = controls.child(self.animation(l));
        }
        let variants = a.variants();
        if variants.len() > 1 {
            for (side, id) in [("A", &l.left), ("B", &l.right)] {
                controls = controls.child(
                    toolbar().child(txt(side, 13., ACCENT)).child(
                        select(
                            format!("composer.variant.{side}"),
                            name(id),
                            options(&variants),
                            move |s, v| {
                                s.composer.layer(|layer| {
                                    if side == "A" {
                                        layer.left = v
                                    } else {
                                        layer.right = v
                                    }
                                })
                            },
                        )
                        .grow(1.),
                    ),
                );
            }
        }
        if let Some(link) = self.related(root, l) {
            controls = controls.child(link.w_full());
        }
        if !a.audio() {
            controls = controls
                .child(heading("Transform"))
                .child(self.numbers(l, 0, 1))
                .child(self.numbers(l, 2, 3))
                .child(
                    toolbar()
                        .gap(5.)
                        .child(
                            button("composer.center", "Center", false, |s| {
                                s.composer.layer(|l| {
                                    l.x = 0.;
                                    l.y = 0.;
                                })
                            })
                            .grow(1.),
                        )
                        .child(
                            button("composer.flip", "Flip X", l.flip, |s| {
                                s.composer.layer(|l| l.flip = !l.flip)
                            })
                            .grow(1.),
                        )
                        .child(
                            button("composer.mirror", "Flip Y", l.mirror, |s| {
                                s.composer.layer(|l| l.mirror = !l.mirror)
                            })
                            .grow(1.),
                        ),
                )
                .child(
                    toolbar().child(txt("Blend", 12., MUTED)).child(
                        select(
                            "composer.blend",
                            name(&l.blend),
                            options(&BLENDS),
                            |s, id| s.composer.layer(|l| l.blend = id),
                        )
                        .grow(1.),
                    ),
                )
                .child(self.percent(l, 4));
        }
        if a.audio() || a.video() {
            controls = controls.child(self.percent(l, 5));
        }
        let mut timing = toolbar().child(heading("Timing")).child(spacer());
        let duration = self
            .runtime
            .duration(root, &self.library.assets, &self.scene);
        if let Some(d) = duration {
            timing = timing.child(button("composer.fit", "Fit duration", false, move |s| {
                s.composer.fit(d)
            }));
        }
        controls = controls.child(timing);
        if let Some(d) = duration {
            controls = controls.child(txt(
                format!("{d:.3} s source · {:.2} s at {}×", d / l.rate, l.rate),
                11.,
                MUTED,
            ));
        }
        controls = controls
            .child(self.numbers(l, 6, 7))
            .child(self.numbers(l, 8, 9))
            .child(self.numbers(l, 10, 11))
            .child(txt("Length 0 fills the remaining scene.", 11., MUTED))
            .child(
                toolbar().child(txt("At end", 12., MUTED)).child(
                    select("composer.end", name(&l.end), options(&ENDS), |s, id| {
                        s.composer.layer(|l| l.end = id)
                    })
                    .grow(1.),
                ),
            );
        card.child(
            toolbar()
                .child(txt("Inspector", 16., TEXT))
                .child(spacer())
                .child(button("composer.reset", "Reset", false, |s| {
                    s.composer.reset()
                })),
        )
        .child(controls)
    }

    fn header(&self) -> El {
        let mut bar = toolbar()
            .key("composer.header")
            .gap(6.)
            .child(button("composer.new", "New", false, |s| {
                let c = &mut s.composer;
                c.replace(Default::default());
                c.inspector = false;
                c.notice("Add a layer or undo to restore the previous scene");
            }))
            .child(button("composer.open", "Open", false, |s| {
                s.composer.pause();
                s.composer.picker = Some(Picker::new(Pick::Scene));
            }))
            .child(primary("composer.save", "Save", |s| s.composer.save()))
            .child(button(
                "composer.undo",
                "Undo",
                !self.undo.is_empty(),
                |s| s.composer.history(false),
            ))
            .child(button(
                "composer.redo",
                "Redo",
                !self.redo.is_empty(),
                |s| s.composer.history(true),
            ))
            .child(spacer());
        if self.compact {
            bar = bar
                .child(button(
                    "composer.library",
                    "Library",
                    !self.inspector,
                    |s| s.composer.inspector = false,
                ))
                .child(button(
                    "composer.inspector",
                    "Inspector",
                    self.inspector,
                    |s| s.composer.inspector = true,
                ))
                .child(spacer());
        }
        bar.child(button("composer.help", "Help", false, |s| {
            s.composer.help = true
        }))
        .child(button("composer.png", "PNG", false, |s| {
            s.composer.request_export(Export::Png)
        }))
        .child(button("composer.webm", "WebM", false, |s| {
            s.composer.request_export(Export::Prepare)
        }))
    }

    fn stage(&self) -> El {
        let scene = &self.scene;
        let mut tools = toolbar().key("composer.stage-tools").gap(5.);
        for (mode, caption) in [("A", "A"), ("split", "Wipe"), ("B", "B")] {
            tools = tools.child(button(
                format!("composer.view.{mode}"),
                caption,
                scene.view == mode,
                move |s| s.composer.edit(|v| v.view = mode.into()),
            ));
        }
        let [r, g, b, _] = model::rgb(&scene.color).unwrap_or_default();
        let color = u32::from_be_bytes([0, r, g, b]);
        let sizes = SIZES
            .iter()
            .map(|&v| (v.to_owned(), v.replace('x', " × ")))
            .collect();
        tools = tools
            .child(spacer())
            .child(
                el().size(16., 16.)
                    .radius(4.)
                    .fill(Color::srgb(color))
                    .border(1., Color::srgb(BORDER)),
            )
            .child(
                self.field(Field::Color, scene.color.clone(), "Background")
                    .w(82.),
            )
            .child(
                select(
                    "composer.size",
                    scene.resolution.replace('x', " × "),
                    sizes,
                    |s, id| s.composer.edit(|v| v.resolution = id),
                )
                .w(137.),
            )
            .child(button("composer.smooth", "Smooth", scene.smooth, |s| {
                s.composer.edit(|v| v.smooth = !v.smooth)
            }));
        let image = self.runtime.output.as_ref().map_or_else(el, picture);
        let stage = image
            .key("composer.canvas")
            .focusable(true)
            .label("Scene · Drag or use arrows to position the selected layer")
            .w_full()
            .h(0.)
            .min_h(0.)
            .grow(1.)
            .cursor(Cursor::Grab)
            .fill(Color::srgb(BG))
            .on_drag(|s: &mut Studio, d, tx| {
                if matches!(d.phase, Phase::Down) {
                    tx.focus("composer.canvas", false);
                }
                s.composer.drag(d, None);
            })
            .on_key(|s: &mut Studio, event, _| s.composer.nudge(event));
        let mut body = panel()
            .w_full()
            .min_h(0.)
            .grow(1.)
            .padding(8.)
            .gap(5.)
            .child(tools)
            .child(stage);
        if scene.view == "split" {
            body = body.child(
                row()
                    .key("composer.divider")
                    .gap(8.)
                    .items_center()
                    .child(txt("A", 12., ACCENT))
                    .child(
                        slider("composer.wipe", scene.split as f32, 0., 100., |s, v| {
                            s.composer.edit(|scene| scene.split = f64::from(v))
                        })
                        .grow(1.),
                    )
                    .child(txt("B", 12., ACCENT)),
            );
        }
        let message = if self.runtime.loading {
            "Loading media…"
        } else if let Some(warning) = &self.runtime.warning {
            warning
        } else if self.message.is_empty() {
            "Drag a layer on the canvas to move it. Drag its track to change the start."
        } else {
            &self.message
        };
        body.child(
            txt(message, 12., if self.error { DANGER } else { MUTED })
                .key("composer.hint")
                .truncate()
                .w_full(),
        )
    }
    fn track(&self, index: usize, l: &Layer) -> El {
        let scene = &self.scene;
        let a = &self.library.assets[&l.asset];
        let active = index as i32 == scene.selected;
        let fraction = |t: f64| (t / scene.duration).clamp(0., 1.) as f32;
        let start = fraction(l.start);
        let end = fraction(l.until(scene.duration));
        let cursor = fraction(scene.time);
        let color = if l.hidden {
            RAISED
        } else if a.audio() {
            0x644d31
        } else if a.group.backdrop() {
            0x344658
        } else {
            0x48426e
        };
        let title = a
            .motions()
            .get(l.clip as usize)
            .map_or(a.title.as_str(), |m| &m.name);
        let track = format!(
            "{title} · {:.2} s",
            (l.until(scene.duration) - l.start).max(0.)
        );
        let fill = |size| el().w(0.).grow(size);
        let lane = row()
            .key(format!("composer.lane.{index}"))
            .role("slider")
            .label(format!("Start {} at {:.3} s", a.title, l.start))
            .h(26.)
            .w(0.)
            .grow(1.)
            .cursor(Cursor::Grab)
            .fill(Color::srgb(BG))
            .radius(4.)
            .child(fill(start))
            .child(
                row()
                    .w(0.)
                    .grow(end - start)
                    .h_full()
                    .items_center()
                    .clip_rounded(4.)
                    .fill(Color::srgb(color))
                    .child(
                        txt(
                            format!("  {track}"),
                            11.5,
                            if l.hidden { MUTED } else { TEXT },
                        )
                        .truncate()
                        .min_w(0.),
                    ),
            )
            .child(fill(1. - end))
            .child(
                row()
                    .absolute(0., 0.)
                    .w_full()
                    .h_full()
                    .child(fill(cursor))
                    .child(el().w(2.).h_full().fill(Color::srgb(GOLD)))
                    .child(fill(1. - cursor)),
            )
            .on_drag(move |s: &mut Studio, d, _| s.composer.drag(d, Some(index)));
        row()
            .w_full()
            .items_center()
            .h(31.)
            .gap(5.)
            .child(
                button(
                    format!("composer.visible.{index}"),
                    if l.hidden { "Off" } else { "On" },
                    !l.hidden,
                    move |s| {
                        s.composer.edit(|scene| {
                            if let Some(l) = scene.layers.get_mut(index) {
                                l.hidden = !l.hidden;
                            }
                        });
                    },
                )
                .w(41.)
                .px(4.)
                .label(format!("Toggle {}", a.title))
                .h(26.),
            )
            .child(
                button(
                    format!("composer.layer.{index}"),
                    &a.title,
                    active,
                    move |s| s.composer.select_layer(index),
                )
                .w(114.)
                .px(5.)
                .h(26.),
            )
            .child(lane)
    }

    fn timeline(&self) -> El {
        let scene = &self.scene;
        let mut transport = toolbar()
            .gap(5.)
            .child(
                button("composer.rewind", "↤", false, |s| s.composer.seek(0.))
                    .label("Rewind")
                    .px(8.),
            )
            .child(
                primary(
                    "composer.play",
                    if self.playing { "Pause" } else { "Play" },
                    |s| s.composer.toggle(),
                )
                .w(58.)
                .px(6.),
            )
            .child(
                button("composer.loop", "Loop", scene.repeat, |s| {
                    s.composer.edit(|v| v.repeat = !v.repeat)
                })
                .px(7.),
            )
            .child(txt(format!("{:.2} /", scene.time), 12., TEXT))
            .child(
                self.field(
                    Field::Duration,
                    scene.duration.to_string(),
                    "Scene duration",
                )
                .w(59.),
            )
            .child(txt("s", 12., MUTED))
            .child(spacer());
        if scene.current().is_some() {
            transport = transport
                .child(
                    button("composer.raise", "↑", false, |s| s.composer.reorder(1))
                        .label("Move layer up")
                        .px(7.),
                )
                .child(
                    button("composer.lower", "↓", false, |s| s.composer.reorder(-1))
                        .label("Move layer down")
                        .px(7.),
                )
                .child(
                    button("composer.duplicate", "Duplicate", false, |s| {
                        s.composer.duplicate()
                    })
                    .px(7.),
                )
                .child(button("composer.remove", "Remove", false, |s| s.composer.remove()).px(7.));
        }
        let ruler = row()
            .w_full()
            .items_center()
            .gap(5.)
            .child(txt(super::count_label(scene.layers.len(), "layer"), 12., ACCENT).w(160.))
            .child(
                slider(
                    "composer.time",
                    scene.time as f32,
                    0.,
                    scene.duration as f32,
                    |s, v| s.composer.seek(f64::from(v)),
                )
                .grow(1.),
            );
        let mut tracks = col()
            .key("composer.tracks")
            .scroll(ScrollSpec::default())
            .w_full()
            .min_h(0.)
            .grow(1.);
        for (index, l) in scene.layers.iter().enumerate().rev() {
            tracks = tracks.child(self.track(index, l));
        }
        if scene.layers.is_empty() {
            tracks = tracks.child(
                txt(
                    "Choose a library asset or import media to start.",
                    13.,
                    MUTED,
                )
                .wrap(),
            );
        }
        panel()
            .h(182.)
            .w_full()
            .padding(8.)
            .gap(3.)
            .child(transport)
            .child(ruler)
            .child(tracks)
    }

    fn guide(&self) -> El {
        let mut guide = panel()
            .w(460.)
            .padding(18.)
            .gap(10.)
            .label("Using Composer")
            .role("dialog")
            .modal(true, |s: &mut Studio| s.composer.help = false)
            .child(
                toolbar()
                    .child(txt("Using Composer", 17., TEXT))
                    .child(spacer())
                    .child(button("composer.help.close", "Close", false, |s| {
                        s.composer.help = false
                    })),
            );
        for (title, description) in [
            (
                "Build a scene",
                "Choose a library entry to add a layer. Area backdrops and scenes go behind other layers. Spell footage includes the battle scene. Import PNG, JPEG, WebP, audio, WebM or MP4 files.",
            ),
            (
                "Animate and compare",
                "Select a track, then drag on the canvas or nudge with the arrow keys. Hold Shift to move ten pixels. Drag a track to set its start. Choose two editions and use Wipe to compare them.",
            ),
            (
                "Time your layers",
                "Space plays or pauses. Animation frame controls set the sprite pose at the current time. Offset is measured in source seconds. Length 0 extends to the end of the scene.",
            ),
            (
                "Save and export",
                "Save creates an editable JSON scene with embedded imports. PNG captures the visible view. WebM records one pass with all audible layers. Keep the editor visible until recording ends.",
            ),
        ] {
            guide = guide
                .child(heading(title))
                .child(txt(description, 13., MUTED).wrap());
        }
        el().pin(Some(0.), Some(0.), Some(0.), Some(0.))
            .fill(Color::BLACK.alpha(0.65))
            .center()
            .child(guide)
    }

    pub fn view(&self, _cx: &mut Cx<Studio>, project: &Project) -> El {
        if !self.started {
            return panel().key("composer.loading").center().grow(1.).child(txt(
                "Loading Composer library…",
                16.,
                MUTED,
            ));
        }
        let mut body = row()
            .key("composer.body")
            .w_full()
            .grow(1.)
            .min_h(0.)
            .gap(10.);
        if !self.compact || !self.inspector {
            body = body.child(self.library_view());
        }
        body = body.child(
            col()
                .key("composer.preview")
                .grow(1.)
                .min_w(0.)
                .h_full()
                .gap(8.)
                .child(self.stage())
                .child(self.timeline()),
        );
        if !self.compact || self.inspector {
            body = body.child(self.inspector(&project.root));
        }
        let mut editor = col()
            .grow(1.)
            .min_w(0.)
            .min_h(0.)
            .h_full()
            .gap(7.)
            .on_layout_tx(|s: &mut Studio, [_, _, w, _], _| s.composer.compact = w < 1080.)
            .child(self.header())
            .child(body);
        if self.help {
            editor = editor.child(self.guide());
        }
        if self.busy() {
            let mut overlay = col()
                .key("composer.busy")
                .pin(Some(0.), Some(0.), Some(0.), Some(0.))
                .modal(false, |_: &mut Studio| {})
                .fill(Color::BLACK.alpha(0.1));
            if let Some(export) = &self.export {
                let mut status = toolbar()
                    .fill(Color::srgb(PANEL))
                    .px(10.)
                    .child(txt(&self.message, 13., ACCENT))
                    .child(spacer())
                    .child(txt(
                        format!("{:.2} / {:.2} s", self.scene.time, self.scene.duration),
                        13.,
                        TEXT,
                    ));
                if !matches!(export, Export::Finishing(_)) {
                    status = status.child(button("composer.stop", "Stop", true, |s| {
                        s.composer.stop_export()
                    }));
                }
                overlay = overlay.child(status);
            }
            editor = editor.child(overlay);
        }
        editor
    }
}
