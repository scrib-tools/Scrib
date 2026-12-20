//! When a ready level-up is offered (`superfargoth/docs/specs/stats.md` "Level-up offer"): the rule set
//! (`sf_stats::LevelingModel`) says a level is ready and what it offers; this rule says where the player can take
//! it. Each way in is one data row (a `level.offer.*` tunable, overridable by a mod's `sf.tunable` record and live
//! on the panel), so a game or a player switches between the modern way and the classic one without code:
//!
//! - **Menu** (`level.offer.menu`, default on): while a level is ready the game lists a level-up entry in its menu
//!   and the player opens the screen when they choose (Skyrim, Elden Ring, Baldur's Gate 3, Avowed:
//!   `docs/research/levelup-2026-12-20.md` §2).
//! - **After sleep** (`level.offer.sleep`, default off): a sleep that ends with a level ready opens the screen
//!   (Morrowind / `OpenMW` `waitdialog.cpp` `onWaitingFinished`: the classic way, with the menu off).
//! - **After wait** (`level.offer.wait`, default off): the same for a wait where sleeping is not allowed.
//! - **Asked** ([`OfferTrigger::Asked`]): any other game system (a script's `EnableLevelupMenu`, a shrine, a
//!   trainer) asks for the screen; always offered when a level is ready.
//!
//! The cue (`level.cue`, default on): a quiet persistent mark while a level is ready and one message when it
//! becomes ready (modern games show "ready", none forces a screen at the moment of the raise, research §2).

use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};

const RESEARCH: &str = "docs/research/levelup-2026-12-20.md §2 (Skyrim, Elden Ring, BG3, Avowed: ready shown, screen opened by the player)";
const OPENMW_SLEEP: &str = "OpenMW bbd200c apps/openmw/mwgui/waitdialog.cpp onWaitingFinished: a sleep that ends with the level ready opens the level-up dialog (classic)";

/// `level.offer.menu`: a ready level-up is listed in the game's menu.
pub const OFFER_MENU: Def<bool> = def!(bool "level.offer.menu" = true)
    .help("While a level-up is ready, the menu lists it and the player opens it when they choose (modern; off with sleep on = classic)")
    .source(Source::Reference(RESEARCH))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `level.offer.sleep`: a sleep that ends with a level ready opens the level-up screen.
pub const OFFER_SLEEP: Def<bool> = def!(bool "level.offer.sleep" = false)
    .help("A sleep that ends with a level-up ready opens the level-up screen (classic Morrowind)")
    .source(Source::Reference(OPENMW_SLEEP))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `level.offer.wait`: a wait (no sleep) that ends with a level ready opens the level-up screen.
pub const OFFER_WAIT: Def<bool> = def!(bool "level.offer.wait" = false)
    .help("A wait (no sleep) that ends with a level-up ready opens the level-up screen (OpenMW: sleep only)")
    .source(Source::Reference(OPENMW_SLEEP))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `level.cue`: a ready level-up shows a quiet mark and one message.
pub const CUE: Def<bool> = def!(bool "level.cue" = true)
    .help("While a level-up is ready the HUD shows a small mark, and one message says so when it becomes ready")
    .source(Source::Reference(RESEARCH))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The level-offer tunables (a game's catalog lists them; its level-up host registers them).
pub const TUNABLES: &[&dyn AnyDef] = &[&OFFER_MENU, &OFFER_SLEEP, &OFFER_WAIT, &CUE];

/// What may offer a ready level-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OfferTrigger {
    /// The player opens it from the menu.
    Menu,
    /// A sleep ended.
    Slept,
    /// A wait (no sleep) ended.
    Waited,
    /// Another game system asks (a script, a shrine, a trainer).
    Asked,
}

/// The offer rule: the `level.offer.*` rows and the cue (module docs).
#[allow(clippy::struct_excessive_bools, reason = "independent data switches, one per way in")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelOfferRule {
    pub menu: bool,
    pub sleep: bool,
    pub wait: bool,
    pub cue: bool,
}

impl Default for LevelOfferRule {
    fn default() -> Self {
        Self {
            menu: OFFER_MENU.default_value(),
            sleep: OFFER_SLEEP.default_value(),
            wait: OFFER_WAIT.default_value(),
            cue: CUE.default_value(),
        }
    }
}

impl LevelOfferRule {
    /// This trigger offers a level-up (when one is ready).
    #[must_use]
    pub fn allows(&self, trigger: OfferTrigger) -> bool {
        match trigger {
            OfferTrigger::Menu => self.menu,
            OfferTrigger::Slept => self.sleep,
            OfferTrigger::Waited => self.wait,
            OfferTrigger::Asked => true,
        }
    }

    /// `ready` and this trigger offers it: the screen may open.
    #[must_use]
    pub fn offers(&self, ready: bool, trigger: OfferTrigger) -> bool {
        ready && self.allows(trigger)
    }

    /// The cue shows (a level is ready and the cue is on).
    #[must_use]
    pub fn cue_shown(&self, ready: bool) -> bool {
        ready && self.cue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_offer_modern_default_is_the_menu_and_classic_is_sleep_by_data() {
        let modern = LevelOfferRule::default();
        assert!(modern.offers(true, OfferTrigger::Menu));
        assert!(!modern.offers(true, OfferTrigger::Slept));
        assert!(!modern.offers(true, OfferTrigger::Waited));
        assert!(!modern.offers(false, OfferTrigger::Menu), "nothing is offered before a level is ready");
        let classic = LevelOfferRule { menu: false, sleep: true, ..modern };
        assert!(!classic.offers(true, OfferTrigger::Menu));
        assert!(classic.offers(true, OfferTrigger::Slept));
        assert!(!classic.offers(true, OfferTrigger::Waited));
        assert!(classic.offers(true, OfferTrigger::Asked), "a script's ask works under any rule");
        assert!(modern.cue_shown(true) && !modern.cue_shown(false));
        assert!(!LevelOfferRule { cue: false, ..modern }.cue_shown(true));
    }
}
