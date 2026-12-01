//! The swing feel gate (scene `level-sparring`; combat.md row C-G, owner check CB-1r): the sparring level
//! gains the gate's live keys and one overlay line.
//!
//! - **K** cycles the clip source the sword's Morrowind swings play (`mw_player_bevy::combat::ClipSource`:
//!   AN34's per-phase retime, or the clips at their own speed); the sheet re-cooks on the spot.
//! - **N** switches the hit feel (hit-stop, shake, view kick, rumble: `sf_combat_bevy::HitFeelSettings`).
//! - **Tab** (the game's view key) flips third / first person; the line says which is live.
//! - **L** cycles the sparring dummy's armour for its poise pool (its own / bare / full heavy) and **U** turns
//!   poise pools on and off for everyone (`mw_player_bevy::poise::PoiseOverride`; owner check CB-10); the
//!   line shows the dummy's poise (current/max).
//! - **M** cycles the player's armour through real vanilla full sets (own / bare / glass / bonemold / ebony /
//!   daedric, `mw_player_bevy::poise::PlayerArmour`; owner check CB-19, roll by load C27): their records' weights
//!   set the player's equip load, so its roll; the line shows the set, its worn weight and the load class. Numbers
//!   only: the body keeps its look.
//! - **J** plays the next key-pose combat move on the player (AN37, owner check ANIM-13: backstep, 1H guard, parry,
//!   riposte, parried recoil, kick, jumping chop, 2H guard, shield guard; `mw_player_bevy::move_preview`), once, in
//!   place; the line names it.
//! - **I** arms the knockdown blow (owner check CB-3c, `mw_player_bevy::dummy::KnockdownBlow`): the sparring
//!   partner's next blow that lands unguarded knocks the player down (Morrowind's knockdown, then the get-up;
//!   no physics layer takes the player's body yet); the line says "armed" until it lands. Shift with no direction backsteps.
//! - **V** marks the sparring partner as a boss (owner check CB-18, `mw_player_bevy::dummy::DummyBoss`): the enemy
//!   bars show its boss bar at the bottom instead of the bar over its head; **Z** turns the poise (stance) meter under
//!   the enemy bars on and off (`CombatHudSettings::poise`, the options row's value until the options change it).
//! - **Townspeople** (owner check CB-17a): two level actors (`levels/sparring.ron`) 4 m east of the start become
//!   fighters near the drawn sword (`mw_player_bevy::npc_fighters`): they flinch, fall to the armed knockdown blow
//!   (I now primes them too) and die; they never strike back.
//! - The cook's tunables (`mw.combat.clips.*`, `.accent.*`: windows, phase rates, step-in, accents) are
//!   registered here, so the console `set` and the dev tunables panel retune the swings live.
//!
//! The one line states what is live (view, clips, hit feel), then the fight keys, and ends with the last
//! key's confirmation (owner 2026-11-26: minimal overlay, a visible confirmation of every action).

use bevy::prelude::*;
use mw_player_bevy::combat::{CombatHudSettings, CombatTuning, PlayerView};
use mw_player_bevy::dummy::{DummyBoss, KnockdownBlow};
use mw_player_bevy::move_preview::{self, MovePreview, POSE_MOVES};
use mw_player_bevy::poise::{DummyPoise, PlayerLoad, PoiseOverride};
use sf_action::LoadClass;

/// The level's name: the gate's keys and overlay run in it.
pub const LEVEL: &str = "sparring";

/// Cycles the clip source.
pub const SOURCE_KEY: KeyCode = KeyCode::KeyK;
/// Switches the hit feel.
pub const FEEL_KEY: KeyCode = KeyCode::KeyN;

/// Cycles the sparring dummy's armour (CB-10).
pub const ARMOUR_KEY: KeyCode = KeyCode::KeyL;
/// Turns poise pools on and off (CB-10).
pub const POISE_KEY: KeyCode = KeyCode::KeyU;
/// Cycles the player's armour (CB-19).
pub const PLAYER_ARMOUR_KEY: KeyCode = KeyCode::KeyM;

/// Plays the next key-pose move (ANIM-13).
pub const MOVES_KEY: KeyCode = KeyCode::KeyJ;

/// Arms the knockdown blow (CB-3c).
pub const KNOCKDOWN_KEY: KeyCode = KeyCode::KeyI;

/// Marks the sparring partner as a boss (CB-18).
pub const BOSS_KEY: KeyCode = KeyCode::KeyV;
/// Turns the enemy bars' poise meter on and off (CB-18).
pub const POISE_METER_KEY: KeyCode = KeyCode::KeyZ;

/// The player's words for [`POSE_MOVES`], in the same order.
pub const MOVE_LABELS: [&str; 9] =
    ["backstep", "1H guard", "parry", "riposte", "parried recoil", "kick", "jumping chop", "2H guard", "shield guard"];

/// The next move [`MOVES_KEY`] plays (index into [`POSE_MOVES`]).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MoveCursor(pub usize);

/// The overlay line.
#[derive(Component)]
pub struct SparringLabText;

/// The last key's confirmation (empty before the first press).
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct LastPress(pub String);

/// Adds the gate's keys and overlay to a level run (the combat tunables are the combat plugin's:
/// `mw_player_bevy::combat::register_tunables`, `read_tunables`).
pub fn add(app: &mut App) {
    move_preview::add(app);
    app.init_resource::<CombatTuning>()
        .init_resource::<PlayerView>()
        .init_resource::<PoiseOverride>()
        .init_resource::<LastPress>()
        .init_resource::<MoveCursor>()
        .init_resource::<KnockdownBlow>()
        .init_resource::<DummyBoss>()
        .init_resource::<CombatHudSettings>()
        .add_systems(Startup, spawn_overlay)
        .add_systems(Update, (keys, overlay).chain().before(mw_player_bevy::combat::retune_sheet).before(mw_player_bevy::combat::follow_tuning));
}

fn spawn_overlay(mut commands: Commands) {
    commands.spawn((
        SparringLabText,
        Text::new(line(false, &CombatTuning::default(), PoiseOverride::default(), (None, None), None, (false, false, false), "")),
        TextFont::from_font_size(15.0),
        TextColor(Color::srgb(0.95, 0.95, 0.85)),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
        Node { position_type: PositionType::Absolute, bottom: Val::Px(6.0), left: Val::Px(6.0), padding: UiRect::all(Val::Px(6.0)), ..Node::default() },
    ));
}

/// What the line shows of the fighters: the dummy's poise (current, max) and the player's worn weight and load class.
pub type Fighters = (Option<(f32, f32)>, Option<(f32, LoadClass)>);

/// The player's equip load for the line: worn weight and class (CB-19).
fn load_label((weight, class): (f32, LoadClass)) -> String {
    let class = match class {
        LoadClass::Light => "light",
        LoadClass::Medium => "medium",
        LoadClass::Heavy => "heavy",
        LoadClass::Over => "over",
    };
    format!("{weight:.0} wt, {class} roll")
}

/// The overlay's text: what is live (with the dummy's poise, current/max, and the player's worn weight and load
/// class as `(dummy, player)`, the last key-pose move played and `(knockdown blow armed, boss marked, poise meter on)`), the keys, the
/// last press's confirmation.
pub fn line(
    first_person: bool,
    t: &CombatTuning,
    poise: PoiseOverride,
    (dummy, player): Fighters,
    moved: Option<&str>,
    (knock, boss, meter): (bool, bool, bool),
    last: &str,
) -> String {
    let view = if first_person { "first person" } else { "third person" };
    let on_off = |b: bool| if b { "ON" } else { "OFF" };
    let pool = dummy.map_or_else(|| "none".to_owned(), |(cur, max)| format!("{cur:.0}/{max:.0}"));
    let load = player.map_or_else(|| "none".to_owned(), load_label);
    let keys = format!(
        "Tab view: {view} | K clips: {} | N hit feel: {} | L dummy armour: {} | U poise: {} (dummy {pool}) | M my armour: {} ({load}) | J move: {} | I knockdown blow: {} | V boss bar: {} | Z poise meter: {} | F ready, LMB light, R heavy, RMB guard, Shift roll (no direction: backstep), MMB lock",
        t.source.label(),
        on_off(t.hit_feel),
        poise.dummy.label(),
        on_off(poise.on),
        poise.player.label(),
        moved.unwrap_or("none"),
        if knock { "armed" } else { "off" },
        on_off(boss),
        on_off(meter),
    );
    if last.is_empty() { keys } else { format!("{keys} | {last}") }
}

#[allow(clippy::too_many_arguments)] // system parameters
fn keys(
    input: Option<Res<ButtonInput<KeyCode>>>,
    mut tuning: ResMut<CombatTuning>,
    mut poise: ResMut<PoiseOverride>,
    mut last: ResMut<LastPress>,
    mut cursor: ResMut<MoveCursor>,
    mut preview: ResMut<MovePreview>,
    mut knock: ResMut<KnockdownBlow>,
    (mut boss, mut hud): (ResMut<DummyBoss>, ResMut<CombatHudSettings>),
) {
    let Some(input) = input else { return };
    if input.just_pressed(BOSS_KEY) {
        boss.marked = !boss.marked;
        last.0 = format!("boss bar set: {}", if boss.marked { "ON" } else { "OFF" });
    }
    if input.just_pressed(POISE_METER_KEY) {
        hud.poise = !hud.poise;
        last.0 = format!("poise meter set: {}", if hud.poise { "ON" } else { "OFF" });
    }
    if input.just_pressed(KNOCKDOWN_KEY) {
        knock.armed = !knock.armed;
        (if knock.armed { "knockdown blow armed" } else { "knockdown blow off" }).clone_into(&mut last.0);
    }
    if input.just_pressed(MOVES_KEY) {
        let i = cursor.0 % POSE_MOVES.len();
        preview.request = Some(POSE_MOVES[i].to_owned());
        cursor.0 = i + 1;
        last.0 = format!("move {}/{}: {}", i + 1, POSE_MOVES.len(), MOVE_LABELS[i]);
    }
    if input.just_pressed(SOURCE_KEY) {
        tuning.source = tuning.source.next();
        last.0 = format!("clips set: {}", tuning.source.label());
    }
    if input.just_pressed(FEEL_KEY) {
        tuning.hit_feel = !tuning.hit_feel;
        last.0 = format!("hit feel set: {}", if tuning.hit_feel { "ON" } else { "OFF" });
    }
    if input.just_pressed(ARMOUR_KEY) {
        poise.dummy = poise.dummy.next();
        last.0 = format!("dummy armour set: {}", poise.dummy.label());
    }
    if input.just_pressed(PLAYER_ARMOUR_KEY) {
        poise.player = poise.player.next();
        last.0 = format!("my armour set: {}", poise.player.label());
    }
    if input.just_pressed(POISE_KEY) {
        poise.on = !poise.on;
        last.0 = format!("poise set: {}", if poise.on { "ON" } else { "OFF" });
    }
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn overlay(
    view: Res<PlayerView>,
    tuning: Res<CombatTuning>,
    poise: Res<PoiseOverride>,
    dummy: DummyPoise,
    player: PlayerLoad,
    last: Res<LastPress>,
    preview: Res<MovePreview>,
    knock: Res<KnockdownBlow>,
    (boss, hud): (Res<DummyBoss>, Res<CombatHudSettings>),
    mut text: Query<&mut Text, With<SparringLabText>>,
) {
    let moved = preview.playing.as_deref().and_then(|p| POSE_MOVES.iter().position(|m| *m == p)).map(|i| MOVE_LABELS[i]);
    let s = line(view.first_person, &tuning, *poise, (dummy.pool(), player.load()), moved, (knock.armed, boss.marked, hud.poise), &last.0);
    for mut t in &mut text {
        if t.0 != s {
            t.0.clone_from(&s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mw_player_bevy::combat::ClipSource;

    fn lab() -> App {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>();
        // The combat plugin's tunables, as the game has them beside the lab.
        mw_player_bevy::combat::register_tunables(&mut app);
        app.add_systems(Update, mw_player_bevy::combat::read_tunables.before(keys));
        add(&mut app);
        app.update();
        app
    }

    /// BG-126: the builtin mod's `combat.poise.*` records give the game's poise numbers (the
    /// values the removed `mw.combat.poise.*` copies held), read through the store.
    #[test]
    fn the_builtin_mod_sets_the_game_poise_numbers() {
        let mut app = App::new();
        mw_player_bevy::combat::register_tunables(&mut app);
        let mut t = app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>();
        let refused = mw_environment_bevy::shadow_tunables::apply_mod_records(&mut t, mw_environment_bevy::shadow_tunables::base_records());
        assert!(!refused.iter().any(|r| r.contains("combat.")), "{refused:?}");
        let mut tuning = CombatTuning::default();
        tuning.read_tunables(|d| t.id_of(d).map_or_else(|_| d.default_value(), |id| t.read(id)));
        let p = tuning.poise;
        assert_eq!((p.per_mv, p.regen_delay, p.regen_per_s, p.broken_s, p.knockdown_overflow), (20.0, 1.0, 0.1, 1.5, 0.5));
    }

    fn press(app: &mut App, key: KeyCode) {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
        app.update();
        let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        input.release(key);
        input.clear();
        app.update();
    }

    fn shown(app: &mut App) -> String {
        let mut q = app.world_mut().query_filtered::<&Text, With<SparringLabText>>();
        q.single(app.world()).expect("one line").0.clone()
    }

    /// Each key flips what it names and the line confirms it at once; a tunable `set` reaches the tuning.
    #[test]
    fn the_keys_flip_the_clip_source_and_hit_feel_and_the_line_confirms_each() {
        let mut app = lab();
        let start = shown(&mut app);
        assert!(start.starts_with("Tab view: third person | K clips: Morrowind retimed | N hit feel: ON"), "{start}");
        assert_eq!(app.world().resource::<CombatTuning>().source, ClipSource::Retimed);

        press(&mut app, SOURCE_KEY);
        assert_eq!(app.world().resource::<CombatTuning>().source, ClipSource::Raw);
        assert!(shown(&mut app).contains("K clips: Morrowind raw") && shown(&mut app).ends_with("clips set: Morrowind raw"));
        press(&mut app, SOURCE_KEY);
        assert_eq!(app.world().resource::<CombatTuning>().source, ClipSource::Retimed);

        press(&mut app, FEEL_KEY);
        assert!(!app.world().resource::<CombatTuning>().hit_feel);
        assert!(shown(&mut app).contains("N hit feel: OFF") && shown(&mut app).ends_with("hit feel set: OFF"));

        app.world_mut().resource_mut::<PlayerView>().first_person = true;
        app.update();
        assert!(shown(&mut app).starts_with("Tab view: first person"), "{}", shown(&mut app));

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

    /// CB-10's keys: L cycles the dummy's armour (own → bare → full heavy), U turns pools off and on; the line
    /// shows both and the dummy's pool ("none" here: no dummy) and confirms each press. What the switches do
    /// to the pool: `mw_player_bevy` `the_poise_override_dresses_sparring_dummies_and_switches_pools_off`.
    #[test]
    fn the_poise_keys_switch_the_override_and_the_line_confirms_each() {
        use mw_player_bevy::poise::DummyOutfit;
        let mut app = lab();
        assert!(shown(&mut app).contains("L dummy armour: own | U poise: ON (dummy none)"), "{}", shown(&mut app));
        press(&mut app, ARMOUR_KEY);
        assert_eq!(app.world().resource::<PoiseOverride>().dummy, DummyOutfit::Bare);
        assert!(shown(&mut app).ends_with("dummy armour set: bare"), "{}", shown(&mut app));
        press(&mut app, ARMOUR_KEY);
        assert_eq!(app.world().resource::<PoiseOverride>().dummy, DummyOutfit::Heavy);
        assert!(shown(&mut app).contains("L dummy armour: full heavy") && shown(&mut app).ends_with("dummy armour set: full heavy"));
        press(&mut app, POISE_KEY);
        assert!(!app.world().resource::<PoiseOverride>().on);
        assert!(shown(&mut app).contains("U poise: OFF") && shown(&mut app).ends_with("poise set: OFF"));
        assert!(line(false, &CombatTuning::default(), PoiseOverride::default(), (Some((37.4, 100.0)), None), None, (false, false, false), "").contains("(dummy 37/100)"));
    }

    /// CB-19's key: M cycles the player's armour (own → bare → glass → bonemold → ebony → daedric → own); the line
    /// names the set with the player's worn weight and load class ("none" here: no player) and confirms each press.
    /// What a set does to the player's load and pool: `mw_player_bevy`
    /// `the_player_armour_override_dresses_the_player_and_sets_its_load`; the real sets:
    /// `real_install_the_player_armour_sets_are_reachable`.
    #[test]
    fn the_player_armour_key_cycles_the_sets_and_the_line_confirms_each() {
        use mw_player_bevy::poise::PlayerArmour;
        let mut app = lab();
        assert!(shown(&mut app).contains("| M my armour: own (none) |"), "{}", shown(&mut app));
        for (set, label) in [
            (PlayerArmour::Bare, "bare"),
            (PlayerArmour::Glass, "glass"),
            (PlayerArmour::Bonemold, "bonemold"),
            (PlayerArmour::Ebony, "ebony"),
            (PlayerArmour::Daedric, "daedric"),
            (PlayerArmour::Own, "own"),
        ] {
            press(&mut app, PLAYER_ARMOUR_KEY);
            assert_eq!(app.world().resource::<PoiseOverride>().player, set);
            let s = shown(&mut app);
            assert!(s.contains(&format!("| M my armour: {label} (")) && s.ends_with(&format!("my armour set: {label}")), "{s}");
        }
        assert_eq!(app.world().resource::<PoiseOverride>().dummy, mw_player_bevy::poise::DummyOutfit::Own, "the dummy's armour untouched");
        let s = line(false, &CombatTuning::default(), PoiseOverride::default(), (None, Some((206.4, LoadClass::Heavy))), None, (false, false, false), "");
        assert!(s.contains("| M my armour: own (206 wt, heavy roll) |"), "{s}");
    }

    /// CB-19 is reachable: over the real install every set M puts on is whole (each id an armour record of the
    /// part it names), weighs what combat-adapter.md "Roll by load" says (UESP), and at Strength 50 falls in the
    /// class the check asks about with the default tunables: glass light, bonemold medium, ebony heavy, daedric over.
    #[test]
    fn real_install_the_player_armour_sets_are_reachable() {
        use mw_player_bevy::poise::{PlayerArmour, set_outfit_and_weight};
        use sf_vfs::Vfs;
        let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return;
        };
        let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
        let db = mw_records::load(&vfs, &install.game_files()).unwrap().db;
        let rules = mw_actors::equip::EquipRules::from_db(&db);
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
            let (pieces, worn) = set_outfit_and_weight(&db, &rules, ids);
            assert_eq!(pieces.len(), ids.len(), "{}: every id is an armour record", set.label());
            let ratio = tuning.load.ratio(worn, capacity, 0.0);
            eprintln!("{}: {worn} wt, ratio {ratio:.2}, pieces {pieces:?}", set.label());
            assert!((worn - weight).abs() < 1e-3, "{}: {worn}", set.label());
            assert_eq!(tuning.load_tiers.classify(ratio), class, "{} at Strength 50", set.label());
        }
    }

    /// ANIM-13's key: J asks the player's avatar for each key-pose move in turn (all nine, then round again) and the
    /// line confirms each press by name; with no avatar here nothing plays, so the live part says "none". That each
    /// move plays in the full-body slot: `mw_player_bevy` `each_pose_move_plays_once_in_the_full_body_slot`; that the
    /// baked humanoid graph names every slot, from Morrowind's clips: `mw_bake` `every_pose_move_bakes_and_spans_its_keys`.
    #[test]
    fn the_moves_key_cycles_the_key_pose_moves_and_the_line_confirms_each() {
        let mut app = lab();
        assert!(shown(&mut app).contains("| J move: none |"), "{}", shown(&mut app));
        for (i, label) in MOVE_LABELS.iter().enumerate() {
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(MOVES_KEY);
            app.update();
            let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            input.release(MOVES_KEY);
            input.clear();
            app.update();
            // The request was taken (no avatar here: nothing starts).
            assert_eq!(*app.world().resource::<MovePreview>(), MovePreview::default());
            assert!(shown(&mut app).ends_with(&format!("move {}/9: {label}", i + 1)), "{}", shown(&mut app));
        }
        assert_eq!(app.world().resource::<MoveCursor>().0, 9);
        press(&mut app, MOVES_KEY);
        assert!(shown(&mut app).ends_with("move 1/9: backstep"), "{}", shown(&mut app));
        assert!(line(false, &CombatTuning::default(), PoiseOverride::default(), (None, None), Some("kick"), (false, false, false), "").contains("| J move: kick |"));
    }

    /// CB-18's keys: V marks the sparring partner as a boss and Z turns the poise meter on, each back off on a second
    /// press; the line says which and confirms each press. What the mark does to the bars: `mw_player_bevy`
    /// `the_sparring_partner_can_be_locked_hit_and_marked_a_boss` (the reachability test).
    #[test]
    fn the_boss_and_poise_meter_keys_flip_and_the_line_confirms_each() {
        let mut app = lab();
        assert!(shown(&mut app).contains("| V boss bar: OFF | Z poise meter: OFF |"), "{}", shown(&mut app));
        press(&mut app, BOSS_KEY);
        assert!(app.world().resource::<DummyBoss>().marked);
        assert!(shown(&mut app).contains("V boss bar: ON") && shown(&mut app).ends_with("boss bar set: ON"), "{}", shown(&mut app));
        press(&mut app, POISE_METER_KEY);
        assert!(app.world().resource::<CombatHudSettings>().poise);
        assert!(shown(&mut app).contains("Z poise meter: ON") && shown(&mut app).ends_with("poise meter set: ON"), "{}", shown(&mut app));
        press(&mut app, BOSS_KEY);
        press(&mut app, POISE_METER_KEY);
        assert!(!app.world().resource::<DummyBoss>().marked && !app.world().resource::<CombatHudSettings>().poise);
        assert!(shown(&mut app).ends_with("poise meter set: OFF"), "{}", shown(&mut app));
    }

    /// CB-3c's key: I arms the knockdown blow and disarms it, the line says which and confirms each press. What the
    /// armed blow does to the player (knocked down once through a pool that would hold, then disarmed):
    /// `mw_player_bevy` `the_armed_knockdown_blow_lands_once_then_disarms`; the fall and get-up under the takeover:
    /// `a_knocked_down_fighter_is_held_until_the_physics_layer_hands_it_back`; the backstep on a neutral Shift tap:
    /// `a_neutral_dodge_tap_backsteps_and_a_directed_one_rolls`; the sheet's slots on Morrowind's baked clips:
    /// `mw_bake` `the_sword_knockdown_and_backstep_play_baked_clips`.
    #[test]
    fn the_knockdown_key_arms_the_blow_and_the_line_confirms_each() {
        let mut app = lab();
        assert!(shown(&mut app).contains("| I knockdown blow: off |"), "{}", shown(&mut app));
        press(&mut app, KNOCKDOWN_KEY);
        assert!(app.world().resource::<KnockdownBlow>().armed);
        assert!(shown(&mut app).contains("| I knockdown blow: armed |") && shown(&mut app).ends_with("knockdown blow armed"), "{}", shown(&mut app));
        press(&mut app, KNOCKDOWN_KEY);
        assert!(!app.world().resource::<KnockdownBlow>().armed);
        assert!(shown(&mut app).contains("| I knockdown blow: off |") && shown(&mut app).ends_with("knockdown blow off"), "{}", shown(&mut app));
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
        use sf_vfs::Vfs;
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
        let partner = mw_combat::sparring(mw_combat::SPARRING).expect("sparring.ron").reach;
        assert!(partner <= 1.5, "the partner swings only from where its light1 lands (1.50 m): {partner}");

        let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return;
        };
        let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
        let db = mw_records::load(&vfs, &install.game_files()).unwrap().db;
        for sound in ["Light Armor Hit", "Medium Armor Hit", "Heavy Armor Hit", "Health Damage"] {
            assert!(db.get::<tes3::esp::Sound>(&RecordId::new(sound)).is_some(), "sound record {sound}");
        }
        let held = &level.player_held[0];
        assert!(db.get::<tes3::esp::Weapon>(&RecordId::new(held)).is_some(), "weapon record {held}");
        let rules = mw_actors::equip::EquipRules::from_db(&db);
        let materials = mw_player_bevy::hit_feel::npc_materials(&db, &rules, &RecordId::new(DUMMY_RECORD));
        assert_eq!(materials.len(), mw_player_bevy::hit_feel::ARMOUR_SLOTS.len(), "{DUMMY_RECORD} dresses a material per slot");
        // C3a-mw: the dummy's worn outfit gives its poise pool (its sheet's attributes add on top in play).
        let outfit = mw_player_bevy::poise::npc_outfit(&db, &rules, &RecordId::new(DUMMY_RECORD));
        let pool = mw_player_bevy::poise::params::PoiseParams::default().pool_max(&outfit, 0.0, 0.0);
        eprintln!("{DUMMY_RECORD}: outfit {outfit:?}, poise pool before attributes {pool}");
        assert!(pool >= mw_player_bevy::poise::params::BASE.default_value(), "{pool}");
        // C27: the dummy's worn weight (its equip load), and the full sets the load share is calibrated on
        // (combat-adapter.md "Roll by load", UESP) weigh what the records say.
        let (_, worn) = mw_player_bevy::poise::npc_outfit_and_weight(&db, &rules, &RecordId::new(DUMMY_RECORD));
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
        let worn = mw_player_bevy::defense::npc_armour(&db, &rules, &RecordId::new(DUMMY_RECORD));
        assert_eq!(worn.iter().map(|p| p.part).collect::<Vec<_>>(), outfit.iter().map(|(p, _)| *p).collect::<Vec<_>>());
    }

    /// CB-17a is reachable: the level's townspeople stand within the NPC fighters' promote radius of the start (so
    /// drawing there promotes them; `mw.combat.npc.promote_radius_m` at its default) and, over the real install, are
    /// `NPC_` records (level actors: walkers) that dress a hit material per armour slot and an outfit for their poise.
    /// What promotion, a hit, the knockdown blow and a death do to such a walker: `mw_player_bevy` `tests_npc`.
    #[test]
    fn real_install_the_townspeople_to_strike_are_reachable() {
        use sf_records::RecordId;
        use sf_vfs::Vfs;
        let (_, level) = crate::level::find(LEVEL).expect("the sparring level loads");
        let start = level.spawn("start").expect("a start").at;
        let npc = CombatTuning::default().npc;
        assert_eq!(level.actors.len(), 2, "two townspeople");
        for a in &level.actors {
            let at = level.spawn(&a.spawn).expect("the actor's spawn").at;
            assert!(npc.promotes(at.distance(start)), "{} {:.1} m from the start", a.id, at.distance(start));
            assert!(a.path.is_none() && a.action.is_none(), "{} stands still", a.id);
        }
        let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return;
        };
        let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
        let db = mw_records::load(&vfs, &install.game_files()).unwrap().db;
        let actors = crate::level::actors::resolve(&level, &db);
        assert_eq!(actors.len(), 2, "both records resolve");
        let rules = mw_actors::equip::EquipRules::from_db(&db);
        for a in &actors {
            assert_eq!(a.kind, mw_actors::NPC_KIND, "{} is an NPC", a.def.id);
            let id = RecordId::new(&a.def.id);
            let materials = mw_player_bevy::hit_feel::npc_materials(&db, &rules, &id);
            assert_eq!(materials.len(), mw_player_bevy::hit_feel::ARMOUR_SLOTS.len(), "{} dresses a material per slot", a.def.id);
            let outfit = mw_player_bevy::poise::npc_outfit(&db, &rules, &id);
            let level_of = db.get::<tes3::esp::Npc>(&id).map(|n| n.data.level);
            eprintln!("{}: level {level_of:?}, outfit {outfit:?}", a.def.id);
        }
    }
}
