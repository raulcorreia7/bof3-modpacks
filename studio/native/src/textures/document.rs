//! 4× color and coverage share a key with a native-resolution light mask.
use crate::{EDITIONS, Project, storage};
use image::{DynamicImage, GrayImage, ImageDecoder, ImageReader, RgbaImage, imageops};
use std::collections::VecDeque;
use std::io::Cursor;
use std::mem;
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::{fs, io, process::Command};

#[derive(Copy, Clone, Eq, PartialEq)]
pub enum Channel {
    Color,
    Glow,
    Coverage,
}

enum Layer {
    Color(RgbaImage),
    Mask(Option<GrayImage>),
    Coverage(Option<GrayImage>),
}

pub struct Document {
    pub key: String,
    pub pack: String,
    pub edition: String,
    pub original: RgbaImage,
    pub image: RgbaImage,
    pub mask: Option<GrayImage>,
    pub coverage: Option<GrayImage>,
    base_coverage: GrayImage,
    pub authored_glow: bool,
    pub authored_coverage: bool,
    saved_coverage: Option<GrayImage>,
    baseline: RgbaImage,
    palette: GrayImage,
    saved: RgbaImage,
    saved_mask: Option<GrayImage>,
    #[cfg(not(target_arch = "wasm32"))]
    folder: PathBuf,
    history: VecDeque<Layer>,
    redo: Vec<Layer>,
}

fn reader(path: &Path) -> Result<ImageReader<Cursor<Vec<u8>>>, String> {
    storage::read(path)
        .and_then(|bytes| ImageReader::new(Cursor::new(bytes)).with_guessed_format())
        .map_err(|e| format!("{} • {e}", path.display()))
}

fn read_image(path: &Path) -> Result<DynamicImage, String> {
    let mut decoder = reader(path)?.into_decoder().map_err(|e| e.to_string())?;
    let orientation = decoder.orientation().map_err(|e| e.to_string())?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    image.apply_orientation(orientation);
    Ok(image)
}

fn read_mask(path: &Path, size: (u32, u32)) -> Result<GrayImage, String> {
    let reader = reader(path)?;
    if reader.format() == Some(image::ImageFormat::Png)
        && let DynamicImage::ImageLuma8(mask) = reader.decode().map_err(|e| e.to_string())?
        && mask.dimensions() == size
    {
        return Ok(mask);
    }
    Err(format!(
        "Expected a {} × {} grayscale PNG without alpha.",
        size.0, size.1
    ))
}

fn covered(path: &Path, original: &RgbaImage) -> Result<RgbaImage, String> {
    let mut image = read_image(path)?.into_rgba8();
    if image.dimensions() != (original.width() * 4, original.height() * 4) {
        return Err(format!("Expected a 4× image in {}", path.display()));
    }
    for (x, y, p) in image.enumerate_pixels_mut() {
        p[3] = original[(x / 4, y / 4)][3];
    }
    Ok(image)
}

fn composite(base: &RgbaImage, paint: DynamicImage) -> Result<RgbaImage, String> {
    let (w, h) = base.dimensions();
    if u64::from(w) * u64::from(paint.height()) != u64::from(h) * u64::from(paint.width()) {
        return Err(format!(
            "Crop or pad the source to the {w} × {h} aspect ratio."
        ));
    }
    // Interpolate premultiplied color so transparent pixels never leak into a decal.
    let mut rgba = paint.into_rgba32f();
    for p in rgba.pixels_mut() {
        for c in 0..3 {
            p[c] *= p[3];
        }
    }
    let scaled = if rgba.dimensions() == (w, h) {
        rgba
    } else {
        imageops::resize(&rgba, w, h, imageops::FilterType::CatmullRom)
    };
    let mut out = base.clone();
    for (pixel, overlay) in out.pixels_mut().zip(scaled.pixels()) {
        if pixel[3] == 0 || overlay[3] == 0. {
            continue;
        }
        for c in 0..3 {
            pixel[c] = (overlay[c].min(overlay[3]) * 255. + f32::from(pixel[c]) * (1. - overlay[3]))
                .round() as u8;
        }
    }
    Ok(out)
}

pub(super) struct Files {
    original: PathBuf,
    render: PathBuf,
    coverage: Option<PathBuf>,
    light: Option<PathBuf>,
    authored_glow: bool,
    pack: String,
}

impl Files {
    pub fn new(project: &Project, key: &str, pack: &str, edition: &str) -> Result<Self, String> {
        let Some((source, group)) = pack.split_once('-') else {
            return Err("Invalid owner.".into());
        };
        if !EDITIONS.contains(&source)
            || !EDITIONS.contains(&edition)
            || group.is_empty()
            || !group
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            || !key
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        {
            return Err("Invalid texture identifier.".into());
        }
        let base = format!("faithful-{group}");
        let pack = format!("{edition}-{group}");
        let name = format!("{key}.png");
        let root = &project.root;
        let edition_dir = root.join("editions").join(edition);
        let installed = edition_dir.join("coverage").join(&name);
        let glow = edition_dir.join("brightmaps").join(&name);
        let authored_glow = storage::is_file(&glow);
        let light = if authored_glow {
            glow
        } else {
            root.join("brightmaps").join(&base).join(&name)
        };
        Ok(Self {
            original: root.join("originals").join(base).join(&name),
            render: edition_dir.join("upscaled").join(&pack).join(&name),
            coverage: storage::is_file(&installed).then_some(installed),
            light: storage::is_file(&light).then_some(light),
            authored_glow,
            pack,
        })
    }

    #[cfg(target_arch = "wasm32")]
    pub async fn fetch(&self) -> Result<(), String> {
        for path in [
            Some(&self.original),
            Some(&self.render),
            self.coverage.as_ref(),
            self.light.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            crate::web::get(path).await?;
        }
        Ok(())
    }
}

impl Document {
    pub fn new(project: &Project, key: &str, pack: &str, edition: &str) -> Result<Self, String> {
        let files = Files::new(project, key, pack, edition)?;
        let original = read_image(&files.original)?.into_rgba8();
        let size = original.dimensions();
        if !key.starts_with(&format!("{}x{}-", size.0, size.1)) {
            return Err("Native dimensions do not match the render key.".into());
        }
        let baseline = covered(&files.render, &original)?;
        let scaled = baseline.dimensions();
        let base_coverage = if let Some(path) = &files.coverage {
            read_mask(path, scaled)?
        } else {
            GrayImage::from_fn(scaled.0, scaled.1, |x, y| {
                image::Luma([original[(x / 4, y / 4)][3]])
            })
        };
        let palette = if let Some(path) = &files.light {
            read_mask(path, size)?
        } else {
            GrayImage::new(size.0, size.1)
        };

        #[cfg(not(target_arch = "wasm32"))]
        let folder = project.root.join("edits/desktop").join(edition);
        #[cfg(not(target_arch = "wasm32"))]
        let (image, coverage, mask) = {
            let name = format!("{key}.png");
            let saved = folder.join(&files.pack);
            let image = if storage::is_file(saved.join(&name)) {
                covered(&saved.join(&name), &original)?
            } else {
                baseline.clone()
            };
            let custom = saved.join("coverage").join(&name);
            let coverage = storage::is_file(&custom)
                .then(|| read_mask(&custom, scaled))
                .transpose()?;
            let map = saved.join("brightmaps").join(&name);
            let mask = storage::is_file(&map)
                .then(|| read_mask(&map, size))
                .transpose()?;
            (image, coverage, mask)
        };
        #[cfg(target_arch = "wasm32")]
        let (image, coverage, mask) = (baseline.clone(), None::<GrayImage>, None::<GrayImage>);
        Ok(Self {
            key: key.into(),
            pack: files.pack,
            edition: edition.into(),
            original,
            baseline,
            palette,
            saved: image.clone(),
            saved_mask: mask.clone(),
            saved_coverage: coverage.clone(),
            coverage,
            base_coverage,
            authored_glow: files.authored_glow,
            authored_coverage: files.coverage.is_some(),
            #[cfg(not(target_arch = "wasm32"))]
            folder,
            image,
            mask,
            history: VecDeque::new(),
            redo: Vec::new(),
        })
    }

    pub fn preview(&self, [brightness, contrast, saturation, sharp]: [i32; 4]) -> RgbaImage {
        let mut out = self.image.clone();
        for (pixel, mask) in out.pixels_mut().zip(self.coverage_preview().pixels()) {
            pixel[3] = if mask[0] >= 128 { 255 } else { 0 };
        }
        let gain = |v: i32| 1. + v.clamp(-100, 100) as f32 / 100.;
        let (b, c, s) = (gain(brightness), gain(contrast), gain(saturation));
        if (brightness, contrast, saturation) != (0, 0, 0) {
            for pixel in out.pixels_mut() {
                if pixel[3] == 0 {
                    continue;
                }
                let y = 0.299 * f32::from(pixel[0])
                    + 0.587 * f32::from(pixel[1])
                    + 0.114 * f32::from(pixel[2]);
                for value in &mut pixel.0[..3] {
                    let color = y + (f32::from(*value) - y) * s;
                    *value = ((color * b - 127.5) * c + 127.5).round() as u8;
                }
            }
        }
        if sharp > 0 {
            let blur = imageops::fast_blur(&out, 1.5);
            let amount = sharp.min(150) as f32 / 100.;
            for (p, avg) in out.pixels_mut().zip(blur.pixels()) {
                if p[3] == 0 || avg[3] != p[3] {
                    continue;
                }
                for channel in 0..3 {
                    let v = f32::from(p[channel]);
                    let delta = v - f32::from(avg[channel]);
                    if delta.abs() > 3. {
                        p[channel] = (v + amount * delta).round() as u8;
                    }
                }
            }
        }
        out
    }

    pub fn mask_preview(&self) -> GrayImage {
        self.mask.as_ref().unwrap_or(&self.palette).clone()
    }

    pub fn coverage_preview(&self) -> &GrayImage {
        self.coverage.as_ref().unwrap_or(&self.base_coverage)
    }

    pub fn layer(&self, channel: Channel, settings: [i32; 4]) -> DynamicImage {
        match channel {
            Channel::Color => DynamicImage::ImageRgba8(self.preview(settings)),
            Channel::Glow => DynamicImage::ImageLuma8(self.mask_preview()),
            Channel::Coverage => DynamicImage::ImageLuma8(self.coverage_preview().clone()),
        }
    }

    pub(super) fn installed(&self) -> bool {
        self.image == self.baseline && self.mask.is_none() && self.coverage.is_none()
    }

    pub fn png(&self, channel: Channel, settings: [i32; 4]) -> Result<Vec<u8>, String> {
        let mut buffer = Cursor::new(Vec::new());
        self.layer(channel, settings)
            .write_to(&mut buffer, image::ImageFormat::Png)
            .map_err(|error| error.to_string())?;
        Ok(buffer.into_inner())
    }

    #[cfg(any(target_arch = "wasm32", test))]
    pub fn request(&self) -> Result<(String, &'static str, Vec<u8>), String> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let url = format!("/cook/{}/{}", self.edition, self.key);
        let render = self.png(Channel::Color, [0; 4])?;
        if self.mask.is_none() && self.coverage.is_none() {
            return Ok((url, "image/png", render));
        }
        let mut bundle = serde_json::json!({"render":STANDARD.encode(render)});
        if self.mask.is_some() {
            bundle["brightmaps"] = STANDARD.encode(self.png(Channel::Glow, [0; 4])?).into();
        }
        if self.coverage.is_some() {
            bundle["coverage"] = STANDARD.encode(self.png(Channel::Coverage, [0; 4])?).into();
        }
        let body = serde_json::to_vec(&bundle).map_err(|e| e.to_string())?;
        Ok((format!("{url}?layer=bundle"), "application/json", body))
    }

    fn swap(&mut self, layer: Layer) -> Layer {
        match layer {
            Layer::Color(image) => Layer::Color(mem::replace(&mut self.image, image)),
            Layer::Mask(mask) => Layer::Mask(mem::replace(&mut self.mask, mask)),
            Layer::Coverage(value) => Layer::Coverage(mem::replace(&mut self.coverage, value)),
        }
    }

    fn edit(&mut self, layer: Layer) {
        if match &layer {
            Layer::Color(image) => *image == self.image,
            Layer::Mask(mask) => *mask == self.mask,
            Layer::Coverage(value) => *value == self.coverage,
        } {
            return;
        }
        let previous = self.swap(layer);
        self.redo.clear();
        self.history.push_back(previous);
        let limit = (48 * 1024 * 1024 / self.image.len().max(1)).clamp(1, 64);
        while self.history.len() > limit {
            self.history.pop_front();
        }
    }

    pub fn apply(&mut self, adjustments: [i32; 4]) {
        let mut next = self.preview(adjustments);
        for (pixel, source) in next.pixels_mut().zip(self.image.pixels()) {
            pixel[3] = source[3];
        }
        self.edit(Layer::Color(next));
    }
    pub fn use_mask(&mut self) {
        if self.mask.is_none() {
            self.edit(Layer::Mask(Some(self.mask_preview())));
        }
    }
    pub fn reset(&mut self, channel: Channel) {
        self.edit(match channel {
            Channel::Glow => Layer::Mask(None),
            Channel::Coverage => Layer::Coverage(None),
            Channel::Color => Layer::Color(self.baseline.clone()),
        });
    }
    pub fn can_step(&self, redo: bool) -> bool {
        if redo {
            !self.redo.is_empty()
        } else {
            !self.history.is_empty()
        }
    }
    pub fn step(&mut self, redo: bool) {
        if redo {
            if let Some(next) = self.redo.pop() {
                let previous = self.swap(next);
                self.history.push_back(previous);
            }
        } else if let Some(previous) = self.history.pop_back() {
            let current = self.swap(previous);
            self.redo.push(current);
        }
    }
    pub fn dirty(&self) -> bool {
        self.image != self.saved
            || self.mask != self.saved_mask
            || self.coverage != self.saved_coverage
    }

    pub fn import(&mut self, path: &Path, channel: Channel) -> Result<(), String> {
        let layer = match channel {
            Channel::Glow => Layer::Mask(Some(read_mask(path, self.original.dimensions())?)),
            Channel::Coverage => Layer::Coverage(Some(read_mask(path, self.image.dimensions())?)),
            Channel::Color => {
                let mut next = composite(&self.preview([0; 4]), read_image(path)?)?;
                for (p, s) in next.pixels_mut().zip(self.image.pixels()) {
                    p[3] = s[3];
                }
                Layer::Color(next)
            }
        };
        self.edit(layer);
        Ok(())
    }

    pub fn recolor(&mut self, from: [u8; 3], to: [u8; 3]) {
        let mut image = self.image.clone();
        for (x, y, p) in image.enumerate_pixels_mut() {
            let source = self.original[(x / 4, y / 4)];
            if source[3] != 0 && source.0[..3] == from {
                p.0[..3].copy_from_slice(&to);
            }
        }
        self.edit(Layer::Color(image));
    }

    pub fn paint(&mut self, points: &[[u32; 2]], color: [u8; 4], size: u32, channel: Channel) {
        if points.is_empty() || size == 0 {
            return;
        }
        let mut layer = match channel {
            Channel::Glow => Layer::Mask(Some(self.mask_preview())),
            Channel::Coverage => Layer::Coverage(Some(self.coverage_preview().clone())),
            Channel::Color => Layer::Color(self.image.clone()),
        };
        let (w, h) = if channel == Channel::Glow {
            self.original.dimensions()
        } else {
            self.image.dimensions()
        };
        for &[x, y] in points {
            if x >= w || y >= h {
                continue;
            }
            for py in y.saturating_sub(size / 2)..y.saturating_add(size.div_ceil(2)).min(h) {
                for px in x.saturating_sub(size / 2)..x.saturating_add(size.div_ceil(2)).min(w) {
                    match &mut layer {
                        Layer::Color(image) if self.coverage_preview()[(px, py)][0] >= 128 => {
                            if color[3] == 0 {
                                image[(px, py)] = self.baseline[(px, py)];
                            } else {
                                image[(px, py)].0[..3].copy_from_slice(&color[..3]);
                            }
                        }
                        Layer::Mask(Some(map)) | Layer::Coverage(Some(map)) => {
                            map[(px, py)][0] = if color[3] == 0 { 0 } else { color[0] };
                        }
                        _ => {}
                    }
                }
            }
        }
        self.edit(layer);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn output(&self) -> PathBuf {
        self.folder.join(format!("{}.pk4", self.pack))
    }

    pub fn mark_saved(&mut self) {
        self.saved.clone_from(&self.image);
        self.saved_mask.clone_from(&self.mask);
        self.saved_coverage.clone_from(&self.coverage);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn build(&mut self, project: &Project) -> Result<PathBuf, String> {
        self.cook(project).map_err(|e| e.to_string())?;
        self.mark_saved();
        Ok(self.output())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn cook(&self, project: &Project) -> io::Result<()> {
        let output = self.output();
        let packs = project
            .root
            .join("editions")
            .join(&self.edition)
            .join("packs");
        let archive = format!("{}.pk4", self.pack);
        let owner = self.folder.join(&self.pack);
        for dir in [
            project.root.join("edits"),
            project.root.join("edits/desktop"),
            self.folder.clone(),
            owner.clone(),
            owner.join("brightmaps"),
            owner.join("coverage"),
        ] {
            if dir.is_symlink() {
                return Err(io::Error::other("Choose a local edits folder."));
            }
            fs::create_dir_all(dir)?;
        }
        let temp = tempfile::tempdir_in(&self.folder)?;
        let base = temp.path().join("base");
        let edits = temp.path().join("edits");
        let result = temp.path().join("result");
        fs::create_dir(&base)?;
        fs::copy(packs.join(&archive), base.join(&archive))?;
        let name = format!("{}.png", self.key);
        for sub in ["", "brightmaps", "coverage"] {
            fs::create_dir_all(edits.join(sub))?;
            for entry in fs::read_dir(owner.join(sub))? {
                let entry = entry?;
                if entry.file_type()?.is_file()
                    && entry.path().extension().is_some_and(|ext| ext == "png")
                    && entry.file_name() != name.as_str()
                {
                    fs::copy(entry.path(), edits.join(sub).join(entry.file_name()))?;
                }
            }
        }
        self.image
            .save(edits.join(&name))
            .map_err(io::Error::other)?;
        let masks = [
            ("brightmaps", self.mask.as_ref()),
            ("coverage", self.coverage.as_ref()),
        ];
        for (layer, optional) in masks {
            if let Some(map) = optional {
                map.save(edits.join(layer).join(&name))
                    .map_err(io::Error::other)?;
            }
        }
        let run = Command::new(&project.python)
            .current_dir(&project.mods)
            .args(["-m", "studio", "textures", "optimize"])
            .arg(&base)
            .arg(&edits)
            .arg(&result)
            .arg("--changed-only")
            .output()?;
        if !run.status.success() {
            return Err(io::Error::other(
                String::from_utf8_lossy(&run.stderr).trim().to_owned(),
            ));
        }
        let built = result.join(&archive);
        if fs::metadata(&built)?.len() == 0 {
            return Err(io::Error::other("Empty pack."));
        }
        fs::rename(edits.join(&name), owner.join(&name))?;
        for (layer, optional) in masks {
            let path = Path::new(layer).join(&name);
            if optional.is_some() {
                fs::rename(edits.join(&path), owner.join(&path))?;
            } else if owner.join(&path).is_file() {
                fs::remove_file(owner.join(&path))?;
            }
        }
        fs::rename(built, output)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use Channel::{Color, Coverage, Glow};
    use image::{Luma, Rgba};
    const KEY: &str = "2x1-0123456789abcdef";

    fn fixture(root: &Path) -> Result<Document, String> {
        let project = Project::fixture(root);
        let mut native = RgbaImage::new(2, 1);
        native[(0, 0)] = Rgba([1, 2, 3, 255]);
        let scaled = RgbaImage::from_pixel(8, 4, Rgba([80, 90, 100, 255]));
        for (dir, img) in [
            ("originals/faithful-party-01", native),
            ("editions/hd/upscaled/hd-party-01", scaled),
        ] {
            let path = root.join(dir);
            fs::create_dir_all(&path).map_err(|e| e.to_string())?;
            img.save(path.join(format!("{KEY}.png")))
                .map_err(|e| e.to_string())?;
        }
        Document::new(&project, KEY, "faithful-party-01", "hd")
    }

    #[test]
    fn cook_request_leaves_unchanged_edition_masks_in_place() -> Result<(), String> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let mut doc = fixture(dir.path())?;
        let (path, mime, bytes) = doc.request()?;
        assert_eq!(path, format!("/cook/hd/{KEY}"));
        assert_eq!(mime, "image/png");
        assert_eq!(bytes, doc.png(Color, [0; 4])?);
        doc.paint(&[[7, 0]], [200; 4], 1, Coverage);
        doc.paint(&[[1, 0]], [80; 4], 1, Glow);
        let (path, mime, bytes) = doc.request()?;
        assert_eq!(path, format!("/cook/hd/{KEY}?layer=bundle"));
        assert_eq!(mime, "application/json");
        let body: std::collections::BTreeMap<String, String> =
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        assert_eq!(body.len(), 3);
        for (name, channel) in [
            ("render", Color),
            ("brightmaps", Glow),
            ("coverage", Coverage),
        ] {
            assert_eq!(body[name], STANDARD.encode(doc.png(channel, [0; 4])?));
        }
        Ok(())
    }

    #[test]
    fn download_preserves_mask_depth_and_uncommitted_state() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let mut doc = fixture(dir.path())?;
        doc.paint(&[[7, 0]], [128; 4], 1, Coverage);
        doc.paint(&[[1, 0]], [205; 4], 1, Glow);
        doc.paint(&[[7, 0]], [44, 55, 66, 255], 1, Color);
        for (channel, expected) in [
            (Color, image::ColorType::Rgba8),
            (Glow, image::ColorType::L8),
            (Coverage, image::ColorType::L8),
        ] {
            let buffer = doc.png(channel, [0; 4])?;
            let result = image::load_from_memory_with_format(&buffer, image::ImageFormat::Png)
                .map_err(|e| e.to_string())?;
            assert_eq!(result.color(), expected);
            assert_eq!(result, doc.layer(channel, [0; 4]));
        }
        assert_eq!(doc.preview([0; 4])[(7, 0)], Rgba([44, 55, 66, 255]));
        assert!(doc.dirty());
        doc.mark_saved();
        assert!(!doc.dirty());
        doc.step(false);
        assert!(doc.dirty());
        Ok(())
    }

    #[test]
    fn coverage_history_and_reset() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let mut doc = fixture(dir.path())?;
        assert_eq!(doc.pack, "hd-party-01");
        assert_eq!(doc.preview([0; 4]), doc.image);
        assert_eq!(doc.image[(4, 0)][3], 0);
        doc.paint(&[[7, 0]], [1; 4], 2, Color);
        assert!(!doc.dirty());
        doc.paint(&[[0, 0]], [240, 60, 30, 255], 2, Color);
        assert_eq!(doc.image[(0, 0)], Rgba([240, 60, 30, 255]));
        assert_eq!(doc.image[(1, 0)], Rgba([80, 90, 100, 255]));
        doc.paint(&[[0, 0]], [201, 0, 0, 255], 1, Glow);
        assert_eq!(doc.mask_preview()[(0, 0)], Luma([201]));
        doc.step(false);
        assert!(doc.mask.is_none());
        doc.step(false);
        assert!(!doc.dirty());
        doc.step(true);
        doc.apply([10, 30, -100, 50]);
        assert!(!doc.can_step(true));
        let p = doc.image[(0, 0)];
        assert_eq!((p[0], p[3]), (p[1], 255));
        assert_eq!(doc.image[(4, 0)][3], 0);
        doc.reset(Color);
        assert!(!doc.dirty());
        Ok(())
    }

    #[test]
    fn decal_composite_and_mask_validation() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let mut doc = fixture(dir.path())?;
        let path = dir.path().join("paint.png");
        RgbaImage::from_pixel(2, 1, Rgba([180, 190, 200, 128]))
            .save(&path)
            .map_err(|e| e.to_string())?;
        assert!(doc.import(&path, Glow).is_err());
        doc.import(&path, Color)?;
        assert_eq!(doc.image[(0, 0)], Rgba([130, 140, 150, 255]));
        assert_eq!(doc.image[(4, 0)], Rgba([80, 90, 100, 0]));
        GrayImage::new(1, 1)
            .save(&path)
            .map_err(|e| e.to_string())?;
        assert!(doc.import(&path, Glow).is_err());
        assert!(doc.import(&path, Color).is_err());
        GrayImage::new(2, 1)
            .save(&path)
            .map_err(|e| e.to_string())?;
        doc.import(&path, Glow)?;
        assert!(doc.mask.is_some());
        doc.reset(Glow);
        assert!(doc.mask.is_none());
        Ok(())
    }

    #[test]
    fn edition_masks_override_native_and_survive_recolor() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let root = dir.path();
        for (folder, width, height, value) in [
            ("brightmaps/faithful-party-01", 2, 1, 23),
            ("editions/hd/brightmaps", 2, 1, 77),
            ("editions/hd/coverage", 8, 4, 128),
        ] {
            let path = root.join(folder);
            fs::create_dir_all(&path).map_err(|e| e.to_string())?;
            GrayImage::from_pixel(width, height, Luma([value]))
                .save(path.join(format!("{KEY}.png")))
                .map_err(|e| e.to_string())?;
        }
        let mut doc = fixture(root)?;
        assert!(doc.authored_glow && doc.authored_coverage);
        assert!(!doc.dirty());
        doc.recolor([1, 2, 3], [10, 20, 30]);
        let preview = doc.preview([0; 4]);
        assert_eq!(preview[(3, 3)], Rgba([10, 20, 30, 255]));
        assert_eq!(preview[(4, 3)], Rgba([80, 90, 100, 255]));
        assert_eq!(doc.mask_preview()[(0, 0)], Luma([77]));
        doc.step(false);
        assert!(!doc.dirty());
        Ok(())
    }

    #[test]
    fn coverage_edit_and_eraser() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let mut doc = fixture(dir.path())?;
        doc.paint(&[[7, 0]], [127; 4], 1, Coverage);
        assert_eq!(doc.preview([0; 4])[(7, 0)][3], 0);
        doc.paint(&[[7, 0]], [128; 4], 1, Coverage);
        doc.paint(&[[7, 0]], [9, 8, 7, 255], 1, Color);
        assert_eq!(doc.preview([0; 4])[(7, 0)], Rgba([9, 8, 7, 255]));
        doc.paint(&[[7, 0]], [0; 4], 1, Color);
        assert_eq!(doc.preview([0; 4])[(7, 0)], Rgba([80, 90, 100, 255]));
        doc.step(false);
        doc.reset(Coverage);
        assert_eq!(doc.preview([0; 4])[(7, 0)][3], 0);
        Ok(())
    }
}
