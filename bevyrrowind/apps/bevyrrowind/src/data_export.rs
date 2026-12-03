//! `bevyrrowind data export object-use <file>` (superfargoth interaction-object-use.md "Generator side", OU4): the
//! **resolved** object-use table (code defaults + every enabled mod's layer) as TOML, for scrib-motiongen to read on
//! every run, so the generator places hands and props from the same grips the game uses and a mod's grip change
//! reaches generation too.
//!
//! The file holds each kind's record data in its own file schema (`sf_interaction::object_use` `*Data`), keyed by
//! record id, for the records that pass validation only (a skipped one is listed as a comment). A `[reference]`
//! section resolves every class keypoint and every grip's palm frame on one fixed box, so a reader that evaluates
//! the keypoint expressions itself (motiongen, in Python) can prove it matches the game's maths.

use std::fmt::Write as _;
use std::path::Path;

use clap::{Subcommand, ValueEnum};
use glam::Vec3;
use mw_install::MorrowindInstall;
use serde::Serialize;
use sf_interaction::object_use::{
    Bounds, CARRY_CLASS_KIND, CarryClassData, GripHand, HAND_FRAME_KIND, HAND_POSE_KIND, HandFrameData, HandPoseData,
    ObjectUseTable, PROP_CLASS_KIND, PropClassData, USE_KIND, UseData,
};
use sf_records::RecordDb;

use crate::Result;

/// The file's schema version (bumped when a section changes shape).
// tunables: const (format version)
pub const SCHEMA: i64 = 1;

/// The reference box the `[reference]` section is resolved on (metres, class frame): not a real model, a fixed
/// fixture both sides evaluate.
// tunables: const (test fixture)
pub const REFERENCE_BOUNDS: Bounds = Bounds { min: Vec3::new(-0.25, 0.0, -0.2), max: Vec3::new(0.3, 1.0, 0.15) };

#[derive(Subcommand)]
pub enum DataCommand {
    /// Write a resolved data table for an offline tool.
    Export {
        /// Which table.
        what: ExportKind,
        /// The TOML file to write.
        out: std::path::PathBuf,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum ExportKind {
    /// Prop classes, uses, hand poses, hand frames and carry classes (interaction-object-use.md).
    ObjectUse,
}

pub fn run(install: &MorrowindInstall, command: DataCommand) -> Result {
    match command {
        DataCommand::Export { what: ExportKind::ObjectUse, out } => {
            let (_, content) = mw_boot_bevy::load(install, false)?;
            let (text, skipped) = object_use(&content.db)?;
            write(&out, &text)?;
            println!("object-use: wrote {} ({skipped} skipped records listed in it)", out.display());
            Ok(())
        }
    }
}

fn write(path: &Path, text: &str) -> Result {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

/// The export text of `db`'s object-use records and the number of records validation skipped.
pub fn object_use(db: &RecordDb) -> Result<(String, usize)> {
    let mut vocab = mw_interaction::data::vocabulary();
    vocab.add_records(db);
    let (table, issues) = ObjectUseTable::from_db(db, &vocab);

    let mut root = toml::Table::new();
    root.insert("schema".into(), toml::Value::Integer(SCHEMA));
    let kept_frames = |id: &str| table.frames.contains_key(id);
    let kept_poses = |id: &str| table.poses.contains_key(id);
    root.insert("prop_class".into(), section::<PropClassData>(db, |id| table.classes.keys().any(|k| k.as_str() == id))?);
    root.insert("use".into(), section::<UseData>(db, |id| table.uses.keys().any(|k| k.as_str() == id))?);
    root.insert("hand_pose".into(), section::<HandPoseData>(db, kept_poses)?);
    root.insert("hand_frame".into(), section::<HandFrameData>(db, kept_frames)?);
    root.insert("carry_class".into(), section::<CarryClassData>(db, |id| table.carry_classes.keys().any(|k| k.as_str() == id))?);
    root.insert("reference".into(), toml::Value::Table(reference(&table)));

    let mut text = String::new();
    let _ = writeln!(text, "# Resolved object-use table (bevyrrowind data export object-use; superfargoth interaction-object-use.md).");
    let _ = writeln!(text, "# Generated: do not edit. Kinds: {PROP_CLASS_KIND}, {USE_KIND}, {HAND_POSE_KIND}, {HAND_FRAME_KIND}, {CARRY_CLASS_KIND}.");
    let _ = writeln!(text, "# Frames: class frame +Y up, metres; rotations [x, y, z] Euler degrees applied X, Y, Z.");
    let mut skipped: Vec<String> = issues.iter().map(|i| format!("{} {} ({})", i.record_kind, i.record.as_str(), i.field)).collect();
    skipped.sort();
    skipped.dedup();
    for s in &skipped {
        let _ = writeln!(text, "# skipped: {s}");
    }
    text.push_str(&toml::to_string(&root)?);
    Ok((text, skipped.len()))
}

/// One kind's records that `keep` (validation passed), each under its id.
fn section<T: Serialize + Send + Sync + 'static>(db: &RecordDb, keep: impl Fn(&str) -> bool) -> Result<toml::Value> {
    let mut t = toml::Table::new();
    for (id, data) in db.iter::<T>() {
        if keep(id.as_str()) {
            t.insert(id.as_str().to_owned(), toml::Value::try_from(data)?);
        }
    }
    Ok(toml::Value::Table(t))
}

fn vec(v: Vec3) -> toml::Value {
    toml::Value::Array([v.x, v.y, v.z].into_iter().map(|c| toml::Value::Float(f64::from(c))).collect())
}

/// `[reference]`: the box, every class's keypoints and every grip's palm frame (translation, rotation as an
/// `[x, y, z, w]` quaternion) resolved on [`REFERENCE_BOUNDS`].
fn reference(table: &ObjectUseTable) -> toml::Table {
    let bounds = REFERENCE_BOUNDS;
    let mut out = toml::Table::new();
    out.insert("min".into(), vec(bounds.min));
    out.insert("max".into(), vec(bounds.max));
    let mut keypoints = toml::Table::new();
    for (id, class) in &table.classes {
        let mut k = toml::Table::new();
        for name in class.keypoints.keys() {
            if let Some(p) = class.keypoint(name, &bounds) {
                k.insert(name.clone(), vec(p));
            }
        }
        keypoints.insert(id.as_str().to_owned(), toml::Value::Table(k));
    }
    out.insert("keypoints".into(), toml::Value::Table(keypoints));
    let mut palms = toml::Table::new();
    for (id, u) in &table.uses {
        let Some(class) = table.class(&u.class) else { continue };
        let mut hands = toml::Table::new();
        for grip in &u.grips {
            let palm = grip.palm_in_object(class, &bounds);
            let q = palm.rotation;
            let mut entry = toml::Table::new();
            entry.insert("t".into(), vec(palm.translation));
            entry.insert("q".into(), toml::Value::Array([q.x, q.y, q.z, q.w].into_iter().map(|c| toml::Value::Float(f64::from(c))).collect()));
            let hand = match grip.hand {
                GripHand::Main => "main",
                GripHand::Left => "left",
                GripHand::Right => "right",
            };
            hands.insert(hand.into(), toml::Value::Table(entry));
        }
        palms.insert(id.as_str().to_owned(), toml::Value::Table(hands));
    }
    out.insert("palms".into(), toml::Value::Table(palms));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_records::RecordId;

    /// The export of the builtin mod's records parses back into the same record data (round trip), holds the
    /// pull-out's grips, and resolves the chair's backrest keypoint on the reference box.
    #[test]
    fn object_use_export_round_trips_the_base_records() {
        let db = mw_mods::base_record_db();
        let (text, _) = object_use(&db).unwrap();
        let parsed: toml::Table = text.parse().unwrap();
        assert_eq!(parsed["schema"].as_integer(), Some(SCHEMA));
        let uses = parsed["use"].as_table().unwrap();
        let mut n = 0;
        for (id, value) in uses {
            let back: UseData = value.clone().try_into().unwrap();
            assert_eq!(Some(&back), db.get::<UseData>(&RecordId::new(id)), "{id}");
            n += 1;
        }
        let classes = parsed["prop_class"].as_table().unwrap();
        for (id, value) in classes {
            let back: PropClassData = value.clone().try_into().unwrap();
            assert_eq!(Some(&back), db.get::<PropClassData>(&RecordId::new(id)), "{id}");
        }
        let frames = parsed["hand_frame"].as_table().unwrap();
        let back: HandFrameData = frames["humanoid"].clone().try_into().unwrap();
        assert_eq!(Some(&back), db.get::<HandFrameData>(&RecordId::new("humanoid")));
        assert!(n >= 15, "uses exported: {n}");
        assert!(uses.contains_key("chair.pull_out") && uses.contains_key("chair.push_in"));
        // back_top = top&min_z+0.03z-0.03 on the reference box: x centre, y 1.0 - 0.03, z -0.2 + 0.03.
        let k = parsed["reference"]["keypoints"]["chair"]["back_top"].as_array().unwrap();
        let k: Vec<f64> = k.iter().map(|v| v.as_float().unwrap()).collect();
        let want = [0.025, 0.97, -0.17];
        for (a, b) in k.iter().zip(want) {
            assert!((a - b).abs() < 1e-5, "{k:?}");
        }
        assert!(parsed["reference"]["palms"]["chair.pull_out"].get("left").is_some());
    }
}
