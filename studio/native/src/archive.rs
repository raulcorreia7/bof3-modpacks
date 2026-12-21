//! Disc-relative inputs and lossless EMI editing for the file browser and field editor.
//! All changes address decoded entries. Only explicit exports produce output bytes.
mod disc;
mod exits;
mod field;
mod overrides;
#[cfg(test)]
mod tests;

pub(crate) use disc::validate as validate_disc_path;
pub use disc::{File, files, path, read};
pub(crate) use exits::*;
use field::AreaLoad;
pub(crate) use field::{ENCOUNTERS, MAP, SCENES, SCRIPTS, check_step};

use bof3_emi::{Entry, TYPE_LZ77, lz77};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::OnceLock;

const MAX_ARCHIVE: usize = 8 * 1024 * 1024;
const MAX_COMPRESSED: usize = 512 * 1024;
type Changes = Vec<(usize, Vec<u8>)>;

#[derive(Debug)]
pub struct Archive {
    name: String,
    data: Vec<u8>,
    table: bof3_emi::Archive,
    load: Option<AreaLoad>,
    decoded: Vec<OnceLock<Result<Vec<u8>, String>>>,
}

impl Archive {
    pub fn parse(name: &str, bytes: Vec<u8>) -> Result<Self, String> {
        disc::validate(name)?;
        if !name.starts_with("BIN/") || !name.ends_with(".EMI") {
            return Err("Choose an EMI archive under BIN".into());
        }
        if bytes.len() > MAX_ARCHIVE
            || !bytes
                .len()
                .is_multiple_of(bof3_emi::emi::SECTOR_SIZE as usize)
        {
            return Err("Expected a sector-aligned EMI up to 8 MiB".into());
        }
        let table = bof3_emi::Archive::parse(&bytes).map_err(|e| format!("{name} · {e}"))?;
        if table.entries().is_empty() {
            return Err(format!("{name} has no entries"));
        }
        let decoded = table.entries().iter().map(|_| OnceLock::new()).collect();
        Ok(Self {
            name: name.to_owned(),
            data: bytes,
            table,
            load: None,
            decoded,
        })
    }

    pub fn path(&self) -> &str {
        &self.name
    }

    pub fn entries(&self) -> &[Entry] {
        self.table.entries()
    }

    pub fn bytes(&self) -> &[u8] {
        &self.data
    }

    pub fn raw(&self, index: usize) -> Result<&[u8], String> {
        self.table
            .payload(&self.data, index)
            .map_err(|e| e.to_string())
    }

    pub fn decoded(&self, index: usize) -> Result<&[u8], String> {
        let bytes = self.raw(index)?;
        if self.entries()[index].file_type != TYPE_LZ77 {
            return Ok(bytes);
        }
        self.decoded[index]
            .get_or_init(|| {
                // Bound imported streams before calling the shared codec, which expands
                // back-references before checking its declared output length.
                if bytes.len() > MAX_COMPRESSED
                    || bytes.len() < lz77::HEADER
                    || psx_formats::bytes::u32_le(bytes, 0) as usize > MAX_ARCHIVE
                {
                    return Err(format!("Entry {index} exceeds the LZ77 size limit"));
                }
                lz77::decode(bytes).map_err(|e| format!("Entry {index} · {e}"))
            })
            .as_deref()
            .map_err(Clone::clone)
    }

    fn changed<'a>(
        &self,
        changes: &'a [(usize, Vec<u8>)],
    ) -> Result<BTreeMap<usize, &'a [u8]>, String> {
        let mut edits = BTreeMap::new();
        let mut total = 0usize;
        for (index, replacement) in changes {
            if replacement.len() > MAX_ARCHIVE - total {
                return Err("Edited payloads exceed 8 MiB".into());
            }
            total += replacement.len();
            if edits.insert(*index, replacement.as_slice()).is_some() {
                return Err(format!("Duplicate edit for entry {index}"));
            }
        }
        // Never re-encode unchanged LZ77 streams. The retail encoder has
        // multiple equivalent representations for the same decoded bytes.
        for (index, replacement) in changes {
            if replacement == self.decoded(*index)? {
                edits.remove(index);
            }
        }
        Ok(edits)
    }

    /// Rebuild a standalone archive. Sector offsets and first words follow edits.
    pub fn patched(&self, changes: &[(usize, Vec<u8>)]) -> Result<Vec<u8>, String> {
        let edits = self.changed(changes)?;
        let encoded: Vec<_> = edits
            .into_iter()
            .map(|(index, bytes)| {
                let payload = if self.entries()[index].file_type == TYPE_LZ77 {
                    let compressed = lz77::encode(bytes);
                    if compressed.len() > MAX_COMPRESSED {
                        return Err(format!(
                            "Entry {index} exceeds the 512 KiB compressed limit"
                        ));
                    }
                    Cow::Owned(compressed)
                } else {
                    Cow::Borrowed(bytes)
                };
                Ok((index, payload))
            })
            .collect::<Result<_, String>>()?;
        let refs: Vec<_> = encoded
            .iter()
            .map(|(i, bytes)| (*i, bytes.as_ref()))
            .collect();
        let rebuilt = bof3_emi::pack::rebuild(&self.data, &refs).map_err(|e| e.to_string())?;
        if rebuilt.len() > MAX_ARCHIVE {
            return Err("Rebuilt EMI exceeds 8 MiB".into());
        }
        Ok(rebuilt)
    }

    /// Carry forward edits from an imported EMI only when the original layout matches.
    pub fn changes_from(&self, original: &Self) -> Result<Changes, String> {
        if self.path() != original.path()
            || self.table.version() != original.table.version()
            || self.entries().len() != original.entries().len()
        {
            return Err("The archive name, version or entry count differs".into());
        }
        let mut changes = Vec::new();
        for (index, (a, b)) in self.entries().iter().zip(original.entries()).enumerate() {
            if a.ram_ptr != b.ram_ptr || a.file_type != b.file_type {
                return Err(format!(
                    "Entry {index} has a different type or load address"
                ));
            }
            if self.raw(index)? == original.raw(index)? {
                continue;
            }
            let value = self.decoded(index)?;
            if value != original.decoded(index)? {
                changes.push((index, value.to_vec()));
            }
        }
        Ok(changes)
    }
}
