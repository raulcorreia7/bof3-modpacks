//! Keep the exact document and optionally assemble its companion buffers and images.
use base64::{Engine, engine::general_purpose::STANDARD};
use percent_encoding::percent_decode_str;
use serde_json::Value;
use std::{path::Path, sync::Arc};

const LIMIT: usize = 256 << 20;

pub(super) struct Import {
    pub original: Arc<[u8]>,
    pub portable: Option<Arc<[u8]>>,
}

fn reference(uri: &str, image: bool) -> Result<(&Path, &'static str), String> {
    let path = Path::new(uri);
    if uri.contains(['\\', ':', '\0']) || uri.split('/').any(|p| p.starts_with('.') || p.is_empty())
    {
        return Err("Use relative files from the same model folder.".into());
    }
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let mime = match (image, ext.as_str()) {
        (true, "png") => "image/png",
        (true, "jpg" | "jpeg") => "image/jpeg",
        (true, "webp") => "image/webp",
        (false, "bin") => "application/octet-stream",
        _ => return Err(format!("Unsupported glTF resource · {uri}")),
    };
    Ok((path, mime))
}

impl Import {
    pub fn assemble<T: AsRef<[u8]>>(
        path: &Path,
        bytes: Vec<u8>,
        mut read: impl FnMut(&Path, usize) -> Result<T, String>,
    ) -> Result<Self, String> {
        let mut budget = LIMIT
            .checked_sub(bytes.len())
            .ok_or("Model exceeds 256 MiB.")?;
        let mut result = Self {
            original: bytes.into(),
            portable: None,
        };
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("gltf"))
        {
            return Ok(result);
        }
        let mut json: Value =
            serde_json::from_slice(&result.original).map_err(|e| e.to_string())?;
        let mut changed = false;
        for kind in ["buffers", "images"] {
            let Some(entries) = json.get_mut(kind).and_then(Value::as_array_mut) else {
                continue;
            };
            for entry in entries {
                let Some(uri) = entry["uri"].as_str().filter(|s| !s.starts_with("data:")) else {
                    continue;
                };
                let decoded = percent_decode_str(uri)
                    .decode_utf8()
                    .map_err(|_| "Invalid UTF-8 filename")?;
                let (name, mime) = reference(&decoded, kind == "images")?;
                let data = read(name, budget)?;
                budget = budget
                    .checked_sub(data.as_ref().len())
                    .ok_or("Model exceeds 256 MiB.")?;
                let mut embedded = format!("data:{mime};base64,");
                STANDARD.encode_string(data, &mut embedded);
                entry["uri"] = Value::String(embedded);
                changed = true;
            }
        }
        if changed {
            result.portable = Some(serde_json::to_vec(&json).map_err(|e| e.to_string())?.into());
        }
        Ok(result)
    }

    pub fn content(&self) -> &[u8] {
        self.portable.as_deref().unwrap_or(&self.original)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn local(path: &Path, bytes: Vec<u8>) -> Result<Self, String> {
        let root = path.parent().ok_or("Missing model directory")?;
        Self::assemble(path, bytes, |relative, remaining| {
            let base = root.canonicalize().map_err(|e| e.to_string())?;
            let file = base.join(relative);
            let actual = file
                .canonicalize()
                .map_err(|e| format!("{} · {e}", relative.display()))?;
            if !actual.starts_with(&base) || !actual.is_file() {
                return Err("Keep companion files inside the model folder.".into());
            }
            if actual.metadata().map_err(|e| e.to_string())?.len() > remaining as u64 {
                return Err("Model exceeds 256 MiB.".into());
            }
            std::fs::read(actual).map_err(|e| e.to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_is_exact_and_portable_contains_only_referenced_bytes() {
        let doc = br#"{"buffers":[{"uri":"My%20mesh.bin"}],"images":[{"uri":"textures/rock.png"},{"bufferView":2}]} "#;
        let model = Import::assemble(Path::new("source.gltf"), doc.to_vec(), |path, _| match path
            .to_str()
            .unwrap()
        {
            "My mesh.bin" => Ok(vec![1, 2]),
            "textures/rock.png" => Ok(vec![255]),
            _ => panic!(),
        })
        .unwrap();
        assert_eq!(&*model.original, doc);
        let json: Value = serde_json::from_slice(model.content()).unwrap();
        assert_eq!(
            json["buffers"][0]["uri"],
            "data:application/octet-stream;base64,AQI="
        );
        assert_eq!(json["images"][0]["uri"], "data:image/png;base64,/w==");
        assert_eq!(json["images"][1]["bufferView"], 2);
    }

    #[test]
    fn nonlocal_or_unrelated_paths_never_request_bytes() {
        for uri in [
            "../outside.bin",
            "%2e%2e/b.bin",
            "https://example.com/a.bin",
            "/a.bin",
            "C:/file.bin",
            "local.txt",
        ] {
            let doc = serde_json::json!({"buffers":[{"uri":uri}]});
            assert!(
                Import::assemble(
                    Path::new("a.gltf"),
                    doc.to_string().into_bytes(),
                    |_, _| -> Result<Vec<u8>, String> { panic!() }
                )
                .is_err()
            );
        }
    }
}
