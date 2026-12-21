//! Development builds keep the last valid editor running through failed compiles.
use super::{get_uncached, window};
use gloo_timers::future::TimeoutFuture;
use serde::Deserialize;
use std::cell::Cell;
use wasm_bindgen::{JsCast, closure::Closure};
use wasm_bindgen_futures::spawn_local;

thread_local! {
    static DIRTY: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn guard(dirty: bool) {
    DIRTY.set(dirty);
}

#[derive(Deserialize)]
struct Revision {
    id: String,
    state: String,
}

pub(super) fn attach() {
    let Ok(window) = window() else { return };
    let before = Closure::<dyn FnMut(web_sys::Event)>::new(|event: web_sys::Event| {
        if DIRTY.get() {
            event.prevent_default();
        }
    });
    if window
        .add_event_listener_with_callback("beforeunload", before.as_ref().unchecked_ref())
        .is_ok()
    {
        before.forget();
    }
    let Some(doc) = window.document() else { return };
    let Some(revision) = doc.body().and_then(|b| b.get_attribute("data-revision")) else {
        return;
    };
    let Some(banner) = doc.get_element_by_id("build") else {
        return;
    };
    if revision.is_empty() {
        return;
    }
    spawn_local(async move {
        loop {
            TimeoutFuture::new(1200).await;
            if doc.hidden() {
                continue;
            }
            let Ok(bytes) = get_uncached("/app/revision.json").await else {
                continue;
            };
            let Ok(build) = serde_json::from_slice::<Revision>(&bytes) else {
                continue;
            };
            let message = match build.state.as_str() {
                "building" => "Rebuilding Studio…",
                "failed" => "Build failed · keeping the last working version",
                _ if revision == build.id => "",
                _ if DIRTY.get() => "Update ready · save your edits to reload",
                _ => {
                    let _ = window.location().reload();
                    return;
                }
            };
            if banner.text_content().as_deref() != Some(message) {
                banner.set_text_content(Some(message));
                let _ = banner.toggle_attribute_with_force("hidden", message.is_empty());
            }
        }
    });
}
