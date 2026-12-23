//! The framework's own record format as one more [`ContentAdapter`]: RON (and
//! TOML) files of `define` / `patch` / `delete` operations over the kinds that
//! were registered with serde (mods.md "Native record files").
//!
//! A `tunables/<anything>.toml` is the short form for one kind: `name = value  # reason` lines that
//! become the mod's `sf.tunable` records ([`sf_tunables::place`]). Every mod's are read, without a
//! manifest entry, after its other record files.

use sf_records::{RecordFormat, RecordId, apply_record_file};
use sf_tunables::place;
use sf_tunables::presets::TunableRecord;
use sf_vfs::VfsPath;

use crate::{ContentAdapter, RecordCx, RecordFileError};

/// The folder of a mod's tunables files.
pub(crate) const TUNABLES_FOLDER: &str = "tunables/";

/// Whether `path` is a tunables file (module docs).
pub(crate) fn is_tunables_file(path: &VfsPath) -> bool {
    path.as_str().starts_with(TUNABLES_FOLDER) && path.extension() == Some("toml")
}

/// Applies native record files (`.ron`, `.toml`). Pass it to
/// [`load_profile`](crate::load_profile) with the content pack's adapters; it
/// registers no kinds (content packs and framework crates do).
///
/// A file that doesn't parse is one error at its position and applies nothing;
/// otherwise each failing operation is an error at its own position and the
/// rest apply.
#[derive(Clone, Copy, Debug, Default)]
pub struct NativeRecords;

impl NativeRecords {
    pub const NAME: &'static str = "native";
}

impl ContentAdapter for NativeRecords {
    fn name(&self) -> &str {
        Self::NAME
    }

    fn record_extensions(&self) -> &[&str] {
        &["ron", "toml"]
    }

    fn apply_records(&self, cx: &mut RecordCx<'_>, file: &VfsPath) -> Result<(), RecordFileError> {
        let format = file.extension().and_then(RecordFormat::from_extension);
        let format = format.ok_or_else(|| RecordFileError::new(format!("{file} is not a .ron or .toml file")))?;
        let bytes = cx.files.read(file).map_err(|e| RecordFileError::new(e.to_string()))?;
        let text = std::str::from_utf8(&bytes).map_err(|e| RecordFileError::new(format!("not UTF-8: {e}")))?;
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        if is_tunables_file(file) {
            return apply_tunables(cx, file, text);
        }
        let outcome = apply_record_file(cx.db, cx.source, text, format)
            .map_err(|e| RecordFileError::new(e.message).at(e.line, e.column))?;
        for e in outcome.errors {
            cx.error(file, RecordFileError::new(e.message).at(e.line, e.column));
        }
        Ok(())
    }
}

/// Each line that can't be read is skipped with a warning at its line; whether a name exists and takes
/// the value is known where the records apply, which names the line too ([`TunableRecord::at`]). So is the
/// line of a personal mod for a baked value ([`PersonalMod::baked`](crate::PersonalMod::baked)).
fn apply_tunables(cx: &mut RecordCx<'_>, file: &VfsPath, text: &str) -> Result<(), RecordFileError> {
    let place = place::parse(text);
    for bad in place.bad {
        cx.skipped_line(file, bad.line, bad.message);
    }
    for line in place.lines {
        if cx.not_applied.is_some_and(|names| names.contains(&line.name)) {
            cx.skipped_line(file, line.line, format!("{} is baked, so it is not set from here: set it in a mod of your own, then bake again", line.name));
            continue;
        }
        let record = TunableRecord { value: line.value, source: line.reason, at: format!("{file}:{}", line.line) };
        let id = RecordId::new(&line.name);
        cx.db.define(cx.source, id, record).map_err(|e| RecordFileError::new(e.to_string()).at(line.line, 1))?;
    }
    Ok(())
}
