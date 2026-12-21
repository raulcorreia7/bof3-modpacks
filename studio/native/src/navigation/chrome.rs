use super::{TOOLS, Tab};
use crate::{
    Studio,
    ui::{self, *},
};
use rune::{Color, Cursor, Cx, El, Icon, ScrollSpec, TextStyle, Tx, col, el, icon, row, spacer};

const SIDEBAR: u32 = 0x18181c;
const COMPACT_WIDTH: f32 = 1200.;
const PANEL_WIDTH: f32 = 960.;
const PANEL_HEIGHT: f32 = 642.;

static SEARCH: Icon = Icon {
    name: "tool-search",
    view: 24.,
    body: r#"<path d="M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0 M15 15l6 6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};

fn nav_button(
    key: &str,
    name: &str,
    label: &str,
    enabled: bool,
    action: impl Fn(&mut Studio) + 'static,
) -> El {
    let c = if enabled { TEXT } else { BORDER };
    let base = row()
        .size(28., 28.)
        .center()
        .radius(5.)
        .key(key)
        .label(name)
        .help(name)
        .child(txt(label, 19., c));
    if enabled {
        base.role("button")
            .cursor(Cursor::Pointer)
            .focusable(true)
            .focus_ring(2., 1., Color::srgb(ACCENT))
            .hover_fill(Color::srgb(RAISED))
            .on_press(action)
    } else {
        base
    }
}

impl Tab {
    fn min_width(self) -> f32 {
        match self {
            Self::Duplicates => 1.,
            Self::Home => 330.,
            Self::Compare | Self::Textures => 320.,
            Self::Maps | Self::Scenes | Self::Sources | Self::Field | Self::Listening => 360.,
            Self::Music => 650.,
            Self::Library | Self::Showcase => 350.,
            _ => PANEL_WIDTH,
        }
    }
}

impl Studio {
    fn sidebar(&self, compact: bool, short: bool) -> El {
        let width = if compact { 54. } else { 184. };
        let logo = row()
            .size(28., 28.)
            .center()
            .radius(7.)
            .fill(Color::srgb(ACCENT))
            .child(txt("III", 15., BG).font(TextStyle::new(15., 800.)));
        let mut brand = row()
            .h(48.)
            .px(4.)
            .gap(10.)
            .items_center()
            .key("brand")
            .label("Open workspace")
            .role("button")
            .cursor(Cursor::Pointer)
            .on_press(|s: &mut Studio| s.switch(Tab::Home))
            .child(logo);
        if !compact {
            brand = brand.child(txt("BOF3 Studio", 16., TEXT).font(TextStyle::new(16., 690.)));
        }
        let mut list = col()
            .key("tools")
            .grow(1.)
            .min_h(0.)
            .w_full()
            .gap(2.)
            .scroll(ScrollSpec::default());
        let mut last = "";
        for tool in TOOLS {
            let tab = tool.tab;
            let selected = self.current == tab;
            if last != tool.group {
                if compact {
                    if !last.is_empty() {
                        list = list.child(el().w_full().h(1.).fill(Color::srgb(BORDER)));
                    }
                } else {
                    list = list.child(
                        row()
                            .h(if short { 19. } else { 29. })
                            .items_center()
                            .px(9.)
                            .child(
                                txt(tool.group.to_ascii_uppercase(), 10., MUTED)
                                    .font(TextStyle::new(10., 650.)),
                            ),
                    );
                }
                last = tool.group;
            }
            let color = if selected {
                ACCENT
            } else if self.home.available(tab) {
                TEXT
            } else {
                MUTED
            };
            let mut item = row()
                .key(format!("nav-{}", tool.id))
                .role("button")
                .label(tool.title)
                .help(format!("{} · {}", tool.title, tool.help))
                .focusable(true)
                .cursor(Cursor::Pointer)
                .items_center()
                .w_full()
                .h(if short { 26. } else { 31. })
                .gap(9.)
                .radius(6.)
                .px(9.)
                .fill(Color::srgb(if selected {
                    crate::ui::TINT
                } else {
                    SIDEBAR
                }))
                .hover_fill(Color::srgb(if selected {
                    crate::ui::SELECT_HOVER
                } else {
                    RAISED
                }))
                .focus_ring(1., 0., Color::srgb(ACCENT))
                .on_press(move |s: &mut Studio| s.switch(tab))
                .child(icon(tool.icon, 17.).color(Color::srgb(if selected {
                    ACCENT
                } else {
                    MUTED
                })));
            if !compact {
                item = item.child(txt(tool.title, 13., color).grow(1.).min_w(0.).truncate());
                if !cfg!(target_arch = "wasm32") {
                    item = item.child(txt(
                        tool.shortcut.to_ascii_uppercase().to_string(),
                        11.,
                        if selected { ACCENT } else { MUTED },
                    ));
                }
            }
            list = list.child(item);
        }
        let mut nav = col()
            .w(width)
            .h_full()
            .gap(5.)
            .px(9.)
            .py(8.)
            .fill(Color::srgb(SIDEBAR))
            .child(brand)
            .child(list);
        if !compact {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let root = self.project.root.clone();
                nav = nav.child(
                    ui::button("project-folder", "Project folder", false, move |s| {
                        s.open(&root)
                    })
                    .w_full(),
                );
            }
            #[cfg(target_arch = "wasm32")]
            {
                nav = nav.child(
                    row()
                        .px(8.)
                        .items_center()
                        .h(26.)
                        .gap(8.)
                        .child(el().size(7., 7.).radius(4.).fill(Color::srgb(ACCENT)))
                        .child(txt("Network project", 12., MUTED)),
                );
            }
        }
        nav
    }

    fn header(&self, width: f32, window: f32) -> El {
        let tool = self.current.tool();
        let mut head = row().h(40.).w_full().items_center().gap(8.);
        if window >= COMPACT_WIDTH {
            head = head.child(nav_button(
                "collapse",
                "Toggle sidebar",
                if self.navigation.collapsed {
                    "››"
                } else {
                    "‹‹"
                },
                true,
                |s| s.navigation.collapsed = !s.navigation.collapsed,
            ));
        }
        if width >= 540. {
            head = head
                .child(nav_button(
                    "previous",
                    "Back",
                    "‹",
                    self.navigation.destination(-1).is_some(),
                    |s| s.travel(-1),
                ))
                .child(nav_button(
                    "forward",
                    "Forward",
                    "›",
                    self.navigation.destination(1).is_some(),
                    |s| s.travel(1),
                ))
                .child(el().w(1.).h(22.).fill(Color::srgb(BORDER)))
                .child(el().w(2.));
        }
        head = head.child(
            txt(tool.title, 19., TEXT)
                .font(TextStyle::new(19., 650.))
                .min_w(0.)
                .truncate(),
        );
        if width >= 1120. {
            head = head.child(txt(tool.help, 12.5, MUTED).min_w(0.).truncate());
        }
        head = head.child(spacer());
        if self.dirty() && width > 1000. {
            head = head.child(txt("Unsaved changes", 12., GOLD));
        }
        if self.play.busy() && width > 1000. {
            head = head.child(txt(
                if cfg!(target_arch = "wasm32") {
                    "Preparing download…"
                } else {
                    "Enhanced running"
                },
                12.,
                ACCENT,
            ));
        }
        let mut find = ui::control("commands", "Find assets, tools or actions", false)
            .gap(8.)
            .help("Search all tools and actions")
            .focusable(true)
            .on_press(|s: &mut Studio, tx: &mut Tx| s.find_tool(tx))
            .child(icon(&SEARCH, 15.).color(Color::srgb(TEXT)))
            .child(txt(if width < 590. { "Find" } else { "Search" }, 13., TEXT));
        if width >= 915. {
            find = find.child(txt(
                if cfg!(target_os = "macos") {
                    "⌘ K"
                } else {
                    "Ctrl K"
                },
                11.,
                MUTED,
            ));
        }
        if width >= 585.
            && !matches!(self.current, Tab::Home | Tab::Compare)
            && self.home.available(self.current)
        {
            for side in [crate::compare::Side::A, crate::compare::Side::B] {
                let side_label = side.label();
                let caption = if width >= 800. {
                    format!("Pin {side_label}")
                } else {
                    format!("+ {side_label}")
                };
                head = head.child(
                    ui::button(format!("pin-{side_label}"), caption, false, move |s| {
                        crate::compare::adapters::pin(s, side)
                    })
                    .help(format!(
                        "Pin the current selection to comparison {side_label}"
                    )),
                );
            }
        }
        if self.current != Tab::Compare {
            let count = self.compare.len();
            let caption = if count == 0 {
                "Compare".into()
            } else {
                format!("Compare · {count}")
            };
            head = head.child(ui::button("compare-pins", caption, count > 0, |s| {
                s.switch(Tab::Compare)
            }));
        }
        head = head.child(find);
        if width > 1070. && self.current != Tab::Play && self.home.available(Tab::Play) {
            head = head.child(ui::button("quick-mix", "Mix & play", false, |s| {
                s.switch(Tab::Play)
            }));
        }
        head
    }

    fn panel_host(&self, cx: &mut Cx<Self>, width: f32, height: f32) -> El {
        let min_width = if self.home.available(self.current) {
            self.current.min_width()
        } else {
            305.
        };
        let horizontal = width < min_width;
        let min_height = match self.current {
            _ if !self.home.available(self.current) => 285.,
            Tab::Duplicates => 1.,
            Tab::Home => 365.,
            Tab::Compare | Tab::Textures => 470.,
            Tab::Maps | Tab::Scenes | Tab::Library | Tab::Showcase => 440.,
            Tab::Movies | Tab::Effects | Tab::Field | Tab::Sources => 590.,
            _ => PANEL_HEIGHT,
        };
        let vertical = height < min_height;
        let content = self
            .content(cx, width.max(min_width), height.max(min_height))
            .key(format!("tab-{}", self.current.tool().id));
        if !horizontal && !vertical {
            return row().w_full().min_h(0.).grow(1.).child(content);
        }
        let surface = row()
            .w(width.max(min_width))
            .h(height.max(min_height))
            .child(content);
        let mut host = col()
            .key("workspace-y")
            .w(width.max(min_width))
            .h_full()
            .min_h(0.);
        if vertical {
            host = host.scroll(ScrollSpec::default());
        }
        let mut wrap = row().key("workspace-x").w_full().grow(1.).min_h(0.);
        if horizontal {
            wrap = wrap.scroll_x();
        }
        wrap.child(host.child(surface))
    }

    pub(crate) fn view(&self, cx: &mut Cx<Self>) -> El {
        #[cfg(target_arch = "wasm32")]
        crate::web::watch::guard(self.dirty() || self.play.busy());
        ui::sync_fields(&self.fields);
        let (w, h) = cx.window_size();
        let compact = self.navigation.collapsed || w < COMPACT_WIDTH;
        let narrow = w < 790.;
        let padding = if narrow { 7. } else { 12. };
        let sidebar = if narrow {
            0.
        } else if compact {
            55.
        } else {
            185.
        };
        let width = (w - sidebar - padding * 2.).max(1.);
        let height = (h - 70. - padding * 2.).max(1.);
        let status = match &self.message {
            Some((message, color, _)) => txt(message, 12., *color),
            None if width < self.current.min_width() => txt(
                "Scroll to reach the inspector  ·  Find opens navigation",
                11.,
                MUTED,
            ),
            None => txt("Breath of Fire III   /   Enhanced", 11.5, MUTED),
        };
        let page = col()
            .grow(1.)
            .min_w(0.)
            .min_h(0.)
            .h_full()
            .padding(padding)
            .gap(6.)
            .child(self.header(width, w))
            .child(self.panel_host(cx, width, height))
            .child(status.h(18.).w_full().truncate_fade());
        let mut root = row().w_full().h_full().fill(Color::srgb(BG));
        if !narrow {
            root = root
                .child(rune::memo(
                    "studio.sidebar",
                    (self.current.tool().id, compact, h < 1020.),
                    || self.sidebar(compact, h < 1020.),
                ))
                .child(el().w(1.).h_full().fill(Color::srgb(BORDER)));
        }
        root = root.child(page);
        if self.close_pending {
            root = root.child(crate::cancel_close());
        } else if let Some(dialog) = ui::dialog(self, w, h) {
            root = root.child(dialog);
        }
        root
    }
}
