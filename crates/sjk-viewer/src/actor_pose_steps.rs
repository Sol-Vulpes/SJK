//! Per-actor preparation and upload. Failures return to the caller's actor loop.
use super::{ActorMesh, gpu_skinning, server_bone_angles};
use crate::{GpuVertex, preview_gpu_vertex};
use sjk_client::pmove::MovementState;
use sjk_protocol::{GameState, Snapshot};
use sjk_runtime::{AnimationState, EntityId, World};
use std::error::Error;

/// Whether a protocol animation number is one of the standing animations: `BOTH_STAND*`
/// (the idles and their turns) and the saber stances' idles (`BOTH_SABER*_STANCE`), the
/// only ones a boxed player is crouched over.
/// `MASK_SOLID` (`bg_public.h`): the world and terrain, not players' bodies or clip brushes.
const MASK_SOLID: u32 = 0x0000_1001;

/// The ground under a rig model's actor at `origin` (world) facing `yaw_degrees`, in its
/// model space ([`crate::rig_model::ground_plane`]): a line traced straight down from the
/// origin, so its chains lie on the floor rather than through it.
fn ground_under(
    mesh: &ActorMesh,
    origin: [f32; 3],
    yaw_degrees: f32,
    snapshot: Option<&Snapshot>,
    local_entity: Option<EntityId>,
    collision: &impl sjk_client::pmove::MovementCollision,
) -> Option<([f32; 3], [f32; 3])> {
    let end = [
        origin[0],
        origin[1],
        origin[2] - crate::rig_model::GROUND_REACH,
    ];
    let trace = collision.trace(origin, [0.0; 3], [0.0; 3], end, MASK_SOLID);
    if trace.fraction >= 1.0 || trace.start_solid || trace.plane_normal[2] <= 0.0 {
        return None;
    }
    let (scale, raised) = drawn_scale(mesh, snapshot, local_entity);
    Some(crate::rig_model::ground_plane(
        origin,
        yaw_degrees,
        scale,
        raised,
        trace.end_position,
        trace.plane_normal,
    ))
}

/// `CONTENTS_WATER` (`surfaceflags.h`).
const CONTENTS_WATER: u32 = 0x0000_0004;

/// The water's surface over a rig model's actor at `origin` (world), in its model space
/// ([`crate::rig_model::water_height`]): `None` with its feet dry, `f32::MAX` with water
/// [`crate::rig_model::WATER_REACH`] over its origin, else found to under 1.5 units by
/// halving between the two, so its floating chains rise in water and hang above it.
fn water_over(
    mesh: &ActorMesh,
    origin: [f32; 3],
    snapshot: Option<&Snapshot>,
    local_entity: Option<EntityId>,
    collision: &impl sjk_client::pmove::MovementCollision,
) -> Option<f32> {
    let wet = |height: f32| {
        collision.point_contents([origin[0], origin[1], origin[2] + height]) & CONTENTS_WATER != 0
    };
    // The feet stand 24 under the origin (`DEFAULT_MINS_2`).
    let (mut low, mut high) = (-24.0f32, crate::rig_model::WATER_REACH);
    if !wet(low) {
        return None;
    }
    let surface = if wet(high) {
        f32::MAX
    } else {
        for _ in 0..6 {
            let middle = (low + high) * 0.5;
            if wet(middle) {
                low = middle;
            } else {
                high = middle;
            }
        }
        origin[2] + (low + high) * 0.5
    };
    let (scale, raised) = drawn_scale(mesh, snapshot, local_entity);
    Some(crate::rig_model::water_height(
        origin, scale, raised, surface,
    ))
}

/// The scale an actor is drawn at and how far its origin is raised, as
/// `actor_world_submission` draws it (`CG_Player`, cg_players.c:8479-8493).
fn drawn_scale(
    mesh: &ActorMesh,
    snapshot: Option<&Snapshot>,
    local_entity: Option<EntityId>,
) -> (f32, f32) {
    let state = snapshot.zip(mesh.entity_id).and_then(|(snapshot, id)| {
        snapshot
            .entities
            .iter()
            .find(|state| u64::from(state.number()) + 1 == id.get())
    });
    let local = snapshot
        .filter(|_| mesh.entity_id.is_some() && mesh.entity_id == local_entity)
        .map(|snapshot| &snapshot.player);
    // CG_Player's iModelScale and its origin lift, as the model is drawn.
    let mut root = sjk_runtime::Transform::IDENTITY;
    if let Some((percent, npc_class)) =
        crate::actor_world_submission::model_scale::source(state, local)
    {
        crate::actor_world_submission::model_scale::apply(&mut root, percent, npc_class);
    }
    (root.scale[0], root.translation[2])
}

/// `EF_DEAD` (`bg_public.h`).
const EF_DEAD: u32 = 1 << 1;

/// Whether the actor's entity carries `EF_DEAD`; the local player's flags are its
/// player state's.
fn dead(snapshot: Option<&Snapshot>, entity_id: Option<EntityId>, local: bool) -> bool {
    let (Some(snapshot), Some(id)) = (snapshot, entity_id) else {
        return false;
    };
    let flags = if local {
        snapshot.player.entity_flags()
    } else {
        snapshot
            .entities
            .iter()
            .find(|state| u64::from(state.number()) + 1 == id.get())
            .map_or(0, |state| state.e_flags())
    };
    flags & EF_DEAD != 0
}

/// Immutable inputs shared by independently prepared actors in one frame.
pub(super) struct Frame<'a> {
    pub flame: Option<&'static crate::actor_world_submission::force_powers::flame::Contract>,
    pub world: &'a World,
    pub local_entity: Option<EntityId>,
    pub local_animation: Option<AnimationState>,
    pub predicted: Option<&'a MovementState>,
    pub snapshot: Option<&'a Snapshot>,
    pub game_state: Option<&'a GameState>,
    pub presentation_time: i64,
    /// The world, for the wall a player in a wall rebound holds.
    pub collision: &'a crate::movement_collision::BspMovementCollision<'a>,
    /// How wet each player is, which weighs a rig model's chains down.
    pub wetness: &'a crate::actor_wetness::Wetness,
    /// The gusts blowing now, which rig models' chains with `drag` feel.
    pub gusts: &'a crate::effect_aux::gusts::Gusts,
    /// The vehicle this client pilots, at its predicted angles: a walker's head follows
    /// them without waiting for the snapshot.
    pub predicted_vehicle: Option<crate::vehicle_pose::Predicted>,
}

/// How far over a player's origin the gusts are felt, game units: about the shoulders,
/// where hair and capes hang from.
const GUST_HEIGHT: f32 = 24.0;

/// Prepare one actor without allowing a bad attachment or angle query to stop its peers.
pub(super) fn prepare(mesh: &mut ActorMesh, frame: &Frame<'_>) -> Result<(), Box<dyn Error>> {
    let Frame {
        flame,
        world,
        local_entity,
        local_animation,
        predicted,
        snapshot,
        game_state,
        presentation_time,
        collision,
        wetness,
        gusts,
        predicted_vehicle,
    } = *frame;
    // A cut-off limb plays its copied animator; any request lets it evaluate.
    if let Some(limb) = &mesh.limb {
        if mesh.entity_id.is_some() {
            mesh.animator.requested = Some(limb.state);
        }
        mesh.preview.rig_pose.halt_motion();
        return Ok(());
    }
    let frame_millis = mesh.angle_controller.begin_frame(presentation_time);
    let requested = mesh
        .entity_id
        .and_then(|entity_id| world.entity(entity_id))
        .map(|entity| {
            let pose = entity.sample_pose(presentation_time);
            if mesh.entity_id == local_entity {
                let animation = local_animation.or_else(|| entity.animation());
                (animation, crate::local_actor_state::pose(pose, predicted))
            } else {
                (entity.animation(), pose)
            }
        });
    let Some((Some(state), pose)) = requested else {
        mesh.flame_pose = Default::default();
        mesh.preview.rig_pose.halt_motion();
        return Ok(());
    };
    let mut state = state;
    let flame_clip = flame
        .filter(|rule| {
            !mesh.corpse_pool
                && mesh.animator.humanoid()
                && mesh.preview.rig.is_none()
                && snapshot
                    .zip(mesh.entity_id)
                    .and_then(|(snapshot, id)| {
                        crate::actor_world_submission::force_powers::Caster::find(
                            snapshot,
                            id.get().saturating_sub(1) as u16,
                            predicted,
                        )
                    })
                    .is_some_and(|caster| rule.firing(caster))
        })
        .and_then(|rule| {
            let index = rule.pose_index;
            mesh.preview
                .config
                .get_by_index(index)
                .filter(|clip| clip.name == rule.pose)
                .map(|_| index)
        });
    mesh.flame_pose
        .apply(mesh.entity_id, flame_clip, presentation_time, &mut state);
    if mesh.corpse_pool && !mesh.body_copied {
        state.lower.forced_frame =
            sjk_client::legacy_body_frame(&mesh.preview.config, state.lower.clip);
        state.upper.forced_frame =
            sjk_client::legacy_body_frame(&mesh.preview.config, state.upper.clip);
        state.lower.transition = None;
        state.upper.transition = None;
    }
    // Non-humanoids skip `CG_G2PlayerAngles` and face their entity yaw
    // (`cg_players.c:4274`, `:4366`); a walker has its own branch there.
    let walker = mesh.preview.vehicle == Some(crate::vehicle_assets::VehicleKind::Walker);
    if walker {
        crate::vehicle_pose::walker_head(mesh, pose, predicted_vehicle);
    }
    if !mesh.animator.humanoid() || walker {
        mesh.render_yaw_degrees = None;
        mesh.preview.rig_pose.halt_motion();
        mesh.preview.rig_pose.look_at(None);
        mesh.preview.rig_pose.stand_on(None);
        mesh.preview.rig_pose.swim_in(None);
        if let (Some(snapshot), Some(game_state), Some(id)) = (snapshot, game_state, mesh.entity_id)
            && let Some(state) = snapshot
                .entities
                .iter()
                .find(|state| u64::from(state.number()) + 1 == id.get())
        {
            server_bone_angles::apply(mesh, state, game_state);
        }
    } else if let Some(pose) = pose {
        let origin = mesh
            .entity_id
            .and_then(|id| world.entity(id))
            .map_or([0.0; 3], |entity| {
                entity.sample(presentation_time).translation
            });
        let presented = mesh.entity_id == local_entity && predicted.is_some();
        let origin = if mesh.entity_id == local_entity {
            predicted.map_or(origin, |state| state.origin)
        } else {
            origin
        };
        let pose = mesh
            .wall_hold
            .apply(pose, mesh.entity_id, state.lower.clip, origin, collision);
        let mut inputs =
            sjk_client::LegacyPlayerAngleInputs::from_world(pose, origin, world, presentation_time);
        inputs.frame_millis = Some(frame_millis);
        if pose.angle.correct_animation_motion {
            inputs.motion_angles = mesh
                .animator
                .player_motion_angles(&mesh.preview.animation, presentation_time)?;
        }
        let angles = mesh
            .angle_controller
            .evaluate_with_inputs(pose, presentation_time, inputs);
        mesh.animator
            .set_player_angles(&mesh.preview.animation, angles)?;
        mesh.render_yaw_degrees = Some(angles.legs_yaw_degrees);
        if mesh
            .preview
            .rig
            .as_ref()
            .is_some_and(|rig| rig.wants_motion())
        {
            let source = (mesh.entity_id.map_or(0, |id| id.get()), presented);
            mesh.preview.rig_pose.observe_motion(
                origin,
                angles.legs_yaw_degrees,
                presentation_time,
                source,
            );
            let air = gusts.at(
                glam::Vec3::new(origin[0], origin[1], origin[2] + GUST_HEIGHT),
                mesh.entity_id
                    .and_then(|id| u32::try_from(id.get().checked_sub(1)?).ok()),
            );
            mesh.preview.rig_pose.feel_gust(air.to_array());
        }
        if mesh.preview.rig.is_some() {
            let number = mesh
                .entity_id
                .and_then(|id| u16::try_from(id.get().checked_sub(1)?).ok());
            mesh.preview
                .rig_pose
                .soak(number.map_or(0.0, |number| wetness.level(number)));
        }
        if mesh
            .preview
            .rig
            .as_ref()
            .is_some_and(|rig| rig.wants_look())
        {
            // The look target that turns the head (`cg_players.c:4279-4289`), for the eyes.
            let look = pose
                .angle
                .look_target
                .and_then(|id| world.entity(id))
                .map(|entity| {
                    crate::rig_model::look_point(
                        origin,
                        angles.legs_yaw_degrees,
                        entity.sample(presentation_time).translation,
                    )
                });
            mesh.preview.rig_pose.look_at(look);
        }
        if mesh
            .preview
            .rig
            .as_ref()
            .is_some_and(|rig| rig.wants_ground())
        {
            let ground = ground_under(
                mesh,
                origin,
                angles.legs_yaw_degrees,
                snapshot,
                local_entity,
                collision,
            );
            mesh.preview.rig_pose.stand_on(ground);
        }
        if mesh
            .preview
            .rig
            .as_ref()
            .is_some_and(|rig| rig.wants_water())
        {
            let water = water_over(mesh, origin, snapshot, local_entity, collision);
            mesh.preview.rig_pose.swim_in(water);
        }
    } else {
        mesh.animator.clear_player_angles();
        mesh.preview.rig_pose.halt_motion();
        mesh.preview.rig_pose.look_at(None);
        mesh.preview.rig_pose.stand_on(None);
        mesh.preview.rig_pose.swim_in(None);
    }
    // `CG_G2PlayerHeadAnims` follows the player angles: blinks and the face's
    // expressions. A rig model maps the stock skeleton onto its own bones, whose eyes
    // a stock blink would turn the wrong way: the same timers shut the lids its manifest
    // names instead, if any, and it makes no faces. A body's eyes stay shut.
    if mesh.animator.humanoid() && !mesh.corpse_pool && mesh.preview.rig.is_none() {
        let dead = dead(snapshot, mesh.entity_id, mesh.entity_id == local_entity);
        mesh.animator.head_anims(
            &mesh.preview.animation,
            &mesh.preview.config,
            presentation_time,
            dead,
        );
    }
    if mesh.animator.humanoid()
        && mesh
            .preview
            .rig
            .as_ref()
            .is_some_and(|rig| rig.wants_shut_eyes())
    {
        let dead =
            mesh.corpse_pool || dead(snapshot, mesh.entity_id, mesh.entity_id == local_entity);
        let shut = mesh.animator.shut_eyes(presentation_time, dead);
        mesh.preview.rig_pose.shut_eyes(shut, dead);
    }
    mesh.animator.requested = Some(state);
    Ok(())
}

/// Stage one successfully evaluated pose; the caller flushes even when another actor fails.
pub(super) fn apply(
    mesh: &mut ActorMesh,
    skinning: &mut gpu_skinning::Buffers,
    queue: &crate::frame_queue::FrameQueue,
    vertex_buffer: &wgpu::Buffer,
    presentation_time: i64,
) -> Result<(), Box<dyn Error>> {
    let Some(state) = mesh.animator.requested else {
        return Ok(());
    };
    mesh.animator.completed()?;
    let driver = mesh.animator.matrices();
    if let Some(limb) = &mut mesh.limb {
        limb.update_pivot(&mesh.preview.animation, driver);
    }
    // A stock model playing a rig model's emote clip is drawn, and carries its
    // bolts, in the clip's pose; saber traces keep the driver's.
    let emote = match mesh.preview.stock_emotes.clone() {
        Some(stock) if mesh.preview.rig.is_none() => mesh
            .entity_id
            .and_then(|id| u8::try_from(id.get().checked_sub(1)?).ok())
            .and_then(|slot| crate::emotes::playing(slot, std::time::Instant::now()))
            .and_then(|playing| {
                stock.play(
                    &playing.clip,
                    playing.seconds,
                    playing.remaining,
                    playing.looping,
                )
            })
            .is_some_and(|play| stock.pose(driver, play, &mut mesh.preview.stock_pose)),
        _ => false,
    };
    // A limp player (the Ragdoll toy) is drawn, bolts and all, as the ragdoll lies.
    let ragdoll = mesh
        .entity_id
        .filter(|_| mesh.limb.is_none() && !mesh.corpse_pool)
        .and_then(crate::ragdoll::shown_entity)
        .is_some_and(|points| {
            crate::ragdoll::pose(&mut mesh.ragdoll, &mesh.preview.animation, &points)
        });
    mesh.ragdoll.posed = ragdoll;
    let matrices: &[[[f32; 4]; 3]] = if ragdoll {
        &mesh.ragdoll.matrices
    } else if emote {
        &mesh.preview.stock_pose.matrices
    } else {
        driver
    };
    // The vertices are skinned with the renderer's unsquashed pose, so a bone lerped
    // across a wide turn keeps its volume; bolts and traces keep the raw one.
    let skinned: &[[[f32; 4]; 3]] = if ragdoll || emote {
        matrices
    } else {
        mesh.animator.render_matrices()
    };
    // A rig model is posed first, with the emote clip it plays: the bolts below
    // read its pose.
    if let Some(rig) = mesh.preview.rig.clone() {
        let play = mesh
            .entity_id
            .filter(|_| rig.has_clips())
            .and_then(|id| u8::try_from(id.get().checked_sub(1)?).ok())
            .and_then(|slot| crate::emotes::playing(slot, std::time::Instant::now()))
            .and_then(|playing| {
                rig.play(
                    &playing.clip,
                    playing.seconds,
                    playing.remaining,
                    playing.looping,
                )
            });
        rig.pose(matrices, play, &mut mesh.preview.rig_pose);
        // Its own arm's and head's proportions can put the blade through its head:
        // move the right hand out. They take its left hand off the two-handed hilt its
        // right hand holds: put it back on (bolts and traces keep `matrices`).
        if !ragdoll {
            rig.clear_head(&mesh.preview.mesh, matrices, &mut mesh.preview.rig_pose);
            rig.grip_hilt(&mesh.preview.mesh, matrices, &mut mesh.preview.rig_pose);
        }
    }
    if let Some(palette) = &mut mesh.gpu_palette {
        match &mesh.preview.rig {
            Some(_) => palette.stage(skinning, &mesh.preview.rig_pose.palette)?,
            None => palette.stage(skinning, skinned)?,
        }
        mesh.force_bones.update(&mesh.preview, matrices);
        mesh.force_bones.update_head(&mesh.preview, matrices);
        mesh.weapon_attachments = crate::saber::attachments_from_matrices(&mesh.preview, matrices);
        mesh.driver_seat = crate::vehicle_pose::driver_seat(&mesh.preview, matrices);
        crate::vehicle_fire::muzzles(&mesh.preview, matrices, &mut mesh.vehicle_muzzles);
        mesh.cosmetics.update_bolts(&mesh.preview, matrices);
        mesh.jetpack.update(&mesh.preview, matrices);
        mesh.holsters.update(&mesh.preview, matrices);
        mesh.current_frames = (
            state.lower.forced_frame.unwrap_or(state.lower.clip),
            state.upper.forced_frame.unwrap_or(state.upper.clip),
        );
        if !mesh.retained_pose.trace_required() {
            return Ok(());
        }
    }
    let surfaces = mesh
        .preview
        .mesh
        .skin_pose_matrices(&mesh.preview.skin, 0, skinned)?;
    mesh.retained_pose
        .update_trace_lod(&mesh.preview.mesh, driver)?;
    mesh.force_bones.update(&mesh.preview, matrices);
    mesh.force_bones.update_head(&mesh.preview, matrices);
    mesh.weapon_attachments = crate::saber::attachments_from_matrices(&mesh.preview, matrices);
    mesh.driver_seat = crate::vehicle_pose::driver_seat(&mesh.preview, matrices);
    crate::vehicle_fire::muzzles(&mesh.preview, matrices, &mut mesh.vehicle_muzzles);
    mesh.cosmetics.update_bolts(&mesh.preview, matrices);
    mesh.jetpack.update(&mesh.preview, matrices);
    mesh.holsters.update(&mesh.preview, matrices);
    if let Some(rig) = &mesh.preview.rig
        && mesh.gpu_palette.is_none()
    {
        for range in &mesh.vertex_ranges {
            let surface = rig
                .surfaces
                .get(range.surface_index)
                .ok_or("rig surface disappeared")?;
            mesh.pose_vertices.clear();
            let color = surface.vertex_color();
            mesh.pose_vertices
                .extend(surface.vertices.iter().map(|vertex| {
                    crate::actor_load::rig_gpu_vertex(
                        vertex,
                        Some(&mesh.preview.rig_pose.palette),
                        color,
                    )
                }));
            let byte_offset = u64::try_from(range.vertices.start)?
                .checked_mul(u64::try_from(std::mem::size_of::<GpuVertex>())?)
                .ok_or("animated actor buffer offset overflow")?;
            queue.write_buffer(
                vertex_buffer,
                byte_offset,
                bytemuck::cast_slice(&mesh.pose_vertices),
            );
        }
    }
    for range in &mesh.vertex_ranges {
        if mesh.gpu_palette.is_some() || mesh.preview.rig.is_some() {
            break;
        }
        let surface = surfaces
            .get(range.surface_index)
            .ok_or("animated actor surface disappeared")?;
        if surface.vertices.len() != range.vertices.len() {
            return Err("animated actor vertex count changed".into());
        }
        mesh.pose_vertices.clear();
        mesh.pose_vertices.extend(
            surface
                .vertices
                .iter()
                .map(|vertex| preview_gpu_vertex(&mesh.preview, vertex)),
        );
        let byte_offset = u64::try_from(range.vertices.start)?
            .checked_mul(u64::try_from(std::mem::size_of::<GpuVertex>())?)
            .ok_or("animated actor buffer offset overflow")?;
        queue.write_buffer(
            vertex_buffer,
            byte_offset,
            bytemuck::cast_slice(&mesh.pose_vertices),
        );
    }
    mesh.current_frames = (
        state.lower.forced_frame.unwrap_or(state.lower.clip),
        state.upper.forced_frame.unwrap_or(state.upper.clip),
    );
    if let Some(entity) = mesh.entity_id {
        mesh.retained_pose
            .publish(entity, presentation_time, surfaces);
    }
    Ok(())
}

/// Complete the upload batch even when one actor has an invalid pose.
pub(super) fn apply_all(
    meshes: &mut [ActorMesh],
    skinning: &mut gpu_skinning::Buffers,
    queue: &crate::frame_queue::FrameQueue,
    vertex_buffer: &wgpu::Buffer,
    presentation_time: i64,
) {
    for mesh in meshes {
        if mesh.animator.requested.is_none() {
            continue;
        }
        match apply(mesh, skinning, queue, vertex_buffer, presentation_time) {
            Ok(()) => mesh.animator.clear_error_report(),
            Err(error) => failed(mesh, error.as_ref()),
        }
    }
    // A bad actor must never strand healthy actors' staged palettes.
    skinning.flush(queue);
}

/// Report an actor's failure once until it successfully poses again.
pub(super) fn failed(mesh: &mut ActorMesh, error: &dyn Error) {
    mesh.retained_pose.invalidate();
    if mesh.animator.suppress_failed_frame() {
        crate::log::progress(format_args!(
            "actor {:?} ({}/{}): holding pose after animation error: {error}",
            mesh.entity_id.map(|id| id.get().saturating_sub(1)),
            mesh.appearance.model,
            mesh.appearance.variant,
        ));
    }
}
