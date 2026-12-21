use super::{Kind, Layer, Load, Sequence, Sheet, Transport, assets::Binding};
use image::RgbaImage;
use rune::Pixels;
use std::{collections::VecDeque, path::Path};

pub(crate) struct Playback {
    pub stream: Sequence,
    pub transport: Transport,
    pub active: [bool; 3],
    legacy: Layer,
    current: Layer,
    bindings: Vec<Option<Binding>>,
    pending: VecDeque<(usize, Option<RgbaImage>)>,
    jobs: Vec<(usize, Load<Binding>)>,
    #[cfg(target_arch = "wasm32")]
    prefetch: crate::storage::images::Prefetch,
    layers: [bool; 3],
    edition: String,
    refresh: bool,
}

impl Playback {
    pub fn new(stream: Sequence, root: &Path) -> Self {
        let legacy = Layer::new(&stream, 1);
        let current = Layer::new(&stream, 4);
        let transport = Transport::new(&stream, root);
        let bindings = stream.textures.iter().map(|_| None).collect();
        let mut layers = [false; 3];
        for draw in stream.frames.iter().flatten() {
            layers[draw.layer as usize] = true;
        }
        Self {
            stream,
            transport,
            active: [true; 3],
            legacy,
            current,
            bindings,
            pending: VecDeque::new(),
            jobs: Vec::new(),
            #[cfg(target_arch = "wasm32")]
            prefetch: Default::default(),
            layers,
            edition: String::new(),
            refresh: true,
        }
    }

    pub fn reload(&mut self) {
        self.transport.pause();
        self.refresh = true;
    }

    pub fn pending(&self) -> usize {
        self.pending.len() + self.jobs.len()
    }

    pub fn ready(&self) -> bool {
        !self.refresh && self.pending() == 0
    }

    pub fn pair(&self) -> (&Pixels, &Pixels) {
        (&self.legacy.pixels, &self.current.pixels)
    }

    pub fn replacements(&self) -> usize {
        self.bindings
            .iter()
            .flatten()
            .filter(|b| b.replaced())
            .count()
    }

    pub fn edited(&self) -> usize {
        self.bindings.iter().flatten().filter(|b| b.edited).count()
    }

    pub fn missing(&self) -> usize {
        self.stream
            .textures
            .iter()
            .zip(&self.bindings)
            .filter(|(t, b)| !t.pack.is_empty() && b.as_ref().is_some_and(|b| !b.replaced()))
            .count()
    }

    pub fn layers(&self) -> impl Iterator<Item = Kind> {
        Kind::ALL.into_iter().filter(|&k| self.layers[k as usize])
    }

    pub fn editable(&self) -> bool {
        self.stream.textures.iter().any(|t| !t.slots.is_empty())
    }

    pub fn keys(&self) -> Vec<(String, String)> {
        let mut seen = std::collections::HashSet::new();
        self.stream
            .textures
            .iter()
            .filter(|t| !t.slots.is_empty() && seen.insert(&t.key))
            .map(|t| (t.key.clone(), t.pack.clone()))
            .collect()
    }

    pub fn poll(
        &mut self,
        root: &Path,
        edition: &str,
        sheets: &[Sheet],
        edits: bool,
        draft: impl Fn(&str) -> Option<RgbaImage>,
    ) -> Result<bool, String> {
        let mut changed = self.transport.poll(&self.stream);
        if self.refresh {
            let interrupted = self.pending() != 0;
            self.jobs.clear();
            // A return from the texture editor may change only one key.
            // Retain every unaffected binding, including native-only actors.
            self.pending = (0..self.stream.textures.len())
                .filter_map(|i| {
                    let t = &self.stream.textures[i];
                    let preview = if edits { draft(&t.key) } else { None };
                    let dirty = interrupted
                        || preview.is_some()
                        || self.bindings[i].as_ref().is_none_or(|b| b.edited)
                        || (!t.pack.is_empty() && self.edition != edition)
                        || (edits && t.has_edits(root, edition, sheets));
                    dirty.then_some((i, preview))
                })
                .collect();
            #[cfg(target_arch = "wasm32")]
            {
                self.prefetch = crate::storage::images::Prefetch::new(
                    self.pending.iter().flat_map(|(i, draft)| {
                        self.stream.textures[*i].preview_paths(
                            root,
                            edition,
                            edits,
                            draft.is_some(),
                        )
                    }),
                );
            }
            self.refresh = false;
            changed = true;
        }
        #[cfg(target_arch = "wasm32")]
        if self.prefetch.pending() {
            return Ok(changed);
        }
        let before = self.pending();
        for index in (0..self.jobs.len()).rev() {
            let Some(result) = self.jobs[index].1.take() else {
                continue;
            };
            let (id, _) = self.jobs.swap_remove(index);
            self.bind(id, result)?;
        }
        #[cfg(target_arch = "wasm32")]
        let start = web_time::Instant::now();
        while self.jobs.len() < 12 {
            let Some((id, preview)) = self.pending.pop_front() else {
                break;
            };
            let texture = &self.stream.textures[id];
            let job = texture.load(root, edition, sheets, edits, preview);
            #[cfg(target_arch = "wasm32")]
            let mut job = job;
            #[cfg(target_arch = "wasm32")]
            if let Some(result) = job.take() {
                self.bind(id, result)?;
                // Cached PNGs decode on the main thread. Yield before the next paint.
                if start.elapsed() >= std::time::Duration::from_millis(5) {
                    break;
                }
                continue;
            }
            self.jobs.push((id, job));
        }
        if self.pending() != 0 {
            return Ok(changed || self.pending() != before);
        }
        if self.edition != edition {
            self.edition = edition.into();
        }
        Ok(self.paint() || changed || before != 0)
    }

    fn bind(&mut self, id: usize, result: Result<Binding, String>) -> Result<(), String> {
        let next = result.map_err(|e| format!("{} · {e}", self.stream.textures[id].key))?;
        if self.bindings[id]
            .as_ref()
            .is_none_or(|old| old.current() != next.current())
        {
            self.current.invalidate(id);
        }
        if self.bindings[id]
            .as_ref()
            .is_none_or(|old| old.legacy != next.legacy)
        {
            self.legacy.invalidate(id);
        }
        self.bindings[id] = Some(next);
        Ok(())
    }

    pub(super) fn paint(&mut self) -> bool {
        let frame = self.transport.frame;
        let left = self
            .legacy
            .render(&self.stream, frame, &self.bindings, self.active);
        let right = self
            .current
            .render(&self.stream, frame, &self.bindings, self.active);
        left || right
    }
}
