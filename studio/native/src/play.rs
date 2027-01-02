//! Launch Enhanced with portable artwork mixes and local session settings.

use crate::{EDITION_INFO, EDITIONS, Project, Studio, label, storage, ui::*};
use rune::{Cx, El, Pixels, ScrollSpec, Tx, col, row, spacer};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Arc,
};

#[cfg(not(target_arch = "wasm32"))]
use desktop::{ASPECTS, CONTROLS, FILTERS, MOTIONS, OUTPUTS};
#[cfg(not(target_arch = "wasm32"))]
use std::{fs, io, process::Command};
#[path = "play/bindings.rs"]
mod bindings;
#[cfg(target_arch = "wasm32")]
#[path = "play/browser.rs"]
mod browser;
#[cfg(not(target_arch = "wasm32"))]
#[path = "play/desktop.rs"]
mod desktop;
#[path = "play/export.rs"]
mod export;
#[path = "play/media.rs"]
mod media;
mod recipe;

const FAITHFUL_ITEMS: &str = "faithful-items";
const ITEMS: &str = "illustrated-items";

type Options = &'static [(&'static str, &'static str)];
const PROFILES: Options = &[
    ("4x", "4×"),
    ("balanced", "Balanced"),
    ("radiant", "Radiant"),
];
fn pack_dir(root: &Path, edition: &str) -> PathBuf {
    root.join("editions").join(edition).join("packs")
}

fn installed(root: &Path) -> Vec<&'static str> {
    EDITIONS
        .into_iter()
        .filter(|id| storage::is_file(pack_dir(root, id).join("catalog.json")))
        .collect()
}

#[derive(Deserialize)]
struct Addon {
    id: String,
    name: String,
    description: String,
    #[serde(skip)]
    enabled: bool,
}

#[derive(Deserialize)]
struct Catalog {
    packs: Vec<Pack>,
}

#[derive(Deserialize)]
struct Pack {
    file: String,
    textures: Vec<String>,
}

fn archive_id<'a>(name: &'a str, edition: &str) -> Option<&'a str> {
    let (owner, part) = name
        .strip_suffix(".zip")
        .or_else(|| name.strip_suffix(".pk4"))?
        .split_once('-')?;
    (owner == edition && !part.is_empty()).then_some(part)
}

pub struct Play {
    root: PathBuf,
    installed: Vec<&'static str>,
    edition: &'static str,
    control: &'static str,
    #[cfg(not(target_arch = "wasm32"))]
    filter: &'static str,
    #[cfg(not(target_arch = "wasm32"))]
    output_filter: &'static str,
    mix: BTreeMap<String, &'static str>,
    profile: &'static str,
    #[cfg(not(target_arch = "wasm32"))]
    motion: &'static str,
    #[cfg(not(target_arch = "wasm32"))]
    wide: &'static str,
    #[cfg(not(target_arch = "wasm32"))]
    binary: PathBuf,
    #[cfg(not(target_arch = "wasm32"))]
    disc: PathBuf,
    game_data: Option<PathBuf>,
    textures: Arc<BTreeMap<String, &'static str>>,
    packs: BTreeMap<String, Vec<String>>,
    bindings: Option<bindings::Browser>,
    pack: String,
    key: String,
    canvas: crate::canvas::Canvas,
    preview: Option<(Pixels, Pixels)>,
    page: Page,
    groups: BTreeMap<String, bool>,
    partial: BTreeMap<String, BTreeSet<String>>,
    #[cfg(not(target_arch = "wasm32"))]
    archives: BTreeSet<String>,
    addons: Vec<Addon>,
    media: media::Settings,
    media_files: media::Installed,
    #[cfg(not(target_arch = "wasm32"))]
    edits: BTreeSet<PathBuf>,
    overrides: BTreeMap<String, PathBuf>,
    #[cfg(not(target_arch = "wasm32"))]
    session: Option<desktop::Session>,
    #[cfg(target_arch = "wasm32")]
    network: browser::Network,
    export: Option<export::Job>,
    zip_notice: Option<Result<String, String>>,
    saved: recipe::SavedMix,
    status: String,
    log: String,
}

impl Play {
    pub fn new(project: &Project) -> Self {
        let addons = Self::addons(project);
        let error = addons.as_ref().err().cloned();
        let installed = installed(&project.root);
        let edition = if installed.contains(&"revamp") {
            "revamp"
        } else {
            installed.first().copied().unwrap_or("revamp")
        };
        let mut panel = Self {
            root: project.root.clone(),
            installed,
            edition,
            control: "",
            #[cfg(not(target_arch = "wasm32"))]
            filter: "",
            #[cfg(not(target_arch = "wasm32"))]
            output_filter: "",
            mix: BTreeMap::new(),
            profile: "4x",
            #[cfg(not(target_arch = "wasm32"))]
            motion: "",
            #[cfg(not(target_arch = "wasm32"))]
            wide: "",
            #[cfg(not(target_arch = "wasm32"))]
            binary: PathBuf::new(),
            #[cfg(not(target_arch = "wasm32"))]
            disc: PathBuf::new(),
            game_data: None,
            textures: Arc::default(),
            packs: BTreeMap::new(),
            bindings: None,
            pack: String::new(),
            key: String::new(),
            canvas: Default::default(),
            preview: None,
            page: Page::Artwork,
            groups: BTreeMap::new(),
            partial: BTreeMap::new(),
            #[cfg(not(target_arch = "wasm32"))]
            archives: BTreeSet::new(),
            addons: addons.unwrap_or_default(),
            media: media::Settings::default(),
            media_files: media::Installed::read(&project.root),
            #[cfg(not(target_arch = "wasm32"))]
            edits: BTreeSet::new(),
            overrides: BTreeMap::new(),
            #[cfg(not(target_arch = "wasm32"))]
            session: None,
            #[cfg(target_arch = "wasm32")]
            network: browser::Network::default(),
            export: None,
            zip_notice: None,
            saved: Default::default(),
            status: String::new(),
            log: String::new(),
        };
        #[cfg(not(target_arch = "wasm32"))]
        panel.activate();
        panel.saved = panel.snapshot();
        if let Some(e) = error {
            panel.status = format!("Cannot list add-ons · {e}");
        }
        panel
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn packs(&self) -> PathBuf {
        pack_dir(&self.root, self.edition)
    }

    fn install_catalog(&mut self, id: &str, catalog: Catalog) {
        for pack in catalog.packs {
            if !pack.textures.is_empty()
                && let Some(key) = archive_id(&pack.file, id)
                && let Some(name) = key.split('-').next().filter(|s| !s.is_empty())
            {
                self.groups.insert(name.to_owned(), true);
                self.packs.insert(key.into(), pack.textures);
                #[cfg(not(target_arch = "wasm32"))]
                self.archives.insert(pack.file);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Media,
    Artwork,
    Sets,
    Addons,
    #[cfg(not(target_arch = "wasm32"))]
    Edits,
    Log,
}

fn scroll(key: &str) -> El {
    col()
        .key(format!("play.{key}"))
        .w_full()
        .grow(1.)
        .min_h(0.)
        .gap(6.)
        .scroll(ScrollSpec::default())
}
fn field(name: &str, control: El) -> El {
    col().gap(5.).child(txt(name, 12., MUTED)).child(control)
}

impl Play {
    fn toggle_addon(&mut self, id: &str) {
        let enable = self.addons.iter().any(|a| a.id == id && !a.enabled);
        for a in &mut self.addons {
            if a.id == id {
                a.enabled = enable;
            } else if enable
                && matches!(id, ITEMS | FAITHFUL_ITEMS)
                && matches!(a.id.as_str(), ITEMS | FAITHFUL_ITEMS)
            {
                a.enabled = false;
            }
        }
    }

    pub fn enable_faithful_items(&mut self) {
        self.select_items(FAITHFUL_ITEMS);
    }

    pub fn enable_items(&mut self) {
        self.select_items(ITEMS);
    }

    fn select_items(&mut self, id: &str) {
        if !self.addons.iter().any(|a| a.id == id) {
            self.status = format!("Install {id}.zip in the project add-ons folder");
            return;
        }
        for addon in &mut self.addons {
            if matches!(addon.id.as_str(), ITEMS | FAITHFUL_ITEMS) {
                addon.enabled = addon.id == id;
            }
        }
        self.control = "";
        self.page = Page::Addons;
        self.status = if id == FAITHFUL_ITEMS {
            "Faithful Items enabled · original shared sprites at 4×".into()
        } else {
            self.item_note()
        };
    }

    fn included(&self, pack: &str) -> bool {
        let owner = pack.split('-').next().unwrap_or_default();
        self.groups.get(owner) == Some(&true)
            && (owner == pack
                || self
                    .partial
                    .get(owner)
                    .is_none_or(|parts| parts.contains(pack)))
    }

    fn toggle_archive(&mut self) {
        let group = self.pack.split('-').next().unwrap_or_default();
        let Some(enabled) = self.groups.get_mut(group) else {
            return;
        };
        let mut selected = if !*enabled {
            BTreeSet::new()
        } else if let Some(selected) = self.partial.remove(group) {
            selected
        } else {
            self.packs
                .keys()
                .filter(|id| id.split('-').next() == Some(group))
                .cloned()
                .collect()
        };
        let excluded = selected.remove(&self.pack);
        if !excluded {
            selected.insert(self.pack.clone());
        }
        *enabled = !selected.is_empty();
        if *enabled {
            self.partial.insert(group.into(), selected);
        } else {
            self.partial.remove(group);
        }
        let action = if excluded { "Excluded" } else { "Included" };
        self.status = format!(
            "{action} {} · Enabled archives {} / {}",
            self.pack,
            self.enabled_archives(),
            self.packs.len()
        );
    }

    fn enabled_archives(&self) -> usize {
        self.packs.keys().filter(|id| self.included(id)).count()
    }

    fn pick_pack(&mut self, pack: String) {
        if let Some(first) = self.packs.get(&pack).and_then(|keys| keys.first()) {
            self.key = first.clone();
            self.pack = pack;
            self.refresh_preview();
        }
    }

    fn effective(&self) -> &'static str {
        self.choice_for(&self.pack, &self.key)
    }

    fn choice_for(&self, pack: &str, key: &str) -> &'static str {
        self.textures
            .get(key)
            .or_else(|| self.mix.get(pack))
            .or_else(|| self.mix.get(pack.split('-').next()?))
            .copied()
            .unwrap_or(self.edition)
    }

    // Called only when opening a picked tile from another panel. Avoid a
    // second permanent reverse index just for that interaction.
    pub fn edition_for_key(&self, key: &str) -> &'static str {
        if let Some(&edition) = self.textures.get(key) {
            return edition;
        }
        if self.mix.is_empty() {
            return self.edition;
        }
        self.packs
            .iter()
            .find(|(_, keys)| keys.iter().any(|k| k == key))
            .map_or(self.edition, |(pack, _)| self.choice_for(pack, key))
    }

    fn refresh_preview(&mut self) {
        self.refresh_preview_for(self.effective());
    }

    fn preview_paths(&self, root: &Path, edition: &str) -> (PathBuf, PathBuf) {
        let file = format!("{}.png", self.key);
        let source = root
            .join("originals")
            .join(format!("faithful-{}", self.pack))
            .join(&file);
        let selected = root
            .join("editions")
            .join(edition)
            .join("upscaled")
            .join(format!("{edition}-{}", self.pack))
            .join(file);
        (source, selected)
    }

    fn refresh_preview_for(&mut self, edition: &'static str) {
        if self.page == Page::Sets
            && let Some(browser) = self.bindings.as_mut()
        {
            browser.refresh_reference(&self.root, edition);
        }
        let (source, selected) = self.preview_paths(&self.root, edition);
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.preview = load(&source).ok().zip(load(&selected).ok());
        }
        #[cfg(target_arch = "wasm32")]
        self.fetch_preview(source, selected);
        self.canvas.fit();
    }

    fn edition_list(&self) -> Vec<(String, String)> {
        self.installed
            .iter()
            .map(|id| (id.to_string(), label(id).into()))
            .collect()
    }

    fn assignment(&self, key: &str, texture: bool) -> El {
        let assignments = if texture {
            self.textures.as_ref()
        } else {
            &self.mix
        };
        let caption = assignments.get(key).map_or("Inherit", |id| label(id));
        let target = key.to_owned();
        select_lazy(
            format!("play.assign.{key}"),
            caption,
            |s| {
                let mut choices = s.play.edition_list();
                choices.insert(0, (String::new(), "Inherit".into()));
                choices
            },
            move |s, id| {
                let p = &mut s.play;
                p.cancel_candidate();
                let assignments = if texture {
                    Arc::make_mut(&mut p.textures)
                } else {
                    &mut p.mix
                };
                if id.is_empty() {
                    assignments.remove(&target);
                } else if let Some(&id) = p.installed.iter().find(|&&edition| edition == id) {
                    assignments.insert(target.clone(), id);
                }
                if p.groups.contains_key(&target)
                    && p.pack.split('-').next() != Some(target.as_str())
                    && let Some(pack) = p
                        .packs
                        .keys()
                        .find(|pack| pack.split('-').next() == Some(target.as_str()))
                {
                    p.pick_pack(pack.clone());
                } else {
                    p.refresh_preview();
                }
            },
        )
        .w(149.)
    }

    fn groups_view(&self) -> El {
        let count = self.groups.values().filter(|on| **on).count();
        let mut list = scroll("groups");
        // Keep the high-use interface groups together, then list world packs by name.
        let priority = [
            "portraits",
            "lettering",
            "menus",
            "icons",
            "shop",
            "party",
            "battle",
            "areas",
            "map",
            "terrain",
            "lighting",
            "title",
            "wide",
        ];
        let mut groups: Vec<_> = self.groups.iter().collect();
        groups.sort_by_key(|(name, _)| {
            priority
                .iter()
                .position(|id| id == name)
                .unwrap_or(priority.len())
        });
        for (name, &on) in groups {
            let target = name.clone();
            let mut title = match name.as_str() {
                "mcneil" => "McNeil".into(),
                "fieldviews" => "Field views".into(),
                "steelpier" => "Steel pier".into(),
                "steelshore" => "Steel shore".into(),
                _ => name.clone(),
            };
            if let Some(first) = title.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            list = list.child(
                toolbar()
                    .child(
                        button(format!("play.group.{name}"), title, on, move |s| {
                            if let Some(value) = s.play.groups.get_mut(&target) {
                                *value = !*value;
                            }
                        })
                        .w(108.),
                    )
                    .child(self.assignment(name, false)),
            );
        }
        let mut controls = panel().w(297.).padding(10.).gap(7.).child(
            toolbar()
                .child(txt(
                    format!("Groups   {count} / {}", self.groups.len()),
                    14.,
                    TEXT,
                ))
                .child(spacer())
                .child(button("play.all", "All", false, |s| {
                    s.play.partial.clear();
                    s.play.groups.values_mut().for_each(|on| *on = true)
                }))
                .child(button("play.none", "None", false, |s| {
                    s.play.partial.clear();
                    s.play.groups.values_mut().for_each(|on| *on = false)
                })),
        );
        if !self.partial.is_empty() {
            controls = controls
                .child(
                    txt(
                        format!(
                            "{} / {} archives enabled · Partial groups",
                            self.enabled_archives(),
                            self.packs.len()
                        ),
                        12.,
                        GOLD,
                    )
                    .wrap(),
                )
                .child(button("play.expand", "Use complete groups", false, |s| {
                    s.play.partial.clear()
                }));
        }
        controls.child(list)
    }

    fn step_texture(&mut self, delta: isize) {
        let Some(keys) = self.packs.get(&self.pack) else {
            return;
        };
        let Some(index) = keys.iter().position(|key| key == &self.key) else {
            return;
        };
        let next = (index as isize + delta).rem_euclid(keys.len() as isize);
        self.key = keys[next as usize].clone();
        self.refresh_preview();
    }

    fn preview_view(&self) -> El {
        if !self.packs.contains_key(&self.pack) {
            return txt("Install a texture edition to start mixing.", 14., MUTED);
        }
        let included = self.included(&self.pack);
        let mut content = col()
            .grow(1.)
            .min_h(0.)
            .gap(7.)
            .child(
                toolbar()
                    .child(txt("Archive", 13., MUTED).w(64.))
                    .child(
                        select_lazy(
                            "play.pack",
                            &self.pack,
                            |s| {
                                s.play
                                    .packs
                                    .iter()
                                    .map(|(id, keys)| {
                                        (id.clone(), format!("{id}   ·   {}", keys.len()))
                                    })
                                    .collect()
                            },
                            |s, id| s.play.pick_pack(id),
                        )
                        .grow(1.)
                        .min_w(0.),
                    )
                    .child(button(
                        "play.archive",
                        if included {
                            "Exclude archive"
                        } else {
                            "Include archive"
                        },
                        false,
                        |s| s.play.toggle_archive(),
                    ))
                    .child(self.assignment(&self.pack, false)),
            )
            .child(
                toolbar()
                    .child(txt("Texture", 13., MUTED).w(64.))
                    .child(
                        select_lazy(
                            "play.texture",
                            &self.key,
                            |s| {
                                s.play
                                    .packs
                                    .get(&s.play.pack)
                                    .into_iter()
                                    .flatten()
                                    .map(|id| (id.clone(), id.clone()))
                                    .collect()
                            },
                            |s, id| {
                                s.play.key = id;
                                s.play.refresh_preview()
                            },
                        )
                        .grow(1.)
                        .min_w(0.),
                    )
                    .child(button("play.previous", "‹", false, |s| s.play.step_texture(-1)).w(30.))
                    .child(button("play.next", "›", false, |s| s.play.step_texture(1)).w(30.))
                    .child(self.assignment(&self.key, true)),
            );
        let id = self.effective();
        let note = if !included {
            "Preview only  ·  Archive excluded"
        } else if self
            .overrides
            .contains_key(&format!("{}-{}.zip", self.edition, self.pack))
            || self
                .overrides
                .contains_key(&format!("{}-{}.pk4", self.edition, self.pack))
        {
            "Preview only  ·  Local archive replaces this mix"
        } else {
            EDITION_INFO.iter().find(|e| e.0 == id).map_or("", |e| e.2)
        };
        content = content.child(
            row()
                .gap(9.)
                .child(txt(format!("Source   /   {}", label(id)), 13., GOLD))
                .child(txt(note, 12., MUTED).min_w(0.).grow(1.).wrap()),
        );
        content.child(self.comparison())
    }

    fn comparison(&self) -> El {
        #[cfg(target_arch = "wasm32")]
        if self.network.preview.is_some() {
            return col()
                .grow(1.)
                .center()
                .child(txt("Loading preview…", 13., MUTED));
        }
        if let Some((a, b)) = &self.preview {
            self.canvas
                .view("play.compare", a, b, |s| &mut s.play.canvas)
        } else {
            txt("Preview PNGs unavailable for this texture.", 13., MUTED)
        }
    }

    fn addons_view(&self) -> El {
        let mut list = scroll("addons").child(
            txt(
                "Item packs are optional and mutually exclusive. Illustrated Items uses experimental redraws. Export mix includes the chosen item pack. Scripts stay local.",
                13.,
                MUTED,
            )
            .wrap(),
        );
        #[cfg(not(target_arch = "wasm32"))]
        {
            list = self.data_controls(list);
        }
        if self.addons.is_empty() {
            return list.child(txt("No add-ons installed", 14., TEXT));
        }
        for addon in &self.addons {
            let id = addon.id.clone();
            list = list.child(
                row()
                    .gap(10.)
                    .items_center()
                    .child(
                        button(
                            format!("play.addon.{id}"),
                            &addon.name,
                            addon.enabled,
                            move |s| s.play.toggle_addon(&id),
                        )
                        .w(196.),
                    )
                    .child(
                        txt(&addon.description, 12., MUTED)
                            .grow(1.)
                            .min_w(0.)
                            .wrap(),
                    ),
            );
        }
        list
    }

    fn body(&self, compact: bool) -> El {
        let modded = self.control.is_empty();
        let mut tabs = toolbar()
            .key("play.tabs")
            .gap(if compact { 4. } else { 8. });
        if modded {
            for (key, page, title) in [
                (
                    "art",
                    Page::Artwork,
                    format!("Mix   {}", self.mix.len() + self.textures.len()),
                ),
                ("sets", Page::Sets, "Asset sets".to_owned()),
                ("media", Page::Media, "Media".to_owned()),
                (
                    "addons",
                    Page::Addons,
                    format!(
                        "Add-ons   {}",
                        self.addons.iter().filter(|a| a.enabled).count()
                            + usize::from(self.game_data.is_some())
                    ),
                ),
                #[cfg(not(target_arch = "wasm32"))]
                (
                    "edits",
                    Page::Edits,
                    format!("Edits   {}", self.overrides.len()),
                ),
            ] {
                tabs = tabs.child(button(
                    format!("play.page.{key}"),
                    title,
                    self.page == page,
                    move |s| s.play.select_page(page),
                ));
            }
        }
        if !self.log.is_empty() {
            tabs = tabs.child(button("play.log", "Log", self.page == Page::Log, |s| {
                s.play.select_page(if s.play.page == Page::Log {
                    Page::Artwork
                } else {
                    Page::Log
                });
            }));
        }
        let content = if self.page == Page::Log && !self.log.is_empty() {
            scroll("session").child(txt(&self.log, 12., MUTED).wrap())
        } else if self.control == "media" {
            self.media_view()
        } else if !modded {
            col().gap(12.).child(txt("Renderer comparison",20.,TEXT))
                .child(txt("Enhanced will bypass artwork, audio, movie packs and local edits. Choose Modded to return to your mix.",14.,MUTED).wrap())
                .child(button("play.resume","Return to mix",false,|s|s.play.control=""))
        } else {
            match self.page {
                Page::Media => self.media_view(),
                Page::Sets => self.set_view(),
                Page::Addons => self.addons_view(),
                #[cfg(not(target_arch = "wasm32"))]
                Page::Edits => self.edits_view(),
                _ => {
                    tabs = tabs.child(spacer()).child(button(
                        "play.clear",
                        if compact { "Clear" } else { "Clear mix" },
                        false,
                        |s| {
                            s.play.mix.clear();
                            s.play.textures = Arc::default();
                            s.play.refresh_preview();
                        },
                    ));
                    self.preview_view()
                }
            }
        };
        let mut body = row()
            .key("play.content")
            .w_full()
            .grow(1.)
            .min_h(0.)
            .gap(10.);
        if modded && self.page == Page::Sets && self.bindings.is_some() {
            body = body.child(self.set_browser().key("play.sets.panel"));
        } else if modded && self.page != Page::Media {
            body = body.child(self.groups_view().key("play.groups.panel"));
        }
        let body = body.child(
            panel()
                .key("play.panel")
                .grow(1.)
                .min_w(0.)
                .gap(9.)
                .padding(12.)
                .child(content),
        );
        col()
            .w_full()
            .grow(1.)
            .min_h(0.)
            .gap(8.)
            .child(tabs)
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_engine_preserves_python_discovery_and_current_project() -> Result<(), String> {
        let temp = tempfile::tempdir().unwrap();
        let project = Project {
            root: temp.path().join("selected studio"),
            mods: temp.path().join("unrelated directory"),
            python: "python3".into(),
        };
        let mut play = Play::new(&project);
        play.control = "original";
        let (auto, _) = play.command(&project)?;
        assert!(
            !auto
                .get_args()
                .any(|arg| arg == "--binary" || arg == "--disc")
        );
        assert!(auto.get_envs().any(|(key, value)| {
            key == "BOF3_MODPACKS_ROOT" && value == Some(project.root.as_os_str())
        }));
        play.binary = temp.path().join("missing");
        assert!(play.command(&project).is_err());
        play.binary = std::env::current_exe().unwrap();
        let (custom, _) = play.command(&project)?;
        assert_eq!(custom.get_args().nth(4), Some(play.binary.as_os_str()));
        Ok(())
    }
}
