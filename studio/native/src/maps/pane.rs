use super::jobs;
use rune::Pixels;

#[derive(Default)]
pub(super) struct Pane {
    pub(super) scene: Option<jobs::Scene>,
    pub(super) pixels: Option<Pixels>,
    pub(super) details: String,
    moving: bool,
    #[cfg(target_arch = "wasm32")]
    spare: Vec<u8>,
}

impl Pane {
    /// A still frame can be pinned in Compare. Only motion frames share a mutable Rune image.
    pub(super) fn show(&mut self, size: [u32; 2], data: Vec<u8>, moving: bool) -> bool {
        let [w, h] = size;
        if moving
            && self.moving
            && let Some(handle) = &self.pixels
            && handle.size() == (w, h)
        {
            #[cfg(target_arch = "wasm32")]
            {
                self.spare = handle.replace(w, h, data);
            }
            #[cfg(not(target_arch = "wasm32"))]
            handle.set(w, h, data);
            return false;
        }
        self.moving = moving;
        self.pixels = Some(Pixels::from_rgba(w, h, data));
        true
    }

    pub(super) fn present(
        &mut self,
        frame: jobs::Response,
        moving: bool,
        _display: [u32; 2],
    ) -> bool {
        match frame.result {
            Ok((pixels, stats, scene)) => {
                self.scene = Some(scene);
                let changed = self.details != stats;
                self.details = stats;
                #[cfg(target_arch = "wasm32")]
                let (size, data) = crate::canvas::raster::opaque_frame(
                    pixels,
                    _display,
                    std::mem::take(&mut self.spare),
                );
                #[cfg(not(target_arch = "wasm32"))]
                let (size, data) = ([pixels.width(), pixels.height()], pixels.into_raw());
                self.show(size, data, moving) || changed
            }
            Err(message) => {
                *self = Self {
                    details: message,
                    ..Default::default()
                };
                true
            }
        }
    }
}
