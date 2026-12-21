//! Keep the existing browser draft store and its optimistic revision check.
use super::{Draft, Workspace, js_error};
use js_sys::{Promise, Reflect};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{IdbDatabase, IdbObjectStoreParameters, IdbRequest, IdbTransactionMode};

const STORE: &str = "drafts";

fn database_name() -> String {
    let id = crate::web::project_namespace();
    if id.is_empty() {
        "bof3-studio-projects".into()
    } else {
        format!("bof3-studio-projects:{id}")
    }
}

fn selection_key() -> String {
    format!("{}:selected", database_name())
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

fn remember(id: &str) {
    if let Some(storage) = storage() {
        // Selection is a preference. Blocking localStorage must not lose a
        // successful IndexedDB transaction.
        let _ = storage.set_item(&selection_key(), id);
    }
}

async fn request(req: &IdbRequest) -> Result<JsValue, String> {
    let promise = Promise::new(&mut |resolve, reject| {
        req.set_onsuccess(Some(&resolve));
        req.set_onerror(Some(&reject));
    });
    let outcome = JsFuture::from(promise).await;
    req.set_onsuccess(None);
    req.set_onerror(None);
    if outcome.is_err() {
        return Err(req.error().ok().flatten().map_or_else(
            || "Cannot read browser storage".into(),
            |error| error.message(),
        ));
    }
    req.result().map_err(js_error)
}

async fn connect() -> Result<IdbDatabase, String> {
    let factory = web_sys::window()
        .ok_or("Missing browser window")?
        .indexed_db()
        .map_err(js_error)?
        .ok_or("Browser project storage is unavailable")?;
    let opening = factory
        .open_with_u32(&database_name(), 1)
        .map_err(js_error)?;
    let handle = opening.clone();
    let upgrade = Closure::<dyn FnMut()>::new(move || {
        let options = IdbObjectStoreParameters::new();
        options.set_key_path_opt_str(Some("id"));
        let result = handle.result().and_then(|db| {
            db.dyn_into::<IdbDatabase>()?
                .create_object_store_with_optional_parameters(STORE, &options)
        });
        if result.is_err()
            && let Some(tx) = handle.transaction()
        {
            let _ = tx.abort();
        }
    });
    opening.set_onupgradeneeded(Some(upgrade.as_ref().unchecked_ref()));
    let result = request(&opening).await;
    opening.set_onupgradeneeded(None);
    result?.dyn_into::<IdbDatabase>().map_err(js_error)
}

pub(super) async fn load(selected: Option<&str>) -> Result<Workspace, String> {
    let db = connect().await?;
    let store = db
        .transaction_with_str(STORE)
        .map_err(js_error)?
        .object_store(STORE)
        .map_err(js_error)?;
    let records = request(&store.get_all().map_err(js_error)?).await;
    db.close();
    // Structured cloning retains immutable Blob handles. Media bytes are read
    // only when the user previews, processes or exports a specific revision.
    let mut drafts: Vec<Draft> =
        serde_wasm_bindgen::from_value(records?).map_err(|e| e.to_string())?;
    drafts.sort_by_key(|draft| std::cmp::Reverse(draft.modified));
    let mut projects: Vec<_> = drafts
        .iter()
        .map(|d| (d.id.clone(), d.name.clone()))
        .collect();
    let mut draft = if let Some(id) = selected {
        let index = drafts
            .iter()
            .position(|d| d.id == id)
            .ok_or("Project unavailable. Refresh to reload this workspace.")?;
        drafts.swap_remove(index)
    } else if drafts.is_empty() {
        let mut draft = Draft::new("My project")?;
        save(&mut draft).await?;
        projects.push((draft.id.clone(), draft.name.clone()));
        draft
    } else {
        let preferred = storage().and_then(|s| s.get_item(&selection_key()).ok().flatten());
        let index = drafts
            .iter()
            .position(|d| Some(&d.id) == preferred.as_ref())
            .unwrap_or(0);
        drafts.swap_remove(index)
    };
    draft.normalize()?;
    remember(&draft.id);
    Ok(Workspace { draft, projects })
}

pub(super) async fn save(draft: &mut Draft) -> Result<(), String> {
    let previous = draft.modified;
    draft.modified = (js_sys::Date::now() as u64).max(previous + 1);
    let value = serde_wasm_bindgen::to_value(&draft).map_err(|e| e.to_string())?;
    let db = connect().await?;
    let tx = db
        .transaction_with_str_and_mode(STORE, IdbTransactionMode::Readwrite)
        .map_err(js_error)?;
    let store = tx.object_store(STORE).map_err(js_error)?;
    let read = store.get(&JsValue::from_str(&draft.id)).map_err(js_error)?;
    let saved = Promise::new(&mut |resolve, reject| {
        tx.set_oncomplete(Some(&resolve));
        tx.set_onabort(Some(&reject));
    });

    // Issue put synchronously inside the read callback. Awaiting between the
    // read and write can close the active transaction in some browsers.
    let current = read.clone();
    let writer = tx.clone();
    let write = Closure::<dyn FnMut()>::new(move || {
        let matches = current.result().is_ok_and(|record| {
            if previous == 0 {
                return record.is_undefined();
            }
            Reflect::get(&record, &"modified".into())
                .ok()
                .and_then(|v| v.as_f64())
                == Some(previous as f64)
        });
        if !matches || store.put(&value).is_err() {
            let _ = writer.abort();
        }
    });
    read.set_onsuccess(Some(write.as_ref().unchecked_ref()));
    let result = JsFuture::from(saved).await;
    read.set_onsuccess(None);
    tx.set_oncomplete(None);
    tx.set_onabort(None);
    db.close();
    result.map_err(|_| {
        tx.error().map_or_else(
            || "Project changed in another tab. Refresh before editing.".into(),
            |error| format!("Failed to save project · {}", error.message()),
        )
    })?;
    remember(&draft.id);
    Ok(())
}
