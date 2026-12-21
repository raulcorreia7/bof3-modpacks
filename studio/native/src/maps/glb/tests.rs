use super::*;
use glam::{Vec2, Vec3, Vec4};
use serde_json::{Value, json};

const TRIANGLE: [[f32; 3]; 3] = [[0., 0., 0.], [2., 0., 0.], [0., 2., 0.]];

fn glb(doc: Value, bin: &[u8]) -> Vec<u8> {
    Glb {
        header: gltf::binary::Header {
            magic: *b"glTF",
            version: 2,
            length: 0,
        },
        json: serde_json::to_vec(&doc).unwrap().into(),
        bin: Some(bin.into()),
    }
    .to_vec()
    .unwrap()
}

fn strided_positions() -> Vec<u8> {
    let mut data = Vec::new();
    for point in &TRIANGLE {
        data.extend(point.iter().flat_map(|v| v.to_le_bytes()));
        data.extend_from_slice(&[0; 4]);
    }
    data.truncate(44);
    data
}

fn interleaved_document(stride: u32, data: &[u8]) -> Value {
    json!({
        "asset": {"version": "2.0"},
        "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}],
        "accessors": [{
            "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
            "min": [0., 0., 0.], "max": [2., 2., 0.]
        }],
        "bufferViews": [{
            "buffer": 0, "byteOffset": 0, "byteLength": data.len(), "byteStride": stride
        }],
        "buffers": [{"byteLength": data.len()}]
    })
}

fn interleaved_triangle(stride: u32, data: &[u8]) -> Vec<u8> {
    glb(interleaved_document(stride, data), data)
}

fn indexed_triangle(indices: &[u16]) -> Vec<u8> {
    let mut bin: Vec<u8> = TRIANGLE
        .iter()
        .flatten()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    bin.extend_from_slice(&[255, 0, 0, 0, 0, 255, 0, 0, 0, 0, 255, 0]);
    for index in indices {
        bin.extend_from_slice(&index.to_le_bytes());
    }
    let doc = json!({
        "asset": {"version": "2.0"},
        "scene": 0, "scenes": [{"nodes": [0]}],
        "nodes": [
            {"translation": [10., 20., 30.], "children": [1]},
            {"translation": [1., 2., 3.], "mesh": 0}
        ],
        "meshes": [{"primitives": [{
            "attributes": {"POSITION": 0, "COLOR_0": 1}, "indices": 2
        }]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
             "min": [0., 0., 0.], "max": [2., 2., 0.]},
            {"bufferView": 1, "componentType": 5121, "normalized": true, "count": 3, "type": "VEC3"},
            {"bufferView": 2, "componentType": 5123, "count": indices.len(), "type": "SCALAR"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 36},
            {"buffer": 0, "byteOffset": 36, "byteLength": 12, "byteStride": 4},
            {"buffer": 0, "byteOffset": 48, "byteLength": indices.len() * 2}
        ],
        "buffers": [{"byteLength": bin.len()}]
    });
    glb(doc, &bin)
}

#[test]
fn decodes_interleaved_triangle_with_defaults() {
    let data = strided_positions();
    let model = Model::decode(&interleaved_triangle(16, &data)).unwrap();
    assert_eq!(model.surfaces.len(), 1);
    let triangles = &model.surfaces[0].triangles;
    assert_eq!(triangles.len(), 1);
    for (vertex, position) in triangles[0].iter().zip([
        Vec3::new(0., 0., 0.),
        Vec3::new(2., 0., 0.),
        Vec3::new(0., 2., 0.),
    ]) {
        assert_eq!(vertex.position, position);
        assert_eq!(vertex.uv, Vec2::ZERO);
        assert_eq!(vertex.color, Vec4::ONE);
    }
    assert_eq!(model.center, Vec3::new(1., 1., 0.));
}

#[test]
fn decodes_indexed_colored_triangle_with_parent_translation() {
    let model = Model::decode(&indexed_triangle(&[0, 1, 2])).unwrap();
    assert_eq!(model.surfaces.len(), 1);
    let triangles = &model.surfaces[0].triangles;
    assert_eq!(triangles.len(), 1);
    let expected = [
        (Vec3::new(11., 22., 33.), Vec4::new(1., 0., 0., 1.)),
        (Vec3::new(13., 22., 33.), Vec4::new(0., 1., 0., 1.)),
        (Vec3::new(11., 24., 33.), Vec4::new(0., 0., 1., 1.)),
    ];
    for (vertex, (position, color)) in triangles[0].iter().zip(expected) {
        assert_eq!(vertex.position, position);
        assert_eq!(vertex.color, color);
    }
    assert_eq!(model.center, Vec3::new(12., 23., 33.));
}

#[test]
fn rejects_malformed_stride() {
    assert!(Model::decode(&interleaved_triangle(8, &strided_positions())).is_none());
}

#[test]
fn rejects_truncated_vertex_data() {
    assert!(Model::decode(b"glTF").is_none());
    assert!(Model::decode(b"glTF\x02\0\0\0\x01\0\0\0").is_none());
    let data = strided_positions();
    assert!(Model::decode(&interleaved_triangle(16, &data[..40])).is_none());
}

#[test]
fn rejects_out_of_range_index() {
    assert!(Model::decode(&indexed_triangle(&[0, 1, 3])).is_none());
}

#[test]
fn accepts_embedded_gltf_and_rejects_external_resources() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let bytes = strided_positions();
    let mut doc = interleaved_document(16, &bytes);
    doc["buffers"][0]["uri"] = json!(format!(
        "data:application/octet-stream;base64,{}",
        STANDARD.encode(&bytes)
    ));
    doc["materials"] = json!([{ "pbrMetallicRoughness": {"baseColorFactor": [1.,0.5,0.25,1.]} }]);
    doc["meshes"][0]["primitives"][0]["material"] = json!(0);
    let load = |doc: &Value| Model::decode(&serde_json::to_vec(doc).unwrap());
    let model = load(&doc).unwrap();
    let color = model.surfaces[0].triangles[0][0].color;
    assert_eq!(color, Vec4::new(1., 0.5, 0.25, 1.));
    doc["buffers"][0]["uri"] = json!("local.bin");
    assert!(load(&doc).is_none());
    doc["buffers"][0]["uri"] = json!("https://example.com/mesh.bin");
    assert!(load(&doc).is_none());
}

#[test]
fn decodes_colors_at_the_accessors_byte_offset() {
    let mut bytes = strided_positions();
    for i in [12, 28, 44] {
        bytes.resize(bytes.len().max(i + 4), 0);
        bytes[i..i + 4].copy_from_slice(&[255, 128, 64, 255]);
    }
    let mut doc = interleaved_document(16, &bytes);
    doc["accessors"]
        .as_array_mut()
        .unwrap()
        .push(json!({"bufferView":0,"byteOffset":12,"componentType":5121,
        "type":"VEC4","normalized":true,"count":3}));
    doc["meshes"][0]["primitives"][0]["attributes"]["COLOR_0"] = json!(1);
    let model = Model::decode(&glb(doc.clone(), &bytes)).unwrap();
    assert_eq!(
        model.surfaces[0].triangles[0][1].color,
        Vec4::new(1., 128. / 255., 64. / 255., 1.)
    );
    doc["accessors"][1]["byteOffset"] = json!(4294967295u32);
    assert!(Model::decode(&glb(doc, &bytes)).is_none());
}

#[test]
fn rejects_empty_attributes_and_cyclic_hierarchy() {
    let bytes = strided_positions();
    let mut doc = interleaved_document(16, &bytes);
    doc["nodes"][0]["children"] = json!([0]);
    assert!(Model::decode(&glb(doc.clone(), &bytes)).is_none());
    doc["nodes"][0] = json!({"mesh": 0});
    doc["accessors"][0]["count"] = json!(0);
    assert!(Model::decode(&glb(doc, &bytes)).is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn desktop_pins_keep_the_file_that_was_rendered() {
    use crate::{
        Project,
        compare::{Side, Source},
        maps::Maps,
    };
    use std::{fs, time::Duration};

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("import.glb");
    let bytes = interleaved_triangle(16, &strided_positions());
    fs::write(&path, &bytes).unwrap();
    let project = Project::fixture(folder.path());
    let mut maps = Maps::new(&project);
    maps.viewport = Vec2::new(480., 300.);
    maps.open_model(&project, path.clone());
    let pair = maps
        .worker
        .frames
        .recv_timeout(Duration::from_secs(5))
        .unwrap();
    maps.selected.present(pair.selected, false, [480, 300]);
    maps.busy = false;
    fs::write(&path, b"saved a new revision").unwrap();
    let pin = maps.pin(Side::B).unwrap();
    fs::remove_file(&path).unwrap();
    let Some(Source::Bytes(name, original)) = pin.original else {
        panic!("a mutable file path escaped")
    };
    assert_eq!(name, "import.glb");
    assert_eq!(&*original, bytes);
}

#[test]
fn embedded_texture_instances_share_pixels_and_keep_their_transform() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use image::{ImageFormat, Rgba, RgbaImage};
    let triangle = strided_positions();
    let mut doc = interleaved_document(16, &triangle);
    let mut png = std::io::Cursor::new(Vec::new());
    RgbaImage::from_pixel(1, 1, Rgba([100, 50, 25, 255]))
        .write_to(&mut png, ImageFormat::Png)
        .unwrap();
    doc["images"] =
        json!([{ "uri":format!("data:image/png;base64,{}", STANDARD.encode(png.into_inner())) }]);
    doc["textures"] = json!([{ "source":0 }]);
    doc["materials"] = json!([{ "pbrMetallicRoughness": {"baseColorTexture":{"index":0}} }]);
    doc["meshes"][0]["primitives"][0]["material"] = json!(0);
    doc["nodes"] = json!([{"mesh":0}, {"mesh":0,"translation":[2.,0.,0.]}]);
    doc["scenes"][0]["nodes"] = json!([0, 1]);
    let model = Model::decode(&glb(doc.clone(), &triangle)).unwrap();
    assert_eq!(model.surfaces.len(), 2);
    assert_eq!(model.center, Vec3::new(2., 1., 0.));
    let image = |i: usize| model.surfaces[i].texture.as_ref().unwrap();
    assert!(std::sync::Arc::ptr_eq(image(0), image(1)));
    assert_eq!(image(0).get_pixel(0, 0).0, [100, 50, 25, 255]);
    doc["images"][0]["uri"] = json!("rapids.png");
    assert!(Model::decode(&glb(doc, &triangle)).is_none());
}
