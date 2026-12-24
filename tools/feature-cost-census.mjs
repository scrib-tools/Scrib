#!/usr/bin/env node
// feature-cost-census.mjs: every feature the game turns on by itself has a measured cost (superfargoth/docs/specs/frame-budget.md
// section 5, "The gate"), with a ratchet for the old ones that have none. Node >= 18, no dependencies, no build, under a second.
//
//   node tools/feature-cost-census.mjs                    the switches that are on without a cost, and where each is turned on
//   node tools/feature-cost-census.mjs --check            fail (exit 1) for each one that tools/feature-cost-baseline.json does not
//                                                         know, with the two ways to answer it
//   node tools/feature-cost-census.mjs --update-baseline  rewrite the baseline; refuses to add a name (it may only shrink)
//   node tools/feature-cost-census.mjs --self-test        the rules on made-up sources
//
// A switch: `def!(bool "name" = ..)` or `def!(choice "name" = ..)` in the game's crates, test code left out. It is on when its
// value is not false / "off" / "none", by the first of: any graphics level "medium" or "high" (base/records/
// graphics_presets.ron), the base mod's value (base/records/tunables.ron), the declared default.
//
// A cost: a line of docs/ledger/*.md that holds the switch's full name and a number of ms. Or, at the declaration (its line or the
// comment above it), `// cost: none (<reason>)` for a switch that has none to measure (a key's mode, a rule of play).
// The script cannot judge the number: the reader of the commit does.

import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOTS = ["superfargoth/crates", "bevyrrowind/crates", "bevyrrowind/apps"];
const SKIP_DIR = new Set(["target", "tests", "examples", "benches"]);
const SKIP_CRATE = new Set(["sf_sample", "mw_testkit"]); // not linked by the game (tools/tunables-catalog.mjs says so too)
const TEST_FILE = /(^|\/)(tests?|tests?_[^/]*|[^/]*_tests?)(\.rs$|\/)/;
const BASELINE = "tools/feature-cost-baseline.json";
const RECORDS = "bevyrrowind/base/records";
const LEVELS = ["medium", "high"];

const DEF = /def!\(\s*(bool|choice)\s+"([^"]+)"\s*=\s*("[^"]*"|cfg!\([^)]*\)|\w+)/g;
const NO_COST = /\/\/\s*cost:\s*none\b\s*(?:\(([^)]*)\))?/;
const MS = /\d\s*(?:µs|us|ms)\b/;
const isOn = (v) => !["false", "off", "none"].includes(v);

// The switches a source file declares.
function declared(file, text) {
  const lines = text.split("\n"), out = [];
  const test = text.search(/^#\[cfg\(test\)\]\s*\n(?:#\[.*\n)*(?:pub(?:\([a-z]+\))? )?mod \w+ \{/m); // an inline test module ends the file
  const body = test < 0 ? text : text.slice(0, test);
  for (const m of body.matchAll(DEF)) {
    let at = body.slice(0, m.index).split("\n").length; // 1-based
    if (/^\s*\/\//.test(lines[at - 1])) continue;
    const row = { name: m[2], value: m[3].replaceAll('"', "").replace(/^cfg!.*/, "false"), file, line: at };
    // The declaration's own lines, then the comments and attributes above it.
    let first = at - 1;
    while (first > 0 && !/\b(const|static|let)\b/.test(lines[first]) && !/[;}]\s*$/.test(lines[first - 1]) && !/^\s*\/\//.test(lines[first - 1])) first--;
    let k = first - 1;
    while (k >= 0 && /^\s*(\/\/|#\[)/.test(lines[k])) k--;
    const mark = lines.slice(k + 1, at).map((l) => NO_COST.exec(l)).find(Boolean);
    if (mark) row.none = mark[1]?.trim() || "";
    out.push(row);
  }
  return out;
}

// `"name": value` pairs of the levels that count, and the base mod's `id: "name", value: ( value: "..."`.
function presets(ron) {
  const out = new Map();
  const text = ron.replace(/^\s*\/\/.*$/gm, "");
  for (const block of text.split(/define\(/).slice(1)) {
    const levels = block.split(/\bsources:\s*\{/)[0];
    for (const level of LEVELS) {
      const at = new RegExp(`"${level}":\\s*\\{([^}]*)\\}`).exec(levels);
      for (const m of (at?.[1] ?? "").matchAll(/"([^"]+)":\s*("[^"]*"|[\w.+-]+)/g)) (out.get(m[1]) ?? out.set(m[1], []).get(m[1])).push([level, m[2].replaceAll('"', "")]);
    }
  }
  return out;
}
function baseMod(ron) {
  const out = new Map();
  for (const m of ron.replace(/^\s*\/\/.*$/gm, "").matchAll(/kind:\s*"sf\.tunable",\s*id:\s*"([^"]+)",\s*value:\s*\(\s*value:\s*"([^"]*)"/g)) out.set(m[1], m[2]);
  return out;
}

function analyse({ sources, presetsRon, tunablesRon, ledgers }) {
  const levels = presets(presetsRon), base = baseMod(tunablesRon), errors = [], missing = [];
  let on = 0, none = 0;
  const costs = ledgers.flatMap((t) => t.split("\n")).filter((l) => MS.test(l));
  // The full name, not the start or the end of a longer one ("a full stop." may follow).
  const costed = (name) => costs.some((l) => new RegExp(`(?<![\\w.])${name.replaceAll(".", "\\.")}(?![\\w]|\\.\\w)`).test(l));
  // A driver (`sg.sky`) only picks other switches' values.
  const drivers = new Set([...presetsRon.matchAll(/driver:\s*"([^"]+)"/g)].map((m) => m[1]));
  const rows = sources.flatMap(([file, text]) => declared(file, text)).filter((r) => !drivers.has(r.name));
  for (const r of rows) {
    if (r.none === "") errors.push(`${r.file}:${r.line}: \`// cost: none\` of ${r.name} needs a reason in brackets`);
    const level = levels.get(r.name)?.find(([, v]) => isOn(v));
    const mod = base.get(r.name);
    const by = level ? `graphics level ${level[0]}` : levels.has(r.name) ? null : mod !== undefined ? (isOn(mod) ? "the base mod" : null) : isOn(r.value) ? "its default" : null;
    if (!by) continue;
    on++;
    if (r.none) { none++; continue; }
    if (!costed(r.name)) missing.push({ ...r, by });
  }
  missing.sort((a, b) => (a.name < b.name ? -1 : 1));
  return { switches: rows.length, on, none, missing, errors };
}

function selfTest() {
  const src = (t) => [["k/src/lib.rs", t]];
  const run = (t, more = {}) => analyse({ sources: src(t), presetsRon: "", tunablesRon: "", ledgers: [""], ...more });
  const A = 'pub const A: Def<bool> = def!(bool "kite.a" = true);';
  const level = (l, v) => `define(kind: "sf.tunable_preset", id: "sg.k", value: (levels: { "${l}": { "kite.a": ${v} } }, sources: { "high": { "kite.a": "measured" } }))`;
  const mod = (v) => `define(kind: "sf.tunable", id: "kite.a", value: (\n value: "${v}", source: "x"))`;
  const cases = [
    ["on by default", run(A), ["kite.a"]],
    ["off by default", run(A.replace("true", "false")), []],
    ["a choice", run('def!(choice "kite.c" = "auto"); def!(choice "kite.d" = "off")'), ["kite.c"]],
    ["on the next line", run('pub const A: Def<bool> =\n    def!(bool "kite.a" = true)'), ["kite.a"]],
    ["a ledger line with ms", run(A, { ledgers: ["2026 | `kite.a` | +0.3 ms"] }), []],
    ["a ledger line without ms", run(A, { ledgers: ["2026 | `kite.a` | tried\n| 3 ms"] }), ["kite.a"]],
    ["a longer name's ledger line", run(A, { ledgers: ["kite.a.b 3 ms, my.kite.a 2 ms, kite.ab 1 ms"] }), ["kite.a"]],
    ["at the end of a sentence", run(A, { ledgers: ["3 ms for kite.a."] }), []],
    ["marked as free", run(`// cost: none (a rule of play)\n#[rustfmt::skip]\n${A}`), []],
    ["the mark of the one above does not count", run(`${A} // cost: none (a rule)\n${A.replaceAll("kite.a", "kite.b")}`), ["kite.b"]],
    ["a mark without a reason", run(`// cost: none\n${A}`), ["kite.a"], 1],
    ["the base mod turns it off", run(A, { tunablesRon: mod("false") }), []],
    ["the base mod turns it on", run(A.replace("true", "false"), { tunablesRon: mod("true") }), ["kite.a"]],
    ["on at High", run(A.replace("true", "false"), { presetsRon: level("high", "true"), tunablesRon: mod("false") }), ["kite.a"]],
    ["the driver of a preset", run(A, { presetsRon: 'driver: "kite.a",' }), []],
    ["on at Ultra only", run(A.replace("true", "false"), { presetsRon: level("ultra", "true") }), []],
    ["test code and comments", run(`// def!(bool "kite.x" = true)\n#[cfg(test)]\nmod tests {\n ${A}\n}`), []],
  ];
  let bad = 0;
  for (const [what, got, want, errors = 0] of cases) {
    const names = got.missing.map((r) => r.name);
    if (names.join() !== want.join() || got.errors.length !== errors) { bad++; console.error(`FAIL ${what}: want ${want} / ${errors} error(s), got ${names} / ${got.errors.length}`); }
  }
  console.log(`feature-cost-census --self-test: ${cases.length - bad} of ${cases.length} ok`);
  return bad ? 1 : 0;
}

const mode = process.argv[2] ?? "--list";
if (process.argv.length > 3 || !["--list", "--check", "--update-baseline", "--self-test"].includes(mode)) {
  console.error("usage: node tools/feature-cost-census.mjs [--check | --update-baseline | --self-test]");
  process.exit(2);
}
if (mode === "--self-test") process.exit(selfTest());

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const read = (p) => readFileSync(join(root, p), "utf8").replace(/\r\n?/g, "\n");
const sources = [];
const walk = (rel) => {
  for (const e of readdirSync(join(root, rel), { withFileTypes: true })) {
    const p = `${rel}/${e.name}`;
    if (e.isDirectory()) { if (!SKIP_DIR.has(e.name) && !SKIP_CRATE.has(e.name)) walk(p); }
    else if (e.name.endsWith(".rs") && !TEST_FILE.test(p.split("/src/")[1] ?? "")) sources.push([p, read(p)]);
  }
};
ROOTS.forEach(walk);
const ledgers = readdirSync(join(root, "docs/ledger")).filter((f) => f.endsWith(".md")).map((f) => read(`docs/ledger/${f}`));
const result = analyse({ sources, presetsRon: read(`${RECORDS}/graphics_presets.ron`), tunablesRon: read(`${RECORDS}/tunables.ron`), ledgers });
const known = existsSync(join(root, BASELINE)) ? JSON.parse(read(BASELINE)).without_a_cost : null;
const names = result.missing.map((r) => r.name);
for (const e of result.errors) console.error(`FAIL ${e}`);
const total = `${result.switches} switches, ${result.on} on in the game, ${result.none} marked free, ${names.length} without a cost`;

if (mode === "--list") {
  for (const r of result.missing) console.log(`${r.name}  on by ${r.by}  ${r.file}:${r.line}`);
  console.log(total);
} else if (mode === "--update-baseline") {
  const fresh = known ? names.filter((n) => !known.includes(n)) : [];
  if (fresh.length) { console.error(`the baseline may only shrink; new: ${fresh.join(", ")}`); process.exit(1); }
  const about = "Switches that were on in the game without a measured cost when tools/feature-cost-census.mjs began. May only shrink (--update-baseline).";
  writeFileSync(join(root, BASELINE), JSON.stringify({ about, without_a_cost: names }, null, 1) + "\n");
  console.log(`wrote ${BASELINE}: ${total}`);
} else {
  const fresh = result.missing.filter((r) => !known?.includes(r.name));
  for (const r of fresh) console.error(`FAIL ${r.file}:${r.line}: ${r.name} is on in the game (by ${r.by}) and has no measured cost`);
  if (fresh.length || result.errors.length) {
    console.error("Turn it off until it is measured, or add the line of `ab <name> on,off` to docs/ledger/perf.md, or mark a switch that costs no frame time with `// cost: none (<reason>)` (frame-budget.md section 5).");
    process.exit(1);
  }
  const paid = known.filter((n) => !names.includes(n));
  if (paid.length) console.log(`no longer without a cost: ${paid.join(", ")}: run --update-baseline and commit it`);
  console.log(`feature-cost-census --check: ok (${total})`);
}
