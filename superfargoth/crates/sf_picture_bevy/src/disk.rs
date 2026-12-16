//! Pictures kept on disk: a file's name is the digest of everything that decides its pixels, so a changed model (a mod
//! replaced it), view, light or size is another file and nothing is ever out of date.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use bevy_asset::{AssetPath, AssetServer};

use crate::pixels::{self, Pixels};
use crate::view::Shot;

/// Part of every key. Raise it when the studio draws or stores pictures in another way: old files are then not found.
const FORMAT: u32 = 1; // tunables: const (format version)

/// The file name of the picture of the model `file` (its bytes) loaded from `path`.
fn key(path: &str, file: &[u8], stamp: u64, shot: &Shot) -> String {
    let mut hash = blake3::Hasher::new();
    hash.update(&FORMAT.to_le_bytes());
    // The path too: the same file elsewhere can find other textures beside it.
    hash.update(&(path.len() as u64).to_le_bytes()).update(path.as_bytes());
    hash.update(blake3::hash(file).as_bytes());
    hash.update(&stamp.to_le_bytes());
    for number in shot.numbers() {
        hash.update(&number.to_le_bytes());
    }
    hash.finalize().to_hex().to_string()
}

/// Where a picture belongs, and the picture if it is there already.
#[derive(Debug, Default)]
pub(crate) struct Found {
    pub file: Option<PathBuf>,
    pub pixels: Option<Pixels>,
}

/// Reads the model's file for its fingerprint, then looks for the picture. An error: the model cannot be read.
pub(crate) async fn find(server: AssetServer, folder: PathBuf, path: AssetPath<'static>, stamp: u64, shot: Shot) -> Result<Found, String> {
    let source = server.get_source(path.source()).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    let mut reader = source.reader().read(path.path()).await.map_err(|e| e.to_string())?;
    reader.read_to_end(&mut bytes).await.map_err(|e| e.to_string())?;
    let file = file(&folder, &key(&path.to_string(), &bytes, stamp, &shot));
    let pixels = pixels::read(&file, shot.size);
    if pixels.is_some() {
        // Its last use, which decides what goes when the folder is full. A folder nobody may write to has no limit to hold.
        let _ = std::fs::File::options().append(true).open(&file).and_then(|f| f.set_modified(SystemTime::now()));
    }
    Ok(Found { file: Some(file), pixels })
}

fn file(folder: &Path, key: &str) -> PathBuf {
    folder.join(key).with_extension("png")
}

/// Deletes the pictures of `folder` used longest ago until the rest are at most `limit` bytes. Other files stay.
pub(crate) fn hold_to(folder: &Path, limit: u64) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter(|e| is_picture(&e.path()))
        .filter_map(|e| e.metadata().ok().and_then(|m| Some((m.modified().ok()?, m.len(), e.path()))))
        .collect();
    let mut size: u64 = files.iter().map(|f| f.1).sum();
    files.sort();
    for (_, bytes, file) in files {
        if size <= limit {
            return;
        }
        match std::fs::remove_file(&file) {
            Ok(()) => size -= bytes,
            Err(e) => log::warn!("old picture {} stays: {e}", file.display()),
        }
    }
}

/// Whether `file` has a name this module gives.
fn is_picture(file: &Path) -> bool {
    let name = file.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    file.extension().is_some_and(|e| e == "png") && name.len() == 2 * blake3::OUT_LEN && name.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use bevy_math::UVec2;

    use super::*;

    #[test]
    fn a_full_folder_loses_the_pictures_used_longest_ago_and_nothing_else() {
        let folder = tempfile::tempdir().unwrap();
        let name = |n: u8| file(folder.path(), &blake3::hash(&[n]).to_hex());
        for n in 0..5 {
            std::fs::write(name(n), [0; 100]).unwrap();
            let used = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000 + u64::from(n));
            std::fs::File::options().append(true).open(name(n)).unwrap().set_modified(used).unwrap();
        }
        let other = folder.path().join("notes.png");
        std::fs::write(&other, [0; 5000]).unwrap();
        hold_to(folder.path(), 250);
        assert_eq!((0..5).map(|n| name(n).exists()).collect::<Vec<_>>(), [false, false, false, true, true]);
        assert!(other.exists(), "not ours");
    }

    #[test]
    fn the_key_changes_with_every_input_and_only_then() {
        let shot = Shot::test();
        let base = key("a/model", b"bytes", 0, &shot);
        assert_eq!(base, key("a/model", b"bytes", 0, &shot));
        let lights = |change: fn(&mut crate::LightSet)| {
            let mut s = shot;
            change(&mut s.lights);
            s
        };
        let mut keys = vec![
            base,
            key("b/model", b"bytes", 0, &shot),
            key("a/model", b"other", 0, &shot),
            key("a/model", b"bytes", 1, &shot),
        ];
        for s in [
            Shot { yaw_deg: shot.yaw_deg + 1.0, ..shot },
            Shot { pitch_deg: shot.pitch_deg + 1.0, ..shot },
            Shot { roll_deg: shot.roll_deg + 1.0, ..shot },
            Shot { margin: shot.margin + 0.01, ..shot },
            Shot { fov_deg: shot.fov_deg + 1.0, ..shot },
            Shot { supersample: shot.supersample + 1, ..shot },
            Shot { size: UVec2::new(65, 64), ..shot },
            Shot { size: UVec2::new(64, 65), ..shot },
            lights(|l| l.key.yaw_deg += 1.0),
            lights(|l| l.key.pitch_deg += 1.0),
            lights(|l| l.key.lux += 1.0),
            lights(|l| l.fill.yaw_deg += 1.0),
            lights(|l| l.fill.pitch_deg += 1.0),
            lights(|l| l.fill.lux += 1.0),
            lights(|l| l.rim.yaw_deg += 1.0),
            lights(|l| l.rim.pitch_deg += 1.0),
            lights(|l| l.rim.lux += 1.0),
            lights(|l| l.ambient_nits += 1.0),
            lights(|l| l.ev100 += 1.0),
        ] {
            keys.push(key("a/model", b"bytes", 0, &s));
        }
        let all = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), all, "two inputs share a key");
    }
}
