//! The swing feel gate (scene `level-sparring`; combat.md row C-G, owner check CB-1r): the sparring level's
//! controls are its scene kit (`levels/sparring.kit.ron`, test-scene-kit.md TK-8): Insert opens the
//! panel, quick keys Alt+5..9 run the most used rows with it closed, and each change is confirmed by the kit's
//! toast. This module registers the rows' actions; what each one switches is unchanged from the old key table:
//!
//! - **Sword clips** (`clips`): the source the sword's Morrowind swings play (`mw_player_bevy::combat::ClipSource`:
//!   AN34's per-phase retime, or the clips at their own speed); the sheet re-cooks on the spot.
//! - **Hit feel** (`hit_feel`): hit-stop, shake, view kick, rumble (`sf_combat_bevy::HitFeelSettings`).
//! - **Tab** (the game's view key) flips third / first person; the `view` readout says which is live.
//! - **Dummy armour** (`dummy_armour`) cycles the sparring dummy's armour for its poise pool (its own / bare / full
//!   heavy) and **Poise pools** (`poise`) turns pools on and off for everyone (`mw_player_bevy::poise::PoiseOverride`;
//!   owner check CB-10); the `dummy_pool` readout shows the dummy's poise (current/max).
//! - **My armour** (`my_armour`) puts real vanilla full sets on the player (own / bare / glass / bonemold / ebony /
//!   daedric, `mw_player_bevy::poise::PlayerArmour`; owner check CB-19, roll by load C27): their records' weights set
//!   the player's equip load, so its roll; the `my_load` readout shows the worn weight and the load class.
//! - **Play the next key-pose move** (`next_move`) plays the next combat move on the player (AN37, owner check
//!   ANIM-13: backstep, 1H guard, parry, riposte, parried recoil, kick, jumping chop, 2H guard, shield guard;
//!   `mw_player_bevy::move_preview`), once, in place; the `move` readout names it.
//! - **Knockdown blow armed** (`knockdown`, owner check CB-3c, `mw_player_bevy::dummy::KnockdownBlow`): the sparring
//!   partner's next blow that lands unguarded knocks the player down (Morrowind's knockdown, then the get-up); it
//!   reads "armed" until it lands. Shift with no direction backsteps.
//! - **Partner is a boss** (`boss`, owner check CB-18, `mw_player_bevy::dummy::DummyBoss`): the enemy bars show its
//!   boss bar at the bottom; **Poise meter** (`poise_meter`) turns the poise (stance) meter under the enemy bars on
//!   and off (`CombatHudSettings::poise`).
//! - **Townspeople** (owner check CB-17a): two level actors (`levels/sparring.ron`) 4 m east of the start become
//!   fighters near the drawn sword (`mw_player_bevy::npc_fighters`): they flinch, fall to the armed knockdown blow
//!   (which primes them too) and die; they never strike back.
//! - **Hit shapes** (`hit_shapes`, also the dev key O, `mw_player_bevy::combat::GIZMOS_KEY`): the combat gizmos
//!   (`sf_combat_bevy::CombatGizmos`: hurt shapes, the blade, each attacker's last swept blade); either way the toast
//!   confirms it. Every whiff is one `combat whiff:` log line (`sf_combat_bevy`).
//! - The cook's tunables (`mw.combat.clips.*`, `.accent.*`) stay live in the console `set` and the dev tunables panel.

use bevy::prelude::*;
use mw_player_bevy::combat::{ClipSource, CombatGizmos, CombatHudSettings, CombatTuning, PlayerView};
use mw_player_bevy::dummy::{DummyBoss, KnockdownBlow, LethalNextHit};
use mw_player_bevy::move_preview::{self, MovePreview, POSE_MOVES};
use mw_player_bevy::poise::{DummyOutfit, DummyPoise, PlayerArmour, PlayerLoad, PoiseOverride};
use sf_action::LoadClass;
use sf_scenekit_bevy::sf_scenekit::{KitValue, on_off};
use sf_scenekit_bevy::KitAppExt;

/// The level's name: the gate's rows run in it.
pub const LEVEL: &str = "sparring";

/// The player's words for [`POSE_MOVES`], in the same order.
pub const MOVE_LABELS: [&str; 9] =
    ["backstep", "1H guard", "parry", "riposte", "parried recoil", "kick", "jumping chop", "2H guard", "shield guard"];

/// The clip sources in the `clips` row's order.
pub const CLIP_SOURCES: [ClipSource; 2] = [ClipSource::Retimed, ClipSource::Raw];

/// The next move `next_move` plays (index into [`POSE_MOVES`]).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MoveCursor(pub usize);

/// The fighters' live numbers for the readouts: the dummy's poise (current, max), the player's worn weight and
/// load class (refreshed every frame from the system params the readouts cannot run).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Fighters {
    pub dummy: Option<(f32, f32)>,
    pub player: Option<(f32, LoadClass)>,
}

/// The player's equip load for its readout: worn weight and class (CB-19).
pub fn load_label((weight, class): (f32, LoadClass)) -> String {
    let class = match class {
        LoadClass::Light => "light",
        LoadClass::Medium => "medium",
        LoadClass::Heavy => "heavy",
        LoadClass::Over => "fat",
    };
    format!("{weight:.0} wt, {class} roll")
}

/// The dummy's poise for its readout ("none" without a dummy).
pub fn pool_label(pool: Option<(f32, f32)>) -> String {
    pool.map_or_else(|| "none".to_owned(), |(cur, max)| format!("{cur:.0}/{max:.0}"))
}

/// A switch's new state: the row's value, or the flip of `now`.
fn flag(value: Option<KitValue>, now: bool) -> bool {
    match value {
        Some(KitValue::Bool(b)) => b,
        _ => !now,
    }
}

/// A cycle's position of `v` (`first`, then `next` repeatedly), at most `n` steps.
fn position<T: PartialEq + Copy>(v: T, first: T, next: fn(T) -> T, n: usize) -> usize {
    std::iter::successors(Some(first), |x| Some(next(*x))).take(n).position(|x| x == v).unwrap_or(0)
}

/// A choice's new option: the row's index, or the one after `now`.
fn pick<T: PartialEq + Copy>(value: Option<KitValue>, now: T, first: T, next: fn(T) -> T, n: usize) -> T {
    let i = match value {
        Some(KitValue::Index(i)) => i % n,
        _ => (position(now, first, next, n) + 1) % n,
    };
    std::iter::successors(Some(first), |x| Some(next(*x))).nth(i).unwrap_or(first)
}

/// Adds the gate's rows (the kit's actions) to a level run (the combat tunables are the combat plugin's:
/// `mw_player_bevy::combat::register_tunables`, `read_tunables`).
pub fn add(app: &mut App) {
    move_preview::add(app);
    app.init_resource::<CombatTuning>()
        .init_resource::<PlayerView>()
        .init_resource::<PoiseOverride>()
        .init_resource::<MoveCursor>()
        .init_resource::<KnockdownBlow>()
        .init_resource::<LethalNextHit>()
        .init_resource::<DummyBoss>()
        .init_resource::<CombatHudSettings>()
        .init_resource::<Fighters>()
        .init_resource::<CombatGizmos>()
        .add_systems(Update, (fighters, confirm_hit_shapes));
    app.kit_action("next_move", |w, _| {
        let i = w.resource::<MoveCursor>().0 % POSE_MOVES.len();
        w.resource_mut::<MovePreview>().request = Some(POSE_MOVES[i].to_owned());
        w.resource_mut::<MoveCursor>().0 = i + 1;
        format!("move {}/{}: {}", i + 1, POSE_MOVES.len(), MOVE_LABELS[i])
    })
    .kit_value("move", |w| {
        let playing = w.resource::<MovePreview>().playing.as_deref().and_then(|p| POSE_MOVES.iter().position(|m| *m == p));
        Some(KitValue::Text(playing.map_or("none", |i| MOVE_LABELS[i]).to_owned()))
    })
    .kit_action("knockdown", |w, v| {
        let mut k = w.resource_mut::<KnockdownBlow>();
        k.armed = flag(v, k.armed);
        (if k.armed { "knockdown blow armed" } else { "knockdown blow off" }).to_owned()
    })
    .kit_value("knockdown", |w| Some(KitValue::Bool(w.resource::<KnockdownBlow>().armed)))
    .kit_action("lethal", |w, v| {
        let mut k = w.resource_mut::<LethalNextHit>();
        k.armed = flag(v, k.armed);
        (if k.armed { "next hit on you is lethal" } else { "lethal hit off" }).to_owned()
    })
    .kit_value("lethal", |w| Some(KitValue::Bool(w.resource::<LethalNextHit>().armed)))
    .kit_action("hit_feel", |w, v| {
        let mut t = w.resource_mut::<CombatTuning>();
        t.hit_feel = flag(v, t.hit_feel);
        format!("hit feel set: {}", on_off(t.hit_feel))
    })
    .kit_value("hit_feel", |w| Some(KitValue::Bool(w.resource::<CombatTuning>().hit_feel)))
    .kit_action("clips", |w, v| {
        let mut t = w.resource_mut::<CombatTuning>();
        t.source = pick(v, t.source, ClipSource::Retimed, ClipSource::next, CLIP_SOURCES.len());
        format!("clips set: {}", t.source.label())
    })
    .kit_value("clips", |w| Some(KitValue::Index(position(w.resource::<CombatTuning>().source, ClipSource::Retimed, ClipSource::next, CLIP_SOURCES.len()))))
    .kit_value("view", |w| Some(KitValue::Text((if w.resource::<PlayerView>().first_person { "first person" } else { "third person" }).to_owned())))
    .kit_action("dummy_armour", |w, v| {
        let mut p = w.resource_mut::<PoiseOverride>();
        p.dummy = pick(v, p.dummy, DummyOutfit::Own, DummyOutfit::next, 3);
        format!("dummy armour set: {}", p.dummy.label())
    })
    .kit_value("dummy_armour", |w| Some(KitValue::Index(position(w.resource::<PoiseOverride>().dummy, DummyOutfit::Own, DummyOutfit::next, 3))))
    .kit_action("poise", |w, v| {
        let mut p = w.resource_mut::<PoiseOverride>();
        p.on = flag(v, p.on);
        format!("poise set: {}", on_off(p.on))
    })
    .kit_value("poise", |w| Some(KitValue::Bool(w.resource::<PoiseOverride>().on)))
    .kit_value("dummy_pool", |w| Some(KitValue::Text(pool_label(w.resource::<Fighters>().dummy))))
    .kit_action("my_armour", |w, v| {
        let mut p = w.resource_mut::<PoiseOverride>();
        p.player = pick(v, p.player, PlayerArmour::Own, PlayerArmour::next, 6);
        format!("my armour set: {}", p.player.label())
    })
    .kit_value("my_armour", |w| Some(KitValue::Index(position(w.resource::<PoiseOverride>().player, PlayerArmour::Own, PlayerArmour::next, 6))))
    .kit_value("my_load", |w| Some(KitValue::Text(w.resource::<Fighters>().player.map_or_else(|| "none".to_owned(), load_label))))
    .kit_action("boss", |w, v| {
        let mut b = w.resource_mut::<DummyBoss>();
        b.marked = flag(v, b.marked);
        format!("boss bar set: {}", on_off(b.marked))
    })
    .kit_value("boss", |w| Some(KitValue::Bool(w.resource::<DummyBoss>().marked)))
    .kit_action("poise_meter", |w, v| {
        let mut h = w.resource_mut::<CombatHudSettings>();
        h.poise = flag(v, h.poise);
        format!("poise meter set: {}", on_off(h.poise))
    })
    .kit_value("poise_meter", |w| Some(KitValue::Bool(w.resource::<CombatHudSettings>().poise)))
    .kit_action("hit_shapes", |w, v| {
        let mut g = w.resource_mut::<CombatGizmos>();
        g.enabled = flag(v, g.enabled);
        hit_shapes_label(g.enabled)
    })
    .kit_value("hit_shapes", |w| Some(KitValue::Bool(w.resource::<CombatGizmos>().enabled)))
    .kit_action("level_fill", |w, _| mw_rpg_bevy::level_up::fill_tally(w));
}

/// The toast for the hit shapes switch.
#[must_use]
pub fn hit_shapes_label(on: bool) -> String {
    format!("hit shapes set: {}", on_off(on))
}

/// The dev key O flips the gizmos outside the kit: the toast confirms it as the row does.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn confirm_hit_shapes(gizmos: Res<CombatGizmos>, time: Res<Time<Real>>, toast: Option<ResMut<sf_scenekit_bevy::KitToast>>, mut last: Local<Option<bool>>) {
    let on = gizmos.enabled;
    if last.replace(on).is_some_and(|was| was != on)
        && let Some(mut toast) = toast
    {
        let text = hit_shapes_label(on);
        if toast.text != text || toast.at.is_none() {
            toast.show(text, time.elapsed_secs());
        }
    }
}

/// Copies the fighters' numbers for the readouts.
fn fighters(dummy: DummyPoise, player: PlayerLoad, mut out: ResMut<Fighters>) {
    let now = Fighters { dummy: dummy.pool(), player: player.load() };
    if *out != now {
        *out = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_scenekit_bevy::{ActiveKit, ScenekitPlugin, press};

    fn lab() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<ButtonInput<KeyCode>>();
        // The combat plugin's tunables, as the game has them beside the lab.
        mw_player_bevy::combat::register_tunables(&mut app);
        sf_tunables_bevy::TunablesAppExt::register_tunables(&mut app, mw_player_bevy::dummy::TUNABLES);
        app.add_systems(Update, mw_player_bevy::combat::read_tunables);
        // The level-up host's offer tunables (the Level up tab's toggles), as the game registers them.
        mw_rpg_bevy::level_up::add(&mut app);
        let kit = crate::level::kit::find(LEVEL).expect("the sparring kit parses").expect("the sparring level has a kit");
        app.insert_resource(ActiveKit { scene: "level-sparring".into(), kit });
        app.add_plugins(ScenekitPlugin);
        add(&mut app);
        app.update();
        app
    }

    fn row(app: &mut App, id: &str) -> String {
        press(app.world_mut(), id, None).unwrap_or_else(|e| panic!("{id}: {e}"))
    }

    fn shows(app: &App, id: &str) -> String {
        let kit = &app.world().resource::<ActiveKit>().kit;
        let r = kit.row(id).unwrap();
        sf_scenekit_bevy::current(app.world(), r).map_or_else(|| "-".to_owned(), |v| r.show(&v))
    }

    /// SK-1 (falls): the level has a deck of at least 6 m with an open side, reached by a flight of stairs the controller
    /// climbs (step-up and slope limits), and a fall from it hurts under the content's fall rule.
    #[test]
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // a stair count and metres-to-units, all small
    fn the_fall_ledge_is_climbable_and_hurts() {
        use sf_level::Shape;
        let level = sf_level::Level::parse(&mw_base::GAME.text("levels/sparring.ron")).expect("the level parses");
        let obj = |n: &str| level.objects.iter().find(|o| o.name.as_deref() == Some(n)).unwrap_or_else(|| panic!("{n}"));
        let Shape::Stairs { width, steps, rise, run } = obj("ledge-stairs").shape else { panic!("stairs") };
        let Shape::Box { size: deck } = obj("ledge-deck").shape else { panic!("a box deck") };
        let (stairs, deckat) = (obj("ledge-stairs"), obj("ledge-deck"));
        let top = steps as f32 * rise;
        assert!(top >= 6.0 && (top - (deckat.at.y + deck.y)).abs() < 1e-3, "the stairs end flush with a deck >= 6 m");
        let p = sf_controller::MoverParams::default();
        assert!(rise <= p.step_up, "each stair is a step the controller climbs");
        assert!((rise / run).atan().to_degrees() < p.max_slope_deg, "the flight is under the slope limit");
        // The flight's top edge meets the deck's near edge; the deck is wider than the flight (an open drop beside it).
        let top_z = stairs.at.z - steps as f32 * run / 2.0;
        assert!((top_z - (deckat.at.z + deck.z / 2.0)).abs() < 1e-3 && deck.x > width, "stairs meet the deck, sides open");
        // A fall from the deck, for a low Acrobatics (the sheet's own), costs health.
        let g = mw_stats::MwGmst::vanilla();
        let to_units = |m: f32| (f64::from(m) / mw_world::convert::UNIT_METERS_F64) as f32;
        let units = to_units(top);
        let out = mw_stats::fall_outcome(&g, units, 5.0, 0.0, 1.0);
        assert!(out.health_lost > 0.0, "{units} units of fall hurt");
        assert!(mw_stats::fall_outcome(&g, to_units(0.4), 5.0, 0.0, 1.0).health_lost == 0.0, "the 0.4 m ledge never hurts");
    }

    /// TK-8: the kit loads, every row's action is registered by the lab and every bound tunable exists.
    #[test]
    fn the_sparring_kit_loads_and_every_tunable_exists() {
        let mut app = lab();
        // The drawing plugin's, which the game always has.
        let _ = sf_tunables_bevy::TunablesAppExt::add_tunable(&mut app, &sf_fx_bevy::sf_fx::FX_ENABLED);
        let kit = &app.world().resource::<ActiveKit>().kit;
        let tunables = app.world().resource::<sf_tunables_bevy::Tunables>();
        let actions = app.world().resource::<sf_scenekit_bevy::KitActions>();
        kit.check_bindings(|t| tunables.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
        assert_eq!(kit.rows().count(), 27);
        let keys: Vec<u8> = kit.quick_keys().iter().map(|(k, _)| k.digit()).collect();
        assert_eq!(keys, [5, 6, 7, 8, 9], "Alt+1..4 would also pick a dialogue reply");
    }

    /// BG-340, LV-1 reach: the Level up tab's toggles flip the offer tunables, and its Fill row (real game content)
    /// makes the level ready, so the pause menu would list the entry.
    #[test]
    fn the_level_up_rows_fill_the_tally_and_move_the_offer() {
        let Some(content) = mw_testkit::game() else { return };
        let db = content.db.clone();
        let mut app = lab();
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1.0 / 60.0)));
        mw_rpg_bevy::stats::add(&mut app, Some(db));
        for _ in 0..5 {
            app.update();
        }
        assert!(!app.world().resource::<mw_rpg_bevy::level_up::LevelUpState>().menu_entry, "nothing to offer before the fill");
        assert_eq!(shows(&app, "offer_menu"), "ON", "the modern offer is the default");
        assert_eq!(shows(&app, "offer_sleep"), "OFF");
        row(&mut app, "level_fill");
        for _ in 0..5 {
            app.update();
        }
        assert!(app.world().resource::<mw_rpg_bevy::level_up::LevelUpState>().menu_entry, "the filled tally lists the entry");
        row(&mut app, "offer_menu");
        row(&mut app, "offer_sleep");
        app.update();
        let state = app.world().resource::<mw_rpg_bevy::level_up::LevelUpState>();
        assert!(!state.menu_entry, "menu off moves the offer away from the pause menu");
        assert_eq!(shows(&app, "offer_sleep"), "ON");
    }

    /// Hit detection debug: the hit shapes row flips the combat gizmos and confirms each; the dev key's flip
    /// (anything else setting the switch) is confirmed by the same toast.
    #[test]
    fn the_hit_shapes_row_flips_the_gizmos_and_confirms_each() {
        let mut app = lab();
        assert_eq!(row(&mut app, "hit_shapes"), "hit shapes set: ON");
        assert!(app.world().resource::<CombatGizmos>().enabled);
        assert_eq!(shows(&app, "hit_shapes"), "ON");
        app.update();
        app.world_mut().resource_mut::<CombatGizmos>().enabled = false;
        app.update();
        assert_eq!(app.world().resource::<sf_scenekit_bevy::KitToast>().text, "hit shapes set: OFF", "the O key's flip is confirmed");
    }

    /// TK-8: J (and every other old lab letter) is no longer read by the lab.
    #[test]
    fn the_old_letter_keys_do_nothing() {
        let mut app = lab();
        for key in [KeyCode::KeyJ, KeyCode::KeyK, KeyCode::KeyN, KeyCode::KeyL, KeyCode::KeyU, KeyCode::KeyM, KeyCode::KeyI, KeyCode::KeyV, KeyCode::KeyZ] {
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
            app.update();
            let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            input.release(key);
            input.clear();
        }
        assert_eq!(app.world().resource::<MoveCursor>().0, 0);
        assert_eq!(*app.world().resource::<PoiseOverride>(), PoiseOverride::default());
        assert!(!app.world().resource::<KnockdownBlow>().armed && !app.world().resource::<DummyBoss>().marked);
        assert_eq!(app.world().resource::<CombatTuning>().source, ClipSource::Retimed);
    }

    /// The clip source and hit feel rows flip what they name and confirm each; a tunable `set` reaches the tuning.
    #[test]
    fn the_rows_flip_the_clip_source_and_hit_feel_and_confirm_each() {
        let mut app = lab();
        assert_eq!((shows(&app, "clips"), shows(&app, "hit_feel"), shows(&app, "view")), ("Morrowind retimed".into(), "ON".into(), "third person".into()));
        assert_eq!(row(&mut app, "clips"), "clips set: Morrowind raw");
        assert_eq!(app.world().resource::<CombatTuning>().source, ClipSource::Raw);
        assert_eq!(press(app.world_mut(), "clips", Some(KitValue::Index(0))), Ok("clips set: Morrowind retimed".to_owned()));
        assert_eq!(row(&mut app, "hit_feel"), "hit feel set: OFF");
        assert!(!app.world().resource::<CombatTuning>().hit_feel);
        app.world_mut().resource_mut::<PlayerView>().first_person = true;
        assert_eq!(shows(&app, "view"), "first person");

        // A live tunable reaches the cook's params (the step-in's max, m).
        {
            let mut tunables = app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>();
            let def = mw_player_bevy::combat::live_tunables().find(|d| d.name() == "mw.combat.clips.step.max_m").expect("the step-in max is live");
            let id = tunables.id_of(def).unwrap();
            tunables.set(id.untyped(), sf_tunables_bevy::sf_tunables::Type::to_value(0.5_f32)).unwrap();
        }
        app.update();
        assert!((app.world().resource::<CombatTuning>().windows.step.0 - 0.5).abs() < 1e-6);
    }

    /// CB-10's rows: the dummy's armour cycles (own → bare → full heavy), poise pools go off and on; the readout
    /// shows the dummy's pool ("none" here: no dummy). What the switches do to the pool: `mw_player_bevy`
    /// `the_poise_override_dresses_sparring_dummies_and_switches_pools_off`.
    #[test]
    fn the_poise_rows_switch_the_override_and_confirm_each() {
        let mut app = lab();
        assert_eq!((shows(&app, "dummy_armour"), shows(&app, "poise"), shows(&app, "dummy_pool")), ("own".into(), "ON".into(), "none".into()));
        assert_eq!(row(&mut app, "dummy_armour"), "dummy armour set: bare");
        assert_eq!(app.world().resource::<PoiseOverride>().dummy, DummyOutfit::Bare);
        assert_eq!(row(&mut app, "dummy_armour"), "dummy armour set: full heavy");
        assert_eq!(app.world().resource::<PoiseOverride>().dummy, DummyOutfit::Heavy);
        assert_eq!(row(&mut app, "poise"), "poise set: OFF");
        assert!(!app.world().resource::<PoiseOverride>().on);
        assert_eq!(pool_label(Some((37.4, 100.0))), "37/100");
    }

    /// CB-19's row: the player's armour cycles own → bare → glass → bonemold → ebony → daedric → own, each confirmed;
    /// the load readout says "none" here (no player). What a set does to the player's load and pool: `mw_player_bevy`
    /// `the_player_armour_override_dresses_the_player_and_sets_its_load`; the real sets:
    /// `real_install_the_player_armour_sets_are_reachable`.
    #[test]
    fn the_player_armour_row_cycles_the_sets_and_confirms_each() {
        let mut app = lab();
        assert_eq!((shows(&app, "my_armour"), shows(&app, "my_load")), ("own".into(), "none".into()));
        for (set, label) in [
            (PlayerArmour::Bare, "bare"),
            (PlayerArmour::Glass, "glass"),
            (PlayerArmour::Bonemold, "bonemold"),
            (PlayerArmour::Ebony, "ebony"),
            (PlayerArmour::Daedric, "daedric"),
            (PlayerArmour::Own, "own"),
        ] {
            assert_eq!(row(&mut app, "my_armour"), format!("my armour set: {label}"));
            assert_eq!(app.world().resource::<PoiseOverride>().player, set);
            assert!(shows(&app, "my_armour").starts_with(label));
        }
        assert_eq!(press(app.world_mut(), "my_armour", Some(KitValue::Index(4))), Ok("my armour set: ebony".to_owned()));
        assert_eq!(app.world().resource::<PoiseOverride>().dummy, DummyOutfit::Own, "the dummy's armour untouched");
        assert_eq!(load_label((206.4, LoadClass::Heavy)), "206 wt, heavy roll");
    }

    /// ANIM-13's row: each press asks the player's avatar for the next key-pose move (all nine, then round again) and
    /// confirms it by name; with no avatar here nothing plays, so the readout says "none". That each move plays in the
    /// full-body slot: `mw_player_bevy` `each_pose_move_plays_once_in_the_full_body_slot`.
    #[test]
    fn the_next_move_row_cycles_the_key_pose_moves_and_confirms_each() {
        let mut app = lab();
        assert_eq!(shows(&app, "move"), "none");
        for (i, label) in MOVE_LABELS.iter().enumerate() {
            assert_eq!(row(&mut app, "next_move"), format!("move {}/9: {label}", i + 1));
            app.update();
            // The request was taken (no avatar here: nothing starts).
            assert_eq!(*app.world().resource::<MovePreview>(), MovePreview::default());
        }
        assert_eq!(app.world().resource::<MoveCursor>().0, 9);
        assert_eq!(row(&mut app, "next_move"), "move 1/9: backstep");
    }

    /// CB-18's rows: the boss mark and the poise meter go on, then off again, each confirmed. What the mark does to the
    /// bars: `mw_player_bevy` `the_sparring_partner_can_be_locked_hit_and_marked_a_boss`.
    #[test]
    fn the_boss_and_poise_meter_rows_flip_and_confirm_each() {
        let mut app = lab();
        assert_eq!((shows(&app, "boss"), shows(&app, "poise_meter")), ("OFF".into(), "OFF".into()));
        assert_eq!(row(&mut app, "boss"), "boss bar set: ON");
        assert!(app.world().resource::<DummyBoss>().marked);
        assert_eq!(row(&mut app, "poise_meter"), "poise meter set: ON");
        assert!(app.world().resource::<CombatHudSettings>().poise);
        row(&mut app, "boss");
        assert_eq!(row(&mut app, "poise_meter"), "poise meter set: OFF");
        assert!(!app.world().resource::<DummyBoss>().marked && !app.world().resource::<CombatHudSettings>().poise);
    }

    /// The death cycle's row: "Next hit on me is lethal" arms and disarms, each confirmed, with no key.
    #[test]
    fn the_lethal_row_arms_the_blow_and_confirms_each() {
        let mut app = lab();
        assert_eq!(shows(&app, "lethal"), "OFF");
        assert_eq!(row(&mut app, "lethal"), "next hit on you is lethal");
        assert!(app.world().resource::<LethalNextHit>().armed);
        assert_eq!(row(&mut app, "lethal"), "lethal hit off");
        assert!(!app.world().resource::<ActiveKit>().kit.quick_keys().iter().any(|(_, r)| r.id() == "lethal"), "no new key");
    }

    /// CB-3c's row: the knockdown blow arms and disarms, each confirmed, also by its quick key Alt+6. What the armed blow
    /// does: `mw_player_bevy` `the_armed_knockdown_blow_lands_once_then_disarms`,
    /// `a_knocked_down_fighter_is_held_until_the_physics_layer_hands_it_back`.
    #[test]
    fn the_knockdown_row_arms_the_blow_and_confirms_each() {
        let mut app = lab();
        assert_eq!(shows(&app, "knockdown"), "OFF");
        assert_eq!(row(&mut app, "knockdown"), "knockdown blow armed");
        assert!(app.world().resource::<KnockdownBlow>().armed);
        assert_eq!(row(&mut app, "knockdown"), "knockdown blow off");
        let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        input.press(KeyCode::AltLeft);
        input.press(KeyCode::Digit6);
        app.update();
        assert!(app.world().resource::<KnockdownBlow>().armed, "Alt+6");
        assert_eq!(app.world().resource::<sf_scenekit_bevy::KitToast>().text, "knockdown blow armed");
    }

    /// CB-19 is reachable: over the real install every set M puts on is whole (each id an armour record of the
    /// part it names), weighs what combat-adapter.md "Roll by load" says (UESP), and at Strength 50 falls in the
    /// class the check asks about with the default tunables: glass light, bonemold medium, ebony heavy, daedric over.
    #[test]
    fn real_install_the_player_armour_sets_are_reachable() {
        use mw_player_bevy::poise::{PlayerArmour, set_outfit_and_weight};
        let Some(content) = mw_testkit::vanilla() else { return };
        let db = &content.db;
        let rules = mw_actors::equip::EquipRules::from_db(db);
        let tuning = CombatTuning::default();
        // Strength 50 × fEncumbranceStrMult 5 (vanilla GMST): carry capacity 250.
        let capacity = 250.0;
        for (set, weight, class) in [
            (PlayerArmour::Glass, 45.0, LoadClass::Light),
            (PlayerArmour::Bonemold, 81.4, LoadClass::Medium),
            (PlayerArmour::Ebony, 206.0, LoadClass::Heavy),
            (PlayerArmour::Daedric, 309.0, LoadClass::Over),
        ] {
            let ids = set.ids().unwrap();
            let (pieces, worn) = set_outfit_and_weight(db, &rules, ids);
            assert_eq!(pieces.len(), ids.len(), "{}: every id is an armour record", set.label());
            let ratio = tuning.load.ratio(worn, capacity, 0.0);
            eprintln!("{}: {worn} wt, ratio {ratio:.2}, pieces {pieces:?}", set.label());
            assert!((worn - weight).abs() < 1e-3, "{}: {worn}", set.label());
            assert_eq!(tuning.load_tiers.classify(ratio), class, "{} at Strength 50", set.label());
        }
    }

    /// CB-1r is reachable (CONTRIBUTING "A check is proven reachable first"): the level the scene opens runs this
    /// lab, puts a sparring dummy and a standing dummy in front of the start, and arms the player with a real
    /// sword; over the real install, the dummy's `NPC_` record is there and dresses its hit material (one per armour
    /// slot), the four hit sound records exist, and the player's sword is a weapon record. The sheet and its
    /// Morrowind swings on the real clips: `mw_bake` `the_sword_sheet_plays_morrowind_swings_cooked_from_their_keys`.
    #[test]
    fn real_install_the_sparring_gate_is_reachable() {
        use mw_player_bevy::dummy::{DUMMY_RECORD, DummyKind};
        use sf_records::RecordId;
        let (_, level) = crate::level::find(LEVEL).expect("the sparring level loads");
        assert_eq!(level.name, LEVEL, "the scene's level runs this lab");
        let start = level.spawn("start").expect("a start").at;
        let kinds: Vec<(DummyKind, f32)> =
            level.spawns.iter().filter_map(|s| DummyKind::of_spawn(&s.name).map(|k| (k, s.at.distance(start)))).collect();
        assert!(kinds.iter().any(|(k, d)| *k == DummyKind::Sparring && *d <= 4.0), "a sparring dummy a few steps ahead: {kinds:?}");
        assert!(kinds.iter().any(|(k, _)| *k == DummyKind::Standing), "a standing dummy: {kinds:?}");
        assert_eq!(level.player_held.len(), 1, "the player's sword");
        // CB-1r re-ask (BG-124): the sheet's blade is this sword's measured mesh (other swords: BG-136); the hits both
        // ways and the step-in on the baked clips: `swing_contact_tests` `every_in_window_overlap_lands_both_ways`,
        // `the_step_in_closes_only_the_gap_beyond_the_blade` (BG-123).
        assert_eq!(level.player_held[0], "iron longsword", "the sword the sheet's blade was measured on");
        let radius = mw_player_bevy::feel::mover_params().radius;
        let partner = mw_combat::tactics_reach(&mw_combat::SWORD_1H_TACTICS, "light1", radius).expect("tactics/sword_1h.ron");
        assert!(partner <= 1.5, "the partner swings only from where its light1 lands (1.50 m): {partner}");

        let Some(content) = mw_testkit::vanilla() else { return };
        let db = &content.db;
        for sound in ["Light Armor Hit", "Medium Armor Hit", "Heavy Armor Hit", "Health Damage"] {
            assert!(db.get::<tes3::esp::Sound>(&RecordId::new(sound)).is_some(), "sound record {sound}");
        }
        let held = &level.player_held[0];
        assert!(db.get::<tes3::esp::Weapon>(&RecordId::new(held)).is_some(), "weapon record {held}");
        let rules = mw_actors::equip::EquipRules::from_db(db);
        let materials = mw_player_bevy::hit_feel::npc_materials(db, &rules, &RecordId::new(DUMMY_RECORD));
        assert_eq!(materials.len(), mw_player_bevy::hit_feel::ARMOUR_SLOTS.len(), "{DUMMY_RECORD} dresses a material per slot");
        // C3a-mw: the dummy's worn outfit gives its poise pool (its sheet's attributes add on top in play).
        let outfit = mw_player_bevy::poise::npc_outfit(db, &rules, &RecordId::new(DUMMY_RECORD));
        let pool = mw_player_bevy::poise::params::PoiseParams::default().pool_max(&outfit, 0.0, 0.0);
        eprintln!("{DUMMY_RECORD}: outfit {outfit:?}, poise pool before attributes {pool}");
        assert!(pool >= mw_player_bevy::poise::params::BASE.default_value(), "{pool}");
        // C27: the dummy's worn weight (its equip load), and the full sets the load share is calibrated on
        // (combat-adapter.md "Roll by load", UESP) weigh what the records say.
        let (_, worn) = mw_player_bevy::poise::npc_outfit_and_weight(db, &rules, &RecordId::new(DUMMY_RECORD));
        eprintln!("{DUMMY_RECORD}: worn armour weight {worn}");
        let set = |ids: &[&str]| -> f32 { ids.iter().map(|id| db.get::<tes3::esp::Armor>(&RecordId::new(id)).unwrap_or_else(|| panic!("armour {id}")).data.weight).sum() };
        let glass = set(&["glass_helm", "glass_cuirass", "glass_pauldron_left", "glass_pauldron_right", "glass_greaves", "glass_boots", "glass_bracer_left", "glass_bracer_right"]);
        let daedric = set(&[
            "daedric_god_helm", "daedric_cuirass", "daedric_pauldron_left", "daedric_pauldron_right", "daedric_greaves", "daedric_boots", "daedric_gauntlet_left",
            "daedric_gauntlet_right",
        ]);
        assert!((glass - 45.0).abs() < 1e-3 && (daedric - 309.0).abs() < 1e-3, "glass {glass}, daedric {daedric}");
        // C13b: the sword's record maps to its stats (ranges, weight, flags) and the dummy's worn armour matches its
        // poise outfit piece for piece.
        let weapon = db.get::<tes3::esp::Weapon>(&RecordId::new(held)).unwrap();
        let stats = mw_player_bevy::defense::weapon_stats(weapon);
        let d = &weapon.data;
        assert_eq!(
            stats.ranges,
            [(d.chop_min, d.chop_max), (d.slash_min, d.slash_max), (d.thrust_min, d.thrust_max)].map(|(a, b)| (f32::from(a), f32::from(b)))
        );
        assert!((stats.weight - d.weight).abs() < 1e-6);
        assert_eq!(stats.normal, d.flags.is_empty() && weapon.enchanting.is_empty());
        eprintln!("{held}: {stats:?}");
        let worn = mw_player_bevy::defense::npc_armour(db, &rules, &RecordId::new(DUMMY_RECORD));
        assert_eq!(worn.iter().map(|p| p.part).collect::<Vec<_>>(), outfit.iter().map(|(p, _)| *p).collect::<Vec<_>>());
    }

    /// CB-17a is reachable: the level's townspeople stand within the NPC fighters' promote radius of the start (so
    /// drawing there promotes them; `mw.combat.npc.promote_radius_m` at its default) and, over the real install, are
    /// `NPC_` records (level actors: walkers) that dress a hit material per armour slot and an outfit for their poise.
    /// What promotion, a hit, the knockdown blow and a death do to such a walker: `mw_player_bevy` `tests_npc`.
    #[test]
    fn real_install_the_townspeople_to_strike_are_reachable() {
        use sf_records::RecordId;
        let (_, level) = crate::level::find(LEVEL).expect("the sparring level loads");
        let start = level.spawn("start").expect("a start").at;
        let npc = CombatTuning::default().npc;
        assert_eq!(level.actors.len(), 2, "two townspeople");
        for a in &level.actors {
            let at = level.spawn(&a.spawn).expect("the actor's spawn").at;
            assert!(npc.promotes(at.distance(start)), "{} {:.1} m from the start", a.id, at.distance(start));
            assert!(a.path.is_none() && a.action.is_none(), "{} stands still", a.id);
        }
        let Some(content) = mw_testkit::vanilla() else { return };
        let db = &content.db;
        let actors = crate::level::actors::resolve(&level, db);
        assert_eq!(actors.len(), 2, "both records resolve");
        let rules = mw_actors::equip::EquipRules::from_db(db);
        for a in &actors {
            assert_eq!(a.kind, mw_actors::NPC_KIND, "{} is an NPC", a.def.id);
            let id = RecordId::new(&a.def.id);
            let materials = mw_player_bevy::hit_feel::npc_materials(db, &rules, &id);
            assert_eq!(materials.len(), mw_player_bevy::hit_feel::ARMOUR_SLOTS.len(), "{} dresses a material per slot", a.def.id);
            let outfit = mw_player_bevy::poise::npc_outfit(db, &rules, &id);
            let level_of = db.get::<tes3::esp::Npc>(&id).map(|n| n.data.level);
            eprintln!("{}: level {level_of:?}, outfit {outfit:?}", a.def.id);
        }
    }

    /// CB-23 is reachable (Delirium v2 D4): townsperson-1 stands on the ledge's top 0.5 m from its east edge and
    /// townsperson-2 0.75 m in front of the wall, both east of the start (a blow from the west pushes them over the edge,
    /// into the wall); the level's collision, inserted as the game does (fixed meshes, `Layer::STATIC`), is what the
    /// takeover's ground query (`PhysicsWorld::static_triangles`, the patch half size) finds around each of them: the
    /// ledge's top and its east face beside the first, the wall's west face beside the second.
    #[test]
    fn the_townspeople_stand_by_a_ledge_and_a_wall_the_ground_query_sees() {
        use sf_controller::{CollisionMesh, SurfaceId};
        use sf_coords::{WorldPos, WorldTransform};
        use sf_physics::{BodyDesc, Layer, MeshShape, PhysicsParams, PhysicsWorld, ShapeRef};
        let (_, level) = crate::level::find(LEVEL).expect("the sparring level loads");
        let object = |name: &str| level.objects.iter().find(|o| o.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("{name}"));
        let (ledge, wall) = (object("ledge"), object("wall"));
        assert!(ledge.collide && wall.collide, "both collide");
        let start = level.spawn("start").expect("a start").at;
        let (on_ledge, by_wall) = (level.spawn("townsperson-1").unwrap().at, level.spawn("townsperson-2").unwrap().at);
        assert!(on_ledge.x > start.x && by_wall.x > start.x, "east of the start: struck from the west");
        let mut world = PhysicsWorld::new(WorldPos::ORIGIN, PhysicsParams::default());
        for o in level.objects.iter().filter(|o| o.collide) {
            let data = o.mesh();
            let mesh = CollisionMesh { positions: data.positions.clone(), triangles: data.triangles(), surfaces: vec![SurfaceId::DEFAULT; data.indices.len() / 3] };
            let pose = WorldTransform { pos: WorldPos::from_f64(o.at.as_dvec3()), rotation: o.rotation(), scale: Vec3::ONE };
            world.insert(&BodyDesc::fixed(pose, ShapeRef::Mesh(MeshShape::new(&mesh).expect("a mesh")), Layer::STATIC));
        }
        world.refresh_queries();
        // The takeover's patch: 3 m each way, 3 m up and down (`mw_delirium::ground`, sim Z = world Y).
        let half = Vec3::splat(3.0);
        let normal = |t: &[Vec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).normalize();
        let mut tris = Vec::new();
        world.static_triangles(WorldPos::from_f64(on_ledge.as_dvec3()), half, Layer::WORLD, &mut tris);
        let top = tris.iter().filter(|t| normal(t).y > 0.99 && t.iter().all(|v| v.y.abs() < 1e-3)).count();
        let edge = tris.iter().filter(|t| normal(t).x > 0.99 && t.iter().all(|v| (v.x - 0.5).abs() < 1e-3)).count();
        assert!(top >= 2 && edge >= 2, "the ledge's top under townsperson-1 and its east face 0.5 m behind ({top}, {edge})");
        tris.clear();
        world.static_triangles(WorldPos::from_f64(by_wall.as_dvec3()), half, Layer::WORLD, &mut tris);
        let face = tris.iter().filter(|t| normal(t).x < -0.99 && t.iter().all(|v| (v.x - 0.75).abs() < 1e-3)).count();
        assert!(face >= 2, "the wall's west face 0.75 m behind townsperson-2 ({face})");
    }
}
