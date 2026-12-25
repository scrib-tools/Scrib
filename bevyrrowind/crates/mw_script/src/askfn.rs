//! Reads and spell-book orders as typed calls: the interpreter decodes them by name once per table and hands each to
//! [`crate::Host::ask`] as an [`AskCall`]. What they mean lives in the host (`mw_rpg`'s game API).
//!
//! Semantics from `OpenMW` (GPL-3.0) at commit `6b464b5f`: `mwscript/statsextensions.cpp` (`OpGetSpell`, `OpAddSpell`,
//! `OpRemoveSpell`, `OpGetRace`, `OpGetDisposition`, `OpGetCommonDisease`, `OpGetBlightDisease`),
//! `mwscript/containerextensions.cpp` (`OpHasItemEquipped`), `mwscript/dialogueextensions.cpp` (`OpSameFaction`,
//! `OpGetFactionReaction`), `mwscript/cellextensions.cpp` (`OpGetInterior`), `components/interpreter/miscopcodes.hpp`
//! (`OpRandom`).

use crate::ast::{Arg, Ident};

/// One of these functions, as the table names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AskFn {
    /// `Random n`: a whole number from 0 up to, not including, `n`.
    Random,
    /// `GetInterior`: 1 while the player is inside.
    Interior,
    /// `GetRace id`: 1 when the target is an NPC of this race.
    Race,
    /// `GetDisposition`: how much the target likes the player; 0 for a creature.
    Disposition,
    /// `SameFaction`: 1 when the player is a member of the target's faction.
    SameFaction,
    /// `GetFactionReaction a b`: what `a` thinks of `b`.
    FactionReaction,
    /// `GetSpell id`: 1 when the target knows it, a disease or an ability too.
    HasSpell,
    AddSpell,
    RemoveSpell,
    /// `GetCommonDisease`: 1 when the target has one.
    CommonDisease,
    /// `GetBlightDisease`: 1 when the target has one.
    BlightDisease,
    /// `HasItemEquipped id`: 1 when the target wears or holds it.
    HasItemEquipped,
}

impl AskFn {
    pub const ALL: [AskFn; 12] = [
        AskFn::Random,
        AskFn::Interior,
        AskFn::Race,
        AskFn::Disposition,
        AskFn::SameFaction,
        AskFn::FactionReaction,
        AskFn::HasSpell,
        AskFn::AddSpell,
        AskFn::RemoveSpell,
        AskFn::CommonDisease,
        AskFn::BlightDisease,
        AskFn::HasItemEquipped,
    ];

    /// The function table's canonical name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            AskFn::Random => "Random",
            AskFn::Interior => "GetInterior",
            AskFn::Race => "GetRace",
            AskFn::Disposition => "GetDisposition",
            AskFn::SameFaction => "SameFaction",
            AskFn::FactionReaction => "GetFactionReaction",
            AskFn::HasSpell => "GetSpell",
            AskFn::AddSpell => "AddSpell",
            AskFn::RemoveSpell => "RemoveSpell",
            AskFn::CommonDisease => "GetCommonDisease",
            AskFn::BlightDisease => "GetBlightDisease",
            AskFn::HasItemEquipped => "HasItemEquipped",
        }
    }

    /// The function of a table name (case-insensitive).
    #[must_use]
    pub fn from_name(name: &str) -> Option<AskFn> {
        AskFn::ALL.into_iter().find(|f| f.name().eq_ignore_ascii_case(name))
    }

    /// It asks about the target; the others are about the player's place, two factions or nothing.
    #[must_use]
    pub const fn on_target(self) -> bool {
        !matches!(self, AskFn::Random | AskFn::Interior | AskFn::FactionReaction)
    }
}

/// One call, arguments evaluated.
#[derive(Clone, Debug, PartialEq)]
pub struct AskCall {
    pub function: AskFn,
    /// The number argument (`Random`), else 0.
    pub value: f64,
    /// The id arguments as written; empty ones where there are fewer.
    pub ids: [Ident; 2],
}

impl AskCall {
    /// `value`: the first argument as a number.
    pub(crate) fn new(function: AskFn, args: &[Arg], value: f64) -> Self {
        let id = |i: usize| match args.get(i) {
            Some(Arg::Id(id)) => id.clone(),
            Some(Arg::Str(s) | Arg::Word(s)) => Ident::new(s),
            _ => Ident::new(""),
        };
        Self { function, value, ids: [id(0), id(1)] }
    }
}
