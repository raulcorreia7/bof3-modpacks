//! A project can start empty, with a retail source, or with any subset of generated catalogs.
#[cfg(not(target_arch = "wasm32"))]
mod desktop;
#[cfg(not(target_arch = "wasm32"))]
mod stages;

use crate::{Project, Tab, ui::*};
use rune::{Color, El, ScrollSpec, col, row};

pub(crate) struct Home {
    name: String,
    disc: bool,
    textures: bool,
    prepared: bool,
    missing: Vec<Tab>,
    #[cfg(not(target_arch = "wasm32"))]
    local: desktop::Local,
}

fn prerequisite(tab: Tab) -> Option<(&'static str, &'static str)> {
    match tab {
        Tab::Sources | Tab::Field => Some(("disc/index.json", "Import a disc")),
        Tab::Textures => Some(("originals/textures.json", "Build textures")),
        Tab::Scenes => Some(("scenes/index.json", "Capture scenes")),
        Tab::Sprites => Some(("frames/index.json", "Prepare the asset catalog")),
        Tab::Duplicates => Some(("duplicates/index.json", "Generate duplicate reports")),
        Tab::Audio => Some(("audio/tracks.json", "Prepare the audio catalog")),
        Tab::Music => Some(("music/tracks.json", "Prepare the music catalog")),
        Tab::Listening => Some(("listening/index.json", "Prepare listening trials")),
        Tab::Movies => Some(("movies/index.json", "Prepare movie comparisons")),
        Tab::Effects => Some(("spells/index.json", "Prepare the effects catalog")),
        Tab::Dialogue => Some(("dialogue/index.json", "Index dialogue")),
        Tab::Data => Some(("data/index.json", "Index game tables")),
        Tab::Palettes => Some(("palettes/index.json", "Prepare the palette catalog")),
        Tab::Play if cfg!(target_arch = "wasm32") => Some((
            "editions/faithful/packs/catalog.json",
            "Build a base edition",
        )),
        _ => None,
    }
}

impl Home {
    pub fn new(project: &Project) -> Self {
        #[cfg(target_arch = "wasm32")]
        let name = crate::storage::identity()
            .map(|(_, name)| name)
            .unwrap_or_else(|| "Studio library".into());
        #[cfg(not(target_arch = "wasm32"))]
        let name = desktop::name(project);
        let missing = crate::navigation::all_tabs()
            .filter(|&tab| {
                prerequisite(tab).is_some_and(|(path, _)| !project.has(path))
                    && !(tab == Tab::Scenes && project.has("toggles/index.json"))
            })
            .collect();
        Self {
            name,
            disc: project.has("disc/index.json"),
            textures: project.has_textures(),
            prepared: project.has("catalog/inventory.csv"),
            missing,
            #[cfg(not(target_arch = "wasm32"))]
            local: desktop::Local::new(project),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn scenes_ready(&mut self) {
        self.missing.retain(|&tab| tab != Tab::Scenes);
    }

    pub fn available(&self, tab: Tab) -> bool {
        !self.missing.contains(&tab)
    }

    pub fn default_tab(&self) -> &'static str {
        if self.textures { "textures" } else { "home" }
    }

    pub fn pending(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self.local.pending();
        #[cfg(target_arch = "wasm32")]
        false
    }

    pub fn guide(&self, tab: Tab) -> El {
        let Some((_, step)) = prerequisite(tab) else {
            return col();
        };
        col()
            .grow(1.)
            .h_full()
            .center()
            .gap(12.)
            .padding(14.)
            .child(txt(step, 20., TEXT))
            .child(txt("This tool needs more project data.", 14., MUTED))
            .child(primary("setup.home", "Go to workspace", |s| {
                s.switch(Tab::Home)
            }))
            .child(button(
                "setup.files",
                "Import files into Projects",
                false,
                |s| s.switch(Tab::Projects),
            ))
    }

    fn link(
        &self,
        id: &'static str,
        title: &'static str,
        detail: &'static str,
        tab: Tab,
        narrow: bool,
    ) -> El {
        let open = self.available(tab);
        let action = if open { "Open" } else { "Setup" };
        let details = if open {
            detail
        } else {
            prerequisite(tab).unwrap().1
        };
        let mut line = row().w_full().items_center().gap(12.).py(8.);
        let indicator =
            col()
                .size(8., 8.)
                .radius(4.)
                .fill(Color::srgb(if open { ACCENT } else { BORDER }));
        line = line.child(indicator).child(
            col()
                .grow(1.)
                .min_w(0.)
                .gap(3.)
                .child(txt(title, 14., TEXT))
                .child(txt(details, 12., MUTED).min_w(0.).truncate()),
        );
        if open {
            line = line.child(
                button(id, action, false, move |s| s.switch(tab)).w(if narrow { 60. } else { 74. }),
            );
        } else {
            line = line.child(txt("Pending", 12., MUTED));
        }
        line
    }

    pub fn view(&self, project: &Project, width: f32) -> El {
        let narrow = width < 550.;
        let mut view = col()
            .key("home.viewport")
            .w_full()
            .h_full()
            .min_h(0.)
            .gap(14.)
            .padding(if narrow { 6. } else { 18. })
            .scroll(ScrollSpec::default())
            .child(txt(&self.name, if narrow { 21. } else { 26. }, TEXT).truncate());
        #[cfg(not(target_arch = "wasm32"))]
        {
            view = view.child(self.local.location(project, width));
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = project;
            view = view.child(
                txt(
                    "Connected library   /   Drafts are stored in this browser",
                    13.,
                    MUTED,
                )
                .wrap_anywhere(),
            );
        }
        let title = if self.disc && self.prepared && self.textures {
            "Ready to edit"
        } else if self.disc {
            "Start with your game files"
        } else {
            "Start with your own files"
        };
        let tools = panel()
            .gap(4.)
            .padding(14.)
            .w_full()
            .child(txt(title, 16., TEXT))
            .child(self.link(
                "home.drafts",
                "Projects",
                "Import files, keep revisions and export",
                Tab::Projects,
                narrow,
            ))
            .child(self.link(
                "home.compare",
                "Compare",
                "Pin or load any two assets",
                Tab::Compare,
                narrow,
            ))
            .child(self.link(
                "home.disc",
                "Game files",
                "Inspect archives, edit entries and stage packs",
                Tab::Sources,
                narrow,
            ))
            .child(self.link(
                "home.field",
                "Field editor",
                "Change terrain, placements and exits",
                Tab::Field,
                narrow,
            ))
            .child(self.link(
                "home.library",
                "Library",
                if self.prepared {
                    "Browse modern formats"
                } else {
                    "Inspect available sources"
                },
                Tab::Library,
                narrow,
            ))
            .child(self.link(
                "home.textures",
                "Textures",
                "Compare editions, paint and package",
                Tab::Textures,
                narrow,
            ));
        #[cfg(not(target_arch = "wasm32"))]
        let setup = self.local.pipeline(self.disc, width);
        #[cfg(target_arch = "wasm32")]
        let setup = panel().padding(16.).gap(12.).w_full()
            .child(txt("Project tools",16.,TEXT))
            .child(txt("Use Projects to create or switch drafts. Download an editable ZIP to move your revisions to another device.",13.,MUTED).wrap_anywhere())
            .child(button("home.new","Manage drafts",false, |s| s.switch(Tab::Projects)))
            .child(txt("Add a disc or run the build pipeline in the desktop workspace. Reload after the host updates its catalog.",13., MUTED).wrap_anywhere())
            .child(button("home.reload","Reload library",false, |s| {
                if s.dirty() || s.play.busy() { s.error("Finish or save your work before reloading."); return; }
                if let Some(window) = web_sys::window() { let _ = window.location().reload(); }
            }));
        if width < 835. {
            view.child(tools).child(setup)
        } else {
            view.child(
                row()
                    .gap(16.)
                    .w_full()
                    .child(col().w((width - 52.) / 2.).min_w(0.).child(tools))
                    .child(col().w((width - 52.) / 2.).min_w(0.).child(setup)),
            )
        }
    }
}
