# Talk layouts (lane `menu`, branch `claude/after-talk`)

Spec: `superfargoth/docs/specs/talk-layout.md`. CI never ran. Green on the merge with `claude/after`: the talk tests, all screens at the smallest and largest size
(`mw_boot_bevy` `sizes_tests`, so point 2 below is half done), clippy of ten crates. In `claude/after` since 25th, about 13:45.

**To try:** `scene level-talk-lab`, talk to the trader. Options, Interface: "Conversation layout". Look for: the person at the left with a free face, everything
else in one frame at the right, "Disposition 40/100" with its bar beside the name, topics that scroll. Nobody has seen it; every number is a guess.

**Works:** a layout is a `ui.talk_layout` record (`superfargoth/base/framework/records/talk_layouts.ron`); `column` is the default; a pick changes an open talk;
the camera leaves the person where the layout says, in both views (`CameraTalk::at`); the bar is on by default.

**Next, in this order:**
1. A soft light on the person in dark places while one talks (order point 2, "lit"). Not begun. Needs a switch.
2. Tests of the column at 1280x720 and 3840x2160, with large text (the present test runs at the test window's size).
3. The records `face_to_face` and `band`, only once the owner likes the first. `talk-lab.kit.ron` gets a Choice for `ui.dialogue.layout` then.
4. The sample: it does not hand its records to `TalkLayouts`, so it shows the built-in column, and its own camera leaves the person in the middle, at the column's
   edge. Then a scene there with a made-up person and all layouts on its panel.
5. `.sf-dialogue-box.framed` gets the data's frame art in the golden theme (lane `screens`, `claude/after-golden`).
6. Spec: a comparison with shipped games; their sites are blocked from the cloud.
