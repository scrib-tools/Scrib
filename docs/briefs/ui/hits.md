# Hits one can feel (lane combat, `claude/ui-hits`, `UI-PASS.md` on `claude/orders`)
The owner, after the cave fight: "it also lacks feedback: we don't have a lot of info to know when we actually hit (FX, sound?)", and "felt very hard without changing my stats".

## What plays when a blow lands, before this branch (read from the code of batch 18, 2026-12-25)
| What | Before | On in the game | Seen or heard by the owner |
|---|---|---|---|
| Sound of a hit | The struck armour's, then the wound's; always at the same pitch, the same for a dagger and an axe | yes | scene run with sound, no verdict on it |
| Sound of a swing, a miss | none | - | - |
| Sound of a guarded blow | The armour's; on bare flesh and creatures none | partly | no |
| A wall struck | none (dust is built) | off | no |
| Stop | 0.05 to 0.10 s, both sides | yes | confirmed (CB-1) |
| Camera shake | light hit about 0.03 degrees: not to be seen | yes | no verdict |
| Pad rumble | small, by weight | yes | not said |
| First person: view kick | 0.7 to 1.2 degrees, the one who strikes only | yes | no verdict of its own |
| Blood, sparks, splinters | built, a record per material | **off** (`fx.enabled`) | never |
| The struck body gives | built | **off** (`combat.flinch.enabled`) | never |
| Reel when the poise breaks, push | built | yes | failed: light hits show nothing (BG-195) |
| Red edge when hurt | on the attacker's side | yes | confirmed |
| Bar over the foe | with a trail of what was taken; it shows on a miss too | yes | passed (CB-18) |
| Cry of pain or death | none | - | - |
