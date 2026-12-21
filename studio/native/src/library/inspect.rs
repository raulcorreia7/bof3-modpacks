//! Bounded, read-only inspection. Never shell out to evaluate source files.
use super::catalog::Entry;
use std::{
    io::{self, Read},
    path::Path,
};

pub(super) fn preview(path: &Path, row: &Entry) -> io::Result<(String, String)> {
    let bytes = super::files::head(
        path,
        if matches!(row.kind.as_str(), "GPL" | "CLUT") {
            16384
        } else {
            3072
        },
    )?;
    Ok(describe(&bytes, row))
}

pub(super) fn wave(reader: impl Read) -> Result<String, String> {
    let audio = hound::WavReader::new(reader).map_err(|e| e.to_string())?;
    let spec = audio.spec();
    Ok(format!(
        "{:.2} s    ·    {} Hz    ·    {} channels    ·    {} bit",
        audio.duration() as f64 / spec.sample_rate.max(1) as f64,
        spec.sample_rate,
        spec.channels,
        spec.bits_per_sample
    ))
}

pub(super) fn describe(bytes: &[u8], row: &Entry) -> (String, String) {
    if matches!(
        row.kind.as_str(),
        "H" | "BDF"
            | "FNT"
            | "GPL"
            | "TXT"
            | "XML"
            | "CNF"
            | "JSON"
            | "JSONL"
            | "SHA256"
            | "OBJ"
            | "MTL"
    ) {
        let note = if bytes.len() as u64 >= row.bytes {
            "Text preview".to_string()
        } else {
            format!("First {} bytes", bytes.len())
        };
        return (note, String::from_utf8_lossy(bytes).into_owned());
    }
    let heading = properties(&row.kind, bytes, row.bytes);
    let lines = bytes
        .chunks(12)
        .take(16)
        .enumerate()
        .map(|(i, chunk)| {
            let hex = chunk
                .iter()
                .map(|v| format!("{v:02X}"))
                .collect::<Vec<_>>()
                .join(" ");
            format!("{:04X}   {hex}", i * 12)
        })
        .collect::<Vec<_>>();
    (heading, lines.join("\n"))
}

fn properties(kind: &str, d: &[u8], size: u64) -> String {
    let u16 = |n: usize| u16::from_le_bytes([d[n], d[n + 1]]);
    let u32 = |n: usize| u32::from_le_bytes([d[n], d[n + 1], d[n + 2], d[n + 3]]);
    let be = |n: usize| u16::from_be_bytes([d[n], d[n + 1]]);
    if d.starts_with(b"PS-X EXE") && d.len() >= 32 {
        return format!("PS-X program  ·  {} bytes of program data", u32(28));
    }
    if d.starts_with(b"pBAV") && d.len() >= 24 {
        return format!(
            "VAB v{}  ·  {} programs  ·  {} tones  ·  {} samples",
            u32(4),
            u16(18),
            u16(20),
            u16(22)
        );
    }
    if d.starts_with(b"MThd") && d.len() >= 14 {
        return format!(
            "MIDI type {}  ·  {} tracks  ·  {} PPQN",
            be(8),
            be(10),
            be(12)
        );
    }
    if d.starts_with(b"glTF") && d.len() >= 20 {
        return format!("Binary glTF {}  ·  {} bytes of scene JSON", u32(4), u32(12));
    }
    if d.starts_with(b"RIFF") && d.get(8..12) == Some(b"sfbk") {
        return "SoundFont 2  ·  RIFF sample bank".into();
    }
    match kind {
        "EMI" if d.len() >= 4 => format!("EMI archive  ·  {} entries", u32(0)),
        "EMI8" => format!("Audio cues  ·  {} records", size / 4),
        "TIM" if d.len() >= 8 && u32(0) == 16 => {
            format!("PS1 TIM  ·  {} bpp", [4, 8, 16, 24][(u32(4) & 3) as usize])
        }
        "LZ77" if d.len() >= 4 => format!("LZ77  ·  {} decoded bytes", u32(0)),
        "VAG" | "VB" => format!("SPU ADPCM  ·  {} blocks", size / 16),
        "IMG" => format!("VRAM upload  ·  {} 16-bit words", size / 2),
        "CLUT" => format!("PS1 palette  ·  {} color words", size / 2),
        "SEQ" if d.starts_with(b"pQES") => "PlayStation sequence package".into(),
        "STR" if size.is_multiple_of(2336) => format!("XA stream  ·  {} sectors", size / 2336),
        "PCM" => format!(
            "CD audio  ·  44.1 kHz stereo  ·  {:.2} s",
            size as f64 / 176400.
        ),
        _ => format!("{kind}  ·  file header"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wave_header_does_not_require_the_sample_payload() {
        let mut bytes = std::io::Cursor::new(Vec::new());
        let mut writer = hound::WavWriter::new(
            &mut bytes,
            hound::WavSpec {
                channels: 2,
                sample_rate: 22050,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for _ in 0..44100 {
            writer.write_sample(0i16).unwrap();
        }
        writer.finalize().unwrap();
        let data = bytes.into_inner();
        assert_eq!(
            wave(&data[..44]).unwrap(),
            "1.00 s    ·    22050 Hz    ·    2 channels    ·    16 bit"
        );
        assert!(wave(&data[..12]).is_err());
    }

    #[test]
    fn bounded_signatures() {
        assert_eq!(
            properties("MID", b"MThd\0\0\0\x06\0\x01\0\x04\0\x30", 14),
            "MIDI type 1  ·  4 tracks  ·  48 PPQN"
        );
        for (kind, bytes) in [
            ("GLB", b"glTF".as_slice()),
            ("VAB", b"pBAV"),
            ("MID", b"MThd"),
            ("22", b"PS-X EXE"),
            ("TIM", b"\x10\0\0\0"),
            ("SF2", b"RIFF"),
        ] {
            assert!(properties(kind, bytes, 4).ends_with("file header"));
        }
    }
}
