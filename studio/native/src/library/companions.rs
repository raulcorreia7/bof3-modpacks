use super::{Library, catalog::Filters, files};
use crate::{Tab, ui::*};
use rune::{El, col, el};
use std::path::Path;

impl Library {
    fn navigate(&mut self, root: &Path, filters: Filters, index: Option<usize>) {
        if let Some(i) = self.selected {
            self.back.push((self.filters.clone(), i))
        }
        self.restore(root, filters, index);
    }

    fn restore(&mut self, root: &Path, filters: Filters, index: Option<usize>) {
        self.filters = filters;
        self.results = self.catalog.results(&self.filters);
        self.generation = self.generation.wrapping_add(1);
        let target = index
            .filter(|i| self.results.contains(i))
            .or_else(|| self.results.first().copied());
        self.choose(root, target);
    }

    pub(super) fn companions(&self, i: usize) -> El {
        let row = &self.catalog.entries[i];
        let mut bar = toolbar();
        if !self.back.is_empty() {
            bar = bar.child(button("library.back", "← Back", false, |s| {
                if let Some((filters, index)) = s.library.back.pop() {
                    s.library.restore(&s.project.root, filters, Some(index));
                }
            }));
        }
        if let Some(source) = row.archive() {
            let archive = source.to_owned();
            bar = bar.child(button(
                "library.source",
                "Source",
                self.filters.source == archive,
                move |s| {
                    s.library.navigate(
                        &s.project.root,
                        Filters {
                            source: archive.clone(),
                            ..Default::default()
                        },
                        Some(i),
                    )
                },
            ));
            if row.slot.parse::<usize>().is_ok() {
                let archive = source.to_owned();
                let slot = row.slot.clone();
                bar = bar.child(button(
                    "library.slot",
                    "Slot",
                    self.filters.slot == slot,
                    move |s| {
                        s.library.navigate(
                            &s.project.root,
                            Filters {
                                source: archive.clone(),
                                slot: slot.clone(),
                                ..Default::default()
                            },
                            Some(i),
                        )
                    },
                ));
            }
        }
        if !row.folder().is_empty() {
            let dir = row.folder().to_owned();
            bar = bar.child(button(
                "library.siblings",
                "Folder",
                self.filters.folder == dir,
                move |s| {
                    s.library.navigate(
                        &s.project.root,
                        Filters {
                            folder: dir.clone(),
                            ..Default::default()
                        },
                        Some(i),
                    )
                },
            ));
        }
        if self.links.is_empty() {
            return bar.child(el().grow(1.));
        }
        let options = self
            .links
            .iter()
            .map(|&j| {
                let other = &self.catalog.entries[j];
                (
                    j.to_string(),
                    format!("{} · {} · {}", other.stage, other.kind, other.file()),
                )
            })
            .collect();
        bar.child(
            select("library.links", "Companion files", options, |s, value| {
                if let Ok(index) = value.parse::<usize>() {
                    let folder = s.library.catalog.entries[index].folder().into();
                    s.library.navigate(
                        &s.project.root,
                        Filters {
                            folder,
                            ..Default::default()
                        },
                        Some(index),
                    )
                }
            })
            .grow(1.)
            .min_w(0.),
        )
    }

    fn audition(&mut self, root: &Path) -> Result<(), String> {
        if self.playback.take().is_some() {
            return Ok(());
        }
        let row = &self.catalog.entries[self.tracks[self.track]];
        let path = files::local(root, &row.path)?;
        self.playback = Some(files::Playback::start(&path, self.volume)?);
        Ok(())
    }

    pub(super) fn audio_bar(&self, compact: bool) -> El {
        let current = &self.catalog.entries[self.tracks[self.track]];
        let mut bar = toolbar().child(primary(
            "library.play",
            if self.playback.is_some() {
                "Stop"
            } else {
                "Play"
            },
            |s| {
                if let Err(e) = s.library.audition(&s.project.root) {
                    s.error(e)
                }
            },
        ));
        if self.tracks.len() > 1 {
            let options = self
                .tracks
                .iter()
                .enumerate()
                .map(|(i, &j)| (i.to_string(), self.catalog.entries[j].file().to_owned()))
                .collect();
            bar = bar.child(
                select("library.samples", current.file(), options, |s, value| {
                    if let Ok(track) = value.parse::<usize>() {
                        s.library.playback = None;
                        s.library.track = track;
                    }
                })
                .grow(1.)
                .min_w(0.),
            );
        } else {
            bar = bar.child(
                txt(current.file(), 13., ACCENT)
                    .grow(1.)
                    .min_w(0.)
                    .truncate(),
            );
        }
        if current.path.starts_with("work/t2-prepared/audio/") {
            let path = current.path.clone();
            bar = bar.child(button(
                "library.audio",
                "Open in Audio",
                false,
                move |s| match s.audio.open_path(&s.project, Path::new(&path)) {
                    Ok(()) => s.switch(Tab::Audio),
                    Err(e) => s.error(e),
                },
            ));
        }
        let sound = self.volume.controls("library.audio", |s, level| {
            s.library.set_volume(level);
        });
        if compact {
            col().w_full().gap(3.).child(bar).child(sound)
        } else {
            bar.child(sound)
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::library::catalog::Catalog;
    #[test]
    fn back_restores_selection_and_json_draft() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir(root.join("catalog")).unwrap();
        let csv = concat!(
            "stage,group,section,asset,source,slot,format,path,bytes\n",
            "Prepared,Audio,Banks,First,FOO.EMI,,json,one.json,2\n",
            "Prepared,Audio,Banks,Second,BAR.EMI,,json,two.json,2\n",
        );
        std::fs::write(root.join("catalog/inventory.csv"), csv).unwrap();
        for path in ["one.json", "two.json"] {
            std::fs::write(root.join(path), "{}").unwrap();
        }
        let mut library = Library {
            catalog: Catalog::read(&root).unwrap(),
            ..Default::default()
        };
        library.filters.query = "Second".into();
        library.filter(&root);
        let path = root.join("two.json");
        library.drafts.get_mut(&path).unwrap().text = "[]".into();
        library.navigate(&root, Filters::default(), Some(0));
        assert!(library.dirty());
        let (filters, index) = library.back.pop().unwrap();
        library.restore(&root, filters, Some(index));
        assert_eq!(library.selected, Some(1));
        assert_eq!(library.filters.query, "Second");
        assert_eq!(library.drafts[&path].text, "[]");
        assert_eq!(std::fs::read_to_string(path).unwrap(), "{}");
    }
}
