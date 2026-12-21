//! Imported materials use linear tint and authored coverage. The game bakes color in PSX space.
use super::Vertex;
use glam::{Vec2, Vec3, Vec4};
use gltf::{material::AlphaMode, texture::WrappingMode as Wrap};
use std::sync::LazyLock;

pub(super) struct Material {
    pub lit: bool,
    pub normals: Vec<[Vec3; 3]>,
    pub wrap: [Wrap; 2],
    pub alpha: AlphaMode,
    pub cutoff: f32,
    pub normal_scale: f32,
    pub emissive: [f32; 3],
}

impl Material {
    pub fn light(&self, index: usize, mut vertices: [Vertex; 3], direction: Vec3) -> [Vertex; 3] {
        let normals = self.normals.get(index).copied().unwrap_or_else(|| {
            let [a, b, c] = vertices.map(|v| v.position);
            [(b - a).cross(c - a).normalize_or_zero(); 3]
        });
        // Shade in object space before rasterizing. This keeps smooth normals inexpensive
        // when the user orbits the scene on a software renderer.
        for (v, n) in vertices.iter_mut().zip(normals) {
            let diffuse = 0.38 + 0.62 * n.dot(direction).abs();
            v.color *= Vec4::new(diffuse, diffuse, diffuse, 1.);
        }
        vertices
    }

    pub fn uv(&self, uv: Vec2) -> Vec2 {
        let coordinate = |v: f32, wrap| match wrap {
            Wrap::ClampToEdge => v,
            Wrap::Repeat => v - v.floor(),
            Wrap::MirroredRepeat => 1. - (v.rem_euclid(2.) - 1.).abs(),
        };
        Vec2::new(
            coordinate(uv.x, self.wrap[0]),
            coordinate(uv.y, self.wrap[1]),
        )
    }

    pub fn coverage(&self, texel: u8, alpha: f32) -> f32 {
        let opacity = (texel as f32 * alpha / 255.).clamp(0., 1.);
        match self.alpha {
            AlphaMode::Opaque => 1.,
            AlphaMode::Mask => (opacity >= self.cutoff) as u8 as f32,
            AlphaMode::Blend => opacity,
        }
    }

    pub fn color(&self, texel: [u8; 4], tint: Vec4, shine: f32) -> [u8; 4] {
        let mut color = [255; 4];
        for i in 0..3 {
            let channel = texel[i];
            let encoded = if tint[i] == 1. && self.emissive[i] == 0. {
                channel as f32
            } else {
                srgb(LINEAR[channel as usize] * tint[i] + self.emissive[i])
            };
            color[i] = (encoded + shine) as u8;
        }
        color
    }
}

static LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let v = i as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    })
});

fn srgb(value: f32) -> f32 {
    let v = value.clamp(0., 1.);
    let encoded = if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1. / 2.4) - 0.055
    };
    (encoded * 255.).round()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coverage_tint_and_wrap_follow_gltf_conventions() {
        let mut m = Material {
            lit: true,
            normals: Vec::new(),
            wrap: [Wrap::Repeat, Wrap::MirroredRepeat],
            alpha: AlphaMode::Opaque,
            cutoff: 0.6,
            normal_scale: 1.,
            emissive: [0.; 3],
        };
        assert_eq!(m.uv(Vec2::new(-0.25, 1.25)), Vec2::splat(0.75));
        assert_eq!(m.coverage(0, 0.), 1.);
        m.alpha = AlphaMode::Mask;
        assert_eq!(m.coverage(128, 1.), 0.);
        assert_eq!(m.coverage(255, 0.75), 1.);
        m.alpha = AlphaMode::Blend;
        assert_eq!(m.coverage(255, 0.5), 0.5);
        assert_eq!(
            m.color([255; 4], Vec4::new(1., 0.5, 0., 1.), 0.),
            [255, 188, 0, 255]
        );
    }
}
