//! What foes shout in a fight and on a search (superfargoth/docs/specs/call-outs.md): the engine says when (`sf_ai_bevy::callouts`,
//! the records in `records/callouts.ron`), its bark queue who speaks and with which rule (`sf_rpg::barks`), and the words stand over
//! the speaker's head (`sf_ui_bevy::over_heads`) as long as one reads them. Heard from the head of one to the head of the other.

use std::collections::BTreeMap;
use std::time::Instant;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use sf_action_bevy::{ActionBody, TICK_HZ};
use sf_ai::CalloutDef;
use sf_ai_bevy::callouts::AiCallouts;
use sf_ai_bevy::{AiActor, AiCombatSystems, AiFighterSystems, AiObserver, AiStands};
use sf_controller::{GroundProbe, ProbeQuery};
use sf_coords::WorldPos;
use sf_interaction_bevy::InteractionTick;
use sf_physics::{Layer, PhysicsWorld};
use sf_physics_bevy::Physics;
use sf_records::{RecordDb, RecordId};
use sf_rpg::barks::{BarkBudget, BarkCue, BarkHost, BarkQueue};
use sf_rpg::exchange::{ExchangeRunner, LinePacing, LineTiming};
use sf_rpg::rules::{DialogueTick, secs_to_ticks};
use sf_rpg::{ActorKey, PlayerId};
use sf_ui_bevy::WordsOverHead;
use sf_ui_screens::talk_host::{self, BarkSettings};
use sf_world_bevy::ActiveWorldspace;

use crate::fight::Placed;
use crate::foes::EYES;
use crate::people::Standing;
use crate::talk::{Host, Lines};
use crate::{Creature, Feel, Player, chat};

#[allow(clippy::cast_precision_loss)] // a tick rate
const HZ: f32 = TICK_HZ as f32;
// tunables: const (where the words stand over a head of any height, metres)
const OVER: f32 = 0.3;

/// Whose words are shown, on which body and until when.
#[derive(Resource, Default)]
struct Shown(BTreeMap<ActorKey, (Entity, DialogueTick)>);

/// The call-outs `records` define.
///
/// # Errors
/// A record cannot be meant, or no rule answers what it says; the message names it.
pub(crate) fn read(records: &RecordDb, lines: &Lines) -> Result<AiCallouts, String> {
    let mut callouts = AiCallouts::default();
    if let Some(line) = callouts.read(records).into_iter().next() {
        return Err(line);
    }
    match records.iter::<CalloutDef>().find(|(_, c)| !lines.answers(&c.say)) {
        Some((id, c)) => Err(format!("{id}: no rule's concept is Named(\"{}\")", c.say)),
        None => Ok(callouts),
    }
}

/// Needs the engine's fighters (`foes::add`) and the lines.
pub(crate) fn add(app: &mut App, callouts: AiCallouts) {
    app.insert_resource(callouts).init_resource::<Shown>().add_message::<BarkCue>();
    talk_host::bind_barks(app);
    let queue = BarkQueue::new(app.world().resource::<BarkSettings>().params(HZ));
    app.insert_resource(queue).add_systems(FixedUpdate, shout.after(AiCombatSystems).after(AiFighterSystems).after(chat::go_on));
}

/// Another game goes on: nobody is still saying something, and nothing noticed before is said.
pub(crate) fn reset(world: &mut World) {
    let params = world.resource::<BarkSettings>().params(HZ);
    world.insert_resource(BarkQueue::new(params));
    world.resource_mut::<Messages<BarkCue>>().clear();
    for (_, (body, _)) in std::mem::take(&mut world.resource_mut::<Shown>().0) {
        if let Ok(mut body) = world.get_entity_mut(body) {
            body.remove::<WordsOverHead>();
        }
    }
}

/// One who can say something.
struct Mouth {
    who: RecordId,
    body: Entity,
    head: [f32; 3],
    radius: f32,
    height: f32,
}

type Mouths = (Entity, &'static AiActor, &'static AiObserver, Option<(&'static Placed, &'static ActionBody, &'static Creature)>, Option<(&'static Standing, &'static AiStands)>);

/// Who stands where, and what is solid between them.
#[derive(SystemParam)]
struct Around<'w, 's> {
    mouths: Query<'w, 's, Mouths>,
    players: Query<'w, 's, &'static ActionBody, With<Player>>,
    physics: Res<'w, Physics>,
    active: Res<'w, ActiveWorldspace>,
    feel: Res<'w, Feel>,
}

impl Around<'_, '_> {
    fn look(&self) -> Scene<'_> {
        let over = |feet: WorldPos, up: f32| WorldPos::ORIGIN.delta_f32(feet.offset(Vec3::Y * up)).to_array();
        let mouths = self.mouths.iter().filter_map(|(body, actor, eyes, creature, person)| {
            let (who, feet, radius, height) = match (creature, person) {
                (Some((placed, at, c)), _) => (&placed.1, at.loco.position, c.radius, c.height),
                (None, Some((p, at))) => (&p.id, at.feet, p.person.radius, p.person.height),
                (None, None) => return None,
            };
            Some((actor.0, Mouth { who: who.clone(), body, head: over(feet, eyes.eye_m), radius, height }))
        });
        Scene {
            mouths: mouths.collect(),
            ears: self.players.iter().map(|b| over(b.loco.position, EYES * self.feel.height)).collect(),
            solid: self.active.0.as_ref().and_then(|ws| self.physics.world(ws)),
        }
    }
}

/// [`Around`] at one tick, metres from the world's origin.
struct Scene<'a> {
    mouths: BTreeMap<ActorKey, Mouth>,
    ears: Vec<[f32; 3]>,
    solid: Option<&'a PhysicsWorld>,
}

impl Scene<'_> {
    fn nearest(&self, pos: [f32; 3]) -> Option<(Vec3, f32)> {
        self.ears.iter().map(|e| (Vec3::from(*e), Vec3::from(*e).distance(pos.into()))).min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

impl BarkHost for Scene<'_> {
    fn speaker_base(&self, speaker: ActorKey) -> Option<RecordId> {
        self.mouths.get(&speaker).map(|m| m.who.clone())
    }

    fn position(&self, speaker: ActorKey) -> Option<[f32; 3]> {
        self.mouths.get(&speaker).map(|m| m.head)
    }

    fn nearest_player(&self, pos: [f32; 3]) -> Option<(PlayerId, f32)> {
        self.nearest(pos).map(|(_, far)| (PlayerId::HOST, far))
    }

    fn muffled(&self, pos: [f32; 3]) -> bool {
        let (Some(solid), Some((ear, far))) = (self.solid, self.nearest(pos)) else { return false };
        // A person's own body is solid too.
        let own = self.mouths.values().filter(|m| Vec3::from(m.head) == Vec3::from(pos)).map(|m| m.radius).fold(0.0, f32::max);
        let Some(dir) = (Vec3::from(pos) - ear).try_normalize().filter(|_| far > own) else { return false };
        solid.probe(Layer::STATIC).probe_one(ProbeQuery::ray(WorldPos::ORIGIN.offset(ear), dir, far - own)).is_some()
    }
}

/// Runs the queue, and shows and ends the lines.
#[allow(clippy::too_many_arguments)] // system parameters
fn shout(
    mut commands: Commands,
    tick: Res<InteractionTick>,
    settings: Res<BarkSettings>,
    around: Around,
    mut cues: MessageReader<BarkCue>,
    mut queue: ResMut<BarkQueue>,
    mut shown: ResMut<Shown>,
    mut chats: ResMut<ExchangeRunner>,
    words: Query<(), With<WordsOverHead>>,
    mut host: Host,
) {
    let now = DialogueTick(tick.0.0);
    // The senders count no ticks of the dialogue here.
    for cue in cues.read() {
        queue.push(BarkCue { tick: now, ..cue.clone() });
    }
    if queue.is_idle() {
        return;
    }
    let params = settings.params(HZ);
    if queue.params() != params {
        queue.set_params(params);
    }
    // Read long enough, dead, or another game's.
    shown.0.retain(|speaker, (body, until)| {
        let on = words.contains(*body) && now < *until;
        if !on {
            queue.finished(*speaker);
            if let Ok(mut body) = commands.get_entity(*body) {
                body.remove::<WordsOverHead>();
            }
        }
        on
    });
    let scene = around.look();
    let (lines, cut, broken_off) = host.shout(&mut queue, &scene, BarkBudget::from_params(&params, Instant::now()));
    for (_, (body, _)) in cut.iter().filter_map(|speaker| shown.0.remove_entry(speaker)) {
        commands.entity(body).remove::<WordsOverHead>();
    }
    for speaker in broken_off {
        chats.cancel(speaker);
    }
    for (speaker, text) in lines {
        let Some(mouth) = scene.mouths.get(&speaker) else { continue };
        let chars = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);
        let lasts = LinePacing::defaults().line_s(LineTiming { voice_s: None, chars });
        shown.0.insert(speaker, (mouth.body, DialogueTick(now.0 + u64::from(secs_to_ticks(lasts, HZ)))));
        commands.entity(mouth.body).insert(WordsOverHead { text, above_m: mouth.height + OVER });
    }
}
