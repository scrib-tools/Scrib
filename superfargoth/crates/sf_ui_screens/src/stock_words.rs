//! Which Fluent message says each fixed word of the stock screens: one table per label struct ([`ScreenLabels`],
//! [`ServiceLabels`], [`LegendLabels`], [`SetupLabels`], [`StartLabels`]). [`localize`] fills them from [`UiLocalizer`] whenever it changes; a message no mod ships leaves
//! the word as it is (at first the English of the struct's `Default`).
//!
//! One more word: a field with its English, its row here, its line in the game's `.ftl`. A field without a row does not
//! compile. Text the English fills in (`{name}`) is the message's Fluent variable of that name (`{ $name }`).

use std::mem::take;

use bevy_ecs::prelude::*;
use sf_ui::Localizer;
use sf_ui_bevy::UiLocalizer;

use crate::labels::ScreenLabels;
use crate::legend::LegendLabels;
use crate::setup_labels::SetupLabels;
use crate::start_labels::StartLabels;
use crate::trade::ServiceLabels;

macro_rules! stock_words {
    ($labels:ident $(, not $other:ident)* { $($field:ident: $id:literal,)* }) => {
        impl $labels {
            /// Takes the words `strings` has.
            pub fn localize(&mut self, strings: &Localizer) {
                let english = Self::default();
                // `missing field`: it has no row in the table below.
                *self = Self {
                    $($field: strings.template($id, &holes(&english.$field)).unwrap_or_else(|| take(&mut self.$field)),)*
                    $($other: take(&mut self.$other),)*
                };
            }

            /// Every word as it is now, by its Fluent id.
            pub fn words(&self) -> Vec<(&'static str, &str)> {
                vec![$(($id, self.$field.as_str())),*]
            }
        }
    };
}

stock_words!(ScreenLabels {
    goodbye: "dialogue-goodbye",
    journal_updated: "dialogue-journal-updated",
    interjection: "dialogue-interjection",
    standing: "dialogue-standing",
    journal: "journal-tab-journal",
    quests: "journal-tab-quests",
    topics: "journal-tab-topics",
    active: "journal-quests-active",
    finished: "journal-quests-finished",
    all: "journal-quests-all",
    track: "journal-track",
    untrack: "journal-untrack",
    journal_empty: "journal-empty",
    journal_none: "journal-none",
    tracked: "journal-tracked",
    prev: "book-prev",
    next: "book-next",
    press_input: "keybinds-press",
    conflict: "keybinds-conflict",
    swap: "keybinds-swap",
    unbind: "keybinds-unbind",
    keep_both: "keybinds-keep-both",
    cancel: "keybinds-cancel",
    reset: "keybinds-reset",
    reset_all: "keybinds-reset-all",
    confirm_reset_all: "keybinds-confirm-reset-all",
    hold: "keybinds-hold",
    toggle: "keybinds-toggle",
    needed: "keybinds-needed",
    unbound: "keybinds-unbound",
    kbm: "keybinds-kbm",
    gamepad: "keybinds-gamepad",
    split: "inventory-split",
    ok: "inventory-split-ok",
    weight: "inventory-weight",
    value: "inventory-value",
    owner: "inventory-owner",
    money: "inventory-money",
    verb_take_off: "inventory-verb-take-off",
    verb_sort: "inventory-verb-sort",
    map_pin: "map-pin",
    map_unpin: "map-unpin",
    verb_see_all: "inventory-verb-see-all",
    verb_clear_fit: "inventory-verb-clear-fit",
    fit_only: "inventory-fit-only",
    view_wear: "inventory-view-wear",
    view_carry: "inventory-view-carry",
    wear_nothing: "inventory-wear-nothing",
    inventory_empty: "inventory-empty",
    take_all: "container-take-all",
    take_all_owned: "container-take-all-owned",
    container_owned: "container-owned",
    take_count: "container-take-count",
    count_split: "count-split",
    count_drop: "count-drop",
    count_take: "count-take",
    count_put: "count-put",
    count_of: "count-of",
    inventory: "container-inventory",
    verb_take: "container-verb-take",
    verb_put: "container-verb-put",
    container_other_side: "container-other-side",
    save_title: "saveload-save-title",
    load_title: "saveload-load-title",
    save: "saveload-save",
    load: "saveload-load",
    delete: "saveload-delete",
    back: "saveload-back",
    yes: "saveload-yes",
    new_save: "saveload-new",
    no_saves: "saveload-empty",
    damaged: "saveload-damaged",
    confirm_overwrite: "saveload-confirm-overwrite",
    confirm_delete: "saveload-confirm-delete",
    pause_title: "pause-title",
    resume: "pause-resume",
    pause_level_up: "pause-level-up",
    pause_character: "pause-character",
    pause_magic: "pause-magic",
    pause_journal: "pause-journal",
    pause_rest: "pause-rest",
    pause_others: "pause-others",
    pause_save: "pause-save",
    pause_load: "pause-load",
    options: "pause-options",
    main_menu: "pause-main-menu",
    quit: "pause-quit",
    confirm_quit: "pause-confirm-quit",
    no: "pause-no",
    confirm_main_menu: "pause-confirm-main-menu",
    death_title: "death-title",
    death_load_recent: "death-load-recent",
    death_respawn: "death-respawn",
    death_choose_save: "death-choose-save",
    main_confirm_quit: "main-confirm-quit",
    keybinds: "options-keybinds",
    on: "options-on",
    off: "options-off",
    restart: "options-restart",
    default: "options-default",
    reset_page: "options-reset-page",
    confirm_reset_page: "options-confirm-reset-page",
    apply: "options-apply",
    revert: "options-revert",
    confirm_leave: "options-confirm-leave",
    confirm_keep: "options-confirm-keep",
    keep: "options-keep",
});

stock_words!(LegendLabels {
    select: "legend-select",
    previous: "legend-previous",
    next: "legend-next",
    zoom_in: "legend-zoom-in",
    zoom_out: "legend-zoom-out",
    find_me: "legend-find-me",
    less: "legend-less",
    more: "legend-more",
    clear: "legend-clear",
    deal: "legend-deal",
    move_item: "legend-move",
    turn: "legend-turn",
    auto: "legend-auto",
    capitals: "legend-capitals",
    symbols: "legend-symbols",
    space: "legend-space",
    delete: "legend-delete",
    done: "legend-done",
    type_letter: "legend-type",
});

// `texts` are the host's, by the label keys its rows carry.
stock_words!(ServiceLabels, not texts {
    trade_title: "trade-title",
    price: "service-price",
    buying: "trade-buying",
    selling: "trade-selling",
    nothing_chosen: "trade-nothing-chosen",
    several: "trade-several",
    not_traded: "trade-not-traded",
    all_staged: "trade-all-staged",
    your_gold: "service-your-gold",
    purse: "trade-purse",
    unlimited: "trade-unlimited",
    you_pay: "trade-you-pay",
    you_receive: "trade-you-receive",
    even: "trade-even",
    reset_offer: "trade-reset",
    accept: "trade-accept",
    cancel: "service-cancel",
    how_many: "trade-how-many",
    not_enough_gold: "trade-not-enough-gold",
    merchant_cant_afford: "trade-merchant-cant-afford",
    haggle_refused: "trade-haggle-refused",
    refused: "service-refused",
    deal_done: "trade-deal-done",
    confirm_buy: "service-confirm-buy",
    bought: "service-bought",
    too_expensive: "service-too-expensive",
    hours: "service-hours",
    travel_time: "service-travel-time",
    level: "service-level",
    level_change: "service-level-change",
    condition: "service-condition",
    gold_left: "service-gold-left",
    no_entries: "service-empty",
    close: "service-close",
});

stock_words!(SetupLabels {
    never_title: "setup-never-title",
    never_note: "setup-never-note",
    stopped_note: "setup-stopped-note",
    changed_title: "setup-changed-title",
    changed_note: "setup-changed-note",
    again_title: "setup-again-title",
    again_note: "setup-again-note",
    looked_at: "setup-looked-at",
    place: "setup-place",
    place_own: "setup-place-own",
    folder_hint: "setup-folder-hint",
    folders_in: "setup-folders-in",
    drives: "setup-drives",
    no_folders: "setup-no-folders",
    more_folders: "setup-more-folders",
    reading: "setup-reading",
    up: "setup-up",
    looking: "setup-looking",
    refused: "setup-refused",
    incomplete: "setup-incomplete",
    working_title: "setup-working-title",
    stop_note: "setup-stop-note",
    stopping: "setup-stopping",
    left_unknown: "setup-left-unknown",
    left_under_one: "setup-left-under-one",
    left_one: "setup-left-one",
    left_many: "setup-left-many",
    left_most_one: "setup-left-most-one",
    left_most_many: "setup-left-most-many",
    failed_title: "setup-failed-title",
    failed_line: "setup-failed-line",
    failed_note: "setup-failed-note",
    finished: "setup-finished",
    no_folder: "setup-no-folder",
    lacks: "setup-lacks",
    broke_off: "setup-broke-off",
    unfinished: "setup-unfinished",
    wrong_step: "setup-wrong-step",
    no_thread: "setup-no-thread",
    wrong_file: "setup-wrong-file",
    wrong_records: "setup-wrong-records",
    prepare: "setup-prepare",
    go_on: "setup-go-on",
    start_without: "setup-start-without",
    start_anyway: "setup-start-anyway",
    other_folder: "setup-other-folder",
    other_folder_of: "setup-other-folder-of",
    take: "setup-take",
    keep: "setup-keep",
    skip: "setup-skip",
    stop: "setup-stop",
    try_again: "setup-try-again",
    quit: "setup-quit",
});

stock_words!(StartLabels {
    play: "start-play",
    prepare: "start-prepare",
    cancel: "start-cancel",
    details: "start-details",
    quit: "start-quit",
    again: "start-again",
    retry: "start-retry",
    leave: "start-leave",
    take_back: "start-take-back",
    other_folder: "start-other-folder",
    ready: "start-ready",
    looking: "start-looking",
    first: "start-first",
    some_missing: "start-some-missing",
    failed_one: "start-failed-one",
    failed_many: "start-failed-many",
    changed: "start-changed",
    later: "start-later",
    percent: "start-percent",
    missing: "start-missing",
    to_check: "start-to-check",
    waiting: "start-waiting",
    running: "start-running",
    done: "start-done",
    left: "start-left",
    failed: "start-failed",
    without: "start-without",
    more_failures: "start-more-failures",
    folder_lacks: "start-folder-lacks",
    mods: "start-mods",
    mods_note: "start-mods-note",
    no_mods: "start-no-mods",
    mods_changed: "start-mods-changed",
    mods_prepare: "start-mods-prepare",
    add_mods: "start-add-mods",
    open_folder: "start-open-folder",
    reload: "start-reload",
    undo: "start-undo",
    save: "start-save",
    save_and_play: "start-save-and-play",
    on: "start-on",
    off: "start-off",
    up: "start-up",
    down: "start-down",
    mod_new: "start-mod-new",
    mod_missing: "start-mod-missing",
    mod_absent: "start-mod-absent",
    mod_needs: "start-mod-needs",
    mod_refuses: "start-mod-refuses",
    mod_version: "start-mod-version",
    mod_files: "start-mod-files",
    mod_loses: "start-mod-loses",
    add_mods_note: "start-add-mods-note",
    no_mod_there: "start-no-mod-there",
    mods_there: "start-mods-there",
    mods_refused: "start-mods-refused",
    mods_unread: "start-mods-unread",
    mods_not_saved: "start-mods-not-saved",
    folder_shut: "start-folder-shut",
    folder_by_hand: "start-folder-by-hand",
    megabytes: "start-megabytes",
    gigabytes: "start-gigabytes",
});

/// The names in braces of a label's English, which the screens fill in.
fn holes(english: &str) -> Vec<&str> {
    english.split('{').skip(1).filter_map(|rest| rest.split_once('}')).map(|(name, _)| name).collect()
}

/// In `PreUpdate`, so what a host words for itself in `Update` stays.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn localize(strings: Res<UiLocalizer>, mut screens: ResMut<ScreenLabels>, mut services: ResMut<ServiceLabels>, mut legend: ResMut<LegendLabels>, mut setup: ResMut<SetupLabels>, mut start: ResMut<StartLabels>) {
    screens.localize(&strings.0);
    services.localize(&strings.0);
    legend.localize(&strings.0);
    setup.localize(&strings.0);
    start.localize(&strings.0);
}
