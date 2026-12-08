#!/usr/bin/env node
// content-census.mjs: content written in Rust that belongs in a text file (CONTRIBUTING "Content is a text file, never
// Rust"; which file: docs/wiki/engine/content-as-data.md), with a ratchet per crate and rule. The sister of
// tunables-census.mjs, which counts single numbers (consts, `Default` fields); this one counts what that one cannot see.
// Node >= 18, no dependencies. Run from anywhere:
//
//   node tools/content-census.mjs                    totals per rule, then per crate
//   node tools/content-census.mjs --list [text]      every hit (only those whose rule or path holds `text`)
//   node tools/content-census.mjs --check            fail (exit 1) if a crate has more hits of a rule than
//                                                    tools/content-baseline.json, naming the new ones
//   node tools/content-census.mjs --update-baseline  rewrite the baseline; refuses while any count rose
//   node tools/content-census.mjs --self-test        the rules against planted lines
//
// Scanned: `.rs` under superfargoth/crates, bevyrrowind/crates, bevyrrowind/apps. Not: tests (files, folders,
// `#[cfg(test)]` items), test levels and labs (`level/`, `*_lab.rs`), viewers, comments, tunable declarations (`def!`).
//
// Opt-out, for what is code vocabulary or a file format and not content: `// content: code (reason)` on the line or on
// the comment line above. A reason is required.

import { readFileSync, writeFileSync, readdirSync, existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const STR = /"(?:\\.|[^"\\])*"/g;
const bare = (l) => l.replace(STR, '""').replace(/\/\/.*$/, "");
const NUM = "-?\\d+\\.\\d+(?:_?f32)?";
const FEEL = "[a-z_]*(?:blend|fade|halflife|smoothing|speed|accel|delay|cooldown|timeout|hold|angle|_deg|_s|_m|_mps|radius|reach|weight|gain|clamp)[a-z_]*";
const VIS = "(?:pub(?:\\(\\w+\\))? )?";
const BLEND_RE = new RegExp(`\\b(?:Inertialize|Crossfade|inert)\\(\\s*${NUM}`);
const FIELD_RE = new RegExp(`\\b${FEEL}:\\s*(?:Some\\()?(?!0\\.0\\b|1\\.0\\b)${NUM}`);
const LIST_RE = new RegExp(`^\\s*${VIS}(?:const|static) [A-Z0-9_]+: (?:&(?:'static )?\\[|\\[)[^=]*&(?:'static )?str`);
// The crates where a list of names or a feel number is content (elsewhere: gauges, columns, file extensions).
const GAMEPLAY = /^(?:sf|mw)_(?:action|actors|ai|anim|anim_graph|character|combat|controller|crime|delirium|graphs|interaction|physics|player|ragdoll|walkers)(?:_bevy)?$/;

// rule -> [what it means, test(line, state, lines, index)]
const RULES = {
  embed: ["a content file compiled into the program (every edit recompiles)",
    (l, s, L, i) => /include_(?:str|bytes)!\(\s*(?:concat!\()?.*\.(?:ron|toml|json|ftl|css|luau)"/.test((/include_\w+!\(\s*$/.test(l) ? l + L[i + 1] : l).replace(/\/\/.*$/, ""))],
  names: ["a fixed list of names (clips, states, records, classes, kinds)",
    (l, s, L, i) => {
      if (!s.gameplay || !LIST_RE.test(l)) return false;
      let t = "";
      for (let j = i; j < Math.min(i + 60, L.length); j++) {
        t += L[j].replace(/^\s*\/\/.*$/, "") + "\n";
        if (/\];\s*(?:\/\/.*)?$/.test(L[j])) break;
      }
      // The embedded file tables are the rule above.
      return !/include_(?:str|bytes)!/.test(t) && (t.slice(t.indexOf("=")).match(STR) || []).length >= 2;
    }],
  nametest: ["code that knows a name our data files define (add a field to its record, or let the record name it)",
    (l, s) => (l.replace(/\/\/.*$/, "").match(STR) || []).some((x) => s.known(x.slice(1, -1)))],
  blend: ["a blend time at a transition", (l) => BLEND_RE.test(bare(l))],
  field: ["a feel-named field set to a literal outside `impl Default`", (l, s) => s.gameplay && !s.inDefault && FIELD_RE.test(bare(l))],
  ron: ["RON with numbers inside a Rust string",
    (l) => /(?:from_str|format!)\(\s*&?"?[A-Z]\w+\(.*\d/.test(l) || /^\s*"[A-Z]\w+\(.*(?:gain|weight|max|min|halflife|limit)/.test(l)],
};
const OPT_OUT = /\/\/\s*content:\s*code\b\s*(?:\(([^)]*)\))?/;

// ---- scan -----------------------------------------------------------------------------------------------------------

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const ROOTS = ["superfargoth/crates", "bevyrrowind/crates", "bevyrrowind/apps"];
const BASELINE = "tools/content-baseline.json";
const SKIP_DIR = new Set(["target", "vendor", "tests", "examples", "benches", "workspace-hack", "node_modules", "level", "mw_viewers_bevy"]);
const SKIP_FILE = /^(tests?\.rs|tests?_.*\.rs|test_.*\.rs|.*_tests?\.rs|.*_lab\.rs)$/;
const CFG_TEST = /^\s*#\[cfg\((?:test|all\(test\b.*)\)\]\s*$/;
const braces = (l) => { const s = bare(l).replace(/'(?:\\.|[^'\\])'/g, "''"); return (s.match(/\{/g) || []).length - (s.match(/\}/g) || []).length; };

/** Whether a string is a content name of `names` (dotted), or a family of them (`bed.lie` of `bed.lie.loop`, `seat.`). */
function knower(names) {
  const all = new Set();
  for (const n of names) {
    const parts = n.split(".");
    for (let i = 2; i <= parts.length; i++) all.add(parts.slice(0, i).join("."));
    if (parts.length > 1 && !["sf", "mw"].includes(parts[0])) all.add(`${parts[0]}.`);
  }
  return (x) => all.has(x);
}

/** The names the shipped data defines: clip slots and record ids (tunables are declared in code, so not theirs). */
function dataNames() {
  const names = [];
  const slots = join(root, "bevyrrowind/crates/mw_graphs/data/animation/sources.ron");
  const records = join(root, "bevyrrowind/base/records");
  for (const p of [slots, records]) if (!existsSync(p)) { console.error(`${p}: not there: the data moved, fix dataNames()`); process.exit(2); }
  for (const m of readFileSync(slots, "utf8").matchAll(/^\s*"([a-z][a-z0-9_]*(?:\.[a-z0-9_]+)+)":/gm)) names.push(m[1]);
  for (const f of readdirSync(records)) {
    if (!f.endsWith(".ron") || /tunables|presets/.test(f)) continue;
    for (const m of readFileSync(join(records, f), "utf8").matchAll(/\bid: "([a-z][a-z0-9_]*(?:\.[a-z0-9_]+)+)"/g)) names.push(m[1]);
  }
  if (!names.length) { console.error("no content names found: the data moved, fix dataNames()"); process.exit(2); }
  return names;
}

/** The hits of one file's lines: [{ rule, line, text }]; `bad`: opt-outs without a reason. */
function scan(L, { known, gameplay, bad = [] }) {
  const hits = [], s = { inDefault: false, known, gameplay };
  let depth = 0;
  const optedOut = (i) => [i, i - 1].some((k) => {
    const m = k === i || (k >= 0 && /^\s*\/\//.test(L[k])) ? OPT_OUT.exec(L[k]) : null;
    if (m && !(m[1] && m[1].trim())) bad.push(k + 1);
    return m && m[1] && m[1].trim();
  });
  for (let i = 0; i < L.length; i++) {
    const l = L[i];
    if (CFG_TEST.test(l)) {
      let j = i + 1, d = 0, opened = false;
      while (j < L.length && /^\s*#\[/.test(L[j])) j++;
      for (; j < L.length; j++) {
        const b = braces(L[j]);
        if (!opened && d + b < 0) { j--; break; }
        if (/\{/.test(L[j])) opened = true;
        d += b;
        if ((opened && d <= 0) || (!opened && /[;,]\s*(\/\/.*)?$/.test(L[j]))) break;
      }
      i = j;
      continue;
    }
    if (/^\s*\/\//.test(l)) continue;
    if (/\bdef!\(/.test(l)) { while (i < L.length && !/[;,]\s*$/.test(L[i])) i++; continue; }
    if (/impl Default for/.test(l)) { s.inDefault = true; depth = 0; }
    if (s.inDefault) { depth += braces(l); if (depth <= 0 && /\}/.test(l)) { s.inDefault = false; continue; } }
    for (const [rule, [, test]] of Object.entries(RULES))
      if (test(l, s, L, i) && !optedOut(i)) hits.push({ rule, line: i + 1, text: l.trim().slice(0, 140) });
  }
  return hits;
}

function scanRepo() {
  const files = [];
  const walk = (rel) => {
    for (const e of readdirSync(join(root, rel), { withFileTypes: true })) {
      const p = `${rel}/${e.name}`;
      if (e.isDirectory()) { if (!SKIP_DIR.has(e.name)) walk(p); }
      else if (e.name.endsWith(".rs") && !SKIP_FILE.test(e.name)) files.push(p);
    }
  };
  for (const r of ROOTS) if (existsSync(join(root, r))) walk(r);
  files.sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
  const texts = new Map(files.map((f) => [f, readFileSync(join(root, f), "utf8").split(/\r?\n/)]));
  // Files of an out-of-line `#[cfg(test)] mod x;`.
  const testFiles = new Set();
  for (const [f, L] of texts) for (let i = 0; i + 1 < L.length; i++) {
    if (!CFG_TEST.test(L[i])) continue;
    let j = i + 1;
    while (j < L.length && /^\s*#\[/.test(L[j])) j++;
    const m = /^\s*(?:pub(?:\([a-z]+\))?\s+)?mod\s+(\w+)\s*;/.exec(L[j] || "");
    if (!m) continue;
    const dir = f.slice(0, f.lastIndexOf("/")), stem = f.slice(f.lastIndexOf("/") + 1, -3);
    const base = ["lib", "main", "mod"].includes(stem) ? dir : `${dir}/${stem}`;
    testFiles.add(`${base}/${m[1]}.rs`).add(`${base}/${m[1]}/mod.rs`);
  }
  const rows = [], known = knower(dataNames());
  for (const [f, L] of texts) {
    if (testFiles.has(f)) continue;
    const bad = [];
    for (const h of scan(L, { known, gameplay: GAMEPLAY.test(f.split("/")[2]), bad })) rows.push({ ...h, file: f, crate: f.split("/")[2] });
    for (const n of new Set(bad)) console.error(`warning: ${f}:${n}: "// content: code" without a "(reason)" is ignored`);
  }
  return rows;
}

// ---- self-test ------------------------------------------------------------------------------------------------------

function selfTest() {
  const known = knower(["bed.lie.loop", "seat.chair.loop", "use.drink.cup"]);
  const cases = [
    ["embed", 'pub const A: &str = include_str!("../data/movesets/axe.ron");'],
    ["names", 'pub const STARTS: [(&str, &str); 2] = [("start_l", "loco.start.left"), ("start_r", "loco.start.right")];'],
    ["names", 'const KINDS: &[&str] = &[\n    "seat",\n    "kneel",\n];'],
    ["nametest", '    if def.clips.0 == "bed.lie" {'],
    ["nametest", '    let fits = family.starts_with("seat.");'],
    ["nametest", 'pub const SLEEP_FAMILY: &str = "bed.lie";'],
    [null, '    let step = "nav.tiles";'],
    ["blend", "    tr.push(t(a, b, inert(0.25)));"],
    ["field", "    let p = Params { stop_speed: 0.45, ..p };"],
    [null, '    // if x == "bed.lie" {'],
    [null, 'const S: &str = include_str!("fog.wesl");'],
    [null, '// content: code (a file format)\nconst KINDS: &[&str] = &["seat", "kneel"];'],
    [null, '#[cfg(test)]\nmod tests {\n    const K: &[&str] = &["a.b", "c.d"];\n}'],
    [null, "impl Default for P {\n    fn default() -> Self {\n        Self { stop_speed: 0.45 }\n    }\n}"],
    ["names", 'const KINDS: &[&str] = &["seat", "kneel"]; // content: code'],
  ];
  let failed = 0;
  for (const [want, text] of cases) {
    const got = scan(text.split("\n"), { known, gameplay: true }).map((h) => h.rule);
    if (want ? got.length === 1 && got[0] === want : got.length === 0) continue;
    failed++;
    console.error(`FAIL want ${want}, got [${got}]: ${text}`);
  }
  console.log(`content-census --self-test: ${cases.length - failed} of ${cases.length} ok`);
  process.exit(failed ? 1 : 0);
}

// ---- outputs --------------------------------------------------------------------------------------------------------

const args = process.argv.slice(2);
const mode = args[0] ?? "";
if (!["", "--list", "--check", "--update-baseline", "--self-test"].includes(mode)) {
  console.error(`unknown argument ${mode} (see the header of tools/content-census.mjs)`);
  process.exit(2);
}
if (mode === "--self-test") selfTest();

const rows = scanRepo();
const rules = Object.keys(RULES);
const of = (rule, crate) => rows.filter((r) => r.rule === rule && (!crate || r.crate === crate));
const crates = [...new Set(rows.map((r) => r.crate))].sort();
// What names a hit without its line number (lines move).
const key = (r) => `${r.file.split("/").slice(3).join("/")} ${r.text}`;

if (mode === "--list") {
  const want = args[1] ?? "";
  for (const r of rows) if (r.rule.includes(want) || r.file.includes(want)) console.log(`${r.rule} ${r.file}:${r.line} ${r.text}`);
  process.exit(0);
}

if (mode === "") {
  for (const r of rules) console.log(`${String(of(r).length).padStart(5)} ${r}: ${RULES[r][0]}`);
  for (const c of crates) console.log(`  ${c}: ${rules.filter((r) => of(r, c).length).map((r) => `${r} ${of(r, c).length}`).join(", ")}`);
  process.exit(0);
}

const base = existsSync(join(root, BASELINE)) ? JSON.parse(readFileSync(join(root, BASELINE), "utf8")).crates : null;
if (!base && mode === "--check") { console.error(`no ${BASELINE}: run --update-baseline first`); process.exit(2); }
let rose = false, fell = false;
if (base) {
  for (const c of new Set([...Object.keys(base), ...crates])) for (const rule of rules) {
    const old = base[c]?.[rule] ?? [], now = of(rule, c);
    if (now.length < old.length) fell = true;
    if (now.length <= old.length) continue;
    rose = true;
    console.error(`FAIL ${c} ${rule} ${old.length} -> ${now.length}: ${RULES[rule][0]}`);
    const left = [...old];
    for (const r of now) { const k = left.indexOf(key(r)); if (k >= 0) left.splice(k, 1); else console.error(`  new: ${r.file}:${r.line} ${r.text}`); }
  }
}
if (rose) {
  console.error("Content goes in a text file: docs/wiki/engine/content-as-data.md says which. Code vocabulary or a file format: "
    + "`// content: code (reason)` on the line above.");
  process.exit(1);
}
if (mode === "--update-baseline") {
  const out = { about: "Ratchet of tools/content-census.mjs --check: a crate's hits of a rule may only go down. Rewrite with --update-baseline.", crates: {} };
  for (const c of crates) { out.crates[c] = {}; for (const r of rules) if (of(r, c).length) out.crates[c][r] = of(r, c).map(key).sort(); }
  writeFileSync(join(root, BASELINE), JSON.stringify(out, null, 1) + "\n");
  console.log(`wrote ${BASELINE}: ${rows.length} hits`);
} else {
  if (fell) console.log("counts went down: run node tools/content-census.mjs --update-baseline and commit it.");
  console.log(`content-census --check: ok (${rows.length} hits: ${rules.map((r) => `${r} ${of(r).length}`).join(", ")})`);
}
