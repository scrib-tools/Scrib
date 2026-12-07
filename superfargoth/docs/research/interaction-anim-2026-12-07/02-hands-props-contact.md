# Hands, props and contact precision: how games make pick-up, put-down, carry and push/pull work

Research notes, 2026-12-07. Web only. Every claim has the URL fetched in this run. Source type is marked:
**[1st]** = official docs, developer's own write-up, vendor docs; **[2nd]** = forum, news, fan or modder analysis.
Where a topic had no source, it is in "Not found" at the end (nothing is filled from memory).

## 1. RootMotion Final IK "Interaction System" (Unity) [1st]

Source: https://www.root-motion.com/finalikdox/html/page10.html ; class refs
https://www.root-motion.com/finalikdox/html/class_root_motion_1_1_final_i_k_1_1_interaction_system.html and
https://www.root-motion.com/finalikdox/html/class_root_motion_1_1_final_i_k_1_1_interaction_object.html

Data model (what is authored):
- `InteractionSystem` sits on the character next to the FullBodyBiped IK. `StartInteraction(effectorType, interactionObject, interrupt)` starts one effector (a hand, etc.) on one object. (page10)
- `InteractionObject` says how the interaction looks and feels, not which body part does it; one object serves several effectors. It holds `weightCurves`, `multipliers`, `events`, a look-at target, and `otherTargetsRoot` (where `InteractionTarget`s are found at initiation). `length` is the longest curve. (page10; InteractionObject ref)
- `InteractionTarget` is an optional pose marker (a transform under the object) with an `effectorType`; the runtime effector is matched to the target of the same type. If an object has no targets, all effectors use the object's own position and rotation. Fields: `effectorType`, `multipliers`, `interactionSpeedMlp`, `pivot`, `twistAxis`, `twistWeight`, `swingWeight`, `rotateOnce` (the last four turn the target to face the character at the start). (page10)
- Authoring a target: duplicate the character, pose a hand on the object, parent that hand hierarchy to the object, add `InteractionTarget` to the hand bone. For finger shapes, add a HandPoser/GenericPoser on the real hand and drive it with the `PoserWeight` curve. (page10)
- Weight curves (x = seconds since interaction start): PositionWeight, RotationWeight, PositionOffsetX/Y/Z, Pull, Reach, RotateBoneWeight, Push, PushParent, PoserWeight. Pull, Reach, Push map onto `FBIKChain.pull/reach/push`. (page10)

Timeline (what is procedural):
- There is no timeline asset: the interaction lasts as long as its longest curve; curves and events share one clock. (page10)
- Events fire at a `time`: pause, pick-up, play animation, send message. `pickUp` parents the object to the effector's bone ("works as expected only with a single effector"); two-handed pick-up is delegated to a demo scene "Interaction PickUp2Handed" with no description. (page10)
- Pause/resume: a pause event halts it; `ResumeInteraction(effector)` or `ResumeAll()` continue. A typical pick-up is: reach curve up, pause at the grasp moment (waiting for a gameplay/animation signal), resume, `pickUp` event reparents the object, curves ease out. (page10; this sequencing is my reading of the documented pieces)
- System defaults: `fadeInTime` 0.3 s, `speed` 1, `resetToDefaultsSpeed` 1 (blends the FBBIK channels back when idle). Events: OnInteractionStart/Pause/Resume/Stop/PickUp/Event. (InteractionSystem ref)
- Failure prevented: hand misses the object (target transform on the object plus Reach/Position curves), prop pop (parenting happens when position weight is full), wrong finger pose (Poser curve).
- Objects can also be animated instead of the character (door, button): Animator events OnStartAnimation/OnTriggerAnimation/OnReleaseAnimation/OnEndAnimation, and the character follows. (page10)

## 2. Unreal Engine 5

- **Motion Warping** [1st] https://dev.epicgames.com/documentation/unreal-engine/motion-warping-in-unreal-engine : a notify-state window on a montage warps root motion to a named target. Types: Skew Warp (location and rotation match by end of window) and Scale. Options: Ignore Z, Warp Rotation Time Multiplier (2 s window, 0.5 gives final rotation in 1 s), target from Static transform or Bone. The page says to end the window at the key moment (e.g. the moment the hand contacts the obstacle in a mantle). It states no tolerances. It warps the root only, not the hand; hand placement needs IK on top.
- **Contextual Animation plugin** (experimental; chair participates in a scene) [2nd, modder guide + API refs]: https://vorixo.github.io/devtricks/contextual-anim . A Scene asset holds roles, tracks (one montage per participant), warp point definitions, and selection criteria (Cone, Distance, Trigger Area). Alignment is done with Motion Warping on the initiator; a non-animated actor such as a chair can be a role. Epic's API lists IK-target accessors on the scene actor component (get by goal name, add custom goals) https://dev.epicgames.com/documentation/en-us/unreal-engine/python-api/class/ContextualAnimSceneActorComponent (from search snippet; the page body was not fetched).
- **IK Rig / Full Body IK** [1st]: https://dev.epicgames.com/documentation/en-us/unreal-engine/control-rig-full-body-ik-in-unreal-engine : per-effector Position Alpha, Rotation Alpha, Strength Alpha (0 = hand does not pull the chain), Pin Rotation (1.0 = prop orientation, 0.0 = animated wrist), Pin to Input root for low-distance reaches where the torso stays, Preferred Angles for predictable elbows, Limits on wrist/elbow, Iterations and Mass Multiplier (0-5). The page does not describe props; applying it to props is my inference.
- **Two-handed prop** [1st for the doc, 2nd for the socket recipe]: the UE 4.27 Hand IK Retargeting doc (403 on direct fetch; seen in search results only) describes Two Bone IK on both hands with a hand-favoring FK weight. A forum answer recommends a socket on the prop where the second hand goes, feeding that socket's location to Two Bone IK https://forums.unrealengine.com/t/whats-the-proper-way-to-attach-2-hands-to-an-object-using-fabrik/457648 (search-snippet-level). The Weapon Goals retarget op has a per-hand IK alpha and prop-hand bones (search summary of https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/IKRig/FIKRetargetWeaponGoalsOpSettings; page body was empty).
- **Game Animation Sample (UE 5.8)** [2nd]: Epic's tech blog (403 on fetch) was summarised by search as: Pose Search Interaction Assets for multi-character motion matching with built-in motion-warp handling, "not a fully fledged interaction system" but shows motion matching for objects in the world; benches via State Tree. Primary page: https://www.unrealengine.com/tech-blog/download-the-latest-game-animation-sample-project-now-updated-for-ue-5-8 ; the secondary summary I could not verify in the body.

## 3. Developer write-ups on pick-up, placement, carrying

- **Animation programmer blog "Procedural Power" [1st, author unnamed, gives no game credit]** https://sites.google.com/view/realtime-animation-tips/tutorials/animation-procedural-power :
  - Older approach: full-body pick-up that aligns and freezes the character; the goal here is to keep moving while picking up.
  - A pick-up animation is chosen from a coverage set by a table query on parameters (the game supplies them); coverage is never perfect, so "you want to correct the animation that's chosen slightly" with a procedural IK solve on the picking hand.
  - Hand IK weight rises towards the pick-up time and eases out after it (no numbers). IK still corrects during the reach and in an ease-out window. Differently sized objects "will likely always need relative IK".
  - Two-handed hold: each hand has an IK target joint that is a child of that hand but inherits the other hand's position; a simple two-bone solver corrects the second hand. Object sockets/locators are stored as a local relative transform applied at pose evaluation (no one-frame latency). Attach joints are parented to the spine, which is more stable than the hands. A layered blend adjusts hand poses per object.
  - Says Last of Us E3 trailer might use motion matching with pick-up tags; this is the author's guess, not a Naughty Dog statement.
- **Same author, "Interacting with the world" [1st]** https://sites.google.com/view/realtime-animation-tips/tutorials/animation-interacting-with-the-world : include an alignment joint in the animation that code moves to a point on the prop; keep alignment active during the action, not only the approach, "to avoid small precision issues" (unnecessary if you attach to the object); alignment alone suffices for levers, buttons, mantling; hands still need IK on handles such as emplaced weapon grips; annotate the object once with sockets/plugs (offsets relative to a bone in the object's rig) rather than each animation; IK blend weight in/out is usually enough for entering and leaving a hold.
- **Indie pick-up with Final IK [1st]** https://gamedeveloper.com/design/arrival-in-hell-dev-blog-5-picking-up-objects-with-ik : approach to a target position facing the object; a generic animation by height (reach-out for table, bend-down for floor); IK weight blended during the animation; "At the point the IK weight is 100%, we know the hand is positioned on the object", then the object is re-parented to the hand; the animation ends over the pocket and the object is hidden. No numbers given.
- **Meta VR interaction design [1st]**: held objects (part 2) https://developers.meta.com/vr/blog/object-interaction-part-2-locomotion-and-held-objects/ : hierarchy attachment keeps the object precisely at the hand but requires kinematic, and kinematic bodies force dynamic ones out of the way (can push things out of the map); position matching with collisions on keeps the object in valid space. Two-hand hold: one hand is the firm grip, the other a constraint target for orientation; drift beyond range forces fallback to one hand; a simpler option drives pose from the primary grip only. Releasing (part 3) https://developers.meta.com/vr/blog/object-interaction-part-3-releasing-objects/ : "the best way to keep the physics system in a valid state is to only teleport objects to known valid positions"; the rigid body must be in a valid state when it becomes physically active; teleported/attached objects carry no usable velocity; reduce mass temporarily after a teleport if needed. This is the closest source to your "drops on floor" failure.
- Naughty Dog TLOU2 / Uncharted 4, God of War, RDR2, Death Stranding, Hitman, KCD2, Larian: no developer talk on pick-ups found (see Not found). The Naughty Dog TLOU2 motion matching GDC page https://gdcvault.com/play/1027118/Motion-Matching-in-The-Last has no content on hands or pick-ups. The UE forum claim that a pack "chooses the hand by position relative to the item, inspired by TLOU2" is [2nd] and unverifiable.

## 4. Standard techniques with sources

| Technique | Source | Authored / procedural | Prevents |
|---|---|---|---|
| Pick animation chosen from a coverage set by object height/direction, then hand IK corrects the rest, weight peaking at the grasp time | Procedural Power blog (above) | Authored: set of reach clips; procedural: query, IK weight curve | Hand missing the object |
| Reach by blending example reaches, solved by "inverse blending" so the blend hits the target | Huang & Kallmann, https://dx.doi.org/10.1007/978-3-642-16958-8_23 (abstract only, via search) ; comparison of blending techniques on SmartBody https://ict.usc.edu/pubs/An%20Analysis%20of%20Motion%20Blending%20Techniques.pdf (search summary only) | Authored: few example reaches; procedural: weights by optimisation | Gaps in reach coverage |
| Per-object grip pose: pose authored on the object, per hand, mirrored automatically; finger blend 0..1 | SteamVR Skeleton Poser https://valvesoftware.github.io/steamvr_unity_plugin/tutorials/Skeleton-Poser.html ; Meta ISDK https://developers.meta.com/horizon/documentation/unreal/unreal-isdk-hand-grab-poses/ | Authored: pose per object (several per object e.g. cup body vs handle); procedural: mirror, finger blend, Constrained fingers stop at surface | Wrong hand pose, finger penetration |
| Snap mode choice: "Snap Object to Pose" for free objects (mug), "Snap Pose to Object" for fixed ones (lever); Snap Move Duration and Pose Lerp Time smooth the transition | Meta ISDK (above) | Procedural | Prop popping |
| Attach on event once IK weight is 100% | Final IK `pickUp` event (page10); indie dev blog (above) | Event time authored | Prop popping, drift |
| Put-down as reverse: IK to a surface target, then release | Reverse is not documented as such anywhere I fetched; Final IK interaction object with targets on the destination is the nearest (page10). Meta: only teleport to known valid positions | n/a | Prop falling |
| Held object kinematic | Meta part 2 (above); Unity forum thread https://discussions.unity.com/t/solved-picking-up-holding-objects-portal-style/202522 [2nd]: kinematic, gravity off while held, restore on drop | | Prop falling/jitter |
| Two-handed carry: primary hand drives, other hand IK to a socket/IK joint inheriting the first | Procedural Power blog; Meta part 2; UE forum socket recipe [2nd] | Authored: socket on prop; procedural: 2-bone IK | Second hand floating |
| Push/pull with IK-pinned handles | Alignment + hand IK on emplaced weapon handles, parenting to the object so the base moves while the animation pivots (Interacting with the world blog). No push/pull-cart source found. Final IK has Push/PushParent chain channels (page10) | | Hand sliding off handle |

## 5. How games cheat (chairs, furniture, putting back)

- Sims-like: the Zoi forum thread says the game "only has one animation of a Zoi pulling out the chair and sitting down", so chairs work from one side only; mirroring is proposed; items in hand or hair break mirroring [2nd] https://forum.playinzoi.com/t/topic/5406 . The EA answers thread (403 on fetch) was summarised by search as: chairs need clear space behind them for the slide-out animation. This is evidence that the pulled-out chair is an authored full-body clip plus a clearance requirement, not a runtime hand IK.
- Bethesda furniture: modders report entry points and markers are linked to animations ("moving the entry point would also require remaking the animation"); offsets give the final pose position; collision above the mesh pulls the actor up [2nd, search summary] https://forums.nexusmods.com/topic/10242203-remaking-the-furniture-entry-points ; chair variants per entry side (L, R, LR) per UESP via the same search. So: authored enter clip per side, marker for final transform, no chair motion reported.
- The Cutting Room Floor lists RDR2 unused clips named chair_enter, chair_exit_stand, chair_idle (cut companion activity) [2nd] https://tcrf.net/Red_Dead_Redemption_2/Unused_Animations/anim%5Cingame/clip_script_ca.rpf/A-J . This shows an enter/idle/exit set per chair, nothing about a chair moving.
- No developer statement found that any shipped game pulls the chair with IK. Games that show it (Zoi) author it as part of the sit clip. Chairs must be reset to a stored transform afterwards (not documented; unconfirmed).
- Standardised furniture heights: no source found.
- Put "back": Meta advice (teleport to known valid positions only) is the only source; storing a transform and restoring it is consistent with it but no game source was found.

## 6. Academic / open implementations

- ADAPT (Shoulson, Marshak, Kapadia, Badler; open source): animation layer with reaching, gaze, gesturing, sitting; integrates IK-based, data-driven and physical controllers by blending https://repository.upenn.edu/hms/151 (search summary; the preprint fetch failed on an expired certificate). Code linked from https://people.cs.rutgers.edu/~mk1353/projects-adapt.html (not fetched).
- Feng, Huang, Kallmann, Shapiro: example-based locomotion + path finding + grasp + gaze controllers completing a reach-and-pick-up task in real time https://ict.usc.edu/pubs/An%20Example-Based%20Motion%20Synthesis%20Technique%20for%20Locomotion%20and%20Object%20Manipulation.pdf (search summary only; fetch 404).
- Kallmann 2003, probabilistic roadmap planning of reaching with a probabilistic IK solver proposing goal postures matching predefined grasps https://diglib.eg.org:443/xmlui/handle/10.2312/8747 (search summary).
- Parametric motion graphs generate reaches to any shelf location from few examples https://pages.cs.wisc.edu/~heckr/Papers/PMGFullPaper.pdf (search summary).
- Open-source Rust physics pickup: avian_pickup (only dynamic bodies) https://raw.githubusercontent.com/janhohenheim/avian_pickup/main/readme.md (search summary). Not suited to kinematic carry.

## A minimal robust recipe

(i) One-hand pick-up from a table, put-back at same or another spot
1. Object carries one grip target per hand (and several grip classes: body, handle) plus a grip pose, authored once on the object, mirrored for the other hand. (Final IK InteractionTarget page10; Skeleton Poser; Meta ISDK)
2. Alignment: approach to a standoff point and use a warp window ending at the grasp moment (UE Motion Warping doc), and keep alignment active through the action (blog).
3. Select the reach clip by object height/side from a small set (table-height reach, bend-down); do not rely on it to hit. Correct with two-bone/FBIK hand IK, weight rising to 1 at the grasp frame, eased out after (Procedural Power blog; Final IK curves).
4. Pause the IK at the grasp moment until the hand is at weight 1 (Final IK pause/resume); then attach: freeze physics (kinematic), reparent to the hand socket, snap or lerp over a short time (Final IK pickUp; Meta Snap Move Duration). Final IK `fadeInTime` default 0.3 s is a reference scale (InteractionSystem ref).
5. Put-down: choose a destination surface transform (stored original or a validated free spot); run the same reach with the destination as the IK target; at hand weight 1 release by unparenting and set the transform to the target, never to a physics release (Meta part 3: teleport only to known valid positions). Re-enable physics only after it is placed, or leave it kinematic until settled.
6. Failure guards: hand weight is checked to be ~1 before attach/detach; destination overlap test before placing (Meta part 3).

(ii) Pulling a chair with two hands and pushing it back
1. Treat the chair as the animated side: no source shows runtime IK pulling; the Zoi evidence suggests an authored clip pulling the chair plus a clearance requirement. So author one pull-out+sit clip per approach side (or mirror, accepting hand-prop issues) and a stored chair "pulled" offset.
2. Drive the chair by the animation (kinematic, moved along a straight constrained path using a chair root offset curve), pin each hand IK to a handle socket on the chair back (Interacting-with-the-world blog: parenting/alignment to the object, IK on handles, blend weight in/out; Final IK Push/PushParent channels).
3. Keep alignment active for the whole action (blog). Before the action, check clearance behind the chair (EA answers via search).
4. Push-back mirrors it: stand, hands IK to handles, chair path reversed to the stored original transform, then chair released at exactly that transform.

(iii) Carrying while walking and while sitting
1. Walking: the locomotion graph plays a carry pose or layer; the primary hand holds the object via a socket stored as a local transform evaluated at pose time (blog); the other hand uses two-bone IK to a second socket if the object needs two hands (blog; UE forum; Meta two-hand fallback to primary-only if the off hand drifts out of reach).
2. Attach grip joints to the spine/chest rather than the hand for stability (blog).
3. Keep the object kinematic while held; if it must collide, use position-matching with collision (Meta part 2).
4. Sitting: keep the held attachment as a layer over the sit pose (upper-body slot), with the carry socket still evaluated each frame; IK blend weight (not a state switch) handles entering and leaving (blog). If the table is in reach, the put-down in (i) applies with the sit pose supplying the root. No source found for sit-while-carrying specifically (inference).

## Not found
- Naughty Dog (TLOU2, Uncharted 4) talk on pick-up/hand IK; RDR2 looting; God of War; Death Stranding carrying; Half-Life: Alyx hand pose authoring talk (Valve wiki prop_handpose returned 403; only SteamVR plugin docs read); Hitman; KCD2 eating/herb animations; Larian technique.
- Any developer statement on which shipped game pulls out a chair via IK vs clip; any statement of tolerances (centimetres) or blend times for hand reach beyond Final IK defaults (0.3 s fade) and Skeleton Poser smoothing (10-30).
- Standard furniture/surface height metrics.
- Push/pull cart or crate source (hands pinned to handles on a constrained path).
- Epic's GASP 5.8 blog body, UE Hand IK Retargeting doc body, FIKRetargetWeaponGoalsOpSettings fields, Sims object-slot design docs (403/404/empty).
- ADAPT and Feng et al. paper bodies (certificate/404 errors); only search-summary level.
- Reverse-of-pick-up "stored transform" put-down documented as a technique.
