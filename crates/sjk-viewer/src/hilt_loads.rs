//! Saber hilts loaded off the render thread, as players' models are (`player_loads.rs`).
//! A player who joins, or picks another saber, with a hilt this world has not shown yet
//! used to have it read, its textures decoded and its pipelines compiled inside the frame
//! their clientinfo came in: 60 to 139 ms a frame in logs of 10/12/2026 on a GTX 1660.
//! Now a worker reads the model and prepares its textures, the render thread uploads one
//! texture a frame, then the materials and geometry, and another worker compiles the new
//! pipelines (`world_pipeline_jobs.rs`) before the hilt is drawn. One hilt loads at a
//! time. Until then the saber is drawn on the fallback hilt with its own blade lengths and
//! traits ([`HiltCatalog::want`](crate::saber::HiltCatalog::want)).

use super::*;
use crate::saber_hilts::HiltModel as Hilt;
use crate::world_materials::pipeline_jobs::Compiled;
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// What the worker prepared for one hilt model.
struct Read {
    hilt: Hilt,
    scene: FlattenedScene,
    textures: crate::world_materials::WarmTextures,
}

enum Stage {
    Reading(Receiver<Result<Box<Read>, String>>),
    /// Read; its textures go up one a frame, then its materials and geometry.
    Uploading(Box<Read>),
    /// Uploaded; drawn once its pipelines are compiled.
    Compiling(Box<Hilt>, Receiver<Compiled>),
}

/// The hilt models of one world still to load, by model path.
#[derive(Default)]
pub(super) struct Loads {
    waiting: std::collections::VecDeque<String>,
    current: Option<(String, Stage)>,
}

impl Loads {
    /// Queue the hilt model `model`, unless it is already on its way.
    fn request(&mut self, model: String) {
        let loading = self
            .current
            .as_ref()
            .is_some_and(|(current, _)| *current == model);
        if !loading && !self.waiting.contains(&model) {
            self.waiting.push_back(model);
        }
    }
}

/// The worker: the hilt's model and its textures' mip chains.
fn read(model: &str, sources: player_loads::Sources) -> Result<Box<Read>, String> {
    let mut scene = FlattenedScene::default();
    let hilt = crate::saber_hilts::read_hilt_model(&sources.vfs, model, &mut scene)
        .map_err(|error| error.to_string())?;
    let textures = crate::world_materials::warm_entity_materials(
        &sources.vfs,
        &sources.shaders,
        &sources.lightmap,
        &scene.materials,
        sources.mipmapped,
    );
    Ok(Box::new(Read {
        hilt,
        scene,
        textures,
    }))
}

impl GpuState {
    /// Make sure the hilt catalog can answer for the saber `name`, loading its model off
    /// the render thread if this world has not shown it yet. With an SJK hilt over it, the
    /// saber's own hilt too, which shows until the other is in and once it is taken off.
    pub(crate) fn want_hilt(&mut self, name: &str) {
        if let Some((saber, _)) = crate::sjk_hilts::split(name) {
            self.want_hilt(saber);
        }
        if let Some(model) = self
            .saber_hilts
            .as_mut()
            .and_then(|catalog| catalog.want(name))
        {
            self.clientinfo_watch.hilt_loads.request(model);
        }
    }

    /// Once a frame: take the hilt being loaded one step further, or start the next one.
    /// Nothing to load costs two branches.
    pub(crate) fn poll_hilt_load(&mut self) {
        let Some((model, stage)) = self.clientinfo_watch.hilt_loads.current.take() else {
            if let Some(model) = self.clientinfo_watch.hilt_loads.waiting.pop_front() {
                self.start_hilt_load(model);
            }
            return;
        };
        let next = match stage {
            Stage::Reading(receiver) => match receiver.try_recv() {
                Ok(Ok(read)) => Some(Stage::Uploading(read)),
                Err(TryRecvError::Empty) => Some(Stage::Reading(receiver)),
                Ok(Err(error)) => {
                    self.hilt_load_failed(&model, &error);
                    None
                }
                Err(TryRecvError::Disconnected) => {
                    self.hilt_load_failed(&model, "hilt loader stopped");
                    None
                }
            },
            Stage::Uploading(mut read) => {
                if self.world_materials.upload_next_texture(
                    &self.device,
                    &self.queue,
                    &mut read.textures,
                ) {
                    Some(Stage::Uploading(read))
                } else {
                    self.install_hilt(&model, *read)
                }
            }
            Stage::Compiling(hilt, receiver) => match receiver.try_recv() {
                Err(TryRecvError::Empty) => Some(Stage::Compiling(hilt, receiver)),
                compiled => {
                    // A compiler that stopped leaves the pipelines to the first draw.
                    if let Ok(compiled) = compiled {
                        self.world_materials.install_pipelines(compiled);
                    }
                    self.place_hilt(&model, *hilt);
                    None
                }
            },
        };
        self.clientinfo_watch.hilt_loads.current = next.map(|stage| (model, stage));
    }

    fn start_hilt_load(&mut self, model: String) {
        let Some(sources) = self.player_load_sources() else {
            self.hilt_load_failed(&model, "no VFS");
            return;
        };
        let (sender, receiver) = mpsc::sync_channel(1);
        let requested = model.clone();
        let spawned = std::thread::Builder::new()
            .name("sjk-hilt-load".into())
            .spawn(move || {
                // Dropping the owning world discards the result.
                let _ = sender.send(read(&requested, sources));
            });
        match spawned {
            Ok(_) => {
                self.clientinfo_watch.hilt_loads.current = Some((model, Stage::Reading(receiver)));
            }
            Err(error) => self.hilt_load_failed(&model, &error.to_string()),
        }
    }

    /// Put a hilt whose textures are all up on the sabers that use it: now, or from the
    /// returned stage once the pipelines it brought are compiled.
    fn install_hilt(&mut self, model: &str, read: Read) -> Option<Stage> {
        let (hilt, jobs) = match self.upload_hilt(read) {
            Ok(uploaded) => uploaded,
            Err(error) => {
                self.hilt_load_failed(model, &error.to_string());
                return None;
            }
        };
        if jobs.is_empty() {
            self.place_hilt(model, hilt);
            return None;
        }
        let (sender, receiver) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("sjk-model-pipelines".into())
            .spawn(move || {
                let _ = sender.send(jobs.compile());
            });
        if spawned.is_err() {
            // The pipelines compile on the hilt's first draw instead.
            self.place_hilt(model, hilt);
            return None;
        }
        Some(Stage::Compiling(Box::new(hilt), receiver))
    }

    /// Upload a hilt's materials and geometry, leaving its new pipelines to the jobs.
    fn upload_hilt(&mut self, read: Read) -> Result<(Hilt, PipelineJobs), Box<dyn Error>> {
        let vfs = self.vfs.clone().ok_or("no VFS")?;
        // `read.textures` holds the decoded images until this returns.
        let scene = &read.scene;
        let (base, jobs) = self.world_materials.append_entity_materials_deferred(
            &self.device,
            &self.queue,
            &vfs,
            &self.shaders,
            &scene.materials,
        )?;
        let placement =
            self.geometry
                .append(&self.device, &self.queue, &scene.vertices, &scene.indices)?;
        self.world_materials.bind_geometry(&self.geometry);
        let mut hilt = read.hilt;
        relocate(&mut hilt.mesh.draws, &mut [], placement, base);
        if let Some((steel, _)) = &mut hilt.steel {
            relocate(&mut steel.draws, &mut [], placement, base);
        }
        Ok((hilt, jobs))
    }

    /// Draw the sabers that use the hilt model `model` with it, now uploaded.
    fn place_hilt(&mut self, model: &str, hilt: Hilt) {
        let Some(catalog) = &mut self.saber_hilts else {
            return;
        };
        catalog.loaded(model, hilt.place(&mut self.object_meshes));
        self.object_groups
            .resize_with(self.object_meshes.len(), crate::saber_hilts::instance_group);
        log::progress(format_args!("loaded saber hilt {model} mid-match"));
    }

    fn hilt_load_failed(&mut self, model: &str, error: &str) {
        log::progress(format_args!("saber hilt {model}: {error}"));
        if let Some(catalog) = &mut self.saber_hilts {
            catalog.load_failed(model);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hilt_on_its_way_is_not_asked_for_twice() {
        let mut loads = Loads::default();
        loads.request("a.glm".to_owned());
        loads.request("b.glm".to_owned());
        loads.request("a.glm".to_owned());
        assert_eq!(loads.waiting, ["a.glm", "b.glm"]);
        let model = loads.waiting.pop_front().unwrap();
        let (_sender, receiver) = mpsc::channel();
        loads.current = Some((model, Stage::Reading(receiver)));
        loads.request("a.glm".to_owned());
        assert_eq!(loads.waiting, ["b.glm"]);
    }
}
