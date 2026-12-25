//! Enemy bars, view-model (C30a, `docs/specs/combat-hud.md` "View-model"): which enemy the HUD
//! shows a health bar for, and what the bar reads. Presentation only: it reads fighters, the lock
//! and [`HitLanded`] messages, and writes nothing but [`EnemyBars`] (the nodes, C30b, draw it).
//!
//! Per frame in `PostUpdate` ([`update_enemy_bars`]), for the local player (the `PlayerControls`
//! combatant with the lowest character id; co-op later gives each viewport its own):
//! 1. **Focus**: the player's `LockOn` target if it is a [`Combatant`] (alpha 1 while locked); else
//!    the soft-aim target of the player's running swing (`SwingState::aim`, a miss included, so
//!    first person, which has no hard lock, gets a bar too), else the defender of the player's last
//!    [`HitLanded`]. Those two hold `combat.hud.target.hold_s`, then fade over
//!    `combat.hud.target.fade_s` ([`focus_alpha`]); a new swing or hit restarts the hold.
//! 2. A dead focus reads empty until its hold ends.
//! 3. **Trail**: each shown bar's damage trail waits `combat.hud.trail.delay_s` after the latest
//!    drop, then falls at `combat.hud.trail.rate` ([`trail_step`]).
//!    **Taken**: a blow of the player that took health lights exactly the part it took ([`Taken`]) at
//!    its tick, for `combat.hud.taken.hold_s` and a `fade_s` ([`taken_light`]); the trail waits for it.
//!    Without a lock the struck one has the bar for as long, whoever the swing was aimed at. A miss, a blow that
//!    took nothing, one a guard held (what came through shows as the trail alone) and a loss without a
//!    blow of the player light nothing. Switch `combat.hud.taken.enabled`.
//! 4. **Boss**: the nearest engaged, alive [`BossBar`] fighter; never also the target bar.
//! 5. **Poise** (setting [`CombatHudSettings::poise`]): `1 - cur / max` of a fighter's poise pool,
//!    1 while poise-broken.
//! 6. **Enemy bars off** ([`CombatHudSettings::enemy_bars`]): no bars.
//!
//! Time is the gameplay clock (`ActionTick`, 60 Hz): a paused game doesn't fade its bars, and
//! timings are exact per tick.

use std::collections::HashMap;

use bevy_app::{App, Plugin, PostUpdate};
use bevy_ecs::prelude::*;
use sf_action::{TICK_HZ, TargetId, Tick};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionTick, PlayerControls};
use sf_combat::hud::{TARGET_ABOVE_M, TARGET_FADE_S, TARGET_HOLD_S, TRAIL_DELAY_S, TRAIL_RATE, TAKEN_ENABLED, TAKEN_FADE_S, TAKEN_HOLD_S};
use sf_combat::sf_tunables::Def;
use sf_combat::{GuardResult, Pool};
pub use sf_combat::hud::{TakenTuning, TargetTuning, TrailTuning, focus_alpha, taken_light, trail_step};

use crate::lock::LockOn;
use crate::{Combatant, HitLanded};

/// The enemy bar options (settings `sf.combat_hud_enemy_bars`, `sf.combat_hud_poise`; the
/// settings bridge copies them in).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CombatHudSettings {
    /// Target and boss bars at all (default on).
    pub enemy_bars: bool,
    /// The poise (stance) meter under them (default off).
    pub poise: bool,
}

impl Default for CombatHudSettings {
    fn default() -> Self {
        // tunables: const (player settings' defaults, the ui.setting rows' defaults: the profile keeps the value)
        Self { enemy_bars: true, poise: false }
    }
}

/// A boss: content-set on a fighter (C31's encounter sets `engaged` from its trigger). Engaged
/// and alive, the nearest one gets the boss bar. `name` is already localized by the content.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct BossBar {
    pub name: String,
    pub engaged: bool,
}

/// The part of a bar the player's last blow took, lit (fractions 0..1, `from` above `to`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Taken {
    /// Health before the blow.
    pub from: f32,
    /// Health after it, or what has been healed since.
    pub to: f32,
    /// 1, then down to 0.
    pub light: f32,
}

/// The bar over the focused enemy (fractions 0..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetBar {
    pub entity: Entity,
    pub health: f32,
    pub trail: f32,
    pub taken: Option<Taken>,
    pub poise: Option<f32>,
    pub alpha: f32,
}

/// The boss bar (fractions 0..1).
#[derive(Clone, Debug, PartialEq)]
pub struct BossBarView {
    pub entity: Entity,
    pub name: String,
    pub health: f32,
    pub trail: f32,
    pub taken: Option<Taken>,
    pub poise: Option<f32>,
}

/// What the enemy bars show this frame (rebuilt every frame; read by the nodes only).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct EnemyBars {
    pub target: Option<TargetBar>,
    pub boss: Option<BossBarView>,
}

/// The `combat.hud.*` timings (live by `tuning.rs`).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct EnemyBarsTuning {
    pub target: TargetTuning,
    pub trail: TrailTuning,
    pub taken: TakenTuning,
}

impl EnemyBarsTuning {
    /// From the live values (`switch` and `read` give a tunable's).
    pub fn from_values(switch: impl Fn(&Def<bool>) -> bool, read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self {
            target: TargetTuning { hold_s: read(&TARGET_HOLD_S), fade_s: read(&TARGET_FADE_S), above_m: read(&TARGET_ABOVE_M) },
            trail: TrailTuning { delay_s: read(&TRAIL_DELAY_S), rate: read(&TRAIL_RATE) },
            taken: TakenTuning { enabled: switch(&TAKEN_ENABLED), hold_s: read(&TAKEN_HOLD_S), fade_s: read(&TAKEN_FADE_S) },
        }
    }
}

/// The enemy bars: the view-model and its nodes ([`crate::bar_nodes`]). Needs `SfCombatPlugin` (fighters, [`HitLanded`]); the settings
/// bridge (`CombatSettingsPlugin`) is optional (without it: [`CombatHudSettings::default`]).
pub struct EnemyBarsPlugin;

impl Plugin for EnemyBarsPlugin {
    fn build(&self, app: &mut App) {
        crate::tuning::add(app);
        app.init_resource::<EnemyBars>()
            .init_resource::<CombatHudSettings>()
            .init_resource::<EnemyBarsTuning>()
            .add_systems(PostUpdate, update_enemy_bars.run_if(crate::rest::bars_awake));
        crate::bar_nodes::add(app);
    }
}

/// One bar's damage trail.
#[derive(Clone, Copy, Debug)]
struct Trail {
    shown: f32,
    health: f32,
    /// The tick of the latest drop.
    drop: Tick,
    /// What the player's last blow took: health before and after it, and its tick.
    lit: Option<(f32, f32, Tick)>,
}

/// What the view-model remembers between frames.
#[derive(Default)]
pub struct BarsMemory {
    /// The player's latest unlocked focus (swing aim or hit) and when.
    recent: Option<(Entity, Tick)>,
    /// Who the player's latest blow took health from, and when.
    struck: Option<(Entity, Tick)>,
    /// The previous frame's tick.
    last: Option<Tick>,
    trails: HashMap<Entity, Trail>,
}

#[allow(clippy::cast_precision_loss)]
fn secs(from: Tick, to: Tick) -> f32 {
    to.0.saturating_sub(from.0) as f32 / TICK_HZ as f32
}

fn fraction(p: Pool) -> f32 {
    if p.max > 0.0 { (p.cur / p.max).clamp(0.0, 1.0) } else { 0.0 }
}

/// Rule 3: the trail of `entity` at `health`, stepped from the previous frame `last` to `now`, and the lit part over it.
fn trail_of(trails: &mut HashMap<Entity, Trail>, entity: Entity, health: f32, last: Option<Tick>, now: Tick, tuning: &EnemyBarsTuning) -> (f32, Option<Taken>) {
    let t = trails.entry(entity).or_insert(Trail { shown: health, health, drop: now, lit: None });
    if health < t.health {
        // A drop: the trail stays where it was and waits again.
        t.drop = now;
    } else if let Some(last) = last {
        let delay_s = if t.lit.is_some() { tuning.taken.trail_delay_s(&tuning.trail) } else { tuning.trail.delay_s };
        t.shown = trail_step(t.shown, health, secs(t.drop, last), secs(last, now), &TrailTuning { delay_s, ..tuning.trail });
    }
    t.shown = t.shown.max(health);
    t.health = health;
    let taken = t.lit.and_then(|(from, to, at)| {
        let to = to.max(health);
        taken_light(secs(at, now), &tuning.taken).filter(|_| to < from).map(|light| Taken { from, to, light })
    });
    if taken.is_none() {
        t.lit = None;
    }
    (t.shown, taken)
}

/// Rule 3: a blow took health from `entity`, now at `health`: its part of the bar is lit. `damage`: what the blow dealt, for
/// one whose bar was not up before it (its health then was seen by nobody).
fn light(trails: &mut HashMap<Entity, Trail>, entity: Entity, health: f32, damage: f32, now: Tick) -> bool {
    let before = trails.get(&entity).map_or((health + damage).min(1.0), |t| t.health);
    if health >= before {
        return false;
    }
    trails.entry(entity).or_insert(Trail { shown: before, health: before, drop: now, lit: None }).lit = Some((before, health, now));
    true
}

type FighterQuery<'a> = (Entity, &'a ActionCharacter, &'a Combatant, Option<&'a ActionBody>, Option<&'a BossBar>);

/// Rebuilds [`EnemyBars`] (module docs, rules 1-6).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn update_enemy_bars(
    (settings, tuning, tick): (Res<CombatHudSettings>, Res<EnemyBarsTuning>, Res<ActionTick>),
    mut hits: MessageReader<HitLanded>,
    players: Query<(Entity, &ActionCharacter, &Combatant, Option<&LockOn>), With<PlayerControls>>,
    fighters: Query<FighterQuery>,
    mut bars: ResMut<EnemyBars>,
    mut mem: Local<BarsMemory>,
) {
    let now = tick.0;
    let last = mem.last.replace(now);
    let player = players.iter().min_by_key(|(_, c, ..)| c.id);
    let Some((me, _, mine, lock)) = player.filter(|_| settings.enemy_bars) else {
        // Rule 6 (or no player): nothing shown, nothing remembered.
        hits.clear();
        *mem = BarsMemory { last: Some(now), ..BarsMemory::default() };
        bars.set_if_neq(EnemyBars::default());
        return;
    };
    // Rule 1c then 1b: a running swing's aim outranks this frame's hits, but not a blow that is lit.
    let aim = mine.fight.swing.as_ref().and_then(|s| s.aim);
    let aim = aim.and_then(|aim| fighters.iter().find(|(e, c, ..)| *e != me && TargetId(c.id.0) == aim)).map(|f| f.0);
    for h in hits.read().filter(|h| h.attacker == me && h.defender != me) {
        mem.recent = Some((h.defender, now));
        let Ok((e, _, c, ..)) = fighters.get(h.defender) else { continue };
        if !tuning.taken.enabled || h.guard == GuardResult::Held {
            continue;
        }
        let pool = c.fighter.vitals.health;
        let damage = if c.fight.keeps_health || pool.max <= 0.0 { 0.0 } else { h.damage.total().max(0.0) / pool.max };
        // Of several struck in one frame the one aimed at has the bar.
        if light(&mut mem.trails, e, fraction(pool), damage, now) && (aim.is_none() || mem.struck != aim.map(|a| (a, now))) {
            mem.struck = Some((e, now));
        }
    }
    if let Some(e) = aim {
        mem.recent = Some((e, now));
    }
    match mem.struck {
        Some((_, at)) if taken_light(secs(at, now), &tuning.taken).is_some() => mem.recent = mem.struck,
        _ => mem.struck = None,
    }
    // Rule 1a: a lock on a fighter wins at full alpha.
    let locked = lock.map(|l| l.0).filter(|&e| e != me && fighters.contains(e));
    let focus = match locked {
        Some(e) => Some((e, 1.0)),
        None => match mem.recent {
            Some((e, at)) if fighters.contains(e) => {
                let alpha = focus_alpha(secs(at, now), &tuning.target);
                if alpha.is_none() {
                    mem.recent = None;
                }
                alpha.map(|a| (e, a))
            }
            Some(_) => {
                mem.recent = None;
                None
            }
            None => None,
        },
    };
    // Rule 4: the nearest engaged, alive boss.
    let here = fighters.get(me).ok().and_then(|(_, _, _, body, _)| body.map(|b| b.loco.position));
    let boss = fighters
        .iter()
        .filter(|(e, _, c, _, b)| *e != me && b.is_some_and(|b| b.engaged) && !c.fighter.dead())
        .min_by(|a, b| {
            let d = |f: &FighterQuery| match (here, f.3) {
                (Some(here), Some(body)) => here.delta_f32(body.loco.position).length_squared(),
                _ => f32::INFINITY,
            };
            d(a).total_cmp(&d(b))
        });
    // Rule 5.
    let poise = |c: &Combatant| {
        let pool = c.fighter.vitals.poise.filter(|_| settings.poise)?;
        Some(if c.fight.poise_broken(now) { 1.0 } else { 1.0 - fraction(pool) })
    };
    let mut out = EnemyBars::default();
    if let Some((e, _, c, _, b)) = boss {
        let health = fraction(c.fighter.vitals.health);
        let (trail, taken) = trail_of(&mut mem.trails, e, health, last, now, &tuning);
        let name = b.map(|b| b.name.clone()).unwrap_or_default();
        out.boss = Some(BossBarView { entity: e, name, health, trail, taken, poise: poise(c) });
    }
    if let Some((e, alpha)) = focus.filter(|(e, _)| out.boss.as_ref().is_none_or(|b| b.entity != *e))
        && let Ok((_, _, c, _, _)) = fighters.get(e)
    {
        // Rule 2: a dead focus simply reads 0 until its hold ends.
        let health = fraction(c.fighter.vitals.health);
        let (trail, taken) = trail_of(&mut mem.trails, e, health, last, now, &tuning);
        out.target = Some(TargetBar { entity: e, health, trail, taken, poise: poise(c), alpha });
    }
    let shown = [out.target.map(|t| t.entity), out.boss.as_ref().map(|b| b.entity)];
    mem.trails.retain(|e, _| shown.contains(&Some(*e)));
    bars.set_if_neq(out);
}
