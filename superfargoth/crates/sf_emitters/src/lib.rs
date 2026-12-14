//! Emitter classes, Bevy-free (`docs/specs/emitters.md`): how bright the surfaces that are light sources read on
//! screen (glow maps, flames, windows, magic), as data per class. A content file defines classes (record kind
//! [`KIND`]); the game's adapter names the source kind of each emitting surface (what its content says: an emissive
//! colour, a glow map, ...), a class takes the source kinds it lists in `sources`, and a class's `matches` patterns
//! may claim a surface by texture or model path instead ([`Classes::resolve`]).
//!
//! Canonical technique: physical emissive luminance (UE "cd/m²", HDRP "nits") with HDRP's exposure weight
//! (`lerp(hdr × inverseExposure, hdr, weight)`, Unity Shader Graph "Emission Node"). A renderer that draws
//! `emissive × mix(1, exposure, weight)` (Bevy's `StandardMaterial`) gets a class's [`Terms`]: on screen
//! `texture × (min_on_screen + nits × exposure)`, the physical part scaled by the camera exposure, the floor not, so
//! a lit window stays visible by day and reads hot at night. No game's class names live here.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};

/// Record kind of an emitter class; the record id is the class name.
pub const KIND: &str = "sf.render.emitter_class";

/// Registers [`KIND`] with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<EmitterClass>(KIND)
}

/// One emitter class (record [`KIND`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmitterClass {
    /// Physical luminance of texture value 1, nits (cd/m²): scaled by the camera exposure.
    pub nits: f32,
    /// Floor on screen, in exposed units (1 = the texture's own value), whatever the exposure.
    #[serde(default)]
    pub min_on_screen: f32,
    /// Cap on `nits + min_on_screen`, nits: headroom under half-float overflow (65504).
    #[serde(default = "default_max_nits")]
    pub max_nits: f32,
    /// The adapter's source kinds this class takes when no pattern claims the surface (the adapter documents its
    /// kinds; a kind no class lists keeps the adapter's classic look).
    #[serde(default)]
    pub sources: Vec<String>,
    /// Texture or model paths that put a surface in this class whatever its default (`*` any run of characters,
    /// `?` one; case and slash direction ignored).
    #[serde(default)]
    pub matches: Vec<String>,
    /// The surface is only its own light (an energy barrier, a hologram, a sign): scene lights don't shade it and
    /// its texture glows at the class's brightness, tinted by the authored emissive colour's [`hue`] (the
    /// colour's strength is the class's, not the content's).
    #[serde(default)]
    pub self_lit: bool,
}

/// Default of [`EmitterClass::max_nits`].
// tunables: const (format default; each class's value is data)
pub const DEFAULT_MAX_NITS: f32 = 10_000.0;

fn default_max_nits() -> f32 {
    DEFAULT_MAX_NITS
}

/// What a renderer with a per-material exposure weight sets: `emissive = colour × scale`, `weight`
/// (0: not scaled by the exposure, 1: physical). `self_lit`: the colour is its [`hue`] and the surface takes
/// no scene light ([`EmitterClass::self_lit`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Terms {
    pub scale: f32,
    pub weight: f32,
    pub self_lit: bool,
}

/// A colour at full strength: scaled so its largest channel is 1 (white for black or a non-finite colour).
/// What a self-lit class shows of the authored emissive colour.
#[must_use]
pub fn hue(colour: [f32; 3]) -> [f32; 3] {
    let max = colour.iter().copied().fold(0.0, f32::max);
    if max > 0.0 && max.is_finite() { colour.map(|c| (c / max).max(0.0)) } else { [1.0; 3] }
}

impl EmitterClass {
    /// The class's [`Terms`] for `nits` and `floor` (the class's own, or live overrides): on screen
    /// `texture × (floor + nits × exposure)`, both scaled down together when their sum passes `max_nits`.
    pub fn terms_with(&self, nits: f32, floor: f32) -> Terms {
        let (nits, floor) = (nits.max(0.0), floor.max(0.0));
        let sum = nits + floor;
        if sum <= 0.0 {
            return Terms { scale: 0.0, weight: 0.0, self_lit: self.self_lit };
        }
        Terms { scale: sum.min(self.max_nits.max(0.0)), weight: nits / sum, self_lit: self.self_lit }
    }

    /// [`Self::terms_with`] the class's own values.
    pub fn terms(&self) -> Terms {
        self.terms_with(self.nits, self.min_on_screen)
    }

    fn claims(&self, texture: Option<&str>, model: &str) -> bool {
        self.matches.iter().any(|p| texture.is_some_and(|t| glob(p, t)) || glob(p, model))
    }
}

/// The classes of a record DB, in id order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Classes {
    list: Vec<(String, EmitterClass)>,
}

impl Classes {
    /// The [`KIND`] records of `db` (none when the kind isn't registered), and the refused ones (a negative or
    /// non-finite value).
    pub fn from_db(db: &RecordDb) -> (Self, Vec<String>) {
        let mut refused = Vec::new();
        let mut list: Vec<(String, EmitterClass)> = db
            .iter::<EmitterClass>()
            .filter_map(|(id, c)| {
                let ok = [c.nits, c.min_on_screen, c.max_nits].iter().all(|v| v.is_finite() && *v >= 0.0);
                if !ok {
                    refused.push(format!("{KIND} {}: nits, min_on_screen and max_nits must be finite and >= 0", id.as_str()));
                }
                ok.then(|| (id.as_str().to_owned(), c.clone()))
            })
            .collect();
        list.sort_by(|a, b| a.0.cmp(&b.0));
        (Self { list }, refused)
    }

    /// Classes from a list (tests, apps without records).
    pub fn new(list: impl IntoIterator<Item = (String, EmitterClass)>) -> Self {
        let mut list: Vec<_> = list.into_iter().collect();
        list.sort_by(|a, b| a.0.cmp(&b.0));
        Self { list }
    }

    pub fn get(&self, name: &str) -> Option<&EmitterClass> {
        self.list.iter().find(|(n, _)| n == name).map(|(_, c)| c)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &EmitterClass)> {
        self.list.iter().map(|(n, c)| (n.as_str(), c))
    }

    /// The class of a surface of source kind `source`: the first class (id order) whose `matches` claim its
    /// texture or model, else the first that lists `source`; `None`: no class (the adapter keeps its classic look).
    pub fn resolve(&self, source: &str, texture: Option<&str>, model: &str) -> Option<&str> {
        self.list
            .iter()
            .find(|(_, c)| c.claims(texture, model))
            .or_else(|| self.list.iter().find(|(_, c)| c.sources.iter().any(|s| s == source)))
            .map(|(n, _)| n.as_str())
    }
}

/// `pattern` matches all of `text`: `*` any run of characters, `?` one; ASCII case and `\` vs `/` ignored.
pub fn glob(pattern: &str, text: &str) -> bool {
    let norm = |s: &str| -> Vec<u8> { s.bytes().map(|b| if b == b'\\' { b'/' } else { b.to_ascii_lowercase() }).collect() };
    let (p, t) = (norm(pattern), norm(text));
    // Iterative wildcard match with one backtrack point (the last `*`).
    let (mut pi, mut ti, mut star, mut mark) = (0, 0, None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == b'?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == b'*')
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_records::{RecordFormat, apply_record_file};

    fn class(nits: f32, floor: f32) -> EmitterClass {
        EmitterClass { nits, min_on_screen: floor, max_nits: DEFAULT_MAX_NITS, sources: Vec::new(), matches: Vec::new(), self_lit: false }
    }

    #[test]
    fn terms_give_the_floor_plus_the_exposed_nits() {
        let t = class(115.2, 0.25).terms();
        // On screen = scale × mix(1, exposure, weight) = floor + nits × exposure.
        for exposure in [1.0 / 153.6, 1.0 / 27.0, 1.0 / 19_661.0] {
            let screen = t.scale * (1.0 - t.weight + t.weight * exposure);
            assert!((screen - (0.25 + 115.2 * exposure)).abs() < 1e-4, "{exposure}: {screen}");
        }
        assert_eq!(class(0.0, 0.0).terms(), Terms { scale: 0.0, weight: 0.0, self_lit: false });
        assert_eq!(class(0.0, 2.0).terms(), Terms { scale: 2.0, weight: 0.0, self_lit: false }, "floor only: exposure-independent");
        let capped = EmitterClass { max_nits: 100.0, ..class(300.0, 100.0) }.terms();
        assert_eq!((capped.scale, capped.weight), (100.0, 0.75), "the cap keeps the ratio");
    }

    #[test]
    fn records_parse_and_a_pattern_claims_before_the_default() {
        let mut db = RecordDb::new();
        register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        let text = r#"[
            define(kind: "sf.render.emitter_class", id: "glow", value: (nits: 100.0, min_on_screen: 0.5, sources: ["made_up.glow"])),
            define(kind: "sf.render.emitter_class", id: "window", value: (nits: 40.0, matches: ["textures/tx_win*.dds"])),
            define(kind: "sf.render.emitter_class", id: "broken", value: (nits: -1.0)),
        ]"#;
        let out = apply_record_file(&mut db, src, text, RecordFormat::Ron).unwrap();
        assert!(out.errors.is_empty(), "{:?}", out.errors);
        let (classes, refused) = Classes::from_db(&db);
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert_eq!(classes.get("glow").map(|c| (c.nits, c.min_on_screen, c.max_nits)), Some((100.0, 0.5, DEFAULT_MAX_NITS)));
        assert_eq!(classes.resolve("made_up.glow", Some("Textures\\Tx_Window_01.DDS"), "meshes/x.nif"), Some("window"));
        assert_eq!(classes.resolve("made_up.glow", Some("textures/tx_wall.dds"), "meshes/x.nif"), Some("glow"));
        assert_eq!(classes.resolve("made_up.flame", None, "meshes/x.nif"), None, "a source no class lists: no class");
    }

    /// A made-up self-lit class: the word parses, reaches the terms (zero ones too), and the hue is the
    /// authored colour at full strength.
    #[test]
    #[allow(clippy::float_cmp)] // exact: divisions by the largest channel, powers of two
    fn a_self_lit_class_reaches_its_terms() {
        let mut db = RecordDb::new();
        register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        let text = r#"[
            define(kind: "sf.render.emitter_class", id: "hologram", value: (nits: 30.0, min_on_screen: 0.5, self_lit: true, matches: ["textures/tx_made_up_holo_*"])),
            define(kind: "sf.render.emitter_class", id: "lamp", value: (nits: 30.0, sources: ["made_up.glow"])),
        ]"#;
        let out = apply_record_file(&mut db, src, text, RecordFormat::Ron).unwrap();
        assert!(out.errors.is_empty(), "{:?}", out.errors);
        let (classes, _) = Classes::from_db(&db);
        let name = classes.resolve("made_up.glow", Some("textures/tx_made_up_holo_02.dds"), "").unwrap();
        assert_eq!(name, "hologram");
        let holo = classes.get(name).unwrap();
        assert!(holo.terms().self_lit && holo.terms_with(0.0, 0.0).self_lit);
        assert!(!classes.get("lamp").unwrap().terms().self_lit, "off by default");
        assert_eq!(hue([0.073, 0.073, 0.073]), [1.0; 3]);
        assert_eq!(hue([0.1, 0.4, 0.2]), [0.25, 1.0, 0.5]);
        assert_eq!((hue([0.0; 3]), hue([f32::NAN, 0.0, 0.0])), ([1.0; 3], [1.0; 3]));
    }

    #[test]
    fn glob_matches_whole_paths() {
        assert!(glob("meshes/l/*lantern*.nif", "Meshes\\L\\light_com_lantern_02.NIF"));
        assert!(glob("a?c", "abc") && !glob("a?c", "abbc"));
        assert!(glob("*", "") && !glob("a", "") && !glob("x*.nif", "ax.nif"));
    }
}
