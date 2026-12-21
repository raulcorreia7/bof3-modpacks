//! Shared still comparisons, video layout and transport controls.
use super::{Info, Player, View};
use crate::{Studio, canvas::Canvas, ui::*};
use rune::{Color, El, Pixels, col, row, spacer};

type Access = fn(&mut Studio) -> &mut Player;

pub(crate) fn comparison(left: El, right: El, baseline: &str, label: &str) -> El {
    let pane = |visual: El, caption: &str| {
        col()
            .w(0.)
            .grow(1.)
            .min_w(0.)
            .h_full()
            .center()
            .gap(4.)
            .child(txt(caption, 12., MUTED))
            .child(col().grow(1.).w_full().min_h(0.).center().child(visual))
    };
    row()
        .w_full()
        .h_full()
        .gap(8.)
        .child(pane(left, baseline))
        .child(pane(right, label))
}

impl Player {
    fn labels(&self) -> [&'static str; 3] {
        if self.ticks.is_some() {
            ["Legacy 1×", "Revamp 4×", "Compare"]
        } else {
            ["A", "B", "Compare"]
        }
    }

    pub(crate) fn poll_review(&mut self, canvas: &mut Canvas) -> bool {
        let changed = self.poll();
        if self.pair().is_none() {
            canvas.stop_motion();
        }
        changed
    }

    pub(crate) fn review(
        &self,
        access: Access,
        key: &str,
        canvas: &Canvas,
        viewer: fn(&mut Studio) -> &mut Canvas,
    ) -> El {
        let Some((a, b)) = self.pair() else {
            return self.view(access);
        };
        self.with_stage(access, canvas.view(key, a, b, viewer))
    }

    pub fn view(&self, access: Access) -> El {
        let stage = col()
            .min_h(0.)
            .grow(1.)
            .w_full()
            .center()
            .radius(5.)
            .fill(Color::srgb(BG));
        let full = |p: &Pixels| picture(p).min_w(0.).min_h(0.).w_full().h_full();
        let stage = match (&self.image, &self.second) {
            (Some(a), Some(b)) => {
                let [left, right, _] = self.labels();
                stage.child(comparison(full(a), full(b), left, right))
            }
            (Some(image), _) => stage.child(full(image)),
            _ => stage.child(
                txt(
                    if self.note.is_empty() {
                        "Loading preview…"
                    } else {
                        &self.note
                    },
                    13.,
                    if self.error().is_some() {
                        DANGER
                    } else {
                        MUTED
                    },
                )
                .wrap_anywhere(),
            ),
        };
        self.with_stage(access, stage)
    }

    pub(crate) fn with_stage(&self, access: Access, stage: El) -> El {
        let mut pane = col()
            .grow(1.)
            .min_h(0.)
            .min_w(0.)
            .w_full()
            .gap(4.)
            .child(stage);
        let Some(info) = self.timeline() else {
            if self.opening.is_none() && self.view != View::Legacy && !self.note.is_empty() {
                return pane.child(button(
                    "media.legacy",
                    format!("Return to {}", self.labels()[0]),
                    false,
                    move |s| access(s).switch(View::Legacy),
                ));
            }
            return pane;
        };
        pane = pane
            .child(
                slider(
                    "media.frame",
                    self.frame as f32,
                    0.,
                    (info.frames - 1) as f32,
                    move |s, t| access(s).seek(t.round() as u32, false),
                )
                .w_full(),
            )
            .child(self.transport(access))
            .child(self.status(access, info));
        if self.image.is_some() && !self.note.is_empty() {
            pane = pane.child(txt(&self.note, 12., DANGER).truncate());
        }
        pane
    }

    fn transport(&self, access: Access) -> El {
        let mut transport = toolbar()
            .gap(5.)
            .child(primary(
                "media.play",
                if self.playing { "Pause" } else { "Play" },
                move |s| access(s).toggle(),
            ))
            .child(button("media.prev", "−1", false, move |s| {
                let p = access(s);
                p.seek(p.frame.saturating_sub(1), false)
            }))
            .child(button("media.next", "+1", false, move |s| {
                let p = access(s);
                p.seek(p.frame + 1, false)
            }))
            .child(button("media.loop", "Loop", self.repeat, move |s| {
                let p = access(s);
                p.repeat = !p.repeat
            }));
        if let Some(ticks) = self.ticks {
            transport = transport.child(button(
                "media.key",
                "Key frame",
                self.frame == ticks.key,
                move |s| {
                    access(s).seek(ticks.key, false);
                },
            ));
        }
        let rates = [0.25, 0.5, 1., 1.5, 2.]
            .into_iter()
            .map(|rate| (rate.to_string(), format!("{rate}×")))
            .collect();
        transport = transport
            .child(
                select(
                    "media.speed",
                    format!("{}×", self.speed),
                    rates,
                    move |s, rate| {
                        access(s).set_speed(rate.parse().unwrap_or(1.));
                    },
                )
                .w(72.),
            )
            .child(spacer());
        if self.opening.is_none() && self.sources.len() == 2 {
            let versions = [View::Legacy, View::Revamp, View::Pair];
            transport = transport.child(segments(
                "media.version",
                "Cast recordings",
                &self.labels(),
                versions.iter().position(|v| *v == self.view).unwrap_or(0),
                move |s, i| access(s).switch(versions[i]),
            ));
        }
        transport.scroll_x()
    }

    fn status(&self, access: Access, info: Info) -> El {
        let tick = self.ticks.map_or_else(String::new, |ticks| {
            format!(" · Tick {}", ticks.tick(self.frame))
        });
        let label = format!(
            "Frame {}/{}{tick} · {:.3}s · {:.2} fps",
            self.frame + 1,
            info.frames,
            info.seconds(self.frame),
            info.fps
        );
        #[cfg(target_arch = "wasm32")]
        let label = if self.buffering() {
            "Buffering…".into()
        } else {
            label
        };
        let mut status =
            toolbar().child(txt(label, 12., ACCENT).min_w(0.).grow(1.).truncate_fade());
        if self.has_compact {
            status = status.child(button(
                "media.format",
                if self.compact { "MP4" } else { "Lossless" },
                false,
                move |s| {
                    let p = access(s);
                    p.set_format(!p.compact);
                },
            ));
        }
        if !self.compact && self.ticks.is_some_and(|t| t.effect_frames.is_some()) {
            status = status.child(button(
                "media.full",
                "Full clip",
                self.full_recording,
                move |s| {
                    access(s).toggle_recording();
                },
            ));
        }
        if info.audio {
            status = status.child(
                self.volume
                    .controls("media", move |s, level| access(s).set_volume(level)),
            );
        } else {
            status = status.child(txt("No audio track", 12., MUTED));
        }
        status.scroll_x()
    }
}
