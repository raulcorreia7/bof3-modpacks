//! Texture editor for one replacement archive at a time.
mod browser;
#[cfg(any(test, target_arch = "wasm32"))]
mod catalog;
mod document;
mod inspector;
pub(crate) mod key;
#[cfg(target_arch = "wasm32")]
mod network;
mod view;

use crate::canvas::{Brush, Canvas};
use crate::ui::*;
use crate::{Project, Studio, label};
use browser::Browser;
use document::{Channel, Document};
use rune::Pixels;
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Compare,
    Paint,
    Erase,
}

pub struct Textures {
    browser: Browser,
    pane: view::Pane,
    #[cfg(target_arch = "wasm32")]
    catalog: Option<crate::web::Job<Browser>>,
    #[cfg(target_arch = "wasm32")]
    requested: Option<browser::Target>,
    #[cfg(target_arch = "wasm32")]
    task: Option<network::Task>,
    current: usize,
    doc: Option<Document>,
    error: String,
    pending: Option<(usize, String)>,
    reference: String,
    reference_installed: bool,
    canvas: Canvas,
    left: Option<Pixels>,
    right: Option<Pixels>,
    channel: Channel,
    tool: Tool,
    size: u32,
    color: [u8; 3],
    power: u8,
    adjusting: [i32; 4],
    swatches: Vec<[u8; 3]>,
    selected: Option<[u8; 3]>,
}

fn preferred(pack: &str) -> &'static str {
    if pack.starts_with("faithful-portraits-") {
        "rework"
    } else {
        "revamp"
    }
}

impl Textures {
    pub(crate) fn pin(
        &self,
        project: &Project,
        side: crate::compare::Side,
    ) -> Result<crate::compare::Pin, String> {
        use crate::compare::{Origin, Pin, Side, Source};

        #[cfg(target_arch = "wasm32")]
        if self.task.is_some() || self.requested.is_some() {
            return Err("Wait for the selected texture.".into());
        }
        let doc = self.doc.as_ref().ok_or("Select a texture.")?;
        let key = &doc.key;
        let original = Source::File(
            self.original_path(project, key)
                .ok_or("Missing native texture.")?,
        );
        if side == Side::A {
            if self.reference == "Original" {
                return Ok(Pin::new(
                    format!("draw:{key}:1x"),
                    format!("{key} · Legacy 1×"),
                    Origin::Raster,
                    original.clone(),
                )
                .original(original)
                .detail("Decoded 1× texture PNG"));
            }
            let pixels = self.left.as_ref().ok_or("No reference pixels.")?;
            let reference = crate::compare::adapters::png(format!("{key}.png"), pixels)?;
            let mut pin = Pin::new(
                format!("draw:{key}:{}:ref:{:?}", self.reference, pixels.signature()),
                format!("{key} · {}", label(&self.reference)),
                Origin::Layer,
                Source::Pixels(pixels.clone()),
            )
            .original(original)
            .modern(reference);
            if self.reference_installed {
                pin = pin.draws(vec![(key.clone(), self.reference.clone())]);
            }
            return Ok(pin);
        }
        let channel = match self.channel {
            Channel::Color => "color",
            Channel::Glow => "glow",
            Channel::Coverage => "coverage",
        };
        let bytes = doc.png(self.channel, self.adjusting)?;
        let stamp = crate::compare::adapters::stamp(&bytes);
        let edition = &doc.edition;
        let modern = Source::Bytes(format!("{key}.png"), bytes.into());
        let installed = doc.installed() && self.adjusting == [0; 4];
        let mut pin = Pin::new(
            format!("draw:{key}:{edition}:{channel}:{installed}:{stamp}"),
            format!("{} · {channel} · {key}", label(edition)),
            Origin::Layer,
            modern.clone(),
        )
        .original(original)
        .modern(modern);
        if installed {
            pin = pin
                .draws(vec![(key.clone(), edition.clone())])
                .detail("1× source · PK4 includes the installed color and masks.");
        } else {
            pin = pin.detail("Frozen working layer · Use Textures to build the edited pack.");
        }
        Ok(pin)
    }

    pub fn new(_project: &Project) -> Self {
        let this = Self {
            browser: Browser::default(),
            pane: view::Pane::Preview,
            #[cfg(target_arch = "wasm32")]
            catalog: None,
            #[cfg(target_arch = "wasm32")]
            requested: None,
            #[cfg(target_arch = "wasm32")]
            task: None,
            current: 0,
            doc: None,
            error: String::new(),
            pending: None,
            reference: "Original".into(),
            reference_installed: false,
            canvas: Canvas::default(),
            left: None,
            right: None,
            channel: Channel::Color,
            tool: Tool::Compare,
            size: 2,
            color: [255, 208, 109],
            power: 255,
            adjusting: [0; 4],
            swatches: Vec::new(),
            selected: None,
        };
        #[cfg(not(target_arch = "wasm32"))]
        let this = {
            let mut editor = this;
            match Browser::new(_project) {
                Err(e) => editor.error = e,
                Ok(browser) => {
                    editor.browser = browser;
                    editor.open_default(_project);
                }
            }
            editor
        };
        this
    }

    fn open_default(&mut self, project: &Project) {
        let index = self.browser.initial_page(project);
        let target = preferred(&self.browser.items[index].pack);
        self.current = index;
        self.pane = view::Pane::Preview;
        if let Err(e) = self.load(project, index, target) {
            self.error = e;
        }
    }

    pub fn dirty(&self) -> bool {
        self.adjusting != [0; 4] || self.doc.as_ref().is_some_and(Document::dirty)
    }

    pub(crate) fn preview_edit(&self, key: &str, edition: &str) -> Option<image::RgbaImage> {
        self.doc
            .as_ref()
            .filter(|doc| doc.key == key && doc.edition == edition && self.dirty())
            .map(|doc| doc.preview(self.adjusting))
    }

    pub fn selected_key(&self) -> Option<String> {
        self.browser
            .items
            .get(self.current)
            .map(|asset| asset.key.clone())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn load(&mut self, project: &Project, index: usize, target: &str) -> Result<(), String> {
        self.open(project, index, target)
    }

    fn open(&mut self, project: &Project, index: usize, target: &str) -> Result<(), String> {
        let asset = &self.browser.items[index];
        let doc = Document::new(project, &asset.key, &asset.pack, target)?;
        self.swatches = inspector::palette(&doc.original);
        self.selected = None;
        self.doc = Some(doc);
        self.current = index;
        self.pane = view::Pane::Preview;
        self.adjusting = [0; 4];
        self.pending = None;
        self.tool = Tool::Compare;
        self.canvas = Canvas::default();
        self.refresh();
        if self
            .show_reference(project, self.reference.clone())
            .is_err()
        {
            self.show_reference(project, "Original".into())?;
        }
        Ok(())
    }

    fn choose(s: &mut Studio, index: usize, target: Option<String>) {
        let t = &mut s.textures;
        t.pane = view::Pane::Preview;
        let asset = &t.browser.items[index];
        let target = target.unwrap_or_else(|| {
            if let Some(doc) = &t.doc
                && t.browser.items[t.current].group() == asset.group()
            {
                doc.edition.clone()
            } else {
                preferred(&asset.pack).into()
            }
        });
        if index == t.current && t.doc.as_ref().is_some_and(|doc| doc.edition == target) {
            return;
        }
        if t.dirty() {
            t.pending = Some((index, target));
        } else if let Err(e) = t.load(&s.project, index, &target) {
            s.error(e);
        }
    }

    fn show_reference(&mut self, project: &Project, edition: String) -> Result<(), String> {
        let doc = self.doc.as_ref().ok_or("Select a texture")?;
        self.left = Some(if edition == "Original" {
            self.reference_installed = false;
            pixels(&doc.original)
        } else {
            let item = &self.browser.items[self.current];
            let reference = Document::new(project, &item.key, &item.pack, &edition)?;
            self.reference_installed = reference.installed();
            pixels(&reference.preview([0; 4]))
        });
        self.reference = edition;
        Ok(())
    }

    fn refresh(&mut self) {
        self.right = self
            .doc
            .as_ref()
            .map(|d| pixels(&d.layer(self.channel, self.adjusting).into_rgba8()));
    }

    fn commit(&mut self) {
        if let Some(doc) = &mut self.doc
            && self.adjusting != [0; 4]
        {
            doc.apply(self.adjusting);
            self.adjusting = [0; 4];
        }
    }

    fn edit(&mut self, action: impl FnOnce(&mut Document)) {
        self.commit();
        if let Some(doc) = &mut self.doc {
            action(doc);
        }
        self.refresh();
    }

    fn brush(&self) -> Option<Brush> {
        if self.tool == Tool::Compare {
            return None;
        }
        let [r, g, b] = self.color;
        let color = match (self.tool, self.channel) {
            (Tool::Erase, _) => [0; 4],
            (_, Channel::Color) => [r, g, b, 255],
            _ => [self.power, self.power, self.power, 255],
        };
        Some(Brush {
            color,
            size: self.size,
        })
    }

    fn paint(s: &mut Studio, points: Vec<[u32; 2]>) {
        let t = &mut s.textures;
        if let Some(brush) = t.brush() {
            let channel = t.channel;
            t.edit(|d| d.paint(&points, brush.color, brush.size, channel));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn build(s: &mut Studio) -> bool {
        let t = &mut s.textures;
        t.commit();
        let Some(doc) = &mut t.doc else { return false };
        match doc.build(&s.project) {
            Ok(path) => {
                s.notice(format!("Built {}", path.display()));
                true
            }
            Err(e) => {
                s.error(e);
                false
            }
        }
    }

    fn switch_pending(s: &mut Studio, save: bool) {
        if save && !Self::build(s) {
            return;
        }
        if let Some((index, name)) = s.textures.pending.take()
            && let Err(e) = s.textures.load(&s.project, index, &name)
        {
            s.error(e);
        }
    }

    pub fn import_result(&mut self, path: &Path) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        if self.task.is_some() {
            return Err("Finish the current texture operation first.".into());
        }
        self.import(path, Channel::Color)
    }

    fn import(&mut self, path: &Path, channel: Channel) -> Result<(), String> {
        self.commit();
        self.doc
            .as_mut()
            .ok_or("Select a texture")?
            .import(path, channel)?;
        self.channel = channel;
        self.refresh();
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn export(&self, project: &Project) -> Result<Option<PathBuf>, String> {
        let doc = self.doc.as_ref().ok_or("Select a texture")?;
        let dir = project.root.join("edits").join(match self.channel {
            Channel::Color => "png",
            Channel::Glow => "brightmaps",
            Channel::Coverage => "coverage",
        });
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let Some(path) = rfd::FileDialog::new()
            .set_directory(&dir)
            .set_file_name(format!("{}.png", doc.key))
            .add_filter("PNG", &["png"])
            .save_file()
        else {
            return Ok(None);
        };
        let output = path.with_extension("png");
        let root = project.root.canonicalize().map_err(|e| e.to_string())?;
        let parent = output
            .parent()
            .ok_or("Select an export folder")?
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if output.is_symlink()
            || (parent.starts_with(&root)
                && (!parent.starts_with(root.join("edits"))
                    || parent.starts_with(root.join("edits/desktop"))))
        {
            return Err("Choose an export directory outside the source and build folders.".into());
        }
        let tmp = tempfile::NamedTempFile::new_in(&parent).map_err(|e| e.to_string())?;
        doc.layer(self.channel, self.adjusting)
            .save_with_format(tmp.path(), image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        tmp.persist(&output).map_err(|e| e.to_string())?;
        Ok(Some(output))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn pick_file(s: &mut Studio) {
        let mode = s.textures.channel;
        let types: &[&str] = if mode == Channel::Color {
            &["png", "webp", "tif", "tiff", "jpg", "jpeg"]
        } else {
            &["png"]
        };
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Artwork", types)
            .pick_file()
        {
            match s.textures.import(&path, mode) {
                Ok(()) => s.notice("Imported into the working layer"),
                Err(e) => s.error(e),
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn save_png(s: &mut Studio) {
        match s.textures.export(&s.project) {
            Ok(Some(path)) => s.notice(format!("Exported {}", path.display())),
            Err(e) => s.error(e),
            Ok(None) => {}
        }
    }
}
