# River mouths and foam at solid things: sources (2026-12-17)

For RF-6c (the sea join) and foam at solids, `../specs/water-river-flow.md`. Read by a researcher in one run; "not found" means searched, no source.

## Waves against the current
- A wave is stopped where the current equals its own group speed: `U + c_g = 0`, `c_g = 0.5 (1 + 2kh / sinh 2kh) w/k`, with `(w - kU)^2 = g k tanh(kh)` ([arXiv 1804.00450](https://arxiv.org/pdf/1804.00450), eq. 19-20). Any depth, solved numerically.
- Deep water: "the theoretical blockage limit of U/Co = 1/4 is confirmed", in a flume, with breaking waves ([TU Delft](https://repository.tudelft.nl/file/File_904d75fd-5909-494d-b3a5-f9a5bdb81edf?preview=1)). So the design's 4 `U` rule holds: waves whose still-water speed `c0 = g/w` is under 4 `U` do not get in (those with `w < g/(4U)` do).
- Before the limit waves get shorter and steeper, and break. No simple formula found for how much: so `B_c` is a ramp before the limit, not a step.

## Waves over a shallow bed
- Crest damps by `saturate(2 depth / wavelength)`, mixed in by `_AttenuationInShallows` (`AnimWavesGerstner.shader:81`, 03cad68). No 0.78 there.
- Breaking at height / depth about 0.78 (solitary wave theory), 0.88 (Miche) ([Bosboom & Stive 5.2.5](https://geo.libretexts.org/Bookshelves/Oceanography/Coastal_Dynamics_(Bosboom_and_Stive)/05%3A_Coastal_hydrodynamics/5.02%3A_Wave_transformation/5.2.5%3A_Wave_breaking)); others 0.73 or by slope ([arXiv 2104.00208](https://arxiv.org/pdf/2104.00208)).

## How others join a river to the sea
- Unreal: the transition materials "enable the seamless blending of rivers into other Water Body types"; no distance, no parameters ([docs](https://dev.epicgames.com/documentation/unreal-engine/water-body-actors-in-unreal-engine)); users report hard seams ([forum](https://forums.unrealengine.com/t/hard-sharp-visual-transition-between-river-and-lake-components/2731263)).
- No shipped game's river mouth found described. Our reach lengths stay guesses for the owner's eye.

## Foam at things in the water
- **Crest:** a foam texture carried by the flow (`UpdateFoam.compute:49-50`), fed where the depth under the displaced surface is small, `strength x dt x saturate(1 - depth / max depth)` (`:108-113`), fading at `_FoamFadeRate`. Not driven by speed.
- **Sea of Thieves** ([SIGGRAPH 2018](https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf)): depth buffer against the surface in a window round the camera, spread by a feedback blur, textured; calm water has it round objects only.
- **Horizon Forbidden West** ([Malan 2022](https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Water-Malan.pdf)): foam per vertex; foam of flow round rocks is on its list to improve (slide 35).
- Both that show it (Crest, Sea of Thieves) keep a line in slow and still water too. The trail is the same texture carried on by the flow.
- Texel size for a 0.3 m post: no source.

**For ours:** birth of foam along solid things in the carried foam field, with a floor that does not depend on speed (the docks' 0.17 to 0.6 m/s give none today), more with speed and waves, and the flow makes the trail.
