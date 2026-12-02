//! Conservative, map-retained scheduling of the existing sky-portal pass.
use super::*;
use glam::Vec4;

struct Surface {
    center: Vec3,
    radius: f32,
    /// The face's bounds, projected for the screen rectangle the sky can cover.
    bounds: [Vec3; 2],
    clusters: Vec<usize>,
}

/// Retained sky candidates; no allocation or texture lookup during selection.
pub(super) struct SkyVisibility {
    surfaces: Vec<Surface>,
    areas: crate::world_materials::areas::Areas,
    enabled: bool,
    /// `SJK_SKY_PORTAL_CULL=0` draws the sky portal's whole view unculled, as before
    /// 02/12/2026, for comparison.
    pub(super) cull: bool,
}

impl SkyVisibility {
    /// Resolve shader policy and conservative geometry bounds once at map installation.
    pub(super) fn new(scene: &FlattenedScene, bsp: &Bsp, shaders: &ShaderCatalog) -> Self {
        let surfaces = scene
            .draws
            .iter()
            .filter(|draw| {
                draw.world_surface
                    && shaders
                        .get(&scene.materials[draw.material].shader)
                        .is_some_and(|shader| shader.sky.is_some())
            })
            .filter_map(|draw| {
                let surface = bsp.render().surfaces().get(draw.surface_index?)?;
                let vertices = &bsp.render().vertices()[surface.vertices.clone()];
                if vertices.is_empty() {
                    return None;
                }
                let center = vertices
                    .iter()
                    .map(|v| Vec3::from_array(v.position))
                    .sum::<Vec3>()
                    / vertices.len() as f32;
                let radius = vertices
                    .iter()
                    .map(|v| center.distance(Vec3::from_array(v.position)))
                    .fold(0.0, f32::max);
                let bounds = vertices.iter().fold(
                    [Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)],
                    |[low, high], v| {
                        let p = Vec3::from_array(v.position);
                        [low.min(p), high.max(p)]
                    },
                );
                Some(Surface {
                    center,
                    radius,
                    bounds,
                    clusters: draw.clusters.clone(),
                })
            })
            .collect();
        Self {
            surfaces,
            areas: crate::world_materials::areas::Areas::new(bsp),
            enabled: std::env::var_os("SJK_SKY_PORTAL").is_none_or(|value| value != "0"),
            cull: std::env::var_os("SJK_SKY_PORTAL_CULL").is_none_or(|value| value != "0"),
        }
    }

    /// Skip the extra scene only when every candidate is provably outside visibility.
    /// Otherwise the normalized-device rectangle (`[min x, min y, max x, max y]`) that
    /// holds every visible sky face, the whole screen when one can not be bounded: the
    /// sky portal is only ever seen through those faces, so nothing outside it is drawn.
    pub(super) fn visible(
        &mut self,
        bsp: &Bsp,
        mask: &[u8],
        cluster: Option<usize>,
        matrix: Mat4,
    ) -> Option<[f32; 4]> {
        if !self.enabled || self.surfaces.is_empty() {
            return None;
        }
        // The ordinary sky renderer draws all sky boxes without a valid source cluster.
        // Outside the BSP, do not replace a remote sky with the ordinary fallback by culling.
        if cluster.is_none() || !self.cull {
            return Some(FULL_SCREEN);
        }
        self.areas.update(mask);
        let mut rect: Option<[f32; 4]> = None;
        for surface in &self.surfaces {
            if !self
                .areas
                .visible(&surface.clusters, cluster, bsp.render().visibility())
            {
                continue;
            }
            let bounded = surface.center.is_finite() && surface.radius.is_finite();
            if bounded && !super::sphere_visible(matrix, surface.center, surface.radius) {
                continue;
            }
            let face = if bounded {
                screen_rect(matrix, surface.bounds)
            } else {
                FULL_SCREEN
            };
            rect = Some(rect.map_or(face, |r| {
                [
                    r[0].min(face[0]),
                    r[1].min(face[1]),
                    r[2].max(face[2]),
                    r[3].max(face[3]),
                ]
            }));
            if rect == Some(FULL_SCREEN) {
                break;
            }
        }
        rect
    }
}

const FULL_SCREEN: [f32; 4] = [-1.0, -1.0, 1.0, 1.0];

/// The normalized-device rectangle of the part of a box in front of the eye, clamped to
/// the screen. The box's edges are cut at a plane just ahead of the eye: a point there
/// projects far off screen in its own direction, so the clamp keeps the bound true for
/// a face that passes overhead or beside the eye.
pub(super) fn screen_rect(matrix: Mat4, [low, high]: [Vec3; 2]) -> [f32; 4] {
    const NEAR_W: f32 = 1e-2;
    if !low.is_finite() || !high.is_finite() {
        return FULL_SCREEN;
    }
    let corners: [Vec4; 8] = std::array::from_fn(|corner| {
        matrix
            * Vec3::new(
                if corner & 1 == 0 { low.x } else { high.x },
                if corner & 2 == 0 { low.y } else { high.y },
                if corner & 4 == 0 { low.z } else { high.z },
            )
            .extend(1.0)
    });
    let mut rect = [
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    let mut add = |clip: Vec4| {
        let (x, y) = (clip.x / clip.w, clip.y / clip.w);
        rect = [
            rect[0].min(x),
            rect[1].min(y),
            rect[2].max(x),
            rect[3].max(y),
        ];
    };
    for clip in corners {
        if clip.w >= NEAR_W {
            add(clip);
        }
    }
    // The twelve edges join corners one bit apart.
    for a in 0..8usize {
        for bit in [1, 2, 4] {
            let b = a | bit;
            if b == a {
                continue;
            }
            let (ca, cb) = (corners[a], corners[b]);
            if (ca.w < NEAR_W) != (cb.w < NEAR_W) {
                let t = (NEAR_W - ca.w) / (cb.w - ca.w);
                add(ca + (cb - ca) * t);
            }
        }
    }
    if !rect.iter().all(|v| v.is_finite()) {
        // Wholly behind the eye, yet the sphere test kept it: stay conservative.
        return FULL_SCREEN;
    }
    [
        rect[0].clamp(-1.0, 1.0),
        rect[1].clamp(-1.0, 1.0),
        rect[2].clamp(-1.0, 1.0),
        rect[3].clamp(-1.0, 1.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;

    fn camera() -> Mat4 {
        glam::camera::rh::proj::directx::perspective(90f32.to_radians(), 1.0, 4.0, 4096.0)
            * glam::camera::rh::view::look_at_mat4(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y)
    }

    #[test]
    fn a_face_ahead_covers_only_its_part_of_the_screen() {
        // A 100-unit face 200 units ahead, right of centre: x from 0 to 0.5.
        let r = screen_rect(
            camera(),
            [
                Vec3::new(0.0, -50.0, -200.0),
                Vec3::new(100.0, 50.0, -200.0),
            ],
        );
        assert!(
            (r[0] - 0.0).abs() < 1e-4 && (r[2] - 0.5).abs() < 1e-4,
            "{r:?}"
        );
        assert!(
            (r[1] + 0.25).abs() < 1e-4 && (r[3] - 0.25).abs() < 1e-4,
            "{r:?}"
        );
    }

    #[test]
    fn a_ceiling_passing_overhead_covers_only_the_top_of_the_screen() {
        // A sky face 100 units up, from behind the eye to far ahead: the upper part only.
        let r = screen_rect(
            camera(),
            [
                Vec3::new(-50.0, 100.0, -4000.0),
                Vec3::new(50.0, 100.0, 500.0),
            ],
        );
        assert!(r[1] > 0.0 && r[3] == 1.0, "{r:?}");
    }

    #[test]
    fn a_box_round_the_eye_takes_the_whole_screen() {
        let r = screen_rect(
            camera(),
            [Vec3::new(-10.0, -10.0, -200.0), Vec3::new(10.0, 10.0, 50.0)],
        );
        assert_eq!(r, FULL_SCREEN);
    }

    #[test]
    fn a_huge_face_is_clamped_to_the_screen() {
        let r = screen_rect(
            camera(),
            [
                Vec3::new(-5000.0, -5000.0, -100.0),
                Vec3::new(5000.0, 5000.0, -100.0),
            ],
        );
        assert_eq!(r, FULL_SCREEN);
    }
}
