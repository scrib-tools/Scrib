//! Asking the dialogue host to open a conversation, and hearing when it ends (`DQ-15c`,
//! `bevyrrowind/docs/specs/dialogue-crime-hooks.md` "Arrest hand-off"). A system that is not the
//! player's activation (crime's arrest, a script's forced greeting) writes a [`TalkRequest`]; the
//! host opens the window as activation does, so the greeting is the ordinary selection, and
//! answers every request and every conversation it opened with one [`TalkClosed`]: at once with
//! `opened: false` when it cannot open one (a conversation or a menu is already up, an unknown
//! speaker), else when the window closes. The requester learns, for instance, that the player
//! walked away from an arrest without settling it. Game-agnostic; Bevy `Message`s behind `bevy`.

use crate::ids::{ActorKey, PlayerId};

/// Why a conversation was opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TalkCause {
    /// The player activated the speaker (or picked a quick reply that asks for a word).
    Activate,
    /// A guard reached a wanted player: the greeting is the arrest screen.
    Arrest,
    /// A script forced the greeting (`ForceGreeting`; the type is ready, nothing sends it yet).
    Script,
}

/// Open a conversation between `player` and `speaker`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::message::Message))]
pub struct TalkRequest {
    pub speaker: ActorKey,
    pub player: PlayerId,
    pub cause: TalkCause,
}

/// A request the host refused (`opened: false`), or a conversation that ended (`opened: true`,
/// with the cause it was opened for).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::message::Message))]
pub struct TalkClosed {
    pub speaker: ActorKey,
    pub player: PlayerId,
    pub cause: TalkCause,
    pub opened: bool,
}

impl TalkRequest {
    /// The answer to this request when the host cannot honour it.
    #[must_use]
    pub fn refused(&self) -> TalkClosed {
        TalkClosed { speaker: self.speaker, player: self.player, cause: self.cause, opened: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_answers_with_the_request_and_not_opened() {
        let req = TalkRequest { speaker: ActorKey(7), player: PlayerId::HOST, cause: TalkCause::Arrest };
        assert_eq!(req.refused(), TalkClosed { speaker: ActorKey(7), player: PlayerId::HOST, cause: TalkCause::Arrest, opened: false });
    }
}
