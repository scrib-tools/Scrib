//! Cloud forms: drawn only while switched on and baked for the recipes the records give now.

use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_asset::{Assets, Handle};
use bevy_image::Image;
use sf_atmos::forms::FormRecipe;

use super::{update_forms, CloudForms, FormsState, FORMS, FORMS_CELL};

fn recipes(edge: f32) -> Arc<Vec<FormRecipe>> {
    Arc::new(vec![FormRecipe { aspect: 1.0, edge, groups: Vec::new() }])
}

#[test]
fn the_forms_draw_only_when_on_and_baked_for_the_wanted_recipes() {
    let mut state = FormsState::default();
    let mut want = CloudForms { enabled: true, recipes: recipes(0.1), ..CloudForms::default() };
    assert!(state.drawn(&want, 45_000.0).is_none(), "nothing baked yet");
    state.built = Some((recipes(0.1), Handle::default(), 4));
    let drawn = state.drawn(&want, 45_000.0).expect("baked and on");
    assert_eq!((drawn.slots, drawn.place.cells), (4, 6));
    want.recipes = recipes(0.2);
    assert!(state.drawn(&want, 45_000.0).is_none(), "another mod's recipes wait for their bake");
    want = CloudForms { enabled: false, recipes: recipes(0.1), ..want };
    assert!(state.drawn(&want, 45_000.0).is_none(), "off");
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
    for (name, value) in [(FORMS.name(), "true"), (FORMS_CELL.name(), "9000")] {
        app.world_mut().write_message(sf_tunables_bevy::SetTunable::new(name, value, sf_tunables_bevy::SetBy::Console));
    }
    app.update();
    let forms = app.world().resource::<CloudForms>();
    assert!(forms.enabled && (forms.cell_m - 9_000.0).abs() < 1e-3);
}
