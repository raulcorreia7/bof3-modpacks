//! Search is loaded on demand. A project change drops the pending job and its results.
use super::{Tab, all_tabs};
use crate::{Studio, storage::Load};
use rune::Tx;
use std::{rc::Rc, time::Duration};

const FILE: &str = "studio-index.json";

struct Entry {
    label: String,
    route: String,
    text: String,
    title_len: usize,
}

#[derive(Default)]
pub(crate) struct Index(Vec<Entry>);

impl Index {
    fn parse(bytes: &[u8], available: &[Tab]) -> Result<Self, String> {
        if bytes.len() > 32 * 1024 * 1024 {
            return Err("The search catalog exceeds 32 MiB".into());
        }
        let rows: Vec<[String; 4]> =
            serde_json::from_slice(bytes).map_err(|e| format!("Cannot read {FILE} · {e}"))?;
        let mut entries = Vec::with_capacity(rows.len());
        for [title, route, kind, detail] in rows {
            let Some((name, args)) = route.split_once('?') else {
                continue;
            };
            if args.is_empty()
                || route.len() > 1024
                || route.contains('#')
                || !route.bytes().all(|c| c.is_ascii_graphic())
                || !available.iter().any(|t| t.tool().id == name)
                || title.trim().is_empty()
            {
                continue;
            }
            let mut label = format!("{title}   ·   {kind}");
            if !detail.is_empty() {
                label.push_str("   ·   ");
                label.push_str(&detail);
            }
            let mut text = title.to_lowercase();
            let title_len = text.len();
            text.push_str(&format!(" {kind} {detail} {route}").to_lowercase());
            entries.push(Entry {
                label,
                route,
                text,
                title_len,
            });
        }
        Ok(Self(entries))
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn row(&self, i: usize) -> (&str, &str) {
        let entry = &self.0[i];
        (&entry.route, &entry.label)
    }

    /// Keep publication order within each rank. Equal names keep their distinct IDs.
    pub(crate) fn matches(&self, query: &str) -> impl Iterator<Item = usize> {
        let mut groups = [Vec::new(), Vec::new(), Vec::new()];
        if !query.is_empty() {
            let terms: Vec<_> = query.split_whitespace().collect();
            for (i, row) in self.0.iter().enumerate() {
                let title = &row.text[..row.title_len];
                if title == query {
                    groups[0].push(i);
                } else if title.starts_with(query) {
                    groups[1].push(i);
                } else if terms.iter().all(|word| row.text.contains(word)) {
                    groups[2].push(i);
                }
            }
        }
        groups.into_iter().flatten()
    }
}

#[derive(Default)]
pub(super) struct Search {
    ready: Option<Rc<Index>>,
    pending: Option<Load<Index>>,
    error: Option<String>,
}

impl Studio {
    pub(super) fn request_search(&mut self, tx: &mut Tx) {
        let search = &mut self.navigation.search;
        if search.ready.is_some() || search.pending.is_some() || !self.project.has(FILE) {
            return;
        }
        let tabs: Vec<_> = all_tabs().filter(|&t| self.home.available(t)).collect();
        search.error = None;
        search.pending = Some(Load::file(self.project.root.join(FILE), move |bytes| {
            Index::parse(&bytes, &tabs)
        }));
        tx.wake_after(Duration::from_millis(16));
    }

    pub(crate) fn poll_search(&mut self, tx: &mut Tx) -> bool {
        let search = &mut self.navigation.search;
        let Some(job) = search.pending.as_mut() else {
            return false;
        };
        let Some(result) = job.take() else {
            tx.wake_after(Duration::from_millis(16));
            return false;
        };
        search.pending = None;
        match result {
            Ok(data) => search.ready = Some(Rc::new(data)),
            Err(e) => search.error = Some(e),
        }
        self.update_search()
    }

    pub(super) fn update_search(&mut self) -> bool {
        let search = &self.navigation.search;
        self.choice.as_mut().is_some_and(|c| {
            c.assets(
                search.ready.clone(),
                search.pending.is_some(),
                search.error.as_deref(),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_ranks_exact_titles_and_rejects_actions_and_unavailable_tools() {
        let bytes = serde_json::to_vec(&[
            ["Old Inferno", "effects?spell=2", "Ability", "#002"],
            ["Inferno attack", "effects?spell=7", "Ability", "#007"],
            ["Inferno", "effects?spell=93", "Ability", "#093"],
            ["Inferno", "effects?spell=195", "Ability", "#195"],
            [
                "Inferno",
                "data?table=spells&id=93",
                "Game data",
                "Spells · #93",
            ],
            ["Inferno", "pin-a", "Action", ""],
            ["Inferno", "pin-a?asset=x", "Action", ""],
            ["Inferno", "effects?spell=2#sources", "Ability", "#002"],
            ["Élan", "effects?spell=0", "Ability", "#000"],
        ])
        .unwrap();
        let index = Index::parse(&bytes, &[Tab::Effects]).unwrap();
        assert_eq!(index.len(), 5);
        assert_eq!(index.matches("inferno").collect::<Vec<_>>(), [2, 3, 1, 0]);
        assert_eq!(index.matches("#195 inferno").next(), Some(3));
        assert_eq!(index.row(3).0, "effects?spell=195");
        assert_eq!(index.matches("élan").next(), Some(4));
        assert_eq!(index.matches("").next(), None);
        assert!(Index::parse(br#"[["Missing","keys"]]"#, &[]).is_err());
    }
}
