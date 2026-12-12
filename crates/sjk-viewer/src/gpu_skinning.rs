//! Viewer-owned static skin inputs and per-actor joint palette; no trace/readback consumer.
//!
//! The buffers are made with room to spare, as the shared geometry's are
//! (`shared_geometry.rs`): a model that comes in during a match is written into it. They
//! used to be made again for every model and body copy, and the copy of the old ones is a
//! submission of its own, which waits for the frames in flight (`frame_queue.rs`): 106 ms
//! for a body of 2704 vertices in Kushina's log of 10/12/2026.
use crate::*;
use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

/// Shader skinning input; GLM-local bone references are resolved once at model load.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Vertex {
    position: [f32; 4],
    normal: [f32; 4],
    joints: [u32; 4],
    weights: [f32; 4],
}

/// Row-major affine transform plus an initialized-pose marker.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Joint {
    rows: [[f32; 4]; 3],
    valid: [f32; 4],
}

/// Actor-local range in the shared joint upload slab; allocated at model load.
pub(crate) struct Palette {
    offset: u64,
    count: usize,
}

impl Palette {
    /// Stage the same evaluated rows into a shared map-lifetime upload slab.
    pub(crate) fn stage(
        &self,
        target: &mut Buffers,
        matrices: &[[[f32; 4]; 3]],
    ) -> Result<(), Box<dyn Error>> {
        if self.count != matrices.len() {
            return Err("skin palette changed size".into());
        }
        let start = self.offset as usize / std::mem::size_of::<Joint>();
        let end = start + self.count;
        for (joint, rows) in target.staged[start..end].iter_mut().zip(matrices) {
            *joint = Joint {
                rows: *rows,
                valid: [1.0, 0.0, 0.0, 0.0],
            };
        }
        if target.dirty.is_empty() {
            target.dirty = start..end;
        } else {
            target.dirty.start = target.dirty.start.min(start);
            target.dirty.end = target.dirty.end.max(end);
        }
        Ok(())
    }
}

/// Map-lifetime read-only vertex storage. Rigid/world vertices have a zero lookup entry.
pub(crate) struct Buffers {
    /// Shared-vertex-index to skin-record index plus one; zero is rigid.
    pub(crate) lookup: wgpu::Buffer,
    /// Bind-space positions, normals and weights, only for skeletal vertices.
    pub(crate) vertices: wgpu::Buffer,
    /// Distinct joint ranges per actor, including corpse-pool actors.
    pub(crate) joints: wgpu::Buffer,
    // Unchanged actors keep their last uploaded rows, including gaps in a dirty span.
    staged: Vec<Joint>,
    /// Records in `vertices`; what lies behind them is room for the next models.
    vertex_count: usize,
    dirty: std::ops::Range<usize>,
    /// Whether this scene skins on the GPU at all; decided once at world load.
    enabled: bool,
}

fn buffer(device: &wgpu::Device, label: &str, bytes: &[u8]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytes,
        usage: USAGE,
    })
}

/// `COPY_SRC`: the buffers grow when a player model is loaded mid-match.
const USAGE: wgpu::BufferUsages = wgpu::BufferUsages::STORAGE
    .union(wgpu::BufferUsages::COPY_DST)
    .union(wgpu::BufferUsages::COPY_SRC);

/// Joints always spare: about a dozen player models with their body copies.
const LEAST_JOINTS: u32 = 1 << 12;

/// Bytes for `count` elements of `size` bytes with room to spare, as far as a binding
/// may reach.
fn roomy(device: &wgpu::Device, count: usize, size: usize, least: u32) -> u64 {
    let most = device.limits().max_storage_buffer_binding_size / size as u64;
    let spare = crate::shared_geometry::room(u32::try_from(count).unwrap_or(u32::MAX), least);
    u64::from(spare).min(most).max(count as u64) * size as u64
}

/// The bytes [`roomy`] gives the lookup, the records and the joints.
fn capacities(device: &wgpu::Device, shared: usize, records: usize, joints: usize) -> [u64; 3] {
    let least = crate::shared_geometry::LEAST_VERTICES;
    [
        roomy(device, shared, std::mem::size_of::<u32>(), least),
        roomy(device, records, std::mem::size_of::<Vertex>(), least),
        roomy(device, joints, std::mem::size_of::<Joint>(), LEAST_JOINTS),
    ]
}

/// Skin records per shared vertex range: the range and its records.
type SkinRecords = Vec<(std::ops::Range<usize>, Vec<Vertex>)>;

/// One mesh's skin records with joints offset by `base`, and for each of its shared
/// vertex ranges the records' indices. GLM-local bone references are resolved here.
fn skin_records(mesh: &ActorMesh, base: usize) -> Result<SkinRecords, Box<dyn Error>> {
    if let Some(rig) = &mesh.preview.rig {
        return rig_skin_records(mesh, rig, base);
    }
    let model = &mesh.preview.mesh;
    let visible: Vec<_> = model.lods[0]
        .surfaces
        .iter()
        .zip(&model.hierarchy)
        .filter(|(_, h)| h.flags & 2 == 0)
        .map(|(s, _)| s)
        .collect();
    mesh.vertex_ranges
        .iter()
        .map(|range| {
            // Match the CPU path's checked lookup: hidden surfaces shorten `visible`,
            // and custom content must not panic the world load.
            let surface = *visible
                .get(range.surface_index)
                .ok_or("skin source surface missing from the visible LOD")?;
            if surface.vertices.len() != range.vertices.len() {
                return Err("skin source topology differs from render topology".into());
            }
            let records = surface
                .vertices
                .iter()
                .map(|source| {
                    if source.weights.len() > 4 {
                        return Err("skin has more than four weights".into());
                    }
                    let mut vertex = Vertex::zeroed();
                    vertex.position[..3].copy_from_slice(&source.position);
                    vertex.position[3] = source.weights.len() as f32;
                    vertex.normal[..3].copy_from_slice(&source.normal);
                    for (slot, weight) in source.weights.iter().enumerate() {
                        vertex.joints[slot] =
                            (base + surface.bone_references[weight.bone_reference]).try_into()?;
                        vertex.weights[slot] = weight.weight;
                    }
                    Ok(vertex)
                })
                .collect::<Result<Vec<Vertex>, Box<dyn Error>>>()?;
            Ok((range.vertices.clone(), records))
        })
        .collect()
}

/// [`skin_records`] for a rig model: its own joints, its surfaces' vertices.
fn rig_skin_records(
    mesh: &ActorMesh,
    rig: &crate::rig_model::RigModel,
    base: usize,
) -> Result<SkinRecords, Box<dyn Error>> {
    mesh.vertex_ranges
        .iter()
        .map(|range| {
            let surface = rig
                .surfaces
                .get(range.surface_index)
                .ok_or("rig surface missing")?;
            if surface.vertices.len() != range.vertices.len() {
                return Err("rig surface topology differs from render topology".into());
            }
            let records = surface
                .vertices
                .iter()
                .map(|source| {
                    let mut vertex = Vertex::zeroed();
                    vertex.position[..3].copy_from_slice(&source.position);
                    vertex.position[3] = source.influences() as f32;
                    vertex.normal[..3].copy_from_slice(&source.normal);
                    for slot in 0..4 {
                        vertex.joints[slot] =
                            (base + usize::from(source.joints[slot])).try_into()?;
                        vertex.weights[slot] = source.weights[slot];
                    }
                    Ok(vertex)
                })
                .collect::<Result<Vec<Vertex>, Box<dyn Error>>>()?;
            Ok((range.vertices.clone(), records))
        })
        .collect()
}

/// Joints in `mesh`'s palette: its rig's joints, or its GLM's bones.
fn palette_len(mesh: &ActorMesh) -> usize {
    mesh.preview
        .rig
        .as_ref()
        .map_or(mesh.preview.mesh.bone_count, |rig| rig.joint_count())
}

impl Buffers {
    /// One queue transfer for all actors, preserving their exact palette offsets and bytes.
    pub(crate) fn flush(&mut self, queue: &crate::frame_queue::FrameQueue) {
        if self.dirty.is_empty() {
            return;
        }
        queue.write_buffer(
            &self.joints,
            (self.dirty.start * std::mem::size_of::<Joint>()) as u64,
            bytemuck::cast_slice(&self.staged[self.dirty.clone()]),
        );
        self.dirty = 0..0;
    }

    /// Rigid-only fallback for tests, menus and worlds without skeletal actors.
    pub(crate) fn empty(device: &wgpu::Device) -> Self {
        Self {
            lookup: buffer(device, "rigid skin lookup", &[0; 4]),
            vertices: buffer(device, "empty skin vertices", &[0; 64]),
            joints: buffer(device, "empty skin joints", &[0; 64]),
            staged: vec![Joint::zeroed()],
            vertex_count: 1,
            dirty: 0..0,
            enabled: false,
        }
    }

    /// Resolve initial actor meshes onto their existing shared vertex ranges.
    pub(crate) fn actors(
        device: &wgpu::Device,
        count: usize,
        meshes: &mut [ActorMesh],
    ) -> Result<Self, Box<dyn Error>> {
        let mut lookup = vec![0u32; count.max(1)];
        let mut vertices = Vec::new();
        let mut joint_count = 0;
        for mesh in meshes {
            let base = joint_count;
            for (range, records) in skin_records(mesh, base)? {
                for (index, vertex) in range.zip(records) {
                    lookup[index] = u32::try_from(vertices.len() + 1)?;
                    vertices.push(vertex);
                }
            }
            let count = palette_len(mesh);
            joint_count += count;
            mesh.gpu_palette = Some(Palette {
                offset: (base * 64) as u64,
                count,
            });
        }
        let vertex_count = vertices.len();
        let staged = vec![Joint::zeroed(); joint_count.max(1)];
        let [lookup_size, vertices_size, joints_size] =
            capacities(device, lookup.len(), vertex_count, staged.len());
        // Bytes past the contents are zero: rigid lookup entries, joints not yet posed.
        let made = |label, contents: &[u8], size| {
            crate::shared_geometry::buffer_with(device, label, USAGE, contents, size)
        };
        Ok(Self {
            lookup: made(
                "static skin lookup",
                bytemuck::cast_slice(&lookup),
                lookup_size,
            ),
            vertices: made(
                "static skin vertices",
                bytemuck::cast_slice(&vertices),
                vertices_size,
            ),
            joints: made(
                "actor joint palettes",
                bytemuck::cast_slice(&staged),
                joints_size,
            ),
            staged,
            vertex_count,
            dirty: 0..0,
            enabled: false,
        })
    }

    /// Palette-skin a mesh appended to the shared buffers after world load (a player who
    /// joined, changed model, or whose client info arrived after the gamestate). Without
    /// this every such actor was skinned on the CPU and re-uploaded each frame. The
    /// lookup covers `shared_vertices`; a mesh that cannot be palette skinned stays on
    /// the CPU path by itself. Written into the buffers' spare room; only past it are they
    /// made again, with room to spare again. The caller rebinds the geometry group.
    pub(crate) fn append_actor(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        shared_vertices: u32,
        mesh: &mut ActorMesh,
    ) -> Result<bool, Box<dyn Error>> {
        if !self.enabled {
            return Ok(false);
        }
        let base = self.staged.len();
        let records = skin_records(mesh, base)?;
        let first = self.vertex_count;
        let appended: Vec<Vertex> = records
            .iter()
            .flat_map(|(_, r)| r.iter().copied())
            .collect();
        let bones = palette_len(mesh);
        let shared = shared_vertices as usize;
        let total = first + appended.len();
        let short = |buffer: &wgpu::Buffer, count: usize, size: usize| {
            buffer.size() < count as u64 * size as u64
        };
        if short(&self.lookup, shared, std::mem::size_of::<u32>())
            || short(&self.vertices, total, std::mem::size_of::<Vertex>())
            || short(&self.joints, base + bones, std::mem::size_of::<Joint>())
        {
            self.grow(
                device,
                queue,
                capacities(device, shared, total, base + bones),
            );
        }
        queue.write_buffer(
            &self.vertices,
            (first * std::mem::size_of::<Vertex>()) as u64,
            bytemuck::cast_slice(&appended),
        );
        let mut record = u32::try_from(first)? + 1;
        for (range, skinned) in &records {
            let keys: Vec<u32> = (record..record + skinned.len() as u32).collect();
            queue.write_buffer(
                &self.lookup,
                range.start as u64 * 4,
                bytemuck::cast_slice(&keys),
            );
            record += skinned.len() as u32;
        }
        self.vertex_count = total;
        self.staged.resize(base + bones, Joint::zeroed());
        mesh.gpu_palette = Some(Palette {
            offset: (base * std::mem::size_of::<Joint>()) as u64,
            count: bones,
        });
        Ok(true)
    }

    /// Make the lookup, the records and the joints again with at least `sizes` bytes, the
    /// old contents copied on the GPU. The copy is submitted here: what is written next
    /// lands after it, and a mesh's lookup range can lie inside what it copies.
    fn grow(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        sizes: [u64; 3],
    ) {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SJK skinning growth"),
        });
        let mut grow = |old: &wgpu::Buffer, label, size: u64| {
            let new = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size.max(old.size()),
                usage: USAGE,
                mapped_at_creation: false,
            });
            encoder.copy_buffer_to_buffer(old, 0, &new, 0, old.size());
            new
        };
        // New buffer bytes are zero: rigid lookup entries and not-yet-posed joints.
        let lookup = grow(&self.lookup, "skin lookup", sizes[0]);
        let vertices = grow(&self.vertices, "skin vertices", sizes[1]);
        let joints = grow(&self.joints, "actor joint palettes", sizes[2]);
        queue.submit([encoder.finish()]);
        (self.lookup, self.vertices, self.joints) = (lookup, vertices, joints);
    }
}

/// Upload shared geometry, optionally enabling render skinning independently of CPU traces.
pub(crate) fn upload(
    device: &wgpu::Device,
    meshes: &mut [ActorMesh],
    scene: &FlattenedScene,
) -> Result<SharedGeometry, Box<dyn Error>> {
    let mut geometry = SharedGeometry::upload(device, &scene.vertices, &scene.indices);
    // Default on: measured pixel-identical output, 27x less pose time and 29.5x less
    // upload traffic. `SJK_GPU_SKINNING=0` restores CPU skinning as an escape hatch,
    // sampled once at load, never in a frame.
    if std::env::var("SJK_GPU_SKINNING").as_deref() == Ok("0") {
        return Ok(geometry);
    }
    // A model whose skin topology differs from its render topology cannot be palette
    // skinned. Fall back to CPU skinning for the whole scene rather than failing the
    // world load, because custom content is exactly where that mismatch shows up.
    match Buffers::actors(device, scene.vertices.len(), meshes) {
        Ok(mut skinning) => {
            skinning.enabled = true;
            geometry.skinning = skinning;
            geometry.rebind(device);
        }
        Err(error) => {
            // `actors` marks each mesh as it succeeds, so a later failure would leave
            // earlier meshes skinning against empty joint buffers. Clear them all so
            // every actor takes the CPU path together.
            for mesh in meshes {
                mesh.gpu_palette = None;
            }
            crate::log::progress(format_args!(
                "GPU skinning unavailable, using CPU skinning: {error}"
            ));
        }
    }
    Ok(geometry)
}
