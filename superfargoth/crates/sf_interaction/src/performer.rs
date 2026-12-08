//! The performer: who has which part of an actor's body (`interaction-activities.md`, "The performer").
//!
//! A body has five [`Channel`]s. Everything that wants to move it asks the actor's one [`Performer`] ([`Ask`]): the
//! channels it needs, those it keeps from being lent, and how strongly it takes them ([`Strength`]). The host names its
//! parts with an ordered type, the higher the more important. Nothing else says who has the body: a part reads here
//! whether a channel is taken from it ([`Performer::taken`]) and how, whether a channel can be borrowed
//! ([`Performer::lends`]), and whether what runs below has let go ([`Performer::below`]).

use smallvec::SmallVec;

/// One part of a body that a single thing moves at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    /// Root and legs: where it stands, walks or sits.
    Pose,
    HandL,
    HandR,
    Mouth,
    Gaze,
}

/// A set of [`Channel`]s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Channels(u8);

impl Channels {
    pub const NONE: Self = Self(0);
    pub const POSE: Self = Self::of(Channel::Pose);
    pub const HAND_L: Self = Self::of(Channel::HandL);
    pub const HAND_R: Self = Self::of(Channel::HandR);
    pub const HANDS: Self = Self::HAND_L.and(Self::HAND_R);
    pub const MOUTH: Self = Self::of(Channel::Mouth);
    pub const GAZE: Self = Self::of(Channel::Gaze);

    #[must_use]
    pub const fn of(channel: Channel) -> Self {
        Self(1 << channel as u8)
    }

    /// Both sets together.
    #[must_use]
    pub const fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The channels in both sets.
    #[must_use]
    pub const fn common(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    /// `self` when `on`, else none.
    #[must_use]
    pub const fn when(self, on: bool) -> Self {
        if on { self } else { Self::NONE }
    }

    #[must_use]
    pub const fn has(self, channel: Channel) -> bool {
        self.meets(Self::of(channel))
    }

    /// Whether the sets share a channel.
    #[must_use]
    pub const fn meets(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

/// How a part takes channels from those below it, weakest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Strength {
    /// For a moment, where no other part keeps them, above or below: what runs below goes on with the rest and gets them
    /// back, and nothing waits for a borrower. It keeps nothing itself (two borrowers would lock each other out).
    Borrow,
    /// For good: what runs below unwinds politely (puts back, gets up, releases).
    Displace,
    /// At once: what runs below leaves by its urgent way out.
    Abort,
}

/// What a running part wants of the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask {
    pub strength: Strength,
    /// What it moves.
    pub needs: Channels,
    /// What no other part may borrow while it runs (a hand that holds a prop; the pose under a reaching hand).
    pub keeps: Channels,
}

/// One actor's body: the parts that run now, each with its [`Ask`]. `P` orders them, the greatest wins a channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Performer<P> {
    /// Highest part first, one entry a part.
    asks: SmallVec<[(P, Ask); 4]>,
}

impl<P> Default for Performer<P> {
    fn default() -> Self {
        Self { asks: SmallVec::new() }
    }
}

impl<P: Copy + Ord> Performer<P> {
    /// `part` runs and wants `ask` (its last ask is replaced).
    pub fn ask(&mut self, part: P, ask: Ask) {
        match self.asks.binary_search_by(|(p, _)| part.cmp(p)) {
            Ok(i) => self.asks[i].1 = ask,
            Err(i) => self.asks.insert(i, (part, ask)),
        }
    }

    /// `part` let go of everything.
    pub fn release(&mut self, part: P) {
        self.asks.retain(|(p, _)| *p != part);
    }

    /// [`Self::ask`], or [`Self::release`] without one.
    pub fn set(&mut self, part: P, ask: Option<Ask>) {
        match ask {
            Some(ask) => self.ask(part, ask),
            None => self.release(part),
        }
    }

    /// What `part` asks for, while it runs.
    #[must_use]
    pub fn asked(&self, part: P) -> Option<Ask> {
        self.asks.iter().find(|(p, _)| *p == part).map(|(_, a)| *a)
    }

    /// Who moves `channel`: the highest part that needs it. A borrower gets nothing another part keeps.
    #[must_use]
    pub fn driver(&self, channel: Channel) -> Option<P> {
        (0..self.asks.len()).find(|&i| self.gets(i, channel)).map(|i| self.asks[i].0)
    }

    /// Whether nothing moves `channel`.
    #[must_use]
    pub fn free(&self, channel: Channel) -> bool {
        self.driver(channel).is_none()
    }

    /// How strongly `channel` is taken from `part`: by those above it that get it and, while `part` borrows, by those that
    /// keep it, above or below (the strongest of them all).
    #[must_use]
    pub fn taken(&self, part: P, channel: Channel) -> Option<Strength> {
        let borrows = self.asked(part).is_some_and(|a| a.strength == Strength::Borrow);
        let kept = if borrows { self.kept(part, channel) } else { None };
        self.strongest(channel, |p| p > part).max(kept)
    }

    /// How strongly `channel` is held at all: what something with no part of its own (the idle routine) yields to.
    #[must_use]
    pub fn held(&self, channel: Channel) -> Option<Strength> {
        self.strongest(channel, |_| true)
    }

    /// Whether all of `channels` can be lent: nobody keeps one of them.
    #[must_use]
    pub fn lends(&self, channels: Channels) -> bool {
        !self.asks.iter().any(|(_, a)| a.keeps.meets(channels))
    }

    /// [`Self::lends`], but for what `part` keeps.
    #[must_use]
    pub fn lends_beside(&self, part: P, channels: Channels) -> bool {
        !self.asks.iter().any(|(p, a)| *p != part && a.keeps.meets(channels))
    }

    /// Whether a part below `part` still needs one of `channels` and has to unwind first: a borrower just gives them back.
    #[must_use]
    pub fn below(&self, part: P, channels: Channels) -> bool {
        self.asks.iter().any(|(p, a)| *p < part && a.strength != Strength::Borrow && a.needs.meets(channels))
    }

    /// How strong the parts other than `part` are that keep `channel` (the strongest of them).
    fn kept(&self, part: P, channel: Channel) -> Option<Strength> {
        self.asks.iter().filter(|(p, a)| *p != part && a.keeps.has(channel)).map(|(_, a)| a.strength).max()
    }

    fn strongest(&self, channel: Channel, among: impl Fn(P) -> bool) -> Option<Strength> {
        (0..self.asks.len()).filter(|&i| among(self.asks[i].0) && self.gets(i, channel)).map(|i| self.asks[i].1.strength).max()
    }

    /// Whether the ask at `i` gets `channel`, whoever is above it.
    fn gets(&self, i: usize, channel: Channel) -> bool {
        let (part, ask) = self.asks[i];
        ask.needs.has(channel) && (ask.strength != Strength::Borrow || self.kept(part, channel).is_none())
    }
}
