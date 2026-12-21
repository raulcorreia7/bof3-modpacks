//! Browse named clips, compare editions on a shared clock, and edit local copies.
#[path = "sprites/data.rs"]
pub(crate) mod data;
#[cfg_attr(target_arch = "wasm32", path = "sprites/download.rs")]
#[cfg_attr(not(target_arch = "wasm32"), path = "sprites/export.rs")]
mod export;
pub(crate) mod playback;
#[path = "sprites/project.rs"]
mod project;
#[cfg(target_arch = "wasm32")]
#[path = "sprites/stream.rs"]
mod stream;

use self::data::*;
use crate::{Project, Studio, Tab, canvas::Canvas, storage, ui::*};
use playback::Clock;
#[cfg(any(test, target_arch = "wasm32"))]
use playback::next_frame;
use rune::{Color, Cx, El, Pixels, Tx, col, row, spacer};
use std::{collections::HashMap, path::Path};
use web_time::Instant;

const PAGE: usize = 7;

pub struct Sprites {
    root: std::path::PathBuf,
    player: Result<Player, String>,
    #[cfg(target_arch = "wasm32")]
    startup: Option<stream::Startup>,
}

struct Player {
    banks: Vec<Bank>,
    palettes: HashMap<String, (String, usize)>,
    directory: Directory,
    page: usize,
    thumbnails: Vec<Option<Pixels>>,
    selected: usize,
    sheet: Sheet,
    tag: usize,
    frame: usize,
    deadline: Option<Instant>,
    speed: f32,
    canvas: Canvas,
    sides: [&'static str; 2],
    available: Vec<&'static str>,
    cache: FrameCache,
    pair: Result<[Pixels; 2], String>,
    export: export::Job,
    project: project::Projects,
    #[cfg(target_arch = "wasm32")]
    stream: stream::Stream,
}

impl Sprites {
    pub(crate) fn pin(&self, side: crate::compare::Side) -> Result<crate::compare::Pin, String> {
        use crate::compare::{Origin, Pin, Side, Source};

        let player = self.player.as_ref().map_err(Clone::clone)?;
        #[cfg(target_arch = "wasm32")]
        if player.stream.loading() {
            return Err("Wait for the selected motion.".into());
        }
        if player.directory.rows.is_empty() {
            return Err("Choose a motion.".into());
        }
        let i = side as usize;
        let bank = &player.banks[player.selected].folder;
        let n = player.frame;
        let frame = &player.sheet.frames[n];
        let edition = player.sides[i];
        let pixels = &player.pair.as_ref().map_err(Clone::clone)?[i];
        let original = data::Source::new(&self.root, bank, ORIGINAL)?.path(frame, n);
        let edited = side == Side::B && player.frame_edit(n).is_some_and(|e| e.has_art());
        let suffix = if edited {
            format!("{:?}", pixels.signature())
        } else {
            String::new()
        };
        let duration = if side == Side::A {
            frame.duration
        } else {
            player.duration(n)
        };
        let mut pin = Pin::new(
            format!("sprite:{bank}:{n}:{edition}:{duration}:{suffix}"),
            format!("{bank} · {} · {n:04}", name(edition)),
            Origin::Raster,
            Source::Pixels(pixels.clone()),
        )
        .original(Source::File(original))
        .detail(format!(
            "{} · Single frame · {duration} ms",
            player.sheet.tags[player.tag].name
        ));
        if edited {
            pin = pin.modern(crate::compare::adapters::png(
                format!("{n:04}.png"),
                pixels,
            )?);
        } else if edition != ORIGINAL {
            pin = pin.modern(Source::File(
                data::Source::new(&self.root, bank, edition)?.path(frame, n),
            ));
        }
        Ok(pin)
    }

    pub fn new(project: &Project) -> Self {
        Self {
            root: project.root.clone(),
            #[cfg(not(target_arch = "wasm32"))]
            player: Player::new(project),
            #[cfg(target_arch = "wasm32")]
            player: Err(String::new()),
            #[cfg(target_arch = "wasm32")]
            startup: Some(stream::Startup::default()),
        }
    }

    pub fn open_sheet(&mut self, sheet: &str) -> bool {
        #[cfg(target_arch = "wasm32")]
        if let Some(startup) = &mut self.startup {
            startup.sheet = Some(sheet.to_owned());
            return true;
        }
        let Ok(p) = &mut self.player else {
            return false;
        };
        let query = sheet.replace("%23", "#");
        let (folder, tag) = match query.split_once('#') {
            Some((folder, n)) => (folder, n.parse::<usize>().ok()),
            None => (query.as_str(), None),
        };
        let Some(i) = p.banks.iter().position(|b| b.folder == folder) else {
            return false;
        };
        if query.contains('#')
            && !tag.is_some_and(|j| {
                p.banks[i]
                    .info
                    .as_ref()
                    .is_some_and(|c| j < c.animations.len())
            })
        {
            return false;
        }
        p.filter(&self.root, |d| {
            *d = Directory {
                search: query,
                all: true,
                ..Default::default()
            }
        });
        #[cfg(target_arch = "wasm32")]
        if p.stream.loading() {
            return true;
        }
        p.selected == i && p.pair.is_ok()
    }

    pub fn view(&self, _cx: &mut Cx<Studio>, _project: &Project) -> El {
        #[cfg(target_arch = "wasm32")]
        if self.startup.is_some() {
            return panel()
                .center()
                .grow(1.)
                .child(txt("Loading motions…", 16., MUTED));
        }
        let body = match &self.player {
            Ok(p) => row().gap(12.).child(p.browser()).child(p.preview()),
            Err(e) => panel()
                .center()
                .gap(12.)
                .child(txt("Sprite library unavailable", 18., TEXT))
                .child(txt(e, 13., MUTED))
                .child(button("sprites.retry", "Reload", false, |s| {
                    s.sprites = Self::new(&s.project)
                })),
        };
        body.grow(1.).min_h(0.).min_w(0.).h_full()
    }

    pub fn poll(&mut self, project: &Project, tx: &mut Tx) -> bool {
        #[cfg(target_arch = "wasm32")]
        if self.startup.is_some() {
            return self.start(project);
        }
        let Ok(p) = &mut self.player else {
            return false;
        };
        let changed = p.export.poll();
        #[cfg(target_arch = "wasm32")]
        let changed = p.stream_poll(&project.root) || changed;
        #[cfg(target_arch = "wasm32")]
        if p.stream.loading() {
            return changed;
        }
        let advanced = p.advance(Instant::now());
        if advanced {
            p.refresh(&project.root);
        }
        if let Some(at) = p.deadline {
            tx.wake_after(at.saturating_duration_since(Instant::now()));
        }
        changed || advanced
    }
}

// Rune only constructs these callbacks while a player is loaded.
fn player(s: &mut Studio) -> &mut Player {
    s.sprites.player.as_mut().expect("sprites loaded")
}

fn update(s: &mut Studio, f: impl FnOnce(&mut Player, &Path)) {
    if let Ok(p) = s.sprites.player.as_mut() {
        f(p, &s.project.root);
    }
}

impl Player {
    fn new(project: &Project) -> Result<Self, String> {
        let mut banks: Vec<Bank> = read(&project.root.join("frames/index.json"))?;
        let path = project.root.join("characters.json");
        let mut info = if storage::is_file(&path) {
            let index: Index = read(&path)?;
            if index.version != 1 {
                return Err(format!(
                    "Unsupported character index version {}",
                    index.version
                ));
            }
            index.sheets
        } else {
            HashMap::new()
        };
        let names = if info.is_empty() {
            bank_names(&project.root)?
        } else {
            HashMap::new()
        };
        for bank in &mut banks {
            let (id, section) = bank.folder.rsplit_once("-s").ok_or("Invalid bank name")?;
            bank.info = info.remove(&bank.folder);
            bank.title = if let Some(c) = &bank.info {
                format!("{} · {} · {}", c.character, c.group, bank.folder)
            } else {
                let key = format!("bin/{}.emi", id.replacen('_', "/", 1));
                format!(
                    "{} · S{section}",
                    names.get(&key).map_or(id, String::as_str)
                )
            };
        }
        let mut directory = Directory::default();
        directory.filter(&banks);
        let &(selected, tag) = directory.rows.first().ok_or("No sprite banks")?;
        let sheet = banks[selected].load(&project.root)?;
        let mut player = Self {
            banks,
            palettes: read(&project.root.join("palettes/sheets.json")).unwrap_or_default(),
            directory,
            selected,
            tag,
            frame: sheet.tags[tag].from,
            sheet,
            deadline: None,
            canvas: Canvas::default(),
            sides: [
                ORIGINAL,
                if storage::is_dir(project.root.join("sprite-editions/revamp")) {
                    "revamp"
                } else {
                    BICUBIC
                },
            ],
            cache: FrameCache::default(),
            page: 0,
            speed: 1.,
            available: vec![],
            thumbnails: vec![],
            pair: Err(String::new()),
            export: export::Job::default(),
            project: project::Projects::default(),
            #[cfg(target_arch = "wasm32")]
            stream: stream::Stream::default(),
        };
        player.set_page(0, &project.root);
        player.show(&project.root);
        Ok(player)
    }

    fn set_page(&mut self, page: usize, root: &Path) {
        self.page = page.min(self.directory.rows.len().saturating_sub(1) / PAGE);
        #[cfg(target_arch = "wasm32")]
        self.stream.reset_thumbnails();
        self.thumbnails = self
            .directory
            .rows
            .iter()
            .skip(self.page * PAGE)
            .take(PAGE)
            .map(|&(i, j)| {
                let b = &self.banks[i];
                let tick = b.info.as_ref().map_or(0, |c| c.animations[j].from);
                #[cfg(target_arch = "wasm32")]
                if !self.stream.thumbnail_ready(root, &b.folder, tick) {
                    return None;
                }
                thumbnail(root, &b.folder, tick)
            })
            .collect();
    }

    fn filter(&mut self, root: &Path, f: impl FnOnce(&mut Directory)) {
        f(&mut self.directory);
        self.directory.filter(&self.banks);
        self.set_page(0, root);
        if let Some(&(i, j)) = self.directory.rows.first() {
            self.choose(i, j, root);
        } else {
            self.deadline = None;
        }
    }

    fn choose(&mut self, i: usize, j: usize, root: &Path) {
        self.deadline = None;
        #[cfg(target_arch = "wasm32")]
        if self
            .stream
            .load_bank(root, &self.banks[i].folder, i, j, self.selected)
        {
            return;
        }
        if i != self.selected {
            match self.banks[i].load(root) {
                Ok(sheet) => self.sheet = sheet,
                Err(e) => {
                    self.pair = Err(e);
                    return;
                }
            }
            self.selected = i;
            self.cache = FrameCache::default();
            self.canvas.fit();
        }
        self.tag = j;
        self.frame = self.sheet.tags[j].from;
        self.show(root);
    }

    fn show(&mut self, root: &Path) {
        let bank = &self.banks[self.selected].folder;
        self.available = editions()
            .filter(|id| Source::new(root, bank, id).is_ok_and(|src| src.available()))
            .collect();
        self.refresh(root);
    }

    fn refresh(&mut self, root: &Path) {
        #[cfg(target_arch = "wasm32")]
        if !self.frames_ready(root) {
            return;
        }
        self.pair = (|| {
            let bank = &self.banks[self.selected].folder;
            let source = Source::new(root, bank, self.sides[0])?;
            let a = self.cache.get(&source, &self.sheet, self.frame)?;
            let target = Source::new(root, bank, self.sides[1])?;
            let b = if let Some(edit) = self.frame_edit(self.frame).filter(|e| e.has_art()) {
                edit.preview(&target, &self.sheet, self.frame)?
            } else {
                self.cache.get(&target, &self.sheet, self.frame)?
            };
            Ok([a, b])
        })();
        if self.pair.is_err() {
            self.deadline = None;
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn delay(&self) -> std::time::Duration {
        self.clock().delay(self.duration(self.frame))
    }

    fn clock(&self) -> Clock {
        Clock {
            frame: self.frame,
            deadline: self.deadline,
            speed: self.speed,
        }
    }

    fn advance(&mut self, now: Instant) -> bool {
        let mut clock = self.clock();
        let changed = clock.advance(&self.sheet.tags[self.tag], now, |i| self.duration(i));
        self.frame = clock.frame;
        self.deadline = clock.deadline;
        changed
    }

    fn control(&mut self, root: &Path, command: playback::Control) {
        let mut clock = self.clock();
        clock.control(&self.sheet.tags[self.tag], command, |i| self.duration(i));
        let changed = self.frame != clock.frame;
        self.frame = clock.frame;
        self.speed = clock.speed;
        self.deadline = clock.deadline;
        if changed {
            self.refresh(root);
        }
        #[cfg(target_arch = "wasm32")]
        if !changed && self.deadline.is_some() {
            self.frames_ready(root);
        }
    }

    fn browser(&self) -> El {
        let d = &self.directory;
        let matches = if d.rows.len() == 1 {
            "1 match".to_string()
        } else {
            format!("{} matches", d.rows.len())
        };
        let mut panel = panel()
            .w(258.)
            .h_full()
            .px(10.)
            .py(10.)
            .gap(6.)
            .child(
                toolbar()
                    .child(txt("Motions", 16., TEXT))
                    .child(spacer())
                    .child(txt(matches, 12., ACCENT)),
            )
            .child(
                toolbar()
                    .child(
                        search("sprites.search", &d.search, "Name, action or ID", |s, q| {
                            update(s, |p, r| p.filter(r, |d| d.search = q))
                        })
                        .min_w(0.)
                        .grow(1.),
                    )
                    .child(button("sprites.clear", "Clear", false, |s| {
                        update(s, |p, r| p.filter(r, |d| *d = Directory::default()))
                    })),
            );
        if !d.groups.is_empty() {
            panel = panel
                .child(facet("group", "All groups", &d.group, &d.groups, |d, v| {
                    d.group = v;
                    d.character.clear();
                    d.family.clear();
                }))
                .child(facet(
                    "person",
                    "All characters and enemies",
                    &d.character,
                    &d.people,
                    |d, v| {
                        d.character = v;
                        d.family.clear();
                    },
                ))
                .child(facet(
                    "family",
                    "All motions",
                    &d.family,
                    &d.motions,
                    |d, v| d.family = v,
                ))
                .child(
                    toolbar()
                        .child(button("sprites.unique", "Unique", !d.all, |s| {
                            update(s, |p, r| p.filter(r, |d| d.all = false))
                        }))
                        .child(button("sprites.all", "Include copies", d.all, |s| {
                            update(s, |p, r| p.filter(r, |d| d.all = true))
                        })),
                );
        }
        let mut list = col().gap(3.).grow(1.).min_h(0.);
        for (k, &(i, j)) in d.rows.iter().skip(self.page * PAGE).take(PAGE).enumerate() {
            let bank = &self.banks[i];
            let selected = i == self.selected && (bank.info.is_none() || j == self.tag);
            let (title, subtitle) = if let Some(c) = &bank.info {
                let m = &c.animations[j];
                (c.character.as_str(), format!("{}  ·  {}", c.group, m.name))
            } else {
                (bank.folder.as_str(), bank.title.clone())
            };
            let mut item = row()
                .key(format!("sprites.result.{i}.{j}"))
                .role("button")
                .label(format!("{title} {subtitle}"))
                .focusable(true)
                .h(46.)
                .w_full()
                .items_center()
                .gap(8.)
                .px(6.)
                .radius(6.)
                .fill(Color::srgb(if selected { crate::ui::TINT } else { PANEL }))
                .hover(Color::srgb(RAISED))
                .on_press(move |s: &mut Studio, _: &mut Tx| update(s, |p, r| p.choose(i, j, r)));
            if let Some(Some(thumb)) = self.thumbnails.get(k) {
                item = item.child(picture(thumb).w(36.).h(36.));
            } else {
                item = item.child(col().w(36.).h(36.));
            }
            list = list.child(
                item.child(
                    col()
                        .min_w(0.)
                        .grow(1.)
                        .gap(3.)
                        .child(txt(title, 13., if selected { ACCENT } else { TEXT }).truncate())
                        .child(txt(subtitle, 11.5, MUTED).truncate()),
                ),
            );
        }
        let count = d.rows.len().div_ceil(PAGE).max(1);
        panel.child(list).child(
            toolbar()
                .child(button("sprites.prev", "Back", false, |s| {
                    update(s, |p, r| p.set_page(p.page.saturating_sub(1), r))
                }))
                .child(spacer())
                .child(txt(format!("{} / {}", self.page + 1, count), 12., MUTED))
                .child(spacer())
                .child(button("sprites.next", "Next", false, |s| {
                    update(s, |p, r| p.set_page(p.page + 1, r))
                })),
        )
    }

    fn edition(&self, side: usize) -> El {
        let options = editions()
            .map(|id| {
                let title = if self.available.contains(&id) {
                    name(id).to_owned()
                } else {
                    format!("{} · unbuilt", name(id))
                };
                (id.to_owned(), title)
            })
            .collect();
        select(
            format!("sprites.edition.{side}"),
            name(self.sides[side]),
            options,
            move |s, v| {
                let Some(id) = editions().find(|&id| v == id) else {
                    return;
                };
                update(s, |p, r| {
                    p.sides[side] = id;
                    p.show(r);
                })
            },
        )
        .min_w(0.)
        .grow(1.)
    }

    fn timeline(&self) -> El {
        let tag = &self.sheet.tags[self.tag];
        let f = &self.sheet.frames[self.frame];
        let total: u64 = (tag.from..=tag.to)
            .map(|n| u64::from(self.duration(n)))
            .sum();
        let transport = self.clock().transport("sprites", tag, |s, command| {
            update(s, |p, root| p.control(root, command));
        });
        let [w, h] = f.size.map(|x| x / self.sheet.scale);
        let loop_at = tag.loop_from.unwrap_or(tag.from) - tag.from + 1;
        col().gap(6.).child(transport).child(txt(
            format!(
                "{w} × {h} px   ·   Frame {} ms   ·   Clip {:.2} s   ·   Loop from {loop_at}",
                self.duration(self.frame),
                total as f64 / 1000.
            ),
            12.,
            MUTED,
        ))
    }

    fn preview(&self) -> El {
        if self.directory.rows.is_empty() {
            return panel()
                .center()
                .grow(1.)
                .child(txt("No matching motions", 16., TEXT))
                .child(txt(
                    "Clear the filters or enter an exact sheet ID.",
                    13.,
                    MUTED,
                ));
        }
        #[cfg(target_arch = "wasm32")]
        if self.stream.switching() {
            return panel()
                .center()
                .grow(1.)
                .child(txt("Loading motion…", 16., MUTED));
        }
        let bank = &self.banks[self.selected];
        let tag = &self.sheet.tags[self.tag];
        let title = bank
            .info
            .as_ref()
            .map_or(bank.title.as_str(), |c| &c.character);
        let options = self
            .sheet
            .tags
            .iter()
            .enumerate()
            .map(|(i, t)| {
                (
                    i.to_string(),
                    format!("{:02}   {}  ·  {} frames", i + 1, t.name, t.to - t.from + 1),
                )
            })
            .collect();
        let mut head = toolbar()
            .child(txt(title, 18., TEXT).truncate().grow(1.).min_w(0.))
            .child(
                select("sprites.tag", tag.name.clone(), options, |s, v| {
                    if let Ok(j) = v.parse::<usize>() {
                        update(s, |p, r| {
                            if j < p.sheet.tags.len() {
                                p.choose(p.selected, j, r)
                            }
                        })
                    }
                })
                .w(208.),
            );
        if let Some((id, sample)) = self.palettes.get(&bank.folder).cloned() {
            head = head.child(button("sprites.palette", "Palette", false, move |s| {
                if s.palettes.open_sample(&id, sample) {
                    s.switch(Tab::Palettes);
                } else {
                    s.error(format!("Palette {id} is unavailable."))
                }
            }));
        }
        if let Some(c) = &bank.info {
            let m = &c.animations[self.tag];
            if m.aliases > 1 {
                let canonical = m.canonical.clone();
                head = head.child(button(
                    "sprites.canonical",
                    format!("{} copies", m.aliases),
                    false,
                    move |s| {
                        update(s, |p, r| {
                            p.filter(r, |d| {
                                *d = Directory::default();
                                d.search = format!("copies:{canonical}");
                                d.all = true;
                            })
                        });
                    },
                ));
            }
        }
        let viewer = match &self.pair {
            Ok([a, b]) => self
                .canvas
                .view("sprites.compare", a, b, |s| &mut player(s).canvas),
            #[cfg(target_arch = "wasm32")]
            Err(_) if self.stream.loading() => {
                panel()
                    .center()
                    .grow(1.)
                    .child(txt("Loading frames…", 14., MUTED))
            }
            Err(e) => panel()
                .grow(1.)
                .min_h(0.)
                .center()
                .gap(8.)
                .child(txt("Frame unavailable", 16., GOLD))
                .child(txt(e, 12., MUTED).truncate())
                .child(button(
                    "sprites.reset",
                    "Show original and bicubic",
                    false,
                    |s| {
                        update(s, |p, r| {
                            p.sides = [ORIGINAL, BICUBIC];
                            p.show(r);
                        });
                    },
                )),
        };
        let details = format!(
            "{}#{}   ·   Steps {}–{}",
            bank.folder,
            self.tag,
            tag.from + 1,
            tag.to + 1
        );
        col()
            .grow(1.)
            .min_w(0.)
            .h_full()
            .gap(8.)
            .child(head)
            .child(txt(details, 12., MUTED))
            .child(
                toolbar()
                    .child(txt("A", 13., ACCENT))
                    .child(self.edition(0))
                    .child(button("sprites.swap", "Swap", false, |s| {
                        update(s, |p, r| {
                            p.sides.swap(0, 1);
                            p.refresh(r)
                        })
                    }))
                    .child(txt("B", 13., GOLD))
                    .child(self.edition(1)),
            )
            .child(viewer)
            .child(
                panel()
                    .gap(8.)
                    .px(12.)
                    .py(10.)
                    .child(self.timeline())
                    .child(self.pack_tools())
                    .child(self.export.view()),
            )
    }
}

fn facet(
    key: &str,
    label: &str,
    value: &str,
    items: &[String],
    change: fn(&mut Directory, String),
) -> El {
    let mut options = vec![(String::new(), label.to_owned())];
    options.extend(items.iter().map(|s| (s.to_owned(), s.to_owned())));
    select(
        format!("sprites.{key}"),
        if value.is_empty() { label } else { value },
        options,
        move |s, v| update(s, |p, r| p.filter(r, |d| change(d, v))),
    )
    .w_full()
}

#[test]
fn scripted_loops_skip_intro() {
    let mut tag = Tag {
        name: "Cast".into(),
        from: 3,
        to: 6,
        loop_from: Some(5),
    };
    assert_eq!(next_frame(&tag, 4), 5);
    assert_eq!(next_frame(&tag, 6), 5);
    tag.loop_from = None;
    assert_eq!(next_frame(&tag, 6), 3);
}

pub(crate) fn bundle(stem: &str, png: &[u8], json: &[u8]) -> Result<(String, Vec<u8>), String> {
    use std::io::{Cursor, Write};
    use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (ext, bytes, method) in [
        ("png", png, CompressionMethod::Stored),
        ("json", json, CompressionMethod::Deflated),
    ] {
        let options = SimpleFileOptions::default()
            .compression_method(method)
            .last_modified_time(zip::DateTime::default());
        zip.start_file(format!("{stem}.{ext}"), options)
            .map_err(|e| e.to_string())?;
        zip.write_all(bytes).map_err(|e| e.to_string())?;
    }
    let bytes = zip.finish().map_err(|e| e.to_string())?.into_inner();
    Ok((format!("{stem}.zip"), bytes))
}
