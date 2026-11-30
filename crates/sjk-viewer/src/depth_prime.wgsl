// Match the material vertex transform exactly; later passes compare this depth.
struct Camera { view_projection: mat4x4<f32>, camera_position: vec3<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;
// `world_clip` of vertex_transform.wgsl, word for word.
fn world_clip(world: vec3<f32>) -> vec4<f32> {
    let eye = camera.camera_position;
    return camera.view_projection * vec4(world - eye, 0.0) + camera.view_projection * vec4(eye, 1.0);
}
@vertex fn vertex(@location(0) position: vec3<f32>) -> @builtin(position) @invariant vec4<f32> {
    return world_clip(position);
}
