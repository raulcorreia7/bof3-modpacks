#[path = "view_picker.rs"]
mod picker;

#[cfg(target_arch = "wasm32")]
use super::browser::{Import, process::METHODS};
use super::{
    Projects,
    backend::{Item, PackScope, Selection, Task},
};
use crate::{EDITIONS, Project, Studio, label, ui::*};
#[cfg(not(target_arch = "wasm32"))]
use rfd::FileDialog;
use rune::{Color, Cx, El, ScrollSpec, col, el, row, spacer};

fn edition_picker(key: &str, current: &str, change: fn(&mut Projects, String)) -> El {
    #[cfg(target_arch = "wasm32")]
    let values = if key == "method" { METHODS } else { &EDITIONS };
    #[cfg(not(target_arch = "wasm32"))]
    let values = &EDITIONS;
    select(
        format!("projects.{key}"),
        label(current),
        values
            .iter()
            .map(|&id| (id.into(), label(id).into()))
            .collect(),
        move |s, id| change(&mut s.projects, id),
    )
}

fn divider() -> El {
    el().w_full().h(1.).fill(Color::srgb(BORDER))
}

fn pack_scope(scope: PackScope) -> El {
    let caption = match scope {
        PackScope::Owners => "Full packs",
        PackScope::Exact => "Exact keys",
    };
    let options = vec![
        ("owners".into(), "Full packs".into()),
        ("exact".into(), "Exact keys".into()),
    ];
    select("projects.pack-scope", caption, options, |s, id| {
        s.projects.scope = if id == "exact" {
            PackScope::Exact
        } else {
            PackScope::Owners
        };
    })
    .w(120.)
    .help(
        "Full packs include other textures. Exact keys include only linked artwork and its masks.",
    )
}

fn file_size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.1} KiB", bytes as f64 / 1024.),
        _ => format!("{:.1} MiB", bytes as f64 / 1_048_576.),
    }
}

fn save_copy(s: &mut Studio) {
    if !s.projects.ready() {
        return;
    }
    let Some(item) = s.projects.current() else {
        return;
    };
    let ext = item.extension();
    let mut name = std::path::PathBuf::from(&item.name);
    name.set_extension(&ext);
    #[cfg(target_arch = "wasm32")]
    let path = name;
    #[cfg(not(target_arch = "wasm32"))]
    let Some(path) = FileDialog::new()
        .set_title("Save a new working copy")
        .set_file_name(name.file_name().unwrap_or_default().to_string_lossy())
        .save_file()
    else {
        return;
    };
    #[cfg(not(target_arch = "wasm32"))]
    if path.exists() {
        s.projects
            .fail("Choose a new file name. Working copies never overwrite files.");
        return;
    }
    s.projects
        .run(&s.project, Task::Copy(item.path.clone(), path));
}

#[cfg(not(target_arch = "wasm32"))]
fn replace(s: &mut Studio) {
    if !s.projects.ready() {
        return;
    }
    let Some(item) = s.projects.current() else {
        return;
    };
    let mut picker = FileDialog::new().set_title("Import a new revision");
    if let Some(folder) = s.projects.output.as_ref().and_then(|path| path.parent()) {
        picker = picker.set_directory(folder);
    }
    if let Some(path) = picker.pick_file() {
        s.projects
            .run(&s.project, Task::Replace(item.id.clone(), path));
    }
}

fn export(s: &mut Studio, runtime: bool) {
    let projects = &mut s.projects;
    let mut selected = Selection::new();
    if projects.single && !projects.archived {
        let Some(item) = projects.current() else {
            return projects.fail("Select a project item.");
        };
        selected.insert(item.id.clone(), (item.version, item.key.clone()));
    }
    let scope = runtime.then_some(projects.scope);
    if let Err(message) = save_zip(projects, &s.project, scope, selected, projects.archived) {
        projects.fail(message);
    }
}

pub(super) fn save_zip(
    projects: &mut Projects,
    project: &Project,
    scope: Option<PackScope>,
    selected: Selection,
    include_archived: bool,
) -> Result<bool, String> {
    if !projects.ready() {
        return Err("Finish the current project operation or edit first.".into());
    }
    if scope.is_some() && !project.has_textures() {
        return Err("Install an edition before exporting linked textures.".into());
    }
    let name = match scope {
        Some(PackScope::Exact) => format!("enhanced-{}-selection.zip", projects.edition),
        Some(PackScope::Owners) => format!("enhanced-{}.zip", projects.edition),
        None => "studio-sources.zip".into(),
    };
    #[cfg(target_arch = "wasm32")]
    let output = std::path::PathBuf::from(name);
    #[cfg(not(target_arch = "wasm32"))]
    let Some(mut output) = FileDialog::new()
        .set_file_name(name)
        .add_filter("ZIP", &["zip"])
        .save_file()
    else {
        return Ok(false);
    };
    #[cfg(not(target_arch = "wasm32"))]
    if output.extension().is_none() {
        output.set_extension("zip");
    }
    #[cfg(not(target_arch = "wasm32"))]
    if output.exists() {
        return Err("Choose a new ZIP name to keep the previous export.".into());
    }
    projects.run(
        project,
        Task::Export {
            output,
            runtime: scope.map(|scope| (projects.edition.clone(), scope)),
            selected,
            include_archived: include_archived && scope.is_none(),
        },
    );
    Ok(true)
}

#[cfg(not(target_arch = "wasm32"))]
fn open_project(s: &mut Studio) {
    if !s.projects.ready() {
        return;
    }
    if let Some(path) = FileDialog::new()
        .set_title("Open a Studio backup as a separate project")
        .add_filter("Studio backup", &["zip", "gz", "json"])
        .pick_file()
    {
        s.projects.run(&s.project, Task::ImportProject(path));
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn pick_files(s: &mut Studio) {
    if !s.projects.ready() {
        return;
    }
    if let Some(files) = FileDialog::new()
        .set_title("Import source files")
        .pick_files()
    {
        if files.len() == 1 {
            s.projects.import(&s.project, files[0].clone());
        } else if !files.is_empty() {
            s.projects.run(&s.project, Task::Import(files));
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn replace(s: &mut Studio) {
    if let Some(item) = s.projects.current() {
        s.projects.pick(Import::Replace(item.id.clone()));
    }
}

#[cfg(target_arch = "wasm32")]
fn pick_files(s: &mut Studio) {
    s.projects.pick(Import::Files);
}

#[cfg(target_arch = "wasm32")]
fn open_project(s: &mut Studio) {
    s.projects.pick(Import::Backup);
}

fn selected(s: &mut Studio) {
    if !s.projects.ready() {
        return;
    }
    let path = s
        .textures
        .selected_key()
        .and_then(|key| s.textures.original_path(&s.project, &key));
    if let Some(path) = path {
        s.projects.import(&s.project, path);
    } else {
        s.projects.fail("Choose a texture in Textures first.");
    }
}

impl Projects {
    fn header(&self, textures: bool) -> El {
        #[cfg(target_arch = "wasm32")]
        if self.browser.picking() {
            return toolbar().child(txt("Choose files to import…", 14., GOLD));
        }
        if let Some(job) = &self.job {
            return toolbar()
                .child(txt(format!("{}…", job.label), 14., GOLD))
                .child(spacer())
                .child(txt("Keep Studio open", 12., MUTED));
        }
        let mut line = toolbar()
            .child(primary("projects.import", "Import files…", pick_files))
            .child(button(
                "projects.open",
                "Import project…",
                false,
                open_project,
            ))
            .child(spacer());
        if self.archived && self.items.iter().any(|i| i.removed) {
            return line.child(button(
                "projects.backup",
                "Back up all files including archived…",
                false,
                |s| export(s, false),
            ));
        }
        if self.archived || self.current().is_none() {
            return line;
        }
        let active = self.items.iter().filter(|item| !item.removed);
        let count = active.clone().count();
        let bound = if self.single {
            usize::from(self.current().is_some_and(Item::bound))
        } else {
            active.filter(|item| item.bound()).count()
        };
        let all = format!("All active ({count})");
        line = line
            .child(
                select(
                    "projects.scope",
                    if self.single { "Selected" } else { &all },
                    vec![
                        ("all".into(), all.clone()),
                        ("one".into(), "Selected".into()),
                    ],
                    |s, id| s.projects.single = id == "one",
                )
                .w(139.),
            )
            .child(button("projects.zip", "Source ZIP…", false, |s| {
                export(s, false)
            }));
        if textures && bound > 0 {
            line = line
                .child(txt("Base", 12., MUTED))
                .child(
                    edition_picker("edition", &self.edition, |p, value| p.edition = value).w(127.),
                )
                .child(pack_scope(self.scope))
                .child(button(
                    "projects.runtime",
                    format!("Runtime ZIP ({bound})…"),
                    true,
                    |s| export(s, true),
                ));
        }
        line
    }

    fn set_archived(&mut self, archived: bool) {
        if !self.ready() {
            return;
        }
        self.archived = archived;
        self.query.clear();
        self.filter();
        self.select(self.items.iter().position(|item| item.removed == archived));
    }

    fn asset_row(&self, i: usize, item: &Item) -> El {
        let selected = self.selected == Some(i);
        let tag = if item.bound() { "Linked" } else { "Reference" };
        let detail = format!("{}   ·   v{}   ·   {tag}", item.kind, item.version);
        row()
            .key(format!("projects.item.{}", item.id))
            .role("button")
            .label(&item.name)
            .h(50.)
            .w_full()
            .radius(5.)
            .items_center()
            .gap(9.)
            .px(8.)
            .fill(Color::srgb(if selected { BORDER } else { PANEL }))
            .hover_fill(Color::srgb(RAISED))
            .on_press(move |s: &mut Studio| {
                if s.projects.ready() {
                    s.projects.select(Some(i));
                }
            })
            .child(el().w(3.).h(26.).radius(2.).fill(Color::srgb(if selected {
                ACCENT
            } else if item.bound() {
                GOLD
            } else {
                BORDER
            })))
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .gap(3.)
                    .child(txt(&item.name, 13., if selected { ACCENT } else { TEXT }).truncate())
                    .child(txt(detail, 11.5, MUTED).truncate()),
            )
    }

    fn browser(&self, textures: bool) -> El {
        let mut body = col()
            .key(format!("projects.files.{}", self.generation))
            .w_full()
            .grow(1.)
            .min_h(0.)
            .scroll(ScrollSpec::default())
            .gap(3.);
        let count = self.rows.len();
        if count == 0 {
            let hint = if !self.query.trim().is_empty() {
                "No matches"
            } else if self.archived {
                "No archived assets"
            } else {
                "Import files to begin"
            };
            body = body.child(txt(hint, 13., MUTED));
        } else {
            let list = col()
                .key("projects.list")
                .w_full()
                .gap(3.)
                .growth(rune::GrowthSpec::default())
                .virtual_rows(
                    count,
                    50.,
                    |s: &Studio, i| {
                        format!("projects.item.{}", s.projects.items[s.projects.rows[i]].id).into()
                    },
                    |s: &Studio, i| {
                        let index = s.projects.rows[i];
                        s.projects.asset_row(index, &s.projects.items[index])
                    },
                );
            body = body.child(list);
        }
        let mut list = panel()
            .h_full()
            .w(234.)
            .gap(8.)
            .padding(10.)
            .child(
                toolbar()
                    .child(
                        button("projects.active", "Active", !self.archived, |s| {
                            s.projects.set_archived(false)
                        })
                        .grow(1.),
                    )
                    .child(
                        button("projects.archived", "Archived", self.archived, |s| {
                            s.projects.set_archived(true)
                        })
                        .grow(1.),
                    ),
            )
            .child(
                search(
                    "projects.search",
                    &self.query,
                    if textures {
                        "Name, type or texture key"
                    } else {
                        "Name or type"
                    },
                    |s, q| {
                        s.projects.query = q;
                        s.projects.filter();
                    },
                )
                .w_full(),
            )
            .child(body);
        if textures {
            list = list.child(
                button(
                    "projects.selected",
                    "Import selected texture",
                    false,
                    selected,
                )
                .w_full(),
            );
        }
        list.child(
            toolbar()
                .child(txt(format!("{count} shown"), 12., MUTED))
                .child(spacer())
                .child(button("projects.refresh", "Refresh", false, |s| {
                    s.projects.run(&s.project, Task::List)
                })),
        )
    }

    fn history(&self, item: &Item) -> El {
        let title = format!("Revision {} of {}", item.version, item.versions);
        let mut pane = col()
            .w_full()
            .gap(7.)
            .child(
                toolbar()
                    .child(txt(title, 15., TEXT))
                    .child(spacer())
                    .child(txt(file_size(item.bytes), 12., MUTED)),
            )
            .child(
                txt(
                    format!("{}   ·   {}", item.kind, label(&item.method)),
                    12.,
                    MUTED,
                )
                .truncate(),
            );
        if item.removed {
            return pane.child(txt("Archived items are excluded from exports. Restore this item to resume editing.",13.,MUTED).wrap())
                .child(primary("projects.restore","Restore item",|s|{
                    if let Some(i)=s.projects.current(){s.projects.run(&s.project,Task::Restore(i.id.clone()));}
                }));
        }
        pane = pane
            .child(
                toolbar()
                    .child(button("projects.copy", "Save copy…", false, save_copy).grow(1.))
                    .child(button("projects.replace", "Replace…", false, replace).grow(1.)),
            )
            .child(
                txt(
                    "Edit the copy in another tool. Replace saves a new revision.",
                    12.,
                    MUTED,
                )
                .wrap(),
            );
        if item.versions > 1 {
            let option = |i: usize| {
                if i == 1 {
                    "v1 · Original".to_owned()
                } else {
                    format!("Revision {i}")
                }
            };
            let choices = (1..=item.versions)
                .rev()
                .filter(|i| *i != item.version)
                .map(|i| (i.to_string(), option(i)))
                .collect();
            pane = pane.child(
                toolbar()
                    .child(
                        select(
                            "projects.revisions",
                            option(self.revision),
                            choices,
                            |s, n| {
                                if let Ok(index) = n.parse() {
                                    s.projects.revision = index;
                                }
                            },
                        )
                        .grow(1.),
                    )
                    .child(button("projects.revert", "Restore", false, |s| {
                        let p = &mut s.projects;
                        if let Some(i) = p.current() {
                            p.run(&s.project, Task::Revert(i.id.clone(), p.revision));
                        }
                    })),
            );
        }
        pane
    }

    fn processor(&self, item: &Item) -> El {
        let mut pane = col().w_full().gap(7.).child(txt("Process", 15., TEXT));
        let image = item.png() || (cfg!(target_arch = "wasm32") && item.artwork());
        if image {
            pane = pane
                .child(edition_picker("method", &self.method, |p, id| p.method = id).w_full())
                .child(
                    txt(
                        crate::EDITION_INFO
                            .iter()
                            .find(|row| row.0 == self.method)
                            .map_or("", |row| row.2),
                        12.,
                        MUTED,
                    )
                    .wrap(),
                );
        }
        pane.child(
            toolbar()
                .child(button("projects.unprocess", "Original", false, |s| {
                    if let Some(i) = s.projects.current() {
                        s.projects
                            .run(&s.project, Task::Process(i.id.clone(), "original".into()));
                    }
                }))
                .child(
                    primary(
                        "projects.process",
                        if image { "Apply 4×" } else { "Master audio" },
                        move |s| {
                            let p = &mut s.projects;
                            let method = if image {
                                p.method.clone()
                            } else {
                                "master".into()
                            };
                            if let Some(i) = p.current() {
                                p.run(&s.project, Task::Process(i.id.clone(), method));
                            }
                        },
                    )
                    .grow(1.),
                ),
        )
        .child(txt("Each pass uses the last imported input.", 12., MUTED).wrap())
    }

    fn routing(&self, item: &Item) -> El {
        let mut pane = col()
            .w_full()
            .gap(7.)
            .child(txt("Enhanced texture", 15., TEXT));
        if !item.artwork() && !item.bound() {
            return pane.child(
                txt(
                    "Reference in the source ZIP. Runtime packs accept linked PNG, JPEG, WebP or TIFF images.",
                    12.,
                    MUTED,
                )
                .wrap(),
            );
        }
        if item.bound() {
            pane =
                pane.child(txt(format!("Linked   ·   {}", item.key), 12., ACCENT).wrap_anywhere());
        } else {
            pane = pane.child(
                txt(
                    "Select a target in Textures or enter its key. Leave blank for reference only.",
                    12.,
                    MUTED,
                )
                .wrap(),
            );
        }
        pane = pane.child(
            search("projects.key", &self.key, "Texture key", |s, key| {
                s.projects.key = key
            })
            .w_full(),
        );
        let mut actions = toolbar().child(button(
            "projects.selected-key",
            "Use selection",
            false,
            |s| {
                if let Some(key) = s.textures.selected_key() {
                    s.projects.key = key;
                } else {
                    s.error("Choose a target in Textures.");
                }
            },
        ));
        let changed = !self.key.trim().is_empty() && self.key.trim() != item.key;
        if item.bound() || changed {
            actions = actions.child(
                button(
                    "projects.bind",
                    if changed { "Link" } else { "Unlink" },
                    changed,
                    move |s| {
                        let p = &mut s.projects;
                        if changed && s.textures.original_path(&s.project, p.key.trim()).is_none() {
                            p.fail("Choose an installed key from Textures.");
                            return;
                        }
                        let key = if changed {
                            p.key.trim().to_owned()
                        } else {
                            "-".into()
                        };
                        if let Some(i) = p.current() {
                            p.run(&s.project, Task::Bind(i.id.clone(), key));
                        }
                    },
                )
                .grow(1.),
            );
        }
        pane.child(actions)
    }

    fn inspector(&self, item: &Item, textures: bool) -> El {
        let mut stack = panel()
            .key(format!("projects.details.{}", item.id))
            .w(263.)
            .h_full()
            .padding(12.)
            .gap(11.)
            .scroll(ScrollSpec::default())
            .child(self.history(item));
        if item.removed {
            return stack;
        }
        let process = if cfg!(target_arch = "wasm32") {
            item.artwork()
        } else {
            item.png() || item.recording()
        };
        if process {
            stack = stack.child(divider()).child(self.processor(item));
        }
        if textures {
            stack = stack.child(divider()).child(self.routing(item));
        } else if item.bound() {
            stack = stack.child(divider()).child(
                txt(format!("Texture link preserved · {}", item.key), 12., MUTED).wrap_anywhere(),
            );
        }
        stack.child(divider()).child(
            button("projects.archive", "Archive item", false, |s| {
                if let Some(i) = s.projects.current() {
                    s.projects.run(&s.project, Task::Remove(i.id.clone()));
                }
            })
            .w_full(),
        )
    }

    fn empty(&self, textures: bool) -> El {
        let loading = self.job.is_some();
        let (title, details) = if loading {
            ("Reading project…", "")
        } else if self.archived {
            (
                "Archive",
                "Archived files retain their revisions. Switch to Active to continue editing.",
            )
        } else {
            (
                "Bring your assets into Studio",
                "Import images, sound, models, video, shaders or other files. Studio keeps the original and saves each change as a revision.",
            )
        };
        let mut card = col()
            .w(405.)
            .gap(14.)
            .child(txt(title, 20., TEXT))
            .child(txt(details, 14., MUTED).wrap());
        if !loading && !self.archived {
            card = card
                .child(divider())
                .child(txt("Source ZIP", 15., ACCENT))
                .child(txt(
                    "Export your editable assets for other tools.",
                    13.,
                    MUTED,
                ));
            if textures {
                card = card.child(txt("Runtime ZIP", 15., GOLD)).child(
                    txt(
                        "Link an image to an Enhanced texture key to package it for the game.",
                        13.,
                        MUTED,
                    )
                    .wrap(),
                );
            }
        }
        panel().grow(1.).h_full().center().child(card)
    }

    pub fn view(&self, _cx: &mut Cx<Studio>, project: &Project) -> El {
        let textures = project.has_textures();
        let mut main = row()
            .grow(1.)
            .min_h(0.)
            .w_full()
            .gap(10.)
            .child(self.browser(textures));
        if let Some(item) = self.current() {
            main = main
                .child(self.preview.view(item, self.job.is_some()))
                .child(self.inspector(item, textures));
        } else {
            main = main.child(self.empty(textures));
        }
        let footer = toolbar().child(
            txt(&self.status, 12.5, if self.error { DANGER } else { ACCENT })
                .min_w(0.)
                .grow(1.)
                .truncate_fade(),
        );
        #[cfg(not(target_arch = "wasm32"))]
        let mut footer = footer;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(folder) = self
            .output
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_owned())
        {
            footer = footer.child(button("projects.output", "Show folder", false, move |s| {
                s.open(&folder)
            }));
        }
        let panel = col().grow(1.).min_h(0.).min_w(0.).h_full().gap(8.);
        self.shown.set(true);
        let mut panel = panel
            .child(self.project_bar())
            .child(self.header(textures))
            .child(main)
            .child(footer);
        if let Some(action) = self.naming {
            panel = panel.child(self.name_dialog(action));
        }
        panel
    }
}
