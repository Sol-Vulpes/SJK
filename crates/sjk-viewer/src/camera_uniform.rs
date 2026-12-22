//! Camera data shared by colour and volume passes.
use bytemuck::{Pod, Zeroable};

/// View projection and fog distance axis, shared by world and entity passes.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct CameraUniform {
    pub(crate) view_projection: [[f32; 4]; 4],
    pub(crate) camera_position: [f32; 3],
    pub(crate) shader_time: f32,
    pub(crate) view_forward: [f32; 3],
    /// Geometry view flags in the legacy padding lane: bit 0 secondary view,
    /// bit 1 no fog outside a map sky portal, bit 2 sky-portal scene, bit 5
    /// blades fading close to the camera ([`NEAR_FADE`]).
    /// Kept float for the GPU ABI.
    pub(crate) _padding: f32,
}

/// The view flag (`CameraUniform::_padding` bit 5) that fades blades, their trails and their
/// heat close to the camera, and skips their shading right before it (`saber.wgsl` and
/// `saber_trail.wgsl` `near_fade`): with [`NEAR_FADE_CVAR`] on the scene's own view sets it,
/// unless it is first person, where the player's own blade is always that close (Kushina,
/// 07/12/2026: a blade that filled the view cut the frame rate).
pub(crate) const NEAR_FADE: f32 = 32.0;

/// The switch for [`NEAR_FADE`] and the blades' dynamic glow at half size
/// (`saber_gpu::Runtime::draw_glow_layer`), archived and live: off by default, so blades are
/// drawn as before, whole up close.
pub(crate) const NEAR_FADE_CVAR: &str = "r_saberNearFade";

/// The scene view's flags: `sky_only_fog` (bit 1), and [`NEAR_FADE`] with `near_fade`
/// ([`NEAR_FADE_CVAR`]) unless the camera is the player's own eyes (`first_person`).
pub(crate) fn scene_flags(sky_only_fog: bool, near_fade: bool, first_person: bool) -> f32 {
    let fog = if sky_only_fog { 2.0 } else { 0.0 };
    let near = if near_fade && !first_person {
        NEAR_FADE
    } else {
        0.0
    };
    fog + near
}

impl CameraUniform {
    /// Final rendered position and degree angles accepted by `--free-camera`.
    /// JKA pitch is positive downward, opposite the renderer's forward Z.
    pub(crate) fn viewpos(&self) -> String {
        let [x, y, z] = self.camera_position;
        let forward = glam::Vec3::from_array(self.view_forward).normalize_or_zero();
        let yaw = forward.y.atan2(forward.x).to_degrees().rem_euclid(360.0);
        let pitch = -forward.z.clamp(-1.0, 1.0).asin().to_degrees();
        format!("({x:.3} {y:.3} {z:.3}) : {yaw:.3} {pitch:.3}")
    }
}

impl crate::GpuState {
    /// Whether blades are drawn cheaper up close ([`NEAR_FADE_CVAR`]).
    pub(crate) fn saber_near_fade(&self) -> bool {
        self.console
            .as_ref()
            .and_then(|console| console.bool_cvar(NEAR_FADE_CVAR))
            .unwrap_or(false)
    }

    /// Upload the final main view and retain it for caster bounds. Answer `viewpos`
    /// here, after third-person offsets, camera collision and view effects resolve.
    pub(crate) fn upload_scene_camera(&mut self, camera: CameraUniform) {
        self.world_materials
            .shadow_view(glam::Mat4::from_cols_array_2d(&camera.view_projection));
        self.world_materials.shadow_time(camera.shader_time);
        let sun = self
            .console
            .as_mut()
            .filter(|c| c.director.sun_active())
            .and_then(|c| {
                self.world_materials
                    .natural_sun(camera.shader_time)
                    .and_then(|natural| c.director.sun(natural))
            });
        self.world_materials.set_director_sun(&self.queue, sun);
        self.refresh_shot_preview();
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&camera));
        self.view_origin = glam::Vec3::from_array(camera.camera_position);
        self.world_notes.set_camera(camera);
        self.prepare_dust_motes();
        self.prepare_weather(&camera);
        self.ground_hud.set_view(&camera);
        if let Some(layer) = self.post_aa.as_ref().and_then(|aa| aa.effect_layer()) {
            layer.set_view(camera.view_projection);
        }
        if let Some(console) = &mut self.console
            && console.wants_pose()
        {
            let map = if self.resident.exploring() {
                &self.resident.map
            } else {
                &self.world_load_map
            };
            console.answer_pose(&camera.viewpos(), map);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{NEAR_FADE, scene_flags};

    #[test]
    fn the_scene_view_fades_blades_near_the_eye_only_when_asked_and_not_in_first_person() {
        assert_eq!(scene_flags(false, true, false), NEAR_FADE);
        assert_eq!(scene_flags(true, true, false), 2.0 + NEAR_FADE);
        assert_eq!(scene_flags(false, true, true), 0.0);
        assert_eq!(scene_flags(true, true, true), 2.0);
        // Off, the default: no view fades a blade.
        for first_person in [false, true] {
            assert_eq!(scene_flags(false, false, first_person), 0.0);
            assert_eq!(scene_flags(true, false, first_person), 2.0);
        }
    }

    #[test]
    fn the_blade_shaders_read_the_same_bit_and_no_other_view_flag_is_it() {
        let bit = NEAR_FADE as u32;
        // Bits 0 to 4 are the views' own (secondary, sky fog, sky portal, floor reflection, no probe reflections).
        assert_eq!(bit, 1 << 5);
        for source in [include_str!("saber.wgsl"), include_str!("saber_trail.wgsl")] {
            assert!(source.contains(&format!("const NEAR_FADE_VIEW: u32 = {bit}u;")));
            // The fade only applies where the flag is set: menus, pictures and the
            // Collection's views draw their blades whole.
            assert!(source.contains("(u32(camera.flags) & NEAR_FADE_VIEW) == 0u { return 1.0; }"));
        }
    }
}
