//! A class's link rules (nav.md "Links") from the moves it has: the envelope comes from the
//! move rules the player's own actions run on (`sf_action`), never from numbers of the navmesh's
//! own; the generator's settings are the `ai.nav.link.*` tunables, read at bake time and part of
//! every tile's key through the class.

use sf_action::{CharacterParams, Launch, ObstacleClass, Owner, Phase, ProbeNeed, RuleSet};
use sf_controller::{ContextParams, MoverParams};
use sf_nav::{AreaId, LinkRules, TraverseEnvelope};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Tunables, Type, Unit, def};

/// `ai.nav.link.enabled`: whether a world bake looks for links at all.
pub const LINK_ENABLED: Def<bool> = def!(bool "ai.nav.link.enabled" = false)
    .help("The world bake finds links (mantle, vault, drop, jump) for the classes that have moves; off until walkers cross them")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Bake);

/// `ai.nav.link.spacing_m`: [`LinkRules::spacing_m`].
pub const LINK_SPACING_M: Def<f64> = def!("ai.nav.link.spacing_m" = 1.0_f64)
    .range(0.1, 10.0)
    .unit(Unit::Meters)
    .help("Distance between the points of a ledge where the bake looks for a link")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Bake);

/// `ai.nav.link.dedupe_m`: [`LinkRules::dedupe_m`].
pub const LINK_DEDUPE_M: Def<f64> = def!("ai.nav.link.dedupe_m" = 0.5_f64)
    .range(0.0, 10.0)
    .unit(Unit::Meters)
    .help("Two links of one kind with both ends this close are one")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Bake);

/// `ai.nav.link.max_per_tile`: [`LinkRules::max_per_tile`].
pub const LINK_MAX_PER_TILE: Def<u32> = def!(count "ai.nav.link.max_per_tile" = 256)
    .range(0, 4096)
    .unit(Unit::Count)
    .help("Most links one navmesh tile keeps (the densest tile of the synthetic town finds 238)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Bake);

/// `ai.nav.link.jump_margin`: share of a running jump's reach a gap link leaves unused.
pub const LINK_JUMP_MARGIN: Def<f64> = def!("ai.nav.link.jump_margin" = 0.2_f64)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Share of a running jump's reach a gap link leaves unused")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Bake);

/// `ai.nav.link.drop_margin`: share of the height of the softest hard landing a drop leaves unused.
pub const LINK_DROP_MARGIN: Def<f64> = def!("ai.nav.link.drop_margin" = 0.05_f64)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Share of the fall that would land hard a drop link stays under")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Bake);

/// The link bake's tunables, for the host to register.
pub const TUNABLES: &[&dyn AnyDef] = &[
    &LINK_ENABLED,
    &LINK_SPACING_M,
    &LINK_DEDUPE_M,
    &LINK_MAX_PER_TILE,
    &LINK_JUMP_MARGIN,
    &LINK_DROP_MARGIN,
];

fn read<T: Type + Sync + for<'a> Type<Read<'a> = T>>(t: &Tunables, d: &Def<T>) -> T {
    t.id_of(d).map_or(d.default_value(), |id| t.read(id))
}

/// Whether the world bake looks for links ([`LINK_ENABLED`]).
pub fn links_enabled(t: &Tunables) -> bool {
    read(t, &LINK_ENABLED)
}

/// The band of a grounded warp move over `class`, in character heights: the lowest and highest
/// top any of them starts at.
fn band(rules: &RuleSet, class: ObstacleClass) -> Option<(f32, f32)> {
    let bands = rules.iter().filter_map(|r| match &r.rule.entry.probe {
        Some(ProbeNeed::Obstacle { classes, height })
            if classes.contains(&class)
                && r.rule.entry.states.contains(&Phase::Grounded)
                && matches!(r.rule.owner, Owner::Warp { .. }) =>
        {
            Some(*height)
        }
        _ => None,
    });
    bands.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// Impact speed from which a landing is the hardest of `rules`' landing bands, m/s. `None` with
/// fewer than two bands: nothing says which landing is hard.
fn hard_landing(rules: &RuleSet) -> Option<f32> {
    let landed = |r: &&sf_action::CompiledRule| r.rule.entry.states.contains(&Phase::Landed);
    let mut bands: Vec<_> = rules
        .iter()
        .filter(landed)
        .filter_map(|r| r.rule.entry.vspeed)
        .collect();
    bands.sort_by(|a, b| a.0.total_cmp(&b.0));
    (bands.len() > 1).then(|| -bands[0].1)
}

/// What a body can cross with the moves of `rules`: the mantles' and the vault's own height bands
/// and the context probe's vault depth and run-out, the fall that still lands softly, and the gap
/// a running jump carries its feet over. A move the rules lack leaves its part at zero.
pub fn traverse_envelope(
    rules: &RuleSet,
    body: &CharacterParams,
    mover: &MoverParams,
    t: &Tunables,
) -> TraverseEnvelope {
    #[allow(clippy::cast_possible_truncation, reason = "a ratio")]
    let kept = |d: &Def<f64>| 1.0 - read(t, d) as f32;
    let (h, ctx) = (body.height, ContextParams::from_mover(mover));
    let mut e = TraverseEnvelope::NONE;
    if let Some((lo, hi)) = band(rules, ObstacleClass::Mantle) {
        e.mantle = (lo * h, (hi * h).min(ctx.mantle_max));
    }
    if let Some((lo, hi)) = band(rules, ObstacleClass::Vault) {
        e.vault = (lo * h, (hi * h).min(ctx.vault_max));
        e.vault_depth = ctx.vault_depth;
        e.vault_room = ctx.vault_room;
    }
    if let Some(v) = hard_landing(rules) {
        e.max_drop = v * v / (2.0 * mover.gravity) * kept(&LINK_DROP_MARGIN);
    }
    let jumps = rules.iter().any(|r| {
        r.rule.launch == Some(Launch::JumpHeight) && r.rule.entry.states.contains(&Phase::Grounded)
    });
    if jumps {
        let rise = body.jump_height * body.normal.jump_scale;
        // Up and down again: v = sqrt(2 g h), t = 2 v / g.
        let airborne = 2.0 * (2.0 * rise / mover.gravity).sqrt();
        let reach = body.gaits.run.forward * body.normal.speed_scale * airborne;
        // It leaves and lands with the whole foot circle on the ground.
        e.max_jump_gap = ((reach - 2.0 * body.radius) * kept(&LINK_JUMP_MARGIN)).max(0.0);
        e.jump_rise = rise;
    }
    e
}

/// A class's link rules: `envelope` with the generator's settings from `t`. Reads no switch:
/// [`links_enabled`] is the world bake's to ask.
pub fn link_rules(t: &Tunables, envelope: TraverseEnvelope, area: AreaId) -> LinkRules {
    #[allow(clippy::cast_possible_truncation, reason = "a few meters")]
    LinkRules {
        envelope,
        spacing_m: read(t, &LINK_SPACING_M) as f32,
        dedupe_m: read(t, &LINK_DEDUPE_M) as f32,
        max_per_tile: read(t, &LINK_MAX_PER_TILE),
        area,
    }
}
