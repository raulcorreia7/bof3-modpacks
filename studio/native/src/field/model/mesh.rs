use super::{Area, Edit};
use bof3_formats::gltf::{self, Node};
use bof3_formats::map::{MapBundle, draw::ground, terrain};
use serde_json::json;
use std::collections::BTreeSet;

impl Area {
    pub fn export_glb(&self, name: &str) -> Result<Vec<u8>, String> {
        let mut cells = terrain::cells_node(&self.bundle);
        cells.extras["battle"] = json!(
            self.battle
                .cells(self.bundle.width, self.bundle.height)
                .map_err(|error| error.to_string())?
        );
        let mut actors = Node {
            name: "actors".into(),
            ..Node::default()
        };
        for (index, actor) in self.actor_list().iter().enumerate() {
            let placement = actor.placement;
            let (x2, y2) = (placement.x2, placement.y2);
            actors.children.push(Node {
                name: format!("actor {index}"),
                translation: Some([
                    (f32::from(x2) + 1.0) / 2.0,
                    ground(&self.bundle, x2, y2) as f32,
                    (f32::from(y2) + 1.0) / 2.0,
                ]),
                extras: json!({"record": actor.record.at, "scene": placement.scene, "facing": placement.facing}),
                ..Node::default()
            });
        }
        let mut encounters = Node {
            name: "encounters".into(),
            extras: json!({"formations": self.encounter_block().map(|block| block.encounters)}),
            ..Node::default()
        };
        for (index, zone) in self.zones.as_deref().unwrap_or_default().iter().enumerate() {
            let center = |axis: usize| {
                (f32::from(zone.first[axis]) + f32::from(zone.last[axis]) + 1.0) / 2.0
            };
            encounters.children.push(Node {
                name: format!("zone {index}"),
                translation: Some([center(0), 0.0, center(1)]),
                extras: json!({"first": zone.first, "last": zone.last, "rate": zone.rate, "type": zone.zone_type}),
                ..Node::default()
            });
        }
        terrain::glb_of_bundle(&self.bundle, name, &[cells, actors, encounters])
            .ok_or_else(|| "No terrain to export".to_owned())
    }

    /// The mesh supplies corner heights and named actors supply X/Z. An actor's
    /// vertical position always comes from the ground in the game.
    pub fn import_glb(&mut self, glb: &[u8]) -> Result<(), String> {
        if !glb.starts_with(b"glTF") {
            return Err("Choose a binary glTF file".into());
        }
        let payload =
            terrain::import(glb, &self.bundle.encode()).map_err(|error| error.to_string())?;
        let map = MapBundle::decode(&payload).map_err(|error| error.to_string())?;
        let mut edits = Vec::new();
        for (index, cell) in map.cells.iter().enumerate() {
            for (corner, &height) in cell.heights.iter().enumerate() {
                if height != self.bundle.cells[index].heights[corner] {
                    edits.push(Edit::Corner(index, corner, height));
                }
            }
        }
        let mut seen = BTreeSet::new();
        for (name, translation) in gltf::read_nodes(glb)? {
            let Some(number) = name.strip_prefix("actor ") else {
                continue;
            };
            let index = number
                .parse::<usize>()
                .map_err(|_| format!("Invalid node {name}"))?;
            if !seen.insert(index) {
                return Err(format!("Duplicate node {name}"));
            }
            let actor = self
                .actor_list()
                .get(index)
                .ok_or_else(|| format!("Unknown {name}"))?;
            let [x, _, z] = translation.ok_or_else(|| format!("{name} has no position"))?;
            let position = |value: f32| {
                let half = value * 2.0 - 1.0;
                if !half.is_finite()
                    || half.fract() != 0.0
                    || !(0.0..=f32::from(u16::MAX)).contains(&half)
                {
                    return Err(format!("{name} is off the half-cell grid"));
                }
                Ok(half as u16)
            };
            let (x2, y2) = (position(x)?, position(z)?);
            if (x2, y2) != (actor.placement.x2, actor.placement.y2) {
                edits.push(Edit::ActorPosition(index, x2, y2));
            }
        }
        self.edit_many(edits)
    }
}
