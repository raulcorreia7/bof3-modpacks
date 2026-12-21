use super::{Duplicates, Group, Kind, Section, report::Item};
use crate::{Studio, Tab, label, ui::*};
use rune::{Color, Cursor, El, ScrollSpec, col, el, row, spacer};
use std::path::Path;

fn swatches(item: &Item) -> El {
    let mut colors = row().gap(1.).h(7.);
    for &color in &item.swatches {
        colors = colors.child(el().size(9., 7.).fill(Color::srgb(color)));
    }
    colors
}

fn stats(group: &Group) -> String {
    let mut value = group.kind.label().to_owned();
    if group.width > 0 && group.height > 0 {
        value.push_str(&format!("  ·  {}×{}", group.width, group.height));
    }
    if group.colors > 0 {
        value.push_str(&format!("  ·  {} colors", group.colors));
    }
    value
}

impl Duplicates {
    fn open(s: &mut Studio, id: usize) {
        let d = &s.duplicates;
        let item = &d.report.items[id];
        match d.section.as_str() {
            "textures" => {
                let mut route = format!("textures?key={}", item.id);
                if !d.edition.is_empty() {
                    route.push_str(&format!("&edition={}", d.edition));
                }
                s.navigate(&route);
            }
            "animations" | "cells" => {
                if let Some(route) = item.composition(&d.section) {
                    s.navigate(&route);
                } else {
                    s.error("No motion or frame ID for this sprite.");
                }
            }
            "audio" => match s.audio.open_path(&s.project, Path::new(&item.path)) {
                Ok(()) => s.switch(Tab::Audio),
                Err(message) => s.error(message),
            },
            _ => s.navigate(&format!("library?path={}", item.id)),
        }
    }

    fn header(&self, section: &Section, width: f32) -> El {
        let sections = self
            .sections
            .iter()
            .map(|s| (s.id.clone(), s.label.clone()))
            .collect();
        let kind_label = |kind: Kind| format!("{} · {}", kind.label(), section.count(kind));
        let mut choices = vec![("all".to_owned(), "All matches".to_owned())];
        for kind in Kind::ALL {
            if section.count(kind) > 0 {
                choices.push((kind.label().to_owned(), kind_label(kind)));
            }
        }
        let source = select("dup.section", &section.label, sections, |s, id| {
            let d = &mut s.duplicates;
            d.query.clear();
            d.kind = None;
            d.load(id);
        })
        .w((width * 0.2).clamp(115., 212.));
        let kind = select(
            "dup.kind",
            self.kind.map_or_else(|| "All matches".into(), kind_label),
            choices,
            |s, id| {
                let d = &mut s.duplicates;
                d.kind = Kind::ALL.into_iter().find(|k| k.label() == id);
                d.filter();
            },
        )
        .w((width * 0.26).clamp(128., 214.));
        let query = search(
            "dup.search",
            &self.query,
            "Search by name, ID or path",
            |s, q| {
                s.duplicates.query = q;
                s.duplicates.filter();
            },
        )
        .grow(1.);
        let csv = if self.csv.is_some() {
            txt("Exporting…", 12., MUTED)
        } else {
            button(
                "dup.csv",
                if width < 700. { "CSV" } else { "Export CSV" },
                false,
                |s| s.duplicates.export(),
            )
            .help("Export the complete report for this section, including hidden groups.")
        };
        let bar = toolbar().child(source).child(kind);
        if width < 710. {
            col()
                .w_full()
                .gap(6.)
                .child(bar.child(spacer()).child(csv))
                .child(toolbar().child(query))
        } else {
            bar.child(query).child(csv)
        }
    }

    fn row(&self, pos: usize) -> El {
        let (index, first) = self.hits[pos];
        let group = &self.report.groups[index];
        let item = &self.report.items[first];
        let active = self.group == pos;
        let mut line = row()
            .w_full()
            .items_center()
            .gap(5.)
            .child(
                txt(&item.label, 13., if active { ACCENT } else { TEXT })
                    .grow(1.)
                    .min_w(0.)
                    .truncate_fade(),
            )
            .child(txt(format!("×{}", group.members.len()), 12., GOLD));
        if item.label.is_empty() {
            line = line.child(txt(&item.id, 12., TEXT).truncate());
        }
        let mut entry = col()
            .key(format!("dup.group.{index}"))
            .role("button")
            .label(&item.label)
            .h(68.)
            .w_full()
            .padding(8.)
            .gap(4.)
            .radius(6.)
            .cursor(Cursor::Pointer)
            .fill(Color::srgb(if active { TINT } else { PANEL }))
            .hover_fill(Color::srgb(RAISED))
            .child(line)
            .child(txt(stats(group), 11.5, MUTED).truncate())
            .on_press(move |s: &mut Studio| s.duplicates.choose(pos));
        entry = if item.swatches.is_empty() {
            entry.child(txt(&item.id, 11., MUTED).truncate_fade())
        } else {
            entry.child(swatches(item))
        };
        entry
    }

    fn groups(&self, total: usize) -> El {
        let selected = self.hits[self.group].0;
        let list = col()
            .key(format!("dup.groups.{}", self.generation))
            .w_full()
            .grow(1.)
            .min_h(0.)
            .scroll(ScrollSpec::default())
            .child(
                col()
                    .w_full()
                    .gap(2.)
                    .growth(rune::GrowthSpec::default())
                    .virtual_rows(
                        self.hits.len(),
                        68.,
                        |s: &Studio, i| format!("dup.group.{}", s.duplicates.hits[i].0).into(),
                        |s: &Studio, i| s.duplicates.row(i),
                    ),
            );
        panel()
            .h_full()
            .padding(8.)
            .gap(6.)
            .child(
                txt(
                    format!("{} groups · {total} originals", self.hits.len()),
                    12.,
                    MUTED,
                )
                .key(format!("dup.position.{selected}"))
                .on_mount_any(move |tx| tx.scroll_into_view(format!("dup.group.{selected}")))
                .truncate(),
            )
            .child(list)
    }

    fn identity(&self, side: usize, thumbnail: bool) -> El {
        let id = self.pair[side];
        let item = &self.report.items[id];
        let slot = if side == 0 { "A" } else { "B" };
        let mut info = col()
            .min_w(0.)
            .grow(1.)
            .gap(3.)
            .child(txt(&item.label, 13., TEXT).truncate_fade())
            .child(txt(&item.id, 11., MUTED).truncate_fade().help(&item.id));
        if !item.swatches.is_empty() {
            info = info.child(swatches(item));
        }
        let action = match self.section.as_str() {
            "textures" => "Edit",
            "audio" => "Listen",
            _ => "Open",
        };
        let mut card = row()
            .items_center()
            .gap(8.)
            .min_w(0.)
            .grow(1.)
            .radius(6.)
            .padding(8.)
            .fill(Color::srgb(BG))
            .child(txt(slot, 15., if side == 0 { ACCENT } else { GOLD }));
        if thumbnail && self.previews[side].path.is_some() {
            card = card.child(
                self.previews[side]
                    .pixels
                    .as_ref()
                    .map(picture)
                    .unwrap_or_else(el)
                    .size(42., 42.),
            );
        }
        card.child(info).child(
            button(format!("dup.open.{slot}"), action, false, move |s| {
                Self::open(s, id)
            })
            .label(format!("{action} {slot}")),
        )
    }

    fn compare(&self) -> El {
        let [a, b] = &self.previews;
        if let (Some(left), Some(right)) = (&a.pixels, &b.pixels) {
            return self
                .canvas
                .view("dup.canvas", left, right, |s| &mut s.duplicates.canvas);
        }
        let message = if let Some(error) = a.error.as_ref().or(b.error.as_ref()) {
            format!("Preview unavailable · {error}")
        } else if a.pending() || b.pending() {
            "Loading comparison…".into()
        } else if self.section == "audio" {
            "Open either original sample in Audio to audition it.".into()
        } else {
            "Open either file in Library to inspect its contents.".into()
        };
        col()
            .grow(1.)
            .min_h(0.)
            .center()
            .child(txt(message, 13., MUTED).wrap())
    }

    fn member(&self, position: usize, wide: bool) -> El {
        let group = &self.report.groups[self.hits[self.group].0];
        let id = group.members[position];
        let item = &self.report.items[id];
        let mut line = row()
            .w_full()
            .h(48.)
            .px(4.)
            .items_center()
            .gap(6.)
            .radius(5.)
            .child(
                col()
                    .min_w(0.)
                    .grow(1.)
                    .child(txt(&item.label, 13., TEXT).truncate_fade())
                    .child(txt(&item.id, 11., MUTED).truncate_fade().help(&item.id)),
            );
        if wide {
            line = line.child(swatches(item)).child(
                button(format!("dup.member.{id}"), "Open", false, move |s| {
                    Self::open(s, id)
                })
                .label(format!("Open {}", item.id)),
            );
        }
        for (side, title) in ["A", "B"].into_iter().enumerate() {
            line = line.child(
                button(
                    format!("dup.{}.{}", title, id),
                    title,
                    self.pair[side] == id,
                    move |s| s.duplicates.assign(side, id),
                )
                .label(format!("Compare {} as {title}", item.id)),
            );
        }
        if self.section == "textures" {
            let marked = self.marked.contains(&id);
            line = line.child(
                button(
                    format!("dup.include.{id}"),
                    if marked { "In pack" } else { "Add" },
                    marked,
                    move |s| {
                        let keys = &mut s.duplicates.marked;
                        if !keys.remove(&id) {
                            keys.insert(id);
                        }
                    },
                )
                .w(75.),
            );
        }
        line
    }

    fn pack(s: &mut Studio) {
        let d = &s.duplicates;
        let keys = d
            .marked
            .iter()
            .map(|&i| d.report.items[i].id.clone())
            .collect();
        match s.play.open_keys(keys) {
            Ok(()) => s.switch(Tab::Play),
            Err(error) => s.error(error),
        }
    }

    fn edition_zip(s: &mut Studio) {
        let d = &s.duplicates;
        let draws = d
            .marked
            .iter()
            .map(|&i| (d.report.items[i].id.clone(), d.edition.clone()))
            .collect();
        if let Err(error) = s.play.export_draws(&s.project, draws) {
            s.error(error);
        }
    }

    fn members(&self, group: &Group, height: f32, wide: bool) -> El {
        let count = group.members.len();
        let mut bar = toolbar().child(
            txt(format!("Members · {count}"), 13., TEXT)
                .grow(1.)
                .min_w(0.)
                .truncate(),
        );
        if self.section == "textures" {
            let all = self.marked.len() == count;
            bar = bar.child(button(
                "dup.all",
                if all { "Clear" } else { "Select all" },
                false,
                move |s| {
                    let d = &mut s.duplicates;
                    d.marked.clear();
                    if !all {
                        d.marked.extend(&d.report.groups[d.hits[d.group].0].members);
                    }
                },
            ));
            if !self.marked.is_empty() {
                let count = self.marked.len();
                let review = "Review in Mix & play, then use Set ZIP to export the selection.";
                if self.edition.is_empty() {
                    bar = bar.child(
                        primary("dup.pack", format!("Pack {count}"), Self::pack).help(review),
                    );
                } else {
                    bar = bar
                        .child(button("dup.pack", "Mix", false, Self::pack).help(review))
                        .child(
                            primary("dup.zip", format!("ZIP {count}"), Self::edition_zip).help(
                                format!(
                                    "Export the selected {} draws and their masks.",
                                    label(&self.edition)
                                ),
                            ),
                        );
                }
            }
        }
        let list = col()
            .w_full()
            .key(format!("dup.members.{}.{}", self.generation, self.group))
            .grow(1.)
            .min_h(0.)
            .scroll(ScrollSpec::default())
            .child(
                col()
                    .w_full()
                    .growth(rune::GrowthSpec::default())
                    .virtual_rows(
                        count,
                        48.,
                        |_: &Studio, i| format!("m{i}").into(),
                        move |s: &Studio, i| s.duplicates.member(i, wide),
                    ),
            );
        col().min_w(0.).h(height).gap(3.).child(bar).child(list)
    }

    fn editions(&self) -> El {
        select(
            "dup.edition",
            if self.edition.is_empty() {
                "Original 1×"
            } else {
                label(&self.edition)
            },
            self.editions.clone(),
            |s, id| {
                s.duplicates.edition = id;
                s.duplicates.refresh();
            },
        )
        .w(150.)
        .help("Compare the same keys in a different edition. Groups are based on the originals.")
    }

    fn detail(&self, width: f32, height: f32, narrow: bool) -> El {
        let group = &self.report.groups[self.hits[self.group].0];
        let mut heading = toolbar();
        if narrow {
            heading = heading.child(button("dup.list", "Groups", false, |s| {
                s.duplicates.show_list = true
            }));
        }
        let count = format!("{} / {}", self.group + 1, self.hits.len());
        heading = heading.child(txt(count, 12., MUTED).w(86.));
        for (step, caption) in [(-1, "‹"), (1, "›")] {
            heading = heading.child(
                button(format!("dup.step.{step}"), caption, false, move |s| {
                    let d = &mut s.duplicates;
                    let next = (d.group as isize + step).rem_euclid(d.hits.len() as isize);
                    d.choose(next as usize);
                })
                .label(if step < 0 {
                    "Previous group"
                } else {
                    "Next group"
                }),
            );
        }
        if width >= 570. {
            heading = heading.child(txt(stats(group), 13., TEXT).min_w(0.).grow(1.).truncate());
        } else {
            heading = heading.child(spacer());
        }
        let inline_edition = width >= 420.;
        if self.section == "textures" && inline_edition {
            heading = heading.child(self.editions());
        }
        let stacked = width < 530.;
        let identities = if stacked { col() } else { row() }
            .w_full()
            .gap(6.)
            .child(self.identity(0, stacked || width >= 690.))
            .child(self.identity(1, stacked || width >= 690.));
        let mut details = panel()
            .min_w(0.)
            .grow(1.)
            .padding(10.)
            .gap(7.)
            .h_full()
            .child(heading);
        if width < 570. {
            let mut line =
                toolbar().child(txt(stats(group), 12., TEXT).min_w(0.).grow(1.).truncate());
            if !inline_edition && self.section == "textures" {
                line = line.child(self.editions());
            }
            details = details.child(line);
        }
        let note = if self.section == "animations" {
            format!(
                "{} Open either clip to play it in Composer.",
                group.kind.note()
            )
        } else if self.edition.is_empty() {
            group.kind.note().to_owned()
        } else {
            "Groups reflect the original art. The selected treatment can change the match.".into()
        };
        let mh = if self.previews.iter().all(|p| p.path.is_none()) {
            (height * 0.55).max(133.)
        } else {
            (height * 0.24).clamp(133., 224.)
        }
        .min(37. + 48. * group.members.len() as f32);
        details
            .child(txt(note, 12., MUTED).wrap())
            .child(identities)
            .child(self.compare())
            .child(self.members(group, mh, width >= 640.))
    }

    pub fn view(&self, width: f32, height: f32) -> El {
        let mut body = col().w_full().h_full().gap(8.).min_w(0.);
        let current = self.sections.iter().find(|s| s.id == self.section);
        if let Some(section) = current {
            body = body.child(self.header(section, width));
        }
        if let Some(error) = &self.error {
            return body.child(
                panel()
                    .grow(1.)
                    .gap(12.)
                    .center()
                    .child(txt("Duplicate report unavailable", 18., TEXT))
                    .child(
                        txt(
                            "Generate the report with python -m studio duplicates ROOT.",
                            13.,
                            MUTED,
                        )
                        .wrap(),
                    )
                    .child(txt(error, 12., DANGER).wrap_anywhere())
                    .child(button("dup.retry", "Reload report", false, |s| {
                        s.duplicates.reload()
                    })),
            );
        }
        let Some(section) = current.filter(|_| self.loading.is_none()) else {
            return body.child(panel().grow(1.).center().child(txt(
                "Loading duplicate groups…",
                14.,
                MUTED,
            )));
        };
        if !self.status.is_empty() {
            body = body.child(txt(&self.status, 12., MUTED).wrap());
        }
        if self.hits.is_empty() {
            return body.child(
                panel()
                    .center()
                    .grow(1.)
                    .gap(10.)
                    .child(txt("No matching groups", 16., TEXT))
                    .child(button("dup.reset", "Clear filters", false, |s| {
                        let d = &mut s.duplicates;
                        d.query.clear();
                        d.kind = None;
                        d.filter();
                    })),
            );
        }
        let narrow = width < 735.;
        let mut main = row().w_full().grow(1.).min_h(0.).gap(8.);
        let side = (width * 0.25).clamp(232., 308.);
        if narrow && self.show_list {
            return body.child(main.child(self.groups(section.total).grow(1.)));
        }
        if !narrow {
            main = main.child(self.groups(section.total).w(side));
        }
        let right = if narrow { width } else { width - side - 8. };
        let min = if right < 530. { 680. } else { 535. };
        let available = height
            - if width < 710. { 84. } else { 42. }
            - if self.status.is_empty() { 0. } else { 24. };
        let detail = self.detail(right, available.max(min), narrow);
        let detail = if available < min {
            col()
                .grow(1.)
                .min_w(0.)
                .h_full()
                .scroll(ScrollSpec::default())
                .child(detail.h(min).min_h(min).w_full())
        } else {
            detail
        };
        body.child(main.child(detail))
    }
}
