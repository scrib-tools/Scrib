//! What the code says to the graphs (`bevyrrowind/base/animation/graphs/*.animgraph.ron`): their files, the parameters
//! it sets, the slots it plays clips in and the states it looks at. What a graph does with them (clips, conditions,
//! blends) is in the files, and nothing here may say it again.

use sf_anim_graph::asset::{GraphAsset, NodeSpec, parse_graph};

/// Which graph a body gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Template {
    /// NPC skeletons (`base_anim`, `base_anim_female`, `base_animkna`).
    Humanoid,
    /// `base_anim.1st`: the humanoid graph without idle fidgets.
    FirstPerson,
    /// Every creature skeleton; mover modes are parameters.
    Creature,
}

impl Template {
    pub const ALL: [Self; 3] = [Self::Humanoid, Self::FirstPerson, Self::Creature];

    /// The asset's VFS path (as `mw_actors::ActorConfig` names it).
    pub fn path(self) -> &'static str {
        match self {
            Self::Humanoid => "animation/graphs/mw_humanoid.animgraph.ron",
            Self::FirstPerson => "animation/graphs/mw_first_person.animgraph.ron",
            Self::Creature => "animation/graphs/mw_creature.animgraph.ron",
        }
    }

    /// The template whose asset is at VFS path `path` ([`Self::path`]).
    pub fn from_path(path: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.path() == path)
    }

    /// The template's name in the animation-sources manifest (`Slot::graph`).
    pub fn sources_name(self) -> &'static str {
        match self {
            Self::Humanoid => "humanoid",
            Self::FirstPerson => "first_person",
            Self::Creature => "creature",
        }
    }
}

/// Parameter names (the blackboard gameplay writes).
pub mod params {
    /// Vec2: movement direction in the character frame (`x` right, `y`
    /// forward), unit length while moving. Picks the directional clips.
    pub const MOVE: &str = "move";
    pub const MOVING: &str = "moving";
    pub const RUNNING: &str = "running";
    pub const SNEAKING: &str = "sneaking";
    /// In water (swim states). Swim-only creatures keep it set.
    pub const SWIMMING: &str = "swimming";
    /// False while airborne (jump state). Fliers keep it set.
    pub const ON_GROUND: &str = "on_ground";
    /// Airborne from a launch (a jump): the take-off plays. False, a plain
    /// fall (walked off a ledge) holds the airborne pose. Read on leaving the
    /// ground: set it with the launch, clear it on touchdown.
    pub const JUMPING: &str = "jumping";
    /// Turn rate in place, rad/s, positive to the left.
    pub const TURN: &str = "turn";
    /// Humanoids with turn clips ([`super::gaits::TURNS`]), Float: the turn in place to play (its place in the list + 1),
    /// 0 none. The host that sets it draws the turn ([`sf_controller_bevy`](../../sf_controller_bevy) `TurnClipNames`).
    pub const TURN_CLIP: &str = "turn_clip";
    /// [`super::Stance`] as a number ([`super::sent`]).
    pub const STANCE: &str = "stance";
    /// Trigger: play idle variant `idle_variant` (2–9) once.
    pub const FIDGET: &str = "fidget";
    pub const IDLE_VARIANT: &str = "idle_variant";
    /// Trigger: play `Hit<hit_variant>` (1–5).
    pub const HIT: &str = "hit";
    pub const HIT_VARIANT: &str = "hit_variant";
    /// Trigger: fall and get up.
    pub const KNOCKDOWN: &str = "knockdown";
    /// Unconscious: loops `Knockout` until cleared, then gets up.
    pub const KNOCKED_OUT: &str = "knocked_out";
    /// Humanoids: the get-up `knockout` leaves to when `knocked_out` clears:
    /// 0 `Knockout@tail`, `i + 1` the state of [`super::GET_UPS`]`[i]` (when
    /// its clip resolved). Set by Delirium's fallen hand-back.
    pub const GET_UP: &str = "get_up";
    pub const DEAD: &str = "dead";
    pub const DEATH_VARIANT: &str = "death_variant";
    /// Humanoids, 0..1: a lit light is carried in the left hand (and shown).
    /// Weights the torch arm layer (the `Torch` group on the left arm).
    pub const TORCH: &str = "torch";
    /// Humanoids with the strafe slots: the body faces something other than its
    /// travel (locked on), so walk and run play the 8-way strafe loops.
    pub const STRAFING: &str = "strafing";
    /// Humanoids, Float: metres gone since the body stood, for the first step of the walk's own clip (foot-steps.md).
    pub const WAY_GONE: &str = "way_gone";
    /// Humanoids, Float: minus the metres left to the stop, for the last step; far below zero while the body does not brake.
    pub const WAY_LEFT: &str = "way_left";
    /// Humanoids, 0..1: left / right hand IK onto the [`super::ik::HAND_L`] /
    /// [`super::ik::HAND_R`] targets (a mantle's grip on the lip, action.md B2b). 0 leaves the
    /// arm animated.
    pub const HAND_IK_L: &str = "hand_ik_l";
    pub const HAND_IK_R: &str = "hand_ik_r";
    /// Humanoids, 0..1: left / right leg IK onto the [`super::ik::FOOT_L`] / [`super::ik::FOOT_R`] targets (a rider's stirrups).
    pub const FOOT_IK_L: &str = "foot_ik_l";
    pub const FOOT_IK_R: &str = "foot_ik_r";
    /// Humanoids, 0..1: the trunk gives for the left / right hand's target (full-body IK onto the same
    /// [`super::ik::HAND_L`] / [`super::ik::HAND_R`] targets before the arm's two-bone IK): a host raises it
    /// when the target is past the arm's reach (an object use's grip, interaction-object-use.md "Reach and
    /// place"). 0 skips the solve.
    pub const HAND_BODY_L: &str = "hand_body_l";
    pub const HAND_BODY_R: &str = "hand_body_r";
    /// Humanoids, 0..1 (default 1): the gates of the locomotion ops `SpeedMatch`,
    /// `StrideWarp` and `Lean`, the owner's A/B ladder on the player's walk (WALK-0,
    /// `mw_game_core::player::LocoAb`); 0 zeroes the op's output. Foot placement has
    /// its own gate ([`ON_GROUND`]) and switch (the foot probes).
    pub const SPEED_MATCH: &str = "speed_match";
    pub const STRIDE_WARP: &str = "stride_warp";
    pub const LEAN: &str = "lean";
    /// Humanoids, Float: horizontal speed, m/s (the
    /// mover's, unscaled by the race). Picks the walk / jog / sprint lanes.
    pub const SPEED: &str = "speed";
    /// Humanoids, Float 0..1 per melee section and accent ([`super::accent_param`]): the weight of
    /// the section's one-frame accent pose over the attack (`AN34b`, combat-clips.md "Per-phase rate
    /// and accents"). Default 0: the clip as cooked.
    pub const ACCENT_PREFIX: &str = "accent.";
}

/// The two attack accents (`AN34b`): `antic` = the section's `Max Attack` pose over its `Start` pose,
/// `over` = its `Hit` pose over its `Max Attack` pose (`mw_graphs::attack_part`).
pub const ACCENTS: [&str; 2] = ["antic", "over"];

/// The weapon groups and sections that carry accents.
pub fn accent_sections() -> impl Iterator<Item = (&'static str, &'static str)> {
    ["HandToHand", "WeaponOneHand", "WeaponTwoHand", "WeaponTwoWide"].into_iter().flat_map(|g| ["chop", "slash", "thrust"].map(|s| (g, s)))
}

/// The graph parameter weighting accent `accent` of `group`'s `section`: `accent.<group>.<section>.<accent>`,
/// lowercase (`accent.weapononehand.slash.antic`).
pub fn accent_param(group: &str, section: &str, accent: &str) -> String {
    format!("{}{}.{}.{}", params::ACCENT_PREFIX, group.to_ascii_lowercase(), section.to_ascii_lowercase(), accent)
}

/// The turns in place.
pub mod gaits {
    /// The turns in place (locomotion.md "Turns, starts, stops and pivots"): the graph state and the manifest slot it
    /// plays once, asked for by [`params::TURN_CLIP`](super::params::TURN_CLIP) = place + 1. They start and end on the
    /// standing idle, so only the unarmed stance asks for them.
    pub const TURNS: [(&str, &str); 4] = [
        ("turn_left_90", "loco.turn.left.90"),
        ("turn_right_90", "loco.turn.right.90"),
        ("turn_left_180", "loco.turn.left.180"),
        ("turn_right_180", "loco.turn.right.180"),
    ];

    /// The [`params::TURN_CLIP`](super::params::TURN_CLIP) value of turn `i` of [`TURNS`].
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn turn_value(i: usize) -> f32 {
        (i + 1) as f32
    }
}

/// The free-movement direction blends' input for `direction` (unit, character frame):
/// `forward_only` (the A/B ladder's "forward lane only", WALK-0) feeds straight ahead
/// while moving, so the walk and run blends play only their forward clip, with no
/// side or back lane bleeding in while the body turns; a zero direction stays zero.
#[must_use]
pub fn lane_direction(direction: glam::Vec2, forward_only: bool) -> glam::Vec2 {
    if forward_only && direction.length_squared() > 1e-6 { glam::Vec2::Y } else { direction }
}

/// IK target slots (character space).
pub mod ik {
    /// Humanoids: the left / right hand's target, weighted by [`super::params::HAND_IK_L`] /
    /// [`super::params::HAND_IK_R`].
    pub const HAND_L: &str = "hand_l";
    pub const HAND_R: &str = "hand_r";
    /// Humanoids: the feet's targets off the ground, weighted by [`super::params::FOOT_IK_L`] / [`super::params::FOOT_IK_R`].
    pub const FOOT_L: &str = "foot_l";
    pub const FOOT_R: &str = "foot_r";
}

/// Slot names.
pub mod slots {
    /// Upper body (humanoids): attacks, casts, equip, block.
    pub const UPPER: &str = "upper";
    /// Full body: scripted groups, creature attacks.
    pub const FULL: &str = "full";
}

/// The `locomotion` machine's movement and reaction state names.
pub mod states {
    pub const IDLE: &str = "idle";
    pub const WALK: &str = "walk";
    pub const RUN: &str = "run";
    /// Locked on (humanoids with the strafe sets): the 8-way walk and jog loops.
    pub const STRAFE_WALK: &str = "strafe_walk";
    pub const STRAFE_RUN: &str = "strafe_run";
    pub const SNEAK: &str = "sneak";
    pub const SNEAK_IDLE: &str = "sneak_idle";
    pub const TURN_LEFT: &str = "turn_left";
    pub const TURN_RIGHT: &str = "turn_right";
    /// Airborne: `Jump@head` (take-off), holding its last pose until
    /// touchdown; the whole `Jump` where the group has no loop point.
    pub const JUMP: &str = "jump";
    /// Airborne without a launch: `Jump@head`'s last pose (its loop point)
    /// held, no take-off (Lyra's `FallLoop`, UE `IsFalling`). Dropped where the
    /// group has no loop point; a fall then enters JUMP as a jump does.
    pub const FALL: &str = "fall";
    /// Touchdown: `Jump@tail` once (knees absorb), then locomotion. Dropped
    /// with its transitions where the group has no loop point.
    pub const LAND: &str = "land";
    pub const SWIM_IDLE: &str = "swim_idle";
    pub const SWIM_WALK: &str = "swim_walk";
    pub const SWIM_RUN: &str = "swim_run";
    pub const SWIM_TURN_LEFT: &str = "swim_turn_left";
    pub const SWIM_TURN_RIGHT: &str = "swim_turn_right";
    pub const KNOCKDOWN: &str = "knockdown";
    pub const SWIM_KNOCKDOWN: &str = "swim_knockdown";
    pub const KNOCKOUT: &str = "knockout";
    pub const KNOCKOUT_END: &str = "knockout_end";
    pub const SWIM_KNOCKOUT: &str = "swim_knockout";
    pub const SWIM_DEATH: &str = "swim_death";
}

/// The machine node of the base layer.
pub const LOCOMOTION: &str = "locomotion";

/// A weapon stance: which Morrowind movement set plays, and the idle laid
/// over the upper body when the stance has no set of its own. The adapter
/// maps weapon types: bow and thrown → [`OneHand`](Self::OneHand) (the
/// original engine's long-blade fallback), two-handed melee →
/// [`TwoClose`](Self::TwoClose) or [`TwoWide`](Self::TwoWide).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stance {
    None,
    HandToHand,
    OneHand,
    TwoClose,
    TwoWide,
    /// `1h` movement on the lower body, `IdleCrossbow` on the upper.
    Crossbow,
    /// Base movement on the lower body, `IdleSpell` on the upper.
    Spell,
}

impl Stance {
    pub const ALL: [Self; 7] = [Self::None, Self::HandToHand, Self::OneHand, Self::TwoClose, Self::TwoWide, Self::Crossbow, Self::Spell];

    /// The stance of an actor whose weapon (`None`: none wielded, as
    /// `mw_actors::held::Loadout::weapon_type` gives it) is drawn or
    /// sheathed; a readied spell is [`Spell`](Self::Spell) whatever the
    /// weapon. Sheathed → [`None`](Self::None); drawn without a weapon →
    /// hand-to-hand; short blade, one-handed long blade, blunt and axe, bow
    /// and thrown → [`OneHand`](Self::OneHand) (vanilla has no bow or thrown
    /// movement sets: the original falls back to the long-blade set);
    /// two-handed long blade, blunt and axe → [`TwoClose`](Self::TwoClose);
    /// staff and spear → [`TwoWide`](Self::TwoWide); crossbow →
    /// [`Crossbow`](Self::Crossbow). Ammunition is never wielded
    /// (hand-to-hand).
    pub fn of_weapon(readiness: sf_character::Readiness, weapon: Option<tes3::esp::WeaponType>) -> Self {
        use tes3::esp::WeaponType as W;
        if readiness == sf_character::Readiness::Sheathed {
            return Self::None;
        }
        match weapon {
            None | Some(W::Arrow | W::Bolt) => Self::HandToHand,
            Some(W::ShortBladeOneHand | W::LongBladeOneHand | W::BluntOneHand | W::AxeOneHand | W::MarksmanBow | W::MarksmanThrown) => Self::OneHand,
            Some(W::LongBladeTwoClose | W::BluntTwoClose | W::AxeTwoHand) => Self::TwoClose,
            Some(W::BluntTwoWide | W::SpearTwoWide) => Self::TwoWide,
            Some(W::MarksmanCrossbow) => Self::Crossbow,
        }
    }

    /// The `stance` parameter value.
    #[allow(clippy::cast_precision_loss)]
    pub fn value(self) -> f32 {
        Self::ALL.iter().position(|s| *s == self).expect("listed") as f32
    }

    /// State name in the stance machines.
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::HandToHand => "hh",
            Self::OneHand => "1h",
            Self::TwoClose => "2c",
            Self::TwoWide => "2w",
            Self::Crossbow => "crossbow",
            Self::Spell => "spell",
        }
    }
}

/// The names the code sends for a graph's parameters, in the order of the numbers it sends ([`Stance::value`]): the bake
/// numbers a graph's names by it, whatever order its file lists them in.
#[must_use]
pub fn sent() -> Vec<(String, Vec<String>)> {
    vec![(params::STANCE.to_owned(), Stance::ALL.map(|s| s.name().to_owned()).to_vec())]
}

/// The get-ups by how a fallen body lies: `(state, clip slot)`, the
/// [`params::GET_UP`] value is the index + 1 (sources.ron `getup.*`).
pub const GET_UPS: [(&str, &str); 4] = [
    ("get_up_supine", "getup.supine"),
    ("get_up_prone", "getup.prone"),
    ("get_up_side_left", "getup.side_left"),
    ("get_up_side_right", "getup.side_right"),
];

/// The shipped graph of template `t` as a bake sees it: its file, with the clips of the shipped clip list.
///
/// # Panics
/// The shipped file doesn't parse (a test covers it).
#[must_use]
pub fn asset(t: Template) -> GraphAsset {
    let mut a = parse_graph(&crate::builtin(t)).unwrap_or_else(|e| panic!("{}: {e}", t.path()));
    crate::sources::SourcesManifest::builtin().data_clips(t.sources_name()).apply(&mut a);
    a
}

/// The clips of the humanoid's free walk and the speed each is at, m/s, from its graph.
///
/// # Panics
/// The graph has no such node.
#[must_use]
pub fn gait_lanes() -> Vec<(String, f32)> {
    let a = asset(Template::Humanoid);
    let Some(NodeSpec::BlendSpace1D { samples, .. }) = a.nodes.get("walk.none.gait") else { panic!("no gait blend") };
    samples.iter().map(|s| (s.clip.clone(), s.at)).collect()
}
