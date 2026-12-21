//! Web recipes include artwork and installed media. Setups also carry local options.
mod codec;
mod format;
#[cfg(test)]
mod tests;

use super::*;
#[cfg(not(target_arch = "wasm32"))]
pub(super) use codec::texture_args;
pub(super) use format::Artwork;

#[derive(Default)]
pub(super) struct SavedMix {
    edition: &'static str,
    profile: &'static str,
    groups: BTreeMap<String, bool>,
    partial: BTreeMap<String, BTreeSet<String>>,
    mix: BTreeMap<String, &'static str>,
    // Imported sets may contain thousands of draws. Share until the next edit.
    textures: Arc<BTreeMap<String, &'static str>>,
    addons: Vec<bool>,
    media: media::Settings,
    #[cfg(not(target_arch = "wasm32"))]
    display: [&'static str; 5],
    #[cfg(not(target_arch = "wasm32"))]
    overrides: BTreeMap<String, PathBuf>,
}

impl Play {
    #[cfg(not(target_arch = "wasm32"))]
    fn display_settings(&self) -> [&'static str; 5] {
        [
            self.control,
            self.motion,
            self.wide,
            self.filter,
            self.output_filter,
        ]
    }

    pub(super) fn snapshot(&self) -> SavedMix {
        SavedMix {
            edition: self.edition,
            profile: self.profile,
            groups: self.groups.clone(),
            partial: self.partial.clone(),
            mix: self.mix.clone(),
            textures: Arc::clone(&self.textures),
            addons: self.addons.iter().map(|addon| addon.enabled).collect(),
            media: self.media.clone(),
            #[cfg(not(target_arch = "wasm32"))]
            display: self.display_settings(),
            #[cfg(not(target_arch = "wasm32"))]
            overrides: self.overrides.clone(),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn mix_snapshot(&self) -> SavedMix {
        // Portable exports cannot save local scripts, display settings or edits.
        let mut snapshot = self.snapshot();
        snapshot.display = self.saved.display;
        snapshot.overrides.clone_from(&self.saved.overrides);
        snapshot.media.restore_local_edits(&self.saved.media);
        for (i, addon) in self.addons.iter().enumerate() {
            if !matches!(addon.id.as_str(), ITEMS | FAITHFUL_ITEMS) {
                snapshot.addons[i] = self.saved.addons[i];
            }
        }
        snapshot
    }

    pub fn dirty(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.display_settings() != self.saved.display || self.overrides != self.saved.overrides {
            return true;
        }
        self.edition != self.saved.edition
            || self.profile != self.saved.profile
            || self.groups != self.saved.groups
            || self.partial != self.saved.partial
            || self.mix != self.saved.mix
            || self.textures != self.saved.textures
            || self.media != self.saved.media
            || self
                .addons
                .iter()
                .map(|addon| addon.enabled)
                .ne(self.saved.addons.iter().copied())
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn catalog_loaded(&mut self) {
        // Effects can activate an item pack before the web catalog arrives.
        self.saved = self.snapshot();
        self.saved.addons.fill(false);
    }

    pub(super) fn selected_artwork(
        &self,
        groups: Vec<String>,
        textures: BTreeMap<String, String>,
    ) -> Artwork {
        Artwork {
            version: 1,
            edition: self.edition.into(),
            profile: self.profile.into(),
            groups,
            textures,
            mix: BTreeMap::new(),
            addons: Vec::new(),
            media: media::Portable::new(),
        }
    }

    pub(super) fn artwork(&self) -> Result<Artwork, String> {
        let mut groups = Vec::new();
        for (group, &enabled) in &self.groups {
            if !enabled {
                continue;
            }
            if let Some(selected) = self.partial.get(group) {
                groups.extend(selected.iter().cloned());
            } else {
                groups.push(group.clone());
            }
        }
        if groups.is_empty() {
            return Err("Select at least one group".into());
        }
        if self.partial.is_empty() && groups.len() == self.groups.len() {
            groups.clear();
        }
        let mix = self
            .mix
            .iter()
            .filter(|(k, _)| self.included(k))
            .map(|(k, v)| (k.clone(), v.to_string()))
            .collect();
        let mut textures = BTreeMap::new();
        if !self.textures.is_empty() {
            for (_, keys) in self.packs.iter().filter(|(id, _)| self.included(id)) {
                for key in keys {
                    if let Some(id) = self.textures.get(key) {
                        textures.insert(key.clone(), id.to_string());
                    }
                }
            }
        }
        let addons = self
            .addons
            .iter()
            .filter(|a| matches!(a.id.as_str(), ITEMS | FAITHFUL_ITEMS) && a.enabled)
            .map(|a| a.id.clone())
            .collect();
        Ok(Artwork {
            mix,
            addons,
            ..self.selected_artwork(groups, textures)
        })
    }

    pub(super) fn active_artwork(&self) -> Result<Artwork, String> {
        let art = self.artwork()?;
        if self.textures.len() != art.textures.len() {
            return Err(format!(
                "{} texture choices are in disabled groups. Re-enable them in Mix or clear their overrides.",
                self.textures.len() - art.textures.len()
            ));
        }
        Ok(art)
    }

    pub(super) fn portable_artwork(&self) -> Result<Artwork, String> {
        self.check_preview()?;
        let mut art = self.active_artwork()?;
        self.media.validate(&self.media_files)?;
        art.media = self.media.portable();
        Ok(art)
    }

    // Subset ZIPs carry specific archive IDs in groups. Expanding one of those
    // names into a whole category on import would change unrelated artwork.
    fn apply_groups(&mut self, choices: Vec<String>) -> Result<(), String> {
        if choices.is_empty() {
            return Ok(());
        }
        self.groups.values_mut().for_each(|on| *on = false);
        let mut seen = BTreeSet::new();
        for name in &choices {
            if !seen.insert(name) {
                return Err("Duplicate group".into());
            }
            if let Some(on) = self.groups.get_mut(name) {
                *on = true;
                self.partial.remove(name);
                continue;
            }
            let group = name.split('-').next().unwrap_or_default();
            let selected = self.groups.get_mut(group).ok_or("Unknown group")?;
            let prefix = format!("{name}-");
            let archives = self
                .packs
                .keys()
                .filter(|id| *id == name || id.starts_with(&prefix))
                .cloned()
                .collect::<Vec<_>>();
            if archives.is_empty() {
                return Err("Unknown archive".into());
            }
            if !*selected || self.partial.contains_key(group) {
                self.partial
                    .entry(group.into())
                    .or_default()
                    .extend(archives);
            }
            *selected = true;
        }
        Ok(())
    }
}
