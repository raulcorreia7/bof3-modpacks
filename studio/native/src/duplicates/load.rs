use rune::Pixels;
use std::path::PathBuf;

#[cfg(not(target_arch = "wasm32"))]
pub(super) type Job<T> = std::thread::JoinHandle<Result<T, String>>;
#[cfg(target_arch = "wasm32")]
pub(super) type Job<T> = crate::web::Job<T>;

pub(super) fn read<T: Send + 'static>(
    path: PathBuf,
    decode: impl FnOnce(Vec<u8>) -> Result<T, String> + Send + 'static,
) -> Job<T> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::thread::spawn(move || {
            let bytes =
                crate::storage::read(&path).map_err(|e| format!("{} · {e}", path.display()))?;
            decode(bytes)
        })
    }
    #[cfg(target_arch = "wasm32")]
    {
        Job::spawn(async move {
            let data = crate::web::get_uncached(&crate::web::url(&path)).await?;
            decode(data)
        })
    }
}

pub(super) fn take<T>(job: &mut Option<Job<T>>) -> Option<Result<T, String>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if !job.as_ref()?.is_finished() {
            return None;
        }
        Some(
            job.take()?
                .join()
                .unwrap_or_else(|_| Err("Report reader stopped.".into())),
        )
    }
    #[cfg(target_arch = "wasm32")]
    {
        let result = job.as_mut()?.take()?;
        *job = None;
        Some(result)
    }
}

#[derive(Default)]
pub(super) struct Preview {
    pub path: Option<PathBuf>,
    job: Option<Job<Pixels>>,
    pub pixels: Option<Pixels>,
    pub error: Option<String>,
}

impl Preview {
    pub fn request(&mut self, path: Option<PathBuf>) {
        if self.path == path {
            return;
        }
        self.pixels = None;
        self.error = None;
        self.job = path.clone().map(|file| {
            read(file, |data| {
                let image = image::load_from_memory(&data)
                    .map_err(|e| e.to_string())?
                    .into_rgba8();
                Ok(Pixels::from_rgba(
                    image.width(),
                    image.height(),
                    image.into_raw(),
                ))
            })
        });
        self.path = path;
    }

    pub fn poll(&mut self) -> bool {
        let Some(result) = take(&mut self.job) else {
            return false;
        };
        match result {
            Ok(pixels) => self.pixels = Some(pixels),
            Err(error) => self.error = Some(error),
        }
        true
    }

    pub fn pending(&self) -> bool {
        self.job.is_some()
    }
}
