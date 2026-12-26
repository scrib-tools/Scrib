//! Fixed strings of the stock screens: the English when no mod words them. Their Fluent ids are the table in
//! `stock_words.rs`; a new field needs its row there.

use bevy_ecs::prelude::*;

#[derive(Resource, Clone, Debug)]
pub struct ScreenLabels {
    /// `dialogue-goodbye`
    pub goodbye: String,
    /// `dialogue-journal-updated`
    pub journal_updated: String,
    /// `dialogue-interjection`: a skill's passive line, `{skill} - {text}` (`sf_rpg_ui::interjection_line`).
    pub interjection: String,
    /// `dialogue-standing`: how much the speaker likes the player, `{value}/{highest}`.
    pub standing: String,
    /// `journal-tab-journal`, `-quests`, `-topics`
    pub journal: String,
    pub quests: String,
    pub topics: String,
    /// `journal-quests-active`, `-finished`, `-all`
    pub active: String,
    pub finished: String,
    pub all: String,
    /// `journal-track`, `journal-untrack`: the button of an open quest.
    pub track: String,
    pub untrack: String,
    /// `journal-empty`, `journal-none`: a diary without an entry, a list without a row.
    pub journal_empty: String,
    pub journal_none: String,
    /// `journal-tracked`: the followed quest's row (`{quest}` replaced).
    pub tracked: String,
    /// `book-prev`, `book-next`
    pub prev: String,
    pub next: String,
    /// `keybinds-press`: shown while capturing.
    pub press_input: String,
    /// `keybinds-conflict`: "{input} is already used for {action}." (`{input}`, `{action}` replaced)
    pub conflict: String,
    pub swap: String,
    pub unbind: String,
    pub keep_both: String,
    pub cancel: String,
    pub reset: String,
    pub reset_all: String,
    /// `keybinds-confirm-reset-all`: asked before it.
    pub confirm_reset_all: String,
    /// The hold / toggle cell of an action that offers the choice.
    pub hold: String,
    pub toggle: String,
    /// `keybinds-needed`: an input that may not go (`{action}` replaced).
    pub needed: String,
    /// `keybinds-unbound`: an empty slot; not a sign a key may have.
    pub unbound: String,
    /// `keybinds-kbm`, `keybinds-gamepad`: column headings.
    pub kbm: String,
    pub gamepad: String,
    /// `inventory-split`, `inventory-split-ok`
    pub split: String,
    pub ok: String,
    /// `inventory-weight`, `inventory-value`
    pub weight: String,
    pub value: String,
    /// `inventory-owner`: the facts line's owner part.
    pub owner: String,
    /// `inventory-money`: the Carry view's money.
    pub money: String,
    /// `inventory-verb-take-off`, `inventory-verb-sort`: the Carry view's footer (the other verbs' words are in the
    /// `inv.category` records).
    pub verb_take_off: String,
    pub verb_sort: String,
    /// `map-pin`, `map-unpin`
    pub map_pin: String,
    pub map_unpin: String,
    /// `inventory-verb-see-all`, `inventory-verb-clear-fit`, `inventory-fit-only`: "see all" on a slot of the Character view,
    /// taking its cut off the bag's list, and the chip's start ("Only what fits: Head - Show all").
    pub verb_see_all: String,
    pub verb_clear_fit: String,
    pub fit_only: String,
    /// `inventory-view-wear`, `inventory-view-carry`: the two tabs of the header ("Equipment", "Inventory").
    pub view_wear: String,
    pub view_carry: String,
    /// `inventory-wear-nothing`: an equipment slot nothing carried fits.
    pub wear_nothing: String,
    /// `inventory-empty`: the Carry view with nothing to show.
    pub inventory_empty: String,
    /// `container-take-all`, `container-take-count`, `container-inventory`: the container
    /// screen's take-all button, its "how many?" dialog and the player pane's heading.
    pub take_all: String,
    /// `container-take-all-owned`, `container-owned`: the same button and the heading (`{name}` replaced by the title) where
    /// taking is a theft.
    pub take_all_owned: String,
    pub container_owned: String,
    pub take_count: String,
    /// `count-split`, `count-drop`, `count-take`, `count-put`: what the amount box asks, under the item's name.
    pub count_split: String,
    pub count_drop: String,
    pub count_take: String,
    pub count_put: String,
    /// `count-of`: beside the amount picked (`{total}`: the whole stack).
    pub count_of: String,
    pub inventory: String,
    /// `container-verb-take`, `container-verb-put`, `container-other-side`: what Confirm does in the container's pane and in
    /// the player's, and the way to the other pane.
    pub verb_take: String,
    pub verb_put: String,
    pub container_other_side: String,
    /// `saveload-save-title`, `saveload-load-title`: the save/load screen's heading.
    pub save_title: String,
    pub load_title: String,
    /// `saveload-save`, `saveload-load`, `saveload-delete`, `saveload-back`, `saveload-yes`
    pub save: String,
    pub load: String,
    pub delete: String,
    pub back: String,
    pub yes: String,
    /// `saveload-new`: the new-save row (its generated name follows in brackets).
    pub new_save: String,
    /// `saveload-empty`: no saves to list.
    pub no_saves: String,
    /// `saveload-damaged`: a save that could not be read.
    pub damaged: String,
    /// `saveload-confirm-overwrite`, `saveload-confirm-delete` (`{name}` replaced by the title).
    pub confirm_overwrite: String,
    pub confirm_delete: String,
    /// `pause-title`: the pause menu's heading.
    pub pause_title: String,
    /// `pause-resume`, `pause-level-up`, `pause-character`, `pause-magic`, `pause-journal`, `pause-rest`, `pause-save`, `pause-load`, `pause-options`,
    /// `pause-main-menu`, `pause-quit`: its entries.
    pub resume: String,
    pub pause_level_up: String,
    pub pause_character: String,
    pub pause_magic: String,
    pub pause_journal: String,
    pub pause_rest: String,
    pub pause_others: String,
    pub pause_save: String,
    pub pause_load: String,
    pub options: String,
    pub main_menu: String,
    pub quit: String,
    /// `pause-confirm-quit`, `pause-no`: the question before quitting.
    pub confirm_quit: String,
    pub no: String,
    /// `pause-confirm-main-menu`: the question before returning to the main menu.
    pub confirm_main_menu: String,
    /// `death-title`, `death-load-recent`, `death-respawn`, `death-choose-save`: the death screen's heading and
    /// entries (its Main menu is `pause-main-menu`).
    pub death_title: String,
    pub death_load_recent: String,
    pub death_respawn: String,
    pub death_choose_save: String,
    /// `main-confirm-quit`: the main menu's question before quitting (answers `saveload-yes`,
    /// `pause-no`).
    pub main_confirm_quit: String,
    /// `options-keybinds`: the options screen's row that opens the keybinds screen (its title
    /// is `pause-options`, its back button `saveload-back`, its arrows `book-prev`/`-next`).
    pub keybinds: String,
    /// `options-on`, `options-off`: a toggle's value.
    pub on: String,
    pub off: String,
    /// `options-restart`: the description pane's badge on an `apply = Restart` setting.
    pub restart: String,
    /// `options-default`: the pane's default-value heading ("Default: 80%").
    pub default: String,
    /// `options-reset-page`, `options-confirm-reset-page`: the footer's Reset page button and
    /// its question (answers `saveload-yes`, `pause-no`).
    pub reset_page: String,
    pub confirm_reset_page: String,
    /// `options-apply`, `options-revert`: the footer's buttons while a setting is staged.
    pub apply: String,
    pub revert: String,
    /// `options-confirm-leave`: leaving with staged settings (answers `saveload-yes`, `pause-no`).
    pub confirm_leave: String,
    /// `options-confirm-keep` (`{seconds}` replaced by the countdown), `options-keep`: the
    /// question after Apply and its yes (its no is `options-revert`).
    pub confirm_keep: String,
    pub keep: String,
}

impl Default for ScreenLabels {
    #[allow(clippy::too_many_lines)] // one line per word
    fn default() -> Self {
        let s = |t: &str| t.to_owned();
        Self {
            goodbye: s("Goodbye"),
            journal_updated: s("Your journal has been updated."),
            interjection: s("{skill} - {text}"),
            standing: s("{value}/{highest}"),
            journal: s("Journal"),
            quests: s("Quests"),
            topics: s("Topics"),
            active: s("Active"),
            finished: s("Finished"),
            all: s("All"),
            track: s("Track this quest"),
            untrack: s("Stop tracking"),
            journal_empty: s("Nothing written yet."),
            journal_none: s("Nothing here yet."),
            tracked: s("{quest} (tracked)"),
            prev: s("<"),
            next: s(">"),
            press_input: s("Press a key or button for {action}, or wait to keep the old one."),
            conflict: s("{input} is already used for {action}."),
            swap: s("Swap"),
            unbind: s("Unbind the other"),
            keep_both: s("Keep both"),
            cancel: s("Cancel"),
            reset: s("Reset"),
            reset_all: s("Reset all"),
            confirm_reset_all: s("Set every key and button back to its default?"),
            hold: s("Hold"),
            toggle: s("Toggle"),
            needed: s("{action} needs at least one key or button."),
            unbound: s("·"),
            kbm: s("Keyboard and mouse"),
            gamepad: s("Controller"),
            split: s("Split stack"),
            ok: s("OK"),
            weight: s("Weight"),
            value: s("Value"),
            owner: s("Owner"),
            money: s("Gold"),
            verb_take_off: s("Take off"),
            verb_sort: s("Sort"),
            map_pin: s("Pin"),
            map_unpin: s("Remove pin"),
            verb_see_all: s("See all"),
            verb_clear_fit: s("Show all"),
            fit_only: s("Only what fits"),
            view_wear: s("Equipment"),
            view_carry: s("Inventory"),
            wear_nothing: s("Nothing you carry fits here"),
            inventory_empty: s("Nothing here"),
            take_all: s("Take all"),
            take_all_owned: s("Steal all"),
            container_owned: s("{name} (not yours)"),
            verb_take: s("Take"),
            verb_put: s("Put"),
            container_other_side: s("Switch side"),
            take_count: s("How many?"),
            count_split: s("How many to split off?"),
            count_drop: s("How many to drop?"),
            count_take: s("How many to take?"),
            count_put: s("How many to put in?"),
            count_of: s("of {total}"),
            inventory: s("Inventory"),
            save_title: s("Save game"),
            load_title: s("Load game"),
            save: s("Save"),
            load: s("Load"),
            delete: s("Delete"),
            back: s("Back"),
            yes: s("Yes"),
            new_save: s("New save"),
            no_saves: s("No saves yet."),
            damaged: s("Damaged save"),
            confirm_overwrite: s("Overwrite \"{name}\"?"),
            confirm_delete: s("Delete \"{name}\"? This cannot be undone."),
            pause_title: s("Paused"),
            resume: s("Resume"),
            pause_level_up: s("Level up"),
            pause_character: s("Character"),
            pause_magic: s("Magic"),
            pause_journal: s("Journal"),
            pause_rest: s("Rest or wait"),
            pause_others: s("Play together"),
            pause_save: s("Save game"),
            pause_load: s("Load game"),
            options: s("Options"),
            main_menu: s("Main menu"),
            quit: s("Quit"),
            confirm_quit: s("Quit the game? Unsaved progress will be lost."),
            no: s("No"),
            confirm_main_menu: s("Return to the main menu? Unsaved progress will be lost."),
            death_title: s("You have died"),
            death_load_recent: s("Load last save"),
            death_respawn: s("Respawn"),
            death_choose_save: s("Choose a save"),
            main_confirm_quit: s("Quit the game?"),
            keybinds: s("Key bindings"),
            on: s("On"),
            off: s("Off"),
            restart: s("Applies after restart"),
            default: s("Default"),
            reset_page: s("Reset page"),
            confirm_reset_page: s("Reset the settings on this page to their defaults?"),
            apply: s("Apply"),
            revert: s("Revert"),
            confirm_leave: s("Discard the changes you haven't applied?"),
            confirm_keep: s("Keep these settings? Reverting in {seconds} s"),
            keep: s("Keep"),
        }
    }
}
