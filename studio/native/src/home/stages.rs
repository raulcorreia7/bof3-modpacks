//! Stage labels and available artwork groups come from the same catalog as the CLI.
use super::*;

include!(concat!(env!("OUT_DIR"), "/stages.rs"));

type Stage = (&'static str, &'static str, &'static str);

fn stage(id: &str) -> &'static Stage {
    STAGES.iter().find(|row| row.0 == id).expect("Studio stage")
}

fn next_step(project: &Project) -> &'static str {
    if !project.has("work/t2-prepared/prepared.json") {
        return "extract";
    }
    if !project.has("catalog/inventory.csv") {
        return "catalog";
    }
    if !project.has_textures() {
        return "textures";
    }
    if !ACTOR_PACKS.iter().all(|group| {
        project.has(&format!("editions/faithful/packs/faithful-{group}-01.zip"))
            || project.has(&format!("editions/faithful/packs/faithful-{group}-01.pk4"))
    }) {
        return "actors";
    }
    if !project.has("duplicates/index.json") {
        return "refresh";
    }
    "status"
}

#[derive(Clone)]
pub(super) struct Form {
    selected: &'static Stage,
    editions: String,
    asset: String,
    anime: bool,
    faithful_model: bool,
    has_textures: bool,
    complete: bool,
}

impl Form {
    pub fn new(project: &Project) -> Self {
        Self {
            selected: stage(next_step(project)),
            editions: "recommended".into(),
            asset: "all".into(),
            anime: false,
            faithful_model: false,
            has_textures: project.has_textures(),
            complete: false,
        }
    }

    pub fn choose(&mut self, id: &str) {
        self.selected = stage(id);
    }

    pub fn id(&self) -> &'static str {
        self.selected.0
    }

    pub fn after_build(&mut self, project: &Project) {
        self.has_textures = project.has_textures();
        if self.has_textures {
            self.faithful_model = false;
        }
        match self.id() {
            "extract" | "catalog" | "textures" | "actors" | "refresh" => {
                self.choose(next_step(project))
            }
            "spells" => self.choose("draw_stream"),
            "audio" => self.choose("listening"),
            _ => {}
        }
    }

    pub fn arguments(&self) -> Vec<&str> {
        match self.id() {
            "textures" | "extra" => {
                let editions: &[&str] = match self.editions.as_str() {
                    "recommended" => &["revamp", "rework"],
                    "all" => &crate::EDITIONS,
                    id => &[id],
                };
                let mut args = Vec::new();
                if self.faithful_model && self.offers_faithful_model() {
                    args.push("--faithful-model");
                }
                args.extend(editions.iter().flat_map(|id| ["--edition", *id]));
                args
            }
            "artwork" | "apply" if self.asset != "all" => vec!["--asset", &self.asset],
            "movies" if self.anime => vec!["--anime"],
            "verify" if self.complete => vec!["--complete"],
            _ => vec![],
        }
    }

    fn offers_faithful_model(&self) -> bool {
        self.id() == "textures" && !self.has_textures
    }

    fn edition_picker(&self) -> El {
        let caption = match self.editions.as_str() {
            "recommended" => "Revamp + Rework",
            "all" => "All editions",
            id => crate::label(id),
        };
        select_lazy(
            "home.variant",
            caption,
            |_| {
                let mut options = vec![
                    ("recommended".into(), "Revamp + Rework".into()),
                    ("all".into(), "All editions".into()),
                ];
                options.extend(
                    crate::EDITIONS
                        .iter()
                        .map(|id| (id.to_string(), crate::label(id).into())),
                );
                options
            },
            |s, id| s.home.local.form.editions = id,
        )
        .w_full()
    }

    fn asset_picker(&self) -> El {
        let caption = ASSETS
            .iter()
            .find(|r| r.0 == self.asset)
            .map_or("All applicable artwork", |r| r.1);
        select_lazy(
            "home.group",
            caption,
            |_| {
                std::iter::once(("all", "All applicable artwork"))
                    .chain(ASSETS.iter().copied())
                    .map(|(id, label)| (id.into(), label.into()))
                    .collect()
            },
            |s, id| s.home.local.form.asset = id,
        )
        .w_full()
    }

    pub fn view(&self) -> El {
        let section = col()
            .w_full()
            .gap(8.)
            .child(
                select_lazy(
                    "home.task",
                    self.selected.1,
                    |_| {
                        STAGES
                            .iter()
                            .map(|(id, label, _)| (id.to_string(), label.to_string()))
                            .collect()
                    },
                    |s, id| s.home.local.form.choose(&id),
                )
                .w_full(),
            )
            .child(txt(self.selected.2, 13., MUTED).wrap_anywhere());
        match self.id() {
            "textures" | "extra" => {
                let picker = section.child(self.edition_picker());
                if !self.offers_faithful_model() {
                    return picker;
                }
                picker.child(
                    button(
                        "home.faithful_model",
                        "Faithful · Anime 6B detail",
                        self.faithful_model,
                        |s| {
                            let form = &mut s.home.local.form;
                            form.faithful_model = !form.faithful_model;
                        },
                    )
                    .help("Use a model-assisted Faithful base only on the first world build"),
                )
            }
            "artwork" | "apply" => section.child(self.asset_picker()),
            "movies" => section.child(button(
                "home.anime",
                "Include RealESRGAN Anime 6B",
                self.anime,
                |s| {
                    let form = &mut s.home.local.form;
                    form.anime = !form.anime;
                },
            )),
            "verify" => section.child(button(
                "home.complete",
                "Require every edition",
                self.complete,
                |s| {
                    let form = &mut s.home.local.form;
                    form.complete = !form.complete;
                },
            )),
            _ => section,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    #[test]
    fn setup_advances_by_available_outputs_and_remembers_choices() {
        let tmp = tempfile::tempdir().unwrap();
        let project = Project::fixture(tmp.path());
        let mut form = Form::new(&project);
        assert_eq!(form.id(), "extract");
        form.editions = "faithful".into();
        for (file, expected) in [
            ("work/t2-prepared/prepared.json", "catalog"),
            ("catalog/inventory.csv", "textures"),
            ("originals/textures.json", "actors"),
            ("editions/faithful/packs/faithful-heroes-01.pk4", "actors"),
            ("editions/faithful/packs/faithful-forms-01.pk4", "actors"),
            ("editions/faithful/packs/faithful-enemies-01.pk4", "refresh"),
            ("duplicates/index.json", "status"),
        ] {
            let path = tmp.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, []).unwrap();
            form.after_build(&project);
            assert_eq!(form.id(), expected);
        }
        form.choose("textures");
        assert_eq!(form.arguments(), ["--edition", "faithful"]);
        form.editions = "all".into();
        assert_eq!(form.arguments().len(), crate::EDITIONS.len() * 2);
    }

    #[test]
    fn faithful_model_only_applies_to_the_first_build() {
        let tmp = tempfile::tempdir().unwrap();
        let project = Project::fixture(tmp.path());
        let mut form = Form::new(&project);
        form.choose("textures");
        form.editions = "faithful".into();
        assert!(form.offers_faithful_model());
        assert_eq!(form.arguments(), ["--edition", "faithful"]);
        form.faithful_model = true;
        assert_eq!(
            form.arguments(),
            ["--faithful-model", "--edition", "faithful"]
        );

        let index = tmp.path().join("originals/textures.json");
        fs::create_dir_all(index.parent().unwrap()).unwrap();
        fs::write(index, []).unwrap();
        form.after_build(&project);
        form.choose("textures");
        assert!(!form.offers_faithful_model());
        assert_eq!(form.arguments(), ["--edition", "faithful"]);
        assert!(!Form::new(&project).offers_faithful_model());
    }

    #[test]
    fn stage_options_never_leak_across_commands() {
        let mut form = Form::new(&Project::fixture(PathBuf::new()));
        form.asset = "icons".into();
        form.anime = true;
        form.faithful_model = true;
        form.complete = true;
        for (id, _, _) in STAGES {
            form.choose(id);
            let expected: &[&str] = match *id {
                "artwork" | "apply" => &["--asset", "icons"],
                "textures" => &[
                    "--faithful-model",
                    "--edition",
                    "revamp",
                    "--edition",
                    "rework",
                ],
                "extra" => &["--edition", "revamp", "--edition", "rework"],
                "movies" => &["--anime"],
                "verify" => &["--complete"],
                _ => &[],
            };
            assert_eq!(form.arguments(), expected);
        }
    }
}
