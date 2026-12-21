//! One route table for sidebar actions, keyboard navigation and shareable links.
mod chrome;
mod search;
mod selection;
pub(crate) use search::Index;
mod tools;
use crate::{Studio, ui};
use rune::Tx;
use tools::TOOLS;
pub(crate) use tools::Tab;

pub(crate) fn area_number(value: &str) -> Result<u32, &'static str> {
    let digits = match value.split_at_checked(4) {
        Some((prefix, suffix)) if prefix.eq_ignore_ascii_case("area") => suffix,
        _ => value,
    };
    if digits.len() > 3 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Invalid area number");
    }
    digits.parse().map_err(|_| "Invalid area number")
}

pub(crate) fn all_tabs() -> impl Iterator<Item = Tab> {
    TOOLS.iter().map(|t| t.tab)
}

#[derive(Default)]
pub(crate) struct Navigation {
    pub collapsed: bool,
    trail: Vec<String>,
    search: search::Search,
    position: usize,
    #[cfg(target_arch = "wasm32")]
    pub route: String,
}

impl Navigation {
    fn record(&mut self, route: &str) {
        if self.trail.get(self.position).is_some_and(|s| s == route) {
            return;
        }
        self.trail.truncate(self.position + 1);
        self.trail.push(route.into());
        if self.trail.len() > 64 {
            self.trail.remove(0);
        }
        self.position = self.trail.len() - 1;
    }

    fn destination(&self, delta: isize) -> Option<(usize, &str)> {
        let i = self.position.checked_add_signed(delta)?;
        self.trail.get(i).map(|route| (i, route.as_str()))
    }

    pub fn shortcut(key: char) -> Option<Tab> {
        TOOLS.iter().find(|t| t.shortcut == key).map(|t| t.tab)
    }
}

impl Studio {
    fn travel(&mut self, delta: isize) {
        if let Some((i, route)) = self.navigation.destination(delta) {
            let route = route.to_owned();
            self.navigation.position = i;
            self.navigate(&route);
        }
    }

    pub(crate) fn switch(&mut self, tab: Tab) {
        self.navigate(tab.tool().id);
    }

    pub(crate) fn navigate(&mut self, route: &str) {
        let (name, query) = route.split_once('?').unwrap_or((route, ""));
        let Some(tab) = Tab::named(name) else {
            self.error("Unknown Studio tool");
            return;
        };
        self.navigation.record(route);
        self.activate(tab);
        #[cfg(target_arch = "wasm32")]
        {
            if self.navigation.route != route {
                crate::web::set_tab(route);
                self.navigation.route = route.to_owned();
            }
        }
        if !self.home.available(tab) {
            return;
        }
        if name == "settings" || name == "toggles" {
            self.scenes.show_settings();
        } else if name == "items" {
            self.effects.open_items();
        }
        if !query.is_empty() {
            self.open_selection(tab, query);
        }
    }

    pub(crate) fn find_tool(&mut self, tx: &mut Tx) {
        let mut options = TOOLS
            .iter()
            .map(|tool| {
                (
                    tool.id.to_owned(),
                    format!("{}   ·   {}", tool.title, tool.help),
                )
            })
            .collect::<Vec<_>>();
        let tasks = [
            ("pin-a", "Pin current selection to Compare A"),
            ("pin-b", "Pin current selection to Compare B"),
            ("settings", "Compare renderer settings and lighting"),
            ("items", "Inspect battle item icons"),
        ];
        options.extend(
            tasks
                .into_iter()
                .filter(|(id, _)| {
                    let name = id.split('?').next().unwrap_or(id);
                    if name.starts_with("pin-") {
                        return self.home.available(self.current)
                            && !matches!(self.current, Tab::Home | Tab::Compare);
                    }
                    Tab::named(name).is_some_and(|tab| self.home.available(tab))
                })
                .map(|(id, name)| (id.to_owned(), name.to_owned())),
        );
        ui::commands(self, tx, options);
        self.request_search(tx);
        self.update_search();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn back_then_another_tool_replaces_only_the_forward_path() {
        let mut nav = Navigation::default();
        for tab in [Tab::Textures, Tab::Projects, Tab::Projects, Tab::Dialogue] {
            nav.record(tab.tool().id);
        }
        assert_eq!(nav.destination(-1), Some((1, Tab::Projects.tool().id)));
        nav.position = 1;
        nav.record(Tab::Sprites.tool().id);
        assert!(nav.destination(1).is_none());
        assert_eq!(nav.destination(-2), Some((0, Tab::Textures.tool().id)));
        assert!(nav.destination(-3).is_none());
    }

    #[test]
    fn history_preserves_asset_links_within_the_same_editor() {
        let mut nav = Navigation::default();
        for n in 0..68 {
            nav.record(&format!("effects?spell={n}"));
        }
        assert_eq!(nav.trail.len(), 64);
        assert_eq!(nav.destination(-1), Some((62, "effects?spell=66")));
        nav.position -= 1;
        nav.record("effects?spell=66");
        assert_eq!(nav.destination(1), Some((63, "effects?spell=67")));
    }
}
