use rune::Icon;

pub(super) struct Tool {
    pub tab: Tab,
    pub group: &'static str,
    pub id: &'static str,
    pub title: &'static str,
    pub help: &'static str,
    pub shortcut: char,
    pub aliases: &'static [&'static str],
    pub icon: &'static Icon,
}

macro_rules! tools {
    ($($tab:ident, $group:literal, $id:literal, $title:literal, $help:literal, $shortcut:literal, $path:literal, [$($alias:literal),*];)+) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub(crate) enum Tab { $($tab),+ }

        pub(super) const TOOLS: &[Tool] = &[
            $(Tool {
                tab: Tab::$tab, group: $group, id: $id, title: $title, help: $help,
                shortcut: $shortcut, aliases: &[$($alias),*],
                icon: &Icon { name: concat!("tool-", $id), view: 24.,
                    body: concat!("<path d=\"", $path,
                      "\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linejoin=\"round\" stroke-linecap=\"round\"/>")
                },
            }),+
        ];
    };
}

include!(concat!(env!("OUT_DIR"), "/navigation.rs"));

impl Tab {
    pub(super) fn tool(self) -> &'static Tool {
        &TOOLS[self as usize]
    }

    pub(super) fn named(name: &str) -> Option<Self> {
        TOOLS
            .iter()
            .find(|t| {
                t.id.eq_ignore_ascii_case(name)
                    || t.title.eq_ignore_ascii_case(name)
                    || t.aliases
                        .iter()
                        .any(|alias| alias.eq_ignore_ascii_case(name))
            })
            .map(|t| t.tab)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn tools_have_unique_links_and_keyboard_shortcuts() {
        let mut keys = BTreeSet::new();
        for tool in TOOLS {
            assert!(keys.insert(tool.shortcut));
            assert_ne!(tool.shortcut, 'k');
            assert_eq!(tool.tab.tool().id, tool.id);
            assert_eq!(Tab::named(tool.id), Some(tool.tab));
            assert_eq!(Tab::named(tool.title), Some(tool.tab));
            for alias in tool.aliases {
                assert_eq!(Tab::named(alias), Some(tool.tab));
            }
        }
    }

    #[test]
    fn links_from_older_releases_open_the_equivalent_workspace() {
        assert_eq!(Tab::named("models"), Some(Tab::Maps));
        assert_eq!(Tab::named("settings"), Some(Tab::Scenes));
        assert_eq!(Tab::named("characters"), Some(Tab::Sprites));
        assert_eq!(Tab::named("mix"), Some(Tab::Play));
    }
}
