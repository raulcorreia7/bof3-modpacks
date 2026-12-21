//! Group pointer drags and partial numeric edits into single undo steps.
use super::{
    Composer, Layer, Scene, Sequence,
    model::{self, PARAMETERS, round},
};
use rune::{Drag, Key, KeyEvent, Phase};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Field {
    Number(usize),
    Duration,
    Color,
}

impl Composer {
    fn remember(&mut self, scene: Scene) {
        if self.scene == scene {
            return;
        }
        self.undo.push_back(scene);
        if self.undo.len() > 75 {
            self.undo.pop_front();
        }
        self.redo.clear();
    }
    fn changed(&mut self) {
        self.pause();
        self.runtime.invalidate();
        self.refresh = true;
        self.notice("");
    }
    pub(super) fn commit(&mut self) {
        self.draft = None;
        if let Some(scene) = self.gesture.take() {
            self.remember(scene);
        }
    }
    pub(super) fn replace(&mut self, scene: Scene) {
        self.commit();
        let old = std::mem::replace(&mut self.scene, scene);
        self.remember(old);
        self.changed();
    }
    pub(super) fn edit(&mut self, f: impl FnOnce(&mut Scene)) {
        let mut scene = self.scene.clone();
        f(&mut scene);
        self.replace(scene);
    }
    pub(super) fn layer(&mut self, f: impl FnOnce(&mut Layer)) {
        self.edit(|s| {
            if let Some(l) = s.layers.get_mut(s.selected as usize) {
                f(l);
            }
        });
    }
    pub(super) fn history(&mut self, redo: bool) {
        self.commit();
        let previous = if redo {
            self.redo.pop()
        } else {
            self.undo.pop_back()
        };
        if let Some(previous) = previous {
            let scene = std::mem::replace(&mut self.scene, previous);
            if redo {
                self.undo.push_back(scene);
            } else {
                self.redo.push(scene);
            }
            self.changed();
        }
    }
    pub(super) fn select_layer(&mut self, index: usize) {
        if index >= self.scene.layers.len() {
            return;
        }
        self.commit();
        self.scene.selected = index as i32;
        self.inspector = true;
    }
    pub(super) fn reorder(&mut self, delta: i32) {
        let Some(next) = self.scene.selected.checked_add(delta) else {
            return;
        };
        if self.scene.current().is_none() || next < 0 || next as usize >= self.scene.layers.len() {
            return;
        }
        self.edit(|s| {
            s.layers.swap(s.selected as usize, next as usize);
            s.selected = next;
        });
    }
    pub(super) fn duplicate(&mut self) {
        self.edit(|s| {
            if let Some(layer) = s.current().cloned() {
                s.selected += 1;
                s.layers.insert(s.selected as usize, layer);
            }
        });
    }
    pub(super) fn remove(&mut self) {
        if self.scene.current().is_none() {
            return;
        }
        self.edit(|s| {
            s.layers.remove(s.selected as usize);
            s.selected = s.selected.min(s.layers.len() as i32 - 1);
        });
    }
    pub(super) fn reset(&mut self) {
        if let Some(layer) = self.scene.current() {
            let default = self.default_layer(&layer.asset);
            self.layer(|l| *l = default);
        }
    }
    pub(super) fn fit(&mut self, duration: f64) {
        self.edit(|s| {
            let Some(l) = s.layers.get_mut(s.selected as usize) else {
                return;
            };
            l.length = 0.;
            let duration = l.start + (duration - l.offset).max(0.) / l.rate;
            s.resize(duration);
        });
    }
    pub(super) fn clip(&mut self, clip: i32) {
        let Some(layer) = self.scene.current() else {
            return;
        };
        let Some(sheet) = self.runtime.sheets.get(&layer.asset) else {
            return;
        };
        let fit = self.scene.layers.len() == 1
            && layer.start == 0.
            && layer.rate == 1.
            && round(Sequence::new(sheet, layer.clip).duration) == self.scene.duration;
        let duration = Sequence::new(sheet, clip).duration;
        self.edit(|s| {
            if fit {
                s.resize(duration);
            }
            let l = &mut s.layers[s.selected as usize];
            l.clip = clip;
            l.offset = 0.;
            s.time = l.start.min(s.duration);
        });
    }
    pub(super) fn frame(&mut self, index: usize) {
        let Some(layer) = self.scene.current() else {
            return;
        };
        let Some(sheet) = self.runtime.sheets.get(&layer.asset) else {
            return;
        };
        let seq = Sequence::new(sheet, layer.clip);
        self.edit(|scene| scene.select_frame(&seq, index));
    }
    pub(super) fn input(&mut self, field: Field, value: String) {
        if !self.draft.as_ref().is_some_and(|(key, _)| *key == field) {
            self.commit();
            self.gesture = Some(self.scene.clone());
        }
        let number = value.parse::<f64>().ok().filter(|v| v.is_finite());
        self.draft = Some((field, value.clone()));
        match (field, number) {
            (Field::Color, _) if model::rgb(&value).is_some() => self.scene.color = value,
            (Field::Duration, Some(n)) => self.scene.resize(n),
            (Field::Number(id), Some(n)) => {
                let Some(l) = self.scene.layers.get_mut(self.scene.selected as usize) else {
                    return;
                };
                let p = &PARAMETERS[id];
                (p.write)(l, n.clamp(p.min, p.max));
            }
            _ => return,
        }
        self.changed();
    }

    pub(super) fn drag(&mut self, d: &Drag, track: Option<usize>) {
        if matches!(d.phase, Phase::Down) {
            if let Some(i) = track {
                self.select_layer(i);
            }
            let Some(l) = self.scene.current() else {
                return;
            };
            if track.is_none() && (self.library.assets[&l.asset].audio() || l.hidden) {
                return;
            }
            self.commit();
            self.gesture = Some(self.scene.clone());
        }
        let Some(before) = self.gesture.as_ref() else {
            return;
        };
        if d.cancelled() {
            self.scene = before.clone();
            self.gesture = None;
            self.changed();
            return;
        }
        let Some(start) = before.current() else {
            return;
        };
        let Some(l) = self.scene.layers.get_mut(self.scene.selected as usize) else {
            return;
        };
        if track.is_some() {
            let delta = f64::from(d.dx / d.w.max(1.)) * before.duration;
            l.start = round((start.start + delta).clamp(0., (before.duration - 0.01).min(3599.)));
        } else {
            let [w, h] = before.size();
            let scale = (d.w / w as f32).min(d.h / h as f32).max(0.001);
            l.x = (start.x + f64::from(d.dx / scale))
                .round()
                .clamp(-10000., 10000.);
            l.y = (start.y + f64::from(d.dy / scale))
                .round()
                .clamp(-10000., 10000.);
        }
        if before.changed(&self.scene) || matches!(d.phase, Phase::Up) {
            self.changed();
        }
        if matches!(d.phase, Phase::Up) {
            self.commit();
        }
    }

    pub(super) fn nudge(&mut self, event: &KeyEvent) -> bool {
        let Some(l) = self.scene.current() else {
            return false;
        };
        if l.hidden || self.library.assets[&l.asset].audio() {
            return false;
        }
        let delta = if event.mods.shift { 10. } else { 1. };
        let (x, y) = match event.key {
            Key::Left => (-delta, 0.),
            Key::Right => (delta, 0.),
            Key::Up => (0., -delta),
            Key::Down => (0., delta),
            _ => return false,
        };
        self.layer(|l| {
            l.x = (l.x + x).clamp(-10000., 10000.);
            l.y = (l.y + y).clamp(-10000., 10000.);
        });
        true
    }
}
