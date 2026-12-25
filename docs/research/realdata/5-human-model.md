# The real human model `gnm_body.npz`: vertex groups and eyes (for `dress` and `human-looks`)

Read 25 December 2026 from `target/human/gnm_body.npz` (version 4.0, variant "body", 78,725,750 bytes) with Python and numpy on the laptop. Nothing was cooked, built or looked at. Everything is measured on the template body (no shape, no expression). Metres, `y` up, the face looks to `+z`, the person's left is `+x`.

## 1. Vertex groups (`dress.md`)

**There is no group for the torso, the upper arms or the legs.** `wardrobe.ron` asks for `torso`, `left_arm`, `right_arm`, `left_leg`, `right_leg` and `head`: only `head` exists, and it reaches down over the neck (to 1.36 m).

- The names are in `vertex_group_names` (53), the weights in `vertex_groups` (53 x 37,105).
- The three `expression_basis_*` groups have soft edges. In all the others every weight is 0 or 1.
- `head` + `body_identity_pca` overlap by 8,391 vertices: the second is not "the body without the head". `left` and `right` share the 419 vertices of the middle.
- `skin` includes the inside of the mouth and the eye sockets. `skin_exterior` (30,744) is without the inside of the mouth, but keeps 160 of the 608 `eye_sockets` vertices.
- **What the missing parts can be made from:** the skinning weights (`skinning_weights`, 64 joints). Vertices of `skin_exterior` by their strongest joint; the fingers have joints of their own and are left out here:

| Part | Joints (vertices) |
|---|---|
| Torso | `hips` 622, `spine_1` 552, `spine_2` 404, `spine_3` 1,117, `left_shoulder` 578, `right_shoulder` 578 |
| Arm, each side | `*_arm` 1,054 (upper arm), `*_elbow` 1,123 (forearm), `*_hand` 600 |
| Leg, each side | `*_leg` 816 (thigh), `*_knee` 1,152 (lower leg), `*_foot` 704, `*_toe_base` 439 |
| Neck and head | `neck` 2,399, `head` 8,636 |

  Which joint belongs to which part is this file's suggestion, from the names.

| Group | Vertices | Height `y` (m) | Across `x` (m) |
|---|---|---|---|
| `hockey_mask` | 4,592 | 1.48 to 1.66 | -0.07 to 0.07 |
| `scleras` | 480 | 1.59 to 1.62 | -0.05 to 0.05 |
| `right_eye` | 771 | 1.59 to 1.62 | -0.05 to -0.02 |
| `left_eye` | 771 | 1.59 to 1.62 | 0.02 to 0.05 |
| `upper_teeth_and_gums` | 1,440 | 1.53 to 1.55 | -0.03 to 0.03 |
| `tongue` | 933 | 1.52 to 1.54 | -0.02 to 0.02 |
| `lower_teeth_and_gums` | 1,440 | 1.51 to 1.53 | -0.04 to 0.04 |
| `mouth_sock` | 406 | 1.52 to 1.56 | -0.04 to 0.04 |
| `skin` | 31,750 | 0.00 to 1.71 | -0.66 to 0.66 |
| `irises` | 290 | 1.60 to 1.61 | -0.04 to 0.04 |
| `teeth` | 1,868 | 1.52 to 1.54 | -0.04 to 0.03 |
| `gums` | 1,404 | 1.51 to 1.55 | -0.04 to 0.04 |
| `forehead_region` | 371 | 1.60 to 1.66 | -0.07 to 0.07 |
| `left_brow_region` | 152 | 1.60 to 1.63 | 0.01 to 0.06 |
| `middle_brow_region` | 110 | 1.61 to 1.63 | -0.01 to 0.01 |
| `right_brow_region` | 152 | 1.60 to 1.63 | -0.06 to -0.01 |
| `left_temple_region` | 62 | 1.55 to 1.61 | 0.06 to 0.07 |
| `right_temple_region` | 62 | 1.55 to 1.61 | -0.07 to -0.06 |
| `left_orbital_region` | 668 | 1.58 to 1.62 | 0.01 to 0.05 |
| `right_orbital_region` | 668 | 1.58 to 1.62 | -0.05 to -0.01 |
| `left_zygomatic_region` | 105 | 1.55 to 1.60 | 0.04 to 0.07 |
| `right_zygomatic_region` | 105 | 1.55 to 1.60 | -0.07 to -0.04 |
| `nose_region` | 889 | 1.55 to 1.61 | -0.02 to 0.02 |
| `left_parotid_region` | 125 | 1.50 to 1.57 | 0.05 to 0.07 |
| `right_parotid_region` | 125 | 1.50 to 1.57 | -0.07 to -0.05 |
| `left_infraorbital_region` | 142 | 1.55 to 1.59 | 0.01 to 0.05 |
| `right_infraorbital_region` | 142 | 1.55 to 1.59 | -0.04 to -0.01 |
| `left_cheek_region` | 182 | 1.49 to 1.57 | 0.03 to 0.06 |
| `right_cheek_region` | 182 | 1.49 to 1.57 | -0.06 to -0.02 |
| `upper_lip_region` | 338 | 1.53 to 1.56 | -0.03 to 0.03 |
| `lower_lip_region` | 372 | 1.50 to 1.53 | -0.03 to 0.03 |
| `chin_region` | 136 | 1.48 to 1.51 | -0.03 to 0.03 |
| `left` | 18,762 | 0.00 to 1.71 | -0.00 to 0.66 |
| `right` | 18,762 | 0.00 to 1.71 | -0.66 to 0.00 |
| `eye_exteriors` | 772 | 1.59 to 1.62 | -0.05 to 0.05 |
| `eye_interiors` | 770 | 1.59 to 1.62 | -0.05 to 0.05 |
| `skin_exterior` | 30,744 | 0.00 to 1.71 | -0.66 to 0.66 |
| `head` | 17,821 | 1.36 to 1.71 | -0.11 to 0.11 |
| `body_identity_pca` | 26,797 | 0.00 to 1.68 | -0.66 to 0.66 |
| `feet_bases` | 18 | 0.00 to 0.01 | -0.20 to 0.20 |
| `right_forearm` | 684 | 1.01 to 1.14 | -0.54 to -0.41 |
| `right_hand` | 2,684 | 0.89 to 1.03 | -0.66 to -0.51 |
| `left_hand` | 2,684 | 0.89 to 1.04 | 0.51 to 0.66 |
| `left_forearm` | 684 | 1.01 to 1.14 | 0.41 to 0.54 |
| `expression_basis_left_eye` | 1,919 | 1.55 to 1.70 | -0.02 to 0.08 |
| `expression_basis_right_eye` | 1,919 | 1.55 to 1.70 | -0.08 to 0.02 |
| `expression_basis_mouth_nose_ears` | 8,495 | 1.39 to 1.67 | -0.09 to 0.09 |
| `pupils` | 98 | 1.60 to 1.61 | -0.03 to 0.03 |
| `eyes` | 1,542 | 1.59 to 1.62 | -0.05 to 0.05 |
| `ears` | 1,054 | 1.54 to 1.60 | -0.09 to 0.09 |
| `eye_sockets` | 608 | 1.60 to 1.61 | -0.04 to 0.04 |
| `lower_lip` | 145 | 1.52 to 1.53 | -0.02 to 0.02 |
| `upper_lip` | 145 | 1.53 to 1.54 | -0.02 to 0.02 |

## 2. Eyes (`human-looks.md`)

**Each eye is two surfaces, one inside the other, and each has its own texture coordinates:** an outer one with the cornea (`eye_exteriors`, 386 vertices per eye) and an inner one with white, iris and pupil (`eye_interiors`, 385 per eye). The same `uv` is a different place on the two.

**The answer, outer surface:**

| | Left eye | Right eye |
|---|---|---|
| Front-most vertex | 36587 | 36973 |
| Its `u`, `v` | 0.4995, 0.4989 | 0.5008, 0.4989 |
| One whole step of `u` there (0 to 1) | 43.4 mm | 43.5 mm |
| One whole step of `v` there | 43.4 mm | 43.5 mm |
| Distance from the axis of the iris | 0.02 mm | 0.02 mm |

- The middle of the iris is `(0.5, 0.5)` in the inner surface's coordinates, exactly, on both eyes; on the outer one the front-most vertex stands over it.
- `u` grows to the person's left (`+x`) and `v` grows upwards (`+y`) on both eyes: the two are not mirrored.
- The step stays nearly even over the iris: outer surface, distance from the middle in `uv` and in mm: 0.05 = 2.3, 0.07 = 3.1, 0.09 = 4.0, 0.11 = 4.8, 0.13 = 5.5 (`uv` rounded to 0.01).

**Sizes, beside what `looks.ron` has now:**

| | The model | `looks.ron` |
|---|---|---|
| Middle of the iris | 0.5, 0.5 | 0.5, 0.5 |
| Radius of the iris | 5.23 mm (about 0.12 in the outer surface's `uv`) | 5.9 mm |
| Front of the eye to the rim of the iris, along the axis | 2.95 mm | 2.2 mm (`depth_mm`) |
| Front of the eye to the rim of the pupil, along the axis | 3.34 mm | |
| Radius of the pupil | 2.6 mm = 0.50 of the iris | 0.36 brown, 0.34 blue |

**The inner surface is not even:** the rim of the pupil lies at 0.0499 from the middle and the rim of the iris at 0.1849. One step of `uv` is 53 mm inside the pupil and about 19 mm between the two rims. A look that uses one scale for the iris fits the outer surface, not the inner one.

- The front-most vertex of the *inner* surface is not its middle but a point on the upper rim of the iris (left 31942 at 0.5, 0.685; right 32265 at 0.592, 0.660): the iris is a shallow bowl. Do not find the middle that way.
- Skin, outer eye and inner eye each fill nearly the whole square from 0 to 1, so their coordinates overlap: each needs its own part or picture.
- Groups to pick them by: `left_eye`, `right_eye`, `eye_exteriors`, `eye_interiors`, `scleras`, `irises`, `pupils`.

Not checked: how the converter of `human-core` carries the groups or the two surfaces over; how any of it looks.
