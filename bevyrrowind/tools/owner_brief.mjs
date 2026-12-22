#!/usr/bin/env node
// The brief for an owner check, generated from the files the scene really runs (owner 2026-12-03: a hand-written
// brief sent the owner to "I", the inventory, for a kit toggle on Alt+6). CONTRIBUTING.md "Tests and visual checks".
//
//   node bevyrrowind/tools/owner_brief.mjs level-sparring            # the scene's checks still awaiting the owner
//   node bevyrrowind/tools/owner_brief.mjs level-sparring CB-22 CB-23 # these checks only
//   node bevyrrowind/tools/owner_brief.mjs level-sparring --all       # every check the scene or its kit names
//   node bevyrrowind/tools/owner_brief.mjs --lint                     # every scene: only keys that point at game keys
//
// Reads: `base/scenes.ron` (the scene: level, hour, camera, flags, description, look_for, checks), `base/levels/<level>.kit.ron`
// (the kit's keys and its check questions), `docs/visual-checks.md` (status per check) and `docs/visual-checks/*.md`
// (the entry, when the kit has no questions for it), and the game's default bindings (`mw_controls_bevy`) to name what
// every key quoted in a check or in the scene's description does in the game. Prints plain text for the session to
// paste to the owner BEFORE the launch. Exit 1 when a quoted key is a game key that is no test action (inventory,
// saves...): fix the text or the binding first.
import { readFileSync, readdirSync, existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const GAME = join(dirname(fileURLToPath(import.meta.url)), "..");
const read = (p) => readFileSync(join(GAME, p), "utf8").replace(/\r/g, "");
// The kit panel's key as the game sets it (`scenekit.open_key` in base/records/tunables.ron), e.g. "insert" -> "Insert".
const PANEL_KEY = (() => {
    const m = read("base/records/tunables.ron").match(/id: "scenekit\.open_key", value: \(\s*value: "([^"]+)"/);
    return (m ? m[1] : "ctrl+backspace").split("+").map((w) => w[0].toUpperCase() + w.slice(1)).join("+");
})();
const STR = /"((?:[^"\\]|\\.)*)"/g;
const unq = (s) => s.replace(/\\(.)/g, "$1");
const isId = (a) => /^[A-Z]+-\d/.test(a);

const args = process.argv.slice(2);
const lint = args.includes("--lint");
const all = args.includes("--all");
const sceneArg = args.find((a) => !a.startsWith("--") && !isId(a));
const wantedArg = args.filter(isId);
if (!sceneArg && !lint) {
    console.error("usage: owner_brief.mjs <scene> [CHECK-ID ...] [--all] | --lint");
    process.exit(2);
}

// ---- shared: scenes, check status and entries, game bindings ----
const scenes = read("base/scenes.ron").split("\n");
const index = read("docs/visual-checks.md").split("\n");
const status = (id) => {
    const l = index.find((x) => x.startsWith(`${id} | `));
    return l ? l.split(" | ")[1].trim() : "no index line";
};
const entries = new Map();
const vcDir = join(GAME, "docs/visual-checks");
for (const f of readdirSync(vcDir).filter((f) => f.endsWith(".md"))) {
    const lines = readFileSync(join(vcDir, f), "utf8").replace(/\r/g, "").split("\n");
    lines.forEach((l, i) => {
        const m = l.match(/^(#{2,3}) ([A-Z]+-[0-9][0-9a-z.-]*):/);
        if (!m) return;
        let j = i + 1;
        while (j < lines.length && !/^#{1,3} /.test(lines[j])) j++;
        entries.set(m[2], { file: `docs/visual-checks/${f}`, title: l.replace(/^#+ /, ""), body: lines.slice(i + 1, j).join("\n").trim() });
    });
}
const keyName = (code) => code.replace(/^Key(?=[A-Z]$)/, "").replace(/^Digit/, "");
const controls = read("crates/mw_controls_bevy/src/lib.rs");
const game = new Map(); // "I" -> "Inventory"
for (const m of controls.matchAll(/Control::(\w+) => \w+\(&?\[?"key:(\w+)"/g)) game.set(keyName(m[2]), m[1]);
for (const m of controls.matchAll(/pub const (\w+): KeyCode = KeyCode::(\w+);/g)) game.set(keyName(m[2]), m[1]);
// Controls a check may legitimately send the owner to (playing the scene); any other game key named in a check is
// almost certainly a wrong key in the text, or a scene key shadowing a game key.
const PLAY = new Set(["Attack", "HeavyAttack", "Guard", "ReadyWeapon", "Cast", "LockOn", "Jump", "Sprint", "Sneak", "Use", "UseSecondary",
    "ToggleView", "MoveForward", "MoveBack", "MoveLeft", "MoveRight", "FREE_CAMERA_UP", "FREE_CAMERA_DOWN"]);

function brief(scene, wanted, every) {
    const out = [];
    const say = (s = "") => out.push(s);

    // ---- the scene entry in scenes.ron ----
    const at = scenes.findIndex((l) => l.trim() === `name: "${scene}",`);
    if (at < 0) return { out: [`owner_brief: no scene "${scene}" in scenes.ron`], bad: 1 };
    const entry = {};
    for (let i = at; i < scenes.length && !/^\s*\),?\s*$/.test(scenes[i]); i++) {
        const m = scenes[i].match(/^\s*(\w+): (.*?),?\s*$/);
        if (!m) continue;
        const [, k, v] = m;
        if (v.startsWith("[")) entry[k] = [...v.matchAll(STR)].map((x) => unq(x[1]));
        else if (v.startsWith('"')) entry[k] = unq(v.slice(1, v.lastIndexOf('"')));
        else entry[k] = v;
    }

    // ---- the kit ----
    const kitPath = (entry.kit || entry.level) && `base/levels/${entry.kit || entry.level}.kit.ron`;
    const kit = kitPath && existsSync(join(GAME, kitPath)) ? read(kitPath) : null;
    const kitKeys = []; // [key, label]
    const kitChecks = new Map(); // id -> {look_for, questions}
    if (kit) {
        kitKeys.push([PANEL_KEY, "open the kit panel"]);
        for (const m of kit.matchAll(/\b(?:Button|Toggle|Choice|Slider|Readout|Ab)\(([^)]*)\)/g)) {
            const label = m[1].match(/label: "((?:[^"\\]|\\.)*)"/);
            const key = m[1].match(/key: "((?:[^"\\]|\\.)*)"/);
            if (key && label) kitKeys.push([unq(key[1]), unq(label[1])]);
        }
        for (const m of kit.matchAll(/\(\s*id: "([^"]+)", look_for: "((?:[^"\\]|\\.)*)", questions: \[([\s\S]*?)\]\s*,?\s*\)/g)) {
            kitChecks.set(m[1], { look_for: unq(m[2]), questions: [...m[3].matchAll(STR)].map((x) => unq(x[1])) });
        }
    }

    let ids = wanted.length ? wanted : [...new Set([...(entry.checks || []), ...kitChecks.keys()])];
    if (!wanted.length && !every) ids = ids.filter((id) => /awaiting owner/i.test(status(id)));

    // Keys quoted in the text: "(I)", "(F11 player)", "Alt+6", and the "I knockdown blow" lists of scene descriptions.
    const named = new Map(); // key -> Set(where)
    const scan = (text, where) => {
        const keys = [];
        for (const m of text.matchAll(/\((?:[^()]*?[ ,])?((?:Alt|Ctrl|Shift)\+\w+|F\d{1,2}|[A-Z])\)|\b((?:Alt|Ctrl)\+\w+)\b/g)) keys.push(m[1] || m[2]);
        for (const m of text.matchAll(/(?:^|[;,(:] ?)([A-Z]|F\d{1,2}) (?=[a-z])/g)) keys.push(m[1]);
        for (const k of keys) {
            if (!named.has(k)) named.set(k, new Set());
            named.get(k).add(where);
        }
    };

    say(`SCENE ${scene}${entry.camera ? `, camera ${entry.camera}` : ""}${entry.hour ? `, ${entry.hour} h` : ""}${entry.flags ? `, ${entry.flags.join(" ")}` : ""}`);
    if (entry.description) say(`On screen: ${entry.description}`);
    if (kit) {
        say(`Kit (${kitPath}): panel ${PANEL_KEY} (pad L3+R3), Esc closes; every change shows a toast.`);
        if (kitKeys.length) say(`Kit keys: ${kitKeys.map(([k, l]) => `${k} = ${l}`).join("; ")}`);
    }
    if (!ids.length) say("\nNo check of this scene is awaiting the owner (pass ids or --all).");
    for (const id of ids) {
        const kc = kitChecks.get(id);
        const e = entries.get(id);
        say("");
        say(`CHECK ${id} [${status(id)}]${e ? `: ${e.title.replace(/^[A-Z]+-[^:]+: /, "")}` : ""}`);
        let text;
        if (kc) {
            say(`What to do: ${kc.look_for}`);
            kc.questions.forEach((q, i) => say(`  ${i + 1}. ${q}`));
            text = `${kc.look_for} ${kc.questions.join(" ")}`;
        } else if (e) {
            say(e.body);
            text = e.body;
        } else {
            say(`(no kit questions and no entry for ${id}; scene look_for: ${entry.look_for || "none"})`);
            text = entry.look_for || "";
        }
        if (e) say(`Entry: ${e.file}`);
        scan(text, id);
    }
    scan(`${entry.description || ""} ${entry.look_for || ""}`, "scenes.ron description");

    let bad = 0;
    if (named.size) {
        say("");
        say("Keys named in these checks and the scene's description:");
        for (const [k, where] of named) {
            const g = game.get(k);
            const kk = kitKeys.find(([kitKey]) => kitKey === k);
            const what = [kk && `kit: ${kk[1]}`, g && `game: ${g}`].filter(Boolean).join("; ") || "not the kit's or a game default (a scene key? check its level code)";
            const wrong = g && !PLAY.has(g) && !kk;
            if (wrong) bad++;
            say(`  ${wrong ? "!! " : ""}${k} = ${what}${wrong ? `  <- named in ${[...where].join(", ")}: a game key that is no test action; fix the text or the binding` : ""}`);
        }
    }
    return { out, bad };
}

if (lint) {
    let bad = 0;
    for (const l of scenes) {
        const m = l.match(/^\s*name: "([^"]+)",/);
        if (!m) continue;
        const flagged = brief(m[1], [], true).out.filter((x) => x.startsWith("  !! "));
        if (!flagged.length) continue;
        bad++;
        console.log(`${m[1]}:`);
        flagged.forEach((x) => console.log(x));
    }
    console.log(`owner_brief --lint: ${bad} scene(s) send the owner to a game key`);
    process.exit(bad ? 1 : 0);
}
const r = brief(sceneArg, wantedArg, all);
console.log(r.out.join("\n"));
process.exit(r.bad ? 1 : 0);
