//! Morrowind walkers and physics glue, split out of the app (app-split.md slice 4).
//! `walkers` (NPC movement on `sf_controller_bevy`) uses `physics` (`Dead`, `KnockedDown`); one-way.
//! `moves`: which moves a walker may make on a navmesh link.
//! `nav`: the navmesh and its baked tile ring around the player (nav.md `NV4c`).
//! `sight`: NPC sight on the walkers' ground (`MA14`), used by `walkers`; `light_inputs`: its light
//! exposure inputs from game state (`MA16`). `search`: walkers search at the last known position
//! when their awareness reaches Searching (`AI8f2`), run by `reaction`, the perception-reaction layer that pre-empts every
//! actor's routine and walks it back to its post (`AI8i`). `noise_emitters`: the player's footsteps and landings
//! as noise NPCs hear (`AI8c2`). `visibility`: the player's sneak stance and stealth stats as NPC
//! sight reads them (`MA18`). `directives`: record AI packages onto each new actor's directive stack (`MA2d1`);
//! `directive_drive`: what Morrowind fills in for the engine's drive of the serving directive (`sf_people_bevy::directive_drive`, `MA2d2`).
//! `script_ai`: `MWScript` AI pushes onto the stacks and the reads' [`crate::script_ai::AiRuns`] (`MA2c2`).
//! `script_fights`: `StartCombat` and `StopCombat` as hostilities.
//! `sf_people_bevy::activity`: an NPC runs an `sf.interact.activity` record under a `Custom` directive (ACT2).
//! `sf_people_bevy::doing`: a schedule's `Do` window starts activities (LF-3); `doing`: what the records say about who asks.
//! `schedule_edges`: schedule window edges under Morrowind's stack rules, and the seed's window (`AI11e`).
//! `ambient`: free time, the shelter seam over the worldspace graph and the ambient edges (`AI27d2a`).
//! `head_track`: NPCs turn their heads to the player, `OpenMW`'s head tracking (`AN8b`).
//! `sf_people_bevy::in_view`: the tier allocator's `AiInView` from each player's `AiViewer` frustum (`MA20a`).
//! `greeting`: NPCs greet the player, `OpenMW`'s greeting machine from `mw_ai` acted on (`MA4c2`).
//! `logical`: the tier-0 envs (`AI10c2`): routes over the worldspace graph, views and navmesh snap for promotion.
//! `poses`: an actor's moved body keeps its pose across its cell's unload, through the placement overlay (`AI10c3a`);
//! `crossing`: a body that walks into another loaded cell becomes that cell's (`AI10c3b2`);
//! `bodiless`: a bodiless tier-0 actor's overlay entry follows its logical position (`AI10c3c2a`).
//! `post`: where somebody who keeps a post belongs, and when it turns back to it.
//! `mannerism`: the everyday gestures of NPCs that stand about (L1).
//! `sf_people_bevy::body_lost`: what an actor was at ends when a fight, a death or a knockdown takes its body.
//! `sf_people_bevy::npc_hold` + `held_host`: NPC held props over the one link (`IN9a`); `sf_people_bevy::errand`: fetch, carry, place or give one (`AI31`).

mod actor_index;
pub mod actor_states;
pub mod ambient;
pub mod bodiless;
mod brushed;
mod catch;
pub mod concerns;
pub mod crossing;
pub mod deaths;
pub mod directive_drive;
pub mod directives;
pub mod doing;
pub mod door_openers;
pub mod door_pass;
pub mod fight_sight;
pub mod flee_rating;
pub mod follow_doors;
pub mod follow_ends;
pub mod greeting;
pub mod hidden;
pub mod head_track;
pub mod item_surfaces;
pub mod texture_surfaces;
pub mod labels;
pub mod lamp_round;
pub mod link_cross;
pub mod light_inputs;
pub mod logical;
pub mod mannerism;
pub mod moves;
pub mod nav;
pub mod nav_tiles;
#[cfg(test)]
mod foot_steps_tests;
#[cfg(test)]
mod nav_tiles_tests;
pub mod noise_emitters;
pub mod performer;
pub mod physics;
pub mod poses;
pub mod post;
pub mod reaction;
pub mod reactions;
pub mod relations;
pub mod schedule_edges;
pub mod script_ai;
pub mod script_fights;
pub mod search;
pub mod send_to;
pub mod sight;
pub mod use_verb;
pub mod visibility;
pub mod walkers;
