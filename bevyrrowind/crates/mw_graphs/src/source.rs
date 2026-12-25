//! Clip references → cooked clips for one skeleton: the `CompileSource`
//! the validator and the headless simulation compile against.

use std::collections::HashMap;
use std::sync::Arc;

use mw_anim::{Animation, Group};
use sf_anim::{AdditiveBase, Clip, ClipRules, CookSettings, Looping, RigProfile, RootMotionRules, Skeleton, cook_clip};
use sf_anim_graph::asset::GraphAsset;
use sf_anim_graph::{CompileSource, CompiledGraph};
use sf_bake::ProductKey;
use sf_character::{HumanoidBone, RigMap};

/// A humanoid skeleton and its animation files, highest priority first
/// (female and beast files layer over the male one, as the original engine
/// loads them).
#[derive(Clone, Copy, Debug)]
pub struct HumanoidSet {
    pub name: &'static str,
    pub skeleton: &'static str,
    pub animations: &'static [&'static str],
    pub first_person: bool,
}

/// The four humanoid skeletons.
pub const HUMANOID_SETS: [HumanoidSet; 4] = [
    HumanoidSet { name: "male", skeleton: "meshes/base_anim.nif", animations: &["meshes/xbase_anim.kf"], first_person: false },
    HumanoidSet {
        name: "female",
        skeleton: "meshes/base_anim_female.nif",
        animations: &["meshes/xbase_anim_female.kf", "meshes/xbase_anim.kf"],
        first_person: false,
    },
    HumanoidSet { name: "beast", skeleton: "meshes/base_animkna.nif", animations: &["meshes/xbase_animkna.kf"], first_person: false },
    HumanoidSet { name: "first_person", skeleton: "meshes/base_anim.1st.nif", animations: &["meshes/xbase_anim.1st.kf"], first_person: true },
];

/// The animation files of a creature model (`r\Guar.NIF` → `meshes/r/guar.nif`),
/// highest priority first: its `x<name>.kf` (or `x<name>.nif`) when present,
/// the model's own keyframes, and for biped creatures (CREA flag `Biped`)
/// the humanoid `xbase_anim.kf` under them, as the original engine layers
/// them (dremora, golden saints, liches and skeletons carry few or no groups
/// of their own). `exists` says whether a VFS path exists. Returns the model
/// path and the files.
pub fn creature_animations(model: &str, biped: bool, exists: impl Fn(&str) -> bool) -> (String, Vec<String>) {
    let path = format!("meshes/{}", model.replace('\\', "/")).to_ascii_lowercase();
    let (dir, file) = path.rsplit_once('/').map_or(("", path.as_str()), |(d, f)| (d, f));
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    let mut out = Vec::new();
    for x in [format!("{dir}/x{stem}.kf"), format!("{dir}/x{stem}.nif")] {
        if exists(&x) {
            out.push(x);
            break;
        }
    }
    out.push(path.clone());
    if biped {
        out.push(HUMANOID_SETS[0].animations[0].to_owned());
    }
    (path, out)
}

/// A reference resolved: file index, group, and the part of it (range, accent base).
type Resolved<'a> = (usize, &'a Group, Option<ClipPart>);

/// A part of a group (a loop part, a section, an attack part): its range, group seconds, and for an accent the
/// additive base time ([`attack_part`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipPart {
    pub range: (f32, f32),
    /// An accent's base pose time: the part cooks additive over it (`AdditiveBase::Time`).
    pub base: Option<f32>,
}

impl ClipPart {
    /// The cook rules of this part of group `group`.
    pub fn rules(self, group: &str, part: &str) -> ClipRules {
        match self.base {
            // A one-frame pose over another: no root motion (the upper-body mask drops the root anyway).
            Some(t) => ClipRules {
                range: Some(self.range),
                looping: Looping::Once,
                root_motion: RootMotionRules { extract: false, ..RootMotionRules::default() },
                additive: Some(AdditiveBase::Time(t)),
                ..ClipRules::default()
            },
            None => ClipRules { range: Some(self.range), looping: Looping::Once, root_motion: mw_anim::root_motion_rules(group, Some(part)), distance: mw_anim::distance_rules(group, part), ..ClipRules::default() },
        }
    }
}

/// `Group@offset35`: the one frame 35 % into the group, additive over the group's first (a reaction as an offset pose).
pub fn offset_part(duration: f32, part: &str) -> Option<ClipPart> {
    let percent: u8 = part.strip_prefix("offset")?.parse().ok().filter(|p| *p <= 100)?;
    let at = duration * f32::from(percent) / 100.0;
    Some(ClipPart { range: (at, at), base: Some(0.0) })
}

/// The sub-parts [`attack_part`] cuts from an attack section (`<section>.<sub>`).
pub const ATTACK_SUBPARTS: [&str; 9] = ["strike", "small", "medium", "large", "antic", "over", "draw", "hold", "loose"];

/// An attack part cut from a section's keys (`AN33`, `AN34b`; combat-clips.md "Morrowind attack clips"):
/// `slash.strike` = `Slash Start`..`Slash Hit`; `slash.small` / `.medium` / `.large` = that follow-through
/// (`Small Follow Start`..`Stop`), or the unsized `Follow Start`..`Stop` when the section has no sizes. A move plays
/// the strike then one follow: `OpenMW` jumps from `Hit` to the follow chosen by strength (`character.cpp` 1794-1808
/// @ `4e718b5`). The accents are one-frame additive poses: `slash.antic` = the `Max Attack` pose over the `Start`
/// pose, `slash.over` = the `Hit` pose over the `Max Attack` pose. A section with a `Release` key (C8b) is bent, held
/// and let go: `shoot.draw` = `Shoot Start`..`Max Attack`, `shoot.hold` = the one frame at `Max Attack`, `shoot.loose` =
/// `Max Attack`..the section's end. `None` when the section or its keys are missing.
pub fn attack_part(group: &Group, part: &str) -> Option<ClipPart> {
    use mw_anim::events::{ATTACK_CHARGE, ATTACK_FOLLOW, ATTACK_HIT, ATTACK_RELEASE};
    let (section, sub) = part.split_once('.')?;
    let sec = group.section(section)?;
    let inside = |t: f32| t >= sec.start - 1e-4 && t <= sec.stop + 1e-4;
    let key = |name: &str| group.events.iter().find(|e| e.name == name && e.payload == section && inside(e.time));
    let hit = key(ATTACK_HIT).map(|e| e.time);
    let max_attack = key(ATTACK_CHARGE).and_then(|e| e.end);
    // What `Max Attack` splits in a section that lets something go.
    let bent = || max_attack.filter(|&m| m >= sec.start && key(ATTACK_RELEASE).is_some_and(|r| r.time >= m));
    let follow = |payload: &str| {
        group.events.iter().find(|e| e.name == ATTACK_FOLLOW && e.payload == payload && inside(e.time)).and_then(|e| Some((e.time, e.end?)))
    };
    let plain = |range| ClipPart { range, base: None };
    let accent = |pose: f32, base: f32| ClipPart { range: (pose, pose), base: Some(base) };
    match sub {
        "strike" => hit.filter(|&h| h > sec.start).map(|h| plain((sec.start, h))),
        "small" | "medium" | "large" => follow(&format!("{section} {sub}")).or_else(|| follow(section)).map(plain),
        "antic" => max_attack.filter(|&m| m >= sec.start).map(|m| accent(m, sec.start)),
        "over" => max_attack.zip(hit).filter(|&(m, h)| h >= m).map(|(m, h)| accent(h, m)),
        "draw" => bent().map(|m| plain((sec.start, m))),
        "hold" => bent().map(|m| plain((m, m))),
        "loose" => bent().filter(|&m| m < sec.stop).map(|m| plain((m, sec.stop))),
        _ => None,
    }
}

/// One skeleton with its animation groups: resolves the graph templates'
/// clip references (`Group`, `Group@section`, `Group@head`, `Group@tail`)
/// and cooks them.
pub struct AnimSet {
    pub name: String,
    pub skeleton: Skeleton,
    /// Humanoid skeletons: the rig map (`JointRef::Rig` names are VRM bones).
    pub rig: Option<RigMap>,
    pub profile: Option<RigProfile>,
    /// `(file, animation)` in priority order.
    pub animations: Vec<(String, Animation)>,
    groups: Vec<(usize, Group)>,
    cooked: HashMap<String, Arc<Clip>>,
    settings: CookSettings,
}

impl AnimSet {
    pub fn new(name: impl Into<String>, skeleton: Skeleton, animations: Vec<(String, Animation)>) -> Self {
        let mut groups: Vec<(usize, Group)> = Vec::new();
        for (i, (_, a)) in animations.iter().enumerate() {
            for g in a.groups() {
                // Earlier files win (layering).
                if !groups.iter().any(|(_, h)| h.name.eq_ignore_ascii_case(&g.name)) {
                    groups.push((i, g));
                }
            }
        }
        Self { name: name.into(), skeleton, rig: None, profile: None, animations, groups, cooked: HashMap::new(), settings: CookSettings::default() }
    }

    /// Adds the humanoid rig map (`mw_anim::rig::humanoid`).
    #[must_use]
    pub fn with_humanoid_rig(mut self) -> Self {
        if let Ok(rig) = mw_anim::rig::humanoid(&self.skeleton) {
            self.profile = rig.map.profile(&self.skeleton).ok();
            self.rig = Some(rig.map);
        }
        self
    }

    /// Group names, in file order.
    pub fn group_names(&self) -> impl Iterator<Item = &str> {
        self.groups.iter().map(|(_, g)| g.name.as_str())
    }

    pub fn group(&self, name: &str) -> Option<&Group> {
        self.groups.iter().find(|(_, g)| g.name.eq_ignore_ascii_case(name)).map(|(_, g)| g)
    }

    fn resolve(&self, reference: &str) -> Result<Resolved<'_>, String> {
        let (group, part) = reference.split_once('@').map_or((reference, None), |(g, p)| (g, Some(p)));
        let (file, g) = self.groups.iter().find(|(_, g)| g.name.eq_ignore_ascii_case(group)).ok_or_else(|| format!("no group {group:?}"))?;
        let range = match part {
            None => None,
            Some(p @ ("head" | "tail")) => Some(ClipPart { range: g.loop_part(p).ok_or_else(|| format!("{group} has no loop {p}"))?, base: None }),
            Some(p) if p.contains('.') => Some(attack_part(g, p).ok_or_else(|| format!("{group} has no {p:?} attack part"))?),
            Some(p) if let Some(offset) = offset_part(g.duration(), p) => Some(offset),
            Some(s) => {
                let sec = g.section(s).ok_or_else(|| format!("{group} has no {s:?} section"))?;
                Some(ClipPart { range: (sec.start, sec.stop), base: None })
            }
        };
        Ok((*file, g, range))
    }

    /// The cooked clip a reference names (cached).
    pub fn cooked(&mut self, reference: &str) -> Result<Arc<Clip>, String> {
        if let Some(c) = self.cooked.get(reference) {
            return Ok(c.clone());
        }
        if let Some(name) = crate::poses::pose_name(reference) {
            return self.cooked_pose(reference, name);
        }
        let (file, group, range) = self.resolve(reference)?;
        let animation = &self.animations[file].1;
        let mut source = animation.source_clip(group);
        reference.clone_into(&mut source.name);
        let part = reference.split_once('@').map_or("", |(_, p)| p);
        let rules = range.map_or_else(|| mw_anim::clip_rules(group), |r| r.rules(&group.name, part));
        let clip = Arc::new(cook_clip(&self.skeleton, &source, &rules, &self.settings).map_err(|e| format!("{reference}: {e}"))?);
        self.cooked.insert(reference.to_owned(), clip.clone());
        Ok(clip)
    }

    /// A shipped key-pose move (`pose:<name>`, [`crate::poses`]) on this skeleton, its bases cooked from its groups.
    fn cooked_pose(&mut self, reference: &str, name: &str) -> Result<Arc<Clip>, String> {
        let text = crate::poses::builtin_pose(name).ok_or_else(|| format!("no key-pose move {name:?}"))?;
        let seq = crate::poses::parse_pose(&text).map_err(|e| format!("{reference}: {e}"))?;
        let mut bases = HashMap::new();
        for b in crate::poses::base_clips(&seq) {
            if let Ok(c) = self.cooked(b) {
                bases.insert(b.to_owned(), c);
            }
        }
        let skeleton = self.skeleton.clone();
        let clip = Arc::new(crate::poses::cook_pose(&seq, reference, &skeleton, &|b| bases.get(b).cloned())?);
        self.cooked.insert(reference.to_owned(), clip.clone());
        Ok(clip)
    }

    /// Adds a clip cooked elsewhere under `reference`: a library clip (`source:file:clip`),
    /// which the bake retargets (`mw_bake::anim::cook_library_clip`), so graphs naming it
    /// resolve in headless runs.
    pub fn insert_cooked(&mut self, reference: impl Into<String>, clip: Arc<Clip>) {
        self.cooked.insert(reference.into(), clip);
    }

    /// The clips of a compiled graph, in its clip-slot order (for a `Binding`).
    pub fn binding_clips(&mut self, graph: &CompiledGraph) -> Result<Vec<Arc<Clip>>, String> {
        graph.clips.iter().map(|c| self.cooked(&c.reference)).collect()
    }

    /// Compiles a graph asset for this skeleton.
    pub fn compile(&mut self, name: &str, asset: &GraphAsset) -> Result<CompiledGraph, String> {
        let skeleton = self.skeleton.clone();
        sf_anim_graph::compile(name, asset, &skeleton, self).map_err(|e| e.to_string())
    }
}

impl CompileSource for AnimSet {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, Clip), String> {
        let clip = self.cooked(reference)?;
        Ok((ProductKey::new("anim.cook", format!("{}#{reference}", self.name)), (*clip).clone()))
    }

    fn available(&mut self, reference: &str) -> Result<bool, String> {
        let pose = crate::poses::pose_name(reference).is_some_and(|n| crate::poses::builtin_pose(n).is_some());
        Ok(pose || self.cooked.contains_key(reference) || self.resolve(reference).is_ok())
    }

    fn subgraph(&mut self, path: &str) -> Result<GraphAsset, String> {
        Err(format!("no subgraph {path:?}: Morrowind templates are single files"))
    }

    /// A humanoid bone through the humanoid map; a creature's `hips` from its profile, as the bake maps it.
    fn rig_joint(&self, rig: &str) -> Option<String> {
        let Some(map) = &self.rig else {
            let profile = self.profile.as_ref().filter(|_| rig == "hips")?;
            return mw_anim::rig::creature_hips(&self.skeleton, profile).map(str::to_owned);
        };
        map.joint(HumanoidBone::from_name(rig)?).map(str::to_owned)
    }

    fn profile(&mut self) -> Result<Option<RigProfile>, String> {
        Ok(self.profile.clone())
    }
}
