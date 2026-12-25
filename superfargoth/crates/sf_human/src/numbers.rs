//! Numbers of a text file that must be in their bounds: a file with `inf` or `NaN` in it is refused where the number stands.

use std::collections::BTreeMap;

use serde::de::Error;
use serde::{Deserialize, Deserializer};

fn from_zero<E: Error>(numbers: &[f32], to: f32, what: &str) -> Result<(), E> {
    if numbers.iter().all(|n| n.is_finite() && (0.0..=to).contains(n)) { Ok(()) } else { Err(E::custom(what)) }
}

/// Two distances, the nearer first.
pub(crate) fn near_far<'de, D: Deserializer<'de>>(d: D) -> Result<(f32, f32), D::Error> {
    let (near, far) = Deserialize::deserialize(d)?;
    from_zero(&[near, far], f32::MAX, "two distances from 0 up")?;
    if near <= far { Ok((near, far)) } else { Err(D::Error::custom("the nearer of two distances comes first")) }
}

/// A linear colour.
pub(crate) fn color<'de, D: Deserializer<'de>>(d: D) -> Result<[f32; 3], D::Error> {
    let color = <[f32; 3]>::deserialize(d)?;
    from_zero(&color, 1.0, "red, green and blue go from 0 to 1")?;
    Ok(color)
}

/// One standard deviation.
pub(crate) fn spread<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    let spread = f32::deserialize(d)?;
    from_zero(&[spread], f32::MAX, "a spread is a number from 0 up")?;
    Ok(spread)
}

/// What a colour is multiplied with, by name.
pub(crate) fn factors<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, [f32; 3]>, D::Error> {
    let all = BTreeMap::<String, [f32; 3]>::deserialize(d)?;
    all.values().try_for_each(|f| from_zero(f, f32::MAX, "a colour's factors are numbers from 0 up"))?;
    Ok(all)
}
