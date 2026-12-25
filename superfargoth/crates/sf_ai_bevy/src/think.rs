//! `ai.run [on|off]`: everybody's thinking stops, and goes on again (console.md "AI off"). The command only asks
//! ([`RunAi`]); the next fixed tick turns [`AiThinking`] before any AI system of that tick. Host state, never saved.
//!
//! - **One switch**: every set that senses, decides or steers is in [`AiThinkSystems`], which has the one run condition. A
//!   host puts its own drives there. What carries a body out (animation, physics, death, a link crossing under way) and what
//!   writes orders down (a script's push) stays outside.
//! - **Off, once**: every [`AiActor`]'s [`MoveIntent`] is idle, every fighter's command is empty and its tokens go back, and
//!   who only lines up at a link lets go of it. Fights, goals and paths stay as they are: the AI's clocks stand still too.
//! - **On, once**: what happened meanwhile (blows, noises, notices, world changes) is dropped, not acted on.

use bevy_app::{App, FixedPreUpdate, FixedUpdate};
use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_action::{Command, Tick};
use sf_action_bevy::{ActionCharacter, ActionTick, Operated};
use sf_combat::tokens::{ReleaseReason, TokenRelease};
use sf_combat_bevy::npc::{FighterIntent, NpcBrain, NpcFightSystems, TokenLedger};
use sf_console_bevy::ConsoleAppExt;
use sf_console_bevy::sf_console::{ArgKind, CommandSpec, Param};
use sf_controller_bevy::{Avoider, MoveIntent};
use sf_nav_bevy::NavSystems;

use crate::{AiActor, AiConcernInbox, AiDamaged, AiFleeRequest, AiNoticed, NoiseEvent};

/// Whether anybody thinks (module docs).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiThinking(pub bool);

impl Default for AiThinking {
    fn default() -> Self {
        Self(true)
    }
}

/// Turns [`AiThinking`], from the next fixed tick on.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunAi(pub bool);

/// Everything that senses, decides or steers (module docs). Order nothing against this set: its members keep their own order.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AiThinkSystems;

fn thinks(on: Res<AiThinking>) -> bool {
    on.0
}

/// Adds the switch and its command (called by [`crate::AiPlugin`]; alone, a console knows the word and nobody is there to stop).
pub fn add(app: &mut App) {
    add_switch(app);
    add_command(app);
}

/// The switch without its command: [`RunAi`] turns it (an app without a console).
pub fn add_switch(app: &mut App) {
    app.init_resource::<AiThinking>()
        .add_message::<RunAi>()
        .configure_sets(FixedUpdate, AiThinkSystems.run_if(thinks))
        .configure_sets(FixedUpdate, (NavSystems::Corridor, NpcFightSystems).in_set(AiThinkSystems))
        .add_systems(FixedPreUpdate, (turn, (stand, crate::link_cross::let_go_of_links).run_if(turned_to(false)), forget.run_if(turned_to(true))).chain().run_if(on_message::<RunAi>));
}

fn add_command(app: &mut App) {
    app.add_console_command(
        CommandSpec::new("ai.run")
            .help("Whether anybody thinks: off, everyone stands and no one attacks; on, they go on (not saved); without a word it flips")
            .param(Param::new("on", ArgKind::Bool).optional()),
        |inv| {
            let world = &mut *inv.ctx;
            // The last word asked, a tick may not have turned it yet (two on one line, a paused game).
            let asked = world.resource::<Messages<RunAi>>();
            let asked = asked.get_cursor().read(asked).last().map(|m| m.0);
            let now = asked.unwrap_or_else(|| world.resource::<AiThinking>().0);
            let on = inv.args.flag("on").unwrap_or(!now);
            world.write_message(RunAi(on));
            inv.log.info(if on { "AI: on" } else { "AI: off (nobody thinks, walks or attacks)" });
            Ok(())
        },
    );
}

/// The last word counts; asking for what is so already changes nothing.
fn turn(mut asked: MessageReader<RunAi>, mut on: ResMut<AiThinking>) {
    if let Some(m) = asked.read().last() {
        on.set_if_neq(AiThinking(m.0));
    }
}

/// Whether [`turn`] just turned it to `to`.
fn turned_to(to: bool) -> impl FnMut(Res<AiThinking>, Local<Option<bool>>) -> bool + Clone {
    move |on, mut was| was.replace(on.0).unwrap_or(true) != on.0 && on.0 == to
}

type Fighters = (&'static mut ActionCharacter, &'static mut NpcBrain, &'static mut FighterIntent);

/// Nobody goes on by what it decided last (module docs, "Off, once").
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
fn stand(
    tick: Option<Res<ActionTick>>,
    mut ledger: Option<ResMut<TokenLedger>>,
    mut walkers: Query<(&mut MoveIntent, Option<&mut Avoider>), With<AiActor>>,
    mut fighters: Query<Fighters, Without<Operated>>,
) {
    for (mut intent, avoider) in &mut walkers {
        *intent = MoveIntent::default();
        if let Some(mut a) = avoider {
            a.travel = Vec3::ZERO;
        }
    }
    let now = tick.map_or(Tick(0), |t| t.0);
    for (mut ch, mut brain, mut intent) in &mut fighters {
        if let Some(ledger) = &mut ledger {
            ledger.releases.push(TokenRelease::Fighter { who: ch.id, reason: ReleaseReason::Takeover });
        }
        brain.guarding = None;
        brain.guard_ticks = 0;
        intent.0 = None;
        ch.command = Command::empty(now);
    }
}

/// What was said to nobody (module docs, "On, once").
#[allow(clippy::type_complexity)] // system parameters
fn forget(
    said: (Option<ResMut<Messages<AiDamaged>>>, Option<ResMut<Messages<NoiseEvent>>>, Option<ResMut<Messages<AiNoticed>>>, Option<ResMut<Messages<AiFleeRequest>>>),
    inbox: Option<ResMut<AiConcernInbox>>,
) {
    fn clear<M: Message>(said: Option<ResMut<Messages<M>>>) {
        if let Some(mut m) = said {
            m.clear();
        }
    }
    clear(said.0);
    clear(said.1);
    clear(said.2);
    clear(said.3);
    if let Some(mut inbox) = inbox {
        inbox.0.clear();
    }
}
