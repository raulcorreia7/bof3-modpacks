use super::{
    Compare, Side,
    loader::{Content, Preview},
};
use crate::{Studio, Tab, media, ui::*};
use rune::{El, ScrollSpec, col, row, spacer};

impl Compare {
    fn pin_row(&self, index: usize) -> El {
        let item = &self.rows[index];
        let pin = &item.pin;
        let mut line = row()
            .key(format!("compare.pin.{index}"))
            .h(48.)
            .w_full()
            .gap(4.)
            .items_center()
            .child(
                button(
                    format!("compare.include.{index}"),
                    if item.included { "✓" } else { "+" },
                    item.included,
                    move |s| {
                        let item = &mut s.compare.rows[index];
                        item.included = !item.included;
                    },
                )
                .w(30.)
                .px(2.)
                .help("Include this pin in the export selection"),
            )
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .gap(3.)
                    .child(
                        txt(&pin.label, 13., TEXT)
                            .truncate()
                            .help(pin.label.clone()),
                    )
                    .child(txt(pin.origin.label(), 12., MUTED)),
            );
        for side in Side::BOTH {
            let name = side.label();
            let selected = self.lanes[side as usize].index == Some(index);
            line = line.child(
                button(
                    format!("compare.pin.{index}.{name}"),
                    name,
                    selected,
                    move |s| {
                        s.compare.assign(side, Some(index));
                    },
                )
                .w(30.)
                .px(2.)
                .help(format!("Show on side {name}")),
            );
        }
        line.child(
            button(format!("compare.remove.{index}"), "×", false, move |s| {
                s.compare.remove(index);
            })
            .w(26.)
            .px(2.)
            .help("Remove from the pin tray"),
        )
    }

    fn tray(&self) -> El {
        let items = col()
            .w_full()
            .gap(4.)
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                self.rows.len(),
                48.,
                |_: &Studio, i| format!("compare.pin.{i}").into(),
                |s: &Studio, i| s.compare.pin_row(i),
            );
        let list = col()
            .key("compare.scroll")
            .w_full()
            .min_h(0.)
            .grow(1.)
            .scroll(ScrollSpec::default())
            .child(items);
        panel()
            .h_full()
            .padding(8.)
            .gap(6.)
            .child(
                toolbar()
                    .child(txt("Include", 13., MUTED))
                    .child(spacer())
                    .child(button("compare.every", "All", false, |s| {
                        for row in &mut s.compare.rows {
                            row.included = true;
                        }
                    }))
                    .child(button("compare.none", "None", false, |s| {
                        for row in &mut s.compare.rows {
                            row.included = false;
                        }
                    })),
            )
            .child(list)
    }

    fn lane(&self, side: Side) -> El {
        let name = side.label();
        let lane = &self.lanes[side as usize];
        let current = self.active(side);
        let caption = current.map_or("Choose a pin", |pin| pin.label.as_str());
        let picker = select_lazy(
            format!("compare.pin.{}", name),
            caption,
            |s| {
                s.compare
                    .rows
                    .iter()
                    .map(|r| (r.pin.id.clone(), r.pin.label.clone()))
                    .collect()
            },
            move |s, id| {
                let queue = &mut s.compare;
                if let Some(i) = queue.rows.iter().position(|r| r.pin.id == id) {
                    queue.assign(side, Some(i));
                }
            },
        )
        .grow(1.)
        .min_w(0.);
        let mut bar = toolbar().gap(5.).child(txt(name, 15., ACCENT));
        let Some(pin) = current else {
            return bar.child(picker);
        };
        let details = format!("{} · {}  {}", pin.origin.label(), pin.label, pin.detail);
        bar = bar.child(picker.help(details.trim()));
        let choices = pin.views();
        if choices.len() > 1 {
            let options = choices
                .iter()
                .map(|view| (view.label().into(), view.label().into()))
                .collect();
            bar = bar.child(
                select(
                    format!("compare.view.{name}"),
                    lane.view.label(),
                    options,
                    move |s, value| {
                        if let Some(&v) = choices.iter().find(|v| v.label() == value) {
                            s.compare.display(side, v);
                        }
                    },
                )
                .w(100.),
            );
        }
        bar.child(
            button(format!("compare.clear.{name}"), "×", false, move |s| {
                s.compare.assign(side, None)
            })
            .w(26.)
            .px(2.)
            .help(format!("Clear side {name}")),
        )
    }

    fn card(&self, side: Side) -> El {
        let mut pane = col().w_full().h_full().min_w(0.).gap(8.).center();
        let Some(pin) = self.active(side) else {
            pane = pane.child(txt(format!("Pin to {}", side.label()), 16., MUTED));
            if let Some(i) = self.lanes.iter().find_map(|l| l.index) {
                let views = self.rows[i].pin.views();
                if let [left, right, ..] = views.as_slice() {
                    let (a, b) = (*left, *right);
                    return pane.child(button(
                        "compare.pair",
                        "Compare versions",
                        false,
                        move |s| {
                            for (side, view) in [(Side::A, a), (Side::B, b)] {
                                s.compare.assign(side, Some(i));
                                s.compare.display(side, view);
                            }
                        },
                    ));
                }
            }
            return pane.child(txt("Select a file or use the pin tray.", 13., MUTED));
        };
        let preview = &self.lanes[side as usize].preview;
        if let Preview::Ready(Content::Image(p)) = preview {
            return picture(p).w_full().h_full();
        }
        if let Preview::Ready(Content::Video(_)) = preview {
            if let Some(frame) = self.movie.pixels() {
                return picture(frame).w_full().h_full();
            }
            if let Some(error) = self.movie.error() {
                return txt(error, 13., DANGER).wrap_anywhere();
            }
        }
        if !pin.detail.is_empty() {
            pane = pane.child(txt(&pin.detail, 13., TEXT).wrap_anywhere());
        }
        let info = match preview {
            Preview::Ready(Content::Header(data)) => txt(data, 13., MUTED).wrap_anywhere(),
            Preview::Ready(Content::Audio(clip)) => return pane.child(clip.view()),
            Preview::Error(message) => txt(message, 13., DANGER).wrap_anywhere(),
            _ => txt("Opening…", 13., MUTED),
        };
        pane.child(
            col()
                .w_full()
                .min_h(0.)
                .scroll(ScrollSpec::default())
                .child(info),
        )
    }

    fn stage(&self, compact: bool) -> El {
        if self.movie.active()
            && self
                .lanes
                .iter()
                .all(|l| l.index.is_none() || l.preview.video().is_some())
        {
            return self.movie.review(
                |s| &mut s.compare.movie,
                "compare.video",
                &self.canvas,
                |s| &mut s.compare.canvas,
            );
        }
        if let [
            Preview::Ready(Content::Image(a)),
            Preview::Ready(Content::Image(b)),
        ] = self.lanes.each_ref().map(|lane| &lane.preview)
        {
            let (w, h) = a.size();
            let (x, y) = b.size();
            if u64::from(w) * u64::from(y) == u64::from(h) * u64::from(x) {
                return self
                    .canvas
                    .view("compare.image", a, b, |s| &mut s.compare.canvas);
            }
        }
        let captions =
            Side::BOTH.map(|side| self.active(side).map_or("", |pin| pin.origin.label()));
        let cards = media::comparison(
            self.card(Side::A),
            self.card(Side::B),
            captions[0],
            captions[1],
        );
        if self.movie.active() && !self.listen_only {
            return self
                .movie
                .with_stage(|s| &mut s.compare.movie, cards.h(0.).grow(1.).min_h(0.));
        }
        if let Some(transport) = self.transport(compact) {
            return col()
                .w_full()
                .h_full()
                .gap(8.)
                .child(cards.h(0.).grow(1.).min_h(0.))
                .child(transport);
        }
        cards
    }

    fn start_view(&self) -> El {
        panel()
            .w_full()
            .h_full()
            .center()
            .gap(12.)
            .child(txt("Compare two versions", 22., TEXT))
            .padding(12.)
            .child(
                txt(
                    "Pin A or B from any tool, or choose local files for this session.",
                    14.,
                    MUTED,
                )
                .wrap_anywhere(),
            )
            .child(
                row()
                    .gap(8.)
                    .child(primary("compare.start.import", "Import files…", |s| {
                        s.compare.import()
                    }))
                    .child(button("compare.start.library", "Library", false, |s| {
                        s.switch(Tab::Library)
                    }))
                    .child(button("compare.start.textures", "Textures", false, |s| {
                        s.switch(Tab::Textures)
                    })),
            )
            .child(txt(&self.message, 13., GOLD).wrap_anywhere())
    }

    fn viewer(&self, compact: bool) -> El {
        let lanes = if compact {
            col()
                .w_full()
                .child(self.lane(Side::A))
                .child(self.lane(Side::B))
        } else {
            toolbar()
                .child(self.lane(Side::A).w(0.).grow(1.))
                .child(self.lane(Side::B).w(0.).grow(1.))
        };
        panel()
            .min_w(0.)
            .h_full()
            .grow(1.)
            .padding(8.)
            .gap(6.)
            .child(lanes)
            .child(col().w_full().min_h(0.).grow(1.).child(self.stage(compact)))
    }

    fn media_controls(&self) -> Option<El> {
        if !self.movie.active() || self.lanes.iter().all(|l| l.preview.audio().is_none()) {
            return None;
        }
        Some(segments(
            "compare.media",
            "Playback controls",
            &["Video", "Audio"],
            usize::from(self.listen_only),
            |s, i| {
                s.compare.movie.hide();
                s.compare.audio.reset();
                s.compare.listen_only = i == 1;
            },
        ))
    }

    pub fn view(&self, width: f32, _height: f32) -> El {
        if self.rows.is_empty() {
            return self.start_view();
        }
        let open = self.tray_open.unwrap_or(width >= 950.);
        let overlay = open && width < 890.;
        let compact = width < 580.;
        let checked = self.rows.iter().filter(|r| r.included).count();
        let note = if !self.message.is_empty() {
            self.message.clone()
        } else if checked == 0 {
            "Export the active pair or include pins with +".into()
        } else {
            format!("{checked} included for export")
        };
        let mut bar = toolbar()
            .child(button(
                "compare.tray",
                if overlay {
                    "Show pair".into()
                } else {
                    format!("Pins  {}", self.len())
                },
                open,
                move |s| {
                    let compare = &mut s.compare;
                    compare.tray_open = Some(!open);
                    if !open && width < 890. {
                        compare.movie.hide();
                        compare.audio.reset();
                        compare.canvas.stop_motion();
                    }
                },
            ))
            .child(button("compare.import", "Import files…", false, |s| {
                s.compare.import()
            }))
            .child(button("compare.swap", "Swap A / B", false, |s| {
                s.compare.swap()
            }));
        let mut content = col().w_full().h_full().gap(6.);
        let status = txt(&note, 12., MUTED)
            .grow(1.)
            .min_w(0.)
            .truncate()
            .help(note.clone());
        if compact {
            content = content.child(bar);
            bar = toolbar().h(18.);
        }
        if !overlay && let Some(controls) = self.media_controls() {
            bar = bar.h(34.).child(controls);
        }
        let mut body = row().w_full().grow(1.).min_h(0.).gap(8.);
        if open {
            body = body.child(if overlay {
                self.tray().w_full()
            } else {
                self.tray().w((width * 0.26).clamp(268., 370.))
            });
        }
        if !overlay {
            body = body.child(self.viewer(compact));
        }
        content
            .child(bar.child(status))
            .child(body)
            .child(self.export.view(&self.selected()))
    }
}
