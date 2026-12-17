use crate::density2::{cloud_profile, density_unit, weather_v2, weather_v2_genus, Shape2, Texels};
use crate::density::WeatherSample;
use crate::genus::{GenusEntry, GenusTable, GENUS_STEPS};

fn entry(profile: [f32; 4], mult: f32) -> GenusEntry {
    GenusEntry { profile, sharpness: mult, wispiness: mult, erosion: mult, top_narrow: mult, variety: mult, anvil: 0.0, ..GenusEntry::cloudscape(0.0) }
}

#[test]
fn the_default_table_is_cloudscapes_profile_at_every_type() {
    let t = GenusTable::default();
    for i in 0..=200u16 {
        let kind = f32::from(i) / 200.0;
        let (a, b) = (t.at(kind), cloud_profile(kind));
        for (k, (x, y)) in a.profile.iter().zip(b).enumerate() {
            assert!((x - y).abs() < 1e-5, "kind {kind} knot {k}: {x} vs {y}");
        }
        assert_eq!((a.sharpness, a.wispiness, a.erosion, a.top_narrow, a.variety), (1.0, 1.0, 1.0, 1.0, 1.0));
    }
    assert_eq!(GenusTable::resample(&[]), t, "no genera: the default table");
}

#[test]
fn resampling_interpolates_between_genera_and_holds_the_ends() {
    let a = entry([0.0, 0.1, 0.2, 0.3], 0.5);
    let b = entry([0.0, 0.3, 0.6, 0.9], 1.5);
    let t = GenusTable::resample(&[(1.0, b), (0.25, a)]);
    assert_eq!(t.entries[0], a, "held below the first");
    assert_eq!(t.entries[GENUS_STEPS], b, "held above the last");
    let mid = t.at(0.625);
    assert!((mid.profile[2] - 0.4).abs() < 1e-5 && (mid.erosion - 1.0).abs() < 1e-5, "{mid:?}");
}

#[test]
fn a_genus_changes_the_density_and_the_jitter() {
    let tex = Texels { shape: [0.8, 0.5, 0.4, 0.3], detail: [0.0; 4], mid: [0.5; 3], fine: [0.5; 3] };
    let w = WeatherSample { coverage: 0.9, kind: 0.0, wetness: 0.0, storm: 0.0, anvil: 0.0 };
    let base = Shape2 { genus: GenusTable::default(), ..crate::density2_tests::defaults() };
    // A genus tall at the stratus end: the same sample is dense at h 0.8 where stratus is empty.
    let tall = Shape2 { genus: GenusTable::resample(&[(0.0, entry([0.0, 0.1, 0.9, 1.0], 1.0))]), ..base };
    let (d0, d1) = (density_unit(Some(&base), &tex, 0.8, &w, 0.4, true), density_unit(Some(&tall), &tex, 0.8, &w, 0.4, true));
    assert!(d0 == 0.0 && d1 > 0.0, "{d0} vs {d1}");
    let still = weather_v2_genus(0.5, 0.5, [0.5, 1.0], 0.0).1;
    assert!((still - 0.5).abs() < 1e-6, "variety 0: no type jitter");
    assert_eq!(weather_v2(0.5, 0.5, [0.5, 1.0]), weather_v2_genus(0.5, 0.5, [0.5, 1.0], 1.0));
}

/// CL-7 cumulonimbus: the genus `anvil` spreads only the top of the deck (Nubis band 0.7-0.8), so a tower
/// widens into a flat anvil; 0 leaves the base exactly as before.
#[test]
fn the_anvil_widens_only_the_top() {
    use crate::density2::{anvil_exponent, cloud_base_profile};
    assert!((anvil_exponent(0.5, 1.0) - 1.0).abs() < 1e-6, "below the band: no change");
    assert!((anvil_exponent(0.9, 1.0) - 0.5).abs() < 1e-6, "above it: Nubis's floor 0.5");
    assert!((anvil_exponent(0.95, 0.0) - 1.0).abs() < 1e-6, "no anvil");
    let g = [0.0, 0.05, 0.9, 1.0];
    let n = [0.7, 0.6, 0.5, 0.4];
    for h in [0.2, 0.5, 0.65] {
        assert!((cloud_base_profile(n, h, g, 0.4, 1.0, 1.0) - cloud_base_profile(n, h, g, 0.4, 1.0, 0.0)).abs() < 1e-6, "h {h}");
    }
    let (top, plain) = (cloud_base_profile(n, 0.85, g, 0.4, 1.0, 1.0), cloud_base_profile(n, 0.85, g, 0.4, 1.0, 0.0));
    assert!(top > plain, "the anvil spreads the top: {top} vs {plain}");
    let entry = GenusEntry { anvil: 1.0, ..GenusEntry::cloudscape(1.0) };
    let t = GenusTable::resample(&[(0.5, GenusEntry::cloudscape(0.5)), (1.0, entry)]);
    assert!((t.at(0.75).anvil - 0.5).abs() < 1e-6, "blends along the type axis");
}

#[test]
fn forms_stay_whole_between_genera_and_only_their_share_blends() {
    use crate::forms::FormSet;
    let set = |first| FormSet { first, count: 4 };
    let plain = GenusEntry::cloudscape(0.0);
    let heap = GenusEntry { forms: set(0), form_share: 1.0, ..plain };
    let tower = GenusEntry { forms: set(4), form_share: 1.0, ..plain };
    let t = GenusTable::resample(&[(0.0, plain), (0.5, heap), (1.0, tower)]);
    assert_eq!((t.at(0.0).forms.count, t.at(0.0).form_share), (0, 0.0));
    assert_eq!((t.at(0.25).forms, t.at(0.25).form_share), (set(0), 0.5), "a neighbour's forms fade in");
    assert_eq!((t.at(0.5).forms, t.at(0.6).forms), (set(0), set(0)));
    assert_eq!((t.at(0.9).forms, t.at(1.0).forms, t.at(0.9).form_share), (set(4), set(4), 1.0));
}
