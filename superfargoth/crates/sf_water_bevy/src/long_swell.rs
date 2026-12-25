//! A sea with room for a storm (`water.sea_long_swell`; storm sea slice 4).
//!
//! On, the longest wave tile is 512 m instead of 256 m (`sf_water::LONG_CASCADES`), so a long fetch's waves fit it, and the sea
//! stops growing at the height its wind can hold (`SpectrumParams::developed`), so a long fetch does not swell a light breeze.
//! How far the wind has blown over open water stays the host's (`SpectrumParams::fetch`).

use bevy_ecs::prelude::*;
use sf_tunables::{def, Def, Group, Source};
use sf_water::Cascades;

use crate::OceanSpectrum;

/// `water.sea_long_swell`.
// spec: superfargoth/docs/specs/storm-sea.md
pub const WATER_SEA_LONG_SWELL: Def<bool> = def!(bool "water.sea_long_swell" = true)
    .help("Room for a storm's long waves, and no sea higher than its wind can hold; off: long waves are cut short and a breeze's sea grows too high")
    .source(Source::Reference("docs/reviews/storm-sea-diagnosis-2026-12-21.md, section 5, slice 4"))
    .group(Group::Water);

/// `water.sea_long_swell`, live.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LongSwellSettings {
    pub on: bool,
}

impl Default for LongSwellSettings {
    fn default() -> Self {
        Self { on: WATER_SEA_LONG_SWELL.default_value() }
    }
}

/// The sea takes the switch: the GPU, the CPU twin and the shore all read it from the spectrum. A host's own tiles (neither the
/// default nor the long ones) are left alone.
pub(crate) fn follow(settings: Res<LongSwellSettings>, mut spectrum: ResMut<OceanSpectrum>) {
    if spectrum.params.developed != settings.on {
        spectrum.params.developed = settings.on;
    }
    let (have, want) = if settings.on { (Cascades::default(), Cascades::long()) } else { (Cascades::long(), Cascades::default()) };
    if spectrum.cascades == have {
        spectrum.cascades = want;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_app::{App, Update};

    #[test]
    fn the_switch_changes_the_sea_both_ways_and_then_leaves_it_alone() {
        #[derive(Resource, Default)]
        struct Changes(u32);
        let mut app = App::new();
        app.init_resource::<OceanSpectrum>().init_resource::<LongSwellSettings>().init_resource::<Changes>();
        app.add_systems(Update, (follow, |s: Res<OceanSpectrum>, mut n: ResMut<Changes>| n.0 += u32::from(s.is_changed())).chain());
        let sea = |app: &App| {
            let s = app.world().resource::<OceanSpectrum>();
            (s.params.developed, s.cascades.size(0), s.cascades.twin_resolution())
        };
        app.update();
        assert_eq!(sea(&app), (true, 512, 128));
        let before = app.world().resource::<Changes>().0;
        for _ in 0..100 {
            app.update();
        }
        assert_eq!(app.world().resource::<Changes>().0, before, "a sea at rest is not written: no new spectrum each frame");
        app.world_mut().resource_mut::<LongSwellSettings>().on = false;
        app.update();
        assert_eq!(sea(&app), (false, 256, 64));
        // A host's own tiles stay.
        let own = Cascades::new(&[1024, 128, 32]).expect("tiles");
        app.world_mut().resource_mut::<OceanSpectrum>().cascades = own.clone();
        app.world_mut().resource_mut::<LongSwellSettings>().on = true;
        app.update();
        assert_eq!(app.world().resource::<OceanSpectrum>().cascades, own);
    }
}
