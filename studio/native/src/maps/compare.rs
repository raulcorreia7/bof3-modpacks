//! Coordinate both terrain workers without blocking Rune. The pair is the unit
//! of presentation, so a slow relief frame never trails the reference camera.
#[cfg(not(target_arch = "wasm32"))]
use super::jobs::Worker;
use super::jobs::{Request, Response};
#[cfg(target_arch = "wasm32")]
#[path = "web_queue.rs"]
mod web_queue;
use glam::Vec2;
#[cfg(not(target_arch = "wasm32"))]
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    thread,
};
#[cfg(target_arch = "wasm32")]
pub(super) use web_queue::Queue;

pub(super) struct Pair {
    pub revision: u64,
    pub selected: Response,
    pub legacy: Option<Response>,
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct Queue {
    pub requests: Sender<(Request, Option<PathBuf>)>,
    pub frames: Receiver<Pair>,
}

// Only these inputs affect a locked frame. While adjusting light or filtering
// the right view, reuse the left Rune texture without reading back pixels.
#[derive(PartialEq)]
struct Pose {
    revision: u64,
    size: Vec2,
    pan: Vec2,
    zoom: f32,
    yaw: f32,
    pitch: f32,
}

impl From<&Request> for Pose {
    fn from(req: &Request) -> Self {
        Self {
            revision: req.revision,
            size: req.size,
            pan: req.camera.pan,
            zoom: req.camera.zoom,
            yaw: req.camera.yaw,
            pitch: req.camera.pitch,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Queue {
    pub fn submit(&mut self, request: Request, reference: Option<PathBuf>) -> bool {
        self.requests.send((request, reference)).is_ok()
    }
    pub fn receive(&mut self) -> Result<Pair, mpsc::TryRecvError> {
        self.frames.try_recv()
    }

    pub fn spawn() -> Self {
        let (requests, queue) = mpsc::channel::<(Request, Option<PathBuf>)>();
        let (tx, frames) = mpsc::channel();
        thread::spawn(move || {
            let model = Worker::spawn();
            let mut reference = None;
            let mut last = None;
            while let Ok(first) = queue.recv() {
                let (task, source) = queue.try_iter().last().unwrap_or(first);
                let revision = task.revision;
                let pending = if let Some(path) = source {
                    let pose = Pose::from(&task);
                    if last.as_ref() == Some(&pose) {
                        None
                    } else {
                        let worker = reference.get_or_insert_with(Worker::spawn);
                        let locked = Request {
                            path,
                            camera: task.camera.presentation(true),
                            ..task
                        };
                        if worker.requests.send(locked).is_err() {
                            break;
                        }
                        last = Some(pose);
                        Some(&worker.frames)
                    }
                } else {
                    reference = None;
                    last = None;
                    None
                };
                if model.requests.send(task).is_err() {
                    break;
                }
                let Ok(selected) = model.frames.recv() else {
                    break;
                };
                let Ok(legacy) = pending.map(Receiver::recv).transpose() else {
                    break;
                };
                if tx
                    .send(Pair {
                        revision,
                        selected,
                        legacy,
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        Self { requests, frames }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::maps::{Camera, Frame, Model, discover};
    use std::{path::Path, time::Duration};

    #[test]
    fn compare_keeps_legacy_fixed_through_display_changes() -> Result<(), String> {
        let Some(root) = std::env::var_os("BOF3_MAP_TEST_ROOT") else {
            return Ok(());
        };
        let area = discover(Path::new(&root))
            .into_iter()
            .find(|a| a.name == "area014")
            .ok_or("missing area014")?;
        let source = area.paths[0].clone().ok_or("missing Legacy")?;
        let target = area.paths[3].clone().ok_or("missing Relief")?;
        let queue = Queue::spawn();
        let render = |id, camera| {
            let req = Request {
                id,
                revision: 1,
                local: false,
                path: target.clone(),
                camera,
                size: Vec2::new(360., 240.),
            };
            queue.requests.send((req, Some(source.clone()))).unwrap();
            let pair = queue.frames.recv_timeout(Duration::from_secs(10)).unwrap();
            assert_eq!(id, pair.selected.id);
            pair
        };
        let mut camera = Camera::default();
        let first = render(1, camera);
        let model = Model::load(&source, false)?;
        let original = |cam: Camera| Frame::render(&model, &cam.presentation(true), 360, 240);
        assert_eq!(first.legacy.unwrap().result?.0, original(camera));
        camera.wire = true;
        camera.sun = 265.;
        camera.linear = false;
        let effect = render(2, camera);
        assert!(effect.legacy.is_none());
        assert_ne!(effect.selected.result?.0, first.selected.result?.0);
        camera.pan.x = 0.1;
        camera.zoom = 1.5;
        let moved = render(3, camera);
        assert_eq!(moved.legacy.unwrap().result?.0, original(camera));
        Ok(())
    }
}
