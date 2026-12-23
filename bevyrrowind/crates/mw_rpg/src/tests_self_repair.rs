//! The player's own repairs (RP1), exact.

use mw_stats::MwGmst;

use crate::self_repair::{Attempt, Mender, attempt, mended};

/// 0.1 x 40 + 0.1 x 60 + 30 = 40.
const FRESH: Mender = Mender { strength: 40.0, luck: 60.0, armorer: 30.0, fatigue_term: 1.0 };

fn with(who: &Mender, quality: f32, roll: u32) -> Attempt {
    attempt(who, quality, MwGmst::vanilla().repair_amount_mult, roll)
}

#[test]
fn the_roll_decides_and_gives_the_points() {
    assert_eq!(with(&FRESH, 0.5, 40), Attempt::Mended(60), "3 x 0.5 x 40; equal still succeeds");
    assert_eq!(with(&FRESH, 0.5, 41), Attempt::Failed);
    assert_eq!(with(&FRESH, 0.5, 13), Attempt::Mended(19), "19.5, cut");
    assert_eq!(with(&FRESH, 2.0, 13), Attempt::Mended(78), "a better tool mends more");
    assert_eq!((mended(10, 100, 19), mended(10, 100, 90), mended(10, 100, 200)), (Some(29), None, None));
}

#[test]
fn a_success_mends_at_least_one() {
    assert_eq!(with(&FRESH, 0.5, 0), Attempt::Mended(1));
    assert_eq!(with(&FRESH, 0.0, 40), Attempt::Mended(1));
}

#[test]
fn tired_hands_fail_more() {
    let good = |who: &Mender| (0..100).filter(|r| with(who, 1.0, *r) != Attempt::Failed).count();
    let tired = Mender { fatigue_term: 0.75, ..FRESH };
    assert_eq!((good(&FRESH), good(&tired)), (41, 31));
}

/// The defaults here are the installed game's, and its tools are as the rules expect.
#[test]
#[ignore = "needs Morrowind.esm"]
fn real_install_the_repair_numbers_and_words() {
    use tes3::esp::{GameSetting, GameSettingValue, RepairItem};
    let (install, _) = mw_install::MorrowindInstall::detect(None).expect("a Morrowind install");
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).expect("mount").vfs;
    let db = mw_records::load(&vfs, &install.game_files()).expect("records").db;
    let (g, missing) = MwGmst::from_db(&db);
    assert!(!missing.iter().any(|n| n == "fRepairAmountMult"), "{missing:?}");
    assert_eq!(g.repair_amount_mult.to_bits(), MwGmst::vanilla().repair_amount_mult.to_bits(), "{}", g.repair_amount_mult);
    for word in ["sInventoryMessage2", "sRepairSuccess", "sRepairFailed", "sNotifyMessage51", "sUses", "sQuality"] {
        let text = db.get::<GameSetting>(&sf_records::RecordId::new(word)).map(|g| &g.value);
        eprintln!("{word}: {text:?}");
        assert!(matches!(text, Some(GameSettingValue::String(s)) if !s.is_empty()), "{word}");
    }
    let tools: Vec<_> = db.iter::<RepairItem>().map(|(id, r)| (id.as_str().to_owned(), r.data.uses, r.data.quality)).collect();
    eprintln!("{tools:?}");
    assert!(!tools.is_empty() && tools.iter().all(|(_, uses, quality)| *uses > 0 && *quality > 0.0), "{tools:?}");
}
