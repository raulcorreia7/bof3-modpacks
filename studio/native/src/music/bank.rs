//! PCM SoundFont bank-zero instruments used by prepared VAB banks.
use std::collections::BTreeMap;
use std::io::Cursor;
use std::ops::Range;

pub struct Sample {
    pub name: String,
    pub rate: u32,
    pub root: u8,
    pub repeat: Option<Range<usize>>,
    pub data: Vec<i16>,
    bytes: Range<usize>,
}
pub struct Zone {
    pub sample: usize,
    pub lo: u8,
    pub hi: u8,
    pub root: f32,
    pub gain: f32,
    pub pan: f32,
    pub repeat: bool,
    pub release: f32,
}
pub struct Bank {
    pub bytes: Vec<u8>,
    pub samples: Vec<Sample>,
    pub presets: BTreeMap<u8, Vec<Zone>>,
}
fn word(data: &[u8], i: usize) -> usize {
    u16::from_le_bytes([data[i], data[i + 1]]) as usize
}
fn number(data: &[u8], i: usize) -> usize {
    u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize
}
struct Table<'a> {
    data: &'a [u8],
    stride: usize,
}
impl<'a> Table<'a> {
    fn row(&self, i: usize) -> Result<&'a [u8], String> {
        self.data
            .get(i * self.stride..(i + 1) * self.stride)
            .ok_or_else(|| "Invalid instrument index".into())
    }
    fn span(&self, i: usize, field: usize) -> Result<Range<usize>, String> {
        Ok(word(self.row(i)?, field)..word(self.row(i + 1)?, field))
    }
}
fn chunks(bytes: &[u8]) -> Result<BTreeMap<[u8; 4], Range<usize>>, String> {
    let mut map = BTreeMap::new();
    if bytes.len() < 12
        || bytes.len() > 64 * 1024 * 1024
        || &bytes[..4] != b"RIFF"
        || &bytes[8..12] != b"sfbk"
        || number(bytes, 4) != bytes.len() - 8
    {
        return Err("Expected PCM SoundFont up to 64 MiB".into());
    }
    let mut p = 12;
    let mut end = bytes.len();
    while p < bytes.len() {
        if p == end {
            end = bytes.len();
        }
        if end - p < 8 {
            return Err("Short SoundFont chunk".into());
        }
        let tag = bytes[p..p + 4].try_into().unwrap();
        let size = number(bytes, p + 4);
        p += 8;
        if size > end - p {
            return Err("Truncated SoundFont chunk".into());
        }
        if &tag == b"LIST" && size >= 4 && matches!(&bytes[p..p + 4], b"sdta" | b"pdta") {
            end = p + size;
            p += 4;
        } else {
            map.insert(tag, p..p + size);
            p += size + (size & 1);
            if p > end {
                return Err("Invalid SoundFont padding".into());
            }
        }
    }
    Ok(map)
}
impl Bank {
    pub fn parse(bytes: Vec<u8>) -> Result<Self, String> {
        let chunks = chunks(&bytes)?;
        let table = |id: &[u8; 4], stride: usize| -> Result<Table<'_>, String> {
            let data = &bytes[chunks.get(id).ok_or("Missing SoundFont chunk")?.clone()];
            if data.len() < stride || !data.len().is_multiple_of(stride) {
                return Err("Invalid SoundFont table".into());
            }
            Ok(Table { data, stride })
        };
        let pcm = chunks.get(b"smpl").ok_or("Missing PCM")?;
        let headers = table(b"shdr", 46)?;
        let mut samples = vec![];
        let mut total = 0;
        for i in 0..headers.data.len() / 46 - 1 {
            let h = headers.row(i)?;
            let (a, b, rate) = (number(h, 20), number(h, 24), number(h, 36));
            if b <= a || b > pcm.len() / 2 || !(8000..=96000).contains(&rate) {
                return Err("Invalid PCM sample".into());
            }
            total += b - a;
            if total > 32 * 1024 * 1024 {
                return Err("Oversized sample bank".into());
            }
            let region = pcm.start + 2 * a..pcm.start + 2 * b;
            let name = String::from_utf8_lossy(&h[..20])
                .split('\0')
                .next()
                .unwrap()
                .to_string();
            let (start, end) = (number(h, 28), number(h, 32));
            samples.push(Sample {
                name,
                rate: rate as u32,
                root: h[40],
                repeat: (start >= a && start < end && end <= b).then(|| start - a..end - a),
                data: bytes[region.clone()]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .copied()
                    .map(i16::from_le_bytes)
                    .collect(),
                bytes: region,
            });
        }
        let ph = table(b"phdr", 38)?;
        let pb = table(b"pbag", 4)?;
        let pg = table(b"pgen", 4)?;
        let inst = table(b"inst", 22)?;
        let ib = table(b"ibag", 4)?;
        let ig = table(b"igen", 4)?;
        let mut presets: BTreeMap<u8, Vec<Zone>> = BTreeMap::new();
        let mut visits = 0;
        let mut visit = || -> Result<(), String> {
            visits += 1;
            if visits > 1_000_000 {
                return Err("Excessive SoundFont zone count".into());
            }
            Ok(())
        };
        for p in 0..ph.data.len() / 38 - 1 {
            let header = ph.row(p)?;
            let program = word(header, 20);
            if word(header, 22) != 0 || program > 127 {
                continue;
            }
            for b in ph.span(p, 24)? {
                visit()?;
                for g in pb.span(b, 0)? {
                    visit()?;
                    let set = pg.row(g)?;
                    if word(set, 0) != 41 {
                        continue;
                    }
                    for z in inst.span(word(set, 2), 20)? {
                        visit()?;
                        let mut params = [None; 61];
                        for j in ib.span(z, 0)? {
                            visit()?;
                            let op = ig.row(j)?;
                            if let Some(slot) = params.get_mut(word(op, 0)) {
                                *slot = Some(word(op, 2) as i16);
                            }
                        }
                        let Some(id) = params[53] else { continue };
                        let sample = id as u16 as usize;
                        let s = samples.get(sample).ok_or("Missing instrument sample")?;
                        let [lo, hi] = params[43].unwrap_or(0x7f00).to_le_bytes();
                        let get = |i: usize| f32::from(params[i].unwrap_or_default());
                        let zone = Zone {
                            sample,
                            lo,
                            hi,
                            root: f32::from(params[58].unwrap_or(i16::from(s.root)))
                                - get(51)
                                - get(52) / 100.,
                            gain: 10_f32.powf(-get(48).clamp(0., 1440.) / 200.),
                            pan: get(17) / 500.,
                            repeat: params[54].unwrap_or_default() & 1 != 0,
                            release: 2_f32
                                .powf(f32::from(params[38].unwrap_or(-4000)) / 1200.)
                                .clamp(0.02, 1.),
                        };
                        presets.entry(program as u8).or_default().push(zone);
                    }
                }
            }
        }
        if presets.is_empty() {
            return Err("No bank-zero instruments".into());
        }
        Ok(Self {
            bytes,
            samples,
            presets,
        })
    }

    pub fn replace(&mut self, index: usize, bytes: &[u8]) -> Result<(), String> {
        let sample = &mut self.samples[index];
        let mut reader = hound::WavReader::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        let spec = reader.spec();
        if spec.channels != 1
            || spec.sample_rate != sample.rate
            || spec.bits_per_sample != 16
            || reader.len() as usize != sample.data.len()
        {
            return Err(format!(
                "Use mono PCM16 at {} Hz with {} frames",
                sample.rate,
                sample.data.len()
            ));
        }
        let pcm = reader
            .samples::<i16>()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let region = sample.bytes.clone();
        for (frame, x) in self.bytes[region.clone()]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(&pcm)
        {
            *frame = x.to_le_bytes();
        }
        // SoundFont headers may share a span of PCM. Audition the same data we export.
        for other in &mut self.samples {
            let start = region.start.max(other.bytes.start);
            let end = region.end.min(other.bytes.end);
            if start >= end {
                continue;
            }
            let target = (start - other.bytes.start) / 2;
            let source = (start - region.start) / 2;
            let len = (end - start) / 2;
            other.data[target..target + len].copy_from_slice(&pcm[source..source + len]);
        }
        Ok(())
    }
}
pub(super) use crate::media::recording::wav;
