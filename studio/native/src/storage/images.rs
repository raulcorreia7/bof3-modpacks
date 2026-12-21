//! Fetch cold preview images in bounded groups. The normal single-file path
//! remains available for older servers, private drafts and missing replacements.
use std::{
    collections::{HashSet, VecDeque},
    io::{Cursor, Read},
    path::PathBuf,
};
use zip::{CompressionMethod, ZipArchive};

const IMAGE_LIMIT: usize = 64;
const BYTE_LIMIT: u64 = 8 * 1024 * 1024;

#[derive(Default)]
struct Group {
    url: String,
    names: HashSet<String>,
}

fn groups(paths: impl Iterator<Item = PathBuf>) -> VecDeque<Group> {
    let mut result = VecDeque::new();
    let mut seen = HashSet::new();
    let mut group = Group::default();
    for path in paths {
        let Some(name) = path.to_str().and_then(|s| s.strip_prefix('/')) else {
            continue;
        };
        if !name.ends_with(".png")
            || name.len() > 192
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'/' | b'_' | b'.'))
            || name.split('/').any(|part| matches!(part, "" | "." | ".."))
            || !matches!(
                name.split('/').next(),
                Some(
                    "originals"
                        | "editions"
                        | "draw-stream"
                        | "frames"
                        | "sprite-editions"
                        | "items"
                        | "scenes"
                        | "toggles"
                )
            )
            || !seen.insert(name.to_owned())
        {
            continue;
        }
        if group.names.len() == IMAGE_LIMIT || group.url.len() + 3 + name.len() > 8000 {
            result.push_back(std::mem::take(&mut group));
        }
        group.url.push_str(if group.names.is_empty() {
            "/preview/images.zip?p="
        } else {
            "&p="
        });
        group.url.push_str(name);
        group.names.insert(name.to_owned());
    }
    if !group.names.is_empty() {
        result.push_back(group);
    }
    result
}

impl Group {
    fn unpack(mut self, bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
        if bytes.len() as u64 > BYTE_LIMIT + 65536 {
            return Err("Preview archive exceeds its size limit".into());
        }
        let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        if archive.len() > self.names.len() {
            return Err("Unexpected preview entries".into());
        }
        let mut result = Vec::with_capacity(archive.len());
        let mut budget = BYTE_LIMIT;
        for i in 0..archive.len() {
            let file = archive.by_index(i).map_err(|e| e.to_string())?;
            let name = file.name().map_err(|e| e.to_string())?.into_owned();
            if !self.names.remove(&name)
                || file.compression() != CompressionMethod::Stored
                || file.size() > budget
            {
                return Err("Unexpected image in preview archive".into());
            }
            let size = file.size();
            let mut raw = Vec::with_capacity(size as usize);
            file.take(size + 1)
                .read_to_end(&mut raw)
                .map_err(|e| e.to_string())?;
            if raw.len() as u64 != size {
                return Err("Incomplete preview image".into());
            }
            budget -= size;
            result.push((name, raw));
        }
        Ok(result)
    }
}

#[cfg(target_arch = "wasm32")]
#[derive(Default)]
pub(crate) struct Prefetch {
    waiting: VecDeque<Group>,
    jobs: Vec<crate::web::Job<()>>,
}

#[cfg(target_arch = "wasm32")]
impl Prefetch {
    pub fn new(paths: impl Iterator<Item = PathBuf>) -> Self {
        Self {
            waiting: groups(paths.filter(|p| !super::cached(p))),
            jobs: Vec::new(),
        }
    }

    pub fn pending(&mut self) -> bool {
        // A failed batch is not evidence that any individual image is absent.
        self.jobs.retain_mut(|job| job.take().is_none());
        while self.jobs.len() < 4 {
            let Some(group) = self.waiting.pop_front() else {
                break;
            };
            self.jobs.push(crate::web::Job::spawn(async move {
                let bytes = crate::web::get_uncached(&group.url).await?;
                for (path, raw) in group.unpack(&bytes)? {
                    super::remember(std::path::Path::new(&path), &raw);
                }
                Ok(())
            }));
        }
        !self.jobs.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    fn group() -> Group {
        groups(
            ["/originals/a.png", "/originals/b.png"]
                .into_iter()
                .map(PathBuf::from),
        )
        .pop_front()
        .unwrap()
    }
    fn archive(name: &str, method: CompressionMethod) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(
            name,
            SimpleFileOptions::default().compression_method(method),
        )
        .unwrap();
        zip.write_all(b"unchanged").unwrap();
        zip.finish().unwrap().into_inner()
    }
    #[test]
    fn preview_groups_only_request_distinct_published_names() {
        let mut paths = vec![
            "/edits/desktop/a.png",
            "/originals/../input/a.png",
            "/originals/a&p=b.png",
            "/originals/a.json",
            "/originals/a.png",
            "/originals/a.png",
        ]
        .into_iter()
        .map(PathBuf::from)
        .collect::<Vec<_>>();
        paths.extend((1..=188).map(|i| {
            PathBuf::from(format!(
                "/editions/revamp/upscaled/{i}-{}.png",
                "a".repeat(118)
            ))
        }));
        let groups = groups(paths.into_iter());
        assert_eq!(groups.iter().map(|g| g.names.len()).sum::<usize>(), 189);
        assert!(
            groups
                .iter()
                .all(|g| g.url.len() <= 8000 && g.names.len() <= IMAGE_LIMIT)
        );
        assert!(
            groups[0]
                .url
                .starts_with("/preview/images.zip?p=originals/a.png&p=editions/")
        );
    }
    #[test]
    fn a_partial_preview_never_inserts_an_unrequested_or_compressed_image() {
        let zip = archive("originals/a.png", CompressionMethod::Stored);
        assert_eq!(
            group().unpack(&zip).unwrap(),
            [("originals/a.png".into(), b"unchanged".to_vec())]
        );
        assert!(
            group()
                .unpack(&archive("edits/private.png", CompressionMethod::Stored))
                .is_err()
        );
        assert!(
            group()
                .unpack(&archive("originals/a.png", CompressionMethod::Deflated))
                .is_err()
        );
        assert!(group().unpack(&zip[..zip.len() - 10]).is_err());
    }
}
