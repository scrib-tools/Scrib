//! Breakables (interaction-adapter.md "Breakables (IN38; bash IN37)", slice `IN38a`): which records
//! break, their material and class, the class's [`DestructibleDef`] and the damage multipliers the
//! shell's `DestructionRules` holds. Pure: the game shell reads the record into [`BreakFacts`] and
//! attaches the def to the placement (`IN38b1`).
//!
//! - **Set** (owner: everything breakable breaks, pottery too). `CONT` by the file stem of its model
//!   (what the player sees; ids are free editor names: `crate_01`, `CharGen_crate_01`, `com_sack_02`,
//!   `bm_karstaag_crate` all wear `o\contain_crate_01.nif` or kin, BG-42): `contain_crate*`,
//!   `contain_de_crate*`, `contain_barrel*`, `contain_urn*`, `contain_sack*`, `contain_com_sack*` (a
//!   Dwemer barrel is `contain_dwrv_barrel*`: metal, out); `MISC` pottery and glass by id
//!   token (`redware`, `pottery`, `pot`, `urn`, `vase`, `jug`, `pitcher`, `bowl`, `cup`, `plate`;
//!   `glass`, `bottle`, `flask`); decorative `STAT` urns and pots by the clay tokens, never
//!   architecture (`ex_*`, `in_*`). A metal, wood, bone or stone token (`metal`, `silverware`,
//!   `dwrv`, `wood`, ...) rules a `MISC` or `STAT` out first, so a silver cup or a wooden bowl stays
//!   whole. Chests, closets, desks, corpses and everything else match nothing: [`Eligibility::Not`].
//! - **Refused** (reported by the cook's counts): an organic container (it respawns its contents),
//!   a record whose script runs on activation or death, or one any script names (quest containers
//!   must not vanish). A script that only hides a record (`"id"->Disable`) does not count
//!   ([`without_disable_calls`]): it wants the object gone, and broken is gone (BG-42: chargen's
//!   `CharGenClassNPC` disables the Seyda Neen dock crates and barrels, its only mention of them).
//!   `Enable`, item and state calls still refuse (a script that shows a crate may fill it). The shell
//!   computes the two script facts from the `mw_script` index.
//! - **Def** ([`destructible_def`]): one stage at health fraction 0 that removes the object (no
//!   broken model yet), the base's own debris set ([`crate::debris::debris_set`], cut from its
//!   bounds, `IN1d`), contents spilled for containers only; health
//!   per class from the `mw.rules.interaction.break_*_hp` `Guess` tunables. `ignore_external` stays
//!   off (refused records get no def at all), no loot or salvage (the contents are the loot).
//! - **Damage** ([`damage_rules`]): `(kind, material) -> factor` rows: blunt full, blades x0.5,
//!   arrows x0.25 (a barrel takes a few arrows), hand to hand x0.25 on every breakable material;
//!   fire on wood x1.5. Absent pairs are 1 in the shell.
//! - **Spill** (`IN38b3c`, interaction-destruction.md "Spill"): a broken container's stacks land on the
//!   floor. Per stack, [`spill_draw`]s off the break's seed: [`lost_fraction`] of the overkill,
//!   [`kept_count`] (stochastic rounding; gold never loses count), [`health_loss`] for items with a
//!   condition, [`scatter`] inside the former footprint; [`LooseItem`] is the `mw.loose` blob the take
//!   reads. The `mw.rules.interaction.break_spill_*` tunables ([`SpillParams`]).
//! - **Switch off** (`mw.rules.interaction.break`, Classic): no def and no rows, nothing breaks.

use glam::{Quat, Vec3};
use sf_interaction::{BreakAction, DestructibleDef, Stage, TagId, splitmix64};
use sf_records::RecordId;
use sf_rpg::Attrs;
use smallvec::{SmallVec, smallvec};

use crate::tunables::{BreakParams, SpillParams};

/// Material tags (the IN41 material rows' names).
pub mod material {
    use sf_interaction::TagId;

    pub const WOOD: TagId = TagId::of("wood");
    pub const CLAY: TagId = TagId::of("clay");
    pub const GLASS: TagId = TagId::of("glass");
    pub const CLOTH: TagId = TagId::of("cloth");
    /// Every material a breakable can have, for [`super::damage_rules`].
    pub const BREAKABLE: [TagId; 4] = [WOOD, CLAY, GLASS, CLOTH];
}

/// `PropDamage` kind tags the adapter's sources write (combat C14 folds its damage type and hit
/// class into one of these, combat-adapter.md "Prop targets").
pub mod kind {
    use sf_interaction::TagId;

    pub const BLUNT: TagId = TagId::of("blunt");
    pub const BLADE: TagId = TagId::of("blade");
    pub const ARROW: TagId = TagId::of("arrow");
    pub const HAND: TagId = TagId::of("hand");
    pub const FIRE: TagId = TagId::of("fire");
}

/// Which record type a breakable candidate is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// `CONT`.
    Container,
    /// `MISC`.
    Misc,
    /// `STAT`.
    Static,
}

/// What the adapter reads from a record (module docs, "Set" and "Refused").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BreakFacts<'a> {
    pub source: Source,
    /// The record id (any case).
    pub id: &'a str,
    /// The record's model path (any case, `\` or `/`); a `CONT`'s class comes from its file stem.
    pub model: &'a str,
    /// `CONT` `ORGANIC` flag.
    pub organic: bool,
    /// The record's own script has an `OnActivate` or `OnDeath`-like block.
    pub activate_script: bool,
    /// Some script names this record.
    pub named_by_script: bool,
}

/// A breakable's class: its health and material.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BreakClass {
    Crate,
    Barrel,
    Urn,
    Sack,
    Pottery,
    Glass,
}

impl BreakClass {
    /// The class's material tag.
    #[must_use]
    pub const fn material(self) -> TagId {
        match self {
            Self::Crate | Self::Barrel => material::WOOD,
            Self::Urn | Self::Pottery => material::CLAY,
            Self::Glass => material::GLASS,
            Self::Sack => material::CLOTH,
        }
    }
}

/// A breakable record: its class, and whether it spills contents (containers only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Breakable {
    pub class: BreakClass,
    pub spills: bool,
}

/// Why a candidate stays unbreakable (module docs, "Refused").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Refusal {
    Organic,
    ActivateScript,
    NamedByScript,
}

/// The adapter's verdict on one record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eligibility {
    /// Not in the breakable set.
    Not,
    /// In the set but kept whole.
    Refused(BreakClass, Refusal),
    Breakable(Breakable),
}

/// Tokens of an id that rule a `MISC` or `STAT` out (metal, wood, bone, stone).
const HARD_TOKENS: &[&str] = &[
    "metal", "silver", "silverware", "gold", "brass", "iron", "steel", "dwrv", "dwemer", "ebony", "wood", "wooden",
    "bone", "stone", "daedric",
];
const GLASS_TOKENS: &[&str] = &["glass", "bottle", "flask"];
const CLAY_TOKENS: &[&str] = &["redware", "pottery", "pot", "urn", "vase", "jug", "pitcher", "bowl", "cup", "plate"];
/// `CONT` model file stems (lowercase prefixes) per class (module docs, "Set").
const CONTAINER_MODELS: &[(&str, BreakClass)] = &[
    ("contain_crate", BreakClass::Crate),
    ("contain_de_crate", BreakClass::Crate),
    ("contain_barrel", BreakClass::Barrel),
    ("contain_urn", BreakClass::Urn),
    ("contain_sack", BreakClass::Sack),
    ("contain_com_sack", BreakClass::Sack),
];

/// The lowercase file stem of a model path (`o\Contain_crate_01.NIF` -> `contain_crate_01`).
fn model_stem(model: &str) -> String {
    let file = model.rsplit(['\\', '/']).next().unwrap_or(model);
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    stem.to_ascii_lowercase()
}

fn has_token(tokens: &[&str], set: &[&str]) -> bool {
    tokens.iter().any(|t| set.contains(t))
}

/// The class of a record (module docs, "Set"), before the refusals: a `CONT` by its `model`'s file
/// stem, a `MISC` or `STAT` by its `id`'s tokens.
#[must_use]
pub fn class_of(source: Source, id: &str, model: &str) -> Option<(BreakClass, bool)> {
    if source == Source::Container {
        let stem = model_stem(model);
        return CONTAINER_MODELS.iter().find(|(p, _)| stem.starts_with(p)).map(|&(_, c)| (c, true));
    }
    let id = id.to_ascii_lowercase();
    let tokens: Vec<&str> = id.split('_').collect();
    if has_token(&tokens, HARD_TOKENS) {
        return None;
    }
    let class = match source {
        Source::Misc if has_token(&tokens, GLASS_TOKENS) => BreakClass::Glass,
        Source::Static if id.starts_with("ex_") || id.starts_with("in_") => return None,
        Source::Static if tokens.contains(&"urn") => BreakClass::Urn,
        _ if has_token(&tokens, CLAY_TOKENS) => BreakClass::Pottery,
        _ => return None,
    };
    Some((class, false))
}

/// Whether `b` can be part of a bare (unquoted) script id.
const fn id_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'\'')
}

/// `text` without its `<target>->Disable` calls (quoted or bare target, any case and spacing), the
/// text whose names refuse a record (module docs, "Refused"); everything else is kept as written.
#[must_use]
pub fn without_disable_calls(text: &str) -> String {
    const DISABLE: &str = "disable";
    // ASCII lowercasing keeps every byte offset, so offsets into `lower` cut `text`.
    let lower = text.to_ascii_lowercase();
    let b = lower.as_bytes();
    let mut out = String::with_capacity(text.len());
    let (mut kept, mut from) = (0, 0);
    while let Some(off) = lower[from..].find("->") {
        let arrow = from + off;
        from = arrow + 2;
        let mut j = from;
        while b.get(j).is_some_and(|&c| matches!(c, b' ' | b'\t')) {
            j += 1;
        }
        let end = j + DISABLE.len();
        if !lower[j..].starts_with(DISABLE) || b.get(end).is_some_and(|&c| id_byte(c)) {
            continue;
        }
        let mut i = arrow;
        while i > kept && matches!(b[i - 1], b' ' | b'\t') {
            i -= 1;
        }
        let start = if i > kept && b[i - 1] == b'"' {
            match lower[kept..i - 1].rfind('"') {
                Some(q) => kept + q,
                None => continue,
            }
        } else {
            let mut k = i;
            while k > kept && id_byte(b[k - 1]) {
                k -= 1;
            }
            if k == i {
                continue;
            }
            k
        };
        out.push_str(&text[kept..start]);
        kept = end;
        from = end;
    }
    out.push_str(&text[kept..]);
    out
}

/// The adapter's verdict on `facts` (module docs, "Set" and "Refused"); the switch does not change
/// it (the cook's counts stay the same in Classic), [`destructible_def`] does.
#[must_use]
pub fn classify(facts: &BreakFacts) -> Eligibility {
    let Some((class, spills)) = class_of(facts.source, facts.id, facts.model) else {
        return Eligibility::Not;
    };
    let refusal = if facts.organic && facts.source == Source::Container {
        Some(Refusal::Organic)
    } else if facts.activate_script {
        Some(Refusal::ActivateScript)
    } else if facts.named_by_script {
        Some(Refusal::NamedByScript)
    } else {
        None
    };
    match refusal {
        Some(r) => Eligibility::Refused(class, r),
        None => Eligibility::Breakable(Breakable { class, spills }),
    }
}

/// The def of breakable `base` (module docs, "Def"); `None` with the switch off.
#[must_use]
pub fn destructible_def(base: &RecordId, b: Breakable, p: &BreakParams) -> Option<DestructibleDef> {
    p.enabled.then(|| DestructibleDef {
        health: p.health(b.class),
        stages: smallvec![Stage {
            at: 0.0,
            model: None,
            debris: smallvec![crate::debris::debris_set(base)],
            chunks: None,
            effect: None,
            on_break: if b.spills { BreakAction::SpillContents } else { BreakAction::None },
        }],
        ignore_external: false,
        loot: None,
        salvage: SmallVec::new(),
    })
}

/// The `(kind, material, factor)` rows for the shell's `DestructionRules` (module docs, "Damage"),
/// sorted by kind then material as listed; empty with the switch off.
#[must_use]
pub fn damage_rules(p: &BreakParams) -> Vec<(TagId, TagId, f32)> {
    if !p.enabled {
        return Vec::new();
    }
    let mut rows = Vec::new();
    for (k, f) in [(kind::BLUNT, p.blunt), (kind::BLADE, p.blade), (kind::ARROW, p.arrow), (kind::HAND, p.hand)] {
        rows.extend(material::BREAKABLE.iter().map(|&m| (k, m, f)));
    }
    rows.push((kind::FIRE, material::WOOD, p.fire_wood));
    rows
}

/// The draws of one spilled stack, by `k` (module docs, "Spill").
pub mod draw {
    /// The count's stochastic rounding.
    pub const COUNT: u64 = 0; // tunables: const (draw stream index)
    /// The scatter radius.
    pub const RADIUS: u64 = 1; // tunables: const (draw stream index)
    /// The scatter angle.
    pub const ANGLE: u64 = 2; // tunables: const (draw stream index)
    /// The landing yaw.
    pub const YAW: u64 = 3; // tunables: const (draw stream index)
}

/// Draw `k` of stack `index` of a break with `seed`, in `[0, 1)`: `splitmix64(splitmix64(seed ^
/// index) ^ k)`, its top 24 bits (exact in an `f32`). Pure, so every client spills the same.
#[must_use]
#[allow(clippy::cast_precision_loss, reason = "24 bits are exact in an f32")]
pub const fn spill_draw(seed: u64, index: u64, k: u64) -> f32 {
    (splitmix64(splitmix64(seed ^ index) ^ k) >> 40) as f32 / (1u64 << 24) as f32
}

/// The share of each stack a break with `overkill` (damage past zero / the def's health) destroys:
/// `loss_max * clamp((overkill - loss_knee) / loss_span, 0, 1)`.
#[must_use]
pub fn lost_fraction(overkill: f32, p: &SpillParams) -> f32 {
    let ramp = if p.loss_span > 0.0 { (overkill - p.loss_knee) / p.loss_span } else { 0.0 };
    p.loss_max * ramp.clamp(0.0, 1.0)
}

/// Pieces of a `count` stack left after losing share `lost` with draw `u`: `count - floor(count *
/// lost + u)`, so a single piece is lost with probability `lost` (iff `u >= 1 - lost`); a gold stack
/// keeps its count.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "the share in f32; clamped to 0..=count first"
)]
pub fn kept_count(count: u32, lost: f32, u: f32, gold: bool) -> u32 {
    if gold {
        return count;
    }
    // The share in f32 (10 x 0.9 is 9), the draw added in f64 (9 + u never rounds up to 10).
    let gone = (f64::from(count as f32 * lost.clamp(0.0, 1.0)) + f64::from(u)).floor();
    count - gone.clamp(0.0, f64::from(count)) as u32
}

/// Condition points a break with `overkill` takes from an item of full condition `max`:
/// `ceil(min(overkill * health_per_overkill, health_max) * max)`; 0 at no overkill.
#[must_use]
#[allow(clippy::cast_possible_truncation, reason = "at most max")]
pub fn health_loss(overkill: f32, max: i32, p: &SpillParams) -> i32 {
    let share = (overkill.max(0.0) * p.health_per_overkill).min(p.health_max).max(0.0);
    (f64::from(share) * f64::from(max.max(0))).ceil() as i32
}

/// Where spilled stack `index` (its order among the spilled ones) starts, relative to the container.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scatter {
    /// From the container's origin, metres, +Y up.
    pub offset: Vec3,
    /// Its yaw about +Y.
    pub rotation: Quat,
}

/// The start of spilled stack `index` of a break with `seed`: `radius_m * sqrt(u)` at angle `2π u'`
/// (uniform over the disc), lifted `lift_m + index * layer_m`, a random yaw.
#[must_use]
#[allow(clippy::cast_precision_loss, reason = "a stack index")]
pub fn scatter(seed: u64, index: u64, p: &SpillParams) -> Scatter {
    let r = p.radius_m * spill_draw(seed, index, draw::RADIUS).sqrt();
    let a = std::f32::consts::TAU * spill_draw(seed, index, draw::ANGLE);
    let lift = p.lift_m + index as f32 * p.layer_m;
    let yaw = std::f32::consts::TAU * spill_draw(seed, index, draw::YAW);
    Scatter { offset: Vec3::new(r * a.cos(), lift, r * a.sin()), rotation: Quat::from_rotation_y(yaw) }
}

/// The overlay owner of a spilled item's blob ([`LooseItem`]).
pub const LOOSE_STATE_OWNER: &str = "mw.loose";
/// [`LooseItem`]'s blob version.
pub const LOOSE_VERSION: u8 = 1;
/// The version of a blob that says how much charge is left.
pub const LOOSE_VERSION_CHARGE: u8 = 2;
/// The version of a blob that carries more of the stack's own properties.
pub const LOOSE_VERSION_EXTRA: u8 = 3;
const LOOSE_LEN: usize = 10;
const LOOSE_CHARGE_LEN: usize = LOOSE_LEN + 4;

/// What a spilled stack carries in its placement's overlay blob (`mw.loose` v1 = `[1, count u32 LE,
/// owned u8, health i32 LE (-1 = full)]`; v2, a partly used enchantment, adds `charge f32 LE`; v3, a stack with other
/// properties, adds the charge (NaN = full), then them in `postcard`): the take gives this instead of the reference's count.
/// The oldest version that holds everything is written.
#[derive(Clone, Debug, PartialEq)]
pub struct LooseItem {
    pub count: u32,
    /// The container had an owner (theft comes with crime, `IN28`).
    pub owned: bool,
    /// Condition left; `None` = full.
    pub health: Option<i32>,
    /// Enchantment charge left; `None` = full.
    pub charge: Option<f32>,
    /// What else the stack says of its pieces (whose soul a gem holds), as it is.
    pub extra: Attrs,
}

impl LooseItem {
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut blob = Vec::with_capacity(LOOSE_CHARGE_LEN);
        blob.push(match self.charge {
            _ if !self.extra.is_empty() => LOOSE_VERSION_EXTRA,
            Some(_) => LOOSE_VERSION_CHARGE,
            None => LOOSE_VERSION,
        });
        blob.extend_from_slice(&self.count.to_le_bytes());
        blob.push(u8::from(self.owned));
        blob.extend_from_slice(&self.health.map_or(-1, |h| h.max(0)).to_le_bytes());
        if self.extra.is_empty() {
            blob.extend(self.charge.iter().flat_map(|c| c.to_le_bytes()));
            return blob;
        }
        blob.extend_from_slice(&self.charge.unwrap_or(f32::NAN).to_le_bytes());
        // Keys, numbers and ids into a growing buffer: nothing in it can fail.
        postcard::to_extend(&self.extra, blob).unwrap_or_default()
    }

    /// Reads a blob; `None` for another version or length.
    #[must_use]
    pub fn decode(blob: &[u8]) -> Option<Self> {
        let charge = || f32::from_le_bytes([blob[10], blob[11], blob[12], blob[13]]);
        let (charge, extra) = match (blob.first()?, blob.len()) {
            (&LOOSE_VERSION, LOOSE_LEN) => (None, Attrs::new()),
            (&LOOSE_VERSION_CHARGE, LOOSE_CHARGE_LEN) => (Some(charge()), Attrs::new()),
            (&LOOSE_VERSION_EXTRA, LOOSE_CHARGE_LEN..) => {
                let (extra, rest) = postcard::take_from_bytes(&blob[LOOSE_CHARGE_LEN..]).ok()?;
                if !rest.is_empty() {
                    return None;
                }
                (Some(charge()).filter(|c| !c.is_nan()), extra)
            }
            _ => return None,
        };
        let count = u32::from_le_bytes([blob[1], blob[2], blob[3], blob[4]]);
        let health = i32::from_le_bytes([blob[6], blob[7], blob[8], blob[9]]);
        Some(Self { count, owned: blob[5] != 0, health: (health >= 0).then_some(health), charge, extra })
    }
}
