//! A model a worker prepared going into the shared buffers, spread over frames: its
//! textures one a frame, then its materials, the room for its geometry and its GPU skin,
//! and their bytes a [`PIECE`] at a time, as many as fit in the frame's [`BUDGET`].
//! Together they held one frame 60 to 245 ms in Kushina's logs of 10/12/2026
//! (`docs/rendering.md`); the bytes of one rig model of 74,000 vertices alone still held
//! two for 6 and 22 ms on 18/12/2026. Nothing draws the model before its last step, so a
//! frame in between shows the old one.

use super::*;
use crate::actor_pose::gpu_skinning::{self, Slot};
use crate::shared_geometry::Placement;
use crate::shared_geometry::quads::{self, QuadRef, references};
use crate::world_materials::WarmTextures;
use std::time::Duration;

/// An install whose steps took this long together is logged with its parts.
const INSTALL_REPORT: Duration = Duration::from_millis(4);

/// What a frame may spend on an install before it leaves the next step to the next
/// frame. A stock model's steps all fit.
const BUDGET: Duration = Duration::from_millis(1);

/// Bytes of a model written in one step: the largest are 15 MiB in all.
const PIECE: usize = 512 << 10;

/// A mesh with its geometry, built on a worker ([`Built::new`]).
pub(crate) struct Built {
    pub(crate) mesh: ActorMesh,
    pub(crate) scene: FlattenedScene,
    quads: Vec<QuadRef>,
    /// Its GPU skin, or why it keeps the CPU path.
    skin: Result<Vec<gpu_skinning::Vertex>, String>,
}

impl Built {
    /// `mesh` and the `scene` it alone is in, with the scene's quad lookup and the mesh's
    /// skin records made here.
    pub(crate) fn new(mesh: ActorMesh, scene: FlattenedScene) -> Self {
        let quads = references(scene.vertices.len(), &scene.indices, 0);
        let skin = gpu_skinning::skin_records(&mesh);
        Self {
            mesh,
            scene,
            quads,
            skin,
        }
    }
}

/// The next step of an [`Install`].
enum Stage {
    /// `None`: its materials are up already.
    Textures(Option<WarmTextures>),
    /// Its room in the shared buffers.
    Room,
    Bytes(Bytes),
}

/// What of a model is being written.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Vertices,
    Indices,
    Quads,
    Skin,
    Lookup,
}

/// How far a model's bytes have come into the room reserved for them.
struct Bytes {
    placement: Placement,
    skin: Option<Slot>,
    part: Part,
    /// Elements of `part` already written.
    written: usize,
}

impl Bytes {
    /// The next elements of `part`, which has `count` of `size` bytes.
    fn piece(&self, count: usize, size: usize) -> std::ops::Range<usize> {
        self.written..count.min(self.written + PIECE / size)
    }

    /// Write the next [`PIECE`] of `built`; whether that was the last.
    fn write_next(
        &mut self,
        geometry: &SharedGeometry,
        queue: &crate::frame_queue::FrameQueue,
        built: &mut Built,
    ) -> Result<bool, Box<dyn Error>> {
        let Placement {
            vertex_base,
            index_base,
        } = self.placement;
        let (end, count, next) = match self.part {
            Part::Vertices => {
                let vertices = &built.scene.vertices;
                let piece = self.piece(vertices.len(), std::mem::size_of::<GpuVertex>());
                let base = vertex_base + piece.start as u32;
                geometry.write_vertices(queue, base, &vertices[piece.clone()]);
                (piece.end, vertices.len(), Some(Part::Indices))
            }
            Part::Indices => {
                let indices = &mut built.scene.indices;
                let piece = self.piece(indices.len(), std::mem::size_of::<u32>());
                for index in &mut indices[piece.clone()] {
                    *index = vertex_base
                        .checked_add(*index)
                        .ok_or("shared geometry index overflow")?;
                }
                let base = index_base + piece.start as u32;
                geometry.write_indices(queue, base, &indices[piece.clone()]);
                (piece.end, indices.len(), Some(Part::Quads))
            }
            Part::Quads => {
                let count = built.quads.len();
                let piece = self.piece(count, std::mem::size_of::<QuadRef>());
                let base = vertex_base + piece.start as u32;
                let refs = &mut built.quads[piece.clone()];
                quads::rebase(refs, vertex_base);
                geometry.write_quads(queue, base, refs);
                (piece.end, count, self.skin.map(|_| Part::Skin))
            }
            Part::Skin => {
                let (Some(slot), Ok(records)) = (self.skin, &mut built.skin) else {
                    return Ok(true);
                };
                let piece = self.piece(records.len(), std::mem::size_of::<gpu_skinning::Vertex>());
                let skinning = &geometry.skinning;
                skinning.write_records(queue, slot, piece.start, &mut records[piece.clone()]);
                (piece.end, records.len(), Some(Part::Lookup))
            }
            Part::Lookup => {
                if let Some(slot) = self.skin {
                    geometry.skinning.write_lookup(queue, slot, &built.mesh);
                }
                return Ok(true);
            }
        };
        self.written = end;
        if end < count {
            return Ok(false);
        }
        let Some(next) = next else {
            return Ok(true);
        };
        (self.part, self.written) = (next, 0);
        Ok(false)
    }
}

/// A model on its way into the shared buffers.
pub(crate) struct Install {
    /// What the log calls it: "model install" or "body copy".
    what: &'static str,
    appearance: Appearance,
    built: Built,
    stage: Stage,
    material_base: usize,
    jobs: Option<PipelineJobs>,
    times: Times,
}

/// What an install's steps took, its textures aside.
#[derive(Default)]
struct Times {
    /// Its materials, geometry and skin.
    parts: [Duration; 3],
    /// The most of them in one frame, and the frames.
    longest: Duration,
    frames: u32,
}

impl Install {
    /// A model with the textures and materials its worker made.
    pub(crate) fn model(
        appearance: Appearance,
        built: Built,
        textures: Option<WarmTextures>,
    ) -> Self {
        Self {
            what: "model install",
            appearance,
            built,
            stage: Stage::Textures(textures),
            material_base: 0,
            jobs: None,
            times: Times::default(),
        }
    }

    /// The same model again for the body pool, drawing with the materials from
    /// `material_base` on.
    pub(crate) fn body_copy(appearance: Appearance, built: Built, material_base: usize) -> Self {
        Self {
            what: "body copy",
            appearance,
            built,
            stage: Stage::Room,
            material_base,
            jobs: None,
            times: Times::default(),
        }
    }

    pub(crate) fn appearance(&self) -> &Appearance {
        &self.appearance
    }
}

/// A model that is in, to be drawn once `jobs` are compiled (none for a body copy).
pub(crate) struct Installed {
    pub(crate) mesh: ActorMesh,
    pub(crate) jobs: Option<PipelineJobs>,
    pub(crate) material_base: usize,
}

/// Where a frame left an install.
pub(crate) enum Step {
    Running(Box<Install>),
    Done(Box<Installed>),
}

impl GpuState {
    /// Take `install` as far as this frame's share goes: one texture, or the steps after
    /// them within [`BUDGET`].
    pub(crate) fn step_install(
        &mut self,
        mut install: Box<Install>,
    ) -> Result<Step, Box<dyn Error>> {
        let mut frame = Duration::ZERO;
        loop {
            let started = Instant::now();
            let (part, done) = match std::mem::replace(&mut install.stage, Stage::Room) {
                Stage::Textures(mut textures) => {
                    // A texture already up (a model shown again) costs no frame of its own.
                    if let Some(left) = &mut textures
                        && self
                            .world_materials
                            .upload_next_texture(&self.device, &self.queue, left)
                    {
                        install.stage = Stage::Textures(textures);
                        return Ok(Step::Running(install));
                    }
                    let (base, jobs) =
                        self.append_actor_materials(&install.built.scene.materials, textures)?;
                    install.material_base = base;
                    install.jobs = Some(jobs);
                    (0, false)
                }
                Stage::Room => {
                    let bytes = self.reserve_actor(
                        &mut install.built,
                        install.material_base,
                        &install.appearance,
                    )?;
                    install.stage = Stage::Bytes(bytes);
                    (1, false)
                }
                Stage::Bytes(mut bytes) => {
                    let skin = matches!(bytes.part, Part::Skin | Part::Lookup);
                    let done = bytes.write_next(&self.geometry, &self.queue, &mut install.built)?;
                    install.stage = Stage::Bytes(bytes);
                    (1 + usize::from(skin), done)
                }
            };
            let took = started.elapsed();
            frame += took;
            install.times.parts[part] += took;
            if done || frame >= BUDGET {
                install.times.longest = install.times.longest.max(frame);
                install.times.frames += 1;
            }
            if done {
                report(
                    install.what,
                    &install.appearance,
                    install.built.scene.vertices.len(),
                    &install.times,
                );
                return Ok(Step::Done(Box::new(Installed {
                    mesh: install.built.mesh,
                    jobs: install.jobs,
                    material_base: install.material_base,
                })));
            }
            if frame >= BUDGET {
                return Ok(Step::Running(install));
            }
        }
    }

    /// Upload a mesh built from a preview ([`build_actor_mesh`]) within this call: its
    /// materials, its geometry into the shared buffers and its GPU skin; its new pipelines
    /// compile now.
    pub(crate) fn upload_built_actor(
        &mut self,
        mesh: ActorMesh,
        scene: FlattenedScene,
        appearance: &Appearance,
    ) -> Result<ActorMesh, Box<dyn Error>> {
        let mut built = Built::new(mesh, scene);
        let started = Instant::now();
        let (base, jobs) = self.append_actor_materials(&built.scene.materials, None)?;
        let materials = started.elapsed();
        let mut bytes = self.reserve_actor(&mut built, base, appearance)?;
        while !bytes.write_next(&self.geometry, &self.queue, &mut built)? {}
        let took = started.elapsed();
        report(
            "model install",
            appearance,
            built.scene.vertices.len(),
            &Times {
                parts: [materials, took - materials, Duration::ZERO],
                longest: took,
                frames: 1,
            },
        );
        self.world_materials.install_pipelines(jobs.compile());
        Ok(built.mesh)
    }

    /// Where `materials` start among the world's, appended unless an earlier install
    /// brought the same list, and what compiles the pipelines they still lack: they must
    /// not be drawn before those are installed, or their first draw compiles them.
    fn append_actor_materials(
        &mut self,
        materials: &[ViewerMaterial],
        textures: Option<WarmTextures>,
    ) -> Result<(usize, PipelineJobs), Box<dyn Error>> {
        if let Some(appended) = self
            .clientinfo_watch
            .appended
            .iter()
            .find(|appended| *appended.materials == *materials)
        {
            // Still compiling for the first install, they are compiled for this one too.
            let jobs = self.world_materials.reused_pipeline_jobs(
                appended.keys.clone(),
                appended.base,
                appended.materials.len(),
            );
            return Ok((appended.base, jobs));
        }
        let vfs = self.vfs.clone().ok_or("no VFS")?;
        let keys = self.world_materials.pipeline_key_count();
        let (base, jobs) = self.world_materials.append_prepared_entity_materials(
            &self.device,
            &self.queue,
            &vfs,
            &self.shaders,
            materials,
            textures,
        )?;
        self.clientinfo_watch.appended.push(Appended {
            materials: materials.into(),
            base,
            keys: keys..self.world_materials.pipeline_key_count(),
        });
        Ok((base, jobs))
    }

    /// Make room for `built` in the shared buffers, drawing with the materials from
    /// `material_base` on, and palette-skin it like the actors known at world load; on a
    /// topology mismatch this one mesh keeps the CPU path. Its bytes are still to come.
    fn reserve_actor(
        &mut self,
        built: &mut Built,
        material_base: usize,
        appearance: &Appearance,
    ) -> Result<Bytes, Box<dyn Error>> {
        if built.quads.len() != built.scene.vertices.len() {
            return Err("the quad lookup is not this mesh's".into());
        }
        let placement = self.geometry.reserve(
            &self.device,
            &self.queue,
            built.scene.vertices.len(),
            built.scene.indices.len(),
        )?;
        let mesh = &mut built.mesh;
        relocate(
            &mut mesh.draws,
            &mut mesh.vertex_ranges,
            placement,
            material_base,
        );
        let skin = match &built.skin {
            Ok(records) => self
                .geometry
                .reserve_actor_skin(&self.device, &self.queue, records.len(), mesh)
                .map_err(|error| error.to_string()),
            Err(error) => Err(error.clone()),
        };
        let skin = skin.unwrap_or_else(|error| {
            log::progress(format_args!(
                "GPU skinning unavailable for {}: {error}",
                appearance.model
            ));
            None
        });
        self.world_materials.bind_geometry(&self.geometry);
        Ok(Bytes {
            placement,
            skin,
            part: Part::Vertices,
            written: 0,
        })
    }
}

/// Say where an install that took long spent its time, for the hitch lines it causes.
fn report(what: &str, appearance: &Appearance, vertices: usize, times: &Times) {
    let total: Duration = times.parts.iter().sum();
    if total < INSTALL_REPORT {
        return;
    }
    let ms = |time: Duration| time.as_secs_f64() * 1e3;
    let [materials, geometry, skin] = times.parts.map(ms);
    log::progress(format_args!(
        "{what} {}/{}: {:.1} ms over {} frames, {:.1} ms at most in one (materials \
         {materials:.1}, geometry {geometry:.1} for {vertices} vertices, skin {skin:.1})",
        appearance.model,
        appearance.variant,
        ms(total),
        times.frames,
        ms(times.longest),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first `bytes` of `buffer`.
    fn read_back(
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        buffer: &wgpu::Buffer,
        bytes: usize,
    ) -> Vec<u8> {
        let copy = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("read back"),
            size: bytes as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(buffer, 0, &copy, 0, bytes as u64);
        queue.submit([encoder.finish()]);
        copy.slice(..)
            .map_async(wgpu::MapMode::Read, |result| result.expect("map"));
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        copy.slice(..).get_mapped_range().expect("mapped").to_vec()
    }

    /// Models added to a match a piece at a time are, byte for byte, those of a map
    /// loaded with all of them. `SJK_TEST_MODEL` names another player model than Kyle.
    #[test]
    #[ignore = "requires an available GPU and the installed game data (JKA_GAME_DATA)"]
    fn a_model_written_in_pieces_is_the_one_a_map_load_writes() {
        const COPIES: usize = 4;
        let data = std::env::var_os("JKA_GAME_DATA").expect("JKA_GAME_DATA");
        let model =
            std::env::var("SJK_TEST_MODEL").unwrap_or_else(|_| "models/players/kyle".to_owned());
        let vfs = crate::assets::mount_game_data(std::path::Path::new(&data)).unwrap();
        let mut cache = GlaCache::default();
        let mut build = |scene: &mut FlattenedScene| {
            let preview =
                load_player_appearance_with(&vfs, &model, "default", [0.; 3], 0., &mut cache)
                    .unwrap();
            let appearance = Appearance {
                model: model.clone(),
                variant: "default".to_owned(),
            };
            build_actor_mesh(scene, preview, None, false, appearance, [None, None]).unwrap()
        };
        let gpu = pollster::block_on(crate::gpu_context::Context::new(None, None)).unwrap();
        let (device, queue) = (&gpu.device, &gpu.queue);

        let mut scene = FlattenedScene::default();
        let mut meshes: Vec<_> = (0..COPIES).map(|_| build(&mut scene)).collect();
        let loaded = gpu_skinning::upload(device, &mut meshes, &scene).unwrap();

        let mut first = FlattenedScene::default();
        let mut mesh = [build(&mut first)];
        let mut geometry = gpu_skinning::upload(device, &mut mesh, &first).unwrap();
        for expected in &meshes[1..] {
            let mut own = FlattenedScene::default();
            let mesh = build(&mut own);
            let mut built = Built::new(mesh, own);
            let (vertices, indices) = (built.scene.vertices.len(), built.scene.indices.len());
            let placement = geometry.reserve(device, queue, vertices, indices).unwrap();
            let mesh = &mut built.mesh;
            relocate(&mut mesh.draws, &mut mesh.vertex_ranges, placement, 0);
            let records = built.skin.as_ref().unwrap().len();
            let mut bytes = Bytes {
                placement,
                skin: geometry
                    .reserve_actor_skin(device, queue, records, mesh)
                    .unwrap(),
                part: Part::Vertices,
                written: 0,
            };
            let mut pieces = 1;
            while !bytes.write_next(&geometry, queue, &mut built).unwrap() {
                pieces += 1;
            }
            println!("{model}: {vertices} vertices in {pieces} pieces");
            let ranges = |mesh: &ActorMesh| -> Vec<_> {
                let ranges = mesh.vertex_ranges.iter();
                ranges.map(|range| range.vertices.clone()).collect()
            };
            assert_eq!(ranges(&built.mesh), ranges(expected));
        }

        let vertices = scene.vertices.len();
        let records = vertices * std::mem::size_of::<gpu_skinning::Vertex>();
        for (what, written, expected, bytes) in [
            (
                "vertices",
                &geometry.vertex_buffer,
                &loaded.vertex_buffer,
                vertices * std::mem::size_of::<GpuVertex>(),
            ),
            (
                "indices",
                &geometry.index_buffer,
                &loaded.index_buffer,
                scene.indices.len() * 4,
            ),
            (
                "quads",
                geometry.quad_buffer(),
                loaded.quad_buffer(),
                vertices * std::mem::size_of::<QuadRef>(),
            ),
            (
                "skin records",
                &geometry.skinning.vertices,
                &loaded.skinning.vertices,
                records,
            ),
            (
                "skin lookup",
                &geometry.skinning.lookup,
                &loaded.skinning.lookup,
                vertices * 4,
            ),
        ] {
            let written = read_back(device, queue, written, bytes);
            let expected = read_back(device, queue, expected, bytes);
            assert!(expected.iter().any(|byte| *byte != 0), "{what}: empty");
            assert!(written == expected, "{what} differ");
        }
    }
}
