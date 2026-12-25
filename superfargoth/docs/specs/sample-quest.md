# The sample's quest: a yard, a key, a locked door

A quest in `levels/start.ron` of [the sample](sample.md): two people, one foe, one door, written in files alone. Row `sample-quest`. The game does not use it.

## Industry comparison

Opened 2026-12-25:
- **OpenMW** ([door.cpp](https://raw.githubusercontent.com/OpenMW/openmw/master/apps/openmw/mwclass/door.cpp)): a door names its key; using it searches the bag, unlocks, says which key was used, and the key
  stays. Without it: a sound (`LockedDoor`), no words of its own.
- **Quake** ([doors.qc](https://raw.githubusercontent.com/id-Software/Quake/master/QW/progs/doors.qc)): without the key it says which one is needed and plays a sound; with it the key is taken, and the door stays open for good.
- **Endless Sky** ([intro missions.txt](https://raw.githubusercontent.com/endless-sky/endless-sky/master/data/human/intro%20missions.txt)): the first mission is a text file: one person asks, one can decline, one errand, then the payment.

Taken: the key is looked for in the bag, not in the hand, and stays (OpenMW); the door says that it is locked before one tries (its prompt is "Locked"); asked, declined, asked again, paid (Endless Sky).
Pages of the makers of The Witcher 3 on quests could not be opened from the cloud, so nothing is claimed about them.

## Reuse check

Quest, steps, dialogue, loot, fight, door, and states of an object by a use (`sf.interact.outcome` `adds`) are there. `requires` of a verb reads the object's states and its
user's tags as one set (`sf_interaction_bevy/src/activate.rs` `offered_verbs`). Missing in the sample: the user had no tags. New: **what one carries is a tag, `has.<item>`** (`src/usable.rs`).
`sf_crime`'s locks (levels, picks, bashing, offences) are not used: a key and a door need none of it.

## Owner

The page: `docs/reviews/sheet-sample-quest-2026-12-25.html` (A free her; B she asks a favour; C several ways in). Owner, 2026-12-25, 18:00: "B (free her, then the favour, truth or lie); the key stays with the player: yes."
Built: B. That the lie pays with Gwen's blade and cannot be taken back: (decided by the agents, owner to confirm).

## How it works

- `records/yard.ron` holds all of it: Finn, Gwen, the thief, what he has on him, the key, the kind of door, the steps and every rule. Words: `l10n/en/sample.ftl`. Places: `levels/start.ron`.
- Steps: 10 get the key, 20 unlock the yard, 30 tell Finn, then 40, over: he has the truth and pays five pearls; or 35, he believes the lie, and 50, over: Gwen has paid
  her blade. What each of them says afterwards reads the step the quest ended on. The key put down again: back to 10.
- Any order counts: the thief beaten, the yard open or Gwen met before Finn asks.
- One more locked door needs a file: a kind that asks for `has.<its key>`, and an outcome that adds its own `unlocked` state.
- After a load the door is locked again, as no save holds an object's state (`sample.md` "What the engine lacks" 18). The key stays, so nobody is stuck.
