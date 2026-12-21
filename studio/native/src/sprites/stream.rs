//! Only request visible rows, the active pair and a short playback window.
use super::{Bank, ORIGINAL, Player, Source, Sprites, next_frame, project, read, thumbnail};
use crate::{Project, storage, web};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use web_time::Instant;

#[derive(Default)]
pub(super) struct Startup {
    pub(super) sheet: Option<String>,
    task: Option<web::Job<()>>,
}

impl Sprites {
    pub(super) fn start(&mut self, project: &Project) -> bool {
        let pending = self.startup.as_mut().unwrap();
        let task = pending.task.get_or_insert_with(|| {
            let root = project.root.clone();
            web::Job::spawn(async move {
                let index = root.join("frames/index.json");
                web::get(&index).await?;
                let banks: Vec<Bank> = read(&index)?;
                let first = banks.first().ok_or("No sprite banks")?;
                web::get(&root.join("characters.json")).await?;
                let _ = web::get(&root.join("palettes/sheets.json")).await;
                web::get(&root.join("frames").join(&first.folder).join("frames.json")).await?;
                Ok(())
            })
        });
        let Some(result) = task.take() else {
            return false;
        };
        let request = self.startup.take().and_then(|pending| pending.sheet);
        self.player = result.and_then(|_| Player::new(project));
        if self.player.is_ok()
            && let Some(sheet) = request
            && !self.open_sheet(&sheet)
        {
            self.player = Err(format!("Sheet {sheet} is unavailable."));
        }
        true
    }
}

type Fetch = web::Job<Vec<u8>>;

struct Replacement {
    address: (usize, usize, &'static str),
    size: [u32; 2],
    task: web::Job<PathBuf>,
}

#[derive(Default)]
pub(super) struct Stream {
    bank: Option<(usize, usize, Fetch)>,
    thumbs: Vec<(PathBuf, String, usize)>,
    queued_thumbs: bool,
    requests: HashMap<PathBuf, Fetch>,
    waiting: Vec<PathBuf>,
    replacement: Option<Replacement>,
}

impl Stream {
    pub(super) fn switching(&self) -> bool {
        self.bank.is_some()
    }

    pub(super) fn loading(&self) -> bool {
        self.switching() || !self.waiting.is_empty()
    }

    pub(super) fn load_bank(
        &mut self,
        root: &Path,
        bank: &str,
        index: usize,
        tag: usize,
        selected: usize,
    ) -> bool {
        self.bank = None;
        self.waiting.clear();
        let path = root.join("frames").join(bank).join("frames.json");
        if index == selected || storage::cached(&path) {
            return false;
        }
        self.bank = Some((index, tag, web::fetch(&path)));
        true
    }

    pub(super) fn reset_thumbnails(&mut self) {
        self.thumbs.clear();
        self.queued_thumbs = false;
    }

    pub(super) fn thumbnail_ready(&mut self, root: &Path, folder: &str, tick: usize) -> bool {
        let Ok(src) = Source::new(root, folder, ORIGINAL) else {
            return false;
        };
        let path = src.folder.join(format!("{tick:04}.png"));
        let ready = storage::cached(&path);
        self.thumbs.push((path, folder.to_string(), tick));
        ready
    }

    fn fetch(&mut self, path: &Path) {
        if !storage::cached(path) && !self.requests.contains_key(path) {
            self.requests.insert(path.into(), web::fetch(path));
        }
    }
}

impl Player {
    pub(super) fn pick_png(&mut self, w: u32, h: u32) {
        self.stream.replacement = Some(Replacement {
            address: (self.selected, self.frame, self.sides[1]),
            size: [w, h],
            task: web::pick(".png,image/png"),
        });
    }

    fn import(&mut self, root: &Path) -> bool {
        let Some(pick) = &mut self.stream.replacement else {
            return false;
        };
        let Some(result) = pick.task.take() else {
            return false;
        };
        let [w, h] = pick.size;
        let same = pick.address == (self.selected, self.frame, self.sides[1]);
        self.stream.replacement = None;
        let result = result.and_then(|path| {
            let image = if same && !self.stream.switching() {
                project::replacement(&path, w, h)
            } else {
                Err("Selection changed. Choose the PNG again.".into())
            };
            storage::remove(&path);
            image
        });
        match result {
            Ok(image) => self.replace(root, image),
            Err(error) => self.export.error(error),
        }
        true
    }

    pub(super) fn frames_ready(&mut self, root: &Path) -> bool {
        let bank = &self.banks[self.selected].folder;
        let stream = &mut self.stream;
        stream.waiting.clear();
        let mut frame = self.frame;
        let lookahead = if self.deadline.is_some() { 3 } else { 0 };
        for _ in 0..=lookahead {
            for id in self.sides {
                let Ok(source) = Source::new(root, bank, id) else {
                    continue;
                };
                let path = source.path(&self.sheet.frames[frame], frame);
                if storage::cached(&path) {
                    continue;
                }
                stream.fetch(&path);
                if frame == self.frame {
                    stream.waiting.push(path);
                }
            }
            frame = next_frame(&self.sheet.tags[self.tag], frame);
            if frame == self.frame {
                break;
            }
        }
        if !stream.waiting.is_empty() && self.deadline.is_none() {
            self.pair = Err(String::new());
        }
        stream.waiting.is_empty()
    }

    fn complete_frame(&mut self, root: &Path, path: &Path, error: Option<String>) {
        if let Some(message) = error {
            self.deadline = None;
            self.pair = Err(message);
            self.stream.waiting.clear();
            return;
        }
        self.stream.waiting.retain(|p| p != path);
        if !self.stream.waiting.is_empty() {
            return;
        }
        self.refresh(root);
        let now = Instant::now();
        if self.deadline.is_some_and(|deadline| deadline < now) {
            self.deadline = Some(now + self.delay());
        }
    }

    pub(super) fn stream_poll(&mut self, root: &Path) -> bool {
        let mut changed = self.import(root);
        if let Some((index, tag, task)) = &mut self.stream.bank {
            let Some(result) = task.take() else {
                return changed;
            };
            let (index, tag) = (*index, *tag);
            self.stream.bank = None;
            match result {
                Ok(_) => self.choose(index, tag, root),
                Err(message) => self.pair = Err(message),
            }
            changed = true;
        }

        let mut ready = vec![];
        self.stream.requests.retain(|path, task| {
            let Some(result) = task.take() else {
                return true;
            };
            ready.push((path.clone(), result.err()));
            false
        });
        for (path, error) in ready {
            if self.stream.waiting.contains(&path) {
                self.complete_frame(root, &path, error);
                changed = true;
            }
            for (i, (thumb, folder, tick)) in self.stream.thumbs.iter().enumerate() {
                if thumb == &path && storage::cached(thumb) {
                    self.thumbnails[i] = thumbnail(root, folder, *tick);
                    changed = true;
                }
            }
        }
        if !self.stream.loading() && !self.stream.queued_thumbs {
            self.stream.queued_thumbs = true;
            for (i, (path, _, _)) in self.stream.thumbs.iter().enumerate() {
                if self.thumbnails[i].is_none() {
                    self.stream
                        .requests
                        .entry(path.clone())
                        .or_insert_with(|| web::fetch(path));
                }
            }
        }
        changed
    }
}
