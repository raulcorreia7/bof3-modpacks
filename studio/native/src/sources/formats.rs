//! The shared format registry identifies slots. Work files are opened and
//! imported by the same codecs that the command-line tools use.
mod sound;
mod sprite;
mod textures;

use super::document::Document;
use bof3_formats::{self as fmt, Format, map, message};
use rune::Pixels;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Form {
    Indexed(usize),
    Words,
    Swatch,
    Palette,
    SpriteColors,
    Sheet(usize, usize),
    Timing(usize, usize),
    Script,
    Actors,
    Encounters,
    Layout,
    Mesh,
    Messages,
    Translation,
    Cue,
    Midi(usize),
    Wave(u32),
    SoundFont,
    Bank,
    Decoded,
    Stored,
}

impl Form {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Indexed(_) | Self::Words | Self::Swatch | Self::Sheet(..) => "png",
            Self::Script => "txt",
            Self::Translation => "po",
            Self::Mesh => "glb",
            Self::Midi(_) => "mid",
            Self::Wave(_) => "wav",
            Self::SoundFont => "sf2",
            Self::Bank => "vab",
            Self::Decoded => "bin",
            Self::Stored => "lz77",
            _ => "json",
        }
    }

    pub fn writable(self) -> bool {
        !matches!(
            self,
            Self::Stored | Self::SoundFont | Self::Cue | Self::Actors
        )
    }

    pub fn text(self) -> bool {
        matches!(self.extension(), "txt" | "json" | "po")
    }

    fn name(self) -> &'static str {
        match self {
            Self::Indexed(_) => "Indexed",
            Self::Words => "VRAM words",
            Self::Swatch => "Swatches",
            Self::Palette => "Palette",
            Self::SpriteColors => "Sprite palettes",
            Self::Sheet(..) => "Sheet",
            Self::Timing(..) => "Timing",
            Self::Script => "Animation script",
            Self::Actors => "Actor definitions",
            Self::Encounters => "Encounters",
            Self::Layout => "Map layout",
            Self::Mesh => "Terrain",
            Self::Messages => "Messages",
            Self::Translation => "Translation",
            Self::Cue => "Sound cues",
            Self::Midi(_) => "Sequence",
            Self::Wave(_) => "Sample",
            Self::SoundFont => "SoundFont",
            Self::Bank => "Whole bank",
            Self::Decoded => "Payload",
            Self::Stored => "Stored",
        }
    }

    pub fn label(self, doc: &Document) -> String {
        let detail = match self {
            Self::Indexed(i) => {
                let row = &doc.rows[i];
                format!(" {} bit · {},{}", row.depth.bits(), row.clut.x, row.clut.y)
            }
            Self::Sheet(s, p) | Self::Timing(s, p) => format!(" s{s} p{p}"),
            Self::Wave(i) => format!(" {i}"),
            Self::Midi(i) => format!(" {i}"),
            _ => String::new(),
        };
        format!(
            "{}{detail} · {}",
            self.name(),
            self.extension().to_uppercase()
        )
    }

    pub fn filename(self, doc: &Document) -> String {
        let key = match self {
            Self::Indexed(i) => format!("clut-{}-{}", doc.rows[i].clut.x, doc.rows[i].clut.y),
            Self::Sheet(s, p) | Self::Timing(s, p) => format!("s{s}-p{p}"),
            Self::Wave(n) => format!("sample-{n}"),
            Self::Midi(n) => format!("sequence-{n}"),
            _ => self.name().to_ascii_lowercase().replace(' ', "-"),
        };
        format!("{}-{:02}-{key}.{}", doc.stem(), doc.slot, self.extension())
    }
}

#[derive(Default)]
pub(super) struct Preview {
    pub bytes: Vec<u8>,
    pub companion: Option<Vec<u8>>,
    pub motion: Option<super::motion::Motion>,
    pub images: Option<[Pixels; 2]>,
    pub pcm: Vec<i16>,
    pub cue: Option<String>,
    pub detail: String,
    pub lines: Vec<std::ops::Range<usize>>,
}

impl Document {
    pub(super) fn choices(&mut self) -> Vec<Form> {
        use Format::*;
        let mut forms = match self.formats[self.slot] {
            VramUpload => self.textures(),
            ClutBlock => vec![Form::Swatch, Form::Palette],
            CharacterSprites | CharacterSpritesLz77 => self.sprite_choices(),
            AreaScriptTable | BattleScriptTable | MagicScriptTable => vec![Form::Script],
            AreaActorDefsTable => vec![Form::Actors],
            AreaEncounterTable => vec![Form::Encounters],
            AreaMapBundle => vec![Form::Layout, Form::Mesh],
            AreaMessageTable => vec![Form::Messages, Form::Translation],
            VabHeader | VabBody | SepPackage | CueTable => self.audio_choices(),
            _ => vec![],
        };
        forms.push(Form::Decoded);
        if self.formats[self.slot] == CharacterSpritesLz77 && !self.draft.contains(self.slot) {
            forms.push(Form::Stored);
        }
        forms
    }

    pub(super) fn render(&self, form: Form) -> Result<Preview, String> {
        use Form::*;
        let slot = self.slot;
        let base = self.payload(slot)?;
        let bytes = match form {
            Words | Indexed(_) | Swatch => return self.picture(form, base),
            SoundFont | Bank | Wave(_) | Midi(_) | Cue => return self.sound(form, base),
            Palette => fmt::clut::export(base),
            Sheet(..) | Timing(..) => return self.sprite_view(form, base),
            SpriteColors => return self.sprite_palettes(base),
            Script => fmt::script::text::export(base),
            Actors => fmt::scene::SceneTable::decode(base).map(|s| s.json().into_bytes()),
            Encounters => fmt::encounter::open::export(base),
            Layout => map::layout::export(base),
            Mesh => return terrain(base, self.stem()),
            Messages => message::table::export(base),
            Translation => message::po::export(base),
            Decoded => Ok(base.to_vec()),
            Stored => Ok(self.source.raw(slot)?.to_vec()),
        }
        .map_err(|e| e.to_string())?;
        Ok(Preview {
            bytes,
            ..Default::default()
        })
    }

    pub fn replace(&mut self, data: Vec<u8>) -> Result<bool, String> {
        use Form::*;
        let base = self.payload(self.slot)?;
        let preview = self.preview.as_ref().map_err(Clone::clone)?;
        if !self.form.writable() {
            return Err("This representation is for export only.".into());
        }
        // Unchanged audio, indexed colors and compressed streams must not be re-encoded.
        if data == preview.bytes {
            return Ok(false);
        }
        let bytes = match self.form {
            Sheet(..) | Timing(..) => self.import_sprite(&data, preview)?,
            Words | Indexed(_) | Swatch => self.import_picture(&data, preview)?,
            Bank => {
                let (h, b) = fmt::vab::split_file(&data).map_err(|e| e.to_string())?;
                let (vh, vb) = self.bank_pair(self.slot)?;
                return self.apply(vec![(vh, h), (vb, b)]);
            }
            Wave(n) => self.import_wave(n, &data)?,
            Midi(n) => sound::import_midi(base, n, &data)?,
            _ => match self.form {
                Palette => fmt::clut::import(&data),
                SpriteColors => fmt::sprite::import_palettes(&data, base),
                Script => fmt::script::text::import(&data, base),
                Encounters => fmt::encounter::open::import(&data, base),
                Layout => map::layout::import(&data, base),
                Mesh => map::terrain::import(&data, base),
                Messages => message::table::import(&data),
                Translation => message::po::import(&data, base),
                Decoded => Ok(data),
                _ => return Err("Choose an editable format.".into()),
            }
            .map_err(|e| e.to_string())?,
        };
        self.apply(vec![(self.slot, bytes)])
    }
}

fn terrain(base: &[u8], name: &str) -> Result<Preview, String> {
    let mesh = map::terrain::mesh_from_payload(base).map_err(|e| e.to_string())?;
    let bytes = map::terrain::glb_of_mesh(&mesh, name).ok_or("This area has no terrain mesh.")?;
    let size = format!(
        "{} × {} terrain · {} corners",
        mesh.columns,
        mesh.rows,
        mesh.positions.len()
    );
    Ok(Preview {
        bytes,
        detail: format!(
            "{size}\nEdit corner heights in your 3D tool. Keep cell positions, order and vertex count."
        ),
        ..Default::default()
    })
}
