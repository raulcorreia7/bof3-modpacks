use super::format::option;
use super::*;
#[cfg(not(target_arch = "wasm32"))]
use serde::Serialize;
#[cfg(not(target_arch = "wasm32"))]
use std::io::{BufWriter, Write};

// Keep small command lines readable and larger sets portable across platforms.
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::play) fn texture_args(
    cmd: &mut Command,
    textures: &BTreeMap<String, String>,
) -> Result<Option<tempfile::TempPath>, String> {
    if textures.len() > 128
        || textures
            .iter()
            .map(|(key, id)| key.len() + id.len() + 12)
            .sum::<usize>()
            > 10 * 1024
    {
        let mut temp = BufWriter::new(tempfile::NamedTempFile::new().map_err(|e| e.to_string())?);
        serde_json::to_writer(&mut temp, textures).map_err(|e| e.to_string())?;
        temp.flush().map_err(|e| e.to_string())?;
        let path = temp
            .into_inner()
            .map_err(|e| e.to_string())?
            .into_temp_path();
        cmd.arg("--textures-json").arg(&path);
        return Ok(Some(path));
    }
    for (key, edition) in textures {
        cmd.arg("--texture").arg(format!("{key}={edition}"));
    }
    Ok(None)
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Setup {
    artwork: Artwork,
    control: String,
    motion: String,
    wide: String,
    filter: String,
    output_filter: String,
    scripts: Vec<String>,
    #[serde(default)]
    media: media::Settings,
    edits: Vec<PathBuf>,
}

impl Play {
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn encode(&self, local: bool) -> Result<Vec<u8>, String> {
        if !local {
            return serde_json::to_vec_pretty(&self.portable_artwork()?).map_err(|e| e.to_string());
        }
        let artwork = self.active_artwork()?;
        let mut edits = Vec::new();
        for (name, path) in &self.overrides {
            if !self.includes_edit(name) {
                return Err(format!("Include the texture archive for {name}"));
            }
            edits.push(
                path.strip_prefix(self.root.join("edits"))
                    .map_err(|_| "Move external packs into the project edits folder before saving")?
                    .to_owned(),
            );
        }
        let scripts = self
            .addons
            .iter()
            .filter(|a| a.enabled && !matches!(a.id.as_str(), ITEMS | FAITHFUL_ITEMS))
            .map(|a| a.id.clone())
            .collect();
        serde_json::to_vec_pretty(&Setup {
            artwork,
            control: self.control.into(),
            motion: self.motion.into(),
            wide: self.wide.into(),
            filter: self.filter.into(),
            output_filter: self.output_filter.into(),
            scripts,
            media: self.media.clone(),
            edits,
        })
        .map_err(|e| e.to_string())
    }

    pub(in crate::play) fn import(
        &mut self,
        project: &Project,
        bytes: &[u8],
    ) -> Result<(), String> {
        if self.export.is_some() {
            return Err("Wait for the ZIP export to finish.".into());
        }
        if self.busy() {
            return Err("Close Enhanced before changing setup".into());
        }
        // Build a fresh selection so rejected imports cannot change the active setup.
        let mut next = Self::new(project);
        #[cfg(not(target_arch = "wasm32"))]
        let mut edits = Vec::new();
        #[cfg(not(target_arch = "wasm32"))]
        let mut scripts = Vec::new();
        #[cfg(target_arch = "wasm32")]
        let scripts = Vec::<String>::new();
        #[cfg(not(target_arch = "wasm32"))]
        let mut control = "";
        #[cfg(not(target_arch = "wasm32"))]
        let art = if let Ok(setup) = serde_json::from_slice::<Setup>(bytes) {
            if !setup.artwork.media.is_empty() {
                return Err("Local setup contains conflicting media settings".into());
            }
            control = option(CONTROLS, &setup.control)?;
            next.motion = option(MOTIONS, &setup.motion)?;
            next.wide = option(ASPECTS, &setup.wide)?;
            next.filter = option(FILTERS, &setup.filter)?;
            next.output_filter = option(OUTPUTS, &setup.output_filter)?;
            edits = setup.edits;
            scripts = setup.scripts;
            setup.media.validate(&next.media_files)?;
            next.media = setup.media;
            setup.artwork
        } else {
            next.motion = self.motion;
            next.wide = self.wide;
            next.filter = self.filter;
            next.output_filter = self.output_filter;
            serde_json::from_slice::<Artwork>(bytes)
                .map_err(|e| format!("Expected a Studio mix or setup JSON file · {e}"))?
        };
        #[cfg(target_arch = "wasm32")]
        let art = serde_json::from_slice::<Artwork>(bytes)
            .map_err(|e| format!("Choose a portable mix JSON · {e}"))?;
        if art.version != 1 || !next.installed.contains(&art.edition.as_str()) {
            return Err("Unsupported recipe version or missing edition".into());
        }
        if !art.media.is_empty() {
            next.media = media::Settings::from_mix(art.media, &next.media_files)?;
        }
        #[cfg(not(target_arch = "wasm32"))]
        next.set_edition(&art.edition);
        #[cfg(target_arch = "wasm32")]
        {
            next.packs = self.packs.clone();
            next.groups = self
                .groups
                .keys()
                .map(|name| (name.clone(), true))
                .collect();
            next.set_edition(&art.edition);
        }
        if next.groups.is_empty() {
            return Err("Missing recipe texture groups".into());
        }
        next.profile = option(PROFILES, &art.profile)?;
        next.apply_groups(art.groups)?;
        let edition = |name: &str| {
            next.installed
                .iter()
                .copied()
                .find(|id| *id == name)
                .ok_or("Missing edition in mix")
        };
        for (key, value) in art.mix {
            if !(next.groups.contains_key(&key) || next.packs.contains_key(&key))
                || !next.included(&key)
            {
                return Err("Unknown or disabled group or archive".into());
            }
            next.mix.insert(key, edition(&value)?);
        }
        let mut remaining = art.textures;
        if !remaining.is_empty() {
            for (pack, keys) in &next.packs {
                if !next.included(pack) {
                    continue;
                }
                let textures = Arc::make_mut(&mut next.textures);
                for key in keys {
                    if let Some(value) = remaining.remove(key) {
                        if textures.is_empty() {
                            next.pack.clone_from(pack);
                            next.key.clone_from(key);
                        }
                        textures.insert(key.clone(), edition(&value)?);
                    }
                }
            }
            if !remaining.is_empty() {
                return Err("Unknown or disabled texture".into());
            }
        }
        if art
            .addons
            .iter()
            .any(|id| !matches!(id.as_str(), ITEMS | FAITHFUL_ITEMS))
            || scripts
                .iter()
                .any(|id| matches!(id.as_str(), ITEMS | FAITHFUL_ITEMS))
        {
            return Err("Invalid recipe add-on".into());
        }
        for id in art.addons.into_iter().chain(scripts) {
            let addon = next
                .addons
                .iter_mut()
                .find(|a| a.id == id)
                .ok_or("Missing recipe add-on")?;
            if addon.enabled {
                return Err("Duplicate add-on".into());
            }
            addon.enabled = true;
        }
        if next
            .addons
            .iter()
            .filter(|a| a.enabled && matches!(a.id.as_str(), ITEMS | FAITHFUL_ITEMS))
            .count()
            > 1
        {
            return Err("Choose one item pack".into());
        }
        #[cfg(not(target_arch = "wasm32"))]
        for file in edits {
            // Only choose files discovered under this project's edits directory.
            let path = next.root.join("edits").join(&file);
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or("Invalid edit")?;
            if file.is_absolute()
                || !next.edits.contains(&path)
                || next.overrides.contains_key(name)
                || !next.includes_edit(name)
            {
                return Err("Missing, disabled or duplicate local edit".into());
            }
            next.set_override(path);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            next.control = control;
            next.binary = self.binary.clone();
            next.disc = self.disc.clone();
        }
        if !next.included(&next.pack)
            && let Some((pack, _)) = next.packs.iter().find(|(id, _)| next.included(id))
        {
            next.pack = pack.clone();
            next.key = next.packs[pack].first().cloned().unwrap_or_default();
        }
        next.refresh_preview();
        next.status = "Recipe loaded".into();
        next.saved = next.snapshot();
        *self = next;
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::play) fn save(&mut self, local: bool) {
        let data = match self.encode(local) {
            Ok(data) => data,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let name = if local {
            "play-setup.json"
        } else {
            "artwork-mix.json"
        };
        if let Some(path) = dialog().set_file_name(name).save_file() {
            self.status = match fs::write(path, data) {
                Err(e) => e.to_string(),
                Ok(()) => {
                    self.saved = if local {
                        self.snapshot()
                    } else {
                        self.mix_snapshot()
                    };
                    if let Some(job) = &mut self.export {
                        job.saved = None;
                    }
                    if local {
                        "Local setup saved".into()
                    } else {
                        "Mix saved · display, scripts and edits stay local".into()
                    }
                }
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::play) fn load_recipe(&mut self, project: &Project) {
        if let Some(path) = dialog().pick_file()
            && let Err(e) = fs::read(path)
                .map_err(|e| e.to_string())
                .and_then(|data| self.import(project, &data))
        {
            self.status = e;
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("Studio recipe", &["json"])
}
