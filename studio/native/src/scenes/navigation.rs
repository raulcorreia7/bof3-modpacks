use super::{
    ART, CONTROL, FIELDS, GROUPS, Key, NEW, PAGE, PATCHES, STORY, Scenes, cache, difference,
    frames, modes, toggles,
};
use crate::{Project, canvas::Canvas};
use rune::Tx;
use std::collections::{HashMap, HashSet};

impl Scenes {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn add_field_capture(&mut self, row: &[u8]) -> Result<String, String> {
        let shot: super::Shot = serde_json::from_slice(row).map_err(|e| e.to_string())?;
        let frame = frames(vec![shot])
            .pop()
            .filter(|f| f.group == PATCHES)
            .ok_or("Expected a matched field comparison.")?;
        let id = frame.id.clone();
        if !self.frames.iter().any(|f| f.id == id) {
            self.frames.push(frame);
        }
        Ok(id)
    }

    pub(crate) fn pin(
        &self,
        project: &Project,
        side: crate::compare::Side,
    ) -> Result<crate::compare::Pin, String> {
        use crate::compare::{Origin, Pin, Side, Source};

        let frame = &self.frames[*self.matched.get(self.position).ok_or("Select a scene.")?];
        let pair = frame
            .pair(self.sides)
            .ok_or("Choose an available comparison.")?;
        let i = usize::from(side == Side::B);
        let path = pair.paths[i];
        let capture = Source::File(project.root.join(path));
        // Preserve the actual control if both lanes have been switched to
        // treatments. Matched retail footage is a source in its own right.
        let control = if frame.resolve(self.sides[i]) == "disc" && frame.shots.contains_key("disc")
        {
            path
        } else if frame.toggle.is_some() {
            pair.paths[0]
        } else if frame.shots.contains_key("fixed") {
            frame.pair(["control", "fixed"]).unwrap().paths[0]
        } else {
            frame
                .pair([frame.baseline(); 2])
                .ok_or("Missing source frame.")?
                .paths[0]
        };
        let pin = Pin::new(
            format!("capture:{path}"),
            format!("{} · {}", frame.title.replace('\n', " · "), pair.labels[i]),
            Origin::Capture,
            capture.clone(),
        )
        .detail(format!("{} · Captured frame", frame.group))
        .original(Source::File(project.root.join(control)));
        Ok(if control == path {
            pin
        } else {
            pin.modern(capture)
        })
    }

    pub fn new(project: &Project) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let scenes =
                crate::storage::read(project.root.join("scenes/index.json")).unwrap_or_default();
            let settings =
                crate::storage::read(project.root.join("toggles/index.json")).unwrap_or_default();
            Self::build(project, &scenes, &settings)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let mut initial = Self::build(project, &[], &[]);
            initial.loading = true;
            initial
        }
    }

    fn build(project: &Project, scenes: &[u8], settings: &[u8]) -> Self {
        let shots = serde_json::from_slice(scenes).unwrap_or_default();
        let mut frames = frames(shots);
        let filters = toggles::Filters::load(settings, &mut frames);
        let group = GROUPS
            .into_iter()
            .find(|&g| frames.iter().any(|f| f.group == g))
            .unwrap_or(STORY);
        let mut available = HashMap::new();
        for group in [STORY, FIELDS] {
            let ids = modes()
                .filter(|&id| {
                    frames.iter().any(|f| {
                        f.group == group && (f.shots.contains_key(id) || id == f.baseline())
                    })
                })
                .collect();
            available.insert(group, ids);
        }
        let mut s = Self {
            frames,
            available,
            filters,
            group,
            sides: ["original", NEW],
            search: String::new(),
            missing: None,
            matched: Vec::new(),
            position: 0,
            stars: HashSet::new(),
            starred: false,
            strip: true,
            compact: true,
            more: false,
            lock_zoom: false,
            note: 0,
            cache: cache::Cache::new(project.root.clone()),
            canvas: Canvas::default(),
            gain: 0,
            difference: None,
            #[cfg(target_arch = "wasm32")]
            loading: false,
            #[cfg(target_arch = "wasm32")]
            pending_pair: None,
            #[cfg(target_arch = "wasm32")]
            pending_setting: None,
            #[cfg(target_arch = "wasm32")]
            catalogs: None,
            #[cfg(target_arch = "wasm32")]
            error: None,
        };
        s.reset();
        s
    }
    pub fn poll(&mut self, _project: &Project, _: &mut Tx) -> bool {
        #[cfg(target_arch = "wasm32")]
        if self.loading {
            let job = self.catalogs.get_or_insert_with(|| {
                let files = ["scenes/index.json", "toggles/index.json"]
                    .map(|path| _project.has(path).then(|| _project.root.join(path)));
                crate::web::Job::spawn(async move {
                    let mut data = [Vec::new(), Vec::new()];
                    for (file, bytes) in files.into_iter().zip(&mut data) {
                        if let Some(path) = file {
                            *bytes = crate::web::get(&path).await?;
                        }
                    }
                    let [scenes, toggles] = data;
                    Ok((scenes, toggles))
                })
            });
            let Some(result) = job.take() else {
                return false;
            };
            self.catalogs = None;
            self.loading = false;
            match result {
                Ok((scenes, settings)) => {
                    let is_settings = self.group == toggles::GROUP;
                    let pair = self.pending_pair.take();
                    let setting = self.pending_setting.take();
                    *self = Self::build(_project, &scenes, &settings);
                    if let Some(setting) = setting {
                        self.open_setting(_project, &setting);
                    } else if let Some([subject, a, b]) = pair {
                        self.open_pair(_project, &subject, &a, &b);
                    } else if is_settings {
                        self.show_settings();
                    }
                    self.cache.poll();
                }
                Err(error) => self.error = Some(error),
            }
            return true;
        }
        let changed = self.cache.poll();
        if changed && self.gain != 0 && self.difference.is_none() {
            self.update_difference();
        }
        changed
    }

    pub(super) fn pair_images(&self) -> Option<[&rune::Pixels; 2]> {
        let frame = &self.frames[*self.matched.get(self.position)?];
        let [a, b] = frame.pair(self.sides)?.paths;
        let get = |file: &str| self.cache.get(&Key::Full(file.into()))?.as_ref();
        Some([get(a)?, get(b)?])
    }

    pub(super) fn update_difference(&mut self) {
        self.difference = None;
        if self.gain == 0 {
            return;
        }
        let Some([a, b]) = self.pair_images() else {
            return;
        };
        if a.size() != b.size() {
            self.gain = 0;
            return;
        }
        self.difference = difference(a, b, self.gain);
    }
    pub(super) fn available(&self, id: &str) -> bool {
        id == NEW
            || self
                .available
                .get(self.group)
                .is_some_and(|ids| ids.contains(id))
    }
    pub fn open_pair(&mut self, _project: &Project, subject: &str, a: &str, b: &str) {
        #[cfg(target_arch = "wasm32")]
        if self.loading {
            self.pending_setting = None;
            self.pending_pair = Some([subject.into(), a.into(), b.into()]);
            return;
        }
        let target = self.frames.iter().position(|frame| {
            if subject.starts_with("shot:") || subject.starts_with("area:") {
                return frame.id == subject;
            }
            let Some(shot) = frame.shots.values().next() else {
                return false;
            };
            match frame.group {
                FIELDS => shot.area == subject,
                PATCHES => shot.left.rsplit('/').nth(1) == Some(subject),
                ART => format!("{}-{}", shot.mode, shot.tick) == subject,
                STORY => subject.parse::<u32>() == Ok(shot.tick),
                _ => false,
            }
        });
        self.starred = false;
        self.search.clear();
        self.gain = 0;
        self.canvas = Canvas::default();
        if let Some(i) = target {
            let frame = &self.frames[i];
            self.group = frame.group;
            self.sides = if let Some(shot) = frame.shots.get("fixed") {
                [
                    if a == shot.mode { "fixed" } else { "control" },
                    if b == "control" { "control" } else { "fixed" },
                ]
            } else {
                let resolve = |id: &str| modes().chain([NEW]).find(|&v| v == id);
                [resolve(a).unwrap_or("original"), resolve(b).unwrap_or(NEW)]
            };
            self.filter();
            if let Some(pos) = self.matched.iter().position(|&index| index == i) {
                self.jump(pos);
                return;
            }
        }
        self.matched.clear();
        self.missing = Some(format!(
            "Capture unavailable for {subject}. Choose a collection or reset filters."
        ));
        self.jump(0);
    }

    pub fn show_settings(&mut self) {
        #[cfg(target_arch = "wasm32")]
        {
            self.pending_pair = None;
            self.pending_setting = None;
        }
        self.filters.setting.clear();
        self.collection(toggles::GROUP);
    }

    pub fn open_setting(&mut self, _project: &Project, setting: &str) -> bool {
        if setting.is_empty() {
            return false;
        }
        #[cfg(target_arch = "wasm32")]
        if self.loading {
            self.pending_pair = None;
            self.pending_setting = Some(setting.into());
            return true;
        }
        self.filters.select(setting.into());
        self.filters.scene.clear();
        self.filters.status = "";
        self.filters.revamp = false;
        self.collection(toggles::GROUP);
        let found = self.matched.first().is_some_and(|&i| {
            self.frames[i]
                .toggle
                .as_ref()
                .is_some_and(|record| record.setting == setting)
        });
        if found {
            self.jump(0);
        }
        found
    }

    pub(super) fn collection(&mut self, group: &'static str) {
        self.group = group;
        self.starred = false;
        self.search.clear();
        self.refresh();
    }

    pub(super) fn reset(&mut self) {
        self.note = 0;
        self.sides = ["original", NEW];
        self.filters.status = "";
        self.filters.group.clear();
        self.filters.scene.clear();
        self.filters.setting.clear();
        self.gain = 0;
        self.filters.revamp = false;
        self.starred = false;
        self.strip = true;
        self.lock_zoom = false;
        self.search.clear();
        self.canvas = Canvas::default();
        self.refresh();
        let at = self
            .matched
            .iter()
            .position(|&i| {
                self.frames[i].group == STORY
                    && self.frames[i].shots.values().any(|s| s.tick == 56100)
            })
            .unwrap_or_default();
        self.jump(at);
    }
    fn filter(&mut self) {
        self.missing = None;
        if matches!(self.group, STORY | FIELDS) {
            let baseline = if self.available("original") {
                "original"
            } else {
                CONTROL
            };
            for (i, fallback) in [baseline, NEW].into_iter().enumerate() {
                if !self.available(self.sides[i]) {
                    self.sides[i] = fallback;
                }
            }
        }
        let query = self.search.to_lowercase();
        self.matched = self
            .frames
            .iter()
            .enumerate()
            .filter(|(i, f)| {
                f.group == self.group
                    && (!self.starred || self.stars.contains(i))
                    && f.supports(self.sides)
                    && f.toggle.as_ref().is_none_or(|t| self.filters.matches(t))
                    && query.split_whitespace().all(|word| f.search.contains(word))
            })
            .map(|(i, _)| i)
            .collect();
    }
    pub(super) fn refresh(&mut self) {
        let previous = self.matched.get(self.position).copied();
        self.filter();
        let pos = self
            .matched
            .iter()
            .position(|&i| Some(i) == previous)
            .unwrap_or_default();
        self.jump(pos);
    }
    pub(super) fn page(&self) -> std::ops::Range<usize> {
        let start = self.position / PAGE * PAGE;
        start..(start + PAGE).min(self.matched.len())
    }
    pub(super) fn jump(&mut self, pos: usize) {
        self.position = pos.min(self.matched.len().saturating_sub(1));
        if !self.lock_zoom {
            self.canvas.fit();
        }
        self.request_images();
    }

    pub(super) fn request_images(&mut self) {
        let mut keys = Vec::new();
        if let Some(&i) = self.matched.get(self.position)
            && let Some(pair) = self.frames[i].pair(self.sides)
        {
            for file in pair.paths {
                let key = Key::Full(file.into());
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
        }
        if self.strip && !self.compact {
            for p in self.page() {
                let Some(pair) = self.frames[self.matched[p]].pair(self.sides) else {
                    continue;
                };
                let thumb = Key::Thumb(pair.paths[1].into());
                if !keys.contains(&thumb) {
                    keys.push(thumb);
                }
            }
        }
        self.cache.request(keys);
        self.update_difference();
    }
    pub(super) fn step(&mut self, delta: isize) {
        if !self.matched.is_empty() {
            self.jump(
                (self.position as isize + delta).rem_euclid(self.matched.len() as isize) as usize,
            );
        }
    }
}
