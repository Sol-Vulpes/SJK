//! Outlines: a rig model's manifest can give its surfaces a toon outline (`outline`
//! lines), drawn the way anime models draw theirs, as an inverted hull. At load each
//! outlined surface gets a shell: its vertices pushed out along their normals by the
//! outline's width, its triangles turned the other way round, and the shader
//! [`SHADER`], which draws the outline's colour. The game's culling then hides the
//! shell's side facing the camera, and only its far side shows, round the surface's
//! edge where it stands out: a line that follows the silhouette from every side.
//!
//! The shell keeps each vertex's joints and weights, so it is skinned, posed, swung by
//! the dynamic chains and planted with its surface, on the CPU and GPU paths alike. It
//! costs one more draw of the outlined vertices and nothing per frame beyond that.
//!
//! Its normals are smoothed first: the vertices at one place (a UV seam, a hard edge,
//! where two surfaces meet) are pushed along their normals' mean, or the shell would
//! split open there and the line show a gap. Only normals within [`SAME_SIDE`] of each
//! other are averaged, so a cloth's two sides, modelled as two layers at one place, each
//! keep their own.
//!
//! The width is in game units, so the line scales with the model and thins with the
//! distance as the model does. A cut-out or see-through surface (hair cards, lashes, a
//! veil) outlines its whole triangles, and a one-sided sheet drawn from both sides shows
//! its shell from behind: such surfaces want `outline <material> none`.

use super::Surface;
use glam::Vec3;
use sjk_vfs::{VfsError, VirtualFileSystem};
use std::collections::HashMap;

/// The shells' shader: unlit, the vertex colour, which carries the outline's colour.
pub(crate) const SHADER: &str = "sjk/rigOutline";

const SHADER_FILE: &str = "// SJK: rig model outlines (rig_outline.rs); the colour is the vertex's.
sjk/rigOutline
{
\t{
\t\tmap $whiteimage
\t\trgbGen vertex
\t}
}
";

/// Mount the shader, below game data like SJK's other content.
pub(crate) fn mount(vfs: &mut VirtualFileSystem) -> Result<(), VfsError> {
    vfs.mount_memory(
        "SJK rig outlines",
        [(
            "shaders/sjk_rig_outline.shader",
            SHADER_FILE.as_bytes().to_vec(),
        )],
    )?;
    Ok(())
}

/// One `outline` line.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Outline {
    /// The glTF material it is for; `None` for every surface without its own line.
    pub(crate) material: Option<String>,
    /// Game units; zero draws none.
    pub(crate) width: f32,
    pub(crate) color: [f32; 3],
}

/// The colour when a line names none.
const BLACK: [f32; 3] = [0.0; 3];

/// An `outline` line's words: `<width> [#rrggbb]` for every surface, or
/// `<material> <width> [#rrggbb]` and `<material> none` for one glTF material. A first
/// word that is a number is a width.
pub(crate) fn parse(words: &[&str]) -> Option<Outline> {
    let width = |word: &str| {
        word.parse::<f32>()
            .ok()
            .filter(|n| n.is_finite() && *n >= 0.0)
    };
    let (material, rest) = match words {
        [first, ..] if first.parse::<f32>().is_ok() => (None, words),
        [material, rest @ ..] => (Some((*material).to_owned()), rest),
        [] => return None,
    };
    let (width, color) = match rest {
        ["none"] if material.is_some() => (0.0, BLACK),
        [units] => (width(units)?, BLACK),
        [units, color] => (width(units)?, hex(color)?),
        _ => return None,
    };
    Some(Outline {
        material,
        width,
        color,
    })
}

/// `#rrggbb` as linear 0..1 channels, as `rgbGen const` takes them.
fn hex(word: &str) -> Option<[f32; 3]> {
    let digits = word.strip_prefix('#')?;
    if digits.len() != 6 || !digits.is_ascii() {
        return None;
    }
    let channel = |at: usize| {
        u8::from_str_radix(&digits[at..at + 2], 16)
            .ok()
            .map(|value| f32::from(value) / 255.0)
    };
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// The line that holds for a surface of `material`: the last naming it, else the last
/// for every surface. `None`, or a zero width, draws no outline.
fn line_for<'a>(outlines: &'a [Outline], material: Option<&str>) -> Option<&'a Outline> {
    let named = |line: &&Outline| {
        line.material
            .as_deref()
            .zip(material)
            .is_some_and(|(named, material)| named.eq_ignore_ascii_case(material))
    };
    outlines
        .iter()
        .rev()
        .find(named)
        .or_else(|| outlines.iter().rev().find(|line| line.material.is_none()))
}

/// The lines naming a material no surface has: they load and do nothing, so a pack's
/// author needs telling.
pub(crate) fn unknown_materials(surfaces: &[Surface], outlines: &[Outline]) -> Vec<String> {
    outlines
        .iter()
        .filter_map(|line| line.material.as_deref())
        .filter(|named| {
            !surfaces.iter().any(|surface| {
                surface
                    .material
                    .as_deref()
                    .is_some_and(|material| material.eq_ignore_ascii_case(named))
            })
        })
        .map(|named| format!("outline {named}: no surface has that material"))
        .collect()
}

/// Positions closer than this (game units) are one place for the smoothing.
const WELD: f32 = 1.0 / 256.0;

/// The least cosine between two normals at one place that are averaged: up to 120
/// degrees apart, so a square edge closes, while a cloth's back layer (180) does not.
const SAME_SIDE: f32 = -0.5;

fn place(position: [f32; 3]) -> [i32; 3] {
    position.map(|axis| (axis / WELD).round() as i32)
}

/// A vertex's normal as modelled, before a `roundlight` line turned it for the light.
fn modelled(surface: &Surface, index: usize) -> Vec3 {
    let normal = surface
        .modelled_normals
        .get(index)
        .unwrap_or(&surface.vertices[index].normal);
    Vec3::from_array(*normal)
}

/// The shells of `surfaces` per `outlines` ([`parse`]), in the order of their surfaces.
/// Shells themselves are never outlined again.
pub(crate) fn shells(surfaces: &[Surface], outlines: &[Outline]) -> Vec<Surface> {
    let outlined: Vec<(&Surface, &Outline)> = surfaces
        .iter()
        .filter(|surface| surface.outline.is_none())
        .filter_map(|surface| {
            let line = line_for(outlines, surface.material.as_deref())?;
            (line.width > 0.0).then_some((surface, line))
        })
        .collect();
    // Every outlined vertex's normal, by place.
    let mut normals: HashMap<[i32; 3], Vec<Vec3>> = HashMap::new();
    for (surface, _) in &outlined {
        for (index, vertex) in surface.vertices.iter().enumerate() {
            normals
                .entry(place(vertex.position))
                .or_default()
                .push(modelled(surface, index));
        }
    }
    outlined
        .into_iter()
        .map(|(surface, line)| {
            let vertices = surface
                .vertices
                .iter()
                .enumerate()
                .map(|(index, vertex)| {
                    let own = modelled(surface, index);
                    let smooth = normals
                        .get(&place(vertex.position))
                        .map_or(own, |here| {
                            here.iter()
                                .filter(|normal| normal.dot(own) > SAME_SIDE)
                                .sum()
                        })
                        .normalize_or(own);
                    let mut shell = *vertex;
                    shell.position =
                        (Vec3::from_array(vertex.position) + smooth * line.width).to_array();
                    shell
                })
                .collect();
            // The surface's own triangles turned: its far side faces the camera.
            let mut indices = surface.indices.clone();
            for triangle in indices.chunks_exact_mut(3) {
                triangle.swap(1, 2);
            }
            Surface {
                shader: SHADER.to_owned(),
                material: surface.material.clone(),
                modelled_normals: Vec::new(),
                outline: Some(line.color),
                vertices,
                indices,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::Vertex;
    use super::*;

    fn vertex(position: [f32; 3], normal: [f32; 3]) -> Vertex {
        Vertex {
            position,
            normal,
            texture_coordinates: [0.0; 2],
            joints: [3, 1, 0, 0],
            weights: [0.75, 0.25, 0.0, 0.0],
        }
    }

    fn surface(material: &str, vertices: Vec<Vertex>) -> Surface {
        Surface {
            shader: format!("textures/{material}.png"),
            material: Some(material.to_owned()),
            modelled_normals: Vec::new(),
            outline: None,
            indices: vec![0, 2, 1],
            vertices,
        }
    }

    fn line(text: &str) -> Outline {
        let words: Vec<&str> = text.split_whitespace().collect();
        parse(&words).expect("an outline line")
    }

    #[test]
    fn an_outline_line_reads_a_width_a_material_and_a_colour() {
        assert_eq!(
            line("0.4"),
            Outline {
                material: None,
                width: 0.4,
                color: BLACK,
            }
        );
        let hair = line("Hair 0.25 #ff8000");
        assert_eq!(hair.material.as_deref(), Some("Hair"));
        assert_eq!(hair.width, 0.25);
        assert_eq!(hair.color, [1.0, 128.0 / 255.0, 0.0]);
        assert_eq!(line("Eyes none").width, 0.0);
        assert_eq!(line("0.5 #2A1A1A").color[0], 42.0 / 255.0);
        for nonsense in [
            "",
            "none",
            "-1",
            "0.4 2a1a1a",
            "0.4 #2a1a1",
            "0.4 #2a1a1g",
            "Hair",
            "Hair red",
            "Hair 0.4 #000000 extra",
        ] {
            let words: Vec<&str> = nonsense.split_whitespace().collect();
            assert_eq!(parse(&words), None, "{nonsense:?}");
        }
    }

    #[test]
    fn a_materials_own_line_wins_over_the_line_for_every_surface() {
        let lines = [
            line("0.4"),
            line("hair 0.2"),
            line("eyes none"),
            line("0.5"),
        ];
        assert_eq!(line_for(&lines, Some("Body")).unwrap().width, 0.5);
        assert_eq!(line_for(&lines, Some("HAIR")).unwrap().width, 0.2);
        assert_eq!(line_for(&lines, Some("eyes")).unwrap().width, 0.0);
        assert_eq!(line_for(&lines, None).unwrap().width, 0.5);
        assert_eq!(line_for(&[line("hair 0.2")], Some("Body")), None);
    }

    #[test]
    fn a_line_naming_a_material_no_surface_has_is_named() {
        let surfaces = [surface("Hair", Vec::new())];
        let lines = [line("0.4"), line("hair 0.2"), line("Hiar none")];
        assert_eq!(
            unknown_materials(&surfaces, &lines),
            ["outline Hiar: no surface has that material"]
        );
    }

    #[test]
    fn a_shell_stands_out_along_the_normal_keeps_the_skin_and_turns_its_triangles() {
        let source = surface(
            "Body",
            vec![
                vertex([0.0, 0.0, 10.0], [0.0, -1.0, 0.0]),
                vertex([1.0, 0.0, 10.0], [0.0, -1.0, 0.0]),
                vertex([0.0, 0.0, 11.0], [0.0, -1.0, 0.0]),
            ],
        );
        let shells = shells(std::slice::from_ref(&source), &[line("0.5 #ff0000")]);
        assert_eq!(shells.len(), 1);
        let shell = &shells[0];
        assert_eq!(shell.shader, SHADER);
        assert_eq!(shell.outline, Some([1.0, 0.0, 0.0]));
        assert_eq!(shell.indices, vec![0, 1, 2]);
        assert_eq!(shell.vertices[1].position, [1.0, -0.5, 10.0]);
        assert_eq!(shell.vertices[1].joints, source.vertices[1].joints);
        assert_eq!(shell.vertices[1].weights, source.vertices[1].weights);
        // Shells are not outlined again, and no line draws none.
        assert!(super::shells(&shells, &[line("0.5")]).is_empty());
        assert!(super::shells(std::slice::from_ref(&source), &[]).is_empty());
        assert!(super::shells(std::slice::from_ref(&source), &[line("Body none")]).is_empty());
    }

    #[test]
    fn a_face_lit_round_is_outlined_along_its_modelled_normals() {
        let front = [0.0, -1.0, 0.0];
        let mut face = surface(
            "Face",
            vec![
                vertex([-2.0, 0.0, 10.0], front),
                vertex([2.0, 0.0, 10.0], front),
                vertex([0.0, 0.0, 14.0], front),
            ],
        );
        let rounds = [("face".to_owned(), 1.0)];
        super::super::round_normals(std::slice::from_mut(&mut face), &rounds);
        assert_ne!(face.vertices[1].normal, front);
        let shells = shells(std::slice::from_ref(&face), &[line("0.5")]);
        assert_eq!(shells[0].vertices[1].position, [2.0, -0.5, 10.0]);
    }

    #[test]
    fn a_seam_closes_but_a_cloths_two_sides_keep_their_own_normals() {
        let x = [1.0, 0.0, 0.0];
        let y = [0.0, 1.0, 0.0];
        let back = [-1.0, 0.0, 0.0];
        let cloth = [5.0, 0.0, 0.0];
        // Two surfaces meet at the origin with a square edge (normals +X and +Y); at
        // another place a cloth's front faces +X and its back layer -X.
        let a = surface("Body", vec![vertex([0.0; 3], x); 3]);
        let b = surface("Coat", vec![vertex([0.0; 3], y); 3]);
        let front = surface("Cape", vec![vertex(cloth, x); 3]);
        let lining = surface("Lining", vec![vertex(cloth, back); 3]);
        let shells = shells(&[a, b, front, lining], &[line("1")]);
        let pushed = |shell: &Surface| Vec3::from_array(shell.vertices[0].position);
        let mean = Vec3::new(1.0, 1.0, 0.0).normalize();
        assert!((pushed(&shells[0]) - mean).length() < 1e-5);
        assert!((pushed(&shells[1]) - mean).length() < 1e-5);
        let cloth = Vec3::from_array(cloth);
        assert!((pushed(&shells[2]) - (cloth + Vec3::X)).length() < 1e-5);
        assert!((pushed(&shells[3]) - (cloth - Vec3::X)).length() < 1e-5);
    }
}
