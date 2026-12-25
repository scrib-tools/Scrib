//! A generated world's climates (classes.rs), on made-up classes.

use glam::DVec2;

use super::*;

fn book() -> WeatherBook {
    WeatherBook::new(presets(), [(id("bright"), climate(&[("clear", 100.0)])), (id("wet"), climate(&[("rain", 100.0)]))], precip())
}

fn file() -> ClassClimates {
    ClassClimates::parse(r#"(cell_m: 100.0, most_squares: 64, margin: 1, other: "bright", climates: { "moss": "wet", "sand": "bright" })"#).unwrap()
}

/// 8 by 4 samples 50 m apart: water in the two west columns, then moss, sand from column 5 on.
fn world<'a>(classes: &'a [u8], names: &'a [String], heights: &'a [f32]) -> ClassGrid<'a> {
    ClassGrid { origin: DVec2::new(1025.0, -475.0), spacing_m: 50.0, width: 8, classes, names, heights, sea_m: 10.0 }
}

#[test]
fn a_worlds_classes_become_its_climates_and_its_ground_the_heights() {
    let (book, names) = (book(), vec!["moss".to_owned(), "sand".to_owned(), "glass".to_owned()]);
    let classes: Vec<u8> = (0..32).map(|i| u8::from(i % 8 >= 5)).collect();
    let heights: Vec<f32> = (0..32).map(|i| if i % 8 < 2 { 0.0 } else { 10.0 * f32::from(u8::try_from(i % 8).unwrap()) }).collect();
    let (raster, unnamed) = file().raster(&book, &world(&classes, &names, &heights)).unwrap();
    assert!(unnamed.is_empty());
    assert_eq!(raster.squares(), (6, 4), "4 by 2 squares and one of sea on every side");
    assert_eq!(raster.bounds().0, DVec2::new(900.0, -600.0));
    let at = |x: f64| DVec2::new(x, -450.0);
    assert!(!raster.is_land(at(1050.0)) && !raster.is_land(at(950.0)) && raster.is_land(at(1150.0)));
    let climate = |x: i32| raster.climate(x, 1).unwrap();
    assert_eq!((climate(2), climate(4)), (book.climate(&id("wet")).unwrap(), book.climate(&id("bright")).unwrap()));
    // Columns 2 and 3 are 20 and 30 m high, 10 m of that under the sea.
    assert_eq!(&raster.heights().unwrap()[6..12], &[0.0, 0.0, 15.0, 35.0, 55.0, 0.0]);

    let glass = vec![2_u8; 32];
    let (raster, unnamed) = file().raster(&book, &world(&glass, &names, &heights)).unwrap();
    assert_eq!((raster.climates(), unnamed), (&[book.climate(&id("bright")).unwrap()][..], vec!["glass".to_owned()]));
}

#[test]
fn a_large_world_gets_larger_squares_and_a_broken_one_an_error() {
    let (book, names) = (book(), vec!["moss".to_owned()]);
    let (classes, heights) = (vec![0_u8; 32], vec![20.0_f32; 32]);
    let grid = world(&classes, &names, &heights);
    let few = ClassClimates { most_squares: 2, margin: 0, ..file() };
    let (raster, _) = few.raster(&book, &grid).unwrap();
    assert_eq!((raster.squares(), raster.cell_m()), ((2, 1), 200.0));
    assert!(file().raster(&book, &ClassGrid { heights: &heights[1..], ..grid }).is_err());
    assert!(file().raster(&book, &ClassGrid { sea_m: 50.0, ..grid }).is_err(), "no land");
    let unknown = ClassClimates { other: "nowhere".into(), ..file() };
    assert!(unknown.raster(&book, &grid).unwrap_err().contains("nowhere"));
}
