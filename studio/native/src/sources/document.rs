//! Decoded overrides are the only mutable state. A revision shares untouched
//! payloads with its neighbors, including when switching between archives.
use super::{
    catalog::title,
    formats::{Form, Preview},
};
use crate::archive::Archive;
use bof3_formats::{self as formats, Format, RoundTrip, vram::RowUse};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

type Snapshot = BTreeMap<usize, Rc<[u8]>>;
type Edits = Vec<(usize, Vec<u8>)>;

#[derive(Default)]
pub(super) struct Draft {
    current: Snapshot,
    saved: Snapshot,
    undo: VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
}

impl Draft {
    pub fn dirty(&self) -> bool {
        self.current != self.saved
    }

    pub fn len(&self) -> usize {
        self.current.len()
    }

    pub fn contains(&self, slot: usize) -> bool {
        self.current.contains_key(&slot)
    }

    pub fn saved(&mut self) {
        self.saved.clone_from(&self.current);
    }

    pub fn can_step(&self, redo: bool) -> bool {
        if redo {
            !self.redo.is_empty()
        } else {
            !self.undo.is_empty()
        }
    }

    pub fn step(&mut self, redo: bool) {
        if redo {
            if let Some(next) = self.redo.pop() {
                self.undo
                    .push_back(std::mem::replace(&mut self.current, next));
            }
        } else if let Some(previous) = self.undo.pop_back() {
            self.redo
                .push(std::mem::replace(&mut self.current, previous));
        }
    }

    fn changes(&self) -> Edits {
        self.current
            .iter()
            .map(|(slot, bytes)| (*slot, bytes.to_vec()))
            .collect()
    }
}

pub(super) struct Document {
    pub source: Archive,
    pub sizes: Option<formats::sprite::SpriteSizes>,
    pub formats: Vec<Format>,
    pub draft: Draft,
    pub slot: usize,
    pub options: Vec<Form>,
    pub rows: Vec<RowUse>,
    pub suggested: bool,
    pub form: Form,
    pub preview: Result<Preview, String>,
}

impl Document {
    pub fn open(
        source: Archive,
        draft: Draft,
        entry: Option<usize>,
        sizes: Option<formats::sprite::SpriteSizes>,
    ) -> Result<Self, String> {
        let formats: Vec<_> = source
            .entries()
            .iter()
            .enumerate()
            .map(|(i, e)| source.raw(i).map(|p| formats::classify(e, p)))
            .collect::<Result<_, _>>()?;
        let slot = entry
            .or_else(|| formats.iter().position(|f| *f == Format::VramUpload))
            .unwrap_or(0);
        let mut doc = Self {
            source,
            sizes,
            formats,
            draft,
            slot,
            options: vec![],
            rows: vec![],
            suggested: false,
            form: Form::Decoded,
            preview: Err(String::new()),
        };
        doc.select(slot, None)?;
        Ok(doc)
    }

    pub fn stem(&self) -> &str {
        title(self.source.path()).trim_end_matches(".EMI")
    }

    pub fn select(&mut self, slot: usize, form: Option<Form>) -> Result<(), String> {
        if slot >= self.formats.len() {
            return Err(format!("{} has no entry {slot}.", self.stem()));
        }
        self.slot = slot;
        self.rows.clear();
        self.suggested = false;
        self.options = self.choices();
        self.display(
            form.filter(|f| self.options.contains(f))
                .unwrap_or(self.options[0]),
        );
        Ok(())
    }

    pub fn change_view(&mut self, form: Form) {
        let paired = match self.form {
            Form::Sheet(s, p) => form == Form::Timing(s, p),
            Form::Timing(s, p) => form == Form::Sheet(s, p),
            _ => false,
        };
        // A sheet and its JSON describe the same pixels. Switching between
        // them should retain the current pose and skip the expensive export.
        if paired
            && let Ok(preview) = &mut self.preview
            && preview.motion.is_some()
            && let Some(mate) = &mut preview.companion
        {
            std::mem::swap(&mut preview.bytes, mate);
            preview.lines.clear();
            self.form = form;
            self.index_text();
            return;
        }
        self.display(form);
    }

    pub fn display(&mut self, form: Form) {
        self.form = form;
        self.preview = self.render(form);
        self.index_text();
    }

    fn index_text(&mut self) {
        if self.form.text()
            && let Ok(preview) = &mut self.preview
        {
            let mut start = 0;
            for line in preview.bytes.split(|b| *b == b'\n') {
                preview.lines.push(start..start + line.len());
                start += line.len() + 1;
            }
        }
    }

    pub fn refresh(&mut self) {
        // Edits can change the palette, sample count or sequence list.
        let position = self
            .preview
            .as_ref()
            .ok()
            .and_then(|p| p.motion.as_ref())
            .map(|m| m.position());
        let form = self.form;
        let view = match form {
            Form::Timing(s, p) if position.is_some() => Form::Sheet(s, p),
            _ => form,
        };
        if let Err(e) = self.select(self.slot, Some(view)) {
            self.preview = Err(e);
            return;
        }
        if let Some(position) = position
            && let Ok(preview) = &mut self.preview
            && let Some(motion) = &mut preview.motion
        {
            motion.restore(position);
            if view != form {
                self.change_view(form);
            }
        }
    }

    pub fn payload(&self, slot: usize) -> Result<&[u8], String> {
        self.draft
            .current
            .get(&slot)
            .map_or_else(|| self.source.decoded(slot), |bytes| Ok(bytes))
    }

    pub fn apply(&mut self, edits: Edits) -> Result<bool, String> {
        let mut next = self.draft.current.clone();
        let limit = 8 * 1024 * 1024;
        for (i, data) in edits {
            let original = self.source.decoded(i)?;
            if data == original {
                next.remove(&i);
                continue;
            }
            if data.is_empty() || data.len() > limit {
                return Err("Choose a nonempty entry up to 8 MiB.".into());
            }
            next.insert(i, data.into());
        }
        if next == self.draft.current {
            return Ok(false);
        }
        if next.values().map(|v| v.len() as u64).sum::<u64>() > limit as u64 {
            return Err("Edited payloads exceed the archive limit of 8 MiB.".into());
        }
        self.validate(&next)?;
        self.draft.redo.clear();
        self.draft
            .undo
            .push_back(std::mem::replace(&mut self.draft.current, next));
        if self.draft.undo.len() > 24 {
            self.draft.undo.pop_front();
        }
        self.refresh();
        Ok(true)
    }

    fn validate(&self, next: &Snapshot) -> Result<(), String> {
        let payload = |i| {
            next.get(&i)
                .map_or_else(|| self.source.decoded(i), |v| Ok(v.as_ref()))
        };
        for (&slot, data) in next {
            let entry = &self.source.entries()[slot];
            match self.formats[slot].describe().round_trip {
                RoundTrip::Payload(check) => {
                    check(entry, data).map_err(|e| format!("Entry {slot} · {e}"))?
                }
                RoundTrip::Bank => {
                    let (vh, vb) = self.bank_pair(slot)?;
                    formats::vab::check_pair(payload(vh)?, payload(vb)?)
                        .map_err(|e| e.to_string())?;
                }
                RoundTrip::None if self.formats[slot] == Format::CharacterSpritesLz77 => {
                    formats::sprite::decode(data)
                        .map_err(|e| format!("Sprite entry {slot} · {e}"))?;
                }
                RoundTrip::None => {}
            }
        }
        Ok(())
    }

    pub fn bank_pair(&self, slot: usize) -> Result<(usize, usize), String> {
        let entries = self.source.entries();
        let key = entries[slot].ram_ptr;
        let part = |kind| {
            entries
                .iter()
                .position(|e| e.file_type == kind && e.ram_ptr == key)
                .ok_or_else(|| format!("No matching VAB pair for bank {key}."))
        };
        Ok((
            part(bof3_emi::TYPE_VAB_HEADER)?,
            part(bof3_emi::TYPE_VAB_BODY)?,
        ))
    }

    pub fn restore(&mut self) -> Result<bool, String> {
        self.apply(vec![(self.slot, self.source.decoded(self.slot)?.to_vec())])
    }

    pub fn packable(&self) -> bool {
        self.draft.len() > 0 && self.draft.current.keys().all(|&i| self.source.packable(i))
    }

    pub fn rebuild(&self, pack: bool) -> Result<Vec<u8>, String> {
        let changes = self.draft.changes();
        if pack {
            self.source.pack(&changes)
        } else {
            self.source.patched(&changes)
        }
    }

    pub fn merge(&mut self, data: Vec<u8>, pack: bool) -> Result<bool, String> {
        let changes = if pack {
            self.source.pack_entries(&data)?
        } else {
            Archive::parse(self.source.path(), data)?.changes_from(&self.source)?
        };
        self.apply(changes)
    }
}
