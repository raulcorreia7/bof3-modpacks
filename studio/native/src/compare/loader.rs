//! A lane owns its pending result. Replacing the lane drops its receiver, so a
//! delayed decode cannot overwrite a more recent pin.
use super::Source;
use super::audition::Clip;
use crate::media::recording::{self, Format};
use image::{DynamicImage, ImageDecoder, ImageReader};
use rune::{Pixels, Tx};
use std::io::Cursor;
use std::path::{Path, PathBuf};

const HEAD: usize = 1024;
const PREVIEW_LIMIT: usize = 64 * 1024 * 1024;

#[cfg(target_arch = "wasm32")]
type Job = crate::web::Job<Content>;
#[cfg(not(target_arch = "wasm32"))]
type Job = std::thread::JoinHandle<Result<Content, String>>;

#[derive(Default)]
pub(super) enum Preview {
    #[default]
    Empty,
    Loading(Job),
    Ready(Content),
    Error(String),
}

pub(super) enum Content {
    Image(Pixels),
    Audio(Clip),
    Video(Video),
    Header(String),
}

pub(super) struct Video(PathBuf);

#[cfg(target_arch = "wasm32")]
impl Drop for Video {
    fn drop(&mut self) {
        if let Some(url) = self.0.to_str().filter(|s| s.starts_with("blob:")) {
            let _ = web_sys::Url::revoke_object_url(url);
        }
    }
}

impl Preview {
    pub fn video(&self) -> Option<&Path> {
        match self {
            Self::Ready(Content::Video(video)) => Some(&video.0),
            _ => None,
        }
    }

    pub fn audio(&self) -> Option<&Clip> {
        match self {
            Self::Ready(Content::Audio(clip)) => Some(clip),
            _ => None,
        }
    }

    pub fn poll(&mut self, source: &Source, tx: &mut Tx) -> bool {
        if matches!(self, Self::Empty) {
            *self = Self::start(source);
            if matches!(self, Self::Loading(_)) {
                tx.wake_after(std::time::Duration::from_millis(24));
            }
            return true;
        }
        let Self::Loading(job) = self else {
            return false;
        };
        #[cfg(not(target_arch = "wasm32"))]
        let result = {
            if !job.is_finished() {
                tx.wake_after(std::time::Duration::from_millis(24));
                return false;
            }
            let Self::Loading(job) = std::mem::take(self) else {
                unreachable!()
            };
            job.join()
                .unwrap_or_else(|_| Err("Preview worker stopped.".into()))
        };
        #[cfg(target_arch = "wasm32")]
        let result = {
            let Some(result) = job.take() else {
                return false;
            };
            result
        };
        *self = match result {
            Ok(content) => Self::Ready(content),
            Err(error) => Self::Error(error),
        };
        true
    }

    fn start(source: &Source) -> Self {
        if let Source::Pixels(image) = source {
            return Self::Ready(Content::Image(image.clone()));
        }
        if let Source::File(path) = source
            && kind(path) == Kind::Video
        {
            return Self::Ready(Content::Video(Video(path.clone())));
        }
        let source = source.clone();
        #[cfg(not(target_arch = "wasm32"))]
        let job = std::thread::spawn(move || inspect(source));
        #[cfg(target_arch = "wasm32")]
        let job = Job::spawn(inspect(source));
        Self::Loading(job)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Image,
    Audio,
    Compressed(&'static str),
    Video,
    Other,
}

fn kind(path: &Path) -> Kind {
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    match ext.to_ascii_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "tif" | "tiff" => Kind::Image,
        "webm" | "mp4" | "m4v" | "mov" | "mkv" | "avi" => Kind::Video,
        ext => match recording::format(ext) {
            Some(Format::Compressed(codec)) => Kind::Compressed(codec),
            Some(_) => Kind::Audio,
            None => Kind::Other,
        },
    }
}

fn describe(path: &Path, bytes: &[u8], size: Option<u64>) -> String {
    use std::fmt::Write;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut text = name.into_owned();
    if let Some(n) = size {
        let _ = write!(text, " · {n} bytes");
    }
    text.push_str("\n\n");
    let prefix = &bytes[..bytes.len().min(HEAD)];
    if let Ok(utf8) = std::str::from_utf8(prefix)
        && !utf8.contains('\0')
    {
        text.push_str(utf8);
    } else {
        for line in prefix.chunks(8).take(16) {
            for byte in line {
                let _ = write!(text, "{byte:02X} ");
            }
            text.push('\n');
        }
    }
    text
}

fn decode(path: &Path, bytes: &[u8], size: Option<u64>) -> Result<Content, String> {
    if kind(path) == Kind::Other || bytes.len() > PREVIEW_LIMIT {
        return Ok(Content::Header(describe(path, bytes, size)));
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Kind::Compressed(codec) = kind(path) {
        use std::io::Write;
        let mut file = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
        file.write_all(bytes).map_err(|e| e.to_string())?;
        return audio_file(file.path(), codec);
    }
    if kind(path) == Kind::Audio {
        return Clip::decode(bytes).map(Content::Audio);
    }
    if kind(path) == Kind::Video {
        #[cfg(target_arch = "wasm32")]
        {
            let data = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
            let blob = web_sys::Blob::new_with_u8_array_sequence(&data)
                .map_err(|_| "Cannot open the local clip.")?;
            return video_blob(&blob);
        }
        #[cfg(not(target_arch = "wasm32"))]
        return Ok(Content::Header(describe(path, bytes, size)));
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(PREVIEW_LIMIT as u64);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) > 16_777_216 {
        return Err("Preview limit is 16 megapixels. Original bytes are unchanged.".into());
    }
    let orientation = decoder.orientation().map_err(|e| e.to_string())?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    image.apply_orientation(orientation);
    let rgba = image.into_rgba8();
    Ok(Content::Image(Pixels::from_rgba(
        rgba.width(),
        rgba.height(),
        rgba.into_raw(),
    )))
}

#[cfg(not(target_arch = "wasm32"))]
fn audio_file(path: &Path, codec: &str) -> Result<Content, String> {
    Ok(Content::Audio(Clip::from_samples(recording::decode_file(
        path, codec,
    )?)))
}

#[cfg(not(target_arch = "wasm32"))]
fn inspect(source: Source) -> Result<Content, String> {
    use std::{fs::File, io::Read};
    match source {
        Source::File(path) => {
            let file = File::open(&path).map_err(|e| e.to_string())?;
            let size = file.metadata().map_err(|e| e.to_string())?.len();
            let header = kind(&path) == Kind::Other || size > PREVIEW_LIMIT as u64;
            if !header && let Kind::Compressed(codec) = kind(&path) {
                return audio_file(&path, codec);
            }
            let limit = if header { HEAD } else { PREVIEW_LIMIT };
            let mut data = Vec::new();
            file.take(limit as u64)
                .read_to_end(&mut data)
                .map_err(|e| e.to_string())?;
            if header {
                return Ok(Content::Header(describe(&path, &data, Some(size))));
            }
            decode(&path, &data, Some(size))
        }
        Source::Bytes(name, bytes) => decode(Path::new(&name), &bytes, Some(bytes.len() as u64)),
        Source::Pixels(p) => Ok(Content::Image(p)),
    }
}

#[cfg(target_arch = "wasm32")]
fn video_blob(blob: &web_sys::Blob) -> Result<Content, String> {
    let url = web_sys::Url::create_object_url_with_blob(blob)
        .map_err(|_| "Cannot open video preview.")?;
    Ok(Content::Video(Video(url.into())))
}

#[cfg(target_arch = "wasm32")]
async fn audio_buffer(buffer: js_sys::ArrayBuffer) -> Result<Content, String> {
    let samples = recording::decode_buffer(buffer).await?;
    Ok(Content::Audio(Clip::from_samples(samples)))
}

#[cfg(target_arch = "wasm32")]
async fn browser_bytes(path: &Path, bytes: &[u8]) -> Result<Content, String> {
    if matches!(kind(path), Kind::Compressed(_)) && bytes.len() <= PREVIEW_LIMIT {
        return audio_buffer(js_sys::Uint8Array::from(bytes).buffer()).await;
    }
    decode(path, bytes, Some(bytes.len() as u64))
}

#[cfg(target_arch = "wasm32")]
async fn inspect(source: Source) -> Result<Content, String> {
    use crate::{storage, web};
    match source {
        Source::File(path) => {
            let data = if path.starts_with("/imports") || path.starts_with("/edits") {
                storage::read(&path).map_err(|e| e.to_string())?
            } else if kind(&path) == Kind::Other && !storage::cached(&path) {
                let prefix = web::prefix(&path, HEAD).await?;
                return Ok(Content::Header(describe(&path, &prefix, None)));
            } else {
                web::get(&path).await?
            };
            browser_bytes(&path, &data).await
        }
        Source::Blob(name, blob) => {
            let path = Path::new(&name);
            if kind(path) == Kind::Video {
                return video_blob(&blob);
            }
            let header = kind(path) == Kind::Other || blob.size() > PREVIEW_LIMIT as f64;
            let slice = if header {
                blob.slice_with_f64_and_f64(0., HEAD as f64)
                    .map_err(|_| "Cannot inspect file.")?
            } else {
                blob.clone()
            };
            let data = wasm_bindgen_futures::JsFuture::from(slice.array_buffer())
                .await
                .map_err(|_| "Cannot read project file.")?;
            if !header && matches!(kind(path), Kind::Compressed(_)) {
                use wasm_bindgen::JsCast;
                return audio_buffer(data.unchecked_into()).await;
            }
            let data = js_sys::Uint8Array::new(&data).to_vec();
            if header {
                return Ok(Content::Header(describe(
                    path,
                    &data,
                    Some(blob.size() as u64),
                )));
            }
            decode(path, &data, Some(blob.size() as u64))
        }
        Source::Bytes(name, bytes) => browser_bytes(Path::new(&name), &bytes).await,
        Source::Pixels(p) => Ok(Content::Image(p)),
    }
}
