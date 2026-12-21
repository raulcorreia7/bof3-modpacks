//! Decode resources bundled with the file. Imported models never resolve paths or URLs.
use base64::{Engine, engine::general_purpose::STANDARD};
use gltf::{Document, buffer, image::Source};
use image::{ImageReader, Limits, RgbaImage};
use std::{borrow::Cow, io::Cursor, sync::Arc};

const IMAGE_BUDGET: usize = 256 << 20;

fn inline(uri: &str) -> Option<Vec<u8>> {
    let (meta, data) = uri.strip_prefix("data:")?.split_once(',')?;
    meta.ends_with(";base64")
        .then(|| STANDARD.decode(data).ok())?
}

pub(super) struct Assets<'a> {
    buffers: Vec<Cow<'a, [u8]>>,
    images: Vec<Option<Arc<RgbaImage>>>,
    remaining: usize,
}

impl<'a> Assets<'a> {
    pub fn new(doc: &Document, bin: Option<&'a [u8]>) -> Option<Self> {
        let mut buffers = Vec::new();
        for entry in doc.buffers() {
            let bytes = match entry.source() {
                buffer::Source::Bin if entry.index() == 0 => Cow::Borrowed(bin?),
                buffer::Source::Uri(uri) => Cow::Owned(inline(uri)?),
                _ => return None,
            };
            if entry.length() > bytes.len() {
                return None;
            }
            buffers.push(bytes);
        }
        let result = Self {
            buffers,
            images: vec![None; doc.images().len()],
            remaining: IMAGE_BUDGET,
        };
        for view in doc.views() {
            result.view(&view)?;
        }
        if doc.as_json().images.iter().any(|img| {
            if img.buffer_view.is_some() {
                img.mime_type.is_none()
            } else {
                img.uri.is_none()
            }
        }) {
            return None;
        }
        Some(result)
    }

    pub fn buffer(&self, buffer: buffer::Buffer<'_>) -> Option<&[u8]> {
        self.buffers.get(buffer.index())?.get(..buffer.length())
    }

    fn view(&self, view: &buffer::View<'_>) -> Option<&[u8]> {
        self.buffer(view.buffer())?
            .get(view.offset()..)?
            .get(..view.length())
    }

    pub fn image(&mut self, texture: gltf::Texture<'_>) -> Option<Arc<RgbaImage>> {
        let image = texture.source();
        if let Some(decoded) = self.images.get(image.index())?.as_ref() {
            return Some(Arc::clone(decoded));
        }
        let bytes = match image.source() {
            Source::View { view, .. } => Cow::Borrowed(self.view(&view)?),
            Source::Uri { uri, .. } => Cow::Owned(inline(uri)?),
        };
        let mut reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(self.remaining as u64);
        reader.limits(limits);
        let decoded = Arc::new(reader.decode().ok()?.into_rgba8());
        self.remaining = self.remaining.checked_sub(decoded.as_raw().len())?;
        self.images[image.index()] = Some(Arc::clone(&decoded));
        Some(decoded)
    }
}
