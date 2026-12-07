# Open source and free data for everyday character-object interaction (2026-12-07)

Method: web search plus page fetches this run. Every claim has a URL. Where a fetch failed or a page gave no date, it is marked "unconfirmed". Several GitHub pages showed no last-commit date through the fetch tool, so "last activity" is mostly unconfirmed.

## Answer in brief

No complete, redistributable, decent-quality set of everyday interaction animations (sit/stand on chairs, lie down, lean, pick up/put down, carry, eat/drink) was found. CC0 packs cover sitting, some tool use and a few drinking/farming clips, and nothing found covers pick up, carry or lean. The big mocap interaction datasets are non-commercial or gated. Details below.

## 1. Code: interaction systems

Finding: no open-source, readable smart-object system with animation alignment turned up for Godot, Unity, Unreal or O3DE. The search tool said so explicitly for each engine.

- **Unreal Smart Objects / Motion Warping** are engine source, not open and not reusable. A third-party guide shows sit slots with Sit_Enter / Sit_Loop / Sit_Exit clips and names seat-to-animation alignment (clip authored for one chair height, another floor height) as the usual pain point: https://christiansantori.com/blog/unreal-engine-smart-objects . Epic's Motion Warping plugin (Stride / Orientation / Slope warping, Root Motion Delta attribute) lives in the engine tree: https://dev.epicgames.com/documentation/en-us/unreal-engine/API/Plugins/MotionWarping . A community Lyra "sit on chair via motion warping" tutorial exists, licence unconfirmed: https://forums.unrealengine.com/t/community-tutorial-ue5-lyra-interaction-ability-sitting-down-on-a-chair-using-motion-warping-tutorial/1929830 . Use: design reference only (warp the entry clip to the seat transform).
- **Godot**: only generic pickup/interact kits found (Interaction Kit 3D by ninetailsrabbit, MIT per listing; MASSHUU godot-interaction-system, MIT per listing). No sit alignment. Forum advice for sitting is "play sit animation, tween to seat marker". https://forum.godotengine.org/t/how-can-i-make-my-character-sit-on-a-chair/39651 . Licence per listing only, not read from LICENSE.
- **Unity**: `unitycoder/Traverser` (MIT, 796 commits) is a traversal toolkit: ledge grab, vault, climb, feet IK, aim IK, custom motion warping, custom root motion, active ragdoll. Interaction is ledges, not furniture; no motion matching. https://github.com/unitycoder/Traverser . `ciro-unity/AnimationRigging-AdvancedSetups` has an "Object Interaction" setup (look at interactable, hand IK from any approach angle); no licence visible, so unusable until checked. https://github.com/ciro-unity/AnimationRigging-AdvancedSetups
- **Veloren** (3D voxel game): has a procedural `SitAnimation` that computes the pose at runtime with sine waves, a stop ramp, head look and hand/feet placement, no keyframes. Licence header not shown in the docs page; repo licence unconfirmed. https://docs.veloren.net/src/veloren_voxygen_anim/character/sit.rs.html . Idea: a procedural sit pose is a valid fallback for a character with no clips.
- **KCD-Synced (Kingdom Come mod)**: PR "Npc.useObject: NPCs sit and lie on placed smart objects with the game's own animations": NPC walks to an approach point, sits on a seat (one NPC per seat), plays sit-down, holds idle. Modding script logic, uses the game's own clips, so only logic is a reference. https://github.com/KCD-Synced/KCDS/pull/63
- **Bethesda reimplementations**: nothing found. The Skyrim/Fallout results were all Creation Kit/Nexus furniture docs (animation type Sit / Sleep / Lean set in the NIF, markers show alignment). https://wiki.beyondskyrim.org/w/images/a/ab/Nifskope_Furniture_tutorial.pdf . OpenMW furniture: not searched in depth, unconfirmed.
- **Space Station 14, 0 A.D., Overgrowth**: not checked; no source read.

## 2. Code: runtime animation tech

- **bevy_animation_graph** (mbrea-c): Apache-2.0 OR MIT. Version table lists Bevy 0.20 on `master` (dev branch), 0.19 = crate 0.11, 0.18 = 0.10. Built-in two-bone IK node, state machines, blend spaces, event-track sync, partial ragdolls in editor. 155 commits. Last commit date unconfirmed. https://github.com/mbrea-c/bevy_animation_graph . Relevant for ideas, you have your own graph.
- **bevy_mod_inverse_kinematics** (Kurble): MIT OR Apache-2.0; README table lists Bevy 0.20.x = plugin 0.13, so it tracks our Bevy. Positional and pole targets; example is a skinned arm following the cursor. Chain solver only, no foot/interaction setup. https://raw.githubusercontent.com/Kurble/bevy_mod_inverse_kinematics/master/README.MD
- **bevy_fabrik**: FABRIK, only 0.1.x releases from 2024 per search summary, no multi-chain; stale. https://docs.rs/bevy_fabrik . **bevy_ik** (gschup) is WIP for Bevy 0.9. https://github.com/gschup/bevy_ik
- **voxell-tech/bevy_motion_matching**: Apache-2.0 OR MIT, 275 commits, MSRV 1.85, motion matching on pose + trajectory database, being split into library and example crates. Bevy version and data licence not stated; README cites LAFAN1. https://github.com/voxell-tech/bevy_motion_matching
- **orangeduck/Motion-Matching**: code MIT, basic and Learned Motion Matching demos in C++. The bundled Ubisoft La Forge (LAFAN1) data is CC BY-NC-ND 4.0, so unusable. https://github.com/orangeduck/Motion-Matching
- **godot-motion-matching** (GuilhermeGSousa): MIT, v0.2.1, Godot 4.4+, still in development. https://godotengine.org/asset-library/asset/3822
- **ozz-animation**: MIT, C++ runtime (sampling, blending) plus offline toolchain from glTF/FBX. The fetched summary did not mention IK or retargeting, so unconfirmed. https://github.com/guillaumeblanc/ozz-animation
- **Godot 4.6** added a native IK family on SkeletonModifier3D: TwoBoneIK3D, SplineIK3D, FABRIK3D, CCDIK3D, JacobianIK3D, plus LookAtModifier3D and RetargetModifier3D from 4.4. MIT engine; a readable reference for solver design including joint twist constraints. https://godotengine.org/article/inverse-kinematics-returns-to-godot-4-6/ (via search summary; class reference not read).
- **Rust retargeting**: `bevy_vrm1` has a VRMA bone retarget module (licence not seen); `anymotion` (early prototype, Apache); `animsmith` (MIT OR Apache-2.0, a checking CLI). Nothing mature. https://docs.rs/crate/bevy_vrm1/0.2.0/source/src/vrma/retarget/bone.rs , https://docs.rs/crate/anymotion/0.1.0/source , https://docs.rs/animsmith
- Not found: an open FBIK solver crate for Bevy; an open motion-warping implementation outside Unreal/Traverser.

## 3. Free animation data

Verdict legend: OK = redistributable in an open-source game repo; NO = unusable.

| Source | Interaction content | Licence (deciding text) | Verdict |
|---|---|---|---|
| Quaternius Universal Animation Library (UAL1) | 120+ clips, universal humanoid rig, GLB/FBX; sitting included; pickup/carry not mentioned | CC0, "free for personal, educational, and commercial projects" https://quaternius.com/packs/universalanimationlibrary.html | OK |
| Quaternius UAL2 | 130+; melee, parkour, farming, fishing, drinking, gestures; no sit/pickup confirmed | CC0 https://quaternius.com/packs/universalanimationlibrary2.html , https://digitalproduction.com/2026/02/10/130-animations-one-rig-zero-drama/ | OK |
| KayKit Character Animations | 161 humanoid clips (Rig_Medium ~100, Rig_Large ~23-25); emotes incl. sitting, lying down; "interacting"; digging, lockpicking, fishing, hammering, pickaxing | "Creative Commons Zero v1.0 Universal" https://kaylousberg.itch.io/kaykit-character-animations | OK; best CC0 coverage of sit and lie, stylized low-poly rigs |
| Mesh2Motion | 170+ animations across many rigs, human ones partly from Quaternius; tool code MIT | "animations and outputs are licensed under CC0" https://mesh2motion.org/ | OK; no interaction list |
| KinemIQ free pack | 35 CC0 clips incl. sit and get up | CC0 1.0 https://kinemiq.itch.io/free-game-animations | OK, tiny |
| KinemIQ full library | 460 clips; "Other moves" has sitting down / standing up; 175 CC0 (Quaternius), 170 CC BY 4.0 (100STYLE), 115 CC BY 3.0 (ACCAD Open Motion Project); no lie, pick up, carry | CC BY needs credit https://kinemiq.app/free-game-animations/ | OK with credits; check the per-clip source |
| ACCAD Open Motion Project | Walk, run, gestures, martial arts, dance; no chair/pickup listed | "licensed under a Creative Commons Attribution 3.0 Unported License" https://accad.osu.edu/research/motion-lab/mocap-system-and-data | OK with credit, no interactions |
| CMU Mocap | 2,605 trials, 6 categories; sit/lie not confirmed | per search summary of the official page: "free for all uses", may be in commercial products, "may not be resold directly, even in converted form"; fetch of the official page failed on TLS, so quote unconfirmed https://mocap.cs.cmu.edu/resources.php . A 4TU FBX conversion is labelled CC BY-NC 4.0 https://data.4tu.nl/datasets/0448aab2-3332-449f-a8e2-d208cb58c7df | Probably OK from the original, never from the 4TU copy; verify |
| Mixamo | Large library incl. sit, pickup, etc. | Adobe FAQ: "Any type of free distribution of character or animation raw files" is not allowed; "the only thing you can't do is distribute the raw character and animation files" https://community.adobe.com/t5/mixamo-discussions/mixamo-faq-licensing-royalties-ownership-eula-and-tos/td-p/13234775 (adobe helpx FAQ returned 403) | NO for an open repo. Could be used locally to author derived clips only if the raw files are not shipped; legal reading unconfirmed |
| AMASS | Large SMPL mocap | "any use for commercial purposes, is prohibited"; "may not be reproduced ... to any third party" https://amass.is.tue.mpg.de/license.html | NO |
| SAMP (MPI) | Sitting, lying, walking styles on objects | Download needs registration and licence acceptance; terms not read; MPI licences are non-commercial in AMASS case https://samp.is.tue.mpg.de/ | NO (assumed, unconfirmed) |
| TRUMANS | Human-scene interaction | Form restricts to "non-commercial research and education" (search summary) https://docs.google.com/forms/d/e/1FAIpQLSdF62BQ9TQTSTW0HzyNeRPhlzmREL5T8hUGn-484W1I3eVihQ/viewform | NO |
| Bandai Namco Motiondataset | 17 content types incl. daily activities; 36,673 + 384,931 frames | README: "CC BY-NC 4.0" https://github.com/BandaiNamcoResearchInc/Bandai-Namco-Research-Motiondataset/blob/master/README.md | NO |
| LaFAN1 | Locomotion, fighting | CC BY-NC-ND 4.0 (via Motion-Matching README) | NO |
| BONES-SEED | 142,000 sequences, SOMA skeleton, object manipulation | "Upload the Dataset to a public repository" and "redistribute the raw Dataset" prohibited; commercial rights limited to eligible licensees (<$1M revenue startups) https://bones.studio/info/seed-license | NO (cannot ship raw; outputs ownable only if raw not extractable) |
| HUMOTO (Adobe) | 735 sequences, 63 objects, mocap human-object interaction | Full set by request, separate research and commercial licences; only a 10% subset public https://research.adobe.com/publication/humoto-a-4d-dataset-of-mocap-human-object-interactions/ (via search summary) | NO |
| OMOMO / CHOIS / CHOICE | carry, push, pull, pick-and-place | Data licence "not stated" (code MIT) https://github.com/Shimingyi/awesome-animation-datasets/blob/main/docs/categories/human-body.md | Unconfirmed; lacks a licence = all rights reserved |
| RoboMoCap | loco-manipulation | awesome-list shows CC BY 4.0; paper page did not confirm https://arxiv.org/pdf/2611.10994 | Unconfirmed; robot-oriented, not game quality |
| Seamless Interaction (Meta) | human-human | CC-BY-NC 4.0 per search summary | NO |
| Epic Game Animation Sample (500+) | Large | CGChannel (2024) reports it is "only licensed for use with Unreal Engine" (search summary; fetch 403) https://www.cgchannel.com/2024/06/get-500-free-game-ready-animations-for-use-in-unreal-engine ; Epic EULA fetch 403 | NO / unconfirmed; treat as engine-locked |
| Unity Starter Assets | Third-person basics | Listing labelled "Non standard EULA", terms not read https://assetstore.unity.com/packages/essentials/196526 | NO (unconfirmed) |
| CIRCLE, HUMANISE, HumanML3D, Nymeria, Rokoko, ActorCore, Truebones | | no licence page fetched | Not found |

100STYLE: the repo fetch 404'd. KinemIQ states 100STYLE is CC BY 4.0 (https://kinemiq.app/free-game-animations/); the existing project memory already rejects it as cartoony.

## 4. Blender-side tooling

- **Retarget add-on (KBSBAUDRICE/Retarget)**: GPL-3.0-or-later, fork of Expy Kit and Animaide, retargets and converts to Rigify, requires Blender 5.0+ (per search summary of the extension listing; page fetch 403). https://extensions.blender.org/add-ons/retarget/
- **Rokoko free retarget add-on (2020)** and paid ones (QuickMO $35, RetargetKit): https://www.blendernation.com/2020/07/22/blender-secrets-free-retargeting-add-on/ . Not recommended: older or paid.
- **FreeMoCap**: AGPL-3.0, so it cannot be linked or ported; running it as an offline tool producing data may be fine but output rights are unconfirmed. https://github.com/freemocap/freemocap
- **Cascadeur** terms: page 404, not found. Pose libraries and Rigify docs: not researched.

## 5. Ranked shortlists

### (i) Five most reusable code projects

1. **bevy_mod_inverse_kinematics** (MIT/Apache, tracks Bevy 0.20 as v0.13). Direct drop-in for hand/foot chains if our two-bone solver is not enough. https://raw.githubusercontent.com/Kurble/bevy_mod_inverse_kinematics/master/README.MD
2. **bevy_animation_graph** (MIT/Apache, Bevy 0.20 on master). Reference for graph nodes, two-bone IK node, partial ragdoll. https://github.com/mbrea-c/bevy_animation_graph
3. **voxell-tech/bevy_motion_matching** (MIT/Apache). Only Rust motion matching; useful if we want transition search for sit-down/stand-up blends. https://github.com/voxell-tech/bevy_motion_matching
4. **Traverser (Unity, MIT)**. Readable custom motion warping, root motion and feet IK, the closest open implementation of warping a clip onto a target. https://github.com/unitycoder/Traverser
5. **Godot 4.6 IK modifiers (MIT)** and **Veloren's procedural SitAnimation**. Reference solvers and a clip-free sit fallback. https://godotengine.org/article/inverse-kinematics-returns-to-godot-4-6/ , https://docs.veloren.net/src/veloren_voxygen_anim/character/sit.rs.html

Gap: none of these is a furniture/smart-object-with-alignment system; ours would remain original.

### (ii) Five most usable data sources

1. **KayKit Character Animations (CC0)**: sitting, lying down, interacting, digging, lockpicking, fishing, hammering. Fills sit/lie/hammer gaps, but only for KayKit's stylized rigs, so retarget quality has to be tested.
2. **Quaternius UAL1 + UAL2 (CC0)**: sit (UAL1), drinking, farming, fishing, push, crawling. Fills drink and sit; no confirmed pickup/carry.
3. **KinemIQ full library (CC0 + CC BY)**: "sitting down" and "standing up" transition clips. Fills chair enter/exit, credit needed for CC BY items.
4. **CMU Mocap (original site; probably free for all uses, verify the sentence)**: realistic human motion for pose references and possibly clips; fills nothing proven.
5. **Mesh2Motion (CC0)**: pipeline for putting CC0 clips on arbitrary rigs; no new interaction content.

Gaps not filled by any usable source: pick up from floor/table/shelf, put down, carry, lean on wall/counter/railing, eat, chairs of different heights, lie down on a bed.

### (iii) Does a free, redistributable, decent-quality everyday-interaction set exist in late 2026?

No. The licence-clean material (CC0 packs from Quaternius, KayKit, KinemIQ) covers sitting, some lying, and a few tool/drink clips; no source found covers pick up, put down, carry, lean or eat. Everything with real interaction content (Mixamo, AMASS, SAMP, TRUMANS, BONES-SEED, HUMOTO, Bandai Namco) is non-redistributable or non-commercial per the licence texts above. Absence is of what I could verify; per-clip name lists of KayKit and UAL1/2 were not read in full (Quaternius animation viewer https://quaternius.com/animviewer.html would settle it).

## Not found

- Open-source Bethesda-engine furniture implementation (no project found), OpenMW furniture.
- Open smart-object system with animation alignment in Godot/Unity/O3DE.
- Open FBIK crate for Bevy; mature Rust retargeting library.
- Official Mixamo terms text (helpx FAQ 403; only the Adobe community FAQ read).
- Epic content licence and Game Animation Sample listing text (403).
- CMU licence sentence verified from the official page (TLS error), Cascadeur free-tier terms (404).
- Licences for CIRCLE, HUMANISE, HumanML3D, Nymeria, Rokoko free packs, ActorCore free, Truebones, OpenGameArt/itch CC0 packs beyond those above, Blender Studio libraries, MoCap Online, Unity Starter Assets terms.
- Last-commit dates for most GitHub repos (fetch tool did not show them).
