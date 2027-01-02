//! Play and Mix share installed media choices. Edited scores and EMI entries stay local.
use super::*;
use serde::Serialize;

pub(super) type Portable = serde_json::Map<String, serde_json::Value>;

const AUDIO: Options = &[
    ("", "Stock"),
    ("xa", "XA"),
    ("banks", "Banks"),
    ("xa+banks", "XA + banks"),
];
const MOVIE: Options = &[
    ("", "Stock"),
    ("faithful", "Faithful"),
    ("detail", "Detail"),
    ("anime", "Anime"),
];
const TIER: Options = &[
    ("", "Auto"),
    ("720", "720p"),
    ("1080", "1080p"),
    ("1440", "1440p"),
];
const CHARACTER: Options = &[
    ("", "Game setting"),
    ("off", "Off"),
    ("warm", "Warm"),
    ("clear", "Clear"),
];
const LOW_PASS: Options = &[("", "Game setting"), ("on", "On"), ("off", "Off")];

#[derive(Default, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Settings {
    audio: String,
    movie: String,
    tier: String,
    character: String,
    low_pass: String,
    xa: BTreeSet<String>,
    banks: BTreeSet<String>,
    scores: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    archives: BTreeSet<String>,
}

#[derive(Default)]
pub(super) struct Installed {
    xa: BTreeSet<String>,
    banks: BTreeSet<String>,
    scores: BTreeSet<String>,
    archives: BTreeSet<String>,
    movies: BTreeSet<String>,
    aggregate: bool,
}

fn stems(dir: &Path) -> BTreeSet<String> {
    storage::files(dir)
        .into_iter()
        .filter_map(|p| {
            if !matches!(p.extension()?.to_str(), Some("zip" | "pk4")) {
                return None;
            }
            let stem = p.file_stem()?.to_str()?;
            (!stem.starts_with('-') && !stem.is_empty()).then(|| stem.to_owned())
        })
        .collect()
}

fn local_edits(root: &Path, folder: &str) -> BTreeSet<String> {
    if cfg!(target_arch = "wasm32") {
        BTreeSet::new()
    } else {
        stems(&root.join(folder))
    }
}

impl Installed {
    pub fn read(root: &Path) -> Self {
        let packs = root.join("audio/packs");
        let mut xa = stems(&packs.join("xa"));
        xa.retain(|s| s.starts_with("xa-"));
        let groups: Vec<_> = xa
            .iter()
            .filter_map(|s| s.split('-').nth(1).map(str::to_owned))
            .collect();
        xa.extend(groups);
        let mut banks = stems(&packs.join("banks/by-bank"));
        let families: Vec<_> = banks
            .iter()
            .filter_map(|s| s.split_once('_').map(|(family, _)| family.to_owned()))
            .collect();
        banks.extend(families);
        Self {
            xa,
            banks,
            aggregate: storage::is_file(packs.join("banks/banks.zip"))
                || storage::is_file(packs.join("banks/banks.pk4")),
            movies: stems(&root.join("movies")),
            scores: local_edits(root, "edits/music"),
            archives: local_edits(root, "edits/archives"),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn resolve_pack(dir: &Path, stem: &str) -> std::path::PathBuf {
    let primary = dir.join(format!("{stem}.zip"));
    if storage::is_file(&primary) {
        return primary;
    }
    let legacy = dir.join(format!("{stem}.pk4"));
    if storage::is_file(&legacy) {
        legacy
    } else {
        primary
    }
}

impl Settings {
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn restore_local_edits(&mut self, saved: &Self) {
        self.scores.clone_from(&saved.scores);
        self.archives.clone_from(&saved.archives);
    }

    fn has_xa(&self) -> bool {
        matches!(self.audio.as_str(), "xa" | "xa+banks")
    }
    fn has_banks(&self) -> bool {
        matches!(self.audio.as_str(), "banks" | "xa+banks")
    }

    pub fn portable(&self) -> Portable {
        let mut options = serde_json::Map::new();
        for (key, value) in [
            ("audio", &self.audio),
            ("movie", &self.movie),
            ("character", &self.character),
            ("low_pass", &self.low_pass),
        ] {
            if !value.is_empty() {
                options.insert(key.into(), value.clone().into());
            }
        }
        if !self.movie.is_empty() && !self.tier.is_empty() {
            options.insert("tier".into(), self.tier.clone().into());
        }
        if self.has_xa() && !self.xa.is_empty() {
            options.insert("xa".into(), serde_json::json!(self.xa));
        }
        if self.has_banks() && !self.banks.is_empty() {
            options.insert("banks".into(), serde_json::json!(self.banks));
        }
        options
    }

    pub fn from_mix(value: Portable, available: &Installed) -> Result<Self, String> {
        if value.contains_key("scores") || value.contains_key("archives") {
            return Err("Only installed media IDs can be shared".into());
        }
        let m: Self =
            serde_json::from_value(value.clone().into()).map_err(|_| "Invalid mix media")?;
        if (!m.has_xa() && !m.xa.is_empty())
            || (!m.has_banks() && !m.banks.is_empty())
            || (m.movie.is_empty() && !m.tier.is_empty())
        {
            return Err("Media selection conflicts with the active preset".into());
        }
        for (key, count) in [("xa", m.xa.len()), ("banks", m.banks.len())] {
            if value
                .get(key)
                .and_then(|v| v.as_array())
                .is_some_and(|ids| ids.len() != count)
            {
                return Err("Duplicate audio selection".into());
            }
        }
        m.validate(available)?;
        Ok(m)
    }

    pub fn validate(&self, available: &Installed) -> Result<(), String> {
        for (options, value) in [
            (AUDIO, &self.audio),
            (MOVIE, &self.movie),
            (TIER, &self.tier),
            (CHARACTER, &self.character),
            (LOW_PASS, &self.low_pass),
        ] {
            if !options.iter().any(|(id, _)| id == value) {
                return Err("Unknown media setting".into());
            }
        }
        if self.has_xa() && (available.xa.is_empty() || !self.xa.is_subset(&available.xa)) {
            return Err("Missing XA packs. Select Stock or install the XA library.".into());
        }
        if self.has_banks()
            && (self.banks.is_empty() && !available.aggregate
                || !self.banks.is_subset(&available.banks))
        {
            return Err("Missing bank packs. Select Stock or install the bank library.".into());
        }
        if !self.movie.is_empty() && !available.movies.contains(&self.movie) {
            return Err("Missing opening pack. Choose Stock or install this movie.".into());
        }
        if !self.scores.is_subset(&available.scores) {
            return Err("Missing score edits under edits/music".into());
        }
        if !self.archives.is_subset(&available.archives) {
            return Err("Missing game file edits under edits/archives".into());
        }
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn append(
        &self,
        cmd: &mut Command,
        root: &Path,
        available: &Installed,
    ) -> Result<(), String> {
        self.validate(available)?;
        cmd.arg("--root").arg(root);
        for (flag, value) in [
            ("--audio", &self.audio),
            ("--movie", &self.movie),
            ("--audio-character", &self.character),
            ("--low-pass", &self.low_pass),
        ] {
            if !value.is_empty() {
                cmd.arg(flag).arg(value);
            }
        }
        if !self.movie.is_empty() && !self.tier.is_empty() {
            cmd.args(["--opening-tier", &self.tier]);
        }
        if self.has_xa() {
            for key in &self.xa {
                cmd.args(["--xa", key]);
            }
        }
        if self.has_banks() {
            for key in &self.banks {
                cmd.args(["--bank", key]);
            }
        }
        for (flag, folder, keys) in [
            ("--score", "edits/music", &self.scores),
            ("--asset-file", "edits/archives", &self.archives),
        ] {
            for key in keys {
                cmd.arg(flag).arg(resolve_pack(&root.join(folder), key));
            }
        }
        Ok(())
    }
}

fn choice(key: &str, value: &str, options: Options, set: fn(&mut Settings) -> &mut String) -> El {
    let caption = options
        .iter()
        .find(|row| row.0 == value)
        .map_or("Default", |row| row.1);
    let list = options
        .iter()
        .map(|(id, label)| (id.to_string(), label.to_string()))
        .collect();
    select(format!("play.media.{key}"), caption, list, move |s, id| {
        *set(&mut s.play.media) = id
    })
    .w(148.)
}

fn picker(
    play: &Play,
    key: &'static str,
    sets: fn(&Play) -> (&BTreeSet<String>, &BTreeSet<String>),
    access: fn(&mut Settings) -> &mut BTreeSet<String>,
) -> El {
    let mut list = col().key(format!("play.media.{key}.list")).gap(4.);
    let (available, selected) = sets(play);
    let empty = match key {
        "score" => "Original score",
        "archive" => "Original files",
        _ => "All installed",
    };
    let label = if selected.is_empty() {
        empty.to_string()
    } else {
        format!("{} selected", selected.len())
    };
    let mut bar = toolbar().child(txt(label, 13., MUTED).w(116.));
    if available.len() > selected.len() || !available.is_subset(selected) {
        bar = bar.child(
            select_lazy(
                format!("play.media.add.{key}"),
                format!("Add {key}…"),
                move |s| {
                    let (available, selected) = sets(&s.play);
                    available
                        .difference(selected)
                        .map(|id| (id.clone(), id.clone()))
                        .collect()
                },
                move |s, id| {
                    access(&mut s.play.media).insert(id);
                },
            )
            .w(196.),
        );
    }
    if !selected.is_empty() {
        bar = bar.child(button(
            format!("play.media.clear.{key}"),
            empty,
            false,
            move |s| access(&mut s.play.media).clear(),
        ));
    }
    list = list.child(bar);
    for id in selected {
        let value = id.clone();
        list = list.child(
            toolbar()
                .key(format!("play.media.{key}.row.{id}"))
                .child(txt(id, 13., ACCENT).grow(1.).truncate())
                .child(button(
                    format!("play.media.{key}.{id}"),
                    "Remove",
                    false,
                    move |s| {
                        access(&mut s.play.media).remove(&value);
                    },
                )),
        );
    }
    list
}

impl Play {
    pub(super) fn media_view(&self) -> El {
        let m = &self.media;
        let library = &self.media_files;
        let title = if cfg!(target_arch = "wasm32") {
            "Sound and opening"
        } else {
            "Game files and media"
        };
        let bar = toolbar().child(txt(title, 18., TEXT)).child(spacer());
        #[cfg(not(target_arch = "wasm32"))]
        let bar = bar.child(button("play.media.refresh", "Refresh", false, |s| {
            s.play.media_files = Installed::read(&s.play.root);
        }));
        let mut content = scroll("media").gap(10.).child(bar.child(button(
            "play.media.stock",
            "Reset to stock",
            false,
            |s| s.play.media = Settings::default(),
        )));
        #[cfg(not(target_arch = "wasm32"))]
        {
            content = content.child(txt("Archive edits",14.,TEXT))
                .child(txt("Save Field or Game Files ZIPs under edits/archives, then refresh. Select packs that change different entries.",13.,MUTED).wrap());
            if !library.archives.is_empty() || !m.archives.is_empty() {
                content = content.child(picker(
                    self,
                    "archive",
                    |p| (&p.media_files.archives, &p.media.archives),
                    |m| &mut m.archives,
                ));
            }
        }
        content = content
            .child(row().key("play.media.sound").gap(12.)
                .child(field("Audio packs",choice("audio",&m.audio,AUDIO,|m|&mut m.audio)))
                .child(field("Sound character",choice("character",&m.character,CHARACTER,|m|&mut m.character)))
                .child(field("Low-pass filter",choice("lowpass",&m.low_pass,LOW_PASS,|m|&mut m.low_pass))))
            .child(txt("XA covers streamed voices, spells, scenes and the opening. Banks change instruments and sound effects while retaining the score.",13.,MUTED).key("play.media.sound.about").wrap());
        if let Err(message) = m.validate(library) {
            content = content.child(txt(message, 13., DANGER).key("play.media.error").wrap());
        }
        if m.has_xa() {
            content = content
                .child(txt("XA groups and packs", 14., TEXT).key("play.media.xa.title"))
                .child(picker(
                    self,
                    "XA",
                    |p| (&p.media_files.xa, &p.media.xa),
                    |m| &mut m.xa,
                ));
        }
        if m.has_banks() {
            content = content
                .child(
                    txt(
                        "Banks · select bgm for music instruments or an individual bank",
                        14.,
                        TEXT,
                    )
                    .key("play.media.bank.title")
                    .wrap(),
                )
                .child(picker(
                    self,
                    "bank",
                    |p| (&p.media_files.banks, &p.media.banks),
                    |m| &mut m.banks,
                ));
        }
        let mut movie = row().key("play.media.opening").gap(12.).child(field(
            "Opening movie",
            choice("movie", &m.movie, MOVIE, |m| &mut m.movie),
        ));
        if !m.movie.is_empty() {
            movie = movie.child(field(
                "Resolution",
                choice("tier", &m.tier, TIER, |m| &mut m.tier),
            ));
        }
        content=content.child(movie)
            .child(txt("Movie packs replace the picture and show the opening. Choose XA separately to replace the soundtrack.",13.,MUTED).key("play.media.movie.about").wrap());
        #[cfg(not(target_arch = "wasm32"))]
        {
            content=content
            .child(txt("Score edits",14.,TEXT).key("play.media.score.title"))
            .child(txt("Place edited sequence ZIPs under edits/music, then refresh. Save setup keeps archive and score selections on this computer. Export mix omits them.",13.,MUTED).key("play.media.score.about").wrap());
            if !library.scores.is_empty() || !m.scores.is_empty() {
                content = content.child(picker(
                    self,
                    "score",
                    |p| (&p.media_files.scores, &p.media.scores),
                    |m| &mut m.scores,
                ));
            }
        }
        content
    }
}
