//! What a file says about skin, eyes and hair.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum BodyLook {
    Skin(SkinLook),
    Eye(EyeLook),
    Hair(HairLook),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkinLook {
    pub tone: Option<[f32; 3]>,
    pub roughness: f32,
    /// Times the widths of [`crate::profile`].
    pub scatter: f32,
    /// The second shine: roughness, share.
    pub oil: (f32, f32),
    /// Millimetres, strength.
    pub through: (f32, f32),
    /// To a centimetre, depth.
    pub pores: (f32, f32),
    pub roundness: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EyeLook {
    /// Of the iris, in texture coordinates.
    pub middle: (f32, f32),
    /// Of the iris, in texture coordinates: an eye of any size keeps its look.
    pub radius: f32,
    /// How far the iris lies behind the front of the eye, a share of its radius.
    pub depth: f32,
    pub iris: [f32; 3],
    pub white: [f32; 3],
    /// Share of the iris' radius.
    pub pupil: f32,
    /// The dark ring's share of the iris' radius.
    pub ring: f32,
    pub fibres: f32,
    pub bowl: f32,
    /// 0 dull, 1 a mirror.
    pub wetness: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Along {
    U,
    V,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HairLook {
    pub tone: Option<[f32; 3]>,
    pub along: Along,
    pub roughness: f32,
    pub shifts: (f32, f32),
    pub sharpness: f32,
    pub through: f32,
    pub uneven: f32,
}

#[derive(Debug, thiserror::Error)]
pub enum LooksError {
    #[error(transparent)]
    Missing(#[from] std::io::Error),
    #[error("framework/human/looks.ron: {0}")]
    Text(#[from] ron::error::SpannedError),
    #[error("framework/human/looks.ron: {name:?}: {what} is out of its range")]
    Number { name: String, what: &'static str },
}

/// Looks by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Looks(pub BTreeMap<String, BodyLook>);

impl Looks {
    /// In the VFS and in [`sf_base::FRAMEWORK`].
    pub const PATH: &str = "framework/human/looks.ron";

    pub fn parse(text: &str) -> Result<Self, LooksError> {
        let looks: BTreeMap<String, BodyLook> = ron::from_str(text)?;
        for (name, look) in &looks {
            if let Some(what) = look.fault() {
                return Err(LooksError::Number { name: name.clone(), what });
            }
        }
        Ok(Self(looks))
    }

    /// The framework's own file from disk. A game reads [`Self::PATH`] through its VFS, where a mod's wins.
    pub fn framework() -> Result<Self, LooksError> {
        Self::parse(&sf_base::FRAMEWORK.read(Self::PATH)?)
    }
}

impl BodyLook {
    /// The first value the shader cannot use.
    fn fault(&self) -> Option<&'static str> {
        let share = |v: f32| (0.0..=1.0).contains(&v);
        let colour = |c: [f32; 3]| c.into_iter().all(share);
        let above = |v: f32| v > 0.0 && v.is_finite();
        let checks: Vec<(&'static str, bool)> = match *self {
            Self::Skin(s) => vec![
                ("tone", s.tone.is_none_or(colour)),
                ("roughness", share(s.roughness)),
                ("scatter", above(s.scatter)),
                ("oil", share(s.oil.0) && share(s.oil.1)),
                ("through", above(s.through.0) && share(s.through.1)),
                ("pores", s.pores.0 >= 0.0 && s.pores.0.is_finite() && share(s.pores.1)),
                ("roundness", share(s.roundness)),
            ],
            Self::Eye(e) => vec![
                ("middle", e.middle.0.is_finite() && e.middle.1.is_finite()),
                ("radius", above(e.radius)),
                ("depth", e.depth >= 0.0 && e.depth.is_finite()),
                ("iris", colour(e.iris)),
                ("white", colour(e.white)),
                ("pupil", share(e.pupil)),
                ("ring", above(e.ring) && share(e.ring)),
                ("fibres", share(e.fibres)),
                ("bowl", share(e.bowl)),
                ("wetness", share(e.wetness)),
            ],
            Self::Hair(h) => vec![
                ("tone", h.tone.is_none_or(colour)),
                ("roughness", above(h.roughness) && share(h.roughness)),
                ("shifts", h.shifts.0.abs() <= 1.0 && h.shifts.1.abs() <= 1.0),
                ("sharpness", above(h.sharpness)),
                ("through", share(h.through)),
                ("uneven", share(h.uneven)),
            ],
        };
        checks.into_iter().find(|(_, good)| !good).map(|(what, _)| what)
    }
}
