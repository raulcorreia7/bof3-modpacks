use super::{
    Cue,
    backing::Backing,
    bank::{Bank, wav},
    files::{self, Import, Output},
    midi::{Edit, Score, Values},
    render,
};
use std::path::Path;

pub struct Session {
    pub score: Score,
    pub selected: usize,
    pub fields: [String; 4],
    pub bank: Bank,
    pub sample: usize,
    pub local_bank: Option<String>,
    pub local_midi: Option<String>,
    pub backing: Option<Backing>,
    pub(super) preview: Option<super::preview::Preview>,
    source_bank: Vec<u8>,
    source_midi: Vec<u8>,
    pub undo: Vec<(Score, usize)>,
    pub redo: Vec<(Score, usize)>,
    saved: Vec<u8>,
    pub changed_bank: bool,
    pub changed_midi: bool,
}

impl Session {
    pub fn new(mid: &[u8], sf: Vec<u8>) -> Result<Self, String> {
        let score = Score::parse(mid)?;
        let bank = Bank::parse(sf.clone())?;
        let mut s = Self {
            saved: score.encode(),
            score,
            bank,
            selected: 0,
            sample: 0,
            fields: Default::default(),
            local_bank: None,
            local_midi: None,
            backing: None,
            preview: None,
            source_bank: sf,
            source_midi: mid.to_vec(),
            changed_midi: false,
            changed_bank: false,
            undo: vec![],
            redo: vec![],
        };
        s.select(0);
        Ok(s)
    }
    pub fn dirty(&self) -> bool {
        self.changed_bank || self.changed_midi
    }

    pub fn refresh(&mut self) {
        self.preview = None;
        self.changed_midi = self.saved != self.score.encode();
    }

    pub fn will_discard(&self, kind: Import) -> bool {
        match kind {
            Import::Midi => self.changed_midi,
            Import::Bank => {
                self.changed_bank
                    || (self.changed_midi
                        && self.score.channels.iter().any(|ch| ch.program.is_some()))
            }
            Import::Sample | Import::Backing => false,
        }
    }

    pub fn select(&mut self, i: usize) {
        self.selected = i;
        let n = &self.score.notes[i];
        let v = n.values;
        self.fields = [
            v.key.to_string(),
            v.velocity.to_string(),
            v.tick.to_string(),
            v.duration.to_string(),
        ];
        let program = self.score.channels[n.channel].program.unwrap_or(n.program);
        if let Some(zone) = self
            .bank
            .presets
            .get(&program)
            .and_then(|zones| zones.iter().find(|z| (z.lo..=z.hi).contains(&v.key)))
        {
            self.sample = zone.sample;
        }
    }

    pub fn edit(&mut self, action: Edit) -> Result<(), String> {
        let [key, velocity, tick, duration] = &self.fields;
        let v = if matches!(action, Edit::Delete) {
            self.score.notes[self.selected].values
        } else {
            Values {
                key: key.parse().map_err(|_| "Pitch is 0–127")?,
                velocity: velocity.parse().map_err(|_| "Velocity is 1–127")?,
                tick: tick.parse().map_err(|_| "Use an integer tick")?,
                duration: duration.parse().map_err(|_| "Use a positive tick length")?,
            }
        };
        let (next, i) = self.score.edit(self.selected, action, v)?;
        self.redo.clear();
        // Keep history proportional to the score size, including imported arrangements.
        let limit = self.score.history_limit();
        if self.undo.len() >= limit {
            self.undo.remove(0);
        }
        self.undo
            .push((std::mem::replace(&mut self.score, next), self.selected));
        self.select(i);
        self.refresh();
        Ok(())
    }
    pub fn history(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some((mut score, i)) = from.pop() {
            score.speed = self.score.speed;
            for (i, ch) in score.channels.iter_mut().enumerate() {
                if score.note_counts[i] == 0 {
                    *ch = Default::default();
                } else if self.score.note_counts[i] != 0 {
                    *ch = self.score.channels[i];
                }
            }
            to.push((std::mem::replace(&mut self.score, score), self.selected));
            self.select(i);
            self.refresh();
        }
    }

    pub fn import(&mut self, kind: Import, name: String, data: Vec<u8>) -> Result<(), String> {
        match kind {
            Import::Midi => {
                self.score = Score::parse(&data)?;
                self.local_midi = Some(name);
                self.changed_midi = false;
                self.saved = self.score.encode();
                self.undo.clear();
                self.redo.clear();
                self.select(0);
            }
            Import::Bank => {
                self.bank = Bank::parse(data)?;
                self.local_bank = Some(name);
                self.changed_bank = false;
                self.sample = 0;
                for ch in &mut self.score.channels {
                    ch.program = None;
                }
                self.select(self.selected);
                self.refresh();
            }
            Import::Backing => self.backing = Some(Backing::decode(name, &data)?),
            Import::Sample => {
                self.bank.replace(self.sample, &data)?;
                self.changed_bank = true;
            }
        }
        self.preview = None;
        Ok(())
    }

    pub fn export(
        &mut self,
        root: &Path,
        cue: &Cue,
        output: Output,
        voice: usize,
    ) -> Result<String, String> {
        let stem = cue.short().replace('#', "-");
        let save = |name: String, data: &[u8]| files::save(root, &name, data);
        match output {
            Output::SourceMidi => save(format!("{stem}-source.mid"), &self.source_midi),
            Output::SourceBank => save(format!("{}-source.sf2", cue.bank), &self.source_bank),
            Output::Midi => {
                let bytes = self.score.encode();
                let result = save(format!("{stem}-edit.mid"), &bytes)?;
                self.saved = bytes;
                self.changed_midi = false;
                Ok(result)
            }
            Output::Bank => {
                let result = save(format!("{}-edit.sf2", cue.bank), &self.bank.bytes)?;
                self.changed_bank = false;
                Ok(result)
            }
            Output::Sample => {
                let s = &self.bank.samples[self.sample];
                let name = if self.local_bank.is_some() {
                    format!("sample-{}.wav", self.sample + 1)
                } else {
                    format!("{}-vag{:03}.wav", cue.bank, self.sample_id()?)
                };
                save(name, &wav(&s.data, s.rate, 1)?)
            }
            Output::Mix => {
                let rendered;
                let bytes = if let Some(ready) = self.cached(voice, 0.) {
                    ready
                } else {
                    rendered = render::render(
                        &self.score,
                        &self.bank,
                        voice,
                        0.,
                        None,
                        self.backing.as_ref(),
                    )?;
                    &rendered
                };
                save(
                    format!("{stem}-rehearsal.wav"),
                    &wav(bytes, render::RATE, 2)?,
                )
            }
        }
    }
    pub fn sample_id(&self) -> Result<u32, String> {
        self.bank.samples[self.sample]
            .name
            .strip_prefix("VAG")
            .and_then(|n| n.parse().ok())
            .ok_or_else(|| "Not a game sample".to_string())
    }
}
