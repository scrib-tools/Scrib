//! Attack step-in (combat.md "Attack step-in (C4w)"): a `Step` window closes the root along the
//! facing toward the lock (else an attack's soft-aim) target, to `stop` short of it, at most `max`
//! over the window, nothing outside the cone, without a target or while the clock is held.

use glam::{Vec2, Vec3};

use super::*;

const RULES: &str = r#"[
    (id: "swing", kind: Combat, category: Attack, slots: ["atk"], entry: (classes: [Light]),
     owner: Clip(root_scale: 0.0, square_up: Keep)),
    (id: "shove", kind: Combat, category: Dodge, slots: ["atk"], entry: (classes: [Dodge]),
     owner: Clip(root_scale: 0.0, square_up: Keep)),
]"#;

/// Max 0.75 m, stop 1.1 m, cone 45 deg (the Morrowind cook's defaults), over 0.2-0.6 s of a 0.8 s slot.
fn slots() -> SlotTable {
    let step = WindowKind::Step { max_cm: 75, stop_cm: 110, cone_deg: 45 };
    SlotTable::new()
        .with("loco.move", SlotInfo::looping())
        .with("air.fall", SlotInfo::looping())
        .with("atk", SlotInfo::once(0.8).with(Window::secs(step, 0.2, 0.6)))
}

/// Who the target is, relative to the attacker's feet each tick.
#[derive(Clone, Copy)]
enum Aim {
    None,
    Lock(Vec2),
    Soft(Vec2),
}

/// Runs one move from its press to its end; returns the attacker's final planar position (it starts at
/// the origin facing +Z) and its yaw. `face_view`: first person, with the view at `view_yaw`.
fn run(press: ActionClass, aim: Aim, view: Option<f32>, held_at: Option<u32>) -> (Vec2, f32) {
    run_held(press, aim, view, held_at, None)
}

/// [`run`] with a weapon in the hand that lands from `held_stop` ([`Sense::held_stop`]).
fn run_held(press: ActionClass, aim: Aim, view: Option<f32>, held_at: Option<u32>, held_stop: Option<f32>) -> (Vec2, f32) {
    let rules = RuleSetBuilder::new().add_ron(&Origin::Framework, &BASE_RULES).add_ron(&Origin::Mod("C".into()), RULES).build().unwrap();
    let slots = slots();
    let params = CharacterParams::default();
    let ctx = StepCtx { rules: &rules, slots: &slots, params: &params, source: CharacterId(7) };
    let mut state = ActionState::new(RuleKey::of("loco"));
    let mut out = ActionOutput::default();
    let (mut pos, mut yaw) = (Vec2::ZERO, 0.0_f32);
    let mut tick = Tick(0);
    for n in 0..60u32 {
        tick = tick.next();
        let mut cmd = Command { tick, face_view: view.is_some(), ..Command::default() };
        cmd.view.yaw = view.unwrap_or(0.0);
        if n == 0 {
            cmd.buttons.pressed.insert(press);
            cmd.buttons.held.insert(press);
        }
        if held_at == Some(n) {
            state.clock.rate = 0;
        } else if held_at.is_some_and(|h| n == h + 1) {
            state.clock.rate = RATE_ONE;
        }
        let rel = |t: Vec2| Some(Vec3::new(t.x - pos.x, 0.0, t.y - pos.y));
        let (lock_target, soft_target) = match aim {
            Aim::None => (None, None),
            Aim::Lock(t) => (rel(t), None),
            Aim::Soft(t) => (None, rel(t)),
        };
        let sense = Sense { grounded: true, yaw, lock_target, soft_target, held_stop, ..Sense::default() };
        let before = pos;
        step(&ctx, &mut state, &cmd, &sense, &mut out);
        if n == 0 {
            assert!(out.events.iter().any(|e| matches!(e.kind, EventKind::MoveStart(_))), "the move starts on its press");
        }
        let Some(clip) = out.clip else { break };
        pos += Vec2::new(clip.delta.x, clip.delta.z);
        yaw = clip.yaw;
        if held_at == Some(n) {
            assert_eq!(pos, before, "a held clock (hit-stop) steps nothing");
        }
    }
    assert_eq!(state.mov, RuleKey::of("loco"), "the move ended inside the run");
    (pos, yaw)
}

fn ahead(d: f32) -> Vec2 {
    Vec2::new(0.0, d)
}

#[test]
fn a_close_target_gets_no_step() {
    assert_eq!(run(ActionClass::Light, Aim::Lock(ahead(1.0)), None, None).0, Vec2::ZERO);
}

#[test]
fn a_near_target_is_closed_to_the_stop_distance() {
    let (pos, _) = run(ActionClass::Light, Aim::Lock(ahead(1.5)), None, None);
    assert!(pos.x.abs() < 1e-6 && (pos.y - 0.4).abs() < 1e-3, "{pos}");
}

/// BG-455: a dagger's swing goes on to where the dagger lands; a longer blade than the clip's own does not stop earlier.
#[test]
fn a_shorter_weapon_steps_to_where_it_lands() {
    for (held, ends) in [(Some(0.9), 0.9), (Some(1.6), 1.1), (None, 1.1)] {
        let (pos, _) = run_held(ActionClass::Light, Aim::Lock(ahead(1.5)), None, None, held);
        assert!((1.5 - pos.y - ends).abs() < 1e-3, "{held:?}: {pos}");
    }
}

#[test]
fn a_far_target_gets_the_max_step_only() {
    for d in [2.0, 4.0] {
        let (pos, _) = run(ActionClass::Light, Aim::Lock(ahead(d)), None, None);
        assert!(pos.x.abs() < 1e-6 && (pos.y - 0.75).abs() < 1e-3, "{d} m: {pos}");
    }
}

#[test]
fn no_step_outside_the_cone_or_without_a_target() {
    let off = Vec2::new(60f32.to_radians().sin(), 60f32.to_radians().cos()) * 2.0;
    assert_eq!(run(ActionClass::Light, Aim::Lock(off), None, None).0, Vec2::ZERO, "60 deg off the facing");
    assert_eq!(run(ActionClass::Light, Aim::None, None, None).0, Vec2::ZERO, "no target");
}

#[test]
fn the_soft_aim_target_steps_an_attack_only() {
    let (pos, _) = run(ActionClass::Light, Aim::Soft(ahead(4.0)), None, None);
    assert!((pos.y - 0.75).abs() < 1e-3, "attack: {pos}");
    assert_eq!(run(ActionClass::Dodge, Aim::Soft(ahead(4.0)), None, None).0, Vec2::ZERO, "a dodge ignores the soft aim");
}

#[test]
fn hit_stop_inside_the_window_steps_nothing_and_the_total_holds() {
    // Held one tick at 0.3 s (inside the window): that tick doesn't move; the window still ends at the cap.
    let (pos, _) = run(ActionClass::Light, Aim::Lock(ahead(4.0)), None, Some(18));
    assert!((pos.y - 0.75).abs() < 1e-3, "{pos}");
}

#[test]
fn first_person_steps_along_the_view() {
    // View toward +X, target 4 m along it: the swing squares up to the view and steps there.
    let half_pi = std::f32::consts::FRAC_PI_2;
    let (pos, yaw) = run(ActionClass::Light, Aim::Soft(Vec2::new(4.0, 0.0)), Some(half_pi), None);
    assert!((yaw - half_pi).abs() < 1e-5, "{yaw}");
    assert!((pos.x - 0.75).abs() < 1e-3 && pos.y.abs() < 1e-5, "{pos}");
}
