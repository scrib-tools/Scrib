#!/usr/bin/env node
// crate-graph.mjs: the shape of our crate graph and what a manifest change would do to it. Tables of
// superfargoth/docs/specs/crate-graph.md (ROADMAP 1.14, R1-R3), reprinted from today's tree. Nothing compiles: only
// `cargo metadata`, `cargo tree` and `git` run. Node >= 18, no dependencies. Run from anywhere:
//
//   node tools/crate-graph.mjs rank [--top N] [--also a,b] [--since DATE]
//   node tools/crate-graph.mjs chain <crate>... [--thin N]
//   node tools/crate-graph.mjs edges [--max-uses N] [--zero]
//   node tools/crate-graph.mjs variants [-p <crate>...]
//   node tools/crate-graph.mjs simulate (--plan <file.json | inline json> | --preset d3-bake | --thin N) [--hot a,b] [--chain a,b]
//   node tools/crate-graph.mjs size [--check] [--update-baseline [--allow-growth <crate> "<reason>"]]
//   node tools/crate-graph.mjs --help
//
// Graph: workspace crates of `cargo metadata --filter-platform x86_64-pc-windows-msvc`, normal and build edges as the
// app build (`bevyrrowind`) resolves them (dev edges are left out, `workspace-hack` is left out). One run is ~1 s; `rank`
// adds one `git log` per crate and `edges` one `git grep` per crate (both a few seconds).

import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const APP = "bevyrrowind";
const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "..");
const TARGET = "x86_64-pc-windows-msvc";
const DEFAULT_SELECTIONS = ["mw_walkers_bevy", "mw_bake", "mw_graphs", "mw_boot_bevy", "sf_ai_bevy", "sf_interaction_bevy"];
const SPEC_ROWS = ["sf_tunables", "sf_bake", "sf_model"]; // the "..." rows of the spec's rank table
const SPEC_HOT = ["sf_world_bevy", "sf_interaction", "sf_world", "sf_ai", "sf_sky_bevy", "mw_walkers_bevy", "sf_anim", "sf_sky",
  "sf_scene", "sf_interaction_bevy", "sf_rpg", "sf_anim_graph", "sf_controller", "mw_game_core", "mw_bake", "mw_graphs",
  "sf_model", "sf_bake", "mw_doors_bevy"];

const HELP = `crate-graph.mjs: the crate graph of this workspace (spec: superfargoth/docs/specs/crate-graph.md). No compile.

Graph: workspace crates from 'cargo metadata --format-version 1 --filter-platform ${TARGET}'; an edge is a normal or
build dependency between two workspace crates (dev edges and workspace-hack left out). depth = longest dependency path from
the crate to the app crate '${APP}'; above = workspace crates that depend on it transitively.

  rank [--top N] [--also a,b] [--since DATE]
      Hot-spot table: above, depth, commits (git log --since DATE, default 2026-11-01, over <crate>/src and
      <crate>/Cargo.toml), score = above x commits. Top N (default 10), then the rows of --also (default
      ${SPEC_ROWS.join(",")}) with their rank.
  chain <crate>... [--thin N]
      The longest path from each crate to the app, with the number of source lines that use each edge (a line of
      'git grep' in the dependent's src/ that names the dependency as 'dep::' or 'dep;'). --thin N first removes every
      edge with <= N uses (not from the app), as the spec's "what a thin-edge cut buys".
  edges [--max-uses N] [--zero]
      Counts: all edges, zero-use edges, edges with <= 2 uses, edges of exactly one line. With --max-uses N (or --zero for
      N = 0) every edge with at most N uses is listed, dependent first. Edges from the app are counted but may only
      forward features.
  variants [-p <crate>...]
      Which of our crates resolve with a different feature set under 'cargo tree -p <crate>' than under the app build
      ('-p ${APP}'). Computed per selection from 'cargo tree -p SEL -e normal,build,dev --prefix none -f "{p}|{f}"',
      keeping workspace crates; a crate "differs" when its enabled-feature list is not equal to the app build's;
      "built a second time" = differing crates plus every crate of the selection that depends on one (it is compiled
      again too). Default selections: ${DEFAULT_SELECTIONS.join(", ")}. The selected crate itself may differ.
  simulate (--plan FILE|JSON | --preset d3-bake | --thin N) [--hot a,b] [--chain a,b]
      Applies a manifest plan to the graph in memory and prints above and depth, before -> after, for --hot crates
      (default: the spec's list), then the paths of --chain crates. A plan is JSON {"steps":[...]}; steps:
        {"op":"thin","max":1}                         drop every edge with <= max uses (app edges stay)
        {"op":"cut","edges":["a>b", ...]}             drop edge a -> b (a depends on b)
        {"op":"add","edges":["a>b", ...]}             add edges
        {"op":"crate","name":"x","deps":["d", ...]}   a new crate with those deps
        {"op":"redirect","from":"f","to":"t","except":["a", ...]}   dependents of f depend on t instead (not 'except')
        {"op":"extract","crate":"c","name":"c_bake","moves":["d", ...],"users":["u", ...]}
                                                      new crate 'name' = c + moves; c loses 'moves'; users get 'name'
        {"op":"flat","keep":["x_bevy", ...]}          drop every *_bevy -> *_bevy edge except to 'keep' crates
      --preset d3-bake is the spec's D3 plus thin-edge cuts of one line (mw_baked redirect and the six <core>_bake crates).
      Edge use counts come from the same git grep as 'edges'.

  size [--check] [--update-baseline]
      Lines of .rs under each workspace crate's src/ (tests included), sorted. --check fails when a crate is over 12000 lines
      and over its entry in tools/crate-size-baseline.json (grandfathered crates may shrink, not grow).

All commands run in under ~60 s. Exit 0; errors name what is missing.`;

// ---------- helpers

function run(cmd, args, opts = {}) {
  return execFileSync(cmd, args, { cwd: ROOT, encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"], ...opts });
}

function load() {
  const meta = JSON.parse(run("cargo", ["metadata", "--format-version", "1", "--filter-platform", TARGET]));
  const ws = new Set(meta.workspace_members);
  const byId = new Map(meta.packages.map((p) => [p.id, p]));
  const graph = new Map(); // name -> Set(deps)
  const dirs = new Map(); // name -> repo-relative dir
  for (const n of meta.resolve.nodes) {
    if (!ws.has(n.id)) continue;
    const p = byId.get(n.id);
    if (p.name === "workspace-hack") continue;
    dirs.set(p.name, relative(ROOT, dirname(p.manifest_path)).replace(/\\/g, "/"));
    const set = new Set();
    for (const d of n.deps) {
      if (!ws.has(d.pkg)) continue;
      const dn = byId.get(d.pkg).name;
      if (dn === "workspace-hack") continue;
      if (d.dep_kinds.some((k) => k.kind !== "dev")) set.add(dn);
    }
    graph.set(p.name, set);
  }
  if (!graph.has(APP)) throw new Error(`app crate ${APP} not in the workspace`);
  return { graph, dirs };
}

function analyse(graph) {
  const up = new Map([...graph.keys()].map((k) => [k, new Set()]));
  for (const [k, ds] of graph) for (const d of ds) if (up.has(d)) up.get(d).add(k);
  const closure = (n) => {
    const seen = new Set();
    const st = [n];
    while (st.length) for (const y of up.get(st.pop()) ?? []) if (!seen.has(y)) { seen.add(y); st.push(y); }
    return seen;
  };
  const memo = new Map();
  const depth = (n) => {
    if (memo.has(n)) return memo.get(n);
    let d = n === APP ? 0 : -Infinity;
    if (n !== APP) for (const y of up.get(n)) d = Math.max(d, 1 + depth(y));
    memo.set(n, d);
    return d;
  };
  // one longest path from n to the app: always step to a dependent whose depth is one less
  const path = (n) => {
    const p = [n];
    while (n !== APP) {
      const next = [...up.get(n)].filter((y) => depth(y) === depth(n) - 1).sort()[0];
      if (!next) break;
      p.push(next);
      n = next;
    }
    return p;
  };
  return { up, above: (n) => closure(n).size, depth, path };
}

// source lines per edge: lines of <dependent>/src that name the dependency as `dep::` or `dep;`
function edgeUses(graph, dirs) {
  const uses = new Map(); // "a>b" -> lines
  const re = /\b((?:sf|mw)_[a-z0-9_]+|bevyrrowind)(?:::|;)/g;
  for (const [a, deps] of graph) {
    const counts = new Map();
    let out = "";
    try {
      out = run("git", ["grep", "-h", "-I", "-E", String.raw`\b((sf|mw)_[a-z0-9_]+|bevyrrowind)(::|;)`, "--", `${dirs.get(a)}/src/*.rs`]);
    } catch { /* no match or no src */ }
    for (const line of out.split("\n")) {
      const names = new Set([...line.matchAll(re)].map((m) => m[1]));
      for (const n of names) counts.set(n, (counts.get(n) ?? 0) + 1);
    }
    for (const b of deps) uses.set(`${a}>${b}`, counts.get(b) ?? 0);
  }
  return uses;
}

const clone = (g) => new Map([...g].map(([k, v]) => [k, new Set(v)]));
const pad = (s, n) => String(s).padEnd(n);
const lpad = (s, n) => String(s).padStart(n);

function arg(argv, flag) {
  const i = argv.indexOf(flag);
  return i < 0 ? null : argv[i + 1];
}
function positional(argv, withValue) {
  const out = [];
  for (let i = 0; i < argv.length; i++) {
    if (argv[i].startsWith("-")) { if (withValue.includes(argv[i])) i++; continue; }
    out.push(argv[i]);
  }
  return out;
}
function need(graph, names) {
  for (const n of names) if (!graph.has(n)) throw new Error(`unknown workspace crate: ${n}`);
}

// ---------- rank

function cmdRank(argv) {
  const { graph, dirs } = load();
  const top = +(arg(argv, "--top") ?? 10);
  const since = arg(argv, "--since") ?? "2026-11-01";
  const also = (arg(argv, "--also") ?? SPEC_ROWS.join(",")).split(",").filter(Boolean);
  need(graph, also);
  const a = analyse(graph);
  const rows = [];
  for (const n of graph.keys()) {
    if (n === APP) continue;
    const d = dirs.get(n);
    let commits = 0;
    try {
      commits = run("git", ["log", `--since=${since}`, "--format=%H", "--", `${d}/src`, `${d}/Cargo.toml`]).split("\n").filter(Boolean).length;
    } catch { /* new crate */ }
    const above = a.above(n);
    rows.push({ n, above, depth: a.depth(n), commits, score: above * commits });
  }
  rows.sort((x, y) => y.score - x.score || x.n.localeCompare(y.n));
  console.log(`${rows.length} crates ranked (app excluded), commits since ${since}`);
  console.log(`${pad("crate", 24)}${lpad("above", 6)}${lpad("depth", 6)}${lpad("commits", 8)}${lpad("score", 7)}${lpad("rank", 6)}`);
  const line = (r, i) => console.log(`${pad(r.n, 24)}${lpad(r.above, 6)}${lpad(r.depth, 6)}${lpad(r.commits, 8)}${lpad(r.score, 7)}${lpad(i + 1, 6)}`);
  rows.slice(0, top).forEach(line);
  for (const n of also) {
    const i = rows.findIndex((r) => r.n === n);
    if (i >= top) { if (i === top || !also.some((m) => rows.findIndex((r) => r.n === m) === i - 1)) console.log("..."); line(rows[i], i); }
  }
}

// ---------- chain

function cmdChain(argv) {
  const { graph, dirs } = load();
  const thin = arg(argv, "--thin");
  const names = positional(argv, ["--thin"]);
  if (!names.length) throw new Error("chain: name at least one crate");
  need(graph, names);
  const uses = edgeUses(graph, dirs);
  let g = graph;
  if (thin !== null) {
    g = clone(graph);
    for (const [k, n] of uses) { const [x, y] = k.split(">"); if (x !== APP && n <= +thin) g.get(x).delete(y); }
    console.log(`edges with <= ${thin} uses removed (app edges kept)`);
  }
  const a = analyse(g);
  for (const n of names) {
    const p = a.path(n);
    console.log(`${n}: depth ${a.depth(n)}, above ${a.above(n)}`);
    console.log("  " + p.map((x, i) => (i ? `-(${uses.get(`${x}>${p[i - 1]}`) ?? "?"})-> ${x}` : x)).join(" "));
  }
}

// ---------- edges

function cmdEdges(argv) {
  const { graph, dirs } = load();
  const uses = edgeUses(graph, dirs);
  const vals = [...uses.values()];
  console.log(`edges ${vals.length}  zero-use ${vals.filter((n) => n === 0).length}  <=2 uses ${vals.filter((n) => n <= 2).length}  one line ${vals.filter((n) => n === 1).length} (${[...uses].filter(([k, n]) => n === 1 && !k.startsWith(APP + ">")).length} not from the app)`);
  const max = argv.includes("--zero") ? 0 : arg(argv, "--max-uses");
  if (max === null) return;
  const rows = [...uses].filter(([, n]) => n <= +max).sort((x, y) => x[1] - y[1] || x[0].localeCompare(y[0]));
  for (const [k, n] of rows) console.log(`${lpad(n, 4)}  ${k.replace(">", " -> ")}`);
}

// ---------- variants

function treeFeatures(sel, ours) {
  const out = run("cargo", ["tree", "-p", sel, "-e", "normal,build,dev", "--prefix", "none", "-f", "{p}|{f}"]);
  const feats = new Map(); // workspace crate (a path crate) -> enabled features
  for (const line of out.split("\n")) {
    const mt = line.match(/^(\S+) v\S+ (?:\(proc-macro\) )?\(([A-Za-z]:|\/)[^)]*\)(?: \(\*\))?\|(.*)$/);
    if (mt && ours.has(mt[1])) feats.set(mt[1], mt[3].replace(/\s*\(\*\)\s*$/, "").trim()); // the "(*)" marks a repeated node
  }
  return { feats };
}

function cmdVariants(argv) {
  const { graph } = load();
  const sels = [];
  for (let i = 0; i < argv.length; i++) if (argv[i] === "-p") sels.push(argv[++i]);
  if (!sels.length) sels.push(...DEFAULT_SELECTIONS);
  need(graph, sels);
  const app = treeFeatures(APP, graph).feats;
  const featSet = (s) => new Set(s.split(",").filter(Boolean));
  console.log(`baseline: -p ${APP}, ${app.size} workspace crates`);
  console.log(`${pad("selection", 22)}${lpad("our crates", 11)}${lpad("second time", 12)}  features that differ`);
  for (const sel of sels) {
    const { feats } = treeFeatures(sel, graph);
    const diff = new Map();
    for (const [c, f] of feats) {
      if (!app.has(c)) continue;
      const a = featSet(app.get(c)), b = featSet(f);
      const d = [...a].filter((x) => !b.has(x)).map((x) => `-${x}`).concat([...b].filter((x) => !a.has(x)).map((x) => `+${x}`));
      if (d.length) diff.set(c, d);
    }
    // tainted: differs, or depends (normal/build, inside the selection) on a tainted crate
    const memo = new Map();
    const tainted = (c) => {
      if (memo.has(c)) return memo.get(c);
      memo.set(c, false);
      let t = diff.has(c);
      for (const d of graph.get(c) ?? []) if (feats.has(d) && tainted(d)) t = true;
      memo.set(c, t);
      return t;
    };
    const second = [...feats.keys()].filter((c) => graph.has(c) && tainted(c));
    const text = [...diff].map(([c, d]) => `${c}[${d.join(" ")}]`).join("; ") || "-";
    console.log(`${pad("-p " + sel, 22)}${lpad(feats.size, 11)}${lpad(second.length, 12)}  ${text}`);
  }
}

// ---------- simulate

const PRESETS = {
  // D3 of the spec: runtime crates read mw_baked, only the app keeps mw_bake; every core `bake` feature becomes a
  // <core>_bake crate; thin edges (<= 1 use) cut.
  "d3-bake": {
    steps: [
      { op: "thin", max: 1 },
      { op: "crate", name: "mw_baked", deps: ["sf_bake", "sf_vfs", "sf_anim", "sf_nav", "sf_model"] },
      { op: "redirect", from: "mw_bake", to: "mw_baked", except: [APP] },
      ...Object.entries({
        sf_world: ["sf_bake", "sf_model"], sf_terrain: ["sf_bake", "sf_texture"], sf_controller: ["sf_model"],
        sf_physics: ["sf_bake", "sf_model", "sf_world", "sf_terrain"], sf_scene: ["sf_bake", "sf_model", "sf_terrain", "sf_world"],
        sf_lod: ["sf_bake"],
      }).map(([c, moves]) => ({ op: "extract", crate: c, name: `${c}_bake`, moves, users: [APP, "mw_bake", "sf_world_bevy", "sf_lod_bevy", "sf_terrain_bevy", "sf_surface_bevy", "mw_walkers_bevy", "mw_exterior_bevy"] })),
    ],
  },
};

function applyPlan(graph, uses, plan) {
  const g = clone(graph);
  for (const s of plan.steps) {
    switch (s.op) {
      case "thin":
        for (const [k, n] of uses) { const [a, b] = k.split(">"); if (a !== APP && n <= s.max) g.get(a)?.delete(b); }
        break;
      case "cut":
        for (const e of s.edges) { const [a, b] = e.split(">"); g.get(a)?.delete(b); }
        break;
      case "add":
        for (const e of s.edges) { const [a, b] = e.split(">"); (g.get(a) ?? g.set(a, new Set()).get(a)).add(b); }
        break;
      case "crate":
        g.set(s.name, new Set(s.deps));
        break;
      case "redirect":
        for (const [k, ds] of g) if (ds.has(s.from) && !(s.except ?? []).includes(k) && k !== s.to) { ds.delete(s.from); ds.add(s.to); }
        break;
      case "extract": {
        g.set(s.name, new Set([s.crate, ...s.moves]));
        for (const m of s.moves) g.get(s.crate).delete(m);
        for (const u of s.users) if (g.has(u) && u !== s.name) g.get(u).add(s.name);
        break;
      }
      case "flat": {
        const keep = new Set(s.keep ?? []);
        for (const [k, ds] of g) if (/_bevy$/.test(k)) for (const d of [...ds]) if (/_bevy$/.test(d) && !keep.has(d)) ds.delete(d);
        break;
      }
      default:
        throw new Error(`unknown plan op: ${s.op}`);
    }
  }
  for (const [k, ds] of g) for (const d of ds) if (!g.has(d)) throw new Error(`plan leaves ${k} depending on unknown crate ${d}`);
  return g;
}

function cmdSimulate(argv) {
  const { graph, dirs } = load();
  const uses = edgeUses(graph, dirs);
  let plan;
  const p = arg(argv, "--plan"), preset = arg(argv, "--preset"), thin = arg(argv, "--thin");
  if (p) plan = JSON.parse(p.trim().startsWith("{") || p.trim().startsWith("[") ? p : readFileSync(p, "utf8"));
  else if (preset) { plan = PRESETS[preset]; if (!plan) throw new Error(`unknown preset ${preset} (known: ${Object.keys(PRESETS).join(", ")})`); }
  else if (thin !== null) plan = { steps: [{ op: "thin", max: +thin }] };
  else throw new Error("simulate: give --plan, --preset or --thin");
  if (Array.isArray(plan)) plan = { steps: plan };
  const g1 = applyPlan(graph, uses, plan);
  const hot = (arg(argv, "--hot") ?? SPEC_HOT.join(",")).split(",").filter(Boolean);
  const a0 = analyse(graph), a1 = analyse(g1);
  console.log(`${pad("crate", 22)}${lpad("above", 6)}      ${lpad("depth", 6)}`);
  for (const h of hot) {
    const in0 = graph.has(h), in1 = g1.has(h);
    const f = (a, ok, fn) => (ok ? fn(a) : "-");
    console.log(`${pad(h, 22)}${lpad(f(a0, in0, (a) => a.above(h)), 6)} -> ${lpad(f(a1, in1, (a) => a.above(h)), 3)}${lpad(f(a0, in0, (a) => a.depth(h)), 6)} -> ${f(a1, in1, (a) => a.depth(h))}`);
  }
  for (const h of (arg(argv, "--chain") ?? "").split(",").filter(Boolean)) {
    need(g1, [h]);
    const pth = a1.path(h);
    console.log(`${h}: ` + pth.map((x, i) => (i ? `-(${uses.get(`${x}>${pth[i - 1]}`) ?? "new"})-> ${x}` : x)).join(" "));
  }
}

// ---------- size gate

// tunables: const (policy limit, owner 2026-12-13). Measured in bevyrrowind/docs/research/build-speed-2026-12-13.md:
// edit-then-test time scales with crate size, 5.5 s at 2.1k lines, 25-27 s at 27.7k, 41-52 s at 38.6k.
const MAX_CRATE_LINES = 12000;
const SIZE_BASELINE = "tools/crate-size-baseline.json";

function rsLines(dir) {
  let n = 0;
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    const p = resolve(dir, e.name);
    if (e.isDirectory()) n += rsLines(p);
    else if (e.name.endsWith(".rs")) n += readFileSync(p, "utf8").split("\n").length - (readFileSync(p, "utf8").endsWith("\n") ? 1 : 0);
  }
  return n;
}

function cmdSize(argv) {
  const check = argv.includes("--check"), update = argv.includes("--update-baseline");
  const meta = JSON.parse(run("cargo", ["metadata", "--format-version", "1", "--no-deps"]));
  const sizes = [];
  for (const p of meta.packages) {
    const dir = dirname(p.manifest_path);
    const rel = relative(ROOT, dir).replace(/\\/g, "/");
    if (p.name === "workspace-hack" || /(^|\/)(vendor|plugins)\//.test(rel + "/") || !existsSync(resolve(dir, "src"))) continue;
    sizes.push([p.name, rsLines(resolve(dir, "src"))]);
  }
  sizes.sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
  const path = resolve(ROOT, SIZE_BASELINE);
  const base = existsSync(path) ? JSON.parse(readFileSync(path, "utf8")) : { crates: {} };
  const cur = new Map(sizes);
  if (!check && !update) {
    for (const [n, l] of sizes) console.log(`${pad(n, 28)}${lpad(l, 7)}${l > MAX_CRATE_LINES ? `  over ${MAX_CRATE_LINES}` + (base.crates[n] ? ` (baseline ${base.crates[n].lines})` : "") : ""}`);
    return;
  }
  const allow = argv.indexOf("--allow-growth");
  const allowCrate = allow >= 0 ? argv[allow + 1] : null, allowWhy = allow >= 0 ? argv[allow + 2] : null;
  if (allow >= 0 && (!allowCrate || !allowWhy)) throw new Error('--allow-growth needs <crate> "<reason>"');
  if (check) {
    const bad = [];
    for (const [n, l] of sizes) {
      const b = base.crates[n]?.lines ?? MAX_CRATE_LINES;
      if (l > MAX_CRATE_LINES && l > b) bad.push(`${n}: ${l} lines, over the ${MAX_CRATE_LINES} limit${base.crates[n] ? ` and over its baseline ${b}` : ""}. Split it (superfargoth/docs/specs/crate-splits.md), or shrink it back.`);
    }
    if (bad.length) { console.error(bad.join("\n")); process.exit(1); }
    const fell = sizes.some(([n, l]) => l > MAX_CRATE_LINES && l < (base.crates[n]?.lines ?? Infinity)) || Object.keys(base.crates).some((n) => (cur.get(n) ?? 0) <= MAX_CRATE_LINES);
    console.log(`crate size ok: ${sizes.filter(([, l]) => l > MAX_CRATE_LINES).length} grandfathered crates over ${MAX_CRATE_LINES} lines.` + (fell ? " Sizes went down: run node tools/crate-graph.mjs size --update-baseline and commit it." : ""));
    return;
  }
  const out = { about: `Ratchet of 'node tools/crate-graph.mjs size --check': a crate over ${MAX_CRATE_LINES} lines of src/*.rs may only shrink. Rewrite with --update-baseline (lowers entries, drops crates under the limit; --allow-growth <crate> "<reason>" raises one).`, crates: {} };
  for (const [n, l] of sizes) {
    if (l <= MAX_CRATE_LINES) continue;
    const old = base.crates[n];
    if (!old) out.crates[n] = { lines: l };
    else if (l > old.lines && n !== allowCrate) { out.crates[n] = old; console.log(`${n}: ${l} > baseline ${old.lines}, kept (needs --allow-growth ${n} "<reason>")`); }
    else out.crates[n] = n === allowCrate && l > old.lines ? { lines: l, reason: allowWhy } : { ...old, lines: l };
  }
  if (allowCrate && !out.crates[allowCrate]) console.log(`${allowCrate}: not over the limit, nothing to allow`);
  writeFileSync(path, JSON.stringify(out, null, 1) + "\n");
  console.log(`wrote ${SIZE_BASELINE}: ${Object.keys(out.crates).length} crates`);
}

// ---------- main

const [cmd, ...rest] = process.argv.slice(2);
const cmds = { rank: cmdRank, chain: cmdChain, edges: cmdEdges, variants: cmdVariants, simulate: cmdSimulate, size: cmdSize };
if (!cmd || cmd === "--help" || cmd === "-h" || rest.includes("--help")) {
  console.log(HELP);
} else if (!cmds[cmd]) {
  console.error(`unknown command ${cmd}\n\n${HELP}`);
  process.exit(2);
} else {
  try {
    cmds[cmd](rest);
  } catch (e) {
    console.error(`crate-graph ${cmd}: ${e.message}`);
    process.exit(1);
  }
}
