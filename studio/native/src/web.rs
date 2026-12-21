//! Browser transport for the same project paths and operations used on the desktop.
mod files;
pub(crate) use files::{bytes, save as download_blob, select_files};
pub(crate) mod watch;
pub use files::{choose, download, pick, pick_many};

use crate::storage;
use js_sys::Uint8Array;
use std::cell::RefCell;
use std::future::Future;
use std::path::Path;
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{RequestInit, Response};

thread_local! {
    static WAKE: RefCell<Option<rune::Waker>> = const { RefCell::new(None) };
}

pub(crate) fn set_waker(waker: rune::Waker) {
    WAKE.with_borrow_mut(|wake| *wake = Some(waker));
}

/// Single-consumer task. The UI can keep its current document visible while loading.
pub struct Job<T>(Rc<RefCell<Option<Result<T, String>>>>);

impl<T> Job<T> {
    pub(crate) fn ready(value: Result<T, String>) -> Self {
        Self(Rc::new(RefCell::new(Some(value))))
    }

    pub fn spawn(future: impl Future<Output = Result<T, String>> + 'static) -> Self
    where
        T: 'static,
    {
        let pending = Self(Rc::default());
        let result = Rc::clone(&pending.0);
        spawn_local(async move {
            let ready = future.await;
            result.replace(Some(ready));
            if let Some(wake) = WAKE.with_borrow(Clone::clone) {
                wake();
            }
        });
        pending
    }

    pub fn take(&mut self) -> Option<Result<T, String>> {
        self.0.take()
    }
}

fn window() -> Result<web_sys::Window, String> {
    web_sys::window().ok_or_else(|| "No browser window is available".into())
}

fn error(e: JsValue) -> String {
    e.dyn_ref::<js_sys::Error>()
        .map(|v| String::from(v.message()))
        .or_else(|| e.as_string())
        .unwrap_or_else(|| format!("{e:?}"))
}

fn asset(path: &Path) -> (&str, Option<&'static str>) {
    let name = path.to_str().unwrap_or("").trim_start_matches('/');
    match name {
        "bindings/index.json" | "data/index.json" | "dialogue/index.json"
            if storage::published(path) =>
        {
            (name, None)
        }
        "bindings/index.json" => ("bindings/index.js", Some("window.assetBindings=")),
        "data/index.json" => ("data/index.js", Some("window.gameData=")),
        "dialogue/index.json" => ("dialogue/index.js", Some("window.dialogueData=")),
        _ => (name, None),
    }
}

pub fn url(path: &Path) -> String {
    let (name, _) = asset(path);
    let public_index = matches!(
        name,
        "originals/textures.json"
            | "frames/index.json"
            | "bindings/index.json"
            | "data/index.json"
            | "dialogue/index.json"
    ) || (name.starts_with("frames/") && name.ends_with("/frames.json"));
    let mut href = if public_index {
        String::from("/app/catalog")
    } else {
        String::new()
    };
    for part in name.split('/') {
        if matches!(part, "" | "." | "..") || part.contains(['\\', '\0']) {
            return "/app/invalid".into();
        }
        href.push('/');
        href.push_str(&String::from(js_sys::encode_uri_component(part)));
    }
    href
}

async fn response(path: &str, options: &RequestInit) -> Result<Response, String> {
    if !path.starts_with('/') || path.starts_with("//") || path.contains(['\\', '\r', '\n', '\t']) {
        return Err("Expected a local Studio URL".into());
    }
    let raw = JsFuture::from(window()?.fetch_with_str_and_init(path, options))
        .await
        .map_err(|e| format!("{path} · {}", error(e)))?;
    let res: Response = raw.dyn_into().map_err(error)?;
    if !res.ok() {
        let message = JsFuture::from(res.text().map_err(error)?)
            .await
            .ok()
            .and_then(|v| v.as_string())
            .filter(|s| !s.starts_with('<'))
            .unwrap_or_default();
        return Err(format!(
            "{} · {path} · {}",
            res.status(),
            message.trim().chars().take(240).collect::<String>()
        ));
    }
    Ok(res)
}

async fn body(res: Response) -> Result<Vec<u8>, String> {
    let bytes = JsFuture::from(res.array_buffer().map_err(error)?)
        .await
        .map_err(error)?;
    Ok(Uint8Array::new(&bytes).to_vec())
}

pub(crate) async fn prefix(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let end = limit.checked_sub(1).ok_or("Empty preview range")?;
    let request = RequestInit::new();
    let headers = web_sys::Headers::new().map_err(error)?;
    headers
        .set("Range", &format!("bytes=0-{end}"))
        .map_err(error)?;
    request.set_headers_headers(&headers);
    let response = response(&url(path), &request).await?;
    if response.status() != 206 {
        return Err(format!(
            "Preview requires HTTP byte ranges · {}",
            response.status()
        ));
    }
    body(response).await
}

pub async fn get_uncached(path: &str) -> Result<Vec<u8>, String> {
    body(response(path, &RequestInit::new()).await?).await
}

fn unwrap_catalog(path: &Path, bytes: &mut Vec<u8>) -> Result<(), String> {
    if let (_, Some(prefix)) = asset(path) {
        bytes.truncate(bytes.trim_ascii_end().len());
        if !bytes.starts_with(prefix.as_bytes()) || bytes.pop() != Some(b';') {
            return Err(format!("Invalid Studio catalog · {}", path.display()));
        }
        bytes.drain(..prefix.len());
    }
    Ok(())
}

/// Keep large sources out of the preview cache and WASM linear memory.
pub(crate) async fn download_asset(path: &Path, limit: usize) -> Result<web_sys::Blob, String> {
    let url = url(path);
    if url == "/app/invalid" {
        return Err("Choose a published Studio file.".into());
    }
    let res = response(&url, &RequestInit::new()).await?;
    let length = res
        .headers()
        .get("Content-Length")
        .map_err(error)?
        .and_then(|value| value.parse::<u64>().ok());
    if res.status() != 200 || res.redirected() || length.is_some_and(|size| size > limit as u64) {
        return Err(format!("Unavailable or oversized download · {url}"));
    }
    let blob = JsFuture::from(res.blob().map_err(error)?)
        .await
        .map_err(error)?
        .dyn_into::<web_sys::Blob>()
        .map_err(error)?;
    if blob.size() > limit as f64 {
        return Err(format!("Split this download into smaller ZIPs · {url}"));
    }
    if asset(path).1.is_none() {
        return Ok(blob);
    }
    let raw = JsFuture::from(blob.array_buffer()).await.map_err(error)?;
    let mut bytes = Uint8Array::new(&raw).to_vec();
    unwrap_catalog(path, &mut bytes)?;
    let parts = js_sys::Array::of1(&Uint8Array::from(bytes.as_slice()));
    web_sys::Blob::new_with_u8_array_sequence(&parts).map_err(error)
}

pub async fn get(path: &Path) -> Result<Vec<u8>, String> {
    if let Ok(bytes) = storage::read(path) {
        return Ok(bytes);
    }
    let mut bytes = get_uncached(&url(path)).await?;
    unwrap_catalog(path, &mut bytes)?;
    storage::remember(path, &bytes);
    Ok(bytes)
}

pub fn fetch(path: &Path) -> Job<Vec<u8>> {
    let path = path.to_owned();
    Job::spawn(async move { get(&path).await })
}

async fn submit(path: &str, mime: &str, bytes: Vec<u8>) -> Result<Response, String> {
    let options = RequestInit::new();
    options.set_method("POST");
    let headers = web_sys::Headers::new().map_err(error)?;
    headers.set("Content-Type", mime).map_err(error)?;
    options.set_headers_headers(&headers);
    options.set_body(&Uint8Array::from(bytes.as_slice()));
    drop(bytes);
    response(path, &options).await
}

pub async fn send(path: &str, mime: &str, bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    body(submit(path, mime, bytes).await?).await
}

/// Keep large pack downloads in the browser's blob store, outside WASM linear memory.
pub async fn send_download(
    path: &str,
    mime: &str,
    bytes: Vec<u8>,
    filename: &str,
) -> Result<(), String> {
    let response = submit(path, mime, bytes).await?;
    let blob = JsFuture::from(response.blob().map_err(error)?)
        .await
        .map_err(error)?;
    download_blob(filename, &blob.dyn_into().map_err(error)?)
}

pub fn post(path: &str, mime: &str, bytes: Vec<u8>) -> Job<Vec<u8>> {
    let (path, mime) = (path.to_owned(), mime.to_owned());
    Job::spawn(async move { send(&path, &mime, bytes).await })
}

pub(crate) async fn preload() -> Result<(), String> {
    let files = get_uncached("/app/catalog/files.json").await?;
    storage::set_manifest(&files)?;
    watch::attach();
    Ok(())
}

pub(crate) fn project_namespace() -> String {
    storage::identity().map(|(id, _)| id).unwrap_or_default()
}

pub(crate) fn tab() -> String {
    let hash = web_sys::window()
        .and_then(|w| w.location().hash().ok())
        .unwrap_or_default();
    hash.trim_start_matches('#').to_owned()
}

pub(crate) fn set_tab(route: &str) {
    if let Some(window) = web_sys::window()
        && let Ok(history) = window.history()
    {
        let _ = history.push_state_with_url(&JsValue::NULL, "", Some(&format!("#{route}")));
    }
}

pub(crate) fn open(path: &Path) -> Result<(), String> {
    if path.starts_with("/edits") || path.starts_with("/imports") {
        let bytes = storage::read(path).map_err(|e| e.to_string())?;
        let name = path
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or("Missing download name")?;
        return download(name, &bytes);
    }
    window()?
        .open_with_url_and_target_and_features(&url(path), "_blank", "noopener")
        .map_err(error)?;
    Ok(())
}
