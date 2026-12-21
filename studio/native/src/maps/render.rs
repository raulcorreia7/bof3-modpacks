//! Rasterize Studio terrain without launching a separate graphics context.
use glam::{Mat3, Vec2, Vec3, Vec4};
use image::RgbaImage;
use material::Material;
use std::sync::Arc;
#[path = "glb.rs"]
mod glb;
#[path = "material.rs"]
mod material;

#[derive(Clone, Copy)]
pub(crate) struct Vertex {
    pub(crate) position: Vec3,
    pub(crate) uv: Vec2,
    pub(crate) color: Vec4,
}

pub(crate) struct Surface {
    triangles: Vec<[Vertex; 3]>,
    texture: Option<Arc<RgbaImage>>,
    normal: Option<Arc<RgbaImage>>,
    material: Option<Material>,
    roughness: f32,
    specular: f32,
}

impl Surface {
    pub(crate) fn textured(triangles: Vec<[Vertex; 3]>, texture: Arc<RgbaImage>) -> Self {
        Self {
            triangles,
            texture: Some(texture),
            normal: None,
            material: None,
            roughness: 1.,
            specular: 0.,
        }
    }
}

pub(crate) struct Model {
    pub(super) imported: Option<super::import::Import>,
    surfaces: Vec<Surface>,
    center: Vec3,
    extent: Vec3,
}

impl Model {
    pub(crate) fn from_surfaces(surfaces: Vec<Surface>) -> Option<Self> {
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

    pub(crate) fn projector(&self, cam: &Camera, w: u32, h: u32) -> Projector {
        let rotate = cam.rotation();
        let projected = rotate.abs() * self.extent;
        let scale = (w as f32 / projected.x).min(h as f32 / projected.y) * 0.47 * cam.zoom;
        let center = Vec2::new(w as f32 * (0.5 + cam.pan.x), h as f32 * (0.5 + cam.pan.y));
        Projector {
            center,
            scale,
            rotate,
            model_center: self.center,
        }
    }

    pub(super) fn stats(&self) -> String {
        let triangles: usize = self.surfaces.iter().map(|s| s.triangles.len()).sum();
        let normals = self.surfaces.iter().filter(|s| s.normal.is_some()).count();
        let mut label = format!(
            "{triangles} triangles   ·   {} materials",
            self.surfaces.len()
        );
        if normals > 0 {
            label.push_str(&format!("   ·   {normals} normal maps"));
        }
        label
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Camera {
    pub(crate) wire: bool,
    pub(crate) linear: bool,
    pub(crate) light: bool,
    pub(crate) sun: f32,
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
    pub(crate) zoom: f32,
    pub(crate) pan: Vec2,
}

impl Default for Camera {
    fn default() -> Self {
        let mut camera = Self {
            wire: false,
            linear: true,
            light: true,
            sun: 121.,
            yaw: 0.,
            pitch: 0.,
            zoom: 1.,
            pan: Vec2::ZERO,
        };
        camera.isometric();
        camera
    }
}

impl Camera {
    pub(super) fn isometric(&mut self) {
        self.yaw = std::f32::consts::FRAC_PI_4;
        self.pitch = (1.0_f32 / 3.).sqrt().asin();
    }

    fn rotation(&self) -> Mat3 {
        Mat3::from_rotation_x(self.pitch) * Mat3::from_rotation_y(-self.yaw)
    }

    fn light_direction(&self) -> Vec3 {
        let angle = self.sun.to_radians();
        Vec3::new(0.58 * angle.cos(), 0.58 * angle.sin(), 0.81)
    }

    pub fn presentation(self, locked: bool) -> Self {
        if locked {
            Self {
                wire: false,
                linear: false,
                light: false,
                ..self
            }
        } else {
            self
        }
    }
}

#[inline(always)]
fn sample(tex: &RgbaImage, uv: Vec2, linear: bool) -> [u8; 4] {
    let size = Vec2::new(tex.width() as f32, tex.height() as f32);
    let at = (uv * size - if linear { Vec2::splat(0.5) } else { Vec2::ZERO })
        .clamp(Vec2::ZERO, size - Vec2::ONE);
    let raw = tex.as_raw().as_chunks::<4>().0;
    let stride = tex.width() as usize;
    let pixel = |x: u32, y: u32| raw[y as usize * stride + x as usize];
    if linear {
        // Filter all four channels together. Keep the image crate's weight
        // order and rounding, including at the clamped alpha boundary.
        let lo = at.as_uvec2();
        let hi = (lo + 1).min(size.as_uvec2() - 1);
        let f = at - lo.as_vec2();
        let c = (lo + 1).as_vec2() - at;
        let rgba = |x, y| {
            let [r, g, b, a] = pixel(x, y);
            Vec4::new(r as f32, g as f32, b as f32, a as f32)
        };
        let color = rgba(lo.x, lo.y) * (c.x * c.y)
            + rgba(lo.x, hi.y) * (c.x * f.y)
            + rgba(hi.x, lo.y) * (f.x * c.y)
            + rgba(hi.x, hi.y) * (f.x * f.y);
        // Non-negative channels round up at half. Guard values just below
        // 0.5, where adding 0.5 can itself round the sum up to 1.0.
        let half = Vec4::splat(0.5);
        let rgba = Vec4::select(color.cmplt(half), Vec4::ZERO, color + half);
        [rgba.x as u8, rgba.y as u8, rgba.z as u8, rgba.w as u8]
    } else {
        pixel(at.x as u32, at.y as u32)
    }
}

pub(crate) struct Frame {
    pub(crate) pixels: RgbaImage,
    pub(crate) depth: Vec<f32>,
}

impl Frame {
    pub(super) fn render(model: &Model, cam: &Camera, w: u32, h: u32) -> RgbaImage {
        Self::render_frame(model, cam, w, h).pixels
    }

    pub(crate) fn render_frame(model: &Model, cam: &Camera, w: u32, h: u32) -> Self {
        let mut frame = Self {
            pixels: RgbaImage::from_pixel(w, h, image::Rgba([15, 24, 30, 255])),
            depth: vec![f32::NEG_INFINITY; w as usize * h as usize],
        };
        let project = Self::project(model, cam, w, h);
        let light = cam.light_direction();
        let direction = cam.rotation().transpose() * (light * Vec3::new(1., -1., 1.));
        let mut blended = Vec::new();
        let mut draw = |surface: &Surface, index: usize, points| {
            let source = &surface.triangles[index];
            let lit;
            let vertices = if let Some(m) = surface.material.as_ref().filter(|m| m.lit && cam.light)
            {
                lit = m.light(index, *source, direction);
                &lit
            } else {
                source
            };
            frame.triangle(points, vertices, surface, cam, light);
        };
        for surface in &model.surfaces {
            let blend = surface
                .material
                .as_ref()
                .is_some_and(|m| m.alpha == gltf::material::AlphaMode::Blend);
            for (index, vertices) in surface.triangles.iter().enumerate() {
                let points = vertices.map(&project);
                if blend {
                    let z = points[0].z + points[1].z + points[2].z;
                    blended.push((z, points, index, surface));
                } else {
                    draw(surface, index, points);
                }
            }
        }
        blended.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, points, index, surface) in blended {
            draw(surface, index, points);
        }
        frame
    }

    fn project(model: &Model, cam: &Camera, w: u32, h: u32) -> impl Fn(Vertex) -> Vec3 {
        let projector = model.projector(cam, w, h);
        move |v| {
            let (screen, z) = projector.project(v.position);
            Vec3::new(screen.x, screen.y, z)
        }
    }

    // Reuse the display's sampling, cutout and depth tests on a one-pixel
    // target. Picking needs no permanent ID texture or second render pass.
    pub(super) fn pick(model: &Model, camera: &Camera, size: Vec2, at: Vec2) -> Option<String> {
        if at.min_element() < 0. || at.max_element() >= 1. {
            return None;
        }
        let project = Self::project(model, camera, size.x as u32, size.y as u32);
        let offset = (at * size).floor().extend(0.);
        let mut frame = Self {
            pixels: RgbaImage::new(1, 1),
            depth: vec![f32::NEG_INFINITY],
        };
        let mut hit = None;
        let light = camera.light_direction();
        for surface in &model.surfaces {
            for (index, vertices) in surface.triangles.iter().enumerate() {
                let points = vertices.map(|v| project(v) - offset);
                if frame.triangle(points, vertices, surface, camera, light) {
                    hit = Some((surface, index));
                }
            }
        }
        let (surface, index) = hit?;
        surface.draw_key(index)
    }

    fn triangle(
        &mut self,
        points: [Vec3; 3],
        vertices: &[Vertex; 3],
        surface: &Surface,
        cam: &Camera,
        light: Vec3,
    ) -> bool {
        if surface.material.is_some() {
            self.raster::<true>(points, vertices, surface, cam, light)
        } else {
            self.raster::<false>(points, vertices, surface, cam, light)
        }
    }

    // Keep imported glTF shading out of the PSX rasterizer's inner loop.
    fn raster<const AUTHORED: bool>(
        &mut self,
        points: [Vec3; 3],
        vertices: &[Vertex; 3],
        surface: &Surface,
        cam: &Camera,
        light: Vec3,
    ) -> bool {
        let mut covered = false;
        let [a, b, c] = points;
        let (a, b, c) = (a.truncate(), b.truncate(), c.truncate());
        let ba = b - a;
        let ca = c - a;
        let det = ba.perp_dot(ca);
        if det.abs() < 0.001 {
            return false;
        }
        let lo = a.min(b).min(c).floor().max(Vec2::ZERO).as_uvec2();
        let hi = a
            .max(b)
            .max(c)
            .ceil()
            .min(Vec2::new(
                self.pixels.width() as f32,
                self.pixels.height() as f32,
            ))
            .as_uvec2();
        if lo.x >= hi.x || lo.y >= hi.y {
            return false;
        }
        let edges = if cam.wire {
            Vec3::new(b.distance(c), c.distance(a), a.distance(b)) * (0.65 / det.abs())
        } else {
            Vec3::ZERO
        };
        // The sum of the three barycentric thresholds reaches one when
        // the outline covers the triangle's entire projected interior.
        // Fade dense meshes so the material stays visible until zoomed in.
        let wire_opacity = if cam.wire {
            (0.5 / edges.element_sum()).clamp(0.25, 1.)
        } else {
            0.
        };
        // The GLB contains baked color. Add a small view-dependent highlight only for the PBR edition.
        let normal = if cam.light && (surface.specular > 0. || surface.normal.is_some()) {
            (points[1] - points[0])
                .cross(points[2] - points[0])
                .normalize_or_zero()
        } else {
            Vec3::ZERO
        };
        let sheen = |n: Vec3| {
            n.dot(light).abs().powf(4. + (1. - surface.roughness) * 24.) * surface.specular * 100.
        };
        let mut highlight = if cam.light && surface.specular > 0. {
            None
        } else {
            Some(0.)
        };
        // Resolve tangent space in the same reflected screen coordinates as the face.
        let relief = surface.normal.as_ref().filter(|_| cam.light).map(|map| {
            let u = vertices[1].uv - vertices[0].uv;
            let v = vertices[2].uv - vertices[0].uv;
            let sign = u.perp_dot(v).signum();
            let tangent = ((points[1] - points[0]) * v.y - (points[2] - points[0]) * u.y)
                .normalize_or_zero()
                * sign;
            let bitangent = normal.cross(tangent) * sign;
            (map, Mat3::from_cols(tangent, bitangent, normal))
        });
        for y in lo.y..hi.y {
            for x in lo.x..hi.x {
                let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a;
                let u = q.perp_dot(ca) / det;
                let v = ba.perp_dot(q) / det;
                let weights = Vec3::new(1. - u - v, u, v);
                if weights.x < -0.00001 || u < -0.00001 || v < -0.00001 {
                    continue;
                }
                let z = points[0].z * weights.x + points[1].z * u + points[2].z * v;
                let i = y as usize * self.pixels.width() as usize + x as usize;
                if z < self.depth[i] {
                    continue;
                }
                let uv = vertices[0].uv * weights.x + vertices[1].uv * u + vertices[2].uv * v;
                let material = if AUTHORED {
                    surface.material.as_ref()
                } else {
                    None
                };
                let uv = material.map_or(uv, |m| m.uv(uv));
                let texel = surface
                    .texture
                    .as_ref()
                    .map_or([255; 4], |tex| sample(tex, uv, cam.linear));
                if material.is_none() && texel[3] < 128 {
                    continue;
                }
                let tint =
                    vertices[0].color * weights.x + vertices[1].color * u + vertices[2].color * v;
                let coverage = material.map_or(1., |m| m.coverage(texel[3], tint.w));
                if coverage <= 0. {
                    continue;
                }
                let shine = if let Some((map, basis)) = relief {
                    let [r, g, b, _] = sample(map, uv, cam.linear);
                    let mut tangent = Vec3::new(r as f32, g as f32, b as f32) / 127.5 - Vec3::ONE;
                    if let Some(m) = material {
                        tangent.x *= m.normal_scale;
                        tangent.y *= m.normal_scale;
                    }
                    let n = (basis * tangent).normalize_or_zero();
                    sheen(n) + (n.dot(light).abs() - normal.dot(light).abs()) * 42.
                } else {
                    *highlight.get_or_insert_with(|| sheen(normal))
                };
                let mut color = if let Some(material) = material {
                    material.color(texel, tint, shine)
                } else {
                    let mut color = [255; 4];
                    for i in 0..3 {
                        color[i] = (texel[i] as f32 * tint[i] + shine) as u8;
                    }
                    color
                };
                if cam.wire && weights.cmplt(edges).any() {
                    for (channel, ink) in color.iter_mut().zip([99., 225., 199.]) {
                        let base = f32::from(*channel);
                        *channel = (base + (ink - base) * wire_opacity) as u8;
                    }
                }
                covered = true;
                if coverage < 1. {
                    let behind = self.pixels.get_pixel(x, y).0;
                    for i in 0..3 {
                        color[i] = (coverage * color[i] as f32 + (1. - coverage) * behind[i] as f32)
                            .round() as u8;
                    }
                } else {
                    self.depth[i] = z;
                }
                self.pixels.put_pixel(x, y, image::Rgba(color));
            }
        }
        covered
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Projector {
    center: Vec2,
    scale: f32,
    rotate: Mat3,
    model_center: Vec3,
}

impl Projector {
    pub(crate) fn project(&self, position: Vec3) -> (Vec2, f32) {
        let local = self.rotate * (position - self.model_center);
        (
            self.center + Vec2::new(local.x * self.scale, -local.y * self.scale),
            local.z * self.scale,
        )
    }

    pub(crate) fn unproject(&self, screen: Vec2, y: f32) -> Option<Vec3> {
        if self.scale.abs() < f32::EPSILON {
            return None;
        }
        let inverse = self.rotate.transpose();
        let base = inverse
            * Vec3::new(
                (screen.x - self.center.x) / self.scale,
                -(screen.y - self.center.y) / self.scale,
                0.,
            );
        let direction = inverse * Vec3::Z;
        if direction.y.abs() < 1e-6 {
            return None;
        }
        let t = (y - self.model_center.y - base.y) / direction.y;
        Some(self.model_center + base + direction * t)
    }
}

impl Surface {
    fn draw_key(&self, index: usize) -> Option<String> {
        if self.material.is_some() {
            return None;
        }
        let texture = self.texture.as_ref()?;
        if texture.dimensions() != (256, 256) {
            return None;
        }
        // Prepared terrain emits two consecutive triangles per original quad.
        // UVs include both endpoint texels and always use a 256-square page.
        let first = index & !1;
        let pair = self.triangles.get(first..first + 2)?;
        let mut min = Vec2::splat(255.);
        let mut max = Vec2::ZERO;
        for vertex in pair.iter().flatten() {
            let uv = vertex.uv * 256.;
            if uv.min_element() < 0. || uv.max_element() > 255. || uv != uv.round() {
                return None;
            }
            min = min.min(uv);
            max = max.max(uv);
        }
        let lo = min.as_uvec2();
        let hi = max.as_uvec2();
        let mut hash = 14695981039346656037_u64;
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let [r, g, b, a] = texture.get_pixel(x, y).0;
                // Enhanced hashes the blend bit in A, not display opacity.
                let flag = match a {
                    0 | 255 => 0,
                    128 => 255,
                    _ => return None,
                };
                for byte in [r, g, b, flag] {
                    hash = (hash ^ u64::from(byte)).wrapping_mul(1099511628211);
                }
            }
        }
        Some(format!(
            "{}x{}-{hash:016x}",
            hi.x - lo.x + 1,
            hi.y - lo.y + 1
        ))
    }
}

#[cfg(test)]
mod tests {
    #[cfg(not(target_arch = "wasm32"))]
    use super::super::discover;
    use super::*;
    #[cfg(not(target_arch = "wasm32"))]
    use std::path::Path;

    #[test]
    fn depth_and_cutouts_are_order_independent() {
        let mut frame = Frame {
            pixels: RgbaImage::new(4, 4),
            depth: vec![f32::NEG_INFINITY; 16],
        };
        let v = [Vertex {
            position: Vec3::ZERO,
            uv: Vec2::ZERO,
            color: Vec4::ONE,
        }; 3];
        let mut paint = |depth, color| {
            let surface = Surface {
                texture: Some(RgbaImage::from_pixel(1, 1, image::Rgba(color)).into()),
                normal: None,
                material: None,
                triangles: vec![],
                roughness: 1.,
                specular: 0.,
            };
            let points = [
                Vec3::new(0., 0., depth),
                Vec3::new(0., 4., depth),
                Vec3::new(4., 0., depth),
            ];
            let cam = Camera::default();
            frame.triangle(points, &v, &surface, &cam, cam.light_direction());
        };
        paint(1., [200, 30, 40, 255]);
        paint(2., [255, 255, 255, 0]);
        paint(0., [0, 0, 0, 255]);
        assert_eq!(frame.pixels.get_pixel(1, 1).0, [200, 30, 40, 255]);
        assert_eq!(frame.pixels.get_pixel(3, 3).0, [0; 4]);
    }

    #[test]
    fn legacy_keeps_camera_without_display_filters() {
        let current = Camera {
            wire: true,
            zoom: 2.,
            ..Camera::default()
        };
        let legacy = current.presentation(true);
        assert!(!legacy.wire && !legacy.light && !legacy.linear);
        assert_eq!(legacy.zoom, 2.);
        assert_eq!(legacy.pan, current.pan);
        assert_eq!(legacy.pitch, current.pitch);
        let unlocked = current.presentation(false);
        assert!(unlocked.wire && unlocked.light && unlocked.linear);
    }

    #[test]
    fn projector_round_trips_an_orthographic_point() {
        let model = Model {
            imported: None,
            surfaces: vec![],
            center: Vec3::new(1., 2., 3.),
            extent: Vec3::splat(2.),
        };
        let camera = Camera::default();
        let projector = model.projector(&camera, 640, 480);
        let point = Vec3::new(1.5, 2.25, 3.75);
        let (screen, _) = projector.project(point);
        let back = projector.unproject(screen, point.y).unwrap();
        assert!((back.x - point.x).abs() < 1e-3);
        assert!((back.y - point.y).abs() < 1e-3);
        assert!((back.z - point.z).abs() < 1e-3);
    }

    #[test]
    fn texture_filters_sample_at_pixel_centers() {
        let tex = RgbaImage::from_fn(2, 1, |x, _| image::Rgba([255 * x as u8, 0, 0, 255]));
        assert_eq!(sample(&tex, Vec2::splat(0.5), false)[0], 255);
        assert_eq!(sample(&tex, Vec2::splat(0.5), true)[0], 128);
        assert_eq!(sample(&tex, Vec2::ONE, true)[0], 255);
        assert_eq!(sample(&tex, Vec2::ZERO, true)[0], 0);
    }

    #[test]
    fn rgba_filter_matches_reference_across_cutouts_and_edges() {
        let tex = RgbaImage::from_fn(5, 3, |x, y| {
            image::Rgba([
                x as u8 * 63,
                y as u8 * 127,
                1,
                [0, 127, 128, 255, 0][x as usize],
            ])
        });
        let size = Vec2::new(5., 3.);
        for x in -2..=64 {
            for y in -2..=40 {
                let uv = Vec2::new(x as f32 / 60., y as f32 / 36.);
                let at = (uv * size - Vec2::splat(0.5)).clamp(Vec2::ZERO, size - Vec2::ONE);
                let reference = image::imageops::interpolate_bilinear(&tex, at.x, at.y).unwrap();
                assert_eq!(sample(&tex, uv, true), reference.0);
            }
        }
    }

    #[test]
    fn picks_use_native_blend_flags_and_follow_the_camera() {
        let vertex = |x: f32, y: f32| Vertex {
            position: Vec3::new(x - 0.5, y - 0.5, 0.),
            uv: Vec2::new(x, y) / 256.,
            color: Vec4::ONE,
        };
        let [a, b, c, d] = [
            vertex(0., 0.),
            vertex(1., 0.),
            vertex(0., 1.),
            vertex(1., 1.),
        ];
        let mut model = Model {
            imported: None,
            surfaces: vec![Surface {
                texture: Some(
                    RgbaImage::from_pixel(256, 256, image::Rgba([255, 0, 0, 255])).into(),
                ),
                normal: None,
                material: None,
                triangles: vec![[a, c, b], [b, c, d]],
                roughness: 1.,
                specular: 0.,
            }],
            center: Vec3::ZERO,
            extent: Vec3::new(0.5, 0.5, 0.),
        };
        let size = Vec2::splat(100.);
        let camera = Camera {
            pitch: 0.,
            yaw: 0.,
            zoom: 0.25,
            pan: Vec2::new(0.25, 0.),
            ..Default::default()
        }
        .presentation(true);
        assert!(Frame::pick(&model, &camera, size, Vec2::splat(0.5)).is_none());
        let target = Vec2::new(0.75, 0.5);
        assert_eq!(
            Frame::pick(&model, &camera, size, target).as_deref(),
            Some("2x2-12b62b8f6faf6785")
        );
        model.surfaces[0].texture =
            Some(RgbaImage::from_pixel(256, 256, image::Rgba([255, 0, 0, 128])).into());
        assert_eq!(
            Frame::pick(&model, &camera, size, target).as_deref(),
            Some("2x2-bcc941082279871d")
        );
        model.surfaces[0].texture = Some(RgbaImage::new(256, 256).into());
        assert!(Frame::pick(&model, &camera, size, target).is_none());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn area024_pick_finds_gameplay_verified_draw() -> Result<(), String> {
        let Some(root) = std::env::var_os("BOF3_MAP_TEST_ROOT") else {
            return Ok(());
        };
        let path = Path::new(&root).join("work/t2-prepared/meshes/world00_area024.glb");
        let model = Model::load(&path, false)?;
        let key = Frame::pick(
            &model,
            &Camera::default().presentation(true),
            Vec2::new(600., 360.),
            Vec2::new(0.10, 0.18),
        );
        assert_eq!(key.as_deref(), Some("16x32-b98ba987ef1922c4"));
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn exported_area_variants() -> Result<(), String> {
        let Some(root) = std::env::var_os("BOF3_MAP_TEST_ROOT") else {
            return Ok(());
        };
        let files = discover(Path::new(&root));
        assert_eq!(files.len(), 200);
        assert!(
            files
                .iter()
                .all(|area| area.paths.iter().all(Option::is_some))
        );
        let area = &files[14];
        let mut renders = Vec::new();
        for path in &area.paths {
            let model = Model::load(path.as_ref().ok_or("missing area")?, false)?;
            let frame = Frame::render(&model, &Camera::default(), 600, 360);
            assert_ne!(
                frame,
                Frame::render(
                    &model,
                    &Camera {
                        wire: true,
                        ..Default::default()
                    },
                    600,
                    360
                )
            );
            if path == &area.paths[3] {
                // In phone-width A/B mode, Relief's subpixel triangles
                // previously rendered the entire terrain as one solid color.
                let wire = Frame::render(
                    &model,
                    &Camera {
                        wire: true,
                        ..Default::default()
                    },
                    188,
                    310,
                );
                let colors = wire.pixels().collect::<std::collections::HashSet<_>>();
                assert!(colors.len() > 256, "wireframe hid the texture");
            }
            renders.push(frame);
        }
        assert_ne!(renders[0], renders[1]);
        assert_ne!(renders[1], renders[2]);
        assert_ne!(renders[2], renders[3]);
        Ok(())
    }
}
