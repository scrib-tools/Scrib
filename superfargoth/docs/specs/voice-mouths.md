# Mouths that follow the voice

Status 2026-12-26 (PA-1): built, off, seen by nobody yet. The first step of [dialogue-presentation.md](dialogue-presentation.md)
"Gaze and talk". Switch `audio.mouth.enabled`; scene `level-talk-lab`, panel row "Mouths move with the voice". Voices play in dev builds only.

## Goal
Who is heard speaking moves the mouth with the voice and closes it at the end. No lip shapes: those are the viseme bake (DQ-32).

## Industry comparison
Opened on 2026-12-26.
| Who | What it does |
|---|---|
| [OpenMW](https://gitlab.com/OpenMW/openmw/-/blob/067accb586577ba01632f4ee1f4ea6680493dde5/apps/openmw/mwrender/npcanimation.cpp) `HeadAnimationTime::update` | The loudness of the line picks the time on the head's talk segment, doubled "(most voices are not very loud)", at most 1; no blinking meanwhile |
| [JALI](https://www.dgp.toronto.edu/~elf/JALISIG16.pdf) (SIGGRAPH 2016) | Sound and transcript give phonemes; jaw and lips are separate controls, their strength from the voice's intensity and pitch |
| [Rhubarb](https://github.com/DanielSWolf/rhubarb-lip-sync) (MIT) | Offline: six to nine mouth shapes from the sound file |

Ours: OpenMW's rule. The others need mouth shapes the old heads do not have (one talk segment each).

## Reuse check
In the engine already: the loudness of a line (`Envelope`, 20 a second, `LipSync` on the speaker) and the face that opens by a loudness (`Talking`).
No crate joins them. Rule only from OpenMW, no code taken.

## Owner
2026-12-26, choosing number 1 of `docs/reviews/papers-2026-12-26.html`: "to add to the todolist right now".

## Design
`mw_audio_bevy/src/mouths.rs`: `Talking = LipSync.level x audio.mouth.gain` while the line plays; line over or switch off, `Talking` goes. One that
another system set is left alone. Our envelope is measured against the line's loudest moment, so the face no longer doubles it: doubled, everything
over half the peak would hold the mouth wide open.

| Tunable | Default | Range | Source |
|---|---|---|---|
| `audio.mouth.enabled` | false | | off until the owner's look (AU-12) |
| `audio.mouth.gain` | 1 | 0-3 | Guess |

Tests: `mouths_tests` (switch, slider, end of a line), `faces::tests`. Cost: a query over the few who speak; not measured.
