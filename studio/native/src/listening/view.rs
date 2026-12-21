use super::{Listening, PRESETS, RATE, Trial, method};
use crate::{Project, Studio, ui::*};
use rune::{Color, Cx, El, Phase, ScrollSpec, Shape, canvas, col, spacer};

fn shuffle() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Math::random() < 0.5
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::hash::{BuildHasher, RandomState};
        RandomState::new().hash_one("ab") & 1 == 1
    }
}

impl Listening {
    fn recording(&self, trial: &Trial) -> El {
        let caption = |r: &Trial| format!("{} · {}", r.guide().0, r.title);
        select_lazy(
            "listen.recording",
            caption(trial),
            move |s| {
                s.listening
                    .rows
                    .iter()
                    .map(|r| (r.key.clone(), caption(r)))
                    .collect()
            },
            |s, key| {
                let l = &mut s.listening;
                if let Some(i) = l.rows.iter().position(|t| t.key == key) {
                    l.select(i, l.ids().map(String::from));
                }
            },
        )
        .grow(1.)
    }

    fn presets(&self, trial: &Trial) -> El {
        let caption = PRESETS
            .iter()
            .find(|p| p.1 == self.ids())
            .map_or("Custom pair", |p| p.0);
        let options = PRESETS
            .iter()
            .filter(|(_, pair)| pair.iter().all(|&id| trial.variants.contains_key(id)))
            .map(|(name, _)| (name.to_string(), name.to_string()))
            .collect();
        select("listen.preset", caption, options, |s, name| {
            let l = &mut s.listening;
            if let Some((_, ids)) = PRESETS.iter().find(|p| p.0 == name) {
                l.select(l.selected, ids.map(String::from));
            }
        })
    }

    fn waveform(&self, trial: &Trial, i: usize) -> El {
        let values = self
            .ids()
            .map(|id| &trial.variants[if self.blind { "source" } else { id }].wave);
        let ceiling = values
            .iter()
            .flat_map(|v| v.iter())
            .max()
            .copied()
            .unwrap_or(1)
            .max(1);
        let wave = values[i];
        let width = self.chart_width.max(1.);
        let height = 62.;
        let stride = wave.len().div_ceil(((width / 3.) as usize).max(1));
        let step = width / wave.len().div_ceil(stride) as f32;
        let mut shape = Shape::new();
        let cursor = width * self.frame() as f32 / trial.frames as f32;
        for bar in 1..16 {
            shape = shape.rect(
                [bar as f32 * width / 16., 0., 1., height],
                Color::srgb(RAISED),
            );
        }
        let color = Color::srgb([ACCENT, GOLD][i]);
        for (n, chunk) in wave.chunks(stride).enumerate() {
            let amplitude = f32::from(*chunk.iter().max().unwrap_or(&0)) / f32::from(ceiling);
            let h = ((height - 4.) * amplitude).max(1.);
            let x = n as f32 * step;
            shape = shape.rect(
                [x, (height - h) * 0.5, (step - 1.).max(1.), h],
                if x < cursor { color.alpha(0.5) } else { color },
            );
        }
        shape = shape.rect([cursor.min(width - 2.), 0., 2., height], Color::srgb(TEXT));
        canvas(shape)
            .key(format!("listen.wave.{i}"))
            .w_full()
            .h(height)
            .fill(Color::srgb(BG))
            .on_layout_tx(|s: &mut Studio, [_, _, w, _], _| s.listening.chart_width = w)
            .on_drag(|s: &mut Studio, d, _| {
                let l = &mut s.listening;
                if matches!(d.phase, Phase::Down) {
                    let playing = l.playing;
                    l.hide();
                    l.resume_drag = playing;
                }
                let frames = l.rows[l.selected].frames;
                l.start_frame =
                    ((d.x / d.w.max(1.)).clamp(0., 1.) * frames as f32).round() as usize;
                if matches!(d.phase, Phase::Up) && std::mem::take(&mut l.resume_drag) {
                    l.play();
                }
            })
    }

    fn channel(&self, trial: &Trial, i: usize) -> El {
        let id = self.ids()[i];
        let (label, detail) = method(id);
        let letter = ["A", "B"][i];
        let active = self.active == i;
        let mut header = toolbar().child(button(
            format!("listen.side.{letter}"),
            format!("Hear {letter}"),
            active,
            move |s| {
                let l = &mut s.listening;
                l.reposition(i, l.rate, false);
            },
        ));
        if self.blind {
            header =
                header.child(txt("Original waveform · identities hidden", 12., MUTED).truncate());
        } else {
            let options = trial
                .variants
                .keys()
                .map(|id| (id.clone(), method(id).0))
                .collect();
            header = header.child(
                select(
                    format!("listen.method.{letter}"),
                    label,
                    options,
                    move |s, id| {
                        let l = &mut s.listening;
                        let mut ids = l.ids().map(String::from);
                        ids[i] = id;
                        l.select(l.selected, ids);
                    },
                )
                .grow(1.),
            );
            if self.pair[i].clip.is_some() {
                let action = if cfg!(target_arch = "wasm32") {
                    "FLAC ↓"
                } else {
                    "Open FLAC"
                };
                header = header.child(button(
                    format!("listen.flac.{letter}"),
                    action,
                    false,
                    move |s| s.listening.save(i),
                ));
            }
        }
        let mut card = panel()
            .w_full()
            .padding(10.)
            .gap(5.)
            .border(
                1.,
                Color::srgb(if active { [ACCENT, GOLD][i] } else { BORDER }),
            )
            .child(header)
            .child(self.waveform(trial, i));
        if !self.blind {
            let m = &trial.variants[id];
            let sdr = if id == "source" {
                "Reference".into()
            } else {
                format!("SI-SDR {:.2} dB", m.sdr)
            };
            card = card.child(txt(detail, 12., TEXT).wrap()).child(
                txt(
                    format!(
                        "{sdr}    RMS {:.2} dBFS    Peak {:.2} dBFS    9–15 kHz share {:.2} dB",
                        m.rms, m.peak, m.high
                    ),
                    12.,
                    MUTED,
                )
                .wrap(),
            );
        }
        card
    }

    fn transport(&self, compact: bool) -> El {
        let mut controls = toolbar();
        if self.ready() {
            controls = controls.child(primary(
                "listen.play",
                if self.playing { "Pause" } else { "Play" },
                |s| s.listening.toggle(),
            ));
        } else {
            controls = controls.child(txt("Loading pair…", 13., MUTED));
        }
        controls = controls
            .child(button("listen.start", "Start", false, |s| {
                let l = &mut s.listening;
                l.reposition(l.active, l.rate, true);
            }))
            .child(button("listen.loop", "Loop", self.looping, |s| {
                s.listening.looping = !s.listening.looping
            }))
            .child(select(
                "listen.speed",
                format!("{}×", self.rate as f32 / RATE as f32),
                [24000, 36000, 48000, 60000]
                    .map(|r| (r.to_string(), format!("{}×", r as f32 / RATE as f32)))
                    .to_vec(),
                |s, value| {
                    let l = &mut s.listening;
                    if let Ok(rate) = value.parse() {
                        l.reposition(l.active, rate, false);
                    }
                },
            ));
        let volume = self.volume.controls("listen", |s, value| {
            let l = &mut s.listening;
            l.volume.set_level(value);
            l.player.set_volume(value);
        });
        let trial = &self.rows[self.selected];
        let time = txt(
            format!(
                "{:.2} / {:.2} s",
                self.frame() as f64 / f64::from(RATE),
                trial.duration()
            ),
            13.,
            ACCENT,
        );
        if compact {
            col()
                .w_full()
                .gap(4.)
                .child(controls)
                .child(toolbar().child(time).child(spacer()).child(volume))
        } else {
            controls.child(time).child(spacer()).child(volume)
        }
    }

    fn notice(&self) -> El {
        toolbar()
            .child(txt(&self.error, 12., DANGER).min_w(0.).grow(1.).truncate())
            .child(button("listen.retry", "Retry", false, |s| {
                s.listening.retry()
            }))
    }

    pub fn view(&self, cx: &mut Cx<Studio>, _: &Project) -> El {
        let Some(trial) = self.rows.get(self.selected) else {
            return if self.error.is_empty() {
                txt("Reading listening trials…", 14., MUTED)
            } else {
                self.notice()
            };
        };
        let width = cx
            .layout_size("workspace-x")
            .map(|[width, _]| width.max(360.));
        let compact = width.unwrap_or(self.chart_width) < 610.;
        let mut body = col()
            .key("listen.room")
            .grow(1.)
            .min_h(0.)
            .min_w(0.)
            .w_full()
            .gap(9.)
            .scroll(ScrollSpec::default());
        if let Some(width) = width {
            body = body.max_w(width);
        }
        let meta = format!(
            "{} excerpts  ·  {} treatments  ·  {} Hz {} → 48 kHz FLAC",
            self.rows.len(),
            trial.variants.len(),
            trial.rate,
            if trial.channels == 1 {
                "mono"
            } else {
                "stereo"
            }
        );
        let mut header = toolbar().child(txt(
            if self.blind {
                "Blind comparison"
            } else {
                "Listening room"
            },
            18.,
            TEXT,
        ));
        if !compact {
            header = header.child(spacer()).child(txt(meta, 12., MUTED));
        }
        body = body.child(header);
        let mut picker = toolbar().child(self.recording(trial));
        if self.blind {
            picker = picker.child(button("listen.reveal", "Reveal", true, |s| {
                s.listening.reveal("Revealed.")
            }));
            let mut votes = toolbar();
            for (key, label, vote) in [
                ("a", "Prefer A", "You chose A."),
                ("b", "Prefer B", "You chose B."),
                ("same", "No preference", "No preference."),
            ] {
                votes = votes.child(button(
                    format!("listen.vote.{key}"),
                    label,
                    false,
                    move |s| s.listening.reveal(vote),
                ));
            }
            body = body.child(picker).child(votes).child(
                txt(
                    "The order is randomized. Choose a preference to reveal both treatments.",
                    13.,
                    MUTED,
                )
                .wrap(),
            );
        } else {
            let options = if compact {
                body = body.child(picker);
                toolbar()
            } else {
                picker
            };
            let mut options = options
                .child(self.presets(trial).w(if compact { 132. } else { 170. }))
                .child(button("listen.swap", "Swap", false, |s| {
                    let l = &mut s.listening;
                    l.pair.swap(0, 1);
                    l.active = 1 - l.active;
                    l.vote.clear();
                }));
            if self.ready() && self.ids()[0] != self.ids()[1] {
                options = options.child(button("listen.blind", "Blind A/B", false, |s| {
                    s.listening.begin_blind(shuffle())
                }));
            }
            body = body.child(options);
            if !self.vote.is_empty() {
                body = body.child(txt(&self.vote, 13., GOLD).wrap());
            }
            body = body.child(txt(trial.guide().1, 13., MUTED).wrap());
        }
        if !self.error.is_empty() {
            body = body.child(self.notice());
        }
        body.child(self.transport(compact))
            .child(self.channel(trial,0)).child(self.channel(trial,1))
            .child(txt("Click or drag either waveform to seek. Switching keeps the same frame. Playback speed also changes pitch.",12.,MUTED).wrap())
            .child(txt("Levels are matched by RMS. Higher SI-SDR means closer to the original waveform. It does not measure preference.",12.,MUTED).wrap())
    }
}
