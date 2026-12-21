//! MIDI 0/1 input and single-track output. Preserve controller, SysEx and meta events.
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

const LAST_TICK: u32 = 0x0fff_ffff;
const EVENTS: usize = 300_000;
const NOTES_PER_BLOCK: usize = 128;

#[derive(Clone)]
struct Event {
    tick: u32,
    status: u8,
    data: Arc<[u8]>,
}

impl Event {
    fn tempo(&self) -> Option<u32> {
        match (self.status, &*self.data) {
            (255, [81, 3, a, b, c]) => Some(u32::from_be_bytes([0, *a, *b, *c])),
            _ => None,
        }
    }
    fn end(&self) -> bool {
        self.status == 255 && self.data.first() == Some(&47)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Values {
    pub key: u8,
    pub velocity: u8,
    pub tick: u32,
    pub duration: u32,
}

#[derive(Clone)]
pub struct Note {
    on: usize,
    off: Option<usize>,
    pub channel: usize,
    pub program: u8,
    pub level: f32,
    pub pan: f32,
    pub start: f64,
    pub end: f64,
    pub values: Values,
}

#[derive(Clone, Copy, Default)]
pub struct Channel {
    pub mute: bool,
    pub solo: bool,
    pub program: Option<u8>,
}
#[derive(Clone, Copy)]
pub enum Edit {
    Apply,
    Insert,
    Delete,
}

#[derive(Clone)]
pub struct Score {
    events: Vec<Event>,
    pub ppqn: u16,
    pub duration: f64,
    pub notes: Vec<Note>,
    pub note_counts: [usize; 16],
    pub pitch_range: (u8, u8),
    block_ends: Vec<f64>,
    pub channels: [Channel; 16],
    pub speed: u16,
}

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let (bytes, rest) = self.0.split_at_checked(n).ok_or("Truncated MIDI")?;
        self.0 = rest;
        Ok(bytes)
    }
    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn delta(&mut self) -> Result<u32, String> {
        let mut v = 0;
        for _ in 0..4 {
            let b = self.byte()?;
            v = (v << 7) | u32::from(b & 127);
            if b < 128 {
                return Ok(v);
            }
        }
        Err("Invalid MIDI duration".into())
    }
    fn track(&mut self, events: &mut Vec<Event>) -> Result<(), String> {
        let mut tick = 0;
        let mut running = 0;
        while !self.0.is_empty() {
            tick += self.delta()?;
            let status = if self.0.first().is_some_and(|s| *s >= 128) {
                self.byte()?
            } else {
                running
            };
            let before = self.0;
            match status {
                128..=239 => {
                    running = status;
                    let data = self.take(if (192..224).contains(&status) { 1 } else { 2 })?;
                    if data.iter().any(|b| *b >= 128) {
                        return Err("Invalid MIDI value".into());
                    }
                }
                240 | 247 | 255 => {
                    running = 0;
                    if status == 255 {
                        self.byte()?;
                    }
                    let n = self.delta()?;
                    self.take(n as usize)?;
                }
                _ => return Err("Unsupported MIDI status".into()),
            }
            let size = before.len() - self.0.len();
            if events.len() >= EVENTS || tick > LAST_TICK || size > 1_000_000 {
                return Err("MIDI exceeds timeline limits".into());
            }
            events.push(Event {
                tick,
                status,
                data: before[..size].into(),
            });
        }
        Ok(())
    }
}
fn delta(out: &mut Vec<u8>, n: u32) {
    if n >= 128 {
        delta(out, n >> 7);
        *out.last_mut().unwrap() |= 128;
    }
    out.push((n & 127) as u8);
}
fn tempo(out: &mut Vec<u8>, us: u32, speed: u16) {
    let value = ((f64::from(us) * 100. / f64::from(speed)).round() as u32).clamp(1, 0xff_ffff);
    out.extend([255, 81, 3]);
    out.extend_from_slice(&value.to_be_bytes()[1..]);
}
impl Score {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let mut file = Reader(bytes);
        let h = file.take(14)?;
        let tracks = u16::from_be_bytes([h[10], h[11]]);
        let ppqn = u16::from_be_bytes([h[12], h[13]]);
        if &h[..9] != b"MThd\0\0\0\x06\0"
            || h[9] > 1
            || !(1..=256).contains(&tracks)
            || !(1..=32767).contains(&ppqn)
        {
            return Err("Expected format 0 or 1 MIDI with quarter-note timing".into());
        }
        let mut events = vec![];
        for _ in 0..tracks {
            let tag = file.take(8)?;
            if &tag[..4] != b"MTrk" {
                return Err("Missing MIDI track".into());
            }
            let size = u32::from_be_bytes(tag[4..].try_into().unwrap());
            Reader(file.take(size as usize)?).track(&mut events)?;
        }
        if !file.0.is_empty() {
            return Err("Trailing MIDI data".into());
        }
        let mut score = Self {
            events,
            ppqn,
            duration: 0.,
            notes: vec![],
            note_counts: [0; 16],
            pitch_range: (127, 0),
            block_ends: vec![],
            channels: [Channel::default(); 16],
            speed: 100,
        };
        score.timeline()?;
        Ok(score)
    }

    fn timeline(&mut self) -> Result<(), String> {
        self.events.sort_by_key(|e| e.tick);
        self.notes.clear();
        let mut open: BTreeMap<(usize, u8), VecDeque<usize>> = BTreeMap::new();
        let mut program = [0; 16];
        let mut level = [100; 16];
        let mut pan = [64; 16];
        let (mut tick, mut us, mut time) = (0, 500000, 0.);
        for (i, e) in self.events.iter().enumerate() {
            time += f64::from(e.tick - tick) * f64::from(us) / 1e6 / f64::from(self.ppqn);
            tick = e.tick;
            if let Some(t) = e.tempo() {
                us = t.max(1);
            }
            let ch = usize::from(e.status & 15);
            match (e.status >> 4, &*e.data) {
                (12, [p]) => program[ch] = *p,
                (11, [7, v]) => level[ch] = *v,
                (11, [10, v]) => pan[ch] = *v,
                (9, [key, velocity]) if *velocity > 0 => {
                    open.entry((ch, *key))
                        .or_default()
                        .push_back(self.notes.len());
                    self.notes.push(Note {
                        on: i,
                        off: None,
                        channel: ch,
                        program: program[ch],
                        level: f32::from(level[ch]) / 127.,
                        pan: (f32::from(pan[ch]) - 64.) / 64.,
                        start: time,
                        end: time,
                        values: Values {
                            key: *key,
                            velocity: *velocity,
                            tick,
                            duration: 1,
                        },
                    });
                }
                (8 | 9, [key, _]) => {
                    if let Some(idx) = open.get_mut(&(ch, *key)).and_then(VecDeque::pop_front) {
                        let n = &mut self.notes[idx];
                        n.off = Some(i);
                        n.end = time;
                        n.values.duration = (tick - n.values.tick).max(1);
                    }
                }
                _ => {}
            }
        }
        if self.notes.is_empty() || time <= 0. {
            return Err("No timed MIDI notes".into());
        }
        for n in self.notes.iter_mut().filter(|n| n.off.is_none()) {
            n.end = time;
            n.values.duration = (tick - n.values.tick).max(1);
        }
        // Imports and every event edit pass through here. Undo/redo clone the
        // score together with its index. Transport ticks only read the index.
        self.note_counts.fill(0);
        self.pitch_range = (127, 0);
        self.block_ends.clear();
        for block in self.notes.chunks(NOTES_PER_BLOCK) {
            let mut end = 0_f64;
            for n in block {
                self.note_counts[n.channel] += 1;
                self.pitch_range.0 = self.pitch_range.0.min(n.values.key);
                self.pitch_range.1 = self.pitch_range.1.max(n.values.key);
                end = end.max(n.end);
            }
            self.block_ends.push(end);
        }
        self.duration = time;
        Ok(())
    }

    /// Notes are sorted by start time, but their ends can overlap arbitrarily.
    /// Skip a block only when every note in it has already finished.
    pub(super) fn notes_in(&self, start: f64, end: f64) -> impl Iterator<Item = (usize, &Note)> {
        let last = self.notes.partition_point(|n| n.start <= end);
        self.notes[..last]
            .chunks(NOTES_PER_BLOCK)
            .zip(&self.block_ends)
            .enumerate()
            .filter(move |(_, (_, until))| **until >= start)
            .flat_map(move |(block, (notes, _))| {
                notes.iter().enumerate().filter_map(move |(i, n)| {
                    (n.end >= start).then_some((block * NOTES_PER_BLOCK + i, n))
                })
            })
    }

    pub fn history_limit(&self) -> usize {
        (400_000 / (self.events.len() + self.notes.len() * 2)).clamp(1, 32)
    }

    pub fn tempo(&self) -> f64 {
        let us = self
            .events
            .iter()
            .take_while(|e| e.tick == 0)
            .filter_map(Event::tempo)
            .last()
            .unwrap_or(500_000);
        600_000. * f64::from(self.speed) / f64::from(us.max(1))
    }

    pub fn grid(&self, time: f64, division: u16) -> (u32, u32) {
        let (mut tick, mut elapsed, mut us) = (0, 0., 500_000);
        for event in &self.events {
            let Some(tempo) = event.tempo() else { continue };
            let next =
                elapsed + f64::from(event.tick - tick) * f64::from(us) / 1e6 / f64::from(self.ppqn);
            if next > time {
                break;
            }
            elapsed = next;
            tick = event.tick;
            us = tempo.max(1);
        }
        let position =
            f64::from(tick) + (time - elapsed) * 1e6 * f64::from(self.ppqn) / f64::from(us);
        let step = f64::from(self.ppqn) / f64::from(division);
        let nearest = (position / step).round();
        let start = (nearest * step).round() as u32;
        let end = ((nearest + 1.) * step).round() as u32;
        (start, (end - start).max(1))
    }

    pub fn audible(&self, ch: usize) -> bool {
        let c = self.channels[ch];
        !c.mute && (c.solo || !self.channels.iter().any(|c| c.solo))
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = b"MThd\0\0\0\x06\0\0\0\x01".to_vec();
        bytes.extend(self.ppqn.to_be_bytes());
        bytes.extend(b"MTrk\0\0\0\0");
        if self.speed != 100
            && !self
                .events
                .iter()
                .any(|e| e.tick == 0 && e.tempo().is_some())
        {
            bytes.push(0);
            tempo(&mut bytes, 500000, self.speed);
        }
        for (i, c) in self.channels.iter().enumerate() {
            if let Some(program) = c.program {
                bytes.extend([0, 192 + i as u8, program]);
            }
        }
        let mut last = 0;
        for e in &self.events {
            let ch = usize::from(e.status & 15);
            if e.end()
                || (matches!(e.status >> 4, 8..=10) && !self.audible(ch))
                || (e.status >> 4 == 12 && self.channels[ch].program.is_some())
            {
                continue;
            }
            delta(&mut bytes, e.tick - last);
            last = e.tick;
            if let Some(us) = e.tempo() {
                tempo(&mut bytes, us, self.speed);
            } else {
                bytes.push(e.status);
                bytes.extend_from_slice(&e.data);
            }
        }
        delta(&mut bytes, self.events.last().unwrap().tick - last);
        bytes.extend([255, 47, 0]);
        let size = bytes.len() as u32 - 22;
        bytes[18..22].copy_from_slice(&size.to_be_bytes());
        bytes
    }
    pub fn edit(&self, selected: usize, action: Edit, v: Values) -> Result<(Self, usize), String> {
        let n = &self.notes[selected];
        let insert = matches!(action, Edit::Insert);
        let delete = matches!(action, Edit::Delete);
        if delete && self.notes.len() == 1 {
            return Err("Keep at least one note".into());
        }
        if !delete
            && (v.key > 127
                || !(1..128).contains(&v.velocity)
                || v.duration == 0
                || v.tick.saturating_add(v.duration) > LAST_TICK
                || (insert && self.events.len() + 2 > EVENTS))
        {
            return Err("Check pitch, velocity, tick and length".into());
        }
        let moved = insert
            || (n.values.key, n.values.tick, n.values.duration) != (v.key, v.tick, v.duration);
        if moved
            && !delete
            && self.notes.iter().enumerate().any(|(i, m)| {
                (insert || i != selected)
                    && n.channel == m.channel
                    && m.values.key == v.key
                    && m.values.tick < v.tick + v.duration
                    && (m.off.is_none() || m.values.tick + m.values.duration > v.tick)
            })
        {
            return Err("This key is already active on that channel".into());
        }
        let mut next = self.clone();
        let mut index = selected;
        if !delete && !moved {
            next.events[n.on].data = [v.key, v.velocity].into();
        } else {
            if !insert {
                if let Some(off) = n.off {
                    next.events.remove(off);
                }
                next.events.remove(n.on);
            }
            if !delete {
                let ch = n.channel as u8;
                let (status, release) = n
                    .off
                    .map(|i| (self.events[i].status, self.events[i].data[1]))
                    .unwrap_or((128 + ch, 0));
                next.events.insert(
                    0,
                    Event {
                        tick: v.tick + v.duration,
                        status,
                        data: [v.key, release].into(),
                    },
                );
                next.events.push(Event {
                    tick: v.tick,
                    status: 144 + ch,
                    data: [v.key, v.velocity].into(),
                });
                index = self
                    .notes
                    .iter()
                    .enumerate()
                    .filter(|(i, m)| (insert || *i != selected) && m.values.tick <= v.tick)
                    .count();
            }
        }
        next.timeline()?;
        if delete && next.note_counts[n.channel] == 0 {
            next.channels[n.channel] = Channel::default();
        }
        index = index.min(next.notes.len() - 1);
        Ok((next, index))
    }
}
