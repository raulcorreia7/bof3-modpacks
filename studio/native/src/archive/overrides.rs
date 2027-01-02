//! Enhanced --asset-pack mounts use SHA-256 of each original entry. Putting the
//! payload in a direct VFS path as well would bypass that source check.
use super::{Archive, Changes, MAX_ARCHIVE};
use bof3_emi::{TYPE_SEP, TYPE_VAB_BODY, TYPE_VAB_HEADER, TYPE_VRAM};
use psx_formats::sep::Package;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::{Cursor, Read, Write};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

#[path = "overrides_catalog.rs"]
mod catalog;
use catalog::Catalog;

const MANIFEST: &str = "assets/entries.toml";
const CATALOG: &str = "assets/catalog.json";
const MAX_PAYLOAD: usize = 512 * 1024;
const MAX_PACK: usize = MAX_ARCHIVE + 2 * MAX_PAYLOAD;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    entries: Vec<Target>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    archive: String,
    entry: usize,
    sha256: String,
    file: String,
}

impl Archive {
    /// Supported entry types in Enhanced. Each replacement is also checked
    /// against its original before being written to a pack or imported.
    pub fn packable(&self, index: usize) -> bool {
        let Some(entry) = self.entries().get(index) else {
            return false;
        };
        let size = entry.size as usize;
        if !(1..=MAX_PAYLOAD).contains(&size) {
            return false;
        }
        match entry.file_type {
            0 => self.field_entry(entry.ram_ptr),
            TYPE_VRAM => size.is_multiple_of(bof3_emi::emi::SECTOR_SIZE as usize),
            TYPE_VAB_BODY => size.is_multiple_of(16) && self.has_bank(entry.ram_ptr),
            TYPE_SEP => {
                self.raw(index)
                    .is_ok_and(|bytes| bytes.starts_with(b"pQES"))
                    && self.has_bank(entry.ram_ptr)
            }
            _ => false,
        }
    }

    fn has_bank(&self, id: u32) -> bool {
        self.entries()
            .iter()
            .enumerate()
            .filter(|(index, entry)| {
                entry.file_type == TYPE_VAB_HEADER
                    && entry.ram_ptr == id
                    && self
                        .raw(*index)
                        .is_ok_and(|bytes| bytes.starts_with(b"pBAV"))
            })
            .count()
            == 1
    }

    fn digest(&self, index: usize) -> Result<String, String> {
        Ok(format!("{:x}", Sha256::digest(self.raw(index)?)))
    }

    fn validate_entry(&self, index: usize, replacement: &[u8]) -> Result<(), String> {
        let original = self.raw(index)?;
        if !self.packable(index) {
            return Err(format!(
                "Enhanced cannot override entry {index}. Export a rebuilt EMI instead."
            ));
        }
        if replacement.len() != original.len() {
            return Err(format!(
                "Entry {index} must stay at {} bytes for Enhanced. Export a rebuilt EMI to resize it.",
                original.len()
            ));
        }
        let entry = &self.entries()[index];
        match entry.file_type {
            0 => self.validate_field(entry.ram_ptr, original, replacement),
            TYPE_SEP => validate_tempo(original, replacement),
            _ => Ok(()),
        }
    }

    pub fn pack(&self, changes: &[(usize, Vec<u8>)]) -> Result<Vec<u8>, String> {
        let edits = self.changed(changes)?;
        if edits.is_empty() {
            return Err("Edit at least one entry before exporting a PK4".into());
        }
        let directory = format!("assets/entries/{}", self.path().to_ascii_lowercase());
        let mut entries = Vec::with_capacity(edits.len());
        for (&index, &replacement) in &edits {
            self.validate_entry(index, replacement)?;
            entries.push(Target {
                archive: self.path().to_owned(),
                entry: index,
                sha256: self.digest(index)?,
                file: format!("{directory}/{index}.bin"),
            });
        }
        let manifest = Manifest { entries };
        let mut catalog = Catalog::new();
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .last_modified_time(zip::DateTime::default())
            .unix_permissions(0o644);
        for entry in &manifest.entries {
            let payload = edits[&entry.entry];
            catalog.add(self, entry, payload);
            zip.start_file(&entry.file, options)
                .map_err(|e| e.to_string())?;
            zip.write_all(payload).map_err(|e| e.to_string())?;
        }
        let manifest = toml::to_string(&manifest).map_err(|e| e.to_string())?;
        zip.start_file(MANIFEST, options)
            .map_err(|e| e.to_string())?;
        zip.write_all(manifest.as_bytes())
            .map_err(|e| e.to_string())?;
        zip.start_file(CATALOG, options)
            .map_err(|e| e.to_string())?;
        serde_json::to_writer(&mut zip, &catalog).map_err(|e| e.to_string())?;
        Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
    }

    /// Import a single-archive asset pack. No member is ever extracted to disk.
    pub fn pack_entries(&self, bytes: &[u8]) -> Result<Changes, String> {
        if bytes.len() > MAX_PACK {
            return Err("This PK4 is too large for a single EMI".into());
        }
        let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        let text = member(&mut zip, MANIFEST, MAX_PAYLOAD)?;
        let text = std::str::from_utf8(&text).map_err(|e| e.to_string())?;
        let manifest: Manifest =
            toml::from_str(text).map_err(|e| format!("Asset manifest · {e}"))?;
        if manifest.entries.is_empty() || manifest.entries.len() > self.entries().len() {
            return Err("Asset manifest has an invalid number of entries".into());
        }
        let mut seen = BTreeSet::new();
        let mut edits = Vec::new();
        let mut expected = zip.index_for_name(CATALOG).map(|_| Catalog::new());
        for target in manifest.entries {
            let index = target.entry;
            if target.archive != self.path() {
                return Err(format!(
                    "This PK4 targets {}. Choose a pack for {} only.",
                    target.archive,
                    self.path()
                ));
            }
            if !seen.insert(index) {
                return Err(format!("Duplicate PK4 entry {index}"));
            }
            if target.sha256 != self.digest(index)? {
                return Err(format!("PK4 source hash mismatch for entry {index}"));
            }
            let payload = member(
                &mut zip,
                &target.file,
                self.raw(index)?.len().min(MAX_PAYLOAD),
            )?;
            self.validate_entry(index, &payload)?;
            if let Some(catalog) = &mut expected {
                catalog.add(self, &target, &payload);
            }
            edits.push((index, payload));
        }
        if let Some(expected) = expected {
            let catalog: Catalog = serde_json::from_slice(&member(&mut zip, CATALOG, MAX_PAYLOAD)?)
                .map_err(|e| format!("Asset catalog · {e}"))?;
            if catalog != expected {
                return Err("Asset catalog does not match the disc or replacement bytes".into());
            }
        }
        edits.sort_unstable_by_key(|(index, _)| *index);
        Ok(edits)
    }
}

fn member(zip: &mut ZipArchive<Cursor<&[u8]>>, path: &str, max: usize) -> Result<Vec<u8>, String> {
    if !path.starts_with("assets/")
        || path.contains('\\')
        || path.split('/').any(|part| matches!(part, "" | "." | ".."))
    {
        return Err("Invalid PK4 asset path".into());
    }
    let file = zip.by_name(path).map_err(|e| format!("{path} · {e}"))?;
    let size = file.size();
    if !file.is_file() || file.encrypted() || size > max as u64 {
        return Err(format!("Invalid or oversized asset {path}"));
    }
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(size + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{path} · {e}"))?;
    if bytes.len() as u64 != size {
        return Err(format!("Wrong asset size for {path}"));
    }
    Ok(bytes)
}

fn validate_tempo(original: &[u8], replacement: &[u8]) -> Result<(), String> {
    let mut allowed = Package::parse(original).map_err(|e| e.to_string())?;
    let edited = Package::parse(replacement).map_err(|e| e.to_string())?;
    if allowed.sequences.len() != 4 || edited.sequences.len() != 4 {
        return Err("Enhanced needs a four-slot SEP".into());
    }
    for (slot, (before, after)) in allowed
        .sequences
        .iter_mut()
        .zip(edited.sequences)
        .enumerate()
    {
        if usize::from(before.seq_id) != slot {
            return Err("Unexpected sequence order".into());
        }
        if before.tempo_us != after.tempo_us && !(250_000..=1_500_000).contains(&after.tempo_us) {
            return Err("Initial tempo must be 40–240 BPM".into());
        }
        before.tempo_us = after.tempo_us;
    }
    if allowed.encode() != replacement {
        return Err("Enhanced only replaces initial tempos in SEP entries".into());
    }
    Ok(())
}
