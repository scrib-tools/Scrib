# Ledger: audio

Format: `date | tried | result | verdict | commit or doc`. Newest first.

2026-12-22 | Battle and death music from `sf.audio.music` records, by who fights the player (`AiCombat`) | `AiCombat` alone never ends: `decide_combat` skips dormant bodies, so a corpse or an enemy left behind keeps it; counted only without `Dormant` and alive. Asking for a mood only when another plays left an old wish behind once `min_hold_s` > 0: asked every frame now. An empty battle folder no longer silences the calm music. Headless with made-up tracks through `mw_audio_bevy::add`; not run in the game, nothing said about the sound | Kept, off (`audio.music.battle`), AU-7 | specs/audio.md "Moods"
