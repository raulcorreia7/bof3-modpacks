use super::{Origin, Pin, Source};
use serde::Serialize;
use sha2::{Sha256, digest::Output};
use std::{
    collections::HashMap,
    io::Write,
    path::{Component, Path, PathBuf},
};
use zip::{
    CompressionMethod, DateTime, ZipWriter,
    write::{SimpleFileOptions, StreamWriter},
};

pub(super) const MAX_FILE: usize = 128 << 20;
const MAX_INPUT: usize = if cfg!(target_arch = "wasm32") {
    256 << 20
} else {
    2 << 30
};
const MAX_ENTRIES: usize = 4096;
const MAX_NAME: usize = 1024;
pub(super) const SIZE_ERROR: &str =
    "Choose files up to 128 MiB each and split large selections into smaller ZIPs.";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Original,
    Modern,
    All,
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Modern => "modern",
            Self::All => "all",
        }
    }

    pub(super) fn source(self, pin: &Pin) -> Option<&Source> {
        let source = match self {
            Self::Original => pin.original.as_ref(),
            Self::Modern => pin.modern.as_ref(),
            Self::All => None,
        };
        source.filter(|s| !matches!(s, Source::Pixels(_)))
    }
}

pub(super) struct Batch {
    pub name: String,
    pub entries: Vec<Entry>,
    #[cfg(not(target_arch = "wasm32"))]
    pub root: PathBuf,
}

pub(super) struct Entry {
    pub source: Source,
    pub origin: Origin,
    role: &'static str,
    label: String,
    name: String,
    pin: usize,
}

fn relative_name(root: &Path, pin: &Pin, source: &Source, role: Mode) -> Result<String, String> {
    let relative = match source {
        Source::File(path) if pin.origin == Origin::Import => {
            PathBuf::from(path.file_name().ok_or("Missing import name.")?)
        }
        Source::File(path) => {
            let name = path
                .strip_prefix(root)
                .map_err(|_| "File outside Studio.")?;
            if !name.components().all(|c| matches!(c, Component::Normal(_))) {
                return Err("Invalid project file.".into());
            }
            if pin.revision.is_some() && role == Mode::Original {
                PathBuf::from(&pin.label)
            } else if pin.revision.is_some() {
                Path::new(&pin.label).with_extension(name.extension().unwrap_or_default())
            } else {
                name.to_owned()
            }
        }
        Source::Bytes(name, _) => PathBuf::from(name),
        #[cfg(target_arch = "wasm32")]
        Source::Blob(name, _) => PathBuf::from(name),
        Source::Pixels(_) => return Err("Preview pixels have no encoded source.".into()),
    };
    let mut name = relative.to_string_lossy().into_owned();
    if cfg!(windows) {
        name = name.replace('\\', "/");
    }
    if name.len() > MAX_NAME
        || name.contains(['\\', ':'])
        || name.chars().any(char::is_control)
        || name.split('/').any(|part| matches!(part, "" | "." | ".."))
    {
        return Err("Choose a portable, relative filename.".into());
    }
    Ok(name)
}

fn freeze(source: &Source, _name: &str) -> Result<Source, String> {
    #[cfg(target_arch = "wasm32")]
    if let Source::File(path) = source
        && (path.starts_with("/imports") || path.starts_with("/edits"))
    {
        let bytes = crate::storage::draft(path).ok_or("The local file is no longer available.")?;
        return Ok(Source::Bytes(_name.to_owned(), bytes));
    }
    Ok(source.clone())
}

impl Batch {
    pub fn plan(root: &Path, pins: &[&Pin], mode: Mode) -> Result<Self, String> {
        if pins.is_empty() || pins.len() > MAX_ENTRIES {
            return Err(format!("Choose 1 to {MAX_ENTRIES} files per ZIP."));
        }
        let mut ordered = pins.to_vec();
        ordered.sort_unstable_by_key(|pin| (&pin.label, &pin.id));
        let mut entries = vec![];
        for (index, pin) in ordered.into_iter().enumerate() {
            let start = entries.len();
            for role in [Mode::Original, Mode::Modern] {
                if mode != Mode::All && mode != role {
                    continue;
                }
                let Some(source) = role.source(pin) else {
                    continue;
                };
                let name = relative_name(root, pin, source, role)?;
                entries.push(Entry {
                    pin: index + 1,
                    label: pin.label.chars().take(256).collect(),
                    origin: pin.origin,
                    role: role.name(),
                    source: freeze(source, &name)?,
                    name,
                });
            }
            if entries.len() == start {
                return Err(format!("{} has no matching encoded file.", pin.label));
            }
        }
        if entries.len() > MAX_ENTRIES {
            return Err(format!("Choose up to {MAX_ENTRIES} files per ZIP."));
        }
        Ok(Self {
            name: format!("bof3-compare-{}.zip", mode.name()),
            entries,
            #[cfg(not(target_arch = "wasm32"))]
            root: root.to_owned(),
        })
    }
}

#[derive(Clone, Serialize)]
struct Object {
    path: String,
    sha256: String,
    bytes: usize,
}

#[derive(Serialize)]
struct Record {
    pin: usize,
    label: String,
    origin: Origin,
    role: &'static str,
    name: String,
    #[serde(flatten)]
    object: Object,
}

#[derive(Serialize)]
struct Manifest {
    version: u8,
    files: Vec<Record>,
}

pub(super) struct Bundle<W: Write> {
    zip: ZipWriter<StreamWriter<W>>,
    objects: HashMap<Output<Sha256>, Object>,
    files: HashMap<PathBuf, Object>,
    index: Manifest,
    remaining: usize,
}

impl<W: Write> Bundle<W> {
    pub fn new(out: W) -> Self {
        Self {
            zip: ZipWriter::new_stream(out),
            objects: HashMap::new(),
            files: HashMap::new(),
            index: Manifest {
                version: 1,
                files: vec![],
            },
            remaining: MAX_INPUT,
        }
    }

    pub fn limit(&self) -> usize {
        self.remaining.min(MAX_FILE)
    }

    pub fn check(&self, len: usize) -> Result<(), String> {
        if len > self.limit() {
            return Err(SIZE_ERROR.into());
        }
        Ok(())
    }

    fn record(&mut self, entry: &Entry, object: Object) {
        self.index.files.push(Record {
            pin: entry.pin,
            label: entry.label.clone(),
            origin: entry.origin,
            role: entry.role,
            name: entry.name.clone(),
            object,
        });
    }

    // Different treatments can share the same 1× file. Read that file once.
    pub fn reuse(&mut self, entry: &Entry) -> bool {
        if let Source::File(path) = &entry.source
            && let Some(object) = self.files.get(path).cloned()
        {
            self.record(entry, object);
            return true;
        }
        false
    }

    fn start(&mut self, name: &str) -> Result<(), String> {
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .last_modified_time(DateTime::default());
        self.zip
            .start_file(name, options)
            .map_err(|e| e.to_string())
    }

    pub fn add(
        &mut self,
        entry: &Entry,
        len: usize,
        digest: Output<Sha256>,
    ) -> Result<Option<&mut dyn Write>, String> {
        self.check(len)?;
        self.remaining -= len;
        let (object, fresh) = if let Some(object) = self.objects.get(&digest) {
            (object.clone(), false)
        } else {
            let path = format!("{}/{:04}/{}", entry.role, entry.pin, entry.name);
            let object = Object {
                path,
                sha256: format!("{digest:x}"),
                bytes: len,
            };
            self.start(&object.path)?;
            self.objects.insert(digest, object.clone());
            (object, true)
        };
        if let Source::File(path) = &entry.source {
            self.files.insert(path.clone(), object.clone());
        }
        self.record(entry, object);
        Ok(fresh.then_some(&mut self.zip))
    }

    pub fn finish(mut self) -> Result<usize, String> {
        let data = serde_json::to_vec_pretty(&self.index).map_err(|e| e.to_string())?;
        self.start("manifest.json")?;
        self.zip.write_all(&data).map_err(|e| e.to_string())?;
        let mut writer = self.zip.finish().map_err(|e| e.to_string())?;
        writer.flush().map_err(|e| e.to_string())?;
        Ok(self.objects.len())
    }
}
