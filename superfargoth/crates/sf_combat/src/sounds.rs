//! What a weapon sounds like in a fight, as data (`docs/specs/combat-hit-feel.md` "Sounds"): record kind [`WEAPON_SOUND_KIND`], one
//! per word the host has for a weapon. A swing plays `swing` as the blade starts to move; a blow that lands plays `hit` on top of
//! what was struck ([`crate::feel::FeelPatch::sound`]). A miss is the swing alone. A wall it meets instead has a [`SurfaceSoundDef`].
//! Presentation: nothing of the fight reads it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_action::TagId;
use sf_tunables::{Def, Net, Source, Unit, def};

pub const ENABLED: Def<bool> = def!(bool "combat.sound.enabled" = true)
    .help("Blows are heard: swings, hits by what is struck and with what, guards, walls")
    .source(Source::Owner("2026-12-24: a player must know when a blow hit"))
    .net(Net::Presentation);
// cost: none (one comparison of two times while a swing runs, on or off; what it adds is the sound itself)
pub const SWING: Def<bool> = def!(bool "combat.sound.swing.enabled" = true)
    .help("A swing is heard before it lands or misses (a miss is the swing alone)")
    .source(Source::Owner("2026-12-24: a hit is to be told from a miss"))
    .net(Net::Presentation);
pub const SWING_LEAD_S: Def<f32> = def!(float "combat.sound.swing.lead_s" = 0.08)
    .range(0.0, 0.5)
    .unit(Unit::Seconds)
    .help("How long before its blade can hit a swing is heard (at most: from the start of its move)")
    .source(Source::Guess)
    .net(Net::Presentation);

/// The switches and the moment of the swing, from the tunables' live values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundTuning {
    pub on: bool,
    pub swing: bool,
    pub swing_lead_s: f32,
}

impl Default for SoundTuning {
    fn default() -> Self {
        Self::from_values(Def::default_value, Def::default_value)
    }
}

impl SoundTuning {
    pub fn from_values(switch: impl Fn(&Def<bool>) -> bool, read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self { on: switch(&ENABLED), swing: switch(&SWING), swing_lead_s: read(&SWING_LEAD_S) }
    }

    /// Whether a swing whose move's clock ran from `from` to `to` this tick is heard now, for a blade that can hit from `hit_s` on.
    #[must_use]
    pub fn heard(&self, hit_s: f32, from: f32, to: f32) -> bool {
        let at = hit_s - self.swing_lead_s;
        self.on && self.swing && to > from && if at > 0.0 { from < at && at <= to } else { from <= 0.0 }
    }
}

/// The record kind of a [`WeaponSoundDef`] (any record id).
pub const WEAPON_SOUND_KIND: &str = "sf.combat.weapon_sound";

fn any() -> String {
    "*".into()
}

/// One weapon's sounds: cues, each list played at once. A field left out is the `"*"` row's, an empty list is silent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeaponSoundDef {
    /// The host's word for the weapon; left out: every one without a row.
    #[serde(default = "any")]
    pub weapon: String,
    #[serde(default)]
    pub swing: Option<Vec<String>>,
    #[serde(default)]
    pub hit: Option<Vec<String>>,
}

/// The record kind of a [`SurfaceSoundDef`]; the record id is the surface's name, `default` every surface without one.
pub const SURFACE_SOUND_KIND: &str = "sf.combat.surface_sound";

/// What a weapon's swing sounds like where it meets one surface: cues, played at once; an empty list is silent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceSoundDef {
    pub hit: Vec<String>,
}

/// The rows by weapon.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WeaponSounds(BTreeMap<TagId, WeaponSoundDef>);

impl WeaponSounds {
    /// Adds one row.
    ///
    /// # Errors
    /// The weapon has one already; the first stays.
    pub fn add(&mut self, row: &WeaponSoundDef) -> Result<(), String> {
        let key = TagId::of(&row.weapon);
        if self.0.contains_key(&key) {
            return Err(format!("weapon sound: a second row for {}", row.weapon));
        }
        self.0.insert(key, row.clone());
        Ok(())
    }

    fn of(&self, weapon: TagId, field: impl Fn(&WeaponSoundDef) -> Option<&Vec<String>>) -> &[String] {
        [weapon, TagId::of("*")].iter().find_map(|w| field(self.0.get(w)?)).map_or(&[], Vec::as_slice)
    }

    #[must_use]
    pub fn swing(&self, weapon: TagId) -> &[String] {
        self.of(weapon, |r| r.swing.as_ref())
    }

    #[must_use]
    pub fn hit(&self, weapon: TagId) -> &[String] {
        self.of(weapon, |r| r.hit.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_weapon_takes_what_its_row_leaves_out_from_the_row_for_all() {
        let row = |weapon: &str, swing: Option<&[&str]>, hit: Option<&[&str]>| {
            let list = |l: Option<&[&str]>| l.map(|l| l.iter().map(|s| (*s).to_owned()).collect());
            WeaponSoundDef { weapon: weapon.into(), swing: list(swing), hit: list(hit) }
        };
        let mut t = WeaponSounds::default();
        t.add(&row("*", Some(&["whoosh"]), None)).unwrap();
        t.add(&row("zorp", None, Some(&["bonk", "ring"]))).unwrap();
        t.add(&row("feather", Some(&[]), None)).unwrap();
        assert!(t.add(&row("zorp", None, None)).is_err());
        let [zorp, feather, other] = ["zorp", "feather", "other"].map(TagId::of);
        assert_eq!((t.swing(zorp), t.hit(zorp)), (&["whoosh".to_owned()][..], &["bonk".to_owned(), "ring".to_owned()][..]));
        assert!(t.swing(feather).is_empty() && t.hit(other).is_empty() && t.swing(other) == ["whoosh"]);
    }

    /// Once per blade, in the tick that comes to its moment; held time (a hit-stop) does not say it again.
    #[test]
    fn a_swing_is_heard_once_before_its_blade_can_hit() {
        let t = SoundTuning { swing_lead_s: 0.1, ..SoundTuning::default() };
        let ticks = |t: SoundTuning, hit_s: f32| (0..60_u8).filter(|i| t.heard(hit_s, f32::from(*i) / 60.0, f32::from(i + 1) / 60.0)).collect::<Vec<_>>();
        assert_eq!(ticks(t, 0.5), [23]);
        assert_eq!(ticks(t, 0.05), [0], "from the start of the move");
        assert!(!t.heard(0.5, 0.4, 0.4));
        assert!(ticks(SoundTuning { on: false, ..t }, 0.5).is_empty() && ticks(SoundTuning { swing: false, ..t }, 0.5).is_empty());
    }
}
