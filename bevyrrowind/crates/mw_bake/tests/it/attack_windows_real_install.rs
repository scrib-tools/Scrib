//! AN33 on the real game data: Morrowind's attack text keys cook into sheet windows (`mw_combat::windows`) and the
//! `mw_graphs` attack reference forms (`<G>@<s>.strike`, `.small|.medium|.large`) cut the slots from the same keys
//! (combat-clips.md "Morrowind attack clips", "Creature attack clips"). Humanoids: the 12 melee sections of the male
//! set, checked against `mw_anim`'s own parse of the keys (an independent reader), the `AN32a` timings, the cooked
//! slot lengths and the root at the strike/follow joins (printed; a wrong cut jumps metres, sanity < 20 cm: `HandToHand` thrust jumps 13 cm in the data). Creatures: a keyed rig (cliffracer), one without
//! `Hit` keys (draugr) and a weapon biped (dremora: the humanoid windows from its own files' groups).
//! Skips (passes) without a Morrowind install.
#![allow(clippy::many_single_char_names, reason = "short bindings: keys, cooked, params, loaded set")]

use std::sync::Arc;

use mw_anim::{Animation, Group};
use mw_combat::windows::{self, AttackKeys, CreatureKeys, FollowSize, WindowParams};
use mw_graphs::{AnimSet, HUMANOID_SETS};
use mw_install::MorrowindInstall;
use sf_anim::{CookSettings, cook_clip};
use sf_combat::{At, WindowDef};
use sf_vfs::{Vfs, VfsPath};

const GROUPS: [&str; 4] = ["WeaponOneHand", "WeaponTwoHand", "WeaponTwoWide", "HandToHand"];
const ATTACKS: [&str; 3] = ["chop", "slash", "thrust"];
/// Key-time slack, s (key times are stored as f32 seconds).
const EPS: f32 = 1e-3;
/// Root jump at a strike/follow join that would mean a wrong cut (a sanity bound; measured joins are printed).
const JOIN_SANITY_M: f32 = 0.2;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < EPS
}

/// `AN32a` timings of a section: min attack, max attack, min hit, hit, small follow (s from the section start).
type Pinned = (f32, f32, f32, f32, (f32, f32));

/// A group found in a set: the file holding it, the group, its raw key lines `(group s, what)`.
type Found<'a> = (&'a Animation, Group, Vec<(f32, String)>);

/// The first file (priority order) holding group `name`, the group, and its raw key lines `(group s, what)`.
fn group_keys<'a>(anims: &'a [(String, Animation)], name: &str) -> Option<Found<'a>> {
    anims.iter().find_map(|(_, a)| {
        let g = a.groups().into_iter().find(|g| g.name.eq_ignore_ascii_case(name))?;
        let keys = a
            .text_keys
            .iter()
            .filter_map(|(t, line)| {
                let (prefix, what) = line.split_once(':')?;
                let inside = *t >= g.start - 1e-4 && *t <= g.stop + 1e-4;
                (inside && prefix.trim().eq_ignore_ascii_case(&g.name)).then(|| (t - g.start, what.trim().to_owned()))
            })
            .collect();
        Some((a, g, keys))
    })
}

fn event(g: &Group, name: &str, payload: &str) -> Option<(f32, Option<f32>)> {
    g.events.iter().find(|e| e.name == name && e.payload == payload).map(|e| (e.time, e.end))
}

struct Loaded {
    vfs: Arc<Vfs>,
}

impl Loaded {
    fn read(&self, p: &str) -> Option<Vec<u8>> {
        VfsPath::new(p).ok().and_then(|p| self.vfs.read(&p).ok())
    }

    /// An [`AnimSet`] over `skeleton` and `files` (highest priority first), or `None` when unreadable.
    fn set(&self, name: &str, skeleton: &str, files: &[String]) -> Option<AnimSet> {
        let model = mw_nif::load(&self.read(skeleton)?).ok()?;
        let skel = mw_anim::rig::skeleton(&model).ok()?;
        let anims = files.iter().filter_map(|f| Some((f.clone(), Animation::from_file(f, &self.read(f)?).ok()?))).collect();
        Some(AnimSet::new(name, skel, anims))
    }
}

fn load() -> Option<Loaded> {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = Arc::new(mw_vfs::mount_install(&install, Vfs::builder().mount(mw_graphs::builtin_source())).ok()?.vfs);
    Some(Loaded { vfs })
}

/// Checks one humanoid section; returns its keys.
#[allow(clippy::too_many_lines, reason = "one assertion list per window")]
fn check_section(set: &mut AnimSet, group: &str, attack: &str, p: &WindowParams) -> AttackKeys {
    let tag = format!("{} {group}@{attack}", set.name);
    let (animation, g, raw) = group_keys(&set.animations, group).unwrap_or_else(|| panic!("{tag}: no group"));
    // The whole group cooked as the bake cooks it: the root at each strike/follow join.
    let whole = cook_clip(&set.skeleton, &animation.source_clip(&g), &mw_anim::clip_rules(&g), &CookSettings::default()).unwrap();
    let keys = AttackKeys::parse(attack, raw.iter().map(|(t, w)| (*t, w.as_str()))).unwrap_or_else(|e| panic!("{tag}: {e}"));
    let sec = g.section(attack).unwrap_or_else(|| panic!("{tag}: mw_anim finds no section"));
    // Against mw_anim's own parse of the same keys.
    assert!(close(keys.start, sec.start), "{tag}: start {} vs {}", keys.start, sec.start);
    assert!(close(keys.follows.iter().map(|f| f.1).fold(0.0, f32::max), sec.stop), "{tag}: last follow stop vs section stop {}", sec.stop);
    let hit = event(&g, mw_anim::events::ATTACK_HIT, attack).unwrap_or_else(|| panic!("{tag}: no hit event")).0;
    assert!(close(keys.hit, hit), "{tag}: hit {} vs {hit}", keys.hit);
    let charge = event(&g, mw_anim::events::ATTACK_CHARGE, attack).unwrap_or_else(|| panic!("{tag}: no charge"));
    assert!(close(keys.min_attack, charge.0) && charge.1.is_some_and(|m| close(keys.max_attack, m)), "{tag}: charge {charge:?}");
    let min_hit = event(&g, mw_anim::events::ATTACK_MIN_HIT, attack).map(|e| e.0);
    assert_eq!(keys.min_hit.is_some(), min_hit.is_some(), "{tag}: min hit");
    for size in FollowSize::ALL {
        let f = event(&g, mw_anim::events::ATTACK_FOLLOW, &format!("{attack} {}", size.word()))
            .or_else(|| event(&g, mw_anim::events::ATTACK_FOLLOW, attack))
            .unwrap_or_else(|| panic!("{tag}: no {} follow", size.word()));
        let k = keys.follow(size);
        assert!(close(k.0, f.0) && f.1.is_some_and(|e| close(k.1, e)), "{tag}: {} follow {k:?} vs {f:?}", size.word());
    }

    // The reference forms cut the same slots.
    let strike = set.cooked(&format!("{group}@{attack}.strike")).unwrap_or_else(|e| panic!("{tag}: {e}"));
    assert!(close(strike.duration, keys.hit - keys.start), "{tag}: strike slot {} s", strike.duration);
    let at_hit = whole.root_at(keys.hit).0;
    for size in FollowSize::ALL {
        let slot = set.cooked(&format!("{group}@{attack}.{}", size.word())).unwrap_or_else(|e| panic!("{tag}: {e}"));
        let (a, b) = keys.follow(size);
        assert!(close(slot.duration, b - a), "{tag}: {} slot {} s vs {}", size.word(), slot.duration, b - a);
        let d = whole.root_at(a).0 - at_hit;
        let jump = d.length();
        println!(
            "attack windows {tag}: {} follow {a:.3}-{b:.3}, root jump at the join {jump:.4} m (planar {:.4}, vertical {:.4})",
            size.word(),
            d.with_y(0.0).length(),
            d.y.abs()
        );
        // Sanity, not a tuned limit: the strike and the follow meet where the original engine jumps between them.
        assert!(jump < JOIN_SANITY_M, "{tag}: root jumps {jump} m from Hit to the {} follow", size.word());

        // The cooked windows equal the keys (move clip time = s from the section start).
        let c = windows::cook_attack(&keys, size, 360.0, p);
        let rel = |t: f32| t - keys.start;
        let len = rel(keys.hit) + (b - a);
        assert!(close(c.length, len), "{tag}: length");
        let hit_from = keys.min_hit.map_or(rel(keys.hit) - p.hit_min_s, rel).min(rel(keys.hit) + p.hit_tail_s - p.hit_min_s);
        assert!(close(c.hit.0, hit_from) && close(c.hit.1, rel(keys.hit) + p.hit_tail_s), "{tag}: hit {:?}", c.hit);
        assert!(matches!(&c.windows[0], WindowDef::Accept(_, t, At::End) if close(*t, rel(keys.min_attack))), "{tag}: accept");
        assert!(matches!(&c.windows[2], WindowDef::Cancel(_, t, At::End) if close(*t, (rel(keys.hit) + p.chain_s).min(len))), "{tag}: chain");
        assert!(matches!(&c.windows[4], WindowDef::Turn(_, _, At::Secs(t)) if close(*t, rel(keys.max_attack))), "{tag}: turn");
        assert!(matches!(&c.windows[5], WindowDef::NoTurn(a, At::Secs(b)) if close(*a, rel(keys.max_attack)) && close(*b, rel(keys.hit))), "{tag}: no turn");
        assert!(matches!(&c.windows[6], WindowDef::Step(_, _, _, a, At::Secs(b)) if close(*a, rel(keys.min_attack)) && close(*b, rel(keys.hit))), "{tag}: step-in (C4w)");
    }
    keys
}

#[test]
fn humanoid_attack_keys_cook_into_windows_and_slots() {
    let Some(l) = load() else { return };
    let male = &HUMANOID_SETS[0];
    let files: Vec<String> = male.animations.iter().map(|f| (*f).to_owned()).collect();
    let mut set = l.set(male.name, male.skeleton, &files).expect("male set loads");
    let p = WindowParams::default();
    let mut n = 0;
    for group in GROUPS {
        for attack in ATTACKS {
            let k = check_section(&mut set, group, attack, &p);
            n += 1;
            // `AN32a` timings (s from the section start) of the one-hand sections.
            let pinned: Option<Pinned> = match (group, attack) {
                ("WeaponOneHand", "slash") => Some((0.333, 0.467, 0.600, 0.800, (1.600, 1.933))),
                ("WeaponOneHand", "chop") => Some((0.133, 0.400, 0.667, 0.800, (1.667, 2.000))),
                ("WeaponOneHand", "thrust") => Some((0.133, 0.267, 0.400, 0.533, (1.600, 1.933))),
                _ => None,
            };
            if let Some((min_a, max_a, min_h, hit, small)) = pinned {
                let r = |t: f32| t - k.start;
                let tag = format!("{group}@{attack}");
                assert!(close(r(k.min_attack), min_a) && close(r(k.max_attack), max_a) && close(r(k.hit), hit), "{tag}: {k:?}");
                assert!(k.min_hit.is_some_and(|m| close(r(m), min_h)), "{tag}: min hit");
                let s = k.follow(FollowSize::Small);
                assert!(close(r(s.0), small.0) && close(r(s.1), small.1), "{tag}: small follow {s:?}");
            }
        }
    }
    assert_eq!(n, 12);
    // One-hand slash, large follow: 0.867-1.133 s (combat-clips.md "Tests").
    let (_, g, raw) = group_keys(&set.animations, "WeaponOneHand").unwrap();
    let k = AttackKeys::parse("slash", raw.iter().map(|(t, w)| (*t, w.as_str()))).unwrap();
    let large = k.follow(FollowSize::Large);
    assert!(close(large.0 - k.start, 0.867) && close(large.1 - k.start, 1.133), "{large:?} in {}", g.name);
}

/// A creature set's files as the bake layers them (`mw_graphs::creature_animations`).
fn creature(l: &Loaded, model: &str, biped: bool) -> Option<AnimSet> {
    let (skel, files) = mw_graphs::creature_animations(model, biped, |p| l.read(p).is_some());
    l.set(model, &skel, &files)
}

#[test]
fn creature_attack_keys_cook_into_windows() {
    let Some(l) = load() else { return };
    let p = WindowParams::default();

    // Keyed: cliffracer Attack1 = Start 0, Hit 0.800, Stop 2.200 (`AN32b`).
    let set = creature(&l, "r\\cliffracer.nif", false).expect("cliffracer loads");
    let (_, _, raw) = group_keys(&set.animations, "Attack1").expect("Attack1");
    let k = CreatureKeys::parse(raw.iter().map(|(t, w)| (*t, w.as_str()))).unwrap();
    let c = windows::cook_creature_attack(&k, 360.0, &p);
    assert!(!c.synthetic_hit);
    assert!(close(c.length, 2.2) && close(c.hit_at, 0.8), "{c:?}");
    assert!(close(c.hit.0, 0.8 - p.hit_min_s) && close(c.hit.1, 0.8 + p.hit_tail_s));

    // No Hit key: every draugr attack strikes at hit_frac of its span.
    let set = creature(&l, "r\\cr_draugr.nif", false).expect("draugr loads");
    for name in ["Attack1", "Attack2", "Attack3"] {
        let (_, _, raw) = group_keys(&set.animations, name).unwrap_or_else(|| panic!("draugr {name}"));
        let k = CreatureKeys::parse(raw.iter().map(|(t, w)| (*t, w.as_str()))).unwrap();
        assert_eq!(k.hit, None, "draugr {name}");
        let c = windows::cook_creature_attack(&k, 360.0, &p);
        assert!(c.synthetic_hit && close(c.hit_at, (k.stop - k.start) * p.creature_hit_frac), "draugr {name}: {c:?}");
    }

    // Weapon biped: the dremora has no Attack1-3; its weapon groups cook the humanoid windows.
    let mut set = creature(&l, "r\\dremora.nif", true).expect("dremora loads");
    assert!(group_keys(&set.animations, "Attack1").is_none(), "dremora has no creature attacks");
    for attack in ATTACKS {
        check_section(&mut set, "WeaponOneHand", attack, &p);
    }
}

/// C4 on the real data: every attack slot of the sword sheet is a game-clip slot whose Morrowind part cooks on the male
/// set, the strike clips carry the keys the game re-cooks the sheet from (`mw_player_bevy::combat::strike_keys`: the
/// `attack.charge` window, `Min Hit`, `Hit` or the clip's end), that cook touches every attack move and gives the sheet's
/// authored windows (the RON = this install's keys), and the cooked sheet compiles with every move.
#[test]
fn the_sword_sheet_plays_morrowind_swings_cooked_from_their_keys() {
    use mw_anim::events::{ATTACK_CHARGE, ATTACK_HIT, ATTACK_MIN_HIT};
    let Some(l) = load() else { return };
    let male = &HUMANOID_SETS[0];
    let files: Vec<String> = male.animations.iter().map(|f| (*f).to_owned()).collect();
    let mut set = l.set(male.name, male.skeleton, &files).expect("male set loads");
    let (refs, _) = mw_graphs::sources::SourcesManifest::builtin().graph_clips("humanoid");
    let mut clips: Vec<(String, Arc<sf_anim::Clip>)> = Vec::new();
    for slot in mw_combat::sheet_slots(&mw_combat::SWORD_1H).unwrap().into_iter().filter(|s| s.starts_with("attack.")) {
        let r = &refs.iter().find(|(n, _)| *n == slot).unwrap_or_else(|| panic!("{slot}: not a graph clip")).1;
        assert!(r.source.starts_with("WeaponOneHand@"), "{slot}: plays {} (a Morrowind swing only)", r.source);
        let clip = set.cooked(&r.source).unwrap_or_else(|e| panic!("{slot} ({}): {e}", r.source));
        println!("C4 {slot}: {} {:.3} s, {} events", r.source, clip.duration, clip.events.len());
        clips.push((slot, clip));
    }
    assert_eq!(clips.len(), 8, "three strikes, three small follows, two medium");
    let clip = |s: &str| clips.iter().find(|(n, _)| n == s).map(|(_, c)| c.clone());
    let keys_of = |slot: &str| {
        let strike = clip(slot)?;
        let charge = strike.events.iter().find(|e| e.name == ATTACK_CHARGE)?;
        let at = |name: &str| strike.events.iter().find(|e| e.name == name && e.payload == charge.payload).map(|e| e.time);
        let lens = FollowSize::ALL.map(|size| clip(&windows::follow_slot(slot, size)).map(|c| c.duration));
        AttackKeys::from_strike(charge.time, charge.end?, at(ATTACK_MIN_HIT), at(ATTACK_HIT).unwrap_or(strike.duration), lens).ok()
    };
    let authored = mw_combat::parse_sheet(&mw_combat::SWORD_1H).unwrap();
    let mut def = authored.clone();
    let cooked = windows::cook_sheet(&mut def, &keys_of, &WindowParams::default());
    assert_eq!(cooked, ["heavy1", "heavy2", "light1", "light2", "light3"], "every attack cooks from its clip's keys");
    for name in &cooked {
        let (a, c) = (&authored.moves[name], &def.moves[name]);
        let secs = |w: &WindowDef| match w {
            WindowDef::Accept(_, t, e) | WindowDef::Cancel(_, t, e) | WindowDef::Turn(_, t, e) | WindowDef::NoTurn(t, e) | WindowDef::Step(_, _, _, t, e) => {
                (*t, if let At::Secs(s) = e { *s } else { -1.0 })
            }
        };
        // Turn's first number is its rate; compare the times only. Key times are frames at 1/30 s, the RON rounds to ms.
        for (x, y) in a.windows.iter().zip(&c.windows) {
            let ((t0, e0), (t1, e1)) = (secs(x), secs(y));
            assert!((t0 - t1).abs() < 2e-3 && (e0 - e1).abs() < 2e-3, "{name}: authored {x:?} vs the install's {y:?}");
        }
        let (ha, hc) = (windows::hit_window(&a.hits[0]), windows::hit_window(&c.hits[0]));
        assert!((ha.0 - hc.0).abs() < 2e-3 && ha.1.zip(hc.1).is_some_and(|(x, y)| (x - y).abs() < 2e-3), "{name}: hit {ha:?} vs {hc:?}");
    }
    let len = |s: &str| clip(s).map(|c| c.duration).or(Some(0.5));
    let sheet = sf_combat::compile(&def, &len).expect("the cooked sheet compiles");
    for name in ["light1", "light2", "light3", "heavy1", "heavy2"] {
        let spec = &sheet.moves.moves[&sheet.rule_key(name)];
        println!("C4 {name}: {:.3} s, hit {:.3}-{:.3} s (move time)", spec.length.secs(), spec.hits[0].start.secs(), spec.hits[0].end.secs());
    }
}

/// C6f on the real data (combat-adapter.md "Creatures (C6f)", "Creature fighters: design"): the creature template cut
/// to vanilla rigs and cooked from each `AttackN` group's own keys and root travel, as `mw_player_bevy::creature_fighters`
/// builds it at promotion. The kagouti keeps its three attacks, compiles, and its one charged lunge is `Attack1` (0.97 m,
/// the `AN32b` survey; `Attack3`'s 0.81 m is over the threshold too, but one lunge per sheet); the draugr's attacks have no
/// `Hit` key (synthesised, noted); travels are printed.
#[test]
#[ignore = "needs Morrowind data"]
fn vanilla_creature_rigs_build_their_sheets() {
    use mw_combat::creature::{LUNGE_M, build_rig_sheet, generate_tactics};
    use sf_combat::tokens::TokenKind;
    let Some(l) = load() else { return };
    let p = WindowParams::default();
    let template = sf_combat::SheetDef::from_ron(&mw_combat::CREATURE_SHEET).expect("the template parses");
    for (model, id, attacks, charged) in [("r\\LeastKagouti.NIF", "kagouti", 3, Some("attack1")), ("r\\cr_draugr.nif", "draugr", 3, None)] {
        let set = creature(&l, model, false).unwrap_or_else(|| panic!("{model} loads"));
        let cooked = |name: &str| -> Option<(CreatureKeys, sf_anim::Clip)> {
            let (animation, g, raw) = group_keys(&set.animations, name)?;
            let keys = CreatureKeys::parse(raw.iter().map(|(t, w)| (*t, w.as_str()))).ok()?;
            let clip = cook_clip(&set.skeleton, &animation.source_clip(&g), &mw_anim::clip_rules(&g), &CookSettings::default()).ok()?;
            Some((keys, clip))
        };
        let attack = |name: &str, turn: f32| {
            let (keys, clip) = cooked(name)?;
            let at = keys.hit.unwrap_or(keys.stop * p.creature_hit_frac) - keys.start;
            let travel = clip.root_at(at).0 - clip.root_at(0.0).0;
            Some(mw_combat::creature::cook_attack_clip(&keys, travel.x.hypot(travel.z), turn, &p))
        };
        let has = |name: &str| group_keys(&set.animations, name).is_some();
        let rs = build_rig_sheet(&template, id, &has, &attack);
        eprintln!("{id}: {:?} notes {:?}", rs.moves, rs.notes);
        assert_eq!(rs.moves.len(), attacks, "{id}: {:?}", rs.notes);
        let len = |slot: &str| rs.bound.iter().find(|(s, _)| s == slot).and_then(|(_, c)| cooked(c)).map(|(_, c)| c.duration);
        let sheet = sf_combat::compile(&rs.def, &len).unwrap_or_else(|e| panic!("{id}: {e:?}"));
        assert!(rs.moves.iter().all(|m| sheet.moves.moves.contains_key(&sheet.rule_key(&m.key))), "{id}: every attack compiles");
        let t = generate_tactics(id, &rs.moves, LUNGE_M.default_value());
        let lunges: Vec<_> = t.rows.iter().filter(|r| r.token == Some(TokenKind::Charged)).map(|r| r.mov.as_str()).collect();
        assert_eq!(lunges.first().copied(), charged, "{id}: {:?}", rs.moves);
        if id == "draugr" {
            assert_eq!(rs.notes.iter().filter(|n| n.contains("no Hit key")).count(), 3, "{:?}", rs.notes);
        }
    }
}
