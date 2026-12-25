//! Whose a level's things are and how they are shut ([`Kept`]), and who keeps the law there ([`LevelLaw`]). Names of spawns
//! and placed records are the level's own; every other id is the host's, opaque here.

use serde::{Deserialize, Serialize};

use crate::Level;

/// Whose a placed thing is, and its lock and trap. What is left out it does not have.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    /// The spawn of the actor it belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// How hard its lock is, in the host's levels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock: Option<u16>,
    /// The item that opens it; with no `lock` only that does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// What its trap does to who opens it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trap: Option<String>,
}

/// Who keeps the law in the level.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelLaw {
    /// Whose law it is, by the host's name.
    pub authority: String,
    /// The spawn a sentence is served at.
    pub jail: String,
    /// The placed container that stolen goods go into.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
}

impl Level {
    /// What is wrong with whose things are whose, and with the law.
    pub(crate) fn law_problems(&self, out: &mut Vec<String>) {
        for (i, p) in self.placed.iter().enumerate() {
            let Some(kept) = &p.kept else { continue };
            let label = p.name.clone().unwrap_or_else(|| format!("#{i}"));
            if let Some(owner) = &kept.owner
                && !self.actors.iter().any(|a| a.spawn.eq_ignore_ascii_case(owner))
            {
                out.push(format!("placed {label}: no actor at spawn {owner:?} to own it"));
            }
            if kept.lock == Some(0) {
                out.push(format!("placed {label}: a lock of level 0 is none"));
            }
            if [&kept.key, &kept.trap].into_iter().flatten().any(|id| id.trim().is_empty()) {
                out.push(format!("placed {label}: empty key or trap"));
            }
        }
        let Some(law) = &self.law else { return };
        if law.authority.trim().is_empty() {
            out.push("law: empty authority".to_owned());
        }
        if self.spawn(&law.jail).is_none() {
            out.push(format!("law: no spawn {:?} for the jail", law.jail));
        }
        if let Some(chest) = &law.evidence
            && self.placed_named(chest).is_none()
        {
            out.push(format!("law: no placed {chest:?} for stolen goods"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(kept: &str, law: &str) -> Result<Level, crate::LevelError> {
        Level::parse(&format!(
            r#"(name: "t", description: "", cameras: [(name: "c", eye: (0.0, 1.0, 5.0), target: (0.0, 1.0, 0.0))],
            spawns: [(name: "smith", at: (0.0, 0.0, 0.0)), (name: "cell", at: (5.0, 0.0, 0.0))],
            objects: [(name: "floor", shape: Ground(size: (20.0, 20.0)))],
            actors: [(id: "made_up_smith", spawn: "smith")],
            placed: [(name: "box", id: "made_up_box", at: (1.0, 0.0, 0.0), kept: {kept}), (name: "free", id: "made_up_cup", at: (2.0, 0.0, 0.0))],
            law: {law})"#
        ))
    }

    #[test]
    fn a_level_says_whose_a_thing_is_how_it_is_shut_and_who_keeps_the_law() {
        let kept = r#"(owner: "smith", lock: 20, key: "made_up_key", trap: "made_up_sting")"#;
        let level = level(kept, r#"(authority: "made_up_watch", jail: "cell", evidence: "box")"#).expect("it is whole");
        let own = level.placed[0].kept.clone().expect("kept");
        assert_eq!((own.owner.as_deref(), own.lock, own.key.as_deref()), (Some("smith"), Some(20), Some("made_up_key")));
        assert_eq!(level.placed[1].kept, None, "nobody's, open");
        assert_eq!(Level::parse(&level.to_text().expect("written")).expect("read back"), level);
    }

    #[test]
    fn an_owner_a_jail_or_a_chest_that_is_not_there_is_named() {
        let law = r#"(authority: "made_up_watch", jail: "cell")"#;
        for (kept, law, says) in [
            (r#"(owner: "nobody")"#, law, "nobody"),
            (r#"(owner: "cell")"#, law, "no actor at spawn"),
            ("(lock: 0)", law, "level 0"),
            (r#"(trap: "")"#, law, "empty key or trap"),
            ("()", r#"(authority: "", jail: "cell")"#, "empty authority"),
            ("()", r#"(authority: "w", jail: "tower")"#, "tower"),
            ("()", r#"(authority: "w", jail: "cell", evidence: "vault")"#, "vault"),
        ] {
            let e = level(kept, law).expect_err(says).to_string();
            assert!(e.contains(says), "{e}");
        }
    }
}
