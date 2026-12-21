//! Guided tour of the same captured assets and editors used throughout Studio.
mod assets;
mod audition;
mod cast;
mod tour;

use crate::{
    Project, Studio,
    canvas::Canvas,
    media::{CastTicks, Player},
    ui::*,
};
use assets::{Frames, Load};
use audition::Audition;
use rune::{Color, El, ScrollSpec, TextStyle, Tx, col, el, row, spacer};
use std::time::Duration;
use tour::{FILES, Sample, Stop, TOUR};
use web_time::Instant;

const SPEEDS: [u64; 4] = [6, 12, 20, 30];

pub struct Showcase {
    index: usize,
    chapters: Vec<&'static Stop>,
    checked: bool,
    guide_open: bool,
    has_sound: bool,
    has_motion: bool,
    frames: Load<Frames>,
    next: Load<Frames>,
    canvas: Canvas,
    detail: bool,
    swap: bool,
    present: bool,
    running: Option<Instant>,
    pace: u64,
    countdown: u64,
    audio: Audition,
    motion: bool,
    clock: Load<(f64, u32, CastTicks)>,
    video: Player,
}

impl Showcase {
    pub(crate) fn pin(
        &self,
        project: &Project,
        side: crate::compare::Side,
    ) -> Result<crate::compare::Pin, String> {
        use crate::compare::{Origin, Pin, Side, Source};

        if !self.checked || self.chapters.is_empty() {
            return Err("No comparison loaded.".into());
        }
        let stop = self.stop();
        let i = usize::from((side == Side::B) ^ (self.swap && !self.motion));
        let mut paths = stop.images().map(|name| project.root.join(name));
        if self.motion {
            paths = FILES.cast.each_ref().map(|name| project.root.join(name));
        }
        let file = Source::File(paths[i].clone());
        let preview = if self.detail
            && !self.motion
            && let Load::Ready(frames) = &self.frames
            && let Some(detail) = &frames.detail
        {
            Source::Pixels(detail[i].clone())
        } else {
            file.clone()
        };
        let pin = Pin::new(
            format!("tour:{}:{i}:{}:{}", stop.id, self.motion, self.detail),
            format!("{} · {}", stop.name(), stop.labels[i]),
            Origin::Capture,
            preview,
        )
        .original(Source::File(paths[0].clone()))
        .detail(stop.reference);
        Ok(if i == 1 { pin.modern(file) } else { pin })
    }

    pub fn new(_project: &Project) -> Self {
        Self {
            index: 0,
            chapters: TOUR.iter().collect(),
            checked: false,
            guide_open: false,
            has_sound: false,
            has_motion: false,
            frames: Load::Idle,
            next: Load::Idle,
            canvas: Canvas::default(),
            detail: false,
            swap: false,
            present: false,
            running: None,
            pace: 12,
            countdown: 0,
            audio: Audition::default(),
            motion: false,
            clock: Load::Idle,
            video: Player::default(),
        }
    }

    // Web projects receive the file manifest after panel construction. Do
    // not inspect any project until its first visible poll.
    fn initialize(&mut self, project: &Project) {
        let requested = self.stop().id;
        self.chapters.retain(|stop| stop.available(project));
        self.index = self
            .chapters
            .iter()
            .position(|stop| stop.id == requested)
            .unwrap_or_default();
        self.has_sound = FILES.sound.iter().all(|name| project.has(name));
        self.has_motion =
            project.has("casts/index.json") && FILES.cast.iter().all(|name| project.has(name));
        self.checked = true;
    }

    fn stop(&self) -> &'static Stop {
        self.chapters[self.index]
    }

    fn pause(&mut self) {
        self.running = None;
        self.next = Load::Idle;
    }

    pub fn hide(&mut self) {
        self.pause();
        self.audio.stop();
        self.motion = false;
        self.video.clear();
    }

    fn jump(&mut self, index: usize) {
        self.frames = if index == self.index + 1 {
            std::mem::replace(&mut self.next, Load::Idle)
        } else {
            Load::Idle
        };
        self.hide();
        self.index = index;
        self.canvas.fit();
        self.detail = false;
        self.swap = false;
    }

    pub(crate) fn open_chapter(&mut self, chapter: &str) -> bool {
        let chapter = match chapter {
            "hd" => "mine",
            "legacy" | "play" | "revamp" | "remaster" => "packs",
            "lamps" | "palette" | "palettes" => "brightmaps",
            "sprites" => "ryu",
            "casts" | "clips" => "inferno",
            "faithful" | "icons" => "menus",
            "retail-extra" => "retail",
            "inventory" => "items",
            "fields" | "models" => "maps",
            "projects" => "portraits",
            "rework" => "dialogue",
            "audio" | "films" => "music",
            id => id,
        };
        // Numeric deep links use the published order, even when chapters are missing.
        let id = chapter
            .parse::<usize>()
            .ok()
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| TOUR.get(i))
            .map_or(chapter, |stop| stop.id);
        let Some(index) = self.chapters.iter().position(|s| s.id == id) else {
            return false;
        };
        self.jump(index);
        true
    }

    fn toggle(&mut self) {
        if self.running.is_some() {
            self.pause();
            return;
        }
        self.hide();
        if self.index + 1 == self.chapters.len() {
            self.jump(0);
        }
        self.running = Some(Instant::now());
    }

    fn advance(&mut self, now: Instant) -> bool {
        let Some(start) = self.running else {
            return false;
        };
        if now.duration_since(start) < Duration::from_secs(self.pace) {
            return false;
        }
        if self.index + 1 == self.chapters.len() {
            self.pause();
        } else {
            self.jump(self.index + 1);
            self.running = Some(now);
        }
        true
    }

    fn poll_cast(&mut self, project: &Project, tx: &mut Tx) -> bool {
        if matches!(self.clock, Load::Idle) {
            self.clock
                .start(&project.root, ["casts/index.json".into()], cast::decode);
        }
        let changed = self.clock.poll(tx);
        let Load::Ready(clock) = self.clock else {
            return changed;
        };
        if !self.video.active() {
            cast::open(&project.root, &mut self.video, clock);
        }
        tx.wake_after(Duration::from_millis(16));
        self.video.poll() || changed
    }

    pub fn poll(&mut self, project: &Project, tx: &mut Tx) -> bool {
        if !self.checked {
            self.initialize(project);
            tx.wake_after(Duration::ZERO);
            return true;
        }
        if self.chapters.is_empty() {
            return false;
        }
        if self.motion {
            return self.poll_cast(project, tx);
        }
        let stop = self.stop();
        self.frames.request(&project.root, stop);
        let loaded = self.frames.poll(tx);
        let mut changed = loaded;
        if stop.music() && self.has_sound {
            changed |= self.audio.poll(project, tx);
        }
        let Some(mut started) = self.running else {
            return changed;
        };
        if matches!(self.frames, Load::Pending(_)) {
            return changed;
        }
        // Keep only one upcoming pair warm during playback. A slow fetch never
        // shortens the time the viewer has to inspect the capture.
        if let Some(next) = self.chapters.get(self.index + 1) {
            self.next.request(&project.root, next);
            self.next.poll(tx);
        }
        let now = Instant::now();
        if loaded {
            started = now;
            self.running = Some(started);
        }
        if self.advance(now) {
            tx.wake_after(Duration::ZERO);
            return true;
        }
        let remaining = self
            .pace
            .saturating_sub(now.duration_since(started).as_secs());
        changed |= self.countdown != remaining;
        self.countdown = remaining;
        tx.wake_after(Duration::from_secs(1));
        changed
    }

    fn navigation(&self, compact: bool) -> El {
        let caption = |stop: &Stop| {
            if self.present {
                stop.title
            } else {
                stop.name()
            }
        };
        if self.chapters.len() == 1 {
            return toolbar()
                .child(
                    txt(caption(self.stop()), 15., TEXT)
                        .grow(1.)
                        .min_w(0.)
                        .truncate(),
                )
                .child(self.guide_button(compact));
        }
        let chapters = self
            .chapters
            .iter()
            .map(|stop| (stop.id.to_owned(), caption(stop).to_owned()))
            .collect();
        let chapter = select("demo.chapter", caption(self.stop()), chapters, |s, id| {
            s.navigate(&format!("demo?chapter={id}"));
        })
        .w(if compact {
            160.
        } else if self.present {
            244.
        } else {
            199.
        });
        let label = |n| format!("{n} s");
        let paces = SPEEDS
            .into_iter()
            .map(|n| (n.to_string(), label(n)))
            .collect();
        let pace = select("demo.speed", label(self.pace), paces, |s, id| {
            if let Some(pace) = SPEEDS.into_iter().find(|p| p.to_string() == id) {
                s.showcase.pace = pace;
                if s.showcase.running.is_some() {
                    s.showcase.running = Some(Instant::now());
                }
            }
        })
        .w(75.);
        let replay = self.index + 1 == self.chapters.len();
        let play = if self.running.is_some() {
            "Pause tour"
        } else if replay {
            "Replay tour"
        } else {
            "Play tour"
        };
        let mut bar = toolbar()
            .gap(if compact { 4. } else { 8. })
            .child(button(
                "demo.prev",
                if compact { "‹" } else { "‹  Back" },
                false,
                |s| {
                    let demo = &s.showcase;
                    let n = demo.chapters.len();
                    s.navigate(&format!(
                        "demo?chapter={}",
                        demo.chapters[(demo.index + n - 1) % n].id
                    ))
                },
            ))
            .child(txt(
                format!("{:02} / {}", self.index + 1, self.chapters.len()),
                12.,
                GOLD,
            ))
            .child(chapter)
            .child(button(
                "demo.next",
                if compact {
                    "›"
                } else if replay {
                    "Start over"
                } else {
                    "Next  ›"
                },
                false,
                |s| {
                    let demo = &s.showcase;
                    s.navigate(&format!(
                        "demo?chapter={}",
                        demo.chapters[(demo.index + 1) % demo.chapters.len()].id
                    ))
                },
            ));
        let mut rows = col().w_full().gap(3.);
        if compact {
            rows = rows.child(bar);
            bar = toolbar().gap(4.);
        } else if self.present {
            bar = bar.child(
                txt(self.stop().reference, 12., MUTED)
                    .min_w(0.)
                    .grow(1.)
                    .truncate(),
            );
        } else {
            bar = bar.child(spacer());
        }
        if let Some(start) = self.running
            && !matches!(self.frames, Load::Pending(_) | Load::Idle)
        {
            let time = self.pace.saturating_sub(start.elapsed().as_secs());
            bar = bar.child(txt(format!("{time} s left"), 12., MUTED));
        }
        bar = bar
            .child(primary("demo.play", play, |s| {
                s.showcase.guide_open = false;
                s.showcase.toggle()
            }))
            .child(pace);
        rows.child(bar.child(self.guide_button(compact)))
    }

    fn guide_button(&self, compact: bool) -> El {
        if compact {
            button("demo.guide", "Guide", self.guide_open, |s| {
                s.showcase.guide_open ^= true;
                if s.showcase.guide_open {
                    s.showcase.hide();
                }
            })
        } else {
            button(
                "demo.present",
                if self.present {
                    "Show guide"
                } else {
                    "Present"
                },
                self.present,
                |s| s.showcase.present ^= true,
            )
        }
    }

    fn guide(&self, project: &Project, stop: &Stop, width: f32) -> El {
        let mut guide = col()
            .key(format!("demo.notes.{}", self.index))
            .scroll(ScrollSpec::default())
            .w_full()
            .grow(1.)
            .min_h(0.)
            .gap(12.)
            .child(txt(stop.reference, 12., GOLD).wrap())
            .child(txt(stop.title, 23., TEXT).wrap())
            .child(
                txt(stop.detail, 14., TEXT)
                    .font(TextStyle::new(14., 450.).lh(21.))
                    .wrap(),
            )
            .child(el().w_full().h(1.).fill(Color::srgb(BORDER)))
            .child(txt("Try it in Studio", 16., ACCENT))
            .child(
                txt(stop.task, 14., TEXT)
                    .font(TextStyle::new(14., 450.).lh(21.))
                    .wrap(),
            );
        for (i, &(caption, action)) in stop.links.iter().enumerate() {
            if !action.available(project, stop) {
                continue;
            }
            let key = format!("demo.open.{i}");
            let open = move |s: &mut Studio| action.open(s);
            let link = if i == 0 {
                primary(key, caption, open)
            } else {
                button(key, caption, false, open)
            };
            guide = guide.child(link.w_full());
        }
        panel().w(width).h_full().padding(16.).child(guide)
    }

    fn labels(&self, stop: &Stop) -> El {
        if self.motion {
            return toolbar()
                .child(txt("Inferno  ·  Recorded cast", 14., ACCENT))
                .child(spacer())
                .child(button("demo.motion", "Still frame", true, |s| {
                    s.showcase.motion = false;
                    s.showcase.video.clear();
                }));
        }
        let mut labels = stop.labels;
        if self.swap {
            labels.swap(0, 1);
        }
        let mut row = toolbar()
            .child(
                txt(format!("A   {}", labels[0]), 13., GOLD)
                    .min_w(0.)
                    .grow(1.)
                    .truncate(),
            )
            .child(
                txt(format!("B   {}", labels[1]), 13., ACCENT)
                    .min_w(0.)
                    .grow(1.)
                    .truncate(),
            );
        row = row.child(button("demo.swap", "Swap", self.swap, |s| {
            s.showcase.pause();
            s.showcase.swap = !s.showcase.swap;
        }));
        if stop.focus.is_some() {
            row = row.child(button(
                "demo.detail",
                if self.detail { "Full frame" } else { "Detail" },
                self.detail,
                |s| {
                    s.showcase.pause();
                    s.showcase.detail = !s.showcase.detail;
                    s.showcase.canvas.fit();
                },
            ));
        }
        if self.has_motion && matches!(stop.sample, Sample::Inferno) {
            row = row.child(button("demo.motion", "Motion", false, |s| {
                let demo = &mut s.showcase;
                demo.pause();
                demo.motion = true;
            }));
        }
        row
    }

    fn stage(&self) -> El {
        let empty = col()
            .min_w(0.)
            .min_h(0.)
            .grow(1.)
            .center()
            .padding(18.)
            .gap(12.)
            .fill(Color::srgb(BG))
            .radius(6.);
        let failure = if self.motion {
            if self.video.active() {
                return self.video.view(|s| &mut s.showcase.video);
            }
            if let Load::Failed(e) = &self.clock {
                Some(e)
            } else {
                None
            }
        } else {
            match &self.frames {
                Load::Ready(frames) => {
                    let mut pair = if self.detail {
                        frames.detail.as_ref().unwrap_or(&frames.full)
                    } else {
                        &frames.full
                    }
                    .each_ref();
                    if self.swap {
                        pair.swap(0, 1);
                    }
                    return self
                        .canvas
                        .view("demo.compare", pair[0], pair[1], |s| &mut s.showcase.canvas);
                }
                Load::Failed(e) => Some(e),
                _ => None,
            }
        };
        if let Some(error) = failure {
            return empty
                .child(txt("Preview unavailable", 17., DANGER))
                .child(txt(error, 13., MUTED).wrap_anywhere())
                .child(button("demo.retry", "Retry", false, |s| {
                    if s.showcase.motion {
                        s.showcase.clock = Load::Idle;
                    } else {
                        s.showcase.frames = Load::Idle;
                    }
                }));
        }
        empty.child(txt("Loading comparison…", 15., MUTED))
    }

    pub fn view(&self, project: &Project, width: f32, height: f32) -> El {
        if !self.checked {
            return txt("Checking available comparisons…", 14., MUTED);
        }
        if self.chapters.is_empty() {
            return panel().w_full().grow(1.).padding(16.).gap(12.)
                .child(txt("No comparison pairs installed",17.,TEXT))
                .child(txt("Explore your own assets in Projects. Showcase uses matched original and processed captures when they are available.",14.,MUTED).wrap())
                .child(button("demo.projects","Open Projects",false,|s|s.switch(crate::Tab::Projects)));
        }
        let compact = width < 870.;
        let layout = col()
            .w_full()
            .h_full()
            .min_w(0.)
            .min_h(0.)
            .gap(if height < 530. { 4. } else { 8. })
            .child(self.navigation(compact));
        if compact && self.guide_open {
            return layout.child(row().w_full().min_h(0.).grow(1.).child(self.guide(
                project,
                self.stop(),
                width,
            )));
        }

        let stop = self.stop();
        let mut visual = panel()
            .grow(1.)
            .min_w(0.)
            .h_full()
            .padding(10.)
            .gap(6.)
            .child(self.labels(stop))
            .child(row().w_full().min_h(0.).grow(1.).child(self.stage()));
        if stop.music() && self.has_sound {
            visual = visual.child(self.audio.controls(width < 560.));
        } else if !compact && !self.motion && !self.present {
            visual = visual.child(
                txt(
                    "Drag the divider to compare   ·   Drag artwork to pan   ·   Scroll to zoom",
                    12.,
                    MUTED,
                )
                .truncate(),
            );
        }
        let mut body = row().w_full().grow(1.).min_h(0.).gap(10.).child(visual);
        if !compact && !self.present {
            body = body.child(self.guide(project, stop, 306.));
        }
        layout.child(body)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
