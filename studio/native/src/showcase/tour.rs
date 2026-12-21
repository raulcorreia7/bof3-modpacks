//! Curated source pairs, with the exact IDs used by the editors.
use crate::{Project, Studio, Tab};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Deserialize)]
pub(super) struct Resources {
    version: u8,
    chapters: BTreeMap<String, Chapter>,
    pub sound: [String; 2],
    pub cast: [String; 2],
    recording: String,
}

#[derive(Deserialize)]
struct Chapter {
    name: String,
    images: [String; 2],
    model: Option<String>,
}

pub(super) static FILES: LazyLock<Resources> = LazyLock::new(|| {
    let files: Resources = serde_json::from_str(include_str!("../../../showcase.json"))
        .expect("bundled Showcase resources");
    assert_eq!(files.version, 1);
    files
});

const RYU: &str = "bplchar_bpld012-s0";
const PORTRAIT: &str = "40x48-380bcfc82c331af8";

type Id = &'static str;

#[derive(Clone, Copy)]
pub(super) enum Sample {
    Scene(Id, Id, Id),
    Files,
    Ryu,
    Inferno,
}

#[derive(Clone, Copy)]
pub(super) enum Action {
    Compare,
    Settings,
    Texture(Id, Id),
    Sprite,
    Cast,
    Compose,
    Items,
    Map,
    Palette,
    Set(Id),
    Tool(Tab),
    Page(Id),
    Workflow,
    Recording,
}

pub(super) struct Stop {
    pub id: Id,
    pub title: Id,
    pub sample: Sample,
    pub labels: [Id; 2],
    pub reference: Id,
    pub focus: Option<[u32; 2]>,
    pub detail: Id,
    pub task: Id,
    pub links: &'static [(Id, Action)],
}

impl Stop {
    pub fn name(&self) -> &'static str {
        &FILES.chapters[self.id].name
    }

    pub fn images(&self) -> [String; 2] {
        FILES.chapters[self.id].images.clone()
    }

    pub fn model(&self) -> Option<&'static str> {
        FILES.chapters[self.id].model.as_deref()
    }

    pub fn available(&self, project: &Project) -> bool {
        FILES.chapters[self.id]
            .images
            .iter()
            .all(|path| project.has(path))
    }

    pub fn sprite(&self) -> bool {
        matches!(self.sample, Sample::Ryu)
    }

    pub fn music(&self) -> bool {
        matches!(self.sample, Sample::Scene("1000", _, _))
    }
}

impl Action {
    pub fn available(self, project: &Project, stop: &Stop) -> bool {
        match self {
            Self::Compare => project.has("scenes/index.json"),
            Self::Settings => project.has("toggles/index.json"),
            Self::Map => stop.model().is_some_and(|p| project.has(p)),
            Self::Recording => project.has(&FILES.recording),
            Self::Palette => project.has("palettes/index.json"),
            Self::Cast => project.has("casts/index.json"),
            Self::Set(_) => project.has("bindings/index.json") || project.has("bindings/index.js"),
            Self::Texture(_, _) => project.has_textures(),
            _ => true,
        }
    }

    pub fn open(self, s: &mut Studio) {
        let tab = match self {
            Self::Compare => {
                let Sample::Scene(subject, a, b) = s.showcase.stop().sample else {
                    return;
                };
                let (a, b) = if s.showcase.swap { (b, a) } else { (a, b) };
                return s.navigate(&format!("scenes?scene={subject}&a={a}&b={b}"));
            }
            Self::Settings => return s.navigate("settings"),
            Self::Texture(key, edition) => {
                return s.navigate(&format!("textures?key={key}&edition={edition}"));
            }
            Self::Sprite => return s.navigate(&format!("sprites?sheet={RYU}")),
            Self::Cast => return s.navigate("effects?spell=93"),
            Self::Compose => {
                if s.composer.dirty() {
                    s.switch(Tab::Composer);
                    return s.notice("Your current composition is still open. Save it before starting a new scene.");
                }
                match s.showcase.stop().sample {
                    Sample::Inferno => return s.navigate("composer?spell=93"),
                    Sample::Ryu => {
                        return s.navigate(&format!("composer?sheet={RYU}&clip=0&frame=0"));
                    }
                    _ => Tab::Composer,
                }
            }
            Self::Items => return s.navigate("items"),
            Self::Map => {
                let Some(path) = s.showcase.stop().model() else {
                    return;
                };
                s.maps.open_model(&s.project, s.project.root.join(path));
                Tab::Maps
            }
            Self::Palette => {
                if !s.palettes.open_palette("etc_first_slot8") {
                    return s.error("Palette 8 is unavailable in this project.");
                }
                Tab::Palettes
            }
            Self::Workflow => {
                s.workflows
                    .set_input(s.project.root.join(&s.showcase.stop().images()[0]));
                Tab::Workflows
            }
            Self::Recording => {
                if let Err(e) = s
                    .audio
                    .open_path(&s.project, std::path::Path::new(&FILES.recording))
                {
                    return s.error(e);
                }
                Tab::Audio
            }
            Self::Set(id) => return s.navigate(&format!("play?set={id}")),
            Self::Tool(tab) => tab,
            Self::Page(id) => return s.navigate(id),
        };
        s.switch(tab);
    }
}

use Action::*;
use Sample::*;

pub(super) const TOUR: &[Stop] = &[
    Stop {
        id: "mine",
        title: "Inside the crystal mine",
        sample: Scene("3500", "original", "hd"),
        labels: ["Legacy · 1×", "HD · 4×"],
        reference: "Story · tick 3,500",
        focus: Some([57, 51]),
        detail: "Drag the divider across the timber and crystal. Both frames come from the same replay tick. Legacy uses the 320 × 240 Vanilla preset. HD smooths the grain with a Lanczos filter.",
        task: "In Scenes, keep Legacy on the left. Try Faithful, Revamp and Rework on the right, then check the dialogue at 1:1.",
        links: &[
            ("Open this scene", Compare),
            ("Renderer settings", Settings),
        ],
    },
    Stop {
        id: "renderer",
        title: "The road to Yraall",
        sample: Scene("44600", "original", "enhanced"),
        labels: ["Legacy · 1×", "Enhanced · 4×"],
        reference: "World map · tick 44,600",
        focus: Some([48, 49]),
        detail: "Look at the traveler’s outline and the bend in the road. Both sides use the original game artwork. The Enhanced preset renders the scene at four times the internal resolution.",
        task: "In Scenes, select Nearest to isolate resolution, then try MMPX for texture scaling. Use Renderer settings to check one option at a time.",
        links: &[
            ("Compare the road", Compare),
            ("Renderer settings", Settings),
        ],
    },
    Stop {
        id: "radiance",
        title: "Light on the planks",
        sample: Scene("area024", "enhanced", "lit"),
        labels: ["Enhanced · 4×", "High radiance · 4×"],
        reference: "Field · area 024",
        focus: Some([81, 52]),
        detail: "The camera, artwork and Enhanced preset stay fixed. High radiance cascades spread violet light onto the walkway beside the crystal.",
        task: "Open this field and compare Revamp with its lit version. In Maps, orbit the walkway to check the placement of its surfaces.",
        links: &[("Compare area 024", Compare), ("Inspect mine in 3D", Map)],
    },
    Stop {
        id: "brightmaps",
        title: "A lantern at camp",
        sample: Files,
        labels: ["Automatic", "Authored brightmaps"],
        reference: "Camp · tick 2,500",
        focus: Some([65, 43]),
        detail: "Follow the pool of light around the lamp. The authored mask marks the flame separately from the lantern frame.",
        task: "Open the lantern in Textures. Inspect the brightmap layer, then export a PNG. In Palettes, explore how many objects share one color.",
        links: &[
            (
                "Inspect lantern texture",
                Texture("16x40-82ee3ee80f1141bd", "faithful"),
            ),
            ("Explore palette 8", Palette),
        ],
    },
    Stop {
        id: "portraits",
        title: "Ryu’s first portrait",
        sample: Files,
        labels: ["Original · 40 × 48", "Rework · 160 × 192"],
        reference: "Young Ryu · menu portrait",
        focus: None,
        detail: "Check where Ryu’s hair meets his eyebrow. Rework interprets fine curves while keeping the original crop and expression.",
        task: "Make a small color adjustment in Textures. Export the PNG to keep editing, or build a PK4. Projects keeps revisions together.",
        links: &[
            ("Edit this portrait", Texture(PORTRAIT, "rework")),
            ("Menu and shop portraits", Set("portrait:0")),
            ("Open Projects", Tool(Tab::Projects)),
        ],
    },
    Stop {
        id: "ryu",
        title: "Ryu’s battle stance",
        sample: Ryu,
        labels: ["Original sprite", "Revamp · 4×"],
        reference: "Young Ryu · battle frame 0",
        focus: None,
        detail: "Both views use the same pose. The empty canvas around the original is trimmed here so the edges of the two sprites line up.",
        task: "Play the animation in Sprites. Step through its frames and inspect the timing. Export the sheet to edit individual poses.",
        links: &[
            ("Animate young Ryu", Sprite),
            ("Compose a scene with Ryu", Compose),
            ("Open Ryu’s texture set", Set("actor:ryu-young")),
        ],
    },
    Stop {
        id: "inferno",
        title: "Inferno",
        sample: Inferno,
        labels: ["Original · 1×", "Revamp · 4×"],
        reference: "Whelp · 093 · still at tick 7,426",
        focus: Some([48, 34]),
        detail: "Flames fill the mine during the same instant of Whelp’s cast. Check the orange rim against the crystal behind it.",
        task: "Choose Motion to scrub both takes together. In Effects, inspect Inferno’s three textures and check which other spells use them.",
        links: &[
            ("Inspect Inferno in Effects", Cast),
            ("Compose a scene with Inferno", Compose),
            ("Open Inferno’s texture set", Set("spell:93")),
        ],
    },
    Stop {
        id: "menus",
        title: "Read the party menu",
        sample: Scene("56100", "original", "faithful"),
        labels: ["Legacy · 1×", "Faithful · 4×"],
        reference: "Party · tick 56,100",
        focus: Some([41, 36]),
        detail: "Look at Ryu’s name, the HP figures and the menu icons. Faithful keeps the proportions of the original lettering.",
        task: "Use Detail to inspect a stroke. Return to the full frame for readability, then open the item command icon in Textures.",
        links: &[
            ("Compare the party menu", Compare),
            (
                "Edit the item command",
                Texture("16x16-f4aaeaadae9c83e7", "faithful"),
            ),
        ],
    },
    Stop {
        id: "retail",
        title: "Two takes of the party menu",
        sample: Scene("56100", "disc", "original"),
        labels: ["Retail PS1", "Legacy · 1×"],
        reference: "Party · visual match",
        focus: Some([67, 42]),
        detail: "The retail game and the Enhanced replay use different save points and clocks. Compare the same menu page, allowing for differences in timing and panel position.",
        task: "Compare both menus side by side. In Scenes, try the difference view to spot changes in lettering and interface elements.",
        links: &[
            ("Compare with retail", Compare),
            ("Renderer settings", Settings),
        ],
    },
    Stop {
        id: "ultrawide",
        title: "More room for the party",
        sample: Files,
        labels: ["Pillarboxed", "Ultrawide · 21∶9"],
        reference: "Party · tick 2,700",
        focus: Some([84, 47]),
        detail: "Move across the right edge to see the side panels fill in. The menu in the middle keeps its original proportions.",
        task: "In Scenes, choose Ultrawide. Compare the inventory and the encounter with Nue. Check that the added artwork stops at the original menu border.",
        links: &[
            ("Browse Scenes", Tool(Tab::Scenes)),
            ("Open Mix & play", Tool(Tab::Play)),
        ],
    },
    Stop {
        id: "items",
        title: "A new silhouette",
        sample: Files,
        labels: ["Shared icon · 8 × 8", "Illustrated · 32 × 32"],
        reference: "Supplies · Green Apple · 01",
        focus: None,
        detail: "The game reuses small icons for whole categories. The optional illustrated set gives individual items their own shapes.",
        task: "Find Green Apple in Effects and compare Faithful with Illustrated. Game Data lets you inspect the item’s properties separately.",
        links: &[
            ("Browse item artwork", Items),
            ("Open Game Data", Tool(Tab::Data)),
        ],
    },
    Stop {
        id: "filters",
        title: "The grain of the boards",
        sample: Scene("area075", "smooth", "modern"),
        labels: ["Smooth · 4×", "Modern HD · 4×"],
        reference: "Field · area 075",
        focus: Some([48, 46]),
        detail: "Check the dark gaps in the walkway. Smooth combines sharp bilinear filtering with Lanczos output. Modern HD uses the pixel-art filter and FXAA.",
        task: "Compare the two presets at 1:1, then use Scenes to try Nearest and MMPX with the same camera.",
        links: &[
            ("Open the filter comparison", Compare),
            ("Renderer settings", Settings),
        ],
    },
    Stop {
        id: "maps",
        title: "Across the boards",
        sample: Scene("area075", "original", "revamp"),
        labels: ["Legacy · 1×", "Revamp · 4×"],
        reference: "Field · area 075",
        focus: Some([47, 46]),
        detail: "Follow the planks under Ryu’s feet. The field replay keeps the original geometry. Maps opens its editable 3D reconstruction.",
        task: "Orbit the map, pick a surface and inspect its texture. Export a GLB for modeling or choose the area set for Enhanced.",
        links: &[
            ("Open area 075 in 3D", Map),
            ("Compare the field", Compare),
            ("Open area texture set", Set("area:075")),
        ],
    },
    Stop {
        id: "workflow",
        title: "Scale a tiny portrait",
        sample: Files,
        labels: ["Original Whelp", "Bicubic · 4×"],
        reference: "Portrait · workflow sample",
        focus: None,
        detail: "Check the dark curve below the eye. This saved bicubic result is a useful reference when a learned model adds new lines.",
        task: "Open the same PNG in Workflows. Try a second method, inspect the edges and save your preferred result. Library holds the prepared files.",
        links: &[
            ("Try this PNG in Workflows", Workflow),
            ("Browse the Library", Tool(Tab::Library)),
        ],
    },
    Stop {
        id: "dialogue",
        title: "Hey, Teepo…",
        sample: Scene("47000", "original", "rework"),
        labels: ["Legacy · 1×", "Rework · 4×"],
        reference: "Story · tick 47,000",
        focus: Some([50, 77]),
        detail: "Look at the outline of each letter and at the characters behind the text. Rework changes the rendering while the dialogue stays the same.",
        task: "Search Dialogue for Teepo. Edit a line, validate the draft and save a copy. Use Scenes to check the original layout.",
        links: &[
            ("Open Dialogue", Tool(Tab::Dialogue)),
            ("Inspect this scene", Compare),
        ],
    },
    Stop {
        id: "music",
        title: "For the Dragons",
        sample: Scene("1000", "original", "revamp"),
        labels: ["Legacy title", "Revamp title"],
        reference: "Title · tick 1,000   /   BGM 143",
        focus: Some([48, 38]),
        detail: "Listen to the same 12 seconds at matched RMS level. Presence adds a gentle lift near 2.8 kHz. The title image compares a separate visual change.",
        task: "Open the full track in Audio or explore the score in Music. Movies compares versions of the opening logo.",
        links: &[
            ("Hear the full recording", Recording),
            ("Edit the score in Music", Page("music?id=BGM143%230")),
            ("Listening room", Tool(Tab::Listening)),
            ("Opening movies", Tool(Tab::Movies)),
        ],
    },
    Stop {
        id: "packs",
        title: "On the road to Yraall",
        sample: Scene("44600", "original", "revamp"),
        labels: ["Legacy · 1×", "Revamp · 4×"],
        reference: "World map · tick 44,600",
        focus: Some([49, 49]),
        detail: "Look at the road and the tiny traveler. This capture uses a complete edition. Your own mix can change just one character.",
        task: "Open Ryu’s set in Mix & play, choose an edition and press Apply set. Review shared draws, then use Set ZIP to export only that selection. Mix ZIP exports all enabled groups.",
        links: &[
            ("Build Ryu’s pack", Set("actor:ryu-young")),
            ("Compare this route", Compare),
            ("Open Mix & play", Tool(Tab::Play)),
        ],
    },
];
