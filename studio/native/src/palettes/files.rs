//! The two transports share palette formats and only Enhanced pack cooking needs a backend.
use super::{
    catalog::{Index, Swatch},
    codec::Palette,
    document::Document,
};
use crate::{Project, storage};
use std::path::{Path, PathBuf};

pub fn record(path: &Path, swatch: &Swatch) -> PathBuf {
    path.with_file_name("records")
        .join(format!("{}.json", swatch.detail))
}

pub const FORMATS: [(&str, &str); 5] = [
    ("json", "JSON · lossless"),
    ("clut", "CLUT · raw"),
    ("gpl", "GPL · GIMP / Krita"),
    ("pal", "PAL · JASC"),
    ("png", "PNG · swatches"),
];
pub enum Request {
    Import,
    Export(String),
    Pack(String),
}
pub struct ResultFile {
    pub record: usize,
    pub imported: bool,
    pub words: Vec<u16>,
    pub path: PathBuf,
}
fn import(palette: &Palette, path: &Path) -> Result<Vec<u16>, String> {
    let kind = path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let raw = storage::read(path).map_err(|e| e.to_string())?;
    palette.decode(&raw, &kind)
}

#[cfg(target_arch = "wasm32")]
pub type Task<T> = crate::web::Job<T>;

#[cfg(target_arch = "wasm32")]
pub fn load(path: PathBuf, requested: Option<String>) -> Task<Document> {
    use crate::web::get;
    Task::spawn(async move {
        let data = get(&path).await?;
        if !path.ends_with("swatches.json") {
            return Document::parse(&data);
        }
        let index = Index::parse(&data)?;
        let start = index.start(requested.as_deref())?;
        let source = record(&path, &index.records[start]);
        index.first(start, &get(&source).await?)
    })
}

#[cfg(target_arch = "wasm32")]
pub fn start(_: &Project, doc: &Document, request: Request) -> Option<Task<ResultFile>> {
    use crate::web;
    let palette = Palette::from(doc.source());
    let record = doc.selected;
    let words = doc.history().words.clone();
    let imported = matches!(request, Request::Import);
    Some(Task::spawn(async move {
        let (path, words) = match request {
            Request::Import => {
                let path = web::choose(".clut,.json,.gpl,.pal,.png").await?;
                let words = import(&palette, &path);
                storage::remove(&path);
                (path, words?)
            }
            Request::Export(kind) => {
                let name = format!("{}.{kind}", palette.id);
                let bytes = palette.encode(&words, &kind)?;
                let saved = palette.decode(&bytes, &kind)?;
                web::download(&name, &bytes)?;
                (PathBuf::from(name), saved)
            }
            Request::Pack(edition) => {
                let name = format!("{}-{edition}.zip", palette.id);
                let data = serde_json::json!({"id":palette.id,"sha256":palette.sha256,"edition":edition,"words":words});
                web::send_download(
                    "/palettes/cook",
                    "application/json",
                    data.to_string().into_bytes(),
                    &name,
                )
                .await?;
                (PathBuf::from(name), words)
            }
        };
        Ok(ResultFile {
            record,
            imported,
            path,
            words,
        })
    }))
}

#[cfg(not(target_arch = "wasm32"))]
pub use desktop::{Task, load, start};

#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use super::*;
    use std::{io::Write, sync::mpsc};

    pub struct Task<T>(mpsc::Receiver<Result<T, String>>);
    impl<T: Send + 'static> Task<T> {
        fn spawn(job: impl FnOnce() -> Result<T, String> + Send + 'static) -> Self {
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(job());
            });
            Self(rx)
        }
        pub fn take(&mut self) -> Option<Result<T, String>> {
            match self.0.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err("Palette task interrupted".into()))
                }
            }
        }
    }

    pub fn load(path: PathBuf, requested: Option<String>) -> Task<Document> {
        Task::spawn(move || {
            let read = |file: &Path| storage::read(file).map_err(|e| e.to_string());
            let data = read(&path)?;
            if !path.ends_with("swatches.json") {
                return Document::parse(&data);
            }
            use sha2::{Digest, Sha256};
            let full = read(&path.with_file_name("index.json"))?;
            let Ok(index) = Index::parse(&data) else {
                return Document::parse(&full);
            };
            if index.source_sha256 != format!("{:x}", Sha256::digest(&full)) {
                return Document::parse(&full);
            }
            let start = index.start(requested.as_deref())?;
            let source = record(&path, &index.records[start]);
            index.first(start, &read(&source)?)
        })
    }

    pub fn start(project: &Project, doc: &Document, request: Request) -> Option<Task<ResultFile>> {
        let palette = Palette::from(doc.source());
        let record = doc.selected;
        let words = doc.history().words.clone();
        let dialog = rfd::FileDialog::new();
        let imported = matches!(request, Request::Import);
        let path = match &request {
            Request::Import => dialog
                .add_filter("Palette", &["clut", "json", "gpl", "pal", "png"])
                .pick_file(),
            Request::Export(kind) => dialog
                .set_file_name(format!("{}.{kind}", palette.id))
                .add_filter("Palette", &[kind.as_str()])
                .save_file(),
            Request::Pack(name) => dialog
                .set_file_name(format!("{}-{name}.zip", palette.id))
                .add_filter("Enhanced overrides", &["zip"])
                .save_file(),
        }?;
        let mut cook = std::process::Command::new(&project.python);
        cook.current_dir(&project.mods)
            .args(["-m", "studio", "palettes", "cook"])
            .arg(&project.root)
            .arg(&palette.id);
        Some(Task::spawn(move || {
            let words = match request {
                Request::Import => import(&palette, &path)?,
                Request::Export(kind) => {
                    if !path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case(std::ffi::OsStr::new(&kind)))
                    {
                        return Err(format!("Use the selected .{kind} extension"));
                    }
                    let data = palette.encode(&words, &kind)?;
                    let saved = palette.decode(&data, &kind)?;
                    std::fs::File::create_new(&path)
                        .and_then(|mut f| f.write_all(&data))
                        .map_err(|e| e.to_string())?;
                    saved
                }
                Request::Pack(edition) => {
                    let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
                    let input = temp.path().join("input.json");
                    storage::write(&input, palette.encode(&words, "json")?)
                        .map_err(|e| e.to_string())?;
                    let result = cook
                        .arg(input)
                        .arg(&path)
                        .args(["--edition", &edition])
                        .output()
                        .map_err(|e| e.to_string())?;
                    if !result.status.success() {
                        return Err(String::from_utf8_lossy(&result.stderr)
                            .lines()
                            .last()
                            .unwrap_or("Palette conversion failed")
                            .to_owned());
                    }
                    words
                }
            };
            Ok(ResultFile {
                record,
                imported,
                words,
                path,
            })
        }))
    }
}
