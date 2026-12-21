//! Read-only previews. A draft can only become a new revision via Task::Edit.
#[cfg(target_arch = "wasm32")]
use super::browser::{
    files::bytes,
    js_error,
    media::{Audio, MediaUrl, playable},
    process::decode as decode_image,
};
use super::{
    Projects,
    backend::{Item, Task},
};
#[cfg(not(target_arch = "wasm32"))]
use crate::media::Audio;
use crate::{Studio, Tab, canvas::Canvas, media::Player, ui::*};
use rune::{Color, El, Pixels, ScrollSpec, TextEdit, col, spacer};
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::{
    fs::File,
    io::Read,
    sync::mpsc::{Receiver, TryRecvError},
    thread,
};

#[derive(Default)]
enum Content {
    #[default]
    Empty,
    Image(Option<Pixels>, Pixels),
    Text(String),
    Header(String),
    Audio(String, #[cfg(target_arch = "wasm32")] [web_sys::Blob; 2]),
}

#[cfg(not(target_arch = "wasm32"))]
fn decode(path: &Path) -> Result<Pixels, String> {
    let reader = image::ImageReader::open(path).map_err(|e| e.to_string())?;
    let (w, h) = reader.into_dimensions().map_err(|e| e.to_string())?;
    if u64::from(w) * u64::from(h) > 16_777_216 {
        return Err(
            "Preview limit is 16 megapixels. Save a working copy to inspect the full image.".into(),
        );
    }
    load(path)
}

#[cfg(not(target_arch = "wasm32"))]
fn inspect(item: &Item) -> Result<Content, String> {
    let kind = item.extension();
    if item.artwork() {
        let after = decode(&item.path)?;
        let before = (item.source != item.path)
            .then(|| decode(&item.source).ok())
            .flatten();
        return Ok(Content::Image(before, after));
    }
    if item.recording() {
        let mut info = kind.to_uppercase();
        if let Ok(wav) = hound::WavReader::open(&item.path) {
            let spec = wav.spec();
            info = format!(
                "{} Hz   ·   {} channels   ·   {:.2} s",
                spec.sample_rate,
                spec.channels,
                f64::from(wav.duration()) / f64::from(spec.sample_rate.max(1))
            );
        }
        return Ok(Content::Audio(info));
    }
    let mut bytes = Vec::new();
    File::open(&item.path)
        .and_then(|f| f.take((LIMIT + 1) as u64).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    Ok(header(item, &bytes))
}

const LIMIT: usize = 256 * 1024;
type Inspection = (Content, Option<Vec<u8>>);

#[cfg(target_arch = "wasm32")]
fn image(data: &[u8]) -> Result<Pixels, String> {
    let rgba = decode_image(data, 4096)?.into_rgba8();
    Ok(Pixels::from_rgba(
        rgba.width(),
        rgba.height(),
        rgba.into_raw(),
    ))
}

#[cfg(target_arch = "wasm32")]
async fn inspect_browser(item: &Item) -> Result<Inspection, String> {
    if item.recording() {
        let current = playable(&item.blobs[1], &item.path).await?;
        let original = if item.source == item.path {
            current.clone()
        } else {
            playable(&item.blobs[0], &item.source).await?
        };
        return Ok((
            Content::Audio(item.extension().to_uppercase(), [original, current]),
            None,
        ));
    }
    let current = &item.blobs[1];
    if item.artwork() {
        let data = bytes(current).await?;
        let after = image(&data)?;
        let before = if item.source != item.path {
            image(&bytes(&item.blobs[0]).await?).ok()
        } else {
            None
        };
        return Ok((Content::Image(before, after), item.png().then_some(data)));
    }
    let prefix = current
        .slice_with_i32_and_i32(0, (LIMIT + 1) as i32)
        .map_err(js_error)?;
    let data = bytes(&prefix).await?;
    Ok((header(item, &data), None))
}

fn header(item: &Item, bytes: &[u8]) -> Content {
    if (matches!(item.kind.as_str(), "data" | "shader" | "other")
        || matches!(
            item.extension().as_str(),
            "gltf" | "obj" | "mtl" | "vtt" | "srt"
        ))
        && bytes.len() <= LIMIT
        && !bytes.contains(&0)
        && let Ok(text) = std::str::from_utf8(bytes)
    {
        return Content::Text(text.to_owned());
    }
    let header = bytes
        .chunks(12)
        .take(16)
        .enumerate()
        .map(|(i, row)| {
            let line = row
                .iter()
                .map(|v| format!("{v:02X}"))
                .collect::<Vec<_>>()
                .join(" ");
            format!("{:04X}   {line}", i * 12)
        })
        .collect::<Vec<_>>()
        .join("\n");
    Content::Header(header)
}

#[derive(Default)]
pub(super) struct Preview {
    content: Content,
    canvas: Canvas,
    movie: Player,
    #[cfg(not(target_arch = "wasm32"))]
    connecting: Option<Receiver<Result<Audio, String>>>,
    #[cfg(target_arch = "wasm32")]
    movie_url: Option<MediaUrl>,
    audio: Option<Audio>,
    volume: crate::media::Volume,
    audio_tick: Option<u64>,
    original: bool,
    audio_error: String,
    pending: Option<super::Worker<Inspection>>,
    transfer: Option<Vec<u8>>,
    draft: Option<TextEdit>,
    error: String,
}

impl Preview {
    pub(super) fn loading(&self) -> bool {
        self.pending.is_some()
    }
    pub fn load(&mut self, item: &Item) {
        *self = Self {
            volume: self.volume,
            ..Default::default()
        };
        if item.kind == "video" {
            #[cfg(not(target_arch = "wasm32"))]
            self.movie.open(item.path.clone());
            #[cfg(target_arch = "wasm32")]
            match MediaUrl::new(&item.blobs[1]) {
                Ok(url) => {
                    self.movie.open((&url.0).into());
                    self.movie_url = Some(url);
                }
                Err(e) => self.error = e,
            }
            return;
        }
        let item = item.clone();
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.pending = Some(thread::spawn(move || {
                inspect(&item).map(|content| (content, None))
            }));
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.pending = Some(crate::web::Job::spawn(async move {
                inspect_browser(&item).await
            }));
        }
    }

    pub fn dirty(&self) -> bool {
        matches!((&self.content,&self.draft),(Content::Text(base),Some(edit)) if base!=&edit.text)
    }

    pub fn hide(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.connecting = None;
        }
        self.audio = None;
        self.audio_tick = None;
        self.movie.hide();
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = self.movie.poll();
        if self.connecting() || self.audio.is_some() {
            let opening = self.connecting();
            if let Err(e) = self.stream() {
                self.hide();
                self.audio_error = e;
            }
            let tick = self
                .audio
                .as_ref()
                .map(|a| (a.elapsed().unwrap_or_default() * 10.).round() as u64);
            changed |=
                self.audio_tick != tick || opening != self.connecting() || self.audio.is_none();
            self.audio_tick = tick;
        }
        if let Some(result) = super::completed(&mut self.pending) {
            match result {
                Ok((content, transfer)) => {
                    self.transfer = transfer;
                    if let Content::Text(value) = &content {
                        self.draft = Some(TextEdit::new(value));
                    }
                    if matches!(content, Content::Image(None, _)) {
                        self.canvas.after();
                    }
                    self.content = content;
                }
                Err(error) => self.error = error,
            }
            changed = true;
        }
        changed
    }

    fn connecting(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.connecting.is_some()
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.audio.as_ref().is_some_and(Audio::connecting)
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn stream(&mut self) -> Result<(), String> {
        if let Some(audio) = self.audio.as_mut()
            && audio.finished()?
        {
            self.audio = None;
        }
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn stream(&mut self) -> Result<(), String> {
        if let Some(rx) = &self.connecting {
            let sound = match rx.try_recv() {
                Ok(sound) => sound?,
                Err(TryRecvError::Disconnected) => return Err("Audio device disconnected".into()),
                Err(TryRecvError::Empty) => return Ok(()),
            };
            self.connecting = None;
            self.volume.apply(&sound.sink);
            self.audio = Some(sound);
        }
        if let Some(audio) = &mut self.audio {
            audio.fill()?;
            if audio.ended() {
                self.audio = None;
            } else if audio.ready() && audio.sink.is_paused() {
                audio.sink.play();
            }
        }
        Ok(())
    }

    fn listen(&mut self, _item: &Item, original: bool) {
        let stop = self.original == original && (self.audio.is_some() || self.connecting());
        self.hide();
        self.audio_error.clear();
        if stop {
            return;
        }
        self.original = original;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = if original { &_item.source } else { &_item.path };
            self.connecting = Some(Audio::connect(path.clone(), 0.));
        }
        #[cfg(target_arch = "wasm32")]
        if let Content::Audio(_, blobs) = &self.content {
            match Audio::open(&blobs[usize::from(!original)], self.volume.percent()) {
                Ok(audio) => self.audio = Some(audio),
                Err(error) => self.audio_error = error,
            }
        }
    }

    fn set_volume(&mut self, level: u8) {
        self.volume.set_level(level);
        if let Some(audio) = self.audio.as_ref() {
            #[cfg(target_arch = "wasm32")]
            audio.set_volume(self.volume.percent());
            #[cfg(not(target_arch = "wasm32"))]
            self.volume.apply(&audio.sink);
        }
    }

    fn recording(&self, item: &Item, info: &str) -> El {
        let playing = self.connecting() || self.audio.is_some();
        let play = |original: bool, name: &str| {
            let active = self.original == original && playing;
            let caption = if active {
                format!("Stop {name}")
            } else {
                format!("Play {name}")
            };
            let file = item.clone();
            button(
                format!("projects.listen.{original}"),
                caption,
                active,
                move |s| {
                    s.projects.preview.listen(&file, original);
                },
            )
        };
        let mut line = rune::row().gap(8.);
        if item.source != item.path {
            line = line.child(play(true, "original"));
        }
        line = line.child(play(false, "current"));
        let status = if !self.audio_error.is_empty() {
            self.audio_error.clone()
        } else if self.connecting() {
            "Opening audio device…".into()
        } else if let Some(tick) = self.audio_tick {
            format!("{}.{:01} s", tick / 10, tick % 10)
        } else {
            String::new()
        };
        col()
            .grow(1.)
            .w_full()
            .gap(15.)
            .center()
            .fill(Color::srgb(BG))
            .child(txt(info, 14., TEXT))
            .child(line)
            .child(self.volume.controls("projects.audio", |s, level| {
                s.projects.preview.set_volume(level)
            }))
            .child(
                txt(
                    status,
                    12.,
                    if self.audio_error.is_empty() {
                        MUTED
                    } else {
                        GOLD
                    },
                )
                .wrap(),
            )
    }

    fn prepare(s: &mut Studio, path: &Path) -> bool {
        if let Some(data) = &s.projects.preview.transfer
            && let Err(error) = crate::storage::write(path, data)
        {
            s.projects.fail(error.to_string());
            return false;
        }
        true
    }

    pub fn view(&self, item: &Item, busy: bool) -> El {
        let stage = panel()
            .key(format!("projects.preview.{}.{}", item.id, item.version))
            .grow(1.)
            .min_w(0.)
            .min_h(0.)
            .h_full()
            .padding(10.)
            .gap(8.)
            .child(
                toolbar()
                    .child(txt(&item.name, 16., TEXT).grow(1.).min_w(0.).truncate())
                    .child(txt(
                        format!("v{}  ·  {}", item.version, item.extension().to_uppercase()),
                        12.,
                        ACCENT,
                    )),
            );
        if self.movie.active() {
            return stage.child(self.movie.view(|s| &mut s.projects.preview.movie));
        }
        if self.pending.is_some() {
            return stage.child(txt("Reading preview…", 13., MUTED));
        }
        if !self.error.is_empty() {
            return stage.child(txt(&self.error, 13., GOLD).wrap_anywhere());
        }
        let mut footer = toolbar().key("projects.preview.footer");
        if matches!(item.extension().as_str(), "glb" | "gltf")
            && !self.dirty()
            && !busy
            && !item.removed
        {
            let file = item.path.clone();
            #[cfg(target_arch = "wasm32")]
            let blob = item.blobs[1].clone();
            footer = footer.child(primary("projects.model", "Inspect 3D", move |s| {
                #[cfg(not(target_arch = "wasm32"))]
                s.maps.open_model(&s.project, file.clone());
                #[cfg(target_arch = "wasm32")]
                {
                    s.maps.open_project_model(file.clone(), blob.clone());
                }
                s.switch(Tab::Maps);
            }));
        }
        let body = match &self.content {
            Content::Image(original, current) => {
                let (w, h) = current.size();
                let before = if original.is_some() {
                    "A  Original   ·   B  Current"
                } else {
                    "Current"
                };
                footer = footer.child(
                    txt(format!("{before}   ·   {w} × {h}"), 12., MUTED)
                        .grow(1.)
                        .min_w(0.)
                        .truncate(),
                );
                if item.png() {
                    let file = item.path.clone();
                    footer =
                        footer.child(button("projects.workflow", "Workflows", false, move |s| {
                            if !Self::prepare(s, &file) {
                                return;
                            }
                            s.workflows.set_input(file.clone());
                            s.switch(Tab::Workflows);
                        }));
                }
                self.canvas.view(
                    "projects.canvas",
                    original.as_ref().unwrap_or(current),
                    current,
                    |s| &mut s.projects.preview.canvas,
                )
            }
            Content::Audio(info, ..) => self.recording(item, info),
            Content::Text(_) if !item.removed && !busy => {
                let draft = self.draft.as_ref().expect("text preview");
                if self.dirty() {
                    footer = footer
                        .child(txt("Draft", 12., GOLD))
                        .child(spacer())
                        .child(button("projects.reset", "Discard edits", false, |s| {
                            let preview = &mut s.projects.preview;
                            if let Content::Text(base) = &preview.content {
                                preview.draft = Some(TextEdit::new(base));
                                s.projects.status.clear();
                            }
                        }))
                        .child(primary(
                            "projects.save",
                            "Save revision",
                            Projects::save_draft,
                        ));
                } else {
                    footer = footer.child(txt("Editable text   ·   UTF-8", 12., MUTED));
                }
                document_editor(
                    format!("projects.text.{}.{}", item.id, item.version),
                    "Revision draft",
                    draft,
                    |s| s.projects.preview.draft.as_mut(),
                )
            }
            Content::Text(text) | Content::Header(text) => {
                footer = footer.child(txt("File preview", 12., MUTED));
                col()
                    .key(format!("projects.header.{}", item.id))
                    .padding(9.)
                    .grow(1.)
                    .min_h(0.)
                    .w_full()
                    .fill(Color::srgb(BG))
                    .scroll(ScrollSpec::default())
                    .child(txt(text, 12., TEXT).wrap_anywhere())
            }
            Content::Empty => return stage,
        };
        stage.child(body).child(footer)
    }
}

impl Projects {
    fn save_draft(s: &mut Studio) {
        let Some(item) = s.projects.current() else {
            return;
        };
        let Some(draft) = &s.projects.preview.draft else {
            return;
        };
        let task = Task::Edit(item.id.clone(), item.path.clone(), draft.text.clone());
        s.projects.run(&s.project, task);
    }
}
