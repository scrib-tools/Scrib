//! What runs in the adapter while nobody commits a crime (`crate::rest`), counted by each system's last run; and that
//! the first cause after a long rest is handled on the tick (or frame) it always was. Made-up people and records.

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::change_detection::Tick;
use bevy_ecs::schedule::ScheduleLabel;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_walkers_bevy::physics::Dead;
use mw_walkers_bevy::walkers::{ActorSpace, MwGround};
use mw_rpg_bevy::dialogue::crime_hooks::{JailDue, JailStatus, MwCrimeScript, MwCrimeScriptCall};
use sf_ai::{DirectiveStack, GameTime, PerceptTarget};
use sf_ai_bevy::{AiActor, AiConcernPlugin, AiConcerning, AiDamaged, AiDirectives, AiObserver, AiSightPlugin, Perceivable};
use sf_character_bevy::Character;
use sf_controller::{Locomotion, MoverParams};
use sf_controller_bevy::Mover;
use sf_crime::{CrimeEffect, JailClock, JurisdictionId, ObjectLaw, Ownership, Sentence};
use sf_crime_bevy::{CrimeSentences, CrimeSpace, LawEffect, LawEnforcer, OffenceAssessed};
use sf_interaction_bevy::InteractionPlugin;
use sf_rpg::rules::DialogueTick;
use sf_script_bevy::sf_script::ScriptRuntime;
use sf_script_bevy::{Scripts, ScriptsPlugin};
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_ui_bevy::{ScreenStackRes, UiRegistryRes};
use tes3::esp::{Npc, Skill, SkillId};

use super::*;
use crate::tests_bounty::stat;
use crate::witness::MwPerson;

const GUARD: ActorKey = ActorKey(10);
const BAKER: ActorKey = ActorKey(20);
const RAT: ActorKey = ActorKey(30);
const SHELF: PlacementId = PlacementId(5);
const CHEST: PlacementId = PlacementId(6);
const PICK: &str = "zorp pick";

/// A stat table needs all of them.
const SKILLS: [SkillId; 27] = {
    use SkillId::*;
    [
        Block, Armorer, MediumArmor, HeavyArmor, BluntWeapon, LongBlade, Axe, Spear, Athletics, Enchant, Destruction,
        Alteration, Illusion, Conjuration, Mysticism, Restoration, Alchemy, Unarmored, Security, Sneak, Acrobatics,
        LightArmor, ShortBlade, Marksman, Mercantile, Speechcraft, HandToHand,
    ]
};

type Known = Vec<(&'static str, std::any::TypeId)>;

/// Systems by type: a system's name is not in a build without Bevy's `debug`.
macro_rules! known {
    ($($m:ident $(:: $f:ident)* $(<$g:ty>)?),* $(,)?) => {
        vec![$((stringify!($m $(:: $f)*), IntoSystem::into_system($m $(:: $f)* $(::<$g>)?).system_type())),*]
    };
}

fn fixed() -> Known {
    known![
        sync_view, locks::sync_lock_rules, locks::sync_lock_tools, pass_on, forward_takes, forward_breaks, confiscate_vetoed,
        forget_sold, reconcile_held, reload_fences,
        publish_vet, log_offences, security_uses, locks::apply_tool_wear, lock_view::tell_attempts, lock_view::send,
        bounty::sync_bounties, arrest::sync_jurisdictions, arrest::settle_dialogue_calls, arrest::arrest_talks,
        bounty::apply_law_effects, arrest::apply_arrest_effects, concern::log_concerns, concern::mirror_concern<AiConcerning>,
        jail::apply_jail_effects, witness::mark_people, witness::silence_dead, witness::file_violence,
        witness::assess_offences<MwGround>, witness::mirror_space, witness::mirror_exits, witness::silence_downed,
        witness::tell_bounty, witness::log_reports,
    ]
}

fn update() -> Known {
    known![sync_view, jail::begin_jail, say_owned, lock_view::offer, lock_view::collect, lock_view::open, lock_view::leave_when_hurt]
}

/// The framework's host, one or more systems of each of its stages.
fn host() -> Known {
    use sf_crime_bevy as host;
    known![
        host::adopt_held_law, host::say_reactions, host::walk_reports, host::file_assessed, host::advance_reports, host::advance_arrests,
        host::decay_bounties, host::update_concerns, host::advance_jail, host::mirror_lock_tags, host::mirror_key_tags,
    ]
}

fn runs(app: &App, label: impl ScheduleLabel, known: &Known) -> BTreeMap<&'static str, Tick> {
    let schedule = app.get_schedule(label).expect("a schedule");
    let systems: BTreeMap<_, _> = schedule.systems().expect("built").map(|(_, s)| (s.system_type(), s.get_last_run())).collect();
    known.iter().map(|(name, id)| (*name, *systems.get(id).unwrap_or_else(|| panic!("{name} is in the schedule")))).collect()
}

/// The systems of the fixed step, of `Update` and of the framework's host that ran in `frames` frames of one tick each.
fn ran(app: &mut App, frames: usize) -> [Vec<&'static str>; 3] {
    let now = |app: &App| [runs(app, FixedUpdate, &fixed()), runs(app, Update, &update()), runs(app, FixedUpdate, &host())];
    let before = now(app);
    (0..frames).for_each(|_| app.update());
    let after = now(app);
    [0, 1, 2].map(|i| after[i].iter().filter(|(n, t)| before[i][*n] != **t).map(|(n, _)| *n).collect())
}

fn exterior() -> sf_world::WorldspaceId {
    mw_world::ids::exterior()
}

fn person(app: &mut App, key: ActorKey, kind: &str, record: &str) -> Entity {
    let at = WorldPos::ORIGIN.offset(glam::Vec3::NEG_Z * 4.0);
    let mover = Mover::new(at, 0.0, MoverParams::default(), WorldPos::ORIGIN);
    app.world_mut().resource_mut::<AiDirectives>().insert(DirectiveStack::new(key, GameTime::default()));
    let who = Character::record(kind, RecordId::new(record));
    app.world_mut().spawn((AiActor(key), AiObserver { eye_m: 1.6 }, mover, who, ActorSpace(exterior()))).id()
}

/// A quiet town after a second: the player with its sheet, four bakers, a guard and a rat.
fn town() -> (App, Entity) {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    for (i, skill_id) in SKILLS.into_iter().enumerate() {
        let mut skill = Skill { skill_id, ..Skill::default() };
        (skill.data.governing_attribute, skill.data.specialization) = (0, 0);
        db.define(src, RecordId::new(&format!("skill{i}")), skill).unwrap();
    }
    db.define(src, RecordId::new("baker"), Npc { id: "baker".into(), ..Npc::default() }).unwrap();
    db.define(src, RecordId::new("watch"), Npc { id: "watch".into(), class: "Guard".into(), ..Npc::default() }).unwrap();
    let mut pick = tes3::esp::Lockpick { id: PICK.into(), ..Default::default() };
    (pick.data.quality, pick.data.uses) = (1.0, 25);
    db.define(src, RecordId::new(PICK), pick).unwrap();
    let db = Arc::new(db);
    let mut ui = RecordDb::new();
    sf_ui::register_kinds(&mut ui).unwrap();
    let mut app = App::new();
    app.insert_resource(Scripts::new(ScriptRuntime::default()))
        .add_plugins((TimePlugin, TunablesPlugin, ScriptsPlugin, InteractionPlugin))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(TimeUpdateStrategy::FixedTimesteps(1))
        .insert_resource(ActiveWorldspace(Some(exterior())))
        .insert_resource(UiRegistryRes(sf_ui::UiRegistry::build(&ui).0))
        .insert_resource(sf_nav_bevy::NavWorldGraph(sf_nav::WorldGraph::build(&[], |_| None, |_| sf_nav::LinkFlags::empty())))
        .insert_resource(Rpg::new(db.clone()).unwrap())
        .init_resource::<ScreenStackRes>()
        .init_resource::<MwGround>()
        .init_resource::<AiDirectives>()
        .add_plugins((AiSightPlugin::<MwGround>::default(), AiConcernPlugin::<MwGround>::default()));
    mw_rpg_bevy::stats::add(&mut app, Some(db.clone()));
    add(&mut app, Some(db));
    let target = PerceptTarget::Player(HOST_KEY);
    let body = ActionBody::new(Locomotion::new(WorldPos::ORIGIN, 0.0), MoverParams::default(), WorldPos::ORIGIN);
    let mover = Mover::new(WorldPos::ORIGIN, 0.0, MoverParams::default(), WorldPos::ORIGIN);
    let sight = mw_walkers_bevy::sight::sight_points(1.75);
    let me = app.world_mut().spawn((PlayerBody, Perceivable { target, chest_m: 1.2, head_m: 1.6 }, sight, mover, body)).id();
    for i in 0..4 {
        person(&mut app, ActorKey(BAKER.0 + i), "npc", "baker");
    }
    person(&mut app, GUARD, "npc", "watch");
    person(&mut app, RAT, "creature", "rat");
    let law = ObjectLaw { ownership: Ownership { owner: Owner::Actor(BAKER), lifted_by: None }, ..ObjectLaw::default() };
    app.world_mut().resource_mut::<ObjectLaws>().insert_base(SHELF, law);
    (0..60).for_each(|_| app.update());
    assert_eq!(app.world_mut().query::<&LawEnforcer>().iter(app.world()).count(), 1, "one guard");
    (app, me)
}

fn who(app: &mut App, key: ActorKey) -> Entity {
    app.world_mut().query::<(Entity, &AiActor)>().iter(app.world()).find(|(_, a)| a.0 == key).expect("somebody").0
}

fn rest(app: &mut App) {
    (0..100).for_each(|_| app.update());
}

/// The offences filed in the last ticks.
fn filed(app: &App) -> Vec<String> {
    let m = app.world().resource::<Messages<OffenceAttempted>>();
    m.iter_current_update_messages().chain(m.get_cursor().read(m)).map(|o| o.0.kind.as_str().to_owned()).collect::<BTreeSet<_>>().into_iter().collect()
}

fn set(app: &mut App, name: &'static str, value: &'static str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
}

fn hit(app: &mut App, victim: Entity, by: Entity) {
    app.world_mut().write_message(AiDamaged { victim, by: Some(by), at: WorldPos::ORIGIN, harm: 0.1 });
    app.update();
}

fn current(app: &App) -> JurisdictionId {
    app.world().resource::<CrimeView>().current[&PlayerId::HOST].clone()
}

fn bounty_here(app: &App) -> i32 {
    app.world().resource::<CrimeView>().bounties.get(&(PlayerId::HOST, current(app))).copied().unwrap_or(0)
}

fn counter_set(app: &mut App, value: f32) {
    let stat = app.world().resource::<mw_rpg_bevy::stats::MwStats>().table.idx.bounty;
    app.world_mut().write_message(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Script, vec![StatOp::CounterSet { stat, value }]));
}

/// Standing and walking about (3 m of one cell). Before `crate::rest`: all but two in the fixed step, 7 of 7 in `Update`.
#[test]
fn a_hundred_quiet_frames_run_only_the_view() {
    let (mut app, me) = town();
    for walks in [false, true] {
        let mut seen = [(); 3].map(|()| BTreeSet::new());
        for i in 0..100_u8 {
            if walks {
                let mut body = app.world_mut().get_mut::<ActionBody>(me).expect("a body");
                body.loco.position = WorldPos::ORIGIN.offset(glam::Vec3::X * (1.0 + f32::from(i) * 0.03));
            }
            for (all, now) in seen.iter_mut().zip(ran(&mut app, 1)) {
                all.extend(now);
            }
        }
        let [f, u, host] = seen;
        println!("walks {walks}: FixedUpdate {} of {} ran: {f:?}", f.len(), fixed().len());
        println!("walks {walks}: Update {} of {} ran: {u:?}", u.len(), update().len());
        println!("walks {walks}: sf_crime_bevy, FixedUpdate: {host:?}");
        assert_eq!(f.into_iter().collect::<Vec<_>>(), ["sync_view"]);
        assert!(u.is_empty() && host.is_empty());
    }
}

#[test]
fn a_take_after_a_rest_is_filed_and_judged_on_its_tick() {
    let (mut app, _) = town();
    rest(&mut app);
    let item = RecordId::new("bread");
    app.world_mut().write_message(ItemsTaken { player: PlayerId::HOST, from: TakenSource::Placement(SHELF), item: item.clone(), count: 1 });
    app.update();
    assert_eq!(filed(&app), [MwOffence::Theft.id()]);
    assert_eq!(app.world().resource::<Messages<OffenceAssessed>>().len(), 1, "somebody judged it on that tick");
    // The player holds none of it: the ledger is put right on the next tick.
    app.update();
    app.update();
    assert_eq!(app.world().resource::<StolenVetNow>().0.ledgers.get(PlayerId::HOST).map_or(0, |l| l.stolen_count(&item)), 0);
}

/// A crate broken after a rest: vandalism on its tick, what spills is its owner's, and what was sold leaves the ledger.
#[test]
fn a_break_and_a_sale_after_a_rest_are_heard_on_their_tick() {
    let (mut app, _) = town();
    rest(&mut app);
    let culprit = UserKey::Player(HOST_KEY);
    let piece = PlacementId(77);
    app.world_mut().write_message(Broke { placement: SHELF, culprit, lost: Vec::new() });
    app.world_mut().write_message(CameOut { from: SHELF, piece });
    app.update();
    assert_eq!(filed(&app), [MwOffence::Vandalism.id()]);
    let owner = app.world().resource::<ObjectLaws>().get(piece).map(|l| l.ownership.owner.clone());
    assert_eq!(owner, Some(Owner::Actor(BAKER)));

    rest(&mut app);
    let item = RecordId::new("bread");
    app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(item.clone(), 1, sf_rpg::Attrs::new()).unwrap();
    app.world_mut().write_message(ItemsTaken { player: PlayerId::HOST, from: TakenSource::Placement(SHELF), item: item.clone(), count: 1 });
    app.update();
    let stolen = |app: &App| app.world().resource::<StolenLedgers>().get(PlayerId::HOST).map_or(0, |l| l.stolen_count(&item));
    assert_eq!(stolen(&app), 1);
    app.world_mut().write_message(GoodsSold { player: PlayerId::HOST, item: item.clone(), count: 1, held: 1 });
    app.update();
    assert_eq!(stolen(&app), 0);
}

#[test]
fn a_blow_and_a_death_after_a_rest_are_filed_on_their_tick() {
    let (mut app, me) = town();
    let (old, new) = (who(&mut app, ActorKey(BAKER.0 + 1)), who(&mut app, BAKER));
    // An old corpse nobody was charged for.
    app.world_mut().entity_mut(old).insert(Dead);
    app.update();
    assert!(app.world().get::<sf_ai_bevy::AiCannotReport>(old).is_some(), "the dead are silent on the tick");
    rest(&mut app);
    hit(&mut app, old, me);
    assert_eq!(filed(&app), [MwOffence::Assault.id()], "no murder of somebody long dead");
    rest(&mut app);
    hit(&mut app, new, me);
    assert_eq!(filed(&app), [MwOffence::Assault.id()]);
    (0..20).for_each(|_| app.update());
    app.world_mut().entity_mut(new).insert(Dead);
    app.update();
    assert_eq!(filed(&app), [MwOffence::Murder.id()]);
}

#[test]
fn a_death_while_the_witnesses_are_off_is_no_murder_later() {
    let (mut app, me) = town();
    let who = who(&mut app, BAKER);
    set(&mut app, "crime.witness.enabled", "false");
    rest(&mut app);
    app.world_mut().entity_mut(who).insert(Dead);
    rest(&mut app);
    let late = person(&mut app, ActorKey(40), "npc", "baker");
    app.update();
    assert!(app.world().get::<MwPerson>(late).is_none());
    set(&mut app, "crime.witness.enabled", "true");
    (0..3).for_each(|_| app.update());
    assert!(app.world().get::<MwPerson>(late).is_some(), "seen once the switch is on");
    hit(&mut app, who, me);
    assert_eq!(filed(&app), [MwOffence::Assault.id()]);
}

#[test]
fn a_new_person_is_known_on_the_tick_it_appears() {
    let (mut app, _) = town();
    rest(&mut app);
    let (guard, rat) = (person(&mut app, ActorKey(41), "npc", "watch"), person(&mut app, ActorKey(42), "creature", "rat"));
    app.update();
    assert!(app.world().get::<LawEnforcer>(guard).is_some() && app.world().get::<MwPerson>(guard).is_some_and(|p| p.guard));
    assert!(app.world().get::<MwPerson>(rat).is_none());
    // Another record on a body that was no person.
    rest(&mut app);
    app.world_mut().entity_mut(rat).insert(Character::record("npc", RecordId::new("watch")));
    app.update();
    assert!(app.world().get::<LawEnforcer>(rat).is_some());
}

#[test]
fn a_bounty_after_a_rest_reaches_the_sheet_and_the_view_as_before() {
    let (mut app, _) = town();
    rest(&mut app);
    // A script's single value is folded into the counter of the place on the tick it lands.
    counter_set(&mut app, 70.0);
    app.update();
    assert_eq!(bounty_here(&app), 70);
    rest(&mut app);
    let e = CrimeEffect::SetBounty { player: PlayerId::HOST, jurisdiction: current(&app), value: 90 };
    app.world_mut().write_message(LawEffect(e));
    app.update();
    app.update();
    assert_eq!((bounty_here(&app), stat(&mut app, "bounty")), (90, 90));
    rest(&mut app);
    counter_set(&mut app, 0.0);
    app.update();
    assert_eq!(bounty_here(&app), 0);
    // Dead, the player is nowhere and owes nobody.
    let mut q = app.world_mut().query_filtered::<Entity, With<PlayerCharacter>>();
    let me = q.single(app.world()).unwrap();
    app.world_mut().despawn(me);
    app.update();
    assert!(app.world().resource::<CrimeView>().current.is_empty());
}

#[test]
fn a_second_sentence_begins_after_the_first_was_served() {
    let (mut app, _) = town();
    set(&mut app, "crime.jail.scene_s", "3");
    for _ in 0..2 {
        rest(&mut app);
        let place = app.world().resource::<CrimeView>().players[0].place.clone();
        let s = Sentence { player: PlayerId::HOST, jurisdiction: current(&app), days: 2, release_place: place, clock: JailClock::PassTime, served: false };
        app.world_mut().write_message(LawEffect(CrimeEffect::SentenceStarted(s)));
        app.update();
        app.world_mut().write_message(JailDue { player: PlayerId::HOST, speaker: None });
        app.update();
        app.update();
        let serving = app.world().resource::<CrimeSentences>().get(PlayerId::HOST).expect("a sentence");
        assert!(serving.scene_left.is_some(), "it began");
        (0..190).for_each(|_| app.update());
        assert!(!app.world().resource::<CrimeSentences>().in_jail(PlayerId::HOST), "served");
    }
}

/// A two-day sentence, begun as after the guard's window closed.
fn jail(app: &mut App) {
    let place = app.world().resource::<CrimeView>().players[0].place.clone();
    let s = Sentence { player: PlayerId::HOST, jurisdiction: current(app), days: 2, release_place: place, clock: JailClock::PassTime, served: false };
    app.world_mut().write_message(LawEffect(CrimeEffect::SentenceStarted(s)));
    app.update();
    app.world_mut().write_message(JailDue { player: PlayerId::HOST, speaker: None });
    (0..3).for_each(|_| app.update());
    assert_eq!(stay(app), Stay::InTheCell, "it began");
}

#[derive(Debug, PartialEq)]
enum Stay {
    Free,
    /// Held, for the guard's window to close.
    Waits,
    InTheCell,
}

fn stay(app: &App) -> Stay {
    app.world().resource::<CrimeSentences>().get(PlayerId::HOST).map_or(Stay::Free, |s| if s.scene_left.is_some() { Stay::InTheCell } else { Stay::Waits })
}

/// What `GetPCInJail` was last told.
#[derive(Resource, Default)]
struct Told(Option<bool>);

fn told(app: &mut App) {
    app.init_resource::<Told>().add_systems(bevy_app::Last, |mut told: ResMut<Told>, mut status: MessageReader<JailStatus>| {
        if let Some(s) = status.read().last() {
            told.0 = Some(s.in_jail);
        }
    });
}

/// A quick save in the cell and a quick load of it in the same scene, twice: the sentence goes on and ends.
#[test]
fn a_save_from_jail_loaded_in_jail_is_served() {
    let (mut app, _) = town();
    set(&mut app, "crime.jail.scene_s", "3");
    told(&mut app);
    jail(&mut app);
    for _ in 0..2 {
        let save = sf_crime_bevy::crime_save(app.world()).expect("the sentence is saved");
        sf_crime_bevy::crime_load(app.world_mut(), save);
        (0..3).for_each(|_| app.update());
        assert_eq!(stay(&app), Stay::InTheCell, "it began again");
        assert_eq!(app.world().resource::<Told>().0, Some(true));
    }
    (0..190).for_each(|_| app.update());
    assert_eq!(stay(&app), Stay::Free, "served");
    (0..2).for_each(|_| app.update());
    assert_eq!(app.world().resource::<Told>().0, Some(false));
    // The next arrest is not swallowed either.
    jail(&mut app);
}

#[test]
fn a_save_from_before_the_arrest_loaded_in_jail_ends_the_stay() {
    let (mut app, _) = town();
    told(&mut app);
    jail(&mut app);
    app.world_mut().resource_mut::<Told>().0 = Some(true);
    sf_crime_bevy::crime_load(app.world_mut(), sf_crime::CrimeSave::default());
    (0..3).for_each(|_| app.update());
    assert_eq!(stay(&app), Stay::Free);
    assert_eq!(app.world().resource::<Told>().0, Some(false), "`GetPCInJail` reads 0 again");
    jail(&mut app);
}

/// A script jails the player outside a talk, with more than one frame to a tick: the second step comes first.
#[test]
fn a_jail_due_before_the_tick_that_settles_it_begins() {
    let (mut app, _) = town();
    rest(&mut app);
    app.insert_resource(TimeUpdateStrategy::FixedTimesteps(0));
    app.update();
    let call = MwCrimeScriptCall { player: PlayerId::HOST, speaker: None, script: MwCrimeScript::GoToJail, tick: DialogueTick(0) };
    app.world_mut().write_message(call);
    app.update();
    app.world_mut().write_message(JailDue { player: PlayerId::HOST, speaker: None });
    (0..3).for_each(|_| app.update());
    assert_eq!(stay(&app), Stay::Free, "nothing settled it yet");
    app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
    (0..4).for_each(|_| app.update());
    assert_eq!(stay(&app), Stay::InTheCell, "it began");
}

/// A jail whose sentence never comes is given up, and does not open the next one's cell before its time.
#[test]
fn a_jail_due_without_a_sentence_is_over_at_once() {
    let (mut app, _) = town();
    rest(&mut app);
    told(&mut app);
    app.world_mut().write_message(JailDue { player: PlayerId::HOST, speaker: None });
    (0..5).for_each(|_| app.update());
    assert_eq!(app.world().resource::<Told>().0, Some(false));
    let place = app.world().resource::<CrimeView>().players[0].place.clone();
    let s = Sentence { player: PlayerId::HOST, jurisdiction: current(&app), days: 2, release_place: place, clock: JailClock::PassTime, served: false };
    app.world_mut().write_message(LawEffect(CrimeEffect::SentenceStarted(s)));
    (0..5).for_each(|_| app.update());
    assert_eq!(stay(&app), Stay::Waits, "it waits for the guard's window");
}

#[test]
fn the_walk_of_a_report_finds_everybodys_place_when_it_is_turned_on() {
    let (mut app, _) = town();
    rest(&mut app);
    let baker = who(&mut app, BAKER);
    let hall = mw_world::ids::interior("a hall");
    app.world_mut().entity_mut(baker).insert(ActorSpace(hall.clone()));
    rest(&mut app);
    set(&mut app, "crime.report.walk", "true");
    app.update();
    if !app.world().resource::<sf_crime_bevy::CrimeWalkSettings>().walk {
        app.update();
    }
    assert_eq!(app.world().get::<CrimeSpace>(baker), Some(&CrimeSpace(hall)));
}

/// The lock screen opens in the frame its session began, twice, and closes in the frame the session ended: left by hand,
/// then by a wound.
#[test]
fn a_lock_screen_opens_and_closes_on_its_frame_after_a_rest() {
    use sf_crime_bevy::ChallengeSessions;
    use sf_ui_screens::SweetSpotEvent;

    let (mut app, _) = town();
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../superfargoth/base/framework/records/challenges.ron");
    let mut kinds = RecordDb::new();
    sf_crime::challenge::register_kinds(&mut kinds).unwrap();
    let source = kinds.add_source("framework", &[]);
    let read = sf_records::apply_record_file(&mut kinds, source, &std::fs::read_to_string(file).unwrap(), sf_records::RecordFormat::Ron).unwrap();
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    app.insert_resource(locks::challenge_kinds(&kinds));
    let lock = sf_crime::LockState { level: 1, locked: true, key: None, hp: 1, broken: false, impossible: false };
    app.world_mut().resource_mut::<ObjectLaws>().insert_base(CHEST, ObjectLaw { lock: Some(lock), ..ObjectLaw::default() });
    let db = app.world().resource::<MwCrimeRecords>().0.clone();
    let loadout = &mut app.world_mut().resource_mut::<Rpg>().state.pc.loadout;
    let stack = loadout.add(RecordId::new(PICK), 1, sf_rpg::Attrs::new()).unwrap();
    mw_rpg::MwEquipRules::from_records(&db).equip(loadout, stack).expect("in the right hand");
    set(&mut app, "lock.by_hand", "true");
    let shown = |app: &App| {
        let session = app.world().resource::<ChallengeSessions>().of(PlayerId::HOST).is_some();
        (session, app.world().resource::<ScreenStackRes>().0.is_open(lock_view::LOCKPICK))
    };
    for wound in [false, true] {
        rest(&mut app);
        let verb = Some(TagId::of(mw_interaction::data::VERB_PICK));
        let activation = sf_script_bevy::Activated { target: sf_script_bevy::sf_script::Handle(CHEST.0), actor: PLAYER, verb: verb.map(|v| v.0) };
        app.world_mut().write_message(sf_interaction_bevy::UseApproved { activation, verb, slot: None });
        let opened: Vec<_> = (0..3).map(|_| (app.update(), shown(&app)).1).collect();
        assert_eq!(opened, [(false, false), (true, true), (true, true)]);
        if wound {
            let stat = app.world().resource::<mw_rpg_bevy::stats::MwStats>().table.idx.health;
            let op = StatOp::PoolAdjust { pool: stat, delta: -1.0, below_zero: true, above_max: false };
            app.world_mut().write_message(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Script, vec![op]));
        } else {
            app.world_mut().write_message(SweetSpotEvent::Leave { screen: Entity::PLACEHOLDER });
        }
        let closed: Vec<_> = (0..3).map(|_| (app.update(), shown(&app)).1).collect();
        assert_eq!(closed, [(true, true), (false, false), (false, false)], "wound {wound}");
    }
}
