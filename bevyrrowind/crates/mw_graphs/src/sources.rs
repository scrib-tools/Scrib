//! The animation-sources manifest (`docs/specs/animation-sources.md`
//! "Import profile"): third-party clip libraries the user brings, and which
//! of their clips fill which clip slot of which graph.
//!
//! The manifest is ours (GPL) and ships in `bevyrrowind/base/animation/sources.ron`;
//! of the libraries, only the CC0 Quaternius packs ship (Git LFS,
//! `bevyrrowind/assets/animation/quaternius`); the others are the user's. The bake turns every slot into a chain
//! of optional graph clips (`slot` → `slot.alt1` → … → the slot's
//! fallback), each sourced by a candidate reference `source:clip` (see
//! [`Candidate::reference`]); `mw_bake` resolves those references to
//! `anim.cook` + `anim.retarget` products when the library file is present.
//! A slot with no candidates and a `Clip` fallback is a game-clip slot (C4: the sword's Morrowind swings):
//! its one graph clip is that reference (`WeaponOneHand@slash.strike`), optional, dropped when the set lacks it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use sf_anim::{ClipRules, ContactRules, Event, FootLock, LoopCutRules, Looping, MirrorRules, PelvisFit, PoseLimits, PoseMatch, RootMotionMode, RootMotionRules};
use sf_anim_graph::asset::{ClipFallback, ClipRef};
use sf_character::PoseOffset;

/// The manifest's VFS path (in the base folder).
pub const SOURCES_PATH: &str = "animation/sources.ron";

/// A source's license class (animation-sources.md "Sources and licenses").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[allow(non_camel_case_types)]
pub enum License {
    CC0,
    CC_BY_4_0,
    CC_BY_NC_4_0,
    CC_BY_NC_ND_4_0,
    /// Adobe's Mixamo FAQ terms: no redistribution of the files.
    MixamoTerms,
    /// CMU mocap: inside a product, never as a data pack.
    CmuTerms,
    /// Output of an NVIDIA Open Model License model (Kimodo, `MotionBricks`):
    /// local only until the owner's licence check (motion-generation.md).
    GeneratedNvidiaOpenModel,
    /// Output of `UniMate` (CC BY-NC 4.0 weights run locally, never shipped): the clips may ship
    /// (owner, DECISIONS 2026-12-02/03; motion-quality.md MQ25).
    GeneratedUniMate,
}

impl License {
    /// SPDX id (or a `LicenseRef-` for non-SPDX terms).
    pub fn tag(self) -> &'static str {
        match self {
            Self::CC0 => "CC0-1.0",
            Self::CC_BY_4_0 => "CC-BY-4.0",
            Self::CC_BY_NC_4_0 => "CC-BY-NC-4.0",
            Self::CC_BY_NC_ND_4_0 => "CC-BY-NC-ND-4.0",
            Self::MixamoTerms => "LicenseRef-Mixamo",
            Self::CmuTerms => "LicenseRef-CMU-Mocap",
            Self::GeneratedNvidiaOpenModel => "LicenseRef-generated-nvidia-open-model",
            Self::GeneratedUniMate => "LicenseRef-generated-unimate",
        }
    }

    /// Whether cooked derivatives may be shared (conservative: the NC
    /// classes and vendor terms say no until the owner decides otherwise).
    pub fn redistributable(self) -> bool {
        matches!(self, Self::CC0 | Self::CC_BY_4_0 | Self::GeneratedUniMate)
    }
}

/// A source's up axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    #[default]
    Y,
    Z,
}

/// One expected file of a source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceFile {
    /// File name in the user's library folder.
    pub name: String,
    /// SHA-256 (hex) of the file the manifest was written against.
    pub sha256: String,
    /// A [`SourceRig::Native`] file: the model whose skeleton the file is written on
    /// (`meshes/r/guar.nif`); its clips play on that skeleton only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skeleton: Option<String>,
}

/// How a source's clips reach an actor's skeleton.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceRig {
    /// Any humanoid skeleton: auto-mapped and retargeted onto the actor's (`anim.retarget`).
    #[default]
    Humanoid,
    /// Written on one game skeleton's own joints (names, hierarchy, rest; each file names it,
    /// [`SourceFile::skeleton`]): cooked straight onto that skeleton by joint name, as its own
    /// keyframe files are (`anim.cook`), no retarget; root motion from the skeleton's
    /// root-motion joint. Creature clips generated offline (MQ25).
    Native,
}

/// A reference pose: `frame` of the library file `file`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestFrom {
    /// Path under the clip-library folder (`bandai-look/d1-actions/x.bvh`).
    pub file: String,
    pub frame: u32,
}

/// One clip library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Source {
    #[serde(default)]
    pub title: String,
    pub license: License,
    /// The official page (downloads are manual).
    pub page: String,
    #[serde(default)]
    pub attribution: Option<String>,
    /// Never shared, whatever the license says.
    #[serde(default)]
    pub private_only: bool,
    pub files: Vec<SourceFile>,
    /// Source units per meter's inverse (BVH in cm: 0.01); importers with
    /// their own units (glTF, FBX) ignore it.
    #[serde(default = "one")]
    pub unit_scale: f32,
    #[serde(default)]
    pub up: Axis,
    /// The library has no root-motion bone (mocap takes: the hips are the
    /// root and the take wanders the capture volume): root motion is
    /// generated from the target pelvis after retargeting
    /// (`sf_anim::Retargeter::frames_with_root`), so every clip starts over
    /// its root facing forward.
    #[serde(default)]
    pub root_from_pelvis: bool,
    /// BVH takes whose zero pose is no usable reference (LAFAN1: every bone
    /// along one line): this frame of each take is its skeleton's rest, the
    /// pose auto-align and the retargeter start from (mocap takes open on the
    /// actor's T-pose: frame 0). `None`: the zero pose.
    #[serde(default)]
    pub rest_frame: Option<u32>,
    /// One reference pose for every take of the source (UE retarget pose,
    /// `MotionBuilder` characterization): this frame of this library file is
    /// each take's rest, whatever pose the take itself opens on (Bandai Namco:
    /// takes open mid-stride, knees bent). The file's skeleton must match the
    /// takes' (joint names, order). Wins over `rest_frame`.
    #[serde(default)]
    pub rest_from: Option<RestFrom>,
    /// Retarget-pose edits of the source rig after auto-align
    /// (`sf_character::PoseOffset`; UE5 "Edit Retarget Pose"): the relaxed
    /// posture its motion is measured from, where it differs from its rest
    /// (Kimodo walks hold the clavicles lower than its level T-pose).
    /// Empty: the auto-aligned pose.
    #[serde(default)]
    pub pose_offsets: Vec<PoseOffset>,
    /// Humanoid (retargeted, the default) or native (one skeleton per file).
    #[serde(default, skip_serializing_if = "is_default")]
    pub rig: SourceRig,
    /// Clean every candidate's feet on the target rig and reject a clip whose
    /// feet would still slide (`sf_anim` `foot_lock.rs`; BG-193: generated
    /// takes skate). Not for slots with `contacts: false` (feet resting on
    /// furniture) nor native sources (no target rig). `Some(())`: the
    /// tunables' values; a field overrides one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foot_lock: Option<FootLock>,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

fn one() -> f32 {
    1.0
}

impl Source {
    /// Whether cooked derivatives may be shared.
    pub fn redistributable(&self) -> bool {
        !self.private_only && self.license.redistributable()
    }
}

/// One candidate clip for a slot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub source: String,
    /// The clip's name in the file.
    pub clip: String,
    /// The file of the source holding it (default: the source's first).
    #[serde(default)]
    pub file: Option<String>,
    /// Seconds of the source clip to keep (long takes).
    #[serde(default)]
    pub range: Option<(f32, f32)>,
    /// Cook it mirrored on the target rig (`sf_anim` `mirror.rs`): a
    /// left-side take played as the right-side one. `Some(())` mirrors
    /// across X (left and right), `Some((axis: Z))` across another plane.
    #[serde(default)]
    pub mirror: Option<MirrorRules>,
}

impl Candidate {
    /// The graph clip reference: `source:clip`, `source:file:clip` when the
    /// file is named, `@start-end` appended for a range, `#mirror` for a
    /// mirrored candidate (`#mirror.Z` across another plane than X), so one
    /// file feeds a plain and a mirrored slot.
    pub fn reference(&self) -> String {
        let mut r = match &self.file {
            Some(f) => format!("{}:{f}:{}", self.source, self.clip),
            None => format!("{}:{}", self.source, self.clip),
        };
        if let Some((a, b)) = self.range {
            let _ = write!(r, "@{a}-{b}");
        }
        match self.mirror.map(|m| m.axis) {
            Some(sf_anim::mirror::Axis::X) => r.push_str("#mirror"),
            Some(axis) => {
                let _ = write!(r, "#mirror.{axis:?}");
            }
            None => {}
        }
        r
    }
}

/// One clip slot (action.md "Move taxonomy" names).
// A data row: each flag is authored on its own in `sources.ron` (no state machine hides in them).
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slot {
    /// The graph template it joins (`humanoid`, `first_person`, `creature`).
    pub graph: String,
    /// Library clips, first present wins; none = the slot plays its `Clip` fallback (a game clip).
    #[serde(default)]
    pub candidates: Vec<Candidate>,
    #[serde(default)]
    pub looping: Looping,
    /// How the cooked clip's root motion moves the character.
    #[serde(default = "drive")]
    pub root: RootMotionMode,
    /// Keep the root's vertical travel (climbs, mantles).
    #[serde(default)]
    pub vertical: bool,
    /// No root motion: the clip plays in place, re-based on its last frame
    /// (`RootMotionRules::anchor_end`): get-ups, which start lying wherever
    /// the body fell and end standing over the character's frame.
    #[serde(default)]
    pub in_place: bool,
    /// Root motion is the heading alone: the ground travel stays in the pose. Turns in place, whose hips sway round the
    /// spot the character stands on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub yaw_only: bool,
    /// Cut a seamless loop out of each candidate (generated takes ramp up and
    /// slow down: `sf_anim` `loop_cut.rs`). Overrides `looping`.
    #[serde(default)]
    pub loop_cut: Option<LoopCutRules>,
    /// Fit each candidate to a seat height on the target rig (`sf_anim`
    /// `pelvis_fit.rs`): the pelvis sits `target_m` above the floor at the
    /// `hub` end (`First`: exits and loops, `Last`: enters), the feet keep
    /// their contacts. Slot level: one hub per piece.
    #[serde(default)]
    pub pelvis_fit: Option<PelvisFit>,
    /// Foot contacts (default on): detected on the source and pinned by the
    /// retarget's leg IK. Off for a piece whose feet rest on furniture, not
    /// on the ground (a body lying on a bed): a still pose reads every still
    /// foot as planted (`sf_anim` `annotate.rs` known limit), and the pin
    /// would bend its legs away from the pieces it joins.
    #[serde(default = "yes")]
    pub contacts: bool,
    /// Take its source's [`Source::foot_lock`] (default on). Off for the
    /// travelling locomotion loops: they were chosen before the lock could
    /// tell a walk's low swing from a stance (it is low and slow now, BG-200),
    /// and the runtime foot lock and stride warp hold their feet.
    #[serde(default = "yes")]
    pub foot_lock: bool,
    /// This slot's foot lock instead of its source's (fields left out are the tunables' values): a fast gait's loop takes
    /// less smoothing than a standing action (a run's knee lift lasts as long as the Gaussian).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foot_lock_rule: Option<FootLock>,
    /// A straight gait's loop of one stride: both steps the same, so the body faces its travel
    /// (`ClipRules::symmetric`, BG-38).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub symmetric: bool,
    /// How far the foot lock may lower the body for this slot, meters
    /// ([`FootLock::max_drop_m`]), in place of its source's: a walk start or
    /// stop, whose leg is nearly straight at both ends of a stance. `None`:
    /// the source's value. Nothing without a foot lock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_drop_m: Option<f32>,
    /// The slot whose clip it follows and the slot whose clip follows it: the bake makes its candidates start and end in
    /// those poses, as the body they are baked for has them (a fallback included), and refuses one too far from them
    /// (`sf_anim` `pose_match.rs`). Empty: that end is left as the take has it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub starts_from: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ends_on: String,
    /// The largest gap to those poses the bake closes for this slot, meters ([`PoseLimits::max_gap_m`]). `None`: the
    /// manifest's ([`SourcesManifest::pose_match`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_gap_m: Option<f32>,
    /// Marks added to every candidate's own events (`ClipRules::events`), in the source clip's seconds: a generated
    /// take carries none, so a use clip's `attach`, `contact.<hand>`, `release` and windows (`tilt`, `sweep`) are
    /// authored here (superfargoth interaction-object-use.md "Model": clips carry timing as events).
    #[serde(default)]
    pub events: Vec<Event>,
    /// After the last candidate: another graph clip (a Morrowind group) or drop.
    #[serde(default = "drop")]
    pub fallback: ClipFallback,
}

fn yes() -> bool {
    true
}

fn drive() -> RootMotionMode {
    RootMotionMode::Drive
}

fn drop() -> ClipFallback {
    ClipFallback::Drop
}

impl Slot {
    /// The cook rules of one of its candidates, as far as the slot says them ([`SourcesManifest::candidate_rules`]: all).
    pub fn rules(&self, candidate: &Candidate) -> ClipRules {
        ClipRules {
            range: candidate.range,
            looping: self.looping,
            root_motion: RootMotionRules {
                mode: self.root,
                vertical: self.vertical,
                extract: !self.in_place,
                anchor_end: self.in_place,
                horizontal: !self.yaw_only,
                ..RootMotionRules::default()
            },
            loop_cut: self.loop_cut.clone(),
            pelvis_fit: self.pelvis_fit.clone(),
            mirror: candidate.mirror,
            symmetric: self.symmetric.then(sf_anim::Symmetric::default),
            contacts: ContactRules { enabled: self.contacts, ..ContactRules::default() },
            events: self.events.clone(),
            ..ClipRules::default()
        }
    }

    /// Its [`Self::starts_from`] and [`Self::ends_on`] as a cook rule, within `limits` but for its own [`Self::max_gap_m`].
    fn pose_match(&self, limits: PoseLimits) -> Option<PoseMatch> {
        let name = |n: &String| (!n.is_empty()).then(|| n.clone());
        let (start, end) = (name(&self.starts_from), name(&self.ends_on));
        let limits = PoseLimits { max_gap_m: self.max_gap_m.unwrap_or(limits.max_gap_m), ..limits };
        (start.is_some() || end.is_some()).then_some(PoseMatch { start, end, limits })
    }

    /// Graph clip name of candidate `i`: the slot name, then `slot.alt<i>`.
    pub fn clip_name(slot: &str, i: usize) -> String {
        if i == 0 { slot.to_owned() } else { format!("{slot}.alt{i}") }
    }
}

/// What a candidate reference resolves to.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceRef {
    pub reference: String,
    pub source: String,
    /// File name in the library folder.
    pub file: String,
    pub clip: String,
    pub rules: ClipRules,
    /// The source's [`Source::root_from_pelvis`]: the root-motion rules
    /// applied on the target after retargeting (`rules` then cooks the
    /// source with its motion left in the pose).
    pub retarget_root: Option<RootMotionRules>,
    /// A [`SourceRig::Native`] source's file: the one skeleton it cooks on (no retarget).
    pub native_skeleton: Option<String>,
}

/// The manifest.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SourcesManifest {
    pub sources: BTreeMap<String, Source>,
    pub slots: BTreeMap<String, Slot>,
    /// Retarget-pose edits of the humanoid target rig (the actor skeletons
    /// library clips land on), after auto-align: where the sources' relaxed
    /// posture lands. Empty: the auto-aligned pose.
    #[serde(default)]
    pub target_pose_offsets: Vec<PoseOffset>,
    /// What the bake may do to a take so that it joins the clips its slot names ([`Slot::starts_from`], [`Slot::ends_on`]).
    /// Needed once a slot names one.
    #[serde(default)]
    pub pose_match: Option<PoseLimits>,
}

impl SourcesManifest {
    /// The key-pose moves ([`crate::poses`]) the slots play, each once.
    pub fn poses(&self) -> BTreeSet<&str> {
        let played = self.slots.values().filter_map(|s| match &s.fallback {
            ClipFallback::Clip(reference) => crate::poses::pose_name(reference),
            ClipFallback::Drop => None,
        });
        played.collect()
    }

    /// Parses and validates: candidates name known sources and files, and
    /// one reference always means the same file, clip and cook rules.
    pub fn parse(text: &str) -> Result<Self, String> {
        let manifest: Self = ron::from_str(text).map_err(|e| format!("{SOURCES_PATH}: {e}"))?;
        manifest.references()?;
        manifest.check_poses()?;
        Ok(manifest)
    }

    /// Every [`Slot::starts_from`] and [`Slot::ends_on`] names a slot of the same graph, on a slot that has takes to match
    /// (retargeted ones), and none leads back to its own slot: its pose would depend on itself.
    fn check_poses(&self) -> Result<(), String> {
        for (name, slot) in &self.slots {
            let poses = [("starts_from", &slot.starts_from), ("ends_on", &slot.ends_on)];
            for (field, pose) in poses.into_iter().filter(|(_, p)| !p.is_empty()) {
                if self.pose_match.is_none() {
                    return Err(format!("slot {name}: {field} needs the file's `pose_match: Some((..))` block, the limits of a joined take"));
                }
                let to = self.slots.get(pose).ok_or_else(|| format!("slot {name}: {field} names no slot: {pose:?}"))?;
                if to.graph != slot.graph {
                    return Err(format!("slot {name}: {field} {pose:?} is a slot of another graph ({})", to.graph));
                }
                if slot.candidates.is_empty() || slot.candidates.iter().any(|c| self.sources.get(&c.source).is_some_and(|s| s.rig == SourceRig::Native)) {
                    return Err(format!("slot {name}: {field} needs candidates of a humanoid source"));
                }
                if self.reaches(pose, name, &mut BTreeSet::new()) {
                    return Err(format!("slot {name}: {field} {pose:?} leads back to {name}"));
                }
            }
        }
        Ok(())
    }

    /// Whether the clip of slot `from` can depend on slot `to`'s: through the poses it names or its fallback.
    fn reaches<'a>(&'a self, from: &'a str, to: &str, seen: &mut BTreeSet<&'a str>) -> bool {
        let Some(slot) = self.slots.get(from) else { return false };
        if from == to || !seen.insert(from) {
            return from == to;
        }
        let fallback = match &slot.fallback {
            ClipFallback::Clip(c) => c.as_str(),
            ClipFallback::Drop => "",
        };
        [slot.starts_from.as_str(), slot.ends_on.as_str(), fallback].into_iter().any(|n| self.reaches(n, to, seen))
    }

    /// The clip references slot `name` plays, best first: its candidates, then its fallback's (a slot's own, or a game
    /// clip by its reference).
    pub fn chain(&self, name: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        let mut at = name;
        while let Some(slot) = self.slots.get(at).filter(|_| seen.insert(at)) {
            out.extend(slot.candidates.iter().map(Candidate::reference));
            match &slot.fallback {
                ClipFallback::Clip(next) if self.slots.contains_key(next) => at = next,
                ClipFallback::Clip(game) => {
                    out.push(game.clone());
                    break;
                }
                ClipFallback::Drop => break,
            }
        }
        out
    }

    /// The manifest the content serves at [`SOURCES_PATH`] (MQ21): the shipped one is the bottom
    /// layer ([`crate::builtin_source`]), and a mod or loose file at that path replaces it, like a
    /// graph or a pose. A VFS without the file gives the shipped manifest; a file that does not
    /// parse is an error (never a silent fallback).
    pub fn from_vfs(vfs: &sf_vfs::Vfs) -> Result<Self, String> {
        let path = sf_vfs::VfsPath::new(SOURCES_PATH).map_err(|e| format!("{SOURCES_PATH}: {e}"))?;
        match vfs.read(&path) {
            Ok(bytes) => Self::parse(std::str::from_utf8(&bytes).map_err(|e| format!("{SOURCES_PATH}: {e}"))?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::shipped().cloned(),
            Err(e) => Err(format!("{SOURCES_PATH}: {e}")),
        }
    }

    /// The manifest as RON text (what a mod writes at [`SOURCES_PATH`]).
    pub fn to_ron(&self) -> String {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()).expect("the manifest serializes")
    }

    /// The shipped manifest, read once per process.
    ///
    /// # Errors
    /// The file in the base folder is missing or does not parse.
    pub fn shipped() -> Result<&'static Self, String> {
        static SHIPPED: OnceLock<Result<SourcesManifest, String>> = OnceLock::new();
        let read = || mw_base::GAME.read(SOURCES_PATH).map_err(|e| e.to_string()).and_then(|text| Self::parse(&text).map_err(|e| format!("base content {SOURCES_PATH}: {e}")));
        SHIPPED.get_or_init(read).as_ref().map_err(Clone::clone)
    }

    /// [`Self::shipped`] for tests, viewers and tools; the game and the bake read [`Self::from_vfs`].
    ///
    /// # Panics
    /// The shipped file is missing or does not parse.
    pub fn builtin() -> &'static Self {
        Self::shipped().unwrap_or_else(|e| panic!("{e}"))
    }

    /// The cook rules of a slot's candidate: [`Slot::rules`] and its
    /// source's [`Source::foot_lock`], or the slot's own [`Slot::foot_lock_rule`] (off for `contacts: false` slots, slots
    /// with `foot_lock: false` and native sources) with the slot's
    /// [`Slot::max_drop_m`], and the manifest's [`Self::pose_match`] limits with the slot's [`Slot::max_gap_m`]. An
    /// unknown source has no foot lock.
    pub fn candidate_rules(&self, slot: &Slot, candidate: &Candidate) -> ClipRules {
        let mut rules = slot.rules(candidate);
        rules.pose_match = self.pose_match.and_then(|limits| slot.pose_match(limits));
        if let Some(source) = self.sources.get(&candidate.source).filter(|s| s.rig == SourceRig::Humanoid && slot.contacts && slot.foot_lock) {
            rules.foot_lock = source.foot_lock.as_ref().map(|lock| slot.foot_lock_rule.as_ref().unwrap_or(lock).clone());
            if let (Some(lock), Some(drop)) = (&mut rules.foot_lock, slot.max_drop_m) {
                lock.max_drop_m = drop;
            }
        }
        rules
    }

    /// Every candidate reference, deduplicated, in slot order.
    pub fn references(&self) -> Result<Vec<SourceRef>, String> {
        let mut out: Vec<SourceRef> = Vec::new();
        for (name, slot) in &self.slots {
            for c in &slot.candidates {
                let source = self.sources.get(&c.source).ok_or_else(|| format!("slot {name}: unknown source {:?}", c.source))?;
                let file = match &c.file {
                    Some(f) => source.files.iter().find(|x| &x.name == f).ok_or_else(|| format!("slot {name}: {} has no file {f:?}", c.source))?,
                    None => source.files.first().ok_or_else(|| format!("source {}: no files", c.source))?,
                };
                let rules = self.candidate_rules(slot, c);
                let native = source.rig == SourceRig::Native;
                if native && file.skeleton.is_none() {
                    return Err(format!("slot {name}: native source {} file {:?} names no skeleton", c.source, file.name));
                }
                let retarget_root = (source.root_from_pelvis && !native).then(|| rules.root_motion.clone());
                let native_skeleton = if native { file.skeleton.clone() } else { None };
                let r = SourceRef {
                    reference: c.reference(),
                    source: c.source.clone(),
                    file: file.name.clone(),
                    clip: c.clip.clone(),
                    rules,
                    retarget_root,
                    native_skeleton,
                };
                match out.iter().find(|x| x.reference == r.reference) {
                    Some(x) if *x != r => return Err(format!("slot {name}: {} is used with other cook rules elsewhere", r.reference)),
                    Some(_) => {}
                    None => out.push(r),
                }
            }
        }
        Ok(out)
    }

    /// Graph `graph`'s slot chains as data clips for the graph compile (MQ21,
    /// `sf_anim_graph::steps::GraphRules::data_clips`): every slot of the manifest plays by name
    /// with no edit of the graph file, and the manifest, not the file, says which clip it is.
    /// Locomotion loops (`loco.*`) are not slot clips (they play in the movement states).
    pub fn data_clips(&self, graph: &str) -> sf_anim_graph::steps::DataClips {
        let (clips, slots) = self.graph_clips(graph);
        sf_anim_graph::steps::DataClips { clips, slot_clips: slots.into_iter().filter(|s| !s.starts_with("loco.")).collect(), names: crate::names::sent() }
    }

    /// The optional clips a graph template gets: `(clip name, clip ref)`
    /// chains per slot, and the slot names (montage `slot_clips`).
    pub fn graph_clips(&self, graph: &str) -> (Vec<(String, ClipRef)>, Vec<String>) {
        let mut clips = Vec::new();
        let mut slots = Vec::new();
        for (name, slot) in self.slots.iter().filter(|(_, s)| s.graph == graph) {
            let n = slot.candidates.len();
            if n == 0 {
                // A game-clip slot: its fallback reference is its clip; nothing else to fall to.
                if let ClipFallback::Clip(game) = &slot.fallback {
                    clips.push((name.clone(), ClipRef { source: game.clone(), optional: true, fallback: Some(ClipFallback::Drop) }));
                    slots.push(name.clone());
                }
                continue;
            }
            for (i, c) in slot.candidates.iter().enumerate() {
                let fallback = if i + 1 < n { ClipFallback::Clip(Slot::clip_name(name, i + 1)) } else { slot.fallback.clone() };
                clips.push((Slot::clip_name(name, i), ClipRef { source: c.reference(), optional: true, fallback: Some(fallback) }));
            }
            slots.push(name.clone());
        }
        (clips, slots)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_anim::HubEnd;

    #[test]
    #[allow(clippy::too_many_lines)]
    fn shipped_manifest_parses_with_the_mantle_slot() {
        let m = SourcesManifest::builtin();
        let ual1 = &m.sources["quaternius_ual1"];
        assert_eq!(ual1.license, License::CC0);
        assert!(ual1.redistributable());
        assert_eq!(ual1.files[0].sha256.len(), 64);
        assert_eq!(m.sources["quaternius_ual2"].license, License::CC0);
        let lafan1 = &m.sources["lafan1"];
        assert_eq!(lafan1.license, License::CC_BY_NC_ND_4_0);
        assert!(lafan1.private_only && !lafan1.redistributable() && lafan1.root_from_pelvis);
        assert_eq!(lafan1.rest_frame, Some(0), "LAFAN1 takes open on the actor's T-pose");
        assert!(lafan1.files.iter().all(|f| f.sha256.len() == 64));
        let slot = &m.slots["traverse.mantle.waist"];
        assert_eq!(slot.candidates[0].reference(), "quaternius_ual2:ClimbUp_1m");
        assert_eq!(slot.candidates[1].reference(), "lafan1:bvh/obstacles4_subject3.bvh:obstacles4_subject3@199.4-201.2");
        let refs = m.references().unwrap();
        let root = refs.iter().find(|r| r.reference.contains("obstacles4")).and_then(|r| r.retarget_root.clone()).unwrap();
        assert!(root.vertical && root.extract && root.mode == RootMotionMode::Progress);
        // Get-ups: in place, re-based on the last frame (no root track).
        let getup = refs.iter().find(|r| r.reference.contains("fallAndGetUp2_subject3")).and_then(|r| r.retarget_root.clone()).unwrap();
        assert!(!getup.extract && getup.anchor_end);
        assert!(refs.iter().filter(|r| r.source != "lafan1" && r.source != "generated").all(|r| r.retarget_root.is_none()));
        // Generated takes (Kimodo): root motion from the target pelvis, as LAFAN1's; the gait
        // cycles capsule-driven (`Match`), the seat pieces driving the warp's root path (`Drive`).
        let generated = |dir: &'static str| refs.iter().filter(move |r| r.source == "generated" && r.reference.contains(dir));
        assert!(generated("loco1/").all(|r| r.retarget_root.as_ref().is_some_and(|m| m.extract && m.mode == RootMotionMode::Match)));
        for dir in ["sit1/", "chairchain/", "feetchain/"] {
            assert!(generated(dir).all(|r| r.retarget_root.as_ref().is_some_and(|m| m.extract && m.mode == RootMotionMode::Drive)), "{dir}");
        }
        assert_eq!(m.slots["traverse.climb.up"].candidates[0].reference(), "quaternius_ual1:ClimbLedge");
        assert_eq!(m.slots["traverse.mantle.high"].candidates[0].reference(), "quaternius_ual2:ClimbUp_2m");
        let rules = slot.rules(&slot.candidates[0]);
        assert_eq!(rules.root_motion.mode, RootMotionMode::Progress);
        assert!(rules.root_motion.vertical && rules.root_motion.extract);
        let (clips, slots) = m.graph_clips("humanoid");
        // The slots are data: every one of the humanoid is offered, and adding one edits no test.
        assert!(m.slots.iter().filter(|(_, s)| s.graph == "humanoid").all(|(n, s)| slots.contains(n) || (s.candidates.is_empty() && s.fallback == ClipFallback::Drop)));
        // Combat slots fall back to Morrowind's groups (rolls drop).
        assert_eq!(m.slots["react.small.front"].fallback, ClipFallback::Clip("Hit1".into()));
        assert_eq!(m.slots["dodge.roll.fwd"].fallback, ClipFallback::Drop);
        // Get-ups: the UAL clip first, LaFAN1 as its alternative.
        assert_eq!(
            clips.iter().find(|(n, _)| n == "getup.prone").unwrap().1.fallback,
            Some(ClipFallback::Clip("getup.prone.alt1".into()))
        );
        // C4: the sword's swings are game-clip slots, the Morrowind part itself (no library candidate).
        let clip = |slot: &str| clips.iter().find(|(n, _)| n == slot).unwrap().1.clone();
        assert_eq!(clip("attack.sword_1h.slash"), ClipRef { source: "WeaponOneHand@slash.strike".into(), optional: true, fallback: Some(ClipFallback::Drop) });
        assert_eq!(clip("attack.sword_1h.chop.medium").source, "WeaponOneHand@chop.medium");
        assert!(clips.iter().all(|(n, _)| !n.starts_with("attack.") || !n.contains(".alt")), "no library swing");
        // A slot with neither a candidate nor a game clip joins no graph.
        let mut bare = m.clone();
        bare.slots.get_mut("attack.sword_1h.slash").unwrap().fallback = ClipFallback::Drop;
        assert!(!bare.graph_clips("humanoid").1.iter().any(|s| s == "attack.sword_1h.slash"));
    }

    #[test]
    fn a_slot_passes_its_loop_cut_to_the_cook() {
        let text = r#"(
          sources: { "g": (license: CC0, page: "", files: [(name: "w.bvh", sha256: "")]) },
          slots: { "cut": (graph: "humanoid", candidates: [(source: "g", clip: "w")], looping: Whole, loop_cut: Some((max_strides: 3))),
                   "plain": (graph: "humanoid", candidates: [(source: "g", clip: "w", range: Some((0.0, 1.0)))], looping: Whole) },
        )"#;
        let m = SourcesManifest::parse(text).unwrap();
        let slot = &m.slots["cut"];
        assert_eq!(slot.rules(&slot.candidates[0]).loop_cut, Some(LoopCutRules { max_strides: 3, ..LoopCutRules::default() }));
        let plain = &m.slots["plain"];
        assert_eq!(plain.rules(&plain.candidates[0]).loop_cut, None);
    }

    #[test]
    fn a_slot_passes_its_events_to_every_candidate() {
        let text = r#"(
          sources: { "g": (license: CC0, page: "", files: [(name: "pull.bvh", sha256: ""), (name: "idle.bvh", sha256: "")]) },
          slots: { "use.pull_out.chair": (graph: "humanoid", candidates: [(source: "g", file: Some("pull.bvh"), clip: "pull")], in_place: true,
                     events: [(time: 0.8, end: None, name: "attach", payload: ""),
                              (time: 0.9, end: Some(1.9), name: "tilt", payload: "")]),
                   "plain": (graph: "humanoid", candidates: [(source: "g", file: Some("idle.bvh"), clip: "idle")]) },
        )"#;
        let m = SourcesManifest::parse(text).unwrap();
        let slot = &m.slots["use.pull_out.chair"];
        let events = slot.rules(&slot.candidates[0]).events;
        assert_eq!(events, [Event::point(0.8, "attach"), Event::window(0.9, 1.9, "tilt")]);
        let plain = &m.slots["plain"];
        assert!(plain.rules(&plain.candidates[0]).events.is_empty());
    }

    #[test]
    fn a_slot_passes_its_pelvis_fit_and_a_candidate_its_mirror_to_the_cook() {
        let text = r#"(
          sources: { "g": (license: CC0, page: "", files: [(name: "sit.bvh", sha256: "")]) },
          slots: { "seat.enter.left": (graph: "humanoid", candidates: [(source: "g", clip: "sit")], in_place: true,
                     pelvis_fit: Some((target_m: 0.69, hub: Last))),
                   "seat.enter.right": (graph: "humanoid", candidates: [(source: "g", clip: "sit", mirror: Some(()))], in_place: true,
                     pelvis_fit: Some((target_m: 0.69, hub: Last))),
                   "seat.top": (graph: "humanoid", candidates: [(source: "g", clip: "sit", mirror: Some((axis: Z)))]) },
        )"#;
        let m = SourcesManifest::parse(text).unwrap();
        let rules = |slot: &str| m.slots[slot].rules(&m.slots[slot].candidates[0]);
        let fit = PelvisFit::new(0.69, HubEnd::Last);
        assert_eq!((rules("seat.enter.left").pelvis_fit, rules("seat.enter.left").mirror), (Some(fit.clone()), None));
        assert_eq!((rules("seat.enter.right").pelvis_fit, rules("seat.enter.right").mirror), (Some(fit), Some(MirrorRules::default())));
        assert_eq!((rules("seat.top").pelvis_fit, rules("seat.top").mirror), (None, Some(MirrorRules { axis: sf_anim::mirror::Axis::Z })));
        // One file feeds the plain and the mirrored slots: three references,
        // each resolving to the same file and clip.
        let refs = m.references().unwrap();
        let names: Vec<&str> = refs.iter().map(|r| r.reference.as_str()).collect();
        assert_eq!(names, ["g:sit", "g:sit#mirror", "g:sit#mirror.Z"]);
        assert!(refs.iter().all(|r| r.file == "sit.bvh" && r.clip == "sit"));
        let (clips, _) = m.graph_clips("humanoid");
        assert_eq!(clips.iter().find(|(n, _)| n == "seat.enter.right").unwrap().1.source, "g:sit#mirror");
        // The same mirrored candidate with another fit is another cook of one reference.
        let clash = text.replace("mirror: Some((axis: Z))", "mirror: Some(())");
        assert!(SourcesManifest::parse(&clash).unwrap_err().contains("other cook rules"));
    }

    #[test]
    fn generated_candidates_get_the_foot_lock_but_not_lying_bodies_or_travelling_loops() {
        let m = SourcesManifest::builtin();
        let rules = |slot: &str| {
            let s = &m.slots[slot];
            m.candidate_rules(s, &s.candidates[0]).foot_lock
        };
        assert_eq!(rules("seat.chair.b48.loop"), Some(FootLock::default()));
        assert_eq!(rules("life.wave"), Some(FootLock::default()));
        assert_eq!(rules("bed.lie.b52.loop"), None, "contacts: false (feet rest on the bed)");
        assert_eq!(rules("loco.walk.cycle"), None, "travelling loop: foot_lock: false");
        assert_eq!(rules("getup.prone"), None, "not a generated source");
        let own = FootLock { smooth_s: 0.0, min_run_s: 0.06, max_drop_m: 0.06, ..FootLock::default() };
        for slot in ["loco.new.walk.cycle", "loco.new.jog.cycle", "loco.new.sprint.cycle"] {
            assert_eq!(rules(slot), Some(own.clone()), "{slot}: its own foot_lock_rule");
            assert!(m.slots[slot].rules(&m.slots[slot].candidates[0]).symmetric.is_some(), "{slot}");
        }
        assert!(m.slots.iter().filter(|(name, _)| !name.starts_with("loco.new.")).all(|(_, s)| !s.symmetric && s.foot_lock_rule.is_none()));
        // The bake reads the same rules through the references.
        let r = m.references().unwrap();
        let wave = r.iter().find(|x| x.reference == m.slots["life.wave"].candidates[0].reference()).unwrap();
        assert!(wave.rules.foot_lock.is_some());
    }

    #[test]
    fn a_slot_names_the_clips_it_joins() {
        let text = r#"(
          sources: { "g": (license: CC0, page: "", files: [(name: "a.bvh", sha256: ""), (name: "b.bvh", sha256: ""), (name: "c.bvh", sha256: "")]),
                     "own": (license: CC0, page: "", rig: Native, files: [(name: "n.glb", sha256: "", skeleton: Some("x.nif"))]) },
          pose_match: Some((max_gap_m: 0.1, max_left_m: 0.02, max_slide_m: 0.01, max_residual_m: 0.03, share: 0.5, max_share: 0.7)),
          slots: { "perch": (graph: "humanoid", candidates: [(source: "g", file: Some("a.bvh"), clip: "a")], looping: Whole, fallback: Clip("Roost")),
                   "nest": (graph: "humanoid", candidates: [(source: "g", file: Some("c.bvh"), clip: "c")], fallback: Clip("perch")),
                   "hop": (graph: "humanoid", candidates: [(source: "g", file: Some("b.bvh"), clip: "b")], starts_from: "perch", ends_on: "nest", max_gap_m: Some(0.2)) },
        )"#;
        let m = SourcesManifest::parse(text).unwrap();
        let rule = |m: &SourcesManifest, slot: &str| m.candidate_rules(&m.slots[slot], &m.slots[slot].candidates[0]).pose_match;
        let joins = |limits| Some(PoseMatch { start: Some("perch".into()), end: Some("nest".into()), limits });
        // The manifest's limits are every slot's, but for the gap a slot sets itself.
        let limits = PoseLimits { max_gap_m: 0.1, max_left_m: 0.02, max_slide_m: 0.01, max_residual_m: 0.03, share: 0.5, max_share: 0.7 };
        assert_eq!(rule(&m, "hop"), joins(PoseLimits { max_gap_m: 0.2, ..limits }));
        assert_eq!(rule(&SourcesManifest::parse(&text.replace(", max_gap_m: Some(0.2)", "")).unwrap(), "hop"), joins(limits));
        assert_eq!(rule(&m, "perch"), None, "no line, no rule");
        assert_eq!(m.chain("nest"), ["g:c.bvh:c", "g:a.bvh:a", "Roost"], "the fallback's own chain, then its game clip");
        assert_eq!(SourcesManifest::parse(&m.to_ron()).unwrap(), m);

        let fails = |from: &str, to: &str| SourcesManifest::parse(&text.replace(from, to)).unwrap_err();
        assert!(fails("ends_on: \"nest\"", "ends_on: \"nets\"").contains("names no slot"));
        assert!(fails("max_gap_m: 0.1", "max_gap: 0.1").contains("max_gap"), "a typo is no limit");
        assert!(fails("share: 0.5, ", "").contains("share"), "nor is a limit left out");
        assert!(fails("pose_match: Some(", "target_pose_offsets: [], // ").contains("pose_match"), "a joined take needs the limits");
        assert!(fails("looping: Whole,", "looping: Whole, starts_from: \"hop\",").contains("leads back"));
        assert!(fails("fallback: Clip(\"Roost\")", "fallback: Clip(\"hop\")").contains("leads back"), "through a fallback too");
        assert!(fails("(source: \"g\", file: Some(\"b.bvh\"), clip: \"b\")", "(source: \"own\", clip: \"b\")").contains("humanoid source"));
    }

    #[test]
    fn a_slot_asks_for_its_own_body_drop() {
        let text = r#"(
          sources: { "g": (license: CC0, page: "", foot_lock: Some((plant_m: 0.04)), files: [(name: "a.bvh", sha256: ""), (name: "b.bvh", sha256: "")]),
                     "plain": (license: CC0, page: "", files: [(name: "c.bvh", sha256: "")]) },
          slots: { "stop": (graph: "humanoid", candidates: [(source: "g", file: Some("a.bvh"), clip: "a"), (source: "plain", clip: "c")], max_drop_m: Some(0.06)),
                   "wave": (graph: "humanoid", candidates: [(source: "g", file: Some("b.bvh"), clip: "b")]) },
        )"#;
        let m = SourcesManifest::parse(text).unwrap();
        let lock = |slot: &str, i: usize| m.candidate_rules(&m.slots[slot], &m.slots[slot].candidates[i]).foot_lock;
        let source = FootLock { plant_m: 0.04, ..FootLock::default() };
        assert_eq!(lock("stop", 0), Some(FootLock { max_drop_m: 0.06, ..source.clone() }), "only the drop is the slot's");
        assert_eq!(lock("stop", 1), None, "no foot lock to lower the body for");
        assert_eq!(lock("wave", 0), Some(source), "the source's alone");
        assert_eq!(SourcesManifest::parse(&m.to_ron()).unwrap(), m);
    }

    #[test]
    fn candidates_chain_and_references_stay_consistent() {
        let text = r#"(
          sources: { "a": (license: CC_BY_NC_4_0, page: "", files: [(name: "a.glb", sha256: "")]),
                     "b": (license: CC0, page: "", private_only: true, files: [(name: "b1.bvh", sha256: ""), (name: "b2.bvh", sha256: "")]) },
          slots: { "loco.walk.fwd": (graph: "humanoid", candidates: [(source: "a", clip: "Walk"), (source: "b", file: Some("b2.bvh"), clip: "Take", range: Some((1.0, 2.5)))],
                     looping: Whole, root: Match, fallback: Clip("WalkForward")) },
        )"#;
        let m = SourcesManifest::parse(text).unwrap();
        assert!(!m.sources["a"].redistributable() && !m.sources["b"].redistributable());
        let refs = m.references().unwrap();
        assert_eq!(refs[1].reference, "b:b2.bvh:Take@1-2.5");
        assert_eq!(refs[1].file, "b2.bvh");
        let (clips, _) = m.graph_clips("humanoid");
        assert_eq!(clips[0].0, "loco.walk.fwd");
        assert_eq!(clips[0].1.fallback, Some(ClipFallback::Clip("loco.walk.fwd.alt1".into())));
        assert_eq!(clips[1].1.fallback, Some(ClipFallback::Clip("WalkForward".into())));
        assert!(m.graph_clips("creature").0.is_empty());

        let bad = text.replace("(source: \"b\", file", "(source: \"a\", clip: \"Walk\", range: Some((0.0, 1.0))), (source: \"b\", file");
        assert!(SourcesManifest::parse(&bad).is_ok(), "a different range is a different reference");
        let clash = r#"(sources: { "a": (license: CC0, page: "", files: [(name: "a.glb", sha256: "")]) },
          slots: { "x": (graph: "humanoid", candidates: [(source: "a", clip: "C")]),
                   "y": (graph: "humanoid", candidates: [(source: "a", clip: "C")], vertical: true) })"#;
        assert!(SourcesManifest::parse(clash).unwrap_err().contains("other cook rules"));
        assert!(SourcesManifest::parse(&text.replace("source: \"a\"", "source: \"zz\"")).is_err());
    }
}
