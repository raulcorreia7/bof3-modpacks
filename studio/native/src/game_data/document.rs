//! A cell stores text while it is being edited. Only validated integer
//! differences cross the JSON boundary.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Deserialize)]
struct Catalog {
    version: u32,
    tables: Vec<Table>,
}

#[derive(Deserialize)]
pub struct Table {
    pub id: String,
    pub label: String,
    pub fields: Vec<Field>,
    pub rows: Vec<Row>,
}

#[derive(Deserialize)]
pub struct Row {
    pub id: u32,
    pub name: String,
    pub area: Option<u32>,
    pub values: BTreeMap<String, i64>,
}

impl Row {
    pub fn location(&self) -> String {
        self.area.map_or_else(
            || format!("#{:03}", self.id),
            |area| format!("Area {area:03} · #{:03}", self.id),
        )
    }
}

#[derive(Deserialize)]
pub struct Field {
    pub id: String,
    pub label: String,
    pub min: i64,
    pub max: i64,
    pub description: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Portable {
    version: u32,
    id: String,
    name: String,
    changes: Vec<Change>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Change {
    table: String,
    id: u32,
    #[serde(
        default,
        deserialize_with = "area",
        skip_serializing_if = "Option::is_none"
    )]
    area: Option<u32>,
    #[serde(deserialize_with = "unique_fields")]
    fields: BTreeMap<String, i64>,
}

fn area<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Option<u32>, D::Error> {
    u32::deserialize(input).map(Some)
}

fn unique_fields<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<BTreeMap<String, i64>, D::Error> {
    struct Fields;
    impl<'de> serde::de::Visitor<'de> for Fields {
        type Value = BTreeMap<String, i64>;
        fn expecting(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
            out.write_str("integer fields")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> Result<Self::Value, A::Error> {
            let mut fields = BTreeMap::new();
            while let Some((key, value)) = map.next_entry()? {
                if fields.insert(key, value).is_some() {
                    return Err(serde::de::Error::custom("Duplicate field"));
                }
            }
            Ok(fields)
        }
    }
    input.deserialize_map(Fields)
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Cell {
    pub table: usize,
    pub row: usize,
    pub field: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Id,
    Name,
    Value(Cell),
}

#[derive(Clone, PartialEq, Eq)]
pub struct Draft {
    pub name: String,
    pub id: String,
    pub values: BTreeMap<Cell, String>,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            name: "My mod".into(),
            id: "my-mod".into(),
            values: BTreeMap::new(),
        }
    }
}

impl Draft {
    fn check_identity(&self) -> Result<(), String> {
        if self.id.len() > 128
            || self.id.split('-').any(|part| {
                part.is_empty()
                    || !part
                        .bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            })
        {
            return Err("Use lowercase words or digits separated by single dashes for the pack ID (128 bytes max).".into());
        }
        if self.name.is_empty()
            || self.name.trim() != self.name
            || self.name.len() > 128
            || self
                .name
                .chars()
                .any(|c| c.is_control() || (c.is_whitespace() && c != ' '))
        {
            return Err("Use a printable pack name of 1–128 UTF-8 bytes.".into());
        }
        Ok(())
    }
}

enum Edit {
    Text(Target, String),
    Replace(Draft),
}

pub struct Document {
    pub tables: Vec<Table>,
    pub draft: Draft,
    saved: Draft,
    undo: VecDeque<Edit>,
    redo: Vec<Edit>,
    typing: Option<Target>,
}

impl Document {
    pub fn open(bytes: &[u8]) -> Result<Self, String> {
        let catalog: Catalog = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if catalog.version != 1 || catalog.tables.is_empty() {
            return Err("Expected a version 1 catalog with at least one table.".into());
        }
        let mut names = BTreeSet::new();
        for table in &catalog.tables {
            if table.id.is_empty() || !names.insert(&table.id) || table.fields.is_empty() {
                return Err(format!("Invalid or duplicate table {}", table.id));
            }
            let mut ids = BTreeSet::new();
            let mut fields = BTreeSet::new();
            for f in &table.fields {
                if f.id.is_empty() || !fields.insert(&f.id) || f.min > f.max {
                    return Err(format!("Invalid field {}.{}", table.id, f.id));
                }
            }
            for row in &table.rows {
                if !ids.insert((row.area, row.id))
                    || table.fields.iter().any(|f| {
                        row.values
                            .get(&f.id)
                            .is_none_or(|v| !(f.min..=f.max).contains(v))
                    })
                {
                    return Err(format!(
                        "Invalid or duplicate {} row {}",
                        table.id,
                        row.location()
                    ));
                }
            }
        }
        Ok(Self {
            tables: catalog.tables,
            draft: Draft::default(),
            saved: Draft::default(),
            undo: VecDeque::new(),
            redo: vec![],
            typing: None,
        })
    }

    pub fn dirty(&self) -> bool {
        self.saved != self.draft
    }

    pub fn saved(&mut self) {
        self.saved = self.draft.clone();
        self.typing = None;
    }

    pub fn source(&self, cell: Cell) -> (&Table, &Row, &Field) {
        let table = &self.tables[cell.table];
        (table, &table.rows[cell.row], &table.fields[cell.field])
    }

    pub fn original(&self, cell: Cell) -> i64 {
        let (_, row, field) = self.source(cell);
        row.values[&field.id]
    }

    pub fn text(&self, cell: Cell) -> String {
        self.draft
            .values
            .get(&cell)
            .cloned()
            .unwrap_or_else(|| self.original(cell).to_string())
    }

    fn apply(&mut self, edit: Edit) -> Edit {
        let (target, value) = match edit {
            Edit::Text(key, value) => (key, value),
            Edit::Replace(draft) => {
                return Edit::Replace(std::mem::replace(&mut self.draft, draft));
            }
        };
        let previous = match target {
            Target::Name => std::mem::replace(&mut self.draft.name, value),
            Target::Id => std::mem::replace(&mut self.draft.id, value),
            Target::Value(cell) => {
                let old = self.text(cell);
                if value.parse().ok() == Some(self.original(cell)) {
                    self.draft.values.remove(&cell);
                } else {
                    self.draft.values.insert(cell, value);
                }
                old
            }
        };
        Edit::Text(target, previous)
    }

    fn record(&mut self, edit: Edit) {
        self.redo.clear();
        let previous = self.apply(edit);
        let target = match previous {
            Edit::Text(t, _) => Some(t),
            Edit::Replace(_) => None,
        };
        if target.is_none() || self.typing != target {
            if self.undo.len() == 256 {
                self.undo.pop_front();
            }
            self.undo.push_back(previous);
        }
        self.typing = target;
    }

    pub fn change(&mut self, target: Target, text: String) {
        self.record(Edit::Text(target, text));
    }

    pub fn reset(&mut self, cell: Cell) {
        self.typing = None;
        self.change(Target::Value(cell), self.original(cell).to_string());
        self.typing = None;
    }

    pub fn row_edited(&self, table: usize, row: usize) -> bool {
        let start = Cell {
            table,
            row,
            field: 0,
        };
        let end = Cell {
            field: usize::MAX,
            ..start
        };
        self.draft.values.range(start..=end).next().is_some()
    }

    pub fn revert(&mut self, row: Option<(usize, usize)>) {
        let mut next = self.draft.clone();
        next.values
            .retain(|cell, _| row.is_some_and(|id| id != (cell.table, cell.row)));
        if next != self.draft {
            self.record(Edit::Replace(next));
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn clear(&mut self) {
        if self.draft != Draft::default() {
            self.record(Edit::Replace(Draft::default()));
        }
        self.saved();
    }

    pub fn undo(&mut self) {
        if let Some(edit) = self.undo.pop_back() {
            let next = self.apply(edit);
            self.redo.push(next);
            self.typing = None;
        }
    }

    pub fn redo(&mut self) {
        if let Some(edit) = self.redo.pop() {
            let next = self.apply(edit);
            self.undo.push_back(next);
            self.typing = None;
        }
    }

    // A shop item's legal ID depends on the category in the same slot.
    // Read the complete draft, including category-only edits.
    fn value(&self, draft: &Draft, cell: Cell) -> Option<i64> {
        match draft.values.get(&cell) {
            Some(text) => text.parse().ok(),
            None => Some(self.original(cell)),
        }
    }

    pub fn maximum(&self, draft: &Draft, cell: Cell) -> i64 {
        let (table, _, field) = self.source(cell);
        if table.id == "shops"
            && let Some(suffix) = field.id.strip_prefix("item")
        {
            let count = table
                .fields
                .iter()
                .position(|f| f.id == "count")
                .and_then(|field| self.value(draft, Cell { field, ..cell }))
                .unwrap_or_default();
            if !matches!(suffix.parse::<i64>(), Ok(slot) if slot <= count) {
                return field.max;
            }
            let category = format!("category{suffix}");
            if let Some(field) = table.fields.iter().position(|f| f.id == category)
                && let Some(index) = self.value(draft, Cell { field, ..cell })
                && let Some(max) = [91, 82, 67, 51, 15].get(index as usize)
            {
                return *max;
            }
        }
        field.max
    }

    fn portable(&self, draft: &Draft) -> Result<Portable, String> {
        draft.check_identity()?;
        let mut rows = BTreeMap::new();
        for &cell in draft.values.keys() {
            let (table, row, field) = self.source(cell);
            let max = self.maximum(draft, cell);
            let value = self
                .value(draft, cell)
                .filter(|v| (field.min..=max).contains(v))
                .ok_or_else(|| {
                    format!(
                        "{} · {} · {} must be an integer from {} to {max}.",
                        table.label,
                        row.location(),
                        field.label,
                        field.min
                    )
                })?;
            let entry = rows
                .entry((cell.table, cell.row))
                .or_insert_with(|| Change {
                    table: table.id.clone(),
                    id: row.id,
                    area: row.area,
                    fields: BTreeMap::new(),
                });
            entry.fields.insert(field.id.clone(), value);
        }
        // The growth table packs two adjacent statistics in each byte.
        let global = rows
            .values()
            .filter(|row| row.area.is_none())
            .map(|row| {
                let paired = [("power", "defense"), ("agility", "intelligence")]
                    .iter()
                    .filter(|(a, b)| {
                        row.table == "growth"
                            && row.fields.contains_key(*a)
                            && row.fields.contains_key(*b)
                    })
                    .count();
                row.fields.len() - paired
            })
            .sum::<usize>();
        if global > 1024 {
            return Err("A pack supports at most 1,024 global writes.".into());
        }
        if rows.is_empty() {
            return Err("Change at least one value before saving or exporting.".into());
        }
        for &(table, row) in rows.keys().filter(|(t, _)| self.tables[*t].id == "shops") {
            for (field, f) in self.tables[table].fields.iter().enumerate() {
                let cell = Cell { table, row, field };
                if self
                    .value(draft, cell)
                    .is_some_and(|v| v > self.maximum(draft, cell))
                {
                    return Err(format!(
                        "{} · {} is out of range for this category.",
                        self.tables[table].rows[row].name, f.label
                    ));
                }
            }
        }
        Ok(Portable {
            version: 1,
            id: draft.id.clone(),
            name: draft.name.clone(),
            changes: rows.into_values().collect(),
        })
    }

    pub fn json(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec_pretty(&self.portable(&self.draft)?).map_err(|e| e.to_string())
    }

    pub fn import(&mut self, bytes: &[u8]) -> Result<(), String> {
        let source: Portable = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if source.version != 1 {
            return Err("Expected a version 1 game data draft.".into());
        }
        let mut draft = Draft {
            id: source.id,
            name: source.name,
            values: BTreeMap::new(),
        };
        let mut seen = BTreeSet::new();
        for change in source.changes {
            let t = self
                .tables
                .iter()
                .position(|t| t.id == change.table)
                .ok_or_else(|| format!("Unknown table {}", change.table))?;
            let table = &self.tables[t];
            let r = table
                .rows
                .iter()
                .position(|r| r.id == change.id && r.area == change.area)
                .ok_or_else(|| format!("Unknown row or area in {} #{}", table.id, change.id))?;
            if !seen.insert((t, r)) || change.fields.is_empty() {
                return Err(format!(
                    "Duplicate or empty change in {} #{}",
                    table.id, change.id
                ));
            }
            for (field, value) in change.fields {
                let f = table
                    .fields
                    .iter()
                    .position(|f| f.id == field)
                    .ok_or_else(|| format!("Unknown field {field}"))?;
                let cell = Cell {
                    table: t,
                    row: r,
                    field: f,
                };
                if value == self.original(cell) {
                    return Err(format!("{field} already has the source value."));
                }
                draft.values.insert(cell, value.to_string());
            }
        }
        self.portable(&draft)?;
        self.record(Edit::Replace(draft));
        self.saved();
        Ok(())
    }
}
