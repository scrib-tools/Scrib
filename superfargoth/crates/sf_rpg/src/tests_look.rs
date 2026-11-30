//! DQ-43b exact tests (dialogue-checks.md "Tests"): a robe over a shirt uses the robe, taking it
//! off shows the shirt at once, a bare zone is 0; the fact key parses to `player.look.*` and the
//! fields without a system read `Missing`.

use smallvec::smallvec;

use crate::look::{self, LookItem, LookRules};
use crate::rules::{FactPath, FactSpec, FactTable, FactValue, NoResolver, sym};
use crate::{Attrs, EquipPlacement, EquipRules, ItemStack, Loadout, RecordId, SlotId};

/// Zones: 0 torso, 1 legs. Shirt: torso, layer 1, 20. Pants: legs, layer 1, 10. Robe: torso and
/// legs, layer 3, 60. Fine shirt: torso, layer 1, 50. A ring shows nothing.
struct Rules;

const TORSO: u32 = 1;
const LEGS: u32 = 1 << 1;

impl LookRules for Rules {
    fn zone_count(&self) -> u32 {
        2
    }

    fn item(&self, item: &RecordId) -> Option<LookItem> {
        let (zones, layer, value) = match item.as_str() {
            "shirt" => (TORSO, 1, 20.0),
            "fine_shirt" => (TORSO, 1, 50.0),
            "pants" => (LEGS, 1, 10.0),
            "robe" => (TORSO | LEGS, 3, 60.0),
            _ => return None,
        };
        Some(LookItem { zones, layer, value })
    }
}

/// One slot per item kind: robe 0, shirts 1, pants 2, ring 3.
struct Slots;

impl EquipRules for Slots {
    fn placement(&self, stack: &ItemStack) -> Option<EquipPlacement> {
        let slot = match stack.item.as_str() {
            "robe" => 0,
            "shirt" | "fine_shirt" => 1,
            "pants" => 2,
            "ring" => 3,
            _ => return None,
        };
        Some(EquipPlacement { slots: smallvec![SlotId(slot)], whole_stack: false })
    }
}

/// One zone; every item covers it on layer 1 with a value past the scale.
struct Loud;

impl LookRules for Loud {
    fn zone_count(&self) -> u32 {
        1
    }

    fn item(&self, _: &RecordId) -> Option<LookItem> {
        Some(LookItem { zones: 1, layer: 1, value: 250.0 })
    }
}

/// No zones at all.
struct NoZones;

impl LookRules for NoZones {
    fn zone_count(&self) -> u32 {
        0
    }

    fn item(&self, _: &RecordId) -> Option<LookItem> {
        None
    }
}

fn wear(loadout: &mut Loadout, item: &str) {
    let stack = loadout.add(RecordId::new(item), 1, Attrs::new()).unwrap();
    loadout.equip(stack, &Slots).unwrap();
}

fn attire(loadout: &Loadout) -> f32 {
    look::attire(&Rules, look::worn(loadout))
}

#[test]
fn the_outer_layer_shows_and_taking_it_off_shows_what_is_under() {
    let mut loadout = Loadout::new();
    assert!(attire(&loadout).abs() < f32::EPSILON, "naked: every zone bare");
    wear(&mut loadout, "shirt");
    // Torso 20, legs bare (0): mean 10.
    assert!((attire(&loadout) - 10.0).abs() < 1e-6);
    wear(&mut loadout, "pants");
    assert!((attire(&loadout) - 15.0).abs() < 1e-6);
    // The robe covers both zones: 60 each, whatever is under it.
    wear(&mut loadout, "robe");
    assert!((attire(&loadout) - 60.0).abs() < 1e-6);
    wear(&mut loadout, "ring");
    assert!((attire(&loadout) - 60.0).abs() < 1e-6, "a ring shows nothing");
    // Off with the robe: the shirt and pants show again, at once.
    assert_eq!(loadout.unequip(SlotId(0)), Some(RecordId::new("robe")));
    assert!((attire(&loadout) - 15.0).abs() < 1e-6);
    // Off with the pants: the legs are bare again (0).
    loadout.unequip(SlotId(2));
    assert!((attire(&loadout) - 10.0).abs() < 1e-6);
}

#[test]
fn on_one_layer_the_finer_item_shows_and_values_clamp() {
    let worn = [RecordId::new("shirt"), RecordId::new("fine_shirt")];
    assert!((look::attire(&Rules, &worn) - 25.0).abs() < 1e-6, "fine shirt 50 on the torso, legs bare");
    assert!((look::attire(&Rules, worn.iter().rev()) - 25.0).abs() < 1e-6, "order does not matter");

    assert!((look::attire(&Loud, &[RecordId::new("x")]) - look::FULL).abs() < 1e-6);
    assert!(look::attire(&NoZones, &[RecordId::new("x")]).abs() < f32::EPSILON);
}

#[test]
fn look_keys_parse_and_only_attire_has_a_value_yet() {
    let mut table = FactTable::new();
    let path = |table: &mut FactTable, text: &str| {
        let k = table.intern(text, &NoResolver).unwrap();
        match table.spec(k) {
            Some(FactSpec::Player(p)) => p.clone(),
            other => panic!("{text}: {other:?}"),
        }
    };
    let attire = path(&mut table, "player.look.attire");
    assert_eq!(attire, FactPath { head: sym::LOOK, arg: Some(RecordId::new(look::ATTIRE)), tail: None });
    let worn = [RecordId::new("robe")];
    assert_eq!(look::look_fact(&Rules, &worn, &attire), FactValue::Float(60.0));
    for field in ["player.look.bloody", "player.look.groomed", "player.look.hat", "player.stat.speechcraft"] {
        let p = path(&mut table, field);
        assert_eq!(look::look_fact(&Rules, &worn, &p), FactValue::Missing, "{field}");
    }
}
