use glam::Vec3;

use crate::{Level, LevelError};

fn field(repeat: &str) -> Result<Level, LevelError> {
    Level::parse(&format!(
        "(name: \"field\", cameras: [(name: \"c\", eye: (0, 5, 5), target: (0, 0, 0))],
        objects: [(name: \"floor\", shape: Ground(size: (50, 50)), at: (0, 0, 0))], repeat: [{repeat}])"
    ))
}

fn problem(repeat: &str) -> String {
    field(repeat).expect_err("it is wrong").to_string()
}

const HUTS: &str = r#"(name: "hut", count: (4, 3), spacing: (10, 8), at: (1, 0, 2), stray: 2, turned: true, seed: 7,
    objects: [(name: "wall", shape: Box(size: (3, 2, 1)), at: (0, 0, -2), yaw: 15), (shape: Cylinder(radius: 0.2, height: 1), at: (1, 0, 0))],
    placed: [(name: "cat", id: "made/up", at: (1, 0, 1))])"#;

/// The copies are as many as the file says, beside the level's own objects, and nothing of `repeat` is left for a host.
#[test]
fn a_repeat_is_written_out_as_often_as_it_says() {
    let level = field(HUTS).expect("sound");
    assert_eq!((level.objects.len(), level.placed.len(), level.repeat.len()), (1 + 12 * 2, 12, 0));
    assert_eq!((level.objects[1].name.as_deref(), level.objects[2].name.as_deref()), (Some("hut-0-wall"), None));
    assert_eq!(level.objects[23].name.as_deref(), Some("hut-11-wall"));
    assert!(level.placed_named("hut-11-cat").is_some());
}

/// Without chances the copies stand in columns and rows round the middle.
#[test]
fn copies_stand_in_columns_and_rows() {
    let level = field(r#"(name: "post", count: (3, 2), spacing: (10, 4), at: (1, 0, 2), objects: [(shape: Box(size: (1, 1, 1)), at: (0, 0.5, 1))])"#).expect("sound");
    let at: Vec<_> = level.objects[1..].iter().map(|o| o.at.to_array()).collect();
    assert_eq!(at, [[-9.0, 0.5, 1.0], [1.0, 0.5, 1.0], [11.0, 0.5, 1.0], [-9.0, 0.5, 5.0], [1.0, 0.5, 5.0], [11.0, 0.5, 5.0]]);
}

/// The same file, the same level; pinned numbers, so on another machine too. Another seed, another one.
#[test]
fn the_same_seed_gives_the_same_level() {
    let level = field(HUTS).expect("sound");
    assert_eq!(level, field(HUTS).expect("sound"));
    assert_ne!(level, field(&HUTS.replace("seed: 7", "seed: 8")).expect("sound"));
    let bits = level.objects.iter().flat_map(|o| o.at.to_array()).chain(level.objects.iter().map(|o| o.yaw));
    let print = bits.fold(0xcbf2_9ce4_8422_2325_u64, |h, v| (h ^ u64::from(v.to_bits())).wrapping_mul(0x100_0000_01b3));
    assert_eq!(print, PINNED, "the level a file gives has changed: saves and measurements of such levels no longer compare");
}

const PINNED: u64 = 1_557_041_214_644_582_320;

/// Every copy stays within its stray, and its parts keep their places to each other however it is turned.
#[test]
fn a_copy_moves_and_turns_as_one() {
    let level = field(HUTS).expect("sound");
    let mut turns = [0; 4];
    for (i, parts) in level.objects[1..].chunks(2).enumerate() {
        let turn = glam::Quat::from_rotation_y((parts[0].yaw - 15.0).to_radians());
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let quarter = ((parts[0].yaw - 15.0) / 90.0) as usize;
        turns[quarter] += 1;
        let middle = parts[1].at - turn * Vec3::X;
        assert!((parts[0].at - (middle + turn * Vec3::new(0.0, 0.0, -2.0))).length() < 1e-4, "copy {i} came apart");
        assert!((level.placed[i].at - (middle + turn * Vec3::new(1.0, 0.0, 1.0))).length() < 1e-4);
        #[allow(clippy::cast_precision_loss)]
        let place = Vec3::new(1.0 + ((i % 4) as f32 - 1.5) * 10.0, 0.0, 2.0 + ((i / 4) as f32 - 1.0) * 8.0);
        assert!((middle - place).abs().max_element() <= 2.0 + 1e-4, "copy {i} strayed too far");
    }
    assert!(turns.iter().filter(|n| **n > 0).count() > 1, "all copies are turned alike");
}

/// What is wrong is told by the name of the repeat, and a mistake in a part once, not for every copy.
#[test]
fn a_wrong_repeat_is_named_once() {
    assert!(problem(r#"(name: "none", count: (0, 3), spacing: (1, 1), placed: [(id: "a", at: (0, 0, 0))])"#).contains("repeat \\\"none\\\": count (0, 3)"));
    assert!(problem(r#"(name: "all", count: (90000, 90000), spacing: (1, 1), placed: [(id: "a", at: (0, 0, 0))])"#).contains("parts at most"));
    assert!(problem(r#"(name: "bare", count: (2, 2), spacing: (1, 0))"#).contains("needs objects or placed"));
    assert!(problem(r#"(name: "bare", count: (2, 2), spacing: (1, 0))"#).contains("spacing must be > 0"));
    let flat = problem(r#"(name: "flat", count: (20, 20), spacing: (1, 1), objects: [(name: "lid", shape: Box(size: (1, 0, 1)), at: (0, 0, 0))])"#);
    assert_eq!(flat.matches("box size").count(), 1, "{flat}");
    let twice = problem(r#"(name: "a", count: (1, 1), spacing: (1, 1), placed: [(name: "x", id: "a", at: (0, 0, 0))]), (name: "a", count: (1, 1), spacing: (1, 1), placed: [(name: "x", id: "a", at: (0, 0, 0))])"#);
    assert!(twice.contains("defined twice"), "{twice}");
}
