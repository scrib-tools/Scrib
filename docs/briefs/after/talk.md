# Talk layouts (lane `menu`, branch `claude/after-talk`)

Spec: `superfargoth/docs/specs/talk-layout.md`. CI never ran. Green on the merge with `claude/after`: the talk tests, all screens at the smallest and largest size
(`mw_boot_bevy` `sizes_tests`, so point 2 below is half done), clippy of ten crates. In `claude/after` since 25th, about 13:45.

**To try:** `scene level-talk-lab`, talk to the trader. Options, Interface: "Conversation layout". Look for: the person at the left with a free face, everything
else in one frame at the right, "Disposition 40/100" with its bar beside the name, topics that scroll. Nobody has seen it; every number is a guess.

**Works:** a layout is a `ui.talk_layout` record (`superfargoth/base/framework/records/talk_layouts.ron`); `column` is the default; a pick changes an open talk;
the camera leaves the person where the layout says, in both views (`CameraTalk::at`); the bar is on by default.

**The light on the person** (25th, afternoon): scene `level-talk-night` (midnight), switch "Light on who you talk to, in the dark" on the panel; off in the game (`light.face.enabled`).
Look for: a soft warm light on the face, the ground behind as dark as before. Researched: not yet, every host found is blocked from the cloud (spec, "The light on the person"). Cost not measured.

**Next, in this order:**
1. The records `face_to_face` and `band`, only once the owner likes the first. `talk-lab.kit.ron` gets a Choice for `ui.dialogue.layout` then.
2. The sample: it does not hand its records to `TalkLayouts`, so it shows the built-in column, and its own camera leaves the person in the middle, at the column's
   edge. Then a scene there with a made-up person and all layouts on its panel.
3. `.sf-dialogue-box.framed` gets the data's frame art in the golden theme (lane `screens`, `claude/after-golden`).
4. Spec: a comparison with shipped games; their sites are blocked from the cloud.
