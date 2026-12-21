//! Portable names and target dimensions shared by import, binding and export.
use std::path::Path;

pub(super) fn filename(name: &str) -> Result<(), String> {
    let path = name.is_empty()
        || name.chars().count() > 1024
        || matches!(name, "." | "..")
        || name.bytes().any(|b| b < 32 || matches!(b, b'/' | b'\\'))
        || (name.as_bytes().get(1) == Some(&b':') && name.as_bytes()[0].is_ascii_alphabetic());
    if path {
        return Err("Choose a filename without a directory.".into());
    }
    Ok(())
}

pub(super) fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .filter(|ext| {
            ext.len() <= 16 && !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_alphanumeric())
        })
        .unwrap_or("bin")
        .to_ascii_lowercase()
}

pub(super) fn kind(name: &str) -> &'static str {
    match extension(name).as_str() {
        "png" | "jpeg" | "jpg" | "webp" | "tif" | "tiff" | "bmp" | "gif" | "exr" | "psd"
        | "kra" | "ase" | "aseprite" | "svg" | "avif" | "tga" | "ktx2" | "dds" | "ico" => "image",
        extension if crate::media::recording::format(extension).is_some() => "audio",
        "mid" | "midi" | "sf2" | "sfz" | "seq" | "vag" | "vab" | "xa" => "audio",
        "mkv" | "mp4" | "webm" | "mov" | "avi" | "str" | "ogv" => "video",
        "glb" | "gltf" | "blend" | "fbx" | "dae" | "usd" | "usdz" | "usda" | "usdc" | "obj"
        | "ply" | "stl" | "3mf" => "model",
        "hlsl" | "glsl" | "vert" | "frag" | "comp" | "wgsl" | "metal" | "spv" | "shader" => {
            "shader"
        }
        "ttf" | "otf" | "woff" | "woff2" | "bdf" | "fnt" | "sfd" => "font",
        "json" | "csv" | "toml" | "txt" | "md" | "ini" | "yml" | "yaml" | "lua" | "luau"
        | "xml" | "gpl" | "pal" | "clut" | "mtl" | "srt" | "vtt" => "data",
        _ => "other",
    }
}

pub(super) use crate::textures::key::dimensions;
#[cfg(target_arch = "wasm32")]
pub(super) use crate::textures::key::hex;

pub(super) fn inferred_key(name: &str) -> Option<String> {
    if kind(name) != "image" {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    for (pos, _) in lower.match_indices('-') {
        let prefix = lower[..pos]
            .rsplit(|c: char| !(c.is_ascii_digit() || c == 'x'))
            .next()?;
        let Some(candidate) = lower.get(pos - prefix.len()..pos + 17) else {
            continue;
        };
        if dimensions(candidate).is_some() {
            return Some(candidate.to_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revisions_keep_single_file_names() {
        for value in [
            "/tmp/system.json",
            "../file",
            "dir\\file",
            "C:relative",
            "..",
            "a\0b",
            "",
        ] {
            assert!(filename(value).is_err());
        }
        assert!(filename("Éclair ✨.glsl").is_ok());
        assert_eq!(kind("Éclair ✨.glsl"), "shader");
        assert_eq!(extension("master.ASEPRITE"), "aseprite");
        assert_eq!(extension("no suffix"), "bin");
    }
    #[test]
    fn target_is_exact_ascii_and_only_images_infer_keys() {
        let key = "40x48-380bcfc82c331af8";
        assert_eq!(dimensions(key), Some((40, 48)));
        for value in [
            "040x48-380bcfc82c331af8",
            "0x2-380bcfc82c331af8",
            "40x48-380BCFC82C331AF8",
            "1x1-123",
            "1x1-0123456789abcdef&x=3",
        ] {
            assert_eq!(dimensions(value), None);
        }
        assert_eq!(
            inferred_key(&format!("🔥-{key}-variant.PNG")).as_deref(),
            Some(key)
        );
        assert_eq!(inferred_key(&format!("{key}.glb")), None);
    }
}
