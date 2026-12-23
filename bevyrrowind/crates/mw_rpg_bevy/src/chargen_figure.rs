//! The figure of the creation screen (`superfargoth/docs/specs/character-creation.md` "The figure"): the body of the
//! character being made, on a stage of its own (`sf_stage_bevy`) in the screen's figure column. It needs no world: the
//! character content is there from the start, and nothing it runs on waits for a phase or a fixed tick.
//!
//! - It is a picture, nobody in the game: a ready recipe (`Character::Recipe`), so what gives every new record character
//!   its stats, voice and talk passes it by, on no render layer, its animation an [`AnimPreview`] (real time, no events).
//! - It wears what the character will: over a running game what the player wears, else the `player` record's own clothes;
//!   never what covers or hides the head or the hair ([`bare_head`]): those are being picked.
//! - The shots are `inv.framing` rows: slot `chargen_<step>` for the open tab, else `chargen`.
//! - It goes with the screen's [`ChargenHost`], however that goes. Without a screen nothing here runs.

use bevy_app::prelude::*;
use bevy_camera::visibility::RenderLayers;
use bevy_color::LinearRgba;
use bevy_ecs::prelude::*;
use bevy_log::warn;
use bevy_math::Vec2;
use mw_actors::NPC_KIND;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_game_core::player::PlayerAvatar;
use sf_anim_bevy::{AnimLod, AnimPreview, AnimTier};
use sf_character::{CharacterRecipe, CharacterState, Person, slot};
use sf_character_bevy::{Character, CharacterBody, CharacterContent, CharacterSystems, Characters};
use sf_item_pictures_bevy::{ItemPictureRules, light_set};
use sf_records::{RecordDb, RecordId};
use sf_stage_bevy::{StageShot, StageView};
use sf_tunables_bevy::Tunables;
use sf_ui_inventory::FramingDef;
use sf_ui_screens::{ChargenScreen, ChargenScreenParts, ScreenSystems};

use crate::chargen_screen::ChargenHost;
use crate::inventory_ui::{InventoryCameraSettings, shot_of};
use crate::stats::MwStats;
use crate::wear_camera::{BackdropChoice, BodyBones, LIGHTS, backdrop_row, settles, srgb};

/// The `inv.framing` slot of the whole body, and the prefix of a step's.
const SLOT: &str = "chargen";

/// On the figure's root.
#[derive(Component, Clone, Copy, Debug)]
pub struct ChargenFigure;

/// On the screen's root: its figure, and the person and shot it has.
#[derive(Component, Debug)]
struct Shown {
    figure: Entity,
    person: Option<Person>,
    shot: Option<StageShot>,
}

pub(crate) fn add(app: &mut App) {
    app.add_observer(strike).add_systems(
        Update,
        (dress.before(CharacterSystems), (preview, stage).chain().after(CharacterSystems))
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
    stats: Option<Res<MwStats>>,
    mut screens: Query<(Entity, &ChargenHost, Option<&mut Shown>), (Changed<ChargenHost>, With<ChargenScreen>)>,
    avatars: Query<&Character, With<PlayerAvatar>>,
) {
    let Some(stats) = stats else { return };
    for (screen, host, shown) in &mut screens {
        let person = host.draft().and_then(|i| i.person(&stats.db));
        if person.is_none() || shown.as_ref().is_some_and(|s| s.person == person) {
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
                    world.entity_mut(screen).insert(Shown { figure, person, shot: None });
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
    mut screens: Query<(&ChargenHost, &ChargenScreen, &ChargenScreenParts, &mut Shown)>,
    dressed: Query<(), With<CharacterBody>>,
    views: Query<&StageView>,
    bones: BodyBones,
    (stats, live): (Option<Res<MwStats>>, Option<Res<LiveRecords>>),
    (settings, choice): (Option<Res<InventoryCameraSettings>>, Option<Res<BackdropChoice>>),
    (rules, tunables): (Option<Res<ItemPictureRules>>, Option<Res<Tunables>>),
) {
    let Some(db) = live.as_deref().map(|l| &l.0).or_else(|| stats.as_deref().map(|s| &s.db)) else { return };
    let settings = settings.map(|s| *s).unwrap_or_default();
    for (host, screen, parts, mut shown) in &mut screens {
        if !dressed.contains(shown.figure) {
            continue;
        }
        let found = rows(db, host.step(screen.tab())).into_iter().find_map(|f| shot_of(f, |name| bones.find_on(shown.figure, name)));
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
        if views.get(parts.figure()).ok() != Some(&view) {
            commands.entity(parts.figure()).try_insert(view);
        }
    }
}
