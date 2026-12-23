//! The core's tunables (interaction.md "Tunables"): plain fields here, bound from the `interact.*`
//! registry entries by `sf_interaction_bevy` (IN31).

use serde::{Deserialize, Serialize};

/// Claim, queue and focus tunables, plus the fixed tick rate leases and dwells are counted in.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct InteractParams {
    /// Ambient use priority (range 0-255).
    pub priority_ambient: u8,
    /// Schedule use priority (range 0-255).
    pub priority_schedule: u8,
    /// Quest use priority (range 0-255).
    pub priority_quest: u8,
    /// Player use priority (range 0-255).
    pub priority_player: u8,
    /// A Reserved claim's lease without progress, s (range 1-60).
    pub lease_s: f32,
    /// Owner move beyond which claims are invalidated, m (range 0.05-2).
    pub move_tolerance_m: f32,
    /// Owner turn beyond which claims are invalidated, degrees (range 1-90).
    pub move_tolerance_deg: f32,
    /// Queue capacity of kinds that queue by default (door, workstation), count (range 0-16).
    pub queue_capacity: u8,
    /// A queue ticket's lease without renewal, s (range 5-300).
    pub ticket_lease_s: f32,
    /// Hand claims a user may hold while Occupied, count (range 0-4).
    pub hand_max: u8,
    /// Hold of interact after which the focus lists every verb, s (range 0.1-2.0; a menu row).
    pub focus_hold_s: f32,
    /// Hold of a verb that must be committed (taking an owned item) before it runs, s (range 0.1-2.0; a menu row).
    pub focus_commit_hold_s: f32,
    /// A def that can list more uses than this is linted, count (range 2-32).
    pub focus_list_warn_rows: u8,
    /// Mouse travel that moves the open list's cursor one row, px (range 5-400; a menu row).
    pub focus_point_px_per_row: f32,
    /// Rows per second the open list's cursor moves at a stick's full tilt (range 0.5-20; a menu row).
    pub focus_point_stick_rows_per_s: f32,
    /// Score lead, as a fraction of the focused target's score, a challenger needs to take focus,
    /// ratio (range 0-1).
    pub focus_switch_margin: f32,
    /// How long a challenger must keep that lead before focus switches, s (range 0-1).
    pub focus_switch_s: f32,
    /// A door's swing from closed to open (and back), s (range 0.2-3).
    pub door_swing_s: f32,
    /// Delay before a close-behind door closes once its opener has left the doorway, s (range 0-10).
    pub door_close_behind_s: f32,
    /// A put-down spot within this of a resting prop is taken (slot frames and floor points), m (range 0.1-1.5).
    pub place_clearance_m: f32,
    /// Spacing of the floor fallback's golden-angle spiral (point k at this × √k), m (range 0.1-2).
    pub place_spread_m: f32,
    /// Spiral points the floor fallback tries before the anchor itself, count (range 1-64).
    pub place_floor_tries: u8,
    /// Beyond this from a client's camera a break spawns no debris bodies, m (range 5-100).
    pub debris_lod_m: f32,
    /// Breaks applied per tick; the rest wait for the next tick, count (range 1-32).
    pub debris_breaks_per_tick: u8,
    /// Debris pieces alive in a client's active space; past it the oldest start fading, count (range 0-256).
    pub debris_awake_max: u16,
    /// A debris piece starts fading this long after spawning if it has not slept, s (range 1-60).
    pub debris_fade_s: f32,
    /// A fading debris piece scales to zero over this, then despawns, s (range 0.1-3).
    pub debris_shrink_s: f32,
    /// Launch speed of a debris piece away from the hit, m/s (range 0-10).
    pub debris_speed_mps: f32,
    /// Seeded jitter of a piece's launch direction and speed, ratio (range 0-1).
    pub debris_spread: f32,
    /// Rule causes evaluated per tick; the rest wait, oldest first, count (range 8-1024).
    pub rules_evals_per_tick: u16,
    /// Surface wetness from which a target counts as wet (`sf_surface` scale), ratio (range 0-1).
    pub rules_wet_threshold: f32,
    /// How long `Wet` lasts once a target is dry again, s (range 5-900).
    pub rules_wet_ttl_s: f32,
    /// Reach of a burning body's heat, m (range 0.5-10).
    pub fire_spread_radius_m: f32,
    /// Heat a target gains per second next to one source, before falloff and wind, ratio/s (range 0.05-5).
    pub fire_heat_per_s: f32,
    /// Heat a target loses per second with no source in reach, ratio/s (range 0-5).
    pub fire_cool_per_s: f32,
    /// Seeded per-target, per-second spread of the heat gain, ratio (range 0-1).
    pub fire_jitter: f32,
    /// How much wind speeds heat downwind and slows it upwind, ratio (range 0-1).
    pub fire_wind_bias: f32,
    /// Wind speed at which the wind bias is full, m/s (range 1-30).
    pub fire_wind_ref_mps: f32,
    /// Surface wetness at which rain puts a burning body out, ratio (range 0-1).
    pub fire_rain_douse: f32,
    /// Side of the square fire budget regions on the ground plane, m (range 16-256).
    pub fire_region_m: f32,
    /// Burning bodies per region; more ignitions queue, oldest first, count (range 2-128).
    pub fire_burning_max: u16,
    /// Heat checks (source -> target distance tests) per tick, round-robin, count (range 4-512).
    pub fire_spread_checks_per_tick: u16,
    /// Raw damage a burning destructible takes per second (the host's `(fire, material)` factor
    /// scales it), 1/s (range 0-100, `IN39c`).
    pub fire_damage_per_s: f32,
    /// Fire lights per region, earliest-started first; the rest are flames without a light, count
    /// (range 0-16, `IN39c`).
    pub fire_lights_max: u16,
    /// Reach of a burning object's gameplay light (the AI's light exposure), m (range 1-20, `IN39c`).
    pub fire_light_radius_m: f32,
    /// Normal speed change below which a contact deals no impact damage, m/s (range 0.5-10).
    pub impact_speed_min_mps: f32,
    /// Impact impulse dead zone: up to it a contact deals nothing, N·s (range 0-50).
    pub impact_impulse_min_ns: f32,
    /// Impact damage per N·s of impulse past the dead zone, ratio (range 0-10).
    pub impact_damage_per_ns: f32,
    /// Whether a thrown or falling body costs the character it hits health (`IN36`).
    pub impact_hurts_people: bool,
    /// Speed along the hit below which a body does not hurt a character, m/s (range 1-15, `IN36`).
    pub impact_body_speed_min_mps: f32,
    /// Momentum up to which a body does not hurt a character, N·s (range 0-50, `IN36`).
    pub impact_body_impulse_min_ns: f32,
    /// Damage to a character per N·s past that, ratio (range 0-10, `IN36`).
    pub impact_body_damage_per_ns: f32,
    /// Most one hit of a body costs a character (range 0-200, `IN36`).
    pub impact_body_damage_max: f32,
    /// Impact speed under which a contact makes no noise, m/s (range 0-5).
    pub noise_min_speed_mps: f32,
    /// Impact speed at which a material is heard at its `impact_reach_m`, m/s (range 1-20).
    pub noise_ref_speed_mps: f32,
    /// Most an impact's speed multiplies its material's reach, ratio (range 1-4).
    pub noise_speed_mul_max: f32,
    /// One object's noise window: inside it only a louder noise is heard, s (range 0-2).
    pub noise_merge_s: f32,
    /// Noises heard per tick, loudest kept, count (range 1-128).
    pub noise_per_tick_max: u16,
    /// A dropped prop's landing reveals a dropper within this distance, m (range 0-5).
    pub noise_reveal_m: f32,
    /// Reach of a door opening or closing, before the material's ratio, m (range 0-40).
    pub noise_door_reach_m: f32,
    /// Reach of a blow on a lock or door, before the material's ratio, m (range 0-60).
    pub noise_bash_reach_m: f32,
    /// Reach of a lock pick attempt, before the material's ratio, m (range 0-20).
    pub noise_lockpick_reach_m: f32,
    /// The impact reach of the reference material that the door, bash and lock pick reaches are
    /// set for: a material's ratio is its `impact_reach_m` over this, m (range 1-60, `IN18b`).
    pub noise_material_ref_m: f32,
    /// A bash's swing from the press to contact, s (range 0.1-1.5, `IN37b`).
    pub bash_windup_s: f32,
    /// After a landed blow, a user's next bash press is dropped for this long, s (range 0.3-3).
    pub bash_recover_s: f32,
    /// A pending blow lands only when the user's feet are within this of the target point, m (range 0.5-4).
    pub bash_reach_m: f32,
    /// How far below the way of a swing an object before the fighter is still met, m; 0 = only on the way itself (range 0-3, `C14`).
    pub blow_low_m: f32,
    /// A use's grip IK and finger pose blend in over this after `attach` / contact, s (range 0-1, OU2).
    pub use_grip_blend_s: f32,
    /// Most a `keep` rule turns the holding hand, deg (range 0-120, OU2).
    pub use_keep_max_wrist_deg: f32,
    /// A dropped prop leaves with the hand's velocity times this, ratio (range 0-2, OU2).
    pub use_drop_velocity_mul: f32,
    /// A seat lead's body moves onto its use's stand spot at this speed, m/s (range 0.3-4, `IN9b2`).
    pub use_align_mps: f32,
    /// ... and turns to its facing at this rate, deg/s (range 30-720, `IN9b2`).
    pub use_align_turn_dps: f32,
    /// A pose slot whose enter or exit clip is missing moves between its stand pose and its frame over
    /// this, blending the loop pose in or out, s (range 0.1-3, the procedural enter of "Using a slot").
    pub pose_blend_s: f32,
    /// A held prop moves from where it was into the holder's hand over this, s (range 0-1, IN35; the player's
    /// carry is the spring in both views since 2026-12-03, so NPC holds only).
    pub carry_present_blend_s: f32,
    /// A started use waits this long for its holder's first bone sample before it ends with `NoBone`, s
    /// (range 0-2, OU5: the host samples the drawn skeleton from the frame after the start).
    pub use_bones_wait_s: f32,
    /// A use's hand reaches its grip (and a put-down its destination) over this before the grasp (or `release`), and
    /// the carrying hand's IK eases out over it after the grasp, s (range 0.05-1.5, "Reach and place").
    pub use_reach_s: f32,
    /// Half-life of a hand letting go of what it put down or held on to, s (range 0.02-1).
    pub use_let_go_halflife_s: f32,
    /// A use's clip blends in and out over this, s (range 0.05-1).
    pub use_clip_blend_s: f32,
    /// A use's hand target past this share of the arm's length bends the trunk (full-body IK) on top of the arm,
    /// fully at the arm's length, ratio (range 0.5-1, "Reach and place").
    pub use_body_reach_share: f32,
    /// A use's stand pose puts its grip (or destination) this share of the arm's length from the shoulder, the
    /// elbow bent, ratio (range 0.5-0.95, "Stand pose").
    pub use_stand_share: f32,
    /// How far the trunk may carry a hand past the stand share before a use refuses as out of reach, m at body
    /// scale 1 (scaled with the body; range 0-0.8, "Stand pose").
    pub use_trunk_reach_m: f32,
    /// The farthest a body aligns onto a use's stand pose before the use; farther refuses (its mover walks), m
    /// (range 0.1-3, "Stand pose").
    pub use_stand_max_m: f32,
    /// How far behind the spot its clip asks for a body may stand when something is in the way, m (range 0-0.5,
    /// "Stand pose").
    pub use_stand_back_m: f32,
    /// A body within this of its stand pose (and `use_stand_turn_deg` of its yaw) starts the use, m (range
    /// 0.005-0.3, "Stand pose").
    pub use_stand_within_m: f32,
    /// ... and within this of its yaw, degrees (range 1-45, "Stand pose").
    pub use_stand_turn_deg: f32,
    /// The pace of the few steps round a moved piece (a pulled-out chair), m/s (range 0.3-4, `IN9b2`).
    pub use_round_mps: f32,
    /// How far from the end of that walk the body starts to turn to its end facing, m (range 0-2, `IN9b2`).
    pub use_turn_in_m: f32,
    /// How fast a body walking along with the piece it pulls or pushes makes up what it lags, 1/s (range 0-20, `IN9b2`).
    pub use_follow_gain: f32,
    /// An activity's ask with no progress for this long ends the activity, s (range 1-600, interaction-activities.md
    /// "Ending"); one whose actor is still at what it did before does not start after as long.
    pub activity_step_timeout_s: f32,
    /// How far from the actor an activity's slot may be, m (range 1-100; an activity's directive names no place).
    pub activity_find_m: f32,
    /// An activity whose roles nobody fills looks again for this long before it gives up, s (range 0-120).
    pub activity_find_wait_s: f32,
    /// ... once every this many seconds (range 0.1-10).
    pub activity_find_every_s: f32,
    /// An activity whose body is not in its base (the seat, the spot) after this long on the way ends, s (range 1-1800).
    pub activity_way_max_s: f32,
    /// Two activities' spots are at least this far apart, m (range 0-5).
    pub activity_apart_m: f32,
    /// A thing this near its home is home, m (`interaction-activities.md` "Home poses").
    pub home_near_m: f32,
    /// Links one use may pass on through before the chain is cut, count (range 1-32).
    pub link_max_steps: u8,
    /// Used objects move as their `motions` say.
    pub motion_enabled: bool,
    /// A motion whose record gives no time takes this long each way, s (range 0-5).
    pub motion_move_s: f32,
    /// A ladder is climbed at this speed, m/s (range 0.3-4).
    pub ladder_speed_mps: f32,
    /// Going down is this many times as fast (range 0.5-4).
    pub ladder_down_mul: f32,
    /// From where the climber stands onto the ladder, s (range 0-2).
    pub ladder_enter_s: f32,
    /// From a ladder's end to its standing spot, s (range 0-2).
    pub ladder_exit_s: f32,
    /// A use this near an end, along the ladder, gets off there, m (range 0-3).
    pub ladder_end_m: f32,
    /// Fixed simulation rate leases count in, ticks per second.
    pub tick_hz: f32,
}

impl Default for InteractParams {
    #[allow(clippy::too_many_lines)] // one line per value
    fn default() -> Self {
        Self {
            // tunables: const (bound from interact.claim.priority_ambient in sf_interaction_bevy; Guess, order from UE Smart Objects)
            priority_ambient: 10,
            // tunables: const (bound from interact.claim.priority_schedule in sf_interaction_bevy; Guess)
            priority_schedule: 20,
            // tunables: const (bound from interact.claim.priority_quest in sf_interaction_bevy; Guess, = player, roadmap decision 1)
            priority_quest: 30,
            // tunables: const (bound from interact.claim.priority_player in sf_interaction_bevy; Guess)
            priority_player: 30,
            // tunables: const (bound from interact.claim.lease_s in sf_interaction_bevy; Guess, spec 2026-11-11)
            lease_s: 10.0,
            // tunables: const (bound from interact.claim.move_tolerance_m in sf_interaction_bevy; Guess)
            move_tolerance_m: 0.25,
            // tunables: const (bound from interact.claim.move_tolerance_deg in sf_interaction_bevy; Guess)
            move_tolerance_deg: 20.0,
            // tunables: const (bound from interact.queue.capacity in sf_interaction_bevy; Guess)
            queue_capacity: 3,
            // tunables: const (bound from interact.queue.ticket_lease_s in sf_interaction_bevy; Guess)
            ticket_lease_s: 30.0,
            // tunables: const (bound from interact.claim.hand_max in sf_interaction_bevy; Guess, two hands)
            hand_max: 2,
            // tunables: const (bound from interact.focus.hold_s in sf_interaction_bevy; Guess, RDR2-style hold prompt)
            focus_hold_s: 0.35,
            // tunables: const (bound from interact.focus.commit_hold_s in sf_interaction_bevy (IN47a); Guess, Cyberpunk car exit 1 s)
            focus_commit_hold_s: 1.0,
            // tunables: const (bound from interact.focus.list_warn_rows in sf_interaction_bevy (IN47a); Guess, no published cap)
            focus_list_warn_rows: 6,
            // tunables: const (bound from interact.focus.point_px_per_row in sf_interaction_bevy (IN47h); Guess)
            focus_point_px_per_row: 40.0,
            // tunables: const (bound from interact.focus.point_stick_rows_per_s in sf_interaction_bevy (IN47h); Guess)
            focus_point_stick_rows_per_s: 4.0,
            // tunables: const (bound from interact.focus.switch_margin in sf_interaction_bevy; Guess, hysteresis against prompt flicker, gta6.md 2)
            focus_switch_margin: 0.2,
            // tunables: const (bound from interact.focus.switch_s in sf_interaction_bevy; Guess)
            focus_switch_s: 0.15,
            // tunables: const (bound from interact.door.swing_s in sf_interaction_bevy (IN33b2); Guess)
            door_swing_s: 0.8,
            // tunables: const (bound from interact.door.close_behind_s in sf_interaction_bevy (IN33b2); Guess)
            door_close_behind_s: 1.0,
            // tunables: const (bound from interact.place.clearance_m in sf_interaction_bevy (IN46b); Guess, a crate's half width)
            place_clearance_m: 0.35,
            // tunables: const (bound from interact.place.spread_m in sf_interaction_bevy (IN46b); Guess, reach √15 × 0.4 ≈ 1.5 m)
            place_spread_m: 0.4,
            // tunables: const (bound from interact.place.floor_tries in sf_interaction_bevy (IN46b); Guess)
            place_floor_tries: 16,
            // tunables: const (bound from interact.debris.lod_m in sf_interaction_bevy (IN1a); Guess, Chaos debris removal by distance)
            debris_lod_m: 25.0,
            // tunables: const (bound from interact.debris.breaks_per_tick in sf_interaction_bevy (IN1a); Guess)
            debris_breaks_per_tick: 6,
            // tunables: const (bound from interact.debris.awake_max in sf_interaction_bevy (IN1c); Guess, spec 2026-11-11)
            debris_awake_max: 48,
            // tunables: const (bound from interact.debris.fade_s in sf_interaction_bevy (IN1c); Guess, Chaos sleep removal)
            debris_fade_s: 8.0,
            // tunables: const (bound from interact.debris.shrink_s in sf_interaction_bevy (IN1c); Guess, Chaos scale on removal)
            debris_shrink_s: 0.5,
            // tunables: const (bound from interact.debris.speed_mps in sf_interaction_bevy (IN1c); Guess)
            debris_speed_mps: 2.5,
            // tunables: const (bound from interact.debris.spread in sf_interaction_bevy (IN1c); Guess)
            debris_spread: 0.35,
            // tunables: const (bound from interact.rules.evals_per_tick in sf_interaction_bevy (IN17b); Guess)
            rules_evals_per_tick: 64,
            // tunables: const (bound from interact.rules.wet_threshold in sf_interaction_bevy (IN17b); Guess, sf_surface wetness scale)
            rules_wet_threshold: 0.3,
            // tunables: const (bound from interact.rules.wet_ttl_s in sf_interaction_bevy (IN17b); Guess)
            rules_wet_ttl_s: 120.0,
            // tunables: const (bound from interact.fire.spread_radius_m in sf_interaction_bevy (IN17c1); Guess)
            fire_spread_radius_m: 2.5,
            // tunables: const (bound from interact.fire.heat_per_s in sf_interaction_bevy (IN17c1); Guess)
            fire_heat_per_s: 0.5,
            // tunables: const (bound from interact.fire.cool_per_s in sf_interaction_bevy (IN17c1); Guess)
            fire_cool_per_s: 0.2,
            // tunables: const (bound from interact.fire.jitter in sf_interaction_bevy (IN17c1); Guess)
            fire_jitter: 0.25,
            // tunables: const (bound from interact.fire.wind_bias in sf_interaction_bevy (IN17c1); Guess, Far Cry 2 wind-driven fire)
            fire_wind_bias: 0.6,
            // tunables: const (bound from interact.fire.wind_ref_mps in sf_interaction_bevy (IN17c1); Guess)
            fire_wind_ref_mps: 8.0,
            // tunables: const (bound from interact.fire.rain_douse in sf_interaction_bevy (IN17c1); Guess)
            fire_rain_douse: 0.6,
            // tunables: const (bound from interact.fire.region_m in sf_interaction_bevy (IN17c2); Guess)
            fire_region_m: 64.0,
            // tunables: const (bound from interact.fire.burning_max in sf_interaction_bevy (IN17c2); Guess, Far Cry 2 capped fires)
            fire_burning_max: 24,
            // tunables: const (bound from interact.fire.spread_checks_per_tick in sf_interaction_bevy (IN17c2); Guess)
            fire_spread_checks_per_tick: 48,
            // tunables: const (bound from interact.fire.damage_per_s in sf_interaction_bevy (IN39c); Guess)
            fire_damage_per_s: 5.0,
            // tunables: const (bound from interact.fire.lights_max in sf_interaction_bevy (IN39c); Guess, shadowless lights)
            fire_lights_max: 4,
            // tunables: const (bound from interact.fire.light_radius_m in sf_interaction_bevy (IN39c); Guess)
            fire_light_radius_m: 6.0,
            // tunables: const (bound from interact.impact.speed_min_mps in sf_interaction_bevy (IN4a); Guess, Source min impact speed)
            impact_speed_min_mps: 3.0,
            // tunables: const (bound from interact.impact.impulse_min_ns in sf_interaction_bevy (IN4a); Guess, Source minhealthdmg)
            impact_impulse_min_ns: 0.5,
            // tunables: const (bound from interact.impact.damage_per_ns in sf_interaction_bevy (IN4a); Guess, Source physdamagescale)
            impact_damage_per_ns: 0.5,
            // tunables: const (bound from interact.impact.hurts_people in sf_interaction_bevy (IN36); off until the owner looked)
            impact_hurts_people: false,
            // tunables: const (bound from interact.impact.body_speed_min_mps in sf_interaction_bevy (IN36); Guess)
            impact_body_speed_min_mps: 4.0,
            // tunables: const (bound from interact.impact.body_impulse_min_ns in sf_interaction_bevy (IN36); Guess)
            impact_body_impulse_min_ns: 2.0,
            // tunables: const (bound from interact.impact.body_damage_per_ns in sf_interaction_bevy (IN36); Guess)
            impact_body_damage_per_ns: 1.0,
            // tunables: const (bound from interact.impact.body_damage_max in sf_interaction_bevy (IN36); Guess)
            impact_body_damage_max: 20.0,
            // tunables: const (bound from interact.noise.min_speed_mps in sf_interaction_bevy (IN18a); Guess)
            noise_min_speed_mps: 1.0,
            // tunables: const (bound from interact.noise.ref_speed_mps in sf_interaction_bevy (IN18a); Guess)
            noise_ref_speed_mps: 5.0,
            // tunables: const (bound from interact.noise.speed_mul_max in sf_interaction_bevy (IN18a); Guess)
            noise_speed_mul_max: 2.0,
            // tunables: const (bound from interact.noise.merge_s in sf_interaction_bevy (IN18a); Guess, one rattle one noise)
            noise_merge_s: 0.25,
            // tunables: const (bound from interact.noise.per_tick_max in sf_interaction_bevy (IN18a); Guess)
            noise_per_tick_max: 16,
            // tunables: const (bound from interact.noise.reveal_m in sf_interaction_bevy (IN18a); Guess)
            noise_reveal_m: 1.5,
            // tunables: const (bound from interact.noise.door_reach_m in sf_interaction_bevy (IN18a); Guess)
            noise_door_reach_m: 8.0,
            // tunables: const (bound from interact.noise.bash_reach_m in sf_interaction_bevy (IN18a); Guess)
            noise_bash_reach_m: 20.0,
            // tunables: const (bound from interact.noise.lockpick_reach_m in sf_interaction_bevy (IN18a); Guess)
            noise_lockpick_reach_m: 3.0,
            // tunables: const (bound from interact.noise.material_ref_m in sf_interaction_bevy (IN18b); Guess, wood)
            noise_material_ref_m: 10.0,
            // tunables: const (bound from interact.bash.windup_s in sf_interaction_bevy (IN37b); Guess, a heavy swing to contact)
            bash_windup_s: 0.45,
            // tunables: const (bound from interact.bash.recover_s in sf_interaction_bevy (IN37b); Guess)
            bash_recover_s: 1.0,
            // tunables: const (bound from interact.bash.reach_m in sf_interaction_bevy (IN37b); Guess)
            bash_reach_m: 2.0,
            // tunables: const (bound from interact.blow.low_m in sf_interaction_bevy (C14); Guess: a hilt at the shoulder to the floor)
            blow_low_m: 1.6,
            // tunables: const (bound from interact.use.grip_blend_s in sf_interaction_bevy (OU2); Guess)
            use_grip_blend_s: 0.15,
            // tunables: const (bound from interact.use.keep_max_wrist_deg in sf_interaction_bevy (OU2); Guess)
            use_keep_max_wrist_deg: 60.0,
            // tunables: const (bound from interact.use.drop_velocity_mul in sf_interaction_bevy (OU2); Guess)
            use_drop_velocity_mul: 1.0,
            // tunables: const (bound from interact.use.align_mps in sf_interaction_bevy (IN9b2); Guess, a walk)
            use_align_mps: 1.2,
            // tunables: const (bound from interact.use.align_turn_dps in sf_interaction_bevy (IN9b2); Guess)
            use_align_turn_dps: 270.0,
            // tunables: const (bound from interact.pose.blend_s in sf_interaction_bevy; Guess, a sit-down's length)
            pose_blend_s: 0.8,
            // tunables: const (bound from interact.carry.present_blend_s in sf_interaction_bevy (IN35); Guess)
            carry_present_blend_s: 0.2,
            // tunables: const (bound from interact.use.bones_wait_s in sf_interaction_bevy (OU5); Guess, a few frames)
            use_bones_wait_s: 0.5,
            // tunables: const (bound from interact.use.reach_s in sf_interaction_bevy (reach and place); Guess, Final IK fadeInTime 0.3 s)
            use_reach_s: 0.8,
            // tunables: const (bound from interact.use.let_go_halflife_s in sf_interaction_bevy; Guess)
            use_let_go_halflife_s: 0.18,
            // tunables: const (bound from interact.use.clip_blend_s in sf_interaction_bevy; Guess)
            use_clip_blend_s: 0.35,
            // tunables: const (bound from interact.use.body_reach_share in sf_interaction_bevy (reach and place); Guess)
            use_body_reach_share: 0.85,
            // tunables: const (bound from interact.use.stand_share in sf_interaction_bevy (stand pose); Guess, elbow bent)
            use_stand_share: 0.8,
            // tunables: const (bound from interact.use.trunk_reach_m in sf_interaction_bevy (stand pose); measured 0.48 m, mw_graphs hand_reach)
            use_trunk_reach_m: 0.45,
            // tunables: const (bound from interact.use.stand_max_m in sf_interaction_bevy (stand pose); Guess)
            use_stand_max_m: 1.0,
            // tunables: const (bound from interact.use.stand_back_m in sf_interaction_bevy (stand pose); Guess)
            use_stand_back_m: 0.25,
            // tunables: const (bound from interact.use.stand_within_m in sf_interaction_bevy (stand pose); Guess)
            use_stand_within_m: 0.05,
            // tunables: const (bound from interact.use.stand_turn_deg in sf_interaction_bevy (stand pose); Guess)
            use_stand_turn_deg: 10.0,
            // tunables: const (bound from interact.use.round_mps in sf_interaction_bevy; Guess)
            use_round_mps: 1.2,
            // tunables: const (bound from interact.use.turn_in_m in sf_interaction_bevy; Guess, about a stride)
            use_turn_in_m: 0.6,
            // tunables: const (bound from interact.use.follow_gain in sf_interaction_bevy; Guess)
            use_follow_gain: 4.0,
            // tunables: const (bound from interact.activity.step_timeout_s in sf_interaction_bevy; Guess)
            activity_step_timeout_s: 30.0,
            // tunables: const (bound from interact.activity.find_m in sf_interaction_bevy; Guess)
            activity_find_m: 8.0,
            // tunables: const (bound from interact.activity.find_wait_s in sf_interaction_bevy; Guess)
            activity_find_wait_s: 10.0,
            // tunables: const (bound from interact.activity.find_every_s in sf_interaction_bevy; Guess)
            activity_find_every_s: 0.5,
            // tunables: const (bound from interact.activity.way_max_s in sf_interaction_bevy; Guess, about 180 m at a walk)
            activity_way_max_s: 120.0,
            // tunables: const (bound from interact.activity.apart_m in sf_interaction_bevy; Guess, two bodies side by side)
            activity_apart_m: 0.9,
            // tunables: const (bound from interact.home.near_m in sf_interaction_bevy; Guess)
            home_near_m: 0.05,
            // tunables: const (bound from interact.link.max_steps in sf_interaction_bevy (IN34); Guess)
            link_max_steps: 8,
            // tunables: const (bound from interact.motion.enabled in sf_interaction_bevy; on: only what a record says moves)
            motion_enabled: true,
            // tunables: const (bound from interact.motion.move_s in sf_interaction_bevy; Guess)
            motion_move_s: 0.35,
            // tunables: const (bound from interact.ladder.* in sf_interaction_bevy (IN43); Guess)
            ladder_speed_mps: 1.2,
            // tunables: const (as above)
            ladder_down_mul: 1.3,
            // tunables: const (as above)
            ladder_enter_s: 0.35,
            // tunables: const (as above)
            ladder_exit_s: 0.35,
            // tunables: const (as above)
            ladder_end_m: 0.6,
            // tunables: const (bound from the app's fixed timestep in sf_interaction_bevy; net.md 60 Hz tick)
            tick_hz: 60.0,
        }
    }
}

impl InteractParams {
    /// Seconds to whole ticks at `tick_hz`, rounded, at least one.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn ticks(&self, secs: f32) -> u64 {
        ((f64::from(secs.max(0.0)) * f64::from(self.tick_hz)).round() as u64).max(1)
    }

    #[must_use]
    pub fn lease_ticks(&self) -> u64 {
        self.ticks(self.lease_s)
    }

    #[must_use]
    pub fn ticket_lease_ticks(&self) -> u64 {
        self.ticks(self.ticket_lease_s)
    }

    #[must_use]
    pub fn focus_hold_ticks(&self) -> u64 {
        self.ticks(self.focus_hold_s)
    }

    #[must_use]
    pub fn focus_commit_hold_ticks(&self) -> u64 {
        self.ticks(self.focus_commit_hold_s)
    }

    /// One frame's pointer travel over the open list in [`crate::POINT_PER_ROW`]ths of a row (down
    /// positive): `mouse_px` of mouse travel, plus a stick tilted `stick` (-1 to 1) for `dt_s`.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // 1000 is exact; the result is clamped to i32
    pub fn focus_point(&self, mouse_px: f32, stick: f32, dt_s: f32) -> i32 {
        let rows = mouse_px / self.focus_point_px_per_row.max(f32::EPSILON) + stick * self.focus_point_stick_rows_per_s * dt_s;
        let unit = crate::POINT_PER_ROW as f32;
        // Saturates instead of wrapping (a huge mouse jump): the cursor clamps to the list anyway.
        (rows * unit).round().clamp(i32::MIN as f32, i32::MAX as f32) as i32
    }

    #[must_use]
    pub fn focus_switch_ticks(&self) -> u64 {
        self.ticks(self.focus_switch_s)
    }

    #[must_use]
    pub fn door_close_behind_ticks(&self) -> u64 {
        self.ticks(self.door_close_behind_s)
    }

    /// Seconds to whole ticks at `tick_hz`, rounded up (a blow never lands early), at least one. A
    /// product within a thousandth of a tick of a whole one is that one: `0.1 s` at 60 Hz is 6 ticks,
    /// not 7 from `0.1f32`'s representation error.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn ticks_ceil(&self, secs: f32) -> u64 {
        // tunables: const (maths: float slack of an f32 seconds value times the rate)
        const SLACK: f64 = 1e-3;
        ((f64::from(secs.max(0.0)) * f64::from(self.tick_hz) - SLACK).ceil() as u64).max(1)
    }

    /// Press to contact of a bash, ticks (`ceil(windup_s x tick_hz)`).
    #[must_use]
    pub fn bash_windup_ticks(&self) -> u64 {
        self.ticks_ceil(self.bash_windup_s)
    }

    /// A user's recovery after a landed blow, ticks (rounded up).
    #[must_use]
    pub fn bash_recover_ticks(&self) -> u64 {
        self.ticks_ceil(self.bash_recover_s)
    }
}
