use super::{Document, Textures};
use crate::{EDITIONS, Studio, Tab, label, ui::*};
use rune::{El, Pixels, ScrollSpec, col, row};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Pane {
    Browse,
    Preview,
    Edit,
}

const EXPANDED: f32 = 945.;

fn options(_: &Studio) -> Vec<(String, String)> {
    EDITIONS
        .iter()
        .map(|id| (id.to_string(), label(id).to_owned()))
        .collect()
}

fn dock(key: &'static str, panel: El, width: f32, height: f32) -> El {
    col()
        .key(key)
        .w(width)
        .h_full()
        .scroll(ScrollSpec::default())
        .child(panel.w_full().h_full().min_h(height))
}

impl Textures {
    fn comparison(&self, doc: &Document, width: f32) -> El {
        let left = if self.reference == "Original" {
            "Legacy 1×"
        } else {
            label(&self.reference)
        };
        let size = ((width - 34.) / 2.).min(145.);
        row()
            .gap(8.)
            .items_center()
            .child(
                select_lazy(
                    "textures.reference",
                    left,
                    |s| {
                        let mut references = options(s);
                        references.insert(0, ("Original".into(), "Legacy 1×".into()));
                        references
                    },
                    |s, name| {
                        #[cfg(target_arch = "wasm32")]
                        let result = s.textures.set_reference(&s.project, name);
                        #[cfg(not(target_arch = "wasm32"))]
                        let result = s.textures.show_reference(&s.project, name);
                        if let Err(e) = result {
                            s.error(e);
                        }
                    },
                )
                .w(size),
            )
            .child(txt("vs", 12., MUTED))
            .child(
                select_lazy(
                    "textures.edition",
                    label(&doc.edition),
                    options,
                    |s, name| Self::choose(s, s.textures.current, Some(name)),
                )
                .w(size),
            )
    }

    fn workflow(s: &mut Studio) {
        let t = &s.textures;
        let Some(path) = t
            .doc
            .as_ref()
            .and_then(|doc| t.original_path(&s.project, &doc.key))
        else {
            s.error("Select an indexed texture first");
            return;
        };
        s.workflows.set_input(path);
        s.switch(Tab::Workflows);
    }

    fn tools(&self, width: f32) -> El {
        let small = width < 510.;
        let tools = row()
            .gap(if small { 4. } else { 8. })
            .items_center()
            .child(button(
                "textures.workflow",
                if small { "Process" } else { "Try workflow" },
                false,
                Self::workflow,
            ))
            .child(button("textures.import", "Import…", false, Self::pick_file))
            .child(button(
                "textures.export",
                if small { "PNG" } else { "Export PNG" },
                false,
                Self::save_png,
            ));
        #[cfg(not(target_arch = "wasm32"))]
        let tools = if !self.dirty() && self.doc.as_ref().is_some_and(|doc| doc.output().is_file())
        {
            tools.child(button(
                "textures.play",
                if small { "Play" } else { "Use in Play" },
                false,
                |s| {
                    if let Some(doc) = &s.textures.doc {
                        s.play.set_override(doc.output());
                        s.switch(Tab::Play);
                    }
                },
            ))
        } else {
            tools
        };
        let build = if small {
            "PK4"
        } else if cfg!(target_arch = "wasm32") {
            "Download PK4"
        } else {
            "Build pack"
        };
        tools.child(primary("textures.build", build, |s| {
            Self::build(s);
        }))
    }

    fn actions(&self, width: f32) -> El {
        if self.pending.is_some() {
            let question = txt("Keep these edits before switching?", 14., GOLD);
            let decisions = row()
                .gap(6.)
                .child(button("textures.cancel", "Cancel", false, |s| {
                    s.textures.pending = None
                }))
                .child(button("textures.discard", "Discard", false, |s| {
                    Self::switch_pending(s, false)
                }))
                .child(primary("textures.save_next", "Build and switch", |s| {
                    Self::switch_pending(s, true)
                }));
            return if width < 670. {
                col().gap(6.).child(question).child(decisions)
            } else {
                toolbar().child(question.grow(1.)).child(decisions)
            };
        }
        let Some(doc) = &self.doc else {
            return txt(&self.error, 14., DANGER).wrap_anywhere();
        };
        let pair = self.comparison(doc, width);
        if width >= EXPANDED {
            return toolbar()
                .child(pair)
                .child(col().grow(1.))
                .child(self.tools(width));
        }
        let tabs = segments(
            "textures.layout",
            "Texture workspace",
            &["Browse", "Preview", "Edit"],
            self.pane as usize,
            |s, index| {
                s.pause_wipe();
                s.textures.pane = [Pane::Browse, Pane::Preview, Pane::Edit][index];
            },
        );
        let mut bars = col().w_full().gap(5.);
        if width < 550. {
            bars = bars.child(row().w_full().justify_center().child(tabs));
            if self.pane == Pane::Preview {
                bars = bars.child(row().w_full().justify_center().child(pair));
            }
        } else {
            bars = bars.child(toolbar().child(tabs).child(col().grow(1.)).child(pair));
        }
        if width >= 585. || self.pane != Pane::Browse {
            bars = bars.child(row().w_full().justify_center().child(self.tools(width)));
        }
        bars
    }

    fn preview(&self, doc: &Document, left: &Pixels, right: &Pixels) -> El {
        let mut center = col().grow(1.).min_h(0.).min_w(0.).h_full().gap(8.).child(
            toolbar()
                .child(txt(&doc.key, 13., TEXT).grow(1.))
                .child(txt(
                    format!("{} × {} px", doc.image.width(), doc.image.height()),
                    12.,
                    MUTED,
                )),
        );
        center = center.child(self.canvas.editable(
            "textures.canvas",
            left,
            right,
            |s| &mut s.textures.canvas,
            self.brush(),
            Self::paint,
        ));
        let (caption, tone) = if self.dirty() {
            ("Modified", GOLD)
        } else {
            ("Ready", ACCENT)
        };
        center = center.child(
            row()
                .gap(8.)
                .items_center()
                .child(txt(&doc.pack, 12., MUTED).grow(1.))
                .child(txt(caption, 12., tone)),
        );

        center
    }

    pub fn view(&self, width: f32) -> El {
        #[cfg(target_arch = "wasm32")]
        if self.browser.items.is_empty() {
            let pane = col().grow(1.).h_full().center().gap(12.).padding(20.);
            if self.error.is_empty() {
                return pane.child(txt("Indexing textures…", 15., MUTED));
            }
            return pane
                .child(txt(&self.error, 14., DANGER).wrap_anywhere())
                .child(button("textures.retry", "Retry", false, |s| {
                    s.textures.error.clear();
                }));
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(task) = &self.task {
            let status = toolbar()
                .child(txt(task.caption(), 14., GOLD).grow(1.))
                .child(button("textures.stop", "Cancel", false, |s| {
                    s.textures.task = None
                }));
            let mut view = col().grow(1.).h_full().gap(10.).child(status);
            if let (Some(left), Some(right)) = (&self.left, &self.right) {
                view = view.child(
                    self.canvas
                        .view("textures.wait", left, right, |s| &mut s.textures.canvas),
                );
            }
            return view;
        }

        let combined = width >= EXPANDED;
        let single = width < 585.;
        let full = col()
            .grow(1.)
            .min_h(0.)
            .min_w(0.)
            .h_full()
            .gap(8.)
            .child(self.actions(width));
        let mut panels = row().gap(10.).grow(1.).min_h(0.).min_w(0.).w_full();
        let show_browser = combined || self.pane == Pane::Browse || self.doc.is_none();
        if show_browser {
            let w = if single { width } else { 214. };
            panels = panels.child(dock(
                "textures.assets",
                self.browser.view(self.current),
                w,
                254.,
            ));
        }
        if let (Some(doc), Some(left), Some(right)) = (&self.doc, &self.left, &self.right) {
            if !single || self.pane == Pane::Preview {
                panels = panels.child(self.preview(doc, left, right));
            }
            if combined || self.pane == Pane::Edit {
                let w = if single { width } else { 240. };
                panels = panels.child(dock("textures.editor", self.inspector(doc), w, 510.));
            }
        }
        full.child(panels)
    }
}
