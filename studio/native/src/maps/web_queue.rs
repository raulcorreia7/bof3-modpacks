//! Only keep the latest orbit request while asynchronous GLB downloads run.
//! The CPU rasterizer is shared with desktop. No threads or blocking waits.
use super::{Pair, Pose, Request};
use crate::{
    maps::{Model, jobs},
    web,
};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, mpsc::TryRecvError},
};

struct Slot {
    path: PathBuf,
    job: Option<web::Job<Vec<u8>>>,
    model: Option<Result<Arc<Model>, String>>,
}

impl Slot {
    fn request(slot: &mut Option<Self>, path: &Path) {
        if slot.as_ref().is_some_and(|s| s.path == path) {
            return;
        }
        *slot = Some(Self {
            path: path.to_owned(),
            job: Some(web::fetch(path)),
            model: None,
        });
    }

    fn ready(&mut self) -> bool {
        if self.model.is_some() {
            return true;
        }
        if let Some(result) = self.job.as_mut().and_then(web::Job::take) {
            self.job = None;
            self.model = Some(result.and_then(|bytes| {
                Model::decode(&bytes).map(Arc::new).ok_or_else(|| {
                    format!(
                        "Expected a self-contained glTF 2.0 triangle mesh · {}",
                        self.path.display()
                    )
                })
            }));
        }
        // Give the browser a frame between decoding and rasterization.
        false
    }
}

#[derive(Default)]
pub(in super::super) struct Queue {
    selected: Option<Slot>,
    reference: Option<Slot>,
    pose: Option<Pose>,
    pending: Option<Request>,
}

impl Queue {
    pub fn imported(&mut self, path: PathBuf, model: Model) {
        self.selected = Some(Slot {
            path,
            job: None,
            model: Some(Ok(Arc::new(model))),
        });
    }

    pub fn spawn() -> Self {
        Self::default()
    }

    pub fn submit(&mut self, request: Request, reference: Option<PathBuf>) -> bool {
        Slot::request(&mut self.selected, &request.path);
        if let Some(path) = reference {
            Slot::request(&mut self.reference, &path);
        } else {
            self.reference = None;
            self.pose = None;
        }
        self.pending = Some(request);
        true
    }

    pub fn receive(&mut self) -> Result<Pair, TryRecvError> {
        if self.pending.is_none()
            || !self.selected.as_mut().is_some_and(Slot::ready)
            || self.reference.as_mut().is_some_and(|slot| !slot.ready())
        {
            return Err(TryRecvError::Empty);
        }
        let task = self.pending.take().unwrap();
        let pose = Pose::from(&task);
        let legacy = self
            .reference
            .as_ref()
            .filter(|_| self.pose.as_ref() != Some(&pose))
            .map(|source| {
                self.pose = Some(pose);
                let locked = Request {
                    path: source.path.clone(),
                    camera: task.camera.presentation(true),
                    ..task
                };
                jobs::render(locked, source.model.as_ref().unwrap())
            });
        let revision = task.revision;
        let selected = jobs::render(
            task,
            self.selected.as_ref().unwrap().model.as_ref().unwrap(),
        );
        Ok(Pair {
            revision,
            selected,
            legacy,
        })
    }
}
