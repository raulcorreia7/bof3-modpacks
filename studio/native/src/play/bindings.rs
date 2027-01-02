//! Named selections are shortcuts for exact texture overrides. Sets never
//! introduce a new recipe layer or change the renderer's lookup scope.
use super::{Arc, BTreeMap, BTreeSet, Deserialize, Page, Path, Pixels, Play, label, load, recipe};
#[cfg(not(target_arch = "wasm32"))]
use crate::storage;
use std::{collections::HashMap, path::PathBuf};

#[path = "bindings_view.rs"]
mod view;

const DRAFT: &str = "draws:selection";

#[cfg(target_arch = "wasm32")]
pub(super) enum Pick {
    Named(String),
    Draws(Vec<String>),
}

fn count_label(count: usize, noun: &str) -> String {
    let suffix = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{suffix}")
}

#[derive(Deserialize)]
struct Manifest {
    version: u8,
    keys: Vec<String>,
    sets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    id: String,
    kind: String,
    name: String,
    keys: Vec<usize>,
    shared: usize,
    sheet: Option<String>,
    clip: Option<usize>,
    frame: Option<usize>,
    #[serde(skip)]
    terms: String,
    #[serde(skip)]
    packs: Vec<usize>,
}

impl Asset {
    fn address(&self) -> Option<String> {
        if let (Some(sheet), Some(clip)) = (&self.sheet, self.clip) {
            return Some(format!("{sheet}#{clip}"));
        }
        self.id.strip_prefix("motion:").map(str::to_owned)
    }

    fn sprite(&self, root: &Path, edition: &str) -> Option<SpriteRequest> {
        let sheet = self.sheet.as_ref()?;
        if sheet.is_empty()
            || !sheet
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return None;
        }
        let folder = root.join("frames").join(sheet);
        let manifest = folder.join("frames.json");
        let images = if edition == "bicubic" {
            folder
        } else {
            root.join("sprite-editions").join(edition).join(sheet)
        };
        Some(SpriteRequest {
            manifest,
            images,
            frame: self.frame?,
        })
    }
}

struct SpriteRequest {
    manifest: PathBuf,
    images: PathBuf,
    frame: usize,
}

impl SpriteRequest {
    fn path(&self, bytes: &[u8]) -> Option<PathBuf> {
        #[derive(Deserialize)]
        struct Sheet {
            frames: Vec<Frame>,
        }
        #[derive(Deserialize)]
        struct Frame {
            file: String,
        }
        // Several timeline steps can share one cropped PNG.
        let manifest: Sheet = serde_json::from_slice(bytes).ok()?;
        let file = &manifest.frames.get(self.frame)?.file;
        if !file
            .strip_suffix(".png")?
            .bytes()
            .all(|b| b.is_ascii_digit())
        {
            return None;
        }
        Some(self.images.join(file))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn read(self) -> Option<Pixels> {
        let bytes = storage::read(&self.manifest).ok()?;
        load(&self.path(&bytes)?).ok()
    }

    #[cfg(target_arch = "wasm32")]
    fn fetch(self) -> crate::web::Job<Pixels> {
        crate::web::Job::spawn(async move {
            let bytes = crate::web::get(&self.manifest).await?;
            let path = self.path(&bytes).ok_or("Missing sprite example")?;
            crate::web::get(&path).await?;
            load(&path)
        })
    }
}

struct Reference {
    index: usize,
    edition: &'static str,
    image: Option<Pixels>,
    #[cfg(target_arch = "wasm32")]
    pending: Option<crate::web::Job<Pixels>>,
}

pub(super) struct Browser {
    assets: Vec<Asset>,
    keys: Vec<String>,
    packs: Vec<String>,
    owners: Vec<usize>,
    kinds: BTreeMap<String, usize>,
    kind: String,
    query: String,
    visible: Vec<usize>,
    generation: u64,
    selected: Option<usize>,
    draw: usize,
    candidate: Option<&'static str>,
    reference: Option<Reference>,
}

fn pixels(key: &str) -> u64 {
    let Some((w, h)) = key.split('-').next().and_then(|d| d.split_once('x')) else {
        return 0;
    };
    u64::from(w.parse::<u32>().unwrap_or_default())
        * u64::from(h.parse::<u32>().unwrap_or_default())
}

impl Browser {
    pub(super) fn read(
        bytes: &[u8],
        packs: &BTreeMap<String, Vec<String>>,
    ) -> Result<Self, String> {
        let Manifest {
            version,
            keys,
            mut sets,
        } = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if version != 1 || sets.is_empty() {
            return Err("Expected a version 1 catalog with named asset sets.".into());
        }
        // Resolve draw owners once. The ID table stays compact even when a
        // draw appears in a character, animation and multiple map sets.
        let lookup = keys
            .iter()
            .enumerate()
            .map(|(i, k)| (k.as_str(), i))
            .collect::<HashMap<_, _>>();
        if lookup.len() != keys.len() {
            return Err("Duplicate draw in the asset catalog.".into());
        }
        let mut owners = vec![usize::MAX; keys.len()];
        for (i, names) in packs.values().enumerate() {
            for name in names {
                if let Some(&key) = lookup.get(name.as_str()) {
                    if owners[key] != usize::MAX {
                        return Err(format!("Multiple archives own draw {name}."));
                    }
                    owners[key] = i;
                }
            }
        }
        let mut ids = BTreeSet::new();
        let mut seen = vec![usize::MAX; keys.len()];
        let mut kinds = BTreeMap::new();
        for (i, asset) in sets.iter_mut().enumerate() {
            if asset.id.is_empty()
                || asset.kind.is_empty()
                || asset.name.is_empty()
                || !ids.insert(&asset.id)
                || asset.keys.is_empty()
                || asset.shared > asset.keys.len()
            {
                return Err(format!("Invalid or duplicate asset set {}.", asset.id));
            }
            let mut used = BTreeSet::new();
            for &key in &asset.keys {
                if key >= keys.len() || seen[key] == i {
                    return Err(format!("Invalid or repeated draw in {}.", asset.name));
                }
                if owners[key] == usize::MAX {
                    return Err(format!(
                        "Draw {} is missing. Refresh the installed edition and asset index.",
                        keys[key]
                    ));
                }
                seen[key] = i;
                used.insert(owners[key]);
            }
            asset.packs = used.into_iter().collect();
            asset.terms = format!(
                "{} {} {} {} {}",
                asset.kind,
                asset.name,
                asset.id,
                asset.id.replace(':', ""),
                asset.sheet.as_deref().unwrap_or_default()
            )
            .to_lowercase();
            *kinds.entry(asset.kind.clone()).or_default() += 1;
        }
        sets.sort_by_cached_key(|a| (a.kind.clone(), a.name.to_lowercase(), a.id.clone()));
        let mut browser = Self {
            assets: sets,
            keys,
            owners,
            kinds,
            packs: packs.keys().cloned().collect(),
            query: String::new(),
            kind: String::new(),
            visible: Vec::new(),
            generation: 0,
            selected: None,
            draw: 0,
            candidate: None,
            reference: None,
        };
        let start = browser
            .assets
            .iter()
            .position(|a| a.id == "actor:ryu-young")
            .or_else(|| browser.assets.iter().position(|a| a.kind == "Character"));
        if start.is_some() {
            browser.kind = "Character".into();
        }
        browser.filter();
        if let Some(start) = start {
            browser.select(start);
        }
        Ok(browser)
    }

    fn filter(&mut self) {
        let literal = self.query.trim();
        let glyph = self.kind == "Letter" && literal.chars().count() == 1;
        let query = literal.to_lowercase();
        let terms = query.split_whitespace().collect::<Vec<_>>();
        let exact = query
            .contains(':')
            .then(|| {
                self.assets
                    .iter()
                    .position(|a| a.id.eq_ignore_ascii_case(&query))
            })
            .flatten();
        if let Some(i) = exact
            && !self.kind.is_empty()
            && self.kind != self.assets[i].kind
        {
            self.kind.clone_from(&self.assets[i].kind);
        }
        self.visible = self
            .assets
            .iter()
            .enumerate()
            .filter(|(_, a)| self.kind.is_empty() || self.kind == a.kind)
            .filter(|(_, a)| {
                if glyph {
                    a.name.split(" · ").next() == Some(literal)
                } else {
                    terms.iter().all(|term| a.terms.contains(term))
                }
            })
            .map(|(i, _)| i)
            .collect();
        // A short ID such as spell:9 can also match spell:96. Never preselect
        // a different set for export when the user has entered the exact ID.
        if let Some(i) = exact
            && let Some(position) = self.visible.iter().position(|&id| id == i)
        {
            self.visible[..=position].rotate_right(1);
        }
        self.generation = self.generation.wrapping_add(1);
        self.selected = None;
        self.candidate = None;
        if let Some(&i) = self.visible.first() {
            self.select(i);
        }
    }

    fn reset_filter(&mut self) {
        if self.kind.is_empty() {
            self.query.clear();
        }
        self.kind.clear();
        self.filter();
    }

    fn select(&mut self, i: usize) {
        self.selected = Some(i);
        let asset = &self.assets[i];
        let largest = |keys: &[usize]| {
            keys.iter()
                .copied()
                .max_by_key(|&k| (pixels(&self.keys[k]), std::cmp::Reverse(k)))
        };
        // Prefer a draw from the selected idle/walk example. The largest
        // piece in an entire actor can be a transient battle flash.
        let example = (asset.kind == "Character")
            .then(|| asset.address())
            .flatten()
            .and_then(|address| {
                let id = format!("motion:{address}");
                self.assets.iter().find(|a| a.id == id)
            })
            .and_then(|a| largest(&a.keys));
        self.draw = example
            .and_then(|key| asset.keys.iter().position(|&k| k == key))
            .or_else(|| {
                largest(&asset.keys).and_then(|key| asset.keys.iter().position(|&k| k == key))
            })
            .unwrap_or_default();
        self.candidate = None;
    }

    fn asset(&self) -> Option<&Asset> {
        self.selected.map(|i| &self.assets[i])
    }

    pub(super) fn has_selection(&self) -> bool {
        self.selected.is_some()
    }

    fn draft(
        &mut self,
        keys: &[String],
        packs: &BTreeMap<String, Vec<String>>,
    ) -> Result<(), String> {
        let mut positions = keys
            .iter()
            .map(|k| (k.as_str(), None))
            .collect::<HashMap<_, _>>();
        if keys.is_empty() || positions.len() != keys.len() {
            return Err("Select distinct texture keys.".into());
        }
        for (i, key) in self.keys.iter().enumerate() {
            if let Some(position) = positions.get_mut(key.as_str()) {
                *position = Some(i);
            }
        }
        // The bindings table omits draws outside named sets. Resolve those
        // directly against the installed edition before adding the draft.
        if positions.values().any(Option::is_none) {
            for (pack, draws) in packs.values().enumerate() {
                for key in draws {
                    if let Some(position) = positions.get_mut(key.as_str())
                        && position.is_none()
                    {
                        *position = Some(self.keys.len());
                        self.keys.push(key.clone());
                        self.owners.push(pack);
                    }
                }
            }
        }
        let keys = keys
            .iter()
            .map(|key| {
                positions[key.as_str()]
                    .filter(|&i| self.owners[i] != usize::MAX)
                    .ok_or_else(|| format!("Missing texture {key}."))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let packs = keys
            .iter()
            .map(|&i| self.owners[i])
            .collect::<BTreeSet<_>>();
        let asset = Asset {
            id: DRAFT.into(),
            kind: "Selection".into(),
            name: "Selected draws".into(),
            keys,
            shared: 0,
            sheet: None,
            clip: None,
            frame: None,
            terms: "selection selected draws draws:selection".into(),
            packs: packs.into_iter().collect(),
        };
        if let Some(slot) = self.assets.iter_mut().find(|a| a.id == DRAFT) {
            *slot = asset;
        } else {
            self.kinds.insert(asset.kind.clone(), 1);
            self.assets.push(asset);
        }
        Ok(())
    }

    pub(super) fn selected_keys(&self) -> Option<Vec<String>> {
        let asset = self.asset().filter(|a| a.id == DRAFT)?;
        Some(asset.keys.iter().map(|&i| self.keys[i].clone()).collect())
    }

    pub(super) fn refresh_reference(&mut self, root: &Path, edition: &'static str) {
        let Some(index) = self.selected else { return };
        if self
            .reference
            .as_ref()
            .is_some_and(|r| r.index == index && r.edition == edition)
        {
            return;
        }
        let request = self.assets[index].sprite(root, edition);
        self.reference = Some(Reference {
            index,
            edition,
            #[cfg(not(target_arch = "wasm32"))]
            image: request.and_then(SpriteRequest::read),
            #[cfg(target_arch = "wasm32")]
            image: None,
            #[cfg(target_arch = "wasm32")]
            pending: request.map(SpriteRequest::fetch),
        });
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn poll_reference(&mut self) -> bool {
        let Some(reference) = &mut self.reference else {
            return false;
        };
        let Some(result) = reference.pending.as_mut().and_then(crate::web::Job::take) else {
            return false;
        };
        reference.pending = None;
        reference.image = result.ok();
        true
    }

    fn disabled<'a>(&'a self, play: &Play) -> BTreeSet<&'a str> {
        self.asset()
            .into_iter()
            .flat_map(|a| a.packs.iter())
            .filter(|&&i| !play.included(&self.packs[i]))
            .map(|&i| self.packs[i].split('-').next().unwrap_or_default())
            .collect()
    }

    fn conflicts(&self, play: &Play) -> bool {
        !play.overrides.is_empty()
            && self.asset().is_some_and(|a| {
                a.packs.iter().any(|&i| {
                    play.overrides
                        .contains_key(&format!("{}-{}.zip", play.edition, self.packs[i]))
                        || play
                            .overrides
                            .contains_key(&format!("{}-{}.pk4", play.edition, self.packs[i]))
                })
            })
    }
}

impl Play {
    pub(crate) fn pin(&self, project: &crate::Project) -> Result<crate::compare::Pin, String> {
        use crate::compare::{Origin, Pin, Source};
        if self.key.is_empty()
            || !self.control.is_empty()
            || !matches!(self.page, Page::Artwork | Page::Sets)
        {
            return Err("Choose a texture or an asset set in Mix & play.".into());
        }
        let edition = self.effective();
        let (id, name, draws) = if self.page == Page::Sets {
            let (id, art) = self.set_for_zip()?;
            let browser = self.bindings.as_ref().ok_or("No asset set selected.")?;
            let asset = browser.asset().ok_or("No asset set selected.")?;
            let draws = asset
                .keys
                .iter()
                .map(|&i| {
                    let key = &browser.keys[i];
                    let style = art.textures.get(key).map_or(self.edition, String::as_str);
                    (key.clone(), style.to_owned())
                })
                .collect();
            (id, asset.name.clone(), draws)
        } else {
            if !self.included(&self.pack)
                || self
                    .overrides
                    .contains_key(&format!("{}-{}.zip", self.edition, self.pack))
                || self
                    .overrides
                    .contains_key(&format!("{}-{}.pk4", self.edition, self.pack))
            {
                return Err(
                    "Enable this archive and remove its local override before pinning.".into(),
                );
            }
            (
                "texture",
                self.key.clone(),
                vec![(self.key.clone(), edition.to_owned())],
            )
        };
        use sha2::{Digest, Sha256};
        let stamp = Sha256::digest(serde_json::to_vec(&draws).map_err(|e| e.to_string())?);
        let id = format!("mix:{id}:{}:{stamp:x}", self.key);
        let pin = if draws.len() == 1 {
            let (source, selected) = self.preview_paths(&project.root, edition);
            Pin::new(id, name, Origin::Layer, Source::File(selected.clone()))
                .original(Source::File(source))
                .modern(Source::File(selected))
        } else {
            let (_, preview) = self
                .preview
                .as_ref()
                .ok_or("Wait for a draw preview before pinning this set.")?;
            Pin::new(id, name, Origin::Layer, Source::Pixels(preview.clone()))
        };
        Ok(pin
            .detail(format!(
                "{} · {}",
                label(edition),
                count_label(draws.len(), "draw")
            ))
            .draws(draws))
    }

    pub fn open_keys(&mut self, keys: Vec<String>) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        if self.bindings.is_none() {
            self.network.target = Some(Pick::Draws(keys));
            self.control = "";
            self.select_page(Page::Sets);
            return Ok(());
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.load_bindings()?;
        let browser = self.bindings.as_mut().ok_or("Asset catalog unavailable.")?;
        browser.selected = None;
        browser.reference = None;
        browser.draft(&keys, &self.packs)?;
        self.open_asset(DRAFT)
    }

    pub fn open_asset(&mut self, id: &str) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        if self.bindings.is_none() {
            self.network.target = Some(Pick::Named(id.to_owned()));
            self.control = "";
            self.select_page(Page::Sets);
            return Ok(());
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.load_bindings()?;
        let b = self.bindings.as_mut().ok_or("Asset catalog unavailable.")?;
        self.page = Page::Sets;
        self.control = "";
        let Some(i) = b.assets.iter().position(|a| a.id == id) else {
            // A stale link must never export the default or previous selection.
            b.kind.clear();
            b.query = id.chars().take(160).collect();
            b.filter();
            b.selected = None;
            b.reference = None;
            return Err(format!("Unknown asset set {}", b.query));
        };
        self.select_draw(|b| {
            b.kind.clone_from(&b.assets[i].kind);
            b.query.clear();
            b.filter();
            b.select(i);
        });
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn load_bindings(&mut self) -> Result<(), String> {
        if self.bindings.is_none() {
            let bytes = storage::read(self.root.join("bindings/index.json"))
                .map_err(|e| format!("Cannot read bindings/index.json · {e}"))?;
            let browser = Browser::read(&bytes, &self.packs)?;
            self.status = format!(
                "{} named sets · Exact draw edits apply in all scenes.",
                browser.assets.len()
            );
            self.bindings = Some(browser);
        }
        Ok(())
    }

    pub(super) fn select_page(&mut self, page: Page) {
        let was_sets = self.page == Page::Sets;
        self.page = page;
        if page == Page::Sets {
            if self.bindings.is_none() {
                #[cfg(not(target_arch = "wasm32"))]
                if let Err(e) = self.load_bindings() {
                    self.status = e;
                    return;
                }
                #[cfg(target_arch = "wasm32")]
                {
                    self.fetch_bindings();
                    return;
                }
            }
            self.select_draw(|_| {});
        } else if was_sets {
            #[cfg(target_arch = "wasm32")]
            {
                self.network.target = None;
            }
            self.cancel_candidate();
            self.refresh_preview();
        }
    }

    pub(super) fn cancel_candidate(&mut self) {
        if let Some(browser) = self.bindings.as_mut() {
            browser.candidate = None;
        }
    }

    pub(super) fn preview_set(&mut self, edition: &str) {
        let candidate = self.installed.iter().copied().find(|&v| v == edition);
        self.select_draw(|b| b.candidate = candidate);
    }

    fn select_draw(&mut self, edit: impl FnOnce(&mut Browser)) {
        let Some(browser) = &mut self.bindings else {
            return;
        };
        let previous = browser.selected;
        edit(browser);
        let Some(asset) = browser.asset() else { return };
        if previous.is_none() && self.export.is_none() {
            self.status = format!("{} · {}", asset.name, count_label(asset.keys.len(), "draw"));
        }
        let draw = asset.keys[browser.draw];
        self.pack.clone_from(&browser.packs[browser.owners[draw]]);
        self.key.clone_from(&browser.keys[draw]);
        let candidate = browser.candidate;
        self.refresh_preview_for(candidate.unwrap_or_else(|| self.effective()));
    }

    pub(super) fn enable_set_groups(&mut self) {
        let Some(browser) = &self.bindings else {
            return;
        };
        let disabled = browser.disabled(self);
        self.status = format!(
            "Enabled groups · {}",
            disabled.iter().copied().collect::<Vec<_>>().join(", ")
        );
        for name in disabled {
            if let Some(on) = self.groups.get_mut(name) {
                *on = true;
            }
        }
        if let Some(asset) = browser.asset() {
            for &i in &asset.packs {
                let part = &browser.packs[i];
                if let Some(group) = part.split('-').next()
                    && let Some(parts) = self.partial.get_mut(group)
                {
                    parts.insert(part.clone());
                }
            }
        }
    }

    pub(super) fn check_preview(&self) -> Result<(), String> {
        if self.page == Page::Sets
            && self
                .bindings
                .as_ref()
                .is_some_and(|b| b.candidate.is_some())
        {
            return Err("Apply your preview or return to Current mix before exporting.".into());
        }
        Ok(())
    }

    pub(super) fn set_for_zip(&self) -> Result<(&str, recipe::Artwork), String> {
        let browser = self
            .bindings
            .as_ref()
            .ok_or("Load the asset catalog first.")?;
        let asset = browser.asset().ok_or("Choose a set to export.")?;
        self.check_preview()?;
        if !browser.disabled(self).is_empty() {
            return Err("Enable all groups in this set before exporting.".into());
        }
        if browser.conflicts(self) {
            return Err(
                "Uncheck local archive overrides in Edits before exporting this set.".into(),
            );
        }
        let groups = asset
            .packs
            .iter()
            .map(|&i| browser.packs[i].clone())
            .collect();
        let textures = asset
            .keys
            .iter()
            .filter_map(|&i| {
                let key = &browser.keys[i];
                let edition = self.choice_for(&browser.packs[browser.owners[i]], key);
                (edition != self.edition).then(|| (key.clone(), edition.to_owned()))
            })
            .collect();
        Ok((&asset.id, self.selected_artwork(groups, textures)))
    }

    pub(super) fn assign_set(&mut self, edition: Option<&str>) -> Result<(), String> {
        let browser = self
            .bindings
            .as_ref()
            .ok_or("Load the asset catalog first.")?;
        let asset = browser.asset().ok_or("Choose an asset set.")?;
        let selected = match edition {
            None => None,
            Some(id) => {
                if !browser.disabled(self).is_empty() {
                    return Err("Enable all groups in this set before applying a treatment.".into());
                }
                if browser.conflicts(self) {
                    return Err(
                        "Uncheck local archive overrides in Edits before applying this set.".into(),
                    );
                }
                Some(
                    self.installed
                        .iter()
                        .copied()
                        .find(|&v| v == id)
                        .ok_or("Choose an installed treatment.")?,
                )
            }
        };
        let textures = Arc::make_mut(&mut self.textures);
        for &i in &asset.keys {
            if let Some(id) = selected {
                textures.insert(browser.keys[i].clone(), id);
            } else {
                textures.remove(&browser.keys[i]);
            }
        }
        self.status = format!(
            "{} · {} · {}",
            asset.name,
            count_label(asset.keys.len(), "draw"),
            selected.map_or("Inherit from mix", label)
        );
        self.cancel_candidate();
        self.refresh_preview();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    fn index() -> serde_json::Value {
        json!({"version":1,"keys":["8x8-s","40x48-l"], "sets":[
            {"id":"actor:ryu-young","kind":"Character","name":"Ryu (young)","keys":[0,1],"shared":0},
            {"id":"anim:b","kind":"Animation","name":"Ryu · Walk","keys":[0],"shared":1},
            {"id":"anim:a","kind":"Animation","name":"Ryu · Walk","keys":[0,1],"shared":1}
        ]})
    }

    fn read(value: &serde_json::Value) -> Result<Browser, String> {
        let packs = BTreeMap::from([("party-01".into(), vec!["8x8-s".into(), "40x48-l".into()])]);
        Browser::read(&serde_json::to_vec(value).unwrap(), &packs)
    }

    #[test]
    fn arbitrary_selection_can_include_unbound_draws_and_preserves_named_sets() -> Result<(), String>
    {
        let packs = BTreeMap::from([
            ("area-01".into(), vec!["2x2-other".into()]),
            ("party-01".into(), vec!["8x8-s".into(), "40x48-l".into()]),
        ]);
        let mut b = Browser::read(&serde_json::to_vec(&index()).unwrap(), &packs)?;
        let keys = vec!["8x8-s".to_owned(), "2x2-other".to_owned()];
        b.draft(&keys, &packs)?;
        b.kind = "Selection".into();
        b.filter();
        assert_eq!(b.selected_keys(), Some(keys));
        assert_eq!(b.asset().unwrap().packs, [0, 1]);
        b.draft(&["40x48-l".into()], &packs)?;
        b.filter();
        assert_eq!(b.visible.len(), 1);
        assert_eq!(b.selected_keys().unwrap(), ["40x48-l"]);
        assert!(b.draft(&["absent".into()], &packs).is_err());
        assert!(b.draft(&["8x8-s".into(), "8x8-s".into()], &packs).is_err());
        assert!(b.draft(&[], &packs).is_err());
        b.query = "actor:ryu-young".into();
        b.filter();
        assert!(b.selected_keys().is_none());
        assert_eq!(b.asset().unwrap().keys, [0, 1]);
        Ok(())
    }

    #[test]
    fn largest_draw_and_stable_name_id_search() -> Result<(), String> {
        let mut b = read(&index())?;
        assert_eq!(b.asset().unwrap().id, "actor:ryu-young");
        assert_eq!(b.draw, 1);
        b.kind = "Animation".into();
        b.query = "WALK ryu".into();
        b.filter();
        assert_eq!(b.visible.len(), 2);
        assert_eq!(b.asset().unwrap().id, "anim:a");
        b.query = "anim:b".into();
        b.filter();
        assert_eq!(b.asset().unwrap().id, "anim:b");
        b.query = "unmapped".into();
        b.filter();
        assert!(b.asset().is_none());
        b.reset_filter();
        assert!(b.kind.is_empty());
        assert_eq!(b.query, "unmapped");
        b.reset_filter();
        assert!(b.query.is_empty());
        assert_eq!(b.visible.len(), 3);
        assert!(b.has_selection());
        Ok(())
    }

    #[test]
    fn exact_id_selects_the_requested_set_across_kinds_and_prefix_matches() -> Result<(), String> {
        let mut sample = index();
        sample["sets"][1] =
            json!({"id":"spell:96","kind":"Spell","name":"Blizzard","keys":[0],"shared":0});
        sample["sets"][2] =
            json!({"id":"spell:9","kind":"Spell","name":"Chlorine","keys":[1],"shared":0});
        let mut b = read(&sample)?;
        assert_eq!(b.kind, "Character");
        b.query = " SPELL:9 ".into();
        b.filter();
        assert_eq!(b.kind, "Spell");
        assert_eq!(b.visible.len(), 2);
        assert_eq!(b.asset().unwrap().id, "spell:9");
        assert_eq!(b.assets[b.visible[0]].id, "spell:9");
        Ok(())
    }

    #[test]
    fn optional_sprite_preview_uses_the_canonical_frame_file_and_clip_draws() -> Result<(), String>
    {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let dir = root.join("frames/bank-s0");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("frames.json"),
            br#"{"frames":[{"file":"0000.png"},{"file":"0000.png"}]}"#,
        )
        .unwrap();
        image::RgbaImage::new(8, 12)
            .save(dir.join("0000.png"))
            .unwrap();
        let mut sample = index();
        let actor = &mut sample["sets"][0];
        actor["sheet"] = json!("bank-s0");
        actor["clip"] = json!(1);
        actor["frame"] = json!(1);
        sample["sets"][1]["id"] = json!("motion:bank-s0#1");
        let mut browser = read(&sample)?;
        assert_eq!(browser.draw, 0);
        browser.refresh_reference(root, "bicubic");
        let image = browser.reference.as_ref().unwrap().image.as_ref().unwrap();
        assert_eq!(image.size(), (8, 12));
        browser.refresh_reference(root, "revamp");
        assert!(browser.reference.unwrap().image.is_none());
        Ok(())
    }

    #[test]
    fn glyph_lookup_is_case_sensitive_and_area_paths_match_map_ids() -> Result<(), String> {
        let mut sample = index();
        sample["sets"] = json!([
            {"id":"letter:message-61","kind":"Letter","name":"a · Message","keys":[0],"shared":0},
            {"id":"letter:ascii-41","kind":"Letter","name":"A · Ascii","keys":[1],"shared":0},
            {"id":"area:075","kind":"Map","name":"Area 075","keys":[1],"shared":0}
        ]);
        let mut b = read(&sample)?;
        b.kind = "Letter".into();
        b.query = "A".into();
        b.filter();
        assert_eq!(b.visible.len(), 1);
        assert_eq!(b.asset().unwrap().id, "letter:ascii-41");
        b.kind.clear();
        b.query = "area075".into();
        b.filter();
        assert_eq!(b.asset().unwrap().id, "area:075");
        Ok(())
    }

    #[test]
    fn malformed_catalog_never_produces_a_partial_set() {
        for (pointer, value) in [
            ("/version", json!(2)),
            ("/keys/1", json!("8x8-s")),
            ("/keys/0", json!("missing")),
            ("/sets/1/id", json!("anim:a")),
            ("/sets/1/keys", json!([2])),
            ("/sets/0/keys", json!([1, 1])),
            ("/sets/0/shared", json!(3)),
        ] {
            let mut bad = index();
            *bad.pointer_mut(pointer).unwrap() = value;
            assert!(read(&bad).is_err(), "{bad}");
        }
    }
}
