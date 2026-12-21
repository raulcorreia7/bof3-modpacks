use super::{Maps, VARIANTS, WEB};
use crate::{Studio, ui};
use glam::Vec2;
use rune::{El, Phase, PointerButton, col, row};
use std::time::Duration;

impl Maps {
    fn stage(&self, reference: bool, narrow: bool) -> El {
        let pane = if reference {
            &self.legacy
        } else {
            &self.selected
        };
        // The web raster already fills this rectangle, including the sky.
        let backdrop = if WEB && pane.pixels.is_some() {
            col().clip_soft(0.)
        } else {
            ui::panel().clip_rounded(8.)
        };
        let mut stage = backdrop
            .key(if reference {
                "maps.legacy"
            } else {
                "maps.stage"
            })
            .grow(1.)
            .min_h(0.)
            .w_full()
            .cursor(if self.picking {
                rune::Cursor::Crosshair
            } else {
                rune::Cursor::Grab
            })
            .on_layout_tx(move |s: &mut Studio, [_, _, w, h], tx| {
                if reference {
                    return;
                }
                let m = &mut s.maps;
                let size = Vec2::new(w, h);
                if m.viewport != size || m.dpi != tx.scale() {
                    m.viewport = size;
                    m.dpi = tx.scale();
                    m.render(true);
                    tx.wake_after(Duration::from_millis(16));
                }
            })
            .pointer_buttons([PointerButton::Secondary, PointerButton::Middle])
            .on_drag(|s: &mut Studio, d, tx| {
                if s.maps.picking && tx.button() == PointerButton::Primary {
                    if matches!(d.phase, Phase::Up) && !d.cancelled() {
                        Self::pick(s, Vec2::new(d.x, d.y));
                    }
                    return;
                }
                let m = &mut s.maps;
                match d.phase {
                    Phase::Down => {
                        tx.instant();
                        m.start = m.camera;
                    }
                    Phase::Move | Phase::Up => {
                        m.camera = m.start;
                        if !d.cancelled() {
                            if tx.button() == PointerButton::Primary && !m.panning {
                                m.camera.yaw -= d.dx * 0.008;
                                m.camera.pitch = (m.camera.pitch + d.dy * 0.008).clamp(-1.57, 1.57);
                            } else {
                                m.camera.pan += Vec2::new(d.dx, d.dy) / m.viewport.max(Vec2::ONE);
                            }
                        }
                        let moving = matches!(d.phase, Phase::Move);
                        if moving && m.refine.is_some() {
                            tx.live_only();
                        }
                        m.render(moving);
                        tx.wake_after(Duration::ZERO);
                    }
                }
            })
            .on_wheel(|s: &mut Studio, ev, tx| {
                tx.instant();
                let steps = ev.ticks.unwrap_or(ev.dy / 40.);
                s.maps
                    .zoom(Vec2::new(ev.x, ev.y), 1.2f32.powf(steps.clamp(-8., 8.)));
                true
            })
            .on_magnify(|s: &mut Studio, ev, tx| {
                tx.instant();
                s.maps.zoom(Vec2::new(ev.x, ev.y), 1. + ev.delta);
                true
            });
        if let Some(pixels) = &pane.pixels {
            let [w, h] = (self.viewport * self.dpi).round().as_uvec2().to_array();
            let image = if WEB && pixels.size() == (w, h) {
                // In a split layout the two panes can differ by one device pixel.
                // An explicit extent prevents Fit from re-scaling one of them.

                rune::el()
                    .absolute(0., 0.)
                    .size(w as f32 / self.dpi, h as f32 / self.dpi)
                    .image_filter(rune::ImageFilter::Nearest)
                    .pixels(pixels)
            } else {
                ui::picture(pixels).grow(1.).min_h(0.).w_full()
            };
            stage = stage.child(image);
        } else {
            let text = if self.busy {
                "Rendering map…"
            } else if self.path().is_none() {
                "Open a GLB or self-contained glTF model."
            } else {
                &pane.details
            };
            stage = stage
                .items_center()
                .justify_center()
                .child(ui::txt(text, 14., ui::MUTED));
        }
        if !self.comparing {
            return stage;
        }
        let title = if narrow && reference {
            "A   Legacy 1× · Nearest".to_owned()
        } else if narrow {
            format!("B   {}", VARIANTS[self.variant])
        } else if reference {
            "A   Legacy 1×   ·   Original colors   ·   Nearest".to_owned()
        } else {
            format!("B   {}   ·   Preview effects", VARIANTS[self.variant])
        };
        col()
            .w(0.)
            .grow(1.)
            .min_w(0.)
            .h_full()
            .gap(5.)
            .child(ui::txt(title, 13., if reference { ui::ACCENT } else { ui::GOLD }).truncate())
            .child(stage)
    }

    pub(super) fn viewport(&self, narrow: bool) -> El {
        if self.comparing {
            row()
                .grow(1.)
                .min_h(0.)
                .w_full()
                .gap(10.)
                .child(self.stage(true, narrow))
                .child(self.stage(false, narrow))
        } else {
            self.stage(false, narrow)
        }
    }
}
