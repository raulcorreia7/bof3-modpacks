//! Record the same composited frames that Rune displays. Schedule audio in
//! short blocks so long scenes do not require a second full-size soundtrack.
use super::sound::{Mix, RATE};
use crate::web;
use js_sys::{Array, Promise};
use rune::Pixels;
use wasm_bindgen::{Clamped, JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    AudioContext, Blob, BlobEvent, CanvasRenderingContext2d, HtmlCanvasElement, ImageData,
    MediaRecorder, MediaRecorderOptions, MediaStream, MediaStreamAudioDestinationNode,
    MediaStreamTrack,
};

pub(super) type Finish = web::Job<()>;

fn error(e: JsValue) -> String {
    format!("WebM · {e:?}")
}

struct Audio {
    device: AudioContext,
    bus: MediaStreamAudioDestinationNode,
    start: f64,
    queued: f64,
}
impl Drop for Audio {
    fn drop(&mut self) {
        let _ = self.device.close();
    }
}
impl Audio {
    fn new(stream: &MediaStream) -> Result<Self, String> {
        let device = AudioContext::new().map_err(error)?;
        let bus = device.create_media_stream_destination().map_err(error)?;
        for track in bus.stream().get_audio_tracks() {
            stream.add_track(&track.dyn_into().map_err(error)?);
        }
        drop(device.resume().map_err(error)?);
        Ok(Self {
            device,
            bus,
            start: 0.,
            queued: 0.,
        })
    }
    fn schedule(&mut self, mix: Mix<'_>) -> Result<(), String> {
        if self.queued >= mix.scene.duration || self.queued > mix.scene.time + 1. {
            return Ok(());
        }
        let samples = mix.chunk(self.queued, 3.)?;
        if samples.is_empty() {
            self.queued = mix.scene.duration;
            return Ok(());
        }
        let frames = samples.len() / 2;
        let buffer = self
            .device
            .create_buffer(2, frames as u32, RATE as f32)
            .map_err(error)?;
        let mut lane = Vec::with_capacity(frames);
        for c in 0..2 {
            lane.clear();
            lane.extend(
                samples[c..]
                    .iter()
                    .step_by(2)
                    .map(|&v| f32::from(v) / 32768.),
            );
            buffer.copy_to_channel(&lane, c as i32).map_err(error)?;
        }
        let source = self.device.create_buffer_source().map_err(error)?;
        source.set_buffer(Some(&buffer));
        source.connect_with_audio_node(&self.bus).map_err(error)?;
        if self.queued == 0. {
            self.start = self.device.current_time();
        }
        source
            .start_with_when(self.start + self.queued)
            .map_err(error)?;
        self.queued += 3.;
        Ok(())
    }
}

pub(super) struct Recorder {
    writer: MediaRecorder,
    context: CanvasRenderingContext2d,
    chunks: Array,
    _ondata: Closure<dyn FnMut(BlobEvent)>,
    done: Promise,
    audio: Option<Audio>,
    last: Option<u32>,
}
impl Drop for Recorder {
    fn drop(&mut self) {
        self.writer.set_ondataavailable(None);
        self.writer.set_onerror(None);
        self.writer.set_onstop(None);
        let _ = self.writer.stop();
        for track in self.writer.stream().get_tracks() {
            if let Ok(track) = track.dyn_into::<MediaStreamTrack>() {
                track.stop();
            }
        }
    }
}

impl Recorder {
    pub fn new(mix: Mix<'_>) -> Result<Self, String> {
        if !js_sys::Reflect::has(&js_sys::global(), &"MediaRecorder".into()).unwrap_or_default()
            || !MediaRecorder::is_type_supported("video/webm")
        {
            return Err("WebM recording is unavailable in this browser".into());
        }
        let doc = web_sys::window()
            .and_then(|w| w.document())
            .ok_or("Browser window unavailable")?;
        let canvas: HtmlCanvasElement = doc
            .create_element("canvas")
            .map_err(error)?
            .dyn_into()
            .map_err(|_| "Cannot create recording canvas")?;
        let [w, h] = mix.scene.size();
        canvas.set_width(w);
        canvas.set_height(h);
        let context = canvas
            .get_context("2d")
            .map_err(error)?
            .and_then(|v| v.dyn_into().ok())
            .ok_or("Cannot draw recorded frames")?;
        let stream = canvas
            .capture_stream_with_frame_request_rate(30.)
            .map_err(error)?;
        let audio = if mix.clips.is_empty() {
            None
        } else {
            Some(Audio::new(&stream)?)
        };
        let opts = MediaRecorderOptions::new();
        opts.set_mime_type("video/webm");
        opts.set_video_bits_per_second(8_000_000);
        let writer =
            MediaRecorder::new_with_media_stream_and_media_recorder_options(&stream, &opts)
                .map_err(error)?;
        let chunks = Array::new();
        let data = chunks.clone();
        let ondata = Closure::wrap(Box::new(move |event: BlobEvent| {
            if let Some(blob) = event.data() {
                data.push(&blob);
            }
        }) as Box<dyn FnMut(BlobEvent)>);
        writer.set_ondataavailable(Some(ondata.as_ref().unchecked_ref()));
        let done = Promise::new(&mut |resolve, reject| {
            writer.set_onstop(Some(&resolve));
            writer.set_onerror(Some(&reject));
        });
        let recorder = Self {
            writer,
            context,
            chunks,
            _ondata: ondata,
            done,
            audio,
            last: None,
        };
        recorder.writer.start_with_time_slice(500).map_err(error)?;
        Ok(recorder)
    }
    pub fn frame(&mut self, pixels: &Pixels, mix: Mix<'_>) -> Result<(), String> {
        if let Some(audio) = &mut self.audio {
            audio.schedule(mix)?;
        }
        let frame = (mix.scene.time * 30.) as u32;
        if self.last == Some(frame) {
            return Ok(());
        }
        self.last = Some(frame);
        pixels
            .with_rgba(|w, h, bytes| {
                let image = ImageData::new_with_u8_clamped_array_and_sh(Clamped(bytes), w, h)?;
                self.context.put_image_data(&image, 0., 0.)
            })
            .ok_or("Missing video frame")?
            .map_err(error)
    }
    pub fn finish(self) -> Result<Finish, String> {
        self.writer.stop().map_err(error)?;
        Ok(web::Job::spawn(async move {
            JsFuture::from(self.done.clone()).await.map_err(error)?;
            let blob = Blob::new_with_blob_sequence(&self.chunks).map_err(error)?;
            if blob.size() == 0. {
                return Err("No video frames recorded".into());
            }
            web::download_blob("scene.webm", &blob)
        }))
    }
}
