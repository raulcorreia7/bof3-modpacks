//! Stereo rehearsal mix. Rendering is independent of the listening volume.
use super::{
    backing::Backing,
    bank::{Bank, Zone},
    midi::{Note, Score},
};
pub const RATE: u32 = 32000;
pub const VOICES: [&str; 5] = ["SoundFont", "Sine", "Triangle", "Square", "Saw"];

// A step can never visit more than this many frames, even for sustained
// samples. The transport yields between steps. File export runs to completion.
const BLOCK: usize = 8192;

pub(super) struct Mixer {
    data: Vec<[f32; 2]>,
    work: usize,
    offset: f64,
    speed: f64,
    mode: usize,
    solo: bool,
    notes: std::ops::Range<usize>,
    zone: usize,
    continuation: Option<(usize, f64)>,
    scanned: usize,
    backing_phase: Option<f64>,
    peak: f32,
    pcm: Vec<i16>,
}

impl Mixer {
    pub fn new(
        score: &Score,
        mode: usize,
        offset: f64,
        selected: Option<usize>,
    ) -> Result<Self, String> {
        let speed = f64::from(score.speed) / 100.;
        let length = selected.map_or((score.duration - offset) / speed, |i| {
            ((score.notes[i].end - score.notes[i].start) / speed + 0.15).clamp(0.15, 1.5)
        });
        if !(0.0..=660.).contains(&length) {
            return Err("Rehearsal limit is 11 minutes. Increase tempo or seek later.".into());
        }
        Ok(Self {
            data: vec![[0., 0.]; ((length * RATE as f64).ceil() as usize).max(1)],
            work: 0,
            offset,
            speed,
            mode,
            solo: selected.is_some(),
            notes: selected.map_or(0..score.notes.len(), |i| i..i + 1),
            zone: 0,
            continuation: None,
            scanned: 0,
            backing_phase: None,
            peak: 0.,
            pcm: Vec::new(),
        })
    }

    pub fn ready(&self) -> bool {
        self.data.is_empty()
    }

    pub fn covers(&self, mode: usize, from: f64) -> bool {
        self.mode == mode && from >= self.offset
    }

    #[cfg(target_arch = "wasm32")]
    pub fn origin(&self) -> f64 {
        self.offset
    }

    pub fn samples(&self, from: f64) -> Option<&[i16]> {
        if !self.ready() || from < self.offset {
            return None;
        }
        let frame = (((from - self.offset) / self.speed) * f64::from(RATE)).round() as usize;
        Some(&self.pcm[frame.min(self.pcm.len() / 2 - 1) * 2..])
    }

    /// Process one layer of a note, one block of a long layer, or one
    /// normalization block. Preserve the phase and global peak across steps.
    pub fn step(
        &mut self,
        score: &Score,
        bank: &Bank,
        backing: Option<&Backing>,
    ) -> Result<(), String> {
        if !self.notes.is_empty() {
            let n = &score.notes[self.notes.start];
            if score.audible(n.channel) && n.end + self.speed >= self.offset {
                if self.mode == 0 {
                    let program = score.channels[n.channel].program.unwrap_or(n.program);
                    if let Some(zone) = bank
                        .presets
                        .get(&program)
                        .and_then(|zones| zones.get(self.zone))
                    {
                        if (zone.lo..=zone.hi).contains(&n.values.key) {
                            self.voice(n, bank, Some(zone))?;
                        }
                        if self.continuation.is_none() {
                            self.zone += 1;
                        }
                        return Ok(());
                    }
                } else {
                    self.voice(n, bank, None)?;
                    if self.continuation.is_some() {
                        return Ok(());
                    }
                }
            }
            self.notes.start += 1;
            self.zone = 0;
        } else if self.scanned < self.data.len() {
            let end = (self.scanned + BLOCK).min(self.data.len());
            let block = &mut self.data[self.scanned..end];
            if !self.solo
                && let Some(backing) = backing
            {
                let phase = self
                    .backing_phase
                    .get_or_insert(self.offset * f64::from(backing.samples.rate));
                backing.mix_into(block, phase, self.speed);
            }
            self.peak = block
                .iter()
                .flatten()
                .map(|x| x.abs())
                .fold(self.peak, f32::max);
            self.scanned = end;
        } else if !self.ready() {
            if self.peak == 0. {
                return Err(
                    "Silent mix. Check mute, program, position or choose a synth voice.".into(),
                );
            }
            if self.pcm.is_empty() {
                self.pcm.reserve_exact(self.data.len() * 2);
            }
            let scale = 30_000. / self.peak.max(1.);
            let start = self.pcm.len() / 2;
            let end = (start + BLOCK).min(self.data.len());
            self.pcm.extend(
                self.data[start..end]
                    .iter()
                    .flatten()
                    .map(|v| (v * scale).round() as i16),
            );
            if end == self.data.len() {
                self.data = Vec::new();
            }
        }
        Ok(())
    }

    fn voice(&mut self, n: &Note, bank: &Bank, zone: Option<&Zone>) -> Result<(), String> {
        let hz = RATE as f64;
        let start = (((n.start - self.offset) / self.speed) * hz).round() as i64;
        let hold = (((n.end - n.start) / self.speed).max(0.005) * hz).round() as i64;
        let tail = (zone.map_or(0.06, |z| z.release) * RATE as f32) as i64;
        let end = (start + hold + tail).clamp(0, self.data.len() as i64) as usize;
        let begin = start.max(0) as usize;
        if end <= begin {
            return Ok(());
        }
        if self.continuation.is_none() {
            self.work += end - begin;
            if self.work > 180_000_000 {
                return Err("Rehearsal exceeds the polyphony budget".into());
            }
        }
        let key = f64::from(n.values.key);
        let pan = (n.pan + zone.map_or(0., |z| z.pan)).clamp(-1., 1.);
        let level = n.level * f32::from(n.values.velocity) / 127. * zone.map_or(0.19, |z| z.gain);
        let (right, left) = ((pan + 1.) * std::f32::consts::FRAC_PI_4).sin_cos();
        let sample = zone.map(|z| &bank.samples[z.sample]);
        let step = match (sample, zone) {
            (Some(s), Some(z)) => {
                f64::from(s.rate) / hz
                    * 2_f64.powf(((key - f64::from(z.root)) / 12.).clamp(-16., 16.))
            }
            _ => 440. / hz * 2_f64.powf((key - 69.) / 12.),
        };
        let repeat = sample
            .and_then(|s| s.repeat.as_ref())
            .filter(|_| zone.is_some_and(|z| z.repeat));
        let (begin, mut phase) = self
            .continuation
            .take()
            .unwrap_or((begin, (begin as i64 - start) as f64 * step));
        let limit = (begin + BLOCK).min(end);
        for (i, pair) in self.data[begin..limit].iter_mut().enumerate() {
            let frame = (i + begin) as i64 - start;
            let amplitude = if frame < hold {
                (frame as f32 / (0.005 * RATE as f32)).min(1.)
            } else {
                1. - (frame - hold) as f32 / tail as f32
            };
            let value = if let Some(s) = sample {
                if let Some(r) = repeat
                    && phase >= r.end as f64
                {
                    phase = r.start as f64 + (phase - r.start as f64) % r.len() as f64;
                }
                let index = phase as usize;
                if index >= s.data.len() {
                    return Ok(());
                }
                let next = if let Some(r) = repeat
                    && index + 1 >= r.end
                {
                    r.start
                } else {
                    (index + 1).min(s.data.len() - 1)
                };
                let a = f32::from(s.data[index]);
                let b = f32::from(s.data[next]);
                (a + (b - a) * phase.fract() as f32) / 32768.
            } else {
                let p = phase.fract() as f32;
                match self.mode {
                    1 => (std::f32::consts::TAU * p).sin(),
                    2 => 1. - 4. * (p - 0.5).abs(),
                    3 => {
                        if p < 0.5 {
                            1.
                        } else {
                            -1.
                        }
                    }
                    _ => 2. * p - 1.,
                }
            };
            let x = value * amplitude * level;
            pair[0] += x * left;
            pair[1] += x * right;
            phase += step;
        }
        if limit < end {
            self.continuation = Some((limit, phase));
        }
        Ok(())
    }
}

pub fn render(
    score: &Score,
    bank: &Bank,
    mode: usize,
    offset: f64,
    selected: Option<usize>,
    backing: Option<&Backing>,
) -> Result<Vec<i16>, String> {
    let mut m = Mixer::new(score, mode, offset, selected)?;
    while !m.ready() {
        m.step(score, bank, backing)?;
    }
    Ok(m.pcm)
}
