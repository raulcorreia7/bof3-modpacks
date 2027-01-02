//! Opening review. Canvas owns magnification, pan and the A/B divider.
//! Playback and frame stepping use the same transport as the cast browser.
#[path = "movies_catalog.rs"]
mod catalog;
use crate::{Project, Studio, canvas::Canvas, media::Player, storage, ui::*};
use catalog::{Catalog, Variant};
use rune::{Color, Cx, El, Shape, Tx, canvas, row, spacer};
use std::path::{Path, PathBuf};

pub struct Movies {
    root: PathBuf,
    data: Option<Catalog>,
    selected: [usize; 2],
    player: Player,
    canvas: Canvas,
    captions: bool,
    width: f32,
    note: String,
    #[cfg(target_arch = "wasm32")]
    loading: Option<crate::web::Job<Vec<u8>>>,
    #[cfg(target_arch = "wasm32")]
    picking: Option<crate::web::Job<PathBuf>>,
}

impl Movies {
    pub(crate) fn pin(&self, side: crate::compare::Side) -> Result<crate::compare::Pin, String> {
        use crate::compare::{Origin, Pin, Side};

        let data = self.data.as_ref().ok_or("Choose an opening movie.")?;
        let variant = &data.variants[self.selected[usize::from(side == Side::B)]];
        let source = |v: &Variant| self.root.join(&v.master);
        let file = crate::compare::adapters::file;
        let preview = file(self.root.join(&variant.video))?;
        let mut pin = Pin::new(
            format!("movie:{}", variant.video.display()),
            format!("Opening · {}", variant.name()),
            if variant.id == "local" {
                Origin::Import
            } else {
                Origin::Recording
            },
            preview.clone(),
        )
        .original(file(source(&data.variants[0]))?)
        .detail(variant.description.clone());
        if variant.id != "original" {
            pin = pin.modern(if variant.id == "local" {
                preview
            } else {
                file(source(variant))?
            });
        }
        Ok(pin)
    }

    pub fn new(project: &Project) -> Self {
        Self {
            root: project.root.clone(),
            data: None,
            selected: [0, 1],
            player: Player::default(),
            canvas: Canvas::default(),
            captions: true,
            width: 0.,
            note: String::new(),
            #[cfg(target_arch = "wasm32")]
            loading: None,
            #[cfg(target_arch = "wasm32")]
            picking: None,
        }
    }

    pub fn hide(&mut self) {
        self.player.hide();
    }

    fn start(&mut self, frame: u32) {
        let Some(data) = &self.data else {
            return;
        };
        let path = |idx: usize| {
            let v = &data.variants[idx];
            if cfg!(target_arch = "wasm32") || !storage::is_file(self.root.join(&v.master)) {
                self.root.join(&v.video)
            } else {
                self.root.join(&v.master)
            }
        };
        self.note.clear();
        self.player.opening(
            self.selected.map(path),
            path(0),
            (data.fps, data.frames),
            frame,
        );
    }

    fn select(&mut self, slot: usize, id: usize) {
        if self.data.as_ref().is_none_or(|d| id >= d.variants.len()) || self.selected[slot] == id {
            return;
        }
        if self.selected[1 - slot] == id {
            self.selected.swap(0, 1);
        } else {
            self.selected[slot] = id;
        }
        self.start(self.player.frame_index());
    }

    fn add_local(&mut self, path: PathBuf) {
        let Some(data) = &mut self.data else {
            return;
        };
        let local = Variant {
            id: "local".into(),
            description: "Local preview. The opening soundtrack comes from the original.".into(),
            video: path.clone(),
            master: path,
            pack: None,
        };
        let idx = if let Some(idx) = data.variants.iter().position(|v| v.id == "local") {
            #[cfg(target_arch = "wasm32")]
            storage::remove(&data.variants[idx].video);
            data.variants[idx] = local;
            idx
        } else {
            data.variants.push(local);
            data.variants.len() - 1
        };
        if self.selected[0] == idx {
            self.selected[0] = 0;
        }
        self.selected[1] = idx;
        self.start(self.player.frame_index());
    }

    fn pick(&mut self) {
        self.hide();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Opening movie", &["mkv", "mp4", "webm", "mov"])
            .pick_file()
        {
            self.add_local(path);
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.picking = Some(crate::web::pick(".webm,.mp4,.mov,.mkv"));
        }
    }

    pub fn poll(&mut self, _: &Project, _: &mut Tx) -> bool {
        if self.data.is_none() && self.note.is_empty() {
            let index = self.root.join("movies/index.json");
            #[cfg(not(target_arch = "wasm32"))]
            let result = storage::read(index).map_err(|e| e.to_string());
            #[cfg(target_arch = "wasm32")]
            let Some(result) = self
                .loading
                .get_or_insert_with(|| crate::web::fetch(&index))
                .take()
            else {
                return false;
            };
            #[cfg(target_arch = "wasm32")]
            {
                self.loading = None;
            }
            match result.and_then(|bytes| Catalog::parse(&bytes)) {
                Ok(data) => {
                    self.selected[1] = data
                        .variants
                        .iter()
                        .position(|v| v.id == "anime")
                        .unwrap_or(1);
                    self.data = Some(data);
                    self.start(122);
                }
                Err(message) => self.note = format!("Opening catalog · {message}"),
            }
            return true;
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(result) = self.picking.as_mut().and_then(crate::web::Job::take) {
            self.picking = None;
            match result {
                Ok(path) => self.add_local(path),
                Err(message) => self.note = message,
            }
            return true;
        }
        self.player.poll_review(&mut self.canvas)
    }

    fn waveform(&self, data: &Catalog) -> El {
        let w = self.width.max(1.);
        let last = (data.frames - 1) as f32;
        let pos = self.player.frame_index() as f32 / last * w;
        let mut shape = Shape::new();
        let stride = data.peaks.len().div_ceil((w / 3.).max(1.) as usize).max(1);
        let width = w / data.peaks.len().div_ceil(stride).max(1) as f32;
        for (i, peaks) in data.peaks.chunks(stride).enumerate() {
            let x = i as f32 * width;
            let peak = (*peaks.iter().max().unwrap_or(&0)).min(100);
            let h = (f32::from(peak).sqrt() * 1.5).max(1.);
            shape = shape.rect(
                [x, 16. - h, (width - 1.).max(1.), h * 2.],
                Color::srgb(if x < pos { GOLD } else { ACCENT }),
            );
        }
        canvas(shape.rect([pos, 0., 2., 32.], Color::srgb(TEXT)))
            .key("movies.wave")
            .w_full()
            .h(32.)
            .on_layout_tx(|s: &mut Studio, [_, _, w, _], _| s.movies.width = w)
            .on_drag(move |s: &mut Studio, d, _| {
                s.movies
                    .player
                    .seek((d.x / w * last).clamp(0., last).round() as u32, false)
            })
    }

    fn options(&self, data: &Catalog) -> El {
        let choice = |slot: usize| {
            let opts = data
                .variants
                .iter()
                .enumerate()
                .map(|(i, v)| (i.to_string(), v.name()))
                .collect();
            select(
                format!("movies.select.{slot}"),
                data.variants[self.selected[slot]].name(),
                opts,
                move |s, id| {
                    if let Ok(i) = id.parse() {
                        s.movies.select(slot, i);
                    }
                },
            )
            .w(132.)
        };
        toolbar()
            .child(txt("A", 14., ACCENT))
            .child(choice(0))
            .child(button("movies.swap", "Swap", false, |s| {
                let a = s.movies.selected[0];
                s.movies.select(1, a);
            }))
            .child(txt("B", 14., GOLD))
            .child(choice(1))
            .child(spacer())
            .child(button("movies.cc", "Captions", self.captions, |s| {
                s.movies.captions = !s.movies.captions
            }))
    }

    fn files(&self, data: &Catalog) -> El {
        let selected = &data.variants[self.selected[1]];
        let open = |label: &str, file: &Path| {
            let path = self.root.join(file);
            button(format!("movies.file.{label}"), label, false, move |s| {
                s.open(&path)
            })
        };
        let mut bar = panel()
            .w(225.)
            .padding(12.)
            .gap(7.)
            .key("movies.files")
            .h_full()
            .scroll(rune::ScrollSpec::default())
            .child(txt("Opening movie", 18., TEXT))
            .child(txt(
                format!(
                    "{} frames · {} fps · {:.2} s",
                    data.frames,
                    data.fps,
                    f64::from(data.frames) / data.fps
                ),
                12.,
                ACCENT,
            ))
            .child(txt(format!("B   {}", selected.name()), 15., GOLD))
            .child(txt(&selected.description, 13., MUTED).wrap_anywhere());
        if let Some(pack) = &selected.pack {
            bar = bar.child(open("Enhanced ZIP", pack));
        }
        bar.child(txt("Editing files",15.,TEXT))
            .child(open("Original master",&data.variants[0].master))
            .child(open("Selected master",&selected.master))
            .child(open("Stereo FLAC",&data.audio))
            .child(open("Scene captions",Path::new("movies/opening.vtt")))
            .child(open("Settings JSON",Path::new("movies/index.json")))
            .child(primary("movies.import","Preview local edit",|s|s.movies.pick()))
            .child(txt("Keep 4∶3 framing and the full opening duration. Compare a local edit before packaging.",12.,MUTED).wrap_anywhere())
    }

    pub fn view(&self, _: &mut Cx<Studio>, _: &Project) -> El {
        let Some(data) = &self.data else {
            let mut state = panel().grow(1.).center();
            if self.note.is_empty() {
                return state.child(txt("Loading opening…", 14., MUTED));
            }
            state = state.child(txt(&self.note, 13., DANGER).wrap_anywhere());
            return state.child(button("movies.retry", "Retry", false, |s| {
                s.movies.note.clear()
            }));
        };
        let movie = self.player.review(
            |s| &mut s.movies.player,
            "movies.canvas",
            &self.canvas,
            |s| &mut s.movies.canvas,
        );
        let mut pane = panel()
            .min_w(0.)
            .min_h(0.)
            .grow(1.)
            .padding(10.)
            .gap(6.)
            .child(self.options(data))
            .child(movie);
        if self.player.error().is_none() {
            pane = pane.child(self.waveform(data));
            if self.captions {
                pane = pane.child(txt(data.caption(self.player.frame_index()), 13., TEXT));
            }
        }
        if !self.note.is_empty() {
            pane = pane.child(txt(&self.note, 12., DANGER).truncate());
        }
        row()
            .grow(1.)
            .min_w(0.)
            .min_h(0.)
            .h_full()
            .gap(10.)
            .child(pane)
            .child(self.files(data))
    }
}
