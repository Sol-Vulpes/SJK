//! A model a worker prepared going into the shared buffers, spread over frames: its
//! textures one a frame, then its materials, its geometry and its GPU skin, each in a
//! frame of its own once a frame has spent [`BUDGET`] on them. Together they held one
//! frame 60 to 245 ms in Kushina's logs of 10/12/2026 (`docs/rendering.md`). Nothing
//! draws the model before its last step, so a frame in between shows the old one.

use super::*;
use crate::shared_geometry::quads::{QuadRef, references};
use crate::world_materials::WarmTextures;
use std::time::Duration;

/// An install whose steps took this long together is logged with its parts.
const INSTALL_REPORT: Duration = Duration::from_millis(4);

/// What a frame may spend on an install before it leaves the next step to the next
/// frame. A stock model's steps all fit.
const BUDGET: Duration = Duration::from_millis(1);

/// A mesh with its geometry, built on a worker ([`Built::new`]).
pub(crate) struct Built {
    pub(crate) mesh: ActorMesh,
    pub(crate) scene: FlattenedScene,
    quads: Vec<QuadRef>,
}

impl Built {
    /// `mesh` and the `scene` it alone is in, with the scene's quad lookup made here.
    pub(crate) fn new(mesh: ActorMesh, scene: FlattenedScene) -> Self {
        let quads = references(scene.vertices.len(), &scene.indices, 0);
        Self { mesh, scene, quads }
    }
}

/// The next step of an [`Install`].
enum Stage {
    Textures(WarmTextures),
    Geometry,
    Skin,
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
    /// What its materials, geometry and skin took.
    times: [Duration; 3],
}

impl Install {
    /// A model with the textures and materials its worker made.
    pub(crate) fn model(appearance: Appearance, built: Built, textures: WarmTextures) -> Self {
        Self {
            what: "model install",
            appearance,
            built,
            stage: Stage::Textures(textures),
            material_base: 0,
            jobs: None,
            times: [Duration::ZERO; 3],
        }
    }

    /// The same model again for the body pool, drawing with the materials from
    /// `material_base` on.
    pub(crate) fn body_copy(appearance: Appearance, built: Built, material_base: usize) -> Self {
        Self {
            what: "body copy",
            appearance,
            built,
            stage: Stage::Geometry,
            material_base,
            jobs: None,
            times: [Duration::ZERO; 3],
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
        let frame = Instant::now();
        loop {
            let started = Instant::now();
            match std::mem::replace(&mut install.stage, Stage::Geometry) {
                Stage::Textures(mut textures) => {
                    // A texture already up (a model shown again) costs no frame of its own.
                    while let Some(texture) = textures.pop() {
                        if self.world_materials.upload_prepared_texture(
                            &self.device,
                            &self.queue,
                            texture,
                        ) {
                            install.stage = Stage::Textures(textures);
                            return Ok(Step::Running(install));
                        }
                    }
                    let (base, jobs) = self
                        .append_actor_materials(&install.built.scene.materials, Some(textures))?;
                    install.material_base = base;
                    install.jobs = Some(jobs);
                    install.times[0] = started.elapsed();
                }
                Stage::Geometry => {
                    self.append_actor_geometry(&mut install.built, install.material_base)?;
                    install.times[1] = started.elapsed();
                    install.stage = Stage::Skin;
                }
                Stage::Skin => {
                    self.append_actor_skin(&mut install.built.mesh, &install.appearance);
                    install.times[2] = started.elapsed();
                    report(
                        install.what,
                        &install.appearance,
                        install.built.scene.vertices.len(),
                        install.times,
                    );
                    return Ok(Step::Done(Box::new(Installed {
                        mesh: install.built.mesh,
                        jobs: install.jobs,
                        material_base: install.material_base,
                    })));
                }
            }
            if frame.elapsed() >= BUDGET {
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
        self.append_actor_geometry(&mut built, base)?;
        let geometry = started.elapsed() - materials;
        self.append_actor_skin(&mut built.mesh, appearance);
        let skin = started.elapsed() - materials - geometry;
        report(
            "model install",
            appearance,
            built.scene.vertices.len(),
            [materials, geometry, skin],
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
            .find(|appended| appended.materials == materials)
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
            materials: materials.to_vec(),
            base,
            keys: keys..self.world_materials.pipeline_key_count(),
        });
        Ok((base, jobs))
    }

    /// Write `built`'s geometry into the shared buffers, drawing with the materials from
    /// `material_base` on.
    fn append_actor_geometry(
        &mut self,
        built: &mut Built,
        material_base: usize,
    ) -> Result<(), Box<dyn Error>> {
        let placement = self.geometry.append_prepared(
            &self.device,
            &self.queue,
            &built.scene.vertices,
            &built.scene.indices,
            std::mem::take(&mut built.quads),
        )?;
        self.world_materials.bind_geometry(&self.geometry);
        relocate(
            &mut built.mesh.draws,
            &mut built.mesh.vertex_ranges,
            placement,
            material_base,
        );
        Ok(())
    }

    /// Palette-skin a mesh whose geometry is in like the actors known at world load; on a
    /// topology mismatch this one mesh keeps the CPU path.
    fn append_actor_skin(&mut self, mesh: &mut ActorMesh, appearance: &Appearance) {
        match self
            .geometry
            .append_actor_skin(&self.device, &self.queue, mesh)
        {
            Ok(true) => self.world_materials.bind_geometry(&self.geometry),
            Ok(false) => {}
            Err(error) => log::progress(format_args!(
                "GPU skinning unavailable for {}: {error}",
                appearance.model
            )),
        }
    }
}

/// Say where an install that took long spent its time, for the hitch lines it causes.
fn report(
    what: &str,
    appearance: &Appearance,
    vertices: usize,
    [materials, geometry, skin]: [Duration; 3],
) {
    let total = materials + geometry + skin;
    if total < INSTALL_REPORT {
        return;
    }
    let ms = |time: Duration| time.as_secs_f64() * 1e3;
    log::progress(format_args!(
        "{what} {}/{}: {:.1} ms (materials {:.1}, geometry {:.1} for {vertices} vertices, \
         skin {:.1})",
        appearance.model,
        appearance.variant,
        ms(total),
        ms(materials),
        ms(geometry),
        ms(skin)
    ));
}
