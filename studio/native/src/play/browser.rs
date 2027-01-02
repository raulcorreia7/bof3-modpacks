//! Same-origin artwork and recipe transport. The browser never constructs a
//! command, accepts a server-side path, or launches the game.
use super::*;
use crate::web;

#[derive(Default)]
pub(super) struct Network {
    attempted: bool,
    catalog: Option<web::Job<Vec<u8>>>,
    pub(super) bindings: Option<web::Job<Vec<u8>>>,
    pub(super) target: Option<bindings::Pick>,
    import: Option<web::Job<PathBuf>>,
    pub(super) preview: Option<web::Job<(Pixels, Pixels)>>,
}

impl Play {
    pub(super) fn addons(project: &Project) -> Result<Vec<Addon>, String> {
        let mut addons = Vec::new();
        for manifest in [
            include_str!("../../../art/faithful-items.toml"),
            include_str!("../../../art/illustrated-items.toml"),
        ] {
            let item: Addon = toml::from_str(manifest).map_err(|e| e.to_string())?;
            let addons_dir = project.root.join("addons");
            if storage::is_file(addons_dir.join(format!("{}.zip", item.id)))
                || storage::is_file(addons_dir.join(format!("{}.pk4", item.id)))
            {
                addons.push(item);
            }
        }
        Ok(addons)
    }

    pub(super) fn item_note(&self) -> String {
        "Experimental redraws enabled for Mix ZIP.".into()
    }

    pub fn busy(&self) -> bool {
        self.network.import.is_some() || self.export.is_some()
    }

    fn fetch_catalog(&mut self) {
        if self.network.catalog.is_some() {
            return;
        }
        self.network.attempted = true;
        self.status = "Loading the artwork catalog…".into();
        self.network.catalog = Some(web::fetch(
            &self.root.join("editions/faithful/packs/catalog.json"),
        ));
    }

    fn load_catalog(&mut self, bytes: &[u8]) -> Result<(), String> {
        let catalog: Catalog = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        self.install_catalog("faithful", catalog);
        if self.groups.is_empty() || self.installed.is_empty() {
            return Err("No installed artwork editions found.".into());
        }
        let id = self.edition;
        self.set_edition(id);
        self.profile = if id == "faithful" { "4x" } else { "balanced" };
        if id == "revamp"
            && self.groups.contains_key("portraits")
            && self.installed.contains(&"rework")
        {
            self.mix.insert("portraits".into(), "rework");
        }
        self.status = format!(
            "{} archives · Use Mix ZIP for the enabled groups or Set ZIP for a named selection.",
            self.packs.len()
        );
        if let Some(key) = self
            .packs
            .get_key_value("portraits-01")
            .or_else(|| self.packs.first_key_value())
        {
            self.pick_pack(key.0.clone());
        }
        if self.page == Page::Sets {
            self.fetch_bindings();
        }
        self.catalog_loaded();
        Ok(())
    }

    pub(super) fn set_edition(&mut self, edition: &str) {
        let Some(&id) = self.installed.iter().find(|&&id| id == edition) else {
            return;
        };
        self.edition = id;
        self.cancel_candidate();
        if !self.key.is_empty() {
            self.refresh_preview();
        }
    }

    pub(super) fn fetch_bindings(&mut self) {
        if self.network.bindings.is_some() || self.packs.is_empty() {
            return;
        }
        self.network.bindings = Some(web::fetch(&self.root.join("bindings/index.json")));
        self.status = "Loading asset sets…".into();
    }

    fn load_sets(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.bindings = Some(bindings::Browser::read(bytes, &self.packs)?);
        if let Some(pick) = self.network.target.take() {
            match pick {
                bindings::Pick::Named(id) => self.open_asset(&id)?,
                bindings::Pick::Draws(keys) => self.open_keys(keys)?,
            }
        } else if self.page == Page::Sets {
            self.select_page(Page::Sets);
        }
        self.status = "Set ZIP includes the selected draw keys, coverage and brightmaps.".into();
        Ok(())
    }

    pub(super) fn fetch_preview(&mut self, source: PathBuf, selected: PathBuf) {
        self.preview = None;
        self.network.preview = Some(web::Job::spawn(async move {
            web::get(&source).await?;
            web::get(&selected).await?;
            Ok((load(&source)?, load(&selected)?))
        }));
    }

    fn save_mix(&mut self) -> Result<(), String> {
        let bytes =
            serde_json::to_vec_pretty(&self.portable_artwork()?).map_err(|e| e.to_string())?;
        web::download("recipe.json", &bytes)?;
        self.saved = self.snapshot();
        self.status = "Saved portable recipe.json.".into();
        Ok(())
    }

    fn open_mix(&mut self, project: &Project, path: PathBuf) -> Result<(), String> {
        let bytes = storage::read(&path).map_err(|e| e.to_string())?;
        storage::remove(&path);
        if bytes.len() > 12 * 1024 * 1024 {
            return Err("Choose a recipe under 12 MiB.".into());
        }
        self.import(project, &bytes)?;
        self.network.attempted = true;
        Ok(())
    }

    pub fn poll(&mut self, project: &Project, _tx: &mut Tx, active: bool) -> bool {
        if active && !self.network.attempted && self.packs.is_empty() {
            self.fetch_catalog();
            return true;
        }
        let mut changed = self.poll_export();
        changed |= self
            .bindings
            .as_mut()
            .is_some_and(bindings::Browser::poll_reference);
        if let Some(result) = self.network.catalog.as_mut().and_then(web::Job::take) {
            self.network.catalog = None;
            if let Err(e) = result.and_then(|bytes| self.load_catalog(&bytes)) {
                self.status = e;
            }
            changed = true;
        }
        if let Some(result) = self.network.bindings.as_mut().and_then(web::Job::take) {
            self.network.bindings = None;
            if let Err(e) = result.and_then(|bytes| self.load_sets(&bytes)) {
                self.status = e;
            }
            changed = true;
        }
        if let Some(result) = self.network.preview.as_mut().and_then(web::Job::take) {
            self.network.preview = None;
            match result {
                Ok(pair) => self.preview = Some(pair),
                Err(e) => self.status = format!("Cannot load preview · {e}"),
            }
            changed = true;
        }
        if let Some(result) = self.network.import.as_mut().and_then(web::Job::take) {
            self.network.import = None;
            if let Err(e) = result.and_then(|path| self.open_mix(project, path)) {
                self.status = e;
            }
            changed = true;
        }
        changed
    }

    pub fn view(&self, cx: &mut Cx<Studio>, _project: &Project) -> El {
        if self.packs.is_empty() || self.installed.is_empty() {
            let mut card = panel()
                .grow(1.)
                .h_full()
                .center()
                .gap(10.)
                .padding(14.)
                .child(txt("Artwork mixer", 20., TEXT))
                .child(txt(&self.status, 13., MUTED).wrap());
            if self.network.attempted && self.network.catalog.is_none() {
                card = card.child(button("play.retry", "Reload catalog", false, |s| {
                    s.play.fetch_catalog()
                }));
            }
            return card;
        }
        let profiles = PROFILES
            .iter()
            .map(|(id, caption)| (id.to_string(), caption.to_string()))
            .collect();
        let profile = PROFILES
            .iter()
            .find(|opt| opt.0 == self.profile)
            .map_or("4×", |opt| opt.1);
        let mut bar = toolbar()
            .child(txt("Base", 13., MUTED))
            .child(
                select(
                    "play.base",
                    label(self.edition),
                    self.edition_list(),
                    |s, id| s.play.set_edition(&id),
                )
                .w(148.),
            )
            .child(txt("Lighting", 13., MUTED))
            .child(
                select("play.profile", profile, profiles, |s, id| {
                    if let Some(&(id, _)) = PROFILES.iter().find(|opt| opt.0 == id) {
                        s.play.profile = id;
                    }
                })
                .w(136.),
            )
            .child(spacer());
        if !self.busy() {
            bar = bar
                .child(button("play.load", "Load JSON", false, |s| {
                    s.play.network.import = Some(web::pick(".json,application/json"));
                }))
                .child(button("play.save", "Save JSON", false, |s| {
                    if let Err(e) = s.play.save_mix() {
                        s.play.status = e;
                    }
                }));
        }
        col()
            .grow(1.)
            .min_h(0.)
            .min_w(0.)
            .h_full()
            .gap(10.)
            .child(bar)
            .child(self.body(cx.window_width() < 1130.))
            .child(self.footer())
    }
}
