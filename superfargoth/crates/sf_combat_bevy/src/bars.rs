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
use sf_combat::Pool;
pub use sf_combat::hud::{TargetTuning, TrailTuning, focus_alpha, trail_step};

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

/// The bar over the focused enemy (fractions 0..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetBar {
    pub entity: Entity,
    pub health: f32,
    pub trail: f32,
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
    pub poise: Option<f32>,
}

/// What the enemy bars show this frame (rebuilt every frame; read by the nodes only).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct EnemyBars {
    pub target: Option<TargetBar>,
    pub boss: Option<BossBarView>,
}

/// The `combat.hud.*` timings (the content copies live tunable values in).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct EnemyBarsTuning {
    pub target: TargetTuning,
    pub trail: TrailTuning,
}

/// The enemy bars: the view-model and its nodes ([`crate::bar_nodes`]). Needs `SfCombatPlugin` (fighters, [`HitLanded`]); the settings
/// bridge (`CombatSettingsPlugin`) is optional (without it: [`CombatHudSettings::default`]).
pub struct EnemyBarsPlugin;

impl Plugin for EnemyBarsPlugin {
    fn build(&self, app: &mut App) {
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
}

/// What the view-model remembers between frames.
#[derive(Default)]
pub struct BarsMemory {
    /// The player's latest unlocked focus (swing aim or hit) and when.
    recent: Option<(Entity, Tick)>,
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

/// Rule 3: the trail of `entity` at `health`, stepped from the previous frame `last` to `now`.
fn trail_of(trails: &mut HashMap<Entity, Trail>, entity: Entity, health: f32, last: Option<Tick>, now: Tick, tuning: TrailTuning) -> f32 {
    let t = trails.entry(entity).or_insert(Trail { shown: health, health, drop: now });
    if health < t.health {
        // A drop: the trail stays where it was and waits again.
        t.drop = now;
    } else if let Some(last) = last {
        t.shown = trail_step(t.shown, health, secs(t.drop, last), secs(last, now), &tuning);
    }
    t.shown = t.shown.max(health);
    t.health = health;
    t.shown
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
    // Rule 1c then 1b: a running swing's aim outranks this frame's hits.
    for h in hits.read() {
        if h.attacker == me && h.defender != me {
            mem.recent = Some((h.defender, now));
        }
    }
    if let Some(aim) = mine.fight.swing.as_ref().and_then(|s| s.aim)
        && let Some((e, ..)) = fighters.iter().find(|(e, c, ..)| *e != me && TargetId(c.id.0) == aim)
    {
        mem.recent = Some((e, now));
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
        let trail = trail_of(&mut mem.trails, e, health, last, now, tuning.trail);
        let name = b.map(|b| b.name.clone()).unwrap_or_default();
        out.boss = Some(BossBarView { entity: e, name, health, trail, poise: poise(c) });
    }
    if let Some((e, alpha)) = focus.filter(|(e, _)| out.boss.as_ref().is_none_or(|b| b.entity != *e))
        && let Ok((_, _, c, _, _)) = fighters.get(e)
    {
        // Rule 2: a dead focus simply reads 0 until its hold ends.
        let health = fraction(c.fighter.vitals.health);
        let trail = trail_of(&mut mem.trails, e, health, last, now, tuning.trail);
        out.target = Some(TargetBar { entity: e, health, trail, poise: poise(c), alpha });
    }
    let shown = [out.target.map(|t| t.entity), out.boss.as_ref().map(|b| b.entity)];
    mem.trails.retain(|e, _| shown.contains(&Some(*e)));
    bars.set_if_neq(out);
}
