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
use bevy_math::{Mat4, Quat, Vec2, Vec3, Vec4};
use bevy_reflect::Reflect;
use sf_render_order_bevy::{EyeMedium, NO_FOG};
use sf_fx::{Blend, CoronetSettings, EmitterDef, Facing, Light, MAX_CAPACITY, MAX_COLOR_KEYS, MAX_KEYS, On, Shape, Spawn};

/// The amounts of particles an instance can hold, smallest first.
const CLASSES: [u32; 3] = [64, 512, MAX_CAPACITY]; // tunables: const (capacity: an instance's slab of GPU memory)

/// How many emitters share an instance at most. Each has its place in the instance's properties.
pub(crate) const SEATS: usize = 16; // tunables: const (format: the shader's seats; their masks go through an f32, so at most 24)

/// The smallest amount that holds `particles`.
fn class(particles: u32) -> u32 {
    CLASSES.into_iter().find(|c| *c >= particles).unwrap_or(MAX_CAPACITY)
}

/// What of an emitter picks its asset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(clippy::struct_excessive_bools)] // each picks a piece of the shader
pub(crate) struct Variant {
    pub blend: Blend,
    pub facing: Facing,
    pub textured: bool,
    /// Fades before what is solid: it reads the scene's depth ([`sf_render_order_bevy::SceneDepth`]).
    pub soft: bool,
    /// Says `erode`, `core` or `cover`: one shader draws all three, so files that mix them need no more of them. Always premultiplied,
    /// `blend` is then only the `cover` it stands for.
    pub rich: bool,
    /// Its picture is a sheet of frames ([`sf_fx::Flipbook`]), always `rich`; `Some(true)`: with a page of light from the sides.
    pub book: Option<bool>,
    /// One flame looked through step by step ([`sf_fx::Volume`]), always `rich` and `soft`: its noise is in the card's place.
    pub volume: bool,
    /// One drop's splash, standing where it was born ([`sf_fx::Coronet`]), always `rich`.
    pub coronet: bool,
    /// Its particles are spread so wide that each takes the light of the lamps near it for itself ([`Lamps`]).
    pub lamps: bool,
    /// Born where falling things land: it reads their map ([`sf_render_order_bevy::Landing`]).
    pub lands: bool,
    /// Turns any way, swings or lies down: it carries how it is turned ([`Loose`]).
    pub loose: bool,
    /// Under water: the water hides it, not the air ([`Numbers::water`]).
    pub water: bool,
    pub capacity: u32,
    /// Many emitters share an instance ([`Seats`]).
    pub shared: bool,
}

impl Variant {
    pub(crate) fn of(def: &EmitterDef) -> Self {
        let volume = def.volume.is_some() && def.spawn == Spawn::Stays;
        let coronet = def.coronet.is_some();
        let lands = def.shape.lands();
        let rich = volume || coronet || def.erode.is_some() || def.core.is_some() || def.cover.is_some() || def.flipbook.is_some();
        let blend = if rich { Blend::Blend } else { def.blend };
        Self { blend, facing: def.facing, textured: def.texture.is_some(), soft: volume || def.soft_m > 0.0, rich, book: def.flipbook.map(|f| f.lit && def.light == Light::Lit), volume, coronet, lamps: lands && def.light == Light::Lit && def.core.is_none() && def.flipbook.is_none(), lands, loose: def.facing == Facing::Tumble || def.sway.is_some() || def.lies_s.1 > 0.0, water: def.in_water, capacity: class(def.capacity), shared: false }
    }

    /// For emitters like `def` that share it, `particles` in all.
    pub(crate) fn shared(def: &EmitterDef, particles: u32) -> Self {
        Self { capacity: class(particles), shared: true, ..Self::of(def) }
    }

    /// Every one there can be that is not shared, needs no map of where things land and says no word of the richer cards ([`Self::more`]).
    #[cfg(test)]
    pub(crate) fn all() -> impl Iterator<Item = Self> {
        [Blend::Blend, Blend::Add].into_iter().flat_map(|blend| {
            [Facing::Camera, Facing::Velocity].into_iter().flat_map(move |facing| {
                [(false, false), (true, false), (false, true), (true, true)]
                    .into_iter()
                    .flat_map(move |(textured, soft)| CLASSES.into_iter().map(move |capacity| Self { blend, facing, textured, soft, rich: false, book: None, volume: false, coronet: false, lamps: false, lands: false, loose: false, water: false, capacity, shared: false }))
            })
        })
    }

    /// The shaders on top of [`Self::all`], each in the smallest size.
    #[cfg(test)]
    pub(crate) fn more() -> impl Iterator<Item = Self> {
        let blends = || Self::all().filter(|v| v.blend == Blend::Blend && v.capacity == CLASSES[0]);
        let upright = move |rich| blends().filter(|v| v.facing == Facing::Camera).map(move |v| Self { facing: Facing::Upright, rich, ..v });
        blends().map(|v| Self { rich: true, ..v }).chain(upright(false)).chain(upright(true)).chain(blends().filter(|v| v.facing == Facing::Camera).flat_map(|v| [v, Self { rich: true, ..v }]).map(|v| Self { facing: Facing::Tumble, loose: true, ..v }))
    }

    /// Its sheet says how it is lit from each side.
    pub(crate) fn lit_book(self) -> bool {
        self.book == Some(true)
    }

    fn upright(self) -> bool {
        self.facing == Facing::Upright
    }

    /// Cards simulated from their anchor. Alone on screen or not: one that waits unseen still empties. A shared one that is hidden
    /// stands still.
    pub(crate) fn asset(self) -> EffectAsset {
        let mut module = Module::default();
        for (name, v) in (Numbers { rich: self.rich.then(Rich::default), key: self.lit_book().then_some([Vec3::ZERO; 2]), lean: self.upright().then_some(Vec3::ZERO), loose: self.loose.then(Loose::default), water: self.water.then(Default::default), lamps: self.lamps.then(Lamps::default), ..Numbers::default() }).slots() {
            module.add_property(name, v.into());
        }
        if self.lands {
            for (name, v) in Lands::default().slots() {
                module.add_property(name, v.into());
            }
        }
        if self.shared {
            for (name, v) in Seats::default().slots() {
                module.add_property(name, v.into());
            }
        }
        module.add_texture_slot("fog volume", SlotDimension::D3);
        if self.volume {
            module.add_texture_slot("noise", SlotDimension::D3);
        } else if self.textured {
            module.add_texture_slot("card", SlotDimension::D2);
        }
        if self.soft {
            module.add_texture_slot("scene depth", SlotDimension::D2);
        }
        let landing = self.lands.then(|| {
            module.add_texture_slot("landing", SlotDimension::D2);
            1 + usize::from(self.textured) + usize::from(self.soft)
        });
        let look = Look { add: self.blend == Blend::Add, facing: self.facing, textured: self.textured, soft: self.soft, rich: self.rich, book: self.book, volume: self.volume, coronet: self.coronet, loose: self.loose };
        let motion = Motion { init: false, water: self.water.then_some(self.blend == Blend::Add), loose: self.loose, shared: self.shared, rich: self.rich, upright: self.upright(), book: self.book, volume: self.volume, coronet: self.coronet, lamps: self.lamps, landing };
        let alpha = match (self.rich, look.add) {
            (true, _) => AlphaMode::Premultiply,
            (_, true) => AlphaMode::Add,
            _ => AlphaMode::Blend,
        };
        EffectAsset::new(self.capacity, SpawnerSettings::rate(0.0.into()).with_starts_active(false), module)
            .with_name(format!("fx {:?} {:?}{}{}{}{}{}{}{}{}{}{} {}", self.blend, self.facing, if self.textured { " textured" } else { "" }, if self.volume { " volume" } else if self.coronet { " coronet" } else { "" }, if self.soft { " soft" } else { "" }, if self.rich { " rich" } else { "" }, match self.book { Some(true) => " lit book", Some(false) => " book", None => "" }, if self.lands { " lands" } else { "" }, if self.lamps { " lamps" } else { "" }, if self.loose { " loose" } else { "" }, if self.water { " in water" } else { "" }, if self.shared { " shared" } else { "" }, self.capacity))
            .with_simulation_space(SimulationSpace::Local)
            .with_simulation_condition(if self.shared { SimulationCondition::WhenVisible } else { SimulationCondition::Always })
            .with_alpha_mode(alpha)
            .init(Motion { init: true, water: None, ..motion })
            .update(motion)
            .render(look)
    }

    /// The images of its texture slots, in their order.
    pub(crate) fn images(self, fog: &Handle<Image>, card: Option<&Handle<Image>>, depth: &Handle<Image>, landing: &Handle<Image>) -> Vec<Handle<Image>> {
        std::iter::once(fog).chain(card).chain(self.soft.then_some(depth)).chain(self.lands.then_some(landing)).cloned().collect()
    }
}

const ATTRIBUTES: &[Attribute] = &[
    Attribute::POSITION,
    Attribute::VELOCITY,
    Attribute::AGE,
    Attribute::LIFETIME,
    Attribute::SIZE,
    Attribute::HDR_COLOR,
    // The fog's params; the emitter's place and the stretch (upright: its height in widths); nits and brightness on screen.
    Attribute::F32X4_0,
    Attribute::F32X4_1,
    Attribute::F32X2_0,
    // Where its emitter was and how far its card is turned; its emitter's seat, and how soft its edge is.
    Attribute::F32X4_2,
    Attribute::F32X2_1,
];

/// What a rich card carries on top: [`Rich::erode`]; the core's colour; cover, its noise's seed, whether there is a core.
const RICH: &[Attribute] = &[Attribute::F32X4_3, Attribute::F32X3_0, Attribute::F32X3_1];

/// What an upright one does: how far its tip leans, metres. A coronet: the way it stands.
const UPRIGHT: &[Attribute] = &[Attribute::F32X3_2];

/// What a card lit from the sides carries: the way to its light; the light's share of all that reaches it, a channel each.
const KEY: &[Attribute] = &[Attribute::F32X3_3, Attribute::F32_0, Attribute::F32_1, Attribute::F32_2];

/// What one that turns any way, swings or lies down does: the way of its level axis and how far it is tipped about it, radians; its own
/// chance and how far through its life it lay down (below 0: not yet); which way its card faces.
const LOOSE: &[Attribute] = &[Attribute::F32X2_2, Attribute::F32X2_3, Attribute::AXIS_Z];

/// What every one carries, and what those of `more` do that count.
fn attributes(more: [(bool, &'static [Attribute]); 4]) -> Cow<'static, [Attribute]> {
    if more.iter().all(|(counts, _)| !counts) {
        return Cow::Borrowed(ATTRIBUTES);
    }
    let more = more.into_iter().filter(|(counts, _)| *counts).flat_map(|(_, of)| of);
    ATTRIBUTES.iter().chain(more).copied().collect()
}

/// How particles are born, and how they move.
#[derive(Clone, Copy, Debug, Reflect)]
#[allow(clippy::struct_excessive_bools)] // each picks a piece of the shader
struct Motion {
    init: bool,
    /// In water; whether it only adds its light: the water's own is in the scene already.
    water: Option<bool>,
    loose: bool,
    shared: bool,
    rich: bool,
    upright: bool,
    book: Option<bool>,
    volume: bool,
    coronet: bool,
    lamps: bool,
    /// The texture slot of the map of where things land, for what is born there.
    landing: Option<usize>,
}

impl Modifier for Motion {
    fn context(&self) -> ModifierContext {
        if self.init { ModifierContext::Init } else { ModifierContext::Update }
    }

    fn attributes(&self) -> Cow<'_, [Attribute]> {
        attributes([(self.rich, RICH), (self.upright || self.coronet, UPRIGHT), (self.book == Some(true), KEY), (self.loose, LOOSE)])
    }

    fn boxed_clone(&self) -> BoxedModifier {
        Box::new(*self)
    }

    fn apply(&self, _: &mut Module, to: &mut ShaderWriter) -> Result<(), ExprError> {
        to.extra_code += include_str!("shaders/lib.wgsl");
        if self.shared {
            to.extra_code += &seat_text();
        }
        let seat = match (self.init, self.shared) {
            (true, false) => include_str!("shaders/seat_one_init.wgsl"),
            (false, false) => include_str!("shaders/seat_one_update.wgsl"),
            (true, true) => include_str!("shaders/seat_shared_init.wgsl"),
            (false, true) => include_str!("shaders/seat_shared_update.wgsl"),
        };
        let main = if self.init { include_str!("shaders/init.wgsl") } else { include_str!("shaders/update.wgsl") };
        let landing = match self.landing {
            Some(slot) if self.init => {
                let picture = format!("material_texture_{slot}");
                to.extra_code += &sf_render_order_bevy::landing_depth_text(&picture);
                to.extra_code += include_str!("shaders/landing_lib.wgsl");
                include_str!("shaders/landing_init.wgsl").replace("LANDING_PICTURE", &picture)
            }
            _ => String::new(),
        };
        let words = match (self.rich, self.init) {
            (false, _) => "",
            (true, true) => include_str!("shaders/rich_init.wgsl"),
            (true, false) => include_str!("shaders/rich_update.wgsl"),
        };
        let stands = match (self.upright, self.init) {
            (false, _) => "",
            (true, true) => include_str!("shaders/upright_init.wgsl"),
            (true, false) => include_str!("shaders/upright_update.wgsl"),
        };
        // A sheet's numbers, a flame's and a coronet's, stand where the noise's would; they do not grow with the card.
        let words = if self.book.is_some() || self.volume || self.coronet { words.replace("vec4(s.erode.xy * sized, s.erode.zw)", "s.erode") } else { words.to_owned() };
        let key = match (self.book, self.init) {
            (Some(true), true) => include_str!("shaders/key_init.wgsl"),
            (Some(true), false) => include_str!("shaders/key_update.wgsl"),
            _ => match (self.volume, self.init) {
                (false, _) => "",
                (true, true) => include_str!("shaders/volume_init.wgsl"),
                (true, false) => include_str!("shaders/volume_update.wgsl"),
            },
        };
        // On the ground it stands along that surface.
        let left = if self.landing.is_some() { "normal" } else { "fx_turn(turn, way)" };
        let rises = if self.coronet && self.init { include_str!("shaders/coronet_init.wgsl").replace("LEFT", left) } else { String::new() };
        let lamps = if self.lamps && !self.init {
            to.extra_code += sf_render_order_bevy::lamp_light_text();
            let lines = (0..LAMPS).map(|i| format!("        reaches += lamp_on(s.lamp_at_{i}, s.lamp_{i}.rgb, particle.position, to_eye);\n")).collect::<Vec<_>>().concat();
            include_str!("shaders/lamps_update.wgsl").replace("LAMP_LINES", &lines)
        } else {
            String::new()
        };
        to.main_code += &main.replace("WORDS\n", &[words.as_str(), stands, key, rises.as_str(), if self.loose && self.init { include_str!("shaders/loose_init.wgsl") } else { "" }].concat())
            .replace("WATER\n", &self.water.map_or_else(String::new, |adds| include_str!("shaders/water_update.wgsl").replace("HAZE", if adds { "" } else { " + s.water_light.rgb * (1.0 - clear)" })))
            .replace("LAMPS\n", &lamps)
            .replace("LOOSE\n", if self.loose { include_str!("shaders/loose_update.wgsl") } else { "" })
            // On the ground its size and colour stay what they were.
            .replace("THROUGH", if self.loose { "select(clamp(particle.age / particle.lifetime, 0.0, 1.0), particle.f32x2_3.y, lies)" } else { "clamp(particle.age / particle.lifetime, 0.0, 1.0)" }).replace("SEAT\n", &seat.replace("SEATS", &SEATS.to_string())).replace("LANDING\n", &landing);
        Ok(())
    }
}

/// The seats' properties by number: hanabi has no arrays among them.
fn seat_text() -> String {
    ["at", "turn"].map(|what| {
        let cases = (0..SEATS).map(|i| format!("        case {i}u: {{ return properties[properties_array_index].{what}_{i}; }}\n")).collect::<Vec<_>>().concat();
        format!("fn fx_seat_{what}(seat: u32) -> vec4<f32> {{\n    switch (seat) {{\n{cases}        default: {{ return vec4(0.0); }}\n    }}\n}}\n")
    })
    .concat()
}

/// How they are drawn.
#[derive(Clone, Copy, Debug, Reflect)]
#[allow(clippy::struct_excessive_bools)] // each picks a piece of the shader
struct Look {
    add: bool,
    #[reflect(ignore)]
    facing: Facing,
    textured: bool,
    soft: bool,
    rich: bool,
    book: Option<bool>,
    volume: bool,
    coronet: bool,
    loose: bool,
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
        attributes([(self.rich, RICH), (self.facing == Facing::Upright || self.coronet, UPRIGHT), (self.book == Some(true), KEY), (self.loose, LOOSE)])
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
        let streak = self.facing == Facing::Velocity;
        let facing = match (self.facing, self.rich) {
            _ if self.volume => include_str!("shaders/facing_volume.wgsl"),
            _ if self.coronet => include_str!("shaders/facing_coronet.wgsl"),
            (Facing::Camera, _) => include_str!("shaders/facing_camera.wgsl"),
            (Facing::Upright, _) => include_str!("shaders/facing_upright.wgsl"),
            (Facing::Tumble, _) => include_str!("shaders/facing_tumble.wgsl"),
            (Facing::Velocity, true) => include_str!("shaders/facing_velocity.wgsl"),
            (Facing::Velocity, false) => concat!(include_str!("shaders/facing_velocity.wgsl"), include_str!("shaders/streak_fog.wgsl")),
        };
        to.vertex_code += &include_str!("shaders/vertex.wgsl").replace("FACING", facing);
        if self.volume {
            to.render_extra += include_str!("shaders/volume_lib.wgsl");
            to.fragment_code += &include_str!("shaders/fragment_volume.wgsl").replace("DEPTH_SLOT", "2");
        } else if self.coronet {
            to.render_extra += include_str!("shaders/coronet_lib.wgsl");
            to.fragment_code += include_str!("shaders/fragment_coronet.wgsl");
        } else if let Some(lit) = self.book {
            to.render_extra += include_str!("shaders/book_lib.wgsl");
            let lights = if !lit {
                ""
            } else if self.facing == Facing::Camera {
                concat!(include_str!("shaders/book_turned.wgsl"), include_str!("shaders/book_lit.wgsl"))
            } else {
                concat!("    let aside = vec2(1.0, 0.0);\n", include_str!("shaders/book_lit.wgsl"))
            };
            to.fragment_code += &include_str!("shaders/fragment_book.wgsl").replace("LIGHTS\n", lights).replace("PAGES", if lit { "2.0" } else { "1.0" });
        } else if self.rich {
            to.render_extra += include_str!("shaders/rich_lib.wgsl");
            let picture = if self.textured { "textureSample(material_texture_1, material_sampler_1, uv)" } else { "vec4(1.0, 1.0, 1.0, max(1.0 - dot(uv * 2.0 - 1.0, uv * 2.0 - 1.0), 0.0))" };
            to.fragment_code += &include_str!("shaders/fragment_rich.wgsl").replace("PICTURE", picture).replace("TALL", if matches!(self.facing, Facing::Upright | Facing::Tumble) { "particle.f32x4_1.w" } else { "1.0" });
        } else {
            to.fragment_code += if self.textured { include_str!("shaders/fragment_texture.wgsl") } else { include_str!("shaders/fragment_round.wgsl") };
        }
        if !streak || self.soft || self.rich {
            to.set_needs_particle_fragment();
        }
        if self.soft && !self.volume {
            to.fragment_code += &include_str!("shaders/fragment_soft.wgsl").replace("DEPTH_SLOT", if self.textured { "2" } else { "1" });
        }
        if self.rich {
            to.fragment_code += include_str!("shaders/fragment_rich_fog.wgsl");
        } else if !streak {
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

/// Radians.
const DEGREE: f32 = std::f32::consts::PI / 180.0; // tunables: const (maths)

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
    /// Nits, brightness on screen, stretch in seconds (upright, tumbling: height in widths), share of gravity.
    pub shown: Vec4,
    /// The keys: their times, their values.
    pub size: [Vec4; 2],
    pub color_t: [Vec4; 2],
    pub color: [Vec4; MAX_COLOR_KEYS],
    /// An aimed one: tilt from, to; turned from, to, radians.
    pub aim: Vec4,
    /// The emitter's own steady pull, m/s², in its axes; 1: its particles go with it.
    pub pull: Vec4,
    /// Seconds a card grows, and shrinks; metres over which it fades before what is solid; 1: it has a core.
    pub card: Vec4,
    /// How far a card is turned at birth from, to, radians; how fast it turns on, radians a second; where its instance is, as a number
    /// from 0 to 1 ([`Self::among`]).
    pub angle: Vec4,
    /// [`sf_render_order_bevy::TranslucentFog::params`].
    pub fog: Vec4,
    /// Of an upright card: how far its tip leans, metres ([`Self::in_wind`]).
    pub lean: Option<Vec3>,
    /// Of a [`Variant::loose`] one.
    pub loose: Option<Loose>,
    /// Of a [`Variant::rich`] card.
    pub rich: Option<Rich>,
    /// Of a card lit from the sides: the way to its light, and that light's share of all ([`Key`]).
    pub key: Option<[Vec3; 2]>,
    /// Of one in water: what the water takes a metre, a channel each, and its surface's height over the anchor; the light it scatters to
    /// the eye, and how fast daylight goes with depth, times what it takes; the eye, from the anchor. [`Self::seen_through`] says them.
    pub water: Option<[Vec4; 3]>,
    /// Of one whose particles take the lamps' light each for itself ([`Variant::lamps`]); its colours are then without any light.
    pub lamps: Option<Lamps>,
}

/// The most lamps an instance's particles look at.
pub(crate) const LAMPS: usize = 8; // tunables: const (format: the shader's lamps; each is two of an instance's properties)

/// The light of a wide emitter: what all of it gets, and the lamps round it. Places from its anchor.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Lamps {
    /// The sun's, the moon's and the sky's, before exposure.
    pub far: Vec3,
    pub eye: Vec3,
    /// Where each is, and its range.
    pub at: [Vec4; LAMPS],
    /// Colour times candela; none: zero.
    pub candela: [Vec3; LAMPS],
}

impl Lamps {
    fn slots(self) -> impl Iterator<Item = (&'static str, Vec4)> {
        // hanabi has no arrays among its properties.
        const AT: [&str; LAMPS] = ["lamp_at_0", "lamp_at_1", "lamp_at_2", "lamp_at_3", "lamp_at_4", "lamp_at_5", "lamp_at_6", "lamp_at_7"];
        const LIGHT: [&str; LAMPS] = ["lamp_0", "lamp_1", "lamp_2", "lamp_3", "lamp_4", "lamp_5", "lamp_6", "lamp_7"];
        [("lamp_far", self.far.extend(0.0)), ("lamp_eye", self.eye.extend(0.0))].into_iter().chain(AT.into_iter().zip(self.at)).chain(LIGHT.into_iter().zip(self.candela.map(|c| c.extend(0.0))))
    }
}

/// Of all the light that reaches a place, what comes from one side.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Key {
    /// Unit, toward it; zero: from nowhere in particular.
    pub way: Vec3,
    /// A channel each, 0 to 1.
    pub share: Vec3,
}

/// `sway` and `lies_s` as properties, and the ground.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Loose {
    /// Metres to each side, seconds there and back, how far it tips at the ends, radians.
    pub sway: Vec3,
    /// How long it lies, seconds from, to; (0, 0): there is no ground.
    pub rest: Vec2,
    /// The ground: up from it, how far along that from the anchor it is.
    pub ground: Vec4,
}

impl Loose {
    fn of(def: &EmitterDef, size: f32) -> Self {
        let sway = def.sway.map_or(Vec3::Y, |s| Vec3::new(s.aside_m * size, s.every_s, s.tilt_deg.to_radians()));
        Self { sway, ..Self::default() }
    }

    fn slots(&self) -> [(&'static str, Vec4); 3] {
        [("sway", self.sway.extend(0.0)), ("rest", self.rest.extend(0.0).extend(0.0)), ("ground", self.ground)]
    }
}

/// `erode`, `core` and `cover` as properties.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Rich {
    /// Blobs in metres (0: none), their speed, bend, feather.
    pub erode: Vec4,
    /// The core's colour, and the cover.
    pub core: Vec4,
}

impl Rich {
    #[allow(clippy::cast_precision_loss)] // frames, jets
    fn of(def: &EmitterDef, size: f32) -> Self {
        let book = |f: sf_fx::Flipbook| Vec4::new(f.columns as f32, f.rows as f32, f.per_s, f.motion);
        if let Some(v) = def.volume.filter(|_| def.spawn == Spawn::Stays) {
            return Self { erode: Vec4::new(v.steps, v.rise_per_s, v.calm, v.fat), core: Vec3::from_array(def.core.unwrap_or_default()).extend(v.thick) };
        }
        if let Some(c) = def.coronet {
            return Self { erode: Vec4::new(c.tall, c.flare, c.teeth as f32, c.film), core: Vec4::ZERO };
        }
        let erode = def.flipbook.map_or_else(|| def.erode.map_or(Vec4::ZERO, |e| Vec4::new(e.cell_m * size, e.rise_m_s * size, e.bend, e.feather)), book);
        let cover = def.cover.unwrap_or(if def.blend == Blend::Add { 0.0 } else { 1.0 });
        Self { erode, core: Vec3::from_array(def.core.unwrap_or_default()).extend(cover) }
    }

    fn slots(&self) -> [(&'static str, Vec4); 2] {
        [("erode", self.erode), ("core", self.core)]
    }
}

/// `keys` with its last one repeated to fill the slots.
fn padded<T: Copy + Default, const N: usize>(keys: &[T]) -> [T; N] {
    let last = keys.last().copied().unwrap_or_default();
    std::array::from_fn(|i| keys.get(i).copied().unwrap_or(last))
}

impl Numbers {
    /// No water: the surface is under everything, so nothing in it is drawn.
    const DRY: [Vec4; 3] = [Vec4::new(0.0, 0.0, 0.0, -1e9), Vec4::ZERO, Vec4::ZERO]; // tunables: const (format: the shader's word for none)

    /// What is in water, seen by an eye at `eye` (from the anchor) in this one; the air's fog, `fog`, is for what is not.
    pub(crate) fn seen_through(mut self, medium: Option<&EyeMedium>, eye: Vec3, fog: Vec4) -> Self {
        self.fog = if self.water.is_some() { NO_FOG } else { fog };
        self.water = self.water.map(|_| {
            medium.map_or(Self::DRY, |m| [m.sigma_t.extend(eye.y + m.depth_m), m.light.extend(m.kd_scale), eye.extend(0.0)])
        });
        self
    }

    /// What stays while it runs: `def` asked for in direction `dir`, with `tint` and `size` (ones for what does not inherit them).
    /// The sun and the sky come in through [`Self::lit`].
    pub(crate) fn of(def: &EmitterDef, dir: Vec3, tint: Vec3, size: f32) -> Self {
        let shape = match def.shape {
            Shape::Point => Vec4::ZERO,
            Shape::Sphere { radius } => (Vec3::splat(radius) * size).extend(0.0),
            Shape::Disc { radius } => Vec4::new(radius * size, 0.0, 0.0, 1.0),
            Shape::Cone { radius, angle_deg } => Vec4::new(radius * size, angle_deg.to_radians(), 0.0, 2.0),
            Shape::Landing { half_m, on, angle_deg } => {
                let on = match on {
                    On::Ground => 5.0,
                    On::Water => 6.0,
                    On::Edge => 7.0,
                    On::UnderEdge => 8.0,
                };
                Vec4::new(half_m * size, angle_deg.to_radians(), 0.0, on)
            }
            Shape::Box { half } => (Vec3::from_array(half) * size).extend(3.0),
            Shape::Aimed { half, .. } => (Vec3::from_array(half) * size).extend(4.0),
        };
        let aim = match def.shape {
            Shape::Aimed { tilt_deg, turn_deg, .. } => Vec4::new(tilt_deg.0, tilt_deg.1, turn_deg.0, turn_deg.1) * DEGREE,
            _ => Vec4::ZERO,
        };
        let (nits, on_screen) = match def.light {
            Light::Lit => (1.0, 0.0),
            Light::Glow { nits, on_screen } => (nits, on_screen),
        };
        let upright = def.facing == Facing::Upright;
        let sizes: [_; MAX_KEYS] = padded(&def.size_m);
        let colors: [_; MAX_COLOR_KEYS] = padded(&def.color);
        let times = |from: usize| Vec4::from_array(std::array::from_fn(|i| colors[from + i].0));
        Self {
            turn: Quat::from_rotation_arc(Vec3::Y, dir.normalize_or(Vec3::Y)),
            shape,
            born: Vec4::new(def.speed.0 * size, def.speed.1 * size, def.life_s.0, def.life_s.1),
            air: Vec4::new(0.0, 0.0, 0.0, def.drag),
            shown: Vec4::new(nits, on_screen, if matches!(def.facing, Facing::Upright | Facing::Tumble) { def.tall } else { def.stretch_s }, def.gravity),
            size: [Vec4::from_array(sizes.map(|k| k.0)), Vec4::from_array(sizes.map(|k| k.1)) * size],
            color_t: [times(0), times(4)],
            color: colors.map(|(_, c)| Vec4::from_array(c) * tint.extend(1.0)),
            aim,
            pull: (Vec3::from_array(def.pull) * size).extend(f32::from(u8::from(def.clings))),
            card: Vec4::new(def.grow_s, def.fade_s, def.soft_m * size, f32::from(u8::from(def.core.is_some()))),
            angle: Vec4::new(def.start_deg.0, def.start_deg.1, def.spin_deg_s, 0.0) * DEGREE,
            lean: upright.then_some(Vec3::ZERO),
            loose: Variant::of(def).loose.then(|| Loose::of(def, size)),
            rich: Variant::of(def).rich.then(|| Rich::of(def, size)).map(|r| Rich { core: r.core * tint.extend(1.0), ..r }),
            key: Variant::of(def).lit_book().then_some([Vec3::ZERO; 2]),
            water: def.in_water.then_some(Self::DRY),
            lamps: Variant::of(def).lamps.then(Lamps::default),
            ..Self::default()
        }
    }

    /// Its place in the world as a number from 0 to 1: flames at the same spot of two instances are not alike.
    pub(crate) fn among(mut self, own: f32) -> Self {
        self.angle.w = own;
        self
    }

    /// Born in this half size instead of the one its file says, where that is a ball or a box.
    pub(crate) fn spread(mut self, def: &EmitterDef, half: Option<Vec3>) -> Self {
        if let (Some(half), Shape::Sphere { .. } | Shape::Box { .. }) = (half, def.shape) {
            self.shape = half.extend(self.shape.w);
        }
        self
    }

    /// Over the ground through `at` (from the anchor), `up` from it: what of `def` lies down does so there.
    pub(crate) fn over(mut self, def: &EmitterDef, ground: Option<(Vec3, Vec3)>) -> Self {
        if let (Some(loose), Some((at, up))) = (&mut self.loose, ground) {
            (loose.rest, loose.ground) = (def.lies_s.into(), up.extend(up.dot(at)));
        }
        self
    }

    /// In air that moves at `wind`, m/s: what of `def` goes with it, and how far it leans.
    pub(crate) fn in_wind(mut self, def: &EmitterDef, wind: Vec3) -> Self {
        self.air = (wind * def.wind).extend(def.drag);
        self.lean = self.lean.map(|_| wind.with_y(0.0) * def.lean);
        self
    }

    /// Under this light (radiance before exposure).
    pub(crate) fn lit(mut self, light: Vec3) -> Self {
        self.color = self.color.map(|c| c * light.extend(1.0));
        self.rich = self.rich.map(|r| Rich { core: r.core * light.extend(1.0), ..r });
        self
    }

    /// By this far light and these lamps, a particle at a time; nothing for what is lit as one ([`Self::lit`]).
    pub(crate) fn among_lamps(mut self, lamps: Lamps) -> Self {
        self.lamps = self.lamps.map(|_| lamps);
        self
    }

    /// As the player's settings want the splashes of single drops.
    pub(crate) fn splashing(mut self, def: &EmitterDef, settings: CoronetSettings) -> Self {
        if def.coronet.is_some() {
            self.size[1] *= settings.size.max(0.0);
            self.color = self.color.map(|c| c.truncate().extend((c.w * settings.opacity).clamp(0.0, 1.0)));
        }
        self
    }

    /// So much of it from one side; nothing for a card that is not lit from its sides.
    pub(crate) fn keyed(mut self, key: Key) -> Self {
        self.key = self.key.map(|_| [key.way, key.share]);
        self
    }

    fn slots(&self) -> impl Iterator<Item = (&'static str, Vec4)> + use<> {
        let [color_0, color_1, color_2, color_3, color_4, color_5, color_6, color_7] = self.color;
        [
            ("last", self.last.extend(0.0)),
            ("place", self.place.extend(0.0)),
            ("turn", Vec4::from(self.turn)),
            ("shape", self.shape),
            ("aim", self.aim),
            ("born", self.born),
            ("air", self.air),
            ("pull", self.pull),
            ("shown", self.shown),
            ("card", self.card),
            ("angle", self.angle),
            ("size_t", self.size[0]),
            ("size_v", self.size[1]),
            ("color_t0", self.color_t[0]),
            ("color_t1", self.color_t[1]),
            ("color_0", color_0),
            ("color_1", color_1),
            ("color_2", color_2),
            ("color_3", color_3),
            ("color_4", color_4),
            ("color_5", color_5),
            ("color_6", color_6),
            ("color_7", color_7),
            ("fog", self.fog),
        ]
        .into_iter()
        .chain(self.lean.map(|v| ("lean", v.extend(0.0))))
        .chain(self.loose.map(|l| l.slots()).into_iter().flatten())
        .chain(self.rich.map(|r| r.slots()).into_iter().flatten())
        .chain(self.key.map(|[way, share]| [("key_way", way.extend(0.0)), ("key", share.extend(0.0))]).into_iter().flatten())
        .chain(self.water.map(|[takes, light, eye]| [("water", takes), ("water_light", light), ("water_eye", eye)]).into_iter().flatten())
        .chain(self.lamps.map(Lamps::slots).into_iter().flatten())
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

/// Where falling things land, as an instance's properties say it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Lands {
    /// The map's clip space from the instance's anchor.
    pub clip_from_anchor: Mat4,
    /// The water's height over the anchor.
    pub floor: Option<f32>,
}

impl Lands {
    /// Below everything: no water.
    const NO_FLOOR: f32 = -1e9; // tunables: const (format: the shader's word for none)

    fn slots(&self) -> [(&'static str, Vec4); 4] {
        let m = self.clip_from_anchor;
        [("land_x", m.row(0)), ("land_y", m.row(1)), ("land_z", m.row(2)), ("land", Vec4::new(self.floor.unwrap_or(Self::NO_FLOOR), 0.0, 0.0, 0.0))]
    }

    /// `numbers` and these as the properties of a new instance.
    pub(crate) fn properties(&self, numbers: &Numbers) -> EffectProperties {
        EffectProperties::default().with_properties(numbers.slots().chain(self.slots()).map(|(name, v)| (name.to_owned(), v.into())))
    }

    pub(crate) fn write(&self, mut to: bevy_ecs::change_detection::Mut<EffectProperties>) {
        for (name, v) in self.slots() {
            to = EffectProperties::set_if_changed(to, name, v.into());
        }
    }
}

/// The emitters that share an instance, as its properties say them; places from its anchor.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Seats {
    /// Place and size; +Y onto its direction.
    pub at: [Vec4; SEATS],
    pub turn: [Vec4; SEATS],
    /// A bit a seat: gives birth; is new; its particles may live. How many of this frame's births are for the new ones.
    pub live: u32,
    pub fresh: u32,
    pub kept: u32,
    pub warm: u32,
}

impl Seats {
    #[allow(clippy::cast_precision_loss)] // 16 bits, thousands
    fn slots(&self) -> impl Iterator<Item = (String, Vec4)> {
        let bits = Vec4::from_array([self.live, self.fresh, self.kept, self.warm].map(|v| v as f32));
        let numbered = |what: &'static str, of: [Vec4; SEATS]| of.into_iter().enumerate().map(move |(i, v)| (format!("{what}_{i}"), v));
        std::iter::once(("seats".to_owned(), bits)).chain(numbered("at", self.at)).chain(numbered("turn", self.turn))
    }

    /// `numbers` and these as the properties of a new instance.
    pub(crate) fn properties(&self, numbers: &Numbers) -> EffectProperties {
        let all = numbers.slots().map(|(name, v)| (name.to_owned(), v)).chain(self.slots());
        EffectProperties::default().with_properties(all.map(|(name, v)| (name, v.into())))
    }

    pub(crate) fn write(&self, mut to: bevy_ecs::change_detection::Mut<EffectProperties>) {
        for (name, v) in self.slots() {
            to = EffectProperties::set_if_changed(to, &name, v.into());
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
