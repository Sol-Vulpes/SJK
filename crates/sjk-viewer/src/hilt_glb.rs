//! A saber hilt modelled as a glTF file (`.glb`), so an SJK hilt goes from Blender to the
//! game with no other tool. One Blender unit is one game unit. In Blender the blade runs up
//! Z, and a sword is modelled seen from the front: its edges along X, its faces along Y. In
//! the hand it is turned a quarter round the blade, for a saber's swings go along the hilt's
//! own Y (measured over a match's: two thirds of the way the blade goes), so it cuts with
//! its edge.
//!
//! - The empty `blade1` (to `blade8`) stands where a blade starts, its Z the blade's way.
//! - The object `steel`, and any object under a name starting with it, is a sword's blade,
//!   drawn only while it is out ([`crate::sjk_hilts`]).
//! - Every other mesh is the hilt.
//! - A material is named after its shader or picture in the game's files.

use crate::saber::BladeSocket;
use crate::{ActorDraw, FlattenedScene, GpuVertex, ViewerMaterial};
use glam::Vec3;
use sjk_model::gltf::{GltfPrimitive, parse_static};
use std::error::Error;

/// Which way a sword's faces look in its hilt's own space, across its edges and its blade.
pub(crate) const FACES: Vec3 = Vec3::X;

/// A hilt read into a scene.
pub(crate) struct Glb {
    pub(crate) hilt: Vec<ActorDraw>,
    pub(crate) steel: Vec<ActorDraw>,
    /// How far the steel reaches from the first blade's start; 0 without any.
    pub(crate) steel_length: f32,
    pub(crate) sockets: [Option<BladeSocket>; 8],
}

/// From glTF's axes (Y up) to the hilt's in the hand (Z up, Blender's X along Y).
fn upright([x, y, z]: [f32; 3]) -> [f32; 3] {
    [z, x, y]
}

/// Whether `path` names a glTF model.
pub(crate) fn is(path: &str) -> bool {
    path.len() > 4 && path.as_bytes()[path.len() - 4..].eq_ignore_ascii_case(b".glb")
}

/// Read the hilt in `bytes` into `scene`.
pub(crate) fn read(bytes: &[u8], scene: &mut FlattenedScene) -> Result<Glb, Box<dyn Error>> {
    let model = parse_static(bytes, |_| None)?;
    let mut read = Glb {
        hilt: Vec::new(),
        steel: Vec::new(),
        steel_length: 0.0,
        sockets: [None; 8],
    };
    for node in &model.nodes {
        if let Some(number) = node
            .name
            .strip_prefix("blade")
            .and_then(|number| number.parse::<usize>().ok())
            .filter(|number| (1..=8).contains(number))
        {
            let column = |at: usize| node.transform.map(|row| row[at]);
            read.sockets[number - 1] = Some(BladeSocket {
                origin: upright(column(3)),
                direction: Vec3::from_array(upright(column(1)))
                    .normalize_or(Vec3::Z)
                    .to_array(),
            });
        }
    }
    let first = read.sockets[0].ok_or("saber hilt has no blade1")?;
    for node in &model.nodes {
        let steel = node.name.starts_with("steel");
        for primitive in &node.primitives {
            if steel {
                read.steel_length = primitive
                    .positions
                    .iter()
                    .map(|position| {
                        (Vec3::from_array(upright(*position)) - Vec3::from_array(first.origin))
                            .dot(Vec3::from_array(first.direction))
                    })
                    .fold(read.steel_length, f32::max);
            }
            let draw = append(scene, primitive)?;
            if steel {
                read.steel.push(draw);
            } else {
                read.hilt.push(draw);
            }
        }
    }
    Ok(read)
}

fn append(
    scene: &mut FlattenedScene,
    primitive: &GltfPrimitive,
) -> Result<ActorDraw, Box<dyn Error>> {
    let base = u32::try_from(scene.vertices.len())?;
    let start = u32::try_from(scene.indices.len())?;
    scene.vertices.extend(
        primitive
            .positions
            .iter()
            .zip(&primitive.normals)
            .zip(&primitive.texture_coordinates)
            .map(|((position, normal), texture)| GpuVertex {
                position: upright(*position),
                normal: upright(*normal),
                color: [1.0; 4],
                texture_coordinates: *texture,
                lightmap_coordinates: [0.0; 2],
            }),
    );
    // glTF's fronts wind counter-clockwise, the game's clockwise.
    for triangle in primitive.indices.chunks_exact(3) {
        scene
            .indices
            .extend([triangle[0], triangle[2], triangle[1]].map(|index| base + index));
    }
    let material = scene.materials.len();
    scene.materials.push(ViewerMaterial {
        shader: primitive.material.clone().unwrap_or_default(),
        lightmap: -1,
    });
    Ok(ActorDraw {
        indices: start..u32::try_from(scene.indices.len())?,
        material,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `.glb` of one triangle three times: the hilt, the steel standing 2 along Blender's
    /// Z, and the mark `blade1` at 1 along it.
    fn sword(mark: &str) -> Vec<u8> {
        let mut bin = Vec::new();
        // glTF's axes: Blender's X, Z, -Y. The corners: the root, 3 up, 1 to an edge.
        for value in [0.0f32, 0.0, 0.0, 0.0, 3.0, 0.0, 1.0, 0.0, 0.0] {
            bin.extend_from_slice(&value.to_le_bytes());
        }
        // Normals along Blender's Y: the face.
        for _ in 0..3 {
            for value in [0.0f32, 0.0, -1.0] {
                bin.extend_from_slice(&value.to_le_bytes());
            }
        }
        for index in [0u16, 1, 2, 0] {
            bin.extend_from_slice(&index.to_le_bytes());
        }
        let mut json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0,1,2]}}],
            "nodes":[{{"name":"hilt","mesh":0}},
                {{"name":"steel.001","mesh":0,"translation":[0,2,0]}},
                {{"name":"{mark}","translation":[0,1,0]}}],
            "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1}},"indices":2,"material":0}}]}}],
            "materials":[{{"name":"models/sjk/hilts/test/steel"}}],
            "buffers":[{{"byteLength":80}}],
            "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},
                {{"buffer":0,"byteOffset":36,"byteLength":36}},
                {{"buffer":0,"byteOffset":72,"byteLength":6}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"}},
                {{"bufferView":2,"componentType":5123,"count":3,"type":"SCALAR"}}]}}"#
        )
        .into_bytes();
        while json.len() % 4 != 0 {
            json.push(b' ');
        }
        let mut glb = b"glTF".to_vec();
        let word = |glb: &mut Vec<u8>, value: usize| {
            glb.extend_from_slice(&u32::try_from(value).unwrap().to_le_bytes());
        };
        word(&mut glb, 2);
        word(&mut glb, 28 + json.len() + bin.len());
        word(&mut glb, json.len());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(&json);
        word(&mut glb, bin.len());
        glb.extend_from_slice(b"BIN\0");
        glb.extend_from_slice(&bin);
        glb
    }

    /// The hilt and the steel come apart, the blade starts at its mark, and what stood along
    /// Blender's X (an edge) stands along the hilt's Y, the way a saber swings.
    #[test]
    fn a_sword_is_read_from_a_glb_edge_to_the_swing() {
        let mut scene = FlattenedScene::default();
        let sword = read(&sword("blade1"), &mut scene).expect("the sword");
        assert_eq!((sword.hilt.len(), sword.steel.len()), (1, 1));
        let socket = sword.sockets[0].expect("blade1");
        assert_eq!(socket.origin, [0.0, 0.0, 1.0]);
        assert_eq!(socket.direction, [0.0, 0.0, 1.0]);
        assert!(sword.sockets[1..].iter().all(Option::is_none));
        // The steel's tip is 5 up, the blade starts 1 up.
        assert!((sword.steel_length - 4.0).abs() < 1e-5);
        assert_eq!(scene.vertices[1].position, [0.0, 0.0, 3.0]);
        assert_eq!(scene.vertices[2].position, [0.0, 1.0, 0.0]);
        let normal = Vec3::from_array(scene.vertices[0].normal);
        assert!((normal.dot(FACES).abs() - 1.0).abs() < 1e-5, "{normal}");
        assert_eq!(scene.indices[..3], [0, 2, 1]);
        assert_eq!(scene.materials[0].shader, "models/sjk/hilts/test/steel");
    }

    #[test]
    fn a_glb_with_no_blade_mark_is_no_hilt() {
        assert!(read(&sword("tip"), &mut FlattenedScene::default()).is_err());
        assert!(read(b"glTF", &mut FlattenedScene::default()).is_err());
        assert!(is("models/sjk/hilts/a/HILT.GLB") && !is("models/weapons2/saber/saber_w.glm"));
        assert!(!is(".glb"));
    }
}
