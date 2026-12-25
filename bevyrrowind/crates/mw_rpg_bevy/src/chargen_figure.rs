//! The figure of the creation screen (`superfargoth/docs/specs/character-creation.md` "The figure"): the body of the
//! character being made, on a stage of its own (`sf_stage_bevy`) in the screen's figure column. It needs no world: the
//! character content is there from the start, and nothing it runs on waits for a phase or a fixed tick.
//!
//! - It is a picture, nobody in the game: a ready recipe (`Character::Recipe`), so what gives every new record character
//!   its stats, voice and talk passes it by, on no render layer, its animation an [`AnimPreview`] (real time, no events).
//! - It wears what the character will: over a running game what the player wears, else the `player` record's own clothes;
//!   never what covers or hides the head or the hair ([`bare_head`]): those are being picked.
//! - Its first body comes at once, another when the picks have rested for [`BODY_REST_S`]: a held key passes a list without a body for each entry.
//! - The shots are `inv.framing` rows: slot `chargen_<step>` for the open tab, else `chargen`.
//! - In the windows it is there while the open one has a picture; its shot is slot `chargen_window_<window>`.
//! - Its body is turned as the screen says (`sf_ui::turn`). The body, not the root: camera and lights go with the root.
//! - It goes with the screen's [`ChargenHost`], however that goes. Without a screen nothing here runs.

use std::time::Duration;

use bevy_app::prelude::*;
use bevy_camera::visibility::RenderLayers;
use bevy_color::LinearRgba;
use bevy_ecs::prelude::*;
use bevy_log::warn;
use bevy_math::{Quat, Vec2};
use bevy_time::{Real, Time};
use bevy_transform::components::Transform;
use mw_actors::NPC_KIND;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_game_core::player::PlayerAvatar;
use sf_anim_bevy::{AnimLod, AnimPreview, AnimTier};
use sf_character::{CharacterRecipe, CharacterState, Person, slot};
use sf_character_bevy::{Character, CharacterBody, CharacterContent, CharacterSystems, Characters};
use sf_item_pictures_bevy::{ItemPictureRules, light_set};
use sf_records::{RecordDb, RecordId};
use sf_stage_bevy::{StageShot, StageView};
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::{Tunables, TunablesAppExt};
use sf_ui_inventory::FramingDef;
use sf_ui_screens::{ChargenScreen, ChargenScreenParts, ChargenWindowsParts, ChargenWindowsScreen, ScreenSystems};

use crate::chargen_screen::ChargenHost;
use crate::inventory_ui::{InventoryCameraSettings, shot_of};
use crate::stats::MwStats;
use crate::wear_camera::{BackdropChoice, BodyBones, LIGHTS, backdrop_row, settles, srgb};

/// The `inv.framing` slot of the whole body, and the prefix of a step's.
const SLOT: &str = "chargen";

/// `ui.chargen.body_rest_s`: how long the picks stand before the figure gets the body of them.
pub const BODY_REST_S: Def<f32> = def!(float "ui.chargen.body_rest_s" = 0.15)
    .range(0.0, 2.0)
    .unit(Unit::Seconds)
    .help("Walking through people, faces or hair builds a body once the choice has stood for this long, not for each one passed; more than the pause between two steps of a held key")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation);

/// Every tunable of the figure.
pub const TUNABLES: &[&dyn AnyDef] = &[&BODY_REST_S];

/// The live [`BODY_REST_S`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
struct BodyRest(f32);

impl Default for BodyRest {
    fn default() -> Self {
        Self(BODY_REST_S.default_value())
    }
}

/// On the figure's root.
#[derive(Component, Clone, Copy, Debug)]
pub struct ChargenFigure;

/// On the screen's root: its figure, the person and shot it has, and who comes next and since when (real time).
#[derive(Component, Debug)]
struct Shown {
    figure: Entity,
    person: Option<Person>,
    shot: Option<StageShot>,
    wanted: Option<(Person, Duration)>,
}

pub(crate) fn add(app: &mut App) {
    app.register_tunables(TUNABLES).init_resource::<BodyRest>();
    let _ = app.add_tunable(&BODY_REST_S).bind_resource(|r: &mut BodyRest, v| r.0 = v);
    app.add_observer(strike).add_systems(
        Update,
        (dress.before(CharacterSystems), (preview, turn, stage).chain().after(CharacterSystems))
            .after(ScreenSystems::Sync)
            .run_if(any_with_component::<ChargenHost>.and_then(resource_exists::<Characters>)),
    );
}

/// The screen is gone: so is its figure.
fn strike(gone: On<Remove<ChargenHost>>, mut commands: Commands, shown: Query<&Shown>) {
    if let Ok(shown) = shown.get(gone.entity) {
        commands.entity(shown.figure).try_despawn();
        commands.entity(gone.entity).try_remove::<Shown>();
    }
}

/// The figure has the body of the picks.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
fn dress(
    mut commands: Commands,
    characters: Res<Characters>,
    (time, rest): (Res<Time<Real>>, Res<BodyRest>),
    stats: Option<Res<MwStats>>,
    mut screens: Query<(Entity, Ref<ChargenHost>, Option<&mut Shown>, Has<ChargenScreen>, Option<&ChargenWindowsScreen>)>,
    avatars: Query<&Character, With<PlayerAvatar>>,
) {
    let Some(stats) = stats else { return };
    for (screen, host, mut shown, tabs, windows) in &mut screens {
        let pictured = windows.is_some_and(|w| w.turned().is_some());
        if !tabs && !pictured {
            if let Some(shown) = shown {
                commands.entity(shown.figure).try_despawn();
                commands.entity(screen).try_remove::<Shown>();
            }
            continue;
        }
        // A window may have got its picture after the last pick.
        let new = pictured && shown.is_none();
        let picked = (host.is_changed() || new).then(|| host.draft().and_then(|i| i.person(&stats.db))).flatten();
        let person = if let Some(shown) = &mut shown {
            if let Some(picked) = picked {
                if shown.person.as_ref() == Some(&picked) {
                    shown.wanted = None;
                } else if shown.wanted.as_ref().is_none_or(|(person, _)| *person != picked) {
                    shown.wanted = Some((picked, time.elapsed()));
                }
            }
            shown.wanted.take_if(|(_, since)| time.elapsed().saturating_sub(*since).as_secs_f32() >= rest.0).map(|(person, _)| person)
        } else {
            picked
        };
        if person.is_none() {
            continue;
        }
        let worn = avatars.iter().find(|_| !host.new_game()).and_then(|c| match c {
            Character::Record { state, .. } => state.worn.clone(),
            Character::Recipe(_) => None,
        });
        let dressed = CharacterState { worn, held: Some(Vec::new()), person: person.clone() };
        let player = RecordId::new("player"); // content: code (Morrowind's record of the player)
        let recipe = match characters.content().source().recipe(NPC_KIND, &player, &dressed) {
            Ok(mut recipe) => {
                bare_head(&mut recipe, characters.content().as_ref());
                Character::Recipe(Box::new(recipe))
            }
            Err(e) => {
                warn!("chargen: no figure: {e}");
                continue;
            }
        };
        if let Some(mut shown) = shown {
            shown.person = person;
            commands.entity(shown.figure).try_insert(recipe);
        } else {
            commands.queue(move |world: &mut World| {
                // Closed in this same frame: no figure that nobody takes away.
                if world.get::<ChargenHost>(screen).is_some() {
                    let figure = world.spawn((Name::new("creation figure"), ChargenFigure, recipe, RenderLayers::none())).id();
                    world.entity_mut(screen).insert(Shown { figure, person, shot: None, wanted: None });
                }
            });
        }
    }
}

/// Takes off what fills or hides the head or hair slot (a helmet, a hood).
fn bare_head(recipe: &mut CharacterRecipe, content: &dyn CharacterContent) {
    let looks = [slot::HEAD, slot::HAIR].map(|s| content.slots().get(s));
    recipe.worn.retain(|id| {
        content.parts().wearable(id).is_none_or(|w| !w.occupied().chain(w.hides.iter().copied()).any(|s| looks.contains(&Some(s))))
    });
}

/// A new body stands and breathes though the menu pauses the game, near or far from any camera.
fn preview(mut commands: Commands, bodies: Query<&CharacterBody, (With<ChargenFigure>, Changed<CharacterBody>)>, mut lods: Query<&mut AnimLod, Without<AnimPreview>>) {
    for dressed in &bodies {
        if let Ok(mut lod) = lods.get_mut(dressed.body) {
            lod.forced = Some(AnimTier::A0);
            commands.entity(dressed.body).try_insert(AnimPreview);
        }
    }
}

/// The body is turned as its screen says. A new body stands straight, so what it has is looked at, not a change.
fn turn(screens: Query<(Option<&ChargenWindowsScreen>, Option<&ChargenScreen>, &Shown)>, bodies: Query<&CharacterBody>, mut places: Query<&mut Transform>) {
    for (windows, tabs, shown) in &screens {
        let turned = windows.and_then(ChargenWindowsScreen::turned).or_else(|| tabs.and_then(ChargenScreen::turned));
        let (Some(turned), Ok(dressed)) = (turned, bodies.get(shown.figure)) else { continue };
        let wanted = Quat::from_rotation_y(sf_ui::turn::angle(turned));
        if let Ok(mut place) = places.get_mut(dressed.body)
            && place.rotation != wanted
        {
            place.rotation = wanted;
        }
    }
}

/// The rows to try for `step`: its own, then the whole body's, each by `order`.
pub(crate) fn rows<'a>(db: &'a RecordDb, step: Option<&str>) -> Vec<&'a FramingDef> {
    let of = |slot: RecordId| {
        let mut rows: Vec<&FramingDef> = db.iter::<FramingDef>().map(|(_, f)| f).filter(|f| f.slots.contains(&slot)).collect();
        rows.sort_by_key(|f| f.order);
        rows
    };
    let own = step.map(|s| of(RecordId::new(&format!("{SLOT}_{s}")))).unwrap_or_default();
    own.into_iter().chain(of(RecordId::new(SLOT))).collect()
}

/// The figure's column shows it, framed for the open tab. A bone that is missing while a body is built leaves the shot.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
fn stage(
    mut commands: Commands,
    mut screens: Query<(&ChargenHost, Option<(&ChargenScreen, &ChargenScreenParts)>, Option<&ChargenWindowsParts>, &mut Shown)>,
    dressed: Query<(), With<CharacterBody>>,
    views: Query<&StageView>,
    bones: BodyBones,
    (stats, live): (Option<Res<MwStats>>, Option<Res<LiveRecords>>),
    (settings, choice): (Option<Res<InventoryCameraSettings>>, Option<Res<BackdropChoice>>),
    (rules, tunables): (Option<Res<ItemPictureRules>>, Option<Res<Tunables>>),
) {
    let Some(db) = live.as_deref().map(|l| &l.0).or_else(|| stats.as_deref().map(|s| &s.db)) else { return };
    let settings = settings.map(|s| *s).unwrap_or_default();
    for (host, tabs, windows, mut shown) in &mut screens {
        let (node, step) = match (tabs, windows.and_then(ChargenWindowsParts::picture)) {
            (Some((screen, parts)), _) => (parts.figure(), host.step(screen.tab()).map(str::to_owned)),
            (None, Some(picture)) => (picture, host.window().map(|w| format!("window_{}", host.flow.windows[w].id))),
            (None, None) => continue,
        };
        if !dressed.contains(shown.figure) {
            continue;
        }
        let found = rows(db, step.as_deref()).into_iter().find_map(|f| shot_of(f, |name| bones.find_on(shown.figure, name)));
        let Some(shot) = found.or(shown.shot) else { continue };
        let shot = shown.shot.filter(|l| settles(l, &shot, settings.shot_slack_m)).unwrap_or(shot);
        shown.shot = Some(shot);
        let lights = rules.as_ref().and_then(|r| r.0.light_set(LIGHTS)).unwrap_or_default();
        let row = backdrop_row(db, choice.as_deref().unwrap_or(&BackdropChoice(None)));
        let view = StageView {
            subject: shown.figure,
            shot,
            blend_s: settings.blend_s,
            lights: light_set(&lights, tunables.as_deref()),
            glow: LinearRgba::from(srgb(row.glow_colour)),
            glow_scale: Vec2::new(row.glow_strength, row.glow_reach),
            frame: Vec2::ONE,
        };
        if views.get(node).ok() != Some(&view) {
            commands.entity(node).try_insert(view);
        }
    }
}

#[cfg(test)]
mod tests {
    use sf_character::OutfitKey;
    use sf_character_bevy::{OutfitCacheKey, SmoothBodies};
    use sf_ui_screens::{ChargenFigure as Picture, ChargenWindowsModel};

    use super::*;

    #[derive(Resource, Default)]
    struct Written(usize);

    /// The body has the slider's angle, written only when it is another; a new body gets it too.
    #[test]
    fn the_body_turns_with_the_slider_and_only_then() {
        let mut app = App::new();
        app.init_resource::<Written>().add_systems(Update, (turn, |q: Query<(), Changed<Transform>>, mut w: ResMut<Written>| w.0 = q.iter().count()).chain());
        let body = app.world_mut().spawn(Transform::default()).id();
        let key = OutfitCacheKey { skeleton: String::new(), outfit: OutfitKey(0), lod: 0, shape: 0, bodies: SmoothBodies::default(), roles: false };
        let dressed = CharacterBody { body, skeleton: String::new(), key, outfit: std::sync::Arc::default(), meshes: Vec::new(), cloth_joints: Vec::new() };
        let figure = app.world_mut().spawn(dressed).id();
        let model = ChargenWindowsModel { figure: Some(Picture { shown: true, turned: 600, ..Picture::default() }), ..ChargenWindowsModel::default() };
        let screen = app.world_mut().spawn((ChargenWindowsScreen::new(model), Shown { figure, person: None, shot: None, wanted: None })).id();
        let off = |app: &App, body, wanted| app.world().get::<Transform>(body).unwrap().rotation.angle_between(Quat::from_rotation_y(wanted));
        for (to, wanted) in [(600.0, 0.632_09), (0.0, -std::f32::consts::PI), (500.0, 0.003_14), (999.0, std::f32::consts::PI)] {
            app.world_mut().get_mut::<ChargenWindowsScreen>(screen).unwrap().turn(to);
            app.update();
            assert!(off(&app, body, wanted) < 1e-3, "{to}");
            app.update();
            assert_eq!(app.world().resource::<Written>().0, 0, "nothing written while it stands");
        }
        let next = app.world_mut().spawn(Transform::default()).id();
        app.world_mut().get_mut::<CharacterBody>(figure).unwrap().body = next;
        app.world_mut().get_mut::<ChargenWindowsScreen>(screen).unwrap().turn(600.0);
        app.update();
        assert!(off(&app, next, 0.632_09) < 1e-3);
    }
}
