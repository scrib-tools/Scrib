//! Spells made of words through the player's own cast press, over the shipped file (`base/records/magic_words.ron`).

use bevy_enhanced_input::prelude::ActionEvents;
use mw_player_bevy::combat::ReadiedCast;
use mw_player_bevy::vitals::CombatSheet;
use sf_action::{ActionClass, TagId};
use sf_action_bevy::{ActionBody, PlayerAction};
use sf_combat_bevy::projectile::SfProjectilePlugin;
use sf_combat_bevy::{CastCue, CastMoment};
use sf_controller::{Locomotion, MoverParams};
use sf_coords::WorldPos;
use sf_effects_bevy::sf_effects::EffectOp;
use sf_effects_bevy::{EffectCommand, SourceTableRes};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;
use crate::cast::bolts_tests::Wall;
use crate::cast::readied::{PickSpell, Readied};
use crate::cast::tests::{HERO, app_over, learn, player, stat};
use crate::effects::test_records::words_db;

const SPELLS: [&str; 4] = ["ember_dart", "great_ember", "mending_breath", "ember_ward"];

struct Rig {
    app: App,
    hero: Entity,
    body: Entity,
    rat: Entity,
    button: Entity,
}

fn rig(on: bool, more: &[&str], known: &[&str]) -> Rig {
    let mut app = app_over(words_db(more));
    app.add_plugins((TunablesPlugin, SfProjectilePlugin::<Wall>::default())).init_resource::<Wall>();
    app.insert_resource(sf_world_bevy::ActiveWorldspace(Some(crate::cast::bolts_tests::space("here"))));
    // The game's order of the layers (`mw_player_bevy::vitals`).
    app.configure_sets(FixedUpdate, (StatSystems::Apply.before(CombatSystems::Stats), StatSystems::Combat.after(CombatSystems::Step)));
    for (id, on) in [("magic.words.enabled", on), ("magic.bolt.enabled", true)] {
        app.world_mut().write_message(SetTunable::new(id, on.to_string(), SetBy::Console));
    }
    let hero = player(&mut app);
    let stand = |z| ActionBody::new(Locomotion::new(WorldPos::ORIGIN.offset(bevy_math::Vec3::Z * z), 0.0), MoverParams::default(), WorldPos::ORIGIN);
    let character = |id| {
        let state = sf_action::ActionState::new(sf_action::RuleKey::of("loco"));
        sf_action_bevy::ActionCharacter::new(sf_action::CharacterId(id), state, sf_action::CharacterParams::default())
    };
    let body = app.world_mut().spawn((PlayerBody, character(1), stand(0.0), CombatSheet::of(HERO))).id();
    let rat = app.world_mut().spawn((sf_character_bevy::Character::record("CREA", RecordId::new("rat")), character(2), stand(5.0))).id();
    let button = app.world_mut().spawn((PlayerAction::Button(ActionClass::Cast), ActionEvents::empty())).id();
    app.update();
    app.update();
    let owner = app.world().get::<Stats>(rat).expect("the rat has a sheet").owner;
    app.world_mut().entity_mut(rat).insert(CombatSheet::of(owner));
    let forget = app.world().get::<Effects>(hero).unwrap().book.known().iter().map(|id| EffectOp::Forget { source: id.clone() }).collect();
    app.world_mut().write_message(EffectCommand::new(HERO, forget));
    app.update();
    for spell in known {
        learn(&mut app, spell);
    }
    let mut rig = Rig { app, hero, body, rat, button };
    rig.ticks(3);
    rig
}

impl Rig {
    fn ticks(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
        }
    }

    fn button(&mut self, down: bool) {
        *self.app.world_mut().get_mut::<ActionEvents>(self.button).unwrap() = if down { ActionEvents::FIRE } else { ActionEvents::empty() };
    }

    fn cue(&mut self, at: CastMoment) {
        self.app.world_mut().write_message(CastCue { who: self.body, at });
    }

    /// Readies `spell` in the magic window's way and presses, the button held; whether a cast move would play.
    fn press(&mut self, spell: &str) -> bool {
        self.app.world_mut().write_message(PickSpell(RecordId::new(spell)));
        self.ticks(3);
        let ready = self.variant().is_some() && self.app.world().resource::<Readied>().source == Some(RecordId::new(spell));
        if ready {
            self.button(true);
            self.cue(CastMoment::Start);
            self.ticks(2);
        }
        ready
    }

    fn variant(&self) -> Option<TagId> {
        self.app.world().get::<ReadiedCast>(self.body).unwrap().variant
    }

    fn magicka(&self) -> f32 {
        stat(&self.app, self.hero, "magicka").1
    }

    fn rat_health(&self) -> f32 {
        stat(&self.app, self.rat, "health").1
    }

    fn casting(&self) -> bool {
        self.app.world().get::<Casts>(self.hero).unwrap().clock.is_some()
    }

    /// The rat strikes the player.
    fn hit(&mut self, tier: Tier) {
        let hit = HitLanded {
            attacker: self.rat,
            defender: self.body,
            hit: 0,
            point: WorldPos::ORIGIN,
            kind: TagId::of("slash"),
            tier,
            side: sf_combat::Side::Front,
            guard: GuardResult::Unguarded,
            feel: TagId::of("medium"),
            credit: None,
            damage: sf_combat::Dealt::default(),
            buildup: sf_combat::Dealt::default(),
            push: 0.0,
            raw: 0.0,
            absorbed: 0.0,
            note: None,
            token: None,
        };
        self.app.world_mut().write_message(hit);
    }

    fn struck(&mut self, tier: Tier) {
        self.hit(tier);
        self.ticks(4);
    }
}

/// Every shipped spell goes off through the press and is paid; with the switch off none is offered.
#[test]
fn all_four_go_off_through_the_press_and_with_the_switch_off_none_is_offered() {
    for spell in SPELLS {
        let mut off = rig(false, &[], &[spell]);
        assert!(!off.press(spell) && off.variant().is_none(), "{spell} is offered while off");
        let mut on = rig(true, &[], &[spell]);
        let full = on.magicka();
        assert!(on.press(spell), "{spell} is not offered");
        on.cue(CastMoment::Release);
        on.ticks(120);
        assert!(on.magicka() < full, "{spell} costs nothing");
    }
}

/// The instant one flies at once and burns once, though the move's release comes later; a wound up one leaves after its
/// second and a half, and not when a blow staggers its caster first.
#[test]
fn a_wind_up_leaves_later_and_a_stagger_breaks_it_for_nothing() {
    let mut r = rig(true, &[], &["ember_dart", "great_ember"]);
    let (full, well) = (r.magicka(), r.rat_health());
    r.press("ember_dart");
    let paid = r.magicka();
    assert!(paid < full, "on the press");
    r.cue(CastMoment::Release);
    r.button(false);
    r.ticks(90);
    assert_eq!(r.magicka().to_bits(), paid.to_bits(), "once");
    assert!(r.rat_health() < well, "it burns the rat");

    let mut r = rig(true, &[], &["great_ember"]);
    let paid = r.magicka();
    assert!(r.press("great_ember"));
    r.cue(CastMoment::Release);
    r.button(false);
    r.ticks(60);
    assert!(r.casting() && r.magicka() >= paid && r.variant().is_none(), "it winds up, and a second press gets no move");
    r.struck(Tier::Additive);
    assert!(r.casting(), "a flinch does not break it");
    r.struck(Tier::Small);
    assert!(!r.casting() && r.magicka() >= paid);
    r.press("great_ember");
    r.ticks(100);
    assert!(!r.casting() && r.magicka() < paid);
}

/// A hold pays for every pulse, and ends on letting go and on a blow.
#[test]
fn a_hold_pays_per_pulse_and_ends_on_letting_go_and_on_a_blow() {
    let mut r = rig(true, &[], &["mending_breath"]);
    let full = r.magicka();
    r.press("mending_breath");
    r.ticks(65);
    assert!(r.casting() && (full - r.magicka() - 6.0).abs() < 1e-3, "three pulses of 2, not {}", full - r.magicka());
    r.button(false);
    r.ticks(2);
    let left = r.magicka();
    r.ticks(60);
    assert!(!r.casting() && (r.magicka() - left).abs() < 1e-3);
    r.press("mending_breath");
    assert!(r.casting());
    r.struck(Tier::Additive);
    assert!(!r.casting(), "any harm breaks it");
}

/// The ward burns who strikes its carrier, and nobody without it or with the switch off.
#[test]
fn the_ward_answers_an_attacker() {
    let mut r = rig(true, &[], &["ember_ward"]);
    let well = r.rat_health();
    r.struck(Tier::Small);
    assert!(r.rat_health() >= well, "no ward yet");
    r.press("ember_ward");
    r.struck(Tier::Small);
    let burnt = r.rat_health();
    assert!(burnt < well, "the ward answers");
    r.app.world_mut().write_message(SetTunable::new("magic.words.enabled", "false", SetBy::Console));
    r.ticks(40);
    r.struck(Tier::Small);
    assert!(r.rat_health() >= burnt);
}

/// One more word and one more spell are a file, and survive a spell made in play; an id the game has stays the game's.
#[test]
fn a_second_file_adds_a_word_and_a_spell() {
    let taken = crate::effects::test_records::HEAL_SPELL;
    let file = format!(
        r#"[
        define(kind: "sf.effects.word", id: "frugal", value: (word: Changes(what: [(of: Magnitude, times: 0.5)]), cost_times: 0.6)),
        define(kind: "sf.effects.spell", id: "thrifty_breath", value: (words: ["self", "mend", "frugal"], casting: Instant)),
        define(kind: "sf.effects.spell", id: "{taken}", value: (words: ["self", "mend"])),
    ]"#
    );
    let mut r = rig(true, &[&file], &["thrifty_breath"]);
    let made = tes3::esp::Spell { id: "made".into(), ..Default::default() };
    crate::effects::show_made_spells(r.app.world_mut(), &[(RecordId::new("made"), made)], Vec::new());
    let full = r.magicka();
    assert!(r.press("thrifty_breath"));
    assert!((full - r.magicka() - 1.2).abs() < 1e-3, "costs {}", full - r.magicka());
    let table = &r.app.world().resource::<SourceTableRes>().0;
    assert!(!is_word(table.get(&RecordId::new(taken)).unwrap()) && table.get(&RecordId::new("made")).is_some());
}

/// Death and travel break a cast under way, for nothing; the dead start none.
#[test]
fn death_and_travel_break_a_cast() {
    use sf_stats_bevy::StatCommand;
    use sf_stats_bevy::sf_stats::{CauseKind, StatOp};
    let mut r = rig(true, &[], &["great_ember"]);
    assert!(r.press("great_ember") && r.casting());
    let arrived = TravelArrived {
        traveler: r.body,
        to: sf_world::Location::new(crate::cast::bolts_tests::space("here"), WorldPos::ORIGIN),
        rotation: bevy_math::Quat::IDENTITY,
        reload: false,
    };
    r.app.world_mut().write_message(arrived);
    r.ticks(2);
    assert!(!r.casting(), "it does not travel along");
    let paid = r.magicka();
    assert!(r.press("great_ember") && r.casting());
    let health = r.app.world().resource::<StatTableRes>().0.find("health").unwrap();
    r.app.world_mut().write_message(StatCommand::new(HERO, CauseKind::Debug, vec![StatOp::PoolSetCurrent { pool: health, value: 0.0 }]));
    r.ticks(3);
    assert!(!r.casting(), "the dead cast nothing");
    r.app.world_mut().write_message(CastCommand { caster: HERO, input: CastInput::Press(RecordId::new("great_ember")), target: None });
    r.ticks(100);
    assert!(!r.casting() && r.magicka() >= paid, "nor start anything");
}

/// What a ward releases flies at the attacker, though its carrier looks the other way.
#[test]
fn a_released_bolt_flies_at_the_attacker() {
    let file = r#"[define(kind: "sf.effects.spell", id: "spit_ward", value: (words: ["self", "when_struck", "bolt", "flame"], casting: Instant))]"#;
    let mut r = rig(true, &[file], &["spit_ward"]);
    let away = sf_action::ViewDir { yaw: std::f32::consts::PI, pitch: 0.0 };
    r.app.world_mut().get_mut::<sf_action_bevy::ActionCharacter>(r.body).unwrap().command.view = away;
    assert!(r.press("spit_ward"));
    let well = r.rat_health();
    r.struck(Tier::Small);
    r.ticks(60);
    assert!(r.rat_health() < well);
}

/// A held touch strikes who stands in front at each pulse.
#[test]
fn a_held_touch_follows_a_new_target() {
    let file = r#"[define(kind: "sf.effects.spell", id: "hot_hand", value: (words: ["touch", "flame"], casting: Held(every_s: 0.5, longest_s: 8.0), cost: 1.0))]"#;
    let mut r = rig(true, &[file], &["hot_hand"]);
    assert!(r.press("hot_hand"));
    let well = r.rat_health();
    r.ticks(35);
    assert!(r.casting() && r.rat_health() >= well, "nobody in reach");
    r.app.world_mut().get_mut::<ActionBody>(r.rat).unwrap().loco.position = WorldPos::ORIGIN.offset(bevy_math::Vec3::Z);
    r.ticks(35);
    assert!(r.casting() && r.rat_health() < well);
}

/// `gone`, `aim`, `report_blows`, `let_go`, `tell_broken`.
fn all_five() -> [crate::counts::Watched; 5] {
    use crate::counts::of;
    [of(FixedUpdate, gone), of(FixedUpdate, aim), of(FixedUpdate, report_blows), of(Update, let_go), of(Update, tell_broken)]
}

/// 500 characters at rest start none of the five, whether the switch is on or off; each runs for its own cause and no longer.
#[test]
fn nothing_of_it_runs_without_its_cause() {
    use crate::counts::runs;
    for on in [false, true] {
        let mut r = rig(on, &[], &["great_ember"]);
        for n in 0..500 {
            r.app.world_mut().spawn(Effects::new(StatOwner::Actor(sf_stats_bevy::sf_stats::ActorKey(1_000_000 + n))));
        }
        r.ticks(3);
        assert_eq!(runs(&mut r.app, all_five(), 100), [0; 5], "switch {on}");
        r.hit(Tier::Small);
        assert_eq!(runs(&mut r.app, all_five(), 100), [0, 0, 1, 0, 0], "a blow");
        r.app.world_mut().write_message(arrival(r.body));
        assert_eq!(runs(&mut r.app, all_five(), 100), [1, 0, 0, 0, 0], "an arrival");
    }
    let mut r = rig(true, &[], &["great_ember"]);
    assert!(r.press("great_ember") && r.casting());
    // A second and a half of winding up.
    let [gone, aim, blows, let_go, told] = runs(&mut r.app, all_five(), 200);
    assert_eq!((gone, aim), (90, 90));
    assert_eq!((blows, let_go, told), (0, 200, 1), "the button is held all the time");
    r.button(false);
    assert_eq!(runs(&mut r.app, all_five(), 100), [0, 0, 0, 1, 0]);
}

fn arrival(traveler: Entity) -> TravelArrived {
    let to = sf_world::Location::new(crate::cast::bolts_tests::space("here"), WorldPos::ORIGIN);
    TravelArrived { traveler, to, rotation: bevy_math::Quat::IDENTITY, reload: false }
}

/// The switch goes off in the middle of a cast: it ends there, for nothing.
#[test]
fn the_switch_going_off_breaks_a_cast_under_way() {
    let mut r = rig(true, &[], &["great_ember"]);
    let paid = r.magicka();
    assert!(r.press("great_ember") && r.casting());
    r.app.world_mut().write_message(SetTunable::new("magic.words.enabled", "false", SetBy::Console));
    r.ticks(2);
    assert!(!r.casting());
    r.ticks(100);
    assert!(r.magicka() >= paid);
}

/// An arrival is over for the cast that starts after it, also where a slow frame makes up for several ticks at once.
#[test]
fn an_arrival_before_the_press_breaks_nothing() {
    let mut r = rig(true, &[], &["great_ember"]);
    let paid = r.magicka();
    r.app.insert_resource(bevy_time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(100)));
    r.app.world_mut().write_message(arrival(r.body));
    r.app.world_mut().write_message(CastCommand { caster: HERO, input: CastInput::Press(RecordId::new("great_ember")), target: None });
    r.ticks(1);
    assert!(r.casting(), "the first tick of the frame read the arrival, nobody cast yet");
    r.ticks(20);
    assert!(!r.casting() && r.magicka() < paid, "it went off");
}

/// Made-up reactions over the shipped fire bolt: a body it strikes is told, hurt on its own sheet and slowed.
#[test]
fn a_bolt_of_fire_sets_a_made_up_state_going_on_the_body_it_strikes() {
    const MADE_UP: &str = r#"[
      define(kind: "sf.effects.spell", id: "zz_sting", value: (words: ["self", "flame"], casting: Instant)),
      define(kind: "sf.effects.state", id: "zz_itching", value: (tag: "state.zz_itching", pace: 0.5, pulse: (spell: "zz_sting", every_s: 0.5))),
      define(kind: "sf.effects.reaction", id: "zz_itch", value: (on: ["element.fire"], has: ["body.living"], gives: "zz_itching")),
    ]"#;
    let after = |on: bool| {
        let mut r = rig(true, &[MADE_UP], &["ember_dart"]);
        r.app.world_mut().write_message(SetTunable::new("magic.world.enabled", on.to_string(), SetBy::Console));
        r.ticks(3);
        let carries = |r: &Rig, e: Entity| r.app.world().get::<sf_reactions_bevy::Carrying>(e).is_some_and(|c| !c.states().is_bare());
        assert!(!carries(&r, r.rat));
        assert!(r.press("ember_dart"));
        r.ticks(40);
        assert!(!carries(&r, r.body), "who was not struck");
        let struck = r.rat_health();
        r.ticks(60);
        (carries(&r, r.rat), r.rat_health() < struck, r.app.world().get::<ActionBody>(r.rat).unwrap().params.pace < 1.0)
    };
    assert_eq!((after(true), after(false)), ((true, true, true), (false, false, false)));
}

/// The shipped shapes that strike at once, the rat 5 m ahead: its side is within the breath's 5 m and not within the ring's 4.
#[test]
fn a_shape_strikes_whom_it_reaches_on_the_tick_it_leaves() {
    const SHAPES: [&str; 4] = ["ember_ring", "ember_breath", "ember_ray", "ember_fall"];
    const WIDE_RING: &str = r#"[define(kind: "sf.effects.spell", id: "wide_ring", value: (title: "spell-ember-ring", words: ["around", "flame", "wide"], casting: Instant))]"#;
    for (spell, hurt) in SHAPES.into_iter().zip([false, true, true, true]).chain([("wide_ring", true)]) {
        let mut rig = rig(true, &[WIDE_RING], &[spell]);
        let (well, full, own) = (rig.rat_health(), rig.magicka(), stat(&rig.app, rig.hero, "health").1);
        assert!(rig.press(spell), "{spell} is offered");
        rig.ticks(100);
        assert_eq!(rig.rat_health() < well, hurt, "{spell}");
        assert!(rig.magicka() < full, "{spell} is paid");
        assert_eq!(stat(&rig.app, rig.hero, "health").1.to_bits(), own.to_bits(), "{spell} spares its caster");
        assert!(rig.app.world().resource::<crate::cast::bolts::BoltsInFlight>().is_empty(), "{spell} leaves nothing behind");
    }
}

/// Held, the breath strikes again and again; a wall between shields.
#[test]
fn a_held_breath_strikes_at_every_pulse_and_not_through_a_wall() {
    let lost = |wall: Option<f32>, ticks: usize| {
        let mut rig = rig(true, &[], &["ember_breath"]);
        rig.app.insert_resource(Wall(wall));
        let well = rig.rat_health();
        assert!(rig.press("ember_breath"));
        rig.ticks(ticks);
        well - rig.rat_health()
    };
    let (once, more) = (lost(None, 30), lost(None, 100));
    assert!(once > 0.0 && more > once * 2.0, "{once}, then {more}");
    assert_eq!(lost(Some(2.0), 100).to_bits(), 0.0_f32.to_bits());
}
