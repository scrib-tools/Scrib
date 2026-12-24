//! A closed window costs one question a frame (`docs/briefs/lane-answers/D-closed-windows.md`): each group of
//! [`WindowWork`] stands behind one run condition, "open, or asked for", in the place of an early return in each system.
//!
//! What such a condition owes the player:
//! - It reads **every** message type its group reads, all of them on every look ([`came`] with `|`, never `||`). A skipped
//!   system keeps its place in the messages: one the condition missed would reach the next window that opens.
//! - It is looked at once, just before the group's first system. What writes the group's messages comes before the whole
//!   group; one written in its midst would be seen a frame late.
//! - A window whose session and screen can end one without the other is open while there is either.

use bevy_ecs::prelude::*;

/// The systems of one window, those that hear what opens it among them.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum WindowWork {
    Recharge,
    Alchemy,
    SelfRepair,
    Trade,
    ServiceList,
    /// What the player asks of the spell being made; the window itself follows after the services have spoken.
    SpellRequests,
    Spellmaking,
    LevelUp,
    /// What asks for a rest, and its screen's opening; the open screen follows after the input.
    RestAsk,
    Rest,
    /// The use of a book and its page's opening; what the page answers comes after the input.
    ReadAsk,
    Reading,
    /// What an opened page teaches, in the fixed step.
    Teaching,
}

/// Whether messages came since the last look. They are read then.
pub(crate) fn came<M: Message>(messages: &mut MessageReader<M>) -> bool {
    let came = !messages.is_empty();
    messages.clear();
    came
}
