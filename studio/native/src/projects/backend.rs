//! Shared revision commands. Desktop commits changes through the local Studio catalog.
#[cfg(not(target_arch = "wasm32"))]
use crate::Project;
#[cfg(not(target_arch = "wasm32"))]
use serde::Deserialize;
use std::{collections::BTreeMap, path::PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    path::Path,
    process::Command,
};

#[derive(Clone)]
#[cfg_attr(not(target_arch = "wasm32"), derive(Deserialize))]
pub(super) struct Item {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub source: PathBuf,
    pub path: PathBuf,
    pub key: String,
    pub method: String,
    pub version: usize,
    pub versions: usize,
    pub removed: bool,
    pub bytes: u64,
    #[cfg(target_arch = "wasm32")]
    pub blobs: [web_sys::Blob; 2],
}

impl Item {
    pub fn extension(&self) -> String {
        self.path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase()
    }
    pub fn bound(&self) -> bool {
        !self.key.is_empty()
    }
    pub fn recording(&self) -> bool {
        self.kind == "audio" && crate::media::recording::format(&self.extension()).is_some()
    }

    pub fn artwork(&self) -> bool {
        self.kind == "image"
            && matches!(
                self.extension().as_str(),
                "png" | "jpeg" | "jpg" | "webp" | "tiff" | "tif"
            )
    }

    pub fn png(&self) -> bool {
        self.kind == "image" && self.extension() == "png"
    }
}

#[cfg_attr(not(target_arch = "wasm32"), derive(Deserialize))]
pub(super) struct Collection {
    #[cfg(not(target_arch = "wasm32"))]
    version: usize,
    #[cfg(not(target_arch = "wasm32"))]
    pub draft: String,
    #[cfg(not(target_arch = "wasm32"))]
    pub projects: Vec<(String, String)>,
    #[cfg(target_arch = "wasm32")]
    pub workspace: super::browser::Workspace,
    pub items: Vec<Item>,
    pub output: PathBuf,
}

#[cfg(not(target_arch = "wasm32"))]
fn validate_path(base: &Path, path: &Path) -> Result<(), String> {
    let relative = path
        .strip_prefix(base)
        .map_err(|_| "File outside project")?;
    let mut here = base.to_owned();
    for part in relative.components() {
        let std::path::Component::Normal(name) = part else {
            return Err("Invalid project path".into());
        };
        here.push(name);
        if here.is_symlink() {
            return Err("Project file links are not supported.".into());
        }
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
impl Collection {
    fn parse(root: &Path, bytes: &[u8]) -> Result<Self, String> {
        let decoded: Self =
            serde_json::from_slice(bytes).map_err(|e| format!("Invalid project response · {e}"))?;
        if decoded.version != 1 {
            return Err("Unsupported project version".into());
        }
        let mut projects = HashSet::new();
        for (id, name) in &decoded.projects {
            if (id != "studio" && (id.len() != 12 || !id.bytes().all(|b| b.is_ascii_hexdigit())))
                || !projects.insert(id)
                || name.trim().is_empty()
                || name.chars().count() > 1024
            {
                return Err("Invalid project catalog".into());
            }
        }
        if !projects.contains(&decoded.draft) {
            return Err("Missing selected project".into());
        }
        let mut ids = HashSet::new();
        let base = root.join("projects/studio");
        if root.join("projects").is_symlink() || base.is_symlink() {
            return Err("Linked project folders are unsupported.".into());
        }
        for item in &decoded.items {
            if item.id.len() != 12
                || !item.id.bytes().all(|b| b.is_ascii_hexdigit())
                || !ids.insert(&item.id)
                || item.version == 0
                || item.version > item.versions
            {
                return Err("Invalid project entry".into());
            }
            validate_path(&base, &item.path)?;
            validate_path(&base, &item.source)?;
        }
        Ok(decoded)
    }
}

pub(super) type Selection = BTreeMap<String, (usize, String)>;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum PackScope {
    #[default]
    Owners,
    Exact,
}

pub(super) enum Task {
    List,
    Open(String),
    New(String),
    Rename(String),
    Import(Vec<PathBuf>),
    ImportProject(PathBuf),
    Bind(String, String),
    Process(String, String),
    Replace(String, PathBuf),
    Edit(String, PathBuf, String),
    Revert(String, usize),
    Remove(String),
    Restore(String),
    Export {
        output: PathBuf,
        runtime: Option<(String, PackScope)>,
        selected: Selection,
        include_archived: bool,
    },
    Copy(PathBuf, PathBuf),
}

impl Task {
    pub fn label(&self) -> &'static str {
        match self {
            Self::List => "Refreshing project",
            Self::Open(_) => "Opening project",
            Self::New(_) => "Creating project",
            Self::Rename(_) => "Renaming project",
            Self::ImportProject(_) => "Opening project backup",
            Self::Import(_) => "Importing files",
            Self::Bind(..) => "Updating texture link",
            Self::Process(..) => "Processing source",
            Self::Replace(..) | Self::Edit(..) => "Saving revision",
            Self::Revert(..) => "Restoring revision",
            Self::Remove(_) => "Archiving item",
            Self::Restore(_) => "Restoring item",
            Self::Export { .. } => "Building ZIP",
            Self::Copy(..) => "Saving working copy",
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn run(self, project: &Project, draft: &str) -> Result<Change, String> {
        let mut command = Command::new(&project.python);
        command
            .current_dir(&project.mods)
            .args(["-m", "studio", "workspace", "--root"])
            .arg(&project.root)
            .args(["--project", if draft.is_empty() { "active" } else { draft }]);
        // Keep the staging directory alive until the workspace has imported the revision.
        let staging;
        match self {
            Self::List => {
                command.arg("list");
            }
            Self::Open(id) => {
                command.args(["open", &id]);
            }
            Self::New(name) => {
                command.args(["new", "--", &name]);
            }
            Self::Rename(name) => {
                command.args(["rename", "--", &name]);
            }
            Self::ImportProject(path) => {
                command.args(["import-project", "--new"]).arg(path);
            }
            Self::Import(files) => {
                command.arg("import").args(files);
            }
            Self::Bind(id, key) => {
                command.args(["bind", &id, &key]);
            }
            Self::Process(id, method) => {
                command.args(["process", &id, &method]);
                if !project.has_textures() {
                    command.arg("--without-textures");
                }
            }
            Self::Replace(id, path) => {
                command.args(["replace", &id]).arg(path);
            }
            Self::Edit(id, path, text) => {
                if path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
                {
                    serde_json::from_str::<serde::de::IgnoredAny>(&text)
                        .map_err(|e| format!("Invalid JSON · {e}"))?;
                }
                staging = tempfile::tempdir().map_err(|e| e.to_string())?;
                let temp = staging
                    .path()
                    .join(path.file_name().ok_or("Missing source name")?);
                fs::write(&temp, text).map_err(|e| e.to_string())?;
                command.args(["replace", &id]).arg(temp);
            }
            Self::Revert(id, n) => {
                command.args(["revert", &id, &n.to_string()]);
            }
            Self::Remove(id) => {
                command.args(["remove", &id]);
            }
            Self::Restore(id) => {
                command.args(["restore", &id]);
            }
            Self::Export {
                output,
                runtime,
                selected,
                include_archived,
            } => {
                command.arg("export").arg(output);
                if include_archived {
                    command.arg("--include-archived");
                }
                if let Some((edition, scope)) = runtime {
                    command.args(["--runtime", "--edition", &edition]);
                    if scope == PackScope::Exact {
                        command.arg("--exact");
                    }
                }
                for (id, (version, key)) in selected {
                    command.args(["--id", &id, "--expect", &format!("{id}:{version}:{key}")]);
                }
            }
            Self::Copy(source, path) => {
                save_copy(&source, &path).map_err(|e| format!("Could not save copy · {e}"))?;
                return Ok(Change::Copy(path));
            }
        }
        let result = command
            .output()
            .map_err(|e| format!("Could not start {} · {e}", project.python.display()))?;
        if !result.status.success() {
            let stderr = String::from_utf8_lossy(&result.stderr);
            return Err(stderr
                .lines()
                .rev()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("Workspace command failed")
                .to_owned());
        }
        Collection::parse(&project.root, &result.stdout).map(Change::Catalog)
    }
}

pub(super) enum Change {
    Catalog(Collection),
    Copy(PathBuf),
}

#[cfg(not(target_arch = "wasm32"))]
fn save_copy(source: &Path, out: &Path) -> io::Result<()> {
    let mut original = fs::File::open(source)?;
    let mut draft = tempfile::NamedTempFile::new_in(out.parent().unwrap_or(Path::new(".")))?;
    io::copy(&mut original, &mut draft)?;
    draft.flush()?;
    draft.persist_noclobber(out)?;
    Ok(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    #[test]
    fn restrict_catalog_to_workspace() {
        let base = Path::new("/data/projects/studio");
        assert!(validate_path(base, &base.join("item/01.png")).is_ok());
        assert!(validate_path(base, &base.join("../other/01.png")).is_err());
        assert!(validate_path(base, Path::new("/other/01.png")).is_err());
    }
    #[test]
    fn catalog_requires_unique_ids_and_valid_revision_numbers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("projects/studio/item/portrait.png");
        let entry = serde_json::json!({"id":"ab1234567890","name":"portrait.png","kind":"image",
            "source":path,"path":path,"key":"","method":"original","version":1,"versions":1,
            "removed":false,"bytes":42});
        let parse = |items: serde_json::Value| {
            let input = serde_json::json!({"version":1,"output":"","items":items,
                "draft":"studio","projects":[["studio","My project"]]});
            Collection::parse(dir.path(), &serde_json::to_vec(&input).unwrap())
        };
        assert!(parse(serde_json::json!([entry])).is_ok());
        assert!(parse(serde_json::json!([entry, entry])).is_err());
        let mut bad = entry;
        bad["version"] = 2.into();
        assert!(parse(serde_json::json!([bad])).is_err());
    }
    #[test]
    fn new_workspace_waits_for_the_picker_and_pins_include_the_draft() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = Project::locate();
        project.root = dir.path().to_owned();
        let mut editor = super::super::Projects::new(&project);
        assert!(editor.job.is_none());
        assert!(!project.root.join("projects").exists());
        let item: Item = serde_json::from_value(serde_json::json!({
            "id":"aabbcc112233","name":"map.png","kind":"image",
            "path":"map.png","source":"map.png","version":1,"versions":1,
            "bytes":120,"method":"original","key":"40x48-570d1eb6246e8e6c","removed":false
        }))
        .unwrap();
        editor.items.push(item);
        editor.selected = Some(0);
        editor.draft = "studio".into();
        let first = editor.pin(&project).unwrap();
        assert!(first.revision.unwrap().2.is_none());
        editor.draft = "1234567890ab".into();
        assert_ne!(editor.pin(&project).unwrap().id, first.id);
    }
    #[test]
    fn malformed_json_never_reaches_workspace() {
        let project = Project::fixture(PathBuf::new());
        let result = Task::Edit(
            "1234567890ab".into(),
            "data.json".into(),
            "{invalid}".into(),
        )
        .run(&project, "studio");
        assert!(matches!(result,Err(error) if error.contains("Invalid JSON")));
    }
    #[test]
    fn external_copy_does_not_replace_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("source");
        let out = dir.path().join("copy");
        fs::write(&src, "a").unwrap();
        save_copy(&src, &out).unwrap();
        fs::write(&src, "b").unwrap();
        assert!(save_copy(&src, &out).is_err());
        assert_eq!(fs::read_to_string(out).unwrap(), "a");
    }
}
