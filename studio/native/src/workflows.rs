//! Compare measured samples, run native ComfyUI or resample inside the browser.
#[cfg(target_arch = "wasm32")]
mod downloads;
#[cfg(any(test, target_arch = "wasm32"))]
mod local;
#[cfg(target_arch = "wasm32")]
use crate::web;
use crate::{
    Project, Studio, Tab,
    canvas::Canvas,
    storage,
    ui::{self, *},
};
use rune::{Cx, El, Pixels, Tx, col, spacer};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};
#[cfg(not(target_arch = "wasm32"))]
use std::{
    env, fs,
    process::Command,
    thread::{self, JoinHandle},
};

const ORIGINAL: &str = "Legacy 1×";
type Metrics = BTreeMap<String, BTreeMap<String, (String, f64)>>;

struct Variant {
    preview: PathBuf,
    output: PathBuf,
    error: Option<f64>,
}

#[derive(Default)]
struct Sample {
    input: Option<PathBuf>,
    variants: BTreeMap<String, Variant>,
}

fn samples(folder: &Path, metrics: &Metrics) -> Result<BTreeMap<String, Sample>, String> {
    let mut samples = BTreeMap::<String, Sample>::new();
    for (method, rows) in metrics {
        for (name, (file, error)) in rows {
            for part in [method, name, file] {
                if Path::new(part).file_name() != Some(part.as_ref()) {
                    return Err(format!("Invalid workflow filename {part}"));
                }
            }
            let folder = folder.join(method);
            let sample = samples.entry(name.clone()).or_default();
            if sample
                .variants
                .values()
                .any(|v| v.output.file_name() != Some(file.as_ref()))
            {
                return Err(format!("Mismatched texture keys for {name}"));
            }
            sample.variants.insert(
                method.clone(),
                Variant {
                    preview: folder.join(format!("{name}.preview.png")),
                    output: folder.join("edits").join(file),
                    error: Some(*error),
                },
            );
        }
    }
    if samples.is_empty() || samples.values().any(|s| s.variants.len() != metrics.len()) {
        return Err("Missing workflow samples in metrics.json".into());
    }
    Ok(samples)
}

#[cfg(not(target_arch = "wasm32"))]
fn upscale(mods: &Path, folder: &Path, source: &Path, method: &str) -> Result<PathBuf, String> {
    let python = env::var_os("COMFY_PYTHON")
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|p| p.join("tools/state/remaster/.venv/bin/python")))
        .ok_or("Set COMFY_PYTHON to the ComfyUI interpreter")?;
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let dir = tempfile::Builder::new()
        .prefix(&format!("{method}-"))
        .tempdir_in(folder)
        .map_err(|e| e.to_string())?;
    let output = dir
        .path()
        .canonicalize()
        .map_err(|e| e.to_string())?
        .join(source.file_name().ok_or("Missing source name")?);
    let status = Command::new(python)
        .current_dir(mods)
        .args(["-m", "studio", "upscale", method])
        .arg(source)
        .arg(&output)
        .output()
        .map_err(|e| format!("Check COMFY_PYTHON and project paths · {e}"))?;
    if !status.status.success() || !output.is_file() {
        return Err(String::from_utf8_lossy(&status.stderr)
            .lines()
            .last()
            .unwrap_or("Workflow failed")
            .chars()
            .take(180)
            .collect());
    }
    let _ = dir.keep();
    Ok(output)
}

const METHODS: [&str; 11] = [
    "bicubic",
    "lanczos",
    "nearest-exact",
    "4x-UltraSharpV2_Lite",
    "4x-UltraSharpV2",
    "2x_AniSD_DC_DAT2_97500",
    "2x_AniSD_RealPLKSR_140K",
    "2x_ModernSpanimationV1",
    "4x_IllustrationJaNai_V1_DAT2_190k",
    "RealESRGAN_x4plus",
    "RealESRGAN_x4plus_anime_6B",
];

fn title(name: &str) -> &str {
    match name {
        "bicubic" => "Bicubic",
        "lanczos" => "Lanczos",
        "nearest-exact" => "Nearest pixel",
        "2x_AniSD_DC_DAT2_97500" => "AniSD · DAT2",
        "2x_AniSD_RealPLKSR_140K" => "AniSD · RealPLKSR",
        "4x_IllustrationJaNai_V1_DAT2_190k" => "Illustration · DAT2",
        "2x_ModernSpanimationV1" => "Modern Spanimation",
        "RealESRGAN_x4plus_anime_6B" => "RealESRGAN · Anime",
        "RealESRGAN_x4plus" => "RealESRGAN · Plus",
        "4x-UltraSharpV2_Lite" => "UltraSharp V2 · Lite",
        "4x-UltraSharpV2" => "UltraSharp V2",
        _ => name,
    }
}

fn examples(root: &Path, raw: &[u8]) -> Result<BTreeMap<String, Sample>, String> {
    let folder = root.join("workflows");
    let metrics: Metrics = serde_json::from_slice(raw).map_err(|e| e.to_string())?;
    let mut list = samples(&folder, &metrics)?;
    for (name, sample) in &mut list {
        let path = folder.join("source").join(format!("{name}.png"));
        if cfg!(target_arch = "wasm32") || storage::is_file(&path) {
            sample.input = Some(path);
        }
    }
    // Older desktop galleries kept native RGBA only in the originals tree.
    #[cfg(not(target_arch = "wasm32"))]
    if list.values().any(|s| s.input.is_none())
        && let Ok(dirs) = fs::read_dir(root.join("originals"))
    {
        let folders: Vec<_> = dirs.flatten().map(|d| d.path()).collect();
        for sample in list.values_mut().filter(|s| s.input.is_none()) {
            if let Some(key) = sample
                .variants
                .values()
                .next()
                .and_then(|v| v.output.file_name())
            {
                sample.input = folders.iter().map(|p| p.join(key)).find(|p| p.is_file());
            }
        }
    }
    Ok(list)
}

struct Job {
    #[cfg(target_arch = "wasm32")]
    handle: web::Job<PathBuf>,
    #[cfg(not(target_arch = "wasm32"))]
    handle: JoinHandle<Result<PathBuf, String>>,
    source: String,
    method: String,
}

pub struct Workflows {
    samples: BTreeMap<String, Sample>,
    samples_pending: bool,
    selected: String,
    left: String,
    right: String,
    job: Option<Job>,
    #[cfg(target_arch = "wasm32")]
    metrics: Option<web::Job<Vec<u8>>>,
    #[cfg(target_arch = "wasm32")]
    loading: Option<web::Job<()>>,
    #[cfg(target_arch = "wasm32")]
    picker: Option<web::Job<PathBuf>>,
    #[cfg(target_arch = "wasm32")]
    download: Option<web::Job<()>>,
    images: Result<(Pixels, Pixels), String>,
    canvas: Canvas,
    message: String,
}

impl Workflows {
    pub(crate) fn pin(
        &self,
        project: &Project,
        side: crate::compare::Side,
    ) -> Result<crate::compare::Pin, String> {
        use crate::compare::{Origin, Pin, Side, Source};

        let sample = self
            .samples
            .get(&self.selected)
            .ok_or("Choose a workflow sample.")?;
        let method = if side == Side::A {
            &self.left
        } else {
            &self.right
        };
        let (a, b) = self.images.as_ref().map_err(Clone::clone)?;
        let pixels = if side == Side::A { a } else { b };
        let mut pin = Pin::new(
            format!(
                "workflow:{}:{method}:{:?}",
                self.selected,
                pixels.signature()
            ),
            format!("{} · {method}", self.selected),
            if sample
                .input
                .as_ref()
                .is_some_and(|p| !p.starts_with(&project.root) || p.starts_with("/imports"))
            {
                Origin::Import
            } else {
                Origin::Raster
            },
            Source::Pixels(pixels.clone()),
        );
        let file = crate::compare::adapters::file;
        if let Some(input) = &sample.input {
            pin = pin.original(file(input.clone())?);
        }
        if let Some(variant) = sample.variants.get(method) {
            pin = pin.modern(file(variant.output.clone())?);
        }
        Ok(pin)
    }

    pub fn new(project: &Project) -> Self {
        Self {
            samples: BTreeMap::new(),
            samples_pending: true,
            selected: String::new(),
            left: ORIGINAL.into(),
            right: METHODS[0].into(),
            canvas: Canvas::default(),
            job: None,
            #[cfg(target_arch = "wasm32")]
            metrics: None,
            #[cfg(target_arch = "wasm32")]
            loading: None,
            #[cfg(target_arch = "wasm32")]
            picker: None,
            #[cfg(target_arch = "wasm32")]
            download: None,
            images: Err(if project.has("workflows/metrics.json") {
                "Loading workflow samples…"
            } else {
                "Choose an image to compare processing methods."
            }
            .into()),
            message: String::new(),
        }
    }

    fn add_examples(&mut self, root: &Path, data: Result<Vec<u8>, String>) {
        match data.and_then(|raw| examples(root, &raw)) {
            Ok(list) => {
                self.samples.extend(list);
                if self.selected.is_empty() {
                    let name = self
                        .samples
                        .get_key_value("party")
                        .or_else(|| self.samples.first_key_value())
                        .map(|(k, _)| k.clone())
                        .unwrap_or_default();
                    self.choose(name);
                }
            }
            Err(msg) => {
                if self.selected.is_empty() {
                    self.images = Err("Open a PNG to compare workflows.".into());
                }
                self.message = format!("Workflow samples · {msg}");
            }
        }
    }

    pub fn set_input(&mut self, path: PathBuf) {
        #[cfg(not(target_arch = "wasm32"))]
        let Ok(path) = path.canonicalize() else {
            self.message = "Cannot open the selected PNG.".into();
            return;
        };
        #[cfg(target_arch = "wasm32")]
        if !storage::cached(&path) {
            self.picker = Some(web::Job::spawn(async move {
                web::get(&path).await?;
                Ok(path)
            }));
            return;
        }
        if storage::read(&path)
            .ok()
            .and_then(|bytes| image::guess_format(&bytes).ok())
            != Some(image::ImageFormat::Png)
        {
            self.message = "Choose a PNG image.".into();
            return;
        }
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let mut key = name.clone();
        let mut n = 1;
        while self.samples.contains_key(&key) {
            n += 1;
            key = format!("{name} ({n})");
        }
        self.samples.insert(
            key.clone(),
            Sample {
                input: Some(path),
                ..Default::default()
            },
        );
        self.choose(key);
    }

    fn choose(&mut self, key: String) {
        if let Some(sample) = self.samples.get(&key) {
            self.left = if sample.input.is_some() {
                ORIGINAL
            } else {
                METHODS[0]
            }
            .into();
            self.selected = key;
            self.message.clear();
            self.canvas.fit();
            self.refresh();
        }
    }

    fn refresh(&mut self) {
        #[cfg(target_arch = "wasm32")]
        {
            let Some(sample) = self.samples.get(&self.selected) else {
                return;
            };
            self.loading = None;
            let paths = [
                sample.input.as_ref(),
                sample.variants.get(&self.left).map(|v| &v.preview),
                sample.variants.get(&self.right).map(|v| &v.preview),
                sample.variants.get(&self.right).map(|v| &v.output),
            ]
            .into_iter()
            .flatten()
            .filter(|p| !storage::cached(p))
            .cloned()
            .collect::<Vec<_>>();
            if !paths.is_empty() {
                self.images = Err("Loading workflow images…".into());
                self.loading = Some(web::Job::spawn(async move {
                    for path in paths {
                        if !storage::cached(&path) {
                            web::get(&path).await?;
                        }
                    }
                    Ok(())
                }));
                return;
            }
        }
        self.load_pair();
    }

    fn load_pair(&mut self) {
        let Some(sample) = self.samples.get(&self.selected) else {
            return;
        };
        let load = |name: &str| {
            let path = sample
                .variants
                .get(name)
                .map(|v| &v.preview)
                .or(sample.input.as_ref())
                .ok_or("Missing source image")?;
            ui::load(path)
        };
        self.images = load(&self.left).and_then(|a| load(&self.right).map(|b| (a, b)));
    }

    fn run(&mut self, project: &Project) {
        let Some(source) = self
            .samples
            .get(&self.selected)
            .and_then(|s| s.input.clone())
        else {
            return;
        };
        if self.job.is_some() || !METHODS.contains(&self.right.as_str()) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let mods = project.mods.clone();
        let folder = project.root.join("edits/workflows");
        let method = self.right.clone();
        #[cfg(target_arch = "wasm32")]
        {
            let path = folder.join(format!("{}-{method}.png", self.selected));
            let handle = web::Job::spawn(async move {
                let input = web::get(&source).await?;
                storage::write(&path, local::process(&input, &method)?)
                    .map_err(|e| e.to_string())?;
                Ok(path)
            });
            self.job = Some(Job {
                handle,
                method: self.right.clone(),
                source: self.selected.clone(),
            });
            self.message.clear();
        }
        #[cfg(not(target_arch = "wasm32"))]
        match thread::Builder::new().spawn(move || upscale(&mods, &folder, &source, &method)) {
            Ok(handle) => {
                self.job = Some(Job {
                    handle,
                    method: self.right.clone(),
                    source: self.selected.clone(),
                });
                self.message.clear();
            }
            Err(e) => self.message = e.to_string(),
        }
    }

    pub fn poll(&mut self, project: &Project, tx: &mut Tx, active: bool) -> bool {
        // A project may finish preparing examples between launch and the first visit.
        if active
            && std::mem::take(&mut self.samples_pending)
            && project.has("workflows/metrics.json")
        {
            let metrics = project.root.join("workflows/metrics.json");
            #[cfg(target_arch = "wasm32")]
            {
                self.metrics = Some(web::fetch(&metrics));
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.add_examples(
                    &project.root,
                    storage::read(metrics).map_err(|e| e.to_string()),
                );
                return true;
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            if let Some(data) = self.metrics.as_mut().and_then(web::Job::take) {
                self.metrics = None;
                self.add_examples(&project.root, data);
                return true;
            }
            if let Some(result) = self.loading.as_mut().and_then(web::Job::take) {
                self.loading = None;
                match result {
                    Ok(()) => self.load_pair(),
                    Err(msg) => self.images = Err(msg),
                }
                return true;
            }
            if let Some(event) = self.picker.as_mut().and_then(web::Job::take) {
                self.picker = None;
                match event {
                    Ok(file) => self.set_input(file),
                    Err(msg) => self.message = msg,
                }
                return true;
            }
            if let Some(result) = self.download.as_mut().and_then(web::Job::take) {
                self.download = None;
                if let Err(msg) = result {
                    self.message = msg;
                }
                return true;
            }
            if self.metrics.is_some()
                || self.loading.is_some()
                || self.picker.is_some()
                || self.download.is_some()
            {
                tx.wake_after(Duration::from_millis(32));
            }
        }
        let Some(pending) = self.job.as_mut() else {
            return false;
        };
        #[cfg(target_arch = "wasm32")]
        let Some(result) = pending.handle.take() else {
            tx.wake_after(Duration::from_millis(32));
            return false;
        };
        #[cfg(not(target_arch = "wasm32"))]
        if !pending.handle.is_finished() {
            tx.wake_after(Duration::from_millis(65));
            return false;
        }
        let Some(job) = self.job.take() else {
            return false;
        };
        #[cfg(not(target_arch = "wasm32"))]
        let result = job
            .handle
            .join()
            .unwrap_or_else(|_| Err("Workflow stopped unexpectedly.".into()));
        match result {
            Ok(path) => {
                if let Some(sample) = self.samples.get_mut(&job.source) {
                    sample.variants.insert(
                        job.method,
                        Variant {
                            preview: path.clone(),
                            output: path,
                            error: None,
                        },
                    );
                    if job.source == self.selected {
                        self.refresh();
                    }
                }
            }
            Err(msg) => self.message = msg,
        }
        true
    }

    pub fn view(&self, _cx: &mut Cx<Studio>, _: &Project) -> El {
        let current = self.samples.get(&self.selected);
        let variant = |name: &str| current.and_then(|s| s.variants.get(name));
        let result = variant(&self.right);
        let mut top = toolbar()
            .child(
                select(
                    "workflows.source",
                    if self.selected.is_empty() {
                        "Samples"
                    } else {
                        &self.selected
                    },
                    self.samples
                        .keys()
                        .map(|k| (k.clone(), k.clone()))
                        .collect(),
                    |s, k| s.workflows.choose(k),
                )
                .w(188.),
            )
            .child(button("workflows.open", "Open PNG…", false, |s| {
                #[cfg(target_arch = "wasm32")]
                if s.workflows.picker.is_none() {
                    s.workflows.picker = Some(web::pick(".png"));
                }
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(file) = rfd::FileDialog::new()
                    .add_filter("PNG", &["png"])
                    .pick_file()
                {
                    s.workflows.set_input(file);
                }
            }))
            .child(spacer());
        let measured = result.is_some_and(|v| v.error.is_some());
        #[cfg(target_arch = "wasm32")]
        if self.images.is_ok()
            && let Some(sample) = current.filter(|s| s.input.is_some())
        {
            top = top.child(self.downloads(sample));
        }
        if let Some(job) = &self.job {
            top = top.child(txt(format!("Running {}…", title(&job.method)), 13., GOLD));
        } else if self.images.is_ok()
            && current.is_some_and(|s| s.input.is_some())
            && (!cfg!(target_arch = "wasm32")
                || (!measured && METHODS[..3].contains(&self.right.as_str())))
        {
            top = top.child(primary("workflows.run", "Run right · 4×", |s| {
                s.workflows.run(&s.project)
            }));
        }
        if self.images.is_ok()
            && let Some(output) = result.map(|v| v.output.clone())
        {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let file = output.clone();
                top = top.child(button("workflows.file", "Open result", false, move |s| {
                    s.open(&file)
                }));
            }
            top = top.child(button(
                "workflows.apply",
                "Use in Textures",
                false,
                move |s| match s.textures.import_result(&output) {
                    Ok(()) => s.switch(Tab::Textures),
                    Err(msg) => s.error(msg),
                },
            ));
        }
        let mut available = vec![];
        if let Some(sample) = current {
            if sample.input.is_some() {
                available.push((ORIGINAL.into(), ORIGINAL.into()));
            }
            available.extend(sample.variants.keys().map(|k| (k.clone(), title(k).into())));
        }
        let choices = METHODS
            .iter()
            .map(|&m| (m.into(), title(m).into()))
            .collect();
        let picks = toolbar()
            .child(txt("A", 14., ACCENT))
            .child(
                select("workflows.left", title(&self.left), available, |s, id| {
                    s.workflows.message.clear();
                    s.workflows.left = id;
                    s.workflows.refresh();
                })
                .w(200.),
            )
            .child(txt("B", 14., GOLD))
            .child(
                select("workflows.right", title(&self.right), choices, |s, id| {
                    s.workflows.message.clear();
                    s.workflows.right = id;
                    s.workflows.refresh();
                })
                .w(200.),
            )
            .child(spacer())
            .child(txt("3 resamplers   ·   8 neural models", 12., MUTED));
        let details = match (variant(&self.left).and_then(|v| v.error), result) {
            (Some(a), Some(Variant { error: Some(b), .. })) => {
                format!("Mean RGB error at original size   ·   A  {a:.2}    B  {b:.2}    / 255")
            }
            (_, Some(Variant { error: Some(b), .. })) => {
                format!("Mean RGB error at original size   ·   B  {b:.2}    / 255")
            }
            (_, Some(v)) => v
                .output
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            #[cfg(target_arch="wasm32")]
            _ if !METHODS[..3].contains(&self.right.as_str()) =>
                "B shows input. Run the API graph in ComfyUI with this PNG in input/ and the matching model installed.".into(),
            _ => "B shows the input until you run the selected method.".into(),
        };
        let body = match &self.images {
            Ok((a, b)) => self
                .canvas
                .view("workflows.canvas", a, b, |s| &mut s.workflows.canvas),
            Err(msg) => panel().grow(1.).center().child(txt(msg, 14., MUTED)),
        };
        let footer = if self.message.is_empty() {
            txt(details, 12., MUTED)
        } else {
            txt(&self.message, 12., DANGER)
        };
        col()
            .grow(1.)
            .min_h(0.)
            .min_w(0.)
            .h_full()
            .gap(10.)
            .child(top)
            .child(picks)
            .child(body)
            .child(footer)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn first_visit_loads_samples_once_and_keeps_the_selected_input() {
        let folder = tempfile::tempdir().unwrap();
        let project = Project {
            root: folder.path().to_owned(),
            ..Project::locate()
        };
        let source = project.root.join("input.png");
        image::RgbaImage::new(1, 1).save(&source).unwrap();
        let mut panel = Workflows::new(&project);
        let mut tx = Tx::default();
        assert!(!panel.poll(&project, &mut tx, false));
        panel.set_input(source);
        let samples = project.root.join("workflows");
        fs::create_dir(&samples).unwrap();
        fs::write(
            samples.join("metrics.json"),
            r#"{"bicubic":{"party":["sample.png",1]}}"#,
        )
        .unwrap();
        assert!(panel.poll(&project, &mut tx, true));
        assert!(panel.samples.contains_key("party"));
        assert_eq!(panel.selected, "input.png");
        assert!(!panel.poll(&project, &mut tx, true));
    }

    #[test]
    fn comparisons_require_one_texture_key_per_sample() {
        let mut methods = Metrics::new();
        for method in ["bicubic", "lanczos"] {
            methods
                .entry(method.into())
                .or_default()
                .insert("menu".into(), ("key.png".into(), 0.45));
        }
        let folder = Path::new("samples");
        let cards = samples(folder, &methods).unwrap();
        assert_eq!(
            cards["menu"].variants["bicubic"].output,
            folder.join("bicubic/edits/key.png")
        );
        methods
            .get_mut("lanczos")
            .unwrap()
            .get_mut("menu")
            .unwrap()
            .0 = "other.png".into();
        assert!(samples(folder, &methods).is_err());
    }
}
