//! Keep only the thumbnails for the current page resident.
use super::{
    Composer,
    catalog::{GROUPS, Group, Library},
    files::{Pick, Picker},
};
use crate::{Studio, storage, ui::*};
use rune::{Color, Cursor, El, Pixels, ScrollSpec, col, row, spacer};
use std::path::Path;

const PAGE: usize = 12;

#[derive(Default)]
pub(super) struct Browser {
    pub group: Group,
    pub query: String,
    page: usize,
    rows: Vec<String>,
    previews: Vec<Option<Pixels>>,
    #[cfg(target_arch = "wasm32")]
    pending: Option<crate::web::Job<Vec<u8>>>,
}

impl Browser {
    pub fn filter(&mut self, library: &Library) {
        let query = self.query.trim().to_lowercase();
        self.rows = library
            .assets
            .iter()
            .filter(|(_, a)| a.group == self.group)
            .filter(|(k, a)| {
                query.is_empty()
                    || k.to_lowercase().contains(&query)
                    || a.title.to_lowercase().contains(&query)
                    || a.detail.to_lowercase().contains(&query)
                    || library
                        .spell_search
                        .get(*k)
                        .is_some_and(|s| s.contains(&query))
                    || a.motions()
                        .iter()
                        .any(|m| m.name.to_lowercase().contains(&query))
            })
            .map(|(key, _)| key.clone())
            .collect();
        if self.group != Group::Texture {
            self.rows
                .sort_by(|a, b| library.assets[a].title.cmp(&library.assets[b].title));
        }
        self.page(0);
    }
    fn page(&mut self, page: usize) {
        self.page = page.min(self.rows.len().div_ceil(PAGE).saturating_sub(1));
        self.previews.clear();
        #[cfg(target_arch = "wasm32")]
        {
            self.pending = None;
        }
    }
    pub fn pending(&self) -> bool {
        self.previews.len() < PAGE && self.page * PAGE + self.previews.len() < self.rows.len()
    }
    pub fn poll(&mut self, root: &Path, library: &Library) -> bool {
        if !self.pending() {
            return false;
        }
        let key = &self.rows[self.page * PAGE + self.previews.len()];
        let Some(path) = library.thumbnail(root, key) else {
            self.previews.push(None);
            return false;
        };
        #[cfg(target_arch = "wasm32")]
        {
            let job = self.pending.get_or_insert_with(|| crate::web::fetch(&path));
            let Some(result) = job.take() else {
                return false;
            };
            self.pending = None;
            if result.is_err() {
                self.previews.push(None);
                return false;
            }
        }
        let image = storage::image(path).ok().map(|img| {
            let thumb = img
                .resize(48, 46, image::imageops::FilterType::Nearest)
                .into_rgba8();
            pixels(&thumb)
        });
        self.previews.push(image);
        true
    }
}

impl Composer {
    pub(super) fn library_view(&self) -> El {
        let browser = &self.browser;
        let options = GROUPS
            .iter()
            .map(|(_, name)| (name.to_string(), name.to_string()))
            .collect();
        let name = GROUPS.iter().find(|(g, _)| *g == browser.group).unwrap().1;
        let pages = browser.rows.len().div_ceil(PAGE).max(1);
        let mut rows = col()
            .key(format!("composer.assets.{}.{}", name, browser.page))
            .scroll(ScrollSpec::default())
            .w_full()
            .grow(1.)
            .min_h(0.)
            .gap(3.);
        let first = browser.page * PAGE;
        for (i, key) in browser.rows.iter().skip(first).take(PAGE).enumerate() {
            let a = &self.library.assets[key];
            let active = self.scene.current().is_some_and(|l| &l.asset == key);
            let id = key.clone();
            let preview = if let Some(Some(image)) = browser.previews.get(i) {
                picture(image)
            } else {
                col().center().child(txt(
                    if a.audio() {
                        "♫"
                    } else if a.video() {
                        "▶"
                    } else {
                        "+"
                    },
                    16.,
                    MUTED,
                ))
            };
            rows = rows.child(
                row()
                    .key(format!("composer.asset.{}", first + i))
                    .role("button")
                    .label(format!("Add {} · {}", a.title, a.detail))
                    .focusable(true)
                    .cursor(Cursor::Pointer)
                    .w_full()
                    .h(51.)
                    .gap(8.)
                    .px(4.)
                    .radius(6.)
                    .items_center()
                    .fill(Color::srgb(if active { crate::ui::TINT } else { PANEL }))
                    .hover_fill(Color::srgb(RAISED))
                    .child(preview.size(44., 43.))
                    .child(
                        col()
                            .grow(1.)
                            .min_w(0.)
                            .gap(3.)
                            .child(
                                txt(&a.title, 13., if active { ACCENT } else { TEXT }).truncate(),
                            )
                            .child(txt(&a.detail, 11., MUTED).truncate()),
                    )
                    .on_press(move |s: &mut Studio| {
                        s.composer.add = Some(id.clone());
                        s.composer.notice("Adding layer…");
                    }),
            );
        }
        if browser.rows.is_empty() {
            rows = rows.child(
                txt(
                    if browser.group == Group::Import {
                        "Import images, video or audio to add a layer."
                    } else {
                        "No matches. Try a different name or category."
                    },
                    13.,
                    MUTED,
                )
                .wrap(),
            );
        }
        panel()
            .key("composer.browser")
            .h_full()
            .w(if self.compact { 254. } else { 232. })
            .padding(10.)
            .gap(7.)
            .child(
                toolbar()
                    .child(txt("Library", 16., TEXT))
                    .child(spacer())
                    .child(button("composer.import", "+ Import", false, |s| {
                        s.composer.pause();
                        s.composer.picker = Some(Picker::new(Pick::Media));
                    })),
            )
            .child(
                select("composer.group", name, options, |s, name| {
                    if let Some((group, _)) = GROUPS.iter().find(|(_, n)| *n == name) {
                        let c = &mut s.composer;
                        c.browser.group = *group;
                        c.browser.query.clear();
                        c.browser.filter(&c.library);
                    }
                })
                .w_full(),
            )
            .child(
                search(
                    "composer.search",
                    &browser.query,
                    "Search assets or motions",
                    |s, q| {
                        let c = &mut s.composer;
                        c.browser.query = q;
                        c.browser.filter(&c.library);
                    },
                )
                .w_full(),
            )
            .child(
                toolbar()
                    .child(txt(
                        super::count_label(browser.rows.len(), "asset"),
                        12.,
                        ACCENT,
                    ))
                    .child(spacer())
                    .child(
                        button("composer.previous", "‹", false, |s| {
                            let b = &mut s.composer.browser;
                            b.page(b.page.saturating_sub(1));
                        })
                        .px(8.),
                    )
                    .child(txt(format!("{} / {pages}", browser.page + 1), 11., MUTED))
                    .child(
                        button("composer.next", "›", false, |s| {
                            let b = &mut s.composer.browser;
                            b.page(b.page + 1);
                        })
                        .px(8.),
                    ),
            )
            .child(rows)
    }
}
