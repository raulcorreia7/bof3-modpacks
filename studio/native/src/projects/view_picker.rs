use super::*;
use crate::projects::Naming;
use rune::Tx;
use std::collections::HashSet;

impl Projects {
    fn draft_name(&self) -> &str {
        self.projects
            .iter()
            .find(|(id, _)| *id == self.draft)
            .map_or("", |(_, name)| name.as_str())
    }

    fn choices(&self) -> Vec<(String, String)> {
        let mut seen = HashSet::new();
        let mut duplicate = HashSet::new();
        for (_, name) in &self.projects {
            if !seen.insert(name) {
                duplicate.insert(name);
            }
        }
        self.projects
            .iter()
            .map(|(id, name)| {
                let label = if duplicate.contains(name) {
                    format!("{name} · {id}")
                } else {
                    name.clone()
                };
                (id.clone(), label)
            })
            .collect()
    }

    fn name_button(&self, action: Naming, key: &str, label: &'static str) -> El {
        control(key, label, false)
            .child(txt(label, 13., TEXT))
            .on_press(move |s: &mut Studio, tx: &mut Tx| {
                let p = &mut s.projects;
                if !p.ready() {
                    return;
                }
                p.name = match action {
                    Naming::New => String::new(),
                    Naming::Rename => p.draft_name().to_owned(),
                };
                p.naming = Some(action);
                tx.focus("projects.name", true);
            })
    }

    pub(super) fn project_bar(&self) -> El {
        let mut bar = toolbar().key("projects.picker");
        if self.draft.is_empty() {
            return bar.child(txt("Projects", 14., TEXT));
        }
        let choices = self.choices();
        let caption = choices
            .iter()
            .find(|(id, _)| *id == self.draft)
            .map_or_else(|| self.draft_name().to_owned(), |(_, name)| name.clone());
        let where_saved = if cfg!(target_arch = "wasm32") {
            "Saved in this browser"
        } else {
            "Saved in this workspace"
        };
        bar = bar
            .child(txt("Project", 13., MUTED))
            .child(
                select("projects.open-draft", caption, choices, |s, id| {
                    s.projects.run(&s.project, Task::Open(id));
                })
                .w(263.),
            )
            .child(self.name_button(Naming::New, "projects.new", "New project"))
            .child(self.name_button(Naming::Rename, "projects.rename", "Rename"))
            .child(spacer());
        bar.child(txt(where_saved, 12., MUTED))
    }

    fn confirm_name(s: &mut Studio) {
        let p = &mut s.projects;
        let name = p.name.trim();
        if !valid_name(name) {
            return;
        }
        let Some(action) = p.naming.take() else {
            return;
        };
        let task = match action {
            Naming::New => Task::New(name.to_owned()),
            Naming::Rename => Task::Rename(name.to_owned()),
        };
        p.run(&s.project, task);
    }

    pub(super) fn name_dialog(&self, action: Naming) -> El {
        let close = |s: &mut Studio| s.projects.naming = None;
        let (heading, submit) = match action {
            Naming::New => ("New project", "Create"),
            Naming::Rename => ("Rename project", "Rename"),
        };
        let mut dialog = panel()
            .key("projects.name.dialog")
            .role("dialog")
            .label(heading)
            .modal(true, close)
            .w(390.)
            .padding(17.)
            .gap(12.)
            .child(txt(heading, 17., TEXT))
            .child(
                search("projects.name", &self.name, "Project name", |s, name| {
                    s.projects.name = name
                })
                .w_full()
                .on_submit(|s: &mut Studio, _| Self::confirm_name(s)),
            );
        let valid = valid_name(self.name.trim());
        if !valid && !self.name.is_empty() {
            dialog = dialog.child(txt("Use 1 to 1024 characters on one line.", 12., DANGER));
        }
        dialog = dialog.child(
            toolbar()
                .child(spacer())
                .child(button("projects.name.cancel", "Cancel", false, close))
                .child(
                    primary("projects.name.confirm", submit, Self::confirm_name).disabled(!valid),
                ),
        );
        el().key("projects.name.scrim")
            .pin(Some(0.), Some(0.), Some(0.), Some(0.))
            .fill(Color::BLACK.alpha(0.6))
            .center()
            .child(dialog)
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.chars().count() <= 1024 && !name.chars().any(|c| c < ' ')
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copied_projects_with_the_same_name_are_distinguishable() {
        let p = Projects {
            draft: "b".into(),
            projects: vec![
                ("a".into(), "Forest".into()),
                ("b".into(), "Forest".into()),
                ("c".into(), "Lake".into()),
            ],
            ..Projects::default()
        };
        let choices = p.choices();
        assert_ne!(choices[0].1, choices[1].1);
        assert_eq!(choices[2].1, "Lake");
        assert_eq!(p.draft_name(), "Forest");
    }
}
