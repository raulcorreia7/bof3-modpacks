//! Catalog filter options and the paged effect browser list.
use super::{
    ALL, ART, CASTS, CLIPS, Effects, KEYS, LIVE, MISSING, PAGE, PAIRS, catalog::CATEGORIES,
};
use crate::{Studio, ui::*};
use rune::{Color, El, col, row};
use std::collections::BTreeSet;

impl Effects {
    fn options(&self) -> Vec<(String, String)> {
        let mut labels = vec![ALL];
        if self.inventory {
            labels.extend(CATEGORIES);
        } else {
            if self.cards().iter().any(|card| self.live.has(card)) {
                labels.push(LIVE);
            }
            labels.extend([CLIPS, PAIRS, CASTS, KEYS, ART, MISSING]);
            labels.extend(
                self.cards()
                    .iter()
                    .map(|c| c.family.as_str())
                    .collect::<BTreeSet<_>>(),
            );
        }
        labels
            .into_iter()
            .map(|label| (label.to_string(), label.to_string()))
            .collect()
    }

    pub(super) fn browser(&self) -> El {
        let mut list = panel()
            .w(246.)
            .h_full()
            .padding(10.)
            .gap(4.)
            .child(
                search(
                    "effects.search",
                    &self.query,
                    "Name, ID or archive",
                    |s, q| {
                        s.effects.query = q;
                        s.effects.filter();
                    },
                )
                .w_full(),
            )
            .child(
                select("effects.filter", &self.group, self.options(), |s, g| {
                    s.effects.group = g;
                    s.effects.filter();
                })
                .w_full(),
            )
            .child(txt(
                if self.filtered.len() == 1 {
                    "1 result".into()
                } else {
                    format!("{} results", self.filtered.len())
                },
                12.,
                MUTED,
            ));
        let offset = self.cursor / PAGE * PAGE;
        for (i, thumb) in self.thumbnails.iter().enumerate() {
            let index = offset + i;
            let card = &self.cards()[self.filtered[index]];
            let active = index == self.cursor;
            let mut line = row()
                .w_full()
                .h(45.)
                .items_center()
                .gap(9.)
                .px(6.)
                .radius(6.)
                .key(format!("effects.entry.{}", card.search))
                .role("button")
                .label(&card.name)
                .fill(Color::srgb(if active { BORDER } else { PANEL }))
                .on_press(move |s: &mut Studio| s.effects.choose(index));
            let tile = col()
                .size(48., 40.)
                .radius(4.)
                .fill(Color::srgb(BG))
                .center();
            line = line.child(match thumb {
                Some(p) => tile.child(picture(p).size(46., 38.)),
                None => tile.child(txt("—", 14., MUTED)),
            });
            list = list.child(
                line.child(
                    col()
                        .gap(3.)
                        .min_w(0.)
                        .grow(1.)
                        .child(
                            txt(&card.name, 14., if active { ACCENT } else { TEXT })
                                .truncate_fade(),
                        )
                        .child(txt(
                            format!("{}   ·   {}", card.code, card.family),
                            11.,
                            MUTED,
                        )),
                ),
            );
        }
        let pages = self.filtered.len().div_ceil(PAGE);
        let page = self.cursor / PAGE;
        let mut pager = toolbar()
            .child(txt(format!("{} / {}", (page + 1).min(pages), pages), 12., MUTED).grow(1.));
        if pages > 1 {
            pager = pager
                .child(button("effects.prev", "Previous", false, move |s| {
                    s.effects.choose((page + pages - 1) % pages * PAGE)
                }))
                .child(button("effects.next", "Next", false, move |s| {
                    s.effects.choose((page + 1) % pages * PAGE)
                }));
        }
        list.child(col().grow(1.)).child(pager)
    }
}
