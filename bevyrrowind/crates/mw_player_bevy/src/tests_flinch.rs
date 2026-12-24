//! BG-195: a light hit's flinch in the game: its switch reaches the fight, and the shipped graphs show it on the upper body.

use super::*;

/// BG-195: the shipped flinch poses of both graphs, over a body that stands: only the struck side's clip shows, from the chest
/// up; hips and legs keep their pose. Made-up clips on the fixture body.
#[test]
fn a_flinch_moves_the_upper_body_only() {
    use sf_anim::{ClipRules, CookSettings, SourceClip, SourceTrack, cook_clip, fixtures};
    struct Clips(Vec<sf_anim::Clip>);
    impl sf_anim_graph::CompileSource for Clips {
        fn clip(&mut self, reference: &str) -> Result<(sf_bake::ProductKey, sf_anim::Clip), String> {
            let clip = self.0.iter().find(|c| c.name == reference).ok_or("no such clip")?;
            Ok((sf_bake::ProductKey::new("anim.cook", reference), clip.clone()))
        }
        fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
            Err("none".into())
        }
    }
    let skeleton = fixtures::biped();
    // Every joint turns, each clip about its own share, so a mask that lets a leg through shows.
    let cook = |name: &str, part: &str, by: f32| {
        let turned = |j: usize| SourceTrack { joint: skeleton.name(j).into(), rotation: Some(fixtures::sampled(1.0, move |t| Quat::from_rotation_x(by * t))), ..SourceTrack::default() };
        let src = SourceClip { name: name.into(), duration: 1.0, tracks: (0..skeleton.len()).map(turned).collect(), ..SourceClip::default() };
        let rules = mw_graphs::offset_part(1.0, part).map_or_else(ClipRules::default, |p| p.rules("Hit1", part));
        cook_clip(&skeleton, &src, &rules, &CookSettings::default()).unwrap()
    };
    let clips: Vec<_> = std::iter::once(cook("still", "", 0.0)).chain((1..=4_u8).map(|i| cook(&format!("Hit{i}@offset35"), "offset35", f32::from(i)))).collect();
    for file in ["mw_humanoid", "mw_first_person"] {
        let text = mw_base::GAME.text(&format!("animation/graphs/{file}.animgraph.ron"));
        let nodes: String = text.lines().filter(|l| l.trim_start().starts_with("\"flinch.")).collect();
        let ron = format!(
            r#"(params: [(name: "flinch.front", kind: Float(0.0)), (name: "flinch.back", kind: Float(0.0)), (name: "flinch.left", kind: Float(0.0)), (name: "flinch.right", kind: Float(0.0))],
            masks: {{"upper": (rules: [(joint: Joint("chest"), weight: 1.0)])}},
            nodes: {{"accent.weapontwowide.thrust.over": Clip(clip: "still"), {nodes}}}, layers: [(node: "flinch.right")])"#
        );
        assert!(text.contains(r#"layers: [(node: "flinch.right")]"#), "{file} draws them");
        let graph = sf_anim_graph::compile_str("zorp", &ron, &skeleton, &mut Clips(clips.clone())).unwrap();
        let bound = graph.clips.iter().map(|c| std::sync::Arc::new(clips.iter().find(|k| k.name == c.reference).unwrap().clone())).collect();
        let asset = std::sync::Arc::new(sf_anim_bevy::AnimAsset::new(std::sync::Arc::new(skeleton.clone()), std::sync::Arc::new(graph), bound).unwrap());
        for (param, turned) in [("flinch.front", 0.35_f32), ("flinch.left", 0.7), ("flinch.right", 1.05), ("flinch.back", 1.4)] {
            let mut a = Animator::new(asset.clone());
            assert!(a.set_float(param, 1.0));
            a.update(1.0 / 60.0, sf_anim_bevy::AnimTier::A0);
            for j in 0..skeleton.len() {
                let by = a.output.pose.get(j).rotation.angle_between(skeleton.rest()[j].rotation);
                let upper = std::iter::successors(Some(j), |j| skeleton.parent(*j)).any(|j| skeleton.name(j) == "chest");
                assert!((by - if upper { turned } else { 0.0 }).abs() < 0.02, "{file} {param} {}: {by}", skeleton.name(j));
            }
        }
        // A flinch on a dressed character reaches those weights on its drawn body.
        let mut world = World::new();
        let body = world.spawn(Animator::new(asset)).id();
        let mut flinch = sf_combat::Flinch::default();
        flinch.hit(sf_combat::Side::Left, false, &sf_combat::FlinchTuning { in_s: 0.0, strength: 0.5, ..sf_combat::FlinchTuning::default() });
        world.spawn((crate::tests_company::dressed(body), Flinching(flinch)));
        bevy_ecs::system::RunSystemOnce::run_system_once(&mut world, show).unwrap();
        let a = world.get::<Animator>(body).unwrap();
        let shown = Vec4::from(PARAMS.map(|p| a.instance.params.get(a.param(p).unwrap())[0]));
        assert!(shown.abs_diff_eq(Vec4::new(0.0, 0.0, 0.5, 0.0), 1e-6), "{shown}");
    }
}

/// Switched by its tunable: a blow poise holds against puts a flinch on whoever is struck, the player in either view too, and
/// the player's command keeps its view; on as shipped, off nobody flinches.
#[test]
fn the_switch_reaches_player_and_npc_in_both_views() {
    let (mut app, player, npc) = crate::tests_hit_fx::fight();
    let hit = crate::tests_npc::strike(&mut app, npc, 1, 6)[0].1;
    let struck = |app: &mut App, who: Entity| {
        app.world_mut().write_message(HitLanded { defender: who, tier: sf_combat::Tier::Additive, guard: sf_combat::GuardResult::Unguarded, ..hit });
        crate::tests_npc::frames(app, 3);
        let shows = app.world().get::<Flinching>(who).is_some_and(|f| f.0.weights().iter().any(|w| *w > 0.0));
        crate::tests_npc::frames(app, 60);
        assert!(app.world().get::<Flinching>(who).is_none(), "over");
        shows
    };
    let turn = |app: &mut App, on: bool| {
        crate::tests_hit_fx::set(app, "combat.flinch.enabled", sf_console_bevy::sf_tunables_bevy::Value::Bool(on));
        crate::tests_npc::frames(app, 2);
    };
    assert!(struck(&mut app, npc), "on in the game");
    turn(&mut app, false);
    assert!(!struck(&mut app, player) && !struck(&mut app, npc), "off");
    turn(&mut app, true);
    let look = |app: &App| app.world().get::<sf_action_bevy::ActionCharacter>(player).unwrap().command.view;
    for view in [sf_camera::ViewChoice::ThirdPerson, sf_camera::ViewChoice::FirstPerson] {
        for mut cam in app.world_mut().query::<&mut sf_camera_bevy::PlayerCamera>().iter_mut(app.world_mut()) {
            cam.settings.view = view;
        }
        crate::tests_npc::frames(&mut app, 2);
        let before = look(&app);
        assert!(struck(&mut app, player) && struck(&mut app, npc), "{view:?}");
        assert_eq!(look(&app), before, "{view:?}: the aim stays");
    }
}

/// A creature's graph has no flinch poses: a light blow turns its joints through the graph's `HitReact`, whoever asks for it. With the
/// tint seam (feature `delirium`) `hit_tint` asks, nobody provides for a creature, and the refusal plays the kick; without it, `kick`.
#[test]
fn a_struck_creature_moves_with_and_without_the_tint_seam() {
    use sf_anim::{ClipRules, CookSettings, SourceClip, cook_clip, fixtures};
    use sf_world_bevy::big_space::prelude::BigSpaceRootBundle;
    struct Still(sf_anim::Clip);
    impl sf_anim_graph::CompileSource for Still {
        fn clip(&mut self, reference: &str) -> Result<(sf_bake::ProductKey, sf_anim::Clip), String> {
            Ok((sf_bake::ProductKey::new("anim.cook", reference), self.0.clone()))
        }
        fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
            Err("none".into())
        }
    }
    let skeleton = fixtures::biped();
    let clip = cook_clip(&skeleton, &SourceClip { name: "still".into(), duration: 1.0, ..SourceClip::default() }, &ClipRules::default(), &CookSettings::default()).unwrap();
    let ron = format!(
        r#"(nodes: {{"still": Clip(clip: "still"), "full_slot": Slot(slot: "{}", input: "still")}}, layers: [(node: "full_slot")], slot_clips: ["Attack1", "Hit1"], procedural: [HitReact(joints: [(Joint("chest"), 1.0)])])"#,
        mw_graphs::names::slots::FULL
    );
    let graph = sf_anim_graph::compile_str("zorpbeast", &ron, &skeleton, &mut Still(clip.clone())).unwrap();
    let clips = graph.clips.iter().map(|_| std::sync::Arc::new(clip.clone())).collect();
    let asset = std::sync::Arc::new(sf_anim_bevy::AnimAsset::new(std::sync::Arc::new(skeleton), std::sync::Arc::new(graph), clips).unwrap());
    for (seam, on, moves) in [(false, true, true), (true, true, true), (false, false, false)] {
        let (mut app, player, npc) = crate::tests_hit_fx::fight();
        if seam {
            Plugin::build(&sf_anim_bevy::tint::TintPlugin, &mut app);
        }
        add(&mut app);
        crate::hit_tint::add(&mut app);
        crate::tests_hit_fx::set(&mut app, "combat.flinch.enabled", sf_console_bevy::sf_tunables_bevy::Value::Bool(on));
        app.world_mut().entity_mut(npc).despawn();
        let beast = crate::tests_npc::creature(&mut app, player, 1.2, "zorprig", asset.clone());
        crate::tests_npc::wait_rig(&mut app, "zorprig");
        crate::tests_npc::frames(&mut app, 5);
        let hit = crate::tests_npc::strike(&mut app, beast, 1, 6)[0].1;
        crate::tests_npc::frames(&mut app, 60);
        let body = app.world().get::<CharacterBody>(beast).unwrap().body;
        // In the game the drawn body stands on the world's grid.
        let root = (BigSpaceRootBundle { grid: sf_world_bevy::world_grid(), ..Default::default() }, sf_world_bevy::WorldspaceRoot { id: sf_world::WorldspaceId::new("here"), layer: 1 });
        let root = app.world_mut().spawn(root).id();
        let at = app.world().get::<ActionBody>(beast).unwrap().loco.position;
        app.world_mut().entity_mut(body).insert((sf_world_bevy::to_grid(at), ChildOf(root)));
        let mut turned = 0.0_f32;
        // The first blow's kick is over before the second.
        for _ in 0..120 {
            app.world_mut().get_mut::<Animator>(body).unwrap().update(1.0 / 60.0, sf_anim_bevy::AnimTier::A0);
        }
        app.world_mut().write_message(HitLanded { tier: sf_combat::Tier::Additive, guard: sf_combat::GuardResult::Unguarded, push: 20.0, ..hit });
        for _ in 0..12 {
            crate::tests_npc::frames(&mut app, 1);
            let mut a = app.world_mut().get_mut::<Animator>(body).unwrap();
            a.update(1.0 / 60.0, sf_anim_bevy::AnimTier::A0);
            let rest = a.asset.skeleton.rest();
            turned = (0..rest.len()).map(|j| a.output.pose.get(j).rotation.angle_between(rest[j].rotation).to_degrees()).fold(turned, f32::max);
        }
        println!("seam {seam}, flinch {on}: {turned} degrees");
        assert_eq!(turned > 1.0, moves, "seam {seam}, flinch {on}: {turned} degrees");
    }
}
