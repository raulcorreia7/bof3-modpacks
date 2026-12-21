//! Source previews from the same prepared data used by the desktop map viewer.
use image::{Rgba, RgbaImage};
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
struct Layout {
    width: u32,
    height: u32,
    byte_codes: Vec<Vec<u8>>,
}

#[derive(Deserialize)]
struct Area {
    battle_grid: Option<Vec<u8>>,
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = super::files::head(path, 262145).map_err(|e| e.to_string())?;
    if bytes.len() > 262144 {
        return Err("File exceeds the grid preview limit.".into());
    }
    Ok(bytes)
}

pub(super) fn grid(layout: &Path, battle: Option<&Path>) -> Result<(RgbaImage, String), String> {
    let Layout {
        width,
        height,
        byte_codes,
    } = serde_json::from_slice(&read(layout)?).map_err(|e| e.to_string())?;
    if !(1..=1024).contains(&width)
        || !(1..=1024).contains(&height)
        || width * height > 65536
        || byte_codes.len() != height as usize
        || byte_codes.iter().any(|r| r.len() != width as usize)
    {
        return Err("Invalid walkmesh dimensions.".into());
    }
    let encounters = if let Some(path) = battle {
        let area: Area = serde_json::from_slice(&read(path)?).map_err(|e| e.to_string())?;
        area.battle_grid
    } else {
        None
    };
    let (label, values) = match encounters {
        Some(grid) if grid.len() >= (width * height) as usize => ("Battle grid", grid),
        Some(_) => return Err("Incomplete battle grid.".into()),
        None => ("Walkmesh", byte_codes.into_iter().flatten().collect()),
    };
    let mut seen = [false; 256];
    // The battle table reserves 10,000 entries. Only width × height are active.
    let image = RgbaImage::from_fn(width, height, |x, y| {
        let value = values[(y * width + x) as usize];
        seen[value as usize] = true;
        let channel = |n: u32, m: u32| 64 + ((value as u32 * n) % m) as u8;
        if value == 0 {
            Rgba([20, 34, 42, 255])
        } else {
            Rgba([channel(61, 176), channel(113, 179), channel(179, 173), 255])
        }
    });
    let count = seen.into_iter().filter(|v| *v).count();
    Ok((
        image,
        format!("{label} · {width} × {height} cells · {count} distinct values"),
    ))
}

pub(super) fn palette(path: &Path) -> Result<(RgbaImage, String), String> {
    let data = read(path)?;
    let mut colors = vec![];
    for line in String::from_utf8_lossy(&data).lines() {
        let mut words = line.split_whitespace();
        let mut channel = || words.next()?.parse::<u8>().ok();
        if let (Some(r), Some(g), Some(b)) = (channel(), channel(), channel()) {
            colors.push(Rgba([r, g, b, 255]));
        }
    }
    if colors.is_empty() || colors.len() > 4096 {
        return Err("Invalid GIMP palette.".into());
    }
    let count = colors.len() as u32;
    let width = count.min(16);
    let image = RgbaImage::from_fn(width, count.div_ceil(width), |x, y| {
        colors
            .get((y * width + x) as usize)
            .copied()
            .unwrap_or(Rgba([0; 4]))
    });
    Ok((image, format!("GIMP palette · {count} colors")))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn grid_uses_layout_dimensions_and_skips_reserved_tail() {
        let folder = tempfile::tempdir().unwrap();
        let layout = folder.path().join("shape.json");
        let fields = folder.path().join("area.json");
        fs::write(
            &layout,
            r#"{"width":3,"height":1,"byte_codes":[[0,16,16]]}"#,
        )
        .unwrap();
        fs::write(&fields, r#"{"battle_grid":[1,1,1,0,9]}"#).unwrap();
        let (image, label) = grid(&layout, None).unwrap();
        assert_eq!(image.dimensions(), (3, 1));
        assert!(label.contains("2 distinct"));
        assert_ne!(image.get_pixel(0, 0), image.get_pixel(1, 0));
        let (_, label) = grid(&layout, Some(&fields)).unwrap();
        assert!(label.contains("1 distinct"));
        fs::write(&fields, r#"{"battle_grid":[0]}"#).unwrap();
        assert!(grid(&layout, Some(&fields)).is_err());
        fs::write(
            &layout,
            r#"{"width":4,"height":1,"byte_codes":[[0,16,16]]}"#,
        )
        .unwrap();
        assert!(grid(&layout, None).is_err());
    }

    #[test]
    fn gpl_skips_comments_preserving_order_and_duplicates() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("colors.gpl");
        fs::write(
            &path,
            "GIMP Palette\nColumns: 16\n#\n0 0 0 transparent\n1 2 3 index 1\n1 2 3 index 2\n",
        )
        .unwrap();
        let (image, _) = palette(&path).unwrap();
        assert_eq!(image.dimensions(), (3, 1));
        assert_eq!(image.get_pixel(1, 0), &Rgba([1, 2, 3, 255]));
        assert_eq!(image.get_pixel(2, 0), image.get_pixel(1, 0));
    }
}
