//! The Morrowind far field (`superfargoth/docs/specs/far-field.md`): which
//! models are foliage (octahedral impostors beyond the object range), what
//! lights look like from across the map, and texture decoding for proxy
//! albedo and impostor capture.
//!
//! The rules are adapter knowledge, kept here so the framework stays
//! game-agnostic:
//! - **Foliage.** Morrowind ships its trees and large plants as
//!   `meshes/f/flora_*` (Bitter Coast, Ascadian Isles, West Gash, Grazelands
//!   trees, Emperor parasols, …). A flora model taller than
//!   [`IMPOSTOR_MIN_HEIGHT`] becomes an impostor; smaller flora (bushes,
//!   grass, kelp) merges like any static and leaves the proxies once it is
//!   under two pixels.
//! - **Lights.** `LIGH` color and radius drive the sprite; lights flagged
//!   negative or off by default don't glow.
//! - **Precombine veto** (precombine.md). A static whose base id appears in
//!   any script or dialogue result text can be the target of `"id"->Disable`,
//!   `SetPos`, `Position`…, so it stays its own entity. A token match, so a
//!   false positive (an id that is also a variable name) only keeps an object
//!   out of the merge. Decorative breakable statics (urns and pots,
//!   `mw_interaction::BreakClasses`, interaction-destruction.md
//!   "Static removal", `IN38c3`) stay out too, whatever the runtime rule
//!   switch: a break removes one placement, which a merged mesh cannot drop. So does movable furniture (a record
//!   the interaction records bind to a prop class: chairs, stools; BG-208): its body moves, a merged mesh does not. So
//!   does what a use moves (a record with `motions`: a lever, a button; [`moving_objects`]).
//! - **Emitter classes** (emitters.md E1c). A blended surface with a NIF emissive colour takes the emitter class
//!   the near materials give it (`mw_assets::emitters`: [`SOURCE_EMISSIVE`], its base texture, the
//!   `sf.render.emitter_class` records), so its far proxy follows the class's live terms. Glow-mapped surfaces stay
//!   classic far (the far bake keeps no glow-map average). Which surfaces are in a class is frozen in the bake
//!   (the classes' `matches` and `sources` are in the fingerprint); brightness, `self_lit` and the switch are live.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use mw_world::convert::UNIT_METERS_F64;
use mw_world::model_path;
use mw_world::source::collect_script_tokens;
pub(crate) use mw_world::source::script_tokens;
use sf_bake::{Baker, BakeReport, Digest};
use sf_lod::bake::FarBake;
use sf_lod::{FarBakeSettings, FarLight, FarPolicy, FarSource, MeanTexels, ModelSummary, TextureDecoder, TextureImage, mean_stride};
use sf_records::{RecordDb, RecordId};
use sf_world::{Placement, WorldspaceId};
use mw_interaction::breakable::Source;
use mw_interaction::{BreakClasses, BreakFacts, Eligibility};
use tes3::esp::{Activator, Light, LightFlags, Static};

use crate::textures::{decode_rgba, decode_texels};

/// Flora at least this tall (meters) is drawn as an impostor.
pub const IMPOSTOR_MIN_HEIGHT: f32 = 3.0;

/// Source kind of a NIF material's emissive colour, glowing through its base texture (emitter classes' `sources`,
/// emitters.md; shared with `mw_assets::emitters`).
pub const SOURCE_EMISSIVE: &str = "nif.emissive";
/// Source kind of a NIF glow map.
pub const SOURCE_GLOW_MAP: &str = "nif.glow_map";
/// Source kind of an emitting NIF particle system (additive, or with a NIF emissive colour): fire, candle and torch
/// flames, sparks. Smoke and dust (blended, no emissive) are not emitters and keep the particles' "fully lit" cap.
pub const SOURCE_FLAME: &str = "nif.flame";

/// Bumped when the rules below change (part of every far bake key).
/// 5: emitter classes of blended surfaces (E1c).
/// 6: a light record without a model gets no distant sprite (`FarLight::visible_source`).
/// 7: movable furniture stays out of the near precombine (BG-208).
const RULES_VERSION: u32 = 7;

/// [`FarSource`] for Morrowind content.
pub struct MwFarSource {
    /// Light parameters by base record id (lowercase).
    lights: BTreeMap<String, FarLight>,
    /// Every identifier-like token of every script and dialogue result (lowercase).
    script_tokens: BTreeSet<String>,
    /// Every breakable `STAT` record id (lowercase, [`breakable_statics`]).
    breakable_statics: BTreeSet<String>,
    /// Every record id bound to a prop class (lowercase, [`movable_furniture`]).
    movable_furniture: BTreeSet<String>,
    /// Every record id a use moves (lowercase, [`moving_objects`]).
    moving_objects: BTreeSet<String>,
    /// The content's emitter classes (`sf.render.emitter_class`).
    emitters: sf_emitters::Classes,
    fingerprint: [u8; 32],
}

impl MwFarSource {
    pub fn build(db: &RecordDb) -> Self {
        let mut lights = BTreeMap::new();
        for (id, light) in db.iter::<Light>() {
            lights.insert(id.as_str().to_ascii_lowercase(), far_light(light));
        }
        let script_tokens_set = collect_script_tokens(db);
        let breakable_statics = breakable_statics(db);
        let movable_furniture = movable_furniture(db);
        let mut bytes = RULES_VERSION.to_le_bytes().to_vec();
        for t in &script_tokens_set {
            bytes.extend(t.as_bytes());
            bytes.push(0);
        }
        bytes.push(0xff);
        for id in &breakable_statics {
            bytes.extend(id.as_bytes());
            bytes.push(0);
        }
        bytes.push(0xfc);
        for id in &movable_furniture {
            bytes.extend(id.as_bytes());
            bytes.push(0);
        }
        for (id, l) in &lights {
            bytes.extend(id.as_bytes());
            for f in l.color.iter().chain(&[l.intensity, l.radius]) {
                bytes.extend(f.to_le_bytes());
            }
            bytes.push(u8::from(l.visible_source));
        }
        // Which surfaces a class takes (its brightness is live, not baked).
        let (emitters, _refused) = sf_emitters::Classes::from_db(db);
        bytes.push(0xfe);
        for (name, class) in emitters.iter() {
            let words = class.matches.iter().map(String::as_str).chain(std::iter::once("")).chain(class.sources.iter().map(String::as_str));
            for word in std::iter::once(name).chain(words) {
                bytes.extend(word.as_bytes());
                bytes.push(0);
            }
            bytes.push(0xfd);
        }
        // Written only when there is one: content without any keeps its key and its bake.
        let moving_objects = moving_objects(db);
        if !moving_objects.is_empty() {
            bytes.push(0xfb);
            for id in &moving_objects {
                bytes.extend(id.as_bytes());
                bytes.push(0);
            }
        }
        Self { lights, script_tokens: script_tokens_set, breakable_statics, movable_furniture, moving_objects, emitters, fingerprint: Digest::of(&bytes).0 }
    }

    /// What the far bake makes of the light record `id` (any case): an unknown id is dark.
    pub fn light_of(&self, id: &str) -> FarLight {
        self.lights.get(&id.to_ascii_lowercase()).copied().unwrap_or(FarLight { intensity: 0.0, ..FarLight::default() })
    }

    pub fn light_count(&self) -> usize {
        self.lights.len()
    }
}

/// The `STAT` records of `db` the breakables adapter lists (lowercase ids): the same facts as the
/// game's `BreakablesTable` (a `STAT` has no script; one a script names is already vetoed by its
/// token, so `named_by_script` stays false here).
fn breakable_statics(db: &RecordDb) -> BTreeSet<String> {
    let (classes, _) = BreakClasses::from_db(db);
    db.iter::<Static>()
        .filter(|(id, _)| {
            let facts = BreakFacts { source: Source::Static, id: id.as_str(), model: "", organic: false, activate_script: false, named_by_script: false };
            matches!(classes.classify(&facts), Eligibility::Breakable(_))
        })
        .map(|(id, _)| id.as_str().to_ascii_lowercase())
        .collect()
}

/// The `STAT` and `ACTI` records of `db` whose def layer names a prop class (lowercase ids): what the game lists as
/// movable furniture (`mw_interaction_bevy` `index.rs` `movable`; items never merge).
fn movable_furniture(db: &RecordDb) -> BTreeSet<String> {
    mw_interaction::data::with_prop_class(db, placed_records(db))
}

/// The `STAT` and `ACTI` records of `db` a def layer gives `motions` (lowercase ids): what a use moves
/// (`mw_interaction_bevy` `index.rs` `by_motions`), so no baked mesh or table may hold it. Shared with [`crate::scene`].
pub(crate) fn moving_objects(db: &RecordDb) -> BTreeSet<String> {
    mw_interaction::data::with_motions(db, placed_records(db))
}

/// The `STAT` and `ACTI` records of `db` as the interaction records are matched: id, class, model path.
fn placed_records(db: &RecordDb) -> impl Iterator<Item = (&RecordId, &str, Option<String>)> {
    let statics = db.iter::<Static>().map(|(id, r)| (id, "stat", r.mesh.as_str()));
    let activators = db.iter::<Activator>().map(|(id, r)| (id, "acti", r.mesh.as_str()));
    statics.chain(activators).map(|(id, class, mesh)| (id, class, model_path(mesh)))
}

/// A `LIGH` record seen from afar.
fn far_light(light: &Light) -> FarLight {
    let d = &light.data;
    let off = d.flags.intersects(LightFlags::NEGATIVE | LightFlags::OFF_BY_DEFAULT);
    let srgb = |c: u8| {
        let s = f32::from(c) / 255.0;
        if s <= 0.040_45 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    let mut color = [srgb(d.color[0]), srgb(d.color[1]), srgb(d.color[2])];
    // Normalize hue to unit brightness; intensity carries the strength.
    let max = color.iter().copied().fold(0.0f32, f32::max).max(1e-3);
    for c in &mut color {
        *c /= max;
    }
    #[allow(clippy::cast_possible_truncation)]
    let radius = (f64::from(d.radius) * UNIT_METERS_F64) as f32;
    // A dot stands for a source one could fly to: a record with no model (an invisible fill light) has none.
    let visible_source = model_path(&light.mesh).is_some();
    FarLight { color, intensity: if off { 0.0 } else { (radius / 4.0).clamp(0.3, 2.0) }, radius: radius.clamp(1.0, 12.0), offset: [0.0; 3], visible_source }
}

/// Whether a model path is Morrowind flora.
pub fn is_flora(model: &str) -> bool {
    let m = model.to_ascii_lowercase();
    m.contains("/flora_") || m.contains("/f/flora")
}

impl FarSource for MwFarSource {
    fn fingerprint(&self) -> [u8; 32] {
        self.fingerprint
    }

    fn policy(&self, model: &str, summary: &ModelSummary) -> Option<FarPolicy> {
        (is_flora(model) && summary.height() >= IMPOSTOR_MIN_HEIGHT).then_some(FarPolicy::Impostor)
    }

    fn light(&self, placement: &Placement) -> Option<FarLight> {
        Some(self.light_of(placement.base.id.as_str()))
    }

    fn precombine_exclude(&self, placement: &Placement) -> bool {
        let id = placement.base.id.as_str().to_ascii_lowercase();
        self.script_tokens.contains(&id) || self.breakable_statics.contains(&id) || self.movable_furniture.contains(&id) || self.moving_objects.contains(&id)
    }

    fn emitter_class(&self, _model: &str, material: &sf_model::Material) -> Option<String> {
        emitter_class(&self.emitters, material).map(str::to_owned)
    }
}

/// The class a cooked material takes as the near materials resolve it (`mw_assets` `standard_material`: a lit
/// surface with an emissive colour and no glow map is [`SOURCE_EMISSIVE`] with its base texture; claims by model
/// path are not used near either). Glow-mapped and unlit surfaces: `None`.
pub fn emitter_class<'a>(classes: &'a sf_emitters::Classes, material: &sf_model::Material) -> Option<&'a str> {
    let glow = material.extras.contains_key(crate::importer::extras::GLOW_TEXTURE);
    if material.unlit || glow || material.emissive.iter().sum::<f32>() <= 0.0 {
        return None;
    }
    classes.resolve(SOURCE_EMISSIVE, material.base_color_texture.as_deref(), "")
}

/// [`TextureDecoder`] for Morrowind textures (DDS, TGA, BMP). Like the
/// original engine, a texture named `.tga`/`.bmp` is looked up as `.dds`
/// first.
pub struct MwTextures;

impl TextureDecoder for MwTextures {
    fn version(&self) -> u32 {
        1
    }

    fn candidates(&self, path: &str) -> Vec<String> {
        let p = path.replace('\\', "/").to_ascii_lowercase();
        let p = if p.starts_with("textures/") { p } else { format!("textures/{p}") };
        match p.rsplit_once('.') {
            Some((stem, ext)) if ext != "dds" => vec![format!("{stem}.dds"), p],
            _ => vec![p],
        }
    }

    fn decode(&self, path: &str, bytes: &[u8]) -> Option<TextureImage> {
        let img = decode_rgba(path, bytes).ok()?;
        Some(TextureImage { width: img.width, height: img.height, rgba: img.rgba })
    }

    fn mean_texels(&self, path: &str, bytes: &[u8]) -> Option<MeanTexels> {
        decode_texels(path, bytes, mean_stride).ok().map(MeanTexels)
    }
}

/// Summary of blended far-field proxy submeshes baked into L1/L2 nodes (B5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlendedProxySummary {
    pub l1_nodes: usize,
    pub l1_triangles: u64,
    pub l2_nodes: usize,
    pub l2_triangles: u64,
}

/// Counts L1 and L2 nodes carrying `AlphaMode::Blend` proxy submeshes and
/// their triangles from `manifest` / `store`.
pub fn blended_proxy_summary(manifest: &sf_bake::Manifest, store: &sf_bake::Store) -> BlendedProxySummary {
    use sf_lod::products::{L1_STEP, L2_STEP};
    use sf_model::AlphaMode;

    let mut out = BlendedProxySummary::default();
    for (key, digest) in &manifest.products {
        let is_l1 = key.step == L1_STEP;
        let is_l2 = key.step == L2_STEP;
        if !is_l1 && !is_l2 {
            continue;
        }
        let Ok(bytes) = store.get(digest) else { continue };
        let Ok(blob) = sf_lod::NodeBlob::from_bytes(&bytes) else { continue };
        let Some(model) = &blob.mesh else { continue };
        let Some(lod) = model.lods.first() else { continue };
        let mut tris = 0u64;
        for sub in &lod.submeshes {
            if model.materials.get(sub.material as usize).is_some_and(|m| m.alpha == AlphaMode::Blend) {
                tris += u64::from(sub.index_count / 3);
            }
        }
        if tris > 0 {
            if is_l1 {
                out.l1_nodes += 1;
                out.l1_triangles += tris;
            } else {
                out.l2_nodes += 1;
                out.l2_triangles += tris;
            }
        }
    }
    out
}

/// Registers the far-field steps on `baker` (which already has the model and
/// world steps) and bakes the far field of `worldspaces`.
pub fn bake_far(baker: &mut Baker, db: &RecordDb, worldspaces: &[WorldspaceId]) -> BakeReport {
    let source = Arc::new(MwFarSource::build(db));
    let far = FarBake::with_textures(source, FarBakeSettings::default(), Arc::new(MwTextures));
    far.register(baker);
    let report = far.bake_worldspaces(baker, worldspaces);
    // The next steps are the rocks, the map and the waters: the decoded models would only take memory from them.
    baker.drop_shared();
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flora_paths_and_texture_candidates() {
        assert!(is_flora("meshes/f/flora_tree_ai_02.nif"));
        assert!(is_flora("meshes/f/Flora_BC_tree_05.nif"));
        assert!(!is_flora("meshes/x/ex_hlaalu_b_01.nif"));
        assert_eq!(MwTextures.candidates("textures/tx_wood.tga"), ["textures/tx_wood.dds", "textures/tx_wood.tga"]);
        assert_eq!(MwTextures.candidates("Tx_Leaf.DDS"), ["textures/tx_leaf.dds"]);
    }

    #[test]
    fn lights_from_records() {
        let mut light = Light::default();
        light.data.radius = 256;
        light.data.color = [255, 128, 0, 0];
        let l = far_light(&light);
        assert!((l.color[0] - 1.0).abs() < 1e-6 && l.color[2] < 1e-6 && l.intensity > 0.0);
        assert!(!l.visible_source, "no model: no visible source");
        light.mesh = "l\\light_lantern_01.nif".into();
        assert!(far_light(&light).visible_source, "a model: a lantern");
        light.mesh = "  ".into();
        assert!(!far_light(&light).visible_source, "a blank mesh field is no model");
        light.data.flags = LightFlags::NEGATIVE;
        assert!(far_light(&light).intensity.abs() < f32::EPSILON);
    }
}

#[cfg(test)]
mod precombine_tests {
    use std::collections::BTreeSet;

    #[test]
    fn script_tokens_find_quoted_and_bare_ids() {
        let mut t = BTreeSet::new();
        mw_world::source::script_tokens("if ( GetJournalIndex A1 >= 10 )\n\"chargen boat\"->Disable\nex_rock_01->SetPos x 10\nendif", &mut t);
        for id in ["chargen boat", "ex_rock_01", "getjournalindex", "a1"] {
            assert!(t.contains(id), "{id}");
        }
    }
}

/// `IN38c3` (interaction-destruction.md "Static removal"): a breakable urn stays out of the near
/// precombine, a wall merges; the breakable set is part of the bake key.
#[cfg(test)]
mod breakable_tests {
    use std::sync::Arc;

    use glam::{DVec3, IVec3, Quat, Vec3};
    use sf_coords::{WorldPos, WorldTransform};
    use sf_lod::{FarSource, build_near};
    use sf_model::{CookSettings, Cooked, CookedModel, Material, MeshData, Model, Node};
    use sf_records::{RecordDb, RecordId};
    use sf_vfs::VfsPath;
    use sf_world::{IndexedPlacement, Partition, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef};
    use tes3::esp::Static;

    use super::MwFarSource;

    const URN: &str = "furn_com_urn_01";
    const WALL: &str = "in_hlaalu_wall_01";

    fn db(statics: &[&str]) -> RecordDb {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let source = db.add_source("test", &[]);
    mw_interaction::break_class::register_kinds(&mut db).unwrap();
    let shipped = mw_base::GAME.text("records/breakables.ron");
    sf_records::apply_record_file(&mut db, source, &shipped, sf_records::RecordFormat::Ron).unwrap();
        for id in statics {
            db.define(source, RecordId::new(id), Static { id: (*id).into(), mesh: format!("x/{id}.nif"), ..Default::default() }).unwrap();
        }
        db
    }

    fn triangle() -> Arc<CookedModel> {
        let mut node = Node::new("tri");
        node.mesh = Some(0);
        let mesh = MeshData {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            normals: Some(vec![[0.0, 0.0, 1.0]; 3]),
            uvs: Some(vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]),
            indices: vec![0, 1, 2],
            ..MeshData::default()
        };
        let model = Model { nodes: vec![node], meshes: vec![mesh], materials: vec![Material::default()] };
        match sf_model::cook_with(&model, &CookSettings::default(), &[false]).expect("cooks") {
            Cooked::Static(m) => Arc::new(m),
            Cooked::Skipped { .. } | Cooked::Skinned(_) => panic!("static"),
        }
    }

    fn placement(i: u8, id: &str, pos: DVec3) -> IndexedPlacement {
        IndexedPlacement {
            placement: Placement {
                id: PlacementId::from_key("test", &[i]),
                base: RecordRef::new("STAT", id),
                model: Some(VfsPath::new(&format!("meshes/x/{id}.nif")).expect("path")),
                transform: WorldTransform { pos: WorldPos::from_f64(pos), rotation: Quat::IDENTITY, scale: Vec3::ONE },
                class: PlacementClass::Static,
                flags: PlacementFlags::empty(),
            },
            radius: 1.0,
        }
    }

    #[test]
    fn breakable_static_stays_out_of_the_precombine() {
        let source = MwFarSource::build(&db(&[URN, WALL]));
        let cell = IVec3::new(1, 0, 2);
        let origin = Partition::STREAMING.cell_origin(cell).to_f64();
        let placements = [placement(0, WALL, origin + DVec3::new(10.0, 0.0, 10.0)), placement(1, URN, origin + DVec3::new(20.0, 0.0, 20.0))];
        assert!(!source.precombine_exclude(&placements[0].placement));
        assert!(source.precombine_exclude(&placements[1].placement));
        let model = triangle();
        let near = build_near(Partition::STREAMING, cell, &placements, &|_: &VfsPath| Some(model.clone()), &|p| source.precombine_exclude(p))
            .expect("builds")
            .expect("the wall merges");
        let members: Vec<PlacementId> = near.buckets.iter().flat_map(|b| b.members.iter().copied()).collect();
        assert_eq!(members, [placements[0].placement.id], "wall in, urn out");
    }

    #[test]
    fn breakable_statics_are_in_the_bake_key() {
        let wall = MwFarSource::build(&db(&[WALL])).fingerprint();
        assert_ne!(MwFarSource::build(&db(&[WALL, URN])).fingerprint(), wall, "a breakable static re-bakes");
        assert_eq!(MwFarSource::build(&db(&[WALL, "in_hlaalu_wall_02"])).fingerprint(), wall, "a plain static does not");
    }

    /// BG-208: a chair the interaction records bind to a prop class moves, so it stays out of the merge; the bound set is
    /// part of the bake key.
    #[test]
    fn movable_furniture_stays_out_of_the_precombine() {
        const CHAIR: &str = "furn_made_up_chair_01";
        let bound = |statics: &[&str]| {
            let mut db = RecordDb::new();
            mw_records::register_kinds(&mut db).unwrap();
            mw_interaction::data::register_kinds(&mut db).unwrap();
            let source = db.add_source("test", &[]);
            for id in statics {
                db.define(source, RecordId::new(id), Static { id: (*id).into(), mesh: format!("x/{id}.nif"), ..Default::default() }).unwrap();
            }
            let ron = r#"[
                define(kind: "sf.interact.def", id: "t/chair", value: (prop_class: Some("chair"))),
                define(kind: "sf.interact.bind", id: "t/chairs", value: (match: (prefix: "furn_made_up_chair"), def: "t/chair")),
            ]"#;
            sf_records::apply_record_file(&mut db, source, ron, sf_records::RecordFormat::Ron).unwrap();
            MwFarSource::build(&db)
        };
        let source = bound(&[CHAIR, WALL]);
        assert!(source.precombine_exclude(&placement(0, CHAIR, DVec3::ZERO).placement));
        assert!(!source.precombine_exclude(&placement(1, WALL, DVec3::ZERO).placement));
        assert_ne!(source.fingerprint(), bound(&[WALL]).fingerprint());
    }

    /// A made-up valve a use turns stays out of the merge, whether its own record or a layer added over it says so, and
    /// is part of the bake key. Records with motions that no placed record has leave the key as it was.
    #[test]
    fn what_a_use_moves_stays_out_of_the_precombine() {
        const VALVE: &str = "t_valve_01";
        const MOTIONS: &str = r#"motions: { "turn": Some((while: (all: ["wet"]), turn: Some((axis: (0.0, 1.0, 0.0), degrees: 90.0)))) }"#;
        let source = |records: &str| {
            let mut db = db(&[VALVE, WALL]);
            mw_interaction::data::register_kinds(&mut db).unwrap();
            let source = db.add_source("mod", &[]);
            assert!(sf_records::apply_record_file(&mut db, source, records, sf_records::RecordFormat::Ron).unwrap().errors.is_empty());
            MwFarSource::build(&db)
        };
        let define = |id: &str| format!(r#"define(kind: "sf.interact.def", id: "{id}", value: ({MOTIONS})),"#);
        let added = r#"define(kind: "sf.interact.bind", id: "t/valves", value: (match: (prefix: "t_valve"), def: "t/turns", adds: true)),"#;
        let plain = source("[]");
        for records in [format!("[{}]", define(VALVE)), format!("[{} {added}]", define("t/turns"))] {
            let source = source(&records);
            assert!(source.precombine_exclude(&placement(0, VALVE, DVec3::ZERO).placement), "{records}");
            assert!(!source.precombine_exclude(&placement(1, WALL, DVec3::ZERO).placement));
            assert_ne!(source.fingerprint(), plain.fingerprint());
        }
        assert!(!plain.precombine_exclude(&placement(0, VALVE, DVec3::ZERO).placement));
        assert_eq!(source(&format!("[{}]", define("t/turns"))).fingerprint(), plain.fingerprint(), "no re-bake for nothing");
    }
}
