mod browser;
mod inspect;
mod playback;

use super::{
    Document, Form, Import, Sources,
    catalog::{self, Row},
    readers,
};
use crate::{Studio, Tab, ui::*};
use rune::{Color, El, ScrollSpec, TextEdit, col, row, spacer};

fn size(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.1} KiB", n as f64 / 1024.)
    } else {
        format!("{:.1} MiB", n as f64 / (1024. * 1024.))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Pane {
    Files,
    Entries,
    Preview,
}

impl Sources {
    pub fn view(&self, width: f32, _height: f32) -> El {
        if self.catalog.files.is_empty() {
            let panel = panel()
                .grow(1.)
                .h_full()
                .center()
                .gap(12.)
                .child(txt("Game files", 20., TEXT))
                .child(txt(
                    &self.status,
                    13.,
                    if self.error { DANGER } else { MUTED },
                ));
            if self.loading.is_some() {
                return panel;
            }
            return panel
                .child(txt(
                    "Import an extracted disc to enable archive and map editing.",
                    13.,
                    MUTED,
                ))
                .child(button("sources.load", "Check again", false, |s| {
                    s.sources.load_index()
                }));
        }
        let narrow = width < 850.;
        let mut stage = col().grow(1.).min_w(0.).h_full().gap(8.);
        let panes = if narrow {
            stage = stage.child(self.tabs());
            if self.pane != Pane::Files {
                if width < 585.
                    && let Some(i) = self.current
                {
                    stage = stage.child(txt(&self.catalog.files[i].path, 13., TEXT).truncate());
                }
                stage = stage.child(self.actions(width));
            }
            match (self.pane, &self.doc) {
                (Pane::Files, _) => self.browser(width).grow(1.).min_h(0.),
                (Pane::Entries, Some(doc)) => self.entries(doc, width).grow(1.).min_h(0.),
                (_, Some(doc)) => self.inspector(doc, width),
                (_, None) => self.unpacked(),
            }
        } else {
            stage = stage.child(self.actions(width));
            let (left, middle) = if width < 960. {
                (196., 150.)
            } else if width < 1120. {
                (230., 178.)
            } else {
                (278., 226.)
            };
            let mut rows = row()
                .w_full()
                .grow(1.)
                .min_h(0.)
                .gap(10.)
                .child(self.browser(left));
            if let Some(doc) = &self.doc {
                rows = rows
                    .child(self.entries(doc, middle))
                    .child(self.inspector(doc, width - left - middle - 20.));
            } else {
                rows = rows.child(self.unpacked());
            }
            rows
        };
        let status = if !self.status.is_empty() {
            &self.status
        } else if narrow {
            "Import a work file. Save a copy or export PK4."
        } else {
            "Work on copies. Import a work file, then export an EMI or an Enhanced pack."
        };
        stage
            .child(panes)
            .child(txt(status, 13., if self.error { DANGER } else { MUTED }).wrap())
    }

    fn tabs(&self) -> El {
        let mut tabs = toolbar();
        for (pane, label) in [
            (Pane::Files, "Files"),
            (Pane::Entries, "Entries"),
            (Pane::Preview, "Preview"),
        ] {
            if pane == Pane::Entries && self.doc.is_none() {
                continue;
            }
            if pane != Pane::Files && self.current.is_none() {
                continue;
            }
            tabs = tabs.child(
                button(
                    format!("sources.step.{label}"),
                    label,
                    self.pane == pane,
                    move |s| {
                        s.sources.hide();
                        s.sources.pane = pane;
                    },
                )
                .grow(1.),
            );
        }
        tabs
    }

    fn actions(&self, width: f32) -> El {
        let compact = width < 1120.;
        let narrow = width < 850.;

        let Some(i) = self.current else {
            return toolbar().child(txt("Select a folder and file.", 13., TEXT));
        };
        let file = &self.catalog.files[i];
        let mut bar = toolbar();
        if width >= 585. {
            bar = bar.child(txt(&file.path, 15., TEXT).min_w(0.).grow(1.).truncate());
        }
        if let Some(id) = crate::field::area_number(&file.path) {
            bar = bar.child(button("sources.field", "Field", false, move |s| {
                s.navigate(&format!("field?area={id:03}"))
            }));
            if let Some(path) = self.links.model.clone() {
                bar = bar.child(
                    button("sources.model", "3D map", false, move |s| {
                        s.maps.open_model(&s.project, path.clone());
                        s.switch(Tab::Maps);
                    })
                    .help("Open the prepared 1× area in Maps"),
                );
            }
        } else if let Some(doc) = &self.doc {
            bar = self.related(bar, doc);
        } else if file.path.ends_with(".STR") {
            let (label, tab, show) = if file.path.starts_with("LOGO/") {
                ("Movies", Tab::Movies, self.links.movies)
            } else {
                ("Audio", Tab::Audio, self.links.audio)
            };
            if show {
                bar = bar.child(button("sources.media", label, false, move |s| {
                    s.switch(tab)
                }));
            }
        }
        bar = bar.child(button(
            "sources.original",
            if compact { "Original" } else { "Save original" },
            false,
            |s| {
                let p = &mut s.sources;
                let Some(i) = p.current else {
                    return;
                };
                let exported = if let Some(doc) = &p.doc {
                    super::files::save(catalog::title(doc.source.path()), doc.source.bytes())
                } else {
                    readers::original(&p.root, &p.catalog.files[i])
                };
                p.result(exported.map(|saved| {
                    if saved {
                        "Original file exported.".into()
                    } else {
                        "Export canceled.".into()
                    }
                }));
            },
        ));
        let Some(doc) = &self.doc else {
            return bar;
        };
        if self.edit.is_some() || self.picker.is_some() {
            return bar;
        }
        bar = bar.child(button(
            "sources.import",
            if width < 585. {
                "Open…"
            } else {
                "Open EMI / PK4"
            },
            false,
            |s| s.sources.pick(Import::Archive),
        ));
        if narrow && (doc.draft.len() > 0 || doc.draft.can_step(false) || doc.draft.can_step(true))
        {
            return col().w_full().gap(6.).child(bar).child(self.history(
                toolbar(),
                doc,
                width < 525.,
            ));
        }
        self.history(bar, doc, false)
    }

    fn history(&self, mut bar: El, doc: &Document, tiny: bool) -> El {
        for (redo, label) in [(false, "Undo"), (true, "Redo")] {
            if doc.draft.can_step(redo) {
                bar = bar.child(button(format!("sources.{label}"), label, false, move |s| {
                    s.sources.undo(redo)
                }));
            }
        }
        if doc.draft.len() > 0 {
            if !tiny {
                bar = bar.child(txt(format!("{} changed", doc.draft.len()), 12., ACCENT));
            }
            bar = bar.child(button("sources.emi", "Save EMI", false, |s| {
                let result = s.sources.save(false);
                s.sources.result(result);
            }));
            if doc.packable() {
                bar = bar.child(primary("sources.pack", "Export PK4", |s| {
                    let result = s.sources.save(true);
                    s.sources.result(result);
                }));
            }
        }
        bar
    }

    fn related(&self, bar: El, doc: &Document) -> El {
        let path = doc.source.path();
        let folder = catalog::folder(path);
        if self.links.data && path == "BIN/ETC/GAME.EMI" {
            return bar.child(button("sources.data", "Tables", false, |s| {
                s.switch(Tab::Data)
            }));
        }
        if self.links.music
            && let Some(cue) = doc.preview.as_ref().ok().and_then(|p| p.cue.as_deref())
        {
            let route = format!("music?id={}", cue.replace('#', "%23"));
            return bar.child(button("sources.music", "Music", false, move |s| {
                s.navigate(&route)
            }));
        }
        if self.links.sprites && !bof3_formats::sprite::Reader::of(path).palettes().is_empty() {
            let section = match doc.form {
                Form::Sheet(s, _) | Form::Timing(s, _) => s,
                _ => 0,
            };
            let mut sheet = format!("{folder}_{}-s{section}", doc.stem()).to_lowercase();
            if let Some(motion) = doc
                .preview
                .as_ref()
                .ok()
                .and_then(|preview| preview.motion.as_ref())
            {
                sheet.push_str(&format!("%23{}", motion.selected));
            }
            return bar.child(button("sources.sprites", "Sprites", false, move |s| {
                s.navigate(&format!("sprites?sheet={sheet}"))
            }));
        }
        bar
    }
}
