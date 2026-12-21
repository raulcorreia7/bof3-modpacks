//! Decode the published JSON array a few rows at a time so input and drawing
//! get a turn even on machines that need a full second to index the catalog.
use super::browser::{Asset, Browser};

struct Rows<'a>(&'a [u8]);

impl<'a> Rows<'a> {
    fn new(data: &'a [u8]) -> Result<Self, String> {
        let [b'[', rows @ .., b']'] = data.trim_ascii() else {
            return Err("Expected an array of textures.".into());
        };
        Ok(Self(rows.trim_ascii()))
    }

    fn read(&mut self, browser: &mut Browser, limit: usize) -> Result<(), String> {
        for _ in 0..limit {
            if self.0.is_empty() {
                break;
            }
            // Let serde consume each complete object, including escaped strings
            // and any future metadata fields. Only array separators live here.
            let mut rows = serde_json::Deserializer::from_slice(self.0).into_iter::<Asset>();
            let asset = rows
                .next()
                .ok_or("Missing texture record.")?
                .map_err(|e| format!("Texture {} · {e}", browser.items.len() + 1))?;
            browser.index(browser.items.len(), &asset)?;
            browser.items.push(asset);
            self.0 = self.0[rows.byte_offset()..].trim_ascii_start();
            if !self.0.is_empty() {
                self.0 = self
                    .0
                    .strip_prefix(b",")
                    .ok_or("Missing texture separator.")?
                    .trim_ascii_start();
                if self.0.is_empty() {
                    return Err("Missing final texture record.".into());
                }
            }
        }
        Ok(())
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) async fn load(root: std::path::PathBuf) -> Result<Browser, String> {
    use gloo_timers::future::TimeoutFuture;
    use web_time::Instant;
    let data = crate::web::get(&root.join("originals/textures.json")).await?;
    let mut rows = Rows::new(&data)?;
    let mut browser = Browser::empty(&root);
    let mut start = Instant::now();
    while !rows.0.is_empty() {
        rows.read(&mut browser, 256)?;
        if start.elapsed().as_millis() >= 7 {
            TimeoutFuture::new(0).await;
            start = Instant::now();
        }
    }
    browser.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PORTRAIT: &str =
        r#"{"id":"40x48-380bcfc82c331af8","pack":"faithful-portraits-01","width":40,"height":48}"#;
    const LAMP: &str = r#"{"id":"16x40-82ee3ee80f1141bd","pack":"faithful-camp-01","width":16,"height":40,"extra":{"note":"}, { "}}"#;

    #[test]
    fn reads_complete_rows_across_turns() -> Result<(), String> {
        let data = format!(" [ {PORTRAIT} ,\n {LAMP} ] ");
        let mut rows = Rows::new(data.as_bytes())?;
        let mut browser = Browser::default();
        rows.read(&mut browser, 1)?;
        assert_eq!(browser.items.len(), 1);
        assert_eq!(browser.items[0].group(), "portraits");
        rows.read(&mut browser, 256)?;
        assert!(rows.0.is_empty());
        let browser = browser.finish()?;
        assert_eq!(browser.items.len(), 2);
        assert_eq!(browser.items[1].key, "16x40-82ee3ee80f1141bd");
        Ok(())
    }

    #[test]
    fn partial_or_unsafe_catalog_is_not_installed() {
        fn decode(data: &str) -> Result<Browser, String> {
            let mut rows = Rows::new(data.as_bytes())?;
            let mut browser = Browser::default();
            rows.read(&mut browser, 16)?;
            browser.finish()
        }
        for data in [
            "[]".into(),
            format!("[{LAMP},]"),
            format!("[{LAMP} {PORTRAIT}]"),
            format!("[{LAMP},null]"),
            format!("[{LAMP},{PORTRAIT}"),
            format!("[{LAMP},{}]", PORTRAIT.replace("portraits", "../private")),
        ] {
            assert!(decode(&data).is_err(), "{data}");
        }
    }
}
