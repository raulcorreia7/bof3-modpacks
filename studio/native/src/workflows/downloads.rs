//! Published sample exports and browser-local work products.
use super::{Sample, Workflows, local};
use crate::{
    ui::{MUTED, select, txt},
    web,
};
use rune::El;
use std::path::Path;

impl Workflows {
    pub(super) fn downloads(&self, sample: &Sample) -> El {
        if self.download.is_some() {
            return txt("Preparing…", 12., MUTED);
        }
        let measured = sample
            .variants
            .get(&self.right)
            .is_some_and(|v| v.error.is_some());
        let mut options = vec![("source".into(), "Original · 1× PNG".into())];
        if sample.variants.contains_key(&self.right) {
            options.push(("preview".into(), "B · RGBA PNG".into()));
            if self.images.is_ok() {
                options.push(("pair".into(), "A + B · comparison PNG".into()));
            }
        }
        if measured {
            options.extend([
                ("rgb".into(), "B · RGB edit PNG".into()),
                ("zip".into(), "B · ComfyUI ZIP with inputs".into()),
                ("metrics".into(), "All methods · metrics CSV".into()),
            ]);
        } else {
            options.push(("graph".into(), "B · ComfyUI API graph".into()));
        }
        select("workflows.export", "Download", options, |s, kind| {
            if let Err(e) = s.workflows.export(&kind) {
                s.error(e);
            }
        })
        .w(142.)
    }

    fn export(&mut self, kind: &str) -> Result<(), String> {
        let sample = self.samples.get(&self.selected).ok_or("Select a sample")?;
        let source = sample.input.as_ref().ok_or("Missing source image")?;
        let output = sample.variants.get(&self.right).ok_or("Run method B first");
        let folder = Path::new("/workflows");
        let name = &self.selected;
        let method = &self.right;
        let stem = format!("{name}-{method}");
        let filename = |p: &Path| {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string()
        };
        let (path, name, input) = match kind {
            "zip" => (
                folder.join(method).join(format!("{name}.comfy.zip")),
                format!("{stem}.comfy.zip"),
                None,
            ),
            "graph" => (
                folder.join(format!("{method}.json")),
                format!("{stem}.api.json"),
                Some(filename(source)),
            ),
            "rgb" => {
                let rgb = &output?.output;
                (rgb.clone(), filename(rgb), None)
            }
            "pair" => {
                let (a, b) = self.images.as_ref().map_err(Clone::clone)?;
                let left = if self.left == super::ORIGINAL {
                    "legacy"
                } else {
                    &self.left
                };
                return web::download(
                    &format!("{name}-{left}-vs-{method}.png"),
                    &local::pair(a, b)?,
                );
            }
            "metrics" => {
                let mut csv = csv::Writer::from_writer(Vec::new());
                for (id, v) in &sample.variants {
                    if let Some(error) = v.error {
                        csv.serialize((name, filename(&v.output), id, error))
                            .map_err(|e| e.to_string())?;
                    }
                }
                let mut data = b"sample,file,method,mae\n".to_vec();
                data.extend(csv.into_inner().map_err(|e| e.to_string())?);
                return web::download(&format!("{name}-metrics.csv"), &data);
            }
            "source" => (source.clone(), filename(source), None),
            "preview" => (output?.preview.clone(), format!("{stem}.png"), None),
            _ => return Err("Unknown export".into()),
        };
        self.message.clear();
        self.download = Some(web::Job::spawn(async move {
            let bytes = web::get(&path).await?;
            match input {
                Some(file) => web::download(&name, &local::recipe(&bytes, &file)?),
                None => web::download(&name, &bytes),
            }
        }));
        Ok(())
    }
}
