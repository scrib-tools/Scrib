//! The first fights of a new character (`docs/briefs/ui/first-fights.md`): how often the test player (`sf_playtest`'s `fight`, seeing
//! and pressing through `sf_playtest_bevy`) wins with 40 health against foes of 45, by skill, number of foes and ground.
//!
//! Real: the rules, the sword sheet with its strike lengths, tactics, tokens, guard, lock, step-in, lean, promotion of a walker, the
//! skills `patient`, `careful` and `careless` as shipped. Made up: the blades' paths ([`blade_paths`], from the reach measured on the baked clips,
//! `docs/ledger/combat-feel.md` BG-123), every other clip's length (0.5 s), both hold the same sword and deal the flat 10, the foes
//! come straight on (no navmesh, no walls), nobody wears armour, and there are no models.
//!
//! Poise as in the game ([`base_mod_poise`]): everybody has the pool of a bare body of average Strength and Endurance, so the first
//! light blows only flinch.

use sf_action::SlotKey;
use sf_anim::{SocketTrack, Trs};
use sf_camera::ViewChoice;
use sf_combat::difficulty::{DifficultyRow, DifficultyTable};
use sf_combat_bevy::CombatData;
use sf_combat_bevy::npc::{DuelistSteer, NpcEngage, NpcTuning};
use sf_playtest::{Playthrough, Skill};
use sf_playtest_bevy::PlaytestPlugin;
use sf_vfs::{DirSource, Vfs};

use super::*;
use crate::combat::Stance;
use crate::tests::Statics;
use crate::tests_npc::{Log, armed_as, frames, tap_f, walker_at};

/// Health, magicka, fatigue of a new character and of a foe at the first cave's way in (the owner's fights: 40 against 45).
const PLAYER: [f32; 3] = [40.0, 50.0, 160.0];
const FOE: [f32; 3] = [45.0, 0.0, 160.0];
/// Down a slope of this many degrees the foe's feet are 0.75 m lower at 1.2 m, where blades land.
const SLOPE_DEG: f32 = 32.0;
const LIMIT_S: u32 = 90;
const SEEDS: u64 = 40;

/// What is tried: a name, and the numbers in play.
#[derive(Clone)]
struct Arm {
    name: &'static str,
    row: DifficultyRow,
    cooldown_s: f32,
    /// Moves a foe strings together before it lets another have its turn.
    chain: u8,
}

/// The game's difficulty step `id` (`base/framework/combat/difficulty.ron`), everything else as it is.
fn shipped(id: &str) -> Arm {
    let tokens = NpcTuning::default().tokens;
    let table = DifficultyTable::from_ron(&crate::PlayerFiles::from_base().difficulty).unwrap();
    Arm { name: "as shipped", row: table.row(id).clone(), cooldown_s: tokens.cooldown_s, chain: tokens.max_chain }
}

/// The base mod's `combat.poise.*` (`base/records/tunables.ron`). The rig's sheets have no attributes, so the pool of 50 a bare body of
/// Strength and Endurance 50 has stands in the formula's base.
fn base_mod_poise() -> mw_combat::poise::PoiseParams {
    let shipped = mw_combat::poise::PoiseParams::default();
    mw_combat::poise::PoiseParams { base: shipped.pool_max(&[], 50.0, 50.0), per_mv: 20.0, regen_delay: 1.0, regen_per_s: 0.1, broken_s: 1.5, ..shipped }
}

#[derive(Clone, Copy)]
struct Case {
    skill: &'static str,
    foes: usize,
    slope: bool,
}

struct Fought {
    won: bool,
    lost: bool,
    secs: f32,
    health: f32,
    taken: usize,
    dealt: usize,
    /// Of the blows that landed either way: the attacker's feet over the other's, m.
    above: Vec<f32>,
}

/// Straight strokes whose tips come as far as the baked clips' do: the slash and the thrust level at 1.2 m, the chop from above down to it.
fn blade_paths(app: &mut App) {
    let ramp = |t: f32, (a, b): (f32, f32), (from, to): (f32, f32)| from + (to - from) * ((t - a) / (b - a)).clamp(0.0, 1.0);
    let mut data = app.world_mut().resource_mut::<CombatData>();
    let ahead = Quat::from_rotation_y(std::f32::consts::PI);
    let thrust = SocketTrack::from_fn(0.533, 60.0, |t| Trs { translation: Vec3::new(0.0, 1.2, ramp(t, (0.4, 0.533), (-0.1, 0.6))), rotation: ahead, ..Trs::IDENTITY });
    let chop = SocketTrack::from_fn(0.8, 60.0, |t| Trs { translation: Vec3::new(0.0, 1.2, 0.0), rotation: ahead * Quat::from_rotation_x(ramp(t, (0.6, 0.8), (1.4, 0.0))), ..Trs::IDENTITY });
    data.sockets.insert(SlotKey::of("attack.sword_1h.thrust"), thrust);
    data.sockets.insert(SlotKey::of("attack.sword_1h.chop"), chop);
}

fn skill(name: &str) -> Skill {
    let vfs = Vfs::builder().mount(DirSource::scan("base:game", mw_base::GAME.dir().unwrap()).unwrap()).build();
    Skill::read(&vfs, name).unwrap()
}

fn level(slope: bool) -> String {
    let (y, object) = if slope { (6.1, format!("Ramp(width: 30.0, rise: 12.0, angle: {SLOPE_DEG:?})")) } else { (0.1, "Ground(size: (60.0, 60.0))".to_owned()) };
    format!(r#"(name: "first-fight", description: "d", cameras: [(name: "a", eye: (0.0, 9.0, 9.0), target: (0.0, 0.0, 0.0))], spawns: [(name: "start", at: (0.0, {y:?}, 0.0))], objects: [(name: "ground", shape: {object})])"#)
}

fn fight(case: Case, arm: &Arm, seed: u64) -> Fought {
    let (mut app, player) = armed_as(&level(case.slope), PLAYER, |app| {
        app.add_plugins(PlaytestPlugin::<Statics>::default());
        // No records: everybody is bare.
        poise::add(app, Some(Arc::new(RecordDb::new())));
    });
    app.world_mut().resource_mut::<combat::CombatTuning>().poise = base_mod_poise();
    app.world_mut().spawn((sf_character_bevy::Character::record(mw_actors::NPC_KIND, RecordId::new("player")), ChildOf(player)));
    blade_paths(&mut app);
    tap_f(&mut app);
    frames(&mut app, 30);
    assert_eq!(app.world().get::<Stance>(player), Some(&Stance::Drawn));
    let mut camera = PlayerCamera::new(player);
    camera.set_view(ViewChoice::ThirdPerson);
    app.world_mut().spawn((camera, Transform::default()));
    let foes: Vec<Entity> = (0..case.foes)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)] // one or two
            let beside = 1.5 * (i as f32 - (case.foes - 1) as f32 / 2.0);
            let down = if case.slope { 3.0 * SLOPE_DEG.to_radians().tan() } else { 0.0 };
            let foe = walker_at(&mut app, player, Vec3::new(beside, 0.05 - down, 3.0), FOE);
            app.world_mut().entity_mut(foe).insert((Name::new("foe"), NpcEngage { target: Some(PLAYER_CHARACTER) }, DuelistSteer));
            foe
        })
        .collect();
    {
        let mut npc = app.world_mut().resource_mut::<NpcTuning>();
        npc.tokens.cooldown_s = arm.cooldown_s;
        npc.tokens.max_chain = arm.chain;
        // As the AI steers a fighter: on the line to its target, no sidestep.
        npc.strafe = 0.0;
    }
    let mut data = app.world_mut().resource_mut::<CombatData>();
    data.difficulty = Some(arm.row.clone());
    data.lean.to_target = true;
    let ticks = LIMIT_S * 60;
    let steps = format!(
        r#"(description: "d", start: Level("-"), seed: {seed}, skill: "{}", travel: Walk, steps: [(do: "fight", with: (foe: "foe", for_ticks: Some({ticks}), of: Some({})), limit: {ticks})])"#,
        case.skill, case.foes
    );
    sf_playtest_bevy::begin(app.world_mut(), &Playthrough::parse("first-fight", &steps).unwrap(), &skill(case.skill)).unwrap();
    frames(&mut app, 2);
    for fighter in foes.iter().copied().chain([player]) {
        let pool = app.world().get::<sf_combat_bevy::Combatant>(fighter).and_then(|c| c.fighter.vitals.poise);
        assert!(pool.is_some_and(|p| (p.max - 50.0).abs() < 1e-3), "a bare body's poise: {pool:?}");
    }
    let mut out = Fought { won: false, lost: false, secs: 0.0, health: 0.0, taken: 0, dealt: 0, above: Vec::new() };
    let (mut heard, mut started) = (0, 0);
    #[allow(clippy::cast_precision_loss)] // seconds
    for t in 0..ticks {
        frames(&mut app, 1);
        out.secs = t as f32 / 60.0;
        let world = app.world();
        let log = world.resource::<Log>();
        for (_, hit) in &log.hits[heard..] {
            *(if hit.defender == player { &mut out.taken } else { &mut out.dealt }) += 1;
            if let (Some(a), Some(d)) = (world.get::<ActionBody>(hit.attacker), world.get::<ActionBody>(hit.defender)) {
                out.above.push(d.loco.position.delta_f32(a.loco.position).y);
            }
        }
        if std::env::var_os("FIRST_FIGHTS_TRACE").is_some() {
            for (at, hit) in &log.hits[heard..] {
                println!("{at} {} hit: {:?} {:?} {:?}", if hit.defender == player { "PLAYER" } else { "foe" }, hit.guard, hit.tier, hit.damage);
            }
            for (at, who, mov) in &log.starts[started..] {
                println!("{at}   {} starts {mov:?}", if *who == player { "PLAYER" } else { "foe" });
            }
            started = log.starts.len();
        }
        heard = log.hits.len();
        out.lost = log.died.contains(&player);
        out.won = !out.lost && foes.iter().all(|f| log.died.contains(f));
        if out.won || out.lost {
            break;
        }
    }
    out.health = if out.lost { 0.0 } else { app.world().get::<sf_combat_bevy::Combatant>(player).unwrap().fighter.vitals.health.cur };
    out
}

/// Wilson's 95 % interval, percent.
#[allow(clippy::cast_precision_loss)] // dozens
fn interval(won: usize, of: usize) -> (f64, f64) {
    let (n, p, z) = (of as f64, won as f64 / of as f64, 1.96_f64);
    let (mid, half) = ((p + z * z / (2.0 * n)) / (1.0 + z * z / n), z / (1.0 + z * z / n) * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt());
    (((mid - half) * 100.0).max(0.0), (mid + half) * 100.0)
}

fn median(mut of: Vec<f32>) -> f32 {
    of.sort_by(f32::total_cmp);
    of.get(of.len() / 2).copied().unwrap_or(0.0)
}

#[test]
#[ignore = "measurement: how often each skill wins its first fights, 40 seeds each"]
#[allow(clippy::cast_precision_loss)] // counts of blows
fn how_often_each_skill_wins_its_first_fights() {
    let (shipped, before) = (shipped("normal"), DifficultyTable::builtin().row("normal").clone());
    let with = |name, damage: f32, melee: i8, cooldown_s: f32, chain: u8| Arm {
        name,
        row: DifficultyRow { damage_to_player: damage, tokens: (melee, 0, 0), ..before.clone() },
        cooldown_s,
        chain,
    };
    let arms = [
        shipped,
        with("before", 1.0, 0, 0.8, 3),
        with("takes 0.7", 0.7, 0, 0.8, 3),
        with("one at a time", 1.0, -1, 0.8, 3),
        with("pause 1.6 s", 1.0, 0, 1.6, 3),
        with("two in a chain", 1.0, 0, 0.8, 2),
        with("takes 0.7, one, 1.6 s", 0.7, -1, 1.6, 3),
        with("takes 0.6, one", 0.6, -1, 0.8, 3),
        with("takes 0.6, one, 1.6 s", 0.6, -1, 1.6, 3),
        with("takes 0.5, one", 0.5, -1, 0.8, 3),
        with("takes 0.5, one, 1.6 s", 0.5, -1, 1.6, 3),
    ];
    println!("| numbers | skill | foes | ground | won | 95 % | median s | health left (wins) | blows taken / dealt | undecided | height between, m |");
    // `FIRST_FIGHTS="takes 0.7"` measures the arms so named only.
    let only = std::env::var("FIRST_FIGHTS").unwrap_or_default();
    for arm in arms.iter().filter(|a| a.name.contains(&only)) {
        for (skill, foes, slope) in ["patient", "careful", "careless"].into_iter().flat_map(|s| [1, 2].into_iter().flat_map(move |f| [false].map(move |g| (s, f, g)))) {
            let case = Case { skill, foes, slope };
            let next = std::sync::atomic::AtomicU64::new(0);
            let done = std::sync::Mutex::new(Vec::new());
            std::thread::scope(|s| {
                for _ in 0..std::thread::available_parallelism().map_or(1, usize::from) {
                    s.spawn(|| {
                        loop {
                            let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if seed >= SEEDS {
                                break;
                            }
                            let fought = fight(case, arm, seed);
                            done.lock().unwrap().push(fought);
                        }
                    });
                }
            });
            let all = done.into_inner().unwrap();
            let won = all.iter().filter(|f| f.won).count();
            let (low, high) = interval(won, all.len());
            let of = |f: &dyn Fn(&Fought) -> f32| median(all.iter().map(f).collect());
            let left = median(all.iter().filter(|f| f.won).map(|f| f.health).collect());
            let above: Vec<f32> = all.iter().flat_map(|f| f.above.iter().map(|y| y.abs())).collect();
            println!(
                "| {} | {skill} | {foes} | {} | {won}/{} | {low:.0}-{high:.0} | {:.1} | {left:.0} | {:.0} / {:.0} | {} | {:.2} |",
                arm.name,
                if slope { "foe 0.75 m lower" } else { "level" },
                all.len(),
                of(&|f| f.secs),
                of(&|f| f.taken as f32),
                of(&|f| f.dealt as f32),
                all.iter().filter(|f| !f.won && !f.lost).count(),
                median(above),
            );
        }
    }
}

/// One fight told blow by blow: `FIRST_FIGHTS_TRACE=1`, for whoever asks why a skill loses.
#[test]
#[ignore = "measurement: one careful fight as shipped, blow by blow"]
fn one_careful_fight_told() {
    let fought = fight(Case { skill: "careful", foes: 1, slope: false }, &shipped("normal"), 0);
    println!("won {}, {:.1} s, {} left", fought.won, fought.secs, fought.health);
}
