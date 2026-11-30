//! `world_clip` (vertex_transform.wgsl): the world's clip positions taken about the eye, so
//! a surface a unit off a wall far from the map's origin keeps in front of it.

use glam::{Mat4, Vec3, Vec4};

/// The body of `world_clip`, word for word in every program that tests for equal depth
/// against the world's.
const BODY: &str = "* vec4(world - eye, 0.0) + ";

#[test]
fn every_equal_depth_program_projects_about_the_eye() {
    for (name, source) in [
        (
            "vertex_transform.wgsl",
            include_str!("vertex_transform.wgsl"),
        ),
        ("depth_prime.wgsl", include_str!("depth_prime.wgsl")),
        ("ssao.wgsl", include_str!("ssao.wgsl")),
        ("ssao_buffered.wgsl", include_str!("ssao_buffered.wgsl")),
        (
            "sun_shadow_receiver.wgsl",
            include_str!("sun_shadow_receiver.wgsl"),
        ),
    ] {
        assert!(source.contains(BODY), "{name} defines world_clip");
    }
    for (name, source) in [
        ("light_pass.wgsl", include_str!("light_pass.wgsl")),
        (
            "floor_reflection.wgsl",
            include_str!("floor_reflection.wgsl"),
        ),
    ] {
        assert!(
            !source.contains("view_projection*vec4(input.position"),
            "{name} draws the world through world_clip"
        );
        assert!(source.contains("world_clip("), "{name} uses world_clip");
    }
}

/// Expedition's Sith mask (hub report #350): a `polygonOffset` patch at x -21952, a unit in
/// front of its wall. From 500 to 1500 units away, over 2000 camera positions, the mask's
/// point stays nearer than the wall's point behind it on the same ray.
#[test]
fn a_mask_a_unit_off_its_wall_stays_in_front() {
    let projection = glam::camera::rh::proj::directx::perspective(
        75_f32.to_radians(),
        16.0 / 9.0,
        2.0,
        200_000.0,
    );
    let mask = Vec3::new(-21_952.0, -22_536.0, 1_736.0);
    let depth = |clip: Vec4| clip.z / clip.w;
    let mut whole_losses = 0;
    for step in 0..2_000 {
        let t = step as f32;
        let distance = 500.0 + (t * 7.31) % 1_000.0;
        let eye = mask
            + Vec3::new(
                -distance,
                (t * 13.7) % 600.0 - 300.0,
                (t * 3.1) % 200.0 - 100.0,
            );
        let point = mask + Vec3::new(0.0, (t * 5.3) % 300.0 - 150.0, (t * 2.9) % 300.0 - 150.0);
        let view = glam::camera::rh::view::look_at_mat4(eye, point, Vec3::Z);
        let matrix: Mat4 = projection * view;
        let ray = (point - eye).normalize();
        let wall = point + ray * (1.0 / ray.x);
        let about_eye = |world: Vec3| matrix * (world - eye).extend(0.0) + matrix * eye.extend(1.0);
        assert!(
            depth(about_eye(point)) < depth(about_eye(wall)),
            "the wall covered the mask from {eye:?}"
        );
        whole_losses +=
            usize::from(depth(matrix * point.extend(1.0)) >= depth(matrix * wall.extend(1.0)));
    }
    eprintln!("projected whole, the wall covered the mask at {whole_losses} of 2000 positions");
}
