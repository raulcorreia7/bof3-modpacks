//! Resolve command results and shared links with the same project-local selection rules.
use super::{Tab, area_number};
use crate::{Studio, textures::Textures};
use std::path::{Path, PathBuf};

fn parameter<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find_map(|(name, value)| (name == key && !value.is_empty()).then_some(value))
}

fn prepared_wav(name: &str) -> Option<PathBuf> {
    let stem = name.strip_suffix(".wav")?;
    if stem.split('/').any(|part| {
        part.is_empty()
            || !part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    }) {
        return None;
    }
    Some(Path::new("work/t2-prepared/audio").join(name))
}

impl Studio {
    pub(super) fn open_selection(&mut self, tab: Tab, query: &str) {
        let get = |key| parameter(query, key);
        match tab {
            Tab::Field => self.field.route(query),
            Tab::Sources => self.sources.route(query),
            Tab::Library => {
                if let Some(path) = get("path") {
                    let path = path.replace("%2F", "/").replace("%2f", "/");
                    self.library.open_path(&self.project, &path);
                }
            }
            Tab::Duplicates => self.duplicates.route(query),
            Tab::Data => {
                if let Some(table) = get("table") {
                    let Ok(id) = get("id").map(str::parse).transpose() else {
                        return self.error("Invalid game data ID");
                    };
                    let area = match get("area").map(area_number).transpose() {
                        Ok(area) => area,
                        Err(_) => return self.error("Invalid game data area"),
                    };
                    self.data.open_table(table, area, id);
                }
            }
            Tab::Dialogue | Tab::Maps => {
                let Some(value) = get("area") else { return };
                match area_number(value) {
                    Ok(id) if tab == Tab::Dialogue => self.dialogue.open_area(id),
                    Ok(id) => {
                        self.maps.open_area(&format!("area{id:03}"));
                    }
                    Err(error) => self.error(error),
                }
            }
            Tab::Palettes => {
                if let Some(id) = get("id")
                    && !self
                        .palettes
                        .open_link(id, get("index"), get("depth"), get("sample"))
                {
                    self.error("Invalid palette selection")
                }
            }
            Tab::Audio => {
                if let Some(wav) = get("wav") {
                    let Some(path) = prepared_wav(wav) else {
                        return self.error("Invalid audio path");
                    };
                    if let Err(e) = self.audio.open_path(&self.project, &path) {
                        self.error(e);
                    }
                }
            }
            Tab::Music => {
                if let Some(id) = get("id") {
                    self.music.open_cue(id);
                }
            }
            Tab::Composer => {
                self.composer
                    .open_selection(get("sheet"), get("spell"), get("clip"), get("frame"))
            }
            Tab::Showcase => {
                if let Some(chapter) = get("chapter") {
                    self.showcase.open_chapter(chapter);
                }
            }
            Tab::Play => {
                if let Some(set) = get("set")
                    && let Err(e) = self.play.open_asset(
                        &set.replace("%3A", ":")
                            .replace("%3a", ":")
                            .replace("%23", "#"),
                    )
                {
                    self.error(e);
                }
            }
            Tab::Effects => {
                if let Some(id) = get("spell").and_then(|n| n.parse().ok()) {
                    self.effects.open_cast(id);
                } else if let Some(code) = get("item") {
                    self.effects.open_item(code);
                }
            }
            Tab::Scenes => {
                if let Some(setting) = get("setting") {
                    self.scenes.open_setting(&self.project, setting);
                } else if let Some(id) = get("scene").or_else(|| get("area")) {
                    let area = area_number(id).ok().map(|n| format!("area{n:03}"));
                    self.scenes.open_pair(
                        &self.project,
                        area.as_deref().unwrap_or(id),
                        get("a").unwrap_or("original"),
                        get("b").unwrap_or("revamp"),
                    );
                }
            }
            Tab::Textures => {
                let edition = get("edition").filter(|v| crate::EDITIONS.contains(v));
                let found = if let Some(key) = get("key") {
                    let edition = edition.unwrap_or_else(|| self.play.edition_for_key(key));
                    Textures::open_key(self, key, edition)
                } else if let Some(pack) = get("pack") {
                    Textures::open_pack(self, pack)
                } else if let Some(edition) = edition {
                    Textures::open_edition(self, edition)
                } else {
                    false
                };
                if !found {
                    self.error("This texture, pack or edition is unavailable");
                }
            }
            Tab::Sprites => {
                if let Some(sheet) = get("sheet") {
                    let target = match get("clip").map(str::parse::<usize>).transpose() {
                        Ok(Some(n)) => format!("{sheet}#{n}"),
                        Ok(None) => sheet.to_owned(),
                        Err(_) => return self.error("Invalid animation number"),
                    };
                    if !self.sprites.open_sheet(&target) {
                        self.error("This sheet or clip is unavailable");
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sound_links_are_relative_to_the_prepared_library() {
        assert_eq!(
            prepared_wav("music/BGM/record_1.wav"),
            Some(PathBuf::from(
                "work/t2-prepared/audio/music/BGM/record_1.wav"
            ))
        );
        for name in [
            "/tmp/track.wav",
            "../clip.wav",
            "bad//path.wav",
            "x.wav.exe",
            "a%2fb.wav",
            "C:/file.wav",
        ] {
            assert!(prepared_wav(name).is_none());
        }
    }

    #[test]
    fn project_links_resolve_the_same_area_with_or_without_a_prefix() {
        for alias in ["024", "24", "area024", "AREA024", "Area24"] {
            assert_eq!(area_number(alias), Ok(24));
        }
        for other in [
            "",
            "+24",
            "area",
            "areaarea024",
            "area024.glb",
            "area/024",
            "1000",
        ] {
            assert!(area_number(other).is_err());
        }
    }

    #[test]
    fn deep_links_are_field_specific() {
        let query = "set=spell:93&spell=93&key=&keyed=2";
        assert_eq!(parameter(query, "set"), Some("spell:93"));
        assert_eq!(parameter(query, "spell"), Some("93"));
        assert_eq!(parameter(query, "key"), None);
    }
}
