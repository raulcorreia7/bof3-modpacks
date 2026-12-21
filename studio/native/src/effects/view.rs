//! Top-level effects catalog view, tabs and toolbar.
use super::{ALL, Effects};
use crate::{Project, Studio, Tab, ui::*};
use rune::{Cx, El, col, row};

impl Effects {
    pub fn view(&self, _cx: &mut Cx<Studio>, _project: &Project) -> El {
        #[cfg(target_arch = "wasm32")]
        if self.pending.is_some() {
            return panel().grow(1.).center().child(txt(
                "Loading spell and item catalogs…",
                14.,
                MUTED,
            ));
        }
        let mut top = toolbar().child(segments(
            "effects.tab",
            "Effects catalog",
            &["Spells", "Items"],
            usize::from(self.inventory),
            |s, i| {
                let e = &mut s.effects;
                let inventory = i == 1;
                if e.inventory == inventory {
                    return;
                }
                e.inventory = inventory;
                e.compare = true;
                e.group = ALL.into();
                e.query.clear();
                e.filter();
            },
        ));
        top = top.child(col().grow(1.));
        if !self.inventory
            && let Some(card) = self.current()
        {
            top = self.draw_toolbar(top, card);
        }
        if self.inventory {
            if self.current().is_some_and(|c| c.faithful.is_some()) {
                top = top.child(primary("effects.play.faithful", "Enable Faithful", |s| {
                    s.play.enable_faithful_items();
                    s.switch(Tab::Play);
                }));
            }
            top = top.child(button(
                "effects.play",
                "Enable experimental redraws",
                false,
                |s| {
                    s.play.enable_items();
                    s.switch(Tab::Play);
                },
            ));
        }
        top = top.child(button("effects.reload", "Reload", false, |s| {
            let inventory = s.effects.inventory;
            s.effects = Self::new(&s.project);
            s.effects.inventory = inventory;
            s.effects.filter();
        }));
        let body = if let Some(card) = self.current() {
            self.details(card)
        } else {
            let data = if self.inventory {
                &self.items
            } else {
                &self.spells
            };
            let msg = data
                .as_ref()
                .err()
                .map(String::as_str)
                .unwrap_or("No matches. Try another name or filter.");
            panel()
                .grow(1.)
                .min_w(0.)
                .center()
                .padding(24.)
                .child(txt(msg, 14., MUTED).wrap_anywhere())
        };
        col()
            .grow(1.)
            .min_h(0.)
            .min_w(0.)
            .h_full()
            .gap(10.)
            .child(top)
            .child(
                row()
                    .grow(1.)
                    .min_h(0.)
                    .w_full()
                    .gap(12.)
                    .child(self.browser())
                    .child(body),
            )
    }
}
