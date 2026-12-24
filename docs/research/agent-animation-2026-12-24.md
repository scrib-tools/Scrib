# Can an agent animate fight moves, copying a video? (2026-12-24)
Web research by one agent, sources opened unless said; then checked against this repo. Nothing was tried. Owner's question: running and rolling attacks, moves per weapon.

## Answer
An agent can animate a rig. No evidence was found of weapon attacks near Elden Ring's quality. Evidence is mostly single hobby reports.
- Agent + Blender test (Dec 2026, https://note.com/mon38/n/n3f5eef65f7f7): key poses alone lost the motion in between; 35 ordered video frames, keyed on 19, worked better; IK knee flips; the numeric checks passed and the author still found it unnatural.
- https://github.com/squall01337/mixamo-llm-mocap (da5e7cc): closest working video copy: video to motion (GVHMR), retarget, foot locks, numeric checks, frame comparison. Punches and kicks, no weapons. Pitfalls: hidden arms wrong, smoothing shrinks strikes. GVHMR and SMPL are non-commercial: borrow the checks, not the model.
- DyCraft (https://arxiv.org/html/2610.40754v1): bare agents key by hand without physical limits; no hands or grips.
- GPT-6.3 Astra takes video; Opus 5.6 takes text and images, so frames.
- GEM-X (https://github.com/NVlabs/gem-x): video to motion on the SOMA skeleton our tools already use; code Apache-2.0, weights NVIDIA Open Model License; 8 GB not confirmed, hand weights' licence not read, no figures for swords.
- PromptHMR non-commercial; SAM 3D Body, WHAM, TRAM: terms not settled. Mixamo and Unity store clips: not in a public repo.
- Rights: single movements are generally not protected (US Copyright Office circular 52); footage and other games' animation are. Safest: own footage. No film or game footage.

## Against this repo
- The researcher proposed Quaternius clips as the base. **Rejected by the owner already** ("very bad", `docs/roadmaps/combat.md:33`); the full packs are in `animation packs/`.
- An agent keying a rig from video was rejected on 2026-12-12 (`bevyrrowind/docs/specs/animation-sources.md:94`: about $2.5 to 3.5 per 3 s clip, reads as robotic), own recordings too (do not scale to thousands). The owner reopened it on 2026-12-24 for a few dozen fight moves.
- Clips edited from Morrowind's cannot be published; an edit list applied to the player's install could.
- We have MotionBricks (fills between poses) and a retarget from SOMA (`scrib-motiongen`): the reported weak spot, the in-between, is what it does.

## Proposed trial: declined by the owner, 2026-12-24
"No, we'll wait for Kimodo etc. to become better and solve that issue." Do not propose it again; look again when a motion model shows good weapon attacks.

One running and one rolling attack, one-handed sword, from the same short video. Arm A: agent sets poses from frames in Blender, MotionBricks between. Arm B: GEM-X, then the agent repairs feet, blade and hands. Raw to the owner in `level-sparring` with a live switch; at most 5 repair passes per arm; hours written down.
