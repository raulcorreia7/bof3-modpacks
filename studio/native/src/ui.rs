//! Shared Rune controls. Application state owns text edits and the active picker.
#[path = "ui_controls.rs"]
mod controls;
use crate::Studio;
pub use controls::{button, primary, segments, slider};
use rune::{
    Color, Cursor, El, ImageFilter, Key, KeyEvent, Pixels, SurfaceFit, TextEdit, TextStyle, Tx,
    col, el, row, spacer, text, text_input,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::Path,
    rc::Rc,
};

pub const BG: u32 = 0x141417;
pub const PANEL: u32 = 0x1d1d22;
pub const RAISED: u32 = 0x29292f;
pub const BORDER: u32 = 0x393941;
pub const TEXT: u32 = 0xf0eff5;
pub const MUTED: u32 = 0xb0afbc;
pub const ACCENT: u32 = 0xbcb3ff;
pub const GOLD: u32 = 0xf2c783;
pub const DANGER: u32 = 0xff988d;
pub const TINT: u32 = 0x35314f;
pub const SELECT_HOVER: u32 = 0x443d63;
const FOCUS: u32 = 0x7166a3;
const HOVER: u32 = 0x34343e;
const PRESSED: u32 = 0x201e2b;
const ON_ACCENT: u32 = 0x1d1738;
const ACCENT_HOVER: u32 = 0xd4ccff;
const ACCENT_PRESSED: u32 = 0xa296e4;

pub fn txt(value: impl rune::IntoTextStr, size: f32, color: u32) -> El {
    let weight = if size >= 15. { 600. } else { 450. };
    text(value)
        .font(TextStyle::new(size, weight))
        .color(Color::srgb(color))
}

pub fn panel() -> El {
    col()
        .fill(Color::srgb(PANEL))
        .border(1., Color::srgb(BORDER))
        .radius(8.)
}

pub fn toolbar() -> El {
    row().items_center().gap(8.).h(34.).w_full()
}

pub fn pixels(image: &image::RgbaImage) -> Pixels {
    Pixels::from_rgba(image.width(), image.height(), image.as_raw().clone())
}

pub fn load(path: &Path) -> Result<Pixels, String> {
    let image = crate::storage::image(path)
        .map_err(|error| format!("{} · {error}", path.display()))?
        .into_rgba8();
    Ok(Pixels::from_rgba(
        image.width(),
        image.height(),
        image.into_raw(),
    ))
}

pub fn picture(pixels: &Pixels) -> El {
    el().pixels_fit(pixels, SurfaceFit::Fit)
        .image_filter(ImageFilter::Nearest)
}

pub(crate) fn control(key: impl Into<String>, caption: &str, active: bool) -> El {
    let accent = Color::srgb(ACCENT);
    row()
        .key(key.into())
        .label(caption)
        .role("button")
        .focusable(true)
        .cursor(Cursor::Pointer)
        .h(30.)
        .min_w(0.)
        .px(10.)
        .items_center()
        .radius(6.)
        .fill(Color::srgb(if active { TINT } else { RAISED }))
        .border(1., Color::srgb(if active { FOCUS } else { BORDER }))
        .hover_fill(Color::srgb(if active { SELECT_HOVER } else { HOVER }))
        .hover_border(accent.alpha(0.55))
        .press_fill(Color::srgb(PRESSED))
        .focus_ring(2., 2., accent)
}

pub fn document_editor(
    key: impl Into<String>,
    label: &str,
    draft: &TextEdit,
    edit: impl Fn(&mut Studio) -> Option<&mut TextEdit> + 'static,
) -> El {
    let key = key.into();
    let accent = Color::srgb(ACCENT);
    // Keep wrapping and caret motion inside a document-specific scroll viewport.
    col()
        .key(format!("{key}.viewport"))
        .w_full()
        .grow(1.)
        .min_h(0.)
        .fill(Color::srgb(BG))
        .radius(5.)
        .scroll(rune::ScrollSpec::default())
        .child(
            text_input(draft, TextStyle::new(13., 400.).lh(19.))
                .key(key)
                .label(label)
                .color(Color::srgb(TEXT))
                .caret(accent, accent.alpha(0.25))
                .return_inserts_newline(true)
                .line_home_end(true)
                .wrap_anywhere()
                .w_full()
                .padding(9.)
                .on_edit_opt(edit),
        )
}

fn input(key: &str, edit: &TextEdit, placeholder: &str) -> El {
    let accent = Color::srgb(ACCENT);
    text_input(edit, TextStyle::new(13., 450.).lh(20.))
        .key(key)
        .label(placeholder)
        .single_line()
        .h(32.)
        .min_w(0.)
        .px(10.)
        .py(5.)
        .fill(Color::srgb(BG))
        .radius(6.)
        .border(1., Color::srgb(BORDER))
        .hover_border(Color::srgb(0x666578))
        .color(Color::srgb(TEXT))
        .placeholder(placeholder, Color::srgb(MUTED))
        .caret(accent, accent.alpha(0.25))
        .focus_ring(1., 0., accent)
        .focus_ring_always()
}

// Panel view functions only receive their own state. The root refreshes these
// detached snapshots once per view, preserving selection, caret and composition.
thread_local! {
    static FIELDS:RefCell<HashMap<String,TextEdit>>=RefCell::new(HashMap::new());
}

pub fn sync_fields(fields: &HashMap<String, TextEdit>) {
    FIELDS.with_borrow_mut(|views| {
        views.clear();
        views.extend(
            fields
                .iter()
                .map(|(key, edit)| (key.clone(), edit.view_snapshot())),
        );
    });
}

pub fn search(
    key: impl Into<String>,
    value: &str,
    placeholder: &str,
    f: impl Fn(&mut Studio, String) + 'static,
) -> El {
    let key = key.into();
    let snapshot = FIELDS.with_borrow_mut(|views| views.remove(&key));
    let current = snapshot.filter(|edit| edit.text == value);
    let reset = Cell::new(current.is_none());
    let edit = current.unwrap_or_else(|| TextEdit::new(value));
    let field = key.clone();
    input(&key, &edit, placeholder)
        .on_edit(move |s: &mut Studio| {
            // A group change can reset a query outside of the text field.
            if reset.replace(false) {
                s.fields.insert(field.clone(), edit.view_snapshot());
            }
            s.fields.entry(field.clone()).or_default()
        })
        .on_input_change(move |s: &mut Studio, _| {
            if let Some(edit) = s.fields.get(&key) {
                f(s, edit.text.clone());
            }
        })
}

type Pick = Rc<dyn Fn(&mut Studio, String)>;
const PAGE: usize = 10;
const FILTER: &str = "choice.filter";

#[derive(Clone, Copy, Debug)]
enum Hit {
    Option(usize),
    Asset(usize),
    Texture,
}

pub struct Choice {
    trigger: String,
    caption: String,
    options: Rc<Vec<(String, String)>>,
    query: TextEdit,
    matches: Vec<Hit>,
    assets: Option<Rc<crate::navigation::Index>>,
    texture: (String, String),
    cursor: usize,
    pick: Pick,
}

impl Choice {
    pub(crate) fn assets(
        &mut self,
        assets: Option<Rc<crate::navigation::Index>>,
        pending: bool,
        error: Option<&str>,
    ) -> bool {
        if self.trigger != "commands" {
            return false;
        }
        self.caption = if let Some(message) = error {
            message.to_owned()
        } else if pending {
            "Loading assets…".into()
        } else if let Some(index) = &assets {
            format!("Tools and {} assets", index.len())
        } else {
            "Tools and actions".into()
        };
        self.assets = assets;
        self.filter();
        true
    }

    fn row(&self, hit: Hit) -> (&str, &str) {
        match hit {
            Hit::Option(i) => (&self.options[i].0, &self.options[i].1),
            Hit::Asset(i) => self
                .assets
                .as_ref()
                .expect("search results keep their index")
                .row(i),
            Hit::Texture => (&self.texture.0, &self.texture.1),
        }
    }

    fn filter(&mut self) {
        let query = self.query.text.trim().to_lowercase();
        self.matches = self
            .options
            .iter()
            .enumerate()
            .filter_map(|(i, (key, label))| {
                (query.is_empty()
                    || label.to_lowercase().contains(&query)
                    || key.to_lowercase().contains(&query))
                .then_some(Hit::Option(i))
            })
            .collect();
        if self.trigger == "commands" && !query.is_empty() {
            let key = query.strip_suffix(".png").unwrap_or(&query);
            if crate::textures::key::dimensions(key).is_some() {
                self.texture = (
                    format!("textures?key={key}"),
                    format!("Open texture   ·   {key}"),
                );
                self.matches.insert(0, Hit::Texture);
            }
            if let Some(index) = &self.assets {
                self.matches.extend(index.matches(&query).map(Hit::Asset));
            }
        }
        self.cursor = 0;
    }

    fn step(&mut self, delta: isize) {
        self.cursor = self
            .cursor
            .saturating_add_signed(delta)
            .min(self.matches.len().saturating_sub(1));
    }

    fn choose(s: &mut Studio, position: Option<usize>) {
        let Some(choice) = s.choice.as_ref() else {
            return;
        };
        let Some(&index) = choice.matches.get(position.unwrap_or(choice.cursor)) else {
            return;
        };
        let key = choice.row(index).0.to_owned();
        let pick = choice.pick.clone();
        s.choice = None;
        pick(s, key);
    }
}

pub fn select(
    key: impl Into<String>,
    caption: impl Into<String>,
    options: Vec<(String, String)>,
    f: impl Fn(&mut Studio, String) + 'static,
) -> El {
    let options = Rc::new(options);
    select_with(key, caption, move |_| options.clone(), f)
}

/// Build long lists once when the user opens a picker. The dialog keeps a
/// snapshot while filtering so a background refresh cannot reorder choices.
pub fn select_lazy(
    key: impl Into<String>,
    caption: impl Into<String>,
    options: impl Fn(&Studio) -> Vec<(String, String)> + 'static,
    f: impl Fn(&mut Studio, String) + 'static,
) -> El {
    select_with(key, caption, move |s| Rc::new(options(s)), f)
}

fn select_with(
    key: impl Into<String>,
    caption: impl Into<String>,
    options: impl Fn(&Studio) -> Rc<Vec<(String, String)>> + 'static,
    f: impl Fn(&mut Studio, String) + 'static,
) -> El {
    let key = key.into();
    let caption = caption.into();
    let pick: Pick = Rc::new(f);
    control(&key, &caption, false)
        .gap(8.)
        .child(txt(&caption, 13., TEXT).grow(1.).min_w(0.).truncate())
        .child(txt("▾", 12., ACCENT))
        .on_press(move |s: &mut Studio, tx: &mut Tx| {
            let options = options(s);
            let cursor = options
                .iter()
                .position(|(id, name)| name == &caption || id == &caption)
                .unwrap_or_default();
            s.choice = Some(Choice {
                trigger: key.clone(),
                caption: caption.clone(),
                query: TextEdit::new(""),
                matches: (0..options.len()).map(Hit::Option).collect(),
                assets: None,
                texture: Default::default(),
                options,
                cursor,
                pick: pick.clone(),
            });
            tx.focus(FILTER, false);
        })
}

pub fn commands(s: &mut Studio, tx: &mut Tx, options: Vec<(String, String)>) {
    s.choice = Some(Choice {
        trigger: "commands".into(),
        caption: "Tools and actions".into(),
        matches: (0..options.len()).map(Hit::Option).collect(),
        assets: None,
        texture: Default::default(),
        options: Rc::new(options),
        query: TextEdit::new(""),
        cursor: 0,
        pick: Rc::new(|s, route| match route.as_str() {
            "pin-a" => crate::compare::adapters::pin(s, crate::compare::Side::A),
            "pin-b" => crate::compare::adapters::pin(s, crate::compare::Side::B),
            _ => s.navigate(&route),
        }),
    });
    tx.focus(FILTER, false);
}

pub fn dialog(s: &Studio, width: f32, height: f32) -> Option<El> {
    let page = (((height - 175.) / 34.).max(1.) as usize).min(PAGE);
    let choice = s.choice.as_ref()?;
    let count = choice.matches.len();
    let start = choice.cursor / page * page;
    let prompt = if choice.trigger == "commands" {
        "Search names, IDs, tools or a texture key"
    } else {
        "Search by name or ID"
    };
    let query = input(FILTER, &choice.query, prompt)
        .w_full()
        .on_edit_opt(|s: &mut Studio| Some(&mut s.choice.as_mut()?.query))
        .on_input_change(|s: &mut Studio, _| {
            if let Some(c) = &mut s.choice {
                c.filter();
            }
        })
        .on_input_key(move |s: &mut Studio, event: &KeyEvent, _| {
            let delta = match event.key {
                Key::Up => -1,
                Key::Down => 1,
                Key::PageUp => -(page as isize),
                Key::PageDown => page as isize,
                _ => return false,
            };
            if let Some(c) = &mut s.choice {
                c.step(delta);
            }
            true
        })
        .on_submit(|s: &mut Studio, _| Choice::choose(s, None));
    // Keep the search box stationary as filtering changes the number of hits.
    let rows = choice.options.len().clamp(1, page);
    let mut list = col().w_full().gap(2.).h(rows as f32 * 34. - 2.);
    if count == 0 {
        list = list.child(txt("No matching options", 13., MUTED).h(34.));
    }
    for (position, &index) in choice.matches.iter().enumerate().skip(start).take(page) {
        let (id, name) = choice.row(index);
        let selected = position == choice.cursor;
        let mut item = row()
            .key(format!("choice.item.{index:?}"))
            .role("button")
            .label(name)
            .h(32.)
            .w_full()
            .px(10.)
            .radius(5.)
            .items_center()
            .gap(8.)
            .cursor(Cursor::Pointer)
            .fill(Color::srgb(if selected { TINT } else { PANEL }))
            .hover_fill(Color::srgb(0x34343e))
            .focus_ring(1., 0., Color::srgb(ACCENT))
            .child(
                txt(name, 13., if selected { ACCENT } else { TEXT })
                    .grow(1.)
                    .min_w(0.)
                    .truncate(),
            )
            .on_press(move |s: &mut Studio| Choice::choose(s, Some(position)));
        if id == choice.caption || name == choice.caption {
            item = item.child(txt("Current", 11., GOLD));
        }
        list = list.child(item);
    }
    let mut footer = toolbar()
        .child(txt(
            if count == 1 {
                "1 match".to_string()
            } else {
                format!("{count} matches")
            },
            12.,
            MUTED,
        ))
        .child(spacer());
    if count > page {
        footer = footer
            .child(button("choice.prev", "‹", false, move |s| {
                if let Some(c) = &mut s.choice {
                    c.step(-(page as isize));
                }
            }))
            .child(txt(
                format!("{} / {}", start / page + 1, count.div_ceil(page)),
                12.,
                TEXT,
            ))
            .child(button("choice.next", "›", false, move |s| {
                if let Some(c) = &mut s.choice {
                    c.step(page as isize);
                }
            }));
    }
    let card = panel()
        .key("choice.card")
        .role("dialog")
        .label("Choose an option")
        .modal(true, |s: &mut Studio| s.choice = None)
        .focus_return(&choice.trigger)
        .w((width - 20.).clamp(240., 520.))
        .padding(14.)
        .gap(10.)
        .child(
            toolbar()
                .child(txt(
                    if choice.trigger == "commands" {
                        "Go to"
                    } else {
                        "Select option"
                    },
                    16.,
                    TEXT,
                ))
                .child(
                    txt(&choice.caption, 13., GOLD)
                        .grow(1.)
                        .min_w(0.)
                        .truncate(),
                )
                .child(button("choice.close", "Cancel", false, |s| s.choice = None)),
        )
        .child(query)
        .child(list.on_wheel(move |s: &mut Studio, ev, _| {
            if let Some(c) = &mut s.choice
                && c.matches.len() > page
            {
                let direction = ev.ticks.unwrap_or(ev.dy);
                if direction != 0. {
                    c.step(if direction < 0. {
                        page as isize
                    } else {
                        -(page as isize)
                    });
                }
            }
            true
        }))
        .child(footer);
    Some(
        el().key("choice.scrim")
            .pin(Some(0.), Some(0.), Some(0.), Some(0.))
            .fill(Color::BLACK.alpha(0.60))
            .center()
            .child(card),
    )
}
