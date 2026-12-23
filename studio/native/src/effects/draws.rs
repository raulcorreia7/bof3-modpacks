//! Recorded GPU uploads, palette samples and the actual replacement PNGs.
use super::{Card, Effects, Mode, catalog::PaletteBank};
use crate::{EDITIONS, Tab, label, media::comparison, storage, ui::*};
use rune::{El, Pixels, col};
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
};

/// Reverse the verified draw index for texture search. A key can belong to
/// several casts or occur more than once at different UV coordinates.
pub(crate) fn spell_keys(root: &Path) -> HashMap<String, Vec<(u16, String)>> {
    let mut keys = HashMap::<String, Vec<(u16, String)>>::new();
    if !storage::is_file(root.join("spells/draws.json")) {
        return keys;
    }
    let Ok(cards) = super::catalog::spells(root) else {
        return keys;
    };
    let review = Review::new(root);
    for card in &cards {
        let Some(id) = card.cast_id else { continue };
        for (_, draw) in review.cells(card).filter(|(_, draw)| draw.valid()) {
            let linked = keys.entry(draw.key.clone()).or_default();
            if linked.last().is_none_or(|(last, _)| *last != id) {
                linked.push((id, card.name.clone()));
            }
        }
    }
    keys
}

#[derive(Deserialize, Default)]
struct Index {
    casts: HashMap<u16, Report>,
}

#[derive(Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
enum Report {
    Matched { banks: Vec<Bank> },
    NoUpload,
    Unmatched,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Bank {
    slot: u16,
    palette_slot: u16,
    depth: u8,
    clut: [u16; 2],
    page: [u16; 2],
    draws: Vec<Draw>,
}

impl Bank {
    fn palette(&self) -> PaletteBank {
        PaletteBank {
            slot: self.palette_slot,
            texture_slot: self.slot,
            index: self.clut[0],
            row: self.clut[1],
            depth: self.depth,
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Draw {
    key: String,
    pack: String,
    width: u16,
    height: u16,
    uv: [u16; 2],
    stp: u32,
}

impl Draw {
    fn valid(&self) -> bool {
        let Some((size, hash)) = self.key.split_once('-') else {
            return false;
        };
        let Some(group) = self.pack.strip_prefix("faithful-") else {
            return false;
        };
        !group.is_empty()
            && group
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            && hash.len() == 16
            && hash.bytes().all(|c| c.is_ascii_hexdigit())
            && self.width > 0
            && self.height > 0
            && size == format!("{}x{}", self.width, self.height)
    }

    fn original(&self, root: &Path) -> PathBuf {
        root.join("originals")
            .join(&self.pack)
            .join(format!("{}.png", self.key))
    }

    fn output(&self, root: &Path, edition: &str) -> PathBuf {
        let pack = self.pack.replacen("faithful", edition, 1);
        root.join("editions")
            .join(edition)
            .join("upscaled")
            .join(pack)
            .join(format!("{}.png", self.key))
    }

    fn image(&self, path: PathBuf, scale: u32) -> Result<Pixels, String> {
        let pixels = load(&path)?;
        let size = (
            u32::from(self.width) * scale,
            u32::from(self.height) * scale,
        );
        if pixels.size() != size {
            return Err(format!("Expected {} × {} for {}", size.0, size.1, self.key));
        }
        Ok(pixels)
    }
}

#[derive(Deserialize)]
struct Sample {
    id: String,
    sample: usize,
    slot: u16,
    clut: [u16; 2],
    depth: u8,
    page: [u16; 2],
    index: u16,
}

fn read<T: DeserializeOwned + Default>(path: PathBuf) -> Result<T, String> {
    match storage::read(&path) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).map_err(|e| format!("{} · {e}", path.display()))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(format!("{} · {e}", path.display())),
    }
}

pub(super) struct Review {
    root: PathBuf,
    index: Result<Index, String>,
    samples: Result<HashMap<u16, Vec<Sample>>, String>,
    pub(super) selected: usize,
    edition: String,
    installed: Vec<&'static str>,
}

impl Review {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.into(),
            index: read(root.join("spells/draws.json")),
            samples: read(root.join("palettes/spells.json")),
            ..Self::empty()
        }
    }

    pub fn empty() -> Self {
        Self {
            root: PathBuf::new(),
            index: Ok(Index::default()),
            samples: Ok(HashMap::new()),
            selected: 0,
            edition: "revamp".into(),
            installed: vec![],
        }
    }

    fn report(&self, card: &Card) -> Option<&Report> {
        self.index.as_ref().ok()?.casts.get(&card.cast_id?)
    }

    pub fn cells(&self, card: &Card) -> impl Iterator<Item = (&Bank, &Draw)> {
        let banks = match self.report(card) {
            Some(Report::Matched { banks }) => banks.as_slice(),
            _ => &[],
        };
        banks
            .iter()
            .flat_map(|bank| bank.draws.iter().map(move |d| (bank, d)))
    }

    fn sample(&self, card: &Card, bank: PaletteBank, page: Option<[u16; 2]>) -> Option<&Sample> {
        let id = format!("bmagic_{}_slot{}", card.family.to_lowercase(), bank.slot);
        self.samples
            .as_ref()
            .ok()?
            .get(&card.cast_id?)?
            .iter()
            .find(|s| {
                s.id == id
                    && s.slot == bank.texture_slot
                    && s.depth == bank.depth
                    && matches!(s.depth, 4 | 8)
                    && s.clut == [bank.index, bank.row]
                    && page.is_none_or(|p| p == s.page)
                    && s.index >= bank.index
                    && s.index - bank.index < 1 << s.depth
            })
    }

    fn sample_button(sample: &Sample) -> El {
        let id = sample.id.clone();
        let index = sample.sample;
        button(
            "effects.sample",
            format!("Verified palette · {}", sample.index),
            false,
            move |s| {
                if s.palettes.open_sample(&id, index) {
                    s.switch(Tab::Palettes);
                } else {
                    s.error("Verified palette sample unavailable. Check the palette index.");
                }
            },
        )
    }

    pub fn palette_button(&self, card: &Card, bank: PaletteBank, page: Option<[u16; 2]>) -> El {
        if let Some(sample) = self.sample(card, bank, page) {
            return Self::sample_button(sample);
        }
        let id = format!("bmagic_{}_slot{}", card.family.to_lowercase(), bank.slot);
        button("effects.palette", "Open palette", false, move |s| {
            if s.palettes
                .open_bank(&id, usize::from(bank.index), bank.depth)
            {
                s.switch(Tab::Palettes);
            } else {
                s.error("Palette bank unavailable. Check the project’s palette index.");
            }
        })
    }
}

impl Effects {
    pub(super) fn select_edition(&mut self, edition: String) {
        self.draws.edition = edition;
        self.open_draw(self.draws.selected);
    }

    pub(super) fn draw_toolbar(&self, mut top: El, card: &Card) -> El {
        let review = &self.draws;
        if let Some(error) = review
            .index
            .as_ref()
            .err()
            .or_else(|| review.samples.as_ref().err())
        {
            top = top.child(txt(error, 12., DANGER).min_w(0.).truncate_fade());
        }
        if matches!(self.mode, Mode::Live | Mode::Video | Mode::Capture)
            && let Some(sample) = card
                .art
                .iter()
                .filter_map(|art| art.palette)
                .find_map(|bank| review.sample(card, bank, None))
        {
            top = top.child(Review::sample_button(sample));
        }
        match review.report(card) {
            Some(Report::Matched { .. }) => {
                let Some(index) = self.matching_draw(card) else {
                    return top.child(txt("No recorded draw for this CLUT", 12., MUTED));
                };
                top.child(button(
                    "effects.textures",
                    format!("Draw textures · {}", review.cells(card).count()),
                    self.mode == Mode::Textures,
                    move |s| s.effects.open_draw(index),
                ))
            }
            Some(Report::NoUpload) => top.child(txt("No spell texture uploaded", 12., MUTED)),
            Some(Report::Unmatched) => top.child(txt("No matched draw texture", 12., MUTED)),
            None => top,
        }
    }

    pub(super) fn matching_draw(&self, card: &Card) -> Option<usize> {
        match self.mode {
            Mode::Textures => Some(self.draws.selected),
            Mode::Source | Mode::Edited => {
                let palette = card.art.get(self.variant)?.palette?;
                let matches = |(bank, _): (&Bank, &Draw)| bank.palette() == palette;
                let selected = self.draws.selected;
                if self.draws.cells(card).nth(selected).is_some_and(matches) {
                    Some(selected)
                } else {
                    self.draws.cells(card).position(matches)
                }
            }
            _ => Some(0),
        }
    }

    pub(super) fn open_draw(&mut self, index: usize) {
        let Some(card) = self.current() else { return };
        let Some((bank, draw)) = self.draws.cells(card).nth(index) else {
            return;
        };
        if !draw.valid() {
            #[cfg(target_arch = "wasm32")]
            {
                self.images = None;
            }
            self.stop_playback();
            self.mode = Mode::Textures;
            self.draws.selected = index;
            self.draws.installed.clear();
            self.reference = None;
            self.preview = Some(Err("Invalid draw key or archive name.".into()));
            return;
        }
        let variant = card
            .art
            .iter()
            .position(|art| art.palette == Some(bank.palette()))
            .unwrap_or_default();
        let root = &self.draws.root;
        let editions = EDITIONS
            .into_iter()
            .filter(|id| storage::is_file(draw.output(root, id)))
            .collect::<Vec<_>>();
        let edition = editions
            .iter()
            .find(|&&id| id == self.draws.edition)
            .or(editions.first())
            .copied();
        #[cfg(target_arch = "wasm32")]
        let paths = (draw.original(root), edition.map(|id| draw.output(root, id)));
        let original = draw.image(draw.original(root), 1);
        let replacement = edition.map(|id| draw.image(draw.output(root, id), 4));
        self.stop_playback();
        self.mode = Mode::Textures;
        self.fit_draw &= self.variant == variant;
        self.variant = variant;
        self.draws.selected = index;
        self.draws.installed = editions;
        if let Some(id) = edition {
            self.draws.edition = id.into();
        }
        #[cfg(target_arch = "wasm32")]
        if self.fetch_images([Some(&paths.0), paths.1.as_ref()]) {
            return;
        }
        self.reference = Some(original);
        self.preview = replacement;
    }

    pub(super) fn draw_view(&self, card: &Card, pane: El, stage: El) -> El {
        let review = &self.draws;
        let Some((bank, draw)) = review.cells(card).nth(review.selected) else {
            return pane;
        };
        if !draw.valid() {
            return pane.child(stage.child(self.image(self.preview.as_ref())));
        }
        let choices = review
            .cells(card)
            .enumerate()
            .map(|(i, (bank, d))| {
                (
                    i.to_string(),
                    format!(
                        "{} · Slot {} · {} · UV {},{}",
                        i + 1,
                        bank.slot,
                        d.key,
                        d.uv[0],
                        d.uv[1]
                    ),
                )
            })
            .collect::<Vec<_>>();
        let current = choices[review.selected].1.clone();
        let mut options = toolbar().child(
            select("effects.draw", current, choices, |s, index| {
                if let Ok(index) = index.parse() {
                    s.effects.open_draw(index);
                }
            })
            .grow(1.)
            .min_w(0.),
        );
        let mut visual = self.image(self.reference.as_ref());
        let legacy = draw.original(&review.root);
        let input = legacy.clone();
        let mut buttons = toolbar()
            .child(review.palette_button(card, bank.palette(), Some(bank.page)))
            .child(col().grow(1.))
            .child(button("effects.legacy", "Open Legacy", false, move |s| {
                s.open(&legacy)
            }));
        if let Some(variant) = &self.preview {
            let editions = review
                .installed
                .iter()
                .map(|&id| (id.into(), label(id).into()))
                .collect();
            options = options.child(
                select(
                    "effects.edition",
                    label(&review.edition),
                    editions,
                    |s, id| {
                        s.effects.select_edition(id);
                    },
                )
                .w(159.),
            );
            let title = format!("{} 4×", label(&review.edition));
            visual = comparison(visual, self.image(Some(variant)), "Legacy 1×", &title);
            let output = draw.output(&review.root, &review.edition);
            buttons = buttons.child(button("effects.replacement", "Open 4×", false, move |s| {
                s.open(&output)
            }));
        } else {
            options = options.child(txt("Legacy only · No edition installed", 12., GOLD));
        }
        if matches!(self.preview, Some(Ok(_))) && matches!(self.reference, Some(Ok(_))) {
            let key = draw.key.clone();
            let edition = review.edition.clone();
            buttons = buttons.child(button(
                "effects.draw.edit",
                "Edit texture",
                false,
                move |s| {
                    if crate::textures::Textures::open_key(s, &key, &edition) {
                        s.switch(Tab::Textures);
                    } else {
                        s.error("Render key unavailable in the texture catalog.");
                    }
                },
            ));
        }
        buttons = buttons.child(button(
            "effects.draw.workflow",
            "Workflows",
            false,
            move |s| {
                s.workflows.set_input(input.clone());
                s.switch(Tab::Workflows);
            },
        ));
        let caption = format!(
            "{} · {} bit · CLUT {}, {} · {} STP pixels",
            draw.pack, bank.depth, bank.clut[0], bank.clut[1], draw.stp
        );
        pane.child(options)
            .child(stage.child(visual))
            .child(txt(caption, 13., ACCENT))
            .child(buttons)
            .child(txt(
                "Isolated draw texture. Game captures show blending, movement and lighting.",
                12.,
                MUTED,
            ))
    }
}

#[test]
#[ignore = "requires BOF3_MODPACKS_ROOT with a published cast catalog"]
fn published_recordings_and_verified_banks_match_their_direct_ids() {
    let root = crate::test_root();
    let cards = super::catalog::spells(&root).unwrap();
    let casts: serde_json::Value = read(root.join("casts/index.json")).unwrap();
    let recordings = casts["casts"].as_array().unwrap();
    assert!(!recordings.is_empty());
    let review = Review::new(&root);
    let samples = review.samples.as_ref().unwrap();
    let index = review.index.as_ref().unwrap();
    let mut matched = 0;
    let mut linked = 0;
    for cast in recordings {
        let id = cast["id"].as_u64().unwrap() as u16;
        let card = cards
            .iter()
            .find(|c| c.code == format!("#{id:03}"))
            .unwrap();
        let path = root.join("casts").join(cast["path"].as_str().unwrap());
        assert_eq!(card.capture.as_ref().unwrap().0, path);
        assert!(path.is_file());
        if let Some(clip) = cast["clip"].as_str() {
            assert_eq!(
                card.clip.as_ref().unwrap().original,
                root.join("casts").join(clip)
            );
        }
        if cast["proof"].is_null() {
            assert!(card.cast_id.is_none());
            continue;
        }
        assert_eq!(card.cast_id, Some(id));
        assert_eq!(
            card.family,
            Path::new(cast["archive"].as_str().unwrap())
                .file_stem()
                .unwrap()
                .to_str()
                .unwrap()
        );
        if review.cells(card).next().is_some() {
            matched += 1;
            assert!(review.cells(card).all(|(_, d)| d.valid()));
            assert!(
                review
                    .cells(card)
                    .all(|(bank, _)| card.art.iter().any(|a| a.palette == Some(bank.palette())))
            );
        }
        for sample in samples.get(&id).into_iter().flatten() {
            assert!(card.art.iter().filter_map(|a| a.palette).any(|bank| {
                review
                    .sample(card, bank, None)
                    .is_some_and(|p| p.id == sample.id && p.sample == sample.sample)
            }));
            if !index.casts.is_empty() {
                assert!(review.cells(card).any(|(b, _)| {
                    review
                        .sample(card, b.palette(), Some(b.page))
                        .is_some_and(|p| p.id == sample.id && p.sample == sample.sample)
                }));
            }
            linked += 1;
        }
    }
    if cards.iter().any(|c| c.cast_id.is_some()) {
        assert_eq!(
            matched,
            index
                .casts
                .values()
                .filter(|r| matches!(r, Report::Matched { .. }))
                .count()
        );
        assert_eq!(linked, samples.values().map(Vec::len).sum::<usize>());
    }
    eprintln!(
        "{} recordings, {matched} textured casts, {linked} linked samples, {} unique keys",
        recordings.len(),
        spell_keys(&root).len()
    );
}
