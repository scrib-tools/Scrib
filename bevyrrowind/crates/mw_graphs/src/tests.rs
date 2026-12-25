#![allow(clippy::cast_precision_loss)]

use std::collections::HashMap;

use sf_anim_graph::asset::{ConditionSpec, NodeSpec, ParamKind, parse_graph};
use sf_anim_graph::{SlotStart, slot::LOOP_FOREVER};

use crate::names::{self, Template, params as p};
use crate::script::{GroupRequest, GroupStart, SCRIPT_PRIORITY};

fn holds(c: &ConditionSpec, v: &HashMap<&str, f32>) -> bool {
    match c {
        ConditionSpec::IsTrue(n) => v[n.as_str()] > 0.5,
        ConditionSpec::IsFalse(n) => v[n.as_str()] <= 0.5,
        ConditionSpec::Greater(n, x) => v[n.as_str()] > *x,
        ConditionSpec::Less(n, x) => v[n.as_str()] < *x,
        ConditionSpec::Equals(n, x) => (v[n.as_str()] - x).abs() < 0.5,
        other => panic!("unexpected movement condition {other:?}"),
    }
}

/// Exactly one movement state matches every parameter combination, so the machine always knows where to go and never
/// flip-flops: whatever the file says its movements are (group `all_moves`).
#[test]
fn movement_conditions_are_exclusive_and_complete() {
    for t in Template::ALL {
        let a = names::asset(t);
        let NodeSpec::StateMachine { states, groups, .. } = &a.nodes[names::LOCOMOTION] else { panic!("{t:?}: a state machine") };
        let mut moves = groups["all_moves"].clone();
        while let Some(i) = moves.iter().position(|m| groups.contains_key(m)) {
            let g = moves.remove(i);
            moves.extend(groups[&g].iter().cloned());
        }
        let moves: Vec<(&str, &[ConditionSpec])> = states.iter().filter(|s| moves.contains(&s.name)).map(|s| (s.name.as_str(), &s.enter[..])).collect();
        let clips = if a.params.iter().any(|q| q.name == p::TURN_CLIP) { names::gaits::TURNS.len() } else { 0 };
        for (turn, clip) in [-1.0, 0.0, 1.0].into_iter().flat_map(|turn| (0..=clips).map(move |c| (turn, c as f32))) {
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

/// The names the code has for a graph's values are the file's: every stance, and the numbers the file gives the turn clips
/// and the get-ups.
/// C8b: a section with a release is bent, held on one frame and let go; one without (a swing) has no such parts.
#[test]
fn a_shot_splits_at_its_full_draw() {
    use mw_anim::events::{ATTACK_CHARGE, ATTACK_RELEASE};
    let event = |mut e: sf_anim::Event, payload: &str| {
        e.payload = payload.into();
        e
    };
    let section = |name: &str, start: f32, stop: f32| mw_anim::Section { name: name.into(), start, stop };
    let g = mw_anim::Group {
        name: "Twanger".into(),
        start: 0.0,
        stop: 9.0,
        loop_range: None,
        sections: vec![section("shoot", 1.0, 3.0), section("chop", 4.0, 6.0)],
        events: vec![
            event(sf_anim::Event::window(1.5, 2.0, ATTACK_CHARGE), "shoot"),
            event(sf_anim::Event::point(2.25, ATTACK_RELEASE), "shoot"),
            event(sf_anim::Event::window(4.5, 5.0, ATTACK_CHARGE), "chop"),
        ],
    };
    let part = |p: &str| crate::attack_part(&g, p).map(|c| (c.range, c.base));
    assert_eq!(part("shoot.draw"), Some(((1.0, 2.0), None)));
    assert_eq!(part("shoot.hold"), Some(((2.0, 2.0), None)));
    assert_eq!(part("shoot.loose"), Some(((2.0, 3.0), None)));
    assert_eq!(["chop.draw", "chop.hold", "chop.loose"].map(part), [None; 3]);
}

/// A launcher whose least and full draw are one key: the empty window at the very end of its draw clip is still there once the
/// clip is cut and cooked, wherever the group lies in its file.
#[test]
fn a_draw_of_one_length_keeps_its_window_in_the_cut_clip() {
    use mw_anim::events::{ATTACK_CHARGE, ATTACK_RELEASE};
    for at in [0.0_f32, 7.3, 236.067, 1234.567] {
        let keys = [("Equip Start", 0.0), ("Equip Stop", 0.4), ("Shoot Start", 1.0), ("Shoot Min Attack", 1.2), ("Shoot Max Attack", 1.2), ("Shoot Release", 1.333), ("Shoot Follow Start", 1.4), ("Shoot Follow Stop", 2.0)];
        let animation = mw_anim::Animation { text_keys: keys.iter().map(|(k, t)| (at + t, format!("Twanger: {k}"))).collect(), ..Default::default() };
        let root = sf_anim::SourceJoint { name: "Root".into(), parent: None, rest: sf_anim::Trs::IDENTITY };
        let mut set = crate::AnimSet::new("made_up", sf_anim::Skeleton::new(&[root]).unwrap().0, vec![("twanger".into(), animation)]);
        let draw = set.cooked("Twanger@shoot.draw").unwrap();
        let charge = draw.events.iter().find(|e| e.name == ATTACK_CHARGE).unwrap_or_else(|| panic!("at {at}: {:?}", draw.events));
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        assert!(near(draw.duration, 0.2) && near(charge.time, 0.2) && charge.end.is_some_and(|e| near(e, 0.2) && e >= charge.time), "at {at}: {charge:?}");
        assert!(set.cooked("Twanger@shoot.hold").is_ok());
        let loose = set.cooked("Twanger@shoot.loose").unwrap();
        let release = loose.events.iter().find(|e| e.name == ATTACK_RELEASE).expect("it lets go");
        assert!(near(release.time, 0.133) && near(loose.duration, 0.8), "at {at}: {release:?}");
    }
}

/// What the clip itself sounds like comes along when a shot is cut: the pull with the draw, the release with the loose, each
/// once, wherever the group lies in its file. A key right on the cut would be in every part that touches it.
#[test]
fn the_parts_of_a_shot_keep_their_sounds() {
    for at in [0.0_f32, 7.3, 236.067, 1234.567] {
        let keys = [
            ("Twanger: Equip Start", 0.0), ("Twanger: Equip Stop", 0.4), ("Twanger: Shoot Start", 1.0), ("Sound: zorp_pull", 1.0),
            ("Twanger: Shoot Min Attack", 1.2), ("Sound: zorp_creak", 1.3), ("Twanger: Shoot Max Attack", 1.4), ("Twanger: Shoot Release", 1.5),
            ("Sound: zorp_twang", 1.5), ("Twanger: Shoot Follow Start", 1.6), ("Twanger: Shoot Follow Stop", 2.0),
        ];
        let animation = mw_anim::Animation { text_keys: keys.iter().map(|(k, t)| (at + t, (*k).to_owned())).collect(), ..Default::default() };
        let root = sf_anim::SourceJoint { name: "Root".into(), parent: None, rest: sf_anim::Trs::IDENTITY };
        let mut set = crate::AnimSet::new("made_up", sf_anim::Skeleton::new(&[root]).unwrap().0, vec![("twanger".into(), animation)]);
        let mut sounds = |part: &str| {
            let clip = set.cooked(&format!("Twanger@shoot.{part}")).unwrap();
            clip.events.iter().filter(|e| e.name == mw_anim::events::SOUND).map(|e| (e.payload.clone(), (e.time * 100.0).round() / 100.0)).collect::<Vec<_>>()
        };
        assert_eq!(sounds("draw"), [("zorp_pull".to_owned(), 0.0), ("zorp_creak".to_owned(), 0.3)], "at {at}");
        assert_eq!(sounds("hold"), [], "at {at}");
        assert_eq!(sounds("loose"), [("zorp_twang".to_owned(), 0.1)], "at {at}");
    }
}

#[test]
fn the_codes_names_are_the_files() {
    for t in [Template::Humanoid, Template::FirstPerson] {
        let a = parse_graph(&crate::builtin(t)).unwrap();
        let ParamKind::Names(file) = &a.params.iter().find(|q| q.name == p::STANCE).unwrap().kind else { panic!("{t:?}: names") };
        assert!(crate::Stance::ALL.iter().all(|s| file.iter().any(|n| n == s.name())), "{t:?}: {file:?}");
    }
    let a = names::asset(Template::Humanoid);
    let NodeSpec::StateMachine { states, .. } = &a.nodes[names::LOCOMOTION] else { panic!("a state machine") };
    for (i, (name, slot)) in names::gaits::TURNS.iter().enumerate() {
        let s = states.iter().find(|s| s.name == *name).unwrap();
        assert!(s.enter.contains(&ConditionSpec::Equals(p::TURN_CLIP.into(), names::gaits::turn_value(i))), "{name}");
        assert!(matches!(&a.nodes[&s.node], NodeSpec::Clip { clip, .. } if clip == slot), "{name}");
    }
    for (i, (name, _)) in names::GET_UPS.iter().enumerate() {
        let Some(s) = states.iter().find(|s| s.name == *name) else { continue };
        assert!(s.enter.contains(&ConditionSpec::Equals(p::GET_UP.into(), (i + 1) as f32)), "{name}");
    }
}

/// A graph that lists its stances in another order, with one of its own between them, still plays the one the code means.
#[test]
fn a_graph_may_list_its_stances_in_any_order() {
    let mut a = parse_graph(&crate::builtin(Template::Humanoid)).unwrap();
    let ParamKind::Names(file) = &mut a.params.iter_mut().find(|q| q.name == p::STANCE).unwrap().kind else { panic!("names") };
    file.reverse();
    file.insert(2, "made_up".into());
    crate::sources::SourcesManifest::builtin().data_clips(Template::Humanoid.sources_name()).apply(&mut a);
    let a = sf_anim_graph::expand::expand(&a).unwrap();
    let NodeSpec::StateMachine { transitions, .. } = &a.nodes["idle"] else { panic!("a switch") };
    for s in crate::Stance::ALL {
        let t = transitions.iter().find(|t| t.to == s.name()).unwrap();
        assert!(t.when.iter().all(|c| holds(c, &[(p::STANCE, s.value())].into())), "{s:?}: {:?}", t.when);
    }
}

/// The player's gait speeds (`sf_action::GaitTable`; the game sets no other table) lie where a gait clip of the graph can follow
/// them: no further from a lane than its `rate_clamp` plays it faster or slower, else the feet slide at that gait's steady speed.
#[test]
fn a_gait_clip_can_follow_each_of_the_players_speeds() {
    let a = names::asset(Template::Humanoid);
    let Some(NodeSpec::BlendSpace1D { rate_clamp: Some((slow, fast)), .. }) = a.nodes.get("walk.none.gait") else { panic!("a gait blend with a rate clamp") };
    let lanes = names::gait_lanes();
    let g = sf_action::GaitTable::default();
    for (gait, speed) in [("walk", g.walk.forward), ("run", g.run.forward), ("sprint", g.sprint.forward)] {
        assert!(lanes.iter().any(|(_, at)| (at * slow..=at * fast).contains(&speed)), "{gait} at {speed} m/s: {lanes:?}");
    }
}

/// The new gait loops play behind their switch alone: every walk and run that holds them starts on Morrowind's clips, leaves
/// those only while the switch is on, and goes back when it is off or the body is locked on. Without the loops' files the
/// new state drops and nothing is left of it.
#[test]
fn the_new_gait_loops_play_only_behind_their_switch() {
    let a = names::asset(Template::Humanoid);
    let param = a.params.iter().find(|q| q.name == "new_loops").unwrap();
    assert_eq!((&param.kind, param.switch.as_deref()), (&ParamKind::Bool(false), Some("anim.gait.new_loops")));
    let NodeSpec::BlendSpace1D { samples: new, .. } = &a.nodes["gait.new"] else { panic!("a gait blend") };
    assert_eq!(new.iter().map(|s| s.at).collect::<Vec<_>>(), names::gait_lanes().iter().map(|l| l.1).collect::<Vec<_>>());
    for s in new {
        assert!(matches!(a.clips[&s.clip].fallback, Some(sf_anim_graph::asset::ClipFallback::Drop)) && a.clips[&s.clip].optional, "{}", s.clip);
    }
    for (set, own) in [
        ("walk.none.set", "walk.none.directional"),
        ("walk.spell.lower.set", "walk.spell.lower.directional"),
        ("run.none.set", "run.none.directional"),
        ("run.spell.lower.set", "run.spell.lower.directional"),
    ] {
        let NodeSpec::StateMachine { states, transitions, .. } = &a.nodes[set] else { panic!("{set}: a state machine") };
        assert_eq!(states.iter().map(|s| s.node.as_str()).collect::<Vec<_>>(), [own, "gait.new"], "{set}");
        let goes = |from: &str, on: f32, strafing: f32| {
            let values = [("new_loops", on), (p::STRAFING, strafing)].into();
            transitions.iter().any(|t| t.from == from && t.when.iter().all(|c| holds(c, &values)))
        };
        assert_eq!([goes("own", 0.0, 0.0), goes("own", 0.0, 1.0), goes("own", 1.0, 0.0), goes("own", 1.0, 1.0)], [false, false, true, false], "{set}");
        assert_eq!([goes("new", 1.0, 0.0), goes("new", 0.0, 0.0), goes("new", 1.0, 1.0)], [false, true, true], "{set}");
    }
}

/// Every shipped graph's short notation writes out, and every node it names exists.
#[test]
fn the_shipped_graphs_write_out() {
    for t in Template::ALL {
        let a = sf_anim_graph::expand::expand(&names::asset(t)).unwrap_or_else(|e| panic!("{t:?}: {e}"));
        for (name, node) in &a.nodes {
            if let NodeSpec::StateMachine { states, .. } = node {
                for s in states {
                    assert!(a.nodes.contains_key(&s.node), "{t:?} {name}: {}", s.node);
                }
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
    // A slot variant may reuse a move (`dodge.backstep.fat` plays `pose:backstep`): every move is used, none is unknown.
    used.sort_unstable();
    used.dedup();
    assert_eq!(used.len(), shipped.len(), "every shipped move is used, and only those");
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
    // The manifest's clip stands where the graph file only says that a body may lack it.
    let file = parse_graph(&crate::builtin(Template::Humanoid)).unwrap();
    let (lane, _) = &names::gait_lanes()[0];
    assert!(file.optional_clips.contains_key(lane) && !file.clips.contains_key(lane));
    assert_ne!(&names::asset(Template::Humanoid).clips[lane].source, lane);

    let broken = Vfs::builder().mount(crate::builtin_source()).mount(MemSource::new("mod").with(SOURCES_PATH, "(slots: {")).build();
    assert!(SourcesManifest::from_vfs(&broken).is_err());
}

