//! Normalize the extracted spell index, observed casts and item cutouts.
use crate::{media::CastTicks, storage};
use serde::Deserialize;
use std::path::{Component, Path, PathBuf};

#[derive(Deserialize)]
struct Spells {
    effects: Vec<Effect>,
    unassigned: Vec<Ability>,
}
#[derive(Deserialize)]
struct Effect {
    archive: String,
    abilities: Vec<Ability>,
    textures: Vec<Texture>,
}
#[derive(Deserialize)]
struct Ability {
    id: u16,
    name: String,
    selection: u16,
}
#[derive(Deserialize)]
struct Texture {
    slot: u16,
    position: Option<[u16; 2]>,
    path: String,
    views: Vec<View>,
    preview: Option<String>,
}
#[derive(Deserialize)]
struct View {
    path: String,
    depth: u8,
    clut: [u16; 2],
    palette_slot: Option<u16>,
    source: Option<String>,
    observed: Option<Observation>,
}

#[derive(Deserialize)]
struct Observation {
    draws: u32,
    #[serde(default)]
    regions: Vec<[u32; 4]>,
}

impl Observation {
    fn bounds(&self) -> Option<[u32; 4]> {
        let [mut left, mut top, _, _] = *self.regions.first()?;
        let (mut right, mut bottom) = (left, top);
        for &[x, y, w, h] in &self.regions {
            if w == 0 || h == 0 {
                return None;
            }
            left = left.min(x);
            top = top.min(y);
            right = right.max(x.checked_add(w)?);
            bottom = bottom.max(y.checked_add(h)?);
        }
        Some([left, top, right - left, bottom - top])
    }
}
#[derive(Deserialize, Default)]
struct Casts {
    casts: Vec<Cast>,
    #[serde(default)]
    missing: Vec<Unavailable>,
    #[serde(default)]
    unsupported: Vec<Unavailable>,
}

#[derive(Deserialize)]
struct Unavailable {
    id: Option<u16>,
    #[serde(default)]
    ids: Vec<u16>,
    archive: Option<String>,
    reason: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Cast {
    id: u16,
    name: String,
    selection: u16,
    archive: String,
    declared_archive: Option<String>,
    proof: Option<String>,
    resolved_id: Option<u16>,
    resolved_selection: Option<u16>,
    resolved_name: Option<String>,
    caster: Option<String>,
    #[serde(default)]
    ids: Vec<u16>,
    path: String,
    thumbnail: Option<String>,
    tick: u32,
    first_tick: Option<u32>,
    stride: Option<u32>,
    clip: Option<String>,
    variants: Option<Variants>,
    frames: Option<u32>,
    effect_frames: Option<u32>,
    fps: Option<f64>,
}

#[derive(Deserialize)]
struct Variants {
    original: Option<String>,
    revamp: Option<String>,
}

#[derive(Clone)]
pub struct Clip {
    pub original: PathBuf,
    pub revamp: Option<PathBuf>,
    pub timing: Option<(f64, u32)>,
    pub ticks: Option<CastTicks>,
}

impl Cast {
    fn matches(&self, effect: &Effect, ability: &Ability) -> bool {
        if self.selection != ability.selection {
            return false;
        }
        let Some(proof) = &self.proof else {
            // The first catalog recorded one cast per archive and selection.
            return self.resolved_id.is_none()
                && self.archive == effect.archive
                && (self.id == ability.id || self.ids.contains(&ability.id));
        };
        let token = |field: &str| {
            proof
                .split_ascii_whitespace()
                .find_map(|s| s.strip_prefix(field))
        };
        self.id == ability.id
            && self.declared_archive.as_ref().unwrap_or(&self.archive) == &effect.archive
            && token("ability=").and_then(|v| v.parse().ok()) == Some(self.id)
            && token("resolved=") == self.resolved_id.map(|id| id.to_string()).as_deref()
    }

    fn caption(&self, ability: &Ability) -> String {
        let kind = if self.proof.is_some() {
            format!(
                "Confirmed #{:03}   ·   {}",
                self.id,
                self.caster.as_deref().unwrap_or("In game")
            )
        } else if self.id == ability.id {
            "Reference still".into()
        } else {
            format!("Shared selection   ·   {} #{:03}", self.name, self.id)
        };
        format!("{kind}   ·   Tick {}", self.tick)
    }

    fn video(&self, dir: &Path) -> Result<Option<Clip>, String> {
        let variants = self.variants.as_ref();
        let original = variants
            .and_then(|v| v.original.as_deref())
            .or(self.clip.as_deref());
        let Some(path) = original else {
            return Ok(None);
        };
        let original = dir.join(relative(path)?);
        if !storage::is_file(&original) {
            return Ok(None);
        }
        let revamp = variants
            .and_then(|v| v.revamp.as_deref())
            .map(relative)
            .transpose()?
            .map(|p| dir.join(p))
            .filter(|p| storage::is_file(p));
        let ticks = self.first_tick.zip(self.stride).zip(self.frames).and_then(
            |((first, stride), frames)| {
                CastTicks::new(first, stride, self.tick, frames, self.effect_frames)
            },
        );
        Ok(Some(Clip {
            original,
            revamp,
            timing: self.fps.zip(self.frames),
            ticks,
        }))
    }
}

impl Casts {
    fn recording<'a>(
        &'a self,
        effect: &Effect,
        ability: &Ability,
        effects: &'a [Effect],
    ) -> Option<(&'a Cast, &'a Effect)> {
        self.casts
            .iter()
            .filter(|cast| cast.matches(effect, ability))
            .filter_map(|cast| {
                let source = effects.iter().find(|e| e.archive == cast.archive)?;
                if let Some(id) = cast.resolved_id {
                    // A randomized action dispatches a different spell. Check
                    // the observed result against the actual archive's table.
                    source.abilities.iter().find(|a| {
                        a.id == id
                            && Some(a.selection) == cast.resolved_selection
                            && Some(&a.name) == cast.resolved_name.as_ref()
                    })?;
                } else if cast.archive != effect.archive {
                    return None;
                }
                Some((cast, source))
            })
            .min_by_key(|(cast, _)| (cast.proof.is_none(), cast.id != ability.id))
    }

    fn unavailable(&self, effect: &Effect, ability: Option<&Ability>) -> Option<&str> {
        self.missing
            .iter()
            .chain(&self.unsupported)
            .find(|entry| {
                let archive = entry.archive.as_deref();
                if let Some(a) = ability {
                    (entry.id == Some(a.id) || entry.ids.contains(&a.id))
                        && archive.is_none_or(|value| value == effect.archive)
                } else {
                    archive == Some(effect.archive.as_str())
                        && entry.id.is_none()
                        && entry.ids.is_empty()
                }
            })?
            .reason
            .as_deref()
    }
}
#[derive(Deserialize)]
struct Item {
    id: u16,
    category: usize,
    name: String,
    path: String,
    source: String,
    cell: u16,
    original: Option<String>,
    faithful: Option<String>,
}

pub const CATEGORIES: [&str; 5] = ["Supplies", "Weapons", "Armor", "Accessories", "Key items"];

#[derive(Clone)]
pub struct Artwork {
    pub position: Option<[u16; 2]>,
    pub label: String,
    pub source: PathBuf,
    pub edit: PathBuf,
    pub pair: Option<DrawPair>,
    pub palette: Option<PaletteBank>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DrawPair {
    pub raw: usize,
    pub draw: usize,
    pub bounds: Option<[u32; 4]>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PaletteBank {
    pub slot: u16,
    pub texture_slot: u16,
    pub index: u16,
    pub row: u16,
    pub depth: u8,
}

pub struct Card {
    pub name: String,
    pub code: String,
    pub family: String,
    pub detail: String,
    pub cast_id: Option<u16>,
    pub clip: Option<Clip>,
    pub faithful: Option<PathBuf>,
    pub cutout: Option<PathBuf>,
    thumb: Option<PathBuf>,
    pub capture: Option<(PathBuf, String)>,
    pub art: Vec<Artwork>,
    pub master: Option<PathBuf>,
    pub search: String,
}

impl Card {
    pub fn thumbnail(&self) -> Option<&Path> {
        self.thumb
            .as_deref()
            .or(self.faithful.as_deref())
            .or_else(|| self.capture.as_ref().map(|(p, _)| p.as_path()))
            .or_else(|| self.art.first().map(|a| a.source.as_path()))
    }
}

fn read<T: serde::de::DeserializeOwned>(dir: &Path) -> Result<T, String> {
    let path = dir.join("index.json");
    let bytes = storage::read(&path).map_err(|e| format!("{} · {e}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{} · {e}", path.display()))
}

fn relative(value: &str) -> Result<&Path, String> {
    let path = Path::new(value);
    if value.is_empty() || !path.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(format!("Invalid index path {value}"));
    }
    Ok(path)
}

pub fn items(root: &Path) -> Result<Vec<Card>, String> {
    let dir = root.join("items");
    read::<Vec<Item>>(&dir)?
        .into_iter()
        .map(|item| {
            let family = CATEGORIES
                .get(item.category)
                .ok_or("Unknown item category")?
                .to_string();
            let code = format!("{}/{}", item.category, item.id);
            let file = format!("{code}.png");
            let variant = |name: Option<&str>, folder: &str| -> Result<Option<PathBuf>, String> {
                let path = match name {
                    Some(name) => dir.join(relative(name)?),
                    None => dir.join(folder).join(&file),
                };
                Ok(storage::is_file(&path).then_some(path))
            };
            let original = variant(item.original.as_deref(), "original")?;
            let faithful = variant(item.faithful.as_deref(), "faithful")?;
            let cutout = variant(None, "preview")?;
            let source = dir.join(relative(&item.path)?);
            let master = dir.join(relative(&item.source)?);
            let stem = master.file_stem().unwrap_or_default().to_string_lossy();
            let detail = format!(
                "8 × 8 original   ·   32 × 32 replacement   ·   {stem}.svg cell {}",
                item.cell + 1
            );
            let search = format!("{} {family} {code} {stem}", item.name).to_lowercase();
            Ok(Card {
                name: item.name,
                code,
                family,
                detail,
                search,
                cast_id: None,
                clip: None,
                faithful,
                cutout,
                thumb: None,
                capture: original.map(|p| (p, "Legacy · extracted sprite".into())),
                art: vec![Artwork {
                    position: None,
                    label: "Experimental redraw · editable RGBA".into(),
                    source,
                    edit: root.join("edits/items").join(file),
                    pair: None,
                    palette: None,
                }],
                master: Some(master),
            })
        })
        .collect()
}

fn artwork(root: &Path, textures: &[Texture]) -> Result<Vec<Artwork>, String> {
    let mut art = Vec::new();
    for texture in textures {
        let mut views = texture.views.iter().collect::<Vec<_>>();
        let first = texture.preview.as_ref().unwrap_or(&texture.path);
        views.sort_by_key(|v| {
            (
                &v.path != first,
                v.observed.is_none(),
                v.path != texture.path,
            )
        });
        let base = art.len();
        for view in &views {
            let path = relative(&view.path)?;
            let [x, y] = view.clut;
            if let Some(raw) = &view.source {
                relative(raw)?;
            }
            let palette = view.palette_slot.map(|slot| PaletteBank {
                slot,
                texture_slot: texture.slot,
                index: x,
                row: y,
                depth: view.depth,
            });
            let kind = view.observed.as_ref().map_or_else(
                || "Raw CLUT".to_string(),
                |o| format!("Draw regions · {} draws", o.draws),
            );
            art.push(Artwork {
                position: texture.position,
                label: format!(
                    "{kind} · Slot {} · {} bit · {x}, {y}",
                    texture.slot, view.depth
                ),
                source: root.join("spells").join(path),
                pair: None,
                palette,
                edit: root
                    .join("edits/spells")
                    .join(path.strip_prefix("textures").unwrap_or(path)),
            })
        }
        // A shared image can occur under several uploads or CLUTs. Resolve
        // both directions within this upload, retaining the exact bank.
        for (i, view) in views.iter().enumerate() {
            let Some(observation) = &view.observed else {
                continue;
            };
            let Some(j) = views.iter().position(|v| {
                v.observed.is_none()
                    && Some(&v.path) == view.source.as_ref()
                    && v.clut == view.clut
                    && v.depth == view.depth
                    && v.palette_slot == view.palette_slot
            }) else {
                continue;
            };
            let pair = DrawPair {
                raw: base + j,
                draw: base + i,
                bounds: observation.bounds(),
            };
            art[pair.raw].pair = Some(pair);
            art[pair.draw].pair = Some(pair);
        }
    }
    Ok(art)
}

pub fn spells(root: &Path) -> Result<Vec<Card>, String> {
    let Spells {
        mut effects,
        unassigned,
    } = read(&root.join("spells"))?;
    let dir = root.join("casts");
    let casts = if storage::exists(dir.join("index.json")) {
        read::<Casts>(&dir)?
    } else {
        Casts::default()
    };
    if !unassigned.is_empty() {
        effects.push(Effect {
            archive: String::new(),
            abilities: unassigned,
            textures: vec![],
        });
    }
    let mut cards = Vec::new();
    for effect in &effects {
        let count = effect.abilities.len();
        // Preserve numbered archives without a dispatch row, including KAIZAR.
        for ability in effect
            .abilities
            .iter()
            .map(Some)
            .chain((count == 0).then_some(None))
        {
            let recording = ability.and_then(|a| casts.recording(effect, a, &effects));
            let source = recording.map_or(effect, |(_, actual)| actual);
            let family = source.family().to_owned();
            let (capture, clip) = match (recording, ability) {
                (Some((cast, _)), Some(a)) => (
                    Some((dir.join(relative(&cast.path)?), cast.caption(a))),
                    cast.video(&dir)?,
                ),
                _ => (None, None),
            };
            let (name, code, mut detail) = if let Some(a) = ability {
                let name = if a.name.trim().is_empty() {
                    format!("Ability {:03}", a.id)
                } else {
                    a.name.clone()
                };
                let detail = if let Some((cast, _)) = recording
                    && let (Some(id), Some(name)) = (cast.resolved_id, &cast.resolved_name)
                {
                    format!(
                        "From {} · Selection {} → {name} #{id:03}",
                        effect.family(),
                        a.selection
                    )
                } else if effect.archive.is_empty() {
                    format!("Selection {}   ·   No dedicated archive", a.selection)
                } else {
                    format!(
                        "Selection {}   ·   {} {} in archive",
                        a.selection,
                        count,
                        if count == 1 { "ability" } else { "abilities" }
                    )
                };
                (name, format!("#{:03}", a.id), detail)
            } else {
                (
                    family.clone(),
                    "—".into(),
                    "No direct ability assignment".into(),
                )
            };
            if recording.is_none()
                && let Some(reason) = casts.unavailable(effect, ability)
            {
                detail = reason.to_string();
            }
            let search = format!("{name} {family} {code} {detail}").to_lowercase();
            cards.push(Card {
                name,
                code,
                family,
                detail,
                cast_id: recording
                    .filter(|(cast, _)| cast.proof.is_some())
                    .map(|(cast, _)| cast.id),
                clip,
                faithful: None,
                cutout: None,
                thumb: recording
                    .and_then(|(cast, _)| cast.thumbnail.as_deref())
                    .map(relative)
                    .transpose()?
                    .map(|p| dir.join(p))
                    .filter(|p| storage::is_file(p)),
                capture,
                search,
                art: artwork(root, &source.textures)?,
                master: None,
            });
        }
    }
    Ok(cards)
}

impl Effect {
    fn family(&self) -> &str {
        Path::new(&self.archive)
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or("No archive")
    }
}

#[test]
fn shared_capture_requires_same_archive_and_selection() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    for dir in ["spells", "casts"] {
        std::fs::create_dir(root.join(dir)).unwrap();
    }
    std::fs::write(
        root.join("spells/index.json"),
        r#"{
      "effects":[{"archive":"MAGIC001.EMI","textures":[],"abilities":[
        {"id":1,"name":"First","selection":1},
        {"id":2,"name":"Second","selection":1},
        {"id":3,"name":"Third","selection":2}
      ]}],"unassigned":[]
    }"#,
    )
    .unwrap();
    std::fs::write(
        root.join("casts/index.json"),
        r#"{
      "casts":[{"archive":"MAGIC001.EMI","id":1,"ids":[1,2,3],
                "name":"First","selection":1,"path":"images/001.png","tick":11}]
    }"#,
    )
    .unwrap();
    let cards = spells(root).unwrap();
    assert!(cards[0].clip.is_none());
    let path = root.join("casts/index.json");
    std::fs::write(root.join("casts/a.webm"), []).unwrap();
    let data = std::fs::read_to_string(&path).unwrap().replace(
        r#""tick":11"#,
        r#""tick":11,"firstTick":1,"stride":2,"clip":"a.webm","fps":30.0,"frames":60,"variants":{"revamp":"b.webm"}"#,
    );
    std::fs::write(&path, data).unwrap();
    let cards = spells(root).unwrap();
    assert_eq!(cards[1].clip.as_ref().unwrap().timing, Some((30., 60)));
    assert!(cards[1].clip.as_ref().unwrap().ticks.is_some());
    assert!(cards[0].clip.as_ref().unwrap().revamp.is_none());
    assert!(cards[2].clip.is_none());
    std::fs::write(root.join("casts/b.webm"), []).unwrap();
    let cards = spells(root).unwrap();
    assert!(cards[0].clip.as_ref().unwrap().revamp.is_some());
    assert_eq!(cards.len(), 3);
    assert!(cards[0].capture.is_some());
    assert!(cards[1].capture.as_ref().unwrap().1.contains("First"));
    assert!(cards[2].capture.is_none());
    assert!(relative("../other.png").is_err());
}

#[test]
fn observed_regions_are_preferred_over_raw_palette_guesses() {
    let source: Texture = serde_json::from_str(
        r#"{"slot":1,"path":"textures/a.png","preview":"textures/observed.png","views":[
        {"path":"textures/a.png","depth":4,"clut":[16,506],"palette_slot":7},
        {"path":"textures/observed.png","depth":4,"clut":[16,506],"palette_slot":7,
         "source":"textures/a.png","observed":{"draws":3,"regions":[[10,12,5,6],[9,17,5,4]]}}]}"#,
    )
    .unwrap();
    let views = artwork(Path::new("root"), &[source]).unwrap();
    assert!(views[0].label.starts_with("Draw regions · 3 draws"));
    let palette = views[0].palette.unwrap();
    assert_eq!((palette.slot, palette.index, palette.depth), (7, 16, 4));
    assert_eq!(
        views[0].pair,
        Some(DrawPair {
            raw: 1,
            draw: 0,
            bounds: Some([9, 12, 6, 9])
        })
    );
    assert_eq!(views[0].pair, views[1].pair);
    assert!(views[1].label.starts_with("Raw CLUT"));
}

#[test]
fn matching_draw_requires_the_exact_upload_and_palette() {
    let textures: Vec<Texture> = serde_json::from_str(
        r#"[{"slot":1,"path":"a.png","views":[
           {"path":"a.png","depth":4,"clut":[16,506],"palette_slot":7}]},
         {"slot":2,"path":"a.png","views":[
           {"path":"a.png","depth":4,"clut":[0,506],"palette_slot":7},
           {"path":"a.png","depth":4,"clut":[16,506],"palette_slot":9},
           {"path":"b.png","depth":4,"clut":[16,506],"palette_slot":7,"source":"a.png","observed":{"draws":3}}]}]"#
    ).unwrap();
    assert!(
        artwork(Path::new("root"), &textures)
            .unwrap()
            .iter()
            .all(|v| v.pair.is_none())
    );
}

#[test]
fn faithful_items_keep_legacy_and_redraw_inputs_distinct() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("items");
    for folder in ["original", "faithful", "preview", "media/items"] {
        let d = dir.join(folder).join("0");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("1.png"), []).unwrap();
    }
    std::fs::write(dir.join("index.json"),r#"[{"category":0,"id":1,"name":"Apple","source":"source/supplies.svg","cell":0,"path":"media/items/0/1.png","original":"original/0/1.png","faithful":"faithful/0/1.png"}]"#).unwrap();
    let cards = items(temp.path()).unwrap();
    let item = &cards[0];
    assert_eq!(
        item.thumbnail(),
        Some(dir.join("faithful/0/1.png").as_path())
    );
    assert_eq!(
        item.capture.as_ref().unwrap().0,
        dir.join("original/0/1.png")
    );
    assert_eq!(item.art[0].source, dir.join("media/items/0/1.png"));
    assert_eq!(item.cutout.as_ref().unwrap(), &dir.join("preview/0/1.png"));
    assert_eq!(item.art[0].edit, temp.path().join("edits/items/0/1.png"));
}
