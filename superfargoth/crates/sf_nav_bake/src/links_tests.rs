//! Link rules from the shipped move rules and the tunables (nav.md "Links").

use glam::Vec3;
use sf_action::{BASE_RULES, CharacterParams, Origin, RuleSet, RuleSetBuilder, TRAVERSAL_RULES};
use sf_controller::MoverParams;
use sf_nav::{
    AgentClass, AgentClassId, AreaDef, AreaId, AreaTable, BuildConfig, LinkReport, MAX_CLASSES,
    NavBackend, PolyFlags, TileInput, TraverseEnvelope, TraverseKind,
};
use sf_nav_recast::{RecastBackend, RecastConfig};
use sf_tunables::{SetBy, Tunables};

use super::links::{TUNABLES, link_rules, links_enabled, traverse_envelope};

const GROUND: AreaId = AreaId(1);

fn shipped() -> RuleSet {
    rules(&TRAVERSAL_RULES)
}

/// The base rules and `traversal`.
fn rules(traversal: &str) -> RuleSet {
    RuleSetBuilder::new()
        .add_ron(&Origin::Framework, &BASE_RULES)
        .add_ron(&Origin::Framework, traversal)
        .build()
        .unwrap()
}

fn store(set: &[(&str, &str)]) -> Tunables {
    let mut t = Tunables::default();
    t.register_all(TUNABLES).unwrap();
    for (name, value) in set {
        let id = t.id(name).unwrap();
        t.set_text_by(id, value, SetBy::CommandLine).unwrap();
    }
    t
}

fn envelope(rules: &RuleSet, t: &Tunables) -> TraverseEnvelope {
    let (body, mover) = (CharacterParams::default(), MoverParams::default());
    traverse_envelope(rules, &body, &mover, t)
}

#[test]
fn the_envelope_is_what_the_move_rules_say() {
    let t = store(&[]);
    let e = envelope(&shipped(), &t);
    println!("{e:?}");
    let h = CharacterParams::default().height;
    assert_eq!(e.mantle, (0.3 * h, 1.25 * h));
    assert_eq!(e.vault, (0.45 * h, 0.7 * h));
    assert_eq!((e.vault_depth, e.vault_room), (0.33 * h, 0.9 * h));
    // A drop stays under the hard landing, a jump under the arc.
    let fall = (2.0 * MoverParams::default().gravity * e.max_drop).sqrt();
    assert!(fall > 8.0 && fall < 9.0, "{fall}");
    assert!(e.max_jump_gap > 1.0 && e.max_jump_gap < 4.0);
    assert!(e.jump_rise > 0.0);

    // A rule file with other bands gives other limits; without a move there is no link of its kind.
    let moved = TRAVERSAL_RULES.replace("(0.85, 1.25)", "(0.85, 1.1)");
    assert_eq!(envelope(&rules(&moved), &t).mantle, (0.3 * h, 1.1 * h));
    let e = envelope(&rules("[]"), &t);
    assert_eq!((e.mantle, e.vault), ((0.0, 0.0), (0.0, 0.0)));
    assert!(e.max_drop > 0.0 && e.max_jump_gap > 0.0);
}

/// Links over a 1 m block on an 8 m floor, with the settings of `t`.
fn bake(t: &Tunables) -> LinkReport {
    let cfg = BuildConfig {
        class: AgentClass {
            id: AgentClassId(0),
            radius: 0.3,
            height: 1.8,
            max_climb: 0.4,
            max_slope_deg: 45.0,
            can_swim: false,
            links: link_rules(t, envelope(&shipped(), t), GROUND),
        },
        cell_size: 0.2,
        cell_height: 0.1,
        tile_cells: 40,
        detail_spacing: 1.2,
        detail_error: 0.1,
    };
    let area = AreaDef {
        id: GROUND,
        name: "ground".into(),
        cost: [1.0; MAX_CLASSES],
        flags: PolyFlags::WALK,
    };
    let mut input = TileInput::default();
    // Floor, a face and a top: a step across the tile.
    for (x0, y0, x1, y1) in [
        (-4.0, 0.0, 4.0, 0.0),
        (4.0, 0.0, 4.0, 1.0),
        (4.0, 1.0, 12.0, 1.0),
    ] {
        let n = u32::try_from(input.verts.len()).unwrap();
        input.verts.extend([
            Vec3::new(x0, y0, -4.0),
            Vec3::new(x0, y0, 12.0),
            Vec3::new(x1, y1, 12.0),
            Vec3::new(x1, y1, -4.0),
        ]);
        input.tris.extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]);
        input.tri_areas.extend([GROUND; 2]);
    }
    let b = RecastBackend::new(RecastConfig::new(vec![cfg.clone()])).unwrap();
    let areas = AreaTable::new(vec![area]).unwrap();
    b.link_report(&input, &cfg, &areas).unwrap()
}

#[test]
fn an_override_changes_the_links() {
    let plain = bake(&store(&[]));
    let count = |r: &LinkReport, k| r.links.iter().filter(|l| l.kind == k).count();
    assert_eq!(count(&plain, TraverseKind::Mantle), 8);
    assert_eq!(count(&plain, TraverseKind::Drop), 8);
    let of = |name, value| bake(&store(&[(name, value)]));
    assert_eq!(of("ai.nav.link.spacing_m", "2.0").links.len(), 8);
    assert!(of("ai.nav.link.dedupe_m", "3.0").links.len() < 8);
    assert_eq!(of("ai.nav.link.max_per_tile", "5").links.len(), 5);
    // 0.95 of the height is in reserve: a 1 m drop is too deep.
    let r = of("ai.nav.link.drop_margin", "0.95");
    assert_eq!(count(&r, TraverseKind::Drop), 0);
    let gap = |t: &Tunables| envelope(&shipped(), t).max_jump_gap;
    assert!(gap(&store(&[("ai.nav.link.jump_margin", "0.5")])) < gap(&store(&[])));
}

#[test]
fn a_world_bake_looks_for_links_only_when_told() {
    assert!(!links_enabled(&store(&[])));
    assert!(!links_enabled(&Tunables::default()));
    assert!(links_enabled(&store(&[("ai.nav.link.enabled", "true")])));
}
