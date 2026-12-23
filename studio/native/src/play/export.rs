//! Both platforms ask the same pack builders for an immutable recipe snapshot.
use super::*;

#[derive(serde::Serialize)]
pub(super) enum Target {
    Mix,
    #[serde(rename = "id")]
    Set(String),
    #[serde(rename = "keys")]
    Keys(Vec<String>),
}

impl Target {
    fn filename(&self) -> String {
        match self {
            Self::Mix => "bof3-mix.zip".into(),
            Self::Keys(_) => "bof3-selection.zip".into(),
            Self::Set(id) => format!(
                "bof3-{}.zip",
                id.chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect::<String>()
            ),
        }
    }

    #[cfg(any(target_arch = "wasm32", test))]
    pub(super) fn request(
        &self,
        artwork: &recipe::Artwork,
    ) -> Result<(&'static str, Vec<u8>), String> {
        let (endpoint, payload) = match self {
            Self::Mix => ("/mix", serde_json::to_vec(artwork)),
            Self::Set(_) | Self::Keys(_) => {
                #[derive(serde::Serialize)]
                struct Selection<'a> {
                    #[serde(flatten)]
                    target: &'a Target,
                    recipe: &'a recipe::Artwork,
                }
                (
                    "/mix/subset",
                    serde_json::to_vec(&Selection {
                        target: self,
                        recipe: artwork,
                    }),
                )
            }
        };
        let payload = payload.map_err(|e| e.to_string())?;
        if payload.len() > 12 * 1024 * 1024 {
            return Err(
                "This recipe exceeds the 12 MiB server limit. Choose fewer texture overrides."
                    .into(),
            );
        }
        Ok((endpoint, payload))
    }
}

#[cfg(not(target_arch = "wasm32"))]
type Task = std::thread::JoinHandle<Result<PathBuf, String>>;
#[cfg(target_arch = "wasm32")]
type Task = crate::web::Job<()>;

pub(super) struct Job {
    task: Task,
    pub(super) saved: Option<recipe::SavedMix>,
}

impl Play {
    fn prepare_zip(&mut self, project: &Project, set: bool) -> Result<(), String> {
        let (target, artwork) = if set {
            let (id, artwork) = self.set_for_zip()?;
            let target = self
                .bindings
                .as_ref()
                .and_then(bindings::Browser::selected_keys)
                .map_or_else(|| Target::Set(id.to_owned()), Target::Keys);
            (target, artwork)
        } else {
            (Target::Mix, self.portable_artwork()?)
        };
        self.start_zip(project, target, artwork)
    }

    pub(crate) fn export_draws(
        &mut self,
        project: &Project,
        draws: Vec<(String, String)>,
    ) -> Result<(), String> {
        let (target, artwork) = self.frozen_draws(draws)?;
        self.start_zip(project, target, artwork)
    }

    fn frozen_draws(
        &self,
        draws: Vec<(String, String)>,
    ) -> Result<(Target, recipe::Artwork), String> {
        if draws.is_empty() {
            return Err("Choose textures to export.".into());
        }
        let mut textures = BTreeMap::new();
        for (key, edition) in draws {
            if !self.installed.contains(&edition.as_str()) {
                return Err(format!("Missing {edition} artwork."));
            }
            if let Some(previous) = textures.insert(key.clone(), edition.clone())
                && previous != edition
            {
                return Err(format!("Choose one edition for {key}."));
            }
        }
        let keys = textures.keys().cloned().collect();
        let artwork = self.selected_artwork(Vec::new(), textures);
        Ok((Target::Keys(keys), artwork))
    }

    fn start_zip(
        &mut self,
        project: &Project,
        target: Target,
        artwork: recipe::Artwork,
    ) -> Result<(), String> {
        if self.export.is_some() || self.busy() {
            return Err("Wait for the current operation to finish.".into());
        }
        let set = !matches!(target, Target::Mix);
        let name = target.filename();
        #[cfg(not(target_arch = "wasm32"))]
        let task = {
            let Some(mut output) = rfd::FileDialog::new()
                .set_title("Export Enhanced artwork")
                .add_filter("ZIP archive", &["zip"])
                .set_file_name(&name)
                .save_file()
            else {
                return Ok(());
            };
            if output.extension().is_none() {
                output.set_extension("zip");
            }
            if output.exists()
                || !output
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
            {
                return Err("Choose a new ZIP filename to preserve existing files.".into());
            }
            let project = Project {
                root: project.root.clone(),
                mods: project.mods.clone(),
                python: project.python.clone(),
            };
            std::thread::spawn(move || build(&project, &target, &artwork, &output).map(|()| output))
        };
        #[cfg(target_arch = "wasm32")]
        let task = {
            let _ = project;
            let (endpoint, bytes) = target.request(&artwork)?;
            crate::web::Job::spawn(async move {
                crate::web::send_download(endpoint, "application/json", bytes, &name).await
            })
        };
        #[cfg(not(target_arch = "wasm32"))]
        let saved = (!set).then(|| self.mix_snapshot());
        #[cfg(target_arch = "wasm32")]
        let saved = (!set).then(|| self.snapshot());
        self.export = Some(Job { task, saved });
        self.status = if set {
            "Building the selected draws and their masks…"
        } else {
            "Building enabled artwork, item packs and media…"
        }
        .into();
        self.zip_notice = Some(Ok(self.status.clone()));
        Ok(())
    }

    pub(crate) fn take_zip_notice(&mut self) -> Option<Result<String, String>> {
        self.zip_notice.take()
    }

    pub(super) fn poll_export(&mut self) -> bool {
        let Some(job) = self.export.as_mut() else {
            return false;
        };
        #[cfg(not(target_arch = "wasm32"))]
        if !job.task.is_finished() {
            return false;
        }
        #[cfg(target_arch = "wasm32")]
        let Some(result) = job.task.take() else {
            return false;
        };
        let job = self.export.take().unwrap();
        #[cfg(not(target_arch = "wasm32"))]
        let result = job
            .task
            .join()
            .unwrap_or_else(|_| Err("Pack builder stopped.".into()))
            .map(|path| format!("Built {}", path.display()));
        #[cfg(target_arch = "wasm32")]
        let result = result.map(|()| "ZIP download started.".to_owned());
        self.finish_export(job.saved, result);
        true
    }

    fn finish_export(
        &mut self,
        snapshot: Option<recipe::SavedMix>,
        result: Result<String, String>,
    ) {
        if result.is_ok()
            && let Some(saved) = snapshot
        {
            self.saved = saved;
        }
        self.zip_notice = Some(result.clone());
        self.status = result.unwrap_or_else(|e| e);
    }

    pub(super) fn footer(&self) -> El {
        let mut bar = row().w_full().gap(8.).items_center().child(
            txt(&self.status, 13., MUTED)
                .grow(1.)
                .min_w(0.)
                .wrap_anywhere(),
        );
        if self.export.is_some() {
            return bar.child(txt("Building ZIP…", 13., ACCENT));
        }
        if self.busy() || !self.control.is_empty() || self.packs.is_empty() {
            return bar;
        }
        if self.page == Page::Sets
            && self
                .bindings
                .as_ref()
                .is_some_and(bindings::Browser::has_selection)
        {
            bar = bar.child(button("play.zip.set", "Set ZIP", false, |s| {
                if let Err(e) = s.play.prepare_zip(&s.project, true) {
                    s.play.status = e;
                }
            }));
        }
        bar.child(primary("play.zip.mix", "Mix ZIP", |s| {
            if let Err(e) = s.play.prepare_zip(&s.project, false) {
                s.play.status = e;
            }
        }))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn build(
    project: &Project,
    target: &Target,
    artwork: &recipe::Artwork,
    output: &Path,
) -> Result<(), String> {
    let dir = output.parent().ok_or("Choose a ZIP destination.")?;
    let recipe = tempfile::NamedTempFile::new()
        .map_err(|e| e.to_string())?
        .into_temp_path();
    fs::write(
        &recipe,
        serde_json::to_vec(artwork).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    // The CLI replaces its target after verification. Publish without replacing
    // a file another process might have created during a long build.
    let zip = tempfile::Builder::new()
        .suffix(".zip")
        .tempfile_in(dir)
        .map_err(|e| e.to_string())?
        .into_temp_path();
    let mut command = Command::new(&project.python);
    command.current_dir(&project.mods).args(["-m", "studio"]);
    let key_file;
    match target {
        Target::Mix => {
            command
                .arg("mix")
                .arg(&recipe)
                .arg(&zip)
                .arg("--root")
                .arg(&project.root);
        }
        Target::Set(_) | Target::Keys(_) => {
            command.arg("subset").arg(&project.root);
            if let Target::Keys(keys) = target {
                key_file = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
                serde_json::to_writer(key_file.as_file(), keys).map_err(|e| e.to_string())?;
                command.arg("--keys").arg(key_file.path());
            } else if let Target::Set(id) = target {
                command.arg(id);
            }
            command.arg(&recipe).arg(&zip);
        }
    }
    let result = command
        .output()
        .map_err(|e| format!("Cannot run the Studio builder · {e}"))?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr)
            .lines()
            .last()
            .unwrap_or("ZIP build failed.")
            .to_owned());
    }
    let mut file = fs::File::open(&zip).map_err(|e| e.to_string())?;
    let mut signature = [0u8; 4];
    std::io::Read::read_exact(&mut file, &mut signature).map_err(|e| e.to_string())?;
    if signature != *b"PK\x03\x04" {
        return Err("Builder did not produce a ZIP.".into());
    }
    drop(file);
    zip.persist_noclobber(output).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires BOF3_MODPACKS_ROOT with installed packs and the Studio CLI"]
    fn installed_draw_pins_keep_all_keys_and_their_frozen_editions() -> Result<(), String> {
        let project = Project {
            root: crate::test_root(),
            mods: Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
            python: std::env::var_os("BOF3_STUDIO_PYTHON")
                .unwrap_or_else(|| "python3".into())
                .into(),
        };
        let mut play = Play::new(&project);
        let keys = play
            .packs
            .values()
            .flatten()
            .take(2)
            .cloned()
            .collect::<Vec<_>>();
        play.open_keys(keys.clone())?;
        assert!(!play.dirty());
        let original = play.pin(&project)?;
        assert_eq!(original.draws.len(), 2);
        assert!(original.original.is_none() && original.modern.is_none());
        play.assign_set(Some("faithful"))?;
        let updated = play.pin(&project)?;
        assert_ne!(original.id, updated.id);
        assert!(
            updated
                .draws
                .iter()
                .all(|(_, edition)| edition == "faithful")
        );
        let (target, artwork) = play.frozen_draws(original.draws.clone())?;
        let temp = tempfile::tempdir().unwrap();
        let output = temp.path().join(target.filename());
        build(&project, &target, &artwork, &output)?;
        let mut zip = zip::ZipArchive::new(fs::File::open(output).unwrap()).unwrap();
        let selection: serde_json::Value =
            serde_json::from_reader(zip.by_name("selection.json").unwrap()).unwrap();
        let actual = selection["keys"].as_object().unwrap();
        assert_eq!(actual.len(), 2);
        for (key, edition) in original.draws {
            assert!(
                actual[&key]["owner"]
                    .as_str()
                    .unwrap()
                    .starts_with(&format!("{edition}-"))
            );
        }
        assert_eq!(play.pin(&project)?.id, updated.id);
        Ok(())
    }

    #[test]
    fn frozen_keys_serialize_without_mutating_the_mix() -> Result<(), String> {
        let temp = tempfile::tempdir().unwrap();
        let mut play = Play::new(&Project {
            root: temp.path().into(),
            mods: temp.path().into(),
            python: "python3".into(),
        });
        play.installed = vec!["faithful", "revamp"];
        let draw = ("8x8-0000000000000000".to_owned(), "faithful".to_owned());
        let (target, artwork) = play.frozen_draws(vec![draw.clone(), draw.clone()])?;
        let (endpoint, bytes) = target.request(&artwork)?;
        assert_eq!(endpoint, "/mix/subset");
        let payload: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert!(payload.get("id").is_none());
        assert_eq!(payload["keys"], serde_json::json!([draw.0]));
        assert_eq!(payload["recipe"]["textures"][&draw.0], draw.1);
        assert!(
            play.frozen_draws(vec![draw.clone(), (draw.0, "revamp".into())])
                .is_err()
        );
        assert!(play.frozen_draws(vec![]).is_err());
        assert!(!play.dirty());
        Ok(())
    }

    #[test]
    fn only_a_successful_full_export_saves_its_original_snapshot() {
        let temp = tempfile::tempdir().unwrap();
        let mut play = Play::new(&Project {
            root: temp.path().to_owned(),
            mods: temp.path().to_owned(),
            python: "python3".into(),
        });
        assert!(!play.dirty());
        play.profile = "radiant";
        assert!(play.dirty());
        play.finish_export(Some(play.snapshot()), Err("Download failed".into()));
        assert!(play.dirty());
        assert_eq!(play.take_zip_notice(), Some(Err("Download failed".into())));
        assert!(play.take_zip_notice().is_none());
        play.finish_export(None, Ok("Set ZIP".into()));
        assert!(play.dirty());
        let submitted = play.snapshot();
        play.profile = "4x";
        play.finish_export(Some(submitted), Ok("Mix ZIP".into()));
        assert!(play.dirty());
        play.profile = "radiant";
        assert!(!play.dirty());
    }
}
