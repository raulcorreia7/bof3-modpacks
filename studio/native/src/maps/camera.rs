use super::{Frame, Maps};
use crate::{Studio, Tab, textures::Textures};
use glam::Vec2;

impl Maps {
    pub(super) fn fit(&mut self) {
        self.camera.pan = Vec2::ZERO;
        self.camera.zoom = 1.;
    }

    pub(super) fn zoom(&mut self, point: Vec2, factor: f32) {
        let anchor = point / self.viewport.max(Vec2::ONE) - Vec2::splat(0.5);
        let before = self.camera.zoom;
        self.camera.zoom = (before * factor).clamp(0.25, 32.);
        self.camera.pan = anchor + (self.camera.pan - anchor) * (self.camera.zoom / before);
        self.render(true);
    }

    pub(super) fn locked(&self) -> bool {
        self.local.is_none() && self.variant == 0 && !self.adjust_legacy
    }

    pub(super) fn pick(s: &mut Studio, point: Vec2) {
        let maps = &mut s.maps;
        let pane = if maps.comparing {
            &maps.legacy
        } else {
            &maps.selected
        };
        let Some(scene) = &pane.scene else {
            s.error("Wait for the Legacy frame to finish loading.");
            return;
        };
        let at = point / maps.viewport.max(Vec2::ONE);
        let Some(key) = Frame::pick(&scene.model, &scene.camera, scene.size, at) else {
            s.error("Pick a visible terrain texture.");
            return;
        };
        let edition = s.play.edition_for_key(&key);
        if Textures::open_key(s, &key, edition) {
            s.maps.picking = false;
            s.switch(Tab::Textures);
            s.notice("Texture edits affect every map using this draw.");
        } else {
            s.error("Draw unavailable. Try another tile or use Area set.");
        }
    }
}
