use super::{
    Batch, Job, Source,
    bundle::{Bundle, SIZE_ERROR},
};
use crate::web;
use gloo_timers::future::TimeoutFuture;
use js_sys::{Array, Uint8Array};
use sha2::{Digest, Sha256};
use std::io::{self, BufWriter, Write};
use wasm_bindgen_futures::JsFuture;
use web_sys::Blob;
use web_time::Instant;

struct Parts(Array);

impl Write for Parts {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.push(&Uint8Array::from(bytes));
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

enum Input<'a> {
    Bytes(&'a [u8]),
    Buffer(Uint8Array),
}

impl<'a> Input<'a> {
    async fn read(source: &'a Source, limit: usize) -> Result<Self, String> {
        let blob = match source {
            Source::File(path) => web::download_asset(path, limit).await?,
            Source::Blob(_, blob) => blob.clone(),
            Source::Bytes(_, bytes) => return Ok(Self::Bytes(bytes)),
            Source::Pixels(_) => return Err("Preview pixels have no encoded source.".into()),
        };
        if blob.size() > limit as f64 {
            return Err(SIZE_ERROR.into());
        }
        let raw = JsFuture::from(blob.array_buffer())
            .await
            .map_err(|e| format!("Reading file · {e:?}"))?;
        Ok(Self::Buffer(Uint8Array::new(&raw)))
    }

    fn len(&self) -> usize {
        match self {
            Self::Bytes(b) => b.len(),
            Self::Buffer(b) => b.length() as usize,
        }
    }

    // Only the current chunk crosses into WASM. Yield during both the digest
    // and CRC passes so packaging a movie leaves the controls responsive.
    async fn visit(
        &self,
        scratch: &mut [u8],
        start: &mut Instant,
        mut f: impl FnMut(&[u8]) -> Result<(), String>,
    ) -> Result<(), String> {
        for offset in (0..self.len()).step_by(scratch.len()) {
            let end = (offset + scratch.len()).min(self.len());
            let bytes = match self {
                Self::Bytes(data) => &data[offset..end],
                Self::Buffer(data) => {
                    let part = &mut scratch[..end - offset];
                    data.subarray(offset as u32, end as u32).copy_to(part);
                    part
                }
            };
            f(bytes)?;
            if start.elapsed().as_millis() >= 8 {
                TimeoutFuture::new(0).await;
                *start = Instant::now();
            }
        }
        Ok(())
    }
}

pub(super) fn start(batch: Batch) -> Job {
    web::Job::spawn(async move {
        let mut parts = Parts(Array::new());
        let mut bundle = Bundle::new(BufWriter::with_capacity(64 << 10, &mut parts));
        let mut scratch = vec![0; 128 << 10];
        // Share the time budget across small files as well as large ones.
        let mut start = Instant::now();
        for entry in &batch.entries {
            if bundle.reuse(entry) {
                continue;
            }
            let input = Input::read(&entry.source, bundle.limit()).await?;
            bundle.check(input.len())?;
            let mut digest = Sha256::new();
            input
                .visit(&mut scratch, &mut start, |part| {
                    digest.update(part);
                    Ok(())
                })
                .await?;
            if let Some(writer) = bundle.add(entry, input.len(), digest.finalize())? {
                input
                    .visit(&mut scratch, &mut start, |part| {
                        writer.write_all(part).map_err(|e| e.to_string())
                    })
                    .await?;
            }
        }
        let count = bundle.finish()?;
        let blob = Blob::new_with_u8_array_sequence(&parts.0)
            .map_err(|e| format!("Building ZIP · {e:?}"))?;
        web::download_blob(&batch.name, &blob)?;
        Ok(format!(
            "Download requested · {} · Unique files {count}",
            batch.name
        ))
    })
}
