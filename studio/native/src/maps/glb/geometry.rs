//! Validate each primitive before handing its vertex streams to the glTF readers.
use super::{Vertex, assets::Assets};
use glam::{Affine2, Mat3, Mat4, Vec2, Vec3, Vec4};
use gltf::{
    Accessor, Primitive, Semantic,
    accessor::{DataType::*, Dimensions},
    mesh::Mode,
};

#[derive(Default)]
pub(super) struct Coordinates {
    pub set: u32,
    pub transform: Affine2,
}

fn layout(accessor: &Accessor<'_>) -> Option<()> {
    let view = accessor.view()?;
    let width = accessor.size();
    let stride = view.stride().unwrap_or(width);
    if accessor.sparse().is_some() || stride < width {
        return None;
    }
    let end = accessor
        .count()
        .checked_sub(1)?
        .checked_mul(stride)?
        .checked_add(accessor.offset())?
        .checked_add(width)?;
    (end <= view.length()).then_some(())
}

fn vertices(
    p: &Primitive<'_>,
    assets: &Assets<'_>,
    matrix: Mat4,
    coords: &Coordinates,
    tint: Vec4,
) -> Option<Vec<Vertex>> {
    let pos = p.get(&Semantic::Positions)?;
    layout(&pos)?;
    if pos.data_type() != F32 || pos.dimensions() != Dimensions::Vec3 || pos.normalized() {
        return None;
    }
    let reader = p.reader(|buffer| assets.buffer(buffer));
    let mut vertices: Vec<_> = reader
        .read_positions()?
        .map(|position| Vertex {
            position: matrix.transform_point3(Vec3::from_array(position)),
            uv: Vec2::ZERO,
            color: tint,
        })
        .collect();
    if let Some(uv) = p.get(&Semantic::TexCoords(coords.set)) {
        layout(&uv)?;
        if uv.count() != vertices.len()
            || uv.dimensions() != Dimensions::Vec2
            || !valid_component(&uv)
        {
            return None;
        }
        let values = reader.read_tex_coords(coords.set)?.into_f32();
        for (v, value) in vertices.iter_mut().zip(values) {
            v.uv = coords.transform.transform_point2(Vec2::from_array(value));
        }
    }
    if let Some(rgb) = p.get(&Semantic::Colors(0)) {
        layout(&rgb)?;
        if rgb.count() != vertices.len()
            || !matches!(rgb.dimensions(), Dimensions::Vec3 | Dimensions::Vec4)
            || !valid_component(&rgb)
        {
            return None;
        }
        for (v, value) in vertices
            .iter_mut()
            .zip(reader.read_colors(0)?.into_rgba_f32())
        {
            v.color *= Vec4::from_array(value);
        }
    }
    vertices
        .iter()
        .all(|v| v.position.is_finite() && v.uv.is_finite() && v.color.is_finite())
        .then_some(vertices)
}

fn valid_component(a: &Accessor<'_>) -> bool {
    matches!(
        (a.data_type(), a.normalized()),
        (F32, false) | (U8 | U16, true)
    )
}

pub(super) struct Mesh {
    pub triangles: Vec<[Vertex; 3]>,
    pub normals: Vec<[Vec3; 3]>,
}

fn normals(
    p: &Primitive<'_>,
    assets: &Assets<'_>,
    matrix: Mat4,
    count: usize,
) -> Option<Vec<Vec3>> {
    let Some(accessor) = p.get(&Semantic::Normals) else {
        return Some(Vec::new());
    };
    layout(&accessor)?;
    if accessor.count() != count
        || accessor.data_type() != F32
        || accessor.dimensions() != Dimensions::Vec3
    {
        return None;
    }
    let basis = Mat3::from_mat4(matrix);
    if basis.determinant().abs() < f32::EPSILON {
        return Some(Vec::new());
    }
    let transform = basis.inverse().transpose();
    p.reader(|b| assets.buffer(b))
        .read_normals()?
        .map(|n| {
            let v = transform * Vec3::from_array(n);
            v.is_finite().then(|| v.normalize_or_zero())
        })
        .collect()
}

pub(super) fn mesh(
    p: &Primitive<'_>,
    assets: &Assets<'_>,
    matrix: Mat4,
    coords: &Coordinates,
    remaining: &mut usize,
) -> Option<Mesh> {
    let count = p.indices().or_else(|| p.get(&Semantic::Positions))?.count();
    let mode = p.mode();
    let n = match mode {
        Mode::Triangles if count.is_multiple_of(3) => count / 3,
        Mode::TriangleStrip | Mode::TriangleFan => count.checked_sub(2)?,
        _ => return None,
    };
    *remaining = remaining.checked_sub(n)?;
    let tint = Vec4::from_array(p.material().pbr_metallic_roughness().base_color_factor());
    let vertices = vertices(p, assets, matrix, coords, tint)?;
    let normals = normals(p, assets, matrix, vertices.len())?;
    let order = if let Some(indices) = p.indices() {
        layout(&indices)?;
        if indices.dimensions() != Dimensions::Scalar
            || !matches!(indices.data_type(), U8 | U16 | U32)
            || indices.normalized()
        {
            return None;
        }
        Some(
            p.reader(|b| assets.buffer(b))
                .read_indices()?
                .into_u32()
                .collect::<Vec<_>>(),
        )
    } else {
        None
    };
    let index = |i| match &order {
        Some(order) => Some(*order.get(i)? as usize),
        None => Some(i),
    };
    let mut mesh = Mesh {
        triangles: Vec::with_capacity(n),
        normals: Vec::with_capacity(if normals.is_empty() { 0 } else { n }),
    };
    for i in 0..n {
        let [a, b, c] = match mode {
            Mode::TriangleStrip if i % 2 == 1 => [i + 1, i, i + 2],
            Mode::TriangleStrip => [i, i + 1, i + 2],
            Mode::TriangleFan => [0, i + 1, i + 2],
            _ => [3 * i, 3 * i + 1, 3 * i + 2],
        };
        let [a, b, c] = [index(a)?, index(b)?, index(c)?];
        mesh.triangles
            .push([*vertices.get(a)?, *vertices.get(b)?, *vertices.get(c)?]);
        if !normals.is_empty() {
            mesh.normals.push([normals[a], normals[b], normals[c]]);
        }
    }
    Some(mesh)
}
