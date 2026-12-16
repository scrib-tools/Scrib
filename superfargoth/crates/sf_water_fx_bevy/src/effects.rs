//! The two effects as `bevy_hanabi` assets: one for all droplets, one for all mist. What a fall is like comes in as the instance's
//! properties ([`Look`]), so a hundred falls share two shaders.
//!
//! Our own modifiers: hanabi's shaders are templates that take text. Properties are only readable in its init and update stages (the
//! render stage binds them but declares no index, its `properties.rs:170`), so the light is written into each particle there
//! (`hdr_color`) and the render stage only exposes it. The fog's params travel the same way (`f32x4_0`); its volume is the effect's
//! one texture, the froxel volume every translucent samples ([`sf_render_order_bevy::TranslucentFog`]), read with the same function.

use std::borrow::Cow;

use bevy_hanabi::prelude::*;
use bevy_hanabi::{BoxedModifier, Modifier, RenderContext, RenderModifier, ShaderWriter, SlotDimension};
use bevy_math::{Vec3, Vec4};
use bevy_reflect::Reflect;

/// The most droplets, and mist cards, one fall has alive: an instance's GPU memory.
pub(crate) const CAPACITY: [u32; 2] = [4096, 512]; // tunables: const (capacity: one instance's slab)
/// How long a droplet is smeared, seconds: the eye's own, about a 60 Hz frame at half shutter twice over.
const SHUTTER_S: &str = "0.02"; // tunables: const (maths: the length of a streak at a speed)

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub(crate) enum Kind {
    Drops,
    Mist,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
enum Stage {
    Init,
    Update,
    Render,
}

/// One stage of one effect, its text from `shaders/`.
#[derive(Clone, Copy, Debug, Reflect)]
struct Code {
    kind: Kind,
    stage: Stage,
}

impl Modifier for Code {
    fn context(&self) -> ModifierContext {
        match self.stage {
            Stage::Init => ModifierContext::Init,
            Stage::Update => ModifierContext::Update,
            Stage::Render => ModifierContext::Render,
        }
    }

    fn as_render(&self) -> Option<&dyn RenderModifier> {
        (self.stage == Stage::Render).then_some(self)
    }

    fn as_render_mut(&mut self) -> Option<&mut dyn RenderModifier> {
        if self.stage == Stage::Render { Some(self) } else { None }
    }

    fn into_boxed_render(self: Box<Self>) -> Option<Box<dyn RenderModifier>> {
        if self.stage == Stage::Render { Some(self) } else { None }
    }

    fn attributes(&self) -> Cow<'_, [Attribute]> {
        const BOTH: &[Attribute] =
            &[Attribute::POSITION, Attribute::VELOCITY, Attribute::AGE, Attribute::LIFETIME, Attribute::SIZE, Attribute::HDR_COLOR, Attribute::F32X4_0, Attribute::F32_0];
        Cow::Borrowed(match self.kind {
            Kind::Drops => &BOTH[..7],
            Kind::Mist => BOTH,
        })
    }

    fn boxed_clone(&self) -> BoxedModifier {
        Box::new(*self)
    }

    fn apply(&self, _: &mut Module, to: &mut ShaderWriter) -> Result<(), ExprError> {
        to.main_code += match (self.kind, self.stage) {
            (Kind::Drops, Stage::Init) => include_str!("shaders/drops_init.wgsl"),
            (Kind::Drops, Stage::Update) => include_str!("shaders/drops_update.wgsl"),
            (Kind::Mist, Stage::Init) => include_str!("shaders/mist_init.wgsl"),
            (Kind::Mist, Stage::Update) => include_str!("shaders/mist_update.wgsl"),
            (_, Stage::Render) => return Err(ExprError::TypeError("a render stage in a compute pass".into())),
        };
        Ok(())
    }
}

impl RenderModifier for Code {
    fn apply_render(&self, _: &mut Module, to: &mut RenderContext) -> Result<(), ExprError> {
        to.set_needs_uv();
        // `material_texture_0` is the volume ([`asset`]'s one texture slot).
        to.render_extra += sf_render_order_bevy::froxel_fog_lookup_text();
        to.render_extra += "\n";
        match self.kind {
            Kind::Drops => {
                to.vertex_code += &include_str!("shaders/drops_vertex.wgsl").replace("SHUTTER_S", SHUTTER_S);
                to.fragment_code += include_str!("shaders/drops_fragment.wgsl");
            }
            Kind::Mist => {
                to.set_needs_particle_fragment();
                to.render_extra += include_str!("shaders/mist_extra.wgsl");
                to.vertex_code += include_str!("shaders/mist_vertex.wgsl");
                to.fragment_code += include_str!("shaders/mist_fragment.wgsl");
            }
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

/// What one instance is like, in its own frame: origin at the middle of the foot, +Y up, +Z downstream.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Look {
    /// The fall: width, drop, run, seconds.
    pub shape: Vec4,
    /// Radiance before exposure; 0-1 of what is seen.
    pub light: Vec3,
    pub seen: f32,
    /// The air: its velocity m/s, how fast a particle takes it up, 1/s.
    pub wind: Vec3,
    pub drag: f32,
    /// A card's size m, its life s, its opacity, how high it stands m (mist).
    pub size: f32,
    pub life: f32,
    pub alpha: f32,
    pub rise: f32,
    /// [`sf_render_order_bevy::TranslucentFog::params`].
    pub fog: Vec4,
}

impl Look {
    fn slots(&self) -> [(&'static str, Vec4); 5] {
        [
            ("shape", self.shape),
            ("light", self.light.extend(self.seen)),
            ("wind", self.wind.extend(self.drag)),
            ("look", Vec4::new(self.size, self.life, self.alpha, self.rise)),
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

/// The effect of `kind`: cards blended over the scene, simulated in the instance's frame and only while it is seen.
pub(crate) fn asset(kind: Kind) -> EffectAsset {
    let mut module = Module::default();
    for (name, v) in Look::default().slots() {
        module.add_property(name, v.into());
    }
    module.add_texture_slot("fog volume", SlotDimension::D3);
    let code = |stage| Code { kind, stage };
    EffectAsset::new(CAPACITY[kind as usize], SpawnerSettings::rate(0.0.into()), module)
        .with_name(match kind {
            Kind::Drops => "fall droplets",
            Kind::Mist => "fall mist",
        })
        .with_simulation_space(SimulationSpace::Local)
        .with_simulation_condition(SimulationCondition::WhenVisible)
        .with_alpha_mode(AlphaMode::Blend)
        .init(code(Stage::Init))
        .update(code(Stage::Update))
        .render(code(Stage::Render))
}
