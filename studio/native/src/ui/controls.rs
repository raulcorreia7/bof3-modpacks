//! Studio-specific theme for the shared native and web Rune Kit widgets.
use super::{ACCENT, BG, BORDER, MUTED, PANEL, RAISED, TEXT, TINT};
use crate::Studio;
use rune::{Color, El, TextStyle, text};
use rune_kit::{Button, ButtonSkin, ButtonVariant, Kit, SegmentedControl, Slider};
use std::sync::LazyLock;

pub(super) static KIT: LazyLock<Kit> = LazyLock::new(|| {
    let mut kit = Kit::neutral(true);
    let c = &mut kit.c;
    c.page = Color::srgb(BG);
    c.bg_base = Color::srgb(PANEL);
    c.bg_button_neutral = Color::srgb(RAISED);
    c.bg_accent = Color::srgb(ACCENT);
    c.border_focus = c.bg_accent;
    c.text_accent = c.bg_accent;
    c.icon_accent = c.bg_accent;
    c.text_base = Color::srgb(TEXT);
    c.text_muted = Color::srgb(MUTED);
    c.layer_01 = c.page;
    c.layer_02 = c.bg_base;
    c.layer_03 = Color::srgb(BORDER);
    c.layer_04 = Color::srgb(TINT);
    c.border_base = c.layer_03;
    kit.ty.ui = TextStyle::new(13., 450.);
    kit.ty.ui_medium = TextStyle::new(13., 550.);
    kit
});

#[derive(Clone, Copy)]
enum Emphasis {
    Normal,
    Selected,
    Primary,
}

impl Emphasis {
    fn skin(self) -> ButtonSkin {
        let (fill, stroke, ink, hover, pressed) = match self {
            Self::Normal => (RAISED, BORDER, TEXT, super::HOVER, super::PRESSED),
            Self::Selected => (
                TINT,
                super::FOCUS,
                ACCENT,
                super::SELECT_HOVER,
                super::PRESSED,
            ),
            Self::Primary => (
                ACCENT,
                ACCENT,
                super::ON_ACCENT,
                super::ACCENT_HOVER,
                super::ACCENT_PRESSED,
            ),
        };
        ButtonSkin::for_variant(&KIT, ButtonVariant::Ghost)
            .fill(Color::srgb(fill))
            .ink(Color::srgb(ink))
            .hover(Color::srgb(hover))
            .pressed(Color::srgb(pressed))
            .ring(Some((1., Color::srgb(stroke))))
    }
}

fn action(
    key: impl Into<String>,
    caption: impl Into<String>,
    emphasis: Emphasis,
    f: impl Fn(&mut Studio) + 'static,
) -> El {
    let caption = caption.into();
    let mut button = Button::new(&caption).skin(emphasis.skin()).on_press(f);
    if matches!(emphasis, Emphasis::Selected) {
        button = button.pressed(true);
    }
    button
        .label_with(move |font, ink| text(caption).font(font).color(ink).truncate())
        .build(&KIT)
        .key(key.into())
        .min_w(0.)
        .px(10.)
        .h(30.)
        .radius(6.)
}

pub fn button(
    key: impl Into<String>,
    caption: impl Into<String>,
    active: bool,
    f: impl Fn(&mut Studio) + 'static,
) -> El {
    let emphasis = if active {
        Emphasis::Selected
    } else {
        Emphasis::Normal
    };
    action(key, caption, emphasis, f)
}

pub fn primary(
    key: impl Into<String>,
    caption: impl Into<String>,
    f: impl Fn(&mut Studio) + 'static,
) -> El {
    action(key, caption, Emphasis::Primary, f)
}

pub fn slider(
    key: impl Into<String>,
    value: f32,
    min: f32,
    max: f32,
    f: impl Fn(&mut Studio, f32) + 'static,
) -> El {
    let key = key.into();
    let label = key.rsplit('.').next().unwrap_or(&key).to_owned();
    let span = (max - min).max(0.);
    let step = if span > 1. && min.fract() == 0. && max.fract() == 0. {
        1.
    } else {
        span / 100.
    };
    Slider::new(key, value)
        .range(min..=min + span)
        .label(label)
        .hide_label()
        .keyboard_step(step)
        .fill()
        .disabled(span == 0.)
        .on_change(move |s: &mut Studio, value, _| f(s, value))
        .build(&KIT)
        .h(26.)
}

pub fn segments(
    key: impl Into<String>,
    caption: &str,
    labels: &[&str],
    selected: usize,
    f: impl Fn(&mut Studio, usize) + Clone + 'static,
) -> El {
    SegmentedControl::new(labels, Some(selected))
        .key(key)
        .label(caption)
        .fit()
        .on_pick(move |s, i, _| f(s, i))
        .build(&KIT)
}
