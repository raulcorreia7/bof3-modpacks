//! Frame drafts are kept separate per character and output edition.
//! Only the pack export consumes these edits. Aseprite sources stay pristine.
use super::{ORIGINAL, Player, Sheet, Source, export, player, update};
use crate::ui::*;
use image::{RgbaImage, imageops};
use rune::{El, Pixels, col, spacer};
use serde_json::json;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Default, Clone)]
pub(super) struct Edit {
    duration: Option<u32>,
    dx: i32,
    dy: i32,
    image: Option<RgbaImage>,
}

impl Edit {
    pub(super) fn has_art(&self) -> bool {
        self.dx != 0 || self.dy != 0 || self.image.is_some()
    }

    pub(super) fn preview(
        &self,
        source: &Source,
        sheet: &Sheet,
        n: usize,
    ) -> Result<Pixels, String> {
        let frame = &sheet.frames[n];
        let ([w, h], _) = source.layout(frame, sheet.scale);
        let factor = if source.edition == ORIGINAL {
            1
        } else {
            sheet.scale as i64
        };
        let mut original;
        let image = match &self.image {
            Some(image) => image,
            None => {
                original = RgbaImage::new(w, h);
                source.draw(frame, n, sheet.scale, &mut original, 0)?;
                &original
            }
        };
        let mut target = RgbaImage::new(w, h);
        imageops::replace(
            &mut target,
            image,
            i64::from(self.dx) * factor,
            i64::from(self.dy) * factor,
        );
        Ok(pixels(&target))
    }
}

type Clip = (usize, usize);
#[derive(Default)]
pub(super) struct Projects {
    expanded: bool,
    // Preserve unscheduled edits when removing a clip from the queue.
    queue: BTreeSet<(&'static str, Clip)>,
    edits: BTreeMap<(&'static str, usize, usize), Edit>,
}

pub(super) struct Recipe {
    person: String,
    edition: &'static str,
    clips: Vec<String>,
    edits: BTreeMap<String, Edit>,
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(super) fn png(image: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut buffer = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut buffer, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(buffer.into_inner())
}

impl Recipe {
    fn document(
        self,
        mut embed: impl FnMut(usize, RgbaImage) -> Result<(&'static str, String), String>,
    ) -> Result<serde_json::Value, String> {
        let mut entries = serde_json::Map::new();
        for (i, (key, e)) in self.edits.into_iter().enumerate() {
            let mut item = json!({"dx":e.dx,"dy":e.dy});
            if let Some(duration) = e.duration {
                item["duration"] = json!(duration);
            }
            if let Some(image) = e.image {
                let (field, value) = embed(i, image)?;
                item[field] = json!(value);
            }
            entries.insert(key, item);
        }
        Ok(
            json!({"version":1,"character":self.person,"edition":self.edition,"clips":self.clips,"edits":entries}),
        )
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub(super) fn payload(self) -> Result<Vec<u8>, String> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let doc = self.document(|_, image| {
            let png = png(&image)?;
            Ok(("png", STANDARD.encode(png)))
        })?;
        let body = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
        if body.len() > 32 * 1024 * 1024 {
            return Err("Character edits exceed 32 MiB. Queue fewer clips.".into());
        }
        Ok(body)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn save(self, dir: &Path) -> Result<(), String> {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let doc = self.document(|i, image| {
            let name = format!("{i}.png");
            image.save(dir.join(&name)).map_err(|e| e.to_string())?;
            Ok(("pngFile", name))
        })?;
        fs::write(dir.join("recipe.json"), doc.to_string()).map_err(|e| e.to_string())
    }
}

impl Player {
    pub(super) fn frame_edit(&self, n: usize) -> Option<&Edit> {
        self.project.edits.get(&(self.sides[1], self.selected, n))
    }

    pub(super) fn duration(&self, n: usize) -> u32 {
        self.frame_edit(n)
            .and_then(|e| e.duration)
            .unwrap_or(self.sheet.frames[n].duration)
    }

    pub(super) fn replace(&mut self, root: &Path, image: RgbaImage) {
        self.set_edit(root, |e| e.image = Some(image));
    }

    fn set_edit(&mut self, root: &Path, f: impl FnOnce(&mut Edit)) {
        self.deadline = None;
        self.schedule(true);
        f(self
            .project
            .edits
            .entry((self.sides[1], self.selected, self.frame))
            .or_default());
        self.refresh(root);
    }

    fn queued(&self) -> Vec<Clip> {
        let Some(c) = &self.banks[self.selected].info else {
            return vec![];
        };
        self.project
            .queue
            .iter()
            .filter_map(|&(id, (i, j))| {
                (id == self.sides[1] && self.banks[i].info.as_ref()?.character == c.character)
                    .then_some((i, j))
            })
            .collect()
    }

    fn schedule(&mut self, on: bool) {
        let Some(c) = &self.banks[self.selected].info else {
            return;
        };
        let id = self.sides[1];
        if on {
            for (i, j) in self.queued() {
                if self.banks[i].info.as_ref().unwrap().animations[j].canonical
                    == c.animations[self.tag].canonical
                {
                    self.project.queue.remove(&(id, (i, j)));
                }
            }
            self.project.queue.insert((id, (self.selected, self.tag)));
        } else {
            self.project.queue.remove(&(id, (self.selected, self.tag)));
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn source_clip(&self) -> Option<Recipe> {
        let bank = &self.banks[self.selected];
        Some(Recipe {
            person: bank.info.as_ref()?.character.clone(),
            edition: self.sides[1],
            clips: vec![format!("{}#{}", bank.folder, self.tag)],
            edits: BTreeMap::new(),
        })
    }

    pub(super) fn recipe(&self) -> Option<Recipe> {
        let person = self.banks[self.selected].info.as_ref()?.character.clone();
        let edition = self.sides[1];
        let mut queue = self.queued();
        if queue.is_empty() {
            // Deduplicate repeated slots, preferring the edited address.
            let mut seen = BTreeMap::new();
            for (i, bank) in self.banks.iter().enumerate() {
                if let Some(c) = bank.info.as_ref().filter(|c| c.character == person) {
                    for (j, m) in c.animations.iter().enumerate() {
                        let slot = seen.entry(&m.canonical).or_insert((i, j));
                        if self
                            .project
                            .edits
                            .range((edition, i, m.from)..=(edition, i, m.to))
                            .next()
                            .is_some()
                        {
                            *slot = (i, j);
                        }
                    }
                }
            }
            queue = seen.into_values().collect();
        }
        let mut clips = vec![];
        let mut edits = BTreeMap::new();
        for (i, j) in queue {
            let bank = &self.banks[i];
            let m = &bank.info.as_ref()?.animations[j];
            clips.push(format!("{}#{j}", bank.folder));
            for (&(_, _, frame), edit) in self
                .project
                .edits
                .range((edition, i, m.from)..=(edition, i, m.to))
            {
                edits.insert(format!("{}:{frame}", bank.folder), edit.clone());
            }
        }
        Some(Recipe {
            person,
            edition,
            clips,
            edits,
        })
    }

    pub(super) fn pack_tools(&self) -> El {
        if self.banks[self.selected].info.is_none() {
            return col();
        }
        let queue = self.queued();
        let count = queue.len();
        let queued = queue.contains(&(self.selected, self.tag));
        let expanded = self.project.expanded;
        let mut line = toolbar()
            .child(button("sprites.edit", "Edit B", expanded, |s| {
                let p = player(s);
                p.project.expanded = !p.project.expanded;
                p.deadline = None;
            }))
            .child(button(
                "sprites.queue",
                if queued { "Remove clip" } else { "Queue clip" },
                queued,
                move |s| player(s).schedule(!queued),
            ));
        if count > 0 {
            let options = queue
                .iter()
                .map(|&(i, j)| {
                    let c = self.banks[i].info.as_ref().unwrap();
                    (
                        format!("{i}:{j}"),
                        format!("{} · {}", c.group, c.animations[j].name),
                    )
                })
                .collect();
            line = line
                .child(
                    select(
                        "sprites.queued",
                        format!("{count} queued"),
                        options,
                        |s, v| {
                            if let Some((i, j)) = v
                                .split_once(':')
                                .and_then(|(i, j)| Some((i.parse().ok()?, j.parse().ok()?)))
                            {
                                update(s, |p, r| p.choose(i, j, r));
                            }
                        },
                    )
                    .w(113.),
                )
                .child(button("sprites.clear_queue", "Clear", false, |s| {
                    let p = player(s);
                    for k in p.queued() {
                        p.project.queue.remove(&(p.sides[1], k));
                    }
                }));
        }
        line = line.child(spacer()).child(primary(
            "sprites.pack",
            if count > 0 {
                "Pack queue"
            } else {
                "Pack character"
            },
            export::build_pack,
        ));
        let mut tools = col().gap(6.).child(line);
        if expanded {
            let edit = self.frame_edit(self.frame);
            let d = self.duration(self.frame);
            let dx = edit.map_or(0, |e| e.dx);
            let dy = edit.map_or(0, |e| e.dy);
            let [w, h] = self.sheet.frames[self.frame].size.map(|x| {
                if self.sides[1] == ORIGINAL {
                    x / self.sheet.scale
                } else {
                    x
                }
            });
            let controls = toolbar()
                .child(txt(format!("{d} ms"), 12., TEXT))
                .child(
                    slider("sprites.ms", d as f32, 1., 2000., |s, v| {
                        update(s, |p, r| {
                            p.set_edit(r, |e| e.duration = Some(v.round() as u32))
                        })
                    })
                    .min_w(0.)
                    .grow(1.),
                )
                .child(txt(format!("X {dx}"), 12., TEXT))
                .child(
                    slider("sprites.dx", dx as f32, -64., 64., |s, v| {
                        update(s, |p, r| p.set_edit(r, |e| e.dx = v.round() as i32))
                    })
                    .min_w(0.)
                    .grow(1.),
                )
                .child(txt(format!("Y {dy}"), 12., TEXT))
                .child(
                    slider("sprites.dy", dy as f32, -64., 64., |s, v| {
                        update(s, |p, r| p.set_edit(r, |e| e.dy = v.round() as i32))
                    })
                    .min_w(0.)
                    .grow(1.),
                );
            tools = tools.child(controls).child(
                toolbar()
                    .child(button(
                        "sprites.replace",
                        format!("PNG {w}×{h}"),
                        edit.is_some_and(|e| e.image.is_some()),
                        move |s| {
                            player(s).deadline = None;
                            #[cfg(target_arch = "wasm32")]
                            player(s).pick_png(w, h);
                            #[cfg(not(target_arch = "wasm32"))]
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("PNG", &["png"])
                                .pick_file()
                            {
                                match replacement(&path, w, h) {
                                    Ok(image) => update(s, |p, r| p.replace(r, image)),
                                    Err(error) => s.error(error),
                                }
                            }
                        },
                    ))
                    .child(button("sprites.revert", "Reset", false, |s| {
                        update(s, |p, r| {
                            p.deadline = None;
                            p.project.edits.remove(&(p.sides[1], p.selected, p.frame));
                            p.refresh(r);
                        })
                    }))
                    .child(
                        txt(
                            if self.banks[self.selected].folder.starts_with("enemy_") {
                                "Enemy offsets and timing stay in the project."
                            } else {
                                "Hero offsets ±32 px · mount --pack motion/offsets.pk4"
                            },
                            12.,
                            MUTED,
                        )
                        .min_w(0.)
                        .truncate(),
                    ),
            );
        }
        tools
    }
}

pub(super) fn replacement(path: &Path, w: u32, h: u32) -> Result<RgbaImage, String> {
    let bytes = crate::storage::read(path).map_err(|e| e.to_string())?;
    let reader =
        image::ImageReader::with_format(std::io::Cursor::new(&bytes), image::ImageFormat::Png);
    if reader.into_dimensions().ok() != Some((w, h)) {
        return Err(format!("Expected a {w} × {h} full-canvas PNG"));
    }
    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .map(|image| image.into_rgba8())
        .map_err(|e| e.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn draft_follows_the_edited_alias_and_stays_with_its_edition() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut banks = vec![];
    let mut sheets = serde_json::Map::new();
    for bank in ["actor_one", "actor_two"] {
        let folder = format!("{bank}-s0");
        let frames = root.join("frames").join(&folder);
        let source = root
            .join("work/t2-prepared/sprites")
            .join(bank)
            .join("s0_frames");
        fs::create_dir_all(&frames).unwrap();
        fs::create_dir_all(&source).unwrap();
        RgbaImage::new(1, 1).save(source.join("0000.png")).unwrap();
        RgbaImage::new(4, 4).save(frames.join("0000.png")).unwrap();
        let tag = json!({"name":"Walk","from":0,"to":0,"aliases":2,"canonical":"actor_one-s0#0"});
        let doc = json!({"id":folder,"scale":4,"tags":[tag],"frames":[{"file":"0000.png","name":"Frame","duration":80,"size":[4,4],"offset":[0,0]}]});
        fs::write(frames.join("frames.json"), doc.to_string()).unwrap();
        banks.push(json!({"folder":folder,"id":folder}));
        sheets.insert(
            folder,
            json!({"character":"Actor","group":"Field","bank":bank,"animations":[tag]}),
        );
    }
    fs::write(root.join("frames/index.json"), json!(banks).to_string()).unwrap();
    fs::write(
        root.join("characters.json"),
        json!({"version":1,"sheets":sheets}).to_string(),
    )
    .unwrap();
    let mut panel = super::Sprites::new(&crate::Project {
        root: root.into(),
        mods: root.into(),
        python: "python".into(),
    });
    assert!(panel.open_sheet("actor_two-s0"));
    assert!(!panel.open_sheet("absent"));
    let p = panel.player.as_mut().unwrap();
    p.set_edit(root, |e| {
        e.duration = Some(145);
        e.dx = 1;
        e.image = Some(RgbaImage::new(4, 4));
    });
    assert_eq!(p.duration(0), 145);
    assert_eq!(p.queued(), [(1, 0)]);
    assert!(p.pair.is_ok());
    p.sides.swap(0, 1);
    assert_eq!(p.duration(0), 80);
    assert!(p.queued().is_empty());
    p.sides.swap(0, 1);
    p.schedule(false);
    use base64::{Engine, engine::general_purpose::STANDARD};
    let web: serde_json::Value =
        serde_json::from_slice(&p.recipe().unwrap().payload().unwrap()).unwrap();
    let edit = &web["edits"]["actor_two-s0:0"];
    assert_eq!(edit["duration"], 145);
    assert_eq!(edit["dx"], 1);
    assert!(edit.get("pngFile").is_none());
    let bytes = STANDARD.decode(edit["png"].as_str().unwrap()).unwrap();
    assert_eq!(
        image::load_from_memory(&bytes).unwrap().into_rgba8(),
        RgbaImage::new(4, 4)
    );
    assert_eq!(web["clips"], json!(["actor_two-s0#0"]));
    assert_eq!(web["edition"], super::BICUBIC);

    let output = root.join("workshop");
    p.recipe().unwrap().save(&output).unwrap();
    let doc: serde_json::Value = super::read(&output.join("recipe.json")).unwrap();
    assert_eq!(doc["clips"], json!(["actor_two-s0#0"]));
    assert_eq!(
        doc["edits"]["actor_two-s0:0"],
        json!({"duration":145,"dx":1,"dy":0,"pngFile":"0.png"})
    );
    assert!(replacement(&output.join("0.png"), 1, 1).is_err());
    assert!(replacement(&output.join("recipe.json"), 4, 4).is_err());
    assert!(replacement(&output.join("0.png"), 4, 4).is_ok());
    assert_eq!(
        image::image_dimensions(output.join("0.png")).unwrap(),
        (4, 4)
    );
}
