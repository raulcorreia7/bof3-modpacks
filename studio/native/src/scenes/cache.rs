//! Keep only the selected pair and one page of thumbnails.
use rune::Pixels;
use std::{
    collections::HashMap,
    path::{Component, Path, PathBuf},
};

pub(super) fn relative(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\\', ':', '?', '#', '%', '\0'])
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

#[derive(Clone, Hash, PartialEq, Eq)]
pub(super) enum Key {
    Full(String),
    Thumb(String),
}

fn thumbnail(image: &image::DynamicImage) -> Pixels {
    let small = image.resize(144, 100, image::imageops::FilterType::Nearest);
    Pixels::from_rgba(small.width(), small.height(), small.into_rgba8().into_raw())
}

pub(super) struct Cache {
    images: HashMap<Key, Option<Pixels>>,
    wanted: Vec<Key>,
    loader: Loader,
}

impl Cache {
    pub(super) fn new(root: PathBuf) -> Self {
        Self {
            images: HashMap::new(),
            wanted: Vec::new(),
            loader: Loader::new(root),
        }
    }

    pub(super) fn request(&mut self, keys: Vec<Key>) {
        if self.wanted == keys {
            return;
        }
        self.wanted = keys;
        self.images.retain(|key, _| self.wanted.contains(key));
        self.loader.request(
            self.wanted
                .iter()
                .filter(|key| !self.images.contains_key(key))
                .cloned()
                .collect(),
        );
    }

    pub(super) fn retry(&mut self) {
        self.images.retain(|_, value| value.is_some());
        let keys = std::mem::take(&mut self.wanted);
        self.request(keys);
    }

    pub(super) fn poll(&mut self) -> bool {
        let mut changed = false;
        for (key, image) in self.loader.ready() {
            if self.wanted.contains(&key) {
                self.images.insert(key, image);
                changed = true;
            }
        }
        changed
    }

    pub(super) fn get(&self, key: &Key) -> Option<&Option<Pixels>> {
        self.images.get(key)
    }
}

type Loaded = (Key, Option<Pixels>);

#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};

#[cfg(not(target_arch = "wasm32"))]
struct Loader {
    requests: Sender<Vec<Key>>,
    ready: Receiver<Loaded>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Loader {
    fn new(root: PathBuf) -> Self {
        let (requests, worker) = channel::<Vec<Key>>();
        let (results, ready) = sync_channel(4);
        std::thread::spawn(move || {
            while let Ok(mut batch) = worker.recv() {
                batch.reverse();
                while let Some(key) = batch.pop() {
                    let image = match &key {
                        Key::Full(file) => crate::ui::load(&root.join(file)).ok(),
                        Key::Thumb(file) => crate::storage::image(root.join(file))
                            .as_ref()
                            .ok()
                            .map(thumbnail),
                    };
                    if results.send((key, image)).is_err() {
                        return;
                    }
                    if let Some(new) = worker.try_iter().last() {
                        batch = new;
                        batch.reverse();
                    }
                }
            }
        });
        Self { requests, ready }
    }

    fn request(&mut self, keys: Vec<Key>) {
        let _ = self.requests.send(keys);
    }

    fn ready(&mut self) -> impl Iterator<Item = Loaded> + '_ {
        self.ready.try_iter()
    }
}

#[cfg(target_arch = "wasm32")]
struct Loader {
    root: PathBuf,
    pending: Vec<Key>,
    jobs: Vec<(String, crate::web::Job<Vec<u8>>)>,
}

#[cfg(target_arch = "wasm32")]
impl Key {
    fn file(&self) -> &str {
        match self {
            Self::Full(file) | Self::Thumb(file) => file,
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl Loader {
    fn new(root: PathBuf) -> Self {
        Self {
            root,
            pending: vec![],
            jobs: vec![],
        }
    }

    fn request(&mut self, keys: Vec<Key>) {
        // Dropping a Job does not cancel the HTTP request. Keep it in the
        // concurrency limit and discard stale bytes before decoding them.
        self.pending = keys;
    }

    fn complete(&mut self, file: String, result: Result<Vec<u8>, String>) -> Vec<Loaded> {
        let thumb = Key::Thumb(file.clone());
        let full = Key::Full(file.clone());
        let mut ready = vec![];
        if !self.pending.contains(&thumb) && !self.pending.contains(&full) {
            return ready;
        }
        let image = result
            .ok()
            .and_then(|bytes| image::load_from_memory(&bytes).ok());
        if self.pending.contains(&thumb) {
            ready.push((thumb, image.as_ref().map(thumbnail)));
        }
        if self.pending.contains(&full) {
            ready.push((
                full,
                image.map(|im| {
                    Pixels::from_rgba(im.width(), im.height(), im.into_rgba8().into_raw())
                }),
            ));
        }
        self.pending.retain(|k| k.file() != file);
        ready
    }

    // Poll only on the active tab. Prioritize the pair and decode at most one
    // file per frame, even when every thumbnail is already in the HTTP cache.
    fn ready(&mut self) -> Vec<Loaded> {
        let mut ready = vec![];
        if let Some((i, result)) = self
            .jobs
            .iter_mut()
            .enumerate()
            .find_map(|(i, (_, job))| job.take().map(|result| (i, result)))
        {
            let (file, _) = self.jobs.remove(i);
            ready = self.complete(file, result);
        }

        for key in &self.pending {
            if self.jobs.len() >= 3 {
                break;
            }
            let file = key.file();
            if !self.jobs.iter().any(|(f, _)| f == file) {
                self.jobs
                    .push((file.into(), crate::web::fetch(&self.root.join(file))));
            }
        }
        ready
    }
}
