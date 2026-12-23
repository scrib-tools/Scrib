//! The player's uses of scripted objects: `MWScript`'s `OnActivate`, `Activate` and `ShowRestMenu` in the game
//! (scripting-adapter.md DQ-6, DQ-8; the rules: [`mw_rpg::ActivationFlags`]). [`ScriptUses`] keeps the talks scripts ask
//! for too (`ForceGreeting`, DQ-9; opened by [`super::talk_requests`]).
//!
//! 1. **Press.** In [`ActivationSystems::Handlers`], before locks and ownership judge it, a use by the player whose
//!    object's script takes its uses over leaves the pipeline and waits for that script ([`GlobalScripts`]).
//! 2. **Script.** The next fixed tick runs it: `OnActivate` reads 1.
//! 3. **Result.** Its `Activate` comes back as a [`ScriptActivate`] with the verb the player used, before
//!    [`ActivationSystems::Collect`]: the locks judge it now, then the default runs. Its `ShowRestMenu` opens the rest
//!    screen (`crate::rest`).
//!
//! **Which uses.** The player's only (an NPC's use keeps its default), and only those the original game knows
//! ([`classic_use`]): bashing, snuffing a flame or sitting down on a scripted object is ours, its script never hears it.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::debug;
use mw_interaction::activation::{Classic, ROWS};
use mw_rpg::UseVerb;
use sf_interaction_bevy::sf_interaction::TagId;
use sf_interaction_bevy::{ActivationSystems, PendingUses, ScriptActivate};
use sf_rpg::ActorKey;
use sf_script_bevy::PLAYER;
use sf_script_bevy::sf_script::Handle;

use super::{GlobalScripts, Rpg};

/// What the scripts of the last ticks asked for, until its systems send it. Only `greetings` is saved.
#[derive(Debug, Default)]
pub(crate) struct ScriptUses {
    /// `Activate`: placement and the verb the player used.
    pub(super) activations: Vec<(u128, UseVerb)>,
    /// `ShowRestMenu`: on a bed or not.
    pub(crate) rest: Option<bool>,
    /// `ForceGreeting`: who waits to talk to the player, in the order asked, each once. Their talk's end takes them out
    /// too.
    pub(super) greetings: Vec<ActorKey>,
}

impl ScriptUses {
    /// `who` wants to talk (`None`: the script named nobody); a script asks every tick until it stops itself.
    pub(super) fn ask_greeting(&mut self, who: Option<ActorKey>) {
        match who {
            Some(who) if self.greetings.contains(&who) => {}
            Some(who) => self.greetings.push(who),
            None => debug!("result scripts: a forced greeting names nobody"),
        }
    }
}

pub(super) fn add(app: &mut App) {
    app.add_message::<ScriptActivate>().add_systems(
        Update,
        (send_script_activates.before(ActivationSystems::Collect), hand_to_scripts.in_set(ActivationSystems::Handlers)),
    );
}

/// A use the original game has: the object's own (`None`), or a verb of a row both have.
fn classic_use(verb: Option<TagId>) -> bool {
    verb.is_none_or(|v| ROWS.iter().any(|r| r.classic == Classic::Same && TagId::of(r.verb) == v))
}

/// Module docs, step 1.
fn hand_to_scripts(scripts: Option<ResMut<GlobalScripts>>, pending: Option<ResMut<PendingUses>>) {
    let (Some(mut scripts), Some(mut pending)) = (scripts, pending) else { return };
    if pending.uses().is_empty() {
        return;
    }
    pending.take_handled(|u| {
        !u.from_script
            && u.activation.actor == PLAYER
            && classic_use(u.verb)
            && scripts.press(u.activation.target.0, u.verb.map(|v| v.0))
    });
}

/// Module docs, step 3.
fn send_script_activates(rpg: Option<ResMut<Rpg>>, mut out: MessageWriter<ScriptActivate>) {
    // `Rpg` counts as changed only when a script asked.
    let Some(mut rpg) = rpg.filter(|r| !r.script_uses.activations.is_empty()) else { return };
    out.write_batch(rpg.script_uses.activations.drain(..).map(|(placement, verb)| ScriptActivate {
        target: Handle(placement),
        actor: PLAYER,
        verb: verb.map(TagId),
    }));
}
