//! `IN38a` exact tests: the breakable set on synthetic records (each class, chests and hard
//! materials out, organic and scripted refused), the per-class def, the damage rows and the switch.

// Healths and factors are compared exactly: they are the declarations' literals, copied unchanged.
#![allow(clippy::float_cmp)]

use sf_interaction::{BreakAction, TagId};
use sf_records::RecordId;

use crate::break_class::tests::{SHIPPED, class};
use crate::breakable::{
    BreakFacts, Breakable, Eligibility as E, Refusal, Source, damage_rules,
    destructible_def, kind, material, without_disable_calls,
};
use crate::tunables::BreakParams;

/// A `CONT`'s facts from its model path (its id is an editor name that decides nothing, BG-42); a
/// `MISC`'s or `STAT`'s from its id.
fn classify(facts: &BreakFacts) -> E {
    SHIPPED.classify(facts)
}

fn facts(source: Source, name: &str) -> BreakFacts<'_> {
    let (id, model) = if source == Source::Container { ("any_editor_id", name) } else { (name, "") };
    BreakFacts { source, id, model, organic: false, activate_script: false, named_by_script: false }
}

fn ok(name: &str, spills: bool) -> E {
    E::Breakable(Breakable { class: class(name), spills })
}

#[test]
fn each_class_from_its_record() {
    for (source, id, want) in [
        (Source::Container, r"o\Contain_crate_01.NIF", ok("crate", true)),
        (Source::Container, r"o\contain_DE_crate_logo.NIF", ok("crate", true)),
        (Source::Container, r"o\contain_barrel10.nif", ok("barrel", true)),
        (Source::Container, "o/Contain_urn_05.NIF", ok("urn", true)),
        (Source::Container, r"o\Contain_Com_Sack_02.NIF", ok("sack", true)),
        (Source::Container, r"o\contain_sack00.nif", ok("sack", true)),
        (Source::Misc, "misc_com_redware_cup", ok("pottery", false)),
        (Source::Misc, "misc_de_pot_redware_03", ok("pottery", false)),
        (Source::Misc, "misc_com_bottle_07", ok("glass", false)),
        (Source::Misc, "misc_de_glass_green_01", ok("glass", false)),
        (Source::Static, "furn_de_urn_01", ok("urn", false)),
        (Source::Static, "furn_com_pot_02", ok("pottery", false)),
    ] {
        assert_eq!(classify(&facts(source, id)), want, "{id}");
    }
}

#[test]
fn chests_hard_materials_and_architecture_stay_out() {
    for (source, id) in [
        (Source::Container, r"o\Contain_chest_small_01.NIF"),
        (Source::Container, r"o\contain_chest10.nif"),
        (Source::Container, r"o\contain_corpse00.nif"),
        (Source::Container, r"f\furn_dwrv_cabinet00.nif"),
        // A Dwemer barrel is metal; a kollop is a shell.
        (Source::Container, r"o\contain_dwrv_barrel00.nif"),
        (Source::Container, r"f\furn_shell00.nif"),
        (Source::Container, ""),
        (Source::Misc, "misc_imp_silverware_cup"),
        (Source::Misc, "misc_com_wood_bowl_01"),
        (Source::Misc, "misc_dwrv_bowl00"),
        (Source::Misc, "misc_com_broom_01"),
        (Source::Static, "ex_de_urn_tower_01"),
        (Source::Static, "in_redware_pot_wall"),
        (Source::Static, "furn_de_table_01"),
        // A `STAT` id with a pot token but a hard material.
        (Source::Static, "furn_dwrv_pot_00"),
    ] {
        assert_eq!(classify(&facts(source, id)), E::Not, "{id}");
        let f = facts(source, id);
        assert_eq!(SHIPPED.class_of(source, f.id, f.model), None, "{id}");
    }
}

/// BG-42: a `CONT`'s id decides nothing, its model does (the game's crates are `crate_01`,
/// `CharGen_crate_01`, ..., all on `contain_crate_*` models).
#[test]
fn container_class_comes_from_the_model_not_the_id() {
    let cont = |id, model| BreakFacts { id, model, ..facts(Source::Container, "") };
    assert_eq!(classify(&cont("CharGen_crate_01", r"o\Contain_crate_01.NIF")), ok("crate", true));
    assert_eq!(classify(&cont("com_sack_02", r"o\Contain_Com_Sack_02.NIF")), ok("sack", true));
    assert_eq!(classify(&cont("contain_crate_01", r"o\contain_chest10.nif")), E::Not);
    // A `MISC` keeps its id tokens: the model is not read.
    let pot = BreakFacts { model: r"m\misc_com_wood_bowl_01.nif", ..facts(Source::Misc, "misc_com_redware_cup") };
    assert_eq!(classify(&pot), ok("pottery", false));
}

/// BG-42: a script's `Disable` of a record is cut out of the text its names come from; every other
/// mention stays.
#[test]
fn disable_calls_are_cut_and_nothing_else() {
    let text = "begin c\n\"CharGen Boat\"->Disable\n\t\"CharGen_crate_01\" -> disable ; hide\ncrate_02->DISABLE\n\
                \"quest_crate\"->Enable\nif ( \"other\"->GetDisabled )\nset x to \"kept\"->disabled_flag\nend";
    assert_eq!(
        without_disable_calls(text),
        "begin c\n\n\t ; hide\n\n\"quest_crate\"->Enable\nif ( \"other\"->GetDisabled )\nset x to \"kept\"->disabled_flag\nend"
    );
    // No target or a longer function name leaves the text whole.
    for whole in ["->Disable", "  ->  Disable", "a->Disabled", "x -> DisableLevitation"] {
        assert_eq!(without_disable_calls(whole), whole);
    }
}

#[test]
fn organic_and_scripted_records_are_refused() {
    let crate_id = r"o\Contain_crate_01.NIF";
    let organic = BreakFacts { organic: true, ..facts(Source::Container, crate_id) };
    assert_eq!(classify(&organic), E::Refused(class("crate"), Refusal::Organic));
    let scripted = BreakFacts { activate_script: true, ..facts(Source::Container, crate_id) };
    assert_eq!(classify(&scripted), E::Refused(class("crate"), Refusal::ActivateScript));
    let named = BreakFacts { named_by_script: true, ..facts(Source::Misc, "misc_com_bottle_01") };
    assert_eq!(classify(&named), E::Refused(class("glass"), Refusal::NamedByScript));
    // The organic flag is a container's; a refused record's class is still reported.
    let all = BreakFacts { organic: true, activate_script: true, named_by_script: true, ..facts(Source::Container, r"o\Contain_urn_01.NIF") };
    assert_eq!(classify(&all), E::Refused(class("urn"), Refusal::Organic));
    // The organic flag means nothing outside `CONT`.
    let misc = BreakFacts { organic: true, ..facts(Source::Misc, "misc_com_redware_plate") };
    assert_eq!(classify(&misc), ok("pottery", false));
}

#[test]
fn def_per_class_removes_at_zero_with_its_debris() {
    let p = BreakParams::default();
    // Each base names its own cut set, lowercase (IN1d1).
    for (b, hp, mat, base, spill) in [
        (Breakable { class: class("crate"), spills: true }, 15.0, material::WOOD, "Contain_Crate_01", BreakAction::SpillContents),
        (Breakable { class: class("barrel"), spills: true }, 20.0, material::WOOD, "contain_barrel_01", BreakAction::SpillContents),
        (Breakable { class: class("urn"), spills: true }, 10.0, material::CLAY, "contain_urn_01", BreakAction::SpillContents),
        (Breakable { class: class("urn"), spills: false }, 10.0, material::CLAY, "contain_urn_01", BreakAction::None),
        (Breakable { class: class("sack"), spills: true }, 8.0, material::CLOTH, "contain_sack_01", BreakAction::SpillContents),
        (Breakable { class: class("pottery"), spills: false }, 2.0, material::CLAY, "misc_de_pot_redware_01", BreakAction::None),
        (Breakable { class: class("glass"), spills: false }, 1.0, material::GLASS, "misc_de_glass_green_01", BreakAction::None),
    ] {
        assert_eq!(b.class.material, mat, "{b:?}");
        let d = destructible_def(&RecordId::new(base), &b, &p).expect("a def");
        assert_eq!(d.health, hp, "{b:?}");
        assert_eq!(d.stages.len(), 1, "{b:?}");
        let s = &d.stages[0];
        assert_eq!((s.at, s.model.clone(), s.chunks.clone(), s.effect.clone()), (0.0, None, None, None), "{b:?}");
        assert_eq!(s.debris.as_slice(), &[RecordId::new(&format!("mw_debris:{}", base.to_ascii_lowercase()))], "{b:?}");
        assert_eq!(s.on_break, spill, "{b:?}");
        assert!(!d.ignore_external && d.loot.is_none() && d.salvage.is_empty(), "{b:?}");
    }
    // A tuned health is read from the params.
    let tuned = BreakParams { barrel_hp: 33.0, ..p };
    let barrel = RecordId::new("contain_barrel_01");
    assert_eq!(destructible_def(&barrel, &Breakable { class: class("barrel"), spills: true }, &tuned).map(|d| d.health), Some(33.0));
}

#[test]
fn damage_rows() {
    let rows = damage_rules(&BreakParams::default());
    let factor = |k: TagId, m: TagId| rows.iter().find(|r| (r.0, r.1) == (k, m)).map(|r| r.2);
    assert_eq!(rows.len(), 4 * 8 + 1);
    for m in crate::Material::ALL.map(crate::Material::tag) {
        assert_eq!(factor(kind::BLUNT, m), Some(1.0));
        assert_eq!(factor(kind::BLADE, m), Some(0.5));
        assert_eq!(factor(kind::ARROW, m), Some(0.25));
        assert_eq!(factor(kind::HAND, m), Some(0.25));
    }
    assert_eq!(factor(kind::FIRE, material::WOOD), Some(1.5));
    // Fire on the other materials is the shell's default (1): no row.
    for m in [material::CLAY, material::GLASS, material::CLOTH] {
        assert_eq!(factor(kind::FIRE, m), None);
    }
    // No pair twice.
    let mut keys: Vec<_> = rows.iter().map(|r| (r.0, r.1)).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), rows.len());
}

#[test]
fn classic_yields_no_def_and_no_rows() {
    let classic = BreakParams { enabled: false, ..BreakParams::default() };
    for name in ["crate", "barrel", "urn", "sack", "pottery", "glass"] {
        assert_eq!(destructible_def(&RecordId::new("contain_crate_01"), &Breakable { class: class(name), spills: true }, &classic), None, "{name}");
    }
    assert!(damage_rules(&classic).is_empty());
    // The verdict itself is the same (the cook's counts do not change).
    assert_eq!(classify(&facts(Source::Container, r"o\Contain_crate_01.NIF")), ok("crate", true));
}

// `IN38b3c`: the spill maths and the `mw.loose` blob.

use sf_rpg::{AttrValue, Attrs};

use crate::breakable::{LooseItem, draw, health_loss, kept_count, lost_fraction, scatter, spill_draw};
use crate::tunables::SpillParams;

#[test]
fn spill_loss_ramps_from_the_knee_and_gold_never_breaks() {
    let p = SpillParams::default();
    // Defaults: knee 0.5, span 2, max 0.9.
    assert_eq!(lost_fraction(0.0, &p), 0.0);
    assert_eq!(lost_fraction(0.5, &p), 0.0);
    assert!((lost_fraction(1.5, &p) - 0.45).abs() < 1e-6);
    assert_eq!(lost_fraction(2.5, &p), 0.9);
    assert_eq!(lost_fraction(40.0, &p), 0.9);
    // No loss keeps every piece whatever the draw; 10 at 0.9 keeps exactly one (floor(9 + u) = 9).
    for u in [0.0, 0.5, 0.999] {
        assert_eq!(kept_count(10, 0.0, u, false), 10);
        assert_eq!(kept_count(10, 0.9, u, false), 1);
        assert_eq!(kept_count(25, 0.9, u, true), 25, "gold");
    }
    // A single piece is lost with probability `lost`: iff u >= 1 - lost.
    assert_eq!(kept_count(1, 0.25, 0.74, false), 1);
    assert_eq!(kept_count(1, 0.25, 0.75, false), 0);
    assert_eq!(kept_count(0, 0.9, 0.5, false), 0);
}

#[test]
fn spill_condition_loss_is_capped_and_zero_without_overkill() {
    let p = SpillParams::default();
    // Defaults: 0.5 of full per unit of overkill, at most 0.75.
    assert_eq!(health_loss(0.0, 400, &p), 0);
    assert_eq!(health_loss(0.5, 400, &p), 100);
    assert_eq!(health_loss(0.3, 7, &p), 2, "ceil(0.15 * 7)");
    assert_eq!(health_loss(2.5, 400, &p), 300);
    assert_eq!(health_loss(9.0, 400, &p), 300);
}

#[test]
fn spill_draws_and_scatter_are_seeded_and_inside_the_footprint() {
    let p = SpillParams::default();
    for index in 0..32 {
        for k in [draw::COUNT, draw::RADIUS, draw::ANGLE, draw::YAW] {
            let u = spill_draw(7, index, k);
            assert!((0.0..1.0).contains(&u), "{u}");
            assert_eq!(u.to_bits(), spill_draw(7, index, k).to_bits());
        }
        let s = scatter(7, index, &p);
        assert_eq!(s, scatter(7, index, &p));
        let flat = s.offset.x.hypot(s.offset.z);
        assert!(flat <= p.radius_m + 1e-6, "{flat}");
        #[allow(clippy::cast_precision_loss)]
        let lift = p.lift_m + index as f32 * p.layer_m;
        assert!((s.offset.y - lift).abs() < 1e-6);
        assert!(s.rotation.is_normalized());
    }
    assert_ne!(spill_draw(7, 0, draw::COUNT).to_bits(), spill_draw(8, 0, draw::COUNT).to_bits());
    assert_ne!(spill_draw(7, 0, draw::COUNT).to_bits(), spill_draw(7, 1, draw::COUNT).to_bits());
}

#[test]
fn loose_blob_round_trips_and_refuses_other_versions() {
    for loose in [
        LooseItem { count: 25, owned: true, health: None, charge: None, extra: Attrs::new() },
        LooseItem { count: 1, owned: false, health: Some(0), charge: None, extra: Attrs::new() },
        LooseItem { count: u32::MAX, owned: true, health: Some(100), charge: None, extra: Attrs::new() },
    ] {
        let blob = loose.encode();
        assert_eq!(blob.len(), 10);
        assert_eq!(LooseItem::decode(&blob), Some(loose));
    }
    let blob = LooseItem { count: 3, owned: false, health: None, charge: None, extra: Attrs::new() }.encode();
    assert_eq!(&blob[..], &[1, 3, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
    let mut v2 = blob.clone();
    v2[0] = 2;
    assert_eq!(LooseItem::decode(&v2), None);
    assert_eq!(LooseItem::decode(&blob[..9]), None);
    let used = LooseItem { count: 3, owned: false, health: None, charge: Some(12.5), extra: Attrs::new() };
    let v2 = used.encode();
    assert_eq!((v2[0], &v2[1..10], &v2[10..]), (2, &blob[1..], &12.5_f32.to_le_bytes()[..]));
    assert_eq!(LooseItem::decode(&v2), Some(used));
    assert_eq!(LooseItem::decode(&v2[..10]), None);
}

/// What else a stack says of its pieces lies with them (v3), beside a full, a used and an empty charge; the blobs above, as
/// older saves hold them, stay readable. A cut or longer one is refused.
#[test]
fn a_loose_blob_keeps_the_other_properties_of_its_stack() {
    let extra = Attrs::new().with("made_up.soul", AttrValue::Id(RecordId::new("made_up_rat"))).with("made_up.mark", AttrValue::Int(-7));
    for (health, charge) in [(None, None), (Some(3), Some(12.5)), (None, Some(0.0))] {
        let loose = LooseItem { count: 2, owned: true, health, charge, extra: extra.clone() };
        let blob = loose.encode();
        assert_eq!(blob[0], 3);
        assert_eq!(LooseItem::decode(&blob), Some(loose));
        assert_eq!(LooseItem::decode(&blob[..blob.len() - 1]), None);
        assert_eq!(LooseItem::decode(&[&blob[..], &[0]].concat()), None);
    }
}
