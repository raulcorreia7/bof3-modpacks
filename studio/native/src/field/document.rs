//! An editor keeps the source archive immutable. Imported entries form its
//! baseline, so a change to the map preserves other edits in an imported pack.
use super::{
    area_number,
    model::{Area, Layers},
};
use crate::archive::{self, Archive};
use rune::Pixels;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

type Changes = Vec<(usize, Vec<u8>)>;

pub(super) struct Disc {
    pub areas: BTreeMap<usize, String>,
    exe: Option<Vec<u8>>,
    game: Option<Vec<u8>>,
    first: Option<Vec<u8>>,
}

const COMMON: [&str; 3] = ["SLUS_004.22", "BIN/ETC/GAME.EMI", "BIN/ETC/FIRST.EMI"];

impl Disc {
    pub fn read(root: &Path) -> Result<Self, String> {
        let areas = archive::files(root)?
            .into_iter()
            .filter_map(|file| area_number(&file.path).map(|id| (id, file.path)))
            .collect::<BTreeMap<_, _>>();
        if areas.is_empty() {
            return Err("The disc index has no area archives.".into());
        }
        let [exe, game, first] = COMMON.map(|name| archive::read(root, name).ok());
        Ok(Self {
            areas,
            exe,
            game,
            first,
        })
    }

    fn area(&self, id: usize, archive: &Archive) -> Result<Area, String> {
        let area = Area::read(
            id,
            archive,
            self.exe.as_deref(),
            self.game.as_deref(),
            self.first.as_deref(),
        )?;
        if area.width() == 0 || area.height() == 0 {
            return Err(format!("Area {id:03} has no terrain cells."));
        }
        Ok(area)
    }

    pub fn load(&self, root: &Path, id: usize) -> Result<Document, String> {
        let path = self
            .areas
            .get(&id)
            .ok_or_else(|| format!("Area {id:03} is missing from this disc."))?;
        let archive =
            Archive::parse(path, archive::read(root, path)?)?.with_executable(self.exe.as_deref());
        let area = self.area(id, &archive)?;
        // Keep the disc's script sections even when an imported archive
        // replaces the editable scene table or changes a placement.
        let sections = area
            .actor_list()
            .iter()
            .filter_map(|a| Some((a.record.at, a.scene?.script_section)))
            .collect();
        Ok(Document {
            id,
            archive,
            area,
            sections,
            imported: vec![],
            saved: vec![],
            dirty: false,
        })
    }
}

pub(super) struct Document {
    pub id: usize,
    pub archive: Archive,
    pub area: Area,
    pub sections: BTreeMap<usize, u8>,
    imported: Changes,
    saved: Changes,
    pub dirty: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Output {
    Pack,
    Emi,
    Glb,
    Png,
}

impl Document {
    pub fn changed(&self) -> bool {
        !self.imported.is_empty() || self.area.dirty()
    }
    pub fn compare(&mut self) {
        self.dirty = if self.saved.is_empty() {
            self.area.dirty()
        } else {
            self.saved != self.area.changes()
        };
    }
    pub fn saved(&mut self) {
        self.saved = self.area.changes();
        self.dirty = false;
    }

    pub fn import(&mut self, disc: &Disc, name: &str, bytes: Vec<u8>) -> Result<(), String> {
        let ext = Path::new(name)
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        if ext == "glb" {
            self.area.import_glb(&bytes)?;
            self.compare();
            return Ok(());
        }
        let path = self.archive.path();
        let data = match ext.as_str() {
            "zip" | "pk4" => self.archive.patched(&self.archive.pack_entries(&bytes)?)?,
            "emi" => {
                if let Some(id) = area_number(&format!("BIN/WORLD00/{}", name.to_ascii_uppercase()))
                    && id != self.id
                {
                    return Err(format!("Open area {id:03} before importing {name}."));
                }
                bytes
            }
            _ => return Err("Choose an area EMI, its ZIP/PK4 pack, or a field GLB.".into()),
        };
        let archive = Archive::parse(path, data)?;
        let changes = archive.changes_from(&self.archive)?;
        let area = disc.area(self.id, &archive)?;
        self.area.replace_draft(area, &changes);
        self.imported = changes;
        self.saved.clear();
        self.dirty = false;
        Ok(())
    }

    fn combined(&self) -> Changes {
        let mut changes = self.imported.iter().cloned().collect::<BTreeMap<_, _>>();
        changes.extend(self.area.changes());
        changes.retain(|&id, bytes| self.archive.decoded(id).ok() != Some(bytes.as_slice()));
        changes.into_iter().collect()
    }
    pub fn export(&self, kind: Output, layers: Layers) -> Result<(String, Vec<u8>), String> {
        let stem = format!("AREA{:03}", self.id);
        match kind {
            Output::Pack => {
                let changes = self.combined();
                if changes.is_empty() {
                    return Err("Edit the field before exporting a ZIP pack.".into());
                }
                Ok((format!("{stem}.zip"), self.archive.pack(&changes)?))
            }
            Output::Emi => Ok((
                format!("{stem}.EMI"),
                self.archive.patched(&self.combined())?,
            )),
            Output::Glb => Ok((format!("{stem}.glb"), self.area.export_glb(&stem)?)),
            Output::Png => {
                let mut bytes = std::io::Cursor::new(Vec::new());
                self.area
                    .image(layers, None)
                    .write_to(&mut bytes, image::ImageFormat::Png)
                    .map_err(|e| e.to_string())?;
                Ok((format!("{stem}.png"), bytes.into_inner()))
            }
        }
    }

    pub fn image(&self, layers: Layers) -> Pixels {
        let map = self.area.image(layers, None);
        Pixels::from_rgba(map.width(), map.height(), map.into_raw())
    }
}

// Decode once per area on a native worker. The browser prefetches just this
// archive and the shared field resources via Studio's virtual project.
#[cfg(target_arch = "wasm32")]
pub(super) type Job<T> = crate::web::Job<T>;

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct Job<T>(std::sync::mpsc::Receiver<Result<T, String>>);
#[cfg(not(target_arch = "wasm32"))]
impl<T: Send + 'static> Job<T> {
    pub(super) fn spawn(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Self {
        let (send, recv) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = send.send(work());
        });
        Self(recv)
    }
    pub fn take(&self) -> Option<Result<T, String>> {
        match self.0.try_recv() {
            Ok(v) => Some(v),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err("The field loader stopped.".into())),
        }
    }
}

pub(super) fn index(root: PathBuf) -> Job<Disc> {
    #[cfg(target_arch = "wasm32")]
    return Job::spawn(async move {
        crate::web::get(&root.join("disc/index.json")).await?;
        for name in COMMON {
            if let Ok(path) = archive::path(&root, name) {
                let _ = crate::web::get(&path).await;
            }
        }
        Disc::read(&root)
    });
    #[cfg(not(target_arch = "wasm32"))]
    Job::spawn(move || Disc::read(&root))
}

pub(super) fn open(root: PathBuf, disc: Arc<Disc>, id: usize) -> Job<Document> {
    #[cfg(target_arch = "wasm32")]
    return Job::spawn(async move {
        if let Some(name) = disc.areas.get(&id) {
            crate::web::get(&archive::path(&root, name)?).await?;
        }
        disc.load(&root, id)
    });
    #[cfg(not(target_arch = "wasm32"))]
    Job::spawn(move || disc.load(&root, id))
}
