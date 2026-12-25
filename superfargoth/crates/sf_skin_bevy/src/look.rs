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
    #[error("{file}: {error}")]
    Text { file: &'static str, error: ron::error::SpannedError },
    #[error("{file}: {name:?}: {what} is out of its range")]
    Number { file: &'static str, name: String, what: &'static str },
}

/// Looks by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Looks(pub BTreeMap<String, BodyLook>);

impl Looks {
    /// In the VFS and in [`sf_base::FRAMEWORK`].
    pub const PATH: &str = "framework/human/looks.ron";

    pub fn parse(text: &str) -> Result<Self, LooksError> {
        named(Self::PATH, text, BodyLook::fault).map(Self)
    }

    /// The framework's own file from disk. A game reads [`Self::PATH`] through its VFS, where a mod's wins.
    pub fn framework() -> Result<Self, LooksError> {
        Self::parse(&sf_base::FRAMEWORK.read(Self::PATH)?)
    }
}

/// How strongly skin and eyes answer, for all looks at once: times a look's own numbers.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Style {
    pub scatter: f32,
    pub through: f32,
    /// Of the second shine's share.
    pub oil: f32,
    /// Brightness of the iris.
    pub iris: f32,
}

impl Default for Style {
    /// The looks as they are.
    fn default() -> Self {
        Self { scatter: 1.0, through: 1.0, oil: 1.0, iris: 1.0 } // tunables: const (times one: no change)
    }
}

/// Styles by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Styles(pub BTreeMap<String, Style>);

impl Styles {
    /// In the VFS and in [`sf_base::FRAMEWORK`].
    pub const PATH: &str = "framework/human/look_styles.ron";

    pub fn parse(text: &str) -> Result<Self, LooksError> {
        named(Self::PATH, text, Style::fault).map(Self)
    }

    /// The framework's own file from disk, as [`Looks::framework`].
    pub fn framework() -> Result<Self, LooksError> {
        Self::parse(&sf_base::FRAMEWORK.read(Self::PATH)?)
    }
}

impl Style {
    fn fault(&self) -> Option<&'static str> {
        let checks = [("scatter", self.scatter), ("through", self.through), ("oil", self.oil), ("iris", self.iris)];
        // The table of light is made for the scatter, which must be some.
        checks.into_iter().find(|&(what, v)| !(v.is_finite() && (v > 0.0 || v == 0.0 && what != "scatter"))).map(|(what, _)| what)
    }
}

/// A file of rows by name, each of which `fault` finds nothing wrong with.
fn named<T: for<'de> Deserialize<'de>>(file: &'static str, text: &str, fault: impl Fn(&T) -> Option<&'static str>) -> Result<BTreeMap<String, T>, LooksError> {
    let rows: BTreeMap<String, T> = ron::from_str(text).map_err(|error| LooksError::Text { file, error })?;
    match rows.iter().find_map(|(name, row)| fault(row).map(|what| (name.clone(), what))) {
        Some((name, what)) => Err(LooksError::Number { file, name, what }),
        None => Ok(rows),
    }
}

impl BodyLook {
    /// This look in a style; shares and colours end at 1. Hair is the same in all.
    #[must_use]
    pub fn styled(mut self, style: &Style) -> Self {
        match &mut self {
            Self::Skin(s) => {
                s.scatter *= style.scatter;
                s.through.1 = (s.through.1 * style.through).min(1.0);
                s.oil.1 = (s.oil.1 * style.oil).min(1.0);
            }
            Self::Eye(e) => {
                // One factor for all three, so that the colour stays what it is.
                let most = e.iris.into_iter().fold(0.0, f32::max);
                let times = if most > 0.0 { style.iris.min(1.0 / most) } else { 1.0 };
                e.iris = e.iris.map(|c| (c * times).min(1.0));
            }
            Self::Hair(_) => {}
        }
        self
    }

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
