//! Which statics blend into the ground they stand on (`terrain.md` "Object-terrain blending"): a model at least
//! [`TERRAIN_BLEND_MIN_HEIGHT_M`] high does, a thin one (paving, planks) would vanish into it and does not; a rule
//! (record kind [`KIND`]) decides for the models its pattern names, either way. No game's models are named here.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, glob};
use sf_tunables::{Def, Lifetime, Source, Unit, def};

/// Record kind of a blend rule; the record id only names the rule.
pub const KIND: &str = "sf.terrain.blend_rule";

/// Registers [`KIND`] with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<BlendRule>(KIND)
}

/// `terrain.blend.min_height_m`: models lower than this do not blend ([`TerrainBlendRules::min_height_m`]).
pub const TERRAIN_BLEND_MIN_HEIGHT_M: Def<f32> = def!(float "terrain.blend.min_height_m" = 0.5)
    .range(0.0, 5.0)
    .unit(Unit::Meters)
    .help("Objects whose own model is lower than this keep their look on the ground (paving, planks); a blend rule wins over it")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// One rule (record [`KIND`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlendRule {
    /// Pattern over the model's path (`*`, `?`; [`sf_records::glob`]).
    pub model: String,
    /// Whether the models it names blend.
    pub blend: bool,
    /// Rules are tried from the lowest order up (equal orders by record id); the first that names the model decides.
    #[serde(default)]
    pub order: i32,
}

/// The rules in the order they are tried, and the height that decides without one.
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainBlendRules {
    rules: Vec<BlendRule>,
    /// [`TERRAIN_BLEND_MIN_HEIGHT_M`].
    pub min_height_m: f32,
}

impl Default for TerrainBlendRules {
    fn default() -> Self {
        Self { rules: Vec::new(), min_height_m: TERRAIN_BLEND_MIN_HEIGHT_M.default_value() }
    }
}

impl TerrainBlendRules {
    /// The [`KIND`] records of `db`, sorted.
    pub fn rules_from_db(db: &RecordDb) -> Vec<BlendRule> {
        let mut rules: Vec<_> = db.iter::<BlendRule>().map(|(id, r)| (r.order, id.as_str().to_ascii_lowercase(), r.clone())).collect();
        rules.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        rules.into_iter().map(|(_, _, r)| r).collect()
    }

    pub fn set_rules(&mut self, rules: Vec<BlendRule>) {
        self.rules = rules;
    }

    pub fn rules(&self) -> &[BlendRule] {
        &self.rules
    }

    /// Whether a static of `model` blends; `height_m`: the model's own height, unscaled, every part together.
    pub fn blends(&self, model: &str, height_m: f32) -> bool {
        self.rules.iter().find(|r| glob(&r.model, model)).map_or(height_m >= self.min_height_m, |r| r.blend)
    }
}

#[cfg(test)]
mod tests {
    use sf_records::{RecordFormat, apply_record_file};

    use super::*;

    #[test]
    fn the_first_rule_decides_and_the_height_decides_without_one() {
        let mut db = RecordDb::new();
        register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        let text = r#"[
            define(kind: "sf.terrain.blend_rule", id: "late", value: (model: "kit/*", blend: false, order: 5)),
            define(kind: "sf.terrain.blend_rule", id: "early", value: (model: "kit/kerb_*.x", blend: true)),
        ]"#;
        let out = apply_record_file(&mut db, src, text, RecordFormat::Ron).unwrap();
        assert!(out.errors.is_empty(), "{:?}", out.errors);
        let mut r = TerrainBlendRules { min_height_m: 0.5, ..Default::default() };
        assert!(r.blends("kit/tower.x", 9.0) && !r.blends("kit/kerb_a.x", 0.1), "no rule: the height");
        r.set_rules(TerrainBlendRules::rules_from_db(&db));
        assert!(!r.blends("kit/tower.x", 9.0), "a rule clears a tall model");
        assert!(r.blends("KIT\\kerb_a.x", 0.1), "an earlier rule passes a thin one");
        assert!(r.blends("other/rock.x", 0.5) && !r.blends("other/slab.x", 0.49));
    }
}
