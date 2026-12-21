//! Jump to the same selection as a shared URL, without loading a second editor.
use super::catalog::Entry;

impl Entry {
    pub(super) fn source_route(&self) -> Option<String> {
        let path = self.archive()?;
        crate::archive::validate_disc_path(path).ok()?;
        let mut route = format!("sources?file={path}");
        if path.ends_with(".EMI")
            && let Ok(slot) = self.slot.parse::<usize>()
        {
            route.push_str(&format!("&entry={slot}"));
        }
        Some(route)
    }

    pub(super) fn editor(&self) -> Option<(&'static str, String)> {
        let folder = self.folder().strip_prefix("work/t2-prepared/")?;
        match folder {
            "data/tables" => {
                let table = match self.stem() {
                    "abilities" => "spells",
                    "level-growth" => "growth",
                    id @ ("items" | "accessories" | "weapons" | "armor" | "shops") => id,
                    _ => return None,
                };
                Some(("Edit table", format!("data?table={table}")))
            }
            "audio/music/BGM" => {
                // Many archive slots share a score. The prepared stem names its canonical cue.
                let (_, cue) = self.stem().rsplit_once("__")?;
                let (bank, slot) = cue.rsplit_once('_')?;
                if !bank.starts_with("bgm") || !bank.bytes().all(|b| b.is_ascii_alphanumeric()) {
                    return None;
                }
                let slot = slot.parse::<u32>().ok()?;
                Some((
                    "Music",
                    format!("music?id={}%23{slot}", bank.to_ascii_uppercase()),
                ))
            }
            "messages" | "meshes" | "data/encounters" => {
                let area = crate::field::area_number(self.archive()?)?;
                match folder {
                    "messages" => Some(("Dialogue", format!("dialogue?area={area:03}"))),
                    "meshes" => Some(("Field editor", format!("field?area={area:03}"))),
                    _ => Some(("Enemy data", format!("data?table=enemies&area={area:03}"))),
                }
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::catalog::Catalog;

    fn row(path: &str, source: &str, slot: &str) -> Entry {
        let csv = format!(
            "stage,source,slot,path,bytes\nPrepared,{source},{slot},work/t2-prepared/{path},96\n"
        );
        Catalog::parse(csv.as_bytes(), false)
            .unwrap()
            .entries
            .remove(0)
    }

    #[test]
    fn tables_and_shared_scores_use_the_editors_ids() {
        for (file, id) in [
            ("level-growth", "growth"),
            ("abilities", "spells"),
            ("items", "items"),
        ] {
            let item = row(&format!("data/tables/{file}.json"), "BIN/ETC/GAME.EMI", "");
            assert_eq!(item.editor().unwrap().1, format!("data?table={id}"));
            assert_eq!(
                item.source_route().as_deref(),
                Some("sources?file=BIN/ETC/GAME.EMI")
            );
        }
        assert!(
            row("data/tables/vital-items.json", "", "")
                .editor()
                .is_none()
        );
        for ext in ["mid", "sf2", "seq.json", "wav"] {
            let item = row(
                &format!("audio/music/BGM/victory__bgmbat00_1.{ext}"),
                "",
                "",
            );
            assert_eq!(item.editor().unwrap().1, "music?id=BGMBAT00%231");
        }
        assert!(
            row("audio/music/BGM/name__bgm&x_0.mid", "", "")
                .editor()
                .is_none()
        );
    }

    #[test]
    fn area_links_use_archive_identity_and_only_forward_numeric_slots() {
        let archive = "BIN/WORLD00/AREA024.EMI";
        for (folder, route) in [
            ("messages", "dialogue?area=024"),
            ("data/encounters", "data?table=enemies&area=024"),
            ("meshes", "field?area=024"),
        ] {
            let item = row(&format!("{folder}/world00_area024.json"), archive, "13");
            assert_eq!(item.editor().unwrap().1, route);
            assert_eq!(
                item.source_route().unwrap(),
                "sources?file=BIN/WORLD00/AREA024.EMI&entry=13"
            );
        }
        assert_eq!(
            row("table.json", archive, "-").source_route().unwrap(),
            "sources?file=BIN/WORLD00/AREA024.EMI"
        );
        assert!(
            row("table.json", "BIN/ETC/GAME.EMI&entry=1", "")
                .source_route()
                .is_none()
        );
    }
}
