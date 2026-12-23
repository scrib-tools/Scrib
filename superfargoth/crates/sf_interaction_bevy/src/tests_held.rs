//! A use that goes on, headless: made-up things to play and a real action body, from an `ActivateCommand` to each way it
//! ends, what the object then offers, and what a save has of it meanwhile.

use bevy_app::Last;
use glam::Vec2;
use sf_action::{ActionClass, Forced, RuleKey};
use sf_action_bevy::ActionCharacter;
use sf_interaction::{TagId, Ttl, UserKey};
use sf_script_bevy::PLAYER;
use sf_script_bevy::sf_script::Handle;

use super::tests_ladder::{Keys, ME, feet as feet_at, frames, rig};
use super::*;

const BOX: PlacementId = PlacementId(91);

/// `hum` goes on until the user does anything; `drone` only until a jump, half a second at most; `hush` stops both.
const RECORDS: &str = r#"[
    define(kind: "sf.interact.verb", id: "hum", value: (label: "Hum", priority: 1)),
    define(kind: "sf.interact.verb", id: "drone", value: (label: "Drone")),
    define(kind: "sf.interact.verb", id: "hush", value: (label: "Hush")),
    define(kind: "sf.interact.def", id: "hum_box", value: (verbs: {
        "hum": (requires: (none: ["humming"])), "drone": (requires: (none: ["humming"])), "hush": (requires: (all: ["humming"])),
    })),
    define(kind: "sf.interact.outcome", id: "hum", value: (verb: "hum", adds: { "humming": UntilRemoved, "warm": UntilRemoved }, held: ())),
    define(kind: "sf.interact.outcome", id: "drone", value: (verb: "drone", adds: { "humming": Secs(0.5) }, held: (until: [Jump]))),
    define(kind: "sf.interact.outcome", id: "hush", value: (verb: "hush", removes: ["humming"])),
]"#;

#[derive(Resource, Default)]
struct Seen {
    asked: Vec<OutcomeRequested>,
    ended: Vec<HeldEnd>,
    saved: Vec<ObjectStatesChanged>,
}

fn see(
    mut seen: ResMut<Seen>,
    mut asked: MessageReader<OutcomeRequested>,
    mut ended: MessageReader<HeldUseEnded>,
    mut saved: MessageReader<ObjectStatesChanged>,
) {
    seen.asked.extend(asked.read().cloned());
    seen.ended.extend(ended.read().map(|e| e.why));
    seen.saved.extend(saved.read().cloned());
}

fn tag(name: &str) -> TagId {
    TagId::of(name)
}

fn use_box(app: &mut App, verb: &str) {
    app.world_mut().write_message(ActivateCommand {
        user: ME,
        actor: PLAYER,
        target: BOX,
        verb: Some(tag(verb)),
        slot: None,
        priority: 200,
        tags: SmallVec::new(),
    });
    frames(app, 3);
}

/// The player used the box with `verb`.
fn using(verb: &str) -> (App, Entity) {
    let (mut app, e) = rig(RECORDS, "hum_box", BOX, 1.0);
    app.init_resource::<Seen>().add_systems(Last, see);
    assert!(app.world().resource::<InteractionData>().issues().is_empty());
    use_box(&mut app, verb);
    (app, e)
}

fn offers(app: &App) -> Vec<TagId> {
    let w = app.world();
    let def = w.resource::<InteractionDefs>().get(BOX).expect("indexed");
    sf_interaction::rank_verbs(def, BOX, w.resource::<InteractionStateTags>().tags(BOX), |_| true).iter().map(|v| v.verb).collect()
}

fn goes_on(app: &App) -> bool {
    app.world().resource::<HeldUses>().of(PLAYER).is_some()
}

/// Nothing of the use is left, and it said `why` once.
fn over(app: &mut App, why: HeldEnd) {
    assert!(!goes_on(app), "{why:?}");
    assert!(app.world().resource::<InteractionObjectStates>().0.is_empty(), "every state it added is gone ({why:?})");
    assert!(app.world().resource::<InteractionStateTags>().tags(BOX).is_empty());
    assert_eq!(std::mem::take(&mut app.world_mut().resource_mut::<Seen>().ended), [why]);
}

fn force(app: &mut App, e: Entity, rule: &str) {
    app.world_mut().get_mut::<ActionCharacter>(e).expect("one").state.forced = Some(Forced { rule: RuleKey::of(rule), side: 0 });
    frames(app, 2);
}

fn jump(app: &mut App) {
    app.world_mut().resource_mut::<Keys>().1 = Some(ActionClass::Jump);
    frames(app, 2);
}

#[test]
fn it_goes_on_until_the_verb_that_stops_it() {
    let (mut app, _) = using("hum");
    frames(&mut app, 600);
    assert_eq!(offers(&app), [tag("hush")]);
    let asked = app.world().resource::<Seen>().asked[0].clone();
    let held = app.world().resource::<HeldUses>().get(asked.held.expect("it goes on")).expect("still").clone();
    assert_eq!((held.actor, held.target, held.verb, held.user), (PLAYER, BOX, tag("hum"), Some(ME)));
    use_box(&mut app, "hush");
    over(&mut app, HeldEnd::Stopped);
    assert_eq!(offers(&app), [tag("hum"), tag("drone")]);
    assert_eq!(app.world().resource::<Seen>().asked[1].held, None, "stopping is an ordinary use");

    use_box(&mut app, "hum");
    assert!(app.world().resource::<HeldUses>().get(held.id).is_none(), "the next one is another");
    assert!(goes_on(&app));
}

#[test]
fn walking_a_jump_a_hit_and_a_knockdown_end_it() {
    let (mut app, _) = using("hum");
    app.world_mut().resource_mut::<Keys>().0 = Vec2::X;
    frames(&mut app, 2);
    over(&mut app, HeldEnd::Moved);

    let (mut app, _) = using("hum");
    jump(&mut app);
    over(&mut app, HeldEnd::Jumped);

    let (mut app, e) = using("hum");
    force(&mut app, e, "hurt");
    over(&mut app, HeldEnd::Hit);

    // The one that only a jump ends goes on through a step and a blow, never on the ground.
    let (mut app, e) = using("drone");
    app.world_mut().resource_mut::<Keys>().0 = Vec2::X;
    frames(&mut app, 3);
    force(&mut app, e, "hurt");
    assert!(goes_on(&app));
    force(&mut app, e, "down");
    over(&mut app, HeldEnd::Down);
}

/// Pressed while walking up to it: the player stops and plays, and the next push ends it.
#[test]
fn the_push_it_began_with_neither_ends_it_nor_walks_away() {
    let (mut app, e) = rig(RECORDS, "hum_box", BOX, 1.0);
    app.init_resource::<Seen>().add_systems(Last, see);
    let feet = |app: &App| feet_at(app, e);
    app.world_mut().resource_mut::<Keys>().0 = Vec2::X;
    frames(&mut app, 30);
    use_box(&mut app, "hum");
    frames(&mut app, 60);
    let stood = feet(&app);
    frames(&mut app, 60);
    assert!(goes_on(&app) && feet(&app).distance(stood) < 0.1, "a second of walking is metres: {stood} -> {}", feet(&app));
    app.world_mut().resource_mut::<Keys>().0 = Vec2::ZERO;
    frames(&mut app, 3);
    assert!(goes_on(&app));
    app.world_mut().resource_mut::<Keys>().0 = Vec2::X;
    frames(&mut app, 2);
    over(&mut app, HeldEnd::Moved);
    frames(&mut app, 30);
    assert!(feet(&app).distance(stood) > 0.3, "and walks");
}

#[test]
fn its_time_its_object_its_user_and_the_world_end_it() {
    let (mut app, _) = using("drone");
    frames(&mut app, 40);
    over(&mut app, HeldEnd::Stopped);

    let (mut app, _) = using("hum");
    app.world_mut().write_message(IndexChange::unload(BOX));
    frames(&mut app, 3);
    over(&mut app, HeldEnd::NoTarget);

    let (mut app, e) = using("hum");
    app.world_mut().despawn(e);
    frames(&mut app, 2);
    over(&mut app, HeldEnd::NoUser);

    let (mut app, _) = using("hum");
    let id = app.world().resource::<HeldUses>().of(PLAYER).expect("one").id;
    forget_world(app.world_mut());
    frames(&mut app, 3);
    assert!(!goes_on(&app) && app.world().resource::<Seen>().ended.is_empty(), "with the world, unsaid");
    assert!(app.world().resource::<HeldUses>().get(id).is_none());
}

/// A second hold of the same object, by someone else, ends the first and is not ended with it.
#[test]
fn a_new_one_takes_the_place_of_the_old() {
    let (mut app, _) = using("hum");
    let other = Handle(77);
    app.world_mut().spawn(InteractionUser { user: UserKey::Player(sf_ids::PlayerKey(2)), actor: other, priority: 1, tags: SmallVec::new() });
    // Stopped and begun again within one frame, before the end was noticed.
    for (actor, verb) in [(PLAYER, "hush"), (other, "hum")] {
        app.world_mut().write_message(ScriptActivate { target: Handle(BOX.0), actor, verb: Some(tag(verb)) });
    }
    frames(&mut app, 3);
    let uses = app.world().resource::<HeldUses>();
    assert_eq!(uses.iter().map(|u| u.actor).collect::<Vec<_>>(), [other]);
    assert_eq!(app.world().resource::<Seen>().ended, [HeldEnd::Replaced]);
    assert_eq!(offers(&app), [tag("hush")]);
}

/// No blob has its states, whenever it is written; one that a plain state was in before keeps that.
#[test]
fn a_save_knows_nothing_of_it() {
    let (mut app, _) = using("hum");
    frames(&mut app, 10);
    let blob = |app: &App| {
        let w = app.world();
        object_blob(BOX, &w.resource::<InteractionObjectStates>().0, &w.resource::<InteractionFire>().0, w.resource::<InteractionTick>().0)
    };
    assert!(blob(&app).is_empty() && app.world().resource::<Seen>().saved.is_empty());
    let params = app.world().resource::<InteractionSettings>().0;
    app.world_mut().resource_mut::<InteractionObjectStates>().0.add(BOX, tag("wet"), Ttl::UntilRemoved, Tick(0), &params);
    frames(&mut app, 3);
    let saved = std::mem::take(&mut app.world_mut().resource_mut::<Seen>().saved);
    assert_eq!(saved.len(), 1);
    let (mut states, mut fire) = (sf_interaction::ObjectStates::new(), sf_interaction::Fire::new());
    assert!(restore_blob(BOX, &saved[0].bytes, &mut states, &mut fire, Tick(0)));
    assert_eq!(states.tags(BOX).as_slice(), [tag("wet")]);
    assert_eq!(blob(&app), saved[0].bytes);
    use_box(&mut app, "hush");
    assert!(app.world().resource::<Seen>().saved.is_empty(), "nor of its end");
}
