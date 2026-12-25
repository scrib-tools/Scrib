//! The ready-made human's tunables.

use sf_tunables::{AnyDef, Def, Effect, FeatureSwitch, Group, Source, def};

/// `character.human.enabled`.
// spec: superfargoth/docs/specs/parametric-human.md
pub const HUMAN_ENABLED: Def<bool> = def!(bool "character.human.enabled" = false)
    .help("People made of the adjustable human are built and shown (off until the owner passed their look and their cost)")
    .source(Source::Guess)
    .group(Group::Characters);

/// The switch of [`HUMAN_ENABLED`].
pub const HUMAN: FeatureSwitch = FeatureSwitch::new(&HUMAN_ENABLED).label("Adjustable human").effect(Effect::Skips).at(file!(), line!());

/// Every tunable of the human.
pub const TUNABLES: &[&dyn AnyDef] = &[&HUMAN_ENABLED];
