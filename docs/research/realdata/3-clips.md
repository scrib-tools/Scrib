# Clips of people, creatures and riders (for `ride`, `moves`, `bodies`)

Read 25 December 2026 from the owner's Morrowind, Tribunal and Bloodmoon archives: all 162 animation files (`.kf`), their text keys, the travel of the root (`Bip01`, else `Root Bone`), and
the skeletons posed by those tracks; Python on the laptop (`.sessions/night/local/realdata/`, untracked). Numbers only. Nobody compared them with the game on screen.
Units: 1 game unit = 0.9144 / 64 m = 1.429 cm. Speed = level travel of the root over the loop, divided by its seconds. Times `a/b/c` = seconds **before the loop / the loop / after the loop**.

**What the lanes should know**
- `ride`: **there is one rider in the data**: Bloodmoon's Riekling Raider (`BM_riekling_mounted`, `r\icemraider.nif`), rider and boar in one skeleton and one set of clips. No clip for getting on or off, no reins, no human rider, no seat on a guar.
- `moves`: **no file has a separate start, stop, pivot or half-turn clip**, but almost every walk and run has a way in and a way out around its loop: it starts in the standing pose, takes a step into the loop, and ends in the standing pose again. Turn clips step on the spot; the turn itself is not in them.
- `bodies`: knockdown and knockout exist for people and for nearly every creature, and **getting up is the end of the same clip**, never a clip of its own. The five hit clips sway the hip by 7 to 23 cm and come back; no clip stumbles away.

## 1. People (`xbase_anim.kf`, men and women; women have their own walk; `xbase_animkna.kf`, Khajiit and Argonian)

| Clip | Loop speed m/s | in/loop/out s | Travel in, out m | Steps in the loop |
|---|---|---|---|---|
| walk forward, men | 2.20 | 0.20/1.00/0.13 | 0.38, 0.33 | 2 of 1.10 m |
| walk forward, women | 1.80 | 0.20/1.07/0.07 | 0.07, 0.56 backwards | 2 of 0.96 m |
| walk forward, beasts | 1.41 | 0.20/1.07/0.07 | 0.10, 0.69 | 2 of 0.75 m |
| walk back, men | 2.21 | 0.13/1.00/0.20 | 0.32, 0.38 | 2 of 1.10 m |
| walk left or right, men | 1.73 | 0.13/0.93/0.27 | 0.44 left or 0.22 right, 0.19 back the other way | 2 |
| run forward, men | 3.18 | 0.20/0.93/0.20 | 0.43, 0.37 | 2 of 1.49 m |
| run back, men | 3.23 | 0.20/0.93/0.20 | 0.30, 0.51 | 2 |
| run left or right, men | 1.49 | 0.13/1.00/0.20 | under 0.1, 0.2 to 0.3 | 2 |
| run forward, beasts | 2.89 | 0.20/0.93/0.20 | 0.71, 0.78 | 2 of 1.35 m |
| sneak forward, back | 0.48 | 0.13/3.07/0.13 | 0.09, 0.21 | 2 of 0.73 m |
| sneak left, right | 0.38 | 0.20/2.93/0.20 | 0.4 to 0.5, 1.5 back the other way | 2 |
| turn left, right | 0 | 0.13/0.73 to 0.80/0.07 to 0.13 | 0 | 2 on the spot |
| swim forward, men | 1.50, fast 2.21 | 0.33/1.67/0.33, fast 0.33/1.00/0.33 | | |
| swim forward, beasts | 0.91 both | 0.33/2.00/0.33 | | |
| jump | | 0.27/0/0.40 | root lifts 3 cm (beasts 22 cm) | `land` at 0.40 s |

- **Walk out of standing, men.** Standing: left foot 2 cm behind the root, right foot 4 cm ahead. First frame of the walk: the same pose to the degree. Loop start: left 41 cm behind, right 35 cm ahead, so the **right foot takes the first step**, in 0.20 s. Loop stop is that same pose; in 0.13 s the feet are back in the standing place while the root goes 0.33 m. That is far faster than a real step.
- Forward and back walk begin and end in the relaxed idle. The run begins there and ends with the feet of the fighting stance (left 1 cm ahead, right 15 cm behind). The one-handed walk, run and turn begin and end in the fighting stance; the bare-hands walk does not start from the standing pose (feet 27 ahead, 39 behind).
- Foot marks (`SoundGen: Left`, `Right`) sit in the clips. Men's walk: right at 0.33 s, left at 0.87 s after the clip's start; run: 0.53 and 1.00 s; turn left: left 0.27, right 0.67 s; turn right: right 0.33, left 0.73 s.
- `swimturnleft` has no `loop stop` key in both people files: a reader that needs it finds no loop.
- Idles: `idle` to `idle9`, 2.7 to 18.7 s; idle2 (men) and idle5 (women) step to a new place and back.

## 2. Knockdown, knockout and hits, people (`xbase_anim.kf`)

| Clip | Seconds | What the body does (hip height; tilt of the trunk from upright) |
|---|---|---|
| knockdown | 2.67, no loop | stands until 0.5 s; hip from 105 to 45 cm by 0.8 s; lowest 36 cm, tilt 64 degrees, 1.4 to 2.0 s, about 50 cm from the start, forward and to the left: never flat; **gets up 2.0 to 2.6 s** and ends in the fighting stance where it began |
| knockout | 1.00/0.73/1.60 | falls 0.6 to 1.0 s to lying flat (hip 21 cm, tilt 97), 1.1 m from the start, forward and to the left; lies in the loop; **gets up in 1.6 s** to the relaxed idle, 1.0 m from the start |
| hit1 to hit5 | 1.00, 1.13, 1.00, 1.00, 1.00 | hip moves at most 9, 7, 23, 20, 16 cm, trunk tilts at most 18, 14, 18, 14, 19 degrees, then back to the fighting stance |
| deathknockdown, deathknockout | 1.33, 1.33 | start from the lying pose of the two clips above |
| swimknockdown, swimknockout | 3.00; 0.33/3.33/0.33 | the hip stays at swimming height |

So a get-up clip can be cut out of these: knockdown from 2.0 s, knockout from its `loop stop`. Which side of the body is down was not measured: look before using them for a fall on the back.
Beasts: the same names and times. Werewolf (`wolf\xskin.kf`): knockdown 6.67 s, knockout 1.67/1.33/4.00 s.

## 3. The Riekling on its boar (`xicemraider.kf`)

| | Value |
|---|---|
| Clips | idle, idle2, idle3, walk, run, turn left, turn right, attack1 to 3, hit1, hit2, knockdown (2.80 s), knockout (1.13/2.40/0.60 s), death1, two deaths from the ground. No walk back, no jump, no swim |
| Walk, run | 0.75 and 3.45 m/s, 0.20/1.47/0.87 and 0.40/0.67/0.40 s: the boar's own (`xmount.kf`), key for key the same speeds |
| Size | rider and boar 144 cm high; boar alone 87 cm; the boar's back 62 to 82 cm; the Riekling on foot 112 cm |
| Seat | the rider hangs on the boar's lower spine bone (`A_Bip01 Spine`); hip 22 cm above it and 1 to 3 cm behind, the same in idle, walk and turn |
| Hip above the ground | idle 81 cm; walk 85 to 90; run 86 to 104, so 18 cm up and down |
| Run | the hip slides 8 cm ahead to 10 cm behind the bone, the knees open from 89 to 121 degrees: the rider stands up in the stirrups' place |
| Legs | knees 92 degrees (idle, walk, turn), feet 54 cm apart in idle, 44 in walk |
| Trunk | leans forward 26 degrees in idle, about upright in walk, 3 to 37 in the run |
| Hands | shield left, spear right; nothing holds the animal |

## 4. Animals one could ride

Back = highest point within 10 cm of the middle line, along the trunk, in the idle pose; width = across, in the 20 cm under it.

| Animal | Stands (w x l x h, cm) | Back height, cm | Width, cm | Walk, run m/s | Note |
|---|---|---|---|---|---|
| Guar | 187 x 455 x 226 | 178 over the hips, 199 to 223 further on | 47 to 71 | 1.94, 5.28 | tail is about 2 m of the length; hip 145 |
| Pack guar | 180 x 452 x 244 | 206 to 231 with the load | up to 142 | 2.11, 5.28 | its pack is part of the body's mesh, no node of its own |
| Kagouti | 223 x 333 x 228 | 185 to 224 | 45 to 103 | 1.98, 7.53 | |
| Alit | 194 x 254 x 194 | 162 to 190 | 52 to 117 | 2.10, 5.62 | |
| Durzog | 277 x 426 x 213, scale 0.8 to apply | 119 to 188 | 47 to 96 | 2.21, 5.51 | |
| Bear | 92 x 204 x 112, scale 1 to 2 | 100 to 111 | 48 to 66 | 0.61, 2.94 | |
| Wolf | 67 x 215 x 83, scale 1 to 1.4 | 68 to 73 | 30 to 52 | 0.85, 2.77 | |
| Boar | 128 x 185 x 87 | 62 to 82 | 51 to 81 | 0.75, 3.45 | |
| Silt strider | 582 x 1788 x 1981 | | | none | not a creature: an activator with idle and idle2 (26.6 s each), no walk |

A guar's back is higher than a man's eyes (a man stands 1.88 m): sitting on it, the hip is at 2 m or more. Guar turn: 0.80 s a loop. Guar walk: 0.27/1.20/0.67, run 0.13/0.87/1.40; both begin and end standing (under 1 cm). Its knockdown is 0.53 s, its knockout falls on the side in 0.73 s and rises in 0.80 s.

## 5. All creatures

Game settings beside the clip speeds: `fMinWalkSpeedCreature` 5, `fMaxWalkSpeedCreature` 300, `fBaseRunMultiplier` 1.75 (units a second; most creatures have Speed 50). The clip's speed is not the speed the game moves them at.
Size = width x length x height of the mesh in the first idle pose, before the record's scale, horns, tails and weapons included. A dash = the clip or its loop key is missing. Creatures without a `.kf` of their own: Golden Saint, Lich, `BM_werewolf_default`.

| Mesh | Creatures | Size, cm | Walk m/s | Run m/s | Walk s | Run s | Turn left s | Knockdown s | Knockout s |
|---|---|---|---|---|---|---|---|---|---|
| `guar` | Corky, Dead Guar +2 | 187 x 455 x 226 | 1.94 | 5.28 | 0.27/1.2/0.67 | 0.13/0.87/1.4 | 0/0.8/0 | 0.53 | 0.73/0/0.8 |
| `bonewalker` | Bonewalker, Lesser Bonewalker | 93 x 108 x 169 | 0.58 | 2.10 | 0.8/2.27/0.67 | 0.4/1.47/0.27 | 3.73 | 1.53 | 0.87/0.87/2.13 |
| `guar_withpack` | Pack Guar, Rollie the Guar +1 | 180 x 452 x 244 | 2.11 | 5.28 | 0.27/1.2/0.67 | 0.13/0.87/1.4 | 0.27/1.2/0.67 | 0.4 | 0.8/0/0.8 |
| `clannfear` | Clannfear | 120 x 333 x 166 | 0.68 | 3.47 | 0.27/1.6/1.27 | 0.13/0.8/0.47 | 0/0.6/0.07 | 2 | 0.67/0/1.27 |
| `duskyalit` | Alit, Blighted Alit +1 | 194 x 254 x 194 | 2.10 | 5.62 | 0.27/1.13/0.2 | 0.13/0.87/0.2 | 0/1/0 | 0.4 | 0.67/0.6/0.93 |
| `leastkagouti` | Blighted Kagouti, Diseased Kagouti +2 | 223 x 333 x 228 | 1.98 | 7.53 | 0.27/1.07/0.27 | 0.07/0.87/0.27 | 1.13 | 1.6 | 0.6/1.67/0.93 |
| `cavemudcrab` | Diseased Mudcrab, Mudcrab | 217 x 252 x 118 | 1.35 | 2.61 | 0.27/4/0.27 | 0.13/2.07/0.13 | 0.2/0.53/0.27 | 2.13 | 0.87/0.4/0.87 |
| `scamp_fetch` | Creeper, Dead Scamp +2 | 79 x 160 x 165 | 0.34 | 4.00 | 0.8/3.33/2 | 0.6/1.07/1.13 | 0.33/1.2/0.73 | 1.67 | 0.73/1.07/1.93 |
| `dreugh` | Dreugh, Dreugh Warlord | 129 x 236 x 306 | 6.56 | 8.46 | 1.07/3.27/1.07 | 0.87/2.53/0.87 | 0/3.27/0 | 0.67 | 0.2/0.4/0.67 |
| `minescrib` | Blighted Scrib, Diseased Scrib +3 | 99 x 125 x 48 | 0.61 | 1.07 | 0.2/1.87/0.2 | 0.33/1.07/0.33 | 0.33/1.6/0.33 | 0.47 | 0.27/0.4/0.53 |
| `slaughterfish` | Old Blue Fin, Slaughterfish | 91 x 272 x 44 | 4.57 | 9.14 | 0/1/0.13 | 0/1/0.13 | 0.2/0.67/0.2 | 0.73 | 0.53/0.27/0.2 |
| `nixhound` | Blighted Nix-Hound, Nix-Hound | 124 x 283 x 159 | 0.98 | 5.36 | 0/1.6/0 | 0.47/0.6/0.6 | 0.07/1.53/0 | 0.67 | 1.33/1.47/0.8 |
| `skeleton` | Beldoh the Undying, Crippled Skeleton +11 | 59 x 58 x 188 | - | - | - | - | - | - | - |
| `kwama worker` | Diseased Kwama Worker, Kwama Worker | 161 x 245 x 140 | 0.42 | 4.15 | 0/2.5/0 | 0.25/0.62/0.33 | 1.21/2.38/1.21 | 0.71 | 0.71/1.17/0 |
| `kwama warior` | Blighted Kwama Warrior, Kwama Warrior | 140 x 204 x 228 | 0.81 | 2.38 | 0/1.21/0 | 0.21/0.62/0.21 | 0/1.21/0 | 1.42 | 1/0.21/0.42 |
| `kwama queen` | Kwama Queen | 207 x 635 x 247 | - | - | - | - | - | 0.58 | 0.38/0.83/0.38 |
| `ashghoul` | Ash Ghoul, Dagoth Aladus +22 | 77 x 90 x 190 | 1.42 | 2.39 | 0.4/1.07/0.47 | 0.33/1.07/0.27 | 0/0.73/0 | 4.27 | 3.2/0.93/1.67 |
| `ancestorghost` | Ancestor Ghost, Ancestor Guardian +7 | 93 x 76 x 195 | 0.63 | 3.13 | 1.6/3.07/1.6 | 0.6/1.33/1.33 | 0.33/0/0.47 | 2 | 1.07/1.27/0.73 |
| `ashslave` | Ash Slave | 79 x 92 x 178 | 1.35 | 2.15 | 0.4/1.07/0.47 | 0.6/1.13/0.53 | 0/0.8/0 | 4.13 | 3.4/1.07/1.8 |
| `ashzombie` | Ash Zombie | 62 x 90 x 176 | 0.97 | 2.15 | 0.4/1.33/0.6 | 0.6/1.13/0.53 | 0/0.8/0 | 3.53 | 2.47/0.73/1.8 |
| `shalk` | Blighted Shalk, Diseased Shalk +1 | 142 x 198 x 83 | 0.89 | 2.69 | 0/1.53/0.07 | 0/0.47/0.07 | 0/1.6/0 | 2.87 | 0.53/0.8/0.6 |
| `netch_bull` | Bull Netch, Giant Bull Netch | 454 x 718 x 1068 | 4.27 | - | 0.47/2.67/1.07 | - | 0.47/2.67/1.07 | 3.33 | 0.8/2.53/0 |
| `netch_betty` | Betty Netch | 232 x 222 x 454 | 3.25 | 10.21 | 1.2/2.27/0.33 | 0.8/1.47/0.27 | 1.2/2.27/3.07 | 4.4 | 0.87/3.53/0 |
| `bonelord` | Bonelord | 83 x 76 x 218 | 1.79 | 5.36 | 0.4/2.4/0.4 | 0.27/1.6/0.27 | 0.2/0/0.2 | 0.67 | 0.6/0.33/0.27 |
| `sphere_centurions` | Centurion Sphere, Shock Centurion +1 | 214 x 144 x 224 | 2.35 | 3.76 | 0.47/1.6/0.87 | 0.33/1/0.6 | 0.47/1.6/0.93 | 3.8 | 0.8/0.27/0.73 |
| `g_centurionspider` | Centurion Spider, Spider Centurion | 154 x 136 x 76 | 0.37 | 1.48 | 1.33/2.67/2.67 | 0.33/0.67/0.67 | 0/0.53/0.07 | 2.4 | 0.53/1.07/0.6 |
| `cliffracer` | Blighted Cliff Racer, Cliff Racer +1 | 590 x 658 x 241 | 42.73 | 32.45 | 0/1.73/0 | 0/2.53/0 | 0.33/1.2/0.53 | 3 | 1.27/1.2/0.53 |
| `corprus_stalker` | Corprus Stalker | 89 x 60 x 184 | 0.35 | 1.07 | 0.8/2.93/0.27 | 0.53/1.2/0.2 | 0/1.07/0 | 5.93 | 2/2.27/2.47 |
| `daedroth` | Daedroth, Hrelvesuu +1 | 132 x 127 x 164 | 0.48 | 3.29 | 1.67/3.4/0.93 | 0.53/1.6/0.8 | 1.73/3.33/0.93 | 4.33 | 3.13/1/2.27 |
| `dremora` | Anhaedra, Dremora +4 | 81 x 57 x 188 | - | - | - | - | - | - | - |
| `dwarvenspecter` | Dahrk Mezalf, Dwarven Spectre +1 | 78 x 87 x 173 | 1.31 | 2.86 | 0.4/1/0.53 | 0.67/1/0.53 | 0/0.8/0 | 4.27 | 2.6/0.73/0.93 |
| `atronach_fire` | Flame Atronach | 136 x 117 x 226 | 1.41 | 3.96 | 0.53/1.27/0.6 | 0.33/0.8/0.33 | 0.27/0.53/0.27 | 0.8 | 0.6/0.6/0.67 |
| `atronach_frost` | Dire Frost Atronach, Frost  Atronach +1 | 149 x 107 x 238 | 0.65 | 2.77 | 0.8/2.67/0.8 | 0.47/1.33/0.47 | 0/2.93/0 | 0.87 | 0.93/0.07/0.93 |
| `kwama forager` | Kwama Forager | 33 x 123 x 27 | 0.21 | 2.04 | 0.13/1.47/0 | 0.13/1.07/0.33 | 0.4 | 1.07 | 0.53/0.13/0.13 |
| `lame_corprus` | Lame Corprus  | 83 x 76 x 174 | 0.50 | 1.34 | 0/2.27/0 | 0/1.6/0.13 | 0/0.6/0 | 1.8 | 0.8/0.13/0.87 |
| `clannfear_daddy` | Ogrim, Ogrim Titan | 279 x 203 x 262 | 0.93 | 2.80 | 0.53/2.07/1 | 0.4/1.33/0.93 | 0/0.93/0.13 | 2.13 | 0.8/0.2/0.93 |
| `steam_centurions` | Advanced Steam Centurion, Steam Centurion +1 | 172 x 87 x 205 | 0.54 | 4.03 | 0.53/2.27/0.67 | 0.27/1/0.53 | 0/1.07/0.07 | 0.93 | 1.07/0.73/0.33 |
| `atronach_storm` | Storm Atronach | 166 x 136 x 243 | 0.45 | 2.49 | 1.67/3.33/1.67 | 0.4/1.67/0.4 | 1.67/3.27/1.73 | 1.67 | 1.67/1.6/1.73 |
| `rust rat` | Blighted Game Rat, Blighted Rat +7 | 48 x 225 x 56 | 0.41 | 3.12 | 0.67/1.47/0.53 | 0.47/0.8/0.8 | 0.67/1.47/0.8 | 1.33 | 1.33/1.13/0.67 |
| `hunger` | Hunger | 86 x 319 x 163 | 1.91 | 5.55 | 0.73/1.33/0.67 | 0.53/0.93/0.6 | 0/1.53/0.07 | 1.6 | 1.6/0/1.33 |
| `ascendedsleeper` | Ascended Sleeper, Dagoth Fandril +13 | 147 x 183 x 198 | 1.54 | 3.09 | 0.67/1.33/0.67 | 0.33/0.67/0.33 | 0.33/0.33/0.33 | 2.2 | 0.73/1.07/0.4 |
| `ashvampire` | Dagoth Araynys, Dagoth Endus +5 | 89 x 87 x 222 | 1.25 | 2.10 | 0.4/1.07/0.47 | 0.33/1.2/0.27 | 0/0.73/0 | 4.27 | 3.2/0.93/1.67 |
| `byagram` | Yagrum Bagarn | 200 x 171 x 178 | - | - | - | - | - | - | - |
| `heart_akulakhan` | Heart of Lorkhan | 265 x 148 x 263 | - | - | - | - | - | - | - |
| `dagothr` | Dagoth Ur | 117 x 138 x 230 | 2.66 | 4.33 | 0.53/1.07/0.33 | 0.67/0.93/0.33 | 0/0.8/0 | 1.4 | 1/0.4/0.47 |
| `wingedtwilight` | Molag Grunda, Winged Twilight | 143 x 273 x 148 | 0.43 | 4.43 | 0.07/1.93/0 | 0.6/1.07/1.4 | 0.07/1.53/0 | 1.4 | 0.67/0/1.33 |
| `guar_white` | The White Guar | 187 x 455 x 226 | 1.94 | 5.28 | 0.27/1.2/0.67 | 0.13/0.87/1.4 | 0/0.8/0 | 0.53 | 0.73/0/0.8 |
| `greatbonewalker` | Greater Bonewalker | 136 x 89 x 196 | 0.57 | 2.42 | 0.2/2.07/0.27 | 0.2/1.33/0.47 | 0.07/0.73/0 | 0.87 | 1.07/0.8/0.33 |
| `babelfish` | Small Slaughterfish | 29 x 89 x 33 | 4.57 | 9.14 | 0/0.93/0.2 | 0/0.93/0.2 | 0.2/0.67/0.2 | 0.73 | 0.53/0.27/0.2 |
| `lordvivec` | Vivec | 70 x 37 x 191 | - | - | - | - | - | - | - |
| `goblin01` | Goblin, Goblin Footsoldier | 91 x 99 x 133 | 0.63 | 2.93 | 0.4/1.6/1.27 | 0.47/1.47/0.27 | 0/0.93/0 | 2.67 | 0.8/1.73/1.2 |
| `goblin02` | Goblin Bruiser, Goblin Handler +1 | 137 x 112 x 142 | 0.62 | 2.79 | 0.4/1.6/1.2 | 0.33/1.47/0.53 | 0.33/1.33/0.33 | 5.33 | 0.87/1.73/1.2 |
| `packrat` | Pack Rat | 85 x 225 x 80 | 0.41 | 3.12 | 0.67/1.47/0.53 | 0.47/0.8/0.8 | 0.67/1.47/0.8 | 1.33 | 1.33/1.13/0.67 |
| `goblin03` | Goblin Officer, Warchief Durgoc +1 | 137 x 122 x 159 | 0.62 | 2.79 | 0.4/1.6/1.2 | 0.33/1.47/0.53 | 0.33/1.33/0.33 | 5.33 | 0.87/1.73/1.2 |
| `fabricant_hulking` | Hulking Fabricant | 193 x 311 x 163 | 0.70 | 1.75 | 0.27/1.33/1 | 0.27/0.53/0.4 | 0.27/1.33/1 | 4.2 | 1.07/2.07/0.93 |
| `fabricant` | Verminous Fabricant | 69 x 358 x 219 | 0.87 | 3.73 | 0.87/1.67/0.6 | 0.33/1.2/0.6 | 1.73 | 6.73 | 1.53/1.8/3.4 |
| `spherearcher` | Centurion Archer | 160 x 113 x 205 | 0.71 | 1.23 | 0.4/4.8/1.07 | 0.4/2.4/1.07 | 0/2.4/0 | 1.6 | 1.4/1.87/0.8 |
| `liche_king` | Barilzar | 62 x 58 x 188 | - | - | - | - | - | - | - |
| `almelexia` | Almalexia | 83 x 32 x 198 | 1.80 | 5.17 | 0.2/1.07/0.07 | 0.13/0.67/0.07 | 0.13/0.73/0.13 | 2.67 | 1.33/0.67/0.67 |
| `almelexia_warrior` | Almalexia | 83 x 39 x 199 | 1.80 | 5.17 | 0.2/1.07/0.07 | 0.13/0.67/0.07 | 0.13/0.73/0.13 | 2.67 | 1.33/0.67/0.67 |
| `durzog_collar` | War Durzog | 277 x 426 x 213 | 2.21 | 5.51 | 0.27/1.07/0.33 | 0.47/1/0.2 | 0.27/1.07/0.27 | 0.67 | 1.33/1.47/0.8 |
| `durzog` | Diseased Durzog, Wild Durzog | 277 x 426 x 212 | 2.21 | 5.51 | 0.27/1.07/0.33 | 0.47/1/0.2 | 0.27/1.07/0.27 | 0.67 | 1.33/1.47/0.8 |
| `fabricant_imperfect` | Imperfect | 408 x 476 x 447 | 0.86 | 0.86 | 0.6/4.53/0.8 | 0.6/4.53/0.8 | 0/2.47/0 | 5 | 1/2.13/1.87 |
| `cr_draugr` | Draugr, Valbrandr draugr +1 | 83 x 73 x 145 | 0.57 | 5.51 | 1.33/1.33/0.67 | 0.67/0.67/0.67 | 0.67 | 5.33 | 2.67/1.33/4.67 |
| `bear_black_larger` | Grizzly Bear | 92 x 204 x 112 | 0.61 | 2.94 | 0.8/1.6/0.87 | 0.6/0.6/1.87 | 0/2.67/0 | 3.87 | 1.87/4.07/3 |
| `bear_brown_larger` | Plague Bear | 92 x 204 x 112 | 0.61 | 2.94 | 0.8/1.6/0.87 | 0.6/0.6/1.87 | 0/2.67/0 | 3.87 | 1.87/4.07/3 |
| `iceminion` | Dulk, Krish +2 | 87 x 80 x 112 | 1.41 | 2.26 | 0.33/0.73/0.4 | 0.2/0.87/0.67 | 0/1.6/0 | 2.8 | 0.8/2.2/0.93 |
| `icemraider` | Riekling Raider | 169 x 186 x 144 | 0.75 | 3.45 | 0.2/1.47/0.87 | 0.4/0.67/0.4 | 0/2.87/0 | 2.8 | 1.13/2.4/0.6 |
| `mount` | Tusked Bristleback | 128 x 185 x 87 | 0.75 | 3.45 | 0.2/1.47/0.87 | 0.4/0.67/0.4 | 0/2.87/0 | 2.8 | 0.8/2.27/0.6 |
| `horker` | Horker | 173 x 235 x 70 | 0.51 | 0.83 | 1.27/1.2/0.87 | 0.4/0.6/1.07 | 0/1.4/0 | 1.93 | 1/1/1.6 |
| `wolf_black` | Caenlorn Wolf, Werewolf Innocent +1 | 67 x 215 x 83 | 0.85 | 2.77 | 0.93/1.13/0.87 | 0.53/1.07/1.07 | 0/3.4/0 | 3.07 | 0.93/1.8/0.87 |
| `wolf_red` | Plague Wolf | 67 x 215 x 83 | 0.85 | 2.77 | 0.93/1.13/0.87 | 0.53/1.07/1.07 | 0/3.4/0 | 3.07 | 0.93/1.8/0.87 |
| `frostgiant` | Karstaag | 285 x 206 x 385 | 1.28 | 6.13 | 0.73/1.47/0.4 | 0.53/0.8/0.33 | 0/1.2/0 | 3.2 | 2/1.47/2.2 |
| `hircine` | Hircine, Hircine's Aspect of Guile | 199 x 94 x 258 | 1.16 | 5.64 | 0.6/1.73/0.53 | 0.67/0.8/0.8 | 0/1.4/0 | 2.07 | 0.87/1.73/2.13 |
| `spriggan` | Spriggan | 68 x 80 x 203 | 0.67 | 3.42 | 1/2/0.53 | 0.6/1.07/0.67 | 0/1.27/0 | 3.2 | 1/1.6/2.27 |
| `horker_larger` | Horker | 173 x 235 x 70 | 0.51 | 0.83 | 1.27/1.2/0.87 | 0.4/0.6/1.07 | 0/1.4/0 | 1.93 | 1/1/1.6 |
| `swimmer` | The Swimmer | 173 x 235 x 70 | 0.51 | 0.83 | 1.27/1.2/0.87 | 0.4/0.6/1.07 | 0/1.4/0 | 1.93 | 1/1/1.6 |
| `bear_blond_larger` | Snow Bear, Spirit Bear +1 | 92 x 204 x 112 | 0.61 | 2.94 | 0.8/1.6/0.87 | 0.6/0.6/1.87 | 0/2.67/0 | 3.87 | 1.87/4.07/3 |
| `draugrlord` | Draugr Lord Aesliip | 83 x 74 x 146 | 0.57 | 5.51 | 1.33/1.33/0.67 | 0.67/0.67/0.67 | 0.67 | 5.33 | 2.67/1.33/4.67 |
| `undeadwolf_2` | Bonewolf | 53 x 199 x 83 | 1.11 | - | 0.67/0.87/0.6 | - | 0/3.4/0 | 3.07 | 0.93/1.8/0.87 |
| `wolf_white` | Snow Wolf | 67 x 215 x 83 | 0.85 | 2.77 | 0.93/1.13/0.87 | 0.53/1.07/1.07 | 0/3.4/0 | 3.07 | 0.93/1.8/0.87 |
| `udyrfrykte` | The Udyrfrykte | 157 x 210 x 200 | 1.28 | 2.12 | 0.87/1.2/0.33 | 0.27/0.87/0.73 | 0/1.27/0 | 3.53 | 1.13/1.4/2.8 |
| `raven` | Ettiene of Glenmoril Wyrd | 49 x 174 x 99 | - | - | - | - | - | - | - |
| `ice troll` | Deadly Grahl, Fearsome Grahl +2 | 206 x 190 x 288 | 1.20 | 3.43 | 0.67/1.33/0.67 | 0.4/0.8/0.47 | 1 | 3.67 | 1.67/1.33/2.33 |
| `hircine_bear_larger` | Hircine's Aspect of Strength | 127 x 224 x 131 | 0.61 | 1.60 | 0.8/1.6/0.87 | 3.07 | 1/0.93/0.73 | 3.87 | 1.87/4.07/3 |
| `hircinewolf` | Hircine's Aspect of Speed | 123 x 218 x 131 | 0.69 | 1.93 | 1.2/1.4/1.07 | 0.8/1.53/1.6 | 1.27/1.33/0.8 | 3.07 | 0.93/1.8/0.87 |

- **Start and end in the standing pose:** measured for walk, run, turn, knockdown and knockout of every row, as the mean distance of all bones from the first idle frame. It is under 8 cm for all but these (start / end, cm): `netch_betty` turnleft (17.2 / 0.7), `cliffracer` walkforward (0 / 15.5), `cliffracer` runforward (16.2 / 40.5), `cliffracer` turnleft (8.4 / 8.4), `cliffracer` knockdown (8.4 / 8.4), `cliffracer` knockout (8.4 / 8.4), `atronach_frost` knockdown (0 / 32.4), `lame_corprus` knockdown (0 / 53.9), `lame_corprus` knockout (0 / 53.9), `ascendedsleeper` walkforward (0.4 / 14.1), `ascendedsleeper` runforward (0.4 / 14.1), `almelexia_warrior` knockdown (19.4 / 19.4), `almelexia_warrior` knockout (19.4 / 19.4), `fabricant_imperfect` walkforward (0 / 42.5), `fabricant_imperfect` runforward (0 / 42.5), `fabricant_imperfect` knockdown (0 / 8.6), `fabricant_imperfect` knockout (0 / 8.6), `iceminion` knockdown (9.6 / 9.6), `iceminion` knockout (9.6 / 9.6), `mount` runforward (0 / 31.3), `draugrlord` turnleft (0 / 14.7), `ancestorghost` walkforward (0.2 / 21.3), `ancestorghost` runforward (7.6 / 28.2), `bonelord` walkforward (0 / 16.3), `bonelord` runforward (0 / 32.7), `atronach_storm` walkforward (0 / 43.2), `atronach_storm` runforward (0 / 84), `fabricant_hulking` knockout (0.1 / 25.6), `almelexia` knockdown (19.4 / 19.4), `almelexia` knockout (19.4 / 19.4), `cr_draugr` turnleft (0 / 14.7), `icemraider` runforward (0 / 31.8). For these a blend is needed at that end.
- The cliff racer's walk and run speeds (over 30 m/s) come out of the same measure; why its root travels so far was not looked into. Do not use them.
- The skeleton, Dremora, Vivec and Barilzar files hold only a few clips; their walk was not found in their own file. That they borrow the people's clips is likely, not checked.
- Creature files that no creature record uses: `xiceminion2.kf`, `xsiltstrider.kf`, `xazura.kf`, `xbm_forcefield.kf`.
