//! Cue rehearsal, MIDI authoring and sample-bank interchange.
mod backing;
mod bank;
mod files;
mod midi;
mod preview;
mod render;
mod roll;
mod session;
mod view;

use crate::{Project, Studio, Tab, audio::Player, media::Volume};
use files::{Import, Job, Loaded, Output};
use midi::Edit;
use rune::Tx;
use serde::Deserialize;
use session::Session;
use std::path::PathBuf;
use web_time::Instant;

#[derive(Deserialize)]
struct Cue {
    id: String,
    title: String,
    source: String,
    #[serde(rename = "ref")]
    reference: String,
    detail: String,
    midi: String,
    sf2: String,
    wav: String,
    bank: String,
    slot: u32,
    entry: u32,
    offset: u32,
    length: u32,
    selector: u32,
    header: u32,
    body: u32,
}
impl Cue {
    fn short(&self) -> &str {
        self.id.trim_start_matches("audio:music:")
    }
}

#[derive(Clone, Copy)]
enum Request {
    Cue(usize),
    Import(Import),
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Notes,
    Bank,
    Mix,
    Archive,
}

pub struct Music {
    root: PathBuf,
    catalog: Vec<Cue>,
    requested: bool,
    target: Option<String>,
    pending: Option<Job>,
    confirm: Option<Request>,
    active: usize,
    session: Option<Box<Session>>,
    page: Page,
    filter: usize,
    list_page: usize,
    division: u16,
    query: String,
    playlist: Vec<usize>,
    autoplay: bool,
    continuous: bool,
    repeat: bool,
    voice: usize,
    player: Player,
    volume: Volume,
    cursor: f64,
    offset: f64,
    tracking: bool,
    waiting: bool,
    scrubbed: Option<Instant>,
    tick: Instant,
    chart: [f32; 2],
    zoom: bool,
    status: String,
}
impl Music {
    pub(crate) fn pin(&self, side: crate::compare::Side) -> Result<crate::compare::Pin, String> {
        use crate::compare::{Origin, Pin, Side, Source};

        if self.pending.is_some() {
            return Err("Wait for the selected cue.".into());
        }
        let session = self.session.as_ref().ok_or("Choose a cue.")?;
        let cue = &self.catalog[self.active];
        let base = self.root.join("work/t2-prepared");
        let (kind, source, working) = if self.page == Page::Bank {
            ("sf2", &cue.sf2, session.bank.bytes.clone())
        } else {
            ("mid", &cue.midi, session.score.encode())
        };
        let original = Source::File(base.join(source));
        let stamp = crate::compare::adapters::stamp(&working);
        let modern = Source::Bytes(format!("working.{kind}"), working.into());
        let preview = if side == Side::A {
            Source::File(base.join(&cue.wav))
        } else {
            modern.clone()
        };
        let role = if side == Side::A {
            "Source rehearsal"
        } else {
            "Working file"
        };
        Ok(Pin::new(
            format!("cue:{}:{kind}:{side:?}:{stamp}", cue.id),
            format!("{} · {role}", cue.title),
            Origin::Revision,
            preview,
        )
        .original(original)
        .modern(modern)
        .detail(format!(
            "Prepared cue WAV is a reference. Editable {kind} bytes use the current session."
        )))
    }

    pub fn new(project: &Project) -> Self {
        Self {
            root: project.root.clone(),
            catalog: vec![],
            requested: false,
            target: None,
            pending: None,
            confirm: None,
            active: 0,
            session: None,
            page: Page::Notes,
            filter: 0,
            list_page: 0,
            division: 2,
            query: String::new(),
            playlist: vec![],
            autoplay: false,
            continuous: false,
            repeat: false,
            voice: 0,
            player: Player::default(),
            volume: Volume::new(72),
            cursor: 0.,
            offset: 0.,
            tracking: false,
            waiting: false,
            scrubbed: None,
            tick: Instant::now(),
            chart: [1., 1.],
            zoom: false,
            status: "Opening music catalog…".into(),
        }
    }
    pub fn dirty(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.dirty())
    }
    pub fn hide(&mut self) {
        self.player.pause();
        self.scrubbed = None;
        self.cancel_preview();
        self.autoplay = false;
    }
    fn stop(&mut self) {
        self.player.stop();
        self.scrubbed = None;
        self.cancel_preview();
        self.tracking = false;
    }
    pub(crate) fn open_cue(&mut self, id: &str) {
        let id = id
            .replace("%3A", ":")
            .replace("%3a", ":")
            .replace("%23", "#");
        self.target = Some(id);
        self.open_requested();
    }

    fn open_requested(&mut self) {
        if self.pending.is_some() || self.catalog.is_empty() {
            return;
        }
        let Some(id) = self.target.take() else { return };
        let Some(index) = self
            .catalog
            .iter()
            .position(|cue| cue.id == id || cue.short() == id)
        else {
            self.status = format!("Unknown music cue · {id}");
            return;
        };
        if self.session.is_none() || self.active != index {
            self.request(Request::Cue(index));
        }
    }

    fn request(&mut self, req: Request) {
        if self.pending.is_some() {
            // Keep the last cue clicked during a load for open_requested.
            if let Request::Cue(i) = req
                && let Some(cue) = self.catalog.get(i)
            {
                self.target = Some(cue.id.clone());
            }
            return;
        }
        self.hide();
        let discard = self.session.as_ref().is_some_and(|doc| match req {
            Request::Cue(_) => doc.dirty(),
            Request::Import(kind) => doc.will_discard(kind),
        });
        if discard {
            self.confirm = Some(req);
        } else {
            self.load(req);
        }
    }
    fn load(&mut self, req: Request) {
        self.confirm = None;
        self.stop();
        self.status = "Opening…".into();
        self.pending = Some(match req {
            Request::Cue(i) => files::cue(&self.root, i, &self.catalog[i]),
            Request::Import(kind) => files::pick(kind),
        });
    }
    fn loaded(&mut self, data: Loaded) -> Result<(), String> {
        match data {
            Loaded::Catalog(rows) => {
                self.catalog = rows;
                self.filter();
                if self.target.is_none() {
                    self.load(Request::Cue(0));
                }
            }
            Loaded::Cue(i, mut session) => {
                self.active = i;
                if let Some(position) = self.playlist.iter().position(|k| *k == i) {
                    self.list_page = position / view::CUES_PER_PAGE;
                }
                session.warm();
                self.session = Some(session);
                self.voice = 0;
                self.cursor = 0.;
                self.status = "Select a note to edit it or click empty space to seek.".into();
                if self.autoplay {
                    self.toggle();
                }
            }
            Loaded::Import(kind, name, bytes) => {
                self.session
                    .as_mut()
                    .ok_or("Select a cue")?
                    .import(kind, name, bytes)?;
                if matches!(kind, Import::Midi) {
                    self.cursor = 0.;
                }
                self.status = match kind {
                    Import::Backing => "Backing track added to rehearsal playback and WAV export.",
                    Import::Sample => {
                        "Replaced in memory. Export the SoundFont to keep the change."
                    }
                    Import::Midi => {
                        "Local MIDI loaded. Select a patch or synth voice if programs differ."
                    }
                    Import::Bank => "Local SoundFont loaded. Preview uses bank zero.",
                }
                .into();
            }
        }
        Ok(())
    }
    pub fn poll(&mut self, _: &Project, tx: &mut Tx) -> bool {
        if !self.requested {
            self.requested = true;
            self.pending = Some(files::index(&self.root));
        }
        if let Some(result) = self.pending.as_mut().and_then(Job::take) {
            self.pending = None;
            if let Err(e) = result.and_then(|data| self.loaded(data)) {
                self.status = e;
            }
            self.autoplay = false;
            self.open_requested();
            return true;
        }
        if let Some(last) = self.scrubbed {
            if last.elapsed().as_millis() >= 48 {
                self.scrubbed = None;
                self.toggle();
                return true;
            }
            return false;
        }
        if !self.tracking {
            return self.poll_preview(tx);
        }
        if self.player.finished() {
            self.stop();
            self.cursor = 0.;
            if self.repeat {
                self.toggle();
            } else if self.continuous
                && !self.dirty()
                && self.session.as_ref().is_some_and(|doc| {
                    doc.local_midi.is_none() && doc.local_bank.is_none() && doc.backing.is_none()
                })
                && let Some(i) = self.playlist.iter().position(|v| *v == self.active)
                && let Some(&next) = self.playlist.get(i + 1)
            {
                self.autoplay = true;
                self.load(Request::Cue(next));
            }
            return true;
        }
        if !self.player.playing() || self.tick.elapsed().as_millis() < 32 {
            return false;
        }
        self.tick = Instant::now();
        if let Some(doc) = &self.session {
            self.cursor = (self.offset
                + self.player.position() * f64::from(doc.score.speed) / 100.)
                .min(doc.score.duration);
        }
        true
    }
    fn toggle(&mut self) {
        if self.waiting || self.scrubbed.is_some() {
            self.stop();
            return;
        }
        if self.tracking && !self.player.finished() {
            if self.player.playing() {
                self.player.pause();
            } else {
                self.player.resume();
            }
            return;
        }
        self.player.stop();
        self.tracking = false;
        if let Some(s) = &self.session
            && self.cursor >= s.score.duration
        {
            self.cursor = 0.;
        }
        self.rehearse();
    }
    fn play_note(&mut self, note: usize) {
        let Some(doc) = &self.session else { return };
        let result = render::render(
            &doc.score,
            &doc.bank,
            self.voice,
            self.cursor,
            Some(note),
            doc.backing.as_ref(),
        )
        .and_then(|pcm| {
            self.player
                .start(&pcm, render::RATE, 2, self.volume.percent())
        });
        match result {
            Ok(()) => {
                self.status.clear();
            }
            Err(e) => self.status = e,
        }
    }
    fn audition(&mut self) {
        self.stop();
        if let Some(doc) = &self.session {
            let s = &doc.bank.samples[doc.sample];
            if let Err(e) = self.player.start(&s.data, s.rate, 1, self.volume.percent()) {
                self.status = e;
            }
        }
    }
    // The slider emits a stream of changes. Restart once after the last
    // movement so dragging does not keep reopening the output device.
    fn scrub(&mut self, time: f64) {
        let resume =
            self.scrubbed.is_some() || self.waiting || self.tracking && self.player.playing();
        self.player.stop();
        self.tracking = false;
        if self.waiting {
            self.status.clear();
        }
        self.waiting = false;
        self.cursor = time;
        self.scrubbed = resume.then(Instant::now);
    }
    fn seek(&mut self, time: f64) {
        self.scrub(time);
        if self.scrubbed.take().is_some() {
            self.toggle();
        }
    }
    fn select(&mut self, i: usize, listen: bool) {
        self.stop();
        if let Some(doc) = &mut self.session
            && i < doc.score.notes.len()
        {
            doc.select(i);
            self.cursor = doc.score.notes[i].start;
            if listen {
                self.play_note(i);
            }
        }
    }
    fn channel(&mut self, change: impl FnOnce(&mut midi::Channel)) {
        if let Some(doc) = &mut self.session {
            let channel = doc.score.notes[doc.selected].channel;
            change(&mut doc.score.channels[channel]);
            doc.select(doc.selected);
            doc.refresh();
            self.seek(self.cursor);
        }
    }

    fn at_cursor(&mut self) {
        self.stop();
        if let Some(doc) = &mut self.session {
            let (tick, len) = doc.score.grid(self.cursor, self.division);
            doc.fields[2] = tick.to_string();
            doc.fields[3] = len.to_string();
            self.status =
                "Choose a pitch, then insert a note or apply to move the selection.".into();
        }
    }

    fn edit(&mut self, action: Edit) {
        if let Some(doc) = &mut self.session {
            match doc.edit(action) {
                Err(e) => self.status = e,
                Ok(()) => {
                    let i = doc.selected;
                    self.status.clear();
                    self.select(i, !matches!(action, Edit::Delete));
                    if self.status.is_empty() {
                        self.status = "Note updated. Export MIDI to keep your edits.".into();
                    }
                }
            }
        }
    }
    fn history(&mut self, redo: bool) {
        self.stop();
        if let Some(doc) = &mut self.session {
            doc.history(redo);
            self.cursor = doc.score.notes[doc.selected].start;
            self.status.clear();
        }
    }
    fn export(&mut self, output: Output) {
        if let Some(doc) = &mut self.session {
            self.status = doc
                .export(&self.root, &self.catalog[self.active], output, self.voice)
                .unwrap_or_else(|e| e);
        }
    }
    fn reference(s: &mut Studio, sample: bool) {
        let m = &s.music;
        let cue = &m.catalog[m.active];
        let base = PathBuf::from("work/t2-prepared");
        let path = if sample {
            let Some(id) = m.session.as_ref().and_then(|doc| doc.sample_id().ok()) else {
                return;
            };
            base.join(format!("audio/banks/{}/samples/vag{id:03}.wav", cue.bank))
        } else {
            base.join(&cue.wav)
        };
        match s.audio.open_path(&s.project, &path) {
            Ok(()) => s.switch(Tab::Audio),
            Err(e) => s.error(e),
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
