//! Cloud forms: drawn only while switched on and baked for the recipes the records give now.

use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_asset::{Assets, Handle};
use bevy_image::Image;
use sf_atmos::forms::FormRecipe;

use super::{update_forms, CloudForms, FormsState, FORMS, FORMS_CELL, FORMS_SUN};

fn recipes(edge: f32) -> Arc<Vec<FormRecipe>> {
    Arc::new(vec![FormRecipe { aspect: 1.0, edge, warp: 0.0, lumps: 0.0, ..FormRecipe::default() }])
}

#[test]
fn the_forms_draw_only_when_on_and_baked_for_the_wanted_recipes() {
    let mut state = FormsState::default();
    let mut want = CloudForms { enabled: true, recipes: recipes(0.1), ..CloudForms::default() };
    assert!(state.drawn(&want, 45_000.0).is_none(), "nothing baked yet");
    state.built = Some((recipes(0.1), Handle::default(), 4));
    let drawn = state.drawn(&want, 45_000.0).expect("baked and on");
    assert_eq!((drawn.slots, drawn.place.cells), (4, 4));
    want.recipes = recipes(0.2);
    assert!(state.drawn(&want, 45_000.0).is_none(), "another mod's recipes wait for their bake");
    want = CloudForms { enabled: false, recipes: recipes(0.1), ..want };
    assert!(state.drawn(&want, 45_000.0).is_none(), "off");
}

#[test]
fn a_weathers_own_forms_take_their_own_places_and_lie_along_the_wind() {
    use bevy_math::{Vec2, Vec4};
    use sf_atmos::forms::{FormSet, OwnForms};
    let state = FormsState { built: Some((recipes(0.1), Handle::default(), 12)), ..FormsState::default() };
    let own = OwnForms { set: FormSet { first: 8, count: 4 }, size: 2.0, sheet: false, aligned: true, carve: 0.5, detail: 0.25, stretch: 6.0 };
    let mut want = CloudForms { enabled: true, recipes: recipes(0.1), cell_m: 7_500.0, own: Some((own, 0.75)), ..CloudForms::default() };
    let drawn = state.drawn(&want, 45_000.0).expect("baked and on");
    let shown = drawn.own.expect("the weather's own");
    assert_eq!((drawn.place.cells, shown.cells), (6, 3), "twice the place of the common forms");
    let [a, b] = shown.uniform(Vec2::new(0.0, 20.0));
    assert_eq!(a, Vec4::new(8.0 * 64.0 + 4.0, 3.0, 0.75, 2.0));
    assert!((b - Vec4::new(0.5, 0.25, 6.0, -std::f32::consts::FRAC_PI_2)).abs().max_element() < 1e-5, "{b}");
    // That turn lays the form's x along the wind (the placement's rotation, `sf_atmos::forms::form_envelope`).
    let (s, c) = b.w.sin_cos();
    let downwind = Vec2::new(0.0 * c - 1.0 * s, 0.0 * s + 1.0 * c);
    assert!((downwind - Vec2::X).length() < 1e-5, "{downwind}");
    want.own = None;
    assert!(state.drawn(&want, 45_000.0).expect("still on").own.is_none());
}

#[test]
fn switching_on_bakes_the_recipes_once() {
    let mut app = App::new();
    app.init_resource::<Assets<Image>>().init_resource::<CloudForms>().init_resource::<FormsState>().add_systems(Update, update_forms);
    app.world_mut().resource_mut::<CloudForms>().recipes = recipes(0.1);
    app.update();
    assert!(app.world().resource::<FormsState>().job.is_none(), "off: no bake, no memory");
    app.world_mut().resource_mut::<CloudForms>().enabled = true;
    for _ in 0..2_000 {
        app.update();
        if app.world().resource::<FormsState>().built.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let want = app.world().resource::<CloudForms>().clone();
    let state = app.world().resource::<FormsState>();
    assert!(state.drawn(&want, 45_000.0).is_some() && state.job.is_none());
    assert_eq!(app.world().resource::<Assets<Image>>().len(), 1);
}

#[test]
fn the_tunables_reach_the_forms_live() {
    let mut app = App::new();
    app.add_plugins(sf_tunables_bevy::TunablesPlugin);
    super::build(&mut app);
    app.update();
    for (name, value) in [(FORMS.name(), "true"), (FORMS_CELL.name(), "9000"), (FORMS_SUN.name(), "0.3")] {
        app.world_mut().write_message(sf_tunables_bevy::SetTunable::new(name, value, sf_tunables_bevy::SetBy::Console));
    }
    app.update();
    let forms = app.world().resource::<CloudForms>();
    assert!(forms.enabled && (forms.cell_m - 9_000.0).abs() < 1e-3 && (forms.sun - 0.3).abs() < 1e-3);
}
