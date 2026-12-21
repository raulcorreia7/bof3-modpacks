//! Search the disc, extraction slots and prepared files without modifying any source.
#[path = "library/catalog.rs"]
mod catalog;
#[path = "library/companions.rs"]
mod companions;
#[cfg_attr(target_arch = "wasm32", path = "library/browser.rs")]
#[cfg_attr(not(target_arch = "wasm32"), path = "library/files.rs")]
mod files;
#[path = "library/inspect.rs"]
mod inspect;
#[path = "library/targets.rs"]
mod targets;
#[path = "library/visual.rs"]
mod visual;
use crate::{Project, Studio, Tab, storage, ui::*};
use catalog::{Catalog, Filters};
use rune::{Color, El, Pixels, ScrollSpec, TextEdit, Tx, col, el, row};
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct Library {
    catalog: Catalog,
    loading: Option<files::Loading>,
    started: bool,
    inspecting: bool,
    more: bool,
    #[cfg(target_arch = "wasm32")]
    movie_proxy: bool,
    #[cfg(target_arch = "wasm32")]
    preview: Option<files::Preview>,
    filters: Filters,
    results: Vec<usize>,
    generation: u64,
    selected: Option<usize>,
    file: Option<PathBuf>,
    image: Option<Pixels>,
    revisions: Vec<PathBuf>,
    drafts: HashMap<PathBuf, TextEdit>,
    baseline: HashMap<PathBuf, String>,
    playback: Option<files::Playback>,
    volume: crate::media::Volume,
    note: String,
    header: String,
    back: Vec<(Filters, usize)>,
    links: Vec<usize>,
    tracks: Vec<usize>,
    track: usize,
    player: crate::media::Player,
}

impl Library {
    pub(crate) fn pin(&self, project: &Project) -> Result<crate::compare::Pin, String> {
        use crate::compare::{Origin, Pin, Source};

        let index = self.selected.ok_or("Choose a Library entry.")?;
        let row = &self.catalog.entries[index];
        let path = files::local(&project.root, &row.path)?;
        let original = Source::File(path.clone());
        let id = format!("library:{}:{}:{}", row.stage, row.slot, row.path);
        let label = row.file().to_owned();
        if let Some(text) = self.drafts.get(&path).map(|d| &d.text)
            && self.baseline.get(&path) != Some(text)
        {
            let bytes = text.as_bytes();
            let stamp = crate::compare::adapters::stamp(bytes);
            let draft = Source::Bytes(label.clone(), bytes.into());
            return Ok(Pin::new(
                format!("{id}:{stamp}"),
                format!("{label} · Draft"),
                Origin::Revision,
                draft.clone(),
            )
            .original(original)
            .modern(draft));
        }
        let preview = if row.movie() && self.player.active() {
            Source::File(self.movie_path(&project.root, row)?)
        } else {
            self.image
                .clone()
                .map(Source::Pixels)
                .unwrap_or_else(|| original.clone())
        };
        Ok(Pin::new(id, label, Origin::File, preview)
            .original(original)
            .detail(format!(
                "{} · {} · {} bytes",
                row.stage, row.kind, row.bytes
            )))
    }

    pub fn new(_: &Project) -> Self {
        Self::default()
    }
    pub fn dirty(&self) -> bool {
        self.drafts
            .iter()
            .any(|(path, draft)| self.baseline.get(path) != Some(&draft.text))
    }

    pub fn hide(&mut self) {
        self.playback = None;
        self.player.hide();
    }

    fn set_volume(&mut self, level: u8) {
        self.volume.set_level(level);
        if let Some(playback) = &self.playback {
            playback.set_volume(self.volume);
        }
    }

    pub(crate) fn open_path(&mut self, project: &Project, path: &str) {
        if !catalog::public_path(path) {
            self.note = "Choose a prepared Library file.".into();
            return;
        }
        self.inspecting = true;
        self.filters = Filters {
            query: path.to_owned(),
            exact_path: true,
            ..Default::default()
        };
        if self.catalog.entries.is_empty() {
            self.reload(project);
        } else {
            self.filter(&project.root);
        }
    }

    fn reload(&mut self, project: &Project) {
        if self.loading.is_none() {
            self.started = true;
            if !project.has("catalog/inventory.csv") {
                self.choose(&project.root, None);
                self.catalog = Catalog::default();
                self.results.clear();
                self.back.clear();
                self.note =
                    "No inventory yet. Index the prepared files to browse this library.".into();
                return;
            }
            #[cfg(target_arch = "wasm32")]
            {
                self.movie_proxy = project.has("catalog/capcom30.webm");
            }
            self.loading = Some(files::load_catalog(&project.root));
        }
    }

    pub fn poll(&mut self, project: &Project, _tx: &mut Tx) -> bool {
        let mut changed = self.player.poll();
        if !self.started {
            self.reload(project);
            return true;
        }
        if let Some(playback) = &mut self.playback {
            match playback.ended() {
                Ok(false) => {}
                result => {
                    if let Err(message) = result {
                        self.note = message;
                    }
                    self.playback = None;
                    changed = true;
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            changed |= self.poll_preview(&project.root);
        }
        let Some(result) = files::loaded(&mut self.loading) else {
            return changed;
        };
        match result {
            Ok(catalog) => {
                self.catalog = catalog;
                self.back.clear();
                self.filter(&project.root);
            }
            Err(error) => {
                self.note =
                    format!("Cannot open the inventory. Rebuild catalog/inventory.csv. {error}");
            }
        }
        true
    }

    fn filter(&mut self, root: &Path) {
        self.results = self.catalog.results(&self.filters);
        self.generation = self.generation.wrapping_add(1);
        self.choose(root, self.results.first().copied());
    }

    fn movie_path(&self, root: &Path, row: &catalog::Entry) -> Result<PathBuf, String> {
        #[cfg(target_arch = "wasm32")]
        {
            if self.movie_proxy && row.path == "work/t2-prepared/fmv/capcom30.mkv" {
                return Ok(root.join("catalog/capcom30.webm"));
            }
            Err("Movie proxy unavailable. Download the original to view it locally.".into())
        }
        #[cfg(not(target_arch = "wasm32"))]
        files::local(
            root,
            if row.kind == "MKV" {
                &row.path
            } else {
                "work/t2-prepared/fmv/capcom30.mkv"
            },
        )
    }

    fn choose(&mut self, root: &Path, index: Option<usize>) {
        self.hide();
        #[cfg(target_arch = "wasm32")]
        {
            self.preview = None;
        }
        self.player.clear();
        self.header.clear();
        self.links.clear();
        self.track = 0;
        self.tracks.clear();
        self.selected = index;
        self.file = None;
        self.image = None;
        self.note.clear();
        self.revisions.clear();
        let Some(i) = index else {
            return;
        };
        self.links = self.catalog.related(i);
        let row = &self.catalog.entries[i];
        let path = match files::local(root, &row.path) {
            Ok(p) => p,
            Err(e) => {
                self.note = e;
                return;
            }
        };
        if row.kind == "JSON" {
            match files::revisions(root, Path::new(&row.path)) {
                Ok(list) => self.revisions = list,
                Err(e) => self.note = e,
            }
        }
        if row.movie() {
            match self.movie_path(root, row) {
                Ok(movie) => self.player.open(movie),
                Err(message) if cfg!(target_arch = "wasm32") => {
                    self.file = Some(path);
                    self.note = message;
                    return;
                }
                Err(_) => {} // Native disc-only projects can still inspect the STR header.
            }
        } else {
            self.tracks = self.catalog.tracks(i);
            #[cfg(target_arch = "wasm32")]
            return self.request_preview(root, i, path);
        }
        self.finish_preview(root, i, path, None);
    }

    fn finish_preview(&mut self, root: &Path, i: usize, path: PathBuf, prefix: Option<Vec<u8>>) {
        let row = &self.catalog.entries[i];
        if matches!(
            row.kind.as_str(),
            "TIM" | "IMG" | "CLUT" | "BDF" | "FNT" | "H"
        ) && let Some(j) = self.catalog.image(i)
            && let Ok(p) = files::local(root, &self.catalog.entries[j].path)
        {
            self.image = load(&p).ok();
        }
        if let Some(bytes) = prefix {
            if row.kind == "WAV" {
                self.note = inspect::wave(bytes.as_slice()).unwrap_or_else(|e| e);
            } else {
                (self.note, self.header) = inspect::describe(&bytes, row);
            }
        } else {
            self.show(path.clone(), false);
        }
        if let Some(companion) = self.catalog.decoded(i)
            && let Ok(path) = files::local(root, &companion.path)
            && let Ok((_, text)) = inspect::preview(&path, companion)
        {
            self.header = format!(
                "Decoded · {}\n{}\n\nRaw bytes\n{}",
                companion.file(),
                text,
                self.header
            );
        }
        let preview = if let Some((layout, area)) = self.catalog.grid(i) {
            files::local(root, &layout.path).and_then(|path| {
                let other = area.map(|a| files::local(root, &a.path)).transpose()?;
                visual::grid(&path, other.as_deref())
            })
        } else if self.catalog.entries[i].kind == "GPL" {
            visual::palette(&path)
        } else {
            return;
        };
        match preview {
            Ok((image, label)) => {
                self.image = Some(pixels(&image));
                self.note = label;
            }
            Err(error) => self.note = error,
        }
    }

    fn show(&mut self, path: PathBuf, large: bool) {
        let Some(index) = self.selected else {
            return;
        };
        let row = &self.catalog.entries[index];
        self.header.clear();
        self.file = Some(path.clone());
        match row.kind.as_str() {
            "PNG" | "JPG" | "JPEG" | "WEBP" | "TIF" | "TIFF" => match load(&path) {
                Ok(pixels) => self.image = Some(pixels),
                Err(e) => self.note = e,
            },
            "JSON" => {
                if self.drafts.contains_key(&path) {
                    return;
                }
                #[cfg(not(target_arch = "wasm32"))]
                let size = std::fs::metadata(&path).map_or(row.bytes, |m| m.len());
                #[cfg(target_arch = "wasm32")]
                let size = row.bytes;
                if !large && size > 512 * 1024 {
                    self.header = inspect::preview(&path, row)
                        .map(|(_, text)| text)
                        .unwrap_or_default();
                    self.note = "Large JSON · open the draft to edit it in Studio.".into();
                    return;
                }
                match storage::read_to_string(&path) {
                    Ok(text) => {
                        self.baseline.insert(path.clone(), text.clone());
                        self.drafts.insert(path, TextEdit::new(text));
                    }
                    Err(e) => self.note = e.to_string(),
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            "WAV" => {
                self.note = std::fs::File::open(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|f| inspect::wave(std::io::BufReader::new(f)))
                    .unwrap_or_else(|e| e);
            }
            "MKV" | "STR" if self.player.active() => {}
            _ => match inspect::preview(&path, row) {
                Ok((note, header)) => {
                    self.note = note;
                    self.header = header;
                }
                Err(e) => self.note = e.to_string(),
            },
        }
    }

    fn save(&mut self, root: &Path, copy: bool) -> Result<String, String> {
        let row = &self.catalog.entries[self.selected.ok_or("Choose a record.")?];
        let path = self.file.as_ref().ok_or("Choose a JSON file.")?;
        let text = &self.drafts.get(path).ok_or("Open a draft first.")?.text;
        if copy {
            let message = files::export(root, path, text)?;
            if !message.is_empty() {
                self.baseline.insert(path.clone(), text.clone());
            }
            return Ok(message);
        }
        let saved = files::save_revision(root, Path::new(&row.path), text)?;
        self.revisions.push(saved.clone());
        if cfg!(target_arch = "wasm32") {
            return Ok("Revision saved for this session. Download a copy to keep it.".into());
        }
        self.baseline.insert(path.clone(), text.clone());
        Ok(format!("Saved {}", saved.display()))
    }

    fn filters(&self, narrow: bool, small: bool) -> El {
        let f = &self.filters;
        let mut bar = toolbar().child(
            search(
                "library.search",
                &f.query,
                "Asset, archive, slot or path",
                |s, q| {
                    s.library.inspecting = false;
                    s.library.filters.exact_path = false;
                    s.library.filters.query = q;
                    s.library.filter(&s.project.root);
                },
            )
            .min_w(0.)
            .grow(1.),
        );
        let mut rows = col().w_full().gap(3.);
        if narrow {
            bar = bar.child(button("library.more", "Filters", self.more, |s| {
                s.library.more ^= true
            }));
            if small && self.selected.is_some() {
                bar = bar.child(button(
                    "library.inspect",
                    if self.inspecting { "List" } else { "Preview" },
                    self.inspecting,
                    |s| s.library.inspecting ^= true,
                ));
            }
            rows = rows.child(bar);
            if !self.more {
                return rows;
            }
            bar = toolbar().gap(4.);
        }
        if self.catalog.stages.len() > 1 {
            bar = bar.child(
                menu(
                    "stage",
                    "All stages",
                    &f.stage,
                    |s| {
                        facet_choices(
                            "All stages",
                            s.library.catalog.stages.iter().map(String::as_str),
                        )
                    },
                    |f, v| {
                        f.stage = v;
                        f.group.clear()
                    },
                )
                .w(125.),
            );
        }
        #[cfg(target_arch = "wasm32")]
        {
            bar = bar.child(button(
                "library.inventory",
                if narrow { "CSV" } else { "Download CSV" },
                false,
                |s| {
                    if let Err(error) =
                        files::download(&s.project.root.join("catalog/inventory.csv"))
                    {
                        s.error(error);
                    }
                },
            ));
        }
        bar = bar
            .child(
                menu(
                    "group",
                    "All groups",
                    &f.group,
                    |s| {
                        let stage = &s.library.filters.stage;
                        let names = s
                            .library
                            .catalog
                            .groups
                            .iter()
                            .filter(|(row_stage, _)| stage.is_empty() || stage == row_stage)
                            .map(|(_, group)| group.as_str())
                            .collect::<BTreeSet<_>>();
                        facet_choices("All groups", names)
                    },
                    |f, v| f.group = v,
                )
                .w(if narrow { 112. } else { 172. }),
            )
            .child(
                menu(
                    "type",
                    "All formats",
                    &f.kind,
                    |s| {
                        facet_choices(
                            "All formats",
                            s.library.catalog.kinds.iter().map(String::as_str),
                        )
                    },
                    |f, v| f.kind = v,
                )
                .w(if narrow { 101. } else { 120. }),
            );
        if narrow {
            rows = rows.child(bar);
            bar = toolbar().gap(4.);
        }
        rows.child(
            bar.child(button("library.clear", "Clear", false, |s| {
                s.library.filters = Filters::default();
                s.library.filter(&s.project.root);
            }))
            .child(button("library.reload", "Reload", false, |s| {
                s.library.reload(&s.project)
            }))
            .child(button("library.game", "Game data", false, |s| {
                s.switch(Tab::Data);
            })),
        )
    }

    fn item(&self, idx: usize) -> El {
        let entry = &self.catalog.entries[idx];
        let active = self.selected == Some(idx);
        let name = if entry.asset == entry.file() {
            entry.section.clone()
        } else {
            entry.asset.clone()
        };
        row()
            .key(format!("library.entry.{idx}"))
            .role("button")
            .label(&entry.path)
            .w_full()
            .h(51.)
            .items_center()
            .gap(10.)
            .px(8.)
            .radius(5.)
            .fill(Color::srgb(if active { BORDER } else { PANEL }))
            .hover(Color::srgb(RAISED))
            .on_press(move |s: &mut Studio| {
                s.library.inspecting = true;
                s.library.more = false;
                s.library.choose(&s.project.root, Some(idx))
            })
            .child(
                txt(&entry.kind, 11., if active { ACCENT } else { GOLD })
                    .w(55.)
                    .truncate(),
            )
            .child(
                col()
                    .min_w(0.)
                    .grow(1.)
                    .gap(3.)
                    .child(txt(entry.file(), 13., if active { ACCENT } else { TEXT }).truncate())
                    .child(txt(format!("{name}  ·  {}", entry.group), 12., MUTED).truncate()),
            )
    }

    fn browser(&self, width: f32) -> El {
        let count = self.results.len();
        let label = if count == 1 {
            "1 record".into()
        } else {
            format!("{count} records")
        };
        let rows = col()
            .key("library.rows")
            .w_full()
            .gap(3.)
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                count,
                51.,
                |s: &Studio, i| format!("library.entry.{}", s.library.results[i]).into(),
                |s: &Studio, i| s.library.item(s.library.results[i]),
            );
        let list = col()
            .key(format!("library.viewport.{}", self.generation))
            .w_full()
            .grow(1.)
            .min_h(0.)
            .scroll(ScrollSpec::default())
            .child(rows);
        panel()
            .h_full()
            .w(width)
            .padding(10.)
            .gap(8.)
            .child(
                toolbar()
                    .child(
                        txt(
                            if cfg!(target_arch = "wasm32") {
                                "Prepared assets"
                            } else {
                                "Inventory"
                            },
                            15.,
                            TEXT,
                        )
                        .grow(1.),
                    )
                    .child(txt(label, 12., MUTED)),
            )
            .child(list)
    }

    fn editor(&self, project: &Project, path: &Path, draft: &TextEdit, compact: bool) -> El {
        let mut options = vec![(String::new(), "Original".to_owned())];
        let mut title = "Original".to_owned();
        for (i, p) in self.revisions.iter().enumerate().rev() {
            let name = p
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            if p == path {
                title = name.clone();
            }
            options.push((i.to_string(), name));
        }
        let key = path.to_owned();
        let id = path.strip_prefix(&project.root).unwrap_or(path).display();
        let bar = toolbar()
            .child(
                select("library.revisions", title, options, |s, index| {
                    let library = &mut s.library;
                    let path = index
                        .parse::<usize>()
                        .ok()
                        .and_then(|i| library.revisions.get(i))
                        .cloned();
                    library.note.clear();
                    if let Some(path) = path {
                        library.show(path, false);
                    } else {
                        library.choose(&s.project.root, library.selected);
                    }
                })
                .w(if compact { 96. } else { 128. }),
            )
            .child(button(
                "library.validate",
                if compact { "Check" } else { "Validate" },
                false,
                |s| {
                    let l = &s.library;
                    if let Some(draft) = l.file.as_ref().and_then(|p| l.drafts.get(p)) {
                        report(
                            s,
                            serde_json::from_str::<serde::de::IgnoredAny>(&draft.text)
                                .map(|_| "JSON is valid.".into())
                                .map_err(|e| e.to_string()),
                        );
                    }
                },
            ))
            .child(el().grow(1.))
            .child(button(
                "library.copy",
                if compact {
                    "Copy…"
                } else if cfg!(target_arch = "wasm32") {
                    "Download JSON"
                } else {
                    "Save copy…"
                },
                false,
                |s| {
                    let result = s.library.save(&s.project.root, true);
                    report(s, result);
                },
            ))
            .child(primary(
                "library.save",
                if compact { "Revision" } else { "Save revision" },
                |s| {
                    let result = s.library.save(&s.project.root, false);
                    report(s, result);
                },
            ));
        col()
            .grow(1.)
            .min_h(0.)
            .gap(8.)
            .w_full()
            .child(bar)
            .child(document_editor(
                format!("library.json.{id}"),
                "JSON draft",
                draft,
                move |s| s.library.drafts.get_mut(&key),
            ))
            .child(
                txt(
                    if cfg!(target_arch = "wasm32") {
                        "Download a copy to keep your edits after this session."
                    } else {
                        "Save a revision to keep your edits under edits/library."
                    },
                    12.,
                    MUTED,
                )
                .wrap(),
            )
    }

    fn details(&self, project: &Project, compact: bool) -> El {
        let mut pane = panel()
            .grow(1.)
            .min_w(0.)
            .min_h(0.)
            .h_full()
            .padding(if compact { 6. } else { 15. })
            .gap(if compact { 4. } else { 10. });
        let Some(i) = self.selected else {
            let message = if !self.started || self.loading.is_some() {
                "Reading inventory…"
            } else if !self.note.is_empty() {
                &self.note
            } else {
                "No matching assets. Clear a filter or try a shorter search."
            };
            return pane.child(txt(message, 14., MUTED).wrap());
        };
        let row = &self.catalog.entries[i];
        pane = pane.key(format!("library.inspector.{i}"));
        let mut heading = toolbar()
            .child(
                txt(
                    if row.path.is_empty() {
                        row.asset.as_str()
                    } else {
                        row.file()
                    },
                    17.,
                    TEXT,
                )
                .min_w(0.)
                .grow(1.)
                .truncate(),
            )
            .child(txt(&row.stage, 12., ACCENT));
        if !row.slot.is_empty() && row.slot != "-" {
            heading = heading.child(txt(format!("Slot {}", row.slot), 12., GOLD));
        }
        let metadata = |value: &str, color| {
            let label = txt(value, 12., color).w_full();
            if compact && value.len() > 48 {
                label.truncate().help(value)
            } else {
                label.wrap_anywhere()
            }
        };
        pane = pane.child(heading).child(metadata(
            &format!(
                "{}   /   {}    ·    {}    ·    {}    ·    {} bytes",
                row.group, row.section, row.asset, row.format, row.bytes
            ),
            MUTED,
        ));
        if !row.source.is_empty() {
            pane = pane.child(metadata(&row.source, GOLD));
        }
        if !row.path.is_empty() {
            pane = pane.child(metadata(&row.path, MUTED));
        }
        let mut actions = toolbar();
        if let Some(path) = &self.file {
            actions = files::actions(actions, path, row, project);
        }
        if let Some((label, route)) = row.editor() {
            actions = actions.child(button("library.edit", label, false, move |s| {
                s.navigate(&route)
            }));
        }
        if let Some(sheet) = row.sheet_id() {
            actions = actions.child(button("library.sprite", "Sprites", false, move |s| {
                if s.sprites.open_sheet(&sheet) {
                    s.switch(Tab::Sprites)
                } else {
                    s.error(format!("Sheet {sheet} is not in this project."))
                }
            }));
        }
        if let Some(id) = row.palette_id() {
            actions = actions.child(button("library.palette", "Palette", false, move |s| {
                if s.palettes.open_palette(&id) {
                    s.switch(Tab::Palettes)
                } else {
                    s.error(format!("Palette {id} is not in this project."))
                }
            }));
        }
        if let Some(model) = self.catalog.model(i) {
            actions = actions.child(button("library.model", "Inspect 3D", false, move |s| {
                let row = &s.library.catalog.entries[model];
                match files::local(&s.project.root, &row.path) {
                    Ok(path) => {
                        s.maps.open_model(&s.project, path);
                        s.switch(Tab::Maps)
                    }
                    Err(e) => s.error(e),
                }
            }));
        }
        if let Some(route) = row.source_route() {
            actions = actions.child(button("library.disc", "Game files", false, move |s| {
                s.navigate(&route)
            }));
        }
        if row.kind == "PNG"
            && self.image.is_some()
            && let Some(path) = self.file.clone()
        {
            actions = actions.child(el().grow(1.)).child(primary(
                "library.workflow",
                "Try workflow",
                move |s| {
                    s.workflows.set_input(path.clone());
                    s.switch(Tab::Workflows);
                },
            ));
        }
        pane = pane
            .child(actions.scroll_x())
            .child(self.companions(i).scroll_x());
        if !self.tracks.is_empty() {
            pane = pane.child(self.audio_bar(compact))
        }
        if self.player.active() {
            return pane.child(self.player.view(|s| &mut s.library.player));
        }
        if !self.note.is_empty() {
            pane = pane.child(metadata(&self.note, MUTED));
        }
        if let Some(img) = &self.image {
            let (w, h) = img.size();
            pane = pane
                .child(
                    picture(img)
                        .grow(1.)
                        .min_h(0.)
                        .w_full()
                        .fill(Color::srgb(BG)),
                )
                .child(txt(format!("{w} × {h} px"), 12., MUTED));
        }
        if let Some(path) = &self.file
            && row.kind == "JSON"
            && (self.drafts.contains_key(path) || !self.header.is_empty())
        {
            if let Some(draft) = self.drafts.get(path) {
                pane = pane.child(self.editor(project, path, draft, compact));
            } else {
                let key = path.clone();
                pane = pane.child(button(
                    "library.open-draft",
                    "Open draft",
                    false,
                    move |s| {
                        s.library.note.clear();
                        s.library.show(key.clone(), true);
                    },
                ));
            }
        }
        if !self.header.is_empty() {
            pane = pane.child(
                col()
                    .key(format!("library.header.{i}"))
                    .padding(8.)
                    .grow(1.)
                    .min_h(0.)
                    .w_full()
                    .fill(Color::srgb(BG))
                    .scroll(ScrollSpec::default())
                    .child(txt(&self.header, 12., TEXT).wrap()),
            );
        }
        pane
    }

    fn empty(&self, project: &Project) -> El {
        let mut body =
            panel()
                .padding(16.)
                .gap(10.)
                .w_full()
                .grow(1.)
                .child(txt("Asset library", 18., TEXT));
        if self.loading.is_some() || !self.started {
            return body.child(txt("Reading inventory…", 14., MUTED));
        }
        let message = if self.note.is_empty() {
            "The inventory contains no assets available on this device."
        } else {
            &self.note
        };
        body = body.child(txt(message, 14., MUTED).wrap_anywhere());
        let disc = project.has("disc/index.json");
        #[cfg(not(target_arch = "wasm32"))]
        let disc = disc || project.root.join("disc").is_dir();
        if disc {
            body = body.child(button("library.sources", "Browse Game files", false, |s| {
                s.switch(Tab::Sources)
            }));
        }
        body.child(button("library.projects", "Open Projects", false, |s| {
            s.switch(Tab::Projects)
        }))
        .child(button("library.reload", "Reload inventory", false, |s| {
            s.library.reload(&s.project)
        }))
    }

    pub fn view(&self, project: &Project, width: f32, height: f32) -> El {
        if self.catalog.entries.is_empty() {
            return self.empty(project);
        }
        let narrow = width < 890.;
        let small = width < 740.;
        let list_width = if small {
            width
        } else {
            (width * 0.36).min(366.)
        };
        let mut body = row().w_full().grow(1.).min_h(0.).gap(10.);
        let inspect = self.inspecting || self.results.is_empty();
        if !small || !inspect {
            body = body.child(self.browser(list_width));
        }
        if !small || inspect {
            body = body
                .child(self.details(project, small || width - list_width < 570. || height < 580.));
        }
        col()
            .grow(1.)
            .min_h(0.)
            .min_w(0.)
            .h_full()
            .gap(if narrow { 4. } else { 10. })
            .child(self.filters(narrow, small))
            .child(body)
    }
}

fn menu(
    key: &str,
    all: &str,
    current: &str,
    options: impl Fn(&Studio) -> Vec<(String, String)> + 'static,
    update: fn(&mut Filters, String),
) -> El {
    select_lazy(
        format!("library.{key}"),
        if current.is_empty() { all } else { current },
        options,
        move |s, v| {
            update(&mut s.library.filters, v);
            s.library.filter(&s.project.root);
        },
    )
}

fn facet_choices<'a>(all: &str, names: impl IntoIterator<Item = &'a str>) -> Vec<(String, String)> {
    std::iter::once((String::new(), all.to_owned()))
        .chain(
            names
                .into_iter()
                .map(|name| (name.to_owned(), name.to_owned())),
        )
        .collect()
}

fn report(s: &mut Studio, result: Result<String, String>) {
    match result {
        Ok(msg) if !msg.is_empty() => s.notice(msg),
        Err(e) => s.error(e),
        _ => {}
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn disc_only_project_skips_inventory_and_player_initialization() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = Project::locate();
        project.root = dir.path().to_owned();
        fs::create_dir(project.root.join("disc")).unwrap();
        fs::write(project.root.join("disc/index.json"), "{}").unwrap();
        let mut library = Library::new(&project);
        assert!(library.loading.is_none() && !library.started);
        library.open_path(&project, "work/t2-prepared/audio/test.wav");
        assert!(library.started && library.loading.is_none());
        assert!(library.catalog.entries.is_empty() && library.selected.is_none());
        assert!(library.playback.is_none() && !library.player.active());
        assert!(library.note.contains("No inventory"));
    }

    #[test]
    fn search_reserved_slots_and_keep_drafts_across_selection() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        fs::create_dir(root.join("catalog")).unwrap();
        fs::write(
            root.join("catalog/inventory.csv"),
            concat!(
                "stage,group,section,asset,source,slot,format,path,bytes\n",
                "Prepared,Maps,Data,Area 009,,,json,area.json,2\n",
                "Extracted,Reserved,Field,Ryu,PL012.EMI,3,none,,0\n",
                "Disc,Source,Field,Missing,,,wav,missing.wav,5\n"
            ),
        )
        .unwrap();
        let path = root.join("area.json");
        fs::write(&path, "{}").unwrap();
        let mut library = Library {
            catalog: Catalog::read(&root).unwrap(),
            ..Default::default()
        };
        library.filters.query = "009 JSON".into();
        library.filter(&root);
        assert_eq!(library.results, [0]);
        library.drafts.insert(path.clone(), TextEdit::new("[]"));
        assert!(library.dirty());
        library.save(&root, false).unwrap();
        assert!(!library.dirty());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{}");
        assert_eq!(fs::read_to_string(&library.revisions[0]).unwrap(), "[]");
        library.filters.query = "RYU 3".into();
        library.filter(&root);
        assert!(library.file.is_none());
        assert_eq!(library.selected, Some(1));
        assert!(library.note.contains("Reserved"));
        library.filters.stage = "Prepared".into();
        library.filter(&root);
        assert_eq!(library.selected, None);
        library.filters = Filters {
            kind: "WAV".into(),
            ..Default::default()
        };
        library.filter(&root);
        assert!(library.file.is_none());
        assert_eq!(library.selected, Some(2));
        library.filters = Filters {
            group: "Maps".into(),
            ..Default::default()
        };
        library.filter(&root);
        assert_eq!(library.drafts[&path].text, "[]");
        assert_eq!(library.revisions.len(), 1);
    }

    #[test]
    fn preview_volume_persists_without_playback_and_across_selection() {
        let mut library = Library::default();
        assert_eq!(library.volume.percent(), 65);
        library.set_volume(0);
        assert_eq!(library.volume.percent(), 0);
        library.choose(Path::new("."), None);
        assert_eq!(library.volume.percent(), 0);
        library.set_volume(37);
        assert_eq!(library.volume.percent(), 37);
        library.choose(Path::new("."), None);
        assert_eq!(library.volume.percent(), 37);
    }
}
