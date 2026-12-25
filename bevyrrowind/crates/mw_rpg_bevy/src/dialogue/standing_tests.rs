//! How much the speaker likes the player, as the window shows it ([`Rpg::standing`]). Made-up records and sheets.
use mw_rpg::{MwSheets, MwView, NoSheets};
use sf_rpg::ActorKey;
use sf_rpg::service::{ServiceRequest, Side};
use sf_rpg_ui::{ActionId, DialogueRequest, DialogueView, Standing};

use super::services::tests::{MERCHANT, SELLER, host, open_barter, request, stack_of, test_sheets};
use super::{PERSUASION_ACTION, Rpg, Talk, View};

/// A host whose row went off and on again, talking to the merchant (record disposition 50, both of Personality 50).
fn talking(sheets: &dyn MwSheets) -> (Rpg, Talk, DialogueView) {
    let (mut rpg, talk, mut view) = host(None, MERCHANT, sheets);
    assert!(view.standing().is_some(), "on in the game (owner, 2026-12-25)");
    rpg.show_standing = false;
    rpg.refresh_actions(&talk, &mut view, sheets);
    assert_eq!(view.standing(), None, "switched off");
    rpg.show_standing = true;
    rpg.refresh_actions(&talk, &mut view, sheets);
    (rpg, talk, view)
}

/// What the lines' disposition filters and the barter terms read.
#[allow(clippy::unnecessary_wraps, reason = "compared with the view's own Option")]
fn ruled(rpg: &Rpg, talk: &Talk, sheets: &dyn MwSheets) -> Option<Standing> {
    let v = View { c: &rpg.content, s: &rpg.state, g: &rpg.script_locals, sheets };
    Some(Standing::new(MwView::disposition(&v, talk.session.ctx()), 100))
}

fn press(option: &str) -> DialogueRequest {
    DialogueRequest::Action { action: ActionId::new(PERSUASION_ACTION), option: Some(ActionId::new(option)) }
}

fn set_base(rpg: &mut Rpg, key: ActorKey, base: i32) {
    let record = rpg.content.actors[&key].base_disposition;
    rpg.state.npcs.set(key, record, base);
}

#[test]
fn the_standing_is_what_the_rules_read() {
    let sheets = test_sheets();
    let (mut rpg, talk, mut view) = talking(&sheets);
    for base in [-60, 0, 35, 50, 80, 250] {
        set_base(&mut rpg, MERCHANT, base);
        rpg.refresh_actions(&talk, &mut view, &sheets);
        assert_eq!(view.standing(), ruled(&rpg, &talk, &sheets), "base {base}");
    }
    // A frame that changes nothing redraws nothing.
    let version = view.version();
    rpg.refresh_actions(&talk, &mut view, &sheets);
    assert_eq!(view.version(), version);
    rpg.show_standing = false;
    rpg.refresh_actions(&talk, &mut view, &sheets);
    assert_eq!(view.standing(), None);
}

/// Admire and a bribe, through the window's own request: the number has moved when the request returns.
#[test]
fn admire_moves_the_standing_at_once() {
    let sheets = test_sheets();
    for option in ["admire", "bribe10"] {
        let mut moved = 0;
        for tick in 0..20 {
            let (mut rpg, mut talk, mut view) = talking(&sheets);
            let before = view.standing();
            rpg.request_at(&mut talk, &mut view, &press(option), &sheets, tick);
            assert_eq!(talk.persuasion.attempts, 1);
            assert_eq!(view.standing(), ruled(&rpg, &talk, &sheets), "{option} at {tick}");
            moved += u32::from(view.standing() != before);
        }
        assert!(moved > 0, "{option} never moved it");
    }
}

/// Buys the merchant's bottle at the asked price; `host_trade` refreshes right after each request too.
fn buy_a_bottle(rpg: &mut Rpg, talk: &mut Talk, view: &mut DialogueView, sheets: &dyn MwSheets) {
    let session = open_barter(rpg, talk, view, sheets);
    let stack = stack_of(rpg, SELLER, "misc_bottle");
    let stage = ServiceRequest::Stage { session, side: Side::Buy, source: SELLER, stack, count: 1 };
    request(rpg, talk, view, &stage, sheets);
    request(rpg, talk, view, &ServiceRequest::Accept { session }, sheets);
    rpg.refresh_actions(talk, view, sheets);
}

#[test]
fn a_good_deal_moves_it() {
    let sheets = test_sheets();
    let (mut rpg, mut talk, mut view) = talking(&sheets);
    let before = view.standing().unwrap().value();
    buy_a_bottle(&mut rpg, &mut talk, &mut view, &sheets);
    assert_eq!(view.standing().map(Standing::value), Some(before + 1));
    assert_eq!(view.standing(), ruled(&rpg, &talk, &sheets));
}

#[test]
fn a_creature_shows_none() {
    let (mut rpg, talk, mut view) = talking(&NoSheets);
    assert!(view.standing().is_some());
    rpg.content.actors.get_mut(&MERCHANT).unwrap().facts.npc = false;
    rpg.refresh_actions(&talk, &mut view, &NoSheets);
    assert_eq!(view.standing(), None);
}

/// The next talk opens on what lasts: a deal's point is gone, what Admire left on the merchant is there.
#[test]
fn goodbye_keeps_only_the_lasting_part() {
    let sheets = test_sheets();
    let again = |rpg: &mut Rpg, mut talk: Talk, mut view: DialogueView| {
        rpg.request(&mut talk, &mut view, &DialogueRequest::Goodbye, &sheets);
        let (talk, view) = rpg.open(MERCHANT, &sheets).unwrap();
        assert_eq!(view.standing(), ruled(rpg, &talk, &sheets));
        view.standing()
    };
    let (mut rpg, mut talk, mut view) = talking(&sheets);
    let start = view.standing();
    buy_a_bottle(&mut rpg, &mut talk, &mut view, &sheets);
    assert_ne!(view.standing(), start);
    assert_eq!(again(&mut rpg, talk, view), start, "a deal is forgotten");
    let lasted = (0..20).any(|tick| {
        let (mut rpg, mut talk, mut view) = talking(&sheets);
        rpg.request_at(&mut talk, &mut view, &press("admire"), &sheets, tick);
        again(&mut rpg, talk, view) != start
    });
    assert!(lasted, "Admire leaves something");
}
