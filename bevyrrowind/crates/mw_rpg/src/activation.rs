//! The use of a scripted object, between the player's press and its script (interaction.md "Activation
//! contract", DQ-6): which placements' scripts have taken the default use away, and which uses wait for them.
//!
//! Ported from `OpenMW` `apps/openmw/mwworld/refdata.cpp` `RefData::activate`, `onActivate`, `activateByScript`
//! and `apps/openmw/mwscript/miscextensions.cpp` `OpOnActivate`, `OpActivate` @ 4e718b50:
//! - Reading `OnActivate` answers "used since the last read" and takes the default use away.
//! - A use while it is taken away does nothing by itself: the next read answers 1.
//! - `Activate` gives the default back and runs it if a use waited; on a container or an actor it always runs.
//!
//! **Different on purpose:** `OpenMW` never clears its "a use waits" flag, so after the first use every later
//! `Activate` runs the default again. Here a waiting use runs once.
//!
//! A host calls [`ActivationFlags::press`] for a use, gives the flags to the script tick
//! ([`crate::ScriptHost::with_uses`]) and drops those of scripts that no longer run
//! ([`ActivationFlags::retain`]), or an object whose script failed would never answer again. Never saved.

use std::collections::BTreeMap;

/// The verb a use named (`sf_interaction` tag); `None`: the object's own default use.
pub type UseVerb = Option<u32>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Flags {
    /// The script read `OnActivate` and has not called `Activate` since.
    takes_over: bool,
    /// Used since the last `OnActivate`.
    used: bool,
    /// The use an `Activate` runs.
    waiting: Option<UseVerb>,
}

/// The flags of every placement whose script reads its uses, by placement id (module docs).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActivationFlags(BTreeMap<u128, Flags>);

impl ActivationFlags {
    /// A use of `placement`; `true`: its script answers it, and the default must not run.
    pub fn press(&mut self, placement: u128, verb: UseVerb) -> bool {
        let Some(flags) = self.0.get_mut(&placement).filter(|f| f.takes_over) else { return false };
        flags.used = true;
        flags.waiting = Some(verb);
        true
    }

    /// `OnActivate`.
    pub(crate) fn on_activate(&mut self, placement: u128) -> bool {
        let flags = self.0.entry(placement).or_default();
        flags.takes_over = true;
        std::mem::take(&mut flags.used)
    }

    /// `Activate`: the use that waited.
    pub(crate) fn activate(&mut self, placement: u128) -> Option<UseVerb> {
        self.0.remove(&placement).and_then(|f| f.waiting)
    }

    /// Keeps the flags of the placements `running` holds for.
    pub fn retain(&mut self, mut running: impl FnMut(u128) -> bool) {
        self.0.retain(|&placement, _| running(placement));
    }

    /// Nothing taken away, nothing waiting (a load, a new game).
    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// What a placement's script may do with its uses ([`crate::ScriptHost::with_uses`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UseRule<'a> {
    /// The call of its script that does not run yet ([`mw_script::first_unbound`]). Such a script may stop before
    /// its `Activate`, so its uses keep the default: `OnActivate` reads 0. `None`: it takes its uses over.
    pub blocked: Option<&'a str>,
    /// `Activate` runs the default even when no use waits (`OpenMW`: what has a container store).
    pub always: bool,
}
