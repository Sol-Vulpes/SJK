//! Rig models: a player model drawn from a glTF file with its own skeleton, posed
//! every frame from the stock `_humanoid` skeleton that still drives the player.
//!
//! A model folder holding [`MANIFEST`] is a rig model. The player keeps a stock
//! driver model (Kyle unless the manifest names another): its GLM and skeleton
//! carry the server's animations, bolts, saber traces and dismemberment exactly as
//! before, but are not drawn. The glTF mesh is drawn in their place, skinned with a
//! palette computed here from the driver's evaluated bone matrices: each mapped
//! joint takes its JKA bone's model-space rotation from the base pose, after its own
//! bind pose is turned onto the JKA bone's direction; unmapped joints (twist bones,
//! face, cloth) keep their bind pose under their parent. Which joint follows which
//! JKA bone is a bone map: a named preset from [`PRESETS`] plus `map` lines.
//!
//! Each frame the rig's lower ankle is planted where the driver's is (its height
//! above the sole kept), so a rig whose legs are longer or shorter for its pelvis
//! than the driver's neither sinks nor floats ([`Feet`]).
//!
//! Joints under a manifest's `dynamic` joint (a tail, a cape) move on their own,
//! springing after their animated place, wagging a little and kept out of the body's
//! trunk and legs ([`dynamics`]).
//!
//! The glTF's own animations become clips ([`clips`]) a rig plays on its skeleton
//! in place of the driver's pose, fading in and out (emotes). An emote made on
//! another rig model (its file's `rig`) is borrowed when the two skeletons share
//! joint names, as Unreal mannequin characters do ([`RigModel::borrowed`]). Stock
//! GLM models play those clips too, through the bone map in reverse ([`stock`]).
//!
//! See `docs/rig-models.md` for the file format.

pub(crate) use clips::{Clip, ClipPlay};
use clips::{Convert, Rest};
use glam::{Affine3A, Mat3, Mat3A, Vec3, Vec3A};
use sjk_model::gltf::{GltfModel, parse};
use sjk_model::{Gla, Glm};
use sjk_vfs::VirtualFileSystem;
use std::collections::HashMap;
use std::error::Error;
use std::sync::{Arc, LazyLock, Mutex};
pub(crate) use stock::{StockEmotes, StockScratch};

/// The file that makes a model folder a rig model.
pub(crate) const MANIFEST: &str = "sjk_rig.cfg";

/// The driver's ankle bones, whose lower one says where the ground is.
const ANKLES: [&str; 2] = ["ltalus", "rtalus"];

/// The driver model when the manifest does not name one.
const DEFAULT_DRIVER: &str = "models/players/kyle";

/// A surface's shader when its material has no base colour image.
const UNTEXTURED_SHADER: &str = "*white";

/// One bone-map line: the rig joint, the JKA bone it follows, and how its bind pose
/// is aligned onto the JKA base pose.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MapEntry {
    pub(crate) joint: String,
    pub(crate) bone: String,
    pub(crate) align: Align,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Align {
    /// Keep the bind pose as it is (the head, the feet: no child to aim along).
    Rest,
    /// Turn the joint so its direction to `joint_end` matches the JKA bone's
    /// direction to `bone_end`.
    Toward { joint_end: String, bone_end: String },
    /// Use the alignment computed for another mapped joint (finger chains).
    As(String),
}

/// A named bone map and the function that builds it.
pub(crate) type Preset = (&'static str, fn() -> Vec<MapEntry>);

/// Built-in bone maps, by the skeleton naming they read. Supporting another naming
/// is a new entry here (or `map` lines in a model's manifest), never code elsewhere.
pub(crate) const PRESETS: &[Preset] = &[
    // Unreal Engine mannequin names (pelvis, spine_01..05, upperarm_l, thumb_01_l...),
    // the skeleton most game and community character rigs export. Checked on
    // 14/10/2026 with a 177-joint mannequin character in Blender against posed Kyle.
    ("mannequin", mannequin),
];

fn entry(joint: &str, bone: &str, align: Align) -> MapEntry {
    MapEntry {
        joint: joint.to_owned(),
        bone: bone.to_owned(),
        align,
    }
}

fn toward(joint_end: &str, bone_end: &str) -> Align {
    Align::Toward {
        joint_end: joint_end.to_owned(),
        bone_end: bone_end.to_owned(),
    }
}

/// The Unreal mannequin onto `_humanoid`. Five spine joints share JKA's three; JKA's
/// two-joint finger groups (thumb d1, index/middle d2, ring/pinky d4) drive all
/// three joints of each finger.
fn mannequin() -> Vec<MapEntry> {
    let mut map = vec![
        entry("pelvis", "pelvis", toward("spine_01", "lower_lumbar")),
        entry(
            "spine_01",
            "lower_lumbar",
            toward("spine_03", "upper_lumbar"),
        ),
        entry(
            "spine_02",
            "lower_lumbar",
            toward("spine_03", "upper_lumbar"),
        ),
        entry("spine_03", "upper_lumbar", toward("spine_04", "thoracic")),
        entry("spine_04", "thoracic", toward("neck_01", "cervical")),
        entry("spine_05", "thoracic", toward("neck_01", "cervical")),
        entry("neck_01", "cervical", toward("head", "cranium")),
        entry("neck_02", "cervical", toward("head", "cranium")),
        entry("head", "cranium", Align::Rest),
    ];
    for side in ["l", "r"] {
        let j = side;
        map.extend([
            entry(
                &format!("upperarm_{side}"),
                &format!("{j}humerus"),
                toward(&format!("lowerarm_{side}"), &format!("{j}radius")),
            ),
            entry(
                &format!("lowerarm_{side}"),
                &format!("{j}radius"),
                toward(&format!("hand_{side}"), &format!("{j}hand")),
            ),
            entry(
                &format!("hand_{side}"),
                &format!("{j}hand"),
                toward(&format!("middle_01_{side}"), &format!("{j}_d2_j1")),
            ),
            entry(
                &format!("thigh_{side}"),
                &format!("{j}femurYZ"),
                toward(&format!("calf_{side}"), &format!("{j}tibia")),
            ),
            entry(
                &format!("calf_{side}"),
                &format!("{j}tibia"),
                toward(&format!("foot_{side}"), &format!("{j}talus")),
            ),
            entry(&format!("foot_{side}"), &format!("{j}talus"), Align::Rest),
        ]);
        for (finger, group) in [
            ("thumb", "d1"),
            ("index", "d2"),
            ("middle", "d2"),
            ("ring", "d4"),
            ("pinky", "d4"),
        ] {
            let first = format!("{finger}_01_{side}");
            map.push(entry(
                &first,
                &format!("{j}_{group}_j1"),
                toward(&format!("{finger}_02_{side}"), &format!("{j}_{group}_j2")),
            ));
            for joint in ["02", "03"] {
                map.push(entry(
                    &format!("{finger}_{joint}_{side}"),
                    &format!("{j}_{group}_j2"),
                    Align::As(first.clone()),
                ));
            }
        }
    }
    map
}

/// The parsed manifest.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Manifest {
    /// The glTF file, relative to the model folder.
    pub(crate) model: Option<String>,
    /// The stock model whose GLM and skeleton drive the player.
    pub(crate) driver: String,
    pub(crate) preset: String,
    /// glTF metres to game units; `None` fits the pelvis to the driver's.
    pub(crate) scale: Option<f32>,
    /// Game units the whole rig is raised by (negative lowers it), on top of the
    /// feet planting: a hand tweak for a model whose soles are not its lowest point.
    pub(crate) lift: f32,
    pub(crate) map: Vec<MapEntry>,
    /// Joints whose chains below move on their own (`dynamic` lines), each with its
    /// chain's settings.
    pub(crate) dynamic: Vec<(String, dynamics::Settings)>,
    /// `layer` lines: the chain under the first joint stays outside that under the second,
    /// and with `within`, no more than that further out than at rest.
    pub(crate) layers: Vec<(String, String, Option<f32>)>,
    /// `cloth` lines: the chains under these joints, from one edge to the other, move as one
    /// sheet of cloth.
    pub(crate) cloths: Vec<(Vec<String>, dynamics::Fabric)>,
    /// The `eyes` line's joints, which turn towards the player's look target ([`eyes`]).
    pub(crate) eyes: Vec<String>,
    /// `roundlight` lines: a glTF material lit as if round ([`round_normals`]), and how
    /// much (0 to 1).
    pub(crate) rounds: Vec<(String, f32)>,
    /// `outline` lines: the toon outline of every surface or of one material ([`outline`]).
    pub(crate) outlines: Vec<outline::Outline>,
}

/// The driver's bones whose rig joints (from their bone map entry to the joint it
/// aims at) become the capsules dynamic chains are kept out of: the trunk and the
/// legs, which a tail or a cape hangs against. The head is [`HEAD_BONE`], the arms are
/// [`ARM_BONES`] and the hands [`HAND_BONES`].
const COLLISION_BONES: &[&str] = &[
    "pelvis",
    "lower_lumbar",
    "upper_lumbar",
    "thoracic",
    "lfemurYZ",
    "rfemurYZ",
    "ltibia",
    "rtibia",
];

/// The same for the arms, measured only for a rig with a chain that asks (`arms` on its
/// `dynamic` line): they move fast, and a cape rests on the shoulders.
const ARM_BONES: &[&str] = &["lhumerus", "rhumerus", "lradius", "rradius"];

/// The driver's bone whose rig joint's vertices become the head's capsule, measured only
/// for a rig with a chain that asks (`head` on its `dynamic` line): hair grows from it,
/// so it is no trunk capsule, and its joint aims at nothing (`dynamics::Capsule::head`).
const HEAD_BONE: &str = "cranium";

/// The same for the hands, measured only for a rig with a chain that asks (`hands` on its
/// `dynamic` line), each from its joint down to the fingertip it aims along and round the
/// vertices of its fingers too: hair a hand reaches into in a two-handed stance or an
/// emote.
const HAND_BONES: &[&str] = &["lhand", "rhand"];

/// The bit of the body part on driver bone `bone` (a [`COLLISION_BONES`], [`ARM_BONES`],
/// [`HEAD_BONE`] or [`HAND_BONES`] one) in a chain's `skip` mask, `None` for another bone.
fn part_bit(bone: &str) -> Option<u32> {
    COLLISION_BONES
        .iter()
        .chain(ARM_BONES)
        .chain([&HEAD_BONE])
        .chain(HAND_BONES)
        .position(|part| *part == bone)
        .map(|at| 1 << at)
}

/// A `dynamic` line's words after the joint: `[gravity] [gravity <n>] [wag <n>]
/// [stiffness <n>] [damping <n>] [limit <degrees>] [clearance <units>] [drag <n>] [arms]
/// [hands] [head] [breeze <units>] [shape] [thickness <units>] [skip <bone>...]
/// [keepside <bone>...] [drape] [taper <ratio>] [inertia <share>] [vary <share>] [float]
/// [noground] [nocollide]`, any order after the bare gravity.
fn dynamic_settings(words: &[&str]) -> Option<dynamics::Settings> {
    let mut settings = dynamics::Settings::default();
    let number = |word: &str| word.parse::<f32>().ok().filter(|n| n.is_finite());
    let mut words = words.iter().copied().peekable();
    if let Some(gravity) = words.peek().and_then(|word| number(word)) {
        settings.gravity = gravity;
        words.next();
    }
    while let Some(word) = words.next() {
        match word {
            "nocollide" => settings.collide = false,
            "gravity" => settings.gravity = number(words.next()?)?,
            "wag" => settings.wag = number(words.next()?)?,
            "stiffness" => settings.stiffness = number(words.next()?).filter(|n| *n > 0.0)?,
            "damping" => settings.damping = number(words.next()?).filter(|n| *n >= 0.0)?,
            "limit" => {
                settings.limit =
                    number(words.next()?).filter(|n| (0.0..=dynamics::NO_LIMIT).contains(n))?;
            }
            "clearance" => settings.clearance = number(words.next()?).filter(|n| *n >= 0.0)?,
            "drag" => settings.drag = number(words.next()?).filter(|n| *n >= 0.0)?,
            "arms" => settings.arms = true,
            "hands" => settings.hands = true,
            "head" => settings.head = true,
            "breeze" => settings.breeze = number(words.next()?).filter(|n| *n >= 0.0)?,
            "shape" => settings.shape = true,
            "thickness" => settings.thickness = number(words.next()?).filter(|n| *n >= 0.0)?,
            "noground" => settings.ground = false,
            "skip" => settings.skip |= parts(&mut words)?,
            "keepside" => settings.keep_side |= parts(&mut words)?,
            "drape" => settings.drape = true,
            "taper" => settings.taper = number(words.next()?).filter(|n| *n > 0.0)?,
            "inertia" => settings.inertia = number(words.next()?).filter(|n| *n >= 0.0)?,
            "vary" => {
                settings.vary = number(words.next()?).filter(|n| (0.0..=1.0).contains(n))?;
            }
            "float" => settings.float = true,
            _ => return None,
        }
    }
    Some(settings)
}

/// A `cloth` line's words: two joints or more, then `[gravity <n>] [drag <n>] [inertia
/// <share>] [damping <n>] [breeze <n>] [ripple <share>] [bend <n>] [hold <n>]` in any order.
fn cloth(words: &[&str]) -> Option<(Vec<String>, dynamics::Fabric)> {
    let mut fabric = dynamics::Fabric::default();
    let mut joints = Vec::new();
    let mut words = words.iter().copied();
    let mut set = false;
    while let Some(word) = words.next() {
        let value = match word {
            "gravity" => &mut fabric.gravity,
            "drag" => &mut fabric.drag,
            "inertia" => &mut fabric.inertia,
            "damping" => &mut fabric.damping,
            "breeze" => &mut fabric.breeze,
            "ripple" => &mut fabric.ripple,
            "bend" => &mut fabric.bend,
            "hold" => &mut fabric.hold,
            joint if !set => {
                joints.push(joint.to_owned());
                continue;
            }
            _ => return None,
        };
        set = true;
        *value = words
            .next()?
            .parse()
            .ok()
            .filter(|n: &f32| n.is_finite() && *n >= 0.0)?;
    }
    (joints.len() >= 2).then_some((joints, fabric))
}

/// One or more body parts' names from `words` ([`part_bit`]) as a mask, as far as they go:
/// `None` when the first is none.
fn parts<'a>(words: &mut std::iter::Peekable<impl Iterator<Item = &'a str>>) -> Option<u32> {
    let mut mask = part_bit(words.next()?)?;
    while let Some(bit) = words.peek().and_then(|word| part_bit(word)) {
        mask |= bit;
        words.next();
    }
    Some(mask)
}

/// What is wrong with `layer` lines (outer and inner joint), `anchors` being the joints
/// on `dynamic` lines: such a line loads, and does nothing or something odd, so a pack's
/// author needs telling.
fn layer_problems<'a>(
    layers: &[(usize, usize)],
    anchors: &[usize],
    name: impl Fn(usize) -> &'a str,
) -> Vec<String> {
    let mut problems = Vec::new();
    for &(outer, inner) in layers {
        let line = format!("layer {} over {}", name(outer), name(inner));
        if outer == inner {
            problems.push(format!("{line}: a chain cannot lie over itself"));
            continue;
        }
        for joint in [outer, inner] {
            if !anchors.contains(&joint) {
                problems.push(format!("{line}: {} has no dynamic line", name(joint)));
            }
        }
        // A way back from the inner joint to the outer one, over the other lines.
        let mut reached = vec![inner];
        let mut next = 0;
        while let Some(&from) = reached.get(next) {
            next += 1;
            for &(over, under) in layers {
                if over == from && over != under && !reached.contains(&under) {
                    reached.push(under);
                }
            }
        }
        if reached.contains(&outer) {
            problems.push(format!("{line}: the layer lines go round in a circle"));
        }
    }
    problems
}

impl Manifest {
    /// Read `text`: one `key value...` per line, `//` comments.
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let mut manifest = Self {
            model: None,
            driver: DEFAULT_DRIVER.to_owned(),
            preset: "mannequin".to_owned(),
            scale: None,
            lift: 0.0,
            map: Vec::new(),
            dynamic: Vec::new(),
            layers: Vec::new(),
            cloths: Vec::new(),
            eyes: Vec::new(),
            rounds: Vec::new(),
            outlines: Vec::new(),
        };
        for (number, line) in text.lines().enumerate() {
            let line = line.split("//").next().unwrap_or("").trim();
            let words: Vec<&str> = line.split_whitespace().collect();
            let bad = || format!("{MANIFEST} line {}: {line:?}", number + 1);
            match words.as_slice() {
                [] => {}
                ["model", file] => manifest.model = Some((*file).to_owned()),
                ["driver", directory] => {
                    manifest.driver = directory.trim_end_matches('/').to_owned()
                }
                ["preset", name] => manifest.preset = (*name).to_owned(),
                ["scale", "auto"] => manifest.scale = None,
                ["scale", value] => {
                    manifest.scale = Some(
                        value
                            .parse()
                            .ok()
                            .filter(|s: &f32| *s > 0.0)
                            .ok_or_else(bad)?,
                    )
                }
                ["lift", value] => {
                    manifest.lift = value
                        .parse()
                        .ok()
                        .filter(|lift: &f32| lift.is_finite())
                        .ok_or_else(bad)?
                }
                ["dynamic", joint, rest @ ..] => manifest
                    .dynamic
                    .push(((*joint).to_owned(), dynamic_settings(rest).ok_or_else(bad)?)),
                ["layer", outer, "over", inner] => {
                    manifest
                        .layers
                        .push(((*outer).to_owned(), (*inner).to_owned(), None))
                }
                ["layer", outer, "over", inner, "within", units] => {
                    let within = units
                        .parse::<f32>()
                        .ok()
                        .filter(|n| n.is_finite() && *n >= 0.0)
                        .ok_or_else(bad)?;
                    manifest
                        .layers
                        .push(((*outer).to_owned(), (*inner).to_owned(), Some(within)));
                }
                ["cloth", rest @ ..] => manifest.cloths.push(cloth(rest).ok_or_else(bad)?),
                ["roundlight", material] => {
                    manifest.rounds.push(((*material).to_owned(), ROUND_SHARE));
                }
                ["roundlight", material, share] => {
                    let share = share
                        .parse::<f32>()
                        .ok()
                        .filter(|share| (0.0..=1.0).contains(share))
                        .ok_or_else(bad)?;
                    manifest.rounds.push(((*material).to_owned(), share));
                }
                ["eyes", joints @ ..] if !joints.is_empty() => manifest
                    .eyes
                    .extend(joints.iter().map(|joint| (*joint).to_owned())),
                ["outline", rest @ ..] => manifest
                    .outlines
                    .push(outline::parse(rest).ok_or_else(bad)?),
                ["map", joint, bone] => manifest.map.push(entry(joint, bone, Align::Rest)),
                ["map", joint, bone, "as", other] => {
                    manifest
                        .map
                        .push(entry(joint, bone, Align::As((*other).to_owned())))
                }
                ["map", joint, bone, joint_end, bone_end] => {
                    manifest
                        .map
                        .push(entry(joint, bone, toward(joint_end, bone_end)))
                }
                _ => return Err(bad()),
            }
        }
        Ok(manifest)
    }

    /// The preset's entries with this manifest's `map` lines replacing or adding.
    fn bone_map(&self) -> Result<Vec<MapEntry>, String> {
        let preset = PRESETS
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(&self.preset))
            .ok_or_else(|| format!("{MANIFEST}: unknown preset {:?}", self.preset))?;
        let mut map = (preset.1)();
        for line in &self.map {
            match map.iter_mut().find(|e| e.joint == line.joint) {
                Some(existing) => *existing = line.clone(),
                None => map.push(line.clone()),
            }
        }
        Ok(map)
    }
}

/// The manifest of a rig model's variant (`/model <folder>/<variant>`), beside
/// [`MANIFEST`]: `sjk_rig_<variant>.cfg`. `default` (or an empty name) is
/// [`MANIFEST`] itself.
pub(crate) fn variant_manifest(variant: &str) -> Option<String> {
    let variant = variant.trim();
    (!variant.is_empty() && !variant.eq_ignore_ascii_case("default"))
        .then(|| format!("sjk_rig_{}.cfg", variant.to_ascii_lowercase()))
}

/// The manifest of the model in `directory` worn as `variant`, when it is a rig
/// model: the variant's own manifest ([`variant_manifest`]) when the folder has one,
/// else [`MANIFEST`] (a variant without its own looks like the default, as a stock
/// model's unknown skin does).
pub(crate) fn manifest(
    vfs: &VirtualFileSystem,
    directory: &str,
    variant: &str,
) -> Result<Option<Manifest>, Box<dyn Error>> {
    let own = match variant_manifest(variant) {
        Some(file) => vfs.read(&format!("{directory}/{file}"))?,
        None => None,
    };
    let asset = match own {
        Some(asset) => asset,
        None => match vfs.read(&format!("{directory}/{MANIFEST}"))? {
            Some(asset) => asset,
            None => return Ok(None),
        },
    };
    Ok(Some(Manifest::parse(&String::from_utf8_lossy(
        &asset.bytes,
    ))?))
}

/// One rig joint, in the driver's model space and units.
#[derive(Clone, Debug)]
pub(crate) struct Joint {
    /// The glTF node's name: borrowed clips find their joints by it.
    name: String,
    parent: Option<usize>,
    bind: Affine3A,
    inverse_bind: Affine3A,
    /// The bind pose relative to the parent's.
    local: Affine3A,
    /// The glTF node's rest transform relative to its parent node, for clips.
    rest: Rest,
    /// For a joint without a parent joint: what its parent nodes add (bind times the
    /// inverse of its rest), so a clip's root lands where the bind pose has it.
    above: Affine3A,
}

/// A joint that follows a driver bone.
#[derive(Clone, Copy, Debug)]
struct Driven {
    bone: usize,
    /// The alignment onto the JKA base pose, times the bind rotation.
    rotation: Mat3A,
    /// The pelvis also follows the bone's translation from its base pose.
    translate: Option<Vec3A>,
}

/// Where a driver bolt hanging on a bone lands on the rig: the joint mapped to that
/// bone (or to its nearest mapped ancestor) and how much longer the rig's limb is.
#[derive(Clone, Copy, Debug)]
struct Anchor {
    joint: usize,
    /// The mapped driver bone and its base position.
    bone: usize,
    base: Vec3A,
    /// The rig joint's length over the driver bone's, along their `Toward` pair.
    reach: f32,
}

/// Planting the rig's feet on the driver's: the driver's ankle bones and the rig's
/// ankle joints mapped to them, and how far above its sole each one's ankle stands.
#[derive(Clone, Debug)]
struct Feet {
    /// Driver ankle bones and their base positions.
    ankles: Vec<(usize, Vec3A)>,
    /// The rig's joints mapped to them.
    joints: Vec<usize>,
    /// The driver's lower ankle above its lowest point, in its base pose.
    driver_ankle: f32,
    /// The rig's lower ankle above its lowest point, in its bind pose.
    rig_ankle: f32,
    /// The rig's lowest point in its bind pose (where a clip's soles are).
    rig_sole: f32,
    /// The soles' lowest points, which plant the rig when both models have them
    /// ([`RigModel::with_soles`]); without, the ankles do.
    soles: Option<Soles>,
}

/// Each foot's lowest vertices, each carried rigidly by its strongest bone
/// (the driver's) or joint (the rig's), to plant the rig's lowest sole point on the
/// driver's every frame. Matching ankles instead lets a foot built otherwise float or
/// sink as it tips: a digitigrade foot turns about a heel standing high above the
/// ground, so solfox5 rose 1.5 units twice a step (05/11/2026).
#[derive(Clone, Debug, Default)]
struct Soles {
    /// Per foot (as [`ANKLES`]): driver bone and the point's base-pose place.
    driver: Vec<Vec<(usize, Vec3A)>>,
    /// Per foot: rig joint and the point's bind-pose place.
    rig: Vec<Vec<(usize, Vec3A)>>,
}

/// Each foot's vertices this far (in driver units) above its lowest one plant the rig
/// ([`Soles`]): the whole sole, heel to toes and claws, as a tipped foot stands on its
/// toes (its eight lowest alone, the flat of the pad, left a pointed paw a unit and a
/// half off the ground).
const SOLE_DEPTH: f32 = 1.5;

/// How fast the planted rise follows its target ([`RigModel::pose_after`]): the time of
/// an exponential ease, in seconds. A rig whose legs reach otherwise than the driver's
/// lands a step at another moment: solfox5's longer legs touched the ground 2.5 units
/// under the driver's foot at the end of a run's swing, so planting each frame exactly
/// jolted the body that much in a frame; eased, at most 0.85 (a foot a unit off the
/// ground for a moment instead), the walk's 0.4 (05/11/2026).
const PLANT_EASE: f32 = 0.05;

/// At most this many of each foot's lowest vertices plant the rig ([`Soles`]).
const SOLE_POINTS: usize = 64;

/// The least share of the joints a clip moves that a rig must have (by name) to
/// borrow it.
const BORROW_SHARE: f32 = 0.6;

/// Rig models loaded only to lend their clips, by folder; `None` for one that did not
/// load. Kept until `rig_reload` ([`forget_sources`]) reads the packs again.
static SOURCES: LazyLock<Mutex<HashMap<String, Option<Arc<RigModel>>>>> =
    LazyLock::new(Mutex::default);

/// Drop the clip lenders [`SOURCES`] keeps, so the next load reads them again.
pub(crate) fn forget_sources() {
    SOURCES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clear();
}

/// The rig model in `directory`, without its surfaces, fitted to `driver`.
fn source_rig(vfs: &VirtualFileSystem, directory: &str, driver: &Gla) -> Option<Arc<RigModel>> {
    let key = directory.to_ascii_lowercase();
    let mut sources = SOURCES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(known) = sources.get(&key) {
        return known.clone();
    }
    let load = || -> Result<RigModel, Box<dyn Error>> {
        let manifest = manifest(vfs, directory, "default")?.ok_or("not a rig model")?;
        let file = manifest
            .model
            .clone()
            .unwrap_or_else(|| "model.gltf".to_owned());
        let path = format!("{directory}/{file}");
        let base = path
            .rsplit_once('/')
            .map_or("", |(base, _)| base)
            .to_owned();
        let read = |path: &str| vfs.read(path).ok().flatten().map(|asset| asset.bytes);
        let bytes = read(&path).ok_or_else(|| format!("{path:?} was not found"))?;
        let model = parse(&bytes, |uri| read(&join(&base, uri)))?;
        // Its mesh is measured for the body fit of stock models, then dropped.
        let mut rig = RigModel::fit(model, &base, &manifest, driver)?;
        rig.body = Some(rig.measure_body(driver));
        rig.surfaces = Vec::new();
        Ok(rig)
    };
    let loaded = match load() {
        Ok(rig) => Some(Arc::new(rig)),
        Err(error) => {
            crate::log::progress(format_args!("rig model {directory}: {error}"));
            None
        }
    };
    sources.insert(key, loaded.clone());
    loaded
}

/// The lowest point of `mesh` in its base pose: its first LOD's drawn surfaces (no
/// bolt tags, hidden surfaces or caps), where the driver's soles are.
pub(crate) fn sole(mesh: &Glm) -> Option<f32> {
    let lowest = mesh
        .lods
        .first()?
        .surfaces
        .iter()
        .filter(|surface| {
            mesh.hierarchy
                .get(surface.hierarchy_index)
                .is_some_and(|h| {
                    h.flags & 0x3 == 0 && !h.name.starts_with('*') && !h.name.contains("_cap_")
                })
        })
        .flat_map(|surface| &surface.vertices)
        .map(|vertex| vertex.position[2])
        .fold(f32::MAX, f32::min);
    (lowest < f32::MAX).then_some(lowest)
}

/// One drawn surface, its vertices in the driver's model space.
#[derive(Clone, Debug)]
pub(crate) struct Surface {
    pub(crate) shader: String,
    /// Its glTF material's name, which `outline` and `roundlight` lines name.
    pub(crate) material: Option<String>,
    /// The normals as modelled, where a `roundlight` line turned them; else empty. An
    /// outline's shell is pushed out along these, or it would lean off the surface.
    pub(crate) modelled_normals: Vec<[f32; 3]>,
    /// For an outline's shell ([`outline`]), the outline's colour.
    pub(crate) outline: Option<[f32; 3]>,
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
}

impl Surface {
    /// Its vertices' colour: an outline shell's, white for the others.
    pub(crate) fn vertex_color(&self) -> [f32; 4] {
        self.outline
            .map_or([1.0; 4], |[red, green, blue]| [red, green, blue, 1.0])
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Vertex {
    pub(crate) position: [f32; 3],
    pub(crate) normal: [f32; 3],
    pub(crate) texture_coordinates: [f32; 2],
    pub(crate) joints: [u16; 4],
    pub(crate) weights: [f32; 4],
}

impl Vertex {
    /// Influences with weight, counted from the first (they are sorted strongest first).
    pub(crate) fn influences(&self) -> usize {
        self.weights.iter().take_while(|w| **w > 0.0).count().max(1)
    }
}

/// Another rig whose clips this one plays: how each joint follows it
/// ([`RigModel::lent_by`]).
#[derive(Debug)]
struct Lender {
    source: Arc<RigModel>,
    /// Per joint of the borrowing rig; `None` for one the source lacks, which follows
    /// its parent.
    joints: Vec<Option<LentJoint>>,
}

/// How a joint takes its place from the lending rig's joint of the same name.
#[derive(Clone, Copy, Debug)]
struct LentJoint {
    from: usize,
    /// From the source joint's bind rotation to this one's.
    turn: Mat3A,
    /// For the root and the joint under it, which move as the source's do: this joint's
    /// bind position from the source's.
    offset: Option<Vec3A>,
}

/// A clip made on another rig, posed on that rig and carried over every frame
/// ([`RigModel::lent_pose`]).
#[derive(Debug)]
struct Borrowed {
    lender: Arc<Lender>,
    /// The clip's index in the lender's.
    clip: usize,
}

impl Borrowed {
    fn clip(&self) -> &Clip {
        &self.lender.source.clips[self.clip]
    }
}

/// A loaded rig model: joints, bone map and surfaces, shared by every actor wearing it.
#[derive(Debug)]
pub(crate) struct RigModel {
    pub(crate) joints: Vec<Joint>,
    /// Joint indices, parents before children.
    order: Vec<usize>,
    driven: Vec<Option<Driven>>,
    /// One per driver bone, for [`RigModel::retarget_bolt`].
    anchors: Vec<Option<Anchor>>,
    /// The driver's pelvis bone and base position: a clip follows its height.
    pelvis: Option<(usize, Vec3A)>,
    /// Planting the feet, when the driver and the bone map have ankles.
    feet: Option<Feet>,
    /// The manifest's `lift`.
    lift: f32,
    /// The joints that move on their own.
    chains: dynamics::Chains,
    /// The joints that look at the player's look target.
    eyes: eyes::Eyes,
    /// Its own clips.
    pub(crate) clips: Vec<Clip>,
    /// The installed emotes' clips made on other rigs ([`Self::borrow_clips`]), played
    /// under the indices after its own.
    borrowed: Vec<Borrowed>,
    pub(crate) surfaces: Vec<Surface>,
    /// Its body measured on the driver's bones, for a rig loaded to lend its clips
    /// to stock models ([`body`]).
    body: Option<body::Body>,
    /// The left arm, for the hand on a two-handed hilt ([`grip`]).
    left_grip: Option<grip::LeftGrip>,
    /// The right arm, for the saber blade kept out of the head ([`blade`]).
    head_clearance: Option<blade::HeadClearance>,
    /// The arms, for a seated rig's hands on its thighs or the ground ([`rest`]).
    hand_rest: Option<rest::HandRest>,
}

/// The capsules dynamic chains are kept out of: one per bone map entry on a
/// [`COLLISION_BONES`] bone (and [`ARM_BONES`] or [`HAND_BONES`] if a chain asks) that aims
/// at another joint, round the bind-pose vertices whose strongest joint is that one (or an unmapped joint under it, such as a twist
/// bone), the chains' own vertices left out. A hand's runs on down to the fingertip below
/// the joint it aims at, round its fingers' vertices too. If a chain asks, the joint on [`HEAD_BONE`]
/// gets one round its vertices the same way (the face's unmapped joints and the hair's
/// anchors under it included).
fn body_capsules(
    map: &[MapEntry],
    joints: &[Joint],
    driven: &[Option<Driven>],
    chains: &dynamics::Chains,
    surfaces: &[Surface],
    joint_index: impl Fn(&str) -> Option<usize>,
) -> Vec<dynamics::Capsule> {
    let arms = chains.wants_arms();
    let hands = chains.wants_hands();
    // A finger's last joint: on down from `joint` while each has one child.
    let fingertip = |mut joint: usize| {
        for _ in 0..joints.len() {
            let mut children = (0..joints.len()).filter(|&at| joints[at].parent == Some(joint));
            match (children.next(), children.next()) {
                (Some(child), None) => joint = child,
                _ => break,
            }
        }
        joint
    };
    // Whether `joint` is `root` or under it.
    let under = |mut joint: usize, root: usize| {
        for _ in 0..joints.len() {
            if joint == root {
                return true;
            }
            let Some(parent) = joints.get(joint).and_then(|joint| joint.parent) else {
                return false;
            };
            joint = parent;
        }
        false
    };
    // The head: of the joints on the head bone (ears may follow it too), the one with no
    // other above it.
    let on_head_bone: Vec<usize> = map
        .iter()
        .filter(|entry| entry.bone == HEAD_BONE)
        .filter_map(|entry| joint_index(&entry.joint))
        .collect();
    let under_another = |joint: usize| {
        let mut parent = joints.get(joint).and_then(|joint| joint.parent);
        for _ in 0..joints.len() {
            let Some(at) = parent else {
                return false;
            };
            if on_head_bone.contains(&at) {
                return true;
            }
            parent = joints[at].parent;
        }
        false
    };
    let head = chains
        .wants_head()
        .then(|| {
            on_head_bone
                .iter()
                .copied()
                .find(|&joint| !under_another(joint))
        })
        .flatten();
    let spans: Vec<(usize, usize, bool, bool, u32)> = map
        .iter()
        .filter_map(|entry| {
            let bone = entry.bone.as_str();
            let arm = ARM_BONES.contains(&bone);
            let hand = HAND_BONES.contains(&bone);
            if !COLLISION_BONES.contains(&bone) && !(arms && arm) && !(hands && hand) {
                return None;
            }
            let Align::Toward { joint_end, .. } = &entry.align else {
                return None;
            };
            let part = part_bit(bone).unwrap_or(0);
            let end = joint_index(joint_end)?;
            Some((
                joint_index(&entry.joint)?,
                if hand { fingertip(end) } else { end },
                arm,
                hand,
                part,
            ))
        })
        .collect();
    // Each vertex on the nearest mapped joint at or above its strongest one.
    let carrier = |mut joint: usize| {
        for _ in 0..joints.len() {
            if chains.joints.contains(&joint) {
                return None;
            }
            if driven.get(joint).copied().flatten().is_some() {
                return Some(joint);
            }
            joint = joints.get(joint)?.parent?;
        }
        None
    };
    let mut carried: Vec<Vec<Vec3A>> = vec![Vec::new(); spans.len()];
    let mut on_head = Vec::new();
    for vertex in surfaces.iter().flat_map(|surface| &surface.vertices) {
        let Some(joint) = carrier(usize::from(vertex.joints[0])) else {
            continue;
        };
        for (span, points) in spans.iter().zip(carried.iter_mut()) {
            // A hand carries its fingers, mapped joints of their own.
            if span.0 == joint || span.3 && under(joint, span.0) {
                points.push(Vec3A::from_array(vertex.position));
            }
        }
        if head == Some(joint) {
            on_head.push(Vec3A::from_array(vertex.position));
        }
    }
    spans
        .iter()
        .zip(&carried)
        .filter_map(|(&(from, to, arm, hand, part), points)| {
            let capsule = dynamics::Capsule::measure(joints, from, to, points)?;
            Some(dynamics::Capsule {
                arm,
                hand,
                part,
                ..capsule
            })
        })
        .chain(
            head.and_then(|head| dynamics::Capsule::head(joints, head, &on_head))
                .map(|capsule| dynamics::Capsule {
                    part: part_bit(HEAD_BONE).unwrap_or(0),
                    ..capsule
                }),
        )
        .collect()
}

/// How much a `roundlight` line without a share turns its material's normals.
const ROUND_SHARE: f32 = 0.7;

/// Light each `rounds` material as if round, as anime faces are drawn: each vertex's
/// normal turned by its share towards the direction from the middle of all that material's
/// vertices (their bounding box's centre) out to the vertex. A face then shades as one
/// smooth ball under any light, with no hard shadow beside the nose or under the lips, and
/// toon bands (`r_toonModels`) cross it in clean curves. A normal that would vanish (the
/// two directions opposite at a share of a half) is kept. The last line on a material wins;
/// names are case-insensitive.
fn round_normals(surfaces: &mut [Surface], rounds: &[(String, f32)]) {
    let mut last: Vec<(&str, f32)> = Vec::new();
    for (material, share) in rounds {
        match last
            .iter_mut()
            .find(|(name, _)| name.eq_ignore_ascii_case(material))
        {
            Some(entry) => entry.1 = *share,
            None => last.push((material, *share)),
        }
    }
    for (material, share) in last {
        let named = |surface: &Surface| {
            surface
                .material
                .as_deref()
                .is_some_and(|name| name.eq_ignore_ascii_case(material))
        };
        let (mut low, mut high) = (Vec3A::splat(f32::MAX), Vec3A::splat(f32::MIN));
        for vertex in surfaces
            .iter()
            .filter(|surface| named(surface))
            .flat_map(|surface| &surface.vertices)
        {
            let position = Vec3A::from_array(vertex.position);
            low = low.min(position);
            high = high.max(position);
        }
        if low.x > high.x {
            continue;
        }
        let middle = (low + high) * 0.5;
        for surface in surfaces.iter_mut().filter(|surface| named(surface)) {
            surface.modelled_normals = surface.vertices.iter().map(|v| v.normal).collect();
            for vertex in &mut surface.vertices {
                let out = (Vec3A::from_array(vertex.position) - middle).normalize_or_zero();
                let normal = Vec3A::from_array(vertex.normal);
                let turned = normal.lerp(out, share).normalize_or_zero();
                if out != Vec3A::ZERO && turned != Vec3A::ZERO {
                    vertex.normal = turned.to_array();
                }
            }
        }
    }
}

/// glTF (+Y up, +Z front) to the GLA's model space (+Z up, -Y front): the axes a
/// Blender export writes, read back.
fn to_game_axes() -> Mat3A {
    Mat3A::from_cols(
        Vec3A::new(1.0, 0.0, 0.0),
        Vec3A::new(0.0, 0.0, 1.0),
        Vec3A::new(0.0, -1.0, 0.0),
    )
}

fn affine(rows: &[[f32; 4]; 3]) -> Affine3A {
    Affine3A::from_cols_array(&[
        rows[0][0], rows[1][0], rows[2][0], rows[0][1], rows[1][1], rows[2][1], rows[0][2],
        rows[1][2], rows[2][2], rows[0][3], rows[1][3], rows[2][3],
    ])
}

fn rows(matrix: &Affine3A) -> [[f32; 4]; 3] {
    let m = matrix.matrix3;
    let t = matrix.translation;
    [
        [m.x_axis.x, m.y_axis.x, m.z_axis.x, t.x],
        [m.x_axis.y, m.y_axis.y, m.z_axis.y, t.y],
        [m.x_axis.z, m.y_axis.z, m.z_axis.z, t.z],
    ]
}

/// An orthonormal frame whose X runs along `direction`, Z perpendicular to it and
/// the front (-Y), so two such frames differ only by how the bone is aimed.
fn frame(direction: Vec3A) -> Option<Mat3A> {
    let x = direction.try_normalize()?;
    let z = x.cross(Vec3A::NEG_Y).try_normalize()?;
    Some(Mat3A::from_cols(x, z.cross(x), z))
}

impl RigModel {
    /// The highest joint of the bind pose, in game units (tests compare scales by it).
    #[cfg(test)]
    pub(crate) fn top(&self) -> f32 {
        self.joints
            .iter()
            .map(|joint| joint.bind.translation.z)
            .fold(f32::MIN, f32::max)
    }

    /// Load the glTF named by `manifest` from `directory` and fit it to `driver`,
    /// its feet planted on those of `driver_mesh` (the driver's GLM).
    pub(crate) fn load(
        vfs: &VirtualFileSystem,
        directory: &str,
        manifest: &Manifest,
        driver: &Gla,
        driver_mesh: &Glm,
    ) -> Result<Self, Box<dyn Error>> {
        let read = |path: &str| vfs.read(path).ok().flatten().map(|asset| asset.bytes);
        let file = match &manifest.model {
            Some(file) => file.clone(),
            None if vfs.contains(&format!("{directory}/model.gltf"))? => "model.gltf".to_owned(),
            None => "model.glb".to_owned(),
        };
        let path = format!("{directory}/{file}");
        let base = path
            .rsplit_once('/')
            .map_or("", |(base, _)| base)
            .to_owned();
        let bytes = read(&path).ok_or_else(|| format!("rig model {path:?} was not found"))?;
        let model = parse(&bytes, |uri| read(&join(&base, uri)))?;
        let mut rig = Self::fit(model, &base, manifest, driver)?
            .with_feet(driver, sole(driver_mesh))
            .with_soles(driver, driver_mesh);
        rig.left_grip = grip::LeftGrip::new(&rig, driver, driver_mesh);
        rig.head_clearance = blade::HeadClearance::new(&rig, driver, driver_mesh);
        rig.hand_rest = rest::HandRest::new(&rig, driver, driver_mesh);
        // After the feet: a shell's sole lies the outline's width under the surface's.
        for problem in outline::unknown_materials(&rig.surfaces, &manifest.outlines) {
            crate::log::progress(format_args!("rig model {directory}: {problem}"));
        }
        let shells = outline::shells(&rig.surfaces, &manifest.outlines);
        rig.surfaces.extend(shells);
        rig.borrow_clips(vfs, directory, driver);
        Ok(rig)
    }

    /// Take the clips of the installed emotes made on other rig models (their file's
    /// `rig`) that this skeleton can play ([`Self::lend`]).
    ///
    /// Nothing is made here but how the joints pair up. Until 22/12/2026 each clip was
    /// baked onto this skeleton and kept twice, 60 bytes a joint and frame: about 200 MB
    /// for each rig model worn on a server, with 72 emotes installed.
    fn borrow_clips(&mut self, vfs: &VirtualFileSystem, directory: &str, driver: &Gla) {
        let started = std::time::Instant::now();
        let catalogue = crate::emotes::lock().catalogue.clone();
        let catalogue = catalogue.unwrap_or_else(|| crate::emotes::load(vfs));
        let mut lenders: Vec<(String, Arc<Lender>)> = Vec::new();
        for emote in catalogue {
            if emote.clip.is_empty() || emote.rig.is_empty() {
                continue;
            }
            let source_directory = format!("models/players/{}", emote.rig);
            // Two emotes can lend one clip name; the first that fits is kept.
            if source_directory.eq_ignore_ascii_case(directory)
                || self.clip_named(&emote.clip).is_some()
            {
                continue;
            }
            let known = lenders
                .iter()
                .find(|(known, _)| known.eq_ignore_ascii_case(&source_directory));
            let lender = match known {
                Some((_, lender)) => lender.clone(),
                None => {
                    let Some(source) = source_rig(vfs, &source_directory, driver) else {
                        continue;
                    };
                    let lender = Arc::new(self.lent_by(source));
                    lenders.push((source_directory.clone(), lender.clone()));
                    lender
                }
            };
            let clips = &lender.source.clips;
            let Some(index) = clips.iter().position(|clip| clip.name == emote.clip) else {
                crate::log::progress(format_args!(
                    "rig model {directory}: emote {}: {source_directory} has no clip {:?}",
                    emote.id, emote.clip
                ));
                continue;
            };
            if !self.lend(lender, index) {
                crate::log::progress(format_args!(
                    "rig model {directory}: emote {}: the skeleton of {source_directory} \
                     does not match",
                    emote.id
                ));
            }
        }
        if !self.borrowed.is_empty() {
            crate::log::progress(format_args!(
                "rig model {directory}: borrowed {} clips of {} rigs in {:.1} ms",
                self.borrowed.len(),
                lenders.len(),
                started.elapsed().as_secs_f64() * 1_000.0,
            ));
        }
    }

    /// How this rig plays the clips of `source`: each joint named as one of the
    /// source's turns from its own bind pose as that one turns from the source's
    /// (model space, so bone rolls may differ), keeping this rig's bone lengths; the
    /// root and the joint under it (Unreal's root and pelvis) also move as the
    /// source's do. Joints the source lacks follow their parent.
    fn lent_by(&self, source: Arc<RigModel>) -> Lender {
        let names: HashMap<&str, usize> = source
            .joints
            .iter()
            .enumerate()
            .map(|(index, joint)| (joint.name.as_str(), index))
            .collect();
        let near_the_root = |joint: usize| {
            let above = |joint: usize| source.joints[joint].parent;
            above(joint).and_then(above).is_none()
        };
        let joints = self
            .joints
            .iter()
            .map(|joint| {
                let from = *names.get(joint.name.as_str())?;
                let bind = &source.joints[from].bind;
                Some(LentJoint {
                    from,
                    turn: bind.matrix3.inverse() * joint.bind.matrix3,
                    offset: near_the_root(from).then(|| joint.bind.translation - bind.translation),
                })
            })
            .collect();
        Lender { source, joints }
    }

    /// Borrow `lender`'s clip `clip`; `false` when fewer than [`BORROW_SHARE`] of the
    /// joints it moves are found here.
    fn lend(&mut self, lender: Arc<Lender>, clip: usize) -> bool {
        let source = &lender.source;
        let played = &source.clips[clip];
        let moved = (0..source.joints.len())
            .filter(|&index| played.animates(index))
            .count();
        let shared = lender
            .joints
            .iter()
            .flatten()
            .filter(|joint| played.animates(joint.from))
            .count();
        if moved == 0 || (shared as f32) < moved as f32 * BORROW_SHARE {
            return false;
        }
        self.borrowed.push(Borrowed { lender, clip });
        true
    }

    /// The clip named `name`, its own first, and the index it is played under.
    fn clip_named(&self, name: &str) -> Option<(usize, &Clip)> {
        self.clips
            .iter()
            .chain(self.borrowed.iter().map(Borrowed::clip))
            .enumerate()
            .find(|(_, clip)| clip.name == name)
    }

    /// Whether it can play any clip, its own or borrowed.
    pub(crate) fn has_clips(&self) -> bool {
        !self.clips.is_empty() || !self.borrowed.is_empty()
    }

    /// Every joint's model-space pose while playing the clip of index `clip` at `time`,
    /// into `out` (`lent` holds the lending rig's); `false` when there is no such clip.
    fn play_pose(
        &self,
        clip: usize,
        time: f32,
        lent: &mut Vec<Affine3A>,
        out: &mut Vec<Affine3A>,
    ) -> bool {
        if let Some(own) = self.clips.get(clip) {
            self.clip_pose(own, time, out);
            return true;
        }
        let Some(borrowed) = clip
            .checked_sub(self.clips.len())
            .and_then(|index| self.borrowed.get(index))
        else {
            return false;
        };
        self.lent_pose(borrowed, time, lent, out);
        true
    }

    /// [`Self::clip_pose`] of a clip of another rig: posed there, then carried over
    /// ([`Self::lent_by`]).
    fn lent_pose(
        &self,
        borrowed: &Borrowed,
        time: f32,
        lent: &mut Vec<Affine3A>,
        out: &mut Vec<Affine3A>,
    ) {
        let lender = &borrowed.lender;
        lender.source.clip_pose(borrowed.clip(), time, lent);
        out.clear();
        out.resize(self.joints.len(), Affine3A::IDENTITY);
        for &index in &self.order {
            let joint = &self.joints[index];
            let follow = match joint.parent {
                Some(parent) => out[parent] * joint.local,
                None => joint.bind,
            };
            out[index] = match &lender.joints[index] {
                Some(from) => {
                    let posed = &lent[from.from];
                    Affine3A {
                        matrix3: posed.matrix3 * from.turn,
                        translation: match from.offset {
                            Some(offset) => posed.translation + offset,
                            None => follow.translation,
                        },
                    }
                }
                None => follow,
            };
        }
    }

    /// Every joint's model-space pose while playing `clip` at `time`, into `out`.
    fn clip_pose(&self, clip: &Clip, time: f32, out: &mut Vec<Affine3A>) {
        out.clear();
        out.resize(self.joints.len(), Affine3A::IDENTITY);
        for &index in &self.order {
            let joint = &self.joints[index];
            let local = clip.local(index, time, &joint.rest);
            out[index] = match joint.parent {
                Some(parent) => out[parent] * local,
                None => joint.above * local,
            };
        }
    }

    /// Plant the feet ([`Feet`]) on a driver whose lowest base-pose point is
    /// `driver_sole`; nothing changes when the driver or the map has no ankles.
    fn with_feet(mut self, driver: &Gla, driver_sole: Option<f32>) -> Self {
        let lowest = |values: &mut dyn Iterator<Item = f32>| values.fold(f32::MAX, f32::min);
        self.feet = driver_sole.and_then(|sole| {
            let mut ankles = Vec::new();
            let mut joints = Vec::new();
            for name in ANKLES {
                let bone = driver.bones.iter().position(|bone| bone.name == name)?;
                let anchor = (*self.anchors.get(bone)?).filter(|a| a.bone == bone)?;
                ankles.push((bone, anchor.base));
                joints.push(anchor.joint);
            }
            let rig_sole = lowest(
                &mut self
                    .surfaces
                    .iter()
                    .flat_map(|surface| &surface.vertices)
                    .map(|vertex| vertex.position[2]),
            );
            if rig_sole == f32::MAX {
                return None;
            }
            Some(Feet {
                driver_ankle: lowest(&mut ankles.iter().map(|(_, base)| base.z)) - sole,
                rig_ankle: lowest(&mut joints.iter().map(|&j| self.joints[j].bind.translation.z))
                    - rig_sole,
                rig_sole,
                ankles,
                joints,
                soles: None,
            })
        });
        self
    }

    /// [`Soles`] from the driver's GLM and this rig's surfaces: for each foot, its
    /// lowest vertices ([`SOLE_DEPTH`], [`SOLE_POINTS`]) whose strongest bone (joint) is
    /// its ankle or one under it (toes). Without feet, or a foot without vertices, the
    /// ankles plant.
    fn with_soles(mut self, driver: &Gla, mesh: &Glm) -> Self {
        let Some(feet) = self.feet.as_mut() else {
            return self;
        };
        let lowest = |mut points: Vec<(f32, usize, Vec3A)>| {
            points.sort_by(|a, b| a.0.total_cmp(&b.0));
            let bottom = points.first().map_or(0.0, |point| point.0);
            points.truncate(SOLE_POINTS);
            points.retain(|point| point.0 <= bottom + SOLE_DEPTH);
            points.into_iter().map(|(_, index, at)| (index, at))
        };
        // Which foot (its place in the ankle lists) a bone or joint hangs from.
        let foot_of =
            |mut index: usize, ankles: &[usize], parent: &dyn Fn(usize) -> Option<usize>| {
                for _ in 0..256 {
                    if let Some(foot) = ankles.iter().position(|&ankle| ankle == index) {
                        return Some(foot);
                    }
                    index = parent(index)?;
                }
                None
            };
        let driver_ankles: Vec<usize> = feet.ankles.iter().map(|(bone, _)| *bone).collect();
        let bone_parent = |bone: usize| driver.bones.get(bone)?.parent;
        let mut driver_feet = vec![Vec::new(); driver_ankles.len()];
        if let Some(lod) = mesh.lods.first() {
            for surface in &lod.surfaces {
                let drawn = mesh
                    .hierarchy
                    .get(surface.hierarchy_index)
                    .is_some_and(|h| {
                        h.flags & 0x3 == 0 && !h.name.starts_with('*') && !h.name.contains("_cap_")
                    });
                if !drawn {
                    continue;
                }
                for vertex in &surface.vertices {
                    let Some(strongest) = vertex
                        .weights
                        .iter()
                        .max_by(|a, b| a.weight.total_cmp(&b.weight))
                    else {
                        continue;
                    };
                    let Some(&bone) = surface.bone_references.get(strongest.bone_reference) else {
                        continue;
                    };
                    if let Some(foot) = foot_of(bone, &driver_ankles, &bone_parent) {
                        let at = Vec3A::from_array(vertex.position);
                        driver_feet[foot].push((at.z, bone, at));
                    }
                }
            }
        }
        let joint_parent = |joint: usize| self.joints.get(joint)?.parent;
        let mut rig_feet = vec![Vec::new(); feet.joints.len()];
        for vertex in self.surfaces.iter().flat_map(|surface| &surface.vertices) {
            let joint = usize::from(vertex.joints[0]);
            if let Some(foot) = foot_of(joint, &feet.joints, &joint_parent) {
                let at = Vec3A::from_array(vertex.position);
                rig_feet[foot].push((at.z, joint, at));
            }
        }
        if driver_feet.iter().chain(&rig_feet).any(Vec::is_empty) {
            return self;
        }
        feet.soles = Some(Soles {
            driver: driver_feet
                .into_iter()
                .map(|foot| lowest(foot).collect())
                .collect(),
            rig: rig_feet
                .into_iter()
                .map(|foot| lowest(foot).collect())
                .collect(),
        });
        self
    }

    fn fit(
        model: GltfModel,
        base: &str,
        manifest: &Manifest,
        driver: &Gla,
    ) -> Result<Self, Box<dyn Error>> {
        let map = manifest.bone_map()?;
        let bone_index = |name: &str| driver.bones.iter().position(|b| b.name == name);
        let joint_index = |name: &str| model.joints.iter().position(|j| j.name == name);
        let bone_base = |bone: usize| affine(&driver.bones[bone].base_pose);
        let axes = to_game_axes();
        // Scale: the pelvis joint's bind height onto the driver's pelvis base height.
        let pelvis = map.iter().find(|e| e.bone == "pelvis");
        let scale = match manifest.scale {
            Some(scale) => scale,
            None => {
                let joint = pelvis
                    .and_then(|e| joint_index(&e.joint))
                    .ok_or("scale auto needs a joint mapped to the pelvis")?;
                let bone = bone_index("pelvis").ok_or("the driver skeleton has no pelvis")?;
                let height = model.joints[joint].bind[1][3];
                if height <= 0.0 {
                    return Err("the pelvis joint is not above the model's origin".into());
                }
                bone_base(bone).translation.z / height
            }
        };
        let convert = |m: &Affine3A| Affine3A {
            matrix3: axes * m.matrix3 * axes.transpose(),
            translation: axes * m.translation * scale,
        };
        let mut joints = Vec::with_capacity(model.joints.len());
        for joint in &model.joints {
            let bind = convert(&affine(&joint.bind));
            let rest = convert(&affine(&joint.rest));
            joints.push(Joint {
                name: joint.name.clone(),
                parent: joint.parent,
                bind,
                inverse_bind: bind.inverse(),
                local: bind,
                rest: Rest::of(&rest),
                above: bind * rest.inverse(),
            });
        }
        let clips: Vec<Clip> = model
            .animations
            .iter()
            .map(|animation| Clip::new(animation, joints.len(), Convert::new(axes, scale)))
            .filter(|clip| clip.duration > 0.0)
            .collect();
        for index in 0..joints.len() {
            if let Some(parent) = joints[index].parent {
                joints[index].local = joints[parent].inverse_bind * joints[index].bind;
            }
        }
        let order = topological(&joints)?;
        let dynamic_anchors: Vec<(usize, dynamics::Settings)> = manifest
            .dynamic
            .iter()
            .filter_map(|(name, settings)| {
                let found = joint_index(name);
                if found.is_none() {
                    crate::log::progress(format_args!(
                        "rig model {base}: {MANIFEST}: no joint {name:?} for dynamic"
                    ));
                }
                Some((found?, *settings))
            })
            .collect();
        let mut chains = dynamics::Chains::under(&joints, &order, &dynamic_anchors);
        let layers: Vec<(usize, usize, Option<f32>)> = manifest
            .layers
            .iter()
            .filter_map(|(outer, inner, within)| {
                let found = joint_index(outer)
                    .zip(joint_index(inner))
                    .map(|(outer, inner)| (outer, inner, *within));
                if found.is_none() {
                    crate::log::progress(format_args!(
                        "rig model {base}: {MANIFEST}: no joints for layer {outer:?} over {inner:?}"
                    ));
                }
                found
            })
            .collect();
        let on_lines: Vec<usize> = dynamic_anchors.iter().map(|(joint, _)| *joint).collect();
        let pairs: Vec<(usize, usize)> = layers
            .iter()
            .map(|(outer, inner, _)| (*outer, *inner))
            .collect();
        for problem in layer_problems(&pairs, &on_lines, |joint| joints[joint].name.as_str()) {
            crate::log::progress(format_args!("rig model {base}: {MANIFEST}: {problem}"));
        }
        chains.layer(&joints, &layers);
        chains.apart(&joints);
        let cloths: Vec<(Vec<usize>, dynamics::Fabric)> = manifest
            .cloths
            .iter()
            .filter_map(|(names, fabric)| {
                let found: Option<Vec<usize>> =
                    names.iter().map(|name| joint_index(name)).collect();
                if found.is_none() {
                    crate::log::progress(format_args!(
                        "rig model {base}: {MANIFEST}: no joints for cloth {names:?}"
                    ));
                }
                Some((found?, *fabric))
            })
            .collect();
        for problem in chains.sew(&joints, &cloths) {
            crate::log::progress(format_args!(
                "rig model {base}: {MANIFEST}: cloth: {problem}"
            ));
        }
        let eye_joints: Vec<usize> = manifest
            .eyes
            .iter()
            .filter_map(|name| {
                let found = joint_index(name);
                if found.is_none() {
                    crate::log::progress(format_args!(
                        "rig model {base}: {MANIFEST}: no joint {name:?} for eyes"
                    ));
                }
                found
            })
            .collect();
        let eyes = eyes::Eyes::new(&joints, &eye_joints);
        // Alignments first (an `As` entry reads another's), then the driven joints.
        let mut aligned: Vec<Option<Mat3A>> = vec![None; joints.len()];
        for entry in &map {
            let (Some(joint), Some(bone)) = (joint_index(&entry.joint), bone_index(&entry.bone))
            else {
                continue;
            };
            aligned[joint] = Some(match &entry.align {
                Align::Rest | Align::As(_) => Mat3A::IDENTITY,
                Align::Toward {
                    joint_end,
                    bone_end,
                } => {
                    let (Some(joint_end), Some(bone_end)) =
                        (joint_index(joint_end), bone_index(bone_end))
                    else {
                        continue;
                    };
                    let jka = bone_base(bone_end).translation - bone_base(bone).translation;
                    let rig = joints[joint_end].bind.translation - joints[joint].bind.translation;
                    match (frame(jka), frame(rig)) {
                        (Some(jka), Some(rig)) => jka * rig.transpose(),
                        _ => Mat3A::IDENTITY,
                    }
                }
            });
        }
        for entry in &map {
            if let Align::As(other) = &entry.align
                && let (Some(joint), Some(other)) = (joint_index(&entry.joint), joint_index(other))
            {
                aligned[joint] = aligned[other].or(Some(Mat3A::IDENTITY));
            }
        }
        let mut driven = vec![None; joints.len()];
        let mut mapped = 0;
        for entry in &map {
            let (Some(joint), Some(bone)) = (joint_index(&entry.joint), bone_index(&entry.bone))
            else {
                continue;
            };
            mapped += 1;
            let align = aligned[joint].unwrap_or(Mat3A::IDENTITY);
            driven[joint] = Some(Driven {
                bone,
                rotation: align * joints[joint].bind.matrix3,
                translate: (entry.bone == "pelvis").then(|| bone_base(bone).translation),
            });
        }
        let anchors = anchors(&map, driver, &joints, joint_index, bone_index);
        if mapped == 0 {
            return Err(format!(
                "no joint of the rig matches the {:?} bone map",
                manifest.preset
            )
            .into());
        }
        let normals = Mat3::from(axes);
        let mut surfaces = model
            .primitives
            .into_iter()
            .map(|primitive| {
                let vertices = primitive
                    .positions
                    .iter()
                    .enumerate()
                    .map(|(index, position)| {
                        let position = axes * Vec3A::from_array(*position) * scale;
                        let normal = normals
                            * Vec3::from_array(
                                primitive
                                    .normals
                                    .get(index)
                                    .copied()
                                    .unwrap_or([0.0, 1.0, 0.0]),
                            );
                        Vertex {
                            position: position.to_array(),
                            normal: normal.normalize_or_zero().to_array(),
                            texture_coordinates: primitive
                                .texture_coordinates
                                .get(index)
                                .copied()
                                .unwrap_or_default(),
                            joints: primitive.joints.get(index).copied().unwrap_or_default(),
                            weights: primitive
                                .weights
                                .get(index)
                                .copied()
                                .unwrap_or([1.0, 0.0, 0.0, 0.0]),
                        }
                    })
                    .collect::<Vec<_>>();
                if vertices
                    .iter()
                    .flat_map(|v| v.joints)
                    .any(|j| usize::from(j) >= joints.len())
                {
                    return Err("a vertex names a joint the skin does not have".into());
                }
                let shader = primitive
                    .base_color_image
                    .as_deref()
                    .map_or_else(|| UNTEXTURED_SHADER.to_owned(), |uri| join(base, uri));
                let material = primitive.material;
                // glTF fronts wind counter-clockwise, the game's clockwise (its
                // default `cull front` hides the other side), so each triangle turns.
                let mut indices = primitive.indices;
                for triangle in indices.chunks_exact_mut(3) {
                    triangle.swap(1, 2);
                }
                Ok(Surface {
                    shader,
                    material,
                    modelled_normals: Vec::new(),
                    outline: None,
                    vertices,
                    indices,
                })
            })
            .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
        for (material, _) in &manifest.rounds {
            let known = surfaces.iter().any(|surface| {
                surface
                    .material
                    .as_deref()
                    .is_some_and(|name| name.eq_ignore_ascii_case(material))
            });
            if !known {
                crate::log::progress(format_args!(
                    "rig model {base}: {MANIFEST}: no material {material:?} for roundlight"
                ));
            }
        }
        round_normals(&mut surfaces, &manifest.rounds);
        if !chains.is_empty() {
            let capsules = body_capsules(&map, &joints, &driven, &chains, &surfaces, |name| {
                joint_index(name)
            });
            chains.collide_with(&joints, capsules);
            chains.swing_from(
                &joints,
                surfaces
                    .iter()
                    .flat_map(|surface| &surface.vertices)
                    .flat_map(|vertex| {
                        let position = Vec3A::from_array(vertex.position);
                        vertex
                            .joints
                            .into_iter()
                            .zip(vertex.weights)
                            .map(move |(joint, weight)| (usize::from(joint), position, weight))
                    }),
            );
        }
        crate::log::progress(format_args!(
            "rig model {base}: {} joints ({mapped} driven by {:?}), {} surfaces, {} clips{}, scale {scale:.2}",
            joints.len(),
            manifest.preset,
            surfaces.len(),
            clips.len(),
            if clips.is_empty() {
                String::new()
            } else {
                format!(
                    " ({})",
                    clips
                        .iter()
                        .map(|clip| clip.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            },
        ));
        let pelvis = driven
            .iter()
            .flatten()
            .find_map(|driven| driven.translate.map(|base| (driven.bone, base)));
        Ok(Self {
            joints,
            order,
            driven,
            anchors,
            pelvis,
            feet: None,
            lift: manifest.lift,
            chains,
            eyes,
            clips,
            borrowed: Vec::new(),
            surfaces,
            body: None,
            left_grip: None,
            head_clearance: None,
            hand_rest: None,
        })
    }

    /// This rig's body ([`body::Body`]) from its surfaces in the bind pose: each vertex
    /// on the JKA bone its strongest joint follows (or its nearest mapped ancestor's).
    fn measure_body(&self, driver: &Gla) -> body::Body {
        let bone_of = |mut joint: usize| {
            for _ in 0..self.joints.len() {
                if let Some(driven) = self.driven.get(joint).copied().flatten() {
                    return Some(driven.bone);
                }
                joint = self.joints.get(joint)?.parent?;
            }
            None
        };
        let samples: Vec<(usize, Vec3A)> = self
            .surfaces
            .iter()
            .flat_map(|surface| &surface.vertices)
            .filter_map(|vertex| {
                let bone = bone_of(usize::from(vertex.joints[0]))?;
                Some((bone, Vec3A::from_array(vertex.position)))
            })
            .collect();
        let joint_of = |bone: usize| {
            (*self.anchors.get(bone)?)
                .filter(|anchor| anchor.bone == bone)
                .map(|anchor| self.joints[anchor.joint].bind.translation)
        };
        body::Body::measure(driver, &samples, |lower, end| {
            Some((joint_of(lower)?, joint_of(end)?))
        })
    }

    /// The palette size: one matrix per joint.
    pub(crate) fn joint_count(&self) -> usize {
        self.joints.len()
    }

    /// The clip named `name` `seconds` after it started, if the rig has it (see
    /// [`ClipPlay::new`]).
    pub(crate) fn play(
        &self,
        name: &str,
        seconds: f32,
        remaining: Option<f32>,
        looping: bool,
    ) -> Option<ClipPlay> {
        let (index, clip) = self.clip_named(name)?;
        Some(ClipPlay::new(
            index,
            clip.duration,
            seconds,
            remaining,
            looping,
        ))
    }

    /// Pose every joint from the driver's evaluated `bones` (one model-space matrix
    /// per GLA bone, as the GLM is skinned with), with `play`'s clip over it, into
    /// `scratch.palette`.
    /// Whether a chain feels the air, so [`Scratch::observe_motion`] is worth calling.
    pub(crate) fn wants_motion(&self) -> bool {
        self.chains.wants_motion()
    }

    /// Whether it has eyes, so [`Scratch::look_at`] is worth calling.
    pub(crate) fn wants_look(&self) -> bool {
        !self.eyes.is_empty()
    }

    /// Whether a chain floats in water, so [`Scratch::swim_in`] is worth calling.
    pub(crate) fn wants_water(&self) -> bool {
        !self.chains.is_empty() && self.chains.wants_water()
    }

    /// Whether a chain stays off the ground, so [`Scratch::stand_on`] is worth calling.
    pub(crate) fn wants_ground(&self) -> bool {
        !self.chains.is_empty() && self.chains.wants_ground()
    }

    pub(crate) fn pose(
        &self,
        bones: &[[[f32; 4]; 3]],
        play: Option<ClipPlay>,
        scratch: &mut Scratch,
    ) {
        let now = std::time::Instant::now();
        let step = scratch
            .last
            .replace(now)
            .map(|last| now.duration_since(last).as_secs_f32());
        self.pose_after(bones, play, scratch, step);
    }

    /// [`Self::pose`], `step` seconds after the actor's last pose (`None`: the first)
    /// for the dynamic joints and the eased feet planting.
    pub(crate) fn pose_after(
        &self,
        bones: &[[[f32; 4]; 3]],
        play: Option<ClipPlay>,
        scratch: &mut Scratch,
        step: Option<f32>,
    ) {
        let Scratch {
            pose,
            retarget,
            clip,
            lent,
            palette,
            blended,
            dynamics: chain_state,
            eyes: eye_state,
            look,
            ground: found_ground,
            water: found_water,
            plant,
            rest: rest_state,
            last: _,
        } = scratch;
        pose.clear();
        pose.resize(self.joints.len(), Affine3A::IDENTITY);
        for &index in &self.order {
            let parent = self.joints[index].parent.map(|parent| pose[parent]);
            pose[index] = self.place(index, parent, bones);
        }
        // Stand the rig's soles where the driver's are now, eased from the last pose's.
        let planted = self
            .feet
            .as_ref()
            .and_then(|feet| self.planted(feet, bones, pose));
        let eased = planted.map(|(_, target)| match (*plant, step) {
            (Some(last), Some(step)) if (0.0..=0.1).contains(&step) => {
                target + (last - target) * (-step / PLANT_EASE).exp()
            }
            _ => target,
        });
        *plant = eased;
        if let Some(shift) = eased {
            for joint in pose.iter_mut() {
                joint.translation.z += shift;
            }
        }
        let ground = planted.map(|(ground, _)| ground);
        *blended = false;
        if let Some(play) = play.filter(|play| play.weight > 0.0)
            && self.play_pose(play.clip, play.time, lent, clip)
        {
            // A clip's pose is the rig's own, standing where its bind pose stands;
            // the driver's pelvis says how far its animations sink the body.
            let mut offset = self.pelvis.and_then(|(bone, base)| {
                bones
                    .get(bone)
                    .map(|matrix| affine(matrix).transform_point3a(base) - base)
            });
            // With planted feet, the clip's soles stand on the driver's ground.
            if let (Some(feet), Some(ground)) = (&self.feet, ground) {
                let offset = offset.get_or_insert(Vec3A::ZERO);
                offset.z = ground - feet.rig_sole;
            }
            retarget.clone_from(pose);
            for ((pose, retarget), clip) in pose.iter_mut().zip(retarget.iter()).zip(clip.iter()) {
                let mut clip = *clip;
                clip.translation += offset.unwrap_or(Vec3A::ZERO);
                *pose = if play.weight >= 1.0 {
                    clip
                } else {
                    clips::blend(retarget, &clip, play.weight)
                };
            }
            *blended = true;
        }
        // Seated, its hands go where the driver's rest; before the chains, which hang from
        // the arms and torso as drawn.
        match (&self.hand_rest, ground) {
            (Some(rest), Some(ground)) if !*blended => {
                rest.apply(self, bones, (ground, self.lift), pose, rest_state, step);
            }
            _ => *rest_state = rest::State::default(),
        }
        if !self.eyes.is_empty() {
            // The target where the eyes stand before the lift raises the rig.
            let target = look.map(|point| point - Vec3A::Z * self.lift);
            self.eyes.turn(pose, eye_state, target, step);
        }
        if !self.chains.is_empty() {
            // The ground where the chains stand before the lift raises the rig.
            chain_state.ground = found_ground.map(|(point, up)| (point - Vec3A::Z * self.lift, up));
            chain_state.water = found_water.map(|surface| surface - self.lift);
            dynamics::simulate(&self.joints, &self.chains, pose, chain_state, step);
        }
        if self.lift != 0.0 {
            for joint in pose.iter_mut() {
                joint.translation.z += self.lift;
            }
        }
        self.fill_palette(pose, palette);
    }

    /// The skinning matrices for the model-space joints `pose`, into `palette`.
    fn fill_palette(&self, pose: &[Affine3A], palette: &mut Vec<[[f32; 4]; 3]>) {
        palette.clear();
        palette.extend(
            pose.iter()
                .zip(&self.joints)
                .map(|(pose, joint)| rows(&(*pose * joint.inverse_bind))),
        );
    }

    /// Put the left hand on a two-handed hilt in `scratch`'s pose, posed from `bones`
    /// (the driver's, whose mesh `mesh` holds the saber bolt): see [`grip`]. `false`,
    /// the pose untouched, when the hand is off the hilt.
    pub(crate) fn grip_hilt(
        &self,
        mesh: &Glm,
        bones: &[[[f32; 4]; 3]],
        scratch: &mut Scratch,
    ) -> bool {
        self.left_grip
            .as_ref()
            .is_some_and(|grip| grip.apply(self, mesh, bones, scratch))
    }

    /// Keep the saber blade out of the rig's head in `scratch`'s pose, posed from `bones`
    /// (the driver's, whose mesh `mesh` holds the saber bolt), by moving the right arm:
    /// see [`blade`]. `false`, the pose untouched, when the blade is clear. Call it before
    /// [`Self::grip_hilt`], whose left hand follows the right.
    pub(crate) fn clear_head(
        &self,
        mesh: &Glm,
        bones: &[[[f32; 4]; 3]],
        scratch: &mut Scratch,
    ) -> bool {
        self.head_clearance
            .as_ref()
            .is_some_and(|clearance| clearance.apply(self, mesh, bones, scratch))
    }

    /// Where the driver's soles are now (its lowest sole point) and how far the rig in
    /// `pose` rises to stand its lowest sole point there ([`Soles`]); without soles,
    /// the lower ankle stands as far above the driver's ground as in the bind pose.
    fn planted(
        &self,
        feet: &Feet,
        bones: &[[[f32; 4]; 3]],
        pose: &[Affine3A],
    ) -> Option<(f32, f32)> {
        let lowest = |values: &mut dyn Iterator<Item = f32>| values.fold(f32::MAX, f32::min);
        let found = |value: f32| value < f32::MAX / 2.0;
        let driver_point = |(bone, base): &(usize, Vec3A)| {
            bones
                .get(*bone)
                .map(|matrix| affine(matrix).transform_point3a(*base).z)
        };
        let Some(soles) = &feet.soles else {
            let ankle = lowest(&mut feet.ankles.iter().filter_map(driver_point));
            let ground = ankle - feet.driver_ankle;
            let rig = lowest(&mut feet.joints.iter().map(|&joint| pose[joint].translation.z));
            return (found(ankle) && found(rig)).then_some((ground, ground + feet.rig_ankle - rig));
        };
        let ground = lowest(&mut soles.driver.iter().flatten().filter_map(driver_point));
        let rig = lowest(&mut soles.rig.iter().flatten().map(|(joint, bind)| {
            (pose[*joint] * self.joints[*joint].inverse_bind)
                .transform_point3a(*bind)
                .z
        }));
        (found(ground) && found(rig)).then_some((ground, ground - rig))
    }

    /// Joint `index` posed under its parent's `parent` pose.
    fn place(&self, index: usize, parent: Option<Affine3A>, bones: &[[[f32; 4]; 3]]) -> Affine3A {
        let joint = &self.joints[index];
        let mut pose = match parent {
            Some(parent) => parent * joint.local,
            None => joint.bind,
        };
        if let Some(driven) = self.driven[index]
            && let Some(bone) = bones.get(driven.bone)
        {
            let bone = affine(bone);
            pose.matrix3 = bone.matrix3 * driven.rotation;
            if let Some(base) = driven.translate {
                pose.translation = joint.bind.translation + bone.transform_point3a(base) - base;
            }
        }
        pose
    }

    /// Joint `index` alone posed from `bones`, walking up its parents.
    fn joint_pose(&self, index: usize, bones: &[[[f32; 4]; 3]]) -> Affine3A {
        let parent = self.joints[index]
            .parent
            .map(|parent| self.joint_pose(parent, bones));
        self.place(index, parent, bones)
    }

    /// Move `bolt`, a driver bolt hanging on `bone` and evaluated from `bones`, onto
    /// the rig. It keeps the driver's orientation (mapped joints turn as the driver's
    /// bones do) and its offset from the bone, stretched by the limb's reach, but
    /// starts from the rig's joint: a saber sits in the rig's hand, a hat on its head.
    ///
    /// `posed` is this frame's pose of the actor when it was made from the same
    /// `bones` (it saves walking the joints, and carries a clip playing on the rig:
    /// the bolt then turns and moves with the joint, a saber staying in a dancing
    /// hand); `None` poses the joint afresh from the driver alone.
    pub(crate) fn retarget_bolt(
        &self,
        bone: usize,
        bones: &[[[f32; 4]; 3]],
        posed: Option<&Scratch>,
        mut bolt: [[f32; 4]; 3],
    ) -> [[f32; 4]; 3] {
        let origin = Vec3A::new(bolt[0][3], bolt[1][3], bolt[2][3]);
        let Some((moved, clip)) = self.retargeted(bone, bones, posed, origin) else {
            return bolt;
        };
        let rotation = match clip {
            Some(clip) => {
                let axes = affine(&bolt).matrix3;
                clip.matrix3 * axes
            }
            None => affine(&bolt).matrix3,
        };
        let turned = rows(&Affine3A {
            matrix3: rotation,
            translation: moved,
        });
        bolt.copy_from_slice(&turned);
        bolt
    }

    /// [`Self::retarget_bolt`] for a point: a driver bone's own origin lands on its
    /// mapped joint.
    pub(crate) fn retarget_point(
        &self,
        bone: usize,
        bones: &[[[f32; 4]; 3]],
        posed: Option<&Scratch>,
        point: Vec3A,
    ) -> Vec3A {
        self.retargeted(bone, bones, posed, point)
            .map_or(point, |(moved, _)| moved)
    }

    /// `point` on driver bone `bone` moved onto the rig, and the transform a playing
    /// clip adds to the joint it hangs on.
    fn retargeted(
        &self,
        bone: usize,
        bones: &[[[f32; 4]; 3]],
        posed: Option<&Scratch>,
        point: Vec3A,
    ) -> Option<(Vec3A, Option<Affine3A>)> {
        let anchor = (*self.anchors.get(bone)?)?;
        let matrix = bones.get(anchor.bone)?;
        let driver_joint = affine(matrix).transform_point3a(anchor.base);
        let posed = posed.filter(|posed| posed.pose.len() == self.joints.len());
        let (rig_joint, clip) = match posed {
            Some(posed) if posed.blended => {
                let retarget = posed.retarget[anchor.joint];
                let clip = posed.pose[anchor.joint] * retarget.inverse();
                (retarget.translation, Some(clip))
            }
            Some(posed) => (posed.pose[anchor.joint].translation, None),
            None => (self.joint_pose(anchor.joint, bones).translation, None),
        };
        // A saber follows a hand that rests, which its forearm turns away from.
        let held = match (posed, &self.hand_rest) {
            (Some(posed), Some(rest)) => rest.held(bone, &posed.rest),
            _ => Vec3A::ZERO,
        };
        let moved = rig_joint + (point - driver_joint) * anchor.reach + held;
        Some((
            clip.map_or(moved, |clip| clip.transform_point3a(moved)),
            clip,
        ))
    }
}

/// [`Anchor`]s for every driver bone: the first joint mapped to each bone, inherited
/// by unmapped bones from their nearest mapped ancestor.
fn anchors(
    map: &[MapEntry],
    driver: &Gla,
    joints: &[Joint],
    joint_index: impl Fn(&str) -> Option<usize>,
    bone_index: impl Fn(&str) -> Option<usize>,
) -> Vec<Option<Anchor>> {
    let base = |bone: usize| affine(&driver.bones[bone].base_pose).translation;
    let mut own: Vec<Option<Anchor>> = vec![None; driver.bones.len()];
    for entry in map {
        let (Some(joint), Some(bone)) = (joint_index(&entry.joint), bone_index(&entry.bone)) else {
            continue;
        };
        if own[bone].is_some() {
            continue;
        }
        let reach = match &entry.align {
            Align::Toward {
                joint_end,
                bone_end,
            } => joint_index(joint_end).zip(bone_index(bone_end)).and_then(
                |(joint_end, bone_end)| {
                    let rig = (joints[joint_end].bind.translation - joints[joint].bind.translation)
                        .length();
                    let jka = (base(bone_end) - base(bone)).length();
                    (rig > f32::EPSILON && jka > f32::EPSILON).then(|| rig / jka)
                },
            ),
            Align::Rest | Align::As(_) => None,
        };
        own[bone] = Some(Anchor {
            joint,
            bone,
            base: base(bone),
            reach: reach.unwrap_or(1.0),
        });
    }
    (0..driver.bones.len())
        .map(|mut bone| {
            loop {
                if let Some(anchor) = own[bone] {
                    break Some(anchor);
                }
                bone = driver.bones[bone].parent?;
            }
        })
        .collect()
}

/// One actor's rig pose storage, kept between frames so posing allocates nothing.
#[derive(Clone, Debug, Default)]
pub(crate) struct Scratch {
    /// This frame's model-space joints.
    pose: Vec<Affine3A>,
    /// While a clip blends in: the joints retargeted from the driver alone, and the
    /// clip's own.
    retarget: Vec<Affine3A>,
    clip: Vec<Affine3A>,
    /// The joints of the rig a borrowed clip was made on ([`RigModel::lent_pose`]).
    lent: Vec<Affine3A>,
    /// Whether `pose` holds a clip (`retarget` is then valid).
    blended: bool,
    /// This frame's skinning matrices, one per joint.
    pub(crate) palette: Vec<[[f32; 4]; 3]>,
    /// The actor's dynamic joints, and when it was last posed.
    dynamics: dynamics::State,
    /// The actor's eye turns, and the point they look at, in the model's space.
    eyes: eyes::State,
    look: Option<Vec3A>,
    /// The ground under the actor in the model's space: a point on it and its upward normal.
    ground: Option<(Vec3A, Vec3A)>,
    /// The height of the water's surface over the actor in the model's space.
    water: Option<f32>,
    /// The rise the feet planting gave the last pose ([`PLANT_EASE`]).
    plant: Option<f32>,
    /// How its seated hands have settled ([`rest`]).
    rest: rest::State,
    last: Option<std::time::Instant>,
}

impl Scratch {
    /// The actor stands at `origin` facing `yaw_degrees` at `time_ms`: the air on its
    /// dynamic chains answers this.
    pub(crate) fn observe_motion(
        &mut self,
        origin: [f32; 3],
        yaw_degrees: f32,
        time_ms: i64,
        source: dynamics::MotionSource,
    ) {
        self.dynamics
            .motion
            .observe(origin, yaw_degrees, time_ms, source);
    }

    /// How wet the actor is, 0 to 1 ([`crate::actor_wetness`]): its chains hang heavier and
    /// blow less.
    pub(crate) fn soak(&mut self, level: f32) {
        self.dynamics.motion.soak = level.clamp(0.0, 1.0);
    }

    /// The air a gust moves round the actor this frame (world, game units per second,
    /// [`crate::effect_aux::gusts`]), after [`Self::observe_motion`]: its chains with `drag`
    /// are blown by it.
    pub(crate) fn feel_gust(&mut self, air: [f32; 3]) {
        self.dynamics.motion.blow(Vec3A::from_array(air));
    }

    /// Nobody will tell it of the actor's movement for now, so it stops: no last gust goes on
    /// acting on a body whose origin is not followed.
    pub(crate) fn halt_motion(&mut self) {
        self.dynamics.motion = dynamics::Motion::default();
    }

    /// The point the actor's eyes look at, in the model's space (`None`: straight ahead).
    pub(crate) fn look_at(&mut self, point: Option<[f32; 3]>) {
        self.look = point.map(Vec3A::from_array);
    }

    /// The ground under the actor ([`ground_plane`]), which its colliding chains stay above;
    /// `None`: none in reach.
    pub(crate) fn stand_on(&mut self, ground: Option<([f32; 3], [f32; 3])>) {
        self.ground = ground.map(|(point, up)| (Vec3A::from_array(point), Vec3A::from_array(up)));
    }

    /// The height of the water's surface over the actor in its model space
    /// ([`water_height`]), which its floating chains rise under; `None`: no water in reach.
    pub(crate) fn swim_in(&mut self, water: Option<f32>) {
        self.water = water;
    }
}

/// How far under a player's origin the ground is looked for, game units: the feet stand
/// 24 under it (`DEFAULT_MINS_2`), and a long strand reaches no further than this.
pub(crate) const GROUND_REACH: f32 = 96.0;

/// How far over a player's origin the water's surface is looked for, game units: the head's
/// top stands about 40 over it, and hair floating up rises some way above that.
pub(crate) const WATER_REACH: f32 = 64.0;

/// The height in the model's space of an actor at `origin` (scaled by `scale`, drawn
/// `raised` units up) of the water's surface at world height `surface`, or `f32::MAX` for
/// water over everything ([`Scratch::swim_in`]).
pub(crate) fn water_height(origin: [f32; 3], scale: f32, raised: f32, surface: f32) -> f32 {
    if surface == f32::MAX {
        return f32::MAX;
    }
    (surface - origin[2] - raised) / scale.max(0.01)
}

/// The ground a trace met at `point` (world) with the upward `normal`, in the model space of
/// an actor at `origin` facing `yaw_degrees` (its legs', the game's yaw) drawn `scale` times
/// its size and `raised` units up (`CG_Player`'s `iModelScale` correction): what
/// [`Scratch::stand_on`] takes.
pub(crate) fn ground_plane(
    origin: [f32; 3],
    yaw_degrees: f32,
    scale: f32,
    raised: f32,
    point: [f32; 3],
    normal: [f32; 3],
) -> ([f32; 3], [f32; 3]) {
    // The model's -Y is the entity's +X (`weapon_view::actor_world_rotation`).
    let turn = Mat3A::from_rotation_z(-(yaw_degrees + 90.0).to_radians());
    let offset = Vec3A::from_array(point) - Vec3A::from_array(origin) - Vec3A::Z * raised;
    let up = (turn * Vec3A::from_array(normal)).normalize_or_zero();
    ((turn * offset / scale.max(0.01)).to_array(), up.to_array())
}

/// How high above a player's origin its eyes are, game units: `DEFAULT_VIEWHEIGHT`
/// (`bg_public.h`), what a rig's eyes look at on a look target ([`look_point`]).
const LOOK_TARGET_EYES: f32 = 36.0;

/// Where the eyes of the look target standing at `target` (its origin, in the world) are
/// in the model space of an actor at `origin` facing `yaw_degrees` (the game's yaw, its
/// legs'): what [`Scratch::look_at`] takes. A scaled actor's model space is taken as unscaled.
pub(crate) fn look_point(origin: [f32; 3], yaw_degrees: f32, target: [f32; 3]) -> [f32; 3] {
    let world = Vec3A::from_array(target) + Vec3A::Z * LOOK_TARGET_EYES - Vec3A::from_array(origin);
    // The model's -Y is the entity's +X (`weapon_view::actor_world_rotation`).
    (Mat3A::from_rotation_z(-(yaw_degrees + 90.0).to_radians()) * world).to_array()
}

/// `vertex` skinned with `palette` (the CPU path): position and unit normal.
pub(crate) fn skin(vertex: &Vertex, palette: &[[[f32; 4]; 3]]) -> ([f32; 3], [f32; 3]) {
    let mut position = [0.0f32; 3];
    let mut normal = [0.0f32; 3];
    for slot in 0..vertex.influences() {
        let Some(m) = palette.get(usize::from(vertex.joints[slot])) else {
            continue;
        };
        let weight = vertex.weights[slot];
        let (p, n) = (vertex.position, vertex.normal);
        for row in 0..3 {
            position[row] +=
                weight * (m[row][0] * p[0] + m[row][1] * p[1] + m[row][2] * p[2] + m[row][3]);
            normal[row] += weight * (m[row][0] * n[0] + m[row][1] * n[1] + m[row][2] * n[2]);
        }
    }
    let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
    if length > f32::EPSILON {
        normal = normal.map(|value| value / length);
    }
    (position, normal)
}

/// `uri` relative to the folder `base`, with `./` and backslashes normalised.
fn join(base: &str, uri: &str) -> String {
    let uri = uri.replace('\\', "/");
    let uri = uri.trim_start_matches("./");
    if base.is_empty() {
        uri.to_owned()
    } else {
        format!("{base}/{uri}")
    }
}

/// Joint indices with every parent before its children.
fn topological(joints: &[Joint]) -> Result<Vec<usize>, Box<dyn Error>> {
    let mut order = Vec::with_capacity(joints.len());
    let mut state = vec![0u8; joints.len()];
    fn visit(
        index: usize,
        joints: &[Joint],
        state: &mut [u8],
        order: &mut Vec<usize>,
    ) -> Result<(), Box<dyn Error>> {
        match state[index] {
            2 => return Ok(()),
            1 => return Err("the rig's joint hierarchy has a cycle".into()),
            _ => {}
        }
        state[index] = 1;
        if let Some(parent) = joints[index].parent {
            visit(parent, joints, state, order)?;
        }
        state[index] = 2;
        order.push(index);
        Ok(())
    }
    for index in 0..joints.len() {
        visit(index, joints, &mut state, &mut order)?;
    }
    Ok(order)
}

#[path = "rig_blade.rs"]
mod blade;
#[path = "rig_body.rs"]
mod body;
#[path = "rig_clips.rs"]
mod clips;
#[path = "rig_dynamics.rs"]
mod dynamics;
#[path = "rig_eyes.rs"]
mod eyes;
#[path = "rig_grip.rs"]
mod grip;
#[path = "rig_outline.rs"]
pub(crate) mod outline;
#[path = "rig_rest.rs"]
mod rest;
#[path = "rig_stock.rs"]
mod stock;

#[cfg(test)]
#[path = "rig_model_tests.rs"]
mod tests;
