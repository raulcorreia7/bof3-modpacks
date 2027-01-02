#![forbid(unsafe_code)]

mod archive;
mod audio;
mod canvas;
mod compare;
mod composer;
mod dialogue;
mod duplicates;
mod effects;
mod field;
mod game_data;
mod home;
mod library;
mod listening;
mod maps;
mod media;
mod movies;
mod music;
mod palettes;
mod play;
mod projects;
mod scenes;
mod showcase;
mod sources;
mod sprites;
pub mod storage;
mod textures;
mod timeline;
mod ui;
#[cfg(target_arch = "wasm32")]
pub mod web;
mod workflows;

use rune::{App, AppSpec, CloseResponse, Color, Cx, El, Key, KeyEvent, TextEdit, Tx, col, el, row};
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::env;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ui::{ACCENT, DANGER, MUTED, TEXT, txt};
use web_time::Instant;

include!(concat!(env!("OUT_DIR"), "/editions.rs"));

fn label(id: &str) -> &str {
    EDITION_INFO.iter().find(|e| e.0 == id).map_or(id, |e| e.1)
}

struct Project {
    root: PathBuf,
    #[cfg(not(target_arch = "wasm32"))]
    mods: PathBuf,
    #[cfg(not(target_arch = "wasm32"))]
    python: PathBuf,
}

#[cfg(test)]
fn test_root() -> PathBuf {
    std::env::var_os("BOF3_MODPACKS_ROOT")
        .or_else(|| std::env::var_os("BOF3_STUDIO"))
        .filter(|root| !root.is_empty())
        .expect("Set BOF3_MODPACKS_ROOT to an installed test project")
        .into()
}

impl Project {
    #[cfg(test)]
    fn fixture(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            #[cfg(not(target_arch = "wasm32"))]
            mods: PathBuf::new(),
            #[cfg(not(target_arch = "wasm32"))]
            python: PathBuf::new(),
        }
    }

    pub(crate) fn has(&self, relative: &str) -> bool {
        storage::published(&storage::catalog(self.root.join(relative)))
    }

    pub(crate) fn has_textures(&self) -> bool {
        self.has("originals/textures.json")
    }

    #[cfg(target_arch = "wasm32")]
    fn locate() -> Self {
        Self {
            root: PathBuf::from("/"),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn locate() -> Self {
        let home = env::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let root = env::var_os("BOF3_MODPACKS_ROOT")
            .map_or_else(|| home.join("bof3-tools"), PathBuf::from);
        let root = root.canonicalize().unwrap_or(root);
        let mods = env::var_os("BOF3_STUDIO_MODS")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let cwd = env::current_dir().unwrap_or_default();
                if cwd.join("studio/launch.py").is_file() {
                    cwd
                } else {
                    root.join("tools")
                }
            });
        let python = env::var_os("BOF3_STUDIO_PYTHON").map_or_else(
            || PathBuf::from(if cfg!(windows) { "python" } else { "python3" }),
            PathBuf::from,
        );
        Self { root, mods, python }
    }
}

mod navigation;
use navigation::{Navigation, Tab};

struct Studio {
    project: Project,
    current: Tab,
    home: home::Home,
    navigation: Navigation,
    textures: textures::Textures,
    scenes: scenes::Scenes,
    sprites: sprites::Sprites,
    effects: effects::Effects,
    maps: maps::Maps,
    field: field::Field,
    compare: compare::Compare,
    duplicates: duplicates::Duplicates,
    sources: sources::Sources,
    audio: audio::Audio,
    composer: composer::Composer,
    showcase: showcase::Showcase,
    music: music::Music,
    listening: listening::Listening,
    movies: movies::Movies,
    library: library::Library,
    workflows: workflows::Workflows,
    play: play::Play,
    palettes: palettes::Palettes,
    projects: projects::Projects,
    data: game_data::GameData,
    dialogue: dialogue::Dialogue,
    fields: HashMap<String, TextEdit>,
    choice: Option<ui::Choice>,
    message: Option<(String, u32, Instant)>,
    close_pending: bool,
    wipe: Option<canvas::Access>,
}

impl Studio {
    fn new() -> Self {
        let project = Project::locate();
        #[cfg(target_arch = "wasm32")]
        let initial = web::tab();
        #[cfg(not(target_arch = "wasm32"))]
        let initial = env::var("BOF3_STUDIO_TAB").unwrap_or_default();
        Self::with_project(project, initial)
    }

    fn with_project(project: Project, initial: String) -> Self {
        let home = home::Home::new(&project);
        let route =
            if initial.is_empty() || (initial == "textures" && !home.available(Tab::Textures)) {
                home.default_tab().to_owned()
            } else {
                initial
            };
        let mut studio = Self {
            home,
            current: Tab::Textures,
            navigation: Navigation::default(),
            textures: textures::Textures::new(&project),
            scenes: scenes::Scenes::new(&project),
            sprites: sprites::Sprites::new(&project),
            effects: effects::Effects::new(&project),
            maps: maps::Maps::new(&project),
            field: field::Field::new(&project),
            compare: compare::Compare::new(&project),
            duplicates: duplicates::Duplicates::new(&project),
            sources: sources::Sources::new(&project),
            audio: audio::Audio::new(&project),
            composer: composer::Composer::new(&project),
            showcase: showcase::Showcase::new(&project),
            music: music::Music::new(&project),
            listening: listening::Listening::new(&project),
            movies: movies::Movies::new(&project),
            workflows: workflows::Workflows::new(&project),
            library: library::Library::new(&project),
            play: play::Play::new(&project),
            palettes: palettes::Palettes::new(&project),
            projects: projects::Projects::new(&project),
            data: game_data::GameData::default(),
            dialogue: dialogue::Dialogue::default(),
            project,
            choice: None,
            message: None,
            close_pending: false,
            wipe: None,
            fields: HashMap::new(),
        };
        #[cfg(target_arch = "wasm32")]
        {
            studio.navigation.route = route.clone();
        }
        studio.navigate(&route);
        studio
    }

    fn notice(&mut self, message: impl Into<String>) {
        self.message = Some((message.into(), ACCENT, Instant::now()));
    }

    fn error(&mut self, message: impl Into<String>) {
        self.message = Some((message.into(), DANGER, Instant::now()));
    }

    fn open(&mut self, path: &Path) {
        #[cfg(target_arch = "wasm32")]
        if let Err(err) = web::open(path) {
            self.error(err);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Err(err) = open::that(path) {
            self.error(format!("Could not open {} · {err}", path.display()));
        }
    }

    fn activate(&mut self, tab: Tab) {
        if self.current != tab {
            self.pause_wipe();
            match self.current {
                Tab::Audio => self.audio.hide(),
                Tab::Compare => self.compare.hide(),
                Tab::Sources => self.sources.hide(),
                Tab::Composer => self.composer.hide(),
                Tab::Showcase => self.showcase.hide(),
                Tab::Music => self.music.hide(),
                Tab::Listening => self.listening.hide(),
                Tab::Movies => self.movies.hide(),
                Tab::Effects => self.effects.hide(),
                Tab::Library => self.library.hide(),
                Tab::Projects => self.projects.hide(),
                _ => {}
            }
        }
        self.current = tab;
        self.choice = None;
    }

    fn poll(&mut self, _: f64, tx: &mut Tx) -> bool {
        let project = &self.project;
        let ready = self.home.available(self.current);
        let mut changed = match self.current {
            _ if !ready => false,
            Tab::Sprites => self.sprites.poll(project, tx),
            Tab::Scenes => self.scenes.poll(project, tx),
            Tab::Maps => self.maps.poll(project, tx),
            Tab::Audio => self.audio.poll(project, tx),
            Tab::Composer => self.composer.poll(project, tx),
            Tab::Showcase => self.showcase.poll(project, tx),
            Tab::Music => self.music.poll(project, tx),
            Tab::Listening => self.listening.poll(project, tx),
            Tab::Movies => self.movies.poll(project, tx),
            Tab::Effects => self.effects.poll(project, &self.textures, tx),
            Tab::Library => self.library.poll(project, tx),
            _ => false,
        };
        changed |= self
            .duplicates
            .poll(ready && self.current == Tab::Duplicates, tx);
        changed |= self.compare.poll(self.current == Tab::Compare, tx);
        changed |= self.sources.poll(ready && self.current == Tab::Sources, tx);
        changed |= self.field.poll(ready && self.current == Tab::Field, tx);
        changed |= self
            .workflows
            .poll(project, tx, self.current == Tab::Workflows);
        changed |= self
            .play
            .poll(project, tx, ready && self.current == Tab::Play);
        changed |= self
            .palettes
            .poll(project, tx, ready && self.current == Tab::Palettes);
        changed |= self.projects.poll(project, tx);
        changed |= self
            .dialogue
            .poll(project, ready && self.current == Tab::Dialogue);
        changed |= self.data.poll(project, ready && self.current == Tab::Data);
        #[cfg(target_arch = "wasm32")]
        {
            changed |= textures::Textures::poll(self);
        }
        if let Some(result) = self.play.take_zip_notice()
            && self.current != Tab::Play
        {
            match result {
                Ok(message) => self.notice(message),
                Err(message) => self.error(message),
            }
            changed = true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            changed |= self.poll_home(tx);
            changed |= self.poll_field_check(tx);
        }
        changed |= self.poll_search(tx);
        changed |= self.poll_wipe(tx);
        if self
            .message
            .as_ref()
            .is_some_and(|(_, _, start)| start.elapsed().as_secs() >= 9)
        {
            self.message = None;
            changed = true;
        }
        // All background work is asynchronous. Polling alone need not trigger a frame.
        let millis = match self.current {
            Tab::Sprites
            | Tab::Movies
            | Tab::Music
            | Tab::Audio
            | Tab::Effects
            | Tab::Library
            | Tab::Projects => 16,
            Tab::Scenes => 50,
            _ => 200,
        };
        tx.wake_after(Duration::from_millis(millis));
        changed
    }

    fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if event.key == Key::Escape && (self.choice.is_some() || self.close_pending) {
            self.close_pending = false;
            self.choice = None;
            return true;
        }
        if self.close_pending || self.choice.is_some() {
            return false;
        }
        if event.key == Key::Command('k') {
            self.find_tool(tx);
            return true;
        }
        if let Key::Command(key) = event.key
            && let Some(tab) = Navigation::shortcut(key)
        {
            self.switch(tab);
            return true;
        }
        if self.current == Tab::Composer {
            return self.composer.key(event);
        }
        if self.current == Tab::Listening {
            return self.listening.key(event);
        }
        false
    }

    fn dirty(&self) -> bool {
        self.home.pending()
            || self.compare.dirty()
            || self.sources.dirty()
            || self.field.dirty()
            || self.textures.dirty()
            || self.library.dirty()
            || self.palettes.dirty()
            || self.projects.dirty()
            || self.play.dirty()
            || self.composer.dirty()
            || self.music.dirty()
            || self.data.dirty()
            || self.dialogue.dirty()
    }

    fn on_close(&mut self, _: &mut Tx) -> CloseResponse {
        if self.dirty() {
            self.close_pending = true;
            self.choice = None;
            CloseResponse::Defer
        } else {
            CloseResponse::Close
        }
    }

    fn content(&self, cx: &mut Cx<Self>, width: f32, height: f32) -> El {
        if !self.home.available(self.current) {
            return self.home.guide(self.current);
        }
        let project = &self.project;
        match self.current {
            Tab::Home => self.home.view(project, width),
            Tab::Textures => self.textures.view(width),
            Tab::Scenes => self.scenes.view(width, height),
            Tab::Sprites => self.sprites.view(cx, project),
            Tab::Effects => self.effects.view(cx, project),
            Tab::Palettes => self.palettes.view(cx, project),
            Tab::Projects => self.projects.view(cx, project),
            Tab::Data => self.data.view(),
            Tab::Dialogue => self.dialogue.view(),
            Tab::Maps => self.maps.view(width, height),
            Tab::Duplicates => self.duplicates.view(width, height),
            Tab::Compare => self.compare.view(width, height),
            Tab::Sources => self.sources.view(width, height),
            Tab::Field => self.field.view(width, height),
            Tab::Audio => self.audio.view(cx, project),
            Tab::Composer => self.composer.view(cx, project),
            Tab::Showcase => self.showcase.view(project, width, height),
            Tab::Music => self.music.view(cx, project),
            Tab::Listening => self.listening.view(cx, project),
            Tab::Movies => self.movies.view(cx, project),
            Tab::Library => self.library.view(project, width, height),
            Tab::Workflows => self.workflows.view(cx, project),
            Tab::Play => self.play.view(cx, project),
        }
    }
}

fn cancel_close() -> El {
    col()
        .key("confirm")
        .absolute(0., 0.)
        .h_full()
        .w_full()
        .center()
        .modal(false, |s: &mut Studio| s.close_pending = false)
        .fill(Color::BLACK.alpha(0.65))
        .child(
            ui::panel()
                .w(440.)
                .padding(22.)
                .gap(15.)
                .child(txt("Discard unsaved changes?", 18., TEXT))
                .child(txt(
                    "You can go back and export your edits before leaving.",
                    13.,
                    MUTED,
                ))
                .child(
                    row()
                        .gap(10.)
                        .child(el().grow(1.))
                        .child(ui::button("stay", "Keep editing", true, |s| {
                            s.close_pending = false
                        }))
                        .child(
                            row()
                                .key("discard")
                                .focusable(true)
                                .h(30.)
                                .w(134.)
                                .center()
                                .radius(6.)
                                .fill(Color::srgb(0x542a24))
                                .hover_fill(Color::srgb(0x693832))
                                .on_press(|_: &mut Studio, tx: &mut Tx| tx.close_window())
                                .child(txt("Discard and quit", 13., DANGER)),
                        ),
                ),
        )
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub async fn start() -> Result<(), wasm_bindgen::JsValue> {
    web::preload().await?;
    run();
    Ok(())
}

pub fn run() {
    let spec = AppSpec {
        min_size: Some((380., 500.)),
        poll: Some(Studio::poll),
        #[cfg(target_arch = "wasm32")]
        setup: Some(|_, waker| web::set_waker(waker)),
        on_key: Some(Studio::key),
        ..AppSpec::new("BOF3 Studio", (1440., 884.), Studio::new, Studio::view)
    };
    let app = App::new(spec).on_close_request(Studio::on_close);
    #[cfg(target_arch = "wasm32")]
    let app = app.on_url_change(|s, _, _| {
        let hash = web::tab();
        if hash != s.navigation.route {
            s.navigation.route = hash.clone();
            s.navigate(if hash.is_empty() {
                s.home.default_tab()
            } else {
                &hash
            });
        }
    });
    app.run();
}
