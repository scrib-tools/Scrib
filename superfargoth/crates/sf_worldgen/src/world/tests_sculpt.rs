//! Ground shaped by hand stays over a new bake: the same recipe, another recipe, a finer grid; what would be lost is said.

use super::sculpt::{Sculpt, picture_in, picture_out};
use super::tests::{GEOLOGY, RECIPE};
use super::*;

struct World(tempfile::TempDir);

impl World {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn out(&self) -> PathBuf {
        self.0.path().join("out")
    }

    fn bake(&self, recipe: &str) -> Result<WorldReport> {
        std::fs::write(self.0.path().join("small.toml"), recipe).unwrap();
        std::fs::write(self.0.path().join("rocks.toml"), GEOLOGY).unwrap();
        run_world(&WorldRequest { recipe: self.0.path().join("small.toml"), seed: None, out: self.out(), sets: Vec::new(), bare: false })
    }

    fn heights(&self) -> Vec<f32> {
        Guide::read(&self.out()).unwrap().heights
    }

    /// A hill of 40 m, 5 samples round sample (70, 50) of the 101 x 101 world.
    fn shape(&self) {
        let mut z = self.heights();
        hill().for_each(|(i, d)| z[i] += d);
        std::fs::write(self.out().join("heights.f32"), z.iter().flat_map(|z| z.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    }
}

fn hill() -> impl Iterator<Item = (usize, f32)> {
    (0..101 * 101).filter_map(|i| {
        let away = ((i % 101) as f32 - 70.0).hypot((i / 101) as f32 - 50.0);
        (away < 5.0).then_some((i, 40.0 * (1.0 - away / 5.0)))
    })
}

fn near(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.002)
}

/// The recipe with half the relief: other ground everywhere on land.
fn lower() -> String {
    RECIPE.replace("relief_m = 200", "relief_m = 100")
}

#[test]
fn a_hill_shaped_by_hand_stands_on_the_new_ground() {
    let (w, plain) = (World::new(), World::new());
    let first = w.bake(RECIPE).unwrap();
    assert!(first.stats.sculpt.is_none());
    assert_eq!(first.hash, w.bake(RECIPE).unwrap().hash, "a bake nobody touched stays as it is");
    w.shape();
    let shaped = w.heights();
    let same = w.bake(RECIPE).unwrap();
    assert!(near(&w.heights(), &shaped));
    let s = same.stats.sculpt.unwrap();
    assert_eq!((s.samples, s.moved, s.outside), (hill().count(), None, 0));
    assert!((s.highest_m - 40.0).abs() < 0.01 && s.deepest_m == 0.0, "{s:?}");
    // Two more bakes, another recipe: the new ground, and the hill on it.
    for _ in 0..2 {
        w.bake(&lower()).unwrap();
    }
    plain.bake(&lower()).unwrap();
    let mut wanted = plain.heights();
    assert!(!near(&wanted, &shaped));
    hill().for_each(|(i, d)| wanted[i] += d);
    assert!(near(&w.heights(), &wanted));
    // And back: what was said about the ground under it is true.
    let back = w.bake(RECIPE).unwrap().stats.sculpt.unwrap();
    assert!(near(&w.heights(), &shaped));
    assert!(back.moved.unwrap().1.abs() > 1.0, "{back:?}");
}

#[test]
fn rock_and_slopes_follow_the_hand() {
    let w = World::new();
    let before = w.bake(RECIPE).unwrap().stats;
    let mut z = w.heights();
    // A plateau with walls, far steeper than any ground here.
    (0..z.len()).filter(|i| (60..80).contains(&(i % 101)) && (40..60).contains(&(i / 101))).for_each(|i| z[i] += 300.0);
    std::fs::write(w.out().join("heights.f32"), z.iter().flat_map(|z| z.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let after = w.bake(RECIPE).unwrap().stats;
    assert!(after.cliff_share > before.cliff_share, "{} {}", before.cliff_share, after.cliff_share);
    assert!(after.height_m[3] > before.height_m[3] + 100.0);
}

#[test]
fn the_tiles_alone_shape_an_empty_folder_and_a_finer_grid() {
    let (w, other) = (World::new(), World::new());
    w.bake(RECIPE).unwrap();
    w.shape();
    w.bake(RECIPE).unwrap();
    std::fs::create_dir_all(other.out().join("sculpt")).unwrap();
    for e in std::fs::read_dir(w.out().join("sculpt")).unwrap().flatten().filter(|e| e.file_name() != "ground.f32") {
        std::fs::copy(e.path(), other.out().join("sculpt").join(e.file_name())).unwrap();
    }
    let hand = Sculpt::read(&other.out()).unwrap().unwrap();
    // Twice as fine: the hill's top is on a sample of both grids, and its foot is as wide.
    let fine = Frame::new([1600.0, 1600.0], 0.0, 8.0);
    let mut z = vec![0.0; fine.w * fine.h];
    hand.lay_on(&fine, &mut z);
    assert!((z[100 * fine.w + 140] - 40.0).abs() < 0.01);
    assert!((z[100 * fine.w + 141] - 36.0).abs() < 0.01, "halfway between two samples: halfway between their heights");
    // Smaller than the hill's place: gone, and said.
    let small = Frame::new([320.0, 320.0], 0.0, 16.0);
    let s = hand.lay_on(&small, &mut vec![0.0; small.w * small.h]);
    assert_eq!((s.samples, s.outside), (0, hill().count()));
    other.bake(RECIPE).unwrap();
    assert!(near(&other.heights(), &w.heights()));
}

#[test]
fn work_that_would_be_lost_stops_the_bake() {
    let w = World::new();
    w.bake(RECIPE).unwrap();
    // As a world of before this existed.
    std::fs::remove_dir_all(w.out().join("sculpt")).unwrap();
    w.bake(RECIPE).unwrap();
    std::fs::remove_dir_all(w.out().join("sculpt")).unwrap();
    w.shape();
    let shaped = w.heights();
    let why = w.bake(RECIPE).unwrap_err().to_string();
    assert!(why.contains("changed by hand"), "{why}");
    assert_eq!(w.heights(), shaped);
}

#[test]
fn broken_files_are_told() {
    let w = World::new();
    w.bake(RECIPE).unwrap();
    w.shape();
    w.bake(RECIPE).unwrap();
    let own = w.out().join("sculpt");
    std::fs::write(own.join("ground.f32"), [0; 7]).unwrap();
    assert!(Sculpt::read(&w.out()).is_err());
    std::fs::remove_file(own.join("ground.f32")).unwrap();
    for bad in ["{", r#"{"format":1,"dims":[4294967296,4294967296],"spacing_m":1,"origin_m":[0,0],"tiles":[]}"#, r#"{"format":1,"dims":[101,101],"spacing_m":16,"origin_m":[0,0],"tiles":[[9,0]]}"#] {
        std::fs::write(own.join("sculpt.json"), bad).unwrap();
        assert!(Sculpt::read(&w.out()).is_err(), "{bad}");
    }
}

#[test]
fn a_picture_goes_out_and_only_what_was_painted_comes_back() {
    let w = World::new();
    w.bake(RECIPE).unwrap();
    let before = w.heights();
    let (path, r) = picture_out(&w.out()).unwrap();
    assert_eq!(picture_in(&w.out(), &path).unwrap(), 0);
    assert_eq!(w.heights(), before);
    // Paint one pixel white, as another program saves it: with an alpha channel.
    let mut px: Vec<u16> = before.iter().map(|z| ((z - r.low_m) / (r.high_m - r.low_m) * 65535.0).round() as u16).collect();
    px[5000] = u16::MAX;
    let save = |path: &Path, color, depth, data: Vec<u8>, w: u32| {
        let mut e = png::Encoder::new(std::fs::File::create(path).unwrap(), w, 101);
        e.set_color(color);
        e.set_depth(depth);
        e.write_header().unwrap().write_image_data(&data).unwrap();
    };
    let wide = px.iter().flat_map(|p| [p.to_be_bytes(), [255; 2]].concat()).collect();
    save(&path, png::ColorType::GrayscaleAlpha, png::BitDepth::Sixteen, wide, 101);
    assert_eq!(picture_in(&w.out(), &path).unwrap(), 1);
    let after = w.heights();
    assert!((after[5000] - r.high_m).abs() < 0.02);
    assert!((0..before.len()).all(|i| i == 5000 || before[i].to_bits() == after[i].to_bits()));
    assert_eq!(w.bake(RECIPE).unwrap().stats.sculpt.unwrap().samples, 1);
    // Eight bits, or another size: refused.
    save(&path, png::ColorType::Grayscale, png::BitDepth::Eight, vec![0; 101 * 101], 101);
    assert!(picture_in(&w.out(), &path).is_err());
    save(&path, png::ColorType::Grayscale, png::BitDepth::Sixteen, vec![0; 100 * 101 * 2], 100);
    assert!(picture_in(&w.out(), &path).is_err());
}
