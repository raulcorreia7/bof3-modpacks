//! Indexed BGR555 / STP palette workspace.
mod catalog;
mod codec;
#[path = "palettes/document.rs"]
mod document;
#[path = "palettes/files.rs"]
mod files;

use crate::{Project, Studio, storage::Load, ui::*};
use document::{Document, from_hex, hex};
use files::{FORMATS, Request};
use rune::{Color, Cursor, Cx, El, Tx, col, el, row, spacer};
use std::{collections::BTreeSet, time::Duration};

enum Target {
    Palette,
    Sample(usize),
    Bank(usize, u8),
    Slot(Option<usize>, Option<u8>, Option<usize>),
}

struct Selection {
    row: usize,
    target: Target,
    pending: Load<Vec<u8>>,
}

pub struct Palettes {
    selection: Option<Selection>,
    catalog: std::path::PathBuf,
    doc: Option<Document>,
    requested: Option<(String, Target)>,
    initial: bool,
    loading: Option<files::Task<Document>>,
    task: Option<files::Task<files::ResultFile>>,
    note: String,
    format: usize,
    edition: String,
}

fn update(s: &mut Studio, f: impl FnOnce(&mut Document)) {
    let editor = &mut s.palettes;
    if let Some(d) = editor.doc.as_mut() {
        f(d);
    }
}

impl Palettes {
    pub(crate) fn pin(&self, side: crate::compare::Side) -> Result<crate::compare::Pin, String> {
        use crate::compare::{Origin, Pin, Side, Source};

        let doc = self.doc.as_ref().ok_or("Choose a palette.")?;
        let source = doc.source();
        let palette = codec::Palette::from(source);
        let (words, role) = if side == Side::A {
            (&source.words, "Original")
        } else {
            (&doc.history().words, "Working")
        };
        let raw = palette.encode(words, "clut")?;
        let stamp = crate::compare::adapters::stamp(&raw);
        let mut pin = Pin::new(
            format!(
                "palette:{}:{role}:{}:{:?}:{stamp}",
                source.id,
                doc.base(),
                doc.sample
            ),
            format!("{} · {role}", source.title()),
            Origin::Layer,
            Source::Pixels(doc.image(words)),
        )
        .original(Source::Bytes(
            "palette.clut".into(),
            palette.encode(&source.words, "clut")?.into(),
        ))
        .detail("Original CLUT · BGR555 words with original blend bits");
        if side == Side::B {
            pin = pin.modern(Source::Bytes(
                "palette.json".into(),
                palette.encode(words, "json")?.into(),
            ));
        }
        Ok(pin)
    }

    pub fn open_palette(&mut self, id: &str) -> bool {
        self.open(id, Target::Palette)
    }

    pub fn open_sample(&mut self, id: &str, sample: usize) -> bool {
        self.open(id, Target::Sample(sample))
    }

    pub fn open_bank(&mut self, id: &str, index: usize, depth: u8) -> bool {
        if !matches!(depth, 4 | 8) || !index.is_multiple_of(1 << depth) {
            return false;
        }
        self.open(id, Target::Bank(index, depth))
    }

    pub fn open_link(
        &mut self,
        id: &str,
        index: Option<&str>,
        depth: Option<&str>,
        sample: Option<&str>,
    ) -> bool {
        let (Ok(slot), Ok(depth), Ok(sample)) = (
            index.map(str::parse).transpose(),
            depth.map(str::parse).transpose(),
            sample.map(str::parse).transpose(),
        ) else {
            return false;
        };
        if depth.is_some_and(|d| !matches!(d, 4 | 8))
            || id.is_empty()
            || !id
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        {
            return false;
        }
        self.open(id, Target::Slot(slot, depth, sample))
    }

    fn open(&mut self, id: &str, target: Target) -> bool {
        // Cross-panel navigation can arrive before the first index fetch completes.
        if self.initial || self.loading.is_some() {
            self.requested = Some((id.to_owned(), target));
            return true;
        }
        let Some(doc) = self.doc.as_mut() else {
            return false;
        };
        let Some(i) = doc.index.records.iter().position(|r| r.id == id) else {
            return false;
        };
        if !self.choose(i, target) {
            return false;
        }
        if let Some(doc) = self.doc.as_mut() {
            doc.group.clear()
        }
        true
    }

    fn choose(&mut self, i: usize, target: Target) -> bool {
        let Some(doc) = self.doc.as_mut() else {
            return false;
        };
        let Some(record) = doc.index.records.get(i) else {
            return false;
        };
        if let Target::Bank(index, depth) = target
            && record.size.saturating_sub(index) < (1 << depth)
        {
            return false;
        }
        if let Target::Slot(slot, depth, _) = target
            && (slot.is_some_and(|slot| slot >= record.size)
                || depth.is_some_and(|d| !record.size.is_multiple_of(1 << d)))
        {
            return false;
        }
        if let Some(row) = doc.loaded.get(&i)
            && let Target::Sample(j) | Target::Slot(_, _, Some(j)) = target
            && j >= row.samples.len()
        {
            return false;
        }
        if self.selection.take().is_some() {
            self.note.clear();
        }
        if !doc.loaded.contains_key(&i) {
            self.note = format!("Loading {}…", record.title());
            self.selection = Some(Selection {
                row: i,
                target,
                pending: Load::file(files::record(&self.catalog, record), Ok),
            });
            return true;
        }
        doc.select(i);
        match target {
            Target::Sample(sample) => doc.preview(Some(sample)),
            Target::Slot(slot, depth, sample) => {
                if let Some(depth) = depth {
                    doc.depth = depth
                }
                if let Some(sample) = sample {
                    doc.preview(Some(sample))
                }
                if let Some(slot) = slot {
                    if sample.is_some() {
                        doc.slot = slot;
                        doc.refresh();
                    } else {
                        doc.inspect(slot)
                    }
                }
            }
            Target::Bank(index, depth) => {
                doc.depth = depth;
                doc.inspect(index);
            }
            _ => {}
        }
        true
    }

    pub fn dirty(&self) -> bool {
        self.task.is_some() || self.doc.as_ref().is_some_and(Document::dirty)
    }

    pub fn new(project: &Project) -> Self {
        Self {
            doc: None,
            requested: None,
            catalog: project.root.join(if project.has("palettes/swatches.json") {
                "palettes/swatches.json"
            } else {
                "palettes/index.json"
            }),
            selection: None,
            initial: true,
            loading: None,
            task: None,
            note: "Loading indexed palettes…".into(),
            format: 0,
            edition: "faithful".into(),
        }
    }

    fn start(&mut self, project: &Project, request: Request) {
        if let Some(d) = self.doc.as_ref()
            && self.task.is_none()
        {
            self.task = files::start(project, d, request);
            if self.task.is_some() {
                self.note = "Checking source and converting…".into();
            }
        }
    }

    pub fn poll(&mut self, _: &Project, tx: &mut Tx, active: bool) -> bool {
        if active && self.initial {
            self.initial = false;
            self.loading = Some(files::load(
                self.catalog.clone(),
                self.requested.as_ref().map(|(id, _)| id.clone()),
            ));
        }
        if let Some(task) = &mut self.loading {
            let Some(result) = task.take() else {
                tx.wake_after(Duration::from_millis(32));
                return false;
            };
            self.loading = None;
            match result {
                Ok(doc) => {
                    if !doc.index.editions.contains_key(&self.edition) {
                        self.edition = doc
                            .index
                            .editions
                            .keys()
                            .next()
                            .cloned()
                            .unwrap_or_default();
                    }
                    self.doc = Some(doc);
                    self.note.clear();
                    if let Some((id, target)) = self.requested.take()
                        && !self.open(&id, target)
                    {
                        self.note = format!("Palette unavailable · {id}");
                    }
                }
                Err(e) => self.note = format!("Palette library unavailable · {e}"),
            }
            return true;
        }
        if let Some(selected) = self.selection.as_mut() {
            if let Some(result) = selected.pending.take() {
                let Selection { row, target, .. } = self.selection.take().unwrap();
                let doc = self.doc.as_mut().unwrap();
                match result.and_then(|data| doc.index.records[row].resolve(&data)) {
                    Ok(source) => {
                        doc.loaded.insert(row, source);
                        self.note.clear();
                        if !self.choose(row, target) {
                            self.note = "Palette selection unavailable.".into()
                        }
                    }
                    Err(e) => self.note = format!("Could not open palette · {e}"),
                }
                return true;
            }
            tx.wake_after(Duration::from_millis(24));
        }
        let Some(task) = &mut self.task else {
            return false;
        };
        let Some(result) = task.take() else {
            tx.wake_after(Duration::from_millis(65));
            return false;
        };
        self.task = None;
        match result {
            Err(e) => self.note = e,
            Ok(file) => {
                if let Some(doc) = self.doc.as_mut() {
                    let history = doc.history_mut(file.record);
                    if file.imported {
                        history.commit(file.words);
                        doc.refresh();
                        self.note = format!("Imported {}", file.path.display());
                    } else {
                        self.note = if file.words != history.words {
                            "Some flags differ. Save JSON or CLUT to preserve every bit.".into()
                        } else {
                            format!("Saved {}", file.path.display())
                        };
                        history.saved = Some(file.words);
                    }
                }
            }
        }
        true
    }

    pub fn view(&self, _: &mut Cx<Studio>, _: &Project) -> El {
        let mut page = col().grow(1.).min_h(0.).min_w(0.).h_full().gap(8.);
        let Some(d) = self.doc.as_ref() else {
            return page.child(txt(&self.note, 14., MUTED).key("palettes.loading"));
        };
        let mut left = col()
            .grow(1.)
            .min_w(0.)
            .h_full()
            .gap(8.)
            .child(grid(d))
            .child(previews(d));
        let note = if self.note.is_empty() {
            "Slot order and duplicates are preserved. Save as JSON or CLUT to keep every bit."
        } else {
            &self.note
        };
        left = left.child(txt(note, 12., MUTED).w_full().truncate());
        page = page.child(browser(d).key("palettes.header")).child(
            row()
                .w_full()
                .grow(1.)
                .min_h(0.)
                .gap(10.)
                .child(left)
                .child(self.inspector(d)),
        );
        page
    }

    fn inspector(&self, d: &Document) -> El {
        let n = d.word();
        let original = d.source().words[d.slot];
        let count = d.source().usage.get(&d.slot).copied().unwrap_or_default();
        let (changed, mapped, flags) = d.stats();
        let mut body = panel()
            .w(282.)
            .h_full()
            .padding(12.)
            .gap(7.)
            .child(
                toolbar()
                    .child(txt(format!("Slot {}", d.slot), 16., TEXT))
                    .child(spacer())
                    .child(txt(format!("0x{n:04X}"), 14., ACCENT)),
            )
            .child(
                row()
                    .w_full()
                    .h(42.)
                    .gap(4.)
                    .child(swatch(original, "Original"))
                    .child(swatch(n, "Working")),
            )
            .child(
                toolbar()
                    .child(
                        search("palettes.hex", &d.text, "#RRGGBB", |s, q| {
                            update(s, |d| d.text = q)
                        })
                        .grow(1.),
                    )
                    .child(button("palettes.apply", "Apply RGB", false, |s| {
                        if let Some(d) = s.palettes.doc.as_mut() {
                            if let Some(n) = from_hex(&d.text, d.word()) {
                                d.set(n);
                            } else {
                                s.palettes.note = "Enter a six-digit RGB color.".into();
                            }
                        }
                    })),
            );
        for (i, c) in ["R", "G", "B"].iter().enumerate() {
            let shift = i * 5;
            let value = (n >> shift) & 31;
            body = body.child(
                row()
                    .h(26.)
                    .items_center()
                    .gap(8.)
                    .w_full()
                    .child(txt(*c, 13., MUTED).w(15.))
                    .child(
                        slider(
                            format!("palettes.channel.{c}"),
                            value as f32,
                            0.,
                            31.,
                            move |s, v| {
                                update(s, |d| {
                                    d.set(
                                        (d.word() & !(31 << shift)) | ((v.round() as u16) << shift),
                                    );
                                })
                            },
                        )
                        .grow(1.),
                    )
                    .child(txt(value.to_string(), 13., GOLD).w(19.)),
            );
        }
        body = body
            .child(
                toolbar()
                    .child(button("palettes.stp", "STP bit", n & 32768 != 0, |s| {
                        update(s, |d| d.set(d.word() ^ 32768))
                    }))
                    .child(button("palettes.zero", "Transparent", n == 0, |s| {
                        update(s, |d| {
                            let raw = d.source().words[d.slot];
                            d.set(if d.word() != 0 {
                                0
                            } else if raw == 0 {
                                32768
                            } else {
                                raw
                            });
                        })
                    }))
                    .child(spacer())
                    .child(button("palettes.restore", "Restore", false, |s| {
                        update(s, |d| d.set(d.source().words[d.slot]))
                    })),
            )
            .child(txt(
                format!("{count} render keys use this slot"),
                12.,
                MUTED,
            ))
            .child(
                toolbar()
                    .child(button("palettes.undo", "Undo", false, |s| {
                        update(s, |d| d.undo(false))
                    }))
                    .child(button("palettes.redo", "Redo", false, |s| {
                        update(s, |d| d.undo(true))
                    }))
                    .child(spacer())
                    .child(button("palettes.reset", "Reset all", false, |s| {
                        update(s, Document::reset)
                    })),
            )
            .child(el().w_full().h(1.).fill(Color::srgb(BORDER)))
            .child(txt("Interchange", 15., TEXT))
            .child(
                toolbar()
                    .child(
                        select(
                            "palettes.format",
                            FORMATS[self.format].1,
                            FORMATS
                                .iter()
                                .enumerate()
                                .map(|(i, f)| (i.to_string(), f.1.to_string()))
                                .collect(),
                            |s, v| {
                                if let Ok(i) = v.parse() {
                                    s.palettes.format = i;
                                }
                            },
                        )
                        .grow(1.),
                    )
                    .child(button("palettes.import", "Import…", false, |s| {
                        s.palettes.start(&s.project, Request::Import)
                    })),
            )
            .child(
                primary("palettes.save", "Export palette…", |s| {
                    s.palettes.start(
                        &s.project,
                        Request::Export(FORMATS[s.palettes.format].0.into()),
                    );
                })
                .w_full(),
            )
            .child(el().w_full().h(1.).fill(Color::srgb(BORDER)))
            .child(txt("Enhanced overrides", 15., TEXT));
        let reason = if d.source().matches == 0 {
            "No verified source matches. Palette export only."
        } else if flags {
            "Enhanced retains STP and coverage. Undo any changes to those flags."
        } else if mapped == 0 {
            "Change a mapped RGB slot to build overrides."
        } else if self.edition.is_empty() {
            "Install an edition to build overrides."
        } else {
            ""
        };
        if reason.is_empty() {
            let label = d.index.editions.get(&self.edition).unwrap_or(&self.edition);
            body=body.child(toolbar().child(select("palettes.edition",label,d.index.editions.clone().into_iter().collect(),|s,v|s.palettes.edition=v).grow(1.))
                .child(primary("palettes.pack","Build ZIP…",|s|{
                    s.palettes.start(&s.project,Request::Pack(s.palettes.edition.clone()));
                })))
                .child(txt(format!("{mapped} of {changed} edits mapped. Shared keys affect multiple scenes."),12.,GOLD).wrap());
        } else {
            body = body.child(txt(reason, 12., MUTED).wrap());
        }
        body
    }
}

fn groups(s: &Studio) -> Vec<(String, String)> {
    let mut groups = vec![
        (String::new(), "All groups".into()),
        ("mapped".into(), "Mapped".into()),
    ];
    let Some(d) = &s.palettes.doc else {
        return groups;
    };
    let names = d
        .index
        .records
        .iter()
        .map(|r| r.group.as_str())
        .collect::<BTreeSet<_>>();
    groups.extend(names.into_iter().map(|name| (name.into(), name.into())));
    groups
}

fn browser(d: &Document) -> El {
    let caption = match d.group.as_str() {
        "" => "All groups",
        "mapped" => "Mapped",
        other => other,
    };
    let mut table = toolbar()
        .child(
            select_lazy("palettes.group", caption, groups, |s, g| {
                let Some(d) = s.palettes.doc.as_mut() else {
                    return;
                };
                d.group = g;
                let first = d.visible().next().map(|(i, _)| i);
                if let Some(i) = first {
                    s.palettes.choose(i, Target::Palette);
                }
            })
            .w(132.),
        )
        .child(
            select_lazy(
                "palettes.source",
                d.source().title(),
                |s| {
                    s.palettes
                        .doc
                        .iter()
                        .flat_map(|d| d.visible())
                        .map(|(i, r)| (i.to_string(), r.title()))
                        .collect()
                },
                |s, v| {
                    if let Ok(i) = v.parse() {
                        s.palettes.choose(i, Target::Palette);
                    }
                },
            )
            .grow(1.),
        );
    for bits in [4, 8] {
        if d.source().words.len() >= (1 << bits) {
            table = table.child(button(
                format!("palettes.depth.{bits}"),
                format!("{bits}-bit"),
                bits == d.depth,
                move |s| update(s, |d| d.depth = bits),
            ));
        }
    }
    let label = |start: usize| {
        format!(
            "Bank {} · {start}–{}",
            start / d.size(),
            start + d.size() - 1
        )
    };
    table
        .child(button("palettes.prev", "‹", false, |s| {
            update(s, |d| d.inspect(d.slot.saturating_sub(d.size())))
        }))
        .child(
            select(
                "palettes.bank",
                label(d.base()),
                (0..d.source().words.len())
                    .step_by(d.size())
                    .map(|i| (i.to_string(), label(i)))
                    .collect(),
                |s, v| {
                    update(s, |d| {
                        if let Ok(i) = v.parse() {
                            d.inspect(i);
                        }
                    })
                },
            )
            .w(176.),
        )
        .child(button("palettes.next", "›", false, |s| {
            update(s, |d| d.inspect(d.slot + d.size()))
        }))
}

fn swatch(n: u16, caption: &str) -> El {
    let [r, g, b] = document::rgb(n);
    let dark = u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b) > 1350;
    el().grow(1.)
        .h_full()
        .center()
        .radius(5.)
        .fill(Color::srgb(if n == 0 { RAISED } else { hex(n) }))
        .child(txt(
            if n == 0 { "Transparent" } else { caption },
            12.,
            if dark { BG } else { TEXT },
        ))
}

fn grid(d: &Document) -> El {
    let e = d.source();
    let mut matrix = panel()
        .grow(1.)
        .min_h(0.)
        .w_full()
        .padding(10.)
        .gap(3.)
        .child(
            toolbar()
                .child(txt(format!("{} colors", e.words.len()), 15., TEXT))
                .child(txt(format!("{} verified keys", e.matches), 12., MUTED))
                .child(spacer())
                .child(txt(format!("{} changed", d.stats().0), 12., GOLD)),
        );
    let start = d.slot / 256 * 256;
    let end = (start + 256).min(e.words.len());
    for first in (start..end).step_by(16) {
        let mut line = row().w_full().grow(1.).min_h(0.).gap(3.);
        for (i, &original) in e.words.iter().enumerate().skip(first).take(16) {
            let word = d.history().words[i];
            let line_color = if i == d.slot {
                TEXT
            } else if word != original {
                GOLD
            } else if d.depth == 4 && first == d.base() {
                ACCENT
            } else {
                0
            };
            let mut item = el()
                .key(format!("palettes.slot.{i}"))
                .grow(1.)
                .h_full()
                .min_w(0.)
                .min_h(0.)
                .role("button")
                .cursor(Cursor::Pointer)
                .label(format!("Index {i} · 0x{word:04X}"))
                .fill(Color::srgb(if word == 0 { RAISED } else { hex(word) }))
                .radius(3.)
                .hover_border(Color::srgb(ACCENT))
                .border(
                    if i == d.slot { 2. } else { 1. },
                    if line_color == 0 {
                        Color::TRANSPARENT
                    } else {
                        Color::srgb(line_color)
                    },
                )
                .on_press(move |s: &mut Studio| update(s, |d| d.inspect(i)));
            if word & 32768 != 0 {
                item = item.child(
                    el().pin(None, Some(2.), Some(2.), None)
                        .size(4., 4.)
                        .radius(2.)
                        .fill(Color::WHITE.alpha(0.82)),
                );
            } else if word == 0 {
                item = item.child(
                    el().pin(Some(3.), Some(3.), None, None)
                        .size(5., 5.)
                        .fill(Color::srgb(BORDER)),
                );
            }
            line = line.child(item);
        }
        matrix = matrix.child(line);
    }
    matrix.child(txt(
        "White dot · STP      Dark square · Transparent      Gold border · Edited",
        12.,
        MUTED,
    ))
}

fn sample_options(s: &Studio) -> Vec<(String, String)> {
    let mut options = vec![(String::new(), "Active bank".to_owned())];
    if let Some(d) = &s.palettes.doc {
        options.extend(
            d.source()
                .samples
                .iter()
                .enumerate()
                .map(|(i, s)| (i.to_string(), s.label())),
        );
    }
    options
}

fn previews(d: &Document) -> El {
    let name = d
        .sample
        .map(|i| d.source().samples[i].label())
        .unwrap_or_else(|| "Active bank".into());
    let mut images = row().grow(1.).min_h(0.).w_full().gap(8.);
    let history = d.history();
    for (title, palette) in [
        ("Original", Some(&d.source().words)),
        ("Working", Some(&history.words)),
        ("Last export", history.saved.as_ref()),
    ] {
        let figure = if let Some(words) = palette {
            picture(&d.image(words))
                .key(format!("palette-pick-{title}"))
                .cursor(Cursor::Pointer)
                .label("Pick color index")
                .on_drag(|s: &mut Studio, pointer, _| {
                    if !pointer.cancelled() {
                        update(s, |d| d.pick(pointer.x, pointer.y, pointer.w, pointer.h));
                    }
                })
        } else {
            el().center().child(txt("No export yet", 12., MUTED))
        };
        images = images.child(
            col()
                .grow(1.)
                .min_w(0.)
                .h_full()
                .gap(4.)
                .child(figure.grow(1.).w_full().min_h(0.).fill(Color::srgb(BG)))
                .child(txt(title, 12., MUTED)),
        );
    }
    panel()
        .w_full()
        .h(189.)
        .padding(10.)
        .gap(8.)
        .child(
            toolbar().child(txt("Pick from preview", 15., TEXT)).child(
                select_lazy("palettes.preview", name, sample_options, |s, v| {
                    update(s, |d| d.preview(v.parse().ok()))
                })
                .grow(1.),
            ),
        )
        .child(images)
}

#[test]
fn palette_requested_before_first_visit_keeps_the_latest_target() {
    let project = Project::fixture("");
    let mut editor = Palettes::new(&project);
    assert!(editor.open_palette("first"));
    assert!(editor.open_bank("second", 16, 4));
    assert!(!editor.poll(&project, &mut Tx::default(), false));
    assert!(editor.loading.is_none());
    assert!(matches!(
        editor.requested.as_ref(),
        Some((key, Target::Bank(16, 4))) if key == "second"
    ));
}

#[test]
fn open_spell_bank_checks_bounds_and_preserves_drafts() {
    let data = serde_json::json!({
        "editions": {},
        "records": [{
            "id": "test", "sha256":"test", "source": "BIN/BMAGIC/MAGIC120.EMI", "group": "BMAGIC",
            "slot": 7, "depth": 8, "words": vec![0; 256],
            "usage": {}, "matches": 0, "samples": [],
        }]
    });
    let mut editor = Palettes::new(&Project::fixture(""));
    editor.initial = false;
    editor.doc = Some(Document::parse(data.to_string().as_bytes()).unwrap());
    assert!(editor.open_bank("test", 16, 4));
    editor.doc.as_mut().unwrap().set(0x8000);
    for (index, depth) in [(1, 4), (256, 4), (16, 8), (0, 3)] {
        assert!(!editor.open_bank("test", index, depth));
    }
    let active = editor.doc.as_ref().unwrap();
    assert_eq!((active.slot, active.depth), (16, 4));
    assert!(editor.open_bank("test", 0, 8));
    assert!(editor.open_bank("test", 16, 4));
    assert!(editor.open_link("test", Some("199"), Some("4"), None));
    assert_eq!(editor.doc.as_ref().unwrap().slot, 199);
    for (slot, depth, sample) in [
        (Some("256"), None, None),
        (None, None, Some("0")),
        (Some("no"), None, None),
        (None, Some("255"), None),
    ] {
        assert!(!editor.open_link("test", slot, depth, sample));
        assert_eq!(editor.doc.as_ref().unwrap().slot, 199);
    }
    assert!(editor.open_bank("test", 16, 4));
    assert_eq!(editor.doc.as_ref().unwrap().word(), 0x8000);
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
#[ignore = "requires BOF3_MODPACKS_ROOT with exported palette records"]
fn every_swatch_matches_the_source_and_late_loads_cannot_switch_the_active_palette() {
    use std::{fs, time::Instant};
    let project = Project::fixture(crate::test_root());
    let folder = project.root.join("palettes");
    let full = Document::parse(&fs::read(folder.join("index.json")).unwrap()).unwrap();
    let bytes = fs::read(folder.join("swatches.json")).unwrap();
    let index = catalog::Index::parse(&bytes).unwrap();
    assert_eq!(index.records.len(), full.index.records.len());
    let start = index.start(None).unwrap();
    let mut paths = vec![];
    for (i, swatch) in index.records.iter().enumerate() {
        let path = files::record(&folder.join("swatches.json"), swatch);
        let source = swatch.resolve(&fs::read(&path).unwrap()).unwrap();
        let other = &full.loaded[&i];
        assert_eq!(source.id, other.id);
        assert_eq!(source.words, other.words);
        assert_eq!(source.samples.len(), other.samples.len());
        for (a, b) in source.samples.iter().zip(&other.samples) {
            assert_eq!(a.key, b.key);
            assert_eq!(a.indices, b.indices);
        }
        paths.push(path);
    }
    let mut editor = Palettes::new(&project);
    let initial = fs::read(&paths[start]).unwrap();
    editor.doc = Some(index.first(start, &initial).unwrap());
    editor.initial = false;
    let original = editor.doc.as_ref().unwrap().word();
    editor.doc.as_mut().unwrap().set(original ^ 31);
    let second = (start + 1) % paths.len();
    let third = (start + 2) % paths.len();
    assert!(editor.choose(second, Target::Palette));
    assert!(editor.choose(third, Target::Palette));
    let before = Instant::now();
    while editor.selection.is_some() {
        editor.poll(&project, &mut Tx::default(), true);
        assert!(before.elapsed().as_secs() < 5);
        std::thread::yield_now();
    }
    assert_eq!(
        editor.doc.as_ref().unwrap().selected,
        third,
        "{}",
        editor.note
    );
    assert!(editor.choose(start, Target::Palette));
    assert_eq!(editor.doc.as_ref().unwrap().word(), original ^ 31);
    assert_eq!(editor.doc.as_ref().unwrap().loaded.len(), 2);
    assert!(editor.open_link("bmagic_magic093_slot5", Some("1"), Some("8"), Some("0")));
    while editor.selection.is_some() {
        editor.poll(&project, &mut Tx::default(), true);
        assert!(before.elapsed().as_secs() < 5);
        std::thread::yield_now();
    }
    let doc = editor.doc.as_ref().unwrap();
    assert_eq!((doc.slot, doc.depth, doc.sample), (1, 8, Some(0)));
    assert_eq!(doc.source().id, "bmagic_magic093_slot5");
}
