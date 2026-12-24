//! The breakables' records: the shipped file, and a made-up mod over it.

use std::sync::LazyLock;

use super::*;
use crate::breakable::destructible_def;

pub(crate) static SHIPPED: LazyLock<BreakClasses> = LazyLock::new(|| of(&[]));

pub(crate) fn class(name: &str) -> Arc<BreakClass> {
    SHIPPED.get(name).cloned().expect("a shipped class")
}

/// The shipped file with `mods` over it; nothing is wrong with any.
fn of(mods: &[&str]) -> BreakClasses {
    let shipped = mw_base::GAME.text("records/breakables.ron");
    let (classes, issues) = BreakClasses::from_files(&[&[shipped.as_str()], mods].concat());
    assert!(issues.is_empty(), "{issues:?}");
    classes
}

fn name(c: &BreakClasses, source: Source, id: &str, model: &str) -> Option<String> {
    c.class_of(source, id, model).map(|c| c.id.as_str().to_owned())
}

#[test]
fn a_basket_breaks_loose_and_as_a_container() {
    for (source, id, model) in [(Source::Misc, "Misc_made_up_Basket_01", ""), (Source::Container, "any", r"o\Contain_basket_01.NIF")] {
        assert_eq!(name(&SHIPPED, source, id, model).as_deref(), Some("basket"));
    }
    // Statics are in the far bake's key: none is added.
    assert_eq!(name(&SHIPPED, Source::Static, "furn_basket_01", ""), None);
    assert_eq!(class("basket").material, crate::material::STRAW);
}

#[test]
fn a_made_up_mod_makes_one_more_object_breakable() {
    const ID: &str = "quux_lantern_07";
    assert_eq!(name(&SHIPPED, Source::Misc, ID, ""), None);
    let one = of(&[r#"[define(kind: "mw.break.object", id: "quux_lantern_07", value: (class: "glass"))]"#]);
    assert_eq!(name(&one, Source::Misc, ID, "").as_deref(), Some("glass"));
    assert_eq!(name(&one, Source::Misc, "quux_lantern_08", ""), None);
    // A class of its own, a shipped one changed, a shipped object that stays whole.
    let more = of(&[r#"[
        define(kind: "mw.break.class", id: "quux", value: (
            material: "stone", health: points(3.5), pieces: (of: clay), names: [(of: [misc], words: ["quux"])],
        )),
        patch(kind: "mw.break.class", id: "crate", set: { "health": points(40.0) }),
        define(kind: "mw.break.object", id: "misc_com_bottle_01", value: ()),
    ]"#]);
    assert_eq!(name(&more, Source::Misc, "misc_com_bottle_01", ""), None);
    assert_eq!(name(&more, Source::Misc, "misc_com_bottle_02", "").as_deref(), Some("glass"));
    let facts = BreakFacts { source: Source::Misc, id: ID, model: "", organic: false, activate_script: false, named_by_script: false };
    let Eligibility::Breakable(b) = more.classify(&facts) else { panic!("it breaks") };
    let p = BreakParams::default();
    let def = destructible_def(&RecordId::new(ID), &b, &p).expect("a def");
    assert!((def.health - 3.5).abs() < 1e-6 && b.class.material == crate::material::STONE);
    assert!((more.get("crate").expect("a crate").hit_points(&p) - 40.0).abs() < 1e-6);
    assert_eq!(more.classify(&BreakFacts { named_by_script: true, ..facts }), Eligibility::Refused(b.class, Refusal::NamedByScript));
}

#[test]
fn what_is_wrong_is_told_and_left_out() {
    let (c, issues) = BreakClasses::from_files(&[r#"[
        define(kind: "mw.break.class", id: "a", value: (material: "cheese", health: points(1.0), pieces: (of: wood))),
        define(kind: "mw.break.class", id: "b", value: (material: "wood", health: tunable("nothing"), pieces: (of: wood))),
        define(kind: "mw.break.object", id: "c", value: (class: "a")),
    ]"#]);
    assert_eq!((c.get("a"), c.get("b"), issues.len()), (None, None, 3), "{issues:?}");
}
