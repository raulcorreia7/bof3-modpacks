#[cfg(not(target_arch = "wasm32"))]
use super::files::save_copy;
use crate::archive::{self, File};
#[cfg(not(target_arch = "wasm32"))]
use crate::storage;
use std::path::Path;
use std::path::PathBuf;

pub(super) enum Loaded {
    Index(Vec<File>),
    File {
        data: Vec<u8>,
        entry: Option<usize>,
        executable: Option<Vec<u8>>,
    },
}

#[cfg(target_arch = "wasm32")]
pub(super) type Job<T = Loaded> = crate::web::Job<T>;

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct Job<T = Loaded>(std::thread::JoinHandle<Result<T, String>>);

pub(super) fn take<T: 'static>(job: &mut Option<Job<T>>) -> Option<Result<T, String>> {
    #[cfg(target_arch = "wasm32")]
    {
        let result = job.as_mut()?.take()?;
        *job = None;
        Some(result)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if !job.as_ref()?.0.is_finished() {
            return None;
        }
        Some(
            job.take()?
                .0
                .join()
                .unwrap_or_else(|_| Err("The file reader stopped.".into())),
        )
    }
}

pub(super) fn project_file<T: Send + 'static>(
    path: PathBuf,
    parse: fn(&[u8]) -> Result<T, String>,
) -> Job<T> {
    #[cfg(target_arch = "wasm32")]
    {
        Job::spawn(async move { parse(&crate::web::get(&path).await?) })
    }
    #[cfg(not(target_arch = "wasm32"))]
    Job(std::thread::spawn(move || {
        parse(&storage::read(path).map_err(|e| e.to_string())?)
    }))
}

pub(super) fn index(root: PathBuf) -> Job {
    #[cfg(target_arch = "wasm32")]
    {
        Job::spawn(async move {
            crate::web::get(&root.join("disc/index.json")).await?;
            archive::files(&root).map(Loaded::Index)
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    Job(std::thread::spawn(move || {
        archive::files(&root).map(Loaded::Index)
    }))
}

const HEAD: usize = 4096;

pub(super) const EXE: &str = "SLUS_004.22";

pub(super) fn uses_executable(path: &str) -> bool {
    crate::field::area_number(path).is_some()
        || !bof3_formats::sprite::Reader::of(path).palettes().is_empty()
}

pub(super) fn fetch(
    root: &Path,
    file: &File,
    entry: Option<usize>,
    need_exe: bool,
) -> Result<Job, String> {
    let path = archive::path(root, &file.path)?;
    let exe = need_exe.then(|| archive::path(root, EXE).ok()).flatten();
    let bytes = file.bytes;
    let prefix = !file.path.ends_with(".EMI") && bytes > HEAD as u64;
    let loaded = move |data: Vec<u8>, executable: Option<Vec<u8>>| {
        let expected = if prefix { HEAD as u64 } else { bytes };
        if data.len() as u64 != expected {
            return Err("File size changed. Refresh the disc index.".into());
        }
        Ok(Loaded::File {
            data,
            entry,
            executable,
        })
    };
    #[cfg(target_arch = "wasm32")]
    {
        Ok(Job::spawn(async move {
            let bytes = if prefix {
                crate::web::prefix(&path, HEAD).await?
            } else {
                crate::web::get(&path).await?
            };
            let executable = match exe {
                Some(exe) => crate::web::get(&exe).await.ok(),
                None => None,
            };
            loaded(bytes, executable)
        }))
    }
    #[cfg(not(target_arch = "wasm32"))]
    Ok(Job(std::thread::spawn(move || {
        use std::io::Read;
        let mut data = Vec::new();
        let size = if prefix {
            HEAD as u64
        } else {
            bytes.saturating_add(1)
        };
        std::fs::File::open(&path)
            .and_then(|f| f.take(size).read_to_end(&mut data))
            .map_err(|e| e.to_string())?;
        loaded(data, exe.and_then(|exe| storage::read(exe).ok()))
    })))
}

pub(super) fn original(root: &Path, file: &File) -> Result<bool, String> {
    let path = archive::path(root, &file.path)?;
    let name = super::catalog::title(&file.path);
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        let doc = web_sys::window()
            .and_then(|window| window.document())
            .ok_or("Missing document.")?;
        let link = doc
            .create_element("a")
            .ok()
            .and_then(|e| e.dyn_into::<web_sys::HtmlAnchorElement>().ok())
            .ok_or("Browser downloads are unavailable.")?;
        link.set_download(name);
        link.set_href(&crate::web::url(&path));
        link.click();
        Ok(true)
    }
    #[cfg(not(target_arch = "wasm32"))]
    save_copy(&path, name)
}
