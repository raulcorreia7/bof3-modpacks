//! Interchange metadata stays separate from Enhanced's four-field TOML records.
use super::{Archive, Target};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Serialize, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Catalog {
    version: u8,
    disc: String,
    entries: Vec<Record>,
}

#[derive(Serialize, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct Record {
    archive: String,
    entry: usize,
    #[serde(rename = "type")]
    kind: u16,
    address: u32,
    size: u32,
    sha256: String,
    replacement_size: usize,
    replacement_sha256: String,
    file: String,
}

impl Catalog {
    pub(super) fn new() -> Self {
        Self {
            version: 1,
            disc: "SLUS_004.22".into(),
            entries: Vec::new(),
        }
    }

    pub(super) fn add(&mut self, archive: &Archive, target: &Target, payload: &[u8]) {
        let entry = &archive.entries()[target.entry];
        self.entries.push(Record {
            archive: target.archive.to_ascii_lowercase(),
            entry: target.entry,
            kind: entry.file_type,
            address: entry.ram_ptr,
            size: entry.size,
            sha256: target.sha256.clone(),
            replacement_size: payload.len(),
            replacement_sha256: format!("{:x}", Sha256::digest(payload)),
            file: target.file.clone(),
        });
    }
}
