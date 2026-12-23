//! A sound file as a playable asset. Bevy's own loader takes any bytes and its player unwraps the
//! decoder when the sound starts, so one damaged file in a mod ends the game. [`SoundLoader`] opens
//! the decoder once at load: a file no decoder takes never becomes a [`Sound`], and the asset
//! server's one error line names the file and the mod it came from.

use std::io::Cursor;
use std::path::Path;
use std::time::Duration;

use bevy_app::App;
use bevy_asset::io::Reader;
use bevy_asset::{Asset, AssetApp, AssetLoader, AssetServer, LoadContext};
use bevy_audio::{AddAudioSource, AudioPlugin, AudioSource, Decodable};
use bevy_log::warn;
use bevy_reflect::TypePath;
use rodio::Source;
use sf_vfs::{SharedVfs, VfsPath};

/// A sound a decoder has opened once: it can be played.
#[derive(Asset, Clone, Debug, TypePath)]
pub struct Sound {
    source: AudioSource,
    length: Option<Duration>,
}

impl Sound {
    /// How long it plays, as its header says (an mp3 without a table of contents: from its first frames, so about); `None`: it does not say.
    #[must_use]
    pub fn length(&self) -> Option<Duration> {
        self.length
    }
}

impl Decodable for Sound {
    type Decoder = <AudioSource as Decodable>::Decoder;

    fn decoder(&self) -> Self::Decoder {
        self.source.decoder()
    }
}

/// Why a file is no [`Sound`].
#[derive(Debug, thiserror::Error)]
pub enum SoundError {
    #[error("{}cannot read it: {error}", from_mod(.origin.as_ref()))]
    Read { origin: Option<String>, error: std::io::Error },
    #[error("{}not a sound this game can play ({why})", from_mod(.origin.as_ref()))]
    Broken { origin: Option<String>, why: String },
}

fn from_mod(origin: Option<&String>) -> String {
    origin.map(|o| format!("from {o}: ")).unwrap_or_default()
}

/// Loads [`Sound`]s. `vfs` names the mod a broken file came from.
#[derive(TypePath)]
pub struct SoundLoader {
    vfs: Option<SharedVfs>,
}

impl SoundLoader {
    /// The mod (VFS source) whose copy of `path` wins.
    fn origin(&self, path: &Path) -> Option<String> {
        let vfs = self.vfs.as_ref()?.load();
        let source = vfs.resolve(&VfsPath::new(path.to_str()?).ok()?)?;
        Some(vfs.source(source).label().to_owned())
    }
}

impl AssetLoader for SoundLoader {
    type Asset = Sound;
    type Settings = ();
    type Error = SoundError;

    async fn load(&self, reader: &mut dyn Reader, (): &(), load: &mut LoadContext<'_>) -> Result<Sound, SoundError> {
        let path = load.path().path().to_owned();
        let mut bytes = Vec::new();
        if let Err(error) = reader.read_to_end(&mut bytes).await {
            return Err(SoundError::Read { origin: self.origin(&path), error });
        }
        let broken = |why: String| SoundError::Broken { origin: self.origin(&path), why };
        let cut = wav_fault(&bytes).map_err(|why| broken(why.to_owned()))?;
        let source = AudioSource { bytes: bytes.into() };
        let length = rodio::Decoder::builder()
            .with_byte_len(source.bytes.len() as u64)
            // What an mp3's length is estimated for.
            .with_seekable(true)
            .with_data(Cursor::new(source.clone()))
            .build()
            .map_err(|e| broken(e.to_string()))?
            .total_duration();
        if let Some(missing) = cut {
            let origin = from_mod(self.origin(&path).as_ref());
            warn!("audio: {}: {origin}cut off, {missing} bytes are missing: it ends early", path.display());
        }
        Ok(Sound { source, length })
    }

    fn extensions(&self) -> &[&str] {
        &["wav", "mp3", "ogg", "oga", "flac"]
    }
}

/// What a wav's header gives away before it is decoded: how many bytes of sound the file lacks (it
/// still plays up to there), or a sample rate of 0, over which the decoder divides.
fn wav_fault(bytes: &[u8]) -> Result<Option<usize>, &'static str> {
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Ok(None);
    }
    let word = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?));
    let mut at = 12;
    while let Some(len) = word(at + 4) {
        let body = at + 8;
        match &bytes[at..at + 4] {
            b"fmt " if word(body + 4) == Some(0) => return Err("its sample rate is 0"),
            // A recorder that never closed the file leaves the largest number: no claim to check.
            b"data" if len != u32::MAX => return Ok((body + len as usize).checked_sub(bytes.len()).filter(|n| *n > 0)),
            b"data" => break,
            // Chunks start on even bytes.
            _ => at = body + (len as usize).next_multiple_of(2),
        }
    }
    Ok(None)
}

/// Registers the asset and its loader, once every plugin is in (`Plugin::finish`). Without an asset server nothing can be played; without
/// Bevy's `AudioPlugin` (tests) sounds load and none starts.
pub(crate) fn add(app: &mut App, vfs: Option<SharedVfs>) {
    if !app.world().contains_resource::<AssetServer>() {
        warn!("audio: no asset server (add AssetPlugin): the game stays silent");
        return;
    }
    if app.is_plugin_added::<AudioPlugin>() {
        app.add_audio_source::<Sound>();
    } else {
        app.init_asset::<Sound>();
    }
    app.register_asset_loader(SoundLoader { vfs });
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use bevy_app::TaskPoolPlugin;
    use bevy_asset::io::AssetSourceId;
    use bevy_asset::{AssetLoadFailedEvent, AssetPlugin, Assets, Handle};
    use bevy_ecs::message::Messages;
    use sf_vfs::{MemSource, Vfs};

    use super::*;

    /// A mono 16-bit wav of `samples` samples.
    pub(crate) fn wav(samples: u16) -> Vec<u8> {
        let data = u32::from(samples) * 2;
        let mut out = b"RIFF".to_vec();
        out.extend((36 + data).to_le_bytes());
        out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        out.extend(8000u32.to_le_bytes());
        out.extend(16000u32.to_le_bytes());
        out.extend(b"\x02\0\x10\0data");
        out.extend(data.to_le_bytes());
        out.resize(out.len() + data as usize, 0);
        out
    }

    /// An app that loads sounds out of the mod "Loud Mod", without a sound device.
    pub(crate) fn asset_app(files: MemSource) -> (App, SharedVfs) {
        let vfs = Arc::new(Vfs::builder().mount(files).build());
        let mut app = App::new();
        app.register_asset_source(AssetSourceId::Default, sf_vfs::bevy::asset_source(vfs.clone()));
        app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()));
        (app, SharedVfs::new(vfs))
    }

    /// Runs frames until `done`, ten seconds at the longest.
    pub(crate) fn run_until(app: &mut App, what: &str, mut done: impl FnMut(&mut App) -> bool) {
        let start = Instant::now();
        while !done(app) {
            assert!(start.elapsed() < Duration::from_secs(10), "never: {what}");
            app.update();
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Loads one file; its sound, or the asset server's error line.
    fn load(name: &str, bytes: Vec<u8>) -> Result<Sound, String> {
        let (mut app, vfs) = asset_app(MemSource::new("Loud Mod").with(name, bytes));
        add(&mut app, Some(vfs));
        let handle: Handle<Sound> = app.world().resource::<AssetServer>().load(name.to_owned());
        let settled = |app: &mut App| {
            let state = app.world().resource::<AssetServer>().load_state(&handle);
            state.is_loaded() || state.is_failed()
        };
        run_until(&mut app, "loaded or failed", settled);
        let failed: Vec<_> = app.world_mut().resource_mut::<Messages<AssetLoadFailedEvent<Sound>>>().drain().collect();
        if let Some(sound) = app.world().resource::<Assets<Sound>>().get(&handle) {
            assert!(failed.is_empty(), "{failed:?}");
            return Ok(sound.clone());
        }
        assert_eq!(failed.len(), 1, "one error, one line");
        Err(failed[0].error.to_string())
    }

    #[test]
    fn a_good_file_plays_whatever_its_name_says() {
        assert_eq!(load("sound/bell.wav", wav(64)).unwrap().decoder().count(), 64);
        assert_eq!(load("sound/bell.mp3", wav(64)).unwrap().decoder().count(), 64, "a wav renamed to mp3");
        assert_eq!(load("sound/hush.wav", wav(0)).unwrap().decoder().count(), 0, "mods silence a sound with an empty file");
    }

    #[test]
    fn a_sound_knows_its_length() {
        assert_eq!(load("sound/bell.wav", wav(4000)).unwrap().length(), Some(Duration::from_millis(500)));
    }

    #[test]
    fn a_file_that_cannot_be_decoded_is_no_sound_and_names_its_mod() {
        let whole = wav(64);
        let mut no_rate = wav(64);
        no_rate[24..28].fill(0);
        let broken = [
            ("sound/text.wav", b"not audio".to_vec()),
            ("sound/text.mp3", b"not audio".to_vec()),
            ("sound/empty.wav", Vec::new()),
            ("sound/cut_in_fmt.wav", whole[..22].to_vec()),
            ("sound/cut_before_data.wav", whole[..36].to_vec()),
            ("sound/no_rate.wav", no_rate),
        ];
        for (name, bytes) in broken {
            let line = load(name, bytes).expect_err(name);
            assert!(line.contains(name) && line.contains("Loud Mod"), "{line}");
        }
    }

    /// Cut anywhere, a file is refused or plays what is left; its decoder never panics.
    #[test]
    fn a_wav_cut_at_any_byte_fails_or_ends_early() {
        let whole = wav(16);
        for len in 0..whole.len() {
            if let Ok(sound) = load("sound/cut.wav", whole[..len].to_vec()) {
                assert!(len >= 44 && sound.decoder().count() <= (len - 44) / 2, "{len} bytes");
                assert_eq!(wav_fault(&whole[..len]), Ok(Some(whole.len() - len)));
            }
        }
        assert_eq!(wav_fault(&whole), Ok(None));
    }
}
