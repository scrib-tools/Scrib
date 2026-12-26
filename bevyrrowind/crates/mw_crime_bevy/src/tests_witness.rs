//! Crimes in front of people, headless: the game's wiring over an open field ([`Open`]: no ray is ever blocked), people
//! marked by hand (no install). The player stands at the origin; a guard 4 m off looks at it.

use mw_walkers_bevy::physics::Dead;
use mw_walkers_bevy::walkers::ActorSpace;
use sf_ai::{DirectiveKind, DirectiveStack, GameTime, HostileReason, PerceptTarget};
use sf_ai_bevy::{
    AiActor, AiCombatConfig, AiConcernPlugin, AiConcerning, AiDamaged, AiDirectives, AiHostilities, AiObserver, AiPerceptClock, AiSightPlugin,
    Perceivable,
};
use sf_controller::{GroundHit, GroundProbe, MoverParams, ProbeQuery, SurfaceId};
use sf_controller_bevy::Mover;
use sf_crime::{CrimeEffect, JurisdictionId};
use sf_ids::PlayerKey;
use sf_crime_bevy::{ArrestRequest, CrimeArrests, CrimePursuits, LawEffect, LawEnforcer, OffenceCommitted};
use sf_tunables_bevy::{SetBy, SetTunable};

use super::*;
use crate::witness::{MwPerson, assess_offences, mark_people};

const GUARD: ActorKey = ActorKey(10);
const CITIZEN: ActorKey = ActorKey(20);

#[derive(Resource, Default)]
struct Open;

impl GroundProbe for Open {
    fn probe(&self, _: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        out.fill(None);
    }
}

/// A railing's post at the player's back, between it and the guard: a ray that ends within 5 cm of the middle of the
/// body is blocked.
#[derive(Resource, Default)]
struct Post;

impl GroundProbe for Post {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        for (q, o) in queries.iter().zip(out) {
            let end = q.origin.offset(q.dir * q.max);
            let blocked = WorldPos::ORIGIN.delta_f32(end).x.abs() < 0.05;
            *o = blocked.then(|| GroundHit::new(end, -q.dir, q.max, SurfaceId::DEFAULT));
        }
    }
}

/// What came out: offences filed, crimes that reached the law, confrontations.
#[derive(Resource, Default)]
struct Seen {
    filed: Vec<String>,
    committed: Vec<(String, i32)>,
    confronts: Vec<ActorKey>,
    bounty: Option<(PlayerId, JurisdictionId, i32)>,
}

fn gather(
    mut seen: ResMut<Seen>,
    mut filed: MessageReader<OffenceAttempted>,
    mut committed: MessageReader<OffenceCommitted>,
    mut requests: MessageReader<ArrestRequest>,
    mut effects: MessageReader<LawEffect>,
) {
    seen.filed.extend(filed.read().map(|o| o.0.kind.as_str().to_owned()));
    seen.committed.extend(committed.read().map(|c| (c.cause.kind.as_str().to_owned(), c.bounty_added)));
    seen.confronts.extend(requests.read().filter_map(|r| if let ArrestRequest::Confront { guard, .. } = r { Some(*guard) } else { None }));
    for LawEffect(e) in effects.read() {
        if let CrimeEffect::SetBounty { player, jurisdiction, value } = e {
            seen.bounty = Some((*player, jurisdiction.clone(), *value));
        }
    }
}

/// The game's bounty stat, without a stat table here.
fn bounty_stat(seen: Res<Seen>, mut view: ResMut<CrimeView>) {
    if let Some((p, j, v)) = seen.bounty.clone() {
        view.bounties.insert((p, j), v);
    }
}

fn law() -> JurisdictionId {
    mw_crime::jurisdiction_id(mw_crime::DEFAULT_JURISDICTION)
}

fn person(app: &mut App, key: ActorKey, z: f32, guard: bool) -> Entity {
    let at = WorldPos::ORIGIN.offset(glam::Vec3::new(0.0, 0.0, z));
    let mover = Mover::new(at, 0.0, MoverParams::default(), WorldPos::ORIGIN);
    let alarm = if guard { 100 } else { 0 };
    let e = app.world_mut().spawn((AiActor(key), AiObserver { eye_m: 1.6 }, mover, MwPerson { alarm, guard })).id();
    if guard {
        app.world_mut().entity_mut(e).insert(LawEnforcer(law()));
    }
    app.world_mut().resource_mut::<AiDirectives>().insert(DirectiveStack::new(key, GameTime::default()));
    e
}

/// The game's crime wiring, the player's body and the AI's sight and combat.
fn field() -> (App, Entity) {
    field_with::<Open>(Arc::default())
}

/// [`field`] with `G` in the way of sight, over the content `db`.
fn field_with<G: GroundProbe + Resource + Default>(db: Arc<RecordDb>) -> (App, Entity) {
    let mut app = tests::app(db);
    app.insert_resource(ActiveWorldspace(Some(mw_world::ids::exterior())))
        .init_resource::<G>()
        .init_resource::<Seen>()
        .init_resource::<AiDirectives>()
        .add_plugins((AiSightPlugin::<G>::default(), AiConcernPlugin::<G>::default()))
        .add_systems(FixedUpdate, assess_offences::<G>.in_set(CrimeHostSystems::Assess).run_if(sf_crime_bevy::witnesses_on))
        .add_systems(FixedUpdate, bounty_stat.after(bounty::sync_bounties).before(CrimeHostSystems::Reports))
        .add_systems(FixedUpdate, gather.after(CrimeHostSystems::Tags));
    let mover = Mover::new(WorldPos::ORIGIN, 0.0, MoverParams::default(), WorldPos::ORIGIN);
    let target = PerceptTarget::Player(PlayerKey(1));
    let me = app.world_mut().spawn((PlayerBody, Perceivable { target, chest_m: 1.2, head_m: 1.6 }, mw_walkers_bevy::sight::sight_points(1.75), mover)).id();
    (app, me)
}

fn run(app: &mut App, n: usize) {
    for _ in 0..n {
        app.world_mut().run_schedule(FixedUpdate);
    }
}

fn steal(app: &mut App) {
    steal_worth(app, 150);
}

fn steal_worth(app: &mut App, value: i32) {
    let attempt = sf_crime::OffenceAttempt {
        offender: PlayerId::HOST,
        kind: RecordId::new(MwOffence::Theft.id()),
        victim: None,
        subject: None,
        item: None,
        arg: value,
        faction: None,
        victim_aware: false,
        place: PlaceView { worldspace: Some(mw_world::ids::exterior()), pos: WorldPos::ORIGIN },
        tick: 0,
    };
    app.world_mut().write_message(OffenceAttempted(attempt));
}

fn hit(app: &mut App, victim: Entity, by: Entity) {
    app.world_mut().write_message(AiDamaged { victim, by: Some(by), at: WorldPos::ORIGIN, harm: 0.1 });
    run(app, 2);
}

#[test]
fn a_theft_a_guard_sees_raises_the_bounty_and_an_unseen_one_does_not() {
    let (mut app, _) = field();
    run(&mut app, 2);
    steal(&mut app);
    run(&mut app, 3);
    assert!(app.world().resource::<Seen>().committed.is_empty(), "nobody was there");
    person(&mut app, GUARD, -4.0, true);
    run(&mut app, 2);
    steal(&mut app);
    run(&mut app, 4);
    let Seen { committed, .. } = app.world().resource::<Seen>();
    assert_eq!(committed.len(), 1);
    assert!(committed[0].0 == MwOffence::Theft.id() && committed[0].1 > 0, "{committed:?}");
}

/// A fighter's body replaces its walker's (`mw_player_bevy::npc_fighters`).
fn into_a_fighter(app: &mut App, who: Entity) {
    let mover = app.world_mut().entity_mut(who).take::<Mover>().expect("a walker");
    app.world_mut().entity_mut(who).insert(ActionBody::new(mover.loco, mover.params, mover.frame_origin));
}

#[test]
fn a_guard_in_a_fight_still_sees_a_theft() {
    let (mut app, _) = field();
    let guard = person(&mut app, GUARD, -4.0, true);
    into_a_fighter(&mut app, guard);
    run(&mut app, 2);
    steal(&mut app);
    run(&mut app, 4);
    assert_eq!(app.world().resource::<Seen>().committed.len(), 1);
}

#[test]
fn a_guard_joins_the_one_who_already_fights_the_wanted_player() {
    let (mut app, _) = field();
    let me = PerceptTarget::Player(PlayerKey(1));
    let first = person(&mut app, GUARD, -4.0, true);
    into_a_fighter(&mut app, first);
    app.world_mut().resource_mut::<Seen>().bounty = Some((PlayerId::HOST, law(), 60));
    let (now, cfg) = (app.world().resource::<AiPerceptClock>().clock(), app.world().resource::<AiCombatConfig>().0);
    let _ = app.world_mut().resource_mut::<AiHostilities>().entry(GUARD).add(me, HostileReason::Rating, now, &cfg);
    person(&mut app, ActorKey(11), -5.0, true);
    run(&mut app, 200);
    assert!(app.world().resource::<AiHostilities>().hostile(ActorKey(11), me), "a brawl, no talk");
    assert!(app.world().resource::<Seen>().confronts.is_empty());
}

/// The whole way from a released break to the law: somebody's box broken in front of a guard is one vandalism worth the
/// nine jars of ten lost in it, nobody's box is none.
#[test]
fn breaking_somebodys_box_before_a_guard_is_one_vandalism_and_nobodys_is_none() {
    use sf_interaction_bevy::sf_interaction::{self, Tick, UserKey};
    use sf_world::{Placement, PlacementFlags, RecordRef};
    let id = RecordId::new;
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    let inventory = vec![(10, tes3::esp::FixedString("zorp jar".into()))];
    db.define(src, id("zorp box"), tes3::esp::Container { id: "zorp box".into(), inventory, ..Default::default() }).unwrap();
    let mut jar = tes3::esp::MiscItem { id: "zorp jar".into(), mesh: "m\\jar.nif".into(), ..Default::default() };
    jar.data.value = 5;
    db.define(src, id("zorp jar"), jar).unwrap();
    let db = Arc::new(db);

    let (mut app, _) = field_with::<Open>(db.clone());
    app.init_resource::<sf_world_bevy::WorldOverlay>()
        .insert_resource(mw_rpg_bevy::inventory::ItemRecords(db.clone()))
        .insert_resource(Rpg::new(db).unwrap());
    mw_rpg_bevy::breakable::add(&mut app, mw_rpg_bevy::breakable::SpillHost::default());
    person(&mut app, GUARD, -4.0, true);
    let place = || {
        let placement = Placement {
            id: PlacementId(0),
            base: RecordRef::new("CONT", "zorp box"),
            model: None,
            transform: sf_coords::WorldTransform::IDENTITY,
            class: mw_world::source::CONTAINER,
            flags: PlacementFlags::empty(),
        };
        let overlay = &app.world().resource::<sf_world_bevy::WorldOverlay>().0;
        overlay.write().unwrap().spawn(mw_world::ids::exterior(), placement)
    };
    let (theirs, in_a_fight, nobodys) = (place(), place(), place());
    let law = sf_crime::ObjectLaw { ownership: sf_crime::Ownership { owner: Owner::Actor(ActorKey(77)), lifted_by: None }, ..Default::default() };
    for owned in [theirs, in_a_fight] {
        app.world_mut().resource_mut::<ObjectLaws>().insert_base(owned, law.clone());
    }
    run(&mut app, 2);

    let smash = |app: &mut App, placement, culprit| {
        let b = sf_interaction::Destroyed {
            tick: Tick(3),
            placement,
            stage: 0,
            point: glam::Vec3::ZERO,
            dir: glam::Vec3::ZERO,
            seed: 7,
            culprit,
            overkill: 2.5,
            removes: true,
            kind: sf_interaction::DAMAGE_IMPACT,
        };
        app.world_mut().write_message(sf_interaction_bevy::Destroyed(b));
        run(app, 5);
    };
    let me = Some(UserKey::Player(PlayerKey(1)));
    smash(&mut app, nobodys, me);
    assert!(app.world().resource::<Seen>().filed.is_empty(), "nobody's box");
    smash(&mut app, theirs, me);
    let Seen { filed, committed, .. } = app.world().resource::<Seen>();
    assert_eq!(filed, &[MwOffence::Vandalism.id()]);
    // Nine of the ten jars were smashed with it: 9 x 5.
    assert_eq!(committed, &[(MwOffence::Vandalism.id().to_owned(), 45)]);
    // Broken while somebody fights them: no crime of its own.
    let cfg = app.world().resource::<AiCombatConfig>().0;
    let foe = PerceptTarget::Player(PlayerKey(1));
    let now = app.world().resource::<AiPerceptClock>().clock();
    let _ = app.world_mut().resource_mut::<AiHostilities>().entry(ActorKey(30)).add(foe, HostileReason::Rating, now, &cfg);
    smash(&mut app, in_a_fight, me);
    assert_eq!(app.world().resource::<Seen>().filed.len(), 1, "in a fight");
}

/// The whole way from the take to the words: somebody's goods taken in front of a townsperson, the assessment, the cue, and
/// the Voice line the dialogue rules find for it. Made-up records; the game's own barks host.
#[test]
fn a_seen_theft_cues_the_thief_line_under_the_id_the_dialogue_rules_know() {
    use bevy_transform::components::{GlobalTransform, Transform};
    use sf_character_bevy::{Character, CharacterPlacement};
    use sf_rpg::barks::{BarkCue, BarkLine};
    use tes3::esp::{Dialogue, DialogueInfo, DialogueType2, Npc};

    #[derive(Resource, Default)]
    struct Heard(Vec<BarkCue>, Vec<BarkLine>);
    const SHELF: PlacementId = PlacementId(5);
    let id = RecordId::new;
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    db.define(src, id("zorp baker"), Npc { id: "zorp baker".into(), ..Npc::default() }).unwrap();
    db.define(src, id("thief"), Dialogue { id: "thief".into(), dialogue_type: DialogueType2::Voice, ..Dialogue::default() }).unwrap();
    let mut line = DialogueInfo { id: "z1".into(), text: "My zorps!".into(), ..DialogueInfo::default() };
    (line.data.speaker_rank, line.data.player_rank) = (-1, -1);
    let line_id = mw_rpg::response_id("thief", "z1");
    db.define(src, line_id.clone(), line).unwrap();

    let (mut app, me) = field();
    let mut rpg = Rpg::new(Arc::new(db)).unwrap();
    assert!(rpg.add_actor(CITIZEN, &id("zorp baker"), ""));
    app.insert_resource(rpg).init_resource::<Heard>();
    mw_rpg_bevy::dialogue::barks::add(&mut app);
    app.add_systems(FixedUpdate, |mut cues: MessageReader<BarkCue>, mut lines: MessageReader<BarkLine>, mut heard: ResMut<Heard>| {
        heard.0.extend(cues.read().cloned());
        heard.1.extend(lines.read().cloned());
    });
    app.world_mut().entity_mut(me).insert(GlobalTransform::default());
    let baker = person(&mut app, CITIZEN, -4.0, false);
    let at = Transform::from_xyz(0.0, 0.0, -4.0);
    let placed = CharacterPlacement(PlacementId(CITIZEN.0));
    app.world_mut().entity_mut(baker).insert((Character::record("npc", id("zorp baker")), placed, at, GlobalTransform::from(at)));
    let law = sf_crime::ObjectLaw { ownership: sf_crime::Ownership { owner: Owner::Actor(ActorKey(77)), lifted_by: None }, ..Default::default() };
    app.world_mut().resource_mut::<ObjectLaws>().insert_base(SHELF, law);
    run(&mut app, 2);

    // Nobody's goods: not a word.
    let take = |from: u128| ItemsTaken { player: PlayerId::HOST, from: TakenSource::Placement(PlacementId(from)), item: id("zorp"), count: 1 };
    app.world_mut().write_message(take(6));
    run(&mut app, 5);
    assert!(app.world().resource::<Heard>().0.is_empty());

    app.world_mut().write_message(take(SHELF.0));
    // The queue may put a pick off by a tick on a busy machine.
    run(&mut app, 30);
    let Heard(cues, lines) = app.world().resource::<Heard>();
    assert_eq!(cues.iter().map(|c| (c.speaker, c.concept.as_str())).collect::<Vec<_>>(), [(CITIZEN, mw_crime::BARK_THIEF)]);
    assert_eq!(mw_rpg::voice_concept("thief"), id(mw_crime::BARK_THIEF));
    assert_eq!(mw_rpg::voice_concept("intruder"), id(mw_crime::BARK_INTRUDER));
    assert_eq!(lines.iter().map(|l| (l.speaker, l.line.response.clone())).collect::<Vec<_>>(), [(CITIZEN, line_id)]);
}

/// `AI37`: two townspeople with full Alarm see the player strike a third. By the record all would attack; the timid one runs, the
/// one that freezes stands, the bold one fights, and a guard comes whatever its temperament. With flight off the timid
/// one stands too (BG-491: she fought to the death for a stranger).
#[test]
fn a_timid_witness_with_full_alarm_flees_where_a_bold_one_fights() {
    assert_eq!(full_alarm_witnesses(true), ([true, false, false], [false, true, false]));
}

#[test]
fn with_flight_off_a_timid_witness_stands_and_only_the_bold_one_fights() {
    assert_eq!(full_alarm_witnesses(false), ([true, false, false], [false; 3]));
}

/// Which of a bold, a timid and a frozen witness is hostile, and which runs.
fn full_alarm_witnesses(flight: bool) -> ([bool; 3], [bool; 3]) {
    const BOLD: ActorKey = ActorKey(30);
    const TIMID: ActorKey = ActorKey(40);
    const FROZEN: ActorKey = ActorKey(50);
    struct Town([(ActorKey, sf_ai::TemperamentId); 3]);
    impl sf_ai::RelationOf for Town {
        fn relation(&self, _: ActorKey, _: &sf_ai::Concern) -> sf_ai::ConcernRelation {
            sf_ai::ConcernRelation::Stranger
        }

        fn temperament(&self, observer: ActorKey) -> Option<sf_ai::TemperamentId> {
            self.0.iter().find(|(k, _)| *k == observer).map(|(_, t)| *t)
        }
    }
    let (mut app, me) = field();
    // The temperament rules load in the startup schedules this harness does not run.
    if app.world().resource::<sf_ai_bevy::AiConcernRules>().0.temperaments().id("flee").is_none() {
        app.update();
    }
    let id = |app: &App, name: &str| app.world().resource::<sf_ai_bevy::AiConcernRules>().0.temperaments().id(name).expect("shipped");
    let town = Town([(BOLD, id(&app, "fight")), (TIMID, id(&app, "flee")), (FROZEN, id(&app, "freeze"))]);
    app.insert_resource(sf_ai_bevy::AiRelations(Box::new(town)));
    app.world_mut().resource_mut::<sf_ai_bevy::AiFlightConfig>().enabled = flight;
    let victim = person(&mut app, CITIZEN, -2.0, false);
    let people = [BOLD, TIMID, FROZEN].map(|key| {
        let e = person(&mut app, key, -4.0, false);
        let nature = mw_walkers_bevy::fight_sight::FightSetting { fight: 60, flee: 0, disposition: 50, npc: true, ignore_height: false };
        app.world_mut().entity_mut(e).insert((MwPerson { alarm: 100, guard: false }, nature));
        e
    });
    let guard = person(&mut app, GUARD, -5.0, true);
    run(&mut app, 60);
    hit(&mut app, victim, me);
    run(&mut app, 3);
    let w = app.world();
    let target = PerceptTarget::Player(PlayerKey(1));
    let hostile = [BOLD, TIMID, FROZEN].map(|k| w.resource::<AiHostilities>().hostile(k, target));
    let runs = people.map(|e| w.get::<sf_ai_bevy::AiFlight>(e).is_some_and(|f| f.flees(target)));
    assert!(w.get::<sf_ai_bevy::AiFlight>(guard).is_none());
    assert!(w.resource::<CrimePursuits>().chasing(GUARD).is_some(), "the guard comes");
    (hostile, runs)
}

#[test]
fn switched_off_nobody_reacts() {
    let (mut app, me) = field();
    let guard = person(&mut app, GUARD, -4.0, true);
    app.world_mut().write_message(SetTunable::new("crime.witness.enabled", "false", SetBy::Console));
    app.update();
    steal(&mut app);
    hit(&mut app, guard, me);
    let seen = app.world().resource::<Seen>();
    assert!(seen.committed.is_empty() && seen.filed == [MwOffence::Theft.id()], "{:?}", seen.filed);
}

#[test]
fn a_fight_is_one_assault_its_death_a_murder_and_self_defence_neither() {
    let (mut app, me) = field();
    let citizen = person(&mut app, CITIZEN, -3.0, false);
    run(&mut app, 2);
    for _ in 0..3 {
        hit(&mut app, citizen, me);
    }
    assert_eq!(app.world().resource::<Seen>().filed, [MwOffence::Assault.id()], "one per fight, not per blow");
    app.world_mut().entity_mut(citizen).insert(Dead);
    run(&mut app, 2);
    assert_eq!(app.world().resource::<Seen>().filed, [MwOffence::Assault.id(), MwOffence::Murder.id()]);

    let bandit = person(&mut app, ActorKey(30), -3.0, false);
    let (now, cfg) = (app.world().resource::<AiPerceptClock>().clock(), app.world().resource::<AiCombatConfig>().0);
    let target = PerceptTarget::Player(PlayerKey(1));
    let _ = app.world_mut().resource_mut::<AiHostilities>().entry(ActorKey(30)).add(target, HostileReason::Rating, now, &cfg);
    hit(&mut app, bandit, me);
    app.world_mut().entity_mut(bandit).insert(Dead);
    run(&mut app, 2);
    assert_eq!(app.world().resource::<Seen>().filed.len(), 2, "it attacked first");
}

/// `BG-382`: two players in one fight. Each answers for their own assault, the death is the murder of whoever struck last.
#[test]
fn each_player_answers_for_their_own_blows() {
    #[derive(Resource, Default)]
    struct Who(Vec<(PlayerId, String)>);
    const GUEST: PlayerKey = PlayerKey(2);
    let guest_id = PlayerId::new(1).unwrap();
    let (mut app, me) = field();
    app.init_resource::<Who>()
        .add_systems(FixedUpdate, (move |mut view: ResMut<CrimeView>| {
            let host = view.players[0].clone();
            view.players.push(CrimePlayer { id: guest_id, key: GUEST, ..host });
        }).after(sync_view).before(witness::file_violence))
        .add_systems(FixedUpdate, (|mut filed: MessageReader<OffenceAttempted>, mut who: ResMut<Who>| {
            who.0.extend(filed.read().map(|o| (o.0.offender, o.0.kind.as_str().to_owned())));
        }).after(witness::file_violence));
    let seen = Perceivable { target: PerceptTarget::Player(GUEST), chest_m: 1.2, head_m: 1.6 };
    let guest = app.world_mut().spawn((PlayerBody, seen)).id();
    let citizen = person(&mut app, CITIZEN, -3.0, false);
    run(&mut app, 2);
    for by in [guest, me, guest] {
        hit(&mut app, citizen, by);
    }
    let assault = MwOffence::Assault.id().to_owned();
    assert_eq!(app.world().resource::<Who>().0, [(guest_id, assault.clone()), (PlayerId::HOST, assault)]);
    app.world_mut().entity_mut(citizen).insert(Dead);
    run(&mut app, 2);
    assert_eq!(app.world().resource::<Who>().0[2..], [(guest_id, MwOffence::Murder.id().to_owned())], "the host did not strike last");
}

#[test]
fn a_guard_who_saw_it_walks_up_and_confronts_in_reach_and_fights_when_resisted() {
    let (mut app, me) = field();
    let guard = person(&mut app, GUARD, -4.0, true);
    run(&mut app, 2);
    steal(&mut app);
    run(&mut app, 120);
    assert!(app.world().get::<AiConcerning>(me).is_some(), "a wanted player concerns everyone");
    assert_eq!(app.world().resource::<CrimePursuits>().chasing(GUARD), Some(PlayerId::HOST));
    let stack = app.world().resource::<AiDirectives>().get(GUARD).expect("a stack");
    assert!(matches!(stack.serving().map(|d| &d.spec.kind), Some(DirectiveKind::Investigate(_))), "walks to the player");
    assert!(app.world().resource::<Seen>().confronts.is_empty(), "4 m is out of reach");

    let near = WorldPos::ORIGIN.offset(glam::Vec3::new(0.0, 0.0, -1.5));
    app.world_mut().get_mut::<Mover>(guard).expect("its mover").loco.position = near;
    run(&mut app, 3);
    assert_eq!(app.world().resource::<Seen>().confronts, [GUARD], "once");
    assert!(app.world().resource::<AiDirectives>().get(GUARD).expect("a stack").is_empty(), "the walk ended");

    app.world_mut().write_message(ArrestRequest::Choose { player: PlayerId::HOST, option: RecordId::new(mw_crime::ARREST_RESIST) });
    run(&mut app, 3);
    assert!(app.world().resource::<AiHostilities>().hostile(GUARD, PerceptTarget::Player(PlayerKey(1))), "resisted: it fights");
}

/// Walks a guard, who starts 8 m off, up to a player with a bounty; seconds until the chase starts and whether it
/// confronted the player. The guard is put in reach once it chases.
fn a_guard_finds_the_wanted_player<G: GroundProbe + Resource + Default>(set: Option<(&'static str, &'static str)>, light: Option<f32>) -> Option<f32> {
    let (mut app, _) = field_with::<G>(Arc::default());
    if let Some((name, value)) = set {
        app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    }
    if let Some(sky) = light {
        app.insert_resource(sf_ai_bevy::AiLightInputs { sky, interior: true, sources: Vec::new() });
    }
    app.update();
    app.world_mut().resource_mut::<Seen>().bounty = Some((PlayerId::HOST, law(), 60));
    let guard = person(&mut app, GUARD, -8.0, true);
    let ticks = (1..1200u16).find(|_| {
        run(&mut app, 1);
        app.world().resource::<CrimePursuits>().chasing(GUARD).is_some()
    })?;
    assert!(app.world().resource::<Seen>().confronts.is_empty(), "8 m is out of reach");
    let near = WorldPos::ORIGIN.offset(glam::Vec3::new(0.0, 0.0, -1.5));
    app.world_mut().get_mut::<Mover>(guard).expect("its mover").loco.position = near;
    run(&mut app, 10);
    assert_eq!(app.world().resource::<Seen>().confronts, [GUARD], "in reach it arrests");
    Some(f32::from(ticks) / 60.0)
}

/// BG-378: a guard looked at a wanted player at a railing and never came.
#[test]
fn a_guard_sees_a_wanted_player_behind_a_post_and_comes_to_arrest() {
    let after = a_guard_finds_the_wanted_player::<Post>(None, None).expect("a shoulder shows");
    let open = a_guard_finds_the_wanted_player::<Open>(None, None).expect("nothing in the way");
    println!("wanted, 8 m, lit: chased after {open:.2} s in the open, {after:.2} s behind a post");
    assert!(open < after);
    assert_eq!(a_guard_finds_the_wanted_player::<Post>(Some(("ai.perception.partial_m", "0")), None), None, "before");
}

/// BG-378: in the dark a wanted player 8 m off was noticed only after seconds: the guard now looks for it.
#[test]
fn a_guard_finds_whom_its_law_wants_in_half_the_time() {
    let one = Some(("ai.awareness.sought_alertness", "1"));
    for sky in [0.15, 0.4, 1.0] {
        let before = a_guard_finds_the_wanted_player::<Open>(one, Some(sky)).expect("seen");
        let after = a_guard_finds_the_wanted_player::<Open>(None, Some(sky)).expect("seen");
        println!("wanted, 8 m, light {sky}: chased after {before:.2} s before, {after:.2} s now");
        assert!(after < 0.7 * before, "{after} against {before}");
    }
}

/// A guard whose own law wants the player, who stands where another law holds: a bounty elsewhere concerns no one there.
#[test]
fn a_bounty_of_another_law_leaves_its_guard_calm_while_the_sharper_looking_is_off() {
    let chases = |sought: &'static str, wanted_by: JurisdictionId| {
        let (mut app, _) = field();
        app.world_mut().write_message(SetTunable::new("ai.awareness.sought_alertness", sought, SetBy::Console));
        app.update();
        app.world_mut().resource_mut::<Seen>().bounty = Some((PlayerId::HOST, wanted_by.clone(), 60));
        let guard = person(&mut app, GUARD, -8.0, true);
        run(&mut app, 1);
        app.world_mut().entity_mut(guard).insert(LawEnforcer(wanted_by));
        run(&mut app, 600);
        app.world().resource::<CrimePursuits>().chasing(GUARD).is_some()
    };
    let far = || JurisdictionId(RecordId::new("zorp hollow"));
    assert!(!chases("1", far()), "calm, as without the feature");
    assert!(chases("1", law()), "the law of the place still comes");
    assert!(chases("2", far()), "switched on, it looks for whom its own law wants");
}

/// BG-383: the victim went on hitting the player behind the arrest talk, to the death.
#[test]
fn an_arrest_calms_the_victim_and_a_refusal_wakes_only_the_guard() {
    let (mut app, me) = field();
    let citizen = person(&mut app, CITIZEN, -3.0, false);
    let guard = person(&mut app, GUARD, -5.0, true);
    run(&mut app, 2);
    hit(&mut app, citizen, me);
    run(&mut app, 4);
    let target = PerceptTarget::Player(PlayerKey(1));
    let hostile = |app: &App, who| app.world().resource::<AiHostilities>().hostile(who, target);
    assert!(hostile(&app, CITIZEN), "struck, it strikes back");
    let near = WorldPos::ORIGIN.offset(glam::Vec3::new(0.0, 0.0, -1.5));
    app.world_mut().get_mut::<Mover>(guard).expect("its mover").loco.position = near;
    run(&mut app, 120);
    assert!(app.world().resource::<CrimeArrests>().session(PlayerId::HOST).is_some(), "the guard has the player");
    assert!(!hostile(&app, CITIZEN), "the victim leaves it to the guard");

    app.world_mut().write_message(ArrestRequest::Choose { player: PlayerId::HOST, option: RecordId::new(mw_crime::ARREST_RESIST) });
    run(&mut app, 3);
    assert!(hostile(&app, GUARD) && !hostile(&app, CITIZEN), "resisted: the guard fights");
}

/// Seen in Meldor's shop (2026-12-22): two people watched a theft by candlelight and nobody was ever charged.
#[test]
fn a_theft_in_the_dark_is_charged_once_the_guard_who_saw_it_is_close() {
    let (mut app, _) = field();
    app.insert_resource(sf_ai_bevy::AiLightInputs { sky: 0.0, interior: true, sources: Vec::new() });
    let guard = person(&mut app, GUARD, -5.9, true);
    run(&mut app, 2);
    steal(&mut app);
    run(&mut app, 4);
    assert_eq!(app.world().resource::<Seen>().committed.len(), 1, "a guard always has a description");
    assert!(app.world().resource::<Seen>().bounty.is_none(), "a shape in the dark, 6 m away");
    let near = WorldPos::ORIGIN.offset(glam::Vec3::new(0.0, 0.0, -2.5));
    app.world_mut().get_mut::<Mover>(guard).expect("its mover").loco.position = near;
    run(&mut app, 120);
    assert!(app.world().resource::<Seen>().bounty.as_ref().is_some_and(|b| b.2 > 0), "face to face it knows the thief");
}

/// Whom the citizen of [`field`], 3 m off, tells of a theft, with a sleeping guard and one of another cell nearer than the
/// one awake here (`near` metres off).
fn told(near: Option<f32>) -> sf_crime::ReportTarget {
    let (mut app, _) = field();
    let citizen = person(&mut app, CITIZEN, -3.0, false);
    app.world_mut().entity_mut(citizen).insert(MwPerson { alarm: 100, guard: false });
    let asleep = person(&mut app, ActorKey(11), -4.0, true);
    app.world_mut().entity_mut(asleep).insert(sf_controller_bevy::Dormant);
    let elsewhere = person(&mut app, ActorKey(12), -5.0, true);
    app.world_mut().entity_mut(elsewhere).insert(ActorSpace(mw_world::ids::interior("a cellar")));
    run(&mut app, 2);
    if let Some(z) = near {
        let guard = person(&mut app, GUARD, z, true);
        app.world_mut().entity_mut(guard).insert(ActorSpace(mw_world::ids::exterior()));
    }
    steal(&mut app);
    run(&mut app, 1);
    let law = app.world().resource::<sf_crime_bevy::CrimeLaw>();
    law.reports().find(|r| r.reporter == CITIZEN).expect("the citizen saw it").target.clone()
}

#[test]
fn a_witness_tells_a_guard_who_is_awake_in_the_same_place() {
    assert_eq!(told(Some(-40.0)), sf_crime::ReportTarget::Guard(GUARD), "not the nearer two");
    assert!(matches!(told(None), sf_crime::ReportTarget::Post(_)), "nobody to walk to");
}

/// Switches the walk of a report.
fn walk(app: &mut App, on: &'static str) {
    app.world_mut().write_message(SetTunable::new("crime.report.walk", on, SetBy::Console));
    app.update();
}

/// A thief watched by one citizen, 3 m off, in a shop whose door is 9 m off; a sleeping guard stands outside.
fn shop() -> (App, Entity) {
    let (mut app, _) = field();
    walk(&mut app, "true");
    let shop = mw_world::ids::interior("a shop");
    app.insert_resource(ActiveWorldspace(Some(shop.clone())));
    let end = |ws: &sf_world::WorldspaceId, x: f32| {
        let frame = sf_coords::WorldTransform::from_pos(WorldPos::ORIGIN.offset(glam::Vec3::X * x));
        sf_world::LinkEnd { worldspace: ws.clone(), frame, arrival: frame, door: None, extent: glam::Vec2::ZERO }
    };
    let door = sf_world::DoorLink { a: end(&mw_world::ids::exterior(), 500.0), b: end(&shop, 9.0), two_way: true };
    let front = |e: &sf_world::LinkEnd| Some(sf_world::Location::new(e.worldspace.clone(), e.frame.pos));
    app.insert_resource(sf_nav_bevy::NavWorldGraph(sf_nav::WorldGraph::build(&[door], front, |_| sf_nav::LinkFlags::empty())));
    let outside = person(&mut app, ActorKey(11), -4.0, true);
    app.world_mut().entity_mut(outside).insert((sf_controller_bevy::Dormant, sf_ai_bevy::AiCannotReport, ActorSpace(mw_world::ids::exterior())));
    let citizen = person(&mut app, CITIZEN, -3.0, false);
    app.world_mut().entity_mut(citizen).insert((MwPerson { alarm: 100, guard: false }, ActorSpace(shop)));
    run(&mut app, 2);
    // For something dear he would go for the thief himself (`MwReactionRules`).
    steal_worth(&mut app, 1);
    run(&mut app, 3);
    (app, citizen)
}

fn walks(app: &App) -> bool {
    let stack = app.world().resource::<AiDirectives>().get(CITIZEN).expect("a stack");
    stack.iter().any(|d| matches!(d.spec.kind, DirectiveKind::Investigate(_)))
}

fn put(app: &mut App, who: Entity, to: glam::Vec3) {
    app.world_mut().get_mut::<Mover>(who).expect("its mover").loco.position = WorldPos::ORIGIN.offset(to);
}

/// BG-381: the report of a witness who is no guard arrived after 20 s with nobody moving.
#[test]
fn a_shopkeeper_without_a_guard_brings_the_word_to_the_door() {
    let (mut app, citizen) = shop();
    run(&mut app, 60 * 40);
    assert!(app.world().resource::<Seen>().committed.is_empty(), "never got there");
    put(&mut app, citizen, glam::Vec3::X * 8.0);
    run(&mut app, 3);
    assert_eq!(app.world().resource::<Seen>().committed.len(), 1, "at the door");
    assert!(!walks(&app));
}

#[test]
fn a_witness_killed_or_knocked_down_on_the_way_tells_nobody() {
    for kill in [true, false] {
        let (mut app, citizen) = shop();
        assert!(walks(&app));
        if kill {
            app.world_mut().entity_mut(citizen).insert(Dead);
        } else {
            app.world_mut().entity_mut(citizen).insert(mw_walkers_bevy::physics::KnockedDown::default());
        }
        run(&mut app, 3);
        assert_eq!(app.world().resource::<sf_crime_bevy::CrimeLaw>().reports().count(), 0, "killed: {kill}");
        put(&mut app, citizen, glam::Vec3::X * 8.0);
        run(&mut app, 3);
        assert!(app.world().resource::<Seen>().committed.is_empty() && !walks(&app), "killed: {kill}");
    }
}

/// As before the walk: the word gets out after `crime.report.arrive_s`, though the witness was knocked down on the way.
#[test]
fn with_the_walk_switched_off_the_clock_brings_the_word_also_from_one_knocked_down() {
    let (mut app, citizen) = shop();
    walk(&mut app, "false");
    app.world_mut().entity_mut(citizen).insert(mw_walkers_bevy::physics::KnockedDown::default());
    run(&mut app, 60 * 15);
    assert!(app.world().resource::<Seen>().committed.is_empty() && !walks(&app), "not yet, and nobody walks");
    run(&mut app, 60 * 6);
    assert_eq!(app.world().resource::<Seen>().committed.len(), 1, "20 s after the theft");
}

/// Applies the base mod's values (`records/tunables.ron`), as the game's start does. Returns the refused ones: the names
/// of plugins this app lacks.
pub(crate) fn start_with_the_shipped_values(app: &mut App) -> Vec<String> {
    use sf_tunables_bevy::sf_tunables::presets;
    let mut db = RecordDb::default();
    db.register_serde::<presets::TunableRecord>(presets::TUNABLE_KIND).expect("the kind");
    let src = db.add_source("mw", &[]);
    let read = sf_records::apply_record_file(&mut db, src, &mw_base::GAME.text("records/tunables.ron"), sf_records::RecordFormat::Ron);
    assert!(read.expect("tunables.ron parses").errors.is_empty());
    let values = sf_tunables_bevy::presets::mod_values(&db);
    let mut store = app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>();
    let refused = presets::apply_mod_values(&mut store, values.iter().map(|(n, r, m)| (n.as_str(), r, m.clone())));
    app.update();
    refused
}

/// The base mod's values (`records/tunables.ron`): what the owner has not looked at yet starts neutral in the game.
#[test]
fn the_shipped_values_start_the_game_without_the_new_sight_and_the_walk() {
    let (mut app, _) = field();
    let refused = start_with_the_shipped_values(&mut app);
    // The ways of a chase (`ai.nav.*`) and the walk to a place (`ai.travel.*`) are the walkers', not in this app.
    let ours = |r: &str| (r.contains(" ai.") && ![" ai.nav.", " ai.travel."].iter().any(|n| r.contains(n))) || r.contains(" crime.");
    assert!(!refused.iter().any(|r| ours(r)), "{refused:?}");
    let sight = app.world().resource::<sf_ai_bevy::AiPerceptionSettings>();
    assert!((sight.awareness.sought_alertness - 1.0).abs() < 1e-6, "a wanted player is noticed like anybody");
    assert!(sight.sight.partial_gain.abs() < 1e-6 && !sight.sight.tries_partial(true, 1.0), "a covered body stays unseen");
    assert!(!app.world().resource::<sf_crime_bevy::CrimeWalkSettings>().walk);
}

/// BG-624: at a bounty of 3 a guard in reach speaks at once, with no silent warning, under the game's own values.
#[test]
fn at_the_shipped_values_a_guard_arrests_for_a_few_gold() {
    let (mut app, _) = field();
    let _ = start_with_the_shipped_values(&mut app);
    app.world_mut().resource_mut::<Seen>().bounty = Some((PlayerId::HOST, law(), 3));
    person(&mut app, GUARD, -1.5, true);
    let opened = (1..=60).find(|_| {
        run(&mut app, 1);
        app.world().resource::<CrimeArrests>().session(PlayerId::HOST).is_some()
    });
    println!("bounty 3 at 1.5 m: the arrest opens after {opened:?} ticks");
    assert!(opened.is_some());
}

/// A guard in the same shop is told instead of the street.
#[test]
fn a_guard_who_is_told_charges_the_thief() {
    let (mut app, citizen) = shop();
    let guard = person(&mut app, GUARD, -30.0, true);
    app.world_mut().entity_mut(guard).insert(ActorSpace(mw_world::ids::interior("a shop")));
    run(&mut app, 3);
    assert_eq!(app.world().resource::<sf_crime_bevy::CrimeReportWalks>().guard_of(CITIZEN), Some(GUARD), "not the door");
    put(&mut app, citizen, glam::Vec3::NEG_Z * 29.0);
    run(&mut app, 3);
    let seen = app.world().resource::<Seen>();
    assert!(seen.committed.len() == 1 && seen.bounty.as_ref().is_some_and(|b| b.2 > 0), "{:?}", seen.committed);
}

/// The chain's two ends on the real records: a town guard enforces the law, a smith does not, and shop goods are owned.
#[test]
fn a_real_guard_enforces_the_law_and_real_shop_goods_are_owned() {
    let Some(v) = mw_testkit::game() else { return };
    let mut app = tests::app(v.db.clone());
    app.insert_resource(ActiveWorldspace(Some(mw_world::ids::exterior())));
    let mut spawn = |key: ActorKey, id: &str| {
        let who = sf_character_bevy::Character::record("npc", RecordId::new(id));
        let mover = Mover::new(WorldPos::ORIGIN, 0.0, MoverParams::default(), WorldPos::ORIGIN);
        app.world_mut().spawn((AiActor(key), who, mover, ActorSpace(mw_world::ids::exterior()))).id()
    };
    let (guard, smith) = (spawn(GUARD, "hlaalu guard"), spawn(CITIZEN, "meldor"));
    app.world_mut().run_system_cached(mark_people).expect("people are marked");
    assert!(app.world().get::<LawEnforcer>(guard).is_some() && app.world().get::<MwPerson>(guard).is_some_and(|p| p.guard && p.alarm == 100));
    assert!(app.world().get::<LawEnforcer>(smith).is_none() && app.world().get::<MwPerson>(smith).is_some_and(|p| !p.guard));
    let law = RefLaw::from_records(&v.db, &StandardLockRules(app.world().resource::<CrimeHostSettings>().lock));
    let (shelf, _) = law.objects.iter().find(|(_, l)| matches!(l.ownership.owner, Owner::Actor(_))).expect("owned goods");
    assert!(app.world().resource::<ObjectLaws>().get(*shelf).is_some(), "the host knows them");
}
