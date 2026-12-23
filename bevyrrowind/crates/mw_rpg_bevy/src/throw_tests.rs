//! Throwing weapons on the same rig: `flung_stick` (2-4, so 8 for a full throw), itself what flies.

use bevy_camera::visibility::Visibility;
use mw_actors_bevy::held::EquippedHeld;
use mw_game_core::player::PlayerAvatar;
use mw_rpg::MwSlot;
use sf_character::Readiness;
use sf_character_bevy::{CharacterReadiness, HeldProp, HeldProps};

use super::*;
use crate::shot_look::LeftHand;

const STICK: &str = "flung_stick";

fn in_hand(item: &str) -> HeldItem {
    HeldItem { item: RecordId::new(item), model: sf_vfs::VfsPath::new("a.nif").unwrap(), hand: Hand::Main, drawn: None, sheathed: None, light: None }
}

/// What `mw_actors_bevy::held` does with models: the avatar shows what the inventory's hands hold.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn show_held(mut avatars: Query<(&EquippedHeld, &mut Character), Changed<EquippedHeld>>) {
    for (held, mut character) in &mut avatars {
        if let Character::Record { state, .. } = &mut *character {
            state.held = Some(held.0.iter().map(|id| in_hand(id)).collect());
        }
    }
}

fn avatar(rig: &Rig) -> Entity {
    let children = rig.app.world().get::<Children>(rig.body).unwrap();
    children.iter().find(|c| rig.app.world().get::<Character>(*c).is_some()).unwrap()
}

impl Rig {
    /// 3 sticks in the hand, out, and nothing else owned.
    fn throwing(on: bool) -> Self {
        let mut rig = Self::armed(STICK, on, STICK, |app, _| _ = app.add_systems(Update, show_held));
        let avatar = avatar(&rig);
        rig.app.world_mut().entity_mut(avatar).insert(PlayerAvatar);
        rig.ticks(3);
        assert_eq!(rig.hand(), Some((STICK.to_owned(), 3)));
        rig
    }

    /// The stack in the main hand.
    fn hand(&self) -> Option<(String, u32)> {
        let loadout = &self.app.world().resource::<Rpg>().state.pc.loadout;
        let stack = loadout.inventory().get(loadout.slot(MwSlot::CarriedRight.id())?)?;
        Some((stack.item.as_str().to_owned(), stack.count))
    }

    fn give(&mut self, item: &str, count: u32) {
        let add = RpgCommand::AddItem { holder: Holder::Player(PlayerId::HOST), item: RecordId::new(item), count, attrs: Attrs::new() };
        self.app.world_mut().resource_mut::<Rpg>().state.pc.apply(add).unwrap();
    }

    fn equip(&mut self, item: &str) {
        let stack = self.app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks().iter().find(|s| s.item.as_str() == item).unwrap().id;
        self.app.world_mut().write_message(UseItemRequest { player: PlayerId::HOST, stack, slot: None });
        self.ticks(3);
    }

    fn mov(&self) -> RuleKey {
        self.app.world().get::<ActionCharacter>(self.body).unwrap().state.mov
    }

    fn button(&mut self, down: bool) {
        let mut input = self.app.world_mut().get_mut::<PlayerInput>(self.body).unwrap();
        if down { input.sampler.press(ActionClass::Light) } else { input.sampler.release(ActionClass::Light) }
    }
}

/// 3, 2, 1, bare hands: a full throw each, worth its range twice. After the last the default class plays, no draw starts, no
/// word is said, and the next press is a fist's.
#[test]
fn three_throws_empty_the_hand_and_leave_it_bare() {
    let mut rig = Rig::throwing(true);
    let (thrown, idle) = (rig.moveset(), rig.mov());
    for (n, left) in [(1.0, Some(2)), (2.0, Some(1)), (3.0, None)] {
        rig.draw(30);
        assert_eq!((rig.flying(), rig.hand().map(|h| h.1)), (1, left));
        // The settings of a thrown weapon, full: 1000 units/s, less what it dropped since. A bow's arrow goes 3000.
        let vel = rig.app.world().resource::<Projectiles>().0.iter().next().unwrap().1.vel;
        assert!((vel.with_y(0.0).length() - mw_world::convert::meters(1000.0)).abs() < 0.05, "{vel}");
        rig.ticks(120);
        assert_eq!((rig.flying(), rig.mov()), (0, idle));
        assert!((rig.lost() - 8.0 * n).abs() < 1e-3, "{}", rig.lost());
        assert_eq!(rig.moveset() == thrown, left.is_some());
    }
    let world = rig.app.world();
    assert_eq!((world.get::<EquippedHeld>(avatar(&rig)).unwrap().0.len(), rig.left()), (0, 0));
    let bare = Rig::throwing(false).moveset();
    assert_eq!(rig.moveset(), bare);
    rig.button(true);
    rig.ticks(2);
    assert_ne!(rig.mov(), idle, "bare hands strike");
    rig.button(false);
    rig.ticks(120);
    assert_eq!((rig.flying(), rig.mov(), rig.toasts()), (0, idle, 0));
}

/// The button hammered or held through the last throw: nothing is thrown out of the empty hand, nothing is said.
#[test]
fn a_press_during_the_last_throw_throws_nothing() {
    let mut rig = Rig::throwing(true);
    for _ in 0..2 {
        rig.draw(30);
        rig.ticks(120);
    }
    rig.draw(30);
    assert_eq!((rig.flying(), rig.hand()), (1, None));
    for _ in 0..40 {
        rig.button(true);
        rig.ticks(1);
        rig.button(false);
        rig.ticks(1);
        assert!(rig.flying() <= 1);
    }
    rig.ticks(120);
    assert_eq!((rig.flying(), rig.left(), rig.toasts()), (0, 0, 0));
}

/// Another stack of the same weapon stays where it is: the hand is bare after the last piece of the one it held.
#[test]
fn the_same_weapon_elsewhere_in_the_pack_is_not_drawn_on() {
    let mut rig = Rig::throwing(true);
    let held = rig.app.world().resource::<Rpg>().state.pc.loadout.slot(MwSlot::CarriedRight.id()).unwrap();
    rig.app.world_mut().resource_mut::<Rpg>().state.pc.loadout.split(held, 2).unwrap();
    assert_eq!(rig.hand(), Some((STICK.to_owned(), 1)));
    rig.draw(30);
    rig.ticks(120);
    assert_eq!((rig.hand(), rig.left()), (None, 2));
}

/// A click over in one tick throws one piece, at the least draw: half way from 2 to 4, twice.
#[test]
fn a_click_throws_one_piece_at_the_least_draw() {
    let mut rig = Rig::throwing(true);
    assert_eq!(click(&mut rig, 1), 1);
    rig.ticks(120);
    assert_eq!((rig.flying(), rig.hand()), (0, Some((STICK.to_owned(), 2))));
    // Let go of at 8 ticks, 0.1333 s, a hair past the least draw of 0.133 s.
    let strength = 0.5 + 0.5 * (8.0 / 60.0 - 0.133) / (0.2 - 0.133);
    assert!((rig.lost() - 2.0 * (2.0 + 2.0 * strength)).abs() < 1e-3, "{}", rig.lost());
}

/// A dodge out of the draw, or a menu over it, keeps the piece; the next click throws.
#[test]
fn a_draw_broken_off_keeps_the_piece() {
    for dodged in [false, true] {
        let mut rig = Rig::throwing(true);
        let idle = rig.mov();
        rig.button(true);
        rig.ticks(60);
        assert_ne!(rig.mov(), idle, "drawn as long as it is held");
        {
            let mut input = rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap();
            if dodged {
                input.sampler.press(ActionClass::Dodge);
            } else {
                input.sampler.lose(ActionClass::Light);
            }
        }
        rig.ticks(2);
        rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap().sampler.release(ActionClass::Dodge);
        rig.button(false);
        rig.ticks(150);
        assert_eq!((rig.flying(), rig.left(), rig.lost()), (0, 3, 0.0), "dodged {dodged}");
        assert_eq!(click(&mut rig, 1), 1);
    }
}

/// Another weapon equipped in the middle of a draw, thrown or not, does not fly out of the old one's throw, nor does the old one.
#[test]
fn a_weapon_swapped_in_during_the_draw_is_not_thrown() {
    for other in ["other_flung_stick", "bent_stick"] {
        let mut rig = Rig::throwing(true);
        rig.give(other, 2);
        rig.button(true);
        rig.ticks(20);
        rig.equip(other);
        rig.button(false);
        rig.ticks(120);
        assert_eq!((rig.flying(), rig.left(), rig.lost()), (0, 5, 0.0), "{other}");
        assert_eq!(rig.hand().map(|h| h.0), Some(other.to_owned()));
    }
}

/// Off: it swings as it always did and stays in the hand.
#[test]
fn with_the_switch_off_it_is_swung() {
    let thrown = Rig::throwing(true).moveset();
    let mut rig = Rig::throwing(false);
    assert_ne!(rig.moveset(), thrown);
    rig.draw(30);
    rig.ticks(120);
    assert_eq!((rig.flying(), rig.left(), rig.lost(), rig.toasts()), (0, 3, 0.0, 0));
}

/// The hand is empty from the release to the end of the throw, and full while drawing and after.
#[test]
fn the_hand_shows_nothing_until_the_throw_has_ended() {
    let mut rig = Rig::throwing(true);
    let idle = rig.mov();
    let avatar = avatar(&rig);
    let prop = rig.app.world_mut().spawn(Visibility::Inherited).id();
    let mut props = HeldProps::default();
    props.props.push(HeldProp::unmounted(in_hand(STICK), prop));
    rig.app.world_mut().entity_mut(avatar).insert((props, CharacterReadiness(Readiness::Drawn)));
    let shown = |rig: &Rig| *rig.app.world().get::<Visibility>(prop).unwrap();
    rig.button(true);
    rig.ticks(30);
    assert_eq!(shown(&rig), Visibility::Inherited);
    rig.button(false);
    let mut hidden = 0;
    for _ in 0..150 {
        rig.ticks(1);
        let gone = rig.left() == 2 && rig.mov() != idle;
        assert_eq!(shown(&rig), if gone { Visibility::Hidden } else { Visibility::Inherited });
        hidden += usize::from(gone);
    }
    assert!(hidden > 10, "{hidden}");
    assert!(rig.app.world().get::<LeftHand>(rig.body).is_none());
}
