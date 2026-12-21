use super::{Access, Canvas, Frame, Mode, motion::Direction};
use crate::ui;
use rune::{El, col, el, row};

impl Canvas {
    fn modes(&self, key: &str, width: f32, access: Access) -> El {
        let options = if width >= 735. {
            ["Before", "Wipe", "Side by side", "After"]
        } else if width >= 580. {
            ["Before", "Wipe", "Pair", "After"]
        } else {
            ["A", "Wipe", "Pair", "B"]
        };
        let modes = [Mode::Before, Mode::Wipe, Mode::Pair, Mode::After];
        ui::segments(
            format!("{key}.comparison"),
            "Comparison",
            &options,
            modes
                .iter()
                .position(|&mode| mode == self.mode)
                .unwrap_or(1),
            move |s, i| {
                let c = access(s);
                c.motion.stop();
                c.mode = modes[i];
                c.pan = false;
                c.action = None;
            },
        )
    }

    fn animate_button(&self, key: &str, access: Access) -> El {
        let running = self.motion.running();
        ui::button(
            format!("{key}.animate"),
            if running { "Pause" } else { "Animate" },
            running,
            move |s| Self::animate(s, access),
        )
        .help("Sweep just past each visible image edge. Click or drag to take control.")
    }

    fn motion_controls(&self, key: &str, access: Access) -> El {
        let bounce = self.motion.direction == Direction::Bounce;
        row()
            .gap(4.)
            .items_center()
            .child(ui::segments(
                format!("{key}.motion"),
                "Wipe direction",
                &["Bounce", "Loop"],
                usize::from(!bounce),
                move |s, i| {
                    let motion = &mut access(s).motion;
                    if (motion.direction == Direction::Bounce) != (i == 0) {
                        motion.toggle_direction();
                    }
                },
            ))
            .child(
                ui::button(
                    format!("{key}.speed"),
                    self.motion.speed.label(),
                    false,
                    move |s| access(s).motion.cycle_speed(),
                )
                .w(50.)
                .help("Cycle between ½×, 1× and 2× speed"),
            )
    }

    fn zoom_controls(&self, key: &str, f: Frame, source: (u32, u32), access: Access) -> El {
        let actual = if self.mode == Mode::Before {
            source.0.max(1) as f32 / f.image.x
        } else {
            1.
        };
        let zoom = |label: &'static str, factor: f32| {
            ui::button(format!("{key}.{label}"), label, false, move |s| {
                access(s).zoom_at(f.image, f.pane * 0.5, factor);
            })
        };
        let mut bar = row().gap(4.).items_center().child(
            ui::button(format!("{key}.pan"), "Pan", self.pan, move |s| {
                let c = access(s);
                c.pan = !c.pan;
                c.action = None;
            })
            .help("Enable dragging the image and zooming with the wheel or touchpad"),
        );
        if f.size.x >= 665. || f.size.x < 530. {
            bar = bar.child(zoom("−", 0.8).label("Zoom out"));
            if f.size.x >= 723. || f.size.x < 530. {
                bar = bar.child(ui::txt(
                    format!("{:.0}%", f.scale * self.dpi * 100. / actual),
                    12.,
                    ui::MUTED,
                ));
            }
            bar = bar.child(zoom("+", 1.25).label("Zoom in"));
        }
        bar.child(ui::button(
            format!("{key}.fit"),
            "Fit",
            self.zoom.is_none() && self.offset == glam::Vec2::ZERO,
            move |s| access(s).fit(),
        ))
        .child(ui::button(
            format!("{key}.actual"),
            "1:1",
            self.zoom == Some(actual),
            move |s| {
                let c = access(s);
                c.fit();
                c.zoom = Some(actual);
            },
        ))
    }

    pub(super) fn controls(&self, key: &str, f: Frame, source: (u32, u32), access: Access) -> El {
        let mut bar = row()
            .w_full()
            .h(32.)
            .items_center()
            .gap(5.)
            .child(self.modes(key, f.size.x, access));
        if self.mode == Mode::Wipe {
            bar = bar.child(self.animate_button(key, access));
        }
        let tools = if self.motion.running() {
            self.motion_controls(key, access)
        } else {
            self.zoom_controls(key, f, source, access)
        };
        if f.size.x < 530. {
            return col()
                .w_full()
                .gap(3.)
                .child(bar.justify_center())
                .child(row().w_full().h(32.).center().child(tools));
        }
        if f.size.x >= 855. {
            let (w, h) = source;
            let dimensions = format!("{w}×{h}  →  {:.0}×{:.0}", f.image.x, f.image.y);
            bar = bar
                .child(el().grow(1.))
                .child(ui::txt(dimensions, 12., ui::MUTED));
        }
        bar.child(el().grow(1.)).child(tools)
    }
}
