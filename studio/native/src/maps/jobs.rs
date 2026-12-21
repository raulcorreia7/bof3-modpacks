//! Keep decoding, software rasterization and DCC interchange off Rune’s UI thread.
use super::{Camera, Frame, Model};
#[cfg(not(target_arch = "wasm32"))]
use crate::Project;
use glam::Vec2;
#[cfg(not(target_arch = "wasm32"))]
use std::{
    path::Path,
    process::Command,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{SystemTime, UNIX_EPOCH},
};
use std::{path::PathBuf, sync::Arc};

pub(super) struct Request {
    pub id: u64,
    pub revision: u64,
    #[cfg(not(target_arch = "wasm32"))]
    pub local: bool,
    pub path: PathBuf,
    pub camera: Camera,
    pub size: Vec2,
}

pub(super) struct Response {
    pub elapsed: std::time::Duration,
    pub id: u64,
    pub path: PathBuf,
    pub result: Result<(image::RgbaImage, String, Scene), String>,
}

// Keep the exact pose and decoded geometry of the displayed frame. A drag
// may have requested a newer camera while this one is still on screen.
pub(super) struct Scene {
    pub model: Arc<Model>,
    pub camera: Camera,
    pub size: Vec2,
}

pub(super) fn render(task: Request, model: &Result<Arc<Model>, String>) -> Response {
    let start = web_time::Instant::now();
    let result = model
        .as_ref()
        .map(|m| {
            let pixels = Frame::render(m, &task.camera, task.size.x as u32, task.size.y as u32);
            (
                pixels,
                m.stats(),
                Scene {
                    model: m.clone(),
                    camera: task.camera,
                    size: task.size,
                },
            )
        })
        .map_err(Clone::clone);
    Response {
        elapsed: start.elapsed(),
        id: task.id,
        path: task.path,
        result,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct Worker {
    pub requests: Sender<Request>,
    pub frames: Receiver<Response>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Worker {
    pub fn spawn() -> Self {
        let (requests, queue) = mpsc::channel::<Request>();
        let (tx, frames) = mpsc::channel();
        thread::spawn(move || {
            let mut cached = None;
            while let Ok(first) = queue.recv() {
                // Discard intermediate pointer positions while a frame was rendering.
                let task = queue.try_iter().last().unwrap_or(first);
                if !matches!(&cached, Some((revision, _)) if *revision == task.revision) {
                    cached = Some((
                        task.revision,
                        Model::load(&task.path, task.local).map(Arc::new),
                    ));
                }
                let (_, model) = cached.as_ref().unwrap();
                if tx.send(render(task, model)).is_err() {
                    break;
                }
            }
        });
        Self { requests, frames }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) type Export = Receiver<Result<PathBuf, String>>;

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn blender(project: &Project, path: &Path, open: bool) -> Export {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let folder = project
        .root
        .join("edits/models")
        .join(format!("{stem}-{stamp}"));
    let mut command = Command::new(&project.python);
    command
        .current_dir(&project.mods)
        .args(["-m", "studio", "interchange", "model"])
        .arg(path)
        .arg(&folder);
    if open {
        // The launched editor can outlive Python. Never wait for its inherited pipes.
        command
            .arg("--open")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::inherit());
    }
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = command
            .output()
            .map_err(|e| e.to_string())
            .and_then(|output| {
                if output.status.success() {
                    return Ok(folder);
                }
                let stderr = String::from_utf8_lossy(&output.stderr);
                Err(stderr
                    .lines()
                    .last()
                    .unwrap_or("Blender export failed. Check that Blender is installed and the GLB is valid.")
                    .to_owned())
            });
        let _ = tx.send(result);
    });
    rx
}
