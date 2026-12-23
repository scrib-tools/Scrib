//! `LW6` headless tests, two players: the gate (key, lock, trap), the state tags, forced and
//! spelled locks with their offences per player, takes into each player's ledger, the veto and
//! confiscation (crime-locks.md "Tests", crime.md "Tests").

use bevy_app::{App, FixedUpdate, Update};
use bevy_time::{Fixed, Time};
use sf_crime::{
    ActorTargetState, LockOutcome, LockState, MerchantView, ObjectLaw, OffenceAttempt, Owner, Ownership, PlaceView,
    REASON_LOCKED, REASON_TRAP_SPRUNG, StolenLedger, StolenRefusal, TrapState, VerbClass, VetoPolicy,
};
use sf_records::RecordId;
use sf_world::PlacementId;
use sf_ids::{ActorKey, PlayerId, PlayerKey};
use sf_interaction::{BashResult, TagId, Tick, UserKey};
use sf_interaction_bevy::{ActivationSystems, Bashed, FocusCandidates, InteractionPlugin, PlayerFocus, InteractionStateTags, ScriptActivate, UseApproved, UseRefused};
use sf_rpg::service::{Side, TradeLine};
use sf_rpg::{Attrs, Holder, StackId};
use sf_script_bevy::sf_script::{Handle, ScriptRuntime};
use sf_script_bevy::{PLAYER, Placed, ScriptPlacements, Scripts, ScriptsPlugin};
use sf_tunables_bevy::TunablesPlugin;

use super::*;

pub(crate) const DOOR: PlacementId = PlacementId(10);
pub(crate) const CHEST: PlacementId = PlacementId(11);
pub(crate) const STRONGBOX: PlacementId = PlacementId(12);
pub(crate) const CUPBOARD: PlacementId = PlacementId(13);
pub(crate) const OWNER: ActorKey = ActorKey(77);
pub(crate) const NPC: ActorKey = ActorKey(88);
pub(crate) const P1_HANDLE: Handle = Handle(500);

pub(crate) fn p1() -> PlayerId {
    PlayerId::new(1).expect("player 1")
}

pub(crate) fn rid(s: &str) -> RecordId {
    RecordId::new(s)
}

pub(crate) fn place() -> PlaceView {
    PlaceView { worldspace: None, pos: sf_coords::WorldPos::ORIGIN }
}

pub(crate) fn player(id: PlayerId, key: u128, handle: Handle) -> CrimePlayer {
    CrimePlayer { id, key: PlayerKey(key), handle, place: place(), exterior: sf_coords::WorldPos::ORIGIN }
}

fn owned(owner: Owner) -> Ownership {
    Ownership { owner, lifted_by: None }
}

fn lock(level: i32, key: Option<&str>, hp: u32) -> LockState {
    LockState { level, locked: true, key: key.map(rid), hp, broken: false, impossible: false }
}

#[derive(Resource, Default)]
pub(crate) struct Seen {
    approved: Vec<(Handle, PlacementId)>,
    refused: Vec<(Handle, PlacementId, TagId)>,
    changed: Vec<LockChanged>,
    sprung: Vec<TrapSprung>,
    attempted: Vec<LockAttempted>,
    stolen: Vec<StolenChanged>,
    offences: Vec<OffenceAttempt>,
}

fn gather_uses(mut seen: ResMut<Seen>, mut ok: MessageReader<UseApproved>, mut no: MessageReader<UseRefused>) {
    for u in ok.read() {
        seen.approved.push((u.activation.actor, PlacementId(u.activation.target.0)));
    }
    for u in no.read() {
        seen.refused.push((u.activation.actor, PlacementId(u.activation.target.0), u.reason));
    }
}

#[allow(clippy::needless_pass_by_value)]
fn gather_host(
    mut seen: ResMut<Seen>,
    mut changed: MessageReader<LockChanged>,
    mut sprung: MessageReader<TrapSprung>,
    mut attempted: MessageReader<LockAttempted>,
    mut stolen: MessageReader<StolenChanged>,
    mut offences: MessageReader<OffenceAttempted>,
) {
    seen.changed.extend(changed.read().cloned());
    seen.sprung.extend(sprung.read().cloned());
    seen.attempted.extend(attempted.read().cloned());
    seen.stolen.extend(stolen.read().cloned());
    seen.offences.extend(offences.read().map(|o| o.0.clone()));
}

pub(crate) fn app() -> App {
    let mut app = App::new();
    app.insert_resource(Scripts::new(ScriptRuntime::default()))
        .add_plugins((TunablesPlugin, ScriptsPlugin, InteractionPlugin, CrimeHostPlugin))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_resource::<Seen>()
        .add_systems(Update, gather_uses.after(ActivationSystems::Default))
        .add_systems(FixedUpdate, gather_host.after(CrimeHostSystems::Tags));
    let placed = |record: &str| Placed { record: record.into(), worldspace: "test".into(), position: [0.0; 3], radius: 0.5 };
    {
        let mut p = app.world_mut().resource_mut::<ScriptPlacements>();
        for (h, record) in [(DOOR, "door"), (CHEST, "chest"), (STRONGBOX, "strongbox"), (CUPBOARD, "cupboard")] {
            p.loaded.insert(Handle(h.0), placed(record));
        }
        p.loaded.insert(P1_HANDLE, placed("player2"));
        p.player = Some(placed("player"));
    }
    {
        let mut view = app.world_mut().resource_mut::<CrimeView>();
        view.players = vec![player(PlayerId::HOST, 1, PLAYER), player(p1(), 2, P1_HANDLE)];
        view.keys.insert(P1_HANDLE, vec![rid("door_key")]);
    }
    {
        let mut laws = app.world_mut().resource_mut::<ObjectLaws>();
        laws.insert_base(DOOR, ObjectLaw { ownership: owned(Owner::Actor(OWNER)), lock: Some(lock(30, Some("door_key"), 60)), trap: TrapState::default() });
        laws.insert_base(CHEST, ObjectLaw { trap: TrapState { source: Some(rid("trap_fire")) }, ..ObjectLaw::default() });
        laws.insert_base(
            STRONGBOX,
            ObjectLaw { ownership: owned(Owner::Faction { id: rid("guild"), min_rank: 2 }), lock: Some(lock(10, None, 4)), trap: TrapState::default() },
        );
        laws.insert_base(CUPBOARD, ObjectLaw { ownership: owned(Owner::Actor(OWNER)), ..ObjectLaw::default() });
    }
    app.update();
    app.world_mut().run_schedule(FixedUpdate);
    app
}

/// Opens `target` (primary use) as each actor, in one frame, then runs one fixed tick.
pub(crate) fn open(app: &mut App, actors: &[Handle], target: PlacementId) {
    for actor in actors {
        app.world_mut().write_message(ScriptActivate { target: Handle(target.0), actor: *actor, verb: None });
    }
    app.update();
    app.world_mut().run_schedule(FixedUpdate);
}

pub(crate) fn tick(app: &mut App) {
    app.world_mut().run_schedule(FixedUpdate);
}

pub(crate) fn take_seen(app: &mut App) -> Seen {
    std::mem::take(&mut *app.world_mut().resource_mut::<Seen>())
}

pub(crate) fn tags(app: &App, object: PlacementId) -> Vec<TagId> {
    app.world().resource::<InteractionStateTags>().tags(object).to_vec()
}

pub(crate) fn law(app: &App, object: PlacementId) -> ObjectLaw {
    app.world().resource::<ObjectLaws>().get(object).cloned().expect("law")
}

#[test]
fn the_gate_refuses_locked_and_trapped_and_a_key_opens_once_for_all() {
    let mut app = app();
    let (locked, trapped) = (TagId::of(TAG_LOCKED_STR), TagId::of(TAG_TRAPPED_STR));
    assert_eq!(tags(&app, DOOR), vec![locked]);
    assert_eq!(tags(&app, CHEST), vec![trapped]);
    assert_eq!(tags(&app, STRONGBOX), vec![locked]);
    let _ = take_seen(&mut app);

    // Same frame: player 0 has no key (refused `locked`), player 1 has it (passes, one change).
    open(&mut app, &[PLAYER, P1_HANDLE], DOOR);
    let seen = take_seen(&mut app);
    assert_eq!(seen.refused, vec![(PLAYER, DOOR, TagId::of(REASON_LOCKED))]);
    assert_eq!(seen.approved, vec![(P1_HANDLE, DOOR)]);
    assert_eq!(seen.changed.len(), 1);
    assert_eq!(seen.changed[0].object, DOOR);
    assert!(!seen.changed[0].lock.as_ref().expect("lock").locked);
    assert!(seen.offences.is_empty(), "a key is no trespass");
    assert!(tags(&app, DOOR).is_empty());
    let door = law(&app, DOOR);
    assert_eq!(door.lock.as_ref().map(|l| l.level), Some(30), "unlocking keeps the level");

    // Now player 0 opens it too.
    open(&mut app, &[PLAYER], DOOR);
    assert_eq!(take_seen(&mut app).approved, vec![(PLAYER, DOOR)]);

    // A trap fires once: player 0 springs it (refused), player 1 then passes.
    open(&mut app, &[PLAYER, P1_HANDLE], CHEST);
    let seen = take_seen(&mut app);
    assert_eq!(seen.refused, vec![(PLAYER, CHEST, TagId::of(REASON_TRAP_SPRUNG))]);
    assert_eq!(seen.approved, vec![(P1_HANDLE, CHEST)]);
    assert_eq!(seen.sprung, vec![TrapSprung { object: CHEST, actor: PLAYER, source: rid("trap_fire"), tick: seen.sprung[0].tick }]);
    assert_eq!(seen.changed.len(), 1);
    assert_eq!(seen.changed[0].trap, None);
    assert!(tags(&app, CHEST).is_empty());
    assert!(seen.offences.is_empty());

    // The overlay holds exactly the two changed objects.
    let changed: Vec<PlacementId> = app.world().resource::<ObjectLaws>().changed().map(|(k, _)| k).collect();
    assert_eq!(changed, vec![DOOR, CHEST]);
}

const TAG_LOCKED_STR: &str = sf_crime::TAG_LOCKED;
const TAG_TRAPPED_STR: &str = sf_crime::TAG_TRAPPED;

fn blow(culprit: UserKey, object: PlacementId, damage: u32) -> Bashed {
    Bashed(sf_interaction::Bashed {
        tick: Tick(0),
        placement: object,
        culprit,
        kind: TagId::of("blunt"),
        force: 10.0,
        result: BashResult { lock_damage: damage, ..BashResult::default() },
        point: glam::Vec3::ZERO,
        seed: 0,
    })
}

#[test]
fn forcing_and_spells_file_offences_for_the_acting_player_only() {
    let mut app = app();
    let _ = take_seen(&mut app);
    // Player 1 bashes the guild's strongbox (4 hp): damaged, then forced.
    app.world_mut().write_message(blow(UserKey::Player(PlayerKey(2)), STRONGBOX, 3));
    tick(&mut app);
    let seen = take_seen(&mut app);
    assert_eq!(seen.attempted.iter().map(|a| (a.player, a.outcome)).collect::<Vec<_>>(), vec![(p1(), LockOutcome::Damaged { hp_left: 1 })]);
    let kinds: Vec<_> = seen.offences.iter().map(|o| (o.offender, o.kind.clone(), o.faction.clone())).collect();
    assert_eq!(kinds, vec![(p1(), rid("crime.trespass"), Some(rid("guild")))]);
    assert_eq!(seen.changed.len(), 1);

    app.world_mut().write_message(blow(UserKey::Player(PlayerKey(2)), STRONGBOX, 3));
    tick(&mut app);
    let seen = take_seen(&mut app);
    assert_eq!(seen.attempted[0].outcome, LockOutcome::Forced);
    let kinds: Vec<_> = seen.offences.iter().map(|o| (o.offender, o.kind.clone())).collect();
    assert_eq!(kinds, vec![(p1(), rid("crime.trespass")), (p1(), rid("crime.vandalism"))]);
    let sb = law(&app, STRONGBOX);
    assert!(sb.lock.as_ref().is_some_and(|l| l.broken && !l.locked));
    assert!(tags(&app, STRONGBOX).is_empty(), "a forced lock is no longer `locked`");

    // An NPC's blow damages without an offence; an Open spell by player 0 is trespass on the owner.
    app.world_mut().write_message(blow(UserKey::Actor(NPC), DOOR, 5));
    app.world_mut().write_message(LockRequest { player: PlayerId::HOST, action: LockAction::Open { object: DOOR, magnitude: 50 } });
    tick(&mut app);
    let seen = take_seen(&mut app);
    assert_eq!(seen.attempted.iter().map(|a| (a.player, a.outcome)).collect::<Vec<_>>(), vec![(PlayerId::HOST, LockOutcome::Unlocked)]);
    let offs: Vec<_> = seen.offences.iter().map(|o| (o.offender, o.kind.clone(), o.victim)).collect();
    assert_eq!(offs, vec![(PlayerId::HOST, rid("crime.trespass"), Some(OWNER))]);
    assert_eq!(seen.changed.len(), 2, "one change per state change");
    assert!(tags(&app, DOOR).is_empty());

    // Scripts: Lock repairs and relocks, Unlock keeps the level; no offence, no attempt.
    app.world_mut().write_message(CrimeCommand::Lock { object: STRONGBOX, level: Some(15) });
    tick(&mut app);
    let sb = law(&app, STRONGBOX);
    assert!(sb.lock.as_ref().is_some_and(|l| l.locked && !l.broken && l.level == 15));
    assert_eq!(tags(&app, STRONGBOX), vec![TagId::of(TAG_LOCKED_STR)]);
    app.world_mut().write_message(CrimeCommand::Unlock { object: STRONGBOX });
    tick(&mut app);
    let seen = take_seen(&mut app);
    assert!(seen.offences.is_empty() && seen.attempted.is_empty());
    assert!(law(&app, STRONGBOX).lock.is_some_and(|l| !l.locked && l.level == 15));
}

/// An owned object broken by a player is one vandalism, worth what was destroyed; nobody's, an actor's break and what is the
/// player's own are none.
#[test]
fn breaking_what_is_owned_is_vandalism_worth_what_was_destroyed() {
    const MINE: PlacementId = PlacementId(901);
    let mut app = app();
    let _ = take_seen(&mut app);
    let own = ObjectLaw { ownership: owned(Owner::Actor(ActorKey::player(PlayerKey(2)))), ..ObjectLaw::default() };
    app.world_mut().resource_mut::<ObjectLaws>().insert_base(MINE, own);
    let by = |culprit, object| ObjectBroken { object, culprit, value: 40 };
    let me = UserKey::Player(PlayerKey(2));
    for b in [by(me, STRONGBOX), by(UserKey::Actor(NPC), STRONGBOX), by(me, PlacementId(900)), by(me, MINE)] {
        app.world_mut().write_message(b);
    }
    tick(&mut app);
    tick(&mut app);
    let filed: Vec<_> = take_seen(&mut app).offences.into_iter().map(|o| (o.offender, o.kind, o.subject, o.arg, o.faction)).collect();
    assert_eq!(filed, [(p1(), rid("crime.vandalism"), Some(STRONGBOX), 40, Some(rid("guild")))]);
}

fn sell_cup(player: PlayerId) -> TradeLine {
    TradeLine {
        side: Side::Sell,
        source: Holder::Player(player),
        stack: StackId(0),
        item: rid("silver_cup"),
        attrs: Attrs::new(),
        count: 1,
        price: 10,
    }
}

pub(crate) fn taken(player: PlayerId, from: TakenFrom, item: &str, count: u32, value: i32, currency: bool) -> ItemTaken {
    ItemTaken { player, from, item: rid(item), count, value, currency }
}

#[test]
fn takes_fill_each_players_ledger_and_the_victim_confiscates() {
    let mut app = app();
    app.world_mut().resource_mut::<CrimeView>().actor_states.insert(ActorKey(99), ActorTargetState::Dead);
    let _ = take_seen(&mut app);
    let cupboard = TakenFrom::Holder(Holder::Actor(ActorKey(CUPBOARD.0)));
    app.world_mut().write_message(taken(p1(), cupboard.clone(), "silver_cup", 2, 10, false));
    app.world_mut().write_message(taken(PlayerId::HOST, TakenFrom::Holder(Holder::Actor(NPC)), "gold", 5, 1, true));
    app.world_mut().write_message(taken(PlayerId::HOST, TakenFrom::Holder(Holder::Actor(ActorKey(99))), "ring", 1, 50, false));
    app.world_mut().write_message(taken(PlayerId::HOST, TakenFrom::Placement(CHEST), "bread", 1, 1, false));
    tick(&mut app);
    let seen = take_seen(&mut app);
    let offs: Vec<_> = seen.offences.iter().map(|o| (o.offender, o.victim, o.subject, o.arg)).collect();
    assert_eq!(offs, vec![(p1(), Some(OWNER), Some(CUPBOARD), 20), (PlayerId::HOST, Some(NPC), None, 5)]);
    assert_eq!(seen.stolen, vec![StolenChanged { player: p1(), item: rid("silver_cup"), count: 2, tick: seen.stolen[0].tick }]);
    let ledgers = app.world().resource::<StolenLedgers>();
    assert_eq!(ledgers.get(p1()).map(|l| l.stolen_count(&rid("silver_cup"))), Some(2));
    assert!(ledgers.get(PlayerId::HOST).is_none_or(StolenLedger::is_empty), "gold is never a lot");

    // Selling one cup: the victim confiscates, another merchant refuses (Modern `Hot`).
    let line = sell_cup(p1());
    let rules = app.world().resource::<CrimeHostRules>().clone();
    assert_eq!(rules.veto, VetoPolicy::Hot);
    let ledgers = app.world().resource::<StolenLedgers>();
    let victim = MerchantView { actor: OWNER, faction: None, keys: Vec::new() };
    let other = MerchantView { actor: NPC, faction: None, keys: Vec::new() };
    let held = |_: &RecordId| 2;
    assert!(matches!(ledgers.vet_sale(&rules, &sf_crime::NoFences, p1(), std::slice::from_ref(&line), held, &victim), Err(StolenRefusal::Confiscate(_))));
    assert_eq!(ledgers.vet_sale(&rules, &sf_crime::NoFences, p1(), std::slice::from_ref(&line), held, &other), Err(StolenRefusal::Refuse(vec![rid("silver_cup")])));
    assert_eq!(ledgers.vet_sale(&rules, &sf_crime::NoFences, PlayerId::HOST, &[line], held, &other), Ok(()));
    let Err(StolenRefusal::Confiscate(goods)) =
        ledgers.vet_sale(&rules, &sf_crime::NoFences, p1(), &[sell_cup(p1())], held, &victim)
    else {
        unreachable!("checked above")
    };
    app.world_mut().write_message(StolenConfiscated { player: p1(), merchant: victim, goods, value: 10 });
    // And a sold-off piece stops being stolen.
    app.world_mut().write_message(HeldChanged { player: p1(), item: rid("silver_cup"), held: 0 });
    tick(&mut app);
    let seen = take_seen(&mut app);
    assert_eq!(seen.stolen.iter().map(|s| s.count).collect::<Vec<_>>(), vec![1, 0]);
    let offs: Vec<_> = seen.offences.iter().map(|o| (o.offender, o.victim, o.arg)).collect();
    assert_eq!(offs, vec![(p1(), Some(OWNER), 10)]);
}

/// What the prompt and a window say before a take ([`take_verdict`], [`TakeOffences`]) is what the take then files.
#[test]
fn the_verdict_shown_is_the_offence_filed() {
    const GUILD_SHELF: PlacementId = PlacementId(20);
    const EVIDENCE: PlacementId = PlacementId(21);
    const LIFTED: PlacementId = PlacementId(22);
    const NOBODYS: PlacementId = PlacementId(23);
    const BODY: ActorKey = ActorKey(99);
    let mut app = app();
    {
        let mut laws = app.world_mut().resource_mut::<ObjectLaws>();
        let mut law = |object, ownership| laws.insert_base(object, ObjectLaw { ownership, ..ObjectLaw::default() });
        law(GUILD_SHELF, owned(Owner::Faction { id: rid("guild"), min_rank: 2 }));
        law(LIFTED, Ownership { owner: Owner::Actor(OWNER), lifted_by: Some(rid("shop_is_yours")) });
        let mut view = app.world_mut().resource_mut::<CrimeView>();
        view.lifted.insert(rid("shop_is_yours"));
        view.never_take.insert(EVIDENCE);
        view.actor_states.insert(BODY, ActorTargetState::Dead);
    }
    let placed = TakenFrom::Placement;
    let body = |a| TakenFrom::Holder(Holder::Actor(a));
    // (the player's guild rank, what it takes from, a theft)
    let cases = [
        (None, placed(CUPBOARD), true),
        (None, placed(GUILD_SHELF), true),
        (Some(1), placed(GUILD_SHELF), true),
        (Some(2), placed(GUILD_SHELF), false),
        (None, placed(LIFTED), false),
        (None, placed(EVIDENCE), true),
        (None, placed(CHEST), false),
        (None, placed(NOBODYS), false),
        (None, body(NPC), true),
        (None, body(BODY), false),
        (None, TakenFrom::Holder(Holder::Player(p1())), false),
    ];
    for (rank, from, theft) in cases {
        app.world_mut().resource_mut::<CrimeView>().ranks = rank.map(|r| ((p1(), rid("guild")), r)).into_iter().collect();
        let w = app.world();
        let (laws, view, rules) = (w.resource::<ObjectLaws>(), w.resource::<CrimeView>(), w.resource::<CrimeHostRules>());
        let said = !take_verdict(laws, view, rules, view.player(p1()).unwrap(), &from).is_allowed();
        assert_eq!(said, theft, "{from:?} at rank {rank:?}");
        if let TakenFrom::Placement(object) = from {
            // The first tick on the target already knows.
            let user = UserKey::Player(PlayerKey(2));
            let candidates = vec![(object, 1.0)];
            app.world_mut().write_message(FocusCandidates { player: user, candidates, held: false, priority: 0, tags: <_>::default() });
            tick(&mut app);
            let focus = app.world().resource::<PlayerFocus>().get(user).unwrap();
            assert_eq!((focus.target(), focus.owned()), (Some(object), theft), "{from:?} at rank {rank:?}");
        }
        let _ = take_seen(&mut app);
        app.world_mut().write_message(taken(p1(), from.clone(), "cup", 1, 5, false));
        tick(&mut app);
        assert_eq!(!take_seen(&mut app).offences.is_empty(), theft, "{from:?} at rank {rank:?}");
    }
}

#[test]
fn stolen_lots_cool_on_a_new_day() {
    let mut app = app();
    let cupboard = TakenFrom::Holder(Holder::Actor(ActorKey(CUPBOARD.0)));
    app.world_mut().write_message(taken(p1(), cupboard, "silver_cup", 1, 10, false));
    tick(&mut app);
    let _ = take_seen(&mut app);
    app.world_mut().resource_mut::<CrimeView>().day = 30;
    tick(&mut app);
    let seen = take_seen(&mut app);
    assert_eq!(seen.stolen.iter().map(|s| (s.player, s.count)).collect::<Vec<_>>(), vec![(p1(), 0)]);
}

#[test]
fn the_host_defaults_are_the_tunable_defaults() {
    let s = CrimeHostSettings::default();
    assert_eq!(s.lock.tier_levels, [20, 40, 60, 80]);
    assert_eq!((s.lock.hp_per_level, s.cool_days), (2, 7));
    assert_eq!(HOST_TUNABLES.len(), 9);
}

/// `IN49b`: an object whose use needs something (`sf.interact.outcome`) and is locked says it is locked, not what is
/// missing; unlocked, it says that.
#[test]
fn a_lock_speaks_before_the_need_of_a_uses_record() {
    use sf_interaction::data::{ObjectFacts, Vocabulary, register_kinds};
    use sf_interaction_bevy::{IndexChange, InteractionData, Resolved, rebuild_interaction_data};
    use sf_records::{RecordDb, RecordFormat, apply_record_file};
    const RECORDS: &str = r#"[
        define(kind: "sf.interact.verb", id: "ring", value: (label: "Ring")),
        define(kind: "sf.interact.def", id: "box", value: (verbs: { "ring": () })),
        define(kind: "sf.interact.bind", id: "box", value: (match: (record: "strongbox"), def: "box")),
        define(kind: "sf.interact.outcome", id: "ring", value: (
            verb: "ring", needs: [(tags: (all: ["polished"]), say: "not-polished")], adds: { "polished": UntilRemoved },
        )),
    ]"#;
    let mut app = app();
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let source = db.add_source("made_up", &[]);
    let done = apply_record_file(&mut db, source, RECORDS, RecordFormat::Ron).expect("parses");
    assert!(done.errors.is_empty(), "{:?}", done.errors);
    rebuild_interaction_data(app.world_mut(), &db, &Vocabulary::default());
    // A lock stops the verbs that open; any other passes it (one may knock on a locked door).
    app.world_mut().resource_mut::<CrimeHostRules>().verbs.insert(TagId::of("ring"), VerbClass::Open);
    let facts = ObjectFacts { record: rid("strongbox"), model: None, class: TagId::of("box") };
    let Resolved::Data(def) = app.world_mut().resource_mut::<InteractionData>().resolve(&facts, None) else { panic!("bound") };
    let owner = app.world_mut().spawn_empty().id();
    app.world_mut().write_message(IndexChange::Insert {
        placement: STRONGBOX,
        def: Arc::new(def.def.clone()),
        object: sf_interaction::Frame::default(),
        owner,
        disabled: [].into_iter().collect(),
    });
    tick(&mut app);
    let ring = |app: &mut App| {
        let _ = take_seen(app);
        app.world_mut().write_message(ScriptActivate { target: Handle(STRONGBOX.0), actor: PLAYER, verb: Some(TagId::of("ring")) });
        app.update();
        take_seen(app).refused.iter().map(|r| r.2).collect::<Vec<TagId>>()
    };
    assert_eq!(ring(&mut app), vec![TagId::of(REASON_LOCKED)]);
    app.world_mut().resource_mut::<ObjectLaws>().insert_base(STRONGBOX, ObjectLaw::default());
    let reasons = ring(&mut app);
    assert_eq!(reasons.len(), 1);
    assert_eq!(app.world().resource::<InteractionData>().reason_text(reasons[0]), Some("not-polished"));
}
