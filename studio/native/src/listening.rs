//! Level-matched listening trials. Decode just the selected excerpts on demand.
mod trials;
mod view;

use crate::{Project, audio::Player, media::Volume};
use rune::Tx;
use std::path::PathBuf;
use std::time::Duration;
use trials::{Clip, PRESETS, RATE, Trial, decode, method};

#[cfg(target_arch = "wasm32")]
type Task<T> = crate::web::Job<T>;

#[cfg(not(target_arch = "wasm32"))]
struct Task<T>(std::sync::mpsc::Receiver<Result<T, String>>);

#[cfg(not(target_arch = "wasm32"))]
impl<T> Task<T> {
    fn take(&mut self) -> Option<Result<T, String>> {
        match self.0.try_recv() {
            Ok(ready) => Some(ready),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err("The audio worker stopped unexpectedly.".into())),
        }
    }
}

fn load<T: Send + 'static>(
    path: PathBuf,
    read: impl FnOnce(Vec<u8>) -> Result<T, String> + Send + 'static,
) -> Task<T> {
    #[cfg(target_arch = "wasm32")]
    {
        Task::spawn(async move { read(crate::web::get(&path).await?) })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let bytes = crate::storage::read(path).map_err(|e| e.to_string());
            let _ = send.send(bytes.and_then(read));
        });
        Task(receive)
    }
}

#[derive(Default)]
struct Take {
    id: String,
    job: Option<Task<Clip>>,
    clip: Option<Clip>,
}

pub struct Listening {
    root: PathBuf,
    index: Option<Task<Vec<Trial>>>,
    rows: Vec<Trial>,
    selected: usize,
    pair: [Take; 2],
    active: usize,
    blind: bool,
    vote: String,
    error: String,
    player: Player,
    volume: Volume,
    looping: bool,
    rate: u32,
    start_frame: usize,
    playing: bool,
    resume_drag: bool,
    chart_width: f32,
}

impl Listening {
    pub(crate) fn pin(&self, side: crate::compare::Side) -> Result<crate::compare::Pin, String> {
        use crate::compare::{Origin, Pin, Side, Source};

        if self.blind {
            return Err("Reveal the blind test before pinning a treatment.".into());
        }
        let row = self
            .rows
            .get(self.selected)
            .ok_or("Choose a listening trial.")?;
        let id = &self.pair[usize::from(side == Side::B)].id;
        let path = |name: &str| Source::File(self.root.join(&row.key).join(format!("{name}.flac")));
        let (label, detail) = method(id);
        let mut pin = Pin::new(
            format!("trial:{}:{id}", row.key),
            format!("{} · {label}", row.title),
            Origin::Recording,
            path(id),
        )
        .detail(detail);
        if row.variants.contains_key("source") {
            pin = pin.original(path("source"));
        }
        if id != "source" {
            pin = pin.modern(path(id));
        }
        Ok(pin)
    }

    pub fn new(project: &Project) -> Self {
        Self {
            root: project.root.join("listening"),
            index: None,
            rows: Vec::new(),
            selected: 0,
            pair: Default::default(),
            active: 0,
            blind: false,
            vote: String::new(),
            error: String::new(),
            player: Player::default(),
            volume: Volume::new(80),
            looping: true,
            rate: RATE,
            start_frame: 0,
            playing: false,
            resume_drag: false,
            chart_width: 680.,
        }
    }

    fn ids(&self) -> [&str; 2] {
        self.pair.each_ref().map(|t| t.id.as_str())
    }
    fn ready(&self) -> bool {
        self.pair.iter().all(|t| t.clip.is_some())
    }

    fn select(&mut self, index: usize, ids: [String; 2]) {
        self.hide();
        self.start_frame = 0;
        self.blind = false;
        self.vote.clear();
        self.error.clear();
        self.active = 0;
        let row = &self.rows[index];
        let mut old = std::mem::take(&mut self.pair);
        self.pair = std::array::from_fn(|i| {
            let id = if row.variants.contains_key(&ids[i]) {
                ids[i].clone()
            } else {
                PRESETS[0].1[i].into()
            };
            if index == self.selected
                && let Some(same) = old
                    .iter_mut()
                    .find(|t| t.id == id && (t.clip.is_some() || t.job.is_some()))
            {
                return std::mem::take(same);
            }
            let path = self.root.join(&row.key).join(format!("{id}.flac"));
            let (frames, channels) = (row.frames, row.channels);
            Take {
                id,
                clip: None,
                job: Some(load(path, move |bytes| decode(bytes, frames, channels))),
            }
        });
        self.selected = index;
    }

    fn retry(&mut self) {
        self.error.clear();
        if !self.rows.is_empty() {
            self.select(self.selected, self.ids().map(String::from));
        }
    }

    pub fn poll(&mut self, _: &Project, tx: &mut Tx) -> bool {
        if self.rows.is_empty() {
            if !self.error.is_empty() {
                return false;
            }
            let job = self.index.get_or_insert_with(|| {
                load(
                    crate::storage::catalog(self.root.join("index.json")),
                    trials::parse,
                )
            });
            tx.wake_after(Duration::from_millis(32));
            let Some(result) = job.take() else {
                return false;
            };
            self.index = None;
            match result {
                Ok(rows) => {
                    self.rows = rows;
                    self.select(0, PRESETS[0].1.map(String::from));
                }
                Err(e) => self.error = format!("Listening trials unavailable · {e}"),
            }
            return true;
        }
        let mut changed = false;
        for take in &mut self.pair {
            let Some(job) = take.job.as_mut() else {
                continue;
            };
            tx.wake_after(Duration::from_millis(32));
            if let Some(result) = job.take() {
                take.job = None;
                match result {
                    Ok(clip) => take.clip = Some(clip),
                    Err(e) => self.error = format!("Could not load {} · {e}", method(&take.id).0),
                }
                changed = true;
            }
        }
        if self.playing {
            tx.wake_after(Duration::from_millis(24));
            if self.player.finished() {
                self.hide();
                self.start_frame = 0;
                if self.looping {
                    self.play();
                }
            }
            return true;
        }
        changed
    }

    fn frame(&self) -> usize {
        let played = (self.player.position() * f64::from(self.rate)).round() as usize;
        self.rows
            .get(self.selected)
            .map_or(0, |r| self.start_frame.saturating_add(played).min(r.frames))
    }

    pub fn hide(&mut self) {
        self.start_frame = self.frame();
        self.player.stop();
        self.playing = false;
        self.resume_drag = false;
    }

    fn play(&mut self) {
        if !self.ready() {
            return;
        }
        let row = &self.rows[self.selected];
        if self.start_frame >= row.frames {
            self.start_frame = 0;
        }
        let Some(clip) = &self.pair[self.active].clip else {
            return;
        };
        let offset = self.start_frame * usize::from(row.channels);
        match self.player.start(
            &clip.pcm[offset..],
            self.rate,
            row.channels,
            self.volume.percent(),
        ) {
            Ok(()) => {
                self.playing = true;
                self.error.clear();
            }
            Err(e) => {
                self.error = e;
                self.playing = false;
            }
        }
    }

    pub(crate) fn key(&mut self, event: &rune::KeyEvent) -> bool {
        let rune::Key::Text(key) = &event.key else {
            return false;
        };
        if !self.ready() {
            return false;
        }
        match key.as_str() {
            "a" | "A" => self.reposition(0, self.rate, false),
            "b" | "B" => self.reposition(1, self.rate, false),
            " " => self.toggle(),
            _ => return false,
        }
        true
    }

    fn toggle(&mut self) {
        if self.playing {
            self.hide();
        } else {
            self.play();
        }
    }

    // One source-frame cursor across rates and channels. Never infer the
    // audible frame from GUI ticks, which may lag behind the audio device.
    fn reposition(&mut self, active: usize, rate: u32, reset: bool) {
        let live = self.playing;
        self.hide();
        self.active = active;
        self.rate = rate;
        if reset {
            self.start_frame = 0;
        }
        if live {
            self.play();
        }
    }

    fn begin_blind(&mut self, swap: bool) {
        if !self.ready() || self.pair[0].id == self.pair[1].id {
            return;
        }
        self.hide();
        self.blind = true;
        self.start_frame = 0;
        self.active = 0;
        self.vote.clear();
        if swap {
            self.pair.swap(0, 1);
        }
    }

    fn reveal(&mut self, choice: &str) {
        self.blind = false;
        let [a, b] = self.ids().map(|id| method(id).0);
        self.vote = format!("{choice}   A · {a}     B · {b}");
    }

    fn save(&mut self, side: usize) {
        let key = &self.rows[self.selected].key;
        let id = &self.pair[side].id;
        #[cfg(target_arch = "wasm32")]
        if let Some(clip) = &self.pair[side].clip
            && let Err(e) = crate::web::download(&format!("{key}-{id}.flac"), &clip.flac)
        {
            self.error = e;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Err(e) = open::that_detached(self.root.join(key).join(format!("{id}.flac"))) {
            self.error = e.to_string();
        }
    }
}
