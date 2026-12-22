//! `IN31b2` headless tests: per-player focus, its verbs and the hold list (interaction.md "Point
//! index and focus"), and the command it gives passing `IN31b1` validation.

use sf_ids::{ActorKey, PlayerKey};
use sf_interaction::{
    Button, ChangeOwner, ClipFamily, Gesture, GestureInput, GestureModes, IkTargets, ListMode, Occupancy, PromptSlots, SlotDef, SlotKind,
    TagFilter, TagId, UserKey, VerbDef,
};
use sf_records::RecordId;
use sf_script_bevy::PLAYER;
use sf_script_bevy::sf_script::Handle;
use sf_tunables_bevy::TunablesPlugin;
use smallvec::{SmallVec, smallvec};

use super::*;

const BED: PlacementId = PlacementId(1);
const CHAIR: PlacementId = PlacementId(2);
/// Not indexed: no def (the pack's classes: talk, containers).
const DOOR: PlacementId = PlacementId(3);

const P1: UserKey = UserKey::Player(PlayerKey(1));
const P2: UserKey = UserKey::Player(PlayerKey(2));

fn sleep() -> TagId {
    TagId::of("sleep")
}

fn sit() -> TagId {
    TagId::of("sit")
}

fn examine() -> TagId {
    TagId::of("examine")
}

fn slot(verb: TagId, priority: i16) -> SlotDef {
    SlotDef {
        kind: SlotKind::Pose { family: TagId::of("seat") },
        local: Frame::default(),
        band: 0.45,
        verb: VerbDef { verb, priority, requires: TagFilter::default() },
        entrances: smallvec![],
        clips: ClipFamily("seat".into()),
        ik: IkTargets::default(),
        reach: 0.0,
        occupancy: Occupancy::Pose,
        control: None,
        users: TagFilter::default(),
        group: None,
        queue: None,
    }
}

fn def(id: &str, slots: Vec<SlotDef>, verbs: SmallVec<[VerbDef; 2]>) -> Arc<InteractableDef> {
    Arc::new(InteractableDef {
        id: RecordId::new(id),
        slots,
        verbs,
        material: None,
        destructible: None,
        carry: None,
        adverts: Vec::new(),
    })
}

/// `sleep` through slot 0 (priority 10), then slotless `examine` (priority 0).
fn bed() -> Arc<InteractableDef> {
    let examine = VerbDef { verb: examine(), priority: 0, requires: TagFilter::default() };
    def("bed", vec![slot(sleep(), 10)], smallvec![examine])
}

fn chair() -> Arc<InteractableDef> {
    def("chair", vec![slot(sit(), 0)], SmallVec::new())
}

#[derive(Resource, Default)]
struct Seen(Vec<Activated>);

fn gather(mut seen: ResMut<Seen>, mut activated: MessageReader<Activated>) {
    seen.0.extend(activated.read().copied());
}

/// 60 Hz; the bed and the chair indexed.
fn app() -> App {
    let mut app = App::new();
    app.add_plugins((TunablesPlugin, InteractionPlugin))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_resource::<Seen>()
        .add_systems(FixedUpdate, gather.after(InteractionSystems::Activate));
    app.update();
    let owner = app.world_mut().spawn_empty().id();
    for (placement, def) in [(BED, bed()), (CHAIR, chair())] {
        app.world_mut().write_message(IndexChange::Insert {
            placement,
            def,
            object: Frame::default(),
            owner,
            disabled: SmallVec::new(),
        });
    }
    app.world_mut().run_schedule(FixedUpdate);
    app
}

/// The default params at the test's 60 Hz.
fn params() -> InteractParams {
    InteractParams { tick_hz: 60.0, ..InteractParams::default() }
}

fn candidates(player: UserKey, candidates: &[(PlacementId, f32)], held: bool) -> FocusCandidates {
    FocusCandidates { player, candidates: candidates.to_vec(), held, priority: 30, tags: SmallVec::new() }
}

/// Sends one tick's candidates and runs the tick.
fn tick(app: &mut App, messages: Vec<FocusCandidates>) {
    for m in messages {
        app.world_mut().write_message(m);
    }
    app.world_mut().run_schedule(FixedUpdate);
}

fn state(app: &App, player: UserKey) -> FocusState {
    app.world().resource::<PlayerFocus>().get(player).cloned().unwrap_or_default()
}

fn verbs(app: &App, player: UserKey) -> Vec<TagId> {
    state(app, player).verbs().iter().map(|c| c.verb).collect()
}

/// Actor 1 claims and occupies the bed's seat.
fn take_bed(app: &mut App) {
    let terms = sf_interaction::SlotTerms::of(&bed().slots[0], &InteractParams::default());
    let seat = SlotRef { placement: BED, slot: 0 };
    for op in [Op::Claim { slot: seat, terms, tags: SmallVec::new() }, Op::Occupy { slot: seat }] {
        let user = UserKey::Actor(ActorKey(1));
        app.world_mut().write_message(ClaimRequest(Request { user, priority: 20, op }));
        app.world_mut().run_schedule(FixedUpdate);
    }
}

#[test]
fn focus_takes_the_best_at_once_then_a_challenger_needs_margin_and_dwell() {
    let mut app = app();
    let switch = params().focus_switch_ticks();
    assert_eq!(switch, 9, "0.15 s at 60 Hz");
    tick(&mut app, vec![candidates(P1, &[(CHAIR, 0.5), (BED, 1.0)], false)]);
    assert_eq!(state(&app, P1).target(), Some(BED));
    // A lead inside the margin (1.1 < 1.0 * 1.2) never switches.
    for _ in 0..30 {
        tick(&mut app, vec![candidates(P1, &[(CHAIR, 1.1), (BED, 1.0)], false)]);
        assert_eq!(state(&app, P1).target(), Some(BED));
    }
    // Past the margin, the challenger takes focus on its `switch`-th tick in the lead.
    for n in 1..=switch {
        tick(&mut app, vec![candidates(P1, &[(CHAIR, 1.5), (BED, 1.0)], false)]);
        let expect = if n < switch { BED } else { CHAIR };
        assert_eq!(state(&app, P1).target(), Some(expect), "tick {n}");
    }
    assert_eq!(verbs(&app, P1), vec![sit()]);
    // An empty list clears the focus.
    tick(&mut app, vec![candidates(P1, &[], false)]);
    assert_eq!(state(&app, P1).target(), None);
    assert!(state(&app, P1).verbs().is_empty());
}

#[test]
fn while_held_the_target_and_its_verbs_are_frozen_then_update_on_release() {
    let mut app = app();
    tick(&mut app, vec![candidates(P1, &[(BED, 1.0)], false)]);
    assert_eq!(verbs(&app, P1), vec![sleep(), examine()]);
    // Held: a much better target and another user taking the seat change nothing.
    take_bed(&mut app);
    for _ in 0..30 {
        tick(&mut app, vec![candidates(P1, &[(CHAIR, 5.0), (BED, 1.0)], true)]);
        assert_eq!(state(&app, P1).target(), Some(BED));
        assert_eq!(verbs(&app, P1), vec![sleep(), examine()]);
    }
    // Released: the verbs update at once (the seat is taken), the target after the dwell.
    tick(&mut app, vec![candidates(P1, &[(CHAIR, 5.0), (BED, 1.0)], false)]);
    assert_eq!(state(&app, P1).target(), Some(BED));
    assert_eq!(verbs(&app, P1), vec![examine()]);
    for _ in 1..params().focus_switch_ticks() {
        tick(&mut app, vec![candidates(P1, &[(CHAIR, 5.0), (BED, 1.0)], false)]);
    }
    assert_eq!(state(&app, P1).target(), Some(CHAIR));
    assert_eq!(verbs(&app, P1), vec![sit()]);
}

/// One tick of P1's candidates with its interact keys.
fn keys(app: &mut App, on: &[(PlacementId, f32)], use_btn: Button, secondary_btn: Button, modes: GestureModes) {
    let input = GestureInput { use_btn, secondary_btn, modes, ..GestureInput::default() };
    app.world_mut().write_message(InteractInput { player: P1, input, class_verb: None, class_second: None });
    tick(app, vec![candidates(P1, on, use_btn.down)]);
}

#[test]
fn the_list_opens_only_after_hold_s() {
    let mut app = app();
    let hold = params().focus_hold_ticks();
    assert_eq!(hold, 21, "0.35 s at 60 Hz");
    let m = GestureModes::default();
    tick(&mut app, vec![candidates(P1, &[(BED, 1.0)], false)]);
    keys(&mut app, &[(BED, 1.0)], Button::PRESS, Button::IDLE, m);
    for n in 2..=hold {
        keys(&mut app, &[(BED, 1.0)], Button::HELD, Button::IDLE, m);
        assert_eq!(state(&app, P1).list_open(), n >= hold, "tick {n}");
    }
    assert_eq!(state(&app, P1).highlight(), None);
    keys(&mut app, &[(BED, 1.0)], Button::RELEASE, Button::IDLE, m);
    assert!(!state(&app, P1).list_open());
    assert_eq!(state(&app, P1).gesture(), Some(Gesture::Cancelled), "released on none");
}

#[test]
fn gestures_give_the_primary_secondary_and_listed_commands() {
    let mut app = app();
    let m = GestureModes::default();
    keys(&mut app, &[(BED, 1.0)], Button::TAP, Button::IDLE, m);
    let s = state(&app, P1);
    assert_eq!(s.slots(), PromptSlots { primary: Some(0), secondary: Some(1), secondary_commit: false, list: true });
    assert_eq!(s.gesture(), Some(Gesture::Primary));
    assert_eq!(s.gesture_command(P1, PLAYER).and_then(|c| c.verb), Some(sleep()));
    keys(&mut app, &[(BED, 1.0)], Button::IDLE, Button::PRESS, m);
    assert_eq!(state(&app, P1).gesture_command(P1, PLAYER).and_then(|c| c.verb), Some(examine()));
    keys(&mut app, &[(BED, 1.0)], Button::IDLE, Button::RELEASE, m);
    assert_eq!(state(&app, P1).gesture_command(P1, PLAYER), None, "no gesture, no command");
    // Hold, scroll to row 1, release: the listed verb, validated into `Activated`.
    keys(&mut app, &[(BED, 1.0)], Button::PRESS, Button::IDLE, m);
    for _ in 0..30 {
        keys(&mut app, &[(BED, 1.0)], Button::HELD, Button::IDLE, m);
    }
    let input = GestureInput { use_btn: Button::HELD, scroll: 2, ..GestureInput::default() };
    app.world_mut().write_message(InteractInput { player: P1, input, class_verb: None, class_second: None });
    tick(&mut app, vec![candidates(P1, &[(BED, 1.0)], true)]);
    assert_eq!(state(&app, P1).highlight(), Some(1));
    keys(&mut app, &[(BED, 1.0)], Button::RELEASE, Button::IDLE, m);
    let cmd = state(&app, P1).gesture_command(P1, PLAYER).unwrap();
    assert_eq!((cmd.verb, cmd.slot), (Some(examine()), None));
    app.world_mut().write_message(cmd);
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(app.world().resource::<Seen>().0.last().map(|a| a.verb), Some(Some(examine().0)));
}

#[test]
fn an_owned_target_holds_its_commit_verb_on_the_secondary() {
    let mut app = app();
    app.world_mut().resource_mut::<InteractionCommits>().0.set(sleep(), sf_interaction::Commit::IfOwned);
    let owner = Some(ChangeOwner::Actor(ActorKey(9)));
    app.world_mut().resource_mut::<ChangeOwners>().insert(BED, ChangeOwnership { owner, home: None });
    let m = GestureModes::default();
    keys(&mut app, &[(BED, 1.0)], Button::IDLE, Button::PRESS, m);
    let s = state(&app, P1);
    assert_eq!(s.slots(), PromptSlots { primary: Some(1), secondary: Some(0), secondary_commit: true, list: true });
    assert_eq!(s.gesture(), None, "a press starts the ring");
    for _ in 1..30 {
        keys(&mut app, &[(BED, 1.0)], Button::IDLE, Button::HELD, m);
    }
    assert_eq!(state(&app, P1).commit_progress(), Some(0.5));
    let mut fired = Vec::new();
    for _ in 30..60 {
        keys(&mut app, &[(BED, 1.0)], Button::IDLE, Button::HELD, m);
        fired.extend(state(&app, P1).gesture_command(P1, PLAYER).and_then(|c| c.verb));
    }
    assert_eq!(fired, [sleep()], "once, at 1 s");
    assert_eq!(state(&app, P1).commit_progress(), None);
    // A crime system's own answer beats the bare owner: a member's bed is no offence, and per player.
    app.insert_resource(TakeOffences([(P2, BED)].into()));
    tick(&mut app, vec![candidates(P1, &[(BED, 1.0)], false), candidates(P2, &[(BED, 1.0)], false)]);
    assert_eq!((state(&app, P1).owned(), state(&app, P1).slots().secondary_commit), (false, false));
    assert_eq!((state(&app, P2).owned(), state(&app, P2).slots().secondary_commit), (true, true));
}

#[test]
fn a_toggled_list_keeps_the_target_frozen_with_the_key_up() {
    let mut app = app();
    let m = GestureModes { list: ListMode::Toggle, ..GestureModes::default() };
    keys(&mut app, &[(BED, 1.0)], Button::TAP, Button::IDLE, m);
    assert!(state(&app, P1).list_open());
    for _ in 0..30 {
        keys(&mut app, &[(CHAIR, 5.0), (BED, 1.0)], Button::IDLE, Button::IDLE, m);
        assert_eq!(state(&app, P1).target(), Some(BED));
    }
    keys(&mut app, &[(CHAIR, 5.0), (BED, 1.0)], Button::TAP, Button::IDLE, m);
    assert_eq!(state(&app, P1).gesture(), Some(Gesture::List(0)), "the primary was highlighted");
}

#[test]
fn a_def_less_target_runs_its_primary_use_on_a_tap() {
    let mut app = app();
    keys(&mut app, &[(DOOR, 1.0)], Button::TAP, Button::IDLE, GestureModes::default());
    let cmd = state(&app, P1).gesture_command(P1, PLAYER).unwrap();
    assert_eq!((cmd.target, cmd.verb), (DOOR, None));
}

/// One tick of P1's keys on def-less `DOOR` with class verbs `take` and `carry` (IN-CARRY-KEYS).
fn class_keys(app: &mut App, use_btn: Button, secondary_btn: Button) -> FocusState {
    let input = GestureInput { use_btn, secondary_btn, ..GestureInput::default() };
    let (take, carry) = (TagId::of("take"), TagId::of("carry"));
    app.world_mut().write_message(InteractInput { player: P1, input, class_verb: Some(take), class_second: Some(carry) });
    tick(app, vec![candidates(P1, &[(DOOR, 1.0)], use_btn.down)]);
    state(app, P1)
}

#[test]
fn a_def_less_second_class_verb_takes_the_key_its_first_leaves() {
    let carry = Some(TagId::of("carry"));
    let mut app = app();
    let s = class_keys(&mut app, Button::IDLE, Button::PRESS);
    assert_eq!(s.slots(), PromptSlots { primary: Some(0), secondary: Some(1), secondary_commit: false, list: false });
    assert_eq!(s.class_second(), carry);
    assert_eq!(s.gesture_command(P1, PLAYER).map(|c| (c.target, c.verb)), Some((DOOR, carry)), "Q carries");
    let s = class_keys(&mut app, Button::TAP, Button::IDLE);
    assert_eq!(s.gesture_command(P1, PLAYER).map(|c| c.verb), Some(None), "E takes: the primary use");
    // Owned: Take is held on Q, Carry moves to E (moving is not taking).
    app.world_mut().resource_mut::<InteractionCommits>().0.set(TagId::of("take"), sf_interaction::Commit::IfOwned);
    let owner = Some(ChangeOwner::Actor(ActorKey(9)));
    app.world_mut().resource_mut::<ChangeOwners>().insert(DOOR, ChangeOwnership { owner, home: None });
    let s = class_keys(&mut app, Button::TAP, Button::IDLE);
    assert_eq!(s.slots(), PromptSlots { primary: Some(1), secondary: Some(0), secondary_commit: true, list: false });
    assert_eq!(s.gesture_command(P1, PLAYER).map(|c| c.verb), Some(carry), "E carries an owned item");
}

#[test]
fn two_players_focus_independently() {
    let mut app = app();
    tick(&mut app, vec![candidates(P2, &[(CHAIR, 1.0)], false), candidates(P1, &[(BED, 1.0)], false)]);
    assert_eq!(state(&app, P1).target(), Some(BED));
    assert_eq!(state(&app, P2).target(), Some(CHAIR));
    // P2 holds on the chair while a better bed shows; P1 swaps to the chair freely.
    for _ in 0..params().focus_switch_ticks() {
        tick(
            &mut app,
            vec![candidates(P1, &[(CHAIR, 5.0), (BED, 1.0)], false), candidates(P2, &[(BED, 5.0), (CHAIR, 1.0)], true)],
        );
    }
    assert_eq!(state(&app, P1).target(), Some(CHAIR));
    assert_eq!(state(&app, P2).target(), Some(CHAIR));
    // No message for P2 keeps it untouched; P1's empty list clears only P1.
    tick(&mut app, vec![candidates(P1, &[], false)]);
    assert_eq!(state(&app, P1).target(), None);
    assert_eq!(state(&app, P2).target(), Some(CHAIR));
    assert_eq!(verbs(&app, P2), vec![sit()]);
}

#[test]
fn a_target_without_a_def_offers_no_verbs_and_activates_its_primary_use() {
    let mut app = app();
    tick(&mut app, vec![candidates(P1, &[(DOOR, 1.0)], false)]);
    let s = state(&app, P1);
    assert_eq!(s.target(), Some(DOOR));
    assert!(s.verbs().is_empty());
    assert_eq!(s.command(P1, PLAYER, Some(0)), None);
    let cmd = s.command(P1, PLAYER, None).unwrap();
    assert_eq!((cmd.target, cmd.verb, cmd.slot), (DOOR, None, None));
    app.world_mut().write_message(cmd);
    app.world_mut().run_schedule(FixedUpdate);
    let a = Activated { target: Handle(DOOR.0), actor: PLAYER, verb: None };
    assert_eq!(app.world().resource::<Seen>().0, vec![a]);
}

#[test]
fn the_command_is_the_best_verb_or_the_hold_list_choice_and_passes_validation() {
    let mut app = app();
    tick(&mut app, vec![candidates(P1, &[(BED, 1.0)], false)]);
    let s = state(&app, P1);
    assert_eq!(state(&app, P2).command(P2, PLAYER, None), None, "no focus, no command");
    let best = s.command(P1, PLAYER, None).unwrap();
    assert_eq!((best.user, best.target, best.verb, best.slot, best.priority), (P1, BED, Some(sleep()), Some(0), 30));
    let listed = s.command(P1, PLAYER, Some(1)).unwrap();
    assert_eq!((listed.verb, listed.slot), (Some(examine()), None));
    assert_eq!(s.command(P1, PLAYER, Some(2)), None);
    app.world_mut().write_message(best);
    app.world_mut().write_message(listed);
    app.world_mut().run_schedule(FixedUpdate);
    let verbs: Vec<Option<u32>> = app.world().resource::<Seen>().0.iter().map(|a| a.verb).collect();
    let mut expect = vec![Some(sleep().0), Some(examine().0)];
    expect.sort_unstable();
    assert_eq!(verbs, expect);
}

/// BG-344: a player whose body is down (its current move an `Owner::Physics` one: knocked down, a physics layer holding
/// it) is offered nothing, whatever its candidates; back on its feet, the same candidates focus again.
#[test]
fn a_player_whose_body_is_down_is_offered_nothing() {
    use sf_action::{ActionState, CharacterId, CharacterParams, Origin, RuleKey, RuleSetBuilder, SlotInfo, SlotTable};
    use sf_action_bevy::{ActionCharacter, ActionRules};
    let mut app = app();
    let down = r#"[(id: "down", kind: Forced, category: Forced, slots: ["down"], owner: Physics, exits: [(on: HandBack, to: Rule("up"))]),
        (id: "up", kind: Forced, category: Forced, slots: ["up"])]"#;
    let mut b = RuleSetBuilder::new();
    b.add_ron(&Origin::Framework, &sf_action::BASE_RULES).add_ron(&Origin::Mod("test".into()), down);
    let slots = SlotTable::new().with("down", SlotInfo::looping()).with("up", SlotInfo::once(0.5));
    app.insert_resource(ActionRules { rules: b.build().expect("rules"), slots: Box::new(slots) });
    let user = InteractionUser { user: P1, actor: PLAYER, priority: 30, tags: SmallVec::new() };
    let downed = ActionState::new(RuleKey::of("down"));
    let body = app.world_mut().spawn((user, ActionCharacter::new(CharacterId(1), downed, CharacterParams::default()))).id();
    tick(&mut app, vec![candidates(P1, &[(BED, 1.0)], false)]);
    assert_eq!(state(&app, P1).target(), None, "down: no target");
    assert!(verbs(&app, P1).is_empty(), "down: no verbs");
    app.world_mut().get_mut::<ActionCharacter>(body).unwrap().state = ActionState::new(RuleKey::of("loco"));
    tick(&mut app, vec![candidates(P1, &[(BED, 1.0)], false)]);
    assert_eq!(state(&app, P1).target(), Some(BED), "on its feet: focused");
    assert!(!verbs(&app, P1).is_empty(), "on its feet: verbs");
}
