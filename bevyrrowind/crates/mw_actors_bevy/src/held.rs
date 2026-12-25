//! Morrowind's held-item rules on `sf_character_bevy`'s props
//! (actors-adapter.md "Held items as built"; character.md "Held items").
//!
//! - **Torches when dark.** Actors re-ask `mw_actors` for their held items
//!   when darkness changes (`held::exterior_dark` on the sky clock and
//!   [`HeldDayCycle`], the ini's day: 19:00 to 6:00 in vanilla), and when they spawn in the dark: `CharacterState::held` then
//!   names the torch, and the framework swaps only the props.
//! - **Torch lights.** A prop's `HeldLightSlot` gets the `LIGH` record's
//!   point light: the placed lights' calibration (`LightCalibration`) and
//!   flicker (`AnimatedLight`); shadows within the point-shadow budget
//!   ([`TORCH_SHADOW_PRIORITY`]). [`HeldLightBudget`] keeps the
//!   nearest few to the camera lit (each extra clustered light costs every
//!   fragment its range covers).
//! - **Stance.** The graph's `stance` parameter follows the readiness and
//!   the main-hand weapon (`mw_graphs::Stance::of_weapon`); its `torch`
//!   parameter raises the torch arm while a light shows in the off hand.
//! - **Equipped by hand.** A character with [`EquippedHeld`] (the player:
//!   the original never auto-equips it) holds those items
//!   (`mw_actors::held::equipped`) instead of the record's auto-equip and
//!   the dark rule; the host draws them with `CharacterReadiness`. Taken
//!   off again, the record's own rules are back.

use std::sync::Arc;

use bevy_app::prelude::*;
use bevy_asset::prelude::*;
use bevy_camera::prelude::*;
use bevy_camera::visibility::RenderLayers;
use bevy_ecs::prelude::*;
use bevy_math::prelude::*;
use bevy_pbr::prelude::*;
use bevy_transform::prelude::*;
use mw_actors::held::{DayCycle, HeldContext, LevelledSeed, exterior_dark};
use mw_assets::LightCalibration;
use mw_assets::lights::AnimatedLight;
use bevy_light::NotShadowCaster;
use sf_sky_bevy::{BudgetedShadow, CarriedLight};
use mw_graphs::Stance;
use mw_world::LightAnimation;
use sf_character::{Hand, Readiness};
use sf_character_bevy::{Character, CharacterBody, CharacterReadiness, CharacterSystems, HeldLightSlot, HeldProps};
use sf_records::{RecordDb, RecordId};
use tes3::esp::{Armor, Clothing, Light, LightFlags, Weapon};

use crate::actors::MwCharacters;

/// Whether actors carry their lights. `forced` overrides the clock (the
/// `character` viewer's N key); without a sky clock it is day.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct HeldDarkness {
    pub forced: Option<bool>,
    /// The state actors were last given.
    applied: Option<bool>,
}

impl HeldDarkness {
    /// Darkness set by hand (`None`: the clock's).
    pub fn forced(dark: Option<bool>) -> Self {
        Self { forced: dark, applied: None }
    }
}

/// How many held lights shine at once (the nearest to the camera).
#[derive(Resource, Clone, Copy, Debug)]
pub struct HeldLightBudget {
    pub max: usize,
}

impl Default for HeldLightBudget {
    fn default() -> Self {
        Self { max: 12 }
    }
}

/// Carried lights' shadow importance over placed ones
/// (`sf_sky_bevy::shadow_importance`, which falls with distance squared): 1, ranked
/// like a lamp (shadows2 2026-10-20). It was 4 ("twice nearer") with one shadowed
/// light: the shadow hopped between passing torch-bearers (owner: flicker, SH-13).
pub const TORCH_SHADOW_PRIORITY: f32 = 1.0;

/// Marks the point light on a held item (a child of its `HeldLightSlot`).
#[derive(Component, Clone, Copy, Debug)]
pub struct HeldTorch;

/// Items a character holds equipped by hand (record ids, in equip
/// order): its held items follow them, not the auto-equip and dark rules
/// (module docs). The player's equipment until an equip screen writes it.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct EquippedHeld(pub Vec<String>);

/// The character carrying a held light.
#[derive(Component, Clone, Copy, Debug)]
struct HeldTorchOf(Entity);

/// Near field of carried lights. Morrowind's lights saturate inside a third
/// of their radius (`radius / (3 d)` clamped to 1); ours are physical
/// (inverse-square), and the placed lights' calibration reads "fully lit"
/// at 1.15x the radius (`LightCalibration::fully_lit_distance`), so a torch
/// at full power lit its carrier ~50x past "fully lit" at 0.5 m and the
/// ground under it ~8x (torchfix 2026-10-12). Bevy's point light has no near
/// clamp (Frostbite's `max(d², r²)`): its diffuse is `1 / max(d², 1 cm²)`
/// and `PointLight::radius` only softens specular. So the carried light:
/// - is dimmed until "fully lit" falls at `fully_lit_fraction` of its radius
///   (1/3: where the original's clamp ends), which matches the original at
///   the ground under the torch and is brighter only inside it (the carrier
///   lands near 6x "fully lit" for white, textured after tone mapping);
/// - keeps `clearance_m` horizontally from the carrier's vertical axis
///   (pushed outward from the flame);
/// - has the flame's size as its source radius (wider, softer highlights);
/// - lights its own model through `mw_assets::self_lit` (the original's
///   saturated texture), not the inverse-square spike centimeters away.
#[derive(Resource, Clone, Copy, Debug)]
pub struct HeldLightTuning {
    pub clearance_m: f32,
    pub fully_lit_fraction: f32,
    pub source_radius_m: f32,
}

impl Default for HeldLightTuning {
    fn default() -> Self {
        Self { clearance_m: 0.7, fully_lit_fraction: 1.0 / 3.0, source_radius_m: 0.12 }
    }
}

impl HeldLightTuning {
    /// The carried light's intensity factor over the placed lights'.
    pub fn intensity_scale(&self, calibration: &LightCalibration, radius: f32) -> f32 {
        let full = calibration.fully_lit_distance(radius);
        if full <= 0.0 { 1.0 } else { ((self.fully_lit_fraction * radius) / full).powi(2).min(1.0) }
    }
}

/// On a held light's prop root: its surfaces are `mw_assets::self_lit`.
#[derive(Component, Clone, Copy, Debug)]
struct SelfLitProp;

/// Self-lit variants of prop materials, shared by every carried light.
#[derive(Resource, Default)]
struct SelfLitMaterials {
    by_source: std::collections::HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>>,
    /// The variants themselves (re-marked props keep theirs).
    made: std::collections::HashSet<AssetId<StandardMaterial>>,
}

/// What the game's records say of held things.
#[derive(Resource, Clone)]
pub struct HeldRules(Arc<MwCharacters>);

impl HeldRules {
    /// The graph parameters that go with what a character holds at a readiness: `stance` from the main-hand weapon, `torch`
    /// from an off-hand light that shows.
    #[must_use]
    pub fn graph_params(&self, readiness: Readiness, held: Option<&HeldProps>) -> [(&'static str, f32); 2] {
        let props = held.map(|p| p.props.as_slice()).unwrap_or_default();
        let main = props.iter().find(|p| p.item.hand == Hand::Main);
        let weapon = main.and_then(|p| self.0.actors().items().get::<Weapon>(&p.item.item).map(|w| w.data.weapon_type));
        let torch = props.iter().any(|p| p.item.shows_off_hand_light(readiness));
        let params = [Stance::of_weapon(readiness, weapon).value(), if torch { 1.0 } else { 0.0 }];
        [(mw_graphs::names::params::STANCE, params[0]), (mw_graphs::names::params::TORCH, params[1])]
    }
}

/// The records items are looked up in, replaced (items made in play, a load; [`mw_actors::MwActors::set_items`]). Whoever wears or
/// holds an id that is another item now is dressed anew: a load can give a made item's id to another one. Nobody else changes.
pub fn set_items(world: &mut World, items: Arc<RecordDb>) {
    let Some(rules) = world.get_resource::<HeldRules>() else { return };
    let old = rules.0.actors().items();
    rules.0.actors().set_items(Arc::clone(&items));
    let mut characters = world.query::<(&mut Character, Option<&mut EquippedHeld>)>();
    for (mut character, held) in characters.iter_mut(world) {
        let Character::Record { state, .. } = &*character else { continue };
        let worn = state.worn.iter().flatten().any(|id| other_item(&old, &items, id));
        let in_hand = held.as_ref().is_some_and(|h| h.0.iter().any(|id| other_item(&old, &items, &RecordId::new(id))));
        if worn || in_hand {
            character.set_changed();
        }
        if let Some(mut held) = held.filter(|_| in_hand) {
            held.set_changed();
        }
    }
}

/// `id` is not the same thing to wear or hold in `new` as in `old`.
fn other_item(old: &RecordDb, new: &RecordDb, id: &RecordId) -> bool {
    old.get::<Weapon>(id) != new.get::<Weapon>(id)
        || old.get::<Armor>(id) != new.get::<Armor>(id)
        || old.get::<Clothing>(id) != new.get::<Clothing>(id)
        || old.get::<Light>(id) != new.get::<Light>(id)
}

/// The day cycle the dark rule reads (BG-83): the host inserts the content's (`Morrowind.ini`
/// `[Weather]`) before [`add`]; without one, vanilla's.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct HeldDayCycle(pub DayCycle);

pub fn add(app: &mut App, content: Arc<MwCharacters>) {
    app.insert_resource(HeldRules(content))
        .init_resource::<HeldDarkness>()
        .init_resource::<HeldDayCycle>()
        .init_resource::<HeldLightBudget>()
        .init_resource::<HeldLightTuning>()
        .init_resource::<SelfLitMaterials>()
        .add_systems(Update, carry_lights_when_dark.before(CharacterSystems))
        .add_systems(
            Update,
            (
                // Their commands go together: one sync point before the lights and props are worked on.
                (light_held_slots, mark_light_props, feed_stance),
                (
                    (place_held_lights, budget_held_lights).run_if(any_with_component::<HeldTorch>),
                    self_light_props.run_if(any_with_component::<SelfLitProp>),
                ),
            )
                .chain()
                .after(CharacterSystems),
        );
}

/// Marks the prop root of each held light.
fn mark_light_props(mut commands: Commands, carriers: Query<&HeldProps, Changed<HeldProps>>) {
    for props in &carriers {
        for prop in props.props.iter().filter(|p| p.light.is_some()) {
            commands.entity(prop.entity).try_insert(SelfLitProp);
        }
    }
}

type AddedMaterial = Added<MeshMaterial3d<StandardMaterial>>;
type MaterialSlot = &'static mut MeshMaterial3d<StandardMaterial>;

/// Swaps the materials under held-light props for their self-lit variants:
/// meshes added under a marked prop, and everything under a newly marked one.
/// They also cast no shadows (the carried light shines from inside them).
fn self_light_props(
    mut commands: Commands,
    mut cache: ResMut<SelfLitMaterials>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    props: Query<(Entity, Ref<SelfLitProp>)>,
    children: Query<&Children>,
    mut meshes: ParamSet<(Query<(), AddedMaterial>, Query<MaterialSlot>)>,
) {
    // From the props down (a handful of entities), never from every new mesh of the world up.
    let added = meshes.p0();
    let mut targets: Vec<Entity> = Vec::new();
    for (prop, mark) in &props {
        targets.extend(children.iter_descendants(prop).filter(|e| mark.is_added() || added.contains(*e)));
    }
    let mut meshes = meshes.p1();
    for entity in targets {
        let Ok(mut mesh) = meshes.get_mut(entity) else { continue };
        // The light sits in the prop: its surfaces cast no shadow of it.
        commands.entity(entity).try_insert(NotShadowCaster);
        let id = mesh.0.id();
        if cache.made.contains(&id) {
            continue;
        }
        let handle = if let Some(h) = cache.by_source.get(&id) {
            h.clone()
        } else {
            let Some(source) = materials.get(id) else { continue };
            // Flames and smoke keep their own (animated) materials.
            let Some(lit) = mw_assets::self_lit(source) else { continue };
            // A prop that loads again brings materials with new ids: the variants of those that are gone go too.
            cache.by_source.retain(|id, _| materials.contains(*id));
            cache.made.retain(|id| materials.contains(*id));
            let h = materials.add(lit);
            cache.made.insert(h.id());
            cache.by_source.insert(id, h.clone());
            h
        };
        mesh.0 = handle;
    }
}

/// Dark by the sky clock and `cycle` (exterior rule; interiors' ambient rule needs the
/// actor's cell: follow-up).
fn clock_dark(time: Option<&sf_sky_bevy::GameClock>, config: Option<&sf_sky_bevy::SkyConfig>, cycle: DayCycle) -> bool {
    match (time, config) {
        (Some(t), Some(c)) => exterior_dark(c.sky_clock(t).hour(&c.0.calendar), cycle),
        _ => false,
    }
}

/// The held override for an actor: the dark loadout while dark, else the
/// recipe's own (daylight) one.
fn held_override(rules: &MwCharacters, kind: &str, id: &RecordId, dark: bool) -> Option<Vec<sf_character::HeldItem>> {
    if !dark {
        return None;
    }
    rules.actors().held(kind, id, HeldContext { dark, in_combat: false }, LevelledSeed::BY_RECORD).ok()
}

fn carry_lights_when_dark(
    rules: Res<HeldRules>,
    mut darkness: ResMut<HeldDarkness>,
    cycle: Res<HeldDayCycle>,
    time: Option<Res<sf_sky_bevy::GameClock>>,
    config: Option<Res<sf_sky_bevy::SkyConfig>>,
    mut characters: Query<(Entity, &mut Character, Option<Ref<EquippedHeld>>)>,
    mut let_go: RemovedComponents<EquippedHeld>,
) {
    let dark = darkness.forced.unwrap_or_else(|| clock_dark(time.as_deref(), config.as_deref(), cycle.0));
    let changed = darkness.applied != Some(dark);
    if changed {
        darkness.applied = Some(dark);
    }
    let let_go: Vec<Entity> = let_go.read().collect();
    for (body, mut character, equipped) in &mut characters {
        if !changed && !character.is_added() && !let_go.contains(&body) && !equipped.as_ref().is_some_and(Ref::is_changed) {
            continue;
        }
        let Character::Record { kind, id, state } = &*character else { continue };
        let held = match &equipped {
            Some(e) => {
                let items: Vec<&str> = e.0.iter().map(String::as_str).collect();
                rules.0.actors().held_equipped(kind, id, state.person.as_ref(), &items).inspect_err(|err| bevy_log::warn!("held items of {kind}:{id}: {err}")).ok()
            }
            None => held_override(&rules.0, kind, id, dark),
        };
        if state.held != held
            && let Character::Record { state, .. } = &mut *character
        {
            state.held = held;
        }
    }
}

/// The `LIGH` record's light on each new held light slot.
fn light_held_slots(
    mut commands: Commands,
    rules: Res<HeldRules>,
    calibration: Option<Res<LightCalibration>>,
    tuning: Res<HeldLightTuning>,
    slots: Query<(Entity, &HeldLightSlot, Option<&RenderLayers>), Added<HeldLightSlot>>,
    parents: Query<&ChildOf>,
    carriers: Query<(), With<HeldProps>>,
) {
    let calibration = calibration.map(|c| *c).unwrap_or_default();
    for (entity, slot, layers) in &slots {
        let Some(info) = torch_info(&rules.0.actors().items(), slot) else { continue };
        let mut light = calibration.point_light(&info);
        light.intensity *= tuning.intensity_scale(&calibration, info.radius);
        light.radius = tuning.source_radius_m;
        // The budget writes the range from the reach (short until it holds a shadow map).
        let reach = calibration.reach(info.radius);
        // `CarriedLight`: a held light is never "still" for the lamp shadow cache (an idle sway under
        // 1 mm per frame settled it, and each settling faded its shadow out and in: SH-34). A torch
        // standing in the world is a plain lamp (`mw_assets::lights`) and stays cached.
        let mut e = commands.spawn((light, HeldTorch, CarriedLight, BudgetedShadow { priority: TORCH_SHADOW_PRIORITY }, reach, Transform::IDENTITY, Visibility::Inherited, ChildOf(entity)));
        // The slot's light layers from the first frame (the worldspace's content and shadow-only
        // layers: Bevy pairs a light only with the casters and views sharing its `RenderLayers`,
        // so the carrier's first-person head casts too); `sf_character_bevy`'s layer propagation
        // keeps them in step when the carrier changes worldspace.
        if let Some(layers) = layers {
            e.insert(layers.clone());
        }
        if let Some(carrier) = parents.iter_ancestors(entity).find(|a| carriers.contains(*a)) {
            e.insert(HeldTorchOf(carrier));
        }
        // The held prop (the slot's parent, holding the torch's meshes) casts nothing into its own
        // light's shadow (F8, `shadow.lamp.bias.texel`): its head around the flame would stripe.
        if let Ok(prop) = parents.get(entity) {
            e.insert(sf_sky_bevy::LampFixture(prop.parent()));
        }
        let entity = e.id();
        if info.animation != LightAnimation::Steady {
            e.insert((
                AnimatedLight { intensity: light.intensity, animation: info.animation, seed: u32::try_from(entity.to_bits() & u64::from(u32::MAX)).unwrap_or(0) },
                sf_sky_bevy::SteadyIntensity(light.intensity),
            ));
        }
    }
}

/// Keeps each carried light [`HeldLightTuning::clearance_m`] off its
/// carrier's axis (last frame's transforms: a frame of lag is invisible).
fn place_held_lights(
    tuning: Res<HeldLightTuning>,
    mut lights: Query<(&HeldTorchOf, &ChildOf, &mut Transform), With<HeldTorch>>,
    globals: Query<&GlobalTransform>,
) {
    for (carrier, slot, mut transform) in &mut lights {
        let (Ok(carrier), Ok(slot)) = (globals.get(carrier.0), globals.get(slot.parent())) else { continue };
        let affine = slot.affine();
        if affine.matrix3.determinant().abs() < 1e-9 {
            continue;
        }
        let at = held_light_position(slot.translation(), carrier.translation(), carrier.forward().into(), tuning.clearance_m);
        let local = affine.inverse().transform_point3(at);
        if transform.translation.distance_squared(local) > 1e-8 {
            transform.translation = local;
        }
    }
}

/// Where a carried light shines from: the flame, pushed horizontally away
/// from the carrier's vertical axis (through `axis`) until `clearance` off
/// it (straight ahead when the flame is on the axis).
pub fn held_light_position(flame: Vec3, axis: Vec3, forward: Vec3, clearance: f32) -> Vec3 {
    let mut off = flame - axis;
    off.y = 0.0;
    let d = off.length();
    if d >= clearance {
        return flame;
    }
    let out = if d > 1e-3 { off / d } else { Vec3::new(forward.x, 0.0, forward.z).normalize_or_zero() };
    flame + out * (clearance - d)
}

/// A carried light's info: the record's, `Off by default` ignored (vanilla
/// carried torches have it and still shine), else the slot's color and radius.
fn torch_info(db: &RecordDb, slot: &HeldLightSlot) -> Option<mw_world::LightInfo> {
    let from_record = db.get::<Light>(&slot.item).and_then(|l| {
        let mut lit = l.clone();
        lit.data.flags.remove(LightFlags::OFF_BY_DEFAULT);
        mw_world::light_info(&lit)
    });
    from_record.or_else(|| {
        let l = &slot.light;
        (l.radius > 0.0).then(|| mw_world::LightInfo { color: l.color.to_array(), radius: l.radius, animation: LightAnimation::Steady, fire: false })
    })
}

/// Keeps the [`HeldLightBudget`] nearest held lights to the camera lit.
fn budget_held_lights(
    budget: Res<HeldLightBudget>,
    cameras: Query<&GlobalTransform, sf_view_bevy::GameView>,
    mut torches: Query<(Entity, &GlobalTransform, &ChildOf, &mut Visibility), With<HeldTorch>>,
    props: Query<&InheritedVisibility>,
) {
    let Some(eye) = cameras.iter().next().map(GlobalTransform::translation) else { return };
    // Ranked by distance among those whose prop shows (a parked torch takes no slot).
    let mut ranked: Vec<(f32, Entity)> = torches
        .iter()
        .filter(|(_, _, prop, _)| props.get(prop.parent()).is_ok_and(|v| v.get()))
        .map(|(e, t, _, _)| (t.translation().distance_squared(eye), e))
        .collect();
    ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (rank, (_, entity)) in ranked.iter().enumerate() {
        if let Ok((_, _, _, mut visibility)) = torches.get_mut(*entity) {
            let want = if rank < budget.max { Visibility::Inherited } else { Visibility::Hidden };
            visibility.set_if_neq(want);
        }
    }
}

/// The graph's `stance` and `torch` from readiness and what is held.
#[allow(clippy::type_complexity)]
fn feed_stance(
    rules: Res<HeldRules>,
    characters: Query<
        (&CharacterBody, Option<&CharacterReadiness>, Option<&HeldProps>),
        Or<(Changed<CharacterBody>, Changed<CharacterReadiness>, Changed<HeldProps>)>,
    >,
    mut animators: Query<&mut sf_anim_bevy::Animator>,
) {
    for (body, readiness, props) in &characters {
        let readiness = readiness.map_or(Readiness::Sheathed, |r| r.0);
        if let Ok(mut animator) = animators.get_mut(body.body) {
            for (param, value) in rules.graph_params(readiness, props) {
                animator.set_float(param, value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_color::Color;
    use bevy_material::AlphaMode;

    #[test]
    fn torch_slots_light_with_the_record_or_the_slot() {
        let db = RecordDb::new();
        let slot = HeldLightSlot {
            item: RecordId::new("torch"),
            light: sf_character::HeldLight { attach_node: None, color: Vec3::new(1.0, 0.6, 0.3), radius: 3.0 },
        };
        let info = torch_info(&db, &slot).expect("no record: the slot's own light");
        assert!((info.radius - 3.0).abs() < 1e-6 && info.animation == LightAnimation::Steady);
        let dark = HeldLightSlot { light: sf_character::HeldLight { radius: 0.0, ..slot.light.clone() }, ..slot };
        assert!(torch_info(&db, &dark).is_none());
    }

    #[test]
    fn carried_lights_keep_clear_of_the_carrier() {
        let axis = Vec3::new(10.0, 0.0, 5.0);
        let flame = axis + Vec3::new(0.3, 1.2, 0.0);
        let at = held_light_position(flame, axis, Vec3::Z, 0.7);
        assert!((at - (axis + Vec3::new(0.7, 1.2, 0.0))).length() < 1e-5, "pushed outward, height kept: {at}");
        let far = axis + Vec3::new(0.0, 1.0, 0.9);
        assert_eq!(held_light_position(far, axis, Vec3::Z, 0.7), far, "already clear");
        let on_axis = held_light_position(axis + Vec3::Y, axis, Vec3::NEG_Z, 0.7);
        assert!((on_axis - (axis + Vec3::new(0.0, 1.0, -0.7))).length() < 1e-5, "ahead when on the axis");
    }

    #[test]
    fn carried_lights_read_fully_lit_where_the_original_saturates() {
        let calibration = LightCalibration::default();
        let tuning = HeldLightTuning::default();
        let radius = 256.0 * 0.014_285_714; // the vanilla torch, in meters
        let scale = tuning.intensity_scale(&calibration, radius);
        assert!(scale > 0.05 && scale < 0.15, "{scale}");
        // Inverse-square brightness relative to "fully lit" for a white surface facing the light.
        let full = calibration.fully_lit_distance(radius);
        let at = |d: f32| scale * (full / d).powi(2);
        assert!((at(radius / 3.0) - 1.0).abs() < 1e-3, "fully lit at a third of the radius");
        assert!(at(0.5) < 8.0, "carrier at 0.5 m: {}", at(0.5));
        assert!(at(1.5) > 0.5, "ground under the torch: {}", at(1.5));
    }

    #[test]
    fn a_light_models_own_surfaces_glow_at_fully_lit_and_take_no_light() {
        let opaque = StandardMaterial { base_color: Color::linear_rgb(0.5, 0.5, 0.5), ..StandardMaterial::default() };
        let lit = mw_assets::self_lit(&opaque).expect("opaque surfaces are self-lit");
        assert!(lit.base_color.to_linear().red.abs() < 1e-6, "no lit base");
        assert!(lit.reflectance == 0.0 && lit.emissive_exposure_weight.abs() < 1e-6, "fully lit is exposure-independent");
        assert!((lit.emissive.red - 0.5).abs() < 1e-6, "fully lit = the plain texture in exposed units");
        let flame = StandardMaterial { alpha_mode: AlphaMode::Add, ..StandardMaterial::default() };
        assert!(mw_assets::self_lit(&flame).is_none(), "flames keep their material");
    }

    /// A carried light's meshes glow whether they were there when it was marked or came later; a mesh of the world does not,
    /// however long nobody carried a light when it came.
    #[test]
    fn only_what_hangs_under_a_carried_light_is_self_lit() {
        let mut app = App::new();
        app.init_resource::<SelfLitMaterials>()
            .insert_resource(Assets::<StandardMaterial>::default())
            .add_systems(Update, self_light_props.run_if(any_with_component::<SelfLitProp>));
        let plain = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
        let mesh = |app: &mut App, under: Entity| app.world_mut().spawn((MeshMaterial3d(plain.clone()), ChildOf(under))).id();
        let glows = |app: &App, e: Entity| app.world().get::<MeshMaterial3d<StandardMaterial>>(e).unwrap().0 != plain;
        let house = app.world_mut().spawn_empty().id();
        let wall = mesh(&mut app, house);
        app.update();
        let torch = app.world_mut().spawn_empty().id();
        let handle = mesh(&mut app, torch);
        app.update();
        assert!(!glows(&app, handle), "not marked yet");
        app.world_mut().entity_mut(torch).insert(SelfLitProp);
        app.update();
        assert!(glows(&app, handle) && !glows(&app, wall));
        let (late, deep) = (mesh(&mut app, torch), mesh(&mut app, handle));
        let door = mesh(&mut app, house);
        app.update();
        assert!(glows(&app, late) && glows(&app, deep) && !glows(&app, door));
        assert!(app.world().get::<NotShadowCaster>(late).is_some() && app.world().get::<NotShadowCaster>(door).is_none());
    }

    /// A torch whose model loads anew each time leaves no variant behind, and one marked again keeps its variant.
    #[test]
    fn the_variants_of_materials_that_are_gone_are_given_back() {
        let mut app = App::new();
        app.init_resource::<SelfLitMaterials>()
            .insert_resource(Assets::<StandardMaterial>::default())
            .add_systems(Update, self_light_props.run_if(any_with_component::<SelfLitProp>));
        for visit in 0..10 {
            let world = app.world_mut();
            let source = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
            let torch = world.spawn(SelfLitProp).id();
            let part = world.spawn((MeshMaterial3d(source.clone()), ChildOf(torch))).id();
            app.update();
            let worn = |app: &App| app.world().get::<MeshMaterial3d<StandardMaterial>>(part).unwrap().0.id();
            let variant = worn(&app);
            assert_ne!(variant, source.id(), "visit {visit}: self-lit");
            app.world_mut().entity_mut(torch).insert(SelfLitProp);
            app.update();
            assert_eq!(worn(&app), variant, "visit {visit}: marked again");
            assert_eq!(app.world().resource::<SelfLitMaterials>().by_source.len(), 1, "visit {visit}: only this visit's");
            let world = app.world_mut();
            world.despawn(torch);
            let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
            materials.remove(source.id());
            materials.remove(variant);
        }
        assert_eq!(app.world().resource::<SelfLitMaterials>().made.len(), 1);
    }

    #[test]
    fn torch_arm_follows_a_shown_off_hand_light() {
        let mount = sf_character::Mount::at("Shield Bone");
        let light = sf_character::HeldLight { attach_node: None, color: Vec3::ONE, radius: 3.0 };
        let mut torch = sf_character::HeldItem::always(RecordId::new("torch"), sf_vfs::VfsPath::new("l/t.nif").unwrap(), Hand::Off, mount);
        torch.light = Some(light);
        assert!(torch.shows_off_hand_light(Readiness::Sheathed) && torch.shows_off_hand_light(Readiness::Drawn));
        torch.drawn = None; // hidden while a two-hander is drawn
        assert!(!torch.shows_off_hand_light(Readiness::Drawn));
        torch.light = None;
        assert!(!torch.shows_off_hand_light(Readiness::Sheathed), "a shield");
    }

    #[test]
    fn darkness_follows_the_clock() {
        let config = sf_sky_bevy::SkyConfig::default();
        let at = |hour: f64| {
            let mut t = sf_sky_bevy::GameClock::default();
            t.set_hour(hour, config.day_ms());
            clock_dark(Some(&t), Some(&config), DayCycle::default())
        };
        assert!(at(21.0) && at(3.0), "torches at night");
        assert!(!at(12.0) && !at(18.5), "none by day or at dusk before 19:00");
        assert!(!clock_dark(None, None, DayCycle::default()), "no clock: day");
    }

    /// BG-83: the dark rule reads [`HeldDayCycle`], so an ini's later night moves the torch hour.
    #[test]
    fn torches_follow_the_day_cycle_resource() {
        use bevy_ecs::system::RunSystemOnce;
        let dir = std::env::temp_dir().join(format!("mw_actors_bevy_held_cycle_{}", std::process::id()));
        let store = sf_bake::Store::open(&dir).expect("temp store");
        let db = Arc::new(RecordDb::new());
        let content = Arc::new(MwCharacters::new(db, Arc::new(sf_vfs::Vfs::builder().build()), store, sf_bake::Manifest::default(), mw_physics::ClothMode::default()));
        let config = sf_sky_bevy::SkyConfig::default();
        let mut clock = sf_sky_bevy::GameClock::default();
        clock.set_hour(21.5, config.day_ms());
        let applied = |cycle: Option<DayCycle>| {
            let mut world = World::new();
            world.insert_resource(HeldRules(Arc::clone(&content)));
            world.init_resource::<HeldDarkness>();
            world.insert_resource(HeldDayCycle(cycle.unwrap_or_default()));
            world.insert_resource(clock);
            world.insert_resource(config.clone());
            world.run_system_once(carry_lights_when_dark).expect("runs");
            world.resource::<HeldDarkness>().applied
        };
        assert_eq!(applied(None), Some(true), "vanilla: dark from 19:00");
        // `Sunset Time=21`, `Sunset Duration=2`: night at 23, dark from 22.
        assert_eq!(applied(Some(DayCycle { sunrise: 6.0, night_start: 23.0 })), Some(false), "a later night: no torch at 21:30");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Taken off again, what was equipped by hand leaves the hands, and the record's own look is back.
    #[test]
    fn equipped_by_hand_and_taken_off_again() {
        let dir = std::env::temp_dir().join(format!("mw_actors_bevy_held_off_{}", std::process::id()));
        let mut db = RecordDb::new();
        db.register::<tes3::esp::Npc>("NPC_").unwrap();
        let src = db.add_source("people", &[]);
        let id = RecordId::new("somebody");
        db.define(src, id.clone(), tes3::esp::Npc { id: "somebody".into(), ..Default::default() }).unwrap();
        let vfs = Arc::new(sf_vfs::Vfs::builder().build());
        let content = MwCharacters::new(Arc::new(db), vfs, sf_bake::Store::open(&dir).unwrap(), sf_bake::Manifest::default(), mw_physics::ClothMode::default());
        let mut app = App::new();
        app.insert_resource(HeldRules(Arc::new(content))).init_resource::<HeldDarkness>().init_resource::<HeldDayCycle>().add_systems(Update, carry_lights_when_dark);
        let who = app.world_mut().spawn((Character::record("NPC_", id), EquippedHeld::default())).id();
        let held = |app: &mut App| {
            app.update();
            let Character::Record { state, .. } = app.world().get(who).unwrap() else { unreachable!() };
            state.held.as_ref().map(Vec::len)
        };
        assert_eq!(held(&mut app), Some(0), "nothing in its hands");
        app.world_mut().entity_mut(who).remove::<EquippedHeld>();
        assert_eq!(held(&mut app), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A creature that carries weapons, and a levelled list that shows it, hold what they are given: nothing, when that is nothing.
    #[test]
    fn a_creature_given_nothing_to_hold_holds_nothing() {
        use tes3::esp::{Creature, CreatureFlags, LeveledCreature, Weapon};
        let dir = std::env::temp_dir().join(format!("mw_actors_bevy_held_zorp_{}", std::process::id()));
        let mut db = RecordDb::new();
        db.register::<Creature>("CREA").unwrap();
        db.register::<LeveledCreature>("LEVC").unwrap();
        db.register::<Weapon>("WEAP").unwrap();
        let src = db.add_source("creatures", &[]);
        let id = RecordId::new;
        let zorp = Creature { id: "zorp".into(), creature_flags: CreatureFlags::WEAPON_AND_SHIELD, inventory: vec![(1, tes3::esp::FixedString("flat_stick".into()))], ..Default::default() };
        db.define(src, id("zorp"), zorp).unwrap();
        db.define(src, id("zorps"), LeveledCreature { id: "zorps".into(), creatures: vec![("zorp".into(), 1)], ..Default::default() }).unwrap();
        db.define(src, id("flat_stick"), Weapon { id: "flat_stick".into(), ..Default::default() }).unwrap();
        let vfs = Arc::new(sf_vfs::Vfs::builder().build());
        let content = MwCharacters::new(Arc::new(db), vfs, sf_bake::Store::open(&dir).unwrap(), sf_bake::Manifest::default(), mw_physics::ClothMode::default());
        let mut app = App::new();
        app.insert_resource(HeldRules(Arc::new(content))).init_resource::<HeldDarkness>().init_resource::<HeldDayCycle>().add_systems(Update, carry_lights_when_dark);
        let holders = [("CREA", "zorp"), ("LEVC", "zorps")].map(|(kind, name)| app.world_mut().spawn((Character::record(kind, id(name)), EquippedHeld::default())).id());
        app.update();
        for who in holders {
            let Character::Record { state, id, .. } = app.world().get(who).unwrap() else { unreachable!() };
            assert_eq!(state.held.as_ref().map(Vec::len), Some(0), "{id}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The lit torch is the one near the game's camera, wherever an off-screen camera stands and
    /// whichever of the two was spawned first.
    #[test]
    fn held_lights_follow_the_game_view_next_to_an_offscreen_camera() {
        for studio_first in [true, false] {
            let mut app = App::new();
            app.insert_resource(HeldLightBudget { max: 1 }).add_systems(Update, budget_held_lights);
            let world = app.world_mut();
            let at = |x: f32| GlobalTransform::from_xyz(x, 0.0, 0.0);
            let studio = |world: &mut World| world.spawn((sf_view_bevy::Offscreen, Camera3d::default(), at(100.0))).id();
            let early = studio_first.then(|| studio(world));
            world.spawn((Camera3d::default(), at(0.0)));
            let studio = early.unwrap_or_else(|| studio(world));
            let prop = world.spawn(InheritedVisibility::VISIBLE).id();
            let mut torch = |x: f32| world.spawn((HeldTorch, at(x), Visibility::Inherited, ChildOf(prop))).id();
            let (near, far) = (torch(1.0), torch(99.0));
            for active in [true, false] {
                app.world_mut().get_mut::<Camera>(studio).unwrap().is_active = active;
                app.update();
                let shown = |e: Entity| app.world().get::<Visibility>(e).copied();
                assert_eq!((shown(near), shown(far)), (Some(Visibility::Inherited), Some(Visibility::Hidden)), "active: {active}");
            }
        }
    }
}
