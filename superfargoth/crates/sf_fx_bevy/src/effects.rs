//! The `bevy_hanabi` assets: one for each [`Variant`], a combination that needs its own shader or its own amount of memory. What an
//! emitter is like comes in as the instance's properties ([`Numbers`]), so another file rarely means another shader.
//!
//! Our own modifiers: hanabi's shaders are templates that take text, ours is in `shaders/`. Only its init and update stages can read
//! properties (its `properties.rs:170`); what the render stage needs is written into each particle.

use std::borrow::Cow;

use bevy_asset::Handle;
use bevy_hanabi::prelude::*;
use bevy_hanabi::{BoxedModifier, Modifier, RenderContext, RenderModifier, ShaderWriter, SlotDimension};
use bevy_image::Image;
use bevy_math::{Quat, Vec3, Vec4};
use bevy_reflect::Reflect;
use sf_fx::{Blend, EmitterDef, Facing, Light, MAX_CAPACITY, MAX_KEYS, Shape};

/// The amounts of particles an instance can hold, smallest first.
const CLASSES: [u32; 3] = [64, 512, MAX_CAPACITY]; // tunables: const (capacity: an instance's slab of GPU memory)

/// What of an emitter picks its asset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Variant {
    pub blend: Blend,
    pub facing: Facing,
    pub textured: bool,
    pub capacity: u32,
}

impl Variant {
    pub(crate) fn of(def: &EmitterDef) -> Self {
        let capacity = CLASSES.into_iter().find(|c| *c >= def.capacity).unwrap_or(MAX_CAPACITY);
        Self { blend: def.blend, facing: def.facing, textured: def.texture.is_some(), capacity }
    }

    /// Every one there can be.
    #[cfg(test)]
    pub(crate) fn all() -> impl Iterator<Item = Self> {
        [Blend::Blend, Blend::Add].into_iter().flat_map(|blend| {
            [Facing::Camera, Facing::Velocity].into_iter().flat_map(move |facing| {
                [false, true].into_iter().flat_map(move |textured| CLASSES.into_iter().map(move |capacity| Self { blend, facing, textured, capacity }))
            })
        })
    }

    /// Cards simulated from their anchor, on screen or not: one that waits unseen still empties.
    pub(crate) fn asset(self) -> EffectAsset {
        let mut module = Module::default();
        for (name, v) in Numbers::default().slots() {
            module.add_property(name, v.into());
        }
        module.add_texture_slot("fog volume", SlotDimension::D3);
        if self.textured {
            module.add_texture_slot("card", SlotDimension::D2);
        }
        let look = Look { add: self.blend == Blend::Add, streak: self.facing == Facing::Velocity, textured: self.textured };
        EffectAsset::new(self.capacity, SpawnerSettings::rate(0.0.into()).with_starts_active(false), module)
            .with_name(format!("fx {:?} {:?}{} {}", self.blend, self.facing, if self.textured { " textured" } else { "" }, self.capacity))
            .with_simulation_space(SimulationSpace::Local)
            .with_simulation_condition(SimulationCondition::Always)
            .with_alpha_mode(if look.add { AlphaMode::Add } else { AlphaMode::Blend })
            .init(Motion { init: true })
            .update(Motion { init: false })
            .render(look)
    }

    /// The images of its texture slots, in their order.
    pub(crate) fn images(fog: &Handle<Image>, card: Option<&Handle<Image>>) -> Vec<Handle<Image>> {
        std::iter::once(fog).chain(card).cloned().collect()
    }
}

const ATTRIBUTES: &[Attribute] = &[
    Attribute::POSITION,
    Attribute::VELOCITY,
    Attribute::AGE,
    Attribute::LIFETIME,
    Attribute::SIZE,
    Attribute::HDR_COLOR,
    // The fog's params; the emitter's place and the stretch; nits and brightness on screen.
    Attribute::F32X4_0,
    Attribute::F32X4_1,
    Attribute::F32X2_0,
];

/// How particles are born, and how they move.
#[derive(Clone, Copy, Debug, Reflect)]
struct Motion {
    init: bool,
}

impl Modifier for Motion {
    fn context(&self) -> ModifierContext {
        if self.init { ModifierContext::Init } else { ModifierContext::Update }
    }

    fn attributes(&self) -> Cow<'_, [Attribute]> {
        Cow::Borrowed(ATTRIBUTES)
    }

    fn boxed_clone(&self) -> BoxedModifier {
        Box::new(*self)
    }

    fn apply(&self, _: &mut Module, to: &mut ShaderWriter) -> Result<(), ExprError> {
        to.extra_code += include_str!("shaders/lib.wgsl");
        to.main_code += if self.init { include_str!("shaders/init.wgsl") } else { include_str!("shaders/update.wgsl") };
        Ok(())
    }
}

/// How they are drawn.
#[derive(Clone, Copy, Debug, Reflect)]
struct Look {
    add: bool,
    streak: bool,
    textured: bool,
}

impl Modifier for Look {
    fn context(&self) -> ModifierContext {
        ModifierContext::Render
    }

    fn as_render(&self) -> Option<&dyn RenderModifier> {
        Some(self)
    }

    fn as_render_mut(&mut self) -> Option<&mut dyn RenderModifier> {
        Some(self)
    }

    fn into_boxed_render(self: Box<Self>) -> Option<Box<dyn RenderModifier>> {
        Some(self)
    }

    fn attributes(&self) -> Cow<'_, [Attribute]> {
        Cow::Borrowed(ATTRIBUTES)
    }

    fn boxed_clone(&self) -> BoxedModifier {
        Box::new(*self)
    }

    fn apply(&self, _: &mut Module, _: &mut ShaderWriter) -> Result<(), ExprError> {
        Err(ExprError::TypeError("a render stage in a compute pass".into()))
    }
}

impl RenderModifier for Look {
    fn apply_render(&self, _: &mut Module, to: &mut RenderContext) -> Result<(), ExprError> {
        to.set_needs_uv();
        to.render_extra += &sf_render_order_bevy::particle_fog_text();
        to.render_extra += if self.add { include_str!("shaders/fogged_add.wgsl") } else { include_str!("shaders/fogged_blend.wgsl") };
        let facing = if self.streak { include_str!("shaders/facing_velocity.wgsl") } else { include_str!("shaders/facing_camera.wgsl") };
        to.vertex_code += &include_str!("shaders/vertex.wgsl").replace("FACING", facing);
        to.fragment_code += if self.textured { include_str!("shaders/fragment_texture.wgsl") } else { include_str!("shaders/fragment_round.wgsl") };
        if !self.streak {
            to.set_needs_particle_fragment();
            to.fragment_code += include_str!("shaders/fragment_fog.wgsl");
        }
        Ok(())
    }

    fn boxed_render_clone(&self) -> Box<dyn RenderModifier> {
        Box::new(*self)
    }

    fn as_modifier(&self) -> &dyn Modifier {
        self
    }
}

/// One instance's properties; positions from its anchor, axes the world's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Numbers {
    /// Where the emitter was, and is.
    pub last: Vec3,
    pub place: Vec3,
    /// +Y onto its direction.
    pub turn: Quat,
    /// Its size, which shape.
    pub shape: Vec4,
    /// Speeds from, to; lives from, to.
    pub born: Vec4,
    /// The air: its velocity as far as the particles go with it, m/s, and its drag, 1/s.
    pub air: Vec4,
    /// Nits, brightness on screen, stretch in seconds, share of gravity.
    pub shown: Vec4,
    /// The keys: their times, their values.
    pub size: [Vec4; 2],
    pub color_t: Vec4,
    pub color: [Vec4; MAX_KEYS],
    /// [`sf_render_order_bevy::TranslucentFog::params`].
    pub fog: Vec4,
}

/// `keys` with its last one repeated to fill the slots.
fn padded<T: Copy + Default>(keys: &[T]) -> [T; MAX_KEYS] {
    let last = keys.last().copied().unwrap_or_default();
    std::array::from_fn(|i| keys.get(i).copied().unwrap_or(last))
}

impl Numbers {
    /// What stays while it runs: `def` asked for in direction `dir`, with `tint` and `size` (ones for what does not inherit them).
    /// The sun and the sky come in through [`Self::lit`].
    pub(crate) fn of(def: &EmitterDef, dir: Vec3, tint: Vec3, size: f32) -> Self {
        let shape = match def.shape {
            Shape::Point => Vec4::ZERO,
            Shape::Sphere { radius } => Vec4::new(radius * size, 0.0, 0.0, 0.0),
            Shape::Disc { radius } => Vec4::new(radius * size, 0.0, 0.0, 1.0),
            Shape::Cone { radius, angle_deg } => Vec4::new(radius * size, angle_deg.to_radians(), 0.0, 2.0),
            Shape::Box { half } => (Vec3::from_array(half) * size).extend(3.0),
        };
        let (nits, on_screen) = match def.light {
            Light::Lit => (1.0, 0.0),
            Light::Glow { nits, on_screen } => (nits, on_screen),
        };
        let sizes = padded(&def.size_m);
        let colors = padded(&def.color);
        Self {
            turn: Quat::from_rotation_arc(Vec3::Y, dir.normalize_or(Vec3::Y)),
            shape,
            born: Vec4::new(def.speed.0 * size, def.speed.1 * size, def.life_s.0, def.life_s.1),
            air: Vec4::new(0.0, 0.0, 0.0, def.drag),
            shown: Vec4::new(nits, on_screen, def.stretch_s, def.gravity),
            size: [Vec4::from_array(sizes.map(|k| k.0)), Vec4::from_array(sizes.map(|k| k.1)) * size],
            color_t: Vec4::from_array(colors.map(|k| k.0)),
            color: colors.map(|(_, c)| Vec4::from_array(c) * tint.extend(1.0)),
            ..Self::default()
        }
    }

    /// Under this light (radiance before exposure).
    pub(crate) fn lit(mut self, light: Vec3) -> Self {
        self.color = self.color.map(|c| c * light.extend(1.0));
        self
    }

    fn slots(&self) -> [(&'static str, Vec4); 15] {
        let [color_0, color_1, color_2, color_3] = self.color;
        [
            ("last", self.last.extend(0.0)),
            ("place", self.place.extend(0.0)),
            ("turn", Vec4::from(self.turn)),
            ("shape", self.shape),
            ("born", self.born),
            ("air", self.air),
            ("shown", self.shown),
            ("size_t", self.size[0]),
            ("size_v", self.size[1]),
            ("color_t", self.color_t),
            ("color_0", color_0),
            ("color_1", color_1),
            ("color_2", color_2),
            ("color_3", color_3),
            ("fog", self.fog),
        ]
    }

    pub(crate) fn properties(&self) -> EffectProperties {
        EffectProperties::default().with_properties(self.slots().map(|(name, v)| (name.to_owned(), v.into())))
    }

    pub(crate) fn write(&self, mut to: bevy_ecs::change_detection::Mut<EffectProperties>) {
        for (name, v) in self.slots() {
            to = EffectProperties::set_if_changed(to, name, v.into());
        }
    }
}

/// No shader at all, for the test that wants to see it reported.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Reflect)]
pub(crate) struct Broken;

#[cfg(test)]
impl Modifier for Broken {
    fn context(&self) -> ModifierContext {
        ModifierContext::Update
    }

    fn attributes(&self) -> Cow<'_, [Attribute]> {
        Cow::Borrowed(ATTRIBUTES)
    }

    fn boxed_clone(&self) -> BoxedModifier {
        Box::new(*self)
    }

    fn apply(&self, _: &mut Module, to: &mut ShaderWriter) -> Result<(), ExprError> {
        to.main_code += "particle.position = no_such_name;\n";
        Ok(())
    }
}
