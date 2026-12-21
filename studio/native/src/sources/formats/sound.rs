use super::{Document, Form, Format, Preview, fmt};
use psx_formats::{
    adpcm,
    sep::{Package, Sequence},
    vab::Bank,
};
use std::io::Cursor;

impl Document {
    fn bank(&self) -> Result<(&[u8], &[u8]), String> {
        let (vh, vb) = self.bank_pair(self.slot)?;
        Ok((self.payload(vh)?, self.payload(vb)?))
    }

    pub(super) fn audio_choices(&self) -> Vec<Form> {
        match self.formats[self.slot] {
            Format::CueTable => vec![Form::Cue],
            Format::SepPackage => self
                .payload(self.slot)
                .ok()
                .and_then(|b| Package::parse(b).ok())
                .map(|p| (0..p.sequences.len()).map(Form::Midi).collect())
                .unwrap_or_default(),
            Format::VabHeader => vec![Form::Bank, Form::SoundFont],
            Format::VabBody => {
                let Ok((head, body)) = self.bank() else {
                    return vec![];
                };
                let Ok(bank) = Bank::parse(head, body) else {
                    return vec![];
                };
                bank.vags
                    .iter()
                    .skip(1)
                    .filter(|v| !v.is_empty() && v.frames > 0)
                    .map(|v| Form::Wave(v.index))
                    .collect()
            }
            _ => vec![],
        }
    }

    pub(super) fn sound(&self, form: Form, bytes: &[u8]) -> Result<Preview, String> {
        let mut output = Preview::default();
        match form {
            Form::Wave(n) => {
                let (header, body) = self.bank()?;
                let bank = Bank::parse(header, body).map_err(|e| e.to_string())?;
                let sample = bank.vag(n).map_err(|e| e.to_string())?;
                output.pcm = bank.decode_vag(body, n).map_err(|e| e.to_string())?;
                output.bytes = fmt::vab::vag::pcm_wav(&output.pcm).map_err(|e| e.to_string())?;
                output.detail = format!(
                    "{} samples · 44.1 kHz mono · PCM 16\n{}",
                    sample.frames,
                    if sample.has_loop {
                        format!("Loop {}–{}", sample.loop_start_frame, sample.loop_end_frame)
                    } else {
                        "One shot".into()
                    }
                );
            }
            Form::Bank | Form::SoundFont => {
                let (head, body) = self.bank()?;
                if form == Form::Bank {
                    let bank = Bank::parse(head, body).map_err(|e| e.to_string())?;
                    output.detail = format!(
                        "{} programs · {} sample slots\nOpen the matching body entry to hear or replace individual samples.",
                        bank.playable_programs().count(),
                        bank.vag_count
                    );
                    output.bytes = fmt::vab::standard_file(head, body);
                } else {
                    output.detail = "SoundFont 2 · use in a DAW or the Music editor.".into();
                    output.bytes = fmt::vab::soundfont::export(head, body, self.stem())
                        .map_err(|e| e.to_string())?;
                }
            }
            Form::Cue => {
                output.bytes = bof3_emi::cue::CueTable::decode(bytes)
                    .map_err(|e| e.to_string())?
                    .json()
                    .into_bytes();
            }
            Form::Midi(i) => {
                let package = Package::parse(bytes).map_err(|e| e.to_string())?;
                let seq = package.sequences.get(i).ok_or("Missing sequence.")?;
                output.detail = format!(
                    "{} events · {} PPQN · {:.1} BPM\nStandard MIDI type 0 · sequence ID {}. Enhanced accepts tempo changes only.",
                    seq.events.len(),
                    seq.resolution,
                    60_000_000.0 / f64::from(seq.tempo_us.max(1)),
                    seq.seq_id
                );
                // Music shows prepared disc cues. MIDI authoring remains
                // available here even for silent or unused sequence slots.
                let used = seq.programs_used();
                let programs = self.bank_programs()?;
                if !seq.has_notes() {
                    output
                        .detail
                        .push_str("\nSilent slot · no notes. Export the MIDI to add your own.");
                } else if used & programs == 0 {
                    output.detail.push_str(
                        "\nSilent slot · the local bank has no tones for the requested programs.",
                    );
                }
                let playable = if self.draft.contains(self.slot) {
                    let source = Package::parse(self.source.decoded(self.slot)?)
                        .map_err(|e| e.to_string())?;
                    source
                        .sequences
                        .get(i)
                        .is_some_and(|s| s.programs_used() & programs != 0)
                } else {
                    used & programs != 0
                };
                if playable {
                    output.cue = Some(format!("audio:music:{}#{i}", self.stem()));
                }
                output.bytes = package.to_midi(i).map_err(|e| e.to_string())?;
            }
            _ => return Err("Choose an audio format.".into()),
        }
        Ok(output)
    }

    // Match the player's local-bank test, including multi-bank bosses.
    fn bank_programs(&self) -> Result<u128, String> {
        let mut programs = 0;
        for (i, format) in self.formats.iter().enumerate() {
            if *format != Format::VabHeader {
                continue;
            }
            let (vh, vb) = self.bank_pair(i)?;
            let bank = Bank::parse(self.source.decoded(vh)?, self.source.decoded(vb)?)
                .map_err(|e| e.to_string())?;
            programs |= bank.program_mask();
        }
        Ok(programs)
    }

    pub(super) fn import_wave(&self, number: u32, data: &[u8]) -> Result<Vec<u8>, String> {
        let (header, body) = self.bank()?;
        let bank = Bank::parse(header, body).map_err(|e| e.to_string())?;
        let vag = bank.vag(number).map_err(|e| e.to_string())?;
        let reader = hound::WavReader::new(Cursor::new(data)).map_err(|e| e.to_string())?;
        let spec = reader.spec();
        if spec.sample_rate != psx_formats::VAB_SAMPLE_RATE
            || spec.channels != 1
            || spec.sample_format != hound::SampleFormat::Int
            || spec.bits_per_sample != 16
            || reader.duration() != vag.frames
        {
            return Err(format!(
                "Use exactly {} samples of mono 16-bit PCM at 44.1 kHz.",
                vag.frames
            ));
        }
        let pcm = reader
            .into_samples::<i16>()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        if pcm == bank.decode_vag(body, number).map_err(|e| e.to_string())? {
            return Ok(body.to_vec());
        }
        let mut encoded = adpcm::encode_stream(&pcm);
        let source = bank.vag_bytes(body, number).map_err(|e| e.to_string())?;
        if encoded.len() > source.len() {
            return Err("Audio exceeds its allocated bank slot.".into());
        }
        // WAV carries no SPU block flags. Preserve the loop boundaries, end
        // markers and every block after the played part of this sample.
        for (new, old) in encoded
            .as_chunks_mut::<{ adpcm::BLOCK_BYTES }>()
            .0
            .iter_mut()
            .zip(source.as_chunks::<{ adpcm::BLOCK_BYTES }>().0)
        {
            new[1] = old[1];
        }
        let offset = vag.offset as usize;
        let mut replacement = body.to_vec();
        replacement[offset..offset + encoded.len()].copy_from_slice(&encoded);
        Ok(replacement)
    }
}

pub(super) fn import_midi(base: &[u8], i: usize, data: &[u8]) -> Result<Vec<u8>, String> {
    let mut package = Package::parse(base).map_err(|e| e.to_string())?;
    let sequence = package.sequences.get_mut(i).ok_or("Missing sequence.")?;
    *sequence = Sequence::from_midi(data, sequence.seq_id).map_err(|e| e.to_string())?;
    let bytes = package.encode();
    Package::validate(&bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}
