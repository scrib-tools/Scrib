//! DQ-15a over the real install (skips without one): every INFO result and script that calls a
//! crime function or `ShowMap` compiles and runs those calls (no unhandled report), no `ShowMap`
//! has an empty prefix, and the results that read `GetPCCrimeLevel` after a crime call (the
//! same-run read-back gap of dialogue-crime-hooks.md) are counted.

use std::collections::HashMap;

use mw_script::{FunctionTable, ScriptSet};
use sf_records::RecordId;
use sf_rpg::{ActorKey, CharacterRpg, ConversationCtx, PlayerId, WorldRpg};
use tes3::esp::{DialogueInfo, GlobalValue, GlobalVariable, Script};

use crate::runner::WorldEnv;
use crate::{GameOp, GlobalNumber, MwResults, MwWorld, ResultCall, ResultReport, ResultRunner, ResultState, ScriptVar, Target};

/// The five functions, lowercase (`payfine` also finds `payfinethief`).
const NAMES: [&str; 5] = ["payfine", "payfinethief", "gotojail", "getpcinjail", "showmap"];

/// The install's globals; no script variables, no world-held items.
struct InstallWorld {
    globals: HashMap<RecordId, GlobalNumber>,
}

impl MwWorld for InstallWorld {
    fn global(&self, name: &RecordId) -> Option<GlobalNumber> {
        self.globals.get(name).copied()
    }
    fn var(&self, _: &ConversationCtx, _: &Target, _: &RecordId) -> Option<ScriptVar> {
        None
    }
    fn item_count(&self, _: &ConversationCtx, _: &Target, _: &RecordId) -> u64 {
        0
    }
}

fn calls_one(text: &str) -> bool {
    let t = text.to_ascii_lowercase();
    NAMES.iter().any(|n| t.contains(n))
}

/// A `ShowMap` whose argument is missing or `""`.
fn empty_show_map(text: &str) -> bool {
    text.lines().any(|line| {
        let l = line.trim().to_ascii_lowercase();
        l.strip_prefix("showmap").is_some_and(|rest| {
            let rest = rest.trim_start_matches([' ', '\t', ',']).trim();
            rest.is_empty() || rest.starts_with("\"\"")
        })
    })
}

/// `GetPCCrimeLevel` read after a `PayFine*` / `GoToJail` in the same text.
fn reads_bounty_after_settling(text: &str) -> bool {
    let t = text.to_ascii_lowercase();
    let first = ["payfine", "gotojail"].iter().filter_map(|n| t.find(n)).min();
    first.is_some_and(|at| t[at..].contains("getpccrimelevel"))
}

#[test]
fn real_install_crime_calls_compile_and_run() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).expect("mount").vfs;
    let content = mw_records::load(&vfs, &install.game_files()).expect("records");
    let records = &content.db;
    let globals = records
        .iter::<GlobalVariable>()
        .map(|(gid, g)| {
            let v = match g.value {
                GlobalValue::Float(f) => GlobalNumber::Float(f),
                GlobalValue::Long(l) => GlobalNumber::Int(l),
                GlobalValue::Short(s) => GlobalNumber::Int(i32::from(s)),
            };
            (gid.clone(), v)
        })
        .collect();
    let env = InstallWorld { globals };
    let (world, player) = (WorldRpg::default(), CharacterRpg::default());
    let ctx = ConversationCtx { player: PlayerId::HOST, speaker: ActorKey(1), speaker_base: RecordId::new("guard"), choice: None };
    let mut results = MwResults::new();
    let (topic, mut infos, mut crime_ops, mut maps, mut bounty_reads, mut empty) =
        (RecordId::new("crime"), 0, 0, 0, Vec::new(), Vec::new());
    for (key, info) in records.iter::<DialogueInfo>() {
        if !calls_one(&info.script_text) {
            continue;
        }
        infos += 1;
        if empty_show_map(&info.script_text) {
            empty.push(key.clone());
        }
        if reads_bounty_after_settling(&info.script_text) {
            bounty_reads.push(key.clone());
        }
        let state = ResultState { world: &world, player: &player, env: &env };
        let call = ResultCall { ctx: &ctx, topic: &topic, response: key, script: &info.script_text };
        for op in results.runner(state).run(call).unwrap_or_default() {
            match op {
                GameOp::Crime(_) => crime_ops += 1,
                GameOp::ShowMap { .. } => maps += 1,
                _ => {}
            }
        }
    }
    let reports = results.drain_reports();
    let ours = |name: &str| NAMES.iter().any(|n| name.eq_ignore_ascii_case(n));
    let bad: Vec<&ResultReport> = reports
        .iter()
        .filter(|r| match r {
            ResultReport::Unhandled(name) => ours(name),
            ResultReport::Inert { reason, .. } => NAMES.iter().any(|n| reason.to_ascii_lowercase().contains(n)),
            ResultReport::EmptyShowMap => true,
            ResultReport::UnknownVariable(_) | ResultReport::NamesNothing { .. } => false,
        })
        .collect();
    assert_eq!(bad, Vec::<&ResultReport>::new(), "results: our functions run, no empty ShowMap");

    let (mut set, mut scripts) = (ScriptSet::default(), 0);
    for (sid, script) in records.iter::<Script>() {
        if !calls_one(&script.text) {
            continue;
        }
        scripts += 1;
        if empty_show_map(&script.text) {
            empty.push(sid.clone());
        }
        assert!(set.parse_insert(sid.as_str(), &script.text, FunctionTable::vanilla(), &WorldEnv(&env)), "{sid} inert");
    }
    assert_eq!(empty, Vec::<RecordId>::new(), "no ShowMap with an empty prefix in the install");
    eprintln!(
        "DQ-15a: {infos} INFO results and {scripts} scripts call a crime function or ShowMap; first-pass runs gave \
         {crime_ops} crime ops and {maps} ShowMap ops; {} results read GetPCCrimeLevel after settling: {bounty_reads:?}",
        bounty_reads.len()
    );
    assert!(infos > 0 && crime_ops > 0, "the guards' pay and jail results reach the crime ops");
}
