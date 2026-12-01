//! The open chord, Esc, the pad's L3+R3 and the quick keys.

use bevy_ecs::prelude::*;
use bevy_input::gamepad::{Gamepad, GamepadButton};
use bevy_input::keyboard::KeyCode;
use bevy_input::ButtonInput;
use sf_scenekit::Chord;
use sf_tunables_bevy::Tunables;

use crate::{ActiveKit, KitPanel, press, set_open};

/// A chord's key name (`sf_scenekit::Chord::key`) as a key code: the keys a dev chord may use.
pub fn key_code(name: &str) -> Option<KeyCode> {
    Some(match name {
        "backspace" => KeyCode::Backspace,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "insert" => KeyCode::Insert,
        "delete" => KeyCode::Delete,
        "pageup" => KeyCode::PageUp,
        "pagedown" => KeyCode::PageDown,
        "f1" => KeyCode::F1,
        "f2" => KeyCode::F2,
        "f3" => KeyCode::F3,
        "f4" => KeyCode::F4,
        "f5" => KeyCode::F5,
        "f6" => KeyCode::F6,
        "f7" => KeyCode::F7,
        "f8" => KeyCode::F8,
        "f9" => KeyCode::F9,
        "f10" => KeyCode::F10,
        "f11" => KeyCode::F11,
        "f12" => KeyCode::F12,
        _ => return None,
    })
}

/// The open chord now (`scenekit.open_key`; its default when the text does not parse).
pub fn chord(world: &World) -> (Chord, KeyCode) {
    let default = || Chord::parse(sf_scenekit::OPEN_KEY.default_value()).expect("the default chord parses");
    let text = world.get_resource::<Tunables>().and_then(|t| t.id_of(&sf_scenekit::OPEN_KEY).ok().map(|id| t.read(id).to_owned()));
    let parsed = text.as_deref().and_then(Chord::parse).and_then(|c| key_code(&c.key).map(|k| (c, k)));
    parsed.unwrap_or_else(|| {
        let c = default();
        let k = key_code(&c.key).expect("the default key maps");
        (c, k)
    })
}

/// The digit keys of `Alt+1..9`.
const DIGITS: [KeyCode; 9] =
    [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9];

/// Opens / closes on the chord or L3+R3, closes on Esc (and takes the Esc press, so the game's menu
/// does not open with it), fires a quick key's row while the panel is closed.
pub(crate) fn keys(world: &mut World) {
    let (chord, code) = chord(world);
    let open = world.resource::<KitPanel>().open;
    let Some(keys) = world.get_resource::<ButtonInput<KeyCode>>() else { return };
    let held = |a: KeyCode, b: KeyCode| keys.pressed(a) || keys.pressed(b);
    let (ctrl, alt, shift) = (held(KeyCode::ControlLeft, KeyCode::ControlRight), held(KeyCode::AltLeft, KeyCode::AltRight), held(KeyCode::ShiftLeft, KeyCode::ShiftRight));
    let chord_hit = keys.just_pressed(code) && ctrl == chord.ctrl && alt == chord.alt && shift == chord.shift;
    let esc = open && keys.just_pressed(KeyCode::Escape);
    let digit = (alt && !ctrl && !open).then(|| DIGITS.iter().position(|k| keys.just_pressed(*k))).flatten();
    let mut pads = world.query::<&Gamepad>();
    let pad_hit = pads.iter(world).any(|g| {
        let (l, r) = (GamepadButton::LeftThumb, GamepadButton::RightThumb);
        g.pressed(l) && g.pressed(r) && (g.just_pressed(l) || g.just_pressed(r))
    });
    if esc && let Some(mut keys) = world.get_resource_mut::<ButtonInput<KeyCode>>() {
        keys.clear_just_pressed(KeyCode::Escape);
    }
    if chord_hit || pad_hit || esc {
        set_open(world, !open);
    }
    if let Some(i) = digit {
        #[allow(clippy::cast_possible_truncation)]
        let wanted = i as u8 + 1;
        let row = world.get_resource::<ActiveKit>().and_then(|k| k.kit.quick_keys().into_iter().find(|(q, _)| q.digit() == wanted).map(|(_, r)| r.id().to_owned()));
        if let Some(row) = row
            && let Err(e) = press(world, &row, None)
        {
            bevy_log::warn!("[kit] Alt+{wanted}: {e}");
        }
    }
}
