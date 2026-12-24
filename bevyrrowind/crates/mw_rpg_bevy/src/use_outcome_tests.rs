//! `IN49b` headless tests of the exchange: made-up objects from record files, used through the real plugin (a command,
//! the gates, the default), on the player's real bag and sheet: who pays, who gets, what is told and heard.

use std::time::Duration;

use bevy_app::Last;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_game_core::player::PlayerCharacter;
use sf_interaction_bevy::sf_interaction::data::{ObjectFacts, Vocabulary, register_kinds};
use sf_interaction_bevy::sf_interaction::{Frame, UserKey};
use sf_interaction_bevy::{ActivateCommand, IndexChange, InteractionPlugin, Resolved, ScriptActivate, rebuild_interaction_data};
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_script_bevy::ScriptsPlugin;
use sf_script_bevy::sf_script::Handle;
use sf_stats_bevy::Stats;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;
use crate::effects::test_records::{MISC_ITEM, RESTORE_HEALTH_POTION, spell_db};

const BASIN: PlacementId = PlacementId(80);
const NPC_HANDLE: Handle = Handle(900);
/// The index's place of the basin, and the origin cell's corner: heard 4 m east of it.
const AT: [f32; 3] = [260.0, 1.0, 5.0];

/// A basin fills a bottle, is drunk from, dries for a while when emptied, and wants an item nobody has.
const BASE: &str = r#"[
    define(kind: "sf.interact.verb", id: "fill", value: (label: "Fill", priority: 2)),
    define(kind: "sf.interact.verb", id: "drink", value: (label: "Drink")),
    define(kind: "sf.interact.verb", id: "bless", value: (label: "Bless")),
    define(kind: "sf.interact.verb", id: "guarded", value: (label: "Guarded")),
    define(kind: "sf.interact.verb", id: "odd", value: (label: "Odd")),
    define(kind: "sf.interact.verb", id: "browse", value: (label: "Browse")),
    define(kind: "sf.interact.verb", id: "peer", value: (label: "Peer")),
    define(kind: "sf.interact.verb", id: "hum", value: (label: "Hum")),
    define(kind: "sf.interact.verb", id: "hush", value: (label: "Hush")),
    define(kind: "sf.interact.outcome", id: "hum", value: (verb: "hum", adds: { "humming": UntilRemoved }, sound: "splash", held: ())),
    define(kind: "sf.interact.outcome", id: "hush", value: (verb: "hush", removes: ["humming"])),
    define(kind: "sf.interact.outcome", id: "browse", value: (verb: "browse", opens: "made_up_screen")),
    define(kind: "sf.interact.outcome", id: "peer", value: (verb: "peer", opens: "no_such_screen")),
    define(kind: "sf.interact.def", id: "basins", value: (verbs: {
        "fill": (), "drink": (), "bless": (), "guarded": (), "odd": (), "browse": (), "peer": (), "hum": (), "hush": (),
    })),
    define(kind: "sf.interact.bind", id: "basins", value: (match: (prefix: "basin_"), def: "basins")),
    define(kind: "sf.interact.outcome", id: "fill", value: (
        verb: "fill", takes: { "misc_test_bottle": 1 }, gives: { "p_test_restore_health": 2 },
        adds: { "rippling": Secs(5.0) }, say: "touch-filled", sound: "splash",
    )),
    define(kind: "sf.interact.outcome", id: "drink", value: (
        verb: "drink", stats: { "fatigue": 15.0, "strength": 3.0, "no_such_pool": 1.0 }, clip: "sip", effect: "ripples", say: "touch-drank",
    )),
    define(kind: "sf.interact.outcome", id: "bless", value: (
        verb: "bless", takes: { "no_such_thing": 1 }, adds: { "blessed": UntilRemoved }, say: "touch-filled",
    )),
    define(kind: "sf.interact.outcome", id: "guarded", value: (
        verb: "guarded", needs: [(tags: (all: ["rippling"]), say: "touch-still")], takes: { "misc_test_bottle": 1 }, say: "touch-drank",
    )),
    define(kind: "sf.interact.outcome", id: "odd", value: (
        verb: "odd", gives: { "no_such_thing": 1 }, sound: "no_such_cue", say: "touch-drank",
    )),
]"#;

const WORDS: &str = "touch-filled = Filled.\ntouch-drank = Cool water.\ntouch-still = The water is still.\n";

#[derive(Resource, Default)]
struct Heard(Vec<PlaySound>);

fn hear(mut heard: ResMut<Heard>, mut sounds: MessageReader<PlaySound>) {
    heard.0.extend(sounds.read().cloned());
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, ScriptsPlugin, InteractionPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(WorldOrigin::new(None, IVec3::new(1, 0, 0)))
        .init_resource::<Heard>()
        .init_resource::<Toasts>()
        .add_systems(Last, hear);
    let db = spell_db(&[]);
    crate::stats::add(&mut app, Some(db.clone()));
    app.insert_resource(Rpg::new(db.clone()).expect("rpg host")).insert_resource(ItemRecords(db));
    let en: sf_ui::LanguageIdentifier = "en".parse().unwrap();
    let words = |id: &str, text: String| sf_ui::L10nSource { mod_id: id.into(), locale: en.clone(), path: format!("l10n/en/{id}.ftl"), text };
    let shipped = words("bevyrrowind", mw_base::GAME.text("l10n/en/bevyrrowind.ftl"));
    let (localizer, issues) = sf_ui::Localizer::build(std::slice::from_ref(&en), &[shipped, words("made_up", WORDS.into())], false);
    assert!(issues.is_empty(), "{issues:?}");
    app.insert_resource(UiLocalizer(localizer));
    let mut cues = AudioCues::default();
    let group = cues.0.default_group.clone();
    cues.0.insert(RecordId::new("splash"), group);
    app.insert_resource(cues);
    add(&mut app);
    app.update();

    let mut records = RecordDb::new();
    register_kinds(&mut records).expect("kinds");
    let source = records.add_source("made_up", &[]);
    let done = apply_record_file(&mut records, source, BASE, RecordFormat::Ron).expect("parses");
    assert!(done.errors.is_empty(), "{:?}", done.errors);
    rebuild_interaction_data(app.world_mut(), &records, &Vocabulary::default());
    let facts = ObjectFacts { record: RecordId::new("basin_stone"), model: None, class: TagId::of("stone") };
    let Resolved::Data(def) = app.world_mut().resource_mut::<InteractionData>().resolve(&facts, None) else { panic!("bound") };
    let owner = app.world_mut().spawn_empty().id();
    app.world_mut().write_message(IndexChange::Insert {
        placement: BASIN,
        def: std::sync::Arc::new(def.def.clone()),
        object: Frame { translation: AT.into(), ..Frame::default() },
        owner,
        disabled: [].into_iter().collect(),
    });
    frames(&mut app);
    app
}

fn frames(app: &mut App) {
    (0..3).for_each(|_| app.update());
}

fn press(app: &mut App, actor: Handle, verb: &str) {
    app.world_mut().write_message(ActivateCommand {
        user: UserKey::Player(HOST_KEY),
        actor,
        target: BASIN,
        verb: Some(TagId::of(verb)),
        slot: None,
        priority: 200,
        tags: [].into_iter().collect(),
    });
}

fn use_it(app: &mut App, verb: &str) {
    press(app, PLAYER, verb);
    frames(app);
}

fn count(app: &App, item: &str) -> u64 {
    app.world().resource::<Rpg>().state.pc.loadout.count(&RecordId::new(item))
}

fn bottles(app: &mut App, n: u32) {
    give(&mut app.world_mut().resource_mut::<Rpg>().state, PlayerId::HOST, &RecordId::new(MISC_ITEM), n, Attrs::new());
}

/// The toasts on screen, a repeat as often as it was pushed.
fn told(app: &App) -> Vec<String> {
    app.world().resource::<Toasts>().queue().visible().iter().flat_map(|t| (0..t.count).map(|_| t.text.clone())).collect()
}

fn state(app: &App, tag: &str) -> bool {
    app.world().resource::<InteractionStateTags>().tags(BASIN).contains(&TagId::of(tag))
}

/// The player's fatigue and Strength now.
fn body(app: &mut App) -> (f32, f32) {
    let stats = app.world().resource::<MwStats>().clone();
    let table = &stats.table.table;
    let sheet = app.world_mut().query_filtered::<&Stats, With<PlayerCharacter>>().single(app.world()).unwrap();
    let view = sheet.sheet.view(table);
    (view.current(table.find("fatigue").unwrap()), view.base(table.find("strength").unwrap()))
}

#[test]
fn a_use_nobody_can_pay_is_refused_with_its_reason_and_changes_nothing() {
    let mut app = app();
    use_it(&mut app, "fill");
    assert_eq!((count(&app, MISC_ITEM), count(&app, RESTORE_HEALTH_POTION)), (0, 0));
    assert!(!state(&app, "rippling"));
    assert_eq!(told(&app), ["You do not have what this needs."]);
    assert!(app.world().resource::<Heard>().0.is_empty());
}

#[test]
fn a_paid_use_takes_gives_tells_and_sounds_once_at_the_object() {
    let mut app = app();
    bottles(&mut app, 2);
    use_it(&mut app, "fill");
    frames(&mut app);
    assert_eq!((count(&app, MISC_ITEM), count(&app, RESTORE_HEALTH_POTION)), (1, 2));
    assert!(state(&app, "rippling"));
    assert_eq!(told(&app), ["Filled."]);
    let heard = &app.world().resource::<Heard>().0;
    assert_eq!(heard.as_slice(), [PlaySound { cue: RecordId::new("splash"), at: SoundAt::Point([4.0, 1.0, 5.0].into()) }]);
}

#[test]
fn two_uses_of_one_frame_share_the_bag() {
    let mut app = app();
    bottles(&mut app, 1);
    press(&mut app, PLAYER, "fill");
    press(&mut app, PLAYER, "fill");
    frames(&mut app);
    assert_eq!((count(&app, MISC_ITEM), count(&app, RESTORE_HEALTH_POTION)), (0, 2));
    let mut told = told(&app);
    told.sort();
    assert_eq!(told, ["Filled.", "You do not have what this needs."]);
}

#[test]
fn a_drink_restores_a_pool_and_never_moves_another_stat() {
    let mut app = app();
    let stats = app.world().resource::<MwStats>().clone();
    let fatigue = stats.table.table.find("fatigue").unwrap();
    let drain = StatOp::PoolAdjust { pool: fatigue, delta: -40.0, below_zero: false, above_max: false };
    app.world_mut().write_message(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Debug, vec![drain]));
    frames(&mut app);
    let before = body(&mut app);
    use_it(&mut app, "drink");
    let after = body(&mut app);
    assert!((after.0 - before.0 - 15.0).abs() < 1.0, "{before:?} -> {after:?}");
    assert!((after.1 - before.1).abs() < f32::EPSILON);
    assert_eq!(told(&app), ["Cool water."]);
}

#[derive(Resource, Default)]
struct Shown(Vec<UseGestureAsked>, Vec<PlayFx>);

/// The effect is everyone's; the gesture only the player's, for what their own hand used.
#[test]
fn an_effect_plays_at_the_object_and_only_the_players_own_use_is_a_gesture() {
    let mut app = app();
    app.world_mut().write_message(SetTunable::new("fx.uses.enabled", "true", SetBy::Console));
    frames(&mut app);
    app.init_resource::<Shown>().add_systems(Last, |mut g: MessageReader<UseGestureAsked>, mut fx: MessageReader<FxRequest>, mut shown: ResMut<Shown>| {
        shown.0.extend(g.read().cloned());
        shown.1.extend(fx.read().filter_map(|r| if let FxRequest::Play(p) = r { Some(p.clone()) } else { None }));
    });
    let at = WorldPos::from_f64(bevy_math::Vec3::from(AT).as_dvec3());
    let effect = PlayFx::new(RecordId::new("ripples"), FxPlace::World(at));
    let gesture = UseGestureAsked { clip: Some("sip".into()), at, held: None };
    use_it(&mut app, "drink");
    let shown = std::mem::take(&mut *app.world_mut().resource_mut::<Shown>());
    assert_eq!((shown.0, shown.1), (vec![gesture], vec![effect.clone()]));
    press(&mut app, NPC_HANDLE, "drink");
    frames(&mut app);
    app.world_mut().write_message(ScriptActivate { target: Handle(BASIN.0), actor: PLAYER, verb: Some(TagId::of("drink")) });
    frames(&mut app);
    let shown = app.world().resource::<Shown>();
    assert_eq!((shown.0.len(), shown.1.as_slice()), (0, [effect.clone(), effect].as_slice()));
    app.world_mut().resource_mut::<Shown>().1.clear();
    app.world_mut().write_message(SetTunable::new("fx.uses.enabled", "false", SetBy::Console));
    frames(&mut app);
    use_it(&mut app, "drink");
    let shown = app.world().resource::<Shown>();
    assert_eq!((shown.0.len(), shown.1.len()), (1, 0), "switched off, the use stays");
}

/// Only a screen somebody gave its name to, and only for the player's own hand.
#[test]
fn a_screen_is_asked_for_by_the_players_own_use_alone() {
    #[derive(Resource, Default)]
    struct Asked(Vec<UseScreenAsked>);
    let mut app = app();
    app.init_resource::<Asked>().add_systems(Last, |mut m: MessageReader<UseScreenAsked>, mut asked: ResMut<Asked>| asked.0.extend(m.read().cloned()));
    use_it(&mut app, "browse");
    assert!(app.world().resource::<Asked>().0.is_empty(), "no such screen yet");
    add_screen(&mut app, "made_up_screen");
    use_it(&mut app, "browse");
    let asked = UseScreenAsked { player: PlayerId::HOST, screen: "made_up_screen".into(), target: BASIN };
    assert_eq!(app.world().resource::<Asked>().0, [asked]);
    use_it(&mut app, "peer");
    press(&mut app, NPC_HANDLE, "browse");
    app.world_mut().write_message(ScriptActivate { target: Handle(BASIN.0), actor: PLAYER, verb: Some(TagId::of("browse")) });
    frames(&mut app);
    assert_eq!(app.world().resource::<Asked>().0.len(), 1);
}

#[test]
fn a_need_is_told_before_the_price() {
    let mut app = app();
    use_it(&mut app, "guarded");
    assert_eq!(told(&app), ["The water is still."]);
}

#[test]
fn an_unknown_item_or_cue_is_left_out_and_an_unknown_price_never_paid() {
    let mut app = app();
    use_it(&mut app, "bless");
    assert!(!state(&app, "blessed"));
    assert_eq!(told(&app), ["You do not have what this needs."]);
    use_it(&mut app, "odd");
    assert_eq!(told(&app).last().map(String::as_str), Some("Cool water."));
    assert!(app.world().resource::<Heard>().0.is_empty());
    assert_eq!(count(&app, "no_such_thing"), 0);
}

#[test]
fn anyone_else_is_heard_but_pays_and_gets_nothing() {
    let mut app = app();
    bottles(&mut app, 1);
    press(&mut app, NPC_HANDLE, "fill");
    frames(&mut app);
    assert_eq!((count(&app, MISC_ITEM), count(&app, RESTORE_HEALTH_POTION)), (1, 0));
    assert!(state(&app, "rippling"));
    assert!(told(&app).is_empty());
    assert_eq!(app.world().resource::<Heard>().0.len(), 1);
}

#[test]
fn a_locks_refusal_is_told_before_the_price() {
    let mut app = app();
    let lock = |mut pending: ResMut<PendingUses>| pending.uses_mut().iter_mut().for_each(|u| u.refuse(TagId::of("locked")));
    app.add_systems(Update, lock.in_set(ActivationSystems::Gates).before(OutcomeSystems::Gate));
    use_it(&mut app, "fill");
    assert_eq!(told(&app), ["It is locked."]);
}

/// A script's `Activate`, with the verb or without one, is refused as a hand's: the object does not change either.
#[test]
fn a_scripts_use_nobody_pays_changes_nothing() {
    let mut app = app();
    let script = |app: &mut App, verb: Option<&str>| {
        app.world_mut().write_message(ScriptActivate { target: Handle(BASIN.0), actor: PLAYER, verb: verb.map(TagId::of) });
        frames(app);
    };
    for verb in [Some("fill"), None] {
        script(&mut app, verb);
        assert_eq!((count(&app, RESTORE_HEALTH_POTION), state(&app, "rippling")), (0, false), "{verb:?}");
    }
    bottles(&mut app, 1);
    script(&mut app, None);
    assert_eq!((count(&app, MISC_ITEM), count(&app, RESTORE_HEALTH_POTION), state(&app, "rippling")), (0, 2, true));
}

/// A use that goes on is heard as a loop at its object, wherever the origin is, and fades when the use is over; the
/// voice is the audio plugin's part and stood in for here.
#[test]
fn a_held_use_is_a_loop_at_the_object_until_it_is_over() {
    use bevy_ecs::hierarchy::ChildOf;
    use bevy_math::Vec3;
    use bevy_transform::prelude::Transform;
    use sf_audio_bevy::{LoopEmitter, Voice};
    use sf_interaction_bevy::InteractionUser;

    let mut app = app();
    app.world_mut().spawn(InteractionUser { user: UserKey::Player(HOST_KEY), actor: PLAYER, priority: 200, tags: [].into_iter().collect() });
    let emitters = |app: &mut App| {
        let mut q = app.world_mut().query::<(Entity, &LoopEmitter, &Transform)>();
        q.iter(app.world()).map(|(e, l, t)| (e, l.cue.clone(), t.translation)).collect::<Vec<_>>()
    };
    let stop = |app: &mut App| {
        use_it(app, "hush");
        frames(app);
    };
    use_it(&mut app, "hum");
    assert!(app.world().resource::<Heard>().0.is_empty(), "no single sound");
    let all = emitters(&mut app);
    assert_eq!(all.len(), 1);
    let (e, cue, at) = all[0].clone();
    assert_eq!((cue, at), (RecordId::new("splash"), Vec3::new(4.0, 1.0, 5.0)));
    let voice = Voice { sound: RecordId::new("splash"), bus: sf_audio_bevy::sf_audio::Bus::Sfx, base: 1.0, level: 1.0, target: 1.0, looping: true };
    let voice = app.world_mut().spawn((voice, ChildOf(e))).id();
    app.insert_resource(WorldOrigin::new(None, IVec3::ZERO));
    app.update();
    assert_eq!(emitters(&mut app)[0].2, Vec3::from(AT), "the origin moved, it did not");
    assert!((app.world().get::<Voice>(voice).unwrap().target - 1.0).abs() < f32::EPSILON);
    stop(&mut app);
    assert!(app.world().get::<Voice>(voice).expect("fading").target.abs() < f32::EPSILON);
    app.world_mut().despawn(voice);
    app.update();
    assert!(emitters(&mut app).is_empty());

    // Left with the world, with no voice yet.
    use_it(&mut app, "hum");
    assert_eq!(emitters(&mut app).len(), 1);
    sf_interaction_bevy::forget_world(app.world_mut());
    app.update();
    assert!(emitters(&mut app).is_empty());
}
