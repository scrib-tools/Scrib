//! All of `mw_bake`'s integration tests as ONE test binary (ROADMAP 1.14): each file in this folder is a module,
//! so the crate links one test executable where it linked one per file. Run one file's tests with
//! `cargo test -p mw_bake --test it <file>::`; the `#[ignore]` measurements with
//! `cargo test -p mw_bake --test it <file>:: -- --ignored --nocapture`. A new test file needs its `mod` line here.

mod actor_fx_real_install;
mod anim_cook_survey;
mod anim_real_install;
mod anim_sources_real_install;
mod attack_clips_survey;
mod brook_rocks_survey;
mod attack_windows_real_install;
mod census_real_install;
mod clip_match_survey;
mod collision_real_install;
mod content_data_real_install;
mod creature_lab_real_install;
mod creature_parts_real_install;
mod creature_rigs_real_install;
mod creature_root_motion_real_install;
mod far_lights_real_install;
mod far_texture_cost;
mod foot_lock_survey;
mod foot_twist_survey;
mod gait_diagnosis;
mod gait_heading;
mod generated_arms;
mod generated_pose;
mod generated_real_install;
mod ground_shapes_real_install;
mod interact_real_install;
mod lamp_emitters_real_install;
mod lafan1_retarget_real_install;
mod leg_snap;
mod loco_transitions;
mod loop_cut;
mod mantle_grip_real_install;
mod nav_ring_load_real_install;
mod odai_water_real_install;
mod particles_real_install;
mod pose_moves_real_install;
mod rewrap_real_install;
mod roll_travel_real_install;
mod scene_cells_real_install;
mod seat_fit_survey;
mod skins_real_install;
mod stair_slopes_real_install;
mod terrain_blend_real_install;
mod terrain_layers_real_install;
mod texture_sources;
mod thigh_snap;
mod use_clips_real_install;
mod map_real_install;
mod mirror_real_install;
