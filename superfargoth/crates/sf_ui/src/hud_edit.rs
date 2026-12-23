//! What a player changes while arranging the HUD (ui.md "HUD layout", edit mode): the draft over the arrangement in use, its
//! undo, and the tunables of the screen. Plain logic, no engine; the screen is `sf_ui_screens::hud_edit`.

use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::hud_layout::{HudLayoutDef, HudPlace};

macro_rules! edit_tunable {
    ($name:ident, $id:literal = $value:literal, $min:literal..$max:literal, $help:literal) => {
        #[doc = $help]
        pub const $name: Def<f32> = def!(float $id = $value)
            .range($min, $max)
            .unit(Unit::None)
            .help($help)
            .source(Source::Guess)
            .scope(Scope::Dev)
            .net(Net::Presentation)
            .lifetime(Lifetime::Live);
    };
}

edit_tunable!(HUD_STEP, "ui.hud.step" = 1.0, 1.0..50.0, "How far one press of a direction moves a held HUD part, in 1/1080 of the screen's height");
edit_tunable!(HUD_STEP_FAST, "ui.hud.step_fast" = 10.0, 1.0..200.0, "How far each repeat of a held direction moves a held HUD part, in 1/1080 of the screen's height");
edit_tunable!(HUD_SCALE_MIN, "ui.hud.scale_min" = 50.0, 10.0..100.0, "The smallest size the player can give a HUD part, in percent");
edit_tunable!(HUD_SCALE_MAX, "ui.hud.scale_max" = 200.0, 100.0..400.0, "The largest size the player can give a HUD part, in percent");
edit_tunable!(HUD_SCALE_STEP, "ui.hud.scale_step" = 10.0, 1.0..50.0, "One step of a HUD part's size, in percent");
edit_tunable!(HUD_OPACITY_MIN, "ui.hud.opacity_min" = 20.0, 0.0..100.0, "How faint the player can make a HUD part without hiding it, in percent");
edit_tunable!(HUD_OPACITY_STEP, "ui.hud.opacity_step" = 5.0, 1.0..50.0, "One step of a HUD part's opacity, in percent");
edit_tunable!(HUD_GRID, "ui.hud.grid_px" = 20.0, 5.0..200.0, "The spacing of the lines the HUD's edit screen can show, from the middle, in 1/1080 of the screen's height");

/// `value` a step up or down on the multiples of `step`, within `min` and `max`. All in percent.
#[must_use]
pub fn stepped(value: f32, up: bool, step: f32, min: f32, max: f32) -> f32 {
    let step = step.max(1.0);
    // The next multiple, so a value between two lands on one.
    let steps = value / step;
    let next = if up { (steps + 0.01).floor() + 1.0 } else { (steps - 0.01).ceil() - 1.0 };
    (next * step).clamp(min.min(max), max)
}

/// The player's arrangement while it is changed. Nothing is written: the screen shows [`Self::draft`] and keeps it at the end.
#[derive(Clone, Debug, Default)]
pub struct HudEdit {
    start: HudLayoutDef,
    draft: HudLayoutDef,
    undo: Vec<HudLayoutDef>,
}

impl HudEdit {
    /// `player`: the player's own arrangement as it is.
    #[must_use]
    pub fn new(player: HudLayoutDef) -> Self {
        Self { draft: player.clone(), start: player, undo: Vec::new() }
    }

    #[must_use]
    pub fn draft(&self) -> &HudLayoutDef {
        &self.draft
    }

    /// The arrangement as the player found it.
    #[must_use]
    pub fn start(&self) -> &HudLayoutDef {
        &self.start
    }

    #[must_use]
    pub fn changed(&self) -> bool {
        self.draft != self.start
    }

    /// From here one [`Self::undo`] takes back everything until the next mark.
    pub fn mark(&mut self) {
        if self.undo.last() != Some(&self.draft) {
            self.undo.push(self.draft.clone());
        }
    }

    #[must_use]
    pub fn can_undo(&self) -> bool {
        self.undo.iter().any(|before| *before != self.draft)
    }

    /// Back to the last mark something changed since; false: there is none.
    pub fn undo(&mut self) -> bool {
        while let Some(before) = self.undo.pop() {
            if before != self.draft {
                self.draft = before;
                return true;
            }
        }
        false
    }

    /// Changes the part `id`, which stands at `under` without the player. What comes out as it is without them is left out of
    /// the draft: so a later change of a default still reaches them.
    pub fn change(&mut self, id: &str, under: &HudPlace, change: impl FnOnce(&mut HudPlace)) {
        let mut place = self.draft.parts.get(id).copied().unwrap_or_default();
        change(&mut place);
        if place.anchor == under.anchor && place.offset == under.offset {
            (place.anchor, place.offset) = (None, None);
        }
        #[expect(clippy::float_cmp, reason = "the same number, not a computed one")]
        {
            place.scale = place.scale.filter(|s| *s != under.drawn_scale());
            place.opacity = place.opacity.filter(|o| *o != under.opacity.unwrap_or(1.0));
        }
        place.shown = place.shown.filter(|s| *s != under.shown.unwrap_or_default());
        if place == HudPlace::default() {
            self.draft.parts.remove(id);
        } else {
            self.draft.parts.insert(id.to_owned(), place);
        }
    }

    /// The part as it is without the player.
    pub fn reset(&mut self, id: &str) {
        self.mark();
        self.draft.parts.remove(id);
    }

    /// Every part as it is without the player, one whose mod is gone too.
    pub fn reset_all(&mut self) {
        self.mark();
        self.draft.parts.clear();
    }
}
