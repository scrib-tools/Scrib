# Bodies of the ten races (for `human-races`, `human-measures`)

Read 25 December 2026 from the owner's Morrowind.esm, Tribunal.esm, Bloodmoon.esm (records RACE and BODY) and the meshes and textures in their archives; Python,
`.sessions/night/local/realdata/` on the laptop (untracked). Numbers only. Nobody compared these figures with the game on screen.

**How.** The body parts of each race and sex were put on the skeleton of `base_anim.nif` (men), `base_anim_female.nif` (women), `base_animkna.nif` (Khajiit, Argonian) as OpenMW
does (`npcanimation.cpp`, `attach.cpp`: skinned parts by bone, rigid parts under their node, the left side mirrored), in the pose stored in that file (standing, right leg
forward). A girth is the hull of a cut across the bone, on the same stretch as the measure of that name in `human.ron`; left and right averaged. Hips: the seat alone, cut level.
Units: **centimetres, 1 game unit = 0.9144 / 64 m = 1.429 cm** (the number in `mw_rpg/src/travel/rules.rs`). Weight = volume (hulls of level cuts every 1.4 cm) times 980 kg/m3; a hull bridges hollows, so it is a little high.

**What the lanes should know**
- The game scales one body: `height` along the vertical, `weight` across and front to back, both from the race record. So a girth grows with `weight` alone, a length of leg or trunk with `height` alone.
- There are few bodies. Men: slim (Dark, High and Wood Elf), slim limbs with a stout chest and waist (Redguard), stout (Imperial, Breton, Nord), Orc. Women: one trunk and one arm for all eight human, elf and orc races; only neck (Orc), wrist, hand, foot and thigh differ. Khajiit and Argonian: one leg shape, trunks by sex for Khajiit, one body for both Argonian sexes. Race shows in scale, head and skin.
- The seat (`groin`) of humans, elves and orcs wears a painted loincloth picture that all races share (one for men, one for women): its colour is not skin.
- Every body is 1.88 m tall before scaling, joints at the same places. That is not a human average: a woman's waist is 55 cm and a man's 63 to 65 at that height. A solver held to likely people will not reach the women's waist; print the error.
- Khajiit and Argonian legs are bent back at the hock: `foot` runs from toe to hock, and calf, ankle and hips with thighs do not compare with a human's.

## 1. Race records and what they make

| Race | height M | height F | weight M | weight F | stands M, cm | stands F, cm | kg M | kg F |
|---|---|---|---|---|---|---|---|---|
| Redguard | 1.02 | 1.00 | 1.10 | 1.00 | 192 | 189 | 79 | 54 |
| Dark Elf | 1.00 | 1.00 | 1.00 | 0.90 | 188 | 188 | 62 | 43 |
| Imperial | 1.00 | 1.00 | 1.25 | 0.95 | 189 | 189 | 106 | 49 |
| Breton | 1.00 | 0.95 | 1.00 | 0.90 | 189 | 179 | 68 | 42 |
| Nord | 1.06 | 1.06 | 1.25 | 1.00 | 200 | 200 | 113 | 58 |
| Wood Elf | 0.90 | 1.00 | 0.95 | 0.90 | 170 | 188 | 50 | 43 |
| High Elf | 1.10 | 1.10 | 1.00 | 1.00 | 207 | 207 | 66 | 58 |
| Khajiit | 1.00 | 0.95 | 1.00 | 0.95 | 186 | 176 | 66 | 53 |
| Argonian | 1.03 | 1.00 | 1.10 | 1.00 | 191 | 186 | 84 | 67 |
| Orc | 1.05 | 1.05 | 1.35 | 1.10 | 198 | 197 | 142 | 69 |

"Stands" is sole to the top of the median head of that race and sex (heads without hair pieces).

## 2. Girths as seen in the game (scaled), cm

| Race | neck | chest | waist | hips | hips with thighs | upper arm | forearm | wrist | hand | thigh | calf | ankle |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Redguard M | 33 | 105 | 72 | 89 | 96 | 37 | 27 | 18 | 32 | 54 | 45 | 18 |
| Redguard F | 30 | 91 | 55 | 82 | 83 | 27 | 20 | 15 | 28 | 49 | 36 | 16 |
| Dark Elf M | 30 | 93 | 63 | 81 | 88 | 34 | 25 | 16 | 29 | 49 | 41 | 17 |
| Dark Elf F | 27 | 82 | 50 | 74 | 74 | 25 | 18 | 13 | 23 | 42 | 33 | 14 |
| Imperial M | 38 | 119 | 82 | 106 | 115 | 44 | 34 | 21 | 36 | 65 | 54 | 22 |
| Imperial F | 28 | 86 | 52 | 78 | 79 | 26 | 19 | 14 | 24 | 47 | 35 | 15 |
| Breton M | 30 | 95 | 65 | 85 | 92 | 36 | 27 | 17 | 29 | 52 | 43 | 18 |
| Breton F | 27 | 82 | 50 | 74 | 75 | 25 | 18 | 13 | 23 | 44 | 33 | 14 |
| Nord M | 38 | 119 | 82 | 106 | 113 | 45 | 34 | 21 | 36 | 66 | 54 | 22 |
| Nord F | 30 | 91 | 55 | 82 | 83 | 27 | 20 | 15 | 28 | 49 | 36 | 16 |
| Wood Elf M | 29 | 88 | 60 | 77 | 83 | 32 | 24 | 15 | 27 | 47 | 39 | 16 |
| Wood Elf F | 27 | 82 | 50 | 74 | 74 | 25 | 18 | 11 | 23 | 42 | 33 | 14 |
| High Elf M | 30 | 93 | 63 | 81 | 85 | 34 | 25 | 16 | 29 | 47 | 41 | 17 |
| High Elf F | 30 | 91 | 55 | 82 | 82 | 27 | 20 | 14 | 25 | 47 | 36 | 16 |
| Khajiit M | 30 | 92 | 63 | 80 | 107 | 30 | 25 | 16 | 29 | 51 | 41 | 17 |
| Khajiit F | 29 | 86 | 53 | 76 | 99 | 28 | 24 | 15 | 27 | 47 | 35 | 17 |
| Argonian M | 36 | 101 | 69 | 88 | 117 | 32 | 27 | 17 | 32 | 55 | 44 | 29 |
| Argonian F | 33 | 92 | 63 | 80 | 107 | 30 | 25 | 16 | 29 | 51 | 41 | 26 |
| Orc M | 49 | 125 | 85 | 116 | 129 | 53 | 42 | 24 | 39 | 78 | 62 | 34 |
| Orc F | 32 | 100 | 61 | 89 | 90 | 30 | 22 | 16 | 31 | 52 | 40 | 19 |

## 3. Lengths as seen in the game (scaled), cm

Head: median of the race's heads. Arms hang, so the arm grows with `height`.

| Race | shoulder joints apart | shoulders outside | arm, shoulder to wrist | leg, hip to ankle | hand length | foot length | foot width | head height | head width | head depth |
|---|---|---|---|---|---|---|---|---|---|---|
| Redguard M | 34 | 50 | 51 | 102 | 17 | 27 | 12 | 25 | 15 | 23 |
| Redguard F | 31 | 43 | 50 | 100 | 17 | 20 | 9 | 23 | 14 | 21 |
| Dark Elf M | 31 | 45 | 50 | 100 | 17 | 24 | 11 | 24 | 13 | 19 |
| Dark Elf F | 28 | 38 | 50 | 100 | 18 | 18 | 8 | 23 | 12 | 17 |
| Imperial M | 39 | 57 | 50 | 100 | 17 | 31 | 13 | 24 | 17 | 25 |
| Imperial F | 30 | 41 | 50 | 100 | 18 | 19 | 8 | 24 | 14 | 20 |
| Breton M | 31 | 46 | 50 | 100 | 17 | 24 | 11 | 24 | 14 | 20 |
| Breton F | 28 | 38 | 47 | 95 | 17 | 18 | 8 | 22 | 13 | 19 |
| Nord M | 39 | 57 | 53 | 106 | 18 | 31 | 13 | 26 | 17 | 26 |
| Nord F | 31 | 43 | 53 | 106 | 18 | 20 | 9 | 24 | 14 | 21 |
| Wood Elf M | 30 | 43 | 45 | 90 | 15 | 23 | 10 | 21 | 13 | 18 |
| Wood Elf F | 28 | 38 | 50 | 100 | 18 | 18 | 8 | 23 | 12 | 17 |
| High Elf M | 31 | 45 | 55 | 110 | 19 | 24 | 11 | 27 | 13 | 19 |
| High Elf F | 31 | 43 | 55 | 110 | 19 | 20 | 9 | 25 | 14 | 19 |
| Khajiit M | 32 | 49 | 50 | 100 | 16 | 39 | 21 | 24 | 15 | 21 |
| Khajiit F | 30 | 47 | 47 | 95 | 15 | 37 | 20 | 22 | 13 | 20 |
| Argonian M | 35 | 54 | 52 | 105 | 17 | 61 | 26 | 22 | 17 | 32 |
| Argonian F | 32 | 49 | 50 | 100 | 16 | 55 | 23 | 20 | 15 | 24 |
| Orc M | 42 | 64 | 53 | 105 | 18 | 33 | 18 | 26 | 19 | 27 |
| Orc F | 34 | 47 | 53 | 105 | 18 | 22 | 11 | 25 | 15 | 21 |

## 4. Width / depth of the same cuts (scaled), cm

| Race | neck | chest | waist | hips | upper arm | forearm | wrist | hand | thigh | calf | ankle |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Redguard M | 10.1/10.9 | 37/25 | 28/19 | 31/25 | 10/13 | 7/9 | 4.0/7.2 | 11/9 | 17/18 | 13/16 | 5/7 |
| Redguard F | 9.2/9.5 | 28/24 | 20/16 | 30/23 | 8/9 | 6/7 | 3.4/5.5 | 9/9 | 15/17 | 11/13 | 5/5 |
| Dark Elf M | 9.2/9.9 | 32/23 | 22/19 | 28/23 | 9/11 | 7/9 | 3.6/6.5 | 10/9 | 15/16 | 12/14 | 4/6 |
| Dark Elf F | 8.3/8.6 | 25/21 | 18/14 | 27/21 | 7/8 | 5/6 | 3.0/4.9 | 7/7 | 13/14 | 10/12 | 4/5 |
| Imperial M | 11.5/12.1 | 42/29 | 32/22 | 38/29 | 12/15 | 9/12 | 4.9/7.9 | 12/11 | 19/22 | 16/19 | 6/8 |
| Imperial F | 8.8/9.0 | 27/22 | 19/15 | 28/22 | 8/8 | 5/7 | 3.0/5.4 | 8/8 | 14/16 | 10/13 | 4/5 |
| Breton M | 9.2/9.9 | 34/23 | 25/18 | 30/23 | 10/12 | 7/10 | 3.8/6.3 | 10/9 | 15/18 | 13/15 | 5/6 |
| Breton F | 8.3/8.5 | 25/21 | 18/14 | 27/21 | 7/8 | 5/6 | 2.9/5.1 | 7/7 | 14/15 | 10/12 | 4/5 |
| Nord M | 11.5/12.2 | 42/28 | 32/22 | 38/29 | 12/16 | 9/12 | 4.9/8.0 | 12/11 | 19/23 | 16/19 | 6/8 |
| Nord F | 9.2/9.5 | 28/24 | 20/16 | 30/23 | 8/9 | 6/7 | 3.4/5.5 | 9/9 | 15/17 | 11/13 | 5/5 |
| Wood Elf M | 8.8/9.4 | 30/22 | 21/18 | 26/22 | 9/11 | 6/8 | 3.4/6.2 | 9/8 | 14/15 | 12/14 | 4/6 |
| Wood Elf F | 8.3/8.6 | 25/21 | 18/14 | 27/21 | 7/8 | 5/6 | 2.7/4.4 | 7/7 | 13/14 | 10/12 | 4/5 |
| High Elf M | 9.2/9.5 | 32/23 | 22/19 | 28/23 | 10/11 | 7/9 | 3.6/6.5 | 10/9 | 15/16 | 12/14 | 4/6 |
| High Elf F | 9.2/9.5 | 28/24 | 20/16 | 30/23 | 8/9 | 6/7 | 3.3/5.5 | 8/8 | 15/16 | 11/13 | 5/5 |
| Khajiit M | 9.2/9.9 | 32/23 | 23/17 | 28/22 | 8/10 | 7/9 | 4.1/6.3 | 9/9 | 15/19 | 12/15 | 5/6 |
| Khajiit F | 8.8/9.4 | 26/22 | 19/15 | 26/21 | 8/10 | 7/8 | 3.5/5.8 | 9/9 | 13/18 | 10/12 | 5/6 |
| Argonian M | 10.8/11.8 | 35/25 | 24/21 | 31/25 | 9/11 | 8/10 | 4.1/6.6 | 10/10 | 16/20 | 13/16 | 7/11 |
| Argonian F | 11.0/9.4 | 32/23 | 22/19 | 28/22 | 8/10 | 7/9 | 3.7/6.1 | 9/9 | 15/19 | 12/15 | 6/10 |
| Orc M | 14.9/16.0 | 43/31 | 29/26 | 40/31 | 15/17 | 12/14 | 5.7/9.4 | 13/12 | 22/28 | 20/21 | 9/12 |
| Orc F | 9.5/9.8 | 31/26 | 22/17 | 33/23 | 9/10 | 6/8 | 3.8/6.1 | 10/9 | 16/18 | 12/15 | 6/6 |

## 5. Girths of the meshes themselves (before scaling), cm

What a fit to the mesh should use; then scale.

| Race | neck | chest | waist | hips | hips with thighs | upper arm | forearm | wrist | hand | thigh | calf | ankle |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Redguard M | 30 | 95 | 65 | 81 | 88 | 34 | 25 | 16 | 29 | 49 | 41 | 17 |
| Redguard F | 30 | 91 | 55 | 82 | 83 | 27 | 20 | 15 | 28 | 49 | 36 | 16 |
| Dark Elf M | 30 | 93 | 63 | 81 | 88 | 34 | 25 | 16 | 29 | 49 | 41 | 17 |
| Dark Elf F | 30 | 91 | 55 | 82 | 82 | 27 | 20 | 14 | 25 | 47 | 36 | 16 |
| Imperial M | 30 | 95 | 65 | 85 | 92 | 36 | 27 | 17 | 29 | 52 | 43 | 18 |
| Imperial F | 30 | 91 | 55 | 82 | 83 | 27 | 20 | 14 | 25 | 49 | 36 | 16 |
| Breton M | 30 | 95 | 65 | 85 | 92 | 36 | 27 | 17 | 29 | 52 | 43 | 18 |
| Breton F | 30 | 91 | 55 | 82 | 83 | 27 | 20 | 14 | 25 | 49 | 36 | 16 |
| Nord M | 30 | 95 | 65 | 85 | 90 | 36 | 27 | 17 | 29 | 53 | 43 | 18 |
| Nord F | 30 | 91 | 55 | 82 | 83 | 27 | 20 | 15 | 28 | 49 | 36 | 16 |
| Wood Elf M | 30 | 93 | 63 | 81 | 88 | 34 | 25 | 16 | 29 | 49 | 41 | 17 |
| Wood Elf F | 30 | 91 | 55 | 82 | 82 | 27 | 20 | 12 | 25 | 47 | 36 | 16 |
| High Elf M | 30 | 93 | 63 | 81 | 85 | 34 | 25 | 16 | 29 | 47 | 41 | 17 |
| High Elf F | 30 | 91 | 55 | 82 | 82 | 27 | 20 | 14 | 25 | 47 | 36 | 16 |
| Khajiit M | 30 | 92 | 63 | 80 | 107 | 30 | 25 | 16 | 29 | 51 | 41 | 17 |
| Khajiit F | 30 | 90 | 56 | 80 | 104 | 30 | 25 | 16 | 29 | 50 | 37 | 18 |
| Argonian M | 33 | 92 | 63 | 80 | 107 | 30 | 25 | 16 | 29 | 51 | 41 | 26 |
| Argonian F | 33 | 92 | 63 | 80 | 107 | 30 | 25 | 16 | 29 | 51 | 41 | 26 |
| Orc M | 37 | 93 | 63 | 86 | 95 | 39 | 31 | 18 | 29 | 58 | 46 | 25 |
| Orc F | 29 | 91 | 55 | 81 | 82 | 27 | 20 | 15 | 28 | 47 | 36 | 17 |

## 6. Skin

Colours are sRGB hex. `mean` is taken in linear light over the texels under the faces of that part; `median` is per channel. `spread` = standard deviation of L*, a*, b* (CIE Lab, D65) inside the
region: painted light and shade, muscles, scales or fur, not differences between people. `apart` = share of texels more than 25 Lab units from the median: high means that the
picture holds something besides skin (painted cloth, stripes, claws, deep shade); use the median there. The pictures have light painted in: the mean is darker than bare skin would be. Which texels are cloth was not looked at.

| Race | region | mean | median | spread L, a, b | apart |
|---|---|---|---|---|---|
| Redguard M | face, 6 heads | 553b2d | 462b20 | 12, 3, 4 | 6 % |
| Redguard M | neck | 311b11 | 311910 | 4, 2, 3 | 0 % |
| Redguard M | chest | 381e13 | 2b1108 | 10, 4, 5 | 4 % |
| Redguard M | groin | 54301f | 31160d | 16, 9, 11 | 20 % |
| Redguard M | upper arm | 442619 | 391d10 | 8, 2, 3 | 3 % |
| Redguard M | forearm | 3d1f12 | 391c0d | 6, 2, 3 | 0 % |
| Redguard M | hand | 45291a | 392010 | 12, 4, 7 | 4 % |
| Redguard M | thigh | 3d2217 | 33190d | 10, 4, 6 | 2 % |
| Redguard M | lower leg | 3b2318 | 311a10 | 8, 2, 4 | 2 % |
| Redguard M | foot | 472a1c | 3c2416 | 10, 5, 6 | 3 % |
| Redguard F | face, 6 heads | 6b3f27 | 6c3b21 | 12, 4, 6 | 8 % |
| Redguard F | neck | 512d19 | 4a2815 | 8, 3, 4 | 3 % |
| Redguard F | chest | 6b4226 | 63381b | 13, 6, 7 | 13 % |
| Redguard F | groin | 4b3818 | 291c08 | 16, 4, 12 | 15 % |
| Redguard F | upper arm | 684126 | 633c21 | 7, 2, 4 | 1 % |
| Redguard F | forearm | 5c371f | 57321b | 6, 2, 3 | 0 % |
| Redguard F | hand | 54321c | 522e18 | 8, 3, 5 | 1 % |
| Redguard F | thigh | 5f3821 | 522e18 | 13, 5, 8 | 11 % |
| Redguard F | lower leg | 51321e | 4a2c18 | 8, 3, 4 | 2 % |
| Redguard F | foot | 4f2f19 | 4c2e18 | 9, 4, 6 | 4 % |
| Dark Elf M | face, 18 heads | 6e6c60 | 68675a | 15, 4, 4 | 14 % |
| Dark Elf M | neck | 5d5c52 | 4f493c | 15, 2, 2 | 12 % |
| Dark Elf M | chest | 57594d | 49493c | 15, 2, 2 | 9 % |
| Dark Elf M | groin | 54301f | 31160d | 16, 9, 11 | 20 % |
| Dark Elf M | upper arm | 575b4e | 4a4a41 | 14, 3, 2 | 9 % |
| Dark Elf M | forearm | 575b50 | 4f524a | 11, 2, 2 | 3 % |
| Dark Elf M | hand | 5b6153 | 525749 | 11, 2, 2 | 4 % |
| Dark Elf M | thigh | 5c5e50 | 4a4d42 | 16, 2, 3 | 11 % |
| Dark Elf M | lower leg | 636559 | 525347 | 16, 2, 2 | 11 % |
| Dark Elf M | foot | 595e4f | 54594a | 12, 2, 4 | 2 % |
| Dark Elf F | face, 11 heads | 6e796e | 6b756b | 10, 3, 3 | 4 % |
| Dark Elf F | neck | 6c7467 | 6b7363 | 6, 1, 2 | 0 % |
| Dark Elf F | chest | 687066 | 636a60 | 15, 2, 4 | 13 % |
| Dark Elf F | groin | 4e3919 | 2b1c08 | 16, 4, 12 | 17 % |
| Dark Elf F | upper arm | 78887e | 738275 | 11, 2, 2 | 4 % |
| Dark Elf F | forearm | 738379 | 6d7d73 | 7, 2, 2 | 1 % |
| Dark Elf F | hand | 687970 | 65776d | 8, 2, 2 | 1 % |
| Dark Elf F | thigh | 738173 | 6d7a6b | 12, 2, 2 | 6 % |
| Dark Elf F | lower leg | 6f7c6f | 687368 | 11, 1, 2 | 4 % |
| Dark Elf F | foot | 737c70 | 737b70 | 9, 1, 3 | 1 % |
| Imperial M | face, 7 heads | 996c5d | 9c6b5a | 12, 3, 3 | 5 % |
| Imperial M | neck | 8f6150 | 946352 | 9, 1, 2 | 1 % |
| Imperial M | chest | 8b5b4a | 845542 | 11, 2, 2 | 2 % |
| Imperial M | groin | 54301f | 31160d | 16, 9, 11 | 20 % |
| Imperial M | upper arm | 92604d | 8e5d47 | 8, 1, 2 | 1 % |
| Imperial M | forearm | 93604b | 8f5b47 | 6, 2, 2 | 0 % |
| Imperial M | hand | 95634e | 94624c | 6, 2, 2 | 0 % |
| Imperial M | thigh | 805140 | 7e4e3c | 14, 4, 5 | 10 % |
| Imperial M | lower leg | 905b48 | 8e5a47 | 7, 1, 1 | 0 % |
| Imperial M | foot | 9b6851 | 9c6952 | 6, 2, 2 | 0 % |
| Imperial F | face, 7 heads | c99780 | ce9881 | 10, 4, 3 | 3 % |
| Imperial F | neck | a87a64 | ad7d63 | 11, 3, 2 | 0 % |
| Imperial F | chest | a6755f | a56e57 | 18, 6, 5 | 17 % |
| Imperial F | groin | 4e3919 | 2b1c08 | 16, 4, 12 | 17 % |
| Imperial F | upper arm | b58470 | b5816b | 8, 2, 2 | 0 % |
| Imperial F | forearm | b48671 | b5846d | 5, 1, 2 | 0 % |
| Imperial F | hand | a67c66 | aa7b63 | 8, 3, 3 | 1 % |
| Imperial F | thigh | ae7d6a | aa7663 | 13, 2, 2 | 10 % |
| Imperial F | lower leg | b28471 | ad7a65 | 12, 3, 3 | 4 % |
| Imperial F | foot | b88272 | bd8170 | 10, 4, 5 | 4 % |
| Breton M | face, 8 heads | b18675 | b58976 | 9, 3, 2 | 3 % |
| Breton M | neck | ad806e | aa7968 | 7, 2, 2 | 0 % |
| Breton M | chest | af7b66 | ad7965 | 10, 2, 2 | 2 % |
| Breton M | groin | 54301f | 31160d | 16, 9, 11 | 20 % |
| Breton M | upper arm | aa7965 | a77560 | 7, 1, 2 | 0 % |
| Breton M | forearm | b17d69 | af7d68 | 6, 2, 2 | 0 % |
| Breton M | hand | b2836e | b0826b | 6, 2, 2 | 0 % |
| Breton M | thigh | 9b6c59 | 9c6a57 | 13, 2, 2 | 10 % |
| Breton M | lower leg | a3735f | a16f5a | 8, 2, 2 | 0 % |
| Breton M | foot | c2967e | c3947b | 5, 2, 2 | 0 % |
| Breton F | face, 6 heads | e0b397 | e6b698 | 10, 3, 3 | 3 % |
| Breton F | neck | d3a286 | d09f84 | 5, 1, 1 | 0 % |
| Breton F | chest | ba8b6f | bd8b6d | 19, 3, 4 | 13 % |
| Breton F | groin | 4e3919 | 2b1c08 | 16, 4, 12 | 17 % |
| Breton F | upper arm | d9a88a | d3a284 | 7, 2, 2 | 0 % |
| Breton F | forearm | d09e81 | ce9e81 | 4, 1, 1 | 0 % |
| Breton F | hand | d3a184 | d3a284 | 6, 1, 2 | 0 % |
| Breton F | thigh | cd9c80 | d09f81 | 14, 1, 2 | 10 % |
| Breton F | lower leg | ce9d81 | ce9c7e | 6, 1, 2 | 0 % |
| Breton F | foot | c19073 | c59273 | 10, 1, 2 | 3 % |
| Nord M | face, 13 heads | c6937a | cb977b | 13, 4, 5 | 10 % |
| Nord M | neck | cc9a82 | c8967b | 6, 1, 2 | 0 % |
| Nord M | chest | c59279 | c69075 | 13, 2, 2 | 6 % |
| Nord M | groin | 54301f | 31160d | 16, 9, 11 | 20 % |
| Nord M | upper arm | c49179 | c08e73 | 7, 2, 2 | 0 % |
| Nord M | forearm | c6967f | c6947b | 6, 2, 2 | 0 % |
| Nord M | hand | ca9981 | cb9a80 | 6, 2, 2 | 0 % |
| Nord M | thigh | c6937a | c69276 | 13, 2, 3 | 10 % |
| Nord M | lower leg | ce9a80 | ce987e | 8, 2, 2 | 1 % |
| Nord M | foot | d5a58d | d6a68c | 5, 1, 2 | 0 % |
| Nord F | face, 13 heads | e5b89a | e4b699 | 9, 4, 3 | 4 % |
| Nord F | neck | ce9f81 | ce9f7e | 8, 4, 4 | 0 % |
| Nord F | chest | be9578 | c39675 | 22, 5, 5 | 18 % |
| Nord F | groin | 4e3919 | 2b1c08 | 16, 4, 12 | 17 % |
| Nord F | upper arm | dcb193 | dbae91 | 8, 2, 2 | 1 % |
| Nord F | forearm | cca184 | c89e83 | 7, 2, 2 | 0 % |
| Nord F | hand | c39a7f | c29a7e | 7, 2, 1 | 0 % |
| Nord F | thigh | bd987e | c0967b | 20, 2, 2 | 20 % |
| Nord F | lower leg | c7a187 | c6a084 | 11, 2, 2 | 3 % |
| Nord F | foot | cba98b | ceaa8c | 10, 3, 1 | 3 % |
| Wood Elf M | face, 8 heads | 9e6b51 | 9e6548 | 12, 4, 4 | 6 % |
| Wood Elf M | neck | 9c6a56 | a46952 | 11, 2, 3 | 0 % |
| Wood Elf M | chest | 9f654b | 9c6144 | 11, 2, 3 | 3 % |
| Wood Elf M | groin | 54301f | 31160d | 16, 9, 11 | 20 % |
| Wood Elf M | upper arm | a56d54 | a1694c | 9, 2, 3 | 1 % |
| Wood Elf M | forearm | 9d664d | 9c634a | 6, 3, 2 | 0 % |
| Wood Elf M | hand | a2674a | a16547 | 6, 2, 4 | 0 % |
| Wood Elf M | thigh | 9d6247 | 9c5d42 | 14, 3, 6 | 13 % |
| Wood Elf M | lower leg | a56d55 | a1674f | 10, 2, 2 | 2 % |
| Wood Elf M | foot | b38367 | b58468 | 7, 1, 2 | 0 % |
| Wood Elf F | face, 6 heads | b97952 | ba784e | 11, 4, 4 | 4 % |
| Wood Elf F | neck | a6653c | a56339 | 6, 2, 2 | 0 % |
| Wood Elf F | chest | 9e5f3b | 9c5931 | 15, 8, 7 | 15 % |
| Wood Elf F | groin | 4e3919 | 2b1c08 | 16, 4, 12 | 17 % |
| Wood Elf F | upper arm | b76f48 | af6942 | 8, 2, 2 | 1 % |
| Wood Elf F | forearm | be7850 | ba734a | 9, 2, 2 | 0 % |
| Wood Elf F | hand | cb875d | cd865a | 8, 2, 2 | 1 % |
| Wood Elf F | thigh | 975c3b | 965b39 | 9, 3, 4 | 4 % |
| Wood Elf F | lower leg | 9b5b37 | 945531 | 7, 2, 2 | 0 % |
| Wood Elf F | foot | a76841 | aa6742 | 8, 4, 3 | 1 % |
| High Elf M | face, 6 heads | a58b4d | a08242 | 17, 4, 7 | 20 % |
| High Elf M | neck | 8e743c | 7b5d21 | 16, 3, 4 | 15 % |
| High Elf M | chest | 8a723a | 7b6126 | 16, 3, 6 | 14 % |
| High Elf M | groin | 54301f | 31160d | 16, 9, 11 | 20 % |
| High Elf M | upper arm | 90763d | 836329 | 15, 3, 5 | 11 % |
| High Elf M | forearm | 947739 | 8c6d31 | 12, 3, 5 | 7 % |
| High Elf M | hand | 90763c | 896d31 | 11, 2, 5 | 4 % |
| High Elf M | thigh | 9e8342 | 967936 | 12, 3, 4 | 6 % |
| High Elf M | lower leg | 927a44 | 84672e | 15, 3, 4 | 12 % |
| High Elf M | foot | 947a3f | 8c7133 | 13, 3, 5 | 5 % |
| High Elf F | face, 6 heads | a98a49 | a5853f | 10, 3, 4 | 6 % |
| High Elf F | neck | 9e8238 | 9f8236 | 5, 2, 1 | 0 % |
| High Elf F | chest | 977c3e | 947431 | 18, 4, 11 | 21 % |
| High Elf F | groin | 4e3919 | 2b1c08 | 16, 4, 12 | 17 % |
| High Elf F | upper arm | a98c47 | a28339 | 13, 2, 5 | 10 % |
| High Elf F | forearm | a68d4a | a58a44 | 5, 2, 3 | 0 % |
| High Elf F | hand | 9e8547 | 9c8442 | 7, 2, 3 | 0 % |
| High Elf F | thigh | 9e8342 | 967936 | 12, 3, 4 | 6 % |
| High Elf F | lower leg | a28641 | 9c7d36 | 12, 3, 4 | 6 % |
| High Elf F | foot | a38847 | a58a42 | 7, 2, 3 | 0 % |
| Khajiit M | face, 4 heads | ac8663 | b18450 | 17, 6, 12 | 29 % |
| Khajiit M | neck | b38050 | b57c4a | 14, 4, 4 | 9 % |
| Khajiit M | chest | d19b66 | d3985a | 12, 7, 7 | 6 % |
| Khajiit M | groin | d19e6c | d69a5d | 12, 7, 8 | 14 % |
| Khajiit M | upper arm | cd9457 | ce9252 | 11, 6, 4 | 4 % |
| Khajiit M | forearm | a66c35 | ad6126 | 22, 9, 14 | 29 % |
| Khajiit M | hand | 704222 | 622e10 | 16, 6, 10 | 19 % |
| Khajiit M | thigh | cc9964 | ce965a | 12, 7, 6 | 7 % |
| Khajiit M | lower leg | c28b52 | c88a44 | 18, 8, 8 | 22 % |
| Khajiit M | foot | b78350 | bd7936 | 22, 8, 9 | 33 % |
| Khajiit M | tail | a7764e | af713e | 25, 9, 16 | 35 % |
| Khajiit F | face, 4 heads | 785c4a | 552c11 | 24, 6, 10 | 34 % |
| Khajiit F | neck | 8a6544 | 4a2410 | 28, 4, 11 | 48 % |
| Khajiit F | chest | 785237 | 411d0a | 24, 5, 11 | 29 % |
| Khajiit F | groin | 6f482c | 4a240d | 20, 4, 10 | 26 % |
| Khajiit F | upper arm | 633e22 | 411d0a | 18, 5, 11 | 21 % |
| Khajiit F | forearm | 916b4c | 6b3c18 | 27, 5, 11 | 52 % |
| Khajiit F | hand | 7c5f47 | 735239 | 16, 3, 5 | 13 % |
| Khajiit F | thigh | 6a4529 | 4a240d | 20, 5, 10 | 29 % |
| Khajiit F | lower leg | 816145 | 5a341b | 25, 5, 10 | 42 % |
| Khajiit F | foot | 937861 | 805f44 | 26, 5, 9 | 52 % |
| Khajiit F | tail | 795337 | 4a2810 | 23, 5, 11 | 36 % |
| Argonian M | face, 4 heads | 938068 | 988060 | 19, 11, 12 | 34 % |
| Argonian M | neck | a86f45 | 9f5e29 | 16, 19, 15 | 64 % |
| Argonian M | chest | 85714e | 736139 | 20, 11, 13 | 36 % |
| Argonian M | groin | 938263 | 8c7852 | 20, 5, 11 | 33 % |
| Argonian M | upper arm | 9e8b65 | 977e49 | 19, 4, 10 | 23 % |
| Argonian M | forearm | b2a175 | b09b65 | 15, 4, 9 | 14 % |
| Argonian M | hand | 8e8b73 | 86815a | 20, 5, 16 | 44 % |
| Argonian M | thigh | 968057 | 947441 | 21, 5, 9 | 29 % |
| Argonian M | lower leg | 84754f | 736539 | 19, 6, 10 | 30 % |
| Argonian M | foot | 716e5f | 605c42 | 20, 5, 15 | 39 % |
| Argonian M | tail | 7e7c66 | 6e6f52 | 16, 6, 13 | 25 % |
| Argonian F | face, 3 heads | ac9a7d | aa9573 | 19, 5, 8 | 25 % |
| Argonian F | neck | a4895f | 997c4d | 20, 4, 8 | 29 % |
| Argonian F | chest | 8f7e5a | 846d41 | 22, 4, 9 | 31 % |
| Argonian F | groin | 9c8864 | 9c7e52 | 21, 5, 8 | 26 % |
| Argonian F | upper arm | 9e8b65 | 977e49 | 19, 4, 10 | 23 % |
| Argonian F | forearm | b2a175 | b09b65 | 15, 4, 9 | 14 % |
| Argonian F | hand | a99b75 | a7905d | 21, 5, 12 | 31 % |
| Argonian F | thigh | 968057 | 947441 | 21, 5, 9 | 29 % |
| Argonian F | lower leg | 927e53 | 846c39 | 21, 4, 8 | 28 % |
| Argonian F | foot | 9c8a6e | 8c754d | 24, 5, 11 | 43 % |
| Argonian F | tail | a3906b | 977f57 | 19, 3, 7 | 24 % |
| Orc M | face, 4 heads | 87803f | 736929 | 22, 4, 11 | 37 % |
| Orc M | neck | 71693c | 524a18 | 20, 2, 5 | 17 % |
| Orc M | chest | 776f37 | 5a5110 | 21, 2, 9 | 28 % |
| Orc M | groin | 54301f | 31160d | 16, 9, 11 | 20 % |
| Orc M | upper arm | 696034 | 4c4412 | 19, 2, 7 | 19 % |
| Orc M | forearm | 645a2c | 524918 | 15, 2, 6 | 11 % |
| Orc M | hand | 675e30 | 52491b | 16, 2, 5 | 12 % |
| Orc M | thigh | 6e6435 | 554d18 | 19, 2, 8 | 19 % |
| Orc M | lower leg | 766d3f | 5a501e | 20, 2, 6 | 21 % |
| Orc M | foot | 71692d | 635b20 | 16, 2, 8 | 15 % |
| Orc F | face, 3 heads | 847c40 | 7e7534 | 14, 3, 5 | 9 % |
| Orc F | neck | 87813f | 7b7739 | 12, 2, 5 | 4 % |
| Orc F | chest | 7b733c | 655e24 | 20, 2, 10 | 29 % |
| Orc F | groin | 4e3919 | 2b1c08 | 16, 4, 12 | 17 % |
| Orc F | upper arm | 938b4a | 867d3c | 15, 2, 5 | 10 % |
| Orc F | forearm | 827a3c | 756e33 | 12, 2, 6 | 6 % |
| Orc F | hand | 746d34 | 6a612b | 12, 2, 6 | 7 % |
| Orc F | thigh | 807a3e | 706931 | 15, 2, 5 | 11 % |
| Orc F | lower leg | 97904d | 847d39 | 18, 3, 6 | 18 % |
| Orc F | foot | 8a823a | 7e7831 | 16, 3, 8 | 21 % |

## 7. How much skin differs between persons

Only heads differ from person to person; the body of a race and sex has one skin. Standard deviation between the heads' median colours, and the darkest and lightest head. Painted beards, brows, eyes, war paint and scars are in these pictures.

| Race | heads | spread between heads L, a, b | darkest | lightest |
|---|---|---|---|---|
| Redguard M | 6 | 2.5, 1.9, 3.6 | 362823 (`b_n_redguard_m_head_03`) | 523423 (`b_n_redguard_m_head_02`) |
| Redguard F | 6 | 3.2, 1.6, 1.1 | 5a2a12 (`b_n_redguard_f_head_02`) | 6d3c21 (`b_n_redguard_f_head_06`) |
| Dark Elf M | 18 | 1.8, 0.9, 1.0 | 655e52 (`b_n_dark elf_m_head_14`) | 737163 (`b_n_dark elf_m_head_05`) |
| Dark Elf F | 11 | 0.9, 0.7, 0.8 | 65716b (`b_n_dark elf_f_head_09`) | 707a70 (`b_n_dark elf_f_head_05`) |
| Imperial M | 7 | 2.0, 0.6, 0.9 | 916252 (`b_n_imperial_m_head_07`) | 9f7365 (`b_n_imperial_m_head_05`) |
| Imperial F | 7 | 2.1, 1.1, 0.7 | c28a73 (`b_n_imperial_f_head_06`) | d09e84 (`b_n_imperial_f_head_01`) |
| Breton M | 8 | 1.4, 0.9, 0.5 | af8373 (`b_n_breton_m_head_05`) | b78e7b (`b_n_breton_m_head_07`) |
| Breton F | 6 | 0.6, 0.3, 0.8 | e4b394 (`b_n_breton_f_head_03`) | e7b89c (`b_n_breton_f_head_01`) |
| Nord M | 13 | 2.2, 2.3, 1.2 | b59073 (`b_n_nord_m_head_11`) | d69e84 (`b_n_nord_m_head_02`) |
| Nord F | 13 | 3.0, 1.5, 3.3 | d8b096 (`b_n_nord_f_head_07`) | f9c99f (`b_n_nord_f_head_10`) |
| Wood Elf M | 8 | 2.5, 1.8, 1.7 | 8c5a42 (`b_n_wood elf_m_head_08`) | a4664a (`b_n_wood elf_m_head_04`) |
| Wood Elf F | 6 | 3.3, 0.9, 1.1 | a76642 (`b_n_wood elf_f_head_03`) | ba7a4f (`b_n_wood elf_f_head_01`) |
| High Elf M | 6 | 1.9, 0.7, 1.9 | 9c8039 (`b_n_high elf_m_head_05`) | ad8e44 (`b_n_high elf_m_head_01`) |
| High Elf F | 6 | 0.8, 0.5, 1.3 | 9f8039 (`b_n_high elf_f_head_01`) | a58642 (`b_n_high elf_f_head_06`) |
| Khajiit M | 4 | 5.1, 3.0, 6.7 | 8c6d4f (`b_n_khajiit_m_head_04`) | bd8852 (`b_n_khajiit_m_head_01`) |
| Khajiit F | 4 | 2.3, 1.1, 2.7 | 492510 (`b_n_khajiit_f_head_04`) | 5a3310 (`b_n_khajiit_f_head_02`) |
| Argonian M | 4 | 18.4, 2.9, 6.2 | 232218 (`werewolfhead`) | 9c8363 (`b_n_argonian_m_head_03`) |
| Argonian F | 3 | 2.5, 0.4, 0.6 | 9f8865 (`b_n_argonian_f_head_01`) | ad9773 (`b_n_argonian_f_head_03`) |
| Orc M | 4 | 0.2, 0.6, 1.5 | 706929 (`b_n_orc_m_head_02`) | 736a31 (`b_n_orc_m_head_03`) |
| Orc F | 3 | 2.1, 0.0, 0.8 | 736b2e (`b_n_orc_f_head_01`) | 807737 (`b_n_orc_f_head_02`) |

## 8. Each head: record and median colour

- **Redguard M:** `b_n_redguard_m_head_01` 4c3021, `b_n_redguard_m_head_03` 362823, `b_n_redguard_m_head_02` 523423, `b_n_redguard_m_head_04` 422818, `b_n_redguard_m_head_05` 42281b, `b_n_redguard_m_head_06` 4a2e1e
- **Redguard F:** `b_n_redguard_f_head_01` 6d3c21, `b_n_redguard_f_head_02` 5a2a12, `b_n_redguard_f_head_03` 573018, `b_n_redguard_f_head_04` 6b3921, `b_n_redguard_f_head_05` 6d3c21, `b_n_redguard_f_head_06` 6d3c21
- **Dark Elf M:** `b_n_dark elf_m_head_01` 6d6d62, `b_n_dark elf_m_head_02` 6b665a, `b_n_dark elf_m_head_03` 6b675a, `b_n_dark elf_m_head_04` 68695d, `b_n_dark elf_m_head_05` 737163, `b_n_dark elf_m_head_06` 68695d, `b_n_dark elf_m_head_07` 68655a, `b_n_dark elf_m_head_08` 6d6b5f, `b_n_dark elf_m_head_09` 63635a, `b_n_dark elf_m_head_10` 6b695a, `b_n_dark elf_m_head_11` 636154, `b_n_dark elf_m_head_12` 63635a, `b_n_dark elf_m_head_16` 6d6d60, `b_n_dark elf_m_head_15` 68695d, `b_n_dark elf_m_head_14` 655e52, `b_n_dark elf_m_head_13` 6a675a, `b_n_dark elf_m_head_17` 68665a, `b_n_dark elf_m_helseth` 636254
- **Dark Elf F:** `b_n_dark elf_f_head_01` 6b756b, `b_n_dark elf_f_head_02` 6b766b, `b_n_dark elf_f_head_03` 6a726b, `b_n_dark elf_f_head_04` 6b756b, `b_n_dark elf_f_head_05` 707a70, `b_n_dark elf_f_head_06` 6b726b, `b_n_dark elf_f_head_07` 6b766b, `b_n_dark elf_f_head_08` 6b756b, `b_n_dark elf_f_head_09` 65716b, `b_n_dark elf_f_head_10` 6b766d, `b_n_dark elf_f_barenziah` 6b766d
- **Imperial M:** `b_n_imperial_m_head_01` 9c6e5f, `b_n_imperial_m_head_02` 9c6b5a, `b_n_imperial_m_head_03` 946657, `b_n_imperial_m_head_04` 9c6e5f, `b_n_imperial_m_head_05` 9f7365, `b_n_imperial_m_head_07` 916252, `b_n_imperial_m_head_06` 94685a
- **Imperial F:** `b_n_imperial_f_head_01` d09e84, `b_n_imperial_f_head_02` ce9881, `b_n_imperial_f_head_03` ce9b84, `b_n_imperial_f_head_04` ce9b84, `b_n_imperial_f_head_05` cb947b, `b_n_imperial_f_head_07` ce977e, `b_n_imperial_f_head_06` c28a73
- **Breton M:** `b_n_breton_m_head_01` b58e7b, `b_n_breton_m_head_02` b58c7b, `b_n_breton_m_head_03` b28675, `b_n_breton_m_head_04` b58a78, `b_n_breton_m_head_05` af8373, `b_n_breton_m_head_06` af8473, `b_n_breton_m_head_08` b58875, `b_n_breton_m_head_07` b78e7b
- **Breton F:** `b_n_breton_f_head_01` e7b89c, `b_n_breton_f_head_02` e4b496, `b_n_breton_f_head_03` e4b394, `b_n_breton_f_head_04` e4b699, `b_n_breton_f_head_05` e7b799, `b_n_breton_f_head_06` e7b696
- **Nord M:** `b_n_nord_m_head_03` c8947b, `b_n_nord_m_head_04` d0987b, `b_n_nord_m_head_01` cb967b, `b_n_nord_m_head_02` d69e84, `b_n_nord_m_head_05` ce967b, `b_n_nord_m_head_06` d69e83, `b_n_nord_m_head_08` d09a80, `b_n_nord_m_head_07` ce977e, `b_n_nord_m_head_09` c68b70, `b_n_nord_m_head_10` c09275, `b_n_nord_m_head_11` b59073, `b_n_nord_m_head_12` cb9a83, `b_n_nord_m_head_13` cb9a7b
- **Nord F:** `b_n_nord_f_head_01` deb499, `b_n_nord_f_head_02` e7ba9f, `b_n_nord_f_head_03` e1b499, `b_n_nord_f_head_04` e4b696, `b_n_nord_f_head_05` e0b497, `b_n_nord_f_head_08` e1b699, `b_n_nord_f_head_07` d8b096, `b_n_nord_f_head_06` dbb296, `b_n_nord_f_head_09` f4be9c, `b_n_nord_f_head_10` f9c99f, `b_n_nord_f_head_11` f7c194, `b_n_nord_f_head_12` f7bf9c, `b_n_nord_f_head_13` f7c4a5
- **Wood Elf M:** `b_n_wood elf_m_head_01` a16547, `b_n_wood elf_m_head_03` 9c694a, `b_n_wood elf_m_head_02` a1664a, `b_n_wood elf_m_head_04` a4664a, `b_n_wood elf_m_head_05` 946147, `b_n_wood elf_m_head_08` 8c5a42, `b_n_wood elf_m_head_07` 9f654a, `b_n_wood elf_m_head_06` 8c5a42
- **Wood Elf F:** `b_n_wood elf_f_head_01` ba7a4f, `b_n_wood elf_f_head_03` a76642, `b_n_wood elf_f_head_02` ba764c, `b_n_wood elf_f_head_04` ba794f, `b_n_wood elf_f_head_05` ba794f, `b_n_wood elf_f_head_06` a76642
- **High Elf M:** `b_n_high elf_m_head_01` ad8e44, `b_n_high elf_m_head_02` a58642, `b_n_high elf_m_head_03` 9c8141, `b_n_high elf_m_head_04` 9f8042, `b_n_high elf_m_head_05` 9c8039, `b_n_high elf_m_head_06` a28442
- **High Elf F:** `b_n_high elf_f_head_02` a2843c, `b_n_high elf_f_head_01` 9f8039, `b_n_high elf_f_head_03` a58339, `b_n_high elf_f_head_04` a58642, `b_n_high elf_f_head_05` a58642, `b_n_high elf_f_head_06` a58642
- **Khajiit M:** `b_n_khajiit_m_head_01` bd8852, `b_n_khajiit_m_head_02` a58154, `b_n_khajiit_m_head_03` bd884f, `b_n_khajiit_m_head_04` 8c6d4f
- **Khajiit F:** `b_n_khajiit_f_head_01` 582d12, `b_n_khajiit_f_head_02` 5a3310, `b_n_khajiit_f_head_03` 522c12, `b_n_khajiit_f_head_04` 492510
- **Argonian M:** `b_n_argonian_m_head_01` 9c805d, `b_n_argonian_m_head_02` 948063, `b_n_argonian_m_head_03` 9c8363, `werewolfhead` 232218
- **Argonian F:** `b_n_argonian_f_head_01` 9f8865, `b_n_argonian_f_head_02` aa9573, `b_n_argonian_f_head_03` ad9773
- **Orc M:** `b_n_orc_m_head_01` 736929, `b_n_orc_m_head_02` 706929, `b_n_orc_m_head_03` 736a31, `b_n_orc_m_head_04` 736929
- **Orc F:** `b_n_orc_f_head_01` 736b2e, `b_n_orc_f_head_02` 807737, `b_n_orc_f_head_03` 7e7534
