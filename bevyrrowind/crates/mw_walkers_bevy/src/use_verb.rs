//! `AI14h`: the owner's verb that sends an NPC to use the furniture around it
//! (`docs/specs/ai-slots.md` section 1, "Sources"). No Morrowind content asks for a `UseNear`
//! (vanilla `AI_W` uses nothing, and no schedule data ships yet), so the console's
//! `ai.use <tag> [radius]` does: the selected actor (`ai.select`, else the console's clicked
//! reference, as `ai.sendto`) gets a [`DirectiveSource::Script`] [`DirectiveKind::UseNear`] at
//! the spot it stands, wanting slots tagged `<tag>` (a pose family such as `seat`, or a verb
//! such as `sit`) within `radius` metres (default `mw.ai.use_radius_m`), pushed through
//! [`MorrowindPolicy`] as a script wander is. The slot host ([`sf_people_bevy::slot_use`]) then picks,
//! walks, sits and holds the pose.
//!
//! - **Checked first** ([`use_near`]): the actor has a body with an animator in a loaded cell,
//!   the radius is a positive number, and at least one indexed slot tagged `<tag>` within the
//!   radius is one its body can play (its own clip family loops on the body's graph, the pick's
//!   own check); otherwise nothing is pushed and the line says why (how many slots were found,
//!   how many it can play). Taken slots count: a `UseNear` waits and re-picks.
//! - No limit: the use lasts until another directive replaces it (a script, a schedule edge).

use bevy_app::App;
use bevy_ecs::prelude::*;
use mw_ai::MorrowindPolicy;
use sf_ai::{DirectiveId, DirectiveKind, DirectiveSource, DirectiveSpec, GameTime, SlotWant};
use sf_ai_bevy::{AiActor, AiDirectives, AiLogical};
use sf_anim_bevy::Animator;
use sf_console_bevy::ConsoleAppExt;
use sf_console_bevy::sf_console::{ArgKind, CommandSpec, Param};
use sf_controller_bevy::Mover;
use sf_ids::ActorKey;
use sf_interaction_bevy::sf_interaction::{SlotUser, TagFilter, TagId};
use sf_interaction_bevy::{InteractionDefs, InteractionIndex, ObjectUseData};
use sf_sky_bevy::GameClock;
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_world::Location;

use crate::send_to::chosen_actor;
use sf_people_bevy::slot_use::{BodySeats, npc_tags};
use crate::walkers::ActorSpace;

/// The console verb.
pub const COMMAND: &str = "ai.use";

/// `mw.ai.use_radius_m`: the verb's radius when the line gives none.
pub const USE_RADIUS_M: Def<f32> = def!(float "mw.ai.use_radius_m" = 8.0)
    .range(1.0, 50.0)
    .unit(Unit::Meters)
    .help("How far around an NPC `ai.use <tag>` looks for furniture to use when no radius is given (about a room)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// What [`use_near`] found around the actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotCount {
    /// Indexed slots tagged as asked within the radius (taken or not).
    pub found: usize,
    /// Of those, the ones the actor's body can play.
    pub playable: usize,
}

/// Sends `actor` (a spawned body) to use the `tag` slots within `radius_m` of where it stands
/// (module docs): pushes the `UseNear` and answers the console line, or says why nothing was
/// pushed.
pub fn use_near(world: &mut World, actor: ActorKey, tag: &str, radius_m: f32) -> Result<(DirectiveId, SlotCount, String), String> {
    if !(radius_m.is_finite() && radius_m > 0.0) {
        return Err(format!("radius {radius_m}: a positive number of metres"));
    }
    let mut bodies = world.query::<(&AiActor, &ActorSpace, &Mover)>();
    let (place, animator) = bodies
        .iter(world)
        .find(|(a, ..)| a.0 == actor)
        .map(|(_, space, mover)| (Location::new(space.0.clone(), mover.loco.position), mover.animator))
        .ok_or_else(|| format!("actor {}: no body in a loaded cell", sf_ai_bevy::actor_hex(actor)))?;
    let seats = animator
        .and_then(|a| world.get::<Animator>(a))
        .map(BodySeats::of)
        .ok_or("the actor has no animated body (no seat clips to play)")?;
    let index = &world.get_resource::<InteractionIndex>().ok_or("no interaction index in this run")?.0;
    let defs = world.get_resource::<InteractionDefs>().ok_or("no interaction defs in this run")?;
    let want = TagFilter { all: std::iter::once(TagId::of(tag)).collect(), ..TagFilter::default() };
    let tags: Vec<TagId> = npc_tags().collect();
    let user = SlotUser { tags: &tags, need: None };
    let mut count = SlotCount { found: 0, playable: 0 };
    for (slot, _) in index.find_slots(place.pos.to_f64().as_vec3(), radius_m, &want, user, |_| 1.0) {
        count.found += 1;
        let def = defs.get(slot.placement).and_then(|d| d.slots.get(usize::from(slot.slot)));
        let life = world.get_resource::<ObjectUseData>().map(|u| &**u.life());
        if def.is_some_and(|d| seats.plays(d, sf_people_bevy::slot_use::base_of(life, &d.clips.0).map(|b| &**b))) {
            count.playable += 1;
        }
    }
    if count.playable == 0 {
        return Err(format!(
            "no `{tag}` slot within {radius_m} m this NPC can use ({} found, none whose own clips its body plays)",
            count.found
        ));
    }
    let now = world.get_resource::<GameClock>().map_or_else(GameTime::default, |c| GameTime::from(c.now));
    let kind = DirectiveKind::UseNear { place, radius: radius_m, want: SlotWant { all: vec![tag.to_owned()] } };
    let mut events = Vec::new();
    let id = {
        let mut store = world.get_resource_mut::<AiDirectives>().ok_or("no directive store in this run")?;
        let stack = store.get_mut(actor).ok_or("the actor has no directive stack yet")?;
        stack.push(DirectiveSpec::new(kind, DirectiveSource::Script), now, &MorrowindPolicy, &mut events)
    };
    if let Some(mut logical) = world.get_resource_mut::<AiLogical>() {
        logical.wake(actor);
    }
    let text = format!(
        "actor {} uses `{tag}` within {radius_m} m: {} slot(s) it can use ({} found); {} directive(s) cancelled",
        sf_ai_bevy::actor_hex(actor),
        count.playable,
        count.found,
        events.len(),
    );
    Ok((id, count, text))
}

/// The radius when the line gives none: the live `mw.ai.use_radius_m`.
pub fn default_radius(world: &World) -> f32 {
    world
        .get_resource::<sf_tunables_bevy::Tunables>()
        .and_then(|t| t.0.id_of(&USE_RADIUS_M).ok().map(|id| t.0.read(id)))
        .unwrap_or_else(|| USE_RADIUS_M.default_value())
}

/// Registers [`COMMAND`] and [`USE_RADIUS_M`].
pub(crate) fn add(app: &mut App) {
    let _radius = app.add_tunable(&USE_RADIUS_M);
    app.add_console_command(
        CommandSpec::new(COMMAND)
            .help(
                "Sends the selected (or clicked) NPC to use the furniture tagged <tag> (a family such as seat, or a \
                 verb such as sit) within [radius] m of where it stands: a script UseNear",
            )
            .param(Param::new("tag", ArgKind::Str))
            // Any finite number: `use_near` refuses one at or below 0 with its own line.
            .param(Param::new("radius", ArgKind::Float { min: f64::MIN, max: f64::MAX }).optional()),
        |inv| {
            let tag = inv.args.str("tag").unwrap_or_default().trim().to_owned();
            if tag.is_empty() {
                return Err(format!("usage: {COMMAND} <tag> [radius]"));
            }
            #[allow(clippy::cast_possible_truncation, reason = "a console radius in metres")]
            let radius = inv.args.float("radius").map_or_else(|| default_radius(inv.ctx), |r| r as f32);
            let actor = chosen_actor(inv.ctx)?;
            let (_, _, text) = use_near(inv.ctx, actor, &tag, radius)?;
            inv.log.info(&text);
            Ok(())
        },
    );
}
