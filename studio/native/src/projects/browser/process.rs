//! Only selected image bytes cross the network. Draft and revision metadata stay local.
use super::{Asset, Revision, files::bytes};
use crate::{
    projects::{PackScope, format::dimensions},
    web,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{DynamicImage, ImageFormat, ImageReader, imageops::FilterType};
use std::io::Cursor;

pub(in crate::projects) const METHODS: &[&str] = &[
    "faithful", "revamp", "remaster", "hd", "bicubic", "lanczos", "contours", "fusion", "ink",
    "silk", "clarity", "nearest", "smooth",
];

pub(in crate::projects) fn decode(bytes: &[u8], limit: u32) -> Result<DynamicImage, String> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let (w, h) = reader.into_dimensions().map_err(|e| e.to_string())?;
    if w.max(h) > limit || w.min(h) == 0 {
        return Err(format!("Choose an image up to {limit} pixels per side."));
    }
    image::load_from_memory(bytes).map_err(|e| e.to_string())
}

fn png(image: &DynamicImage) -> Result<Vec<u8>, String> {
    let mut buffer = Cursor::new(Vec::new());
    image
        .write_to(&mut buffer, ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(buffer.into_inner())
}

pub(super) async fn apply(file: &mut Asset, method: &str, textures: bool) -> Result<(), String> {
    let input = file.current()?.input;
    if method == "original" {
        return file.restore(input);
    }
    if file.kind != "image" || !METHODS.contains(&method) {
        return Err("Select an available 4× image method.".into());
    }
    let source = &file.revisions[input - 1];
    let data = bytes(&source.body).await?;
    let image = decode(&data, 1024)?;
    let result = if matches!(method, "nearest" | "smooth") {
        let filter = if method == "nearest" {
            FilterType::Nearest
        } else {
            FilterType::CatmullRom
        };
        png(&image.resize_exact(4 * image.width(), 4 * image.height(), filter))?
    } else {
        let mut path = format!("/workspace/process?method={method}");
        if textures && !file.key.is_empty() {
            path.push_str("&key=");
            path.push_str(&file.key);
        }
        let input = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            data
        } else {
            png(&image)?
        };
        if input.len() > 16 * 1024 * 1024 {
            return Err("Use a source PNG up to 16 MiB.".into());
        }
        let result = web::send(&path, "image/png", input).await?;
        if !result.starts_with(b"\x89PNG\r\n\x1a\n")
            || ImageReader::with_format(Cursor::new(&result), ImageFormat::Png)
                .into_dimensions()
                .map_err(|e| e.to_string())?
                != (4 * image.width(), 4 * image.height())
        {
            return Err("The processor did not return a 4× PNG.".into());
        }
        result
    };
    let stem = source
        .name
        .rsplit_once('.')
        .map_or(source.name.as_str(), |(stem, _)| stem);
    let mut revision = Revision::new(
        &format!("{stem}-4x.png"),
        &result,
        &format!("{} 4×", crate::label(method)),
    )?;
    revision.method = method.into();
    revision.input = input;
    file.revisions.push(revision);
    Ok(())
}

pub(super) async fn export(
    files: &[&Asset],
    edition: &str,
    scope: PackScope,
    filename: &str,
) -> Result<(), String> {
    if !crate::EDITIONS.contains(&edition) {
        return Err("Choose an installed base edition.".into());
    }
    let linked: Vec<_> = files
        .iter()
        .filter(|f| !f.key.is_empty() && !f.archived)
        .collect();
    if !(1..=128).contains(&linked.len()) {
        return Err("Choose 1 to 128 linked images.".into());
    }
    let mut items = Vec::new();
    let mut size = 0;
    for file in linked {
        let (w, h) = dimensions(&file.key).ok_or("Choose a valid texture key.")?;
        let data = bytes(&file.current()?.body).await?;
        let image = decode(&data, 4096)?;
        if image.width() * h != image.height() * w {
            return Err(format!("Crop {} to fit {w} × {h}.", file.name));
        }
        let data = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            data
        } else {
            png(&image)?
        };
        size += data.len();
        if size > 24 * 1024 * 1024 {
            return Err("Export fewer images per runtime ZIP.".into());
        }
        items.push(serde_json::json!({"key":file.key,"png":STANDARD.encode(data)}));
    }
    let body = serde_json::to_vec(&serde_json::json!({"version":1,"items":items}))
        .map_err(|e| e.to_string())?;
    if body.len() > 32 * 1024 * 1024 {
        return Err("Split the 32 MiB request into smaller packs.".into());
    }
    let mut url = format!("/workspace/export?edition={edition}");
    if scope == PackScope::Exact {
        url.push_str("&exact=1");
    }
    web::send_download(&url, "application/json", body, filename).await
}
