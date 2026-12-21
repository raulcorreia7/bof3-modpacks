use super::{
    FIELDS, GROUPS, Key, MODES, NEW, PAGE, PRESETS, Pair, RETAIL, STORY, Scenes, description,
    modes, title, toggles,
};
use crate::{Studio, ui::*};
use rune::{Color, El, col, row};

impl Scenes {
    fn header(&self, compact: bool) -> El {
        let groups = GROUPS
            .into_iter()
            .filter(|&g| {
                self.frames.iter().any(|f| f.group == g)
                    || (g == toggles::GROUP && self.filters.available())
            })
            .map(|g| (g.into(), g.into()))
            .collect();
        let mut bar = toolbar()
            .child(
                select("scenes.collection", self.group, groups, |s, value| {
                    if value == toggles::GROUP {
                        s.scenes.show_settings();
                    } else if let Some(group) = GROUPS.into_iter().find(|&g| g == value) {
                        s.scenes.collection(group);
                    }
                })
                .w(if compact { 145. } else { 166. }),
            )
            .child(
                search(
                    "scenes.search",
                    &self.search,
                    if compact {
                        "Find frame"
                    } else {
                        "Find scene, area or frame"
                    },
                    |s, text| {
                        s.scenes.search = text;
                        s.scenes.refresh();
                    },
                )
                .grow(1.)
                .min_w(0.),
            );
        let mut rows = col().w_full().gap(4.);
        if compact {
            bar = bar.child(button("scenes.more", "More", self.more, |s| {
                s.scenes.more ^= true
            }));
            rows = rows.child(bar);
            if !self.more {
                return rows;
            }
            bar = toolbar();
        } else {
            bar = bar.child(button("scenes.strip", "Filmstrip", self.strip, |s| {
                s.scenes.strip ^= true;
                s.scenes.request_images();
            }));
        }
        rows.child(
            bar.child(button(
                "scenes.starred",
                format!(
                    "Pinned · {}",
                    self.stars
                        .iter()
                        .filter(|&&i| self.frames[i].group == self.group)
                        .count()
                ),
                self.starred,
                |s| {
                    s.scenes.starred = !s.scenes.starred;
                    s.scenes.refresh();
                },
            ))
            .child(button("scenes.lock", "Keep zoom", self.lock_zoom, |s| {
                s.scenes.lock_zoom = !s.scenes.lock_zoom
            }))
            .child(button("scenes.reset", "Reset", false, |s| s.scenes.reset())),
        )
    }

    fn options(&self, width: f32) -> El {
        let mut bar = toolbar().gap(if width < 530. { 4. } else { 8. });
        if self.group == toggles::GROUP {
            let f = &self.filters;
            let scenes = std::iter::once(("".into(), "All scenes".into()))
                .chain(f.scenes.iter().map(|s| (s.clone(), s.clone())))
                .collect();
            let outcomes = ["", "changed", "identical", "resized"];
            bar = bar
                .child(
                    select_lazy(
                        "scenes.settings",
                        f.title(),
                        |s| s.scenes.filters.choices(),
                        |s, value| {
                            s.scenes.filters.select(value);
                            s.scenes.refresh();
                        },
                    )
                    .w(154.),
                )
                .child(
                    select(
                        "scenes.testscene",
                        if f.scene.is_empty() {
                            "All scenes"
                        } else {
                            &f.scene
                        },
                        scenes,
                        |s, scene| {
                            s.scenes.filters.scene = scene;
                            s.scenes.refresh();
                        },
                    )
                    .w(146.),
                );
            let mut rows = col().w_full().gap(4.);
            if width < 735. {
                rows = rows.child(bar);
                bar = toolbar().gap(4.);
            }
            bar = bar
                .child(
                    select(
                        "scenes.outcome",
                        if f.status.is_empty() {
                            "All outcomes"
                        } else {
                            f.status
                        },
                        outcomes
                            .into_iter()
                            .map(|v| {
                                (
                                    v.into(),
                                    if v.is_empty() { "All outcomes" } else { v }.into(),
                                )
                            })
                            .collect(),
                        move |s, status| {
                            s.scenes.filters.status = outcomes
                                .into_iter()
                                .find(|&o| o == status)
                                .unwrap_or_default();
                            s.scenes.refresh();
                        },
                    )
                    .w(if width < 430. { 128. } else { 156. }),
                )
                .child(button("scenes.revamponly", "Revamp only", f.revamp, |s| {
                    s.scenes.filters.revamp = !s.scenes.filters.revamp;
                    s.scenes.refresh();
                }));
            if !f.notes.is_empty() {
                let total = f.notes.len();
                bar = bar.child(button(
                    "scenes.notes",
                    format!("Note {}/{} ›", self.note + 1, total),
                    false,
                    move |s| {
                        s.scenes.note = (s.scenes.note + 1) % total;
                    },
                ));
            }
            return rows.child(bar);
        }
        for (i, id) in self.sides.into_iter().enumerate() {
            let options = std::iter::once((NEW.into(), "New · Revamp / Rework portraits".into()))
                .chain(MODES.into_iter().flat_map(|(group, ids)| {
                    ids.iter()
                        .copied()
                        .filter(|&v| self.available(v))
                        .map(move |v| (v.into(), format!("{} · {group}", title(v))))
                }))
                .collect();
            let caption = if id == NEW { "New · Auto" } else { title(id) };
            bar = bar.child(
                select(
                    format!("scenes.side{i}"),
                    format!("{}   {caption}", ["A", "B"][i]),
                    options,
                    move |s, value| {
                        if let Some(id) = modes().chain([NEW]).find(|&v| v == value) {
                            s.scenes.sides[i] = id;
                            s.scenes.refresh();
                        }
                    },
                )
                .w(((width - 76.) * 0.5).clamp(100., 175.)),
            );
            if i == 0 {
                bar = bar.child(button("scenes.swap", "Swap", false, |s| {
                    s.scenes.sides.swap(0, 1);
                    s.scenes.refresh();
                }));
            }
        }
        if width < 810. {
            return bar;
        }
        bar = bar.child(txt("vs New", 12., GOLD));
        for (id, name) in PRESETS {
            if self.available(id) {
                bar = bar.child(button(
                    format!("scenes.preset.{id}"),
                    name,
                    self.sides == [id, NEW],
                    move |s| {
                        s.scenes.sides = [id, NEW];
                        s.scenes.refresh();
                    },
                ));
            }
        }
        bar
    }
    fn filmstrip(&self) -> El {
        let mut strip = panel().w(219.).h_full().padding(8.).gap(5.);
        let pages = self.matched.len().div_ceil(PAGE).max(1);
        let page = self.position / PAGE;
        strip = strip.child(
            toolbar()
                .child(button("scenes.backpage", "‹", false, move |s| {
                    s.scenes.jump((page + pages - 1) % pages * PAGE)
                }))
                .child(txt(format!(" Page {} / {}", page + 1, pages), 12., MUTED).grow(1.))
                .child(button("scenes.nextpage", "›", false, move |s| {
                    s.scenes.jump((page + 1) % pages * PAGE)
                })),
        );
        let mut rows = col().w_full().gap(5.);
        for p in self.page() {
            let i = self.matched[p];
            let f = &self.frames[i];
            let selected = self.position == p;
            let (name, caption) = f.title.split_once('\n').unwrap_or((&f.title, ""));
            let image = f
                .pair(self.sides)
                .and_then(|pair| self.cache.get(&Key::Thumb(pair.paths[1].into())))
                .and_then(Option::as_ref);
            let name = if self.stars.contains(&i) {
                format!("• {name}")
            } else {
                name.into()
            };
            rows = rows.child(
                row()
                    .key(format!("scenes.shot{i}"))
                    .w_full()
                    .h(61.)
                    .gap(7.)
                    .radius(6.)
                    .items_center()
                    .padding(5.)
                    .fill(Color::srgb(if selected { RAISED } else { PANEL }))
                    .border(1., Color::srgb(if selected { ACCENT } else { BORDER }))
                    .on_press(move |s: &mut Studio| s.scenes.jump(p))
                    .child(
                        image
                            .map_or_else(|| row().fill(Color::srgb(BG)), picture)
                            .w(66.)
                            .h(48.),
                    )
                    .child(
                        col()
                            .grow(1.)
                            .min_w(0.)
                            .gap(4.)
                            .child(
                                txt(name, 13., if selected { ACCENT } else { TEXT })
                                    .w_full()
                                    .truncate(),
                            )
                            .child(txt(caption, 12., MUTED).w_full().truncate()),
                    ),
            );
        }
        strip.child(
            col()
                .key(format!("scenes.page.{page}"))
                .grow(1.)
                .min_h(0.)
                .w_full()
                .scroll(rune::ScrollSpec::default())
                .child(rows),
        )
    }

    fn detail(&self, i: usize, pair: &Pair, compact: bool, short: bool) -> El {
        let frame = &self.frames[i];
        let pinned = self.stars.contains(&i);
        let pad = if compact { 6. } else { 10. };
        let title = frame.title.replace('\n', " · ");
        let mut heading = toolbar().gap(if compact { 4. } else { 8. }).child(
            button("scenes.prev", "‹", false, |s| s.scenes.step(-1))
                .px(pad)
                .w(30.),
        );
        if !compact {
            heading = heading.child(txt(
                format!("{} / {}", self.position + 1, self.matched.len()),
                12.,
                MUTED,
            ));
        }
        heading = heading.child(
            button("scenes.next", "›", false, |s| s.scenes.step(1))
                .px(pad)
                .w(30.),
        );
        let label = if compact {
            select_lazy(
                "scenes.frame",
                &title,
                |s| {
                    let a = &s.scenes;
                    a.matched
                        .iter()
                        .enumerate()
                        .map(|(pos, &index)| {
                            (pos.to_string(), a.frames[index].title.replace('\n', " · "))
                        })
                        .collect()
                },
                |s, value| {
                    if let Ok(pos) = value.parse() {
                        s.scenes.jump(pos)
                    }
                },
            )
        } else {
            txt(&title, 15., TEXT).truncate()
        };
        heading = heading.child(label.help(title).grow(1.).min_w(0.)).child(
            button(
                "scenes.pin",
                if pinned { "Unpin" } else { "Pin" },
                pinned,
                move |s| {
                    let a = &mut s.scenes;
                    if !a.stars.remove(&i) {
                        a.stars.insert(i);
                    }
                    if a.starred {
                        a.refresh();
                    }
                },
            )
            .px(pad),
        );
        if self
            .pair_images()
            .is_some_and(|[a, b]| a.size() == b.size())
        {
            let gains = [0, 1, 8, 16, 32, 64];
            let caption = |gain| {
                if gain == 0 {
                    "B · Capture".to_string()
                } else {
                    format!("B · Δ ×{gain}")
                }
            };
            heading = heading.child(
                select(
                    "scenes.delta",
                    caption(self.gain),
                    gains
                        .into_iter()
                        .map(|g| (g.to_string(), caption(g)))
                        .collect(),
                    move |s, value| {
                        let Some(gain) = gains.into_iter().find(|g| g.to_string() == value) else {
                            return;
                        };
                        s.scenes.gain = gain;
                        s.scenes.update_difference();
                        if gain != 0 {
                            s.scenes.canvas.after();
                        }
                    },
                )
                .w(if compact { 108. } else { 134. }),
            );
        }
        let mut labels = toolbar().gap(if compact { 4. } else { 8. });
        for (n, name) in pair.labels.iter().enumerate() {
            let file = pair.paths[n].to_owned();
            let side = ["A", "B"][n];
            labels = labels
                .child(
                    txt(
                        format!("{side}   {name}"),
                        13.,
                        if n == 0 { GOLD } else { ACCENT },
                    )
                    .min_w(0.)
                    .grow(1.)
                    .help(*name)
                    .truncate(),
                )
                .child(
                    button(
                        format!("scenes.open{side}"),
                        format!("Open {side}"),
                        false,
                        move |s| s.open(&s.project.root.join(&file)),
                    )
                    .px(pad),
                );
        }
        let [a, b] = pair
            .paths
            .map(|file| self.cache.get(&Key::Full(file.into())));
        let content = match (a, b) {
            (Some(Some(a)), Some(Some(b))) => {
                let (w, h) = a.size();
                let (rw, rh) = b.size();
                if w * rh == rw * h {
                    let target = self.difference.as_ref().unwrap_or(b);
                    self.canvas
                        .view("scenes.compare", a, target, |s| &mut s.scenes.canvas)
                } else {
                    row()
                        .w_full()
                        .min_h(0.)
                        .grow(1.)
                        .gap(8.)
                        .children([a, b].map(|p| picture(p).w(0.).grow(1.).min_w(0.).h_full()))
                }
            }
            (Some(None), _) | (_, Some(None)) => col()
                .grow(1.)
                .gap(8.)
                .items_center()
                .justify_center()
                .child(txt(
                    "Capture unavailable. Check the gallery files.",
                    14.,
                    DANGER,
                ))
                .child(button("scenes.retry", "Retry", false, |s| {
                    s.scenes.cache.retry()
                })),
            _ => txt("Loading captures…", 14., MUTED).grow(1.),
        };
        let details = if self.difference.is_some() {
            format!(
                "B shows absolute RGB difference ×{} · Black means unchanged · Open B uses the source",
                self.gain
            )
        } else if let Some(t) = &frame.toggle {
            t.details()
        } else if self.group == RETAIL {
            frame.shots["fixed"].asset.clone()
        } else if self.group == STORY && self.sides.contains(&"disc") {
            frame
                .shots
                .get("disc")
                .filter(|s| s.asset.contains("retail frame"))
                .map_or_else(|| description("disc").into(), |s| s.asset.clone())
        } else if let Some(shot) = pair.stats
            && let (Some(pct), Some(peak)) = (shot.changed, shot.peak)
        {
            format!(
                "{pct:.2}% of pixels changed   ·   Peak Δ {peak}/255{}",
                if shot.blank {
                    "   ·   Black frame"
                } else {
                    ""
                }
            )
        } else {
            "Matched frame   ·   Drag the divider to compare".into()
        };
        let note_line = |note: String, color| {
            let line = txt(&note, 12., color).w_full();
            if short {
                line.truncate().help(note)
            } else {
                line.wrap()
            }
        };
        let mut detail = panel()
            .grow(1.)
            .min_w(0.)
            .min_h(0.)
            .h_full()
            .padding(if compact { 4. } else { 10. })
            .gap(4.)
            .child(heading)
            .child(labels)
            .child(content)
            .child(note_line(details, ACCENT));
        if let Some(t) = &frame.toggle
            && !t.note().is_empty()
        {
            detail = detail.child(note_line(t.note().into(), MUTED));
        } else if matches!(self.group, STORY | FIELDS) && !self.sides.contains(&"disc") {
            let [a, b] = self.sides.map(|id| description(frame.resolve(id)));
            let note = if a == b {
                a.into()
            } else {
                format!("A   {a}     B   {b}")
            };
            detail = detail.child(txt(&note, 12., MUTED).w_full().truncate().help(note));
        }
        detail
    }

    pub fn view(&self, width: f32, height: f32) -> El {
        #[cfg(target_arch = "wasm32")]
        if self.loading {
            return txt("Loading scene and setting indexes…", 14., MUTED);
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(error) = &self.error {
            return panel()
                .padding(15.)
                .child(txt(error, 14., DANGER).wrap())
                .child(button("scenes.catalog.retry", "Retry", false, |s| {
                    s.scenes.error = None;
                    s.scenes.loading = true;
                }));
        }
        let compact = width < 810.;
        let short = height < 560.;
        let mut layout = col()
            .on_layout_tx(move |s: &mut Studio, _, _| {
                if compact != s.scenes.compact {
                    s.scenes.compact = compact;
                    s.scenes.request_images();
                }
            })
            .h_full()
            .grow(1.)
            .min_h(0.)
            .min_w(0.)
            .gap(if short { 3. } else { 8. })
            .child(self.header(compact));
        if matches!(self.group, STORY | FIELDS | toggles::GROUP) {
            layout = layout.child(self.options(width));
        }
        if self.group == toggles::GROUP
            && let Some(note) = self.filters.notes.get(self.note)
        {
            layout = layout.child(txt(note, 12., MUTED).w_full().truncate().help(note.clone()));
        }
        let mut body = row().w_full().grow(1.).min_h(0.).min_w(0.).gap(10.);
        if let Some(&i) = self.matched.get(self.position)
            && let Some(pair) = self.frames[i].pair(self.sides)
        {
            if self.strip && !compact {
                body = body.child(self.filmstrip());
            }
            body = body.child(self.detail(i, &pair, compact, short));
        } else {
            let hint = if let Some(message) = &self.missing {
                message.clone()
            } else if self.frames.is_empty() {
                "No captures indexed. Build the scene gallery to compare frames.".to_owned()
            } else if self.group == toggles::GROUP && !self.filters.available() {
                "No setting tests indexed. Build the setting captures first.".to_owned()
            } else if self.group == toggles::GROUP && !self.filters.setting.is_empty() {
                format!(
                    "No setting comparison is available for {}.",
                    self.filters.setting
                )
            } else {
                "No matching pair. Clear the search, change the editions or reset filters."
                    .to_owned()
            };
            body = body.child(
                panel()
                    .grow(1.)
                    .padding(24.)
                    .child(txt(hint, 15., MUTED).w_full().wrap()),
            );
        }
        layout.child(body)
    }
}
