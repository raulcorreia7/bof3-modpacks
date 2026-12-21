//! Offline RGBA scaling and ComfyUI API recipes. Neural weights stay on the desktop.
use image::{
    DynamicImage, ImageDecoder, ImageFormat, Rgba, RgbaImage,
    codecs::png::PngDecoder,
    imageops::{FilterType, resize},
};
use std::io::Cursor;

pub fn process(bytes: &[u8], method: &str) -> Result<Vec<u8>, String> {
    let filter = match method {
        "bicubic" => FilterType::CatmullRom,
        "lanczos" => FilterType::Lanczos3,
        "nearest-exact" => FilterType::Nearest,
        _ => return Err("Run neural models in ComfyUI using the API graph.".into()),
    };
    let decoder = PngDecoder::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let (w, h) = decoder.dimensions();
    if decoder.is_apng().map_err(|e| e.to_string())? {
        return Err("Select one PNG frame".into());
    }
    // Bound the browser's working set, including the 16× larger result.
    if u64::from(w) * u64::from(h) > 512 * 512 || w.max(h) > 2048 {
        return Err(
            "For inputs over 262,144 pixels or 2,048 on one side, use the desktop runner.".into(),
        );
    }
    let input = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    let scaled = resize(&input.to_rgb8(), w * 4, h * 4, filter);
    let rgba = input.into_rgba8();
    let result = RgbaImage::from_fn(w * 4, h * 4, |x, y| {
        let [r, g, b] = scaled.get_pixel(x, y).0;
        Rgba([r, g, b, rgba.get_pixel(x / 4, y / 4)[3]])
    });
    let mut output = Cursor::new(Vec::new());
    result
        .write_to(&mut output, ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(output.into_inner())
}

pub fn pair(a: &rune::Pixels, b: &rune::Pixels) -> Result<Vec<u8>, String> {
    let (aw, ah) = a.size();
    let (bw, bh) = b.size();
    let (w, h) = (aw.max(bw), ah.max(bh));
    if u64::from(w) * u64::from(h) > 4_194_304 {
        return Err("Comparison exceeds 4 megapixels per side".into());
    }
    let mut image = RgbaImage::new(2 * w, h);
    for (offset, pixels) in [(0, a), (w, b)] {
        let (x, y) = pixels.size();
        let source = RgbaImage::from_raw(x, y, pixels.rgba()).ok_or("Unavailable preview")?;
        image::imageops::replace(
            &mut image,
            &resize(&source, w, h, FilterType::Nearest),
            i64::from(offset),
            0,
        );
    }
    let mut output = Cursor::new(Vec::new());
    image
        .write_to(&mut output, ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(output.into_inner())
}

pub fn recipe(template: &[u8], file: &str) -> Result<Vec<u8>, String> {
    if file.is_empty() || file.contains(['/', '\\']) || !file.to_ascii_lowercase().ends_with(".png")
    {
        return Err("Use a single PNG file name.".into());
    }
    let mut graph: serde_json::Value =
        serde_json::from_slice(template).map_err(|e| e.to_string())?;
    // The local runner reads RGB and alpha from the same PNG.
    for node in ["1", "6"] {
        if graph[node]["class_type"] != "LoadImage" {
            return Err("Missing ComfyUI image input".into());
        }
        let image = graph[node]["inputs"]
            .get_mut("image")
            .ok_or("Missing ComfyUI file name")?;
        *image = file.into();
    }
    serde_json::to_vec_pretty(&graph).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn side_by_side_keeps_transparent_texels() {
        let a = rune::Pixels::from_rgba(1, 1, vec![1, 2, 3, 0]);
        let b = rune::Pixels::from_rgba(4, 4, [8, 7, 6, 255].repeat(16));
        let full = image::load_from_memory(&pair(&a, &b).unwrap())
            .unwrap()
            .into_rgba8();
        assert_eq!(full.dimensions(), (8, 4));
        for (x, _, color) in full.enumerate_pixels() {
            assert_eq!(color.0, if x < 4 { [1, 2, 3, 0] } else { [8, 7, 6, 255] });
        }
    }

    #[test]
    fn exact_coverage_and_no_model_substitution() {
        let input = RgbaImage::from_fn(3, 1, |x, _| Rgba([255, 0, 89, [0, 127, 255][x as usize]]));
        let mut bytes = Cursor::new(Vec::new());
        input.write_to(&mut bytes, ImageFormat::Png).unwrap();
        for method in ["nearest-exact", "bicubic", "lanczos"] {
            let raw = process(bytes.get_ref(), method).unwrap();
            let output = image::load_from_memory(&raw).unwrap().to_rgba8();
            assert_eq!(output.dimensions(), (12, 4));
            for (x, _, color) in output.enumerate_pixels() {
                assert_eq!(color, input.get_pixel(x / 4, 0));
            }
        }
        assert!(process(bytes.get_ref(), "RealESRGAN_x4plus").is_err());
    }
    #[test]
    fn recipe_binds_both_paths_without_modifying_model() {
        let template = br#"{"1":{"class_type":"LoadImage","inputs":{"image":"a.rgb.png"}},"6":{"class_type":"LoadImage","inputs":{"image":"a.png"}},"2":{"class_type":"UpscaleModelLoader"}}"#;
        let output = recipe(template, "my input.png").unwrap();
        let data: serde_json::Value = serde_json::from_slice(&output).unwrap();
        for node in ["1", "6"] {
            assert_eq!(data[node]["inputs"]["image"], "my input.png");
        }
        assert_eq!(data["2"]["class_type"], "UpscaleModelLoader");
        assert!(recipe(template, "../input.png").is_err());
        assert!(recipe(b"{}", "input.png").is_err());
    }
}
