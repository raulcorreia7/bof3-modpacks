//! Self-contained glTF 2.0 import for game maps and static authoring previews.
use super::super::import::Import;
use super::{Material, Model, Surface, Vertex};
use assets::Assets;
use geometry::Coordinates;
use glam::{Affine2, Mat4, Vec2, Vec3};
use gltf::{Document, binary::Glb, texture::WrappingMode};
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

#[path = "glb/assets.rs"]
mod assets;
#[path = "glb/geometry.rs"]
mod geometry;

impl Model {
    #[cfg(not(target_arch = "wasm32"))]
    pub(in super::super) fn load(path: &Path, local: bool) -> Result<Self, String> {
        let bytes = crate::storage::read(path).map_err(|e| e.to_string())?;
        if local {
            return Self::from_import(Import::local(path, bytes)?);
        }
        Self::decode(&bytes).ok_or_else(|| format!("Unsupported map · {}", path.display()))
    }

    pub(in super::super) fn from_import(imported: Import) -> Result<Self, String> {
        let mut model = Self::decode(imported.content())
            .ok_or("Expected a glTF 2.0 triangle mesh with embedded or selected resources.")?;
        // A pin keeps the exact source of the frame even after a later Blender save.
        model.imported = Some(imported);
        Ok(model)
    }

    pub(in super::super) fn decode(bytes: &[u8]) -> Option<Self> {
        let glb = if bytes.starts_with(b"glTF") {
            if u32::from_le_bytes(bytes.get(8..12)?.try_into().ok()?) as usize != bytes.len() {
                return None;
            }
            Some(Glb::from_slice(bytes).ok()?)
        } else {
            None
        };
        let json = glb.as_ref().map_or(bytes, |g| g.json.as_ref());
        let doc = Document::from_json(serde_json::from_slice(json).ok()?).ok()?;
        if doc.as_json().asset.version != "2.0" {
            return None;
        }
        let baked = doc.as_json().asset.generator.as_deref() == Some("bof3-remaster");
        let mut assets = Assets::new(&doc, glb.as_ref().and_then(|g| g.bin.as_deref()))?;
        let scene = doc.default_scene().or_else(|| doc.scenes().next())?;
        let mut pending = scene
            .nodes()
            .map(|n| (n, Mat4::IDENTITY))
            .collect::<Vec<_>>();
        pending.reverse();
        let mut seen = vec![false; doc.nodes().len()];
        let mut surfaces = Vec::new();
        // Keep the expanded triangle lists below 192 MiB even with instancing.
        let mut remaining = (192 << 20) / (size_of::<[Vertex; 3]>() + size_of::<[Vec3; 3]>());
        while let Some((node, parent)) = pending.pop() {
            if std::mem::replace(&mut seen[node.index()], true) {
                return None;
            }
            let matrix = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
            if !matrix.is_finite() {
                return None;
            }
            let start = pending.len();
            pending.extend(node.children().map(|child| (child, matrix)));
            pending[start..].reverse();
            let Some(mesh) = node.mesh() else {
                continue;
            };
            for primitive in mesh.primitives() {
                surfaces.push(Surface::load(
                    primitive,
                    &mut assets,
                    matrix,
                    &mut remaining,
                    baked,
                )?);
            }
        }
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = -min;
        for v in surfaces.iter().flat_map(|s| s.triangles.iter().flatten()) {
            min = min.min(v.position);
            max = max.max(v.position);
        }
        let radius = min.distance(max) * 0.5;
        (radius.is_finite() && radius > 0.).then_some(Self {
            imported: None,
            surfaces,
            center: (min + max) * 0.5,
            extent: (max - min) * 0.5,
        })
    }
}

impl Surface {
    fn load(
        p: gltf::Primitive<'_>,
        assets: &mut Assets<'_>,
        matrix: Mat4,
        remaining: &mut usize,
        baked: bool,
    ) -> Option<Self> {
        let material = p.material();
        let pbr = material.pbr_metallic_roughness();
        let base = pbr.base_color_texture();
        let relief = material.normal_texture().filter(|_| !material.unlit());
        let mut coords = Coordinates::default();
        let mut wrap = [WrappingMode::ClampToEdge; 2];
        let texture = if let Some(binding) = base.as_ref() {
            coords.set = binding.tex_coord();
            if let Some(t) = binding.texture_transform() {
                coords.set = t.tex_coord().unwrap_or(coords.set);
                coords.transform = Affine2::from_scale_angle_translation(
                    Vec2::from_array(t.scale()),
                    t.rotation(),
                    Vec2::from_array(t.offset()),
                );
            }
            let sampler = binding.texture().sampler();
            wrap = [sampler.wrap_s(), sampler.wrap_t()];
            Some(assets.image(binding.texture())?)
        } else {
            None
        };
        let normal = if let Some(n) = relief.as_ref() {
            if base.is_some() && n.tex_coord() != coords.set {
                return None;
            }
            coords.set = n.tex_coord();
            Some(assets.image(n.texture())?)
        } else {
            None
        };
        let mesh = geometry::mesh(&p, assets, matrix, &coords, remaining)?;
        Some(Self {
            triangles: mesh.triangles,
            texture,
            normal,
            material: (!baked).then(|| Material {
                lit: !material.unlit(),
                normals: mesh.normals,
                wrap,
                alpha: material.alpha_mode(),
                cutoff: material.alpha_cutoff().unwrap_or(0.5),
                normal_scale: relief.as_ref().map_or(1., |n| n.scale()),
                emissive: material.emissive_factor(),
            }),
            roughness: pbr.roughness_factor(),
            specular: if material.unlit() {
                0.
            } else if baked {
                material.specular().map_or(0., |s| s.specular_factor())
            } else {
                let amount = 0.04 + pbr.metallic_factor() * 0.96;
                material.specular().map_or(1., |s| s.specular_factor()) * amount
            },
        })
    }
}

#[cfg(test)]
#[path = "glb/tests.rs"]
mod tests;
