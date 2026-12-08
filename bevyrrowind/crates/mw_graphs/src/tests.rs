use std::collections::HashMap;

use sf_anim_graph::asset::{ConditionSpec, parse_graph};
use sf_anim_graph::{SlotStart, slot::LOOP_FOREVER};

use crate::build::{self, Template, params as p};
use crate::script::{GroupRequest, GroupStart, SCRIPT_PRIORITY};

/// The shipped RON is the builder's output. `MW_GRAPHS_BLESS=1` rewrites it.
#[test]
fn shipped_graphs_match_the_builder() {
    let dir = mw_base::GAME.dir().unwrap();
    for t in Template::ALL {
        let text = build::to_ron(&build::asset(t));
        if std::env::var_os("MW_GRAPHS_BLESS").is_some() {
            std::fs::write(dir.join(t.path()), &text).unwrap();
            continue;
        }
        let shipped = crate::builtin(t).replace("\r\n", "\n");
        let at = shipped.bytes().zip(text.bytes()).position(|(a, b)| a != b).unwrap_or(shipped.len().min(text.len()));
        assert!(
            shipped == text,
            "{}: stale at byte {at} ({} vs {} bytes): {:?} vs {:?}; rerun with MW_GRAPHS_BLESS=1",
            t.path(),
            shipped.len(),
            text.len(),
            &shipped[at.saturating_sub(40)..(at + 40).min(shipped.len())],
            &text[at.saturating_sub(40)..(at + 40).min(text.len())]
        );
        assert_eq!(parse_graph(&shipped).unwrap(), build::asset(t), "{}: round trip", t.path());
    }
}

fn holds(c: &ConditionSpec, v: &HashMap<&str, f32>) -> bool {
    match c {
        ConditionSpec::IsTrue(n) => v[n.as_str()] > 0.5,
        ConditionSpec::IsFalse(n) => v[n.as_str()] <= 0.5,
        ConditionSpec::Greater(n, x) => v[n.as_str()] > *x,
        ConditionSpec::Less(n, x) => v[n.as_str()] < *x,
        other => panic!("unexpected movement condition {other:?}"),
    }
}

/// Exactly one movement state matches every parameter combination, so the
/// machine always knows where to go and never flip-flops.
#[test]
fn movement_conditions_are_exclusive_and_complete() {
    for t in Template::ALL {
        for (turns, turn, clip) in [(&[][..], -1.0, 0.0), (&[], 0.0, 0.0), (&[], 1.0, 0.0)]
            .into_iter()
            .chain([-1.0, 0.0, 1.0].into_iter().flat_map(|turn| (0..=4u8).map(move |c| (&[0usize, 1, 2, 3][..], turn, f32::from(c)))))
        {
            let moves = build::movement_conditions(t, turns);
            for bits in 0..128u32 {
                let b = |i: u32| if bits & (1 << i) != 0 { 1.0 } else { 0.0 };
                let v: HashMap<&str, f32> =
                    [(p::MOVING, b(0)), (p::RUNNING, b(1)), (p::SNEAKING, b(2)), (p::SWIMMING, b(3)), (p::ON_GROUND, b(4)), (p::JUMPING, b(5)), (p::STRAFING, b(6)), (p::TURN, turn), (p::TURN_CLIP, clip)].into();
                let hits: Vec<&str> = moves.iter().filter(|(_, when)| when.iter().all(|c| holds(c, &v))).map(|(s, _)| *s).collect();
                assert_eq!(hits.len(), 1, "{t:?} {v:?}: {hits:?}");
            }
        }
    }
}

#[test]
fn play_and_loop_group_map_onto_slot_requests() {
    let clip = Some((0.5, 2.0));
    let r = GroupRequest::play("Idle3", 0).slot_request(sf_anim_graph::MontageClip::Bound(0), clip);
    assert_eq!((r.start, r.loops, r.from, r.priority), (SlotStart::Queue, 0, 0.0, SCRIPT_PRIORITY));
    let r = GroupRequest::play("Idle3", 1).slot_request(sf_anim_graph::MontageClip::Bound(0), clip);
    assert_eq!((r.start, r.from), (SlotStart::Interrupt, 0.0));
    let r = GroupRequest::looped("Idle3", 3, 2).slot_request(sf_anim_graph::MontageClip::Bound(0), clip);
    assert_eq!((r.start, r.loops), (SlotStart::Interrupt, 2));
    assert!((r.from - 0.5).abs() < 1e-6);
    assert_eq!(GroupStart::from_flag(7), GroupStart::Queued);
    assert_ne!(GroupRequest::looped("x", 0, 0).slot_request(sf_anim_graph::MontageClip::Bound(0), clip).loops, LOOP_FOREVER);
}

/// `mw_actors` recipes name the shipped paths.
#[test]
fn actor_config_names_the_shipped_graphs() {
    let c = mw_actors::ActorConfig::default();
    assert_eq!(c.humanoid_graph.as_str(), Template::Humanoid.path());
    assert_eq!(c.first_person_graph.as_str(), Template::FirstPerson.path());
    assert_eq!(c.creature_graph.as_str(), Template::Creature.path());
}

/// The builtin layer serves every template at its `ActorConfig` path, and a
/// mod layer mounted above it wins (everything is a mod).
#[test]
fn builtin_layer_resolves_and_mods_override() {
    use sf_vfs::{MemSource, Vfs, VfsPath};
    let path = VfsPath::new(Template::Humanoid.path()).unwrap();
    let vfs = Vfs::builder().mount(crate::builtin_source()).build();
    for t in Template::ALL {
        assert_eq!(vfs.read(&VfsPath::new(t.path()).unwrap()).unwrap(), crate::builtin(t).as_bytes());
    }
    let modded = Vfs::builder().mount(crate::builtin_source()).mount(MemSource::new("mod").with(Template::Humanoid.path(), "patched")).build();
    assert_eq!(modded.read(&path).unwrap(), b"patched");
}

/// Gameplay glue: the wielded weapon type and readiness pick the `stance` parameter.
#[test]
fn stance_of_weapon() {
    use sf_character::Readiness::{Drawn, Sheathed};
    use tes3::esp::WeaponType as W;

    use crate::Stance as S;
    assert_eq!(S::of_weapon(Sheathed, Some(W::LongBladeTwoClose)), S::None);
    assert_eq!(S::of_weapon(Drawn, None), S::HandToHand);
    for (w, s) in [
        (W::ShortBladeOneHand, S::OneHand),
        (W::LongBladeOneHand, S::OneHand),
        (W::BluntOneHand, S::OneHand),
        (W::AxeOneHand, S::OneHand),
        (W::MarksmanBow, S::OneHand),
        (W::MarksmanThrown, S::OneHand),
        (W::LongBladeTwoClose, S::TwoClose),
        (W::BluntTwoClose, S::TwoClose),
        (W::AxeTwoHand, S::TwoClose),
        (W::BluntTwoWide, S::TwoWide),
        (W::SpearTwoWide, S::TwoWide),
        (W::MarksmanCrossbow, S::Crossbow),
        (W::Arrow, S::HandToHand),
    ] {
        assert_eq!(S::of_weapon(Drawn, Some(w)), s, "{w:?}");
    }
}

/// Humanoids loop `Torch` on the left arm, weighted by `torch`, between the
/// `upper` slot (weapon actions) and the `full` slot (scripted groups).
#[test]
fn torch_arm_layers_over_weapon_actions_and_under_scripted_groups() {
    use sf_anim_graph::asset::{LayerMode, NodeSpec, ValueSpec};
    for t in [Template::Humanoid, Template::FirstPerson] {
        let a = build::asset(t);
        assert!(a.params.iter().any(|q| q.name == p::TORCH), "{t:?}");
        assert!(a.masks.contains_key("left_arm"), "{t:?}");
        let NodeSpec::Slot { input, .. } = &a.nodes["full_slot"] else { panic!("{t:?}: full slot") };
        assert_eq!(input, "torch_layer", "{t:?}");
        let NodeSpec::LayeredPerBone { base, layers } = &a.nodes["torch_layer"] else { panic!("{t:?}: torch layer") };
        assert_eq!(base, "upper_slot", "{t:?}");
        let [layer] = layers.as_slice() else { panic!("{t:?}: one layer") };
        assert!(layer.mode == LayerMode::Override && layer.mask.as_deref() == Some("left_arm"));
        assert_eq!(layer.weight, ValueSpec::Param(p::TORCH.into()));
        let NodeSpec::Clip { clip, looping, .. } = &a.nodes[&layer.node] else { panic!("{t:?}: torch clip") };
        assert!(clip == "Torch" && *looping == Some(true) && a.clips["Torch"].optional, "{t:?}");
    }
    let creature = build::asset(Template::Creature);
    assert!(!creature.nodes.contains_key("torch_layer") && !creature.params.iter().any(|q| q.name == p::TORCH));
}

/// Lock-on strafe (combat.md CB-2): locked on, walk and run keep Morrowind's 4-way
/// directional sets (owner, live 2026-10-27: the UAL strafe loops leaned back and felt slow).
/// The shipped manifest has no `loco.*` strafe slots, so no template gets the strafe states;
/// the humanoid's `strafing` parameter only fades the gait set to those directional sets.
#[test]
fn locked_strafing_plays_the_morrowind_directional_sets() {
    use sf_anim_graph::asset::{NodeSpec, ValueSpec};
    let a = build::asset(Template::Humanoid);
    for (state, base) in [("walk", "Walk"), ("run", "Run")] {
        let NodeSpec::Blend { b, alpha, .. } = &a.nodes[&format!("{state}.none")] else { panic!("{state}: gait / locked blend") };
        assert_eq!(*alpha, ValueSpec::Param(p::STRAFING.into()), "{state}: locked on = 1");
        let NodeSpec::BlendSpace2D { samples, .. } = &a.nodes[b] else { panic!("{state}: Morrowind set") };
        let mut clips: Vec<String> = samples.iter().map(|s| s.clip.clone()).collect();
        clips.sort_unstable();
        let mut want = ["Back", "Forward", "Left", "Right"].map(|d| format!("{base}{d}"));
        want.sort_unstable();
        assert_eq!(clips, want, "{state}");
    }
    for t in [Template::Humanoid, Template::FirstPerson, Template::Creature] {
        let a = build::asset(t);
        assert_eq!(a.params.iter().any(|q| q.name == p::STRAFING), t == Template::Humanoid, "{t:?}");
        assert!(!a.nodes.keys().any(|n| n.contains(".locked")), "{t:?}");
        assert!(!a.clips.keys().any(|c| c.starts_with("loco.") && !build::gaits::is_gait_clip(c)), "{t:?}: no strafe slots");
    }
}

/// The gait set (A3): walk and run of the base-set stances (sheathed, spell) play one 1D
/// blend over `speed` of the manifest's walk / jog / sprint loops at the gait speeds, in one
/// sync group across both states, `SpeedMatch` clamped to 0.8-1.25 on its lanes; weapon
/// stances, sneak and swim keep the Morrowind sets; first person and creatures have none.
#[test]
fn free_movement_plays_the_synced_gait_set_on_speed() {
    use sf_anim_graph::asset::{NodeSpec, ValueSpec};
    let a = build::asset(Template::Humanoid);
    let want: Vec<(String, f32)> = vec![("loco.walk.cycle".into(), 1.6), ("loco.jog.cycle".into(), 4.5), ("loco.sprint.cycle".into(), 7.0)];
    let mut sets = 0;
    for (name, node) in &a.nodes {
        let NodeSpec::BlendSpace1D { x, samples, sync, rate_clamp, .. } = node else { continue };
        sets += 1;
        assert!(["walk.none.gait", "run.none.gait", "walk.spell.lower.gait", "run.spell.lower.gait"].contains(&name.as_str()), "{name}");
        assert_eq!(*x, ValueSpec::Param(p::SPEED.into()), "{name}");
        assert_eq!(samples.iter().map(|s| (s.clip.clone(), s.at)).collect::<Vec<_>>(), want, "{name}");
        assert_eq!(sync.as_ref().map(|s| s.group.as_str()), Some(build::gaits::SYNC_GROUP), "{name}");
        assert_eq!(*rate_clamp, Some((0.8, 1.25)), "{name}");
    }
    assert_eq!(sets, 4);
    // The slots: optional, the loop cut at its defaults, dropped without the library.
    for (clip, _) in &want {
        let r = &a.clips[clip];
        assert!(r.optional && r.fallback == Some(sf_anim_graph::asset::ClipFallback::Drop), "{clip}");
        let slot = &crate::sources::SourcesManifest::builtin().slots[clip];
        let rules = slot.rules(&slot.candidates[0]);
        assert_eq!(rules.loop_cut, Some(sf_anim::LoopCutRules::default()), "{clip}");
        assert_eq!(rules.root_motion.mode, sf_anim::RootMotionMode::Match, "{clip}: capsule-driven, the take's heading drift is not applied");
    }
    for weapon in ["walk.1h", "run.2c", "walk.hh", "run.crossbow.lower", "sneak.none"] {
        assert!(matches!(a.nodes[weapon], NodeSpec::BlendSpace2D { .. }), "{weapon}: Morrowind set");
    }
    assert!(a.params.iter().any(|q| q.name == p::SPEED));
    for t in [Template::FirstPerson, Template::Creature] {
        let a = build::asset(t);
        assert!(!a.nodes.values().any(|n| matches!(n, NodeSpec::BlendSpace1D { .. })) && !a.params.iter().any(|q| q.name == p::SPEED), "{t:?}");
    }
    // The gait speeds are sf_action's walk, run and sprint (the same literals).
    let g = sf_action::GaitTable::default();
    #[allow(clippy::float_cmp)]
    let same = build::gaits::SET.map(|(_, at)| at) == [g.walk.forward, g.run.forward, g.sprint.forward];
    assert!(same, "gait speeds");
}

/// The style seam (ROADMAP 3.4d): `loco.<style>.<gait>.<part>` first, else the base set's
/// `loco.<gait>.<part>`, else nothing; only slots of the asked graph with candidates count.
#[test]
fn gait_slots_look_up_the_style_then_the_base_set() {
    use crate::sources::SourcesManifest;
    let text = r#"(
      sources: { "g": (license: CC0, page: "", files: [(name: "a.bvh", sha256: "")]) },
      slots: {
        "loco.walk.cycle": (graph: "humanoid", candidates: [(source: "g", clip: "w")]),
        "loco.jog.cycle": (graph: "humanoid", candidates: [(source: "g", clip: "j")]),
        "loco.tired.walk.cycle": (graph: "humanoid", candidates: [(source: "g", clip: "tw")]),
        "loco.tired.jog.cycle": (graph: "humanoid", candidates: []),
        "loco.sprint.cycle": (graph: "creature", candidates: [(source: "g", clip: "s")]),
      },
    )"#;
    let m = SourcesManifest::parse(text).unwrap();
    let slot = |style, gait| m.gait_slot("humanoid", style, gait, "cycle");
    assert_eq!(slot(Some("tired"), "walk").as_deref(), Some("loco.tired.walk.cycle"));
    assert_eq!(slot(Some("tired"), "jog").as_deref(), Some("loco.jog.cycle"), "no candidate: the base set");
    assert_eq!(slot(Some("drunk"), "walk").as_deref(), Some("loco.walk.cycle"), "unknown style: the base set");
    assert_eq!(slot(None, "walk").as_deref(), Some("loco.walk.cycle"));
    assert_eq!(slot(Some("tired"), "sprint"), None, "another graph's slot");
    assert_eq!(m.gait_slot("creature", None, "sprint", "cycle").as_deref(), Some("loco.sprint.cycle"));
    // The shipped manifest: base set only.
    let shipped = SourcesManifest::builtin();
    assert_eq!(build::gaits::STYLE, None);
    for (gait, _) in build::gaits::SET {
        assert_eq!(shipped.gait_slot("humanoid", Some("any"), gait, "cycle"), Some(format!("loco.{gait}.cycle")));
    }
    assert!(build::gaits::is_gait_clip("loco.tired.walk.cycle.alt2") && !build::gaits::is_gait_clip("loco.walk.fwd"));
}

/// Classic (the seam for the Classic option) is the graph as before the gait set: the
/// Morrowind walk and run sets, no gait clips, params or nodes; its digest is pinned
/// (pre-A3 shipped humanoid graph). Change it only on purpose.
#[test]
fn classic_keeps_the_morrowind_graph() {
    use sf_anim_graph::asset::NodeSpec;
    let a = build::asset_for(Template::Humanoid, build::Preset::Classic);
    assert!(!a.clips.keys().any(|c| c.starts_with("loco.")));
    assert!(!a.params.iter().any(|q| q.name == p::SPEED || q.name == p::STRAFING));
    assert!(!a.nodes.values().any(|n| matches!(n, NodeSpec::BlendSpace1D { .. })));
    for state in ["walk.none", "run.none"] {
        assert!(matches!(a.nodes[state], NodeSpec::BlendSpace2D { .. }), "{state}");
    }
    assert_eq!(a.slot_clips, build::asset(Template::Humanoid).slot_clips, "the montage slots are the same");
    for t in [Template::FirstPerson, Template::Creature] {
        assert_eq!(build::asset_for(t, build::Preset::Classic), build::asset(t), "{t:?}");
    }
    // FNV-1a 64 of the Debug text of the graph itself: the manifest's clips (`sources.ron`) are data, and a new clip
    // is no change of the graph.
    let mut graph = a.clone();
    for (name, _) in crate::sources::SourcesManifest::builtin().graph_clips("humanoid").0 {
        graph.clips.remove(&name);
    }
    graph.slot_clips.clear();
    let digest = format!("{graph:?}").bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    if let Some(path) = std::env::var_os("MW_GRAPHS_PRE_A3") {
        let pre = parse_graph(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(pre, a, "Classic vs the pre-A3 shipped graph");
    }
    assert_eq!(digest, CLASSIC_DIGEST, "Classic humanoid graph changed: digest {digest:#x}");
}

/// 2026-11-26: the look-at (AN8: trunk, neck and head toward the host's look target) applies
/// to Classic too. Then B2a: `Clip` nodes gained `distance: None` (Debug text only; the
/// graph and its RON are unchanged). `AN1c`: `FootGuards` gained `extension` (the
/// over-extension unplant, default 0.99). `AN1d`: `FootGuards` gained `plant_speed`,
/// `heel_rise`, `toe_rise` and `lift` (plant detection on the final pose). `AN26b`: the seat
/// montage slots (`seat.*`, sources.ron) joined `slot_clips`. `AN34b`: the 24 attack accent
/// `Additive` nodes and params (weight 0 unless a host drives them). C4: the sword's montage slots are
/// Morrowind's swings (`attack.sword_1h.<chop|slash|thrust>[.small|.medium]`, sources.ron). AN35: the `react.*`
/// slots are Morrowind's `Hit1-5` with no library candidate, `guard.sword_1h.idle` has no `Shield@block` fallback.
/// AN37: the nine key-pose move slots (`pose:<name>` clips: backstep, parry, riposte, kick, held guards, parried,
/// jumping attack). C2c2: the knockdown slots (`react.knockdown` = `Knockdown`, `react.knockdown.get_up` =
/// `Knockout@tail`). C32: the drink slot (`use.drink` = `pose:drink`). C27: the medium and heavy roll slots
/// (`dodge.roll.mid`, `dodge.roll.heavy` = the same UAL1 `Roll` as `dodge.roll.fwd`). MQ19: the bed slots
/// (`bed.lie.b52.enter.left`, `.loop`, `.exit.left` = the MQ20 generated bed chain). BG-180: the `seat.chair.b48.*`
/// slots play the key-pose chair chain (`chairchain/`). MQ22: the `*.auto.*` bed and chair slots (automatic key poses).
/// BG-192: the `idle.fidget.<n>` slots (montage slots on both presets; Classic's idle stays Morrowind's) and the
/// life actions cooked in place.
/// BG-193: the furniture stations and the chair front pieces play the regenerated `feetchain/` takes.
/// BG-201: the four furniture hold loops (wall, counter, bench, bed edge) play the Kimodo `holds1/` takes.
/// OU5: the object-use slots (`use.carry.<class>`, `use.pick_up.cup`, `use.put_down.cup`, `use.drink.cup`,
/// `use.pull_out.chair`, `use.push_in.chair`) play the Kimodo `use2/` takes. Reach and place: the hands'
/// `FullBodyIk` op before `HandIk` and its `hand_body_l`/`_r` params (weight 0 unless a use's host raises them).
/// 2026-12-07 pose slots: the MQ23 furniture slots renamed to the interaction contract (`seat.bed_edge.b52.*`,
/// `counter.bar.*`, `lean.wall.*`; interaction.md "Using a slot" 6).
/// 2026-12-07: the digest leaves the manifest's clips out, so the clip batches above no longer change it.
/// 2026-12-08: `FootGuards` gained `hold` and `hold_angle` (used only in and after a turn clip, which Classic has not).
/// BG-257: movement and fidget transitions name a join of the graph's `joins` (the same times as before).
const CLASSIC_DIGEST: u64 = 0xe463_e130_d7ab_1ef0;

/// AN37: every shipped key-pose move parses, starts at 0 with time-sorted keys, and is the clip of exactly the
/// humanoid slots that name it; every `pose:` reference the manifest makes has a shipped move and its VFS file.
#[test]
fn shipped_pose_moves_parse_and_are_used() {
    use crate::poses::{builtin_pose, builtin_poses, parse_pose, pose_name, pose_path};
    use crate::sources::SourcesManifest;
    use sf_anim_graph::asset::ClipFallback;
    let layer = crate::builtin_source();
    let shipped = builtin_poses();
    assert!(!shipped.is_empty());
    for name in &shipped {
        let seq = parse_pose(&builtin_pose(name).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(&seq.name, name);
        assert!(seq.keys[0].at.abs() <= 0.0, "{name}: the first key is at 0");
        assert!(seq.keys.windows(2).all(|w| w[0].at < w[1].at), "{name}: keys out of order");
        assert!(seq.duration() > 0.0, "{name}");
        assert!(sf_vfs::VfsSource::read(&layer, &sf_vfs::VfsPath::new(&pose_path(name)).unwrap()).is_ok(), "{name}: not in the builtin layer");
    }
    let manifest = SourcesManifest::builtin();
    let mut used = Vec::new();
    for (slot, s) in &manifest.slots {
        if let ClipFallback::Clip(r) = &s.fallback
            && let Some(name) = pose_name(r)
        {
            assert!(builtin_pose(name).is_some(), "{slot}: no move {name:?}");
            assert_eq!(s.graph, "humanoid", "{slot}");
            assert!(s.candidates.is_empty(), "{slot}: a pose move is the slot's own clip");
            used.push(name);
        }
    }
    for name in &shipped {
        assert!(used.contains(&name.as_str()), "{name}: no slot plays it");
    }
    assert_eq!(used.len(), shipped.len(), "one slot per move");
    assert_eq!(manifest.poses().into_iter().collect::<Vec<_>>(), shipped);
}

/// MQ21: the clip slot manifest comes through the VFS. The shipped one is the builtin layer's; a mod
/// file at `animation/sources.ron` replaces it, so a slot plays another clip and a slot the graph file
/// never names joins the humanoid graph's data clips, with no rebuild. A broken file is an error.
#[test]
fn the_sources_manifest_comes_through_the_vfs_and_a_mod_replaces_it() {
    use crate::sources::{SOURCES_PATH, SourcesManifest};
    use sf_vfs::{MemSource, Vfs};
    let base = Vfs::builder().mount(crate::builtin_source()).build();
    assert_eq!(&SourcesManifest::from_vfs(&base).unwrap(), SourcesManifest::builtin());
    assert_eq!(&SourcesManifest::from_vfs(&Vfs::builder().build()).unwrap(), SourcesManifest::builtin(), "no file: the shipped one");

    let slot = "traverse.mantle.waist";
    let mut modded = SourcesManifest::builtin().clone();
    let s = modded.slots.get_mut(slot).unwrap();
    s.candidates.truncate(1);
    s.candidates[0].clip = "ClimbUp_2m".into();
    let mut fresh = s.clone();
    fresh.candidates[0].clip = "SafetyVault".into();
    modded.slots.insert("test.manifest_only".into(), fresh);
    let vfs = Vfs::builder().mount(crate::builtin_source()).mount(MemSource::new("mod").with(SOURCES_PATH, modded.to_ron())).build();
    let read = SourcesManifest::from_vfs(&vfs).unwrap();
    assert_eq!(read, modded);

    let data = read.data_clips("humanoid");
    let clip = |name: &str| data.clips.iter().find(|(n, _)| n == name).map(|(_, c)| c.source.clone());
    assert_eq!(clip(slot).as_deref(), Some("quaternius_ual2:ClimbUp_2m"), "the mod's clip");
    assert_eq!(clip(&format!("{slot}.alt1")), None, "the mod's slot has one candidate");
    assert_eq!(clip("test.manifest_only").as_deref(), Some("quaternius_ual2:SafetyVault"));
    assert!(data.slot_clips.contains(&"test.manifest_only".to_owned()));
    assert!(!crate::builtin(Template::Humanoid).contains("test.manifest_only"), "the graph file never names it");
    assert!(!data.slot_clips.iter().any(|s| s.starts_with("loco.")), "gait loops are not slot clips");
    // The shipped manifest's data clips are exactly the slot chains the builder wrote into the graph file.
    let shipped = parse_graph(&crate::builtin(Template::Humanoid)).unwrap();
    for (name, c) in SourcesManifest::builtin().data_clips("humanoid").clips {
        assert_eq!(shipped.clips.get(&name), Some(&c), "{name}");
    }

    let broken = Vfs::builder().mount(crate::builtin_source()).mount(MemSource::new("mod").with(SOURCES_PATH, "(slots: {")).build();
    assert!(SourcesManifest::from_vfs(&broken).is_err());
}

/// BG-192: the modern humanoid's unarmed idle is the stand.idle hub loop and fidget n its `idle.fidget.<n>` slot
/// (generated actions on the same hub), so a standing action joins the idle with no stance change; weapon stances and
/// Classic keep Morrowind's `Idle` and `Idle<n>`.
#[test]
fn the_unarmed_idle_is_the_hub_loop_and_its_fidgets_are_hub_actions() {
    use sf_anim_graph::asset::NodeSpec;
    let clip_of = |a: &sf_anim_graph::asset::GraphAsset, node: &str| match &a.nodes[node] {
        NodeSpec::Clip { clip, .. } => clip.clone(),
        other => panic!("{node}: {other:?}"),
    };
    let modern = build::asset(Template::Humanoid);
    assert_eq!(clip_of(&modern, "idle.none.base"), "loco.stand.cycle");
    for n in 2..=9u8 {
        assert_eq!(clip_of(&modern, &format!("idle.none.idle{n}")), build::gaits::fidget_slot(n));
        let chain = &modern.clips[&build::gaits::fidget_slot(n)];
        assert!(chain.optional, "fidget {n} falls back without the library");
    }
    assert_eq!(clip_of(&modern, "idle.1h"), "Idle1h", "weapon stances keep their idle");
    let classic = build::asset_for(Template::Humanoid, build::Preset::Classic);
    assert_eq!(clip_of(&classic, "idle.none.base"), "Idle");
    assert_eq!(clip_of(&classic, "idle.none.idle2"), "Idle2");
}
