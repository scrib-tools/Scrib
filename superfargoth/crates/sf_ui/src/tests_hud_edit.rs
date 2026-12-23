//! Lining a dragged part up (`hud_edit.rs`).
#![allow(clippy::float_cmp)] // exact values copied, not computed

use crate::hud_edit::{SnapAxis, snapped};

const AXIS: SnapAxis = SnapAxis { length: 1000.0, safe: 25.0, others: &[(300.0, 380.0)], grid: None };

#[test]
fn a_part_snaps_to_edges_middle_and_neighbours_within_reach() {
    let snap = |start| snapped(start, 100.0, 8.0, &AXIS);
    assert_eq!([snap(30.0), snap(870.0), snap(445.0)], [25.0, 875.0, 450.0], "the safe edges and the middle");
    assert_eq!([snap(305.0), snap(373.0)], [300.0, 380.0], "begins where the other begins or ends");
    assert_eq!([snap(203.0), snap(283.0)], [200.0, 280.0], "ends where the other begins or ends");
    assert_eq!(snap(294.0), 290.0, "middle on middle is nearer than beginning on beginning");
    assert_eq!([snap(600.0), snap(34.0)], [600.0, 34.0], "out of reach");
    assert_eq!(snapped(30.0, 100.0, 0.0, &AXIS), 30.0, "turned off");
    assert_eq!(snapped(25.0, 100.0, 0.0, &AXIS), 25.0);
}

#[test]
fn the_grid_counts_from_the_middle_and_yields_to_all_else() {
    let axis = SnapAxis { grid: Some(30.0), ..AXIS };
    // Lines at 500 and every 30 from it: 590, 620, 650, ...
    assert_eq!(snapped(593.0, 100.0, 8.0, &axis), 590.0);
    assert_eq!(snapped(605.0, 80.0, 8.0, &axis), 610.0, "its middle and its end count as well: 650");
    // 890 is a line for its beginning and nearer than the safe edge at 875, which wins.
    assert_eq!(snapped(883.0, 100.0, 8.0, &axis), 875.0);
}
