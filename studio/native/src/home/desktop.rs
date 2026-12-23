use super::*;
use crate::Studio;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::stages::Form;

struct Job {
    child: Child,
    log: File,
    root: PathBuf,
    reload: bool,
    start: Instant,
    second: u64,
}

pub(super) struct Local {
    managed: bool,
    pub(super) form: Form,
    job: Option<Job>,
    output: String,
    error: bool,
}

pub(super) fn name(project: &Project) -> String {
    let path = project.root.join("studio.json");
    if path
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 65536)
        && let Ok(raw) = std::fs::read(path)
        && let Ok(data) = serde_json::from_slice::<serde_json::Value>(&raw)
        && let Some(title) = data["name"].as_str()
    {
        return title.to_owned();
    }
    project
        .root
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

impl Local {
    pub fn new(project: &Project) -> Self {
        Self {
            form: Form::new(project),
            managed: project.has("studio.json"),
            job: None,
            output: String::new(),
            error: false,
        }
    }

    pub fn pending(&self) -> bool {
        self.job.is_some()
    }

    pub fn location(&self, project: &Project, width: f32) -> El {
        let path = project.root.display().to_string();
        let tools = row()
            .gap(6.)
            .child(
                button("home.new", "New…", false, |s| s.pick_workspace(true))
                    .help("Choose an empty folder for a new project"),
            )
            .child(button("home.open", "Open…", false, |s| {
                s.pick_workspace(false)
            }))
            .child(button("home.folder", "Show files", false, |s| {
                s.open(&s.project.root.clone())
            }))
            .child(button("home.refresh", "Reload", false, |s| {
                s.load_workspace(s.project.root.clone())
            }));
        let label = txt(&path, 13., MUTED).min_w(0.).truncate().help(path);
        if width < 685. {
            col().w_full().gap(8.).child(label).child(tools)
        } else {
            toolbar().child(label.grow(1.)).child(tools)
        }
    }

    pub fn pipeline(&self, disc: bool, width: f32) -> El {
        let mut section =
            panel()
                .padding(14.)
                .gap(12.)
                .w_full()
                .child(txt("Build pipeline", 16., TEXT));
        if !self.managed {
            section = section.child(txt("To keep build files here, add a project identity to this library. Existing assets stay in place.",13.,MUTED).wrap_anywhere())
                .child(button("home.adopt","Set up this folder",false,|s| {
                    let is_library = s.home.disc || s.home.textures || s.home.prepared;
                    s.project_command(if is_library {"adopt"} else {"create"},s.project.root.clone(),None);
                }));
        } else if !disc {
            section = section.child(txt("Import a local image or an extracted disc. Studio keeps a private copy and never edits your source.",13.,MUTED).wrap_anywhere())
                .child(button("home.image","Import CUE, BIN or ISO…",false,|s| s.pick_source(false)))
                .child(button("home.tree","Import extracted folder…",false,|s| s.pick_source(true)));
        }
        if let Some(job) = &self.job {
            section = section.child(txt(format!("Running   ·   {} s", job.second), 13., ACCENT));
        } else {
            section = section.child(self.form.view());
            let mut actions = row().gap(8.);
            let status = self.form.id() == "status";
            if !status {
                actions = actions.child(button("home.plan", "Show plan", false, |s| {
                    s.pipeline_job(true)
                }));
            }
            section = section.child(actions.child(primary(
                "home.run",
                if status { "Show counts" } else { "Run stage" },
                |s| s.pipeline_job(false),
            )));
        }
        let rows = if width < 525. { 5 } else { 10 };
        let tail = self
            .output
            .lines()
            .rev()
            .take(rows)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n");
        if !tail.is_empty() {
            section = section
                .child(txt(tail, 12., if self.error { DANGER } else { MUTED }).wrap_anywhere());
        }
        section
    }
}

fn base(project: &Project, root: &Path) -> Command {
    let mut cmd = Command::new(&project.python);
    cmd.current_dir(&project.mods)
        .env("BOF3_MODPACKS_ROOT", root)
        .args(["-Bu", "-m", "studio"]);
    cmd
}

fn start(cmd: &mut Command, root: PathBuf, reload: bool) -> Result<Job, std::io::Error> {
    // Reading progress needs a separate file position from the child's stdout.
    let sink = tempfile::NamedTempFile::new()?;
    let log = sink.reopen()?;
    let child = cmd
        .stdin(Stdio::null())
        .stdout(sink.as_file().try_clone()?)
        .stderr(sink.as_file().try_clone()?)
        .spawn()?;
    Ok(Job {
        child,
        log,
        root,
        reload,
        start: Instant::now(),
        second: 0,
    })
}

fn log_tail(log: &mut File) -> std::io::Result<String> {
    let len = log.metadata()?.len();
    let offset = len.saturating_sub(8192);
    log.seek(SeekFrom::Start(offset))?;
    let mut bytes = Vec::with_capacity((len - offset) as usize);
    log.take(len - offset).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

impl Studio {
    fn can_change(&mut self) -> bool {
        if self.dirty() || self.play.busy() {
            self.error("Save your changes and finish running tasks first.");
            return false;
        }
        true
    }

    fn pick_workspace(&mut self, create: bool) {
        if !self.can_change() {
            return;
        }
        let title = if create {
            "Choose an empty project folder"
        } else {
            "Open a Studio project"
        };
        let Some(folder) = rfd::FileDialog::new().set_title(title).pick_folder() else {
            return;
        };
        if create {
            self.project_command("create", folder, None);
        } else {
            self.load_workspace(folder);
        }
    }

    fn load_workspace(&mut self, root: PathBuf) {
        if !self.can_change() {
            return;
        }
        if !root.is_dir() {
            self.error("Choose a local project directory.");
            return;
        }
        let project = Project {
            root,
            mods: self.project.mods.clone(),
            python: self.project.python.clone(),
        };
        if project.has("studio.json") {
            self.project_command("info", project.root, None);
        } else if project.has_textures()
            || project.has("disc/index.json")
            || project.has("catalog/inventory.csv")
        {
            *self = Self::with_project(project, "home".into());
        } else {
            self.error("Choose an existing Studio folder or create a new workspace.");
        }
    }

    fn pick_source(&mut self, tree: bool) {
        if !self.can_change() {
            return;
        }
        let picker = rfd::FileDialog::new();
        let choice = if tree {
            picker.pick_folder()
        } else {
            picker
                .add_filter("Disc image", &["cue", "bin", "iso"])
                .pick_file()
        };
        if let Some(file) = choice {
            self.project_command("import", self.project.root.clone(), Some(file));
        }
    }

    fn project_command(&mut self, action: &str, root: PathBuf, source: Option<PathBuf>) {
        let mut command = base(&self.project, &root);
        command.args(["project", action]).arg(&root);
        if let Some(path) = source {
            command.arg("--disc").arg(path);
        }
        self.begin_job(command, root, true);
    }

    fn pipeline_job(&mut self, dry: bool) {
        let form = &self.home.local.form;
        let mut command = base(&self.project, &self.project.root);
        command
            .args(["pipeline", form.id(), "--root"])
            .arg(&self.project.root)
            .args(form.arguments());
        if dry {
            command.arg("--dry-run");
        }
        let reload = !dry && form.id() != "status";
        self.begin_job(command, self.project.root.clone(), reload);
    }

    fn begin_job(&mut self, mut command: Command, root: PathBuf, reload: bool) {
        if !self.can_change() {
            return;
        }
        match start(&mut command, root, reload) {
            Ok(job) => {
                self.home.local.job = Some(job);
                self.home.local.output.clear();
                self.home.local.error = false;
            }
            Err(error) => self.error(error.to_string()),
        }
    }

    pub(crate) fn poll_home(&mut self, tx: &mut rune::Tx) -> bool {
        let local = &mut self.home.local;
        let Some(job) = local.job.as_mut() else {
            return false;
        };
        let status = match job.child.try_wait() {
            Ok(None) => {
                tx.wake_after(Duration::from_millis(150));
                let second = job.start.elapsed().as_secs();
                if second == job.second {
                    return false;
                }
                job.second = second;
                if let Ok(tail) = log_tail(&mut job.log) {
                    local.output = tail;
                }
                return true;
            }
            Ok(Some(status)) => status,
            Err(error) => {
                local.output = error.to_string();
                local.error = true;
                local.job = None;
                return true;
            }
        };
        let mut job = local.job.take().unwrap();
        let output = log_tail(&mut job.log).unwrap_or_else(|e| e.to_string());
        if job.reload && status.success() && !self.dirty() && !self.play.busy() {
            let previous = (job.root == self.project.root && self.home.local.managed)
                .then(|| self.home.local.form.clone());
            let project = Project {
                root: job.root,
                mods: self.project.mods.clone(),
                python: self.project.python.clone(),
            };
            *self = Self::with_project(project, "home".into());
            if let Some(mut form) = previous {
                form.after_build(&self.project);
                self.home.local.form = form;
            }
        }
        self.home.local.error = !status.success();
        self.home.local.output = output;
        true
    }
}
