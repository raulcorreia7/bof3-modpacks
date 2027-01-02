//! Local files, executable selection and child processes stay on desktop.
use super::*;
use std::io::{Read, Seek, SeekFrom};
use std::process::Child;

pub(super) const CONTROLS: Options = &[
    ("", "Modded"),
    ("media", "Media only"),
    ("original", "Original"),
    ("raw", "Raw"),
    ("enhanced", "Enhanced"),
    ("lit", "Lit"),
    ("smooth", "Smooth"),
    ("modern", "Modern"),
    ("plain", "MMPX 4×"),
];
pub(super) const MOTIONS: Options = &[
    ("", "Default"),
    ("off", "Off"),
    ("standard", "Standard"),
    ("smooth", "Smooth"),
    ("fluid", "Fluid"),
];
pub(super) const ASPECTS: Options = &[
    ("", "Default"),
    ("off", "Off"),
    ("auto", "Auto"),
    ("16_10", "16:10"),
    ("16_9", "16:9"),
    ("18_9", "18:9"),
    ("21_9", "21:9"),
];
pub(super) const FILTERS: Options = &[
    ("", "Default"),
    ("nearest", "Nearest"),
    ("bilinear", "Bilinear"),
    ("sharp_bilinear", "Sharp bilinear"),
    ("pixel_art_aa", "Pixel art AA"),
];
pub(super) const OUTPUTS: Options = &[
    ("", "Default"),
    ("nearest", "Nearest"),
    ("sharp_bilinear", "Sharp bilinear"),
    ("bilinear", "Bilinear"),
    ("bicubic", "Bicubic"),
    ("pixel_art_aa", "Pixel art AA"),
    ("lanczos", "Lanczos"),
    ("cas", "CAS"),
    ("fsr1", "FSR 1"),
];

fn find_edits(dir: &Path, out: &mut BTreeSet<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            find_edits(&path, out)?;
        } else if kind.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| matches!(ext, "zip" | "pk4"))
        {
            out.insert(path);
        }
    }
    Ok(())
}

pub(super) struct Session {
    child: Child,
    log: tempfile::NamedTempFile,
    // Keep the large mix available to the launcher until the child exits.
    _textures: Option<tempfile::TempPath>,
}

fn read_log(file: &mut fs::File) -> io::Result<String> {
    let start = file.metadata()?.len().saturating_sub(16384);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn setting(
    name: &str,
    value: &str,
    options: Options,
    access: fn(&mut Play) -> &mut &'static str,
) -> El {
    let caption = options
        .iter()
        .find(|row| row.0 == value)
        .map_or("Default", |row| row.1);
    let list = options
        .iter()
        .map(|(id, text)| (id.to_string(), text.to_string()))
        .collect();
    select(format!("play.{name}"), caption, list, move |s, id| {
        if let Some((id, _)) = options.iter().find(|row| row.0 == id) {
            *access(&mut s.play) = id;
        }
    })
}

impl Play {
    pub(super) fn addons(project: &Project) -> Result<Vec<Addon>, String> {
        let mut manifests = vec![
            project.mods.join("studio/art/illustrated-items.toml"),
            project.mods.join("studio/art/faithful-items.toml"),
        ];
        let packs = project.mods.join("packs");
        if packs.is_dir() {
            for entry in fs::read_dir(packs).map_err(|e| e.to_string())? {
                manifests.push(entry.map_err(|e| e.to_string())?.path().join("mod.toml"));
            }
        }
        let mut addons = Vec::new();
        for file in manifests.into_iter().filter(|p| p.is_file()) {
            let text = fs::read_to_string(file).map_err(|e| e.to_string())?;
            let addon: Addon = toml::from_str(&text).map_err(|_| "Invalid add-on manifest")?;
            if project
                .root
                .join("addons")
                .join(format!("{}.zip", addon.id))
                .is_file()
                || project
                    .root
                    .join("addons")
                    .join(format!("{}.pk4", addon.id))
                    .is_file()
            {
                addons.push(addon);
            }
        }
        addons.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(addons)
    }

    pub(super) fn activate(&mut self) {
        let edition = self.edition;
        self.set_edition(edition);
        if edition == "revamp"
            && self.groups.contains_key("portraits")
            && self.installed.contains(&"rework")
            && (pack_dir(&self.root, "rework")
                .join("rework-portraits-01.zip")
                .is_file()
                || pack_dir(&self.root, "rework")
                    .join("rework-portraits-01.pk4")
                    .is_file())
        {
            self.mix.insert("portraits".into(), "rework");
            self.refresh_preview();
        }
    }

    pub fn set_edition(&mut self, edition: &str) {
        let Some(id) = EDITIONS.into_iter().find(|&id| id == edition) else {
            self.status = format!("Unknown edition {edition}");
            return;
        };
        self.edition = id;
        self.profile = if id == "faithful" { "4x" } else { "balanced" };
        self.groups.clear();
        self.partial.clear();
        self.mix.clear();
        self.packs.clear();
        self.bindings = None;
        self.textures = Arc::default();
        self.preview = None;
        self.pack.clear();
        self.key.clear();
        self.overrides.clear();
        self.archives.clear();
        self.edits.clear();
        let file = self.packs().join("catalog.json");
        let catalog = fs::read(file)
            .and_then(|bytes| serde_json::from_slice::<Catalog>(&bytes).map_err(io::Error::other));
        match catalog {
            Ok(catalog) => {
                self.install_catalog(id, catalog);
                self.status = format!("{} texture packs available", self.archives.len());
                self.refresh_edits();
                if let Some(pack) = self
                    .packs
                    .get_key_value("portraits-01")
                    .or_else(|| self.packs.first_key_value())
                {
                    self.pick_pack(pack.0.clone());
                }
                if self.page == Page::Sets {
                    self.select_page(Page::Sets);
                }
            }
            Err(error) => self.status = format!("Cannot read {id} catalog · {error}"),
        }
    }

    pub(super) fn refresh_edits(&mut self) {
        self.edits = self.overrides.values().cloned().collect();
        let dir = self.root.join("edits");
        if dir.is_dir()
            && let Err(error) = find_edits(&dir, &mut self.edits)
        {
            self.status = format!("Cannot list edits · {error}");
        }
        self.edits.retain(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| self.archives.contains(n))
        });
    }

    pub fn set_dialogue_disc(&mut self, path: PathBuf) -> Result<(), String> {
        if !path.join("studio-dialogue.json").is_file() || !path.join("SYSTEM.CNF").is_file() {
            return Err("The built dialogue disc is missing or incomplete.".into());
        }
        self.disc = path;
        self.status = "Dialogue disc selected for all modes · Game files → Reset restores automatic discovery".into();
        Ok(())
    }

    pub fn set_game_data(&mut self, path: PathBuf) -> Result<(), String> {
        if !path.is_file()
            || !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        {
            return Err("Choose a saved Game Data JSON file".into());
        }
        self.game_data = Some(path);
        self.page = Page::Addons;
        self.status = "Game Data selected · validated at launch in Modded mode only".into();
        Ok(())
    }

    pub(super) fn includes_edit(&self, name: &str) -> bool {
        archive_id(name, self.edition).is_some_and(|id| self.included(id))
    }

    pub fn set_override(&mut self, path: PathBuf) {
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            self.status = "Choose a named ZIP or PK4 archive".into();
            return;
        };
        let edition = name.split('-').next().unwrap_or_default();
        if !path.is_file() || !EDITIONS.contains(&edition) {
            self.status = "Choose a texture pack with its original edition filename".into();
            return;
        }
        self.control = "";
        if self.edition != edition {
            self.set_edition(edition);
        }
        let Some(pack) = archive_id(name, self.edition).filter(|_| self.archives.contains(name))
        else {
            self.status = format!("{name} does not match an installed texture pack");
            return;
        };
        let group = pack.split('-').next().unwrap_or_default();
        if let Some(selected) = self.groups.get_mut(group) {
            *selected = true;
        }
        if let Some(parts) = self.partial.get_mut(group) {
            parts.insert(pack.to_owned());
        }
        self.status = format!("{name} selected for this session");
        self.overrides.insert(name.to_owned(), path.clone());
        self.edits.insert(path);
    }

    fn item_edits(&self) -> Result<Option<PathBuf>, String> {
        let dir = self.root.join("edits/items");
        if !dir.is_dir() {
            return Ok(None);
        }
        for category in fs::read_dir(&dir).map_err(|e| e.to_string())? {
            let path = category.map_err(|e| e.to_string())?.path();
            if !path.is_dir() {
                continue;
            }
            for file in fs::read_dir(path).map_err(|e| e.to_string())? {
                let path = file.map_err(|e| e.to_string())?.path();
                if path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
                    && path.is_file()
                {
                    return Ok(Some(dir));
                }
            }
        }
        Ok(None)
    }

    pub(super) fn command(
        &self,
        project: &Project,
    ) -> Result<(Command, Option<tempfile::TempPath>), String> {
        let mut cmd = Command::new(&project.python);
        cmd.current_dir(&project.mods)
            .env("BOF3_MODPACKS_ROOT", &self.root)
            .args(["-m", "studio", "launch"]);
        // Leave automatic discovery to Studio so Play and the CLI share path overrides.
        if !self.binary.as_os_str().is_empty() {
            if !self.binary.is_file() {
                return Err("Choose the Enhanced executable".into());
            }
            cmd.arg("--binary").arg(&self.binary);
        }
        if !self.disc.as_os_str().is_empty() {
            if !self.disc.is_file() && !self.disc.is_dir() {
                return Err("Choose a disc image or an extracted disc folder".into());
            }
            cmd.arg("--disc").arg(&self.disc);
        }
        for (flag, value) in [
            ("--motion", self.motion),
            ("--wide", self.wide),
            ("--filter", self.filter),
            ("--output-filter", self.output_filter),
        ] {
            if !value.is_empty() {
                cmd.args([flag, value]);
            }
        }
        if !self.control.is_empty() && self.control != "media" {
            cmd.args(["--control", self.control]);
            return Ok((cmd, None));
        }
        self.media.append(&mut cmd, &self.root, &self.media_files)?;
        if self.control == "media" {
            cmd.arg("--media-only");
            return Ok((cmd, None));
        }
        if self.archives.is_empty() {
            return Err("Choose an installed edition".into());
        }
        cmd.args([
            "--edition",
            self.edition,
            "--profile",
            self.profile,
            "--packs",
        ])
        .arg(self.packs())
        .arg("--addons-dir")
        .arg(self.root.join("addons"));
        if let Some(path) = &self.game_data {
            if !path.is_file() {
                return Err(
                    "Game Data JSON missing · choose another file or clear it in Add-ons".into(),
                );
            }
            cmd.arg("--game-data").arg(path);
        }
        let art = self.active_artwork()?;
        for name in art.groups {
            cmd.arg("--group").arg(name);
        }
        for (key, edition) in art.mix {
            cmd.arg("--mix").arg(format!("{key}={edition}"));
        }
        let textures = recipe::texture_args(&mut cmd, &art.textures)?;
        for addon in self.addons.iter().filter(|a| a.enabled) {
            cmd.arg("--addon").arg(&addon.id);
            if addon.id == ITEMS
                && let Some(dir) = self.item_edits()?
            {
                cmd.arg("--item-edits").arg(dir);
            }
        }
        for (name, path) in &self.overrides {
            if !self.includes_edit(name) {
                return Err(format!("Include the texture archive for {name}"));
            }
            cmd.arg("--override").arg(path);
        }
        Ok((cmd, textures))
    }

    fn launch(&mut self, project: &Project) -> Result<(), String> {
        let (mut cmd, textures) = self.command(project)?;
        let log = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
        let output = log.reopen().map_err(|e| e.to_string())?;
        let errors = output.try_clone().map_err(|e| e.to_string())?;
        let child = cmd
            .stdout(output)
            .stderr(errors)
            .spawn()
            .map_err(|e| e.to_string())?;
        self.session = Some(Session {
            child,
            log,
            _textures: textures,
        });
        self.log.clear();
        if self.page == Page::Log {
            self.page = Page::Artwork;
        }
        self.status = "Starting Enhanced…".into();
        Ok(())
    }

    pub fn busy(&self) -> bool {
        self.session.is_some()
    }

    pub fn poll(&mut self, _project: &Project, _tx: &mut Tx, _active: bool) -> bool {
        let progress = self.poll_export();
        let Some(session) = &mut self.session else {
            return progress;
        };
        let result = session.child.try_wait();

        match result {
            Ok(None) => return progress,
            Ok(Some(code)) => {
                self.status = if code.success() {
                    "Game closed".into()
                } else {
                    format!("Launch failed · {code}")
                };
            }
            Err(error) => self.status = format!("Cannot monitor launcher · {error}"),
        }
        self.log = read_log(session.log.as_file_mut()).unwrap_or_else(|e| e.to_string());
        self.session = None;
        true
    }
    pub(super) fn item_note(&self) -> String {
        match self.item_edits() {
            Ok(Some(_)) => "Experimental redraws enabled · local PNG edits included".into(),
            Ok(None) => "Experimental redraws enabled".into(),
            Err(e) => e,
        }
    }
    pub(super) fn data_controls(&self, mut list: El) -> El {
        let mut data = row().gap(8.).items_center().child(button(
            "play.data",
            "Game Data JSON…",
            self.game_data.is_some(),
            |s| {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Game Data", &["json"])
                    .pick_file()
                    && let Err(error) = s.play.set_game_data(path)
                {
                    s.play.status = error;
                }
            },
        ));
        if let Some(path) = &self.game_data {
            data = data
                .child(button("play.data.clear", "Clear", false, |s| {
                    s.play.game_data = None;
                    s.play.status = "Game Data cleared".into();
                }))
                .child(
                    txt(
                        path.file_name().unwrap_or_default().to_string_lossy(),
                        13.,
                        TEXT,
                    )
                    .wrap(),
                );
        }
        list = list.child(data).child(txt("Game Data applies to modded launches until cleared or a setup is loaded. Use a test save.", 13., MUTED).wrap());
        list
    }
    pub(super) fn edits_view(&self) -> El {
        let mut list = scroll("edits")
            .child(
                toolbar()
                    .child(button("play.edit.add", "Choose ZIP", false, |s| {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Edited archive", &["zip", "pk4"])
                            .pick_file()
                        {
                            s.play.set_override(path)
                        }
                    }))
                    .child(button("play.edit.scan", "Refresh", false, |s| {
                        s.play.refresh_edits()
                    }))
                    .child(button("play.edit.clear", "Clear edits", false, |s| {
                        s.play.overrides.clear()
                    })),
            )
            .child(
                txt(
                    "Selected edits replace the entire mixed archive. Keep the original filename.",
                    13.,
                    MUTED,
                )
                .wrap(),
            );
        for (i, path) in self.edits.iter().enumerate() {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let active = self.overrides.get(&name) == Some(path);
            let dir = path
                .parent()
                .and_then(Path::file_name)
                .unwrap_or_default()
                .to_string_lossy();
            let edit = path.clone();
            list = list.child(button(
                format!("play.edit.{i}"),
                format!("{name}    ·    {dir}"),
                active,
                move |s| {
                    if active {
                        s.play.overrides.remove(&name);
                    } else {
                        s.play.set_override(edit.clone());
                    }
                },
            ));
        }
        list
    }

    pub fn view(&self, cx: &mut Cx<Studio>, _project: &Project) -> El {
        let compact = cx.window_width() < 1130.;
        let mut bar =
            toolbar().child(setting("mode", self.control, CONTROLS, |p| &mut p.control).w(123.));
        if self.control.is_empty() {
            bar = bar
                .child(
                    select(
                        "play.base",
                        label(self.edition),
                        self.edition_list(),
                        |s, id| {
                            if id != s.play.edition {
                                s.play.set_edition(&id);
                            }
                        },
                    )
                    .w(149.),
                )
                .child(setting("profile", self.profile, PROFILES, |p| &mut p.profile).w(126.));
        }
        bar = bar.child(spacer());
        if self.busy() {
            bar = bar.child(txt("Enhanced running", 14., ACCENT));
        } else {
            bar = bar
                .child(button("play.load", "Load", false, |s| {
                    s.play.load_recipe(&s.project)
                }))
                .child(button("play.setup", "Save setup", false, |s| {
                    s.play.save(true)
                }));
            if self.control.is_empty() {
                bar = bar.child(button("play.export", "Export mix", false, |s| {
                    s.play.save(false)
                }));
            }
            bar = bar.child(primary("play.launch", "Launch", |s| {
                if !s.play.busy()
                    && let Err(e) = s.play.launch(&s.project)
                {
                    s.play.status = e;
                }
            }));
        }
        let filter_width = if compact { 125. } else { 148. };
        let settings = row()
            .gap(if compact { 7. } else { 12. })
            .child(field(
                "Motion",
                setting("motion", self.motion, MOTIONS, |p| &mut p.motion).w(if compact {
                    101.
                } else {
                    115.
                }),
            ))
            .child(field(
                "Aspect",
                setting("wide", self.wide, ASPECTS, |p| &mut p.wide).w(if compact {
                    94.
                } else {
                    105.
                }),
            ))
            .child(field(
                "Texture filter",
                setting("filter", self.filter, FILTERS, |p| &mut p.filter).w(filter_width),
            ))
            .child(field(
                "Output filter",
                setting("output", self.output_filter, OUTPUTS, |p| {
                    &mut p.output_filter
                })
                .w(filter_width),
            ))
            .child(spacer())
            .child(field(
                if self.disc.as_os_str().is_empty() {
                    "Game files · Auto disc"
                } else {
                    "Game files"
                },
                row()
                    .gap(6.)
                    .child(button(
                        "play.binary",
                        if compact {
                            "Engine"
                        } else if self.binary.as_os_str().is_empty() {
                            "Engine · Auto"
                        } else {
                            "Engine · Custom"
                        },
                        self.binary.is_file(),
                        |s| {
                            if let Some(path) = rfd::FileDialog::new().pick_file() {
                                s.play.binary = path;
                            }
                        },
                    ))
                    .child(button(
                        "play.disc",
                        "Disc image",
                        self.disc.is_file(),
                        |s| {
                            if let Some(path) = rfd::FileDialog::new().pick_file() {
                                s.play.disc = path;
                            }
                        },
                    ))
                    .child(button("play.tree", "Folder", self.disc.is_dir(), |s| {
                        if let Some(path) = rfd::FileDialog::new()
                            .set_title("Choose extracted disc folder")
                            .pick_folder()
                        {
                            s.play.disc = path;
                        }
                    }))
                    .child(button("play.reset", "Reset", false, |s| {
                        s.play.disc.clear();
                        s.play.binary.clear();
                    })),
            ));
        col()
            .grow(1.)
            .min_h(0.)
            .min_w(0.)
            .h_full()
            .gap(10.)
            .child(bar)
            .child(settings)
            .child(self.body(compact))
            .child(self.footer())
    }
}
