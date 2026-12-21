use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::{fs, io::BufReader, process::Command};

use image::{ColorType, DynamicImage, ImageDecoder, codecs::png::PngDecoder};
#[cfg(not(target_arch = "wasm32"))]
use tempfile::NamedTempFile;

use super::catalog::Artwork;

fn validate(path: &Path, original: &Path, item: bool) -> Result<(), String> {
    #[cfg(not(target_arch = "wasm32"))]
    let input = BufReader::new(fs::File::open(path).map_err(|e| e.to_string())?);
    #[cfg(target_arch = "wasm32")]
    let input = std::io::Cursor::new(crate::storage::read(path).map_err(|e| e.to_string())?);
    let png = PngDecoder::new(input).map_err(|e| format!("Invalid PNG · {e}"))?;
    if png.is_apng().map_err(|e| e.to_string())? {
        return Err("Choose a single-frame PNG".into());
    }
    let size = if item {
        (32, 32)
    } else {
        #[cfg(not(target_arch = "wasm32"))]
        let size = image::image_dimensions(original).map_err(|e| e.to_string())?;
        #[cfg(target_arch = "wasm32")]
        let size = crate::storage::image(original)
            .map_err(|e| e.to_string())
            .map(|img| (img.width(), img.height()))?;
        size
    };
    if png.color_type() != ColorType::Rgba8 || png.dimensions() != size {
        return Err(format!("Expected a {} × {} RGBA PNG", size.0, size.1));
    }
    let img = DynamicImage::from_decoder(png).map_err(|e| e.to_string())?;
    if item && !img.into_rgba8().pixels().any(|p| p[3] >= 128) {
        return Err("This icon is invisible after the game alpha test".into());
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub fn import(file: &Path, art: &Artwork, item: bool) -> Result<(), String> {
    validate(file, &art.source, item)?;
    let bytes = crate::storage::read(file).map_err(|e| e.to_string())?;
    crate::storage::write(&art.edit, bytes).map_err(|e| e.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn import(file: &Path, art: &Artwork, item: bool) -> Result<(), String> {
    let dir = art.edit.parent().ok_or("Missing edit destination")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut tmp = NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    let mut input = fs::File::open(file).map_err(|e| e.to_string())?;
    std::io::copy(&mut input, &mut tmp).map_err(|e| e.to_string())?;
    validate(tmp.path(), &art.source, item)?;
    tmp.persist_noclobber(&art.edit).map_err(|e| {
        format!(
            "Cannot replace an existing edit. Open its folder to keep or move it first. {}",
            e.error
        )
    })?;
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn launch(editor: &str, art: &Artwork, item: bool) -> Result<(), String> {
    if !art.edit.exists() {
        import(&art.source, art, item)?;
    }
    Command::new(editor)
        .arg(&art.edit)
        .spawn()
        .map_err(|e| format!("{editor} · {e}"))?;
    Ok(())
}

#[test]
fn import_preserves_original_and_prior_edits() {
    let tmp = tempfile::tempdir().unwrap();
    let art = Artwork {
        position: None,
        source: tmp.path().join("original.png"),
        edit: tmp.path().join("edits/0/1.png"),
        label: String::new(),
        pair: None,
        palette: None,
    };
    let icon = image::RgbaImage::from_pixel(32, 32, image::Rgba([1, 2, 3, 255]));
    icon.save(&art.source).unwrap();
    let blank = tmp.path().join("empty.png");
    image::RgbaImage::new(32, 32).save(&blank).unwrap();
    assert!(import(&blank, &art, true).is_err());
    assert!(!art.edit.exists());
    import(&art.source, &art, true).unwrap();
    assert!(import(&art.source, &art, true).is_err());
    assert_eq!(fs::read(art.source).unwrap(), fs::read(art.edit).unwrap());
}
