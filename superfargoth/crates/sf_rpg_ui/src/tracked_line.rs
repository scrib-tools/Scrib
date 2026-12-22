//! When the followed quest's line on the HUD shows (quests.md "Tracked quest", `quests.hud.*`). Bevy-free: the widget
//! (`sf_ui_screens::quest_line`) only draws a [`LineLook`].

use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

pub const TRACKED_LINE: Def<&'static str> = def!(choice "quests.hud.tracked_line" = "always")
    .choices(&["off", "on_change", "always"])
    .help("The followed quest and its next step on the HUD: off; on_change = for quests.hud.flash_s after a change; always, highlighted that long after a change")
    .source(Source::Guess)
    .scope(Scope::Player)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

pub const LINES: Def<u32> = def!(count "quests.hud.lines" = 3)
    .range(1, 8)
    .unit(Unit::Count)
    .help("Lines of the quest's step on the HUD; a longer one ends in an ellipsis")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

pub const FLASH_S: Def<f32> = def!(float "quests.hud.flash_s" = 4.0)
    .range(0.0, 30.0)
    .unit(Unit::Seconds)
    .help("How long the HUD's quest line is highlighted after a change, and shown at all with quests.hud.tracked_line on_change")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

pub const FADE_S: Def<f32> = def!(float "quests.hud.fade_s" = 0.4)
    .range(0.0, 3.0)
    .unit(Unit::Seconds)
    .help("How long the HUD's quest line takes to fade after quests.hud.flash_s, with quests.hud.tracked_line on_change")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// [`TRACKED_LINE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackedLine {
    Off,
    OnChange,
    Always,
}

impl TrackedLine {
    /// One of [`TRACKED_LINE`]'s choices; the store refuses any other.
    pub fn from_choice(choice: &str) -> Self {
        match choice {
            "off" => Self::Off,
            "on_change" => Self::OnChange,
            _ => Self::Always,
        }
    }

    /// The line `since` seconds after its last change (`None`: it never changed in front of the player); `None` hides it.
    pub fn look(self, since: Option<f32>, flash_s: f32, fade_s: f32) -> Option<LineLook> {
        match self {
            Self::Off => None,
            Self::Always => Some(LineLook { alpha: 1.0, changed: since.is_some_and(|s| s < flash_s) }),
            Self::OnChange => {
                let after = since? - flash_s;
                let alpha = if after < 0.0 { 1.0 } else { 1.0 - after / fade_s.max(f32::EPSILON) };
                (alpha > 0.0).then_some(LineLook { alpha, changed: false })
            }
        }
    }
}

/// How a shown line looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineLook {
    pub alpha: f32,
    /// Highlighted: it just changed.
    pub changed: bool,
}
