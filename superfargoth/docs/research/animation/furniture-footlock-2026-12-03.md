# Furniture use and foot-lock research (2026-12-03)

Only claims backed by a page read this run. Where nothing could be sourced, it says so.

## 1. Smart objects / furniture entry in shipped engines

### Unreal (Smart Objects, Gameplay Behaviors, Motion Warping)
- A slot can carry several entrance annotations (entry points); this "can be used to add multiple entry points to a slot, or to validate the entries against navigation data". https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/SmartObjectsModule/FSmartObjectSlotEntranceAnnotati-
- The highest `SelectionPriority` entrance wins; `bCheckTransitionTrajectory` discards an entrance whose path to the slot collides; a request can test the user's capsule at the entrance; the slot location can serve as a fallback candidate. Same page (search-result excerpt of the API reference).
- The StateTree task `FindSlotEntranceLocation` ranks candidates (e.g. by distance) and optionally validates them for nearby navigable space and no collisions. https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/GameplayInteractionsModule/FStateTreeTask_FindSlotEntranceL-
- Blueprint API `GetSlotEntranceTransform(definition, slotIndex, entranceIndex)` returns offset plus rotation, so an entrance carries a facing, not just a point. https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/SmartObjectsModule/USmartObjectBlueprintFunctionLib-/GetSlotEntranceT- (title and signature seen in search results only; the page body was empty when fetched).
- Quick start flow is find (40x40 m search box), claim, use; the slot stays occupied until the animation finishes. The page says nothing about walking to the slot or entrances. https://dev.epicgames.com/documentation/unreal-engine/smart-objects-in-unreal-engine---quick-start
- Motion Warping: windows are anim-notify states in a montage; the clip must have root motion enabled; each window warps translation and rotation separately (rotation can match the target's rotation or face it); a named warp target is set at runtime from a transform (Add or Update Warp Target from Transform). https://dev.epicgames.com/documentation/unreal-engine/motion-warping-in-unreal-engine
- The Motion Warping page does not discuss foot sliding (same page). It also does not say whether Epic's own sample warps the enter clip into the slot; I found no source for that. Nothing found confirming City Sample / Matrix Awakens uses smart objects for sitting.

### Bethesda furniture
- Furniture markers have a marker keyword and selectable "Marker Entry Points" (directions it can be entered from); Skyrim ships L, R and LR variants of a chair because access is not collision-checked. https://ck.uesp.net/wiki/Furniture (quoted from a search result; the page itself returned 403 to fetch).
- Fallout 4 CK lists entry types Front, Rear, Right, Left, Other. https://falloutck.uesp.net/wiki/Furniture (search result only).
- Modders report each entry point has its own animation played before the sit-down animation, and that moving an entry point means remaking the enter animation. Community, not official. https://forums.nexusmods.com/topic/10242203-remaking-the-furniture-entry-points/page/3 (search result excerpt only; the thread returned 403).
- A package sends the NPC to the marker, then snaps it into the furniture; exit plays an animation that ends at the entry/exit marker. Community. https://forums.nexusmods.com/topic/9417698-make-npcs-player-use-furniture-without-the-enter-furniture-animation (search excerpt only).

### Cyberpunk 2077 workspots
- A `.workspot` holds `worksSequence` lists of `workAnimClip` entries (`idleName`, `animName`); playback can "jump" between animations in the same workspot; an entity plays it through a `workWorkspotResourceComponent`. https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/animations/animations/abusing-workspots
- That page says nothing on entry/exit phases, sync points, alignment or root motion. I found no CDPR GDC talk or doc on them.
- Modders report NPCs "turn on the spot" to face the chair when sitting; standing workspots work better. Community only, not primary. https://www.nexusmods.com/cyberpunk2077/mods/32903 (search excerpt).

### Rockstar scenarios
- No Rockstar GDC talk or official doc found. GTA V modding threads: scenarios include props; some have an Enter anim, and the start-scenario call has a flag to play it; heading passed to scenario start is unreliable on NPCs (scripters make the ped face the right way first). Community, not Rockstar. https://gtaforums.com/topic/869027-proper-way-to-make-a-ped-sit-down/ , https://gtaforums.com/topic/796181-list-of-scenarios-for-peds/ (search excerpts).
- RDR2 mods show NPC-only scenarios (benches, wall leaning) and an occupancy check (the prompt hides if an NPC uses the point). https://www.nexusmods.com/reddeadredemption2/mods/1889 (search excerpt).

Unanswered by sources: how Rockstar or CDPR achieve exact arrival, whether their enter clips contain steps, how they avoid sliding during alignment. Do not treat any answer as sourced.

## 2. Foot-skate cleanup at authoring/bake time

- Kovar, Schreiner, Gleicher 2002: footplant constraints satisfied exactly, with smooth changes; no nonlinear optimisation; IK applied per frame causes discontinuities when constraints switch, so changes on constrained frames are blended into neighbouring unconstrained frames; ankle-orientation pops fixed by plain blending; knee popping near full extension is avoided; when the ankle cannot reach, the root is projected toward the reachable point, the projections are filtered, and the leg is stretched slightly. The project page gives no numeric thresholds. https://research.cs.wisc.edu/graphics/Gallery/kovar.vol/Cleanup (paper PDF was unreadable by the fetcher).
- Kimodo's own contact labeller `foot_detect_from_pos_and_vel`: ankle and toe per side; contact when speed < `vel_thres` AND height < `height_thresh`; both are required arguments with no default shown; no temporal smoothing. https://research.nvidia.com/labs/sil/projects/kimodo/docs/_modules/kimodo/motion_rep/feet.html
- GenMM `foot_contact`: contact when per-frame displacement norm < 0.018 (default, skeleton units, no height test); hard 0/1 label; frame 0 always non-contact. https://huggingface.co/spaces/wyysf/GenMM_bak/blob/main/utils/contact.py
- Same file `constrain_from_contact`: each contiguous contact run replaced by its mean foot position (foot fixed); non-contact frames within L=5 frames of a contact are blended toward the nearest contact position with the smoothstep `2t^3 - 3t^2 + 1`; blends from both sides interpolated. Same URL. (Only a position constraint; leg IK is left to the caller.)
- UnderPressure (Mourot et al. 2022): learned contact detection beats height/velocity threshold heuristics and holds up on noisy or blended input; labels then drive an optimisation-based IK cleanup. https://arxiv.org/abs/2208.04598 . Threshold heuristics fail on blended motion, which is our case (chained generated clips).
- Not found: published numeric thresholds (cm, cm/s) from Kovar or a text-to-motion paper; a 2024 diffusion in-model cleanup paper appeared in search but its PDF was unreadable, so it is not cited. Thresholds must be tuned by us on our skeleton and printed by a measurement test.

## 3. Runtime safety net during blends/transitions

- Unreal's AnimationWarping plugin has a Foot Placement node with lock types: ball/toe pivot, ankle pivot, and full lock (`EFootPlacementLockType`), plus IK root and pelvis bone settings. https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/AnimationWarpingRuntime/EFootPlacementLockType and https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/AnimationWarpingRuntime/FFootPlacementRootDefinition (search excerpts).
- Pose Warping (Orientation, Stride, Slope Warping) adjusts leg IK to locomotion direction, capsule speed and floor normals; some need root-motion clips. The page does not mention foot locking. https://dev.epicgames.com/documentation/en-us/unreal-engine/pose-warping-in-unreal-engine
- A Unity motion matching thesis reportedly blends the foot to its locked position via inertialization and then runs analytic two-bone leg IK; I could not confirm this in the text (abstract only). Treat as unverified. https://arxiv.org/abs/2310.05215
- Not verified: Clavet GDC 2016 and Bollo GDC 2018 (inertialization) content; Vault pages blocked. https://www.gdcvault.com/play/1022985/Motion-Matching-and-The-Road

## What this means for us

- Entry data per furniture: a list of entrance transforms (position + facing, a priority, optional validity tags such as navmesh/capsule-clear), like UE slot entrance annotations and Bethesda entry-direction variants. Several directions are normal.
- Arrival: path to the entrance transform and stop with the facing set (UE entrance transform, Bethesda marker). Authors place an entrance only where the stand-hub pose lands exactly on it, so no warping is needed for the common case.
- Enter clip: authored per entry direction (Bethesda practice, community-sourced) and starts from the standing hub. Include the steps or turn inside the clip, since clip and entrance are a matched pair.
- If residual misalignment must be absorbed, do it before the enter clip while the character still walks (path end tolerance), not as root-motion skew inside it; UE's warping docs give no foot-slide guarantee.
- Bake-time cleanup order: label contacts per clip, constrain each contact run to its mean position, blend over about 5 frames with smoothstep (GenMM values, adopt as starting point), then two-bone IK to reach the locked foot and filter the root correction as Kovar does.
- Contact labelling: speed AND height test per ankle and toe (Kimodo style), then a hysteresis and minimum-run filter we add ourselves (none of the sources do it; the thresholds are ours to tune, as printed measurement tests).
- Check chains, not only clips: run the same labeller on each hub-to-hub chain (stand, enter, loop, exit) after concatenation, since blended motion is where threshold labelling fails (UnderPressure).
- Runtime net: an ankle/toe lock with IK offset and blend (UE Foot Placement as the shape of it) only during blends; the bake gate should make it rarely active. Unsourced details (inertialization blend into the lock) are for a later design pass.
