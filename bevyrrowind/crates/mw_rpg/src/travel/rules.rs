//! The fare and hours formula as `sf_travel` rules (travel-adapter.md "Rules by id"): `mw.services.travel`'s
//! [`travel_price`] over the distances the framework measured, registered by id. The kinds say which id each route uses
//! (`mw.travel.kind` rows); nothing here names a kind.
//!
//! A rule is a plain function, so its inputs come from the buyer view by the stat ids of [`stat`] (the adapter's buyer
//! fills them: the barter terms of the provider and the buyer, the three GMSTs, the follower pricing option).

use sf_travel::{BuyerView, PriceCtx, TimeCtx, TravelRoute, TravelRules};

use crate::services::{BarterTerms, FollowerPricing, PartyTerms, TravelIn, travel_price};
use super::TAG_PROVIDER_INTERIOR;

/// The fare (all kinds): `mw.services.travel`'s price.
pub const RULE_PRICE: &str = "mw.travel.price";
/// Morrowind's trip time: `mw.services.travel`'s hours, in game hours.
pub const RULE_TIME_CLASSIC: &str = "mw.travel.time.classic";
/// No time passes (guides).
pub const RULE_TIME_NONE: &str = "mw.travel.time.none";

/// Stat ids the rules read from the [`BuyerView`].
pub mod stat {
    pub const DISPOSITION: &str = "mw.barter.disposition";
    /// 1 when the provider is a creature.
    pub const MERCHANT_CREATURE: &str = "mw.barter.merchant_creature";
    pub const PC_MERCANTILE: &str = "mw.barter.pc.mercantile";
    pub const PC_LUCK: &str = "mw.barter.pc.luck";
    pub const PC_PERSONALITY: &str = "mw.barter.pc.personality";
    pub const PC_FATIGUE_TERM: &str = "mw.barter.pc.fatigue_term";
    pub const NPC_MERCANTILE: &str = "mw.barter.npc.mercantile";
    pub const NPC_LUCK: &str = "mw.barter.npc.luck";
    pub const NPC_PERSONALITY: &str = "mw.barter.npc.personality";
    pub const NPC_FATIGUE_TERM: &str = "mw.barter.npc.fatigue_term";
    /// `fTravelMult`.
    pub const TRAVEL_MULT: &str = "mw.gmst.fTravelMult";
    /// `fTravelTimeMult`.
    pub const TRAVEL_TIME_MULT: &str = "mw.gmst.fTravelTimeMult";
    /// `fMagesGuildTravel`.
    pub const MAGES_GUILD_TRAVEL: &str = "mw.gmst.fMagesGuildTravel";
    /// 1 for [`FollowerPricing::Vanilla`], else `OpenMw`.
    pub const FOLLOWER_PRICING_VANILLA: &str = "mw.travel.follower_pricing_vanilla";
}

/// Morrowind units per metre (`mw_world::convert::UNIT_METERS_F64` inverted: 64 units per 0.9144 m).
const UNITS_PER_M: f64 = 64.0 / 0.9144;

/// Registers the rules by id.
pub fn register(rules: &mut TravelRules) {
    rules.register_price(RULE_PRICE, price);
    rules.register_time(RULE_TIME_CLASSIC, time_classic);
    rules.register_time(RULE_TIME_NONE, time_none);
}

/// The formula's input for one leg: the player at the origin, the destination `d3` away (`d2` of it flat).
fn input(route: &TravelRoute, d3_m: f32, d2_m: f32, followers: u32, buyer: &dyn BuyerView) -> TravelIn {
    #[allow(clippy::cast_possible_truncation, reason = "the formula reads f32 terms")]
    let s = |id: &str| buyer.stat(id) as f32;
    #[allow(clippy::cast_possible_truncation, reason = "units fit f32 by orders of magnitude")]
    let (flat, up) = {
        let (d3, d2) = (f64::from(d3_m) * UNITS_PER_M, f64::from(d2_m) * UNITS_PER_M);
        (d2 as f32, (d3 * d3 - d2 * d2).max(0.0).sqrt() as f32)
    };
    let party = |m, l, p, f| PartyTerms { mercantile: s(m), luck: s(l), personality: s(p), fatigue_term: s(f) };
    TravelIn {
        terms: BarterTerms {
            merchant_is_creature: buyer.stat(stat::MERCHANT_CREATURE) != 0.0,
            #[allow(clippy::cast_possible_truncation, reason = "a clamped 0..=100 disposition")]
            disposition: buyer.stat(stat::DISPOSITION) as i32,
            pc: party(stat::PC_MERCANTILE, stat::PC_LUCK, stat::PC_PERSONALITY, stat::PC_FATIGUE_TERM),
            npc: party(stat::NPC_MERCANTILE, stat::NPC_LUCK, stat::NPC_PERSONALITY, stat::NPC_FATIGUE_TERM),
        },
        provider_interior: route.tags.iter().any(|t| t.as_str() == TAG_PROVIDER_INTERIOR),
        player_pos: [0.0; 3],
        dest_pos: [flat, 0.0, up],
        followers,
        follower_pricing: if buyer.stat(stat::FOLLOWER_PRICING_VANILLA) == 0.0 {
            FollowerPricing::OpenMw
        } else {
            FollowerPricing::Vanilla
        },
        travel_mult: s(stat::TRAVEL_MULT),
        travel_time_mult: s(stat::TRAVEL_TIME_MULT),
        #[allow(clippy::cast_possible_truncation, reason = "`getInteger()` of the float GMST")]
        mages_guild_travel: buyer.stat(stat::MAGES_GUILD_TRAVEL) as i32,
    }
}

fn price(c: &PriceCtx<'_>) -> i64 {
    i64::from(travel_price(&input(c.route, c.dist3d_m, c.dist2d_m, c.followers, c.buyer)).price)
}

fn time_classic(c: &TimeCtx<'_>) -> u64 {
    let hours = travel_price(&input(c.route, c.dist3d_m, c.dist2d_m, 0, c.buyer)).hours;
    u64::try_from(hours).unwrap_or(0) * 3_600_000
}

fn time_none(_: &TimeCtx<'_>) -> u64 {
    0
}
