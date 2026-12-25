//! Hit feel (C29, `docs/specs/combat-hit-feel.md`): one lookup per landed hit in a content table
//! keyed by (weight class, tier, material). The hit-stop half is gameplay timing
//! ([`HitFeelTable::hit_stop`]: class and tier only, never the material, so every peer agrees);
//! the rest (trauma, first-person kick, sound and VFX tags, rumble) is presentation that never
//! feeds gameplay.
//!
//! Lookup order, first match wins: `(class, tier, material)`, `(class, tier, *)`,
//! `(*, tier, material)`, `(*, tier, *)`, then the built-in values of the tier. A matched row
//! overrides only the fields it sets; the rest come from the first match among the rows without a tier
//! (the same order), then stay built-in. `Additive` reads the `Small`
//! built-ins, `Knockdown` and `Death` the `Large` ones.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_action::TagId;
use sf_tunables::{Def, Net, Source, Unit, def};

use crate::react::Tier;

/// Built-in weight class tags (`HitFeelTable` reads their stop weights; any other class weighs 1).
pub const LIGHT: TagId = TagId::of("light");
pub const MEDIUM: TagId = TagId::of("medium");
pub const HEAVY: TagId = TagId::of("heavy");
pub const UNARMED: TagId = TagId::of("unarmed");
/// The default material of a struck body.
pub const FLESH: TagId = TagId::of("flesh");
/// The built-in sound and VFX tag (the content resolves it with the material).
pub const HIT: TagId = TagId::of("hit");

pub const STOP_SMALL: Def<f32> = def!(float "combat.feel.stop.small" = 0.045)
    .range(0.0, 0.3)
    .unit(Unit::Seconds)
    .help("Hit-stop hold of a Small (and Additive) hit by a medium weapon, both sides")
    .net(Net::Gameplay);
pub const STOP_MEDIUM: Def<f32> = def!(float "combat.feel.stop.medium" = 0.06)
    .range(0.0, 0.3)
    .unit(Unit::Seconds)
    .help("Hit-stop hold of a Medium hit by a medium weapon, both sides")
    .source(Source::Owner("CB-1: the 0.06 s hold on the light chain"))
    .net(Net::Gameplay);
pub const STOP_LARGE: Def<f32> = def!(float "combat.feel.stop.large" = 0.09)
    .range(0.0, 0.3)
    .unit(Unit::Seconds)
    .help("Hit-stop hold of a Large (and Knockdown, Death) hit by a medium weapon, both sides")
    .net(Net::Gameplay);
pub const WEIGHT_LIGHT: Def<f32> = def!(float "combat.feel.weight.light" = 0.8)
    .range(0.5, 2.0)
    .unit(Unit::Ratio)
    .help("Hit-stop multiplier of the light weight class")
    .net(Net::Gameplay);
pub const WEIGHT_HEAVY: Def<f32> = def!(float "combat.feel.weight.heavy" = 1.3)
    .range(0.5, 2.0)
    .unit(Unit::Ratio)
    .help("Hit-stop multiplier of the heavy weight class")
    .net(Net::Gameplay);
pub const WEIGHT_UNARMED: Def<f32> = def!(float "combat.feel.weight.unarmed" = 0.7)
    .range(0.5, 2.0)
    .unit(Unit::Ratio)
    .help("Hit-stop multiplier of the unarmed weight class")
    .net(Net::Gameplay);
pub const GUARDED_SCALE: Def<f32> = def!(float "combat.feel.guarded_scale" = 0.8)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Hit-stop multiplier of a guarded hit")
    .source(Source::Reference(
        "Smash 4 1.1.0: shielded hitlag x0.8 (ssbwiki Hitlag)",
    ))
    .net(Net::Gameplay);
pub const STOP_MAX: Def<f32> = def!(float "combat.feel.stop_max_s" = 0.15)
    .range(0.0, 0.5)
    .unit(Unit::Seconds)
    .help("Longest hit-stop hold, after the weight and guard scales")
    .net(Net::Gameplay);
// Guess, in degrees: the shake peaks at trauma² x 2 degrees of yaw and pitch, 3 of roll (`sf_camera::ShakeParams`). 0.10 was 0.02 and
// 0.03 degrees: half a pixel of 1440 over a 60 degree view, not to be seen. 0.16 is 0.051 and 0.077: a good pixel, for 0.1 s
// (it decays 1.6 per second). Medium 0.18 is 0.065 and 0.097, Large 0.30 is 0.18 and 0.27.
pub const TRAUMA_SMALL: Def<f32> = def!(float "combat.feel.trauma.small" = 0.16)
    .range(0.0, 1.0)
    .help("Camera trauma a Small hit adds for the attacking player")
    .net(Net::Presentation);
pub const TRAUMA_MEDIUM: Def<f32> = def!(float "combat.feel.trauma.medium" = 0.18)
    .range(0.0, 1.0)
    .help("Camera trauma a Medium hit adds for the attacking player")
    .net(Net::Presentation);
pub const TRAUMA_LARGE: Def<f32> = def!(float "combat.feel.trauma.large" = 0.30)
    .range(0.0, 1.0)
    .help("Camera trauma a Large hit adds for the attacking player")
    .net(Net::Presentation);
pub const DEFENDER_SCALE: Def<f32> = def!(float "combat.feel.trauma.defender_scale" = 1.5)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("Camera trauma of the struck player, times the attacker's")
    .net(Net::Presentation);
pub const KICK_DEG: Def<f32> = def!(float "combat.feel.kick.deg" = 1.2)
    .range(0.0, 5.0)
    .unit(Unit::Degrees)
    .help(
        "First-person attacker's pitch-up view kick on a Medium hit (other tiers scale as trauma)",
    )
    .net(Net::Presentation);
pub const KICK_S: Def<f32> = def!(float "combat.feel.kick.s" = 0.12)
    .range(0.0, 0.5)
    .unit(Unit::Seconds)
    .help("First-person view kick's return time")
    .net(Net::Presentation);
pub const RUMBLE_STRONG: Def<f32> = def!(float "combat.feel.rumble.strong" = 0.4)
    .range(0.0, 1.0)
    .help("Gamepad strong motor on a Medium hit (other tiers scale as trauma)")
    .net(Net::Presentation);
pub const RUMBLE_WEAK: Def<f32> = def!(float "combat.feel.rumble.weak" = 0.25)
    .range(0.0, 1.0)
    .help("Gamepad weak motor on a Medium hit (other tiers scale as trauma)")
    .net(Net::Presentation);
pub const ENABLED: Def<bool> = def!(bool "combat.feel.enabled" = true)
    .help("Hit feel presentation (camera trauma, view kick, cues, rumble); the hit-stop always runs")
    .source(Source::Industry("hit-stop, shake and rumble on every landed hit (combat-hit-feel.md)"))
    .net(Net::Presentation);
pub const RUMBLE_S: Def<f32> = def!(float "combat.feel.rumble.s" = 0.12)
    .range(0.0, 0.5)
    .unit(Unit::Seconds)
    .help("Gamepad rumble length of a hit")
    .net(Net::Presentation);

pub const RUMBLE_ON: Def<bool> = def!(bool "combat.feel.rumble.enabled" = true)
    .help("The controller rumbles: on hits, a heavy body's roll, a hard landing")
    .net(Net::Presentation);
pub const THUD_STRONG: Def<f32> = def!(float "combat.feel.thud.strong" = 0.7)
    .range(0.0, 1.0)
    .help("Gamepad strong motor when the body hits the ground full weight (a move's `thuds` scale it)")
    .net(Net::Presentation);
pub const THUD_WEAK: Def<f32> = def!(float "combat.feel.thud.weak" = 0.3)
    .range(0.0, 1.0)
    .help("Gamepad weak motor when the body hits the ground full weight")
    .net(Net::Presentation);
pub const THUD_S: Def<f32> = def!(float "combat.feel.thud.s" = 0.18)
    .range(0.0, 0.6)
    .unit(Unit::Seconds)
    .help("Gamepad rumble length when the body hits the ground")
    .net(Net::Presentation);
pub const THUD_FALL_MPS: Def<f32> = def!(float "combat.feel.thud.fall_mps" = 9.0)
    .range(0.0, 40.0)
    .help("Fall speed (m/s) from which a landing rumbles, full weight at twice it (a plain jump lands at 6)")
    .net(Net::Presentation);

/// The body's thud on the player's gamepads, and whether they rumble at all ([`RUMBLE_ON`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThudTuning {
    pub on: bool,
    pub rumble: Rumble,
    pub fall_mps: f32,
}

impl Default for ThudTuning {
    fn default() -> Self {
        Self::from_values(RUMBLE_ON.default_value(), Def::default_value)
    }
}

impl ThudTuning {
    /// From the tunables' live values.
    pub fn from_values(on: bool, read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self { on, rumble: Rumble { strong: read(&THUD_STRONG), weak: read(&THUD_WEAK), secs: read(&THUD_S) }, fall_mps: read(&THUD_FALL_MPS) }
    }

    /// The rumble of a thud `hard` (0..1); `None`: nothing to feel.
    #[must_use]
    pub fn thud(&self, hard: f32) -> Option<Rumble> {
        let r = Rumble { strong: self.rumble.strong * hard, weak: self.rumble.weak * hard, secs: self.rumble.secs };
        (self.on && r.secs > 0.0 && (r.strong > 0.0 || r.weak > 0.0)).then_some(r)
    }

    /// How hard a landing at `speed` m/s down is: 0 below `fall_mps`, half at it, 1 at twice it.
    #[must_use]
    pub fn landing(&self, speed: f32) -> f32 {
        if speed < self.fall_mps || speed <= 0.0 { 0.0 } else { (0.5 * speed / self.fall_mps.max(0.1)).min(1.0) }
    }
}

/// A gamepad rumble: motor intensities 0..1 and its length.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rumble {
    pub strong: f32,
    pub weak: f32,
    pub secs: f32,
}

/// What one landed hit feels like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HitFeel {
    /// Gameplay: hit-stop hold, s, both sides, before an authored row `stop` and the guard scale
    /// ([`HitFeelTable::hit_stop`] gives the hold actually used).
    pub stop_s: f32,
    /// Camera trauma for the attacking player.
    pub trauma_attacker: f32,
    /// Camera trauma for the struck player.
    pub trauma_defender: f32,
    /// First-person attacker: pitch-up view kick, degrees, and its return time.
    pub kick_deg: f32,
    pub kick_s: f32,
    /// The sounds, all at once: their tag ([`HitFeelTable::sound_names`]).
    pub sound: Option<TagId>,
    pub vfx: Option<TagId>,
    pub rumble: Rumble,
}

/// The table's built-in values (every field a tunable, `combat.feel.*`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FeelTuning {
    /// Medium-class hold by value tier (Small, Medium, Large), s.
    pub stop: [f32; 3],
    pub weight_light: f32,
    pub weight_heavy: f32,
    pub weight_unarmed: f32,
    pub guarded_scale: f32,
    pub stop_max_s: f32,
    /// Attacker trauma by value tier (Small, Medium, Large).
    pub trauma: [f32; 3],
    pub defender_scale: f32,
    /// Medium-tier kick; other tiers scale as trauma.
    pub kick_deg: f32,
    pub kick_s: f32,
    /// Medium-tier rumble; other tiers scale the motors as trauma.
    pub rumble: Rumble,
}

impl Default for FeelTuning {
    fn default() -> Self {
        Self::from_values(Def::default_value)
    }
}

impl FeelTuning {
    /// From the tunables' live values.
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self {
            stop: [read(&STOP_SMALL), read(&STOP_MEDIUM), read(&STOP_LARGE)],
            weight_light: read(&WEIGHT_LIGHT),
            weight_heavy: read(&WEIGHT_HEAVY),
            weight_unarmed: read(&WEIGHT_UNARMED),
            guarded_scale: read(&GUARDED_SCALE),
            stop_max_s: read(&STOP_MAX),
            trauma: [read(&TRAUMA_SMALL), read(&TRAUMA_MEDIUM), read(&TRAUMA_LARGE)],
            defender_scale: read(&DEFENDER_SCALE),
            kick_deg: read(&KICK_DEG),
            kick_s: read(&KICK_S),
            rumble: Rumble { strong: read(&RUMBLE_STRONG), weak: read(&RUMBLE_WEAK), secs: read(&RUMBLE_S) },
        }
    }
}

/// A row's overrides, as authored (`None` keeps the built-in value).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FeelPatch {
    pub stop_s: Option<f32>,
    pub trauma_attacker: Option<f32>,
    pub trauma_defender: Option<f32>,
    pub kick_deg: Option<f32>,
    pub kick_s: Option<f32>,
    /// Sound cues, played together (layers: the armour, the wound); an empty list: silent.
    pub sound: Option<Vec<String>>,
    pub vfx: Option<String>,
    pub rumble: Option<Rumble>,
}

/// The record kind of a [`HitFeelRowDef`], for a host that keeps its rows as records (any record id).
pub const HIT_FEEL_KIND: &str = "sf.combat.hit_feel";

fn any() -> String {
    "*".into()
}

/// One authored row: `class` and `material` are tags or `"*"` (left out: `"*"`); `tier` left out: every tier, under the
/// rows that name one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HitFeelRowDef {
    #[serde(default = "any")]
    pub class: String,
    #[serde(default)]
    pub tier: Option<Tier>,
    #[serde(default = "any")]
    pub material: String,
    #[serde(default)]
    pub feel: FeelPatch,
}

/// A hit feel file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HitFeelDef {
    pub tuning: FeelTuning,
    pub rows: Vec<HitFeelRowDef>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Patch {
    stop_s: Option<f32>,
    trauma_attacker: Option<f32>,
    trauma_defender: Option<f32>,
    kick_deg: Option<f32>,
    kick_s: Option<f32>,
    sound: Option<TagId>,
    vfx: Option<TagId>,
    rumble: Option<Rumble>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Row {
    class: Option<TagId>,
    tier: Option<Tier>,
    material: Option<TagId>,
    patch: Patch,
}

/// The compiled hit feel table (content-loaded beside the moveset sheets).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HitFeelTable {
    pub tuning: FeelTuning,
    rows: Vec<Row>,
    /// The `vfx` words of the rows, by their tag.
    vfx: BTreeMap<TagId, String>,
    /// The `sound` lists of the rows, by their tag ([`sounds_tag`]).
    sounds: BTreeMap<TagId, Vec<String>>,
}

/// The tag of a list of sounds, in its order.
fn sounds_tag(names: &[String]) -> TagId {
    TagId::of(&names.join("\n"))
}

fn key(s: &str) -> Option<TagId> {
    (s != "*").then(|| TagId::of(s))
}

/// Value tier: `Additive` and `Small` 0, `Medium` 1, `Large`, `Knockdown`, `Death` 2.
fn value_tier(t: Tier) -> usize {
    match t {
        Tier::Additive | Tier::Small => 0,
        Tier::Medium => 1,
        Tier::Large | Tier::Knockdown | Tier::Death => 2,
    }
}

impl HitFeelTable {
    /// Parses and compiles a hit feel file.
    pub fn load(text: &str) -> Result<Self, String> {
        let ron = ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME);
        let def: HitFeelDef = ron.from_str(text).map_err(|e| format!("hit feel: {e}"))?;
        Self::compile(&def)
    }

    /// Compiles rows. A row with a material may not set `stop_s` (the gameplay half never reads
    /// the material); two rows with one key are an error.
    pub fn compile(def: &HitFeelDef) -> Result<Self, String> {
        let mut table = Self { tuning: def.tuning, ..Self::default() };
        def.rows.iter().try_for_each(|r| table.add(r))?;
        Ok(table)
    }

    /// Adds one row.
    ///
    /// # Errors
    /// As [`Self::compile`]; the table stays as it was.
    pub fn add(&mut self, r: &HitFeelRowDef) -> Result<(), String> {
        let (class, material) = (key(&r.class), key(&r.material));
        if material.is_some() && r.feel.stop_s.is_some() {
            return Err(format!(
                "hit feel ({}, {:?}, {}): a material row may not set stop_s",
                r.class, r.tier, r.material
            ));
        }
        if self
            .rows
            .iter()
            .any(|o| (o.class, o.tier, o.material) == (class, r.tier, material))
        {
            return Err(format!(
                "hit feel ({}, {:?}, {}): duplicate row",
                r.class, r.tier, r.material
            ));
        }
        let f = &r.feel;
        if let Some(vfx) = &f.vfx {
            self.vfx.insert(TagId::of(vfx), vfx.clone());
        }
        if let Some(sound) = &f.sound {
            self.sounds.insert(sounds_tag(sound), sound.clone());
        }
        self.rows.push(Row {
            class,
            tier: r.tier,
            material,
            patch: Patch {
                stop_s: f.stop_s,
                trauma_attacker: f.trauma_attacker,
                trauma_defender: f.trauma_defender,
                kick_deg: f.kick_deg,
                kick_s: f.kick_s,
                sound: f.sound.as_deref().map(sounds_tag),
                vfx: f.vfx.as_deref().map(TagId::of),
                rumble: f.rumble,
            },
        });
        Ok(())
    }

    /// The word a row gave for the `vfx` tag `tag`; `None` for the built-in one.
    pub fn vfx_name(&self, tag: TagId) -> Option<&str> {
        self.vfx.get(&tag).map(String::as_str)
    }

    /// The cues a row gave for the `sound` tag `tag`; none for the built-in one.
    pub fn sound_names(&self, tag: TagId) -> &[String] {
        self.sounds.get(&tag).map_or(&[], Vec::as_slice)
    }

    fn row(&self, class: Option<TagId>, tier: Option<Tier>, material: Option<TagId>) -> Option<&Row> {
        self.rows
            .iter()
            .find(|r| r.class == class && r.tier == tier && r.material == material)
    }

    fn weight(&self, class: TagId) -> f32 {
        match class {
            LIGHT => self.tuning.weight_light,
            HEAVY => self.tuning.weight_heavy,
            UNARMED => self.tuning.weight_unarmed,
            _ => 1.0,
        }
    }

    /// The built-in feel of `(class, tier)`, before any row.
    pub fn builtin(&self, class: TagId, tier: Tier) -> HitFeel {
        let t = &self.tuning;
        let v = value_tier(tier);
        let trauma = t.trauma[v];
        let scale = if t.trauma[1] > 0.0 {
            trauma / t.trauma[1]
        } else {
            1.0
        };
        HitFeel {
            stop_s: t.stop[v] * self.weight(class),
            trauma_attacker: trauma,
            trauma_defender: trauma * t.defender_scale,
            kick_deg: t.kick_deg * scale,
            kick_s: t.kick_s,
            sound: Some(HIT),
            vfx: Some(HIT),
            rumble: Rumble {
                strong: (t.rumble.strong * scale).min(1.0),
                weak: (t.rumble.weak * scale).min(1.0),
                secs: t.rumble.secs,
            },
        }
    }

    /// The table hold of `(class, tier)`, s: the first material-free row (`(class, tier, *)`,
    /// then `(*, tier, *)`) if it sets one, else that of the rows without a tier, else the built-in value. Never reads a
    /// material.
    pub fn stop_s(&self, class: TagId, tier: Tier) -> f32 {
        [Some(tier), None]
            .into_iter()
            .find_map(|t| self.row(Some(class), t, None).or_else(|| self.row(None, t, None))?.patch.stop_s)
            .unwrap_or_else(|| self.builtin(class, tier).stop_s)
    }

    /// The gameplay hold, s: the hit row's authored `stop` if any, else [`Self::stop_s`]; times
    /// `guarded_scale` when guarded; clamped to `0..=stop_max_s`.
    pub fn hit_stop(&self, row_stop: Option<f32>, class: TagId, tier: Tier, guarded: bool) -> f32 {
        let base = row_stop.unwrap_or_else(|| self.stop_s(class, tier));
        let scaled = if guarded {
            base * self.tuning.guarded_scale
        } else {
            base
        };
        scaled.clamp(0.0, self.tuning.stop_max_s.max(0.0))
    }

    /// The full feel of a hit (presentation and the table hold): the built-in values with the
    /// first matching row without a tier over them, and the first with this tier over that.
    pub fn feel(&self, class: TagId, tier: Tier, material: TagId) -> HitFeel {
        let mut f = self.builtin(class, tier);
        f.stop_s = self.stop_s(class, tier);
        for r in [None, Some(tier)].into_iter().filter_map(|t| {
            self.row(Some(class), t, Some(material))
                .or_else(|| self.row(Some(class), t, None))
                .or_else(|| self.row(None, t, Some(material)))
                .or_else(|| self.row(None, t, None))
        }) {
            let p = r.patch;
            f.trauma_attacker = p.trauma_attacker.unwrap_or(f.trauma_attacker);
            f.trauma_defender = p.trauma_defender.unwrap_or(f.trauma_defender);
            f.kick_deg = p.kick_deg.unwrap_or(f.kick_deg);
            f.kick_s = p.kick_s.unwrap_or(f.kick_s);
            f.sound = p.sound.or(f.sound);
            f.vfx = p.vfx.or(f.vfx);
            f.rumble = p.rumble.unwrap_or(f.rumble);
        }
        f
    }
}

#[cfg(test)]
#[allow(clippy::float_cmp)]
mod tests {
    use super::*;

    const TABLE: &str = r#"(
        rows: [
            (class: "heavy", tier: Large, material: "plate", feel: (sound: ["clang"], trauma_attacker: 0.5)),
            (class: "heavy", tier: Large, material: "*", feel: (sound: ["thud"], stop_s: 0.12)),
            (class: "*", tier: Large, material: "plate", feel: (sound: ["ring"])),
            (class: "*", tier: Large, material: "*", feel: (sound: ["any"], stop_s: 0.10)),
        ],
    )"#;

    fn tag(s: &str) -> TagId {
        TagId::of(s)
    }

    #[test]
    fn lookup_walks_the_four_levels_then_builtin() {
        let t = HitFeelTable::load(TABLE).unwrap();
        let (plate, cloth) = (tag("plate"), tag("cloth"));
        // Exact.
        let f = t.feel(HEAVY, Tier::Large, plate);
        assert_eq!((f.sound, f.trauma_attacker), (Some(tag("clang")), 0.5));
        // The exact row sets no stop: the class row's stop still holds (gameplay never reads
        // the material).
        assert_eq!(f.stop_s, 0.12);
        // (class, tier, *).
        let f = t.feel(HEAVY, Tier::Large, cloth);
        assert_eq!(
            (f.sound, f.stop_s, f.trauma_attacker),
            (Some(tag("thud")), 0.12, TRAUMA_LARGE.default_value())
        );
        // (*, tier, material).
        let f = t.feel(LIGHT, Tier::Large, plate);
        assert_eq!((f.sound, f.stop_s), (Some(tag("ring")), 0.10));
        // (*, tier, *).
        let f = t.feel(LIGHT, Tier::Large, cloth);
        assert_eq!((f.sound, f.stop_s), (Some(tag("any")), 0.10));
        // Built-in: no Medium row.
        let f = t.feel(HEAVY, Tier::Medium, plate);
        assert_eq!(f, t.builtin(HEAVY, Tier::Medium));
        assert_eq!(f.sound, Some(HIT));
    }

    /// A row without a tier lies under those with one, field by field; its `vfx` keeps its name.
    #[test]
    fn a_row_without_a_tier_counts_for_all_under_those_with_one() {
        let t = HitFeelTable::load(
            r#"(rows: [
                (material: "plate", feel: (vfx: "made_up", sound: ["tick"])),
                (class: "*", tier: Large, material: "*", feel: (sound: ["boom"])),
                (class: "heavy", feel: (stop_s: 0.11)),
            ])"#,
        )
        .unwrap();
        let of = |tier, material| {
            let f = t.feel(LIGHT, tier, tag(material));
            (f.vfx.and_then(|v| t.vfx_name(v)), f.sound)
        };
        assert_eq!(of(Tier::Small, "plate"), (Some("made_up"), Some(tag("tick"))));
        assert_eq!(of(Tier::Large, "plate"), (Some("made_up"), Some(tag("boom"))));
        assert_eq!(of(Tier::Small, "cloth"), (None, Some(HIT)), "the built-in tag has no name");
        let layers = HitFeelTable::load(r#"(rows: [(material: "zorp", feel: (sound: ["a", "b"])), (material: "mute", feel: (sound: []))])"#).unwrap();
        let heard = |m| layers.feel(LIGHT, Tier::Small, tag(m)).sound.map(|s| layers.sound_names(s).to_vec());
        assert_eq!((heard("zorp"), heard("mute"), heard("no row")), (Some(vec!["a".into(), "b".into()]), Some(vec![]), Some(vec![])));
        assert_eq!((t.stop_s(HEAVY, Tier::Large), t.stop_s(LIGHT, Tier::Small)), (0.11, t.builtin(LIGHT, Tier::Small).stop_s));
    }

    #[test]
    fn builtin_values_by_tier_and_class() {
        let t = HitFeelTable::default();
        let tu = FeelTuning::default();
        assert_eq!(t.builtin(MEDIUM, Tier::Medium).stop_s, 0.06);
        assert_eq!(t.builtin(MEDIUM, Tier::Additive).stop_s, tu.stop[0]);
        assert_eq!(t.builtin(MEDIUM, Tier::Death).stop_s, tu.stop[2]);
        assert_eq!(
            t.builtin(HEAVY, Tier::Medium).stop_s,
            0.06 * tu.weight_heavy
        );
        assert_eq!(
            t.builtin(LIGHT, Tier::Small).stop_s,
            tu.stop[0] * tu.weight_light
        );
        assert_eq!(
            t.builtin(UNARMED, Tier::Large).stop_s,
            tu.stop[2] * tu.weight_unarmed
        );
        assert_eq!(t.builtin(tag("other"), Tier::Small).stop_s, tu.stop[0]);
        let f = t.builtin(MEDIUM, Tier::Large);
        assert_eq!(
            (f.trauma_attacker, f.trauma_defender),
            (tu.trauma[2], tu.trauma[2] * tu.defender_scale)
        );
        assert_eq!(t.builtin(MEDIUM, Tier::Medium).kick_deg, tu.kick_deg);
        assert_eq!(t.builtin(MEDIUM, Tier::Medium).rumble, tu.rumble);
    }

    #[test]
    fn hit_stop_row_wins_then_guard_scale_then_clamp() {
        let t = HitFeelTable::default();
        let tu = t.tuning;
        assert_eq!(t.hit_stop(Some(0.05), HEAVY, Tier::Large, false), 0.05);
        assert_eq!(t.hit_stop(None, MEDIUM, Tier::Medium, false), 0.06);
        assert_eq!(
            t.hit_stop(None, MEDIUM, Tier::Medium, true),
            0.06 * tu.guarded_scale
        );
        assert_eq!(
            t.hit_stop(Some(0.05), MEDIUM, Tier::Small, true),
            0.05 * tu.guarded_scale
        );
        assert_eq!(
            t.hit_stop(Some(0.4), MEDIUM, Tier::Small, false),
            tu.stop_max_s
        );
        assert_eq!(
            t.hit_stop(None, HEAVY, Tier::Death, false),
            (tu.stop[2] * tu.weight_heavy).min(tu.stop_max_s)
        );
        // In ticks: 0.06 s = 4 ticks at 60 Hz.
        assert_eq!(
            crate::HitStop::new(t.hit_stop(None, MEDIUM, Tier::Medium, false), 0.0).hold,
            4
        );
    }

    #[test]
    fn compile_rejects_a_material_stop_and_duplicates() {
        let e = HitFeelTable::load(
            r#"(rows: [(class: "*", tier: Small, material: "plate", feel: (stop_s: 0.1))])"#,
        )
        .unwrap_err();
        assert!(e.contains("may not set stop_s"), "{e}");
        let e = HitFeelTable::load(r#"(rows: [(class: "*", tier: Small, material: "*"), (class: "*", tier: Small, material: "*")])"#).unwrap_err();
        assert!(e.contains("duplicate"), "{e}");
    }
}

#[cfg(test)]
mod thud_tests {
    use super::*;

    #[test]
    fn a_thud_scales_and_obeys_the_switch() {
        let t = ThudTuning::default();
        let (full, light) = (t.thud(1.0).unwrap(), t.thud(0.4).unwrap());
        assert!(full.strong > light.strong && light.strong > 0.0);
        assert_eq!((t.thud(0.0), ThudTuning { on: false, ..t }.thud(1.0)), (None, None));
        assert!(t.landing(6.0) == 0.0 && t.landing(t.fall_mps) >= 0.5 && t.landing(99.0) > 0.99);
    }

    /// A light hit's shake: less than a medium one's, scaled by the player's shake strength and gone with the shake off.
    #[test]
    fn a_light_hits_shake_is_the_least_and_follows_the_comfort_settings() {
        use sf_camera::{ComfortSettings, ShakeParams, TraumaShake};
        let peak = |trauma: f32, comfort: &ComfortSettings| {
            let mut shake = TraumaShake::new(1);
            shake.add(trauma);
            (0..20).map(|_| shake.update(&ShakeParams::default(), comfort, 1.0 / 60.0).to_axis_angle().1.to_degrees()).fold(0.0, f32::max)
        };
        let t = FeelTuning::default().trauma;
        let on = ComfortSettings::default();
        let (light, medium) = (peak(t[0], &on), peak(t[1], &on));
        println!("measurement: light {light} degrees, medium {medium}, before 2026-12-24 {}", peak(0.10, &on));
        assert!(0.0 < light && light < medium, "{light} {medium}");
        let half = peak(t[0], &ComfortSettings { shake_strength: 0.5, ..on });
        assert!((half / light - 0.5).abs() < 0.05, "{half} of {light}");
        assert!(peak(t[0], &ComfortSettings { shake: false, ..on }).abs() < 1e-9);
        assert!(peak(t[0], &ComfortSettings { shake_strength: 0.0, ..on }).abs() < 1e-9);
    }
}
