use super::{Camera, Maps, VARIANTS};
use crate::{Tab, ui};
use rune::{El, col};
use std::path::Path;

impl Maps {
    pub fn view(&self, width: f32, height: f32) -> El {
        let compact = width < 1040.;
        let narrow = width < 780.;
        let pad = if narrow { 6. } else { 10. };
        let gap = if narrow { 4. } else { 8. };
        let mut content = col()
            .grow(1.)
            .min_h(0.)
            .min_w(0.)
            .h_full()
            .gap(if height < 530. { 3. } else { 6. });
        let mut header = ui::toolbar().gap(gap);
        if let Some(area) = self.areas.get(self.area) {
            header = header
                .child(ui::button("maps.prev", "←", false, |s| s.maps.step(-1)).px(pad))
                .child(
                    ui::select_lazy(
                        "maps.area",
                        if self.local.is_some() {
                            "Library"
                        } else {
                            &area.name
                        },
                        |s| {
                            s.maps
                                .areas
                                .iter()
                                .enumerate()
                                .map(|(i, a)| (i.to_string(), a.name.clone()))
                                .collect()
                        },
                        |s, value| {
                            if let Ok(i) = value.parse() {
                                s.maps.select(i, s.maps.variant);
                            }
                        },
                    )
                    .w(if narrow { 112. } else { 133. }),
                )
                .child(ui::button("maps.next", "→", false, |s| s.maps.step(1)).px(pad));
            let versions = VARIANTS
                .iter()
                .enumerate()
                .filter(|(i, _)| area.paths[*i].is_some());
            if compact {
                let options = versions
                    .map(|(i, name)| (i.to_string(), name.to_string()))
                    .collect();
                let caption = if self.local.is_some() {
                    "Local model"
                } else {
                    VARIANTS[self.variant]
                };
                header = header.child(
                    ui::select("maps.variant", caption, options, |s, value| {
                        if let Ok(index) = value.parse() {
                            s.maps.select(s.maps.area, index);
                        }
                    })
                    .w(if narrow { 118. } else { 132. }),
                );
            } else {
                for (i, label) in versions {
                    header = header.child(ui::button(
                        format!("maps.version.{i}"),
                        *label,
                        self.variant == i && self.local.is_none(),
                        move |s| s.maps.select(s.maps.area, i),
                    ));
                }
            }
        }
        if self.comparison_variant().is_some() {
            header = header.child(
                ui::button(
                    "maps.compare",
                    if narrow { "A/B" } else { "Compare" },
                    self.comparing,
                    |s| s.maps.toggle_compare(),
                )
                .px(pad)
                .help("Compare with Legacy using the same camera"),
            );
        }
        if narrow {
            content = content.child(header);
            header = ui::toolbar();
        }
        if !narrow || self.files || self.areas.is_empty() {
            header = header.child(rune::spacer()).child(ui::button(
                "maps.open",
                "Open model",
                self.local.is_some(),
                |s| {
                    #[cfg(target_arch = "wasm32")]
                    {
                        s.maps.pick_model();
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some(file) = rfd::FileDialog::new()
                        .add_filter("Studio model", &["glb", "gltf", "blend"])
                        .pick_file()
                    {
                        s.maps.open_model(&s.project, file);
                    }
                },
            ));
            #[cfg(target_arch = "wasm32")]
            if self.path().is_some() {
                header = header.child(ui::button("maps.download", "Save model", false, |s| {
                    s.maps.download()
                }));
            }
            #[cfg(not(target_arch = "wasm32"))]
            if self.path().is_some() {
                header = header
                    .child(ui::button("maps.export", "Export scene", false, |s| {
                        s.maps.export(&s.project, false)
                    }))
                    .child(ui::primary("maps.blender", "Blender", |s| {
                        s.maps.export(&s.project, true)
                    }));
            }
            content = content.child(header);
        }
        let camera = self.camera.presentation(self.locked());
        let mut tools = ui::toolbar()
            .gap(gap)
            .child(
                ui::button("maps.pan", "Pan", self.panning, |s| {
                    s.maps.picking = false;
                    s.maps.panning ^= true;
                })
                .px(pad),
            )
            .child(
                ui::button(
                    "maps.iso",
                    if narrow { "Iso" } else { "Isometric" },
                    false,
                    |s| {
                        let m = &mut s.maps;
                        m.camera.yaw = std::f32::consts::FRAC_PI_4;
                        m.camera.pitch = (1.0_f32 / 3.).sqrt().asin();
                        m.fit();
                        m.render(false);
                    },
                )
                .px(pad),
            )
            .child(
                ui::button("maps.top", "Top", false, |s| {
                    let m = &mut s.maps;
                    m.camera.yaw = 0.;
                    m.camera.pitch = std::f32::consts::FRAC_PI_2;
                    m.fit();
                    m.render(false);
                })
                .px(pad),
            )
            .child(
                ui::button(
                    "maps.fit",
                    if narrow { "Fit" } else { "Fit view" },
                    false,
                    |s| {
                        s.maps.fit();
                        s.maps.render(false);
                    },
                )
                .px(pad),
            )
            .child(
                ui::button("maps.zoom_out", "−", false, |s| {
                    s.maps.zoom(s.maps.viewport * 0.5, 0.8);
                })
                .w(32.),
            )
            .child(ui::txt(format!("{:.0}%", camera.zoom * 100.), 12., ui::GOLD).w(40.))
            .child(
                ui::button("maps.zoom_in", "+", false, |s| {
                    s.maps.zoom(s.maps.viewport * 0.5, 1.25);
                })
                .w(32.),
            )
            .child(rune::spacer());
        if narrow && !self.areas.is_empty() {
            tools = tools.child(
                ui::button("maps.files", "Files", self.files, |s| s.maps.files ^= true).px(pad),
            );
        }
        if narrow || (compact && !self.locked()) {
            content = content.child(tools);
            tools = ui::toolbar().gap(gap);
        }
        if self.local.is_none() && self.variant == 0 {
            if self.locked() {
                tools = tools.child(ui::txt("Original colors · Nearest", 12., ui::MUTED));
            }
            tools = tools.child(ui::button(
                "maps.adjust",
                if narrow { "Adjust" } else { "Apply to Legacy" },
                self.adjust_legacy,
                |s| {
                    s.maps.adjust_legacy ^= true;
                    s.maps.render(false);
                },
            ));
        }
        if !self.locked() {
            if self.comparing {
                tools = tools.child(ui::txt(if narrow { "B" } else { "B only" }, 12., ui::GOLD));
            }
            tools = tools
                .child(
                    ui::button(
                        "maps.wire",
                        if narrow { "Wire" } else { "Wireframe" },
                        camera.wire,
                        |s| {
                            s.maps.camera.wire ^= true;
                            s.maps.render(false);
                        },
                    )
                    .px(pad),
                )
                .child(
                    ui::button(
                        "maps.filter",
                        if camera.linear { "Bilinear" } else { "Nearest" },
                        camera.linear,
                        |s| {
                            s.maps.camera.linear ^= true;
                            s.maps.render(false);
                        },
                    )
                    .px(pad),
                )
                .child(
                    ui::button(
                        "maps.light",
                        if narrow { "Light" } else { "PBR light" },
                        camera.light,
                        |s| {
                            s.maps.camera.light ^= true;
                            s.maps.render(false);
                        },
                    )
                    .px(pad),
                )
                .child(ui::txt("Sun", 12., ui::MUTED))
                .child(
                    ui::slider("maps.sun", camera.sun, 0., 360., |s, val| {
                        s.maps.camera.light = true;
                        s.maps.camera.sun = val;
                        s.maps.render(!s.maps.comparing);
                    })
                    .w(if narrow {
                        (width - 300.).clamp(44., 118.)
                    } else {
                        118.
                    }),
                )
                .child(
                    ui::button(
                        "maps.reset_effects",
                        if narrow { "Reset" } else { "Reset effects" },
                        false,
                        |s| {
                            let camera = s.maps.camera;
                            s.maps.camera = Camera {
                                pan: camera.pan,
                                zoom: camera.zoom,
                                yaw: camera.yaw,
                                pitch: camera.pitch,
                                ..Camera::default()
                            };
                            s.maps.render(false);
                        },
                    )
                    .px(pad),
                );
        }
        let name = self
            .path()
            .and_then(Path::file_name)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut meta = ui::toolbar().gap(gap);
        if !narrow || self.local.is_some() {
            meta = meta.child(
                ui::txt(&name, 13., ui::ACCENT)
                    .help(name)
                    .min_w(0.)
                    .truncate(),
            );
        }
        if !compact && self.selected.pixels.is_some() {
            meta = meta.child(ui::txt(&self.selected.details, 12., ui::MUTED));
        }
        meta = meta.child(rune::spacer());
        if self.local.is_none()
            && let Some(area) = self.areas.get(self.area)
        {
            let set = format!("area:{}", &area.name[4..]);
            meta = meta.child(ui::button("maps.set", "Area set", false, move |s| match s
                .play
                .open_asset(&set)
            {
                Ok(()) => s.switch(Tab::Play),
                Err(message) => s.error(message),
            }));
            if area.paths[0].is_some() {
                meta = meta.child(ui::button(
                    "maps.pick",
                    if self.picking {
                        "Cancel pick"
                    } else {
                        "Pick texture"
                    },
                    self.picking,
                    |s| {
                        let m = &mut s.maps;
                        if m.variant != 0 && !m.comparing {
                            m.toggle_compare();
                        }
                        m.picking ^= true;
                    },
                ));
            }
        }
        let hint = if narrow {
            if self.refine.is_some() {
                "Adaptive preview"
            } else if self.picking {
                "Pick a tile"
            } else if self.panning {
                "Drag to pan"
            } else {
                "Drag to orbit"
            }
        } else if self.refine.is_some() {
            "Adaptive preview · Full detail when still"
        } else if self.picking {
            "Pick a tile to paint its game texture"
        } else if self.panning {
            "Drag to pan · Scroll to zoom"
        } else {
            "Orbit · Right drag to pan · Scroll to zoom"
        };
        meta = meta.child(ui::txt(hint, 12., ui::MUTED).truncate());
        content = content
            .child(tools)
            .child(self.viewport(narrow))
            .child(meta);
        if !self.message.is_empty() {
            let status = ui::toolbar().child(
                ui::txt(&self.message, 13., ui::GOLD)
                    .min_w(0.)
                    .truncate()
                    .help(self.message.clone()),
            );
            #[cfg(not(target_arch = "wasm32"))]
            let mut status = status;
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(folder) = self.output.clone() {
                let preview = folder.join("scene.glb");
                status = status
                    .child(ui::button(
                        "maps.preview",
                        "Preview export",
                        false,
                        move |s| {
                            s.maps.local = Some(preview.clone());
                            s.maps.reload(false);
                        },
                    ))
                    .child(ui::button("maps.output", "Open folder", false, move |s| {
                        s.open(&folder)
                    }));
            }
            content = content.child(status);
        }
        content
    }
}
