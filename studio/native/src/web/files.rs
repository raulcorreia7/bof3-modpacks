use super::{Job, error, window};
use crate::storage;
use js_sys::{Array, Promise, Uint8Array};
use std::cell::Cell;
use std::path::PathBuf;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{Blob, HtmlAnchorElement, HtmlInputElement, Url};

const MAX_IMPORT: u64 = 256 * 1024 * 1024;
thread_local! { static SEQUENCE: Cell<u64> = const { Cell::new(0) }; }

fn document() -> Result<web_sys::Document, String> {
    window()?
        .document()
        .ok_or_else(|| "No browser document is available".into())
}

/// Allocate session names without copying file contents into WASM memory.
pub(crate) async fn select_files(
    accept: &str,
    multiple: bool,
) -> Result<Vec<(PathBuf, Blob)>, String> {
    let input: HtmlInputElement = document()?
        .create_element("input")
        .map_err(error)?
        .dyn_into()
        .map_err(|_| "Cannot open the file picker")?;
    input.set_type("file");
    input.set_accept(accept);
    input.set_multiple(multiple);
    let picked = Promise::new(&mut |resolve, _| {
        input.set_onchange(Some(&resolve));
        input.set_oncancel(Some(&resolve));
    });
    input.click();
    let result = JsFuture::from(picked).await;
    input.set_onchange(None);
    input.set_oncancel(None);
    result.map_err(error)?;
    let selection = input.files().ok_or("No files selected")?;
    let files: Vec<_> = (0..selection.length())
        .filter_map(|i| selection.get(i))
        .collect();
    if files.is_empty() {
        return Err("Import canceled".into());
    }
    if files.iter().map(|f| f.size()).sum::<f64>() > MAX_IMPORT as f64 {
        return Err("Select up to 256 MiB at a time".into());
    }
    let mut pending = Vec::new();
    for file in files {
        let name = file.name();
        if matches!(name.as_str(), "" | "." | "..") || name.contains(['/', '\\', '\0']) {
            return Err("Invalid filename".into());
        }
        let id = SEQUENCE.with(|seq| {
            seq.set(seq.get() + 1);
            seq.get()
        });
        let path = PathBuf::from(format!("/imports/{id}")).join(name);
        pending.push((path, file.into()));
    }
    Ok(pending)
}

pub(crate) async fn bytes(body: &Blob) -> Result<Vec<u8>, String> {
    let buffer = JsFuture::from(body.array_buffer()).await.map_err(error)?;
    Ok(Uint8Array::new(&buffer).to_vec())
}

async fn select(accept: &str, multiple: bool) -> Result<Vec<PathBuf>, String> {
    let mut pending = Vec::new();
    for (path, file) in select_files(accept, multiple).await? {
        let bytes = JsFuture::from(file.array_buffer()).await.map_err(error)?;
        pending.push((path, Uint8Array::new(&bytes)));
    }
    pending
        .into_iter()
        .map(|(path, bytes)| {
            storage::write(&path, bytes.to_vec()).map_err(|e| e.to_string())?;
            Ok(path)
        })
        .collect()
}

pub async fn choose(accept: &str) -> Result<PathBuf, String> {
    select(accept, false)
        .await?
        .pop()
        .ok_or_else(|| "No file selected".to_string())
}

pub fn pick(accept: &str) -> Job<PathBuf> {
    let accept = accept.to_owned();
    Job::spawn(async move { choose(&accept).await })
}

pub fn pick_many(accept: &str) -> Job<Vec<PathBuf>> {
    let accept = accept.to_owned();
    Job::spawn(async move { select(&accept, true).await })
}

pub(crate) fn save(name: &str, blob: &Blob) -> Result<(), String> {
    let doc = document()?;
    let body = doc.body().ok_or("No document body")?;
    let link: HtmlAnchorElement = doc
        .create_element("a")
        .map_err(error)?
        .dyn_into()
        .map_err(|_| "Cannot create a download link")?;
    let href = Url::create_object_url_with_blob(blob).map_err(error)?;
    link.set_download(name);
    link.set_href(&href);
    link.set_hidden(true);
    let attached = body.append_child(&link).map_err(error);
    if attached.is_ok() {
        link.click();
        link.remove();
    }
    spawn_local(async move {
        gloo_timers::future::TimeoutFuture::new(30_000).await;
        let _ = Url::revoke_object_url(&href);
    });
    attached.map(|_| ())
}

pub fn download(name: &str, bytes: &[u8]) -> Result<(), String> {
    let parts = Array::of1(&Uint8Array::from(bytes));
    save(
        name,
        &Blob::new_with_u8_array_sequence(&parts).map_err(error)?,
    )
}
