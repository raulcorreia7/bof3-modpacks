//! Draw-stream previews share the review canvas with the engine recording.
//! Only loading a live timeline binds the working copies or requests PCM.
use super::{Card, catalog::Artwork};
use crate::{
    EDITIONS, Studio, Tab,
    canvas::Canvas,
    label,
    media::ReviewState,
    storage,
    textures::Textures,
    timeline::{Catalog, Load, Playback, Sequence, Sheet, Transport},
    ui::*,
};
use rune::{El, col};
use std::path::{Path, PathBuf};

pub(super) struct Live {
    pub edition: String,
    pub playback: Option<Playback>,
    pub error: String,
    root: PathBuf,
    catalog: Catalog,
    pending: Option<Load<Sequence>>,
    selection: Option<u16>,
    restore: Option<ReviewState>,
    sheets: Vec<Sheet>,
    edits: bool,
}

impl Live {
    pub fn new(root: &Path) -> Self {
        Self {
            edition: "revamp".into(),
            playback: None,
            error: String::new(),
            root: root.into(),
            catalog: Catalog::default(),
            pending: None,
            selection: None,
            restore: None,
            sheets: Vec::new(),
            edits: true,
        }
    }

    pub fn load(&mut self) {
        let path = self.root.join("draw-stream/index.json");
        if !storage::is_file(&path) {
            return;
        }
        let result = storage::read(path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| Catalog::parse(&bytes));
        match result {
            Ok(catalog) => self.catalog = catalog,
            Err(error) => self.error = error,
        }
    }

    pub fn has(&self, card: &Card) -> bool {
        card.cast_id.and_then(|id| self.catalog.path(id)).is_some()
    }

    pub fn select(&mut self, id: u16, sheets: Vec<Sheet>, state: ReviewState) {
        self.error.clear();
        self.sheets = sheets;
        if self.selection == Some(id)
            && let Some(p) = &mut self.playback
        {
            p.reload();
            p.transport.restore(&p.stream, state);
            return;
        }
        self.restore = Some(state);
        self.selection = Some(id);
        self.playback = None;
        self.pending = None;
    }

    pub fn pause(&mut self) {
        if let Some(p) = &mut self.playback {
            p.transport.pause();
        }
    }

    pub fn refresh(&mut self) {
        if let Some(p) = &mut self.playback {
            p.reload();
        }
    }

    pub fn poll(&mut self, textures: &Textures) -> bool {
        if !self.error.is_empty() {
            return false;
        }
        if let Some(p) = &mut self.playback {
            let result = p.poll(&self.root, &self.edition, &self.sheets, self.edits, |key| {
                textures.preview_edit(key, &self.edition)
            });
            return match result {
                Ok(changed) => changed,
                Err(error) => {
                    self.error = error;
                    self.playback = None;
                    true
                }
            };
        }
        let Some(id) = self.selection else {
            return false;
        };
        let Some(path) = self.catalog.path(id) else {
            return false;
        };
        let pending = self
            .pending
            .get_or_insert_with(|| Sequence::load(&self.root, path, id));
        let Some(result) = pending.take() else {
            return false;
        };
        self.pending = None;
        match result {
            Ok(stream) => {
                let mut p = Playback::new(stream, &self.root);
                if let Some(state) = self.restore.take() {
                    p.transport.restore(&p.stream, state);
                }
                self.playback = Some(p);
            }
            Err(error) => self.error = error,
        }
        true
    }

    pub fn view(&self, canvas: &Canvas) -> El {
        let pane = col().grow(1.).min_h(0.).min_w(0.).w_full().gap(4.);
        let Some(p) = &self.playback else {
            if self.error.is_empty() {
                return pane
                    .center()
                    .child(txt("Loading drawing commands…", 13., MUTED));
            }
            return pane
                .center()
                .child(txt(&self.error, 13., DANGER).wrap_anywhere())
                .child(button("live.retry", "Retry", false, |s| {
                    s.effects.live.error.clear()
                }));
        };
        let pane = pane.child(self.options(p));
        if !p.ready() {
            let total = p.stream.textures.len();
            let title = format!("Loading textures · {} / {total}", total - p.pending());
            return pane.child(col().grow(1.).center().child(txt(title, 13., MUTED)));
        }
        let (a, b) = p.pair();
        let mut pane = pane
            .child(canvas.view("effects.live", a, b, |s| &mut s.effects.canvas))
            .child(
                slider(
                    "live.frame",
                    p.transport.frame as f32,
                    0.,
                    (p.stream.len() - 1) as f32,
                    |s, frame| {
                        with_transport(s, |t, stream| t.seek(stream, frame.round() as usize))
                    },
                )
                .w_full(),
            )
            .child(controls(&p.transport, p.stream.poster))
            .child(status(p));
        if !p.transport.note.is_empty() {
            pane = pane.child(txt(&p.transport.note, 12., DANGER).truncate_fade());
        }
        pane
    }

    fn options(&self, p: &Playback) -> El {
        let editions = EDITIONS
            .into_iter()
            .map(|id| (id.into(), format!("{} 4×", label(id))))
            .collect();
        let mut bar = toolbar()
            .gap(5.)
            .child(txt("Legacy 1×  /", 12., MUTED))
            .child(
                select(
                    "live.edition",
                    format!("{} 4×", label(&self.edition)),
                    editions,
                    |s, id| {
                        if !EDITIONS.contains(&id.as_str()) {
                            return;
                        }
                        let live = &mut s.effects.live;
                        live.edition = id;
                        live.refresh();
                    },
                )
                .w(139.),
            )
            .child(button("live.edits", "Edits", self.edits, |s| {
                let live = &mut s.effects.live;
                live.edits = !live.edits;
                live.refresh();
            }))
            .child(col().grow(1.));
        for layer in p.layers() {
            let i = layer as usize;
            bar = bar.child(button(
                format!("live.layer.{i}"),
                layer.label(),
                p.active[i],
                move |s| {
                    if let Some(p) = &mut s.effects.live.playback {
                        p.active[i] = !p.active[i];
                    }
                },
            ));
        }
        if p.editable() {
            bar = bar.child(
                select_lazy(
                    "live.texture",
                    "Edit texture",
                    |s| {
                        s.effects
                            .live
                            .playback
                            .as_ref()
                            .map(Playback::keys)
                            .unwrap_or_default()
                            .into_iter()
                            .map(|(key, _)| (key.clone(), key))
                            .collect()
                    },
                    |s, key| {
                        let edition = s.effects.live.edition.clone();
                        if Textures::open_key(s, &key, &edition) {
                            s.switch(Tab::Textures);
                        } else {
                            s.error("Render key unavailable in the texture catalog.");
                        }
                    },
                )
                .w(121.),
            );
        }
        bar
    }
}

pub(super) fn sheets(art: &[Artwork]) -> Vec<Sheet> {
    art.iter().filter_map(sheet).collect()
}

fn sheet(art: &Artwork) -> Option<Sheet> {
    let palette = art.palette?;
    let upload = art.position?;
    if !storage::is_file(&art.edit) {
        return None;
    }
    Some(Sheet {
        slot: palette.texture_slot,
        palette: palette.slot,
        depth: palette.depth,
        clut: [palette.index, palette.row],
        upload,
        path: art.edit.clone(),
        original: art.source.clone(),
    })
}

fn with_transport(s: &mut Studio, apply: impl FnOnce(&mut Transport, &Sequence)) {
    if let Some(p) = &mut s.effects.live.playback
        && p.ready()
    {
        apply(&mut p.transport, &p.stream);
    }
}

fn controls(t: &Transport, poster: usize) -> El {
    let mut bar = toolbar()
        .gap(5.)
        .child(primary(
            "live.play",
            if t.playing() { "Pause" } else { "Play" },
            |s| with_transport(s, Transport::toggle),
        ))
        .child(button("live.prev", "−1", false, |s| {
            with_transport(s, |t, stream| t.seek(stream, t.frame.saturating_sub(1)))
        }))
        .child(button("live.next", "+1", false, |s| {
            with_transport(s, |t, stream| t.seek(stream, t.frame + 1))
        }))
        .child(button("live.loop", "Loop", t.repeat, |s| {
            with_transport(s, |t, _| t.repeat = !t.repeat)
        }))
        .child(button("live.key", "Key frame", t.frame == poster, |s| {
            with_transport(s, |t, stream| t.seek(stream, stream.poster))
        }))
        .child(
            select(
                "live.speed",
                format!("{}×", t.speed),
                [0.25, 0.5, 1., 1.5, 2.]
                    .into_iter()
                    .map(|f| (f.to_string(), format!("{f}×")))
                    .collect(),
                |s, rate| {
                    with_transport(s, |t, stream| t.speed(stream, rate.parse().unwrap_or(1.)))
                },
            )
            .w(72.),
        )
        .child(col().grow(1.));
    if t.loading() {
        bar = bar.child(txt("Loading sound…", 12., MUTED));
    }
    if t.audible() || t.loading() {
        bar = bar.child(
            t.volume
                .controls("live", |s, level| with_transport(s, |t, _| t.volume(level))),
        );
    } else {
        bar = bar.child(txt("Silent", 12., MUTED));
    }
    bar
}

fn status(p: &Playback) -> El {
    let stream = &p.stream;
    let frame = p.transport.frame;
    let count = stream.len();
    let tick = stream.tick(frame);
    let summary = format!(
        "Frame {} / {count}  ·  Tick {tick}  ·  {:.2} fps  ·  {} of {} at 4×  ·  {} edited",
        frame + 1,
        stream.fps,
        p.replacements(),
        stream.textures.len(),
        p.edited()
    );
    let mut line = toolbar().child(txt(summary, 12., MUTED).grow(1.).min_w(0.).truncate_fade());
    let missing = p.missing();
    if missing > 0 {
        line = line.child(txt(format!("{missing} missing 4×"), 12., GOLD));
    }
    if stream.omitted_triangles > 0 {
        line = line.child(txt(
            format!("{} triangles omitted", stream.omitted_triangles),
            12.,
            GOLD,
        ));
    }
    line.child(txt("No field or HUD", 12., MUTED))
}
