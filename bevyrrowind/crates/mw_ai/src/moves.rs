//! The `sf.ai.moves_of` keys of a Morrowind record, in priority order: which moves it may make on a
//! navmesh link (`records/moves.ron`, read by `mw_walkers_bevy::moves`).

fn clean(s: &str) -> String {
    s.trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_ascii_lowercase()
}

/// `npc:<record>`, `class:<class>`, `npc`.
#[must_use]
pub fn npc_keys(id: &str, class: &str) -> Vec<String> {
    vec![format!("npc:{}", clean(id)), format!("class:{}", clean(class)), "npc".to_owned()]
}

/// `creature:<record>`, `flag:biped` for one whose record has that flag, `creature`.
#[must_use]
pub fn creature_keys(id: &str, biped: bool) -> Vec<String> {
    let mut keys = vec![format!("creature:{}", clean(id))];
    keys.extend(biped.then(|| "flag:biped".to_owned()));
    keys.push("creature".to_owned());
    keys
}
