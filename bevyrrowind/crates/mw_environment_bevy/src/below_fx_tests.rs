//! A made-up person of the fixture's walk stands under a made-up pool: whose bubbles are asked for, headless. Nothing is drawn.

use sf_fx::{FxPlace, PlayFx};
use sf_render_order_bevy::EyeMedium;
use sf_tunables_bevy::SetBy;

use super::*;
use crate::shadow_tunables::set_layer;
use crate::wading::tests::{LEVEL, of, pool, run, walker};

const BELOW: &str = r#", below: Some((reach_m: 90.0,
    breath: Some((effect: "puff", every_s: 4.0, empty_every_s: 0.5, puffs: 1, gap_s: 0.1)),
    trail: Some((every_m: 0.3, steps: [(from_mps: 0.5, effect: "trail")], max_size: 9.0))))"#;

fn under(below: &str, on: bool) -> (App, Entity) {
    let mut app = pool(4.0, below);
    set_layer(&mut app.world_mut().resource_mut::<Tunables>(), &FX_BELOW, on, SetBy::User, "test");
    let body = walker(&mut app, 0.0, 4.0);
    app.insert_resource(InWater([body].into_iter().collect())).insert_resource(EyeMedium::default());
    (app, body)
}

fn puffs(app: &mut App) -> Vec<PlayFx> {
    run(app, 10.0).into_iter().filter(|p| p.effect.as_str() == "puff").collect()
}

#[test]
fn who_needs_air_breathes_out_faster_with_less_left_and_an_animal_never() {
    let (mut app, body) = under(BELOW, true);
    let seen = run(&mut app, 10.0);
    assert!(of(&seen, "puff") == 0 && of(&seen, "trail") > 5, "no air needed, but its limbs go: {seen:?}");
    app.world_mut().entity_mut(body).insert(Drowns);
    let full = puffs(&mut app);
    assert!((2..=3).contains(&full.len()), "{full:?}");
    for p in &full {
        let (FxPlace::World(at), Some((top, _))) = (p.at, p.ground) else { panic!("{p:?}") };
        let up = at.to_f64().y - (LEVEL - 4.0);
        assert!((1.0..2.2).contains(&up) && (top.to_f64().y - LEVEL).abs() < 1e-3, "at the mouth: {up}");
    }
    app.world_mut().entity_mut(body).insert(Breath { left_s: 0.0, hold_s: 20.0 });
    let last = puffs(&mut app);
    assert!((18..=21).contains(&last.len()), "{}", last.len());
}

#[test]
fn switched_off_dry_or_without_rules_nobody_is_followed() {
    let quiet = |app: &mut App| {
        let seen = run(app, 3.0);
        assert!(seen.is_empty(), "{seen:?}");
    };
    let (mut app, body) = under(BELOW, false);
    app.world_mut().entity_mut(body).insert(Drowns);
    quiet(&mut app);
    assert!(app.world().resource::<Divers>().rules.is_none());
    quiet(&mut under("", true).0);
    let (mut app, _) = under(BELOW, true);
    app.insert_resource(InWater::default());
    quiet(&mut app);
}
