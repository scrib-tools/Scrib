#!/usr/bin/env node
// design-census.mjs: every feature switch, test level and crate names its spec, and that spec shows the research, the reuse
// check and the owner's word (owner 2026-12-25: research, options, spec, then code, "every time and that it's enforced").
// With a ratchet for what is older. Node >= 18, no dependencies, no build, about a second.
//
//   node tools/design-census.mjs                    what has no such spec and why, then the exceptions
//   node tools/design-census.mjs --check            fail (exit 1) for each one that tools/design-baseline.json does not know
//   node tools/design-census.mjs --update-baseline  rewrite the baseline; refuses to add a name (it may only shrink)
//   node tools/design-census.mjs --spec <path>      what one spec still lacks
//   node tools/design-census.mjs --self-test        the rules on made-up files
//
// What must name a spec, and where:
//   switch <tunable>  `FeatureSwitch::new(..)` / `::choice(..)`, and each `def!(bool "x.enabled" ..)`: a comment
//                     `// spec: <path>` on its line or above it, at either of the two
//   level <name>      `levels/<name>.ron`: `spec: "<path>"` in its entry of scenes.ron, or `// spec: <path>` in the file
//   crate <name>      a comment `// spec: <path>` (`//!` too) at the top of its lib.rs or main.rs, else the first spec's path there
// The path is superfargoth/docs/specs/.. or bevyrrowind/docs/specs/.., or docs/specs/.. for the part the file is in; no archive.
// Not a feature (moved code, a repair, a tool, a test): `spec: none (<reason>)` in the same place; each run lists them.
//
// What the spec must hold, each under a heading of its own or a shared one ("Reuse check and industry comparison"):
//   Industry comparison  three different sources that were opened: links, or `path:line` in somebody else's code
//   Reuse check          text
//   Owner                a page that exists (docs/reviews/sheet-*.html), or the owner's words in quotes with their date
// The script cannot judge whether the sources were read or the words are the owner's: the reader of the commit does.

import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOTS = ["superfargoth/crates", "bevyrrowind/crates", "bevyrrowind/apps"];
const LEVEL_ROOTS = ["bevyrrowind/base", "superfargoth/crates/sf_sample/base"];
const SCENES = "bevyrrowind/base/scenes.ron";
const SKIP_DIR = new Set(["target", "tests", "examples", "benches"]);
const TEST_FILE = /(^|\/)(tests?|tests?_[^/]*|[^/]*_tests?)(\.rs$|\/)/;
const BASELINE = "tools/design-baseline.json";
const MIN_SOURCES = 3, MIN_TEXT = 80, MIN_QUOTE = 8, MIN_REASON = 15; // characters: "ok" is not a reason

const COMMENT = /^\s*\/\/[/!]?\s*spec:\s*(.+?)\s*$/i;
const TRAILING = /\/\/\s*spec:\s*(.+?)\s*$/i;
const IN_TEXT = /^\s*\/\/.*?\b((?:superfargoth\/|bevyrrowind\/)?docs\/specs\/[\w./-]+\.md)/; // a crate's header: "Kites (`..`)."
const SWITCH = /\bFeatureSwitch::(?:new|choice)\(\s*&\s*([\w:]+)/g;
const ENABLED = /\bdef!\(\s*bool\s+"([^"]+\.enabled)"/g;
const ANY_DEF = /\b(\w+)\s*:\s*(?:\w+::)*Def<[^;=]*>\s*=\s*(?:\w+::)*def!\(\s*\w+\s+"([^"]+)"/g;
const SPEC_PATH = /^(?:superfargoth|bevyrrowind)\/docs\/specs\/(?!(?:.*\/)?archive\/)[\w./-]+\.md$/;

// ---- What names a spec -----------------------------------------------------------------------------------------

const mark = (line) => (COMMENT.exec(line) ?? TRAILING.exec(line))?.[1] ?? null;

/** The mark on the item that holds line `at` (1-based): its own lines, or the comments and attributes above it. */
function markAt(lines, at) {
  let first = at - 1;
  while (first > 0 && !/\b(const|static|let)\b/.test(lines[first]) && !/[;}]\s*$/.test(lines[first - 1]) && !/^\s*\/\//.test(lines[first - 1])) first--;
  let k = first - 1;
  while (k >= 0 && /^\s*(\/\/|#\[)/.test(lines[k])) k--;
  return lines.slice(k + 1, at).map(mark).find(Boolean) ?? null;
}

const crateOf = (file) => file.split("/src/")[0].split("/").pop();
/** The file without its inline test module and with comment lines emptied (the line numbers stay). */
function code(text) {
  const test = text.search(/^#\[cfg\(test\)\]\s*\n(?:#\[.*\n)*(?:pub(?:\([a-z]+\))? )?mod \w+ \{/m);
  return (test < 0 ? text : text.slice(0, test)).replace(/^[ \t]*\/\/.*$/gm, "");
}

function items({ sources, levels, scenes }) {
  const rows = new Map();
  const add = (key, file, line, spec) => {
    const old = rows.get(key);
    if (!old) rows.set(key, { key, file, line, spec });
    else old.spec ??= spec;
  };
  // A switch goes by its tunable's name, so that moved code keeps its place in the baseline.
  const inFile = new Map(), inCrate = new Map(), anywhere = new Map();
  const bodies = sources.map(([file, text]) => [file, text.split("\n"), code(text)]);
  for (const [file, , body] of bodies) for (const m of body.matchAll(ANY_DEF)) {
    inFile.set(`${file} ${m[1]}`, m[2]);
    inCrate.set(`${crateOf(file)} ${m[1]}`, m[2]);
    anywhere.set(m[1], anywhere.has(m[1]) && anywhere.get(m[1]) !== m[2] ? null : m[2]); // a name two crates use says nothing
  }
  for (const [file, lines, body] of bodies) {
    const at = (m) => body.slice(0, m.index).split("\n").length;
    for (const m of body.matchAll(SWITCH)) {
      const name = m[1].split("::").pop();
      const id = (m[1] === name && inFile.get(`${file} ${name}`)) || inCrate.get(`${crateOf(file)} ${name}`) || anywhere.get(name) || `${crateOf(file)}::${name}`;
      add(`switch ${id}`, file, at(m), markAt(lines, at(m)));
    }
    for (const m of body.matchAll(ENABLED)) add(`switch ${m[1]}`, file, at(m), markAt(lines, at(m)));
    if (/\/src\/(lib|main)\.rs$/.test(file)) add(`crate ${crateOf(file)}`, file, 1, [COMMENT, IN_TEXT].map((re) => lines.slice(0, firstItem(lines)).map((l) => re.exec(l)?.[1]).find(Boolean)).find(Boolean) ?? null);
  }
  const named = new Map();
  for (const entry of scenes.replace(/^\s*\/\/.*$/gm, "").split(/^\s*\(\s*$/m)) {
    const level = /^\s*level:\s*"([^"]+)"/m.exec(entry)?.[1], spec = /^\s*spec:\s*"([^"]+)"/m.exec(entry)?.[1];
    if (level && spec && !named.has(level)) named.set(level, spec);
  }
  for (const [file, text] of levels) {
    const name = file.split("/").pop().replace(/\.ron$/, "");
    add(`level ${name}`, file, 1, named.get(name) ?? text.split("\n").map((l) => COMMENT.exec(l)?.[1]).find(Boolean) ?? null);
  }
  return [...rows.values()];
}

/** The line where a crate's header ends: its first item. A switch's own mark further down is not the crate's. */
function firstItem(lines) {
  const at = lines.findIndex((l) => /^\s*(pub\b|use\b|mod\b|fn\b|const\b|static\b|struct\b|enum\b|impl\b|extern\b|macro_rules!)/.test(l));
  return at < 0 ? lines.length : at;
}

// ---- What a spec holds -----------------------------------------------------------------------------------------

/** The text under each heading that `want` matches, up to the next heading of its level or above, the heading first. */
function sections(text, want) {
  const out = [];
  let fence = false, open = null;
  for (const line of text.replace(/<!--[^]*?-->/g, "").split("\n")) {
    if (/^\s*(```|~~~)/.test(line)) fence = !fence;
    const h = fence ? null : /^(#+)\s+(?:[\d.]+\s+)?(.*)$/.exec(line);
    if (h && open && h[1].length <= open.level) open = null;
    if (h && !open && want.test(h[2])) out.push(open = { level: h[1].length, head: h[2], body: "" });
    else if (open) open.body += `${line}\n`;
  }
  return out;
}

const DATE = /\b20\d\d-\d\d-\d\d\b|\b\d{1,2} (?:January|February|March|April|May|June|July|August|September|October|November|December)\b/;
const QUOTE = new RegExp(`"[^"]{${MIN_QUOTE},}"|“[^”]{${MIN_QUOTE},}”`);

/** What a spec lacks, in words; empty when it holds all three. `exists` answers for a path from the root. */
function lacks(text, exists) {
  const out = [];
  const industry = sections(text, /industry comparison/i).map((s) => s.body).join("\n");
  const found = new Set();
  for (const m of industry.matchAll(/https?:\/\/[^\s)>\]`"|]+/g)) found.add(m[0].replace(/[.,;:]+$/, "").replace(/#.*$/, "").replace(/\/$/, ""));
  // Our own code is no source about others; a link's `:443/` is no line.
  for (const m of industry.replace(/https?:\/\/\S+/g, " ").matchAll(/([\w@][\w@./+-]*\.[A-Za-z]\w*):\d+/g)) if (!exists(m[1])) found.add(m[1]);
  if (!industry.trim()) out.push('no section "Industry comparison"');
  else if (found.size < MIN_SOURCES) out.push(`"Industry comparison" has ${found.size} of ${MIN_SOURCES} sources (links, or path:line in others' code)`);
  const reuse = sections(text, /reuse check/i);
  if (!reuse.length) out.push('no section "Reuse check"');
  else if (reuse.map((s) => s.body).join("").replace(/\s+/g, " ").trim().length < MIN_TEXT) out.push('"Reuse check" is empty');
  const owner = sections(text, /^owner\b/i);
  const pages = owner.flatMap((s) => [...s.body.matchAll(/docs\/reviews\/sheet-[\w.-]+?\.html/g)].map((m) => m[0]));
  const quoted = owner.some((s) => {
    const said = `${s.head}\n${s.body}`.replace(/\s+/g, " ");
    return DATE.test(said) && QUOTE.test(said);
  });
  if (!owner.length) out.push('no section "Owner"');
  else if (!quoted && !pages.some(exists)) out.push(pages.length ? `the page ${pages[0]} does not exist` : '"Owner" has neither a page (docs/reviews/sheet-*.html) nor the owner\'s words in quotes with a date');
  return out;
}

function analyse({ sources = [], levels = [], scenes = "", files = {}, exists = (p) => p in files, read = (p) => files[p] }) {
  const missing = [], none = [], seen = new Map();
  const rows = items({ sources, levels, scenes });
  for (const r of rows) {
    const spec = r.spec?.replace(/[`<>]/g, "").trim();
    if (!spec) { missing.push({ ...r, why: "names no spec" }); continue; }
    if (/^none\b/i.test(spec)) {
      const reason = /^none\s*\((.*)\)/i.exec(spec)?.[1].trim() ?? "";
      if (reason.length >= MIN_REASON) none.push({ ...r, reason });
      else missing.push({ ...r, why: "`spec: none` needs a reason in brackets" });
      continue;
    }
    const own = spec.split(/[\s#]/)[0].replace(/[.,;:)]+$/, "");
    const path = own.startsWith("docs/specs/") ? `${r.file.split("/")[0]}/${own}` : own;
    if (!seen.has(path)) seen.set(path, !SPEC_PATH.test(path) ? ["is not a file of superfargoth/docs/specs/ or bevyrrowind/docs/specs/"] : !exists(path) ? ["does not exist"] : lacks(read(path), exists));
    if (seen.get(path).length) missing.push({ ...r, why: `${path}: ${seen.get(path).join("; ")}` });
  }
  const order = (a, b) => (a.key < b.key ? -1 : 1);
  return { count: rows.length, missing: missing.sort(order), none: none.sort(order) };
}

// ---- Self-test -------------------------------------------------------------------------------------------------

function selfTest() {
  const P = "superfargoth/docs/specs/kite.md";
  const industry = "## Industry comparison\nhttps://a.example/x, [b](https://b.example/y) and `src/kite.cpp:12`.\n";
  const reuse = `## Reuse check (2026-12-25)\n${"Bevy has no kites; the crate is abandoned. ".repeat(3)}\n`;
  const owner = '## Owner\n2026-12-25: "kites over every town".\n';
  const good = `# Kite\n${industry}${reuse}${owner}`;
  const def = 'pub const K: Def<bool> = def!(bool "kite.enabled" = false);';
  const at = (t, f = "k/kite/src/a.rs") => [[f, t]];
  const run = (sources, spec = good, more = {}) => analyse({ sources, files: { [P]: spec, "docs/reviews/sheet-kite-2026-12-25.html": "" }, ...more });
  const withSpec = (spec) => run(at(`// spec: ${P}\n${def}`), spec);
  const K = ["switch kite.enabled"];
  const level = (scenes, text = "()") => run([], good, { levels: [["base/levels/kite.ron", text]], scenes });
  const entry = (more) => `scenes: [\n (\n name: "level-kite",\n level: "kite",\n${more} ),\n (\n name: "other",\n level: "rope",\n spec: "${P}",\n ),\n]`;
  const cases = [
    ["a switch without a spec", run(at(def)), K],
    ["a switch with one", withSpec(good), []],
    ["on its own line", run(at(`${def} // spec: ${P}`)), []],
    ["the mark of the one above does not count", run(at(`${def} // spec: ${P}\n${def.replaceAll("kite.", "rope.")}`)), ["switch rope.enabled"]],
    ["marked at the FeatureSwitch", run(at(`${def}\n/// The kite.\n// spec: ${P}\npub const S: FeatureSwitch =\n    FeatureSwitch::new(&K);`)), []],
    ["a switch of another name", run(at('const M: Def<Name> = def!(choice "kite.mode" = "off");\nconst S: FeatureSwitch = FeatureSwitch::choice(&M, "off");')), ["switch kite.mode"]],
    ["its def in another file", run([...at('pub const M: Def<bool> = def!(bool "kite.tail" = true);'), ...at("const S: FeatureSwitch = FeatureSwitch::new(&policy::M);", "k/kite/src/b.rs")]), ["switch kite.tail"]],
    ["a plain tunable", run(at('const A: Def<bool> = def!(bool "kite.tail" = true);')), []],
    ["test code and comments", run(at(`// ${def}\n#[cfg(test)]\nmod tests {\n ${def}\n}`)), []],
    ["a reason", run(at(`// spec: none (moved out of the rope crate)\n${def}`)), []],
    ["no reason", run(at(`// spec: none\n${def}`)), K],
    ["a file that is not there", run(at(`// spec: superfargoth/docs/specs/rope.md\n${def}`)), K],
    ["named from its part", run(at("//! Kites. Text.\n//! Spec: docs/specs/kite.md.\nmod a;", "superfargoth/crates/kite/src/lib.rs")), []],
    ["a def in another crate", run([...at('pub const M: Def<bool> = def!(bool "kite.tail" = true);'), ...at("const S: FeatureSwitch = FeatureSwitch::new(&policy::M);", "k/rope/src/b.rs")]), ["switch kite.tail"]],
    ["a brief is no spec", run(at(`// spec: docs/briefs/kite.md\n${def}`)), K],
    ["an archived spec", run(at(`// spec: superfargoth/docs/specs/archive/kite.md\n${def}`)), K],
    ["a crate", run(at("//! Kites.\nmod a;", "k/kite/src/lib.rs")), ["crate kite"]],
    ["a crate with a spec", run(at(`//! Kites.\n//! Spec: \`${P}\`\nmod a;`, "k/kite/src/lib.rs")), []],
    ["in a sentence", run(at(`//! Kites (spec \`${P}\`, slice 1): many.\nmod a;`, "k/kite/src/lib.rs")), []],
    ["a switch's mark is not the crate's", run(at(`//! Kites.\nmod a;\n// spec: ${P}\n${def}`, "k/kite/src/lib.rs")), ["crate kite"]],
    ["a level", level(entry("")), ["level kite"]],
    ["a level with a spec", level(entry(` spec: "${P}",\n`)), []],
    ["a level that names it in its file", level("", `// spec: ${P}\n()`), []],
    ["no industry section", withSpec(good.replace(industry, "")), K],
    ["two sources", withSpec(good.replace("https://a.example/x, ", "")), K],
    ["the same source three times", withSpec(good.replace("https://a.example/x", "https://b.example/y#top").replace("`src/kite.cpp:12`", "https://b.example/y/")), K],
    ["our own code is no source", run(at(`// spec: ${P}\n${def}`), good, { exists: (p) => p === P || p === "src/kite.cpp" }), K],
    ["sources outside the section", withSpec(good.replace(industry, "## Industry comparison\nMoved.\n") + "## Links\nhttps://a.example/1 https://a.example/2 https://a.example/3\n"), K],
    ["deeper headings belong to it", withSpec(good.replace("comparison\n", "comparison\n### Games\n")), []],
    ["one heading for both", withSpec(good.replace(industry, "").replace("## Reuse check (2026-12-25)", `${industry.trim().replace("## Industry", "## Reuse check and industry")}`)), []],
    ["an empty reuse check", withSpec(good.replace(/Bevy.*\n/, "\n")), K],
    ["no owner section", withSpec(good.replace(owner, "## Ownership\n2026-12-25: \"kites over every town\"\n")), K],
    ["words without a date", withSpec(good.replace("2026-12-25: \"", "\"")), K],
    ["a date without words", withSpec(good.replace(/"kites.*"/, "agreed")), K],
    ["a page", withSpec(good.replace(owner, "## Owner\n`docs/reviews/sheet-kite-2026-12-25.html`\n")), []],
    ["a page that is not there", withSpec(good.replace(owner, "## Owner\ndocs/reviews/sheet-rope-2026-12-25.html\n")), K],
    ["headings in a code block", withSpec(`# Kite\n\`\`\`\n${good}\`\`\`\n`), K],
  ];
  let bad = 0;
  for (const [what, got, want] of cases) {
    const names = got.missing.map((r) => r.key);
    if (names.join() !== want.join()) { bad++; console.error(`FAIL ${what}: want [${want}], got [${got.missing.map((r) => `${r.key}: ${r.why}`)}]`); }
  }
  console.log(`design-census --self-test: ${cases.length - bad} of ${cases.length} ok`);
  return bad ? 1 : 0;
}

// ---- Command line ----------------------------------------------------------------------------------------------

const [mode = "--list", arg] = process.argv.slice(2);
if (process.argv.length > (mode === "--spec" ? 4 : 3) || !["--list", "--check", "--update-baseline", "--spec", "--self-test"].includes(mode) || (mode === "--spec" && !arg)) {
  console.error("usage: node tools/design-census.mjs [--check | --update-baseline | --spec <path> | --self-test]");
  process.exit(2);
}
if (mode === "--self-test") process.exit(selfTest());

// SCRIB_DESIGN_ROOT: another copy of the repo to look at (a branch unpacked elsewhere), with this script's rules.
const root = process.env.SCRIB_DESIGN_ROOT ?? join(dirname(fileURLToPath(import.meta.url)), "..");
const read = (p) => readFileSync(join(root, p), "utf8").replace(/\r\n?/g, "\n");
const exists = (p) => existsSync(join(root, p));
if (mode === "--spec") {
  const left = exists(arg) ? lacks(read(arg), exists) : ["does not exist"];
  console.log(left.length ? left.map((l) => `${arg}: ${l}`).join("\n") : `${arg}: ok`);
  process.exit(left.length ? 1 : 0);
}

const sources = [], levels = [];
const walk = (rel, take) => {
  for (const e of readdirSync(join(root, rel), { withFileTypes: true })) {
    const p = `${rel}/${e.name}`;
    if (e.isDirectory()) { if (!SKIP_DIR.has(e.name)) walk(p, take); }
    else take(p);
  }
};
for (const r of ROOTS) walk(r, (p) => { if (p.endsWith(".rs") && p.includes("/src/") && !TEST_FILE.test(p.split("/src/")[1])) sources.push([p, read(p)]); });
for (const r of LEVEL_ROOTS) walk(r, (p) => { if (/\/levels\/[^/]+\.ron$/.test(p) && !p.endsWith(".kit.ron")) levels.push([p, read(p)]); });
const result = analyse({ sources, levels, scenes: read(SCENES), exists, read });
const known = exists(BASELINE) ? JSON.parse(read(BASELINE)).without_a_spec : null;
const names = result.missing.map((r) => r.key);
const total = `${result.count} switches, levels and crates, ${names.length} without a full spec, ${result.none.length} exceptions`;
const exceptions = () => { for (const r of result.none) console.log(`exception: ${r.key}: ${r.reason}  ${r.file}:${r.line}`); };

if (mode === "--list") {
  for (const r of result.missing) console.log(`${r.key}  ${r.why}  ${r.file}:${r.line}`);
  exceptions();
  console.log(total);
} else if (mode === "--update-baseline") {
  const fresh = known ? names.filter((n) => !known.includes(n)) : [];
  if (fresh.length) { console.error(`the baseline may only shrink; new: ${fresh.join(", ")}`); process.exit(1); }
  const about = "Switches, levels and crates that had no full spec when tools/design-census.mjs began. May only shrink (--update-baseline).";
  writeFileSync(join(root, BASELINE), JSON.stringify({ about, without_a_spec: names }, null, 1) + "\n");
  console.log(`wrote ${BASELINE}: ${total}`);
} else {
  const fresh = result.missing.filter((r) => !known?.includes(r.key));
  exceptions();
  for (const r of fresh) console.error(`FAIL ${r.file}:${r.line}: ${r.key}: ${r.why}`);
  if (fresh.length) {
    console.error("Research, options, spec, then code (CONTRIBUTING.md, rule 7 of the first list). Write `// spec: <path>` at the switch or in the crate's "
      + 'lib.rs, `spec: "<path>"` in the level\'s entry of scenes.ron; the spec has "Industry comparison", "Reuse check" and "Owner" '
      + "(`node tools/design-census.mjs --spec <path>` says what it lacks). Moved code, a repair, a tool or a test: `spec: none (<reason>)`, listed for the owner.");
    process.exit(1);
  }
  const done = (known ?? []).filter((n) => !names.includes(n));
  if (done.length) console.log(`no longer without a spec: ${done.join(", ")}: run --update-baseline and commit it`);
  console.log(`design-census --check: ok (${total})`);
}
