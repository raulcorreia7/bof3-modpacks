use super::{Cue, Edit, Import, Music, Output, Page, Request, Session, midi::Note, render::VOICES};
use crate::{Project, Studio, ui::*};
use rune::{Color, Cx, El, ScrollSpec, Tx, col, row, spacer};

pub(super) const CUES_PER_PAGE: usize = 14;
const GROUPS: [&str; 6] = [
    "All sequences",
    "Reference tracks",
    "BGM",
    "BATTLE",
    "BOSS",
    "ETC",
];
const GRID: [(u16, &str); 5] = [
    (1, "Quarter"),
    (2, "Eighth"),
    (3, "Eighth triplet"),
    (4, "Sixteenth"),
    (8, "32nd"),
];

fn pitch(key: u8) -> String {
    let names = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        names[usize::from(key % 12)],
        i16::from(key / 12) - 1
    )
}

fn note_title(note: &Note) -> String {
    format!("{} · tick {}", pitch(note.values.key), note.values.tick)
}

fn session_picker(
    key: &str,
    caption: String,
    options: impl Fn(&Session) -> Vec<(String, String)> + 'static,
    pick: impl Fn(&mut Studio, String) + 'static,
) -> El {
    select_lazy(
        key,
        caption,
        move |s| s.music.session.as_deref().map(&options).unwrap_or_default(),
        pick,
    )
}

fn import(key: &str, label: &str, kind: Import) -> El {
    button(key, label, false, move |s| {
        s.music.request(Request::Import(kind))
    })
}

fn choice(
    key: &str,
    names: &[&str],
    index: usize,
    set: impl Fn(&mut Music, usize) + 'static,
) -> El {
    let options = names
        .iter()
        .enumerate()
        .map(|(i, label)| (i.to_string(), label.to_string()))
        .collect();
    select(key, names[index], options, move |s, id| {
        if let Ok(i) = id.parse() {
            set(&mut s.music, i);
        }
    })
}

fn command(key: &str, text: String) -> El {
    row()
        .items_center()
        .gap(8.)
        .w_full()
        .child(txt(&text, 12., ACCENT).grow(1.).min_w(0.).wrap())
        .child(
            control(key, "Copy command", false)
                .child(txt("Copy", 13., TEXT))
                .on_press(move |_: &mut Studio, tx: &mut Tx| tx.copy(text.clone())),
        )
}

impl Music {
    pub(super) fn filter(&mut self) {
        let q = self.query.to_lowercase();
        self.playlist = self
            .catalog
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                let group = match self.filter {
                    0 => true,
                    1 => c.id == c.reference,
                    _ => c.source.split('/').nth(1) == Some(GROUPS[self.filter]),
                };
                group
                    && (q.is_empty()
                        || [&c.title, &c.id, &c.source, &c.bank, &c.detail]
                            .iter()
                            .any(|v| v.to_lowercase().contains(&q)))
            })
            .map(|(i, _)| i)
            .collect();
        self.list_page = 0;
    }

    fn group(&self) -> El {
        choice("music.group", &GROUPS, self.filter, |m, i| {
            m.filter = i;
            m.filter();
        })
    }

    fn library(&self) -> El {
        let mut list = col()
            .key(format!("music.cues.{}", self.list_page))
            .grow(1.)
            .min_h(0.)
            .w_full()
            .gap(3.)
            .scroll(ScrollSpec::default());
        for &i in self
            .playlist
            .iter()
            .skip(self.list_page * CUES_PER_PAGE)
            .take(CUES_PER_PAGE)
        {
            let cue = &self.catalog[i];
            let active = self.active == i;
            let subtitle = if cue.reference == cue.id {
                cue.short().to_owned()
            } else {
                format!("{} · alias", cue.short())
            };
            list = list.child(
                col()
                    .key(format!("music.cue.{i}"))
                    .w_full()
                    .h(42.)
                    .px(8.)
                    .py(5.)
                    .radius(5.)
                    .fill(Color::srgb(if active { crate::ui::TINT } else { PANEL }))
                    .hover(Color::srgb(RAISED))
                    .role("button")
                    .label(&cue.title)
                    .focusable(true)
                    .on_press(move |s: &mut Studio| s.music.request(Request::Cue(i)))
                    .child(txt(&cue.title, 13., if active { ACCENT } else { TEXT }).truncate())
                    .child(txt(subtitle, 11., MUTED).truncate()),
            );
        }
        let pages = self.playlist.len().div_ceil(CUES_PER_PAGE).max(1);
        panel()
            .w(232.)
            .h_full()
            .gap(6.)
            .padding(10.)
            .child(
                toolbar()
                    .child(txt("Music cues", 16., TEXT))
                    .child(spacer())
                    .child(txt(
                        format!("{} / {}", self.playlist.len(), self.catalog.len()),
                        12.,
                        ACCENT,
                    )),
            )
            .child(
                search(
                    "music.query",
                    &self.query,
                    "Title, archive or sound ID",
                    |s, q| {
                        s.music.query = q;
                        s.music.filter();
                    },
                )
                .w_full(),
            )
            .child(self.group().w_full())
            .child(list)
            .child(
                toolbar()
                    .child(button("music.prev", "Back", false, |s| {
                        s.music.list_page = s.music.list_page.saturating_sub(1)
                    }))
                    .child(spacer())
                    .child(txt(format!("{} / {pages}", self.list_page + 1), 12., MUTED))
                    .child(spacer())
                    .child(button("music.next", "Next", false, move |s| {
                        s.music.list_page = (s.music.list_page + 1).min(pages - 1)
                    })),
            )
    }

    fn related(&self) -> impl Iterator<Item = usize> {
        let current = self.catalog.get(self.active);
        self.catalog
            .iter()
            .enumerate()
            .filter_map(move |(i, other)| {
                let cue = current?;
                (i != self.active
                    && (cue.source == other.source || cue.reference == other.reference))
                    .then_some(i)
            })
    }

    fn cue_options(&self, ids: impl Iterator<Item = usize>) -> Vec<(String, String)> {
        ids.map(|i| {
            let cue = &self.catalog[i];
            (i.to_string(), format!("{} · {}", cue.short(), cue.title))
        })
        .collect()
    }

    fn cue_picker(key: &str, caption: &str, options: fn(&Music) -> Vec<(String, String)>) -> El {
        select_lazy(
            key,
            caption,
            move |s| options(&s.music),
            |s, id| {
                if let Ok(i) = id.parse() {
                    s.music.request(Request::Cue(i));
                }
            },
        )
        .grow(1.)
    }

    fn transport(&self, doc: &Session) -> El {
        let speed = f64::from(doc.score.speed) / 100.;
        let time = |t: f64| {
            let seconds = (t / speed).floor() as u64;
            format!("{}:{:02}", seconds / 60, seconds % 60)
        };
        let playing = self.scrubbed.is_some() || self.tracking && self.player.playing();
        toolbar()
            .child(primary(
                "music.play",
                if self.waiting {
                    "Cancel"
                } else if playing {
                    "Pause"
                } else {
                    "Play"
                },
                |s| s.music.toggle(),
            ))
            .child(button("music.stop", "Stop", false, |s| {
                s.music.stop();
                s.music.cursor = 0.;
            }))
            .child(button("music.loop", "Loop", self.repeat, |s| {
                s.music.repeat = !s.music.repeat
            }))
            .child(txt(
                format!("{} / {}", time(self.cursor), time(doc.score.duration)),
                13.,
                ACCENT,
            ))
            .child(spacer())
            .child(self.volume.controls("music", |s, value| {
                s.music.volume.set_level(value);
                s.music.player.set_volume(value);
            }))
    }

    fn sound(&self, doc: &Session) -> El {
        toolbar()
            .child(txt("Voice", 12., MUTED))
            .child(
                choice("music.voice", &VOICES, self.voice, |m, i| {
                    m.voice = i;
                    if let Some(doc) = &mut m.session {
                        doc.preview = None;
                    }
                    m.seek(m.cursor);
                })
                .w(132.),
            )
            .child(txt("Tempo", 12., MUTED))
            .child(
                slider(
                    "music.tempo",
                    f32::from(doc.score.speed),
                    25.,
                    250.,
                    |s, value| {
                        let m = &mut s.music;
                        m.stop();
                        if let Some(doc) = &mut m.session {
                            doc.score.speed = value.round() as u16;
                            doc.refresh();
                        }
                    },
                )
                .grow(1.),
            )
            .child(
                txt(
                    format!("{}% · {:.1} BPM", doc.score.speed, doc.score.tempo()),
                    12.,
                    TEXT,
                )
                .w(116.),
            )
            .child(button("music.zoom", "Zoom 10 s", self.zoom, |s| {
                s.music.zoom = !s.music.zoom
            }))
    }

    fn channel_row(doc: &Session) -> El {
        let note = &doc.score.notes[doc.selected];
        let channel = doc.score.channels[note.channel];
        let caption = |i: usize, count: usize| format!("Ch {} · {count} notes", i + 1);
        let patch = |p| format!("Program {p}");
        toolbar()
            .child(
                session_picker(
                    "music.channel",
                    caption(note.channel, doc.score.note_counts[note.channel]),
                    move |doc| {
                        doc.score
                            .note_counts
                            .iter()
                            .enumerate()
                            .filter(|(_, count)| **count != 0)
                            .map(|(i, &count)| (i.to_string(), caption(i, count)))
                            .collect()
                    },
                    |s, id| {
                        if let Ok(ch) = id.parse::<usize>()
                            && let Some(doc) = &s.music.session
                            && let Some(i) = doc.score.notes.iter().position(|n| n.channel == ch)
                        {
                            s.music.select(i, false);
                        }
                    },
                )
                .grow(1.),
            )
            .child(
                session_picker(
                    "music.patch",
                    channel
                        .program
                        .map_or_else(|| format!("As written · {}", note.program), patch),
                    move |doc| {
                        std::iter::once(("".into(), "As written".into()))
                            .chain(doc.bank.presets.keys().map(|&p| (p.to_string(), patch(p))))
                            .collect()
                    },
                    |s, id| {
                        s.music.channel(|c| c.program = id.parse().ok());
                    },
                )
                .grow(1.),
            )
            .child(button("music.channel.mute", "Mute", channel.mute, |s| {
                s.music.channel(|c| c.mute = !c.mute)
            }))
            .child(button("music.channel.solo", "Solo", channel.solo, |s| {
                s.music.channel(|c| c.solo = !c.solo)
            }))
            .child(
                session_picker(
                    "music.note",
                    note_title(note),
                    |doc| {
                        let channel = doc.score.notes[doc.selected].channel;
                        doc.score
                            .notes
                            .iter()
                            .enumerate()
                            .filter(|(_, n)| n.channel == channel)
                            .map(|(i, n)| (i.to_string(), note_title(n)))
                            .collect()
                    },
                    |s, id| {
                        if let Ok(i) = id.parse() {
                            s.music.select(i, true);
                        }
                    },
                )
                .grow(1.),
            )
    }

    fn fields(doc: &Session) -> El {
        let mut fields = row().w_full().items_end().gap(8.);
        let pitch = doc.fields[0]
            .parse::<u8>()
            .ok()
            .filter(|k| *k < 128)
            .map(pitch)
            .unwrap_or_default();
        let labels = [
            format!("Key · {pitch}"),
            "Velocity".into(),
            "Start tick".into(),
            "Length in ticks".into(),
        ];
        for (i, label) in labels.into_iter().enumerate() {
            fields = fields.child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .gap(3.)
                    .child(txt(&label, 12., MUTED).truncate())
                    .child(
                        search(
                            format!("music.field.{i}"),
                            &doc.fields[i],
                            &label,
                            move |s, value| {
                                if let Some(doc) = &mut s.music.session {
                                    doc.fields[i] = value;
                                }
                            },
                        )
                        .w_full()
                        .on_submit(|s: &mut Studio, _| s.music.edit(Edit::Apply)),
                    ),
            );
        }
        fields.child(primary("music.apply", "Apply note", |s| {
            s.music.edit(Edit::Apply)
        }))
    }

    fn notes(&self, doc: &Session) -> El {
        let step = GRID.iter().find(|(d, _)| *d == self.division).unwrap().1;
        let mut actions = toolbar()
            .child(
                select(
                    "music.grid",
                    step,
                    GRID.iter()
                        .map(|(n, label)| (n.to_string(), label.to_string()))
                        .collect(),
                    |s, id| {
                        if let Ok(n) = id.parse() {
                            s.music.division = n;
                        }
                    },
                )
                .w(130.),
            )
            .child(button("music.cursor", "At playhead", false, |s| {
                s.music.at_cursor()
            }))
            .child(button("music.insert", "Insert note", false, |s| {
                s.music.edit(Edit::Insert)
            }))
            .child(button("music.delete", "Delete note", false, |s| {
                s.music.edit(Edit::Delete)
            }))
            .child(spacer());
        for (label, redo, stack) in [("Undo", false, &doc.undo), ("Redo", true, &doc.redo)] {
            actions = actions.child(if stack.is_empty() {
                col().size(56., 30.).center().child(txt(label, 13., MUTED))
            } else {
                button(format!("music.{label}"), label, false, move |s| {
                    s.music.history(redo)
                })
                .w(56.)
            });
        }
        col()
            .gap(7.)
            .w_full()
            .child(Self::channel_row(doc))
            .child(Self::fields(doc))
            .child(actions)
            .child(
                toolbar()
                    .child(
                        txt(
                            format!(
                                "{} · {} notes · {} PPQN",
                                doc.local_midi.as_deref().unwrap_or("Native MIDI"),
                                doc.score.notes.len(),
                                doc.score.ppqn
                            ),
                            12.,
                            MUTED,
                        )
                        .min_w(0.)
                        .grow(1.)
                        .truncate(),
                    )
                    .child(import("music.import.midi", "Import MIDI", Import::Midi))
                    .child(button(
                        "music.save.midi",
                        "Export MIDI",
                        doc.changed_midi,
                        |s| s.music.export(Output::Midi),
                    )),
            )
    }

    fn instruments(&self, cue: &Cue, doc: &Session) -> El {
        let n = &doc.score.notes[doc.selected];
        let program = doc.score.channels[n.channel].program.unwrap_or(n.program);
        let zones = doc
            .bank
            .presets
            .get(&program)
            .into_iter()
            .flatten()
            .filter(|z| (z.lo..=z.hi).contains(&n.values.key))
            .map(|z| doc.bank.samples[z.sample].name.as_str())
            .collect::<Vec<_>>();
        let names = if zones.is_empty() {
            "No mapped sample".into()
        } else {
            zones.join(" + ")
        };
        let sample = &doc.bank.samples[doc.sample];
        let caption = |doc: &Session, i: usize| format!("{} · {}", i + 1, doc.bank.samples[i].name);
        let mut actions = toolbar()
            .child(
                session_picker(
                    "music.sample",
                    caption(doc, doc.sample),
                    move |doc| {
                        (0..doc.bank.samples.len())
                            .map(|i| (i.to_string(), caption(doc, i)))
                            .collect()
                    },
                    |s, id| {
                        s.music.stop();
                        if let Some(doc) = &mut s.music.session
                            && let Ok(i) = id.parse()
                            && i < doc.bank.samples.len()
                        {
                            doc.sample = i;
                        }
                    },
                )
                .grow(1.),
            )
            .child(button("music.listen", "Listen", false, |s| {
                s.music.audition()
            }))
            .child(import("music.import.wav", "Replace WAV", Import::Sample))
            .child(button("music.save.wav", "Export WAV", false, |s| {
                s.music.export(Output::Sample)
            }));
        if doc.local_bank.is_none() && doc.sample_id().is_ok() {
            actions = actions.child(button("music.sample.audio", "Audio", false, |s| {
                Self::reference(s, true)
            }));
        }
        let repeat = sample
            .repeat
            .as_ref()
            .map_or_else(String::new, |r| format!(" · loop {}–{}", r.start, r.end));
        col()
            .gap(6.)
            .w_full()
            .child(
                toolbar()
                    .child(
                        txt(
                            format!(
                                "{} · {} programs · {} samples",
                                doc.local_bank.as_deref().unwrap_or(&cue.bank),
                                doc.bank.presets.len(),
                                doc.bank.samples.len()
                            ),
                            13.,
                            TEXT,
                        )
                        .grow(1.)
                        .min_w(0.)
                        .truncate(),
                    )
                    .child(import("music.import.sf2", "Import SF2", Import::Bank))
                    .child(button(
                        "music.save.sf2",
                        "Export SF2",
                        doc.changed_bank,
                        |s| s.music.export(Output::Bank),
                    )),
            )
            .child(
                txt(
                    format!(
                        "Channel {} · {} → Program {program} → {names}",
                        n.channel + 1,
                        pitch(n.values.key)
                    ),
                    12.,
                    ACCENT,
                )
                .truncate(),
            )
            .child(actions)
            .child(self.wave(&sample.data))
            .child(
                txt(
                    format!(
                        "Mono PCM16 · {} Hz · {} frames · root {}{repeat}",
                        sample.rate,
                        sample.data.len(),
                        pitch(sample.root)
                    ),
                    12.,
                    MUTED,
                )
                .wrap(),
            )
    }

    fn mix(&self, doc: &Session) -> El {
        let mut body = col().w_full().gap(7.).child(
            toolbar()
                .child(txt("Backing track", 15., TEXT))
                .child(spacer())
                .child(import("music.backing", "Add audio", Import::Backing)),
        );
        if let Some(track) = &doc.backing {
            body = body
                .child(
                    txt(
                        format!(
                            "{} · {} Hz · {} ch · {:.2} s",
                            track.name,
                            track.samples.rate,
                            track.samples.channels,
                            track.samples.duration()
                        ),
                        12.,
                        ACCENT,
                    )
                    .truncate(),
                )
                .child(
                    toolbar()
                        .child(txt("Mix", 13., MUTED))
                        .child(
                            slider("music.mix", track.mix.into(), 0., 100., |s, v| {
                                s.music.stop();
                                if let Some(doc) = &mut s.music.session
                                    && let Some(track) = &mut doc.backing
                                {
                                    doc.preview = None;
                                    track.mix = v.round() as u8;
                                }
                            })
                            .grow(1.),
                        )
                        .child(txt(format!("{}%", track.mix), 13., TEXT).w(42.))
                        .child(button("music.remove", "Remove", false, |s| {
                            s.music.stop();
                            if let Some(doc) = &mut s.music.session {
                                doc.preview = None;
                                doc.backing = None;
                            }
                            s.music.status = "Backing track removed.".into();
                        })),
                );
        } else {
            body = body.child(txt("Add a local WAV, FLAC or AIFF to rehearse alongside the cue. Playback follows the score tempo.", 13., MUTED).wrap());
        }
        body.child(toolbar()
                .child(button("music.continuous", "Play next cue", self.continuous, |s| s.music.continuous = !s.music.continuous))
                .child(spacer())
                .child(primary("music.save.mix", "Export mix WAV", |s| s.music.export(Output::Mix))))
            .child(txt("Stereo PCM16 at 32 kHz. The mix includes audible channels and backing audio at the chosen tempo. Playback volume is separate.", 12., MUTED).wrap())
    }

    fn archive(&self, cue: &Cue, doc: &Session) -> El {
        let mut actions = toolbar()
            .child(button("music.source.mid", "Source MIDI", false, |s| {
                s.music.export(Output::SourceMidi)
            }))
            .child(button("music.source.sf", "Source SF2", false, |s| {
                s.music.export(Output::SourceBank)
            }));
        if cue.id != cue.reference
            && let Some(i) = self.catalog.iter().position(|c| c.id == cue.reference)
        {
            actions = actions.child(button(
                "music.canonical",
                self.catalog[i].short(),
                false,
                move |s| s.music.request(Request::Cue(i)),
            ));
        }
        if self.related().next().is_some() {
            actions = actions.child(Self::cue_picker("music.related", "Related cues", |m| {
                m.cue_options(m.related())
            }));
        }
        let stem = cue.short().replace('#', "-");
        let mut body = col().gap(7.).w_full()
            .child(txt(format!("{} · SEP {}.seq · slot {} · offset {} · {} bytes · selector {} → {}.vh + {}.vb", cue.source, cue.entry, cue.slot, cue.offset, cue.length, cue.selector, cue.header, cue.body), 12., TEXT).wrap())
            .child(txt(&cue.detail, 12., MUTED).wrap())
            .child(actions)
            .child(txt("Enhanced accepts the original sequence with only its starting tempo changed (40–240 BPM), or a matching bank sample. Other edits are for rehearsal.", 12., MUTED).wrap())
            .child(command("music.command.tempo", format!(r#"python -m studio music "$ROOT" score.pk4 --score '{}' --midi {stem}-edit.mid"#, cue.id)));
        if doc.local_bank.is_none()
            && let Ok(id) = doc.sample_id()
        {
            body = body.child(command("music.command.sample", format!(r#"python -m studio banks "$ROOT" {}-vag{id:03}.wav cooked --sample-id 'audio:bank:{}#{id}'"#, cue.bank, cue.bank)));
        }
        body
    }

    fn editor(&self, cue: &Cue, doc: &Session, height: f32) -> El {
        let mut tabs = toolbar();
        for (page, label) in [
            (Page::Notes, "Notes"),
            (Page::Bank, "Bank"),
            (Page::Mix, "Mix"),
            (Page::Archive, "Source"),
        ] {
            tabs = tabs.child(button(
                format!("music.tab.{label}"),
                label,
                self.page == page,
                move |s| s.music.page = page,
            ));
        }
        let pane = match self.page {
            Page::Notes => self.notes(doc),
            Page::Bank => self.instruments(cue, doc),
            Page::Mix => self.mix(doc),
            Page::Archive => self.archive(cue, doc),
        };
        let alias = if cue.id != cue.reference {
            " · alias"
        } else {
            ""
        };
        col()
            .w_full()
            .gap(6.)
            .child(
                toolbar()
                    .child(txt(&cue.title, 20., TEXT).grow(1.).min_w(0.).truncate())
                    .child(txt(format!("{}{alias}", cue.short()), 12., MUTED))
                    .child(button("music.reference", "Reference audio", false, |s| {
                        Self::reference(s, false)
                    }))
                    .child(button("music.reset", "Reset cue", false, |s| {
                        s.music.request(Request::Cue(s.music.active))
                    })),
            )
            .child(self.transport(doc))
            .child(self.sound(doc))
            .child(self.roll(doc, height))
            .child(
                slider(
                    "music.seek",
                    self.cursor as f32,
                    0.,
                    doc.score.duration as f32,
                    |s, v| s.music.scrub(f64::from(v)),
                )
                .w_full(),
            )
            .child(tabs)
            .child(pane)
            .child(txt(&self.status, 12., GOLD).min_h(18.).w_full().wrap())
    }

    pub fn view(&self, cx: &mut Cx<Studio>, _: &Project) -> El {
        let compact = cx.window_width() < 1080.;
        let chart_height =
            (cx.window_height() - if compact { 600. } else { 560. }).clamp(150., 380.);
        let mut body = panel().grow(1.).min_w(0.).h_full().padding(12.).gap(7.);
        if compact && !self.catalog.is_empty() {
            body = body.child(
                toolbar()
                    .child(self.group())
                    .child(Self::cue_picker("music.cues", "Choose a cue", |m| {
                        m.cue_options(m.playlist.iter().copied())
                    }))
                    .child(
                        search(
                            "music.query",
                            &self.query,
                            "Title, archive or sound ID",
                            |s, q| {
                                s.music.query = q;
                                s.music.filter();
                            },
                        )
                        .grow(1.),
                    ),
            );
        }
        if let Some(req) = self.confirm {
            body = body.child(
                toolbar()
                    .child(txt("Discard unsaved edits?", 14., GOLD).grow(1.))
                    .child(button("music.cancel", "Keep editing", true, |s| {
                        s.music.confirm = None
                    }))
                    .child(button("music.discard", "Discard", false, move |s| {
                        s.music.load(req)
                    })),
            );
        } else if let Some(doc) = &self.session
            && self.pending.is_none()
        {
            body = body.child(
                col()
                    .key("music.editor")
                    .grow(1.)
                    .min_h(0.)
                    .w_full()
                    .scroll(ScrollSpec::default())
                    .child(self.editor(&self.catalog[self.active], doc, chart_height)),
            );
        } else {
            body = body.center().child(txt(&self.status, 14., MUTED).wrap());
            if self.pending.is_none() {
                body = body.child(button("music.retry", "Retry", false, |s| {
                    s.music.requested = false;
                    s.music.status = "Opening music catalog…".into();
                }));
            }
        }
        let mut root = row().grow(1.).min_w(0.).min_h(0.).h_full().gap(12.);
        if !compact {
            root = root.child(self.library());
        } else if let Some([width, _]) = cx.layout_size("workspace-x") {
            root = root.max_w(width.max(650.));
        }
        root.child(body)
    }
}
