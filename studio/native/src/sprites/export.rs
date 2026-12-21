//! All edits land in fresh folders under edits/sprites. Export side B.
use super::{ORIGINAL, Source, player};
use crate::{Studio, ui::*};
use rune::{El, spacer};
use std::{
    path::PathBuf,
    process::Command,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

type Output = Result<PathBuf, String>;
#[derive(Default)]
pub(super) struct Job {
    pending: Option<Receiver<Output>>,
    result: Option<Output>,
}

enum Kind {
    Pack(super::project::Recipe),
    Strip,
    Sheet,
    Open,
}

pub(super) fn build_pack(s: &mut Studio) {
    if let Some(recipe) = player(s).recipe() {
        start(s, Kind::Pack(recipe));
    }
}

fn start(s: &mut Studio, kind: Kind) {
    let root = s.project.root.clone();
    let mut command = Command::new(&s.project.python);
    command.current_dir(&s.project.mods);
    let p = player(s);
    if p.export.pending.is_some() {
        return;
    }
    let folder = p.banks[p.selected].folder.clone();
    let id = p.sides[1];
    let edits = root.join("edits/sprites");
    let (tx, rx) = mpsc::channel();
    p.export = Job {
        pending: Some(rx),
        result: None,
    };
    let sheet = p.sheet.clone();
    let tag = p.tag;
    thread::spawn(move || {
        let result = (|| {
            if matches!(kind, Kind::Strip) {
                let src = Source::new(&root, &folder, id)?;
                return sheet.export(&src, &sheet.tags[tag], &edits);
            }
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let dest = edits.join(format!("{folder}-{id}-{stamp}"));
            if let Kind::Pack(recipe) = kind {
                recipe.save(&dest)?;
                command
                    .args(["-m", "studio", "character_packs"])
                    .arg(root)
                    .arg(dest.join("character.zip"))
                    .arg("--recipe")
                    .arg(dest.join("recipe.json"));
            } else {
                let edition = if id == ORIGINAL { "native" } else { id };
                command
                    .args(["-m", "studio", "interchange", "sprite"])
                    .arg(root)
                    .arg(folder)
                    .arg(&dest)
                    .args(["--edition", edition]);
                if matches!(kind, Kind::Open) {
                    command.arg("--open");
                }
            }
            let out = command.output().map_err(|e| e.to_string())?;
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr)
                    .lines()
                    .last()
                    .unwrap_or("Export failed")
                    .to_owned());
            }
            Ok(dest)
        })();
        let _ = tx.send(result);
    });
}

impl Job {
    pub(super) fn poll(&mut self) -> bool {
        let Some(rx) = &self.pending else {
            return false;
        };
        self.result = Some(match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Disconnected) => Err("Export thread stopped".to_owned()),
            Err(TryRecvError::Empty) => return false,
        });
        self.pending = None;
        true
    }

    pub(super) fn view(&self) -> El {
        if self.pending.is_some() {
            return toolbar().child(txt("Exporting a working copy…", 13., GOLD));
        }
        let mut line = toolbar()
            .child(txt("Source B", 12., GOLD))
            .child(button("sprites.strip", "Clip PNG", false, |s| {
                start(s, Kind::Strip)
            }))
            .child(button("sprites.sheet", "Sheet .aseprite", false, |s| {
                start(s, Kind::Sheet)
            }))
            .child(button("sprites.open", "Edit in Aseprite", false, |s| {
                start(s, Kind::Open)
            }))
            .child(spacer());
        match &self.result {
            Some(Ok(path)) => {
                let path = path.clone();
                line = line.child(button("sprites.output", "Show files", false, move |s| {
                    s.open(&path)
                }));
            }
            Some(Err(error)) => {
                let error = error.clone();
                return rune::col()
                    .child(line)
                    .child(txt(error, 12., DANGER).truncate());
            }
            None => {}
        }
        line
    }
}
