//! `MoveRule::move_scale` (combat.md "Consumables mid-fight (C32)"): a steering Sim move below 1
//! walks at most (a run or sprint stick walks), times the scale; sneak stays sneak; 0 roots; a
//! move without it keeps the normal gaits.

use glam::{Vec2, Vec3};
use sf_controller::Gait;

use super::*;

const RULES: &str = r#"[
    (id: "drink", kind: Combat, category: Interact, slots: ["drink"], entry: (classes: [Item]), move_scale: 0.5, layer: Upper),
    (id: "rooted", kind: Combat, category: Interact, slots: ["drink"], entry: (classes: [Interact]), move_scale: 0.0, steer: false),
]"#;

/// The intent on the tick after `class` started the move (the move still plays), with `stick`
/// held from the press and `mode_class` (Sprint / Sneak) held throughout.
fn intent_in(class: ActionClass, stick: Vec2, mode_class: Option<ActionClass>) -> (RuleKey, sf_controller::LocomotionIntent) {
    let rules = RuleSetBuilder::new().add_ron(&Origin::Framework, &BASE_RULES).add_ron(&Origin::Mod("C".into()), RULES).build().unwrap();
    let slots = SlotTable::new().with("loco.move", SlotInfo::looping()).with("air.fall", SlotInfo::looping()).with("drink", SlotInfo::once(1.4));
    let params = CharacterParams::default();
    let ctx = StepCtx { rules: &rules, slots: &slots, params: &params, source: CharacterId(7) };
    let mut state = ActionState::new(RuleKey::of("loco"));
    let mut out = ActionOutput::default();
    let mut tick = Tick(0);
    for n in 0..3u32 {
        tick = tick.next();
        let mut cmd = Command { tick, stick, ..Command::default() };
        if let Some(m) = mode_class {
            cmd.buttons.held.insert(m);
        }
        if n == 1 {
            cmd.buttons.pressed.insert(class);
            cmd.buttons.held.insert(class);
        }
        step(&ctx, &mut state, &cmd, &Sense { grounded: true, ..Sense::default() }, &mut out);
    }
    (state.mov, out.intent)
}

fn walk_speed(p: &CharacterParams, mode: Mode) -> f32 {
    (p.gaits.get(Gait::Walk).velocity(Vec3::Z, 0.0) * p.profile(mode).speed_scale).length()
}

#[test]
fn a_run_stick_walks_at_the_scale_during_the_move() {
    let p = CharacterParams::default();
    let (mov, it) = intent_in(ActionClass::Item, Vec2::Y, None);
    assert_eq!(mov, RuleKey::of("drink"));
    assert_eq!(it.gait, Gait::Walk);
    assert!((it.desired_velocity.length() - 0.5 * walk_speed(&p, Mode::Normal)).abs() < 1e-5, "{:?}", it.desired_velocity);
    // A free move with the same stick runs.
    let (mov, free) = intent_in(ActionClass::Light, Vec2::Y, None);
    assert_eq!((mov, free.gait), (RuleKey::of("loco"), Gait::Run));
}

#[test]
fn sprint_held_walks_and_sneak_stays_sneak() {
    let p = CharacterParams::default();
    let (_, sprint) = intent_in(ActionClass::Item, Vec2::Y, Some(ActionClass::Sprint));
    assert_eq!(sprint.gait, Gait::Walk);
    assert!((sprint.desired_velocity.length() - 0.5 * walk_speed(&p, Mode::Normal)).abs() < 1e-5);
    let (mov, sneak) = intent_in(ActionClass::Item, Vec2::Y, Some(ActionClass::Sneak));
    assert_eq!((mov, sneak.gait), (RuleKey::of("drink"), Gait::Sneak));
}

#[test]
fn a_zero_scale_roots_and_a_bad_scale_is_refused() {
    let (mov, it) = intent_in(ActionClass::Interact, Vec2::Y, None);
    assert_eq!(mov, RuleKey::of("rooted"));
    assert_eq!(it.desired_velocity, Vec3::ZERO);
    let bad = r#"[(id: "bad", kind: Combat, category: Interact, slots: ["drink"], entry: (classes: [Item]), move_scale: 1.5)]"#;
    let err = RuleSetBuilder::new().add_ron(&Origin::Framework, &BASE_RULES).add_ron(&Origin::Mod("C".into()), bad).build().unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("move_scale")), "{err:?}");
}
