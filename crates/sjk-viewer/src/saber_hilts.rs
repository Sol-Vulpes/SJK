//! Load-time saber hilt meshes and their numbered blade sockets.

use crate::{Appearance, FlattenedScene, StaticModelMesh, append_static_glm_mesh};
use sjk_model::Glm;
use sjk_vfs::VirtualFileSystem;
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use crate::saber::{BladeSocket, blade_socket_from_bolt};

const DEFAULT_HILT_MODEL: &str = "models/weapons2/saber_1/saber_1.glm";
const DEFAULT_BLADE_LENGTH: f32 = 40.0;
const DEFAULT_BLADE_RADIUS: f32 = 3.0;

/// Saber carriers one hilt mesh is sized for: every client slot plus as many
/// saber NPCs (`LEGACY_MAX_CLIENTS` each way), not every entity number.
const HILT_ACTORS: usize = 2 * sjk_protocol::LEGACY_MAX_CLIENTS;

/// Two hilts per saber carrier, reserved at load rather than on a frame (about
/// 16 KB per hilt mesh). Held and thrown hilts may still grow it; only stowed
/// hilts past this many are skipped rather than growing it in the frame loop.
pub(crate) fn instance_group() -> Vec<crate::actor_instance::ActorInstance> {
    Vec::with_capacity(2 * HILT_ACTORS)
}

/// One numbered blade socket and its `.sab` presentation parameters.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HiltBlade {
    pub(crate) socket: BladeSocket,
    pub(crate) length: f32,
    pub(crate) radius: f32,
    pub(crate) trail_style: u8,
}

/// Loaded hilt mesh and all valid `*blade1` through `*blade8` sockets.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hilt {
    pub(crate) mesh_index: usize,
    blades: [Option<HiltBlade>; 8],
    pub(crate) num_blades: u8,
    pub(crate) is_staff: bool,
    /// Suppress scene lights for this hilt without suppressing its visible blade.
    pub(crate) no_dlight: bool,
    /// Authored contact-effect suppression.
    pub(crate) no_wall_marks: bool,
    /// The `.sab` `saberColor` an NPC's blade wears without an override.
    pub(crate) default_color: sjk_client::LegacySaberColor,
    /// The steel blade of an SJK hilt that is a sword.
    pub(crate) steel: Option<Steel>,
}

/// A sword's steel blade ([`crate::hilt_glb`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Steel {
    /// Its object mesh.
    pub(crate) mesh_index: usize,
    /// How far it reaches from the blade's start as modelled.
    pub(crate) length: f32,
    /// The number of the skin it is for among the loaded ones, once that is loaded.
    pub(crate) skin: Option<crate::saber_skins::SkinIndex>,
}

/// Seconds after lighting before a sword's steel is whole: the skin draws the joining of its
/// shards until then (`an_whole` in `anduril.glsl`).
const STEEL_WHOLE: f32 = 1.6;

/// What a blade that wears its hilt's own steel is drawn with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SteelWorn {
    /// The blade's colour, its skin told what the hilt draws itself.
    pub(crate) color: crate::saber_rgb::BladeColor,
    /// Whether the steel is drawn as geometry now.
    pub(crate) whole: bool,
}

/// Whether a blade coloured `color` is the one the steel is for, and how it is then drawn:
/// `motion` is its motion ([`crate::saber_motion`]), `full` whether it is out to its end.
pub(crate) fn steel_worn(
    skin: Option<crate::saber_skins::SkinIndex>,
    color: crate::saber_rgb::BladeColor,
    motion: [f32; 4],
    full: bool,
) -> Option<SteelWorn> {
    use crate::blade_skin_file::extras::Section;
    let crate::saber_rgb::BladeColor::Skin(worn) = color else {
        return None;
    };
    if skin != Some(worn.index) {
        return None;
    }
    // The lane tells seconds since it was lit, or [`GOING_OUT`] and more as it goes in.
    let whole = full && (STEEL_WHOLE..crate::saber_motion::GOING_OUT).contains(&motion[2]);
    // Read by the signature as its parts 6 and 7 (`SIG_PART_BITS`): the hilt has its own
    // guard, and its own steel.
    let mut off = worn.off | Section::Blobs.bit();
    if whole {
        off |= Section::Front.bit();
    }
    Some(SteelWorn {
        color: crate::saber_rgb::BladeColor::Skin(crate::saber_skins::SkinColor { off, ..worn }),
        whole,
    })
}

/// Where a sword's steel stands, for a hilt drawn at `grip`, `rotation` and `scale`: on the
/// blade's start (`socket`, at the hilt's own size), `length` long as the saber's blade is.
pub(crate) fn steel_instance(
    steel_length: f32,
    socket: BladeSocket,
    length: f32,
    grip: glam::Vec3,
    rotation: glam::Quat,
    scale: [f32; 3],
) -> crate::actor_instance::ActorInstance {
    let along = length / steel_length.max(1.0);
    let root = socket.origin[2];
    let up = glam::Vec3::Z * (root * scale[2] - root * along);
    crate::actor_instance::ActorInstance::new(
        (grip + rotation * up).to_array(),
        rotation.to_array(),
        [scale[0], scale[1], along],
    )
}

/// A direction across the blade that turns with a sword's hilt, its faces' own
/// ([`crate::saber::Instance::with_frame`]), so the skin's light lies on the steel.
pub(crate) fn steel_frame(rotation: glam::Quat) -> [f32; 3] {
    (rotation * crate::hilt_glb::FACES).to_array()
}

impl Hilt {
    pub(crate) fn blade(self, index: usize) -> Option<HiltBlade> {
        (index < usize::from(self.num_blades))
            .then(|| self.blades[index])
            .flatten()
    }

    /// Whether blade `index` is this hilt's other half ([`other_half`]).
    pub(crate) fn is_other_half(self, index: usize) -> bool {
        other_half(&self.blades, self.num_blades, index)
    }

    /// Whether this hilt has another half ([`has_other_half`]): a staff's second blade.
    pub(crate) fn has_other_half(self) -> bool {
        has_other_half(&self.blades, self.num_blades)
    }
}

/// Whether blade `index` of the first `used` of `blades` is a staff's other half: it points
/// away from the first blade (more than 120 degrees from it), as a staff's second blade
/// does. A crossguard's side blades stand across the first and belong to its half, so a
/// one-handed saber with three blades is no staff (review of 22/10/2026: counting blades
/// took it for one).
pub(crate) fn other_half(blades: &[Option<HiltBlade>; 8], used: u8, index: usize) -> bool {
    let used = usize::from(used).min(blades.len());
    let Some(first) = blades[..used].iter().flatten().next() else {
        return false;
    };
    let Some(blade) = blades[..used].get(index).copied().flatten() else {
        return false;
    };
    let along =
        |blade: &HiltBlade| glam::Vec3::from_array(blade.socket.direction).normalize_or_zero();
    along(first).dot(along(&blade)) < -0.5
}

/// Whether any of the first `used` of `blades` is a staff's other half ([`other_half`]).
pub(crate) fn has_other_half(blades: &[Option<HiltBlade>; 8], used: u8) -> bool {
    (0..usize::from(used)).any(|index| other_half(blades, used, index))
}

/// Hilts required by current clientinfo, with `single_1` as a safe fallback.
pub(crate) struct HiltCatalog {
    hilts: BTreeMap<String, Hilt>,
    fallback: Hilt,
    /// The fallback model's blade sockets, for a saber whose own model is on its way.
    fallback_sockets: [Option<BladeSocket>; 8],
    definitions: BTreeMap<String, crate::saber_defs::Definition>,
    /// Hilt models already in the object buffers, by model path.
    model_cache: BTreeMap<String, CachedModel>,
    /// Names whose load failed; not retried.
    failed: BTreeSet<String>,
    /// Sabers with an SJK hilt over them whose model is on its way: their own hilt answers
    /// for them meanwhile.
    dressing: BTreeSet<String>,
    /// The numbers of the blade skins the SJK hilts' steel is for, by skin id.
    steel_skins: BTreeMap<&'static str, crate::saber_skins::SkinIndex>,
}

impl HiltCatalog {
    /// Recognize shared hilt meshes by catalog ownership, never by asset path.
    pub(crate) fn uses_mesh(&self, index: usize) -> bool {
        self.model_cache
            .values()
            .any(|model| model.mesh == index || model.steel.is_some_and(|(mesh, _)| mesh == index))
    }
    /// Animation-event overrides from the same catalog as the visible hilt.
    pub(crate) fn animation_sound(&self, name: &str, path: &str, variant: usize) -> Option<&str> {
        let definition = self.definition(name)?;
        if path.starts_with("sound/weapons/saber/saberspin") {
            definition.sound_spin.as_deref()
        } else if path.starts_with("sound/weapons/saber/saberhup")
            && definition.sound_swing[0].is_some()
        {
            definition.sound_swing[variant % 3].as_deref()
        } else {
            None
        }
    }

    pub(crate) fn get(&self, name: &str) -> Hilt {
        self.hilts
            .get(name)
            .or_else(|| self.hilts.get(crate::sjk_hilts::split(name)?.0))
            .copied()
            .unwrap_or(self.fallback)
    }

    /// The definition of the saber `name`, whatever is worn over it.
    fn definition(&self, name: &str) -> Option<&crate::saber_defs::Definition> {
        self.definitions
            .get(name)
            .or_else(|| self.definitions.get(crate::sjk_hilts::saber(name)))
    }

    /// Whether an SJK hilt can go over the saber `name`: any with one blade. A saber this
    /// installation does not have is drawn as the fallback, which has one.
    pub(crate) fn takes_hilt(&self, name: &str) -> bool {
        let definition = self
            .definitions
            .get(name)
            .or_else(|| self.definitions.get(&name.to_ascii_lowercase()));
        definition.is_none_or(|definition| definition.num_blades == 1 && !definition.is_staff)
    }

    /// The loaded blade skins changed: `number` gives a skin's number among them.
    pub(crate) fn follow_skins(
        &mut self,
        number: impl Fn(&str) -> Option<crate::saber_skins::SkinIndex>,
    ) {
        self.steel_skins = crate::sjk_hilts::CATALOGUE
            .iter()
            .filter_map(|hilt| Some((hilt.steel_skin?, number(hilt.steel_skin?)?)))
            .collect();
        for (name, hilt) in &mut self.hilts {
            if let Some(steel) = &mut hilt.steel {
                steel.skin = steel_skin(&self.steel_skins, name);
            }
        }
    }

    /// [`Self::get`] for a name as the server wrote it (an NPC's `npcSaber1`
    /// keeps its `.sab` case), lower-cased on the stack without allocating.
    pub(crate) fn get_any_case(&self, name: &str) -> Hilt {
        let mut buffer = [0u8; 64];
        if !name.bytes().any(|byte| byte.is_ascii_uppercase()) || name.len() > buffer.len() {
            return self.get(name);
        }
        let lower = &mut buffer[..name.len()];
        lower.copy_from_slice(name.as_bytes());
        lower.make_ascii_lowercase();
        std::str::from_utf8(lower).map_or(self.fallback, |lower| self.get(lower))
    }

    /// Whether `name` is loaded, unknown to the `.sab` files, or failed —
    /// in every case [`Self::get`] has an answer without loading anything.
    /// Whether the saber `name` is a staff (or any one hilt with more blades), as its
    /// definition says; an unknown saber is not.
    pub(crate) fn is_staff(&self, name: &str) -> bool {
        self.definition(name)
            .or_else(|| self.definitions.get(&name.to_ascii_lowercase()))
            .is_some_and(|definition| definition.is_staff)
    }

    pub(crate) fn is_resolved(&self, name: &str) -> bool {
        name.eq_ignore_ascii_case("none")
            || self.hilts.contains_key(name)
            || self.failed.contains(name)
            || self.dressing.contains(name)
            || !self.definitions.contains_key(name)
    }

    /// The model to read before `name` (a `.sab` saber a player picked up mid-match) can
    /// be drawn as itself, if any. From here until [`Self::loaded`] or
    /// [`Self::load_failed`], [`Self::get`] answers with the saber's own blades and traits
    /// on the fallback hilt's mesh: a staff is carried as a staff meanwhile. `None` when
    /// [`Self::get`] already has its lasting answer, a model another saber brought in
    /// included.
    ///
    /// A saber with an SJK hilt over it ([`crate::sjk_hilts::over`]) is its own definition
    /// with the hilt's model; [`Self::get`] answers with the saber's own hilt until that is
    /// in, so ask for the saber itself too.
    pub(crate) fn want(&mut self, name: &str) -> Option<String> {
        let worn = crate::sjk_hilts::split(name);
        if let Some((saber, hilt)) = worn
            && !self.definitions.contains_key(name)
        {
            let own = self
                .definitions
                .get(saber)
                .cloned()
                .unwrap_or_else(default_definition);
            let dressed = crate::saber_defs::Definition {
                model: hilt.model.to_owned(),
                ..own
            };
            self.definitions.insert(name.to_owned(), dressed);
        }
        if self.is_resolved(name) {
            return None;
        }
        let definition = self.definitions.get(name)?;
        if let Some(model) = self.model_cache.get(&definition.model) {
            let hilt = defined_hilt(definition, model, steel_skin(&self.steel_skins, name));
            self.hilts.insert(name.to_owned(), hilt);
            return None;
        }
        let model = definition.model.clone();
        if worn.is_some() {
            self.dressing.insert(name.to_owned());
            return Some(model);
        }
        let stand_in = CachedModel {
            mesh: self.fallback.mesh_index,
            steel: None,
            sockets: self.fallback_sockets,
        };
        let hilt = defined_hilt(definition, &stand_in, None);
        self.hilts.insert(name.to_owned(), hilt);
        Some(model)
    }

    /// Take the sabers waiting for hilt model `model` out of [`Self::dressing`].
    fn dressed_with(&mut self, model: &str) -> Vec<String> {
        let mut taken = Vec::new();
        self.dressing.retain(|name| {
            let definition = self.definitions.get(name);
            let waits = definition.is_some_and(|definition| definition.model == model);
            if waits {
                taken.push(name.clone());
            }
            !waits
        });
        taken
    }

    /// The hilt model `model` is drawable as object mesh `mesh`: every wanted saber that
    /// uses it is drawn with it.
    pub(crate) fn loaded(&mut self, model: &str, cached: CachedModel) {
        for name in self.dressed_with(model) {
            self.hilts.insert(name, self.fallback);
        }
        for (name, hilt) in &mut self.hilts {
            if let Some(definition) = self.definitions.get(name)
                && definition.model == model
            {
                *hilt = defined_hilt(definition, &cached, steel_skin(&self.steel_skins, name));
            }
        }
        self.model_cache.insert(model.to_owned(), cached);
    }

    /// The hilt model `model` cannot be loaded: the sabers using it are drawn as the
    /// fallback hilt, and not asked for again.
    pub(crate) fn load_failed(&mut self, model: &str) {
        let dressed = self.dressed_with(model);
        let definitions = &self.definitions;
        let failed = &mut self.failed;
        failed.extend(dressed);
        self.hilts.retain(|name, _| {
            let lost = definitions
                .get(name)
                .is_some_and(|definition| definition.model == model);
            if lost {
                failed.insert(name.clone());
            }
            !lost
        });
    }
}

/// Append all client-advertised saber models to the shared object buffers.
pub(crate) fn load_hilts<'a>(
    vfs: &VirtualFileSystem,
    names: impl Iterator<Item = &'a str>,
    scene: &mut FlattenedScene,
    object_meshes: &mut Vec<StaticModelMesh>,
) -> Result<HiltCatalog, Box<dyn Error>> {
    let definitions = crate::saber_defs::load(vfs)?;
    let default = definitions
        .get("single_1")
        .cloned()
        .unwrap_or_else(default_definition);
    let mut required = names
        .filter(|name| !name.eq_ignore_ascii_case("none"))
        .map(str::to_ascii_lowercase)
        .collect::<BTreeSet<_>>();
    required.insert("single_1".to_owned());
    let mut model_cache = BTreeMap::new();
    let fallback = append_hilt(vfs, &default, scene, object_meshes, &mut model_cache)?;
    let fallback_sockets = model_cache
        .get(&default.model)
        .map_or([None; 8], |model| model.sockets);
    let mut hilts = BTreeMap::new();
    hilts.insert("single_1".to_owned(), fallback);
    for name in required {
        let Some(definition) = definitions.get(&name) else {
            continue;
        };
        match append_hilt(vfs, definition, scene, object_meshes, &mut model_cache) {
            Ok(hilt) => {
                hilts.insert(name, hilt);
            }
            Err(error) => eprintln!("could not load saber definition {name}: {error}"),
        }
    }
    Ok(HiltCatalog {
        hilts,
        fallback,
        fallback_sockets,
        definitions,
        model_cache,
        failed: BTreeSet::new(),
        dressing: BTreeSet::new(),
        steel_skins: BTreeMap::new(),
    })
}

fn default_definition() -> crate::saber_defs::Definition {
    crate::saber_defs::Definition {
        sound_on: None,
        sound_off: None,
        name: "single_1".to_owned(),
        sound_spin: None,
        sound_swing: [None, None, None],
        model: DEFAULT_HILT_MODEL.to_owned(),
        num_blades: 1,
        is_staff: false,
        blade_lengths: [DEFAULT_BLADE_LENGTH; 8],
        blade_radii: [DEFAULT_BLADE_RADIUS; 8],
        blade_style2_start: 0,
        trail_style: 0,
        trail_style2: 0,
        no_dlight: false,
        no_wall_marks: false,
        default_color: sjk_client::LegacySaberColor::Fixed(sjk_client::SaberColor::Red),
    }
}

/// A hilt model in the object buffers.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CachedModel {
    pub(crate) mesh: usize,
    /// Its steel blade's mesh and that blade's length ([`Steel`]).
    pub(crate) steel: Option<(usize, f32)>,
    pub(crate) sockets: [Option<BladeSocket>; 8],
}

/// The number of the skin the steel of the hilt worn in `name` is for.
fn steel_skin(
    skins: &BTreeMap<&'static str, crate::saber_skins::SkinIndex>,
    name: &str,
) -> Option<crate::saber_skins::SkinIndex> {
    skins
        .get(crate::sjk_hilts::split(name)?.1.steel_skin?)
        .copied()
}

fn append_hilt(
    vfs: &VirtualFileSystem,
    definition: &crate::saber_defs::Definition,
    scene: &mut FlattenedScene,
    object_meshes: &mut Vec<StaticModelMesh>,
    model_cache: &mut BTreeMap<String, CachedModel>,
) -> Result<Hilt, Box<dyn Error>> {
    let cached = if let Some(cached) = model_cache.get(&definition.model) {
        *cached
    } else {
        let cached = read_hilt_model(vfs, &definition.model, scene)?.place(object_meshes);
        model_cache.insert(definition.model.clone(), cached);
        cached
    };
    Ok(defined_hilt(definition, &cached, None))
}

/// `definition`'s hilt drawn as `model`, its steel (if any) for the skin numbered `skin`.
fn defined_hilt(
    definition: &crate::saber_defs::Definition,
    model: &CachedModel,
    skin: Option<crate::saber_skins::SkinIndex>,
) -> Hilt {
    Hilt {
        mesh_index: model.mesh,
        steel: model.steel.map(|(mesh_index, length)| Steel {
            mesh_index,
            length,
            skin,
        }),
        blades: hilt_blades(definition, &model.sockets),
        num_blades: definition.num_blades,
        is_staff: definition.is_staff,
        no_dlight: definition.no_dlight,
        no_wall_marks: definition.no_wall_marks,
        default_color: definition.default_color,
    }
}

/// Pair every socket the model has with the `.sab` blade parameters.
pub(crate) fn hilt_blades(
    definition: &crate::saber_defs::Definition,
    sockets: &[Option<BladeSocket>; 8],
) -> [Option<HiltBlade>; 8] {
    std::array::from_fn(|index| {
        let socket = sockets[index]?;
        let secondary = definition.blade_style2_start > 0
            && index >= usize::from(definition.blade_style2_start);
        Some(HiltBlade {
            socket,
            length: definition.blade_lengths[index],
            radius: definition.blade_radii[index],
            trail_style: if secondary {
                definition.trail_style2
            } else {
                definition.trail_style
            },
        })
    })
}

/// Read the `*blade1`..`*blade8` sockets of a hilt model in its bind pose.
/// `CG_InitG2SaberData` adds the numbered tags in order and only blade 1
/// falls back to `*flash` (`codemp/cgame/cg_players.c:1212-1237`).
pub(crate) fn hilt_sockets(model: &Glm) -> Result<[Option<BladeSocket>; 8], Box<dyn Error>> {
    let identity = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ];
    let pose = vec![identity; model.bone_count];
    let sockets = std::array::from_fn(|index| {
        let name = format!("*blade{}", index + 1);
        model
            .surface_bolt_matrix(&name, 0, &pose)
            .ok()
            .flatten()
            .or_else(|| {
                (index == 0)
                    .then(|| model.surface_bolt_matrix("*flash", 0, &pose).ok().flatten())
                    .flatten()
            })
            .and_then(blade_socket_from_bolt)
    });
    if sockets[0].is_none() {
        return Err("saber hilt has neither *blade1 nor *flash".into());
    }
    Ok(sockets)
}

/// A hilt model as read: its mesh, its steel blade's with that blade's length, and its
/// blade sockets.
pub(crate) struct HiltModel {
    pub(crate) mesh: StaticModelMesh,
    pub(crate) steel: Option<(StaticModelMesh, f32)>,
    pub(crate) sockets: [Option<BladeSocket>; 8],
}

impl HiltModel {
    /// Put its meshes after the object meshes there are.
    pub(crate) fn place(self, meshes: &mut Vec<StaticModelMesh>) -> CachedModel {
        let mesh = meshes.len();
        meshes.push(self.mesh);
        let steel = self.steel.map(|(steel, length)| {
            meshes.push(steel);
            (meshes.len() - 1, length)
        });
        CachedModel {
            mesh,
            steel,
            sockets: self.sockets,
        }
    }
}

/// Read the hilt model `path` (a GLM, or an SJK hilt's glTF) into `scene`. Any thread.
pub(crate) fn read_hilt_model(
    vfs: &VirtualFileSystem,
    path: &str,
    scene: &mut FlattenedScene,
) -> Result<HiltModel, Box<dyn Error>> {
    let asset = vfs
        .read(path)?
        .ok_or_else(|| format!("hilt model {path} is missing"))?;
    let mesh = |draws, variant: &str| StaticModelMesh {
        appearance: Appearance {
            model: path.to_owned(),
            variant: variant.to_owned(),
        },
        draws,
        center: [0.0; 3],
        flash_bolt: None,
        turning_bone: None,
        eweb_part: None,
    };
    if crate::hilt_glb::is(path) {
        let read = crate::hilt_glb::read(&asset.bytes, scene)?;
        return Ok(HiltModel {
            mesh: mesh(read.hilt, ""),
            steel: (!read.steel.is_empty()).then(|| (mesh(read.steel, "steel"), read.steel_length)),
            sockets: read.sockets,
        });
    }
    let model = Glm::parse(&asset.bytes)?;
    let sockets = hilt_sockets(&model)?;
    Ok(HiltModel {
        mesh: mesh(append_static_glm_mesh(scene, &model)?, ""),
        steel: None,
        sockets,
    })
}

#[cfg(test)]
mod capacity_tests {
    use super::*;

    #[test]
    fn dual_holstered_hilts_fit_every_carrier_without_growing_the_group() {
        let mut group = instance_group();
        let storage = group.as_ptr();
        for _ in 0..HILT_ACTORS {
            for _ in 0..2 {
                assert!(group.len() < group.capacity());
                group.push(crate::actor_instance::ActorInstance::new(
                    [0.; 3],
                    [0., 0., 0., 1.],
                    [1.; 3],
                ));
            }
        }
        assert_eq!(group.as_ptr(), storage);
    }
}

#[cfg(test)]
mod lookup_tests {
    use super::*;

    fn pointing(direction: [f32; 3]) -> Option<HiltBlade> {
        Some(HiltBlade {
            socket: BladeSocket {
                origin: [0.0; 3],
                direction,
            },
            length: 40.0,
            radius: 3.0,
            trail_style: 0,
        })
    }

    #[test]
    fn a_staff_has_another_half_and_a_crossguard_has_none() {
        let mut staff = [None; 8];
        staff[0] = pointing([0.0, 0.0, 1.0]);
        staff[1] = pointing([0.0, 0.0, -1.0]);
        assert!(!other_half(&staff, 2, 0));
        assert!(other_half(&staff, 2, 1));
        assert!(has_other_half(&staff, 2));
        // A main blade and two short ones across it at the guard.
        let mut crossguard = [None; 8];
        crossguard[0] = pointing([0.0, 0.0, 1.0]);
        crossguard[1] = pointing([1.0, 0.0, 0.0]);
        crossguard[2] = pointing([-1.0, 0.0, 0.1]);
        assert!(!has_other_half(&crossguard, 3));
        // One blade, or a blade past the ones in use.
        assert!(!has_other_half(&staff, 1));
        assert!(!other_half(&staff, 1, 1));
        // The hilt says so too, for the player card.
        let held = |blades, num_blades| Hilt {
            blades,
            num_blades,
            ..hilt(0, sjk_client::LegacySaberColor::Random)
        };
        assert!(held(staff, 2).has_other_half());
        assert!(!held(crossguard, 3).has_other_half());
    }

    fn hilt(mesh_index: usize, default_color: sjk_client::LegacySaberColor) -> Hilt {
        Hilt {
            mesh_index,
            blades: [None; 8],
            num_blades: 1,
            is_staff: false,
            no_dlight: false,
            no_wall_marks: false,
            default_color,
            steel: None,
        }
    }

    #[test]
    fn an_npc_saber_name_finds_its_hilt_in_any_case() {
        let fallback = hilt(
            0,
            sjk_client::LegacySaberColor::Fixed(sjk_client::SaberColor::Red),
        );
        let desann = hilt(
            7,
            sjk_client::LegacySaberColor::Fixed(sjk_client::SaberColor::Purple),
        );
        let catalog = HiltCatalog {
            hilts: BTreeMap::from([("desann".to_owned(), desann)]),
            fallback,
            fallback_sockets: [None; 8],
            definitions: BTreeMap::new(),
            model_cache: BTreeMap::new(),
            failed: BTreeSet::new(),
            dressing: BTreeSet::new(),
            steel_skins: BTreeMap::new(),
        };
        for name in ["desann", "Desann", "DESANN"] {
            let found = catalog.get_any_case(name);
            assert_eq!(found.mesh_index, 7, "{name}");
            assert_eq!(found.default_color, desann.default_color);
        }
        assert_eq!(catalog.get_any_case("Kyle").mesh_index, 0);
        assert_eq!(catalog.get_any_case(&"X".repeat(80)).mesh_index, 0);
    }
    #[test]
    fn a_saber_wears_the_fallback_hilt_with_its_own_blades_until_its_model_is_in() {
        let socket = |height| {
            Some(BladeSocket {
                origin: [0.0, 0.0, height],
                direction: [0.0, 0.0, 1.0],
            })
        };
        let staff = |name: &str, model: &str| crate::saber_defs::Definition {
            name: name.to_owned(),
            model: model.to_owned(),
            num_blades: 2,
            is_staff: true,
            blade_lengths: [32.0; 8],
            ..default_definition()
        };
        let mut sockets = [None; 8];
        sockets[0] = socket(1.0);
        let mut catalog = HiltCatalog {
            hilts: BTreeMap::new(),
            fallback: hilt(0, sjk_client::LegacySaberColor::Random),
            fallback_sockets: sockets,
            definitions: ["a", "b", "c"]
                .map(|name| {
                    let model = if name == "c" { "lost.glm" } else { "staff.glm" };
                    (name.to_owned(), staff(name, model))
                })
                .into(),
            model_cache: BTreeMap::new(),
            failed: BTreeSet::new(),
            dressing: BTreeSet::new(),
            steel_skins: BTreeMap::new(),
        };
        assert_eq!(catalog.want("unknown"), None);
        assert_eq!(catalog.want("a").as_deref(), Some("staff.glm"));
        assert_eq!(catalog.want("a"), None, "asked for once");
        let waiting = catalog.get("a");
        assert_eq!((waiting.mesh_index, waiting.is_staff), (0, true));
        assert_eq!(waiting.blade(0).unwrap().length, 32.0);

        sockets[0] = socket(9.0);
        sockets[1] = socket(-9.0);
        let model = CachedModel {
            mesh: 5,
            steel: None,
            sockets,
        };
        catalog.loaded("staff.glm", model);
        let own = catalog.get("a");
        assert_eq!(own.mesh_index, 5);
        assert_eq!(own.blade(0).unwrap().socket.origin[2], 9.0);
        assert!(own.blade(1).is_some());
        // Another saber on the same model needs no load.
        assert_eq!(catalog.want("b"), None);
        assert_eq!(catalog.get("b").mesh_index, 5);

        // A model that cannot be read leaves the plain fallback, and is not retried.
        assert_eq!(catalog.want("c").as_deref(), Some("lost.glm"));
        catalog.load_failed("lost.glm");
        assert!(!catalog.get("c").is_staff);
        assert_eq!(catalog.want("c"), None);
        assert_eq!(catalog.get("a").mesh_index, 5);
    }

    /// An SJK hilt over a saber: the saber's own hilt until the model is in, then the hilt
    /// on that saber's blade, its steel for the skin it was made for; a staff takes none.
    #[test]
    fn an_sjk_hilt_goes_over_a_saber_once_its_model_is_in() {
        let mut sockets = [None; 8];
        sockets[0] = Some(BladeSocket {
            origin: [0.0, 0.0, 4.0],
            direction: [0.0, 0.0, 1.0],
        });
        let saber = |name: &str, num_blades| crate::saber_defs::Definition {
            name: name.to_owned(),
            model: format!("{name}.glm"),
            num_blades,
            is_staff: num_blades > 1,
            blade_lengths: [32.0; 8],
            ..default_definition()
        };
        let mut catalog = HiltCatalog {
            hilts: BTreeMap::from([(
                "own".to_owned(),
                hilt(3, sjk_client::LegacySaberColor::Random),
            )]),
            fallback: hilt(0, sjk_client::LegacySaberColor::Random),
            fallback_sockets: sockets,
            definitions: [("own", 1), ("staff", 2)]
                .map(|(name, blades)| (name.to_owned(), saber(name, blades)))
                .into(),
            model_cache: BTreeMap::new(),
            failed: BTreeSet::new(),
            dressing: BTreeSet::new(),
            steel_skins: BTreeMap::new(),
        };
        assert!(catalog.takes_hilt("own") && catalog.takes_hilt("Own"));
        assert!(!catalog.takes_hilt("staff"));
        assert!(catalog.takes_hilt("a_saber_not_installed"));
        let worn = crate::sjk_hilts::get("hilt_anduril").unwrap();
        let name = crate::sjk_hilts::over("own", worn);
        assert_eq!(catalog.want(&name).as_deref(), Some(worn.model));
        assert_eq!(catalog.want(&name), None, "asked for once");
        assert_eq!(catalog.get(&name).mesh_index, 3, "its own meanwhile");
        assert_eq!(catalog.get_any_case("Own+hilt_anduril").mesh_index, 3);

        catalog.follow_skins(|id| (id == "saber_anduril").then_some(9));
        let model = CachedModel {
            mesh: 5,
            steel: Some((6, 40.0)),
            sockets,
        };
        catalog.loaded(worn.model, model);
        let dressed = catalog.get(&name);
        assert_eq!(dressed.mesh_index, 5);
        assert_eq!(
            dressed.blade(0).unwrap().length,
            32.0,
            "the saber's own blade"
        );
        let steel = Steel {
            mesh_index: 6,
            length: 40.0,
            skin: Some(9),
        };
        assert_eq!(dressed.steel, Some(steel));
        assert!(catalog.uses_mesh(5) && catalog.uses_mesh(6) && !catalog.uses_mesh(7));
        assert_eq!(catalog.get("own").mesh_index, 3, "taken off");
        // The skins loaded again under other numbers.
        catalog.follow_skins(|_| Some(2));
        assert_eq!(catalog.get(&name).steel.unwrap().skin, Some(2));
        // Over a saber this installation lacks, it is there at once.
        let other = crate::sjk_hilts::over("a_saber_not_installed", worn);
        assert_eq!(catalog.want(&other), None);
        assert_eq!(catalog.get(&other).mesh_index, 5);
    }

    /// A hilt whose model cannot be read leaves the saber's own.
    #[test]
    fn an_sjk_hilt_that_fails_leaves_the_saber_its_own() {
        let mut catalog = HiltCatalog {
            hilts: BTreeMap::from([(
                "own".to_owned(),
                hilt(3, sjk_client::LegacySaberColor::Random),
            )]),
            fallback: hilt(0, sjk_client::LegacySaberColor::Random),
            fallback_sockets: [None; 8],
            definitions: BTreeMap::new(),
            model_cache: BTreeMap::new(),
            failed: BTreeSet::new(),
            dressing: BTreeSet::new(),
            steel_skins: BTreeMap::new(),
        };
        let worn = crate::sjk_hilts::get("hilt_anduril").unwrap();
        let name = crate::sjk_hilts::over("own", worn);
        let model = catalog.want(&name).unwrap();
        catalog.load_failed(&model);
        assert_eq!(catalog.want(&name), None, "not asked for again");
        assert_eq!(catalog.get(&name).mesh_index, 3);
    }

    /// The steel is drawn once the blade is all out and its shards have joined, and not as
    /// it goes in; only with the skin it is for.
    #[test]
    fn steel_shows_while_its_own_blade_is_whole() {
        use crate::blade_skin_file::extras::Section;
        use crate::saber_rgb::BladeColor;
        let lit = |seconds: f32| [0.0, 1_000.0, seconds, 1_000.0];
        let color = BladeColor::Skin(crate::saber_skins::tests::sample_color());
        let BladeColor::Skin(worn) = color else {
            unreachable!()
        };
        let mine = Some(worn.index);
        let off = |worn: SteelWorn| match worn.color {
            BladeColor::Skin(skin) => skin.off,
            _ => 0,
        };
        let joining = steel_worn(mine, color, lit(0.5), true).unwrap();
        assert!(!joining.whole);
        assert_eq!(off(joining) & Section::Front.bit(), 0);
        let whole = steel_worn(mine, color, lit(1.6), true).unwrap();
        assert!(whole.whole);
        assert_ne!(off(whole) & Section::Front.bit(), 0);
        assert!(
            steel_worn(mine, color, crate::saber_motion::STILL, true)
                .unwrap()
                .whole
        );
        assert!(!steel_worn(mine, color, lit(9.0), false).unwrap().whole);
        let going = lit(crate::saber_motion::GOING_OUT + 0.1);
        assert!(!steel_worn(mine, color, going, true).unwrap().whole);
        assert_eq!(
            steel_worn(Some(worn.index + 1), color, lit(9.0), true),
            None
        );
        assert_eq!(steel_worn(None, color, lit(9.0), true), None);
        let stock = BladeColor::Retail(crate::saber::Color::Blue);
        assert_eq!(steel_worn(mine, stock, lit(9.0), true), None);
    }
}
