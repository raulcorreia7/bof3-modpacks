use super::{
    Batch, Job, Origin, Source,
    bundle::{Bundle, SIZE_ERROR},
};
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    fs::File,
    io::{BufWriter, Read},
    path::Path,
};

pub(super) fn start(batch: Batch) -> Result<Option<Job>, String> {
    let Some(mut out) = rfd::FileDialog::new()
        .set_title("Save comparison files")
        .set_file_name(&batch.name)
        .add_filter("ZIP archive", &["zip"])
        .save_file()
    else {
        return Ok(None);
    };
    if out.extension().is_none() {
        out.set_extension("zip");
    }
    if out.exists()
        || !out
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
    {
        return Err("Choose a new ZIP filename.".into());
    }
    Ok(Some(std::thread::spawn(move || {
        let count = save(&batch, &out)?;
        Ok(format!("Saved {} · Unique files {count}", out.display()))
    })))
}

fn read(root: &Path, path: &Path, origin: Origin, limit: usize) -> Result<Vec<u8>, String> {
    let canonical = path.canonicalize().map_err(|e| e.to_string())?;
    if origin != Origin::Import && !canonical.starts_with(root) {
        return Err("File outside Studio.".into());
    }
    let file = File::open(canonical).map_err(|e| e.to_string())?;
    let before = file.metadata().map_err(|e| e.to_string())?;
    if !before.is_file() || before.len() > limit as u64 {
        return Err(SIZE_ERROR.into());
    }
    let mut bytes = vec![0; before.len() as usize];
    (&file).read_exact(&mut bytes).map_err(|e| e.to_string())?;
    let after = file.metadata().map_err(|e| e.to_string())?;
    if before.len() != after.len() || before.modified().ok() != after.modified().ok() {
        return Err("File changed during export. Try again.".into());
    }
    Ok(bytes)
}

fn save(batch: &Batch, out: &Path) -> Result<usize, String> {
    let parent = out.parent().ok_or("Choose a destination directory.")?;
    let mut draft = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    let mut bundle = Bundle::new(BufWriter::new(draft.as_file_mut()));
    for entry in &batch.entries {
        if bundle.reuse(entry) {
            continue;
        }
        let bytes = match &entry.source {
            Source::File(path) => {
                Cow::Owned(read(&batch.root, path, entry.origin, bundle.limit())?)
            }
            Source::Bytes(_, bytes) => Cow::Borrowed(bytes.as_ref()),
            Source::Pixels(_) => return Err("Preview pixels have no encoded source.".into()),
        };
        bundle.check(bytes.len())?;
        let digest = Sha256::digest(&bytes);
        if let Source::File(path) = &entry.source
            && path.starts_with(batch.root.join("projects/studio/objects"))
            && path.file_stem() != Some(format!("{digest:x}").as_ref())
        {
            return Err("Project object changed outside Studio.".into());
        }
        if let Some(writer) = bundle.add(entry, bytes.len(), digest)? {
            writer.write_all(&bytes).map_err(|e| e.to_string())?;
        }
    }
    let count = bundle.finish()?;
    draft.persist_noclobber(out).map_err(|e| e.to_string())?;
    Ok(count)
}

#[cfg(test)]
#[path = "desktop_tests.rs"]
mod tests;
