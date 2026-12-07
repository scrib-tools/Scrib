# Generative / learned character animation for object interaction: state at 2026-12-07

Researcher 03 of 5. Web-only. Every claim has a URL fetched in this run. "(2nd)" = secondary source (press, aggregator, vendor blog). Licence texts are quoted from the page, not legal advice.

## 0. Plain answers

1. **Is text-to-motion good enough for contact-accurate everyday interactions without cleanup?** No. NVIDIA's own Kimodo model card lists foot skating, prompt mismatch, "weakest on actions outside locomotion, gestures, combat, dancing, and everyday activities", and "no awareness of objects in the scene" (https://huggingface.co/nvidia/Kimodo-SOMA-SEED-v1.1). The only vendor claim of "production ready" found is a tool vendor's own guide: gross movement reliable, "contacts and detail need work" (2nd, https://viggle.ai/blog/ai-tools-game-development-animation-layer, via search summary). It is reliably good for locomotion, gestures, blocking, background action.
2. **Is runtime generative in-betweening (MotionBricks) proven for object interaction?** It is a SIGGRAPH 2026 research system with one public demo (NVIDIA's own UE5 demo: sit, pick up sword, jump over bench). It places target poses on objects ("smart primitives") and the model fills the motion. Nobody outside NVIDIA has shown it with varied furniture; no shipped game found. The paper itself says "object interactions are not explicitly modeled", gives no finger handling, and has weak runtime retargeting. So: promising research, not a proven route.
3. **Most promising zero-budget source?** Nothing is turnkey. The best combination found: (a) Kimodo/MotionBricks as a rough-draft generator under NVIDIA Open Model License (outputs not claimed by NVIDIA), (b) author contact quality in-engine with IK and hand/foot pinning, because no generator guarantees contact, (c) video mocap is mostly research-licensed (GVHMR non-commercial; SMPL non-commercial), so unsuitable for an open-source shipped game unless licence-clean alternatives are found. Free datasets with permissive licences for everyday interaction were NOT found: AMASS, SAMP, COUCH, SMPL are non-commercial; Bones-SEED is limited to academics and startups under $1M revenue and forbids redistributing the data.

## 1. NVIDIA MotionBricks

- What: "modular latent generative model" that fills motion between 4 recent poses and up to 4 target poses; three modules (root, pose, decoder). Code Apache-2.0; weights/ONNX under NVIDIA Open Model Agreement; sample motions under a separate "Sample Data Evaluation License"; "not currently accepting contributions". https://github.com/NVlabs/motionbricks
- Runtime: TensorRT (needs NVIDIA GPU), bundled ONNX models, Warp/Newton; tested on RTX 4090, Windows and Linux; first launch builds a TensorRT plan (minutes). No CPU mention. Generates at 30 Hz, 0.6-1.9 s of motion per generation. https://github.com/NVlabs/motionbricks
- Size: tokenizer ~23.5M, pose ~150M, root ~50M params. 2 ms latency / 15,000 FPS "on a desktop with an RTX 5090"; ~5 ms on Jetson Orin. https://arxiv.org/html/2604.24833
- Training data: 350k clips, ~700 h, 9,300 skills, 163 performers (2nd, https://www.gigazine.net/gsc_news/en/20260615-nvidia-motionbricks/). Pretrained checkpoints trained on Bones RigPlay 1 (proprietary); repo does not include dataset or training pipeline (https://huggingface.co/nvidia/motionbricks). 2nd source said a fuller release with training pipeline was targeted ~July 2026; I did not confirm it happened (unconfirmed).
- Smart primitives: proxy keyframes anchored to the object's transform, backbone generates "approach, contact, and follow-through"; listed demos: Sitting, Pick-up Sword, Falling, Jump over Bench, authored in UE5. https://nvlabs.github.io/motionbricks/ ; mechanism text from https://arxiv.org/html/2604.24833
- Paper-stated limits: object interactions not explicitly modeled; rare motions thinly covered (vaulting example with one clip); kinematic planning may produce self-collision; runtime retargeting "fast but low quality"; no finger-level handling; paper does not discuss chair heights (only that sitting/vaulting adapt to varied angles and velocities). https://arxiv.org/html/2604.24833 (I read the first ~100k of 140k chars; the tail was not read.)
- Quality numbers (350k set): foot skate 0.003 m/frame vs 0.0008 ground truth (about 4x worse than mocap), penetration 0.008 m, contact accuracy 92.6%; reach success (within 5 cm / 15 deg of target root) 99.6%, but 61.1% on LaFAN1-G1. https://arxiv.org/html/2604.24833 Note: reach success measures the root, not hand-to-object contact.
- Demo claim: uncut UE5 demo has "no foot-locking, blending, collision detection, or hand-authored transitions" (NVIDIA claim, unverified by me). https://nvlabs.github.io/motionbricks/
- Engines: only UE5 shown; no Unity/Godot integration found; a commentary piece said no shipped game uses it (2nd, via search result https://www.i-scoop.eu/nvidia-motionbricks/ not fetched). The repo supports using target poses from Kimodo/ARDY. https://github.com/NVlabs/motionbricks
- Licence for model card: Open Model Agreement "permits commercial use and redistribution of modified models, subject to its terms"; the agreement "does not replace the software, sample-data, or third-party asset terms". https://huggingface.co/nvidia/motionbricks

## 2. NVIDIA Kimodo and ARDY

- Kimodo: kinematic diffusion, text + constraints (full-body keyframes, 2D root paths, end-effector hand/foot positions and rotations). Project page lists "environment interaction" as a constraint category but no details; no real-time claim, describes ARDY as the real-time follow-up. https://research.nvidia.com/labs/sil/projects/kimodo
- SOMA-SEED-v1.1 card: 282M params, max 10 s at 30 fps; trained on Bones-SEED (288 h, SOMA 30-joint); Linux/Windows PyTorch; tested RTX 3090/4090/5090 etc; "ready for commercial use" under NVIDIA Open Model License; limits listed above; no latency. https://huggingface.co/nvidia/Kimodo-SOMA-SEED-v1.1
- Repo: code Apache-2.0; SOMA/G1 weights Open Model License; SMPL-X weights NVIDIA R&D licence (research); ~17 GB VRAM mostly from the text encoder, <3 GB with `TEXT_ENCODER_DEVICE=cpu`; outputs NPZ with foot contacts, and BVH via 2nd sources; no ONNX mention. https://github.com/nv-tlabs/kimodo
- Speed: 2-5 s per clip on RTX 3090 (2nd, https://efficienist.com/nvidias-kimodo-generates-studio-quality-3d-motion-from-text-and-its-free/, via search summary).
- ARDY (real-time AR diffusion): 192M params (157M denoiser + 36M tokenizer), Core 27-joint skeleton at 20 fps, trained ~630 h Bones RigPlay 1, Linux only, A100/4090, TensorRT acceleration, same limits ("unaware of scene objects", foot skating). https://huggingface.co/nvidia/ARDY-Core-RP-20FPS-Horizon8 . 33 ms average latency for the 4-step model (2nd, search summary of https://research.nvidia.com/labs/sil/projects/ardy/). 33 ms is a full 8.3 ms frame x4, so not per-frame at 120 fps.
- NVIDIA Open Model License (fetched): "NVIDIA claims no ownership rights in outputs" (s2.4); redistributing the model requires giving recipients the Agreement and a Notice file "Licensed by NVIDIA Corporation under the NVIDIA Open Model License"; termination if you bypass a guardrail without a substantially similar one, or sue NVIDIA alleging the Model infringes; NVIDIA may update terms and you must comply or stop. The text does not address copyleft interaction (GPL). https://www.nvidia.com/en-us/agreements/enterprise-software/nvidia-open-model-license/ . Implication: shipping *outputs* (baked clips) in a GPL game looks fine; shipping *weights* with the game is possible but the weights remain under a separate non-GPL licence (permissive on its face, but the GPL compatibility is unconfirmed; ask a lawyer or avoid bundling by letting users download).
- Bones-SEED dataset licence (relevant if we train or finetune on it, and because Kimodo-SEED outputs derive from it): rights only for "Academic Users" and "Qualifying Startups" (<$1M gross revenue), "you are NOT granted any rights" otherwise; no redistributing the data; "Results" (trained models, rendered animations) are owned by the licensee. https://huggingface.co/datasets/bones-studio/seed/blob/main/LICENSE.md . Whether that binds Kimodo-SEED weights users is not stated there; the Kimodo card itself says ready for commercial use (above). No sitting category in SEED; 10,817 "Object Interaction" and 11,620 "Object Manipulation" motions out of 142,220. https://huggingface.co/datasets/bones-studio/seed

## 3. Scene/object interaction research

| Work | Real time / hardware | Code, weights, licence | Furniture variety, pick/place | Source |
|---|---|---|---|---|
| Neural State Machine (2019) | single model in Unity, runs interactively (claimed by authors) | AI4Animation repo: "only for research or education purposes, and not freely available for commercial use or redistribution"; mocap CC BY-NC 4.0 | Sits, doors, carrying; swaps 3D geometry in training to generalise across furniture | https://github.com/sebastianstarke/AI4Animation ; summary of NSM via https://www.ipab.inf.ed.ac.uk/cgvu/nsm.pdf (search summary only) |
| SAMP (2021) | 30 fps, goal-conditioned | code+data free for research after registering; commercial via ps-licensing@tue.mpg.de | varied target objects | https://samp.is.tue.mpg.de/ ; https://ar5iv.labs.arxiv.org/html/2108.08284 |
| COUCH (2022) | n/a | dataset "non-commercial and scientific research" | human-chair | https://virtualhumans.mpi-inf.mpg.de/couch/license.html |
| TRUMANS | n/a | access via terms-of-use form; licence text not seen | scenes | https://huggingface.co/spaces/jnnan/trumans/discussions/2 |
| TokenHSI (CVPR25 oral) | physics sim in Isaac Gym, no real-time figures | MIT code; needs SMPL (non-commercial) and AMASS/SAMP/OMOMO data | sit, climb, carry, sit+carry; box reshaped as chair/table | https://github.com/liangpan99/TokenHSI |
| CLoSD (ICLR25) | DiP planner described as real-time; single GPU ~4 GB | MIT; follows SMPL/AMASS/HumanML3D terms; Isaac Gym | no sitting/object support mentioned in README | https://github.com/GuyTevet/CLoSD |
| InterMimic (CVPR25) | physics HOI control | MIT (via mirror, 2nd) | human-object | https://sirui-xu.github.io/InterMimic ; search summary |
| MaskedMimic (SIGGRAPH Asia 24) | physics sim; ProtoMotions | licence not seen | sit on chair via object conditioning | https://research.nvidia.com/labs/par/projects/maskedmimic/ |
| TeSMo (ECCV24) | diffusion, offline | not checked | sit etc with text control | https://arxiv.org/pdf/2404.10685 (search snippet only) |
| GIRAF (2026 workshop), FunHSI (2026) | not stated | not checked | articulated objects / RGB-D scene, offline | https://arxiv.org/abs/2607.07880 ; https://arxiv.org/html/2601.20835 |

Pattern: most strong results are physics-based policies (Isaac Gym, NVIDIA GPU, SMPL body) or offline diffusion; the datasets and the SMPL body model are non-commercial. For a shipped GPL game that must run on non-NVIDIA GPUs, none of these is drop-in. OMOMO, InterDiff, CHOIS, UniHSI: not read (not found in usable form this run).

The SMPL model licence: "Any other use, in particular any use for commercial purposes, is prohibited"; also bars training models for commercial use. https://smpl.is.tue.mpg.de/modellicense.html . AMASS: bars "incorporation in a commercial product" and commercial training. https://amass.is.tue.mpg.de/license.html

## 4. Production use

- Ubisoft: Learned Motion Matching is a 2020 research system (2nd summary); the shipped tool in Far Cry 6 was Choreograph (motion matching), "has not been shipped widely yet". https://80.lv/articles/ubisoft-explained-ai-driven-motion-matching-technique-used-in-far-cry-6 . No shipped game using LMM confirmed.
- Epic: UE5 ships Motion Matching in the Pose Search plugin (a search, not a learned model). https://dev.epicgames.com/documentation/en-US/unreal-engine/motion-matching-in-unreal-engine (search snippet). No learned variant found.
- Embark / ARC Raiders: ML (RL) is "strictly for locomotion" of legged enemies, trained offline with adversarial motion priors, 5-10 people for years; not for NPC object interaction, no online learning. https://80.lv/articles/inside-the-magic-of-machine-learning-that-powers-enemy-ai-in-arc-raiders ; GDC 2026 talk "Learning to Move" (schedule page returned 403; existence via search listing https://schedule.gdconf.com/session/learning-to-move-physics-based-enemy-locomotion-in-arc-raiders/917319).
- Tencent (GDC 2026): in-between frame generation for The Hidden Ones, runs on player devices; trade press unconvinced of the gameplay benefit. https://www.gamedeveloper.com/art/tencent-s-genai-animation-tools-don-t-seem-to-make-games-more-fun
- Practitioner sentiment: GDC 2026 survey figures 36% use gen-AI, 52% say negative impact (2nd, Viggle summary, search snippet only). I found no first-hand animation-programmer talk endorsing text-to-motion for NPC interactions. Rockstar/Take-Two/Sony/EA SEED: not found.

## 5. Offline tools and licences

- Cascadeur: Free tier is non-commercial; agreement treats commercial use as starting "from the time such creation, development or preparation begins"; Indie tier <$100k/yr. Free tier is a poor fit for a project that ships, though a GPL open-source game with no revenue is ambiguous (unconfirmed). Search result page https://cascadeur.com/plans and https://cascadeur.com/agreement (snippets; EULA version conflict 2025.1 vs 2026 unresolved).
- GVHMR: custom licence: "educational, research and non-profit purposes only", "any modification ... must be open-source and prohibited for commercial use"; commercial via email. https://raw.githubusercontent.com/zju3dv/GVHMR/main/LICENSE . WHAM: "research purposes" (2nd). TRAM: licence unverified. All depend on SMPL (non-commercial). Quality of video mocap for sitting/object interaction: no source found.
- Move.ai: free/entry tier conflicting statements (docs say Move One non-commercial; aggregator says commercial licence), 2nd. https://docs.move.ai/knowledge/move-ai-pricing-plans-credits (snippet).
- Meshcapade: commercial/R&D/eval licences, 30-day free trial. https://meshcapade.com/assets/avatar-tech (snippet).
- Uthana, Motorica, DeepMotion: no official terms found.
- Redistribution of outputs in an open-source game: only NVIDIA's licence explicitly says it claims no ownership of outputs (above). Others unresolved.

## 6. Rust runtime inference

- `ort` latest on docs.rs is 2.0.0-rc.13 (ONNX Runtime 1.28); still release candidate. https://docs.rs/crate/ort/latest (search snippet).
- Execution providers (docs): CUDA (prebuilt for CUDA 13.2+, cuDNN 9.23+, dynamic), TensorRT, DirectML (Windows, helper dylibs), CoreML, WebGPU (experimental, "may produce incorrect results or crashes"; Windows DX12/11, Linux Vulkan/GLES, macOS). https://raw.githubusercontent.com/pykeio/ort/main/docs/content/perf/execution-providers.mdx
- DirectML is in sustained engineering: no new features, moved to Windows ML; no multi-threaded Run on one session. https://onnxruntime.ai/docs/execution-providers/DirectML-ExecutionProvider.html (search summary)
- Pure Rust: wonnx and OxiONNX (wgpu; alpha), VKML; no published transformer/frame-budget benchmark. Burn/candle/tract: not searched specifically. https://docs.rs/crate/wonnx ; https://docs.rs/crate/oxionnx/0.1.4
- Budget reality: MotionBricks 2 ms on RTX 5090 (TensorRT). The 4060 laptop number is not published (unconfirmed); scale from 5090 is not reliable. TensorRT needs NVIDIA only, conflicting with the non-NVIDIA target; ONNX models via DirectML/WebGPU/CPU untested by anyone I found for these models. Because a 150M+50M transformer is ~220M params, a CPU run is unlikely within a frame budget (inference, not measured).

## Not found
- Any third-party measurement of MotionBricks or Kimodo on non-NVIDIA GPU, CPU, or RTX 4060.
- Any shipped game using MotionBricks, Kimodo, or generative in-betweening for NPC interactions.
- Any independent report of Kimodo/MotionBricks sitting accuracy, hand-to-object error, or varied chair dimensions (the 6-60 cm errors in our own audit are the only data).
- Hand-on game-developer reviews of Kimodo; practitioner talks on text-to-motion quality.
- Licence text of SAMP, TRUMANS, MaskedMimic/ProtoMotions, WHAM, TRAM; official Uthana/Motorica/DeepMotion terms.
- OMOMO, InterDiff, CHOIS, UniHSI, Local Motion Phases specifics; burn/candle/tract motion-model reports.
- Whether the full MotionBricks training pipeline was released after July 2026.
- Quality of video mocap (GVHMR etc.) for sitting/object interaction.
