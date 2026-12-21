use super::{Browser, Page, Play, count_label};
use crate::{Studio, Tab, label, ui::*};
use rune::{Color, El, GrowthSpec, ScrollSpec, col, row, spacer};

fn inactive(label: &str) -> El {
    col().h(30.).px(10.).center().child(txt(label, 13., MUTED))
}

impl Browser {
    fn entry(&self, index: usize) -> El {
        let i = self.visible[index];
        let asset = &self.assets[i];
        let active = self.selected == Some(i);
        row()
            .key(format!("play.asset.{}", asset.id))
            .role("button")
            .label(&asset.name)
            .h(48.)
            .w_full()
            .px(9.)
            .radius(6.)
            .items_center()
            .gap(7.)
            .fill(Color::srgb(if active { BORDER } else { PANEL }))
            .hover_fill(Color::srgb(RAISED))
            .on_press(move |s: &mut Studio| s.play.select_draw(|b| b.select(i)))
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .gap(3.)
                    .child(
                        txt(&asset.name, 14., if active { ACCENT } else { TEXT }).truncate_fade(),
                    )
                    .child(
                        txt(
                            asset
                                .address()
                                .unwrap_or_else(|| format!("{} · {}", asset.kind, asset.id)),
                            11.5,
                            MUTED,
                        )
                        .truncate_fade(),
                    ),
            )
            .child(txt(
                asset.keys.len().to_string(),
                12.,
                if active { ACCENT } else { MUTED },
            ))
    }
}

impl Play {
    pub(in crate::play) fn set_browser(&self) -> El {
        let browser = self.bindings.as_ref().unwrap();
        let mut kinds = vec![(String::new(), "All kinds".to_owned())];
        kinds.extend(
            browser
                .kinds
                .keys()
                .map(|kind| (kind.clone(), kind.clone())),
        );
        let list_key = format!("play.results.{}", browser.generation);
        let position = browser
            .selected
            .and_then(|selected| browser.visible.iter().position(|&i| i == selected))
            .unwrap_or_default();
        let mut results = col()
            .key(&list_key)
            .on_mount_any(move |tx| {
                tx.scroll_to_instant(
                    list_key.clone(),
                    0.,
                    position.saturating_sub(1) as f32 * 51.,
                );
            })
            .w_full()
            .grow(1.)
            .min_h(0.)
            .scroll(ScrollSpec::default());
        if browser.visible.is_empty() {
            results = results
                .child(txt("No matching sets.", 13., MUTED))
                .child(button(
                    "play.reset.filter",
                    if browser.kind.is_empty() {
                        "Clear search"
                    } else {
                        "Search all kinds"
                    },
                    false,
                    |s| s.play.select_draw(Browser::reset_filter),
                ));
        } else {
            results = results.child(
                col()
                    .w_full()
                    .gap(3.)
                    .growth(GrowthSpec::default())
                    .virtual_rows(
                        browser.visible.len(),
                        48.,
                        |s: &Studio, i| {
                            let b = s.play.bindings.as_ref().unwrap();
                            b.assets[b.visible[i]].id.as_str().into()
                        },
                        |s: &Studio, i| s.play.bindings.as_ref().unwrap().entry(i),
                    ),
            );
        }
        let mut sidebar = panel()
            .w(279.)
            .padding(10.)
            .gap(8.)
            .child(
                select(
                    "play.kind",
                    if browser.kind.is_empty() {
                        "All kinds"
                    } else {
                        &browser.kind
                    },
                    kinds,
                    |s, kind| {
                        s.play.select_draw(|b| {
                            b.kind = kind;
                            b.query.clear();
                            b.filter();
                        })
                    },
                )
                .w_full(),
            )
            .child(
                search(
                    "play.search",
                    &browser.query,
                    if browser.kind == "Letter" {
                        "Letter (case sensitive) or ID"
                    } else {
                        "Search by name or ID"
                    },
                    |s, q| {
                        s.play.select_draw(|b| {
                            b.query = q;
                            b.filter();
                        })
                    },
                )
                .w_full(),
            )
            .child(
                row()
                    .w_full()
                    .child(txt(count_label(browser.visible.len(), "set"), 12., MUTED))
                    .child(spacer())
                    .child(txt("Draws", 12., MUTED)),
            )
            .child(results);
        if let Some(asset) = browser.asset()
            && let Some(sheet) = asset.sheet.clone()
            && let Some(reference) = &browser.reference
            && let Some(image) = &reference.image
        {
            sidebar = sidebar.child(
                row()
                    .key("play.reference")
                    .w_full()
                    .h(100.)
                    .gap(10.)
                    .padding(8.)
                    .radius(6.)
                    .fill(Color::srgb(BG))
                    .items_center()
                    .child(picture(image).size(84., 84.))
                    .child(
                        col()
                            .grow(1.)
                            .min_w(0.)
                            .gap(6.)
                            .child(txt("Sprite example", 13., TEXT))
                            .child(txt(label(reference.edition), 12., ACCENT).truncate_fade())
                            .child(button("play.sheet", "Open sheet", false, move |s| {
                                if s.sprites.open_sheet(&sheet) {
                                    s.switch(Tab::Sprites);
                                } else {
                                    s.play.status = format!("Cannot open sprite sheet {sheet}");
                                }
                            })),
                    ),
            );
        }
        sidebar
    }

    fn set_treatment(&self, browser: &Browser, blocked: bool, changed: usize) -> El {
        let mut choices = self.edition_list();
        choices.insert(0, (String::new(), "Current mix".into()));
        let mut bar = toolbar().child(txt("Preview", 13., MUTED).w(58.)).child(
            select(
                "play.treatment",
                browser.candidate.map_or("Current mix", label),
                choices,
                |s, id| s.play.preview_set(&id),
            )
            .grow(1.)
            .min_w(0.),
        );
        if let Some(id) = browser.candidate
            && !blocked
        {
            bar = bar.child(primary("play.apply", "Apply set", move |s| {
                if let Err(e) = s.play.assign_set(Some(id)) {
                    s.play.status = e;
                }
            }));
        } else {
            bar = bar.child(inactive("Apply set"));
        }
        bar.child(if changed == 0 {
            inactive("Inherit set")
        } else {
            button("play.inherit", "Inherit set", false, |s| {
                if let Err(e) = s.play.assign_set(None) {
                    s.play.status = e;
                }
            })
        })
    }

    fn set_draw(&self, browser: &Browser, keys: &[usize], blocked: bool) -> El {
        let mut bar = toolbar()
            .child(txt(format!("{}/{}", browser.draw + 1, keys.len()), 12., MUTED).w(58.))
            .child(
                select_lazy(
                    "play.draw",
                    &self.key,
                    |s| {
                        let Some(browser) = &s.play.bindings else {
                            return Vec::new();
                        };
                        let Some(asset) = browser.asset() else {
                            return Vec::new();
                        };
                        asset
                            .keys
                            .iter()
                            .enumerate()
                            .map(|(i, &key)| (i.to_string(), browser.keys[key].clone()))
                            .collect()
                    },
                    |s, value| {
                        if let Ok(i) = value.parse() {
                            s.play.select_draw(|b| {
                                if b.asset().is_some_and(|asset| i < asset.keys.len()) {
                                    b.draw = i;
                                }
                            });
                        }
                    },
                )
                .grow(1.)
                .min_w(0.),
            );
        for (step, key, title) in [(-1, "prev", "‹"), (1, "next", "›")] {
            bar = bar.child(
                button(format!("play.draw.{key}"), title, false, move |s| {
                    s.play.select_draw(|b| {
                        if let Some(asset) = b.asset() {
                            b.draw = (b.draw as isize + step).rem_euclid(asset.keys.len() as isize)
                                as usize;
                        }
                    })
                })
                .w(30.),
            );
        }
        if blocked {
            bar.child(inactive("Preview only"))
        } else {
            bar.child(self.assignment(&self.key, true))
        }
    }

    pub(in crate::play) fn set_view(&self) -> El {
        #[cfg(target_arch = "wasm32")]
        if self.network.bindings.is_some() {
            return txt("Loading asset sets…", 14., MUTED);
        }
        let Some(browser) = &self.bindings else {
            return col()
                .gap(10.)
                .child(txt("No asset index for this edition.", 16., TEXT))
                .child(
                    txt(
                        "Install a matching bindings/index.json or use individual textures in Mix.",
                        13.,
                        MUTED,
                    )
                    .wrap(),
                )
                .child(button(
                    "play.reload.sets",
                    "Reload asset index",
                    false,
                    |s| s.play.select_page(Page::Sets),
                ));
        };
        let Some(asset) = browser.asset() else {
            return txt(
                "Search for a character, animation, map, spell, icon, letter or portrait.",
                14.,
                MUTED,
            )
            .wrap();
        };
        let disabled = browser.disabled(self);
        let conflicts = browser.conflicts(self);
        let blocked = !disabled.is_empty() || conflicts;
        let changed = asset
            .keys
            .iter()
            .filter(|&&key| self.textures.contains_key(&browser.keys[key]))
            .count();
        let mut body = col()
            .key("play.asset.details")
            .min_h(0.)
            .grow(1.)
            .gap(6.)
            .child(
                row()
                    .items_center()
                    .gap(9.)
                    .w_full()
                    .child(
                        txt(&asset.name, 18., TEXT)
                            .grow(1.)
                            .min_w(0.)
                            .truncate_fade(),
                    )
                    .child(
                        col()
                            .items_end()
                            .gap(2.)
                            .child(txt(
                                format!("Overrides   {changed} / {}", asset.keys.len()),
                                12.,
                                ACCENT,
                            ))
                            .children(asset.address().map(|addr| txt(addr, 11.5, MUTED))),
                    ),
            )
            .child(
                txt(
                    if asset.id == super::DRAFT {
                        "Set ZIP exports only these draws and their masks. Edits apply in every scene.".into()
                    } else {
                        format!(
                            "Edits apply in every scene. {} shared with other {} sets.",
                            count_label(asset.shared, "draw"),
                            asset.kind.to_lowercase()
                        )
                    },
                    12.,
                    MUTED,
                )
                .wrap(),
            );
        if !disabled.is_empty() {
            let names = disabled.iter().copied().collect::<Vec<_>>().join(", ");
            body = body.child(
                row()
                    .w_full()
                    .gap(8.)
                    .min_h(34.)
                    .items_center()
                    .child(
                        txt(format!("Disabled · {names}"), 12., GOLD)
                            .grow(1.)
                            .min_w(0.)
                            .wrap(),
                    )
                    .child(button("play.enable", "Enable groups", false, |s| {
                        s.play.enable_set_groups()
                    })),
            );
        }
        #[cfg(not(target_arch = "wasm32"))]
        if disabled.is_empty() && conflicts {
            body = body.child(
                toolbar()
                    .child(
                        txt("Local archives override this set.", 12., GOLD)
                            .grow(1.)
                            .min_w(0.)
                            .wrap(),
                    )
                    .child(button("play.edited", "Review edits", false, |s| {
                        s.play.select_page(Page::Edits)
                    })),
            );
        }
        let edition = browser.candidate.unwrap_or_else(|| self.effective());
        body.child(self.set_treatment(browser, blocked, changed))
            .child(self.set_draw(browser, &asset.keys, blocked))
            .child(
                row()
                    .w_full()
                    .gap(9.)
                    .child(txt(
                        format!("Legacy 1×   /   {}", label(edition)),
                        13.,
                        GOLD,
                    ))
                    .child(
                        txt(&self.pack, 12., MUTED)
                            .grow(1.)
                            .min_w(0.)
                            .truncate_fade(),
                    )
                    .child(txt(
                        if browser.candidate.is_some() || blocked {
                            "Preview"
                        } else {
                            "Current mix"
                        },
                        12.,
                        ACCENT,
                    )),
            )
            .child(self.comparison())
    }
}
