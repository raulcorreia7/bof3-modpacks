use std::path::PathBuf;

/// A dropped request cannot publish into a later selection.
pub(crate) struct Load<T> {
    #[cfg(target_arch = "wasm32")]
    job: crate::web::Job<T>,
    #[cfg(not(target_arch = "wasm32"))]
    job: std::io::Result<rune::task::Reply<Result<T, String>>>,
}

impl<T: Send + 'static> Load<T> {
    pub fn file(
        path: PathBuf,
        parse: impl FnOnce(Vec<u8>) -> Result<T, String> + Send + 'static,
    ) -> Self {
        Self::batch(vec![path], move |mut files| {
            parse(files.remove(0).ok_or("Missing asset file")?)
        })
    }

    pub(crate) fn batch(
        paths: Vec<PathBuf>,
        parse: impl FnOnce(Vec<Option<Vec<u8>>>) -> Result<T, String> + Send + 'static,
    ) -> Self {
        #[cfg(target_arch = "wasm32")]
        let job = if paths.iter().all(super::cached) {
            crate::web::Job::ready(read_all(&paths).and_then(parse))
        } else {
            crate::web::Job::spawn(async move {
                let mut files = Vec::with_capacity(paths.len());
                for path in paths {
                    // The web manifest intentionally omits the dense render list.
                    // A missing edition PNG can use its native texture instead.
                    match crate::web::get(&path).await {
                        Err(e) if path.starts_with("/editions") && e.starts_with("404 · ") => {
                            files.push(None)
                        }
                        result => files.push(Some(result?)),
                    }
                }
                parse(files)
            })
        };
        #[cfg(not(target_arch = "wasm32"))]
        let job = rune::task::spawn_reply("asset-loader", None, move || {
            read_all(&paths).and_then(parse)
        });
        Self { job }
    }

    pub fn take(&mut self) -> Option<Result<T, String>> {
        #[cfg(target_arch = "wasm32")]
        return self.job.take();
        #[cfg(not(target_arch = "wasm32"))]
        match &mut self.job {
            Ok(job) => job
                .take()
                .map(|value| value.unwrap_or_else(|e| Err(e.to_string()))),
            Err(error) => Some(Err(error.to_string())),
        }
    }
}

fn read_all(paths: &[PathBuf]) -> Result<Vec<Option<Vec<u8>>>, String> {
    paths
        .iter()
        .map(|p| {
            super::read(p)
                .map(Some)
                .map_err(|e| format!("{} · {e}", p.display()))
        })
        .collect()
}
