# Animation sources for realistic humanoid locomotion, jump/dodge, combat (2026-12-07)

Method: pages opened in this run (WebFetch/WebSearch). "Not readable" = fetch failed (TLS error, 403). Secondary = not the primary page.
Use A = Scrib (GPL repo, clips in repo/releases). Use B = any closed-source commercial game (clips embedded, raw files not redistributed).
Nothing was bought, downloaded or signed up for.

## Headline findings

1. **ACCAD Open Motion Project is CC BY 3.0** (walk/run/martial-arts mocap). Only truly open realistic mocap found. Small and dated, but legally clean for A and B with attribution.
2. **CMU** terms are only readable via a secondary quote (primary site: TLS error, not readable). Quote: "You may include this data in commercially-sold products, but you may not resell this data directly, even in converted form." Our note "not shippable" is contradicted for B and for release binaries; whether it covers committing raw/converted clips into a public repo is unclear ("resell directly, even in converted form" is the risk).
3. **Mixamo**: use in a shipped game is allowed; raw files may not be distributed (community FAQ, 2022; Adobe's own page returned 403). So A = no (repo), B = yes.
4. **Epic GASP (500+ anims) is UE-only content** per the quoted licence tag in an Epic forum thread; Fab listing's licence field was blank. A = no, B = only inside Unreal.
5. **Fab Standard licence summary says usage is not limited to Unreal**, but forbids standalone redistribution. Full EULA text was not read. Per-listing "UE-Only" tag decides.
6. Paid mocap locomotion/combat packs exist (Mocap Online, Kubold, Reallusion). All forbid raw redistribution, so they work for B only, not for the public repo (A = player download at best).
7. No open-source game with its own realistic mocap set was found.

## Locomotion (walk/jog/run/sprint, starts/stops/turns/strafes)

| Source | Contents | Licence (quote) + URL | A | B | Price | Preview |
|---|---|---|---|---|---|---|
| ACCAD Open Motion | Mocap, realistic. Walking 27-30 files per subject, Running 27 files per subject, martial-arts walks/turns 22. BVH/FBX/C3D. Small, dated. | "Open Motion Project by ACCAD/The Ohio State University is licensed under a Creative Commons Attribution 3.0 Unported License." https://accad.osu.edu/research/motion-lab/system-data | yes (attribution) | yes (attribution) | free | none found; open the FBX in Blender |
| CMU Graphics Lab mocap | ~2,000+ trials, real mocap, rough/jittery. | Secondary quote: "You may include this data in commercially-sold products, but you may not resell this data directly, even in converted form." Source: https://github.com/TMHSDigital/Free-Game-Dev-Assets/blob/main/catalog/animation/cmu-mocap.md (primary http://mocap.cs.cmu.edu: not readable). | unclear (converted clips in public repo) | yes | free | CMU viewer on primary site, not readable |
| Mocap Online Mobility Starter | ~35 anims: idles, walk, jog, crouch, turns, jumps, transitions. Real mocap. | Standard Licence s2.3: unincorporated animations "may not be sublicensed, licensed, resold, published, or distributed to third parties." https://mocaponline.com/pages/standard-license | no (repo) | yes (<1M end users / $1M revenue) | $4.99 (Unity store listing) | https://mocaponline.itch.io/mobility-starter |
| Mocap Online Mobility Pro | 223+ anims: walk/jog/run strafes incl. backward, in-place turns/pivots, jumps, deaths, transitions. Real mocap. | same | no | yes | $99 | Vimeo https://player.vimeo.com/video/473229668 |
| Epic Game Animation Sample (GASP) | 500+ mocap anims, motion-matching locomotion, walk/run/jump/fall, traversal. No combat listed. UE5 Mannequin. | Thread quote: "UE-Only Content - Licensed for Use Only with Unreal Engine-based Products". https://forums.unrealengine.com/t/what-can-i-do-with-game-animation-sample-that-recently-was-at-100-off/1903980 ; Fab listing licence field blank: https://www.fab.com/listings/880e319a-a59e-4ed2-b268-b32dac7fa016?lang=en | no | no (only if shipping in Unreal) | free | https://www.unrealengine.com/blog/game-animation-sample |
| Rokoko free packs (e.g. 16 walk/run cycles) | Real mocap (Rokoko suit). Part of 263 free assets. | "that you can use in any animation, VFX, game, 3D project you want, including for commercial use." https://www.rokoko.com/mocap/free-mocap-assets . Redistribution clause not found. | unclear | yes (per page) | free | https://www.rokoko.com/resources/rokoko-mocap-16-free-walk-and-run-cycle-animations |
| Mixamo | Large library, stylised-realistic, mocap-derived. | Community FAQ: "really the only thing you can't do is distribute the raw character and animation files." https://community.adobe.com/t5/mixamo-discussions/mixamo-faq-licensing-royalties-ownership-eula-and-tos/td-p/13234775 (Adobe page 403). | no (repo); player-download unclear | yes | free | https://www.mixamo.com (not opened) |
| Truebones | Mocap, paid bundles. | "Re-Distribution or ReSale of Truebones in .FBX, .BVH or i-Motion formats is strictly prohibited" https://truebones.gumroad.com/p/we-drastically-lowered-prices-the-ultimate-mega-motions-bundle-mocap-pak-now-only-45-usd (terms via search snippet) | no | yes, credit asked | Mega bundle $45 | on Gumroad page |
| Quaternius / Mesh2Motion | Mesh2Motion's human clips are Quaternius UAL (known, owner rejects). Another source (cgworld.jp) says assets vary CC0/CC-SA/CC-BY. | https://gamefromscratch.com/mesh2motion-free-open-source-animation-app/ | yes | yes | free | known |

## Jump / dodge / roll

| Source | Contents | Licence | A | B | Price | Preview |
|---|---|---|---|---|---|---|
| Mocap Online Mobility Pro | Jumps, hops, split jumps; rolls not confirmed. | as above | no | yes | $99 | Vimeo link above |
| Reallusion "Studio Mocap" Sword & Shield Stunts | Studio mocap stunt/combat moves. | Not stated on page. ActorCore: "you will need to request a FREE Mass Distribution License" for games (secondary, search result); Reallusion policy: "Request for content resell or redistribution" needs approval. https://www.reallusion.com/license/content.html | no | yes, with free mass-distribution licence | price not shown | https://www.youtube.com/watch?v=CRu9-KIfL70 |
| GASP traversal/jump | see locomotion | UE-only | no | no | free | see above |
| Rokoko "16 walk/run" and sports/superhero packs | Some jump/roll content unconfirmed | see Rokoko | unclear | yes | free | https://www.rokoko.com/mocap/free-mocap-assets |

## Combat (sword 1H/2H, shield, unarmed, hits, deaths)

| Source | Contents | Licence | A | B | Price | Preview |
|---|---|---|---|---|---|---|
| Mocap Online Free T.C. Sword pack | Sword attacks, combos, blocks (1H), real optical mocap; optional "Dark Souls"-style add-on. Clip count not stated. | Free packs "released under our Standard License, which permits use in commercial projects"; "There is no revenue cap for the free downloads." https://mocaponline.com/pages/free-animations ; redistribution bar as above | no | yes | free | https://mocaponline.itch.io/free-3d-sword-animation-pack (no video on page; blog: https://mocaponline.com/blogs/mocap-news/tc-sword-animations) |
| Rokoko free "10 fight and weapon animations" | 10 mocap assets, registration form. | No licence sentence on the page. | unclear | unclear (Rokoko says free assets are commercial, 2020 secondary: https://www.cgchannel.com/2020/03/get-150-free-mocap-moves-from-rokokos-motion-library) | free | https://www.rokoko.com/resources/motion-library-10-free-fight-and-weapon-animations |
| Kubold Fighting Animset Pro (Unity) | 230+ unarmed mocap anims (per search snippet). | Unity "Standard Unity Asset Store EULA", Single Entity. https://marketplace.unity.com/packages/3d/animations/fighting-animset-pro-64666 | no | yes | $80 | on store page (cookie-gated) |
| Kubold Longsword Animset Pro | 205 mocap sword anims (snippet). Store page says deprecated, not for sale. | Unity EULA | no | only if already owned | $50 (snippet) | https://marketplace.unity.com/packages/3d/animations/longsword-animset-pro-92239 |
| Reallusion Sword & Shield Moves + Stunts | Studio mocap, 1H sword and shield. | see above | no | yes (free mass-distribution licence) | not shown | https://www.youtube.com/watch?v=Ps2EFLSm6q0 |
| Kevin Iglesias Human Melee Animations | 284 files, method (mocap/keyframe) not stated; free version exists with hit reactions, deaths, attacks. | "Single Entity license" (one person/entity, commercial ok); full terms not read. https://kevdev.itch.io/human-melee-animations | no | yes | $23 | none on page |
| Fab sword packs (9CG, space.bar.anim, etc.) | Mixed; $25-50. | per listing; Standard Licence summary: "usage is not limited to Unreal Engine" and may not "Resell or redistribute the asset for free on a standalone basis" https://www.fab.com/eula (summary page only) | no | yes if listing is Standard not UE-only | $25-50 | Fab pages |

## Unity Asset Store / Fab outside their engines
- Unity: "You can use Unity Asset Store assets with other engines" per EULA s2; "Assets cannot be redistributed as standalone items". https://support.unity.com/hc/en-us/articles/34387186019988-Can-I-use-assets-from-the-Asset-Store-with-other-engines
- Fab: Epic's EU EULA text quoted in a forum: "You may Distribute Examples (including as modified by you) in Source Code or object code" applies to Examples only; no Epic reply on public GitHub repos. https://forums.unrealengine.com/t/github-project-distribution-and-free-fab-assets/2665655

## Tools (video to motion, keyframing)

| Tool | Licence/price | Quality notes | A | B |
|---|---|---|---|---|
| NVIDIA GEM / GEM-X (video to SOMA motion) | Code Apache-2.0; "Use of the associated model is governed by the NVIDIA Open Model License Agreement."; "This model is ready for commercial or non-commercial use." https://huggingface.co/nvidia/GEM-X . A third party reports a noncommercial licence on vendored source (unconfirmed). | Card gives only synthetic-benchmark error (100.2 mm W-MPJPE); no running/combat quality figures. A100 80GB listed. Output is SOMA, needs retarget. | maybe (output ownership unread) | maybe |
| GVHMR | Licence not readable from README; SMPL-X body model is registration-gated. https://github.com/zju3dv/GVHMR | unconfirmed | unconfirmed | unconfirmed |
| Rokoko Vision | Free = 30 s/month (search result); output commercial terms not found. https://www.rokoko.com/products/video | not assessed | unconfirmed | unconfirmed |
| DeepMotion / Move AI | Paid plans carry commercial rights; DeepMotion terms bar selling motion standalone (review, secondary). Move AI pricing credit-based. | not assessed | no | maybe |
| Cascadeur | Free: "Free and Educational plans don't allow any commercial use"; no FBX export. Indie $19/mo or $96/yr (under $100k revenue), Pro $49/mo. https://cascadeur.com/plans | hand-keyed with physics assist; needs animator skill | no (free tier) | yes (paid) |
Filming oneself with a phone: possible with the video tools above, but no source read on running/combat quality; clean-up needed (unconfirmed).

## Excluded / checked
- SFU mocap: "The data cannot be used for commercial products or resale, unfortunately." https://mocap.cs.sfu.ca/
- Rokoko Motion Library per-asset terms: not found; 2020 article says $3/$6 each, free ones commercial.
- Newer 2025-26 open datasets: only RoboMoCap (CC BY 4.0, robotics, no combat) surfaced (secondary). No CC0/CC-BY combat dataset found.

## Ranked: what the owner should watch first
1. Mocap Online Mobility Pro (Vimeo) and free sword pack: best fit for locomotion + 1H combat, real mocap; B only.
2. Reallusion Sword & Shield Moves/Stunts (YouTube): mocap combat, B with free licence request.
3. Rokoko free walk/run cycles and fight set: free, mocap; check redistribution terms.
4. ACCAD walk/run/martial arts: only A+B-clean option; judge quality in Blender.
5. Kubold unarmed/longsword and Kevin Iglesias melee: cheap, wide coverage, B only.

## Open questions
- CMU primary terms and ACCAD preview video not readable. Mixamo official FAQ 403. Fab full EULA, Rokoko Motion Library terms, GVHMR licence file unread.
- Whether any vendor allows clips in a public GPL repo: none found; ask Mocap Online/Rokoko in writing.
