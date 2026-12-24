//! Difficulty and assists (combat-difficulty.md, decision 16): one host-wide [`DifficultyRow`] and
//! per-player [`Assists`], read every tick, so a switch at any time changes only numbers.
//!
//! - **Profile**: token counts as offsets on the Normal counts (`combat.npc.tokens.*`), a skill
//!   scale, the rate NPC windups run at, and damage to and by player characters. No rubber-banding
//!   and no health scale. The shipped table (`superfargoth/base/framework/combat/difficulty.ron`: story, normal, hard) is data.
//! - **Assists** (per player): slower windups of NPC moves aimed at that player, wider parry and
//!   perfect-dodge windows, presses latched a little before an `accept` window opens. Their
//!   strengths are the `combat.assist.*` tunables.
//! - Lowering a token cap revokes nothing: holders keep their tokens until their release, and new
//!   grants obey the new cap ([`crate::tokens::step`] reads the caps every tick).

use serde::{Deserialize, Serialize};
use sf_action::{RATE_ONE, TICK_HZ};
use sf_tunables::{Def, Net, Unit, def};

use crate::npc_react::{ReactTuning, effective_skill};
use crate::tokens::{TokenCaps, TokenTuning};

pub const WINDUP_RATE: Def<f32> = def!(float "combat.assist.windup_rate" = 0.7)
    .range(0.5, 1.0)
    .unit(Unit::Ratio)
    .help("Clock rate of an NPC windup aimed at a player with the slow-windups assist")
    .net(Net::Gameplay);
pub const PARRY_SCALE: Def<f32> = def!(float "combat.assist.parry_scale" = 1.5)
    .range(1.0, 3.0)
    .unit(Unit::Ratio)
    .help("Parry window multiplier of a player with the wide-parry assist")
    .net(Net::Gameplay);
pub const PERFECT_DODGE_SCALE: Def<f32> = def!(float "combat.assist.perfect_dodge_scale" = 1.5)
    .range(1.0, 3.0)
    .unit(Unit::Ratio)
    .help("Perfect-dodge window multiplier of a player with the wide-dodge assist")
    .net(Net::Gameplay);
pub const BUFFER_EARLY_S: Def<f32> = def!(float "combat.assist.buffer_early_s" = 0.15)
    .range(0.0, 0.3)
    .unit(Unit::Seconds)
    .help("How early before an accept window a press still latches, with the early-buffer assist")
    .net(Net::Gameplay);
/// The early buffer without the player's option (a test scene's panel, `--set`: those never write the player's settings).
pub const EARLY_BUFFER: Def<bool> = def!(bool "combat.assist.early_buffer.enabled" = false)
    .help("Every player's press just before a swing may take it is kept; off: only with the early-buffer option on")
    .net(Net::Gameplay);

/// The assist strengths.
pub const TUNABLES: [&Def<f32>; 4] = [&WINDUP_RATE, &PARRY_SCALE, &PERFECT_DODGE_SCALE, &BUFFER_EARLY_S];

/// The shipped table's path in the framework's base folder (`superfargoth/base/`).
pub const BUILTIN_PATH: &str = "framework/combat/difficulty.ron";
/// The shipped table's text, read at run time.
static BUILTIN: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| sf_base::FRAMEWORK.text(BUILTIN_PATH));

/// One difficulty profile (host-wide).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DifficultyRow {
    pub id: String,
    /// Offsets on the Normal token counts `(melee, ranged, charged)`, floored at 0.
    pub tokens: (i8, i8, i8),
    /// × the tactics table's skill (clamped 0..1 after).
    pub skill_scale: f32,
    /// The clock rate of an NPC move inside its startup, `(0, 1]`.
    pub startup_rate: f32,
    /// × health damage a player character takes from a non-player.
    pub damage_to_player: f32,
    /// × health damage a player character deals to a non-player.
    pub damage_by_player: f32,
}

impl Default for DifficultyRow {
    fn default() -> Self {
        // tunables: const (the neutral row: unset fields of a content row change nothing)
        Self { id: String::new(), tokens: (0, 0, 0), skill_scale: 1.0, startup_rate: 1.0, damage_to_player: 1.0, damage_by_player: 1.0 }
    }
}

/// The difficulty profiles (content RON, record kind `Difficulty`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DifficultyTable {
    /// The row a missing or unknown id falls back to.
    pub default: String,
    pub rows: Vec<DifficultyRow>,
}

impl DifficultyTable {
    /// Parses and checks a table: at least one row, the default among them, every number finite,
    /// scales ≥ 0, `startup_rate` in `(0, 1]`.
    ///
    /// # Errors
    /// The RON error or the first bad row, as text.
    pub fn from_ron(text: &str) -> Result<Self, String> {
        let t: Self = ron::from_str(text).map_err(|e| e.to_string())?;
        if !t.rows.iter().any(|r| r.id == t.default) {
            return Err(format!("difficulty: default {:?} is not a row", t.default));
        }
        for r in &t.rows {
            let scales = [r.skill_scale, r.damage_to_player, r.damage_by_player];
            if scales.iter().any(|s| !s.is_finite() || *s < 0.0) || !(r.startup_rate > 0.0 && r.startup_rate <= 1.0) {
                return Err(format!("difficulty {}: scales must be finite and >= 0, startup_rate in (0, 1]", r.id));
            }
        }
        Ok(t)
    }

    /// The shipped table (story, normal, hard).
    ///
    /// # Panics
    /// Never: the shipped file is checked by the tests.
    #[must_use]
    pub fn builtin() -> Self {
        Self::from_ron(&BUILTIN).expect("the shipped difficulty table is valid")
    }

    /// The row `id`, else the default row.
    #[must_use]
    pub fn row(&self, id: &str) -> &DifficultyRow {
        let find = |id: &str| self.rows.iter().find(|r| r.id == id);
        // `from_ron` guarantees the default row; a table built in code without one falls to the first.
        find(id).or_else(|| find(&self.default)).unwrap_or(&self.rows[0])
    }
}

/// A player character's assist toggles (settings; never saved in the game).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)] // four independent toggles, one options row each
pub struct Assists {
    pub slow_windups: bool,
    pub wide_parry: bool,
    pub wide_dodge: bool,
    pub early_buffer: bool,
}

/// The assist strengths (tunables above).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssistTuning {
    pub windup_rate: f32,
    pub parry_scale: f32,
    pub perfect_dodge_scale: f32,
    pub buffer_early_s: f32,
}

impl Default for AssistTuning {
    fn default() -> Self {
        Self::from_values(Def::default_value)
    }
}

impl AssistTuning {
    /// From tunable values.
    #[must_use]
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self { windup_rate: read(&WINDUP_RATE), parry_scale: read(&PARRY_SCALE), perfect_dodge_scale: read(&PERFECT_DODGE_SCALE), buffer_early_s: read(&BUFFER_EARLY_S) }
    }
}

/// The token tuning with the row's caps (Normal counts + offsets, floored at 0).
#[must_use]
pub fn token_caps(row: &DifficultyRow, base: &TokenTuning) -> TokenTuning {
    let cap = |n: u8, off: i8| u8::try_from((i16::from(n) + i16::from(off)).clamp(0, i16::from(u8::MAX))).unwrap_or(0);
    let c = base.caps;
    TokenTuning { caps: TokenCaps { melee: cap(c.melee, row.tokens.0), ranged: cap(c.ranged, row.tokens.1), charged: cap(c.charged, row.tokens.2) }, ..*base }
}

/// A fighter's skill under the row: the table's (or `skill.default`) × `skill_scale`, clamped.
#[must_use]
pub fn skill(table_skill: Option<f32>, row: &DifficultyRow, react: &ReactTuning) -> f32 {
    effective_skill(table_skill, row.skill_scale, react)
}

/// The clock rate (thousandths) of an NPC move inside its startup: the row's, or the slow-windups
/// assist's if its target has it on and it is slower.
#[must_use]
pub fn startup_rate(row: &DifficultyRow, target: Option<Assists>, tuning: &AssistTuning) -> u16 {
    let mut rate = if row.startup_rate.is_finite() { row.startup_rate.clamp(0.0, 1.0) } else { 1.0 };
    if target.is_some_and(|a| a.slow_windups) {
        rate = rate.min(tuning.windup_rate.clamp(0.0, 1.0));
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..=1000
    let r = (rate * f32::from(RATE_ONE)).round() as u16;
    r
}

/// The health damage scale of a contact: to a player from a non-player, by a player to a
/// non-player, else 1 (player against player, NPC against NPC).
#[must_use]
pub fn damage_scale(row: &DifficultyRow, attacker_player: bool, defender_player: bool) -> f32 {
    match (attacker_player, defender_player) {
        (false, true) => row.damage_to_player,
        (true, false) => row.damage_by_player,
        _ => 1.0,
    }
}

fn scaled(base: u32, on: bool, scale: f32) -> u32 {
    if !on || !scale.is_finite() {
        return base;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // window ticks × a 1-3 scale
    let t = (base as f32 * scale.max(1.0)).round() as u32;
    t
}

/// A player's parry window (ticks) from its guarding item's: × `parry_scale` with `wide_parry`.
#[must_use]
pub fn parry_ticks(base: u32, assists: Assists, tuning: &AssistTuning) -> u32 {
    scaled(base, assists.wide_parry, tuning.parry_scale)
}

/// A player's perfect-dodge window (ticks, C26): × `perfect_dodge_scale` with `wide_dodge`.
#[must_use]
pub fn perfect_dodge_ticks(base: u32, assists: Assists, tuning: &AssistTuning) -> u32 {
    scaled(base, assists.wide_dodge, tuning.perfect_dodge_scale)
}

/// How many ticks before an `accept` window a press still latches (0 without `early_buffer`).
#[must_use]
pub fn buffer_early_ticks(assists: Assists, tuning: &AssistTuning) -> u8 {
    if !assists.early_buffer {
        return 0;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // 0-0.3 s at 60 Hz
    let t = (tuning.buffer_early_s.clamp(0.0, 1.0) * TICK_HZ as f32).round() as u8;
    t
}

#[cfg(test)]
#[path = "difficulty_tests.rs"]
mod tests;
