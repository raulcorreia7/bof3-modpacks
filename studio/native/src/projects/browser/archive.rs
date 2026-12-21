//! Studio source bundles share the desktop v1 manifest and content addresses.
//! Entries are only read into memory. Archive paths never become storage paths.
use super::{
    Asset, Draft, Revision,
    files::{blob, bytes, identity},
    js_error,
};
use crate::projects::format::{extension, hex, kind};
use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    io::{Cursor, Read, Write},
    path::Path,
};
use web_sys::Blob;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

const MAX_MANIFEST: usize = 16 << 20;
const MAX_INPUT: usize = 256 << 20;
const MAX_BYTES: usize = 512 << 20;

#[derive(Serialize, Deserialize)]
struct Manifest {
    version: usize,
    #[serde(default)]
    name: Option<String>,
    items: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    id: String,
    name: String,
    kind: String,
    key: String,
    #[serde(default)]
    archived: bool,
    versions: Vec<Version>,
}

#[derive(Serialize, Deserialize)]
struct Version {
    version: usize,
    method: String,
    input: usize,
    file: String,
    bytes: usize,
    #[serde(default)]
    name: Option<String>,
    #[serde(default, rename = "type")]
    mime: String,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    at: u64,
}

fn object_name(data: &[u8], name: &str) -> String {
    format!("{:x}.{}", Sha256::digest(data), extension(name))
}

pub(super) async fn write(name: &str, files: &[&Asset]) -> Result<Vec<u8>, String> {
    if files.is_empty() {
        return Err("Select files to include in a source ZIP.".into());
    }
    let mut bundle = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut saved = HashSet::new();
    let mut total = 0;
    let mut items = Vec::new();
    for file in files {
        let mut versions = Vec::new();
        for row in &file.revisions {
            if row.body.size() > MAX_BYTES as f64 {
                return Err("Use a smaller project.".into());
            }
            let raw = bytes(&row.body).await?;
            let object = object_name(&raw, &row.name);
            if saved.insert(object.clone()) {
                total += raw.len();
                if total > MAX_BYTES || saved.len() >= 65534 {
                    return Err("Split large projects into smaller source ZIPs.".into());
                }
                bundle
                    .start_file(format!("objects/{object}"), options)
                    .map_err(|e| e.to_string())?;
                bundle.write_all(&raw).map_err(|e| e.to_string())?;
            }
            versions.push(Version {
                version: versions.len() + 1,
                method: row.method.clone(),
                input: row.input,
                file: object,
                bytes: raw.len(),
                name: Some(row.name.clone()),
                mime: row.body.type_(),
                note: Some(row.note.clone()),
                at: row.at,
            });
        }
        items.push(Entry {
            id: file.id.clone(),
            name: file.name.clone(),
            key: file.key.clone(),
            kind: file.kind.clone(),
            archived: file.archived,
            versions,
        });
    }
    let metadata = serde_json::to_vec(&Manifest {
        version: 1,
        name: Some(name.into()),
        items,
    })
    .map_err(|e| e.to_string())?;
    if metadata.len() > MAX_MANIFEST {
        return Err("Project metadata exceeds 16 MiB.".into());
    }
    bundle
        .start_file("project.json", options)
        .map_err(|e| e.to_string())?;
    bundle.write_all(&metadata).map_err(|e| e.to_string())?;
    Ok(bundle.finish().map_err(|e| e.to_string())?.into_inner())
}

fn bounded(reader: impl Read, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > limit {
        return Err("Backup exceeds its size limit.".into());
    }
    Ok(bytes)
}

fn unpack(raw: &[u8]) -> Result<Draft, String> {
    let mut zip = ZipArchive::new(Cursor::new(raw)).map_err(|e| e.to_string())?;
    let mut manifest = None;
    let mut objects = HashMap::<String, Blob>::new();
    let mut remaining = MAX_BYTES;
    for i in 0..zip.len() {
        let member = zip.by_index(i).map_err(|e| e.to_string())?;
        if member.encrypted()
            || !member.is_file()
            || member
                .unix_mode()
                .is_some_and(|mode| !matches!(mode >> 12, 0 | 8))
            || !matches!(
                member.compression(),
                CompressionMethod::Stored | CompressionMethod::Deflated
            )
        {
            return Err("Unsupported project object.".into());
        }
        let entry = member.name().map_err(|e| e.to_string())?;
        if entry == "project.json" {
            manifest = Some(
                serde_json::from_slice::<Manifest>(&bounded(member, MAX_MANIFEST)?)
                    .map_err(|e| e.to_string())?,
            );
            continue;
        }
        let name = entry
            .strip_prefix("objects/")
            .ok_or("Unexpected ZIP entry.")?
            .to_owned();
        if member.size() > remaining as u64 {
            return Err("Project exceeds 512 MiB.".into());
        }
        let data = bounded(member, remaining)?;
        remaining -= data.len();
        if name != object_name(&data, &name) || !hex(name.split('.').next().unwrap_or_default(), 64)
        {
            return Err("Project object name or digest mismatch.".into());
        }
        if objects.insert(name, blob(&data, "")?).is_some() {
            return Err("Duplicate project object.".into());
        }
    }

    let manifest = manifest.ok_or("Choose a Studio source ZIP with project.json.")?;
    if manifest.version != 1 || manifest.items.is_empty() {
        return Err("Expected a Studio v1 source ZIP.".into());
    }
    let mut draft = Draft::new(manifest.name.as_deref().unwrap_or("Imported project"))?;
    let mut referenced = HashSet::new();
    for file in manifest.items {
        let asset = file.restore(&objects, &mut referenced)?;
        draft.files.push(asset);
    }
    if referenced.len() != objects.len() {
        return Err("Unreferenced source objects in project ZIP.".into());
    }
    Ok(draft)
}

impl Entry {
    fn restore(
        self,
        objects: &HashMap<String, Blob>,
        used: &mut HashSet<String>,
    ) -> Result<Asset, String> {
        let mut revisions = Vec::new();
        if self.id.is_empty() || self.kind.is_empty() {
            return Err("Missing asset identity.".into());
        }
        for v in &self.versions {
            if v.version != revisions.len() + 1
                || !(1..=v.version).contains(&v.input)
                || v.method.is_empty()
            {
                return Err("Invalid revision order.".into());
            }
            let source = &self.versions[v.input - 1];
            if source.method != "original"
                || source.input != v.input
                || (v.method == "original" && v.file != source.file)
            {
                return Err("Invalid original revision.".into());
            }
            let object = objects.get(&v.file).ok_or("Missing source object.")?;
            if object.size() != v.bytes as f64 || v.mime.len() > 4096 {
                return Err("Invalid revision metadata.".into());
            }
            used.insert(v.file.clone());
            let name = v.name.clone().unwrap_or_else(|| {
                Path::new(&self.name)
                    .with_extension(extension(&v.file))
                    .to_string_lossy()
                    .into_owned()
            });
            revisions.push(Revision {
                name,
                body: object
                    .slice_with_f64_and_f64_and_content_type(0., object.size(), &v.mime)
                    .map_err(js_error)?,
                input: v.input,
                method: v.method.clone(),
                at: v.at,
                note: v.note.clone().unwrap_or_else(|| v.method.clone()),
            });
        }
        Ok(Asset {
            id: self.id,
            name: self.name,
            kind: self.kind,
            key: self.key,
            archived: self.archived,
            revisions,
        })
    }
}

#[derive(Deserialize)]
struct Legacy {
    version: usize,
    name: String,
    files: Vec<LegacyFile>,
}
#[derive(Deserialize)]
struct LegacyFile {
    name: String,
    #[serde(default)]
    key: String,
    #[serde(default)]
    archived: bool,
    revisions: Vec<LegacyRow>,
}
#[derive(Deserialize)]
struct LegacyRow {
    name: String,
    body: String,
    #[serde(rename = "type")]
    mime: String,
    note: String,
    at: u64,
}

pub(super) fn read(raw: &[u8]) -> Result<Draft, String> {
    if raw.starts_with(b"PK") {
        return unpack(raw);
    }
    let json;
    let raw = if raw.starts_with(&[0x1f, 0x8b]) {
        json = bounded(GzDecoder::new(raw), MAX_INPUT)?;
        &json[..]
    } else {
        raw
    };
    let old: Legacy =
        serde_json::from_slice(raw).map_err(|e| format!("Invalid Studio source backup · {e}"))?;
    if old.version != 1 {
        return Err("Expected a version 1 backup.".into());
    }
    let mut draft = Draft::new(&old.name)?;
    for item in old.files {
        let mut revisions = Vec::new();
        for row in item.revisions {
            let data = STANDARD.decode(&row.body).map_err(|e| e.to_string())?;
            revisions.push(Revision {
                name: row.name,
                body: blob(&data, &row.mime)?,
                note: row.note,
                at: row.at,
                method: "original".into(),
                input: revisions.len() + 1,
            });
        }
        draft.files.push(Asset {
            id: identity()?,
            kind: kind(&item.name).into(),
            name: item.name,
            key: item.key,
            archived: item.archived,
            revisions,
        });
    }
    Ok(draft)
}
