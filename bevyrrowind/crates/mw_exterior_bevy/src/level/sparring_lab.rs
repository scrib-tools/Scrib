//! The swing feel gate (scene `level-sparring`; combat.md row C-G, owner check CB-1r): the sparring level
//! gains the gate's live keys and one overlay line.
//!
//! - **K** cycles the clip source the sword's Morrowind swings play (`mw_player_bevy::combat::ClipSource`:
//!   AN34's per-phase retime, or the clips at their own speed); the sheet re-cooks on the spot.
//! - **N** switches the hit feel (hit-stop, shake, view kick, rumble: `sf_combat_bevy::HitFeelSettings`).
//! - **Tab** (the game's view key) flips third / first person; the line says which is live.
//! - The cook's tunables (`mw.combat.clips.*`, `.accent.*`: windows, phase rates, step-in, accents) are
//!   registered here, so the console `set` and the dev tunables panel retune the swings live.
//!
//! The one line states what is live (view, clips, hit feel), then the fight keys, and ends with the last
//! key's confirmation (owner 2026-11-26: minimal overlay, a visible confirmation of every action).

use bevy::prelude::*;
use mw_player_bevy::combat::{CombatTuning, PlayerView, live_tunables};
use sf_tunables_bevy::sf_tunables::AnyDef;
use sf_tunables_bevy::{Tunables, TunablesAppExt};

/// The level's name: the gate's keys and overlay run in it.
pub const LEVEL: &str = "sparring";

/// Cycles the clip source.
pub const SOURCE_KEY: KeyCode = KeyCode::KeyK;
/// Switches the hit feel.
pub const FEEL_KEY: KeyCode = KeyCode::KeyN;

/// The overlay line.
#[derive(Component)]
pub struct SparringLabText;

/// The last key's confirmation (empty before the first press).
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct LastPress(pub String);

/// Adds the gate's keys, live tunables and overlay to a level run.
pub fn add(app: &mut App) {
    let defs: Vec<&dyn AnyDef> = live_tunables().map(|d| d as &dyn AnyDef).collect();
    app.register_tunables(&defs)
        .init_resource::<CombatTuning>()
        .init_resource::<PlayerView>()
        .init_resource::<LastPress>()
        .add_systems(Startup, spawn_overlay)
        .add_systems(Update, (keys, read_tunables, overlay).chain().before(mw_player_bevy::combat::retune_sheet).before(mw_player_bevy::combat::follow_tuning));
}

fn spawn_overlay(mut commands: Commands) {
    commands.spawn((
        SparringLabText,
        Text::new(line(false, &CombatTuning::default(), "")),
        TextFont::from_font_size(15.0),
        TextColor(Color::srgb(0.95, 0.95, 0.85)),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
        Node { position_type: PositionType::Absolute, bottom: Val::Px(6.0), left: Val::Px(6.0), padding: UiRect::all(Val::Px(6.0)), ..Node::default() },
    ));
}

/// The overlay's text: what is live, the keys, the last press's confirmation.
pub fn line(first_person: bool, t: &CombatTuning, last: &str) -> String {
    let view = if first_person { "first person" } else { "third person" };
    let feel = if t.hit_feel { "ON" } else { "OFF" };
    let keys = format!(
        "Tab view: {view} | K clips: {} | N hit feel: {feel} | F ready, LMB light, R heavy, RMB guard, Shift roll, MMB lock",
        t.source.label()
    );
    if last.is_empty() { keys } else { format!("{keys} | {last}") }
}

fn keys(input: Option<Res<ButtonInput<KeyCode>>>, mut tuning: ResMut<CombatTuning>, mut last: ResMut<LastPress>) {
    let Some(input) = input else { return };
    if input.just_pressed(SOURCE_KEY) {
        tuning.source = tuning.source.next();
        last.0 = format!("clips set: {}", tuning.source.label());
    }
    if input.just_pressed(FEEL_KEY) {
        tuning.hit_feel = !tuning.hit_feel;
        last.0 = format!("hit feel set: {}", if tuning.hit_feel { "ON" } else { "OFF" });
    }
}

/// Copies the cook's live tunables into [`CombatTuning`] when one changed.
fn read_tunables(tunables: Res<Tunables>, mut tuning: ResMut<CombatTuning>) {
    let mut next = *tuning;
    next.read_tunables(|d| tunables.id_of(d).map_or_else(|_| d.default_value(), |id| tunables.read(id)));
    if next != *tuning {
        *tuning = next;
    }
}

#[allow(clippy::needless_pass_by_value)]
fn overlay(view: Res<PlayerView>, tuning: Res<CombatTuning>, last: Res<LastPress>, mut text: Query<&mut Text, With<SparringLabText>>) {
    let s = line(view.first_person, &tuning, &last.0);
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
        add(&mut app);
        app.update();
        app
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
            let mut tunables = app.world_mut().resource_mut::<Tunables>();
            let def = live_tunables().find(|d| d.name() == "mw.combat.clips.step.max_m").expect("the step-in max is live");
            let id = tunables.id_of(def).unwrap();
            tunables.set(id.untyped(), sf_tunables_bevy::sf_tunables::Type::to_value(0.5_f32)).unwrap();
        }
        app.update();
        assert!((app.world().resource::<CombatTuning>().windows.step.0 - 0.5).abs() < 1e-6);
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
    }
}
