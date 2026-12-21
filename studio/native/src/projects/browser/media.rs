//! Blob-backed media stays local to the tab and is released on selection change.
use super::js_error;
use crate::web::Job;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, HtmlAudioElement, Url};

pub(in crate::projects) struct MediaUrl(pub String);

impl MediaUrl {
    pub fn new(source: &Blob) -> Result<Self, String> {
        Url::create_object_url_with_blob(source)
            .map(Self)
            .map_err(js_error)
    }
}
impl Drop for MediaUrl {
    fn drop(&mut self) {
        let _ = Url::revoke_object_url(&self.0);
    }
}

pub(in crate::projects) struct Audio {
    element: HtmlAudioElement,
    pending: Option<Job<()>>,
    _source: MediaUrl,
}

impl Audio {
    pub fn open(blob: &Blob, level: u8) -> Result<Self, String> {
        let source = MediaUrl::new(blob)?;
        let element = HtmlAudioElement::new_with_src(&source.0).map_err(js_error)?;
        element.set_volume(f64::from(level.min(100)) / 100.);
        let play = element.play().map_err(js_error)?;
        let pending =
            Job::spawn(async move { JsFuture::from(play).await.map_err(js_error).map(|_| ()) });
        Ok(Self {
            element,
            pending: Some(pending),
            _source: source,
        })
    }

    pub fn set_volume(&self, level: u8) {
        self.element.set_volume(f64::from(level.min(100)) / 100.);
    }

    pub fn connecting(&self) -> bool {
        self.pending.is_some()
    }

    pub fn elapsed(&self) -> Option<f64> {
        Some(self.element.current_time())
    }

    pub fn finished(&mut self) -> Result<bool, String> {
        if let Some(result) = self.pending.as_mut().and_then(Job::take) {
            self.pending = None;
            result?;
        }
        if self.element.error().is_some() {
            return Err("This browser cannot play the recording.".into());
        }
        Ok(self.element.ended())
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        let _ = self.element.pause();
        self.element.set_src("");
    }
}

pub(in crate::projects) async fn playable(
    source: &Blob,
    path: &std::path::Path,
) -> Result<Blob, String> {
    use crate::media::recording::{self, Format};
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if recording::format(&ext) != Some(Format::Aiff) {
        return Ok(source.clone());
    }
    if source.size() > 64. * 1024. * 1024. {
        return Err("Choose an AIFF up to 64 MiB.".into());
    }
    let audio = recording::Samples::decode(&super::files::bytes(source).await?)?;
    let wav = recording::wav(&audio.pcm, audio.rate, audio.channels as u16)?;
    super::files::blob(&wav, "audio/wav")
}
