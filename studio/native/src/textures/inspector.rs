//! Original swatches select areas of the artwork, even after color correction.
use super::{Channel, Document, Textures, Tool};
use crate::{Studio, ui::*};
use rune::{Color, El, col, row};
use std::collections::BTreeMap;

pub(super) fn palette(image: &image::RgbaImage) -> Vec<[u8; 3]> {
    let mut counts = BTreeMap::new();
    for pixel in image.pixels() {
        let [r, g, b, a] = pixel.0;
        if a != 0 {
            *counts.entry([r, g, b]).or_insert(0_u32) += 1;
        }
    }
    let mut colors: Vec<_> = counts.into_iter().collect();
    colors.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    colors.into_iter().map(|(color, _)| color).collect()
}

fn rgb([r, g, b]: [u8; 3]) -> u32 {
    u32::from_be_bytes([0, r, g, b])
}

fn control(
    name: &str,
    value: f32,
    min: f32,
    max: f32,
    callback: impl Fn(&mut Studio, f32) + 'static,
) -> El {
    row()
        .w_full()
        .h(25.)
        .gap(6.)
        .items_center()
        .child(txt(name, 12., MUTED).w(68.))
        .child(
            slider(format!("textures.{name}"), value, min, max, callback)
                .min_w(0.)
                .grow(1.),
        )
        .child(txt(format!("{value:.0}"), 12., TEXT).w(28.))
}

impl Textures {
    fn colors(&self) -> El {
        let mut tools = col().gap(4.).w_full();
        for (i, name) in ["Light", "Contrast", "Saturation", "Sharpen"]
            .into_iter()
            .enumerate()
        {
            let (min, max) = if i == 3 { (0., 150.) } else { (-100., 100.) };
            tools = tools.child(control(
                name,
                self.adjusting[i] as f32,
                min,
                max,
                move |s, v| {
                    s.textures.adjusting[i] = v.round() as i32;
                    s.textures.refresh();
                },
            ));
        }
        let source = self.selected;
        let mut chips = row().gap(3.);
        for (i, &color) in self.swatches.iter().take(10).enumerate() {
            chips = chips.child(
                col()
                    .w(18.)
                    .h(22.)
                    .radius(4.)
                    .fill(Color::srgb(rgb(color)))
                    .border(
                        if source == Some(color) { 2. } else { 1. },
                        Color::srgb(if source == Some(color) {
                            ACCENT
                        } else {
                            BORDER
                        }),
                    )
                    .key(format!("textures.swatch{i}"))
                    .role("button")
                    .label(format!("#{:06X}", rgb(color)))
                    .on_press(move |s: &mut Studio| {
                        s.textures.selected = Some(color);
                        s.textures.color = color;
                    }),
            );
        }
        let caption = source.map_or_else(|| "Source color".into(), |c| format!("#{:06X}", rgb(c)));
        // A searchable list keeps less frequent native palette entries reachable.
        tools = tools.child(chips).child(
            row()
                .gap(5.)
                .items_center()
                .child(
                    select(
                        "textures.native",
                        caption,
                        self.swatches
                            .iter()
                            .enumerate()
                            .map(|(i, &c)| (i.to_string(), format!("#{:06X}", rgb(c))))
                            .collect(),
                        |s, id| {
                            if let Ok(index) = id.parse::<usize>()
                                && let Some(&c) = s.textures.swatches.get(index)
                            {
                                s.textures.selected = Some(c);
                                s.textures.color = c;
                            }
                        },
                    )
                    .w(122.),
                )
                .child(button("textures.recolor", "Replace", false, |s| {
                    if let Some(from) = s.textures.selected {
                        let to = s.textures.color;
                        s.textures.edit(|doc| doc.recolor(from, to));
                    } else {
                        s.notice("Pick a source color first");
                    }
                })),
        );
        tools = tools.child(
            row()
                .gap(8.)
                .items_center()
                .h(25.)
                .child(
                    col()
                        .w(25.)
                        .h(18.)
                        .radius(4.)
                        .fill(Color::srgb(rgb(self.color))),
                )
                .child(txt(format!("Paint   #{:06X}", rgb(self.color)), 12., TEXT)),
        );
        for (i, name) in ["Red", "Green", "Blue"].into_iter().enumerate() {
            tools = tools.child(control(
                name,
                f32::from(self.color[i]),
                0.,
                255.,
                move |s, v| s.textures.color[i] = v.round() as u8,
            ));
        }
        tools
    }

    fn masks(&self, doc: &Document) -> El {
        let glow = self.channel == Channel::Glow;
        let (source, hint) = if glow {
            let state = if doc.mask.is_some() {
                "Custom brightmap"
            } else if doc.authored_glow {
                "Edition brightmap"
            } else {
                "Palette preview"
            };
            (state, "White emits light. Black blocks palette glow.")
        } else {
            let state = if doc.coverage.is_some() {
                "Custom coverage"
            } else if doc.authored_coverage {
                "Edition coverage"
            } else {
                "Original silhouette"
            };
            (
                state,
                "128 and above is visible. Check Color for the result.",
            )
        };
        let mut tools = col()
            .gap(8.)
            .w_full()
            .child(txt(source, 13., GOLD))
            .child(txt(hint, 12., MUTED).w_full())
            .child(control(
                "Intensity",
                f32::from(self.power),
                0.,
                255.,
                |s, v| s.textures.power = v.round() as u8,
            ))
            .child(
                row()
                    .gap(6.)
                    .child(button("textures.black", "Black", self.power == 0, |s| {
                        s.textures.power = 0
                    }))
                    .child(button("textures.white", "White", self.power == 255, |s| {
                        s.textures.power = 255
                    })),
            );
        if glow && doc.mask.is_none() {
            tools = tools.child(button("textures.use_mask", "Use this mask", false, |s| {
                s.textures.edit(Document::use_mask)
            }));
        }
        tools
    }

    fn history(&mut self, redo: bool) {
        if self.adjusting != [0; 4] {
            self.adjusting = [0; 4];
        } else if let Some(doc) = &mut self.doc {
            doc.step(redo);
        }
        self.refresh();
    }

    pub(super) fn inspector(&self, doc: &Document) -> El {
        let mut layers = row().gap(4.);
        for (channel, name) in [
            (Channel::Color, "Color"),
            (Channel::Glow, "Glow"),
            (Channel::Coverage, "Coverage"),
        ] {
            layers = layers.child(button(
                format!("textures.layer.{name}"),
                name,
                self.channel == channel,
                move |s| {
                    let t = &mut s.textures;
                    t.commit();
                    t.channel = channel;
                    t.canvas.after();
                    t.refresh();
                },
            ));
        }
        let mut tools = row().gap(4.);
        for (tool, name) in [
            (Tool::Compare, "View"),
            (Tool::Paint, "Brush"),
            (Tool::Erase, "Erase"),
        ] {
            tools = tools.child(button(
                format!("textures.tool.{name}"),
                name,
                self.tool == tool,
                move |s| {
                    let t = &mut s.textures;
                    t.tool = tool;
                    if tool != Tool::Compare {
                        t.canvas.after();
                    }
                },
            ));
        }
        let (w, h) = if self.channel == Channel::Glow {
            doc.original.dimensions()
        } else {
            doc.image.dimensions()
        };
        panel()
            .h_full()
            .w(240.)
            .px(10.)
            .py(10.)
            .gap(9.)
            .child(layers)
            .child(txt(format!("Layer   ·   {w} × {h} px"), 12., MUTED))
            .child(tools)
            .child(control("Size", self.size as f32, 1., 32., |s, v| {
                s.textures.size = v.round() as u32
            }))
            .child(if self.channel == Channel::Color {
                self.colors()
            } else {
                self.masks(doc)
            })
            .child(col().grow(1.))
            .child(
                row()
                    .gap(4.)
                    .child(button(
                        "textures.undo",
                        "Undo",
                        self.adjusting != [0; 4] || doc.can_step(false),
                        |s| s.textures.history(false),
                    ))
                    .child(button("textures.redo", "Redo", doc.can_step(true), |s| {
                        s.textures.history(true)
                    }))
                    .child(button("textures.reset", "Reset", false, |s| {
                        let channel = s.textures.channel;
                        s.textures.adjusting = [0; 4];
                        s.textures.edit(|doc| doc.reset(channel));
                    })),
            )
    }
}
