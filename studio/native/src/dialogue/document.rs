use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Id = (u16, u16);
type Edits = BTreeMap<Id, String>;

#[derive(Deserialize)]
struct Index {
    version: u8,
    banks: Vec<Bank>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Bank {
    area: u16,
    bank_bytes: usize,
    limit: usize,
    messages: Vec<Message>,
}

#[derive(Deserialize)]
pub(super) struct Message {
    slot: u16,
    pub slots: Vec<u16>,
    pub text: String,
    pub editable: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    version: u8,
    changes: Vec<Change>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Change {
    area: u16,
    slot: u16,
    text: String,
}

// Alternating text and immutable commands, including empty text between commands.
pub(super) fn parts(mut text: &str) -> Vec<&str> {
    let mut result = Vec::new();
    while let Some((before, rest)) = text.split_once('{') {
        let Some(end) = rest.find('}') else { break };
        result.push(before);
        let tag = &text[before.len()..];
        result.push(&tag[..end + 2]);
        text = &tag[end + 2..];
    }
    result.push(text);
    result
}

pub(super) fn preview(text: &str) -> String {
    let mut out = String::new();
    for (i, part) in parts(text).into_iter().enumerate() {
        match part {
            _ if i % 2 == 0 => out.push_str(part),
            "{NEWLINE}" => out.push('\n'),
            "{PAGE}" => out.push_str("\n—\n"),
            _ if ["{INSERT:", "{VAR:", "{NUM:", "{CHOICE:", "{LINK:", "{RAW:"]
                .iter()
                .any(|k| part.starts_with(k)) =>
            {
                out.push_str(&format!("[{}]", &part[1..part.len() - 1]));
            }
            _ => {}
        }
    }
    out
}

impl Message {
    fn validate(&self, value: &str) -> Result<(), String> {
        if !self.editable {
            return Err("This message is read-only.".into());
        }
        let chunks = parts(value);
        if chunks.last() != Some(&"")
            || chunks
                .iter()
                .skip(1)
                .step_by(2)
                .ne(parts(&self.text).iter().skip(1).step_by(2))
        {
            return Err("Keep all control codes and their order.".into());
        }
        let plain: String = chunks.iter().step_by(2).copied().collect();
        if plain.trim().is_empty() {
            return Err("Keep some visible dialogue.".into());
        }
        if let Some(ch) = plain
            .chars()
            .find(|c| !c.is_ascii_alphanumeric() && !"(),.?!+，'： -".contains(*c))
        {
            return Err(format!(
                "Unsupported glyph {ch:?}. Use the original alphabet and punctuation."
            ));
        }
        Ok(())
    }
}

pub(super) struct Document {
    pub rows: BTreeMap<Id, Message>,
    pub banks: BTreeMap<u16, (usize, usize)>,
    pub edits: Edits,
    pub saved: Edits,
    history: [Vec<(Id, String)>; 2],
}

impl Document {
    pub fn open(bytes: &[u8]) -> Result<Self, String> {
        let index: Index = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let mut rows = BTreeMap::new();
        let mut banks = BTreeMap::new();
        for b in index.banks {
            if b.bank_bytes > b.limit
                || b.limit > 40960
                || banks.insert(b.area, (b.bank_bytes, b.limit)).is_some()
            {
                return Err("Invalid or duplicate dialogue bank.".into());
            }
            let mut used = BTreeSet::new();
            for m in b.messages {
                if m.slots.first() != Some(&m.slot) || !m.slots.iter().all(|n| used.insert(*n)) {
                    return Err("Invalid or repeated dialogue slot.".into());
                }
                rows.insert((b.area, m.slot), m);
            }
        }
        if index.version != 1 || rows.is_empty() {
            return Err("Expected a version 1 dialogue index.".into());
        }
        Ok(Self {
            rows,
            banks,
            edits: Edits::new(),
            saved: Edits::new(),
            history: Default::default(),
        })
    }

    pub fn clear(&mut self) {
        self.edits.clear();
        self.saved.clear();
        self.history = Default::default();
    }

    pub fn text(&self, key: Id) -> &str {
        self.edits
            .get(&key)
            .unwrap_or_else(|| &self.rows[&key].text)
    }

    pub fn budget(&self, area: u16) -> (isize, isize) {
        let (original, limit) = self.banks[&area];
        let mut used = original as isize;
        for (&key, value) in self.edits.range((area, 0)..=(area, u16::MAX)) {
            used += value.chars().count() as isize - self.rows[&key].text.chars().count() as isize;
        }
        (used, limit as isize)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.edits.is_empty() {
            return Err("Edit a message first.".into());
        }
        let mut previous = None;
        for (&key, value) in &self.edits {
            let (area, slot) = key;
            self.rows[&key]
                .validate(value)
                .map_err(|e| format!("Area {area:03} #{slot} · {e}"))?;
            if previous != Some(area) {
                let (used, limit) = self.budget(area);
                if used > limit {
                    return Err(format!(
                        "Area {area:03} exceeds its bank by {} bytes.",
                        used - limit
                    ));
                }
                previous = Some(area);
            }
        }
        Ok(())
    }

    pub fn import(&mut self, bytes: &[u8]) -> Result<Id, String> {
        let draft: Draft = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if draft.version != 1 {
            return Err("Expected a version 1 dialogue project.".into());
        }
        let mut edits = Edits::new();
        for change in draft.changes {
            let key = (change.area, change.slot);
            let row = self
                .rows
                .get(&key)
                .ok_or("Unknown or shared alias slot. Use the first slot.")?;
            row.validate(&change.text)?;
            if edits.insert(key, change.text).is_some() {
                return Err("Duplicate slot.".into());
            }
        }
        edits.retain(|key, text| self.rows[key].text != *text);
        let first = *edits.keys().next().ok_or("No changed messages.")?;
        self.edits = edits;
        self.saved.clone_from(&self.edits);
        self.history = Default::default();
        Ok(first)
    }

    pub fn export(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        let changes = self
            .edits
            .iter()
            .map(|(&(area, slot), text)| Change {
                area,
                slot,
                text: text.clone(),
            })
            .collect();
        serde_json::to_vec_pretty(&Draft {
            version: 1,
            changes,
        })
        .map_err(|e| e.to_string())
    }

    fn set(&mut self, key: Id, text: String, stack: usize) {
        let old = self.text(key).to_owned();
        if text == self.rows[&key].text {
            self.edits.remove(&key);
        } else {
            self.edits.insert(key, text);
        }
        self.history[stack].push((key, old));
        if self.history[stack].len() > 100 {
            self.history[stack].remove(0);
        }
    }

    pub fn edit(&mut self, key: Id, text: String) {
        if self.rows[&key].editable && text != self.text(key) {
            self.set(key, text, 0);
            self.history[1].clear();
        }
    }

    pub fn step(&mut self, redo: bool) -> Option<Id> {
        let i = usize::from(redo);
        let (key, value) = self.history[i].pop()?;
        self.set(key, value, 1 - i);
        Some(key)
    }
}
