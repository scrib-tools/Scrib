#!/usr/bin/env node
// tunables-catalog.mjs: every tunable declared in the game's crates is in the game's catalog, so `bevyrrowind tunables
// --md`, the person's `my-tunables` folder and `--set` checks know it (spec superfargoth/docs/specs/tunables.md
// "Self-documentation"). A sibling of tunables-census.mjs, which finds values that are not declared at all.
// Node >= 18, no dependencies, no build. Run from anywhere:
//
//   node tools/tunables-catalog.mjs --check       fail (exit 1) for each declared tunable no catalogued list holds, with its
//                                                 file:line and the line to add, and for each list it cannot follow
//   node tools/tunables-catalog.mjs --self-test   the check on made-up crates, passing and failing ones
//   node tools/tunables-catalog.mjs --list        the catalogued names, sorted (`bevyrrowind tunables --json` has the same)
//
// How: a small reader of Rust, no line patterns. It follows `mod` from each crate's root, expands `macro_rules!`, and
// evaluates `CATALOG` (`mw_devtools_bevy/src/perf/tunables.rs`) and `live_switches::LIVE`, the two lists `catalog_defs`
// chains, through `use`, `pub use` (globs, renames), slices, arrays, struct fields and indexes. Declared = every
// `def!(..)` and `sf_tunables::Def::new(..)` left after expansion, wherever it stands. The two are compared by name (the
// store has one namespace; a game's copy of a def carries the framework's name). An entry it cannot evaluate is an error.
//
// Declared at run time: a `Spec` / console `VarSpec` built in code is a tunable no list can hold, so it fails too. Declare
// it with `def!` and hand its `.spec()` to the console, or opt out.
//
// `mw_exterior_bevy` depends on that crate, so its tunables stand in its own `quality_presets::CATALOG`, read the same way.
// `start_store` (the folder, `tunables --my`) registers it; the index (`--md`, `--json`) does not have those.
//
// Opt-out, at the declaration (its line, or the comment above it): `// tunables: not in the catalog (reason)`. One above a
// table or a macro call covers what that declares. An opt-out of a tunable that is in the catalog is an error.
//
// Not looked at, on purpose:
//   - test code: a `cfg` that is false without `test`, the files only such a `mod` reaches, and `tests/`, `examples/`,
//     `benches/` (no `mod` reaches them): their tunables are fixtures with made-up names;
//   - crates the game does not link (`sf_sample`, `mw_testkit`): the closure of `bevyrrowind/apps/bevyrrowind`
//     over the manifests' normal and optional dependencies decides, not a list here. The sample game registers its own
//     `TUNABLES`; in this game's catalog they would be settings that do nothing. The day the game links one, it counts;
//   - vendored crates (`*/vendor`, `superfargoth/plugins`): not workspace members, and they declare none.
// Cannot see: a declaration made by a procedural macro, and whether a catalogued tunable is registered or read.

import { readFileSync, readdirSync, existsSync } from "node:fs";
import { dirname, join, posix } from "node:path";
import { fileURLToPath } from "node:url";

const APP = "bevyrrowind/apps/bevyrrowind";
const CATALOG = { crate: "mw_devtools_bevy", path: ["perf", "tunables", "CATALOG"] };
const LIVE = { crate: "mw_devtools_bevy", path: ["live_switches", "LIVE"] };
// The crate above the catalog's: `mw_devtools_bevy` cannot name its tunables, `quality_presets::start_store` adds this list.
const ABOVE = { crate: "mw_exterior_bevy", path: ["quality_presets", "CATALOG"] };
const CORE = "sf_tunables"; // `def!`, `Def`, `Spec`
const OPT_OUT = /^\/\/[/!]?\s*tunables:\s*not in the catalog\b\s*(?:\(([^)]*)\))?/;

// ---- Rust, read into token trees ------------------------------------------------------------------------------
// A token is { t: "id" | "num" | "str" | "chr" | "life" | "p", v, line }; a group { t: "g", v: "(" | "[" | "{", kids, line }.

const LEX = /(\s+)|(\/\/[^\n]*)|(\/\*)|((?:br|cr|r)(#*)"[^]*?"\5(?!#))|([bc]?"(?:\\[^]|[^"\\])*")|(b?'(?:\\(?:u\{[^}]*\}|x[0-9a-fA-F]{2}|.)|[^'\\\n])')|('[A-Za-z_]\w*)|(\d[\d_]*(?:\.(?![.A-Za-z_])[\d_]*)?(?:[eE][+-]?[\d_]+)?\w*)|((?:r#)?[A-Za-z_\u0080-\uffff][\w\u0080-\uffff]*)|(::|=>|->|\.\.=?|[^])/y;

function lex(text) {
  const root = { kids: [] }, stack = [root], comments = new Map();
  let line = 1, at = 0;
  const put = (t, v) => stack[stack.length - 1].kids.push({ t, v, line });
  while (at < text.length) {
    LEX.lastIndex = at;
    const m = LEX.exec(text);
    at = LEX.lastIndex;
    if (m[2]) comments.set(line, m[2]);
    else if (m[3]) {
      for (let d = 1; d && at < text.length; at++) {
        if (text.startsWith("/*", at)) { d++; at++; } else if (text.startsWith("*/", at)) { d--; at++; } else if (text[at] === "\n") line++;
      }
      continue;
    } else if (m[4]) put("str", m[4].slice(m[4].indexOf('"') + 1, m[4].lastIndexOf('"')));
    else if (m[6]) put("str", m[6].slice(m[6].indexOf('"') + 1, -1));
    else if (m[7]) put("chr", m[7]);
    else if (m[8]) put("life", m[8]);
    else if (m[9]) put("num", m[9]);
    else if (m[10]) put("id", m[10].replace(/^r#/, ""));
    else if (m[11]) {
      const c = m[11];
      if ("([{".includes(c)) {
        const g = { t: "g", v: c, kids: [], line };
        stack[stack.length - 1].kids.push(g);
        stack.push(g);
      } else if (")]}".includes(c)) {
        if (stack.length === 1) throw new Error(`line ${line}: unbalanced ${c}`);
        stack.pop();
      } else put("p", c);
    }
    for (let i = m[0].indexOf("\n"); i >= 0; i = m[0].indexOf("\n", i + 1)) line++;
  }
  if (stack.length !== 1) throw new Error("unbalanced brackets");
  return { trees: root.kids, comments };
}

const is = (t, v) => !!t && t.v === v && (t.t === "id" || t.t === "p");
const group = (t, v) => !!t && t.t === "g" && (!v || t.v === v);
const show = (ts) => ts.map((t) => (t.t === "g" ? `${t.v}${show(t.kids)}${{ "(": ")", "[": "]", "{": "}" }[t.v]}` : t.t === "str" ? `"${t.v}"` : t.v)).join(" ");
const brief = (ts) => { const s = show(ts); return s.length > 80 ? `${s.slice(0, 77)}...` : s; };

/** Splits at a top-level separator; an empty tail (trailing comma) is dropped. */
function split(ts, sep) {
  const out = [[]];
  let angle = 0;
  ts.forEach((t, i) => {
    if (is(t, "<") && (angle || is(ts[i - 1], "::"))) angle++;
    else if (is(t, ">") && angle) angle--;
    if (!angle && is(t, sep)) out.push([]); else out[out.length - 1].push(t);
  });
  if (!out[out.length - 1].length) out.pop();
  return out;
}

/** A `cfg` predicate with `test` off: true, false, or null (a feature or a platform decides). */
function cfg(ts) {
  if (is(ts[0], "test") && ts.length === 1) return false;
  if (!group(ts[1], "(")) return null;
  const parts = split(ts[1].kids, ",").map(cfg);
  if (is(ts[0], "not")) return parts[0] === null ? null : !parts[0];
  if (is(ts[0], "all")) return parts.includes(false) ? false : parts.includes(null) ? null : true;
  if (is(ts[0], "any")) return parts.includes(true) ? true : parts.includes(null) ? null : false;
  return null;
}
const cfgOff = (attr) => is(attr.kids[0], "cfg") && group(attr.kids[1], "(") && cfg(attr.kids[1].kids) === false;

/** Drops what `#[cfg(test)]` marks: items, statements, fields, at any depth. */
function stripTests(ts) {
  const out = [];
  for (let i = 0; i < ts.length; i++) {
    if (is(ts[i], "#") && group(ts[i + 1], "[") && cfgOff(ts[i + 1])) {
      i += 2;
      while (is(ts[i], "#") && group(ts[i + 1], "[")) i += 2;
      let k = i;
      while (is(ts[k], "pub") || group(ts[k], "(") || is(ts[k], "unsafe") || is(ts[k], "async")) k++;
      const word = ts[k]?.t === "id" ? ts[k].v : "";
      const toSemi = /^(use|static|type|let)$/.test(word) || (word === "const" && !is(ts[k + 1], "fn"));
      const isItem = /^(const|fn|impl|struct|enum|trait|mod|extern|macro_rules|union)$/.test(word);
      for (; i < ts.length; i++) {
        if (is(ts[i], ";") || (!toSemi && !isItem && is(ts[i], ","))) break;
        if (!toSemi && group(ts[i], "{")) break;
      }
      if (group(ts[i], "{") && is(ts[i + 1], ";")) i++;
      continue;
    }
    out.push(group(ts[i]) ? { ...ts[i], kids: stripTests(ts[i].kids) } : ts[i]);
  }
  return out;
}

// ---- macro_rules! ---------------------------------------------------------------------------------------------

/** The end of a fragment that starts at `i`, or -1. */
function fragment(kind, ts, i) {
  const t = ts[i];
  if (kind === "vis") return is(t, "pub") ? (group(ts[i + 1], "(") ? i + 2 : i + 1) : i;
  if (!t) return -1;
  if (kind === "tt") return i + 1;
  if (kind === "ident") return t.t === "id" ? i + 1 : -1;
  if (kind === "lifetime") return t.t === "life" ? i + 1 : -1;
  if (kind === "block") return group(t, "{") ? i + 1 : -1;
  if (kind === "literal") {
    if (is(t, "-") && ts[i + 1]?.t === "num") return i + 2;
    return ["num", "str", "chr"].includes(t.t) || is(t, "true") || is(t, "false") ? i + 1 : -1;
  }
  if (!["expr", "ty", "path", "meta", "expr_2021"].includes(kind)) throw new Error(`fragment $_:${kind} is not supported`);
  let k = i, angle = 0;
  for (; k < ts.length; k++) {
    if (is(ts[k], "<") && (kind !== "expr" || angle || is(ts[k - 1], "::"))) angle++;
    else if (is(ts[k], ">") && angle) angle--;
    else if (!angle && [",", ";", "=>"].some((s) => is(ts[k], s))) break;
    else if (!angle && (kind === "ty" || kind === "path") && (is(ts[k], "=") || group(ts[k], "{"))) break;
  }
  return k > i ? k : -1;
}

/** Reads `$name:kind`, `$( .. ) sep op` and plain tokens of a pattern or a body. */
function pieces(ts, pattern) {
  const out = [];
  for (let i = 0; i < ts.length; i++) {
    if (is(ts[i], "$") && group(ts[i + 1], "(")) {
      const sub = pieces(ts[i + 1].kids, pattern);
      let k = i + 2, sep = null;
      if (!["*", "+", "?"].some((o) => is(ts[k], o))) sep = ts[k++];
      out.push({ rep: sub, sep, op: ts[k].v });
      i = k;
    } else if (is(ts[i], "$") && ts[i + 1]?.t === "id") {
      if (pattern) { out.push({ bind: ts[i + 1].v, kind: ts[i + 3].v }); i += 3; } else { out.push({ use: ts[i + 1].v }); i += 1; }
    } else if (group(ts[i])) out.push({ group: ts[i], sub: pieces(ts[i].kids, pattern) });
    else out.push({ tok: ts[i] });
  }
  return out;
}
const binds = (ps) => ps.flatMap((p) => (p.bind ? [p.bind] : p.rep ? binds(p.rep) : p.group ? binds(p.sub) : []));
const uses = (ps) => ps.flatMap((p) => (p.use ? [p.use] : p.rep ? uses(p.rep) : p.group ? uses(p.sub) : []));

/** Matches pieces from token `i`; returns the end and fills `env`, or -1. */
function match(ps, ts, i, env) {
  for (const p of ps) {
    if (p.bind) {
      const end = fragment(p.kind, ts, i);
      if (end < 0) return -1;
      env[p.bind] = { ts: ts.slice(i, end) };
      i = end;
    } else if (p.rep) {
      const rounds = [];
      for (;;) {
        let from = i;
        if (rounds.length && p.sep) { if (!ts[i] || ts[i].v !== p.sep.v) break; from = i + 1; }
        const e = {}, end = match(p.rep, ts, from, e);
        if (end < 0 || end === from) break;
        rounds.push(e);
        i = end;
        if (p.op === "?") break;
      }
      if (p.op === "+" && !rounds.length) return -1;
      for (const name of binds(p.rep)) env[name] = { reps: rounds.map((e) => e[name]) };
    } else if (p.group) {
      if (!group(ts[i], p.group.v) || match(p.sub, ts[i].kids, 0, env) !== ts[i].kids.length) return -1;
      i++;
    } else {
      if (!ts[i] || ts[i].t !== p.tok.t || ts[i].v !== p.tok.v) return -1;
      i++;
    }
  }
  return i;
}

function write(ps, env, line, home) {
  return ps.flatMap((p) => {
    if (p.use === "crate") return [{ t: "id", v: "$crate", line, home }];
    if (p.use) {
      if (!env[p.use]?.ts) throw new Error(`$${p.use} is not bound here`);
      return env[p.use].ts;
    }
    if (p.rep) {
      const names = uses(p.rep).filter((n) => env[n]?.reps);
      const n = Math.max(0, ...names.map((x) => env[x].reps.length));
      return Array.from({ length: n }, (_, k) => {
        const e = { ...env };
        for (const x of names) e[x] = env[x].reps[k];
        const body = write(p.rep, e, line, home);
        return k && p.sep ? [{ ...p.sep, line }, ...body] : body;
      }).flat();
    }
    if (p.group) return [{ ...p.group, line, kids: write(p.sub, env, line, home) }];
    return [{ ...p.tok, line }];
  });
}

function expand(macro, args, line) {
  for (const rule of macro.rules) {
    const env = {};
    if (match(rule.pattern, args, 0, env) === args.length) return write(rule.body, env, line, macro.mod.root);
  }
  throw new Error(`no rule of macro ${macro.name}! takes (${brief(args)})`);
}

function macroRules(name, body, mod) {
  const rules = split(body, ";").map((r) => {
    const arrow = r.findIndex((t) => is(t, "=>"));
    if (arrow !== 1 || !group(r[0]) || !group(r[2])) throw new Error(`macro ${name}!: a rule this script cannot read`);
    return { pattern: pieces(r[0].kids, true), body: pieces(r[2].kids, false), raw: r[2].kids };
  });
  return { kind: "macro", name, mod, rules };
}

// ---- manifests ------------------------------------------------------------------------------------------------

/** The bits of a Cargo.toml this needs: the package's name and its normal, optional and per-target dependencies. */
function manifest(text) {
  const out = { name: "", lib: null, deps: {} };
  let section = "";
  for (const raw of text.split(/\r?\n/)) {
    const l = raw.replace(/^\s+|\s+$/g, "");
    const head = /^\[+\s*([^\]]+?)\s*\]+/.exec(l);
    if (head) {
      section = head[1];
      const one = /^(?:target\..+\.)?dependencies\.([\w-]+)$/.exec(section);
      if (one) out.deps[one[1]] ??= one[1];
      continue;
    }
    const kv = /^([\w-]+)((?:\.[\w-]+)*)\s*=\s*(.*)$/.exec(l);
    if (!kv) continue;
    const renamed = /\bpackage\s*=\s*"([^"]+)"/.exec(l)?.[1];
    if (section === "package" && kv[1] === "name") out.name = /"([^"]+)"/.exec(kv[3])[1];
    else if (section === "lib" && kv[1] === "path") out.lib = /"([^"]+)"/.exec(kv[3])[1];
    else if (/^(target\..+\.)?dependencies$/.test(section) || section === "workspace.dependencies") out.deps[kv[1]] = renamed ?? out.deps[kv[1]] ?? kv[1];
    else {
      const one = /^(?:target\..+\.)?dependencies\.([\w-]+)$/.exec(section);
      if (one && kv[1] === "package") out.deps[one[1]] = /"([^"]+)"/.exec(kv[3])[1];
    }
  }
  return out;
}

// ---- the check ------------------------------------------------------------------------------------------------

/** `read(path)` gives a file's text or null; `dirs` are the workspace's crate folders. */
function analyse(read, dirs) {
  const errors = [];
  const error = (where, text) => errors.push(`${where}: ${text}`);
  const under = (name) => name.replace(/-/g, "_");

  // The crates the game links.
  const workspace = manifest(read("Cargo.toml") ?? "").deps;
  const crates = new Map();
  for (const dir of dirs) {
    const text = read(`${dir}/Cargo.toml`);
    if (text !== null) { const m = manifest(text); crates.set(m.name, { ...m, dir }); }
  }
  const linked = new Map();
  (function link(name) {
    const c = crates.get(name);
    if (!c || linked.has(name)) return;
    linked.set(name, c);
    c.externs = {};
    for (const [alias, own] of Object.entries(c.deps)) {
      const real = own !== alias ? own : workspace[alias] ?? alias;
      if (crates.has(real)) { c.externs[under(alias)] = real; link(real); }
    }
  })([...crates.values()].find((c) => c.dir === APP)?.name);
  if (!linked.size) error(APP, "the game's crate is not there");

  // Modules: { crate, root, parent, name, file, items: name -> [{kind, ..}], globs, loose: [{ts, line}] }.
  const roots = new Map(), files = new Map(), modules = [], exported = new Map();
  const newModule = (crate, parent, name, file) => {
    const m = { id: modules.length, crate, parent, name, file, items: new Map(), globs: [], loose: [], known: new Map() };
    m.root = parent ? parent.root : m;
    modules.push(m);
    return m;
  };
  const add = (mod, name, item) => { if (!mod.items.has(name)) mod.items.set(name, []); mod.items.get(name).push(item); };
  const pathOf = (mod) => (mod.parent ? [...pathOf(mod.parent), mod.name] : [under(mod.crate.name)]);

  function loadFile(mod, file, dir) {
    const text = read(file);
    if (text === null) return false;
    let tree;
    try { tree = lex(text); } catch (e) { error(file, `cannot read it: ${e.message}`); return true; }
    files.set(file, { comments: tree.comments, lines: text.split("\n") });
    const ts = tree.trees;
    for (let i = 0; is(ts[i], "#") && is(ts[i + 1], "!") && group(ts[i + 2]); i += 3) if (cfgOff(ts[i + 2])) return true;
    readItems(stripTests(ts), mod, dir);
    return true;
  }

  function readUse(ts, mod, prefix) {
    const path = [...prefix];
    for (let i = 0; i < ts.length; i++) {
      const t = ts[i];
      if (is(t, "::")) continue;
      if (group(t, "{")) { for (const part of split(t.kids, ",")) readUse(part, mod, path); return; }
      if (is(t, "*")) { mod.globs.push(path); return; }
      if (is(path[path.length - 1], "self") && path.length > 1) path.pop();
      if (is(t, "as")) { if (!is(ts[i + 1], "_")) add(mod, ts[i + 1].v, { kind: "use", path, mod }); return; }
      path.push(t);
    }
    if (is(path[path.length - 1], "self") && path.length > 1) path.pop();
    if (path.length) add(mod, path[path.length - 1].v, { kind: "use", path, mod });
  }

  function readItems(ts, mod, dir) {
    for (let i = 0; i < ts.length;) {
      const line = ts[i].line;
      const attrs = [];
      while (is(ts[i], "#")) { const k = is(ts[i + 1], "!") ? 2 : 1; attrs.push(ts[i + k]); i += k + 1; }
      const start = i;
      if (is(ts[i], "pub")) { i++; if (group(ts[i], "(")) i++; }
      const t = ts[i];
      if (!t) break;
      const to = (stop) => { while (i < ts.length && !stop(ts[i])) i++; return i++; };
      if (is(t, "mod") && ts[i + 1]?.t === "id") {
        const name = ts[i + 1].v, body = ts[i + 2];
        i += 3;
        const at = attrs.find((a) => is(a.kids[0], "path"))?.kids[2]?.v;
        const sub = newModule(mod.crate, mod, name, mod.file);
        add(mod, name, { kind: "mod", mod: sub });
        if (group(body, "{")) { readItems(body.kids, sub, `${dir}/${name}`); continue; }
        const tries = at ? [posix.join(posix.dirname(mod.file), at)] : [`${dir}/${name}.rs`, `${dir}/${name}/mod.rs`];
        const found = tries.some((f) => {
          sub.file = f;
          return loadFile(sub, f, /(^|\/)mod\.rs$/.test(f) || at ? posix.dirname(f) : f.replace(/\.rs$/, ""));
        });
        if (!found) error(`${mod.file}:${line}`, `module ${name}: no file ${tries.join(" or ")}`);
      } else if (is(t, "use")) {
        const from = i + 1, end = to((x) => is(x, ";"));
        readUse(ts.slice(from, end), mod, []);
      } else if ((is(t, "const") || is(t, "static")) && !is(ts[i + 1], "fn") && !is(ts[i + 1], "unsafe") && !is(ts[i + 1], "extern")) {
        const from = i, end = to((x) => is(x, ";")), body = ts.slice(from + 1, end).filter((x, k) => k || !is(x, "mut"));
        let eq = 2, angle = 0;
        for (; eq < body.length; eq++) { if (is(body[eq], "<")) angle++; else if (is(body[eq], ">")) angle--; else if (is(body[eq], "=") && !angle) break; }
        const item = { kind: "value", name: body[0].v, type: body.slice(2, eq), expr: body.slice(eq + 1), mod, line };
        add(mod, item.name, item);
        mod.loose.push({ ts: item.expr, line });
      } else if (is(t, "macro_rules") && is(ts[i + 1], "!")) {
        const name = ts[i + 2].v;
        try {
          const m = macroRules(name, ts[i + 3].kids, mod);
          add(mod, name, m);
          (mod.root.macros ??= new Map()).set(name, m);
          if (attrs.some((a) => is(a.kids[0], "macro_export"))) exported.set(`${mod.crate.name} ${name}`, m);
        } catch (e) { error(`${mod.file}:${line}`, e.message); }
        i += 4;
      } else {
        // A macro call as an item, else anything with a body or a `;`.
        let k = i;
        while (ts[k]?.t === "id" && is(ts[k + 1], "::")) k += 2;
        if (ts[k]?.t === "id" && is(ts[k + 1], "!") && group(ts[k + 2])) {
          mod.loose.push({ ts: ts.slice(i, k + 3), line, item: true, dir });
          i = k + 3;
          if (is(ts[i], ";")) i++;
          continue;
        }
        const name = ts[i + 1]?.v;
        if (["struct", "enum", "union", "trait", "type"].some((w) => is(t, w))) add(mod, name, { kind: "type", name, mod });
        const end = to((x) => is(x, ";") || group(x, "{"));
        mod.loose.push({ ts: ts.slice(start, end + 1), line });
      }
    }
  }

  const own = (c, file) => {
    const root = newModule(c, null, "", file);
    return loadFile(root, file, posix.dirname(file)) ? root : null;
  };
  for (const [name, c] of linked) {
    const lib = own(c, `${c.dir}/${c.lib ?? "src/lib.rs"}`);
    if (lib) roots.set(name, lib);
    if (c.dir === APP) own(c, `${c.dir}/src/main.rs`);
  }

  // Once macro calls have added their items, what a name means is remembered.
  let settled = false;

  // Names. `find` gives every item a path can mean (a module and a const may share a name).
  function lookup(mod, name, seen) {
    const whole = !seen.size;
    if (whole && mod.known.has(name)) return mod.known.get(name);
    const key = `${mod.id} ${name}`;
    if (seen.has(key)) return [];
    seen.add(key);
    const out = [];
    for (const item of mod.items.get(name) ?? []) out.push(...(item.kind === "use" ? find(mod, item.path, seen) : [item]));
    if (!out.length) for (const m of globsOf(mod)) out.push(...lookup(m, name, seen));
    if (whole && settled) mod.known.set(name, out);
    return out;
  }
  /** The modules a module's `use x::*` lead to; found once. */
  function globsOf(mod) {
    if (mod.opened) return mod.opened;
    mod.opened = []; // what a glob's own path meets of this module's globs: nothing yet
    const found = mod.globs.flatMap((g) => find(mod, g)).filter((x) => x.kind === "mod").map((x) => x.mod);
    if (settled) mod.opened = found; else delete mod.opened;
    return found;
  }
  function find(mod, path, seen = new Set()) {
    let at = null, i = 0;
    const first = path[0];
    if (first.v === "$crate") at = first.home;
    else if (is(first, "crate")) at = mod.root;
    else if (is(first, "self")) at = mod;
    else if (is(first, "super")) { at = mod.parent; while (is(path[i + 1], "super")) { at = at?.parent; i++; } }
    if (at === undefined || (is(first, "super") && !at)) return [];
    let now = at ? [{ kind: "mod", mod: at }] : lookup(mod, first.v, seen);
    if (!at && !now.some((x) => x.kind === "mod")) {
      const dep = mod.crate.externs[first.v] ?? (first.v === under(mod.crate.name) ? mod.crate.name : null);
      if (dep && roots.has(dep)) now = [...now, { kind: "mod", mod: roots.get(dep) }];
    }
    for (i++; i < path.length; i++) {
      const name = path[i].v;
      now = now.filter((x) => x.kind === "mod").flatMap((x) => {
        const m = exported.get(`${x.mod.crate.name} ${name}`);
        const got = lookup(x.mod, name, new Set(seen));
        return m && x.mod === x.mod.root && !got.includes(m) ? [...got, m] : got;
      });
    }
    return now;
  }
  function findMacro(mod, path) {
    const hit = find(mod, path).find((x) => x.kind === "macro");
    if (hit || path.length > 1) return hit;
    // `macro_rules!` is in scope in the modules below it; `#[macro_use]` lends a module's to its parent.
    for (let m = mod.parent; m; m = m.parent) { const up = m.items.get(path[0].v)?.find((x) => x.kind === "macro"); if (up) return up; }
    return mod.root.macros?.get(path[0].v);
  }
  /** Is `path` the core's type of that name? One that leads nowhere (a `use` in a function) counts as it. */
  const isCore = (mod, path, type) => {
    const hits = find(mod, path).filter((x) => x.kind === "type");
    return hits.length ? hits.some((x) => x.mod.crate.name === CORE && x.name === type) : path[path.length - 1].v === type;
  };
  /** Would expanding this macro show a declaration? */
  const declares = (m) => {
    if (m.declares !== undefined) return m.declares;
    m.declares = false;
    const any = (ts) => ts.some((t, i) => (group(t) ? any(t.kids) : t.t === "id" && (["def", "Def", "Spec", "VarSpec", "const", "static"].includes(t.v)
      || (is(ts[i + 1], "!") && t.v !== m.name && (findMacro(m.mod, [t]) ? declares(findMacro(m.mod, [t])) : false)))));
    return (m.declares = m.rules.some((r) => any(r.raw)));
  };

  // A path at token `i`: [segments, next index]; generics (`::<..>`) are skipped.
  function readPath(ts, i) {
    const path = [];
    if (is(ts[i], "::")) i++;
    while (ts[i]?.t === "id") {
      path.push(ts[i++]);
      if (!is(ts[i], "::")) break;
      if (is(ts[i + 1], "<")) {
        let d = 0; i++;
        do { if (is(ts[i], "<")) d++; else if (is(ts[i], ">")) d--; i++; } while (d && i < ts.length);
        if (!is(ts[i], "::")) break;
      }
      i++;
    }
    return [path, i];
  }

  function text(ts, mod) {
    if (ts.length === 1 && ts[0].t === "str") return ts[0].v;
    if (is(ts[0], "concat") && is(ts[1], "!") && group(ts[2]) && ts.length === 3) {
      const parts = split(ts[2].kids, ",").map((p) => (p.length === 1 && p[0].t === "num" ? p[0].v : text(p, mod)));
      return parts.includes(null) ? null : parts.join("");
    }
    const [path, end] = readPath(ts, 0);
    const item = path.length && end === ts.length ? find(mod, path).find((x) => x.kind === "value") : null;
    return item ? text(item.expr, item.mod) : null;
  }

  /** A declaration that starts at `i`: { name, line, end }, or null. `name` null: it cannot be read. */
  function declaration(ts, i, mod) {
    if (ts[i].t !== "id" || is(ts[i - 1], "::")) return null;
    const [path, end] = readPath(ts, i);
    const last = path[path.length - 1]?.v, args = ts[end];
    if (last === "def" && is(args, "!") && group(ts[end + 1])) {
      const m = findMacro(mod, path);
      if (m && m.mod.crate.name !== CORE) return null;
      return { name: ts[end + 1].kids.find((t) => t.t === "str")?.v ?? null, line: ts[i].line, end: end + 2 };
    }
    if (last === "new" && path.length > 1 && group(args, "(") && isCore(mod, path.slice(0, -1), "Def")) {
      return { name: text(split(args.kids, ",")[0] ?? [], mod), line: ts[i].line, end: end + 1 };
    }
    return null;
  }

  // Every declaration of the linked crates.
  const declared = [], runtime = [];
  function scan(ts, mod, line) {
    for (let i = 0; i < ts.length; i++) {
      const t = ts[i];
      if (group(t)) { scan(t.kids, mod, line); continue; }
      if (t.t !== "id" || is(ts[i - 1], "::")) continue;
      const d = declaration(ts, i, mod);
      if (d) {
        declared.push({ ...d, item: line, mod });
        if (d.name === null) error(`${mod.file}:${d.line}`, `a tunable whose name this script cannot read (${brief(ts.slice(i, d.end))}): give it as a literal or \`concat!\``);
        i = d.end - 1;
        continue;
      }
      const [path, end] = readPath(ts, i);
      if (is(ts[end], "!") && group(ts[end + 1])) {
        const args = ts[end + 1];
        if (is(path[0], "include") && /\.rs$/.test(args.kids[0]?.v ?? "")) error(`${mod.file}:${t.line}`, "include! of Rust: its tunables cannot be seen; use `mod`");
        const m = findMacro(mod, path);
        if (m && declares(m)) {
          try { scan(expand(m, args.kids, t.line), mod, line); } catch (e) { error(`${mod.file}:${t.line}`, e.message); }
        } else scan(args.kids, mod, line);
        i = end + 1;
      } else if (path.length > 1 && group(ts[end], "(") && ["Spec", "VarSpec"].includes(path[path.length - 2].v)
        && ![CORE, "sf_console"].includes(mod.crate.name) && isCore(mod, path.slice(0, -1), "Spec")) {
        runtime.push({ name: text(split(ts[end].kids, ",")[0] ?? [], mod) ?? `(${brief(split(ts[end].kids, ",")[0] ?? [])})`, line: t.line, item: line, mod });
        scan(ts[end].kids, mod, line);
        i = end;
      } else i = Math.max(i, end - 1);
    }
  }
  // Items a macro call makes first: a list may name them.
  for (let k = 0; k < modules.length; k++) {
    const mod = modules[k];
    for (let j = 0; j < mod.loose.length; j++) {
      const l = mod.loose[j];
      if (!l.item) continue;
      const [path, end] = readPath(l.ts, 0), m = findMacro(mod, path);
      if (!m || !declares(m)) continue;
      try { readItems(expand(m, l.ts[end + 1].kids, l.line), mod, l.dir); l.ts = []; } catch (e) { error(`${mod.file}:${l.line}`, e.message); l.ts = []; }
    }
  }
  settled = true;
  for (const mod of modules) for (const l of mod.loose) scan(l.ts, mod, l.line);

  // The value of an expression, as far as lists of tunables go: def, list, tuple, struct, or an unknown with the reason.
  const unknown = (ts, mod, why) => ({ k: "unknown", why: `${mod.file}:${ts[0]?.line ?? "?"}: ${why ?? "cannot follow"} \`${brief(ts)}\`` });
  function valueOf(item) {
    if (item.value) return item.value;
    if (item.busy) return unknown(item.expr, item.mod, "a list that holds itself");
    item.busy = true;
    item.value = evaluate(item.expr, item.mod);
    item.busy = false;
    return item.value;
  }
  function evaluate(all, mod) {
    let ts = all;
    while (is(ts[0], "&") || is(ts[0], "*")) ts = ts.slice(1);
    const as = ts.findIndex((t) => is(t, "as"));
    if (as > 0) ts = ts.slice(0, as);
    const t = ts[0];
    if (!t) return unknown(all, mod);
    let v, i = 1;
    const d = t.t === "id" ? declaration(ts, 0, mod) : null;
    if (d) { v = { k: "def", name: d.name }; i = d.end; }
    else if (t.t === "str") v = { k: "text" };
    else if (group(t, "[")) {
      if (t.kids.some((x) => is(x, ";"))) return unknown(ts, mod);
      v = { k: "list", of: split(t.kids, ",").map((e) => evaluate(e, mod)) };
    } else if (group(t, "(")) {
      const parts = split(t.kids, ",");
      v = parts.length === 1 && !is(t.kids[t.kids.length - 1], ",") ? evaluate(parts[0], mod) : { k: "tuple", of: parts.map((e) => evaluate(e, mod)) };
    } else if (t.t === "id") {
      const [path, end] = readPath(ts, 0);
      i = end;
      if (is(ts[i], "!") && group(ts[i + 1])) {
        const m = findMacro(mod, path);
        if (!m) return unknown(ts, mod);
        try { v = evaluate(expand(m, ts[i + 1].kids, t.line), mod); } catch (e) { return unknown(ts, mod, e.message); }
        i += 2;
      } else if (group(ts[i], "{")) {
        const fields = {};
        for (const f of split(ts[i].kids, ",")) fields[f[0].v] = is(f[1], ":") ? () => evaluate(f.slice(2), mod) : () => evaluate(f, mod);
        v = { k: "struct", fields };
        i++;
      } else if (group(ts[i], "(")) {
        // `gp(def!(..).range(..))`: a function that finishes a def. The def is its argument.
        const defs = split(ts[i].kids, ",").map((e) => evaluate(e, mod)).filter((x) => x.k === "def");
        if (defs.length !== 1) return unknown(ts, mod);
        v = defs[0];
        i++;
      } else {
        const items = find(mod, path).filter((x) => x.kind === "value");
        if (!items.length) return unknown(ts, mod);
        const values = items.map(valueOf);
        // The same name under two `cfg`s: both count.
        v = values.length > 1 && values.every((x) => x.k === "list") ? { k: "list", of: values.flatMap((x) => x.of) } : values[0];
      }
    } else return unknown(ts, mod);
    while (i < ts.length) {
      if (is(ts[i], ".") && group(ts[i + 2], "(")) {
        // A method in a list of tunables builds on the def before it (`.range(..)`); anything else would not compile there.
        if (v.k !== "def" && !(v.k === "list" && is(ts[i + 1], "as_slice"))) return unknown(ts, mod);
        i += 3;
      } else if (is(ts[i], ".") && ts[i + 1]) {
        const f = v.k === "struct" ? v.fields[ts[i + 1].v] : v.k === "tuple" ? () => v.of[+ts[i + 1].v] : null;
        v = f?.();
        if (!v) return unknown(ts, mod);
        i += 2;
      } else if (group(ts[i], "[")) {
        const n = ts[i].kids;
        v = v.k === "list" && n.length === 1 && n[0].t === "num" ? v.of[+n[0].v.replace(/_|usize/g, "")] : null;
        if (!v) return unknown(ts, mod);
        i++;
      } else return unknown(ts, mod);
    }
    return v;
  }

  // The catalog.
  const catalogued = new Set(), heldAt = new Map();
  const place = (root) => {
    const mod = roots.get(root.crate);
    return mod ? find(mod, [{ t: "id", v: "crate" }, ...root.path.map((v) => ({ t: "id", v }))]).find((x) => x.kind === "value") : null;
  };
  const collect = (v, where) => {
    if (v?.k === "def") {
      if (v.name === null) return;
      catalogued.add(v.name);
      heldAt.set(v.name, (heldAt.get(v.name) ?? new Set()).add(where.startsWith(`${above?.mod.file}: `)));
    } else error(where, `the catalog cannot be followed here: ${v?.why ?? "not a tunable"}`);
  };
  const catalog = place(CATALOG), live = place(LIVE), above = place(ABOVE);
  if (roots.has(ABOVE.crate) && !above) error(ABOVE.crate, `${ABOVE.path.join("::")} is not there: this script's roots must match \`quality_presets::start_store\``);
  for (const [root, item] of [[CATALOG, catalog], [LIVE, live]]) if (!item) error(root.crate, `${root.path.join("::")} is not there: this script's roots must match \`catalog_defs\``);
  const entries = (item) => { const v = valueOf(item); if (v.k !== "list") { error(`${item.mod.file}:${item.line}`, v.why ?? "not a list"); return []; } return v.of; };
  for (const held of [catalog, above].filter(Boolean)) {
    entries(held).forEach((e, n) => {
      const where = `${held.mod.file}: ${item(held, n)}`;
      const list = e.k === "tuple" ? e.of[1] : e;
      if (list?.k !== "list") collect(list, where); else for (const d of list.of) collect(d, where);
    });
  }
  function item(c, n) { let g = c.expr.find((t) => group(t, "[")); return g ? brief(split(g.kids, ",")[n] ?? []) : `entry ${n}`; }
  if (live) for (const row of entries(live)) collect(row.k === "struct" ? row.fields.def?.() : row, `${live.mod.file}: LIVE`);
  // Held twice: git merges a list that two branches added in two places without a conflict. The same list twice in one
  // catalog is such a leftover (two lists that share a def are not: a game's copy carries the framework's name); a name
  // in both catalogs makes `every_tunable` fail in the game.
  for (const held of [catalog, above].filter(Boolean)) {
    const g = held.expr.find((t) => group(t, "[")), seen = new Set();
    for (const row of g ? split(g.kids, ",").filter((r) => r.length) : []) {
      if (seen.has(show(row))) error(held.mod.file, `${brief(row)} stands in the catalog twice: remove one`);
      seen.add(show(row));
    }
  }
  const both = [...heldAt].filter(([, at]) => at.has(true) && at.has(false)).map(([name]) => name);
  if (both.length) error(above.mod.file, `in this catalog and in ${catalog.mod.file} too, keep one: ${both.sort().join(", ")}`);

  // What to add for a missing one: the widest list that holds it, else its module's own list.
  const lists = modules.flatMap((m) => [...m.items.values()].flat()).filter((x) => x.kind === "value" && show(x.type).includes("AnyDef") && !show(x.type).includes("(") && x !== catalog)
    .map((x) => ({ x, names: valueOf(x).k === "list" ? valueOf(x).of.filter((d) => d.k === "def").map((d) => d.name) : [] }));
  const spell = (x) => { const p = [...pathOf(x.mod), x.name]; if ([CATALOG.crate, ABOVE.crate].includes(x.mod.crate.name)) p[0] = "crate"; return p.join("::"); };
  const end = (mod) => `at the end of CATALOG (${(mod.crate.name === ABOVE.crate ? above : catalog)?.mod.file})`;
  const advice = (d) => {
    const held = lists.filter((l) => l.names.includes(d.name)).sort((a, b) => b.names.length - a.names.length)[0];
    const line = (x) => `\`("${pathOf(x.mod).join("::")}", ${spell(x)}),\` ${end(x.mod)}`;
    if (held) return `add ${line(held.x)}`;
    const near = lists.find((l) => l.x.mod === d.mod);
    if (near) return `add it to ${near.x.name} (${near.x.mod.file}:${near.x.line})${near.names.every((n) => catalogued.has(n)) ? "" : ` and ${line(near.x)}`}`;
    return `put it in a \`pub const TUNABLES: &[&dyn AnyDef]\` of its module and add \`("${pathOf(d.mod).join("::")}", ${pathOf(d.mod).join("::")}::TUNABLES),\` ${end(d.mod)}`;
  };

  // Opt-outs: on the declaration's or its item's line, or in the comments and attributes right above.
  const usedOptOuts = new Set();
  const optOut = (d) => {
    const f = files.get(d.mod.file);
    for (const from of [d.line, d.item]) {
      for (let l = from; l > 0; l--) {
        if (l < from && !/^\s*(\/\/|#\[)/.test(f.lines[l - 1])) break;
        const m = OPT_OUT.exec(f.comments.get(l) ?? "");
        if (m) { usedOptOuts.add(`${d.mod.file}:${l}`); return m[1]?.trim() ? { reason: m[1].trim(), at: `${d.mod.file}:${l}` } : null; }
      }
    }
    return null;
  };
  const optedOut = [];
  for (const d of declared) {
    if (d.name === null) continue;
    const o = optOut(d), there = catalogued.has(d.name);
    if (o && there) error(o.at, `the opt-out of ${d.name} is stale: the catalog has it`);
    else if (o) optedOut.push({ name: d.name, ...o });
    else if (!there) error(`${d.mod.file}:${d.line}`, `${d.name} is not in the game's catalog: ${advice(d)}`);
  }
  for (const d of runtime) {
    const o = optOut(d);
    if (o) optedOut.push({ name: d.name, ...o });
    else error(`${d.mod.file}:${d.line}`, `${d.name} is declared at run time, so no catalog list can hold it: declare it with \`def!\` in a catalogued list and pass its \`.spec()\``);
  }
  for (const [file, f] of files) {
    for (const [l, c] of f.comments) {
      const m = OPT_OUT.exec(c);
      if (!m) continue;
      if (!m[1]?.trim()) error(`${file}:${l}`, "an opt-out needs a reason: `// tunables: not in the catalog (reason)`");
      else if (!usedOptOuts.has(`${file}:${l}`)) error(`${file}:${l}`, "an opt-out with no declaration at it");
    }
  }
  const outside = [...crates.values()].filter((c) => !linked.has(c.name)).map((c) => c.name).sort();
  return { errors: [...new Set(errors)].sort(), catalogued: [...catalogued].sort(), declared, optedOut, outside, linked: linked.size, files: files.size };
}

// ---- self-test ------------------------------------------------------------------------------------------------

function selfTest() {
  const CORE_SRC = `pub mod def { pub struct Def<T> { n: T } #[macro_export] macro_rules! def { ($n:literal = $d:expr) => { $crate::Def::new($n, $d) }; (float $n:literal = $d:expr) => { $crate::Def::new($n, $d) }; } }
    pub mod store { pub struct Spec; } pub use def::Def; pub use store::Spec; pub trait AnyDef {}`;
  /** One made-up workspace: `kite` is a framework crate, `mw_devtools_bevy` holds the catalog. */
  const run = (kite, catalog = '("kite", kite::TUNABLES)', more = {}) => {
    const crate = (name, deps) => `[package]\nname = "${name}"\n[dependencies]\n${deps.map((d) => `${d}.workspace = true`).join("\n")}\n[dev-dependencies]\nballoon.workspace = true\n`;
    const files = {
      "Cargo.toml": '[workspace.dependencies]\nkite = { path = "crates/kite" }\n',
      [`${APP}/Cargo.toml`]: crate("bevyrrowind", ["mw_devtools_bevy"]),
      [`${APP}/src/main.rs`]: "fn main() {}",
      "d/Cargo.toml": crate("mw_devtools_bevy", ["kite", "sf_tunables"]),
      "d/src/lib.rs": "pub mod perf { pub mod tunables; } pub mod live_switches;",
      "d/src/perf/tunables.rs": `use sf_tunables::AnyDef;\npub const CATALOG: &[(&str, &[&dyn AnyDef])] = &[\n${catalog},\n];`,
      "d/src/live_switches.rs": `use sf_tunables::Def;
        macro_rules! row { ($s:ident owned $d:path) => { Row { s: S::$s, def: &$d } }; ($s:ident $n:literal) => { Row { s: S::$s, def: &Def::<bool>::new($n, true).help("x") } }; }
        pub static LIVE: &[Row] = &[row!(Sun "sun.enabled"), row!(Tail owned kite::TAIL)];`,
      "k/Cargo.toml": crate("kite", ["sf_tunables"]),
      "k/src/lib.rs": `use sf_tunables::{AnyDef, Def, def};\npub const TAIL: Def<bool> = def!("kite.tail" = true);\n${kite}`,
      "t/Cargo.toml": crate("sf_tunables", []),
      "t/src/lib.rs": CORE_SRC,
      "b/Cargo.toml": crate("balloon", ["sf_tunables"]),
      "b/src/lib.rs": 'pub const LIFT: sf_tunables::Def<f32> = sf_tunables::def!(float "balloon.lift" = 1.0);',
      ...more,
    };
    return analyse((p) => files[p] ?? null, [APP, "d", "k", "t", "b", ...(more["e/Cargo.toml"] ? ["e"] : [])]);
  };
  const A = 'pub const A: Def<f32> = def!(float "kite.a" = 1.0).range(0.0, 2.0);\n';
  const LIST = "pub const TUNABLES: &[&dyn AnyDef] = &[&A];\n";
  /** The app links `mw_exterior_bevy` too, with two tunables, one of them in the list `rows` may name. */
  const above = (rows) => run(A + LIST, undefined, {
    [`${APP}/Cargo.toml`]: '[package]\nname = "bevyrrowind"\n[dependencies]\nmw_devtools_bevy.workspace = true\nmw_exterior_bevy.workspace = true\n',
    "e/Cargo.toml": '[package]\nname = "mw_exterior_bevy"\n[dependencies]\nkite.workspace = true\nmw_devtools_bevy.workspace = true\nsf_tunables.workspace = true\n',
    "e/src/lib.rs": `pub mod worldgen { use sf_tunables::*; pub const A: Def<f32> = def!(float "exterior.a" = 1.0);
      pub const TUNABLES: &[&dyn AnyDef] = &[&A];
      pub const B: Def<f32> = def!(float "exterior.b" = 1.0); }
      pub mod quality_presets { use sf_tunables::*; use crate::worldgen; ${rows ? `pub const CATALOG: &[(&str, &[&dyn AnyDef])] = &[${rows}];` : ""} }`,
  });
  // [what, result, the errors: one pattern each]
  const cases = [
    ["a def in a catalogued list; the live switches; a crate the game does not link", run(A + LIST), []],
    ["a def in no list", run(`${A}${LIST}pub const B: Def<f32> = def!(float "kite.b" = 1.0);`), [/^k\/src\/lib\.rs:5: kite\.b is not in .* add it to TUNABLES \(k\/src\/lib\.rs:4\)$/]],
    ["a list the catalog does not hold", run(`${A}${LIST}pub mod string { use sf_tunables::*; pub const LEN: Def<f32> = def!(float "kite.string.len" = 1.0); pub const TUNABLES: &[&dyn AnyDef] = &[&LEN]; }`),
      [/kite\.string\.len is not .* add `\("kite::string", kite::string::TUNABLES\),` at the end of CATALOG/]],
    ["a module without a list", run(`${A}${LIST}pub mod reel;`, undefined, { "k/src/reel.rs": 'use sf_tunables::{Def, def};\n// a reel\npub const R: Def<f32> =\n    def!(float "kite.reel" = 1.0);' }), [/^k\/src\/reel\.rs:4: kite\.reel .*put it in a `pub const TUNABLES/]],
    ["a def in a function, by the type's full path", run(`${A}${LIST}fn f() { let x = sf_tunables::Def::<f32>::new("kite.hidden", 1.0); }`), [/kite\.hidden/]],
    ["through `pub use`: renamed, glob, and a list of a list's elements", run(`${A}pub mod inner { use super::*; pub const MORE: &[&dyn AnyDef] = &[&super::A]; pub mod deep { pub use super::MORE as DEEP; } }\npub use inner::deep::*; pub const TUNABLES: &[&dyn AnyDef] = &[DEEP[0]];`), []],
    ["a macro that declares items, one of them not listed", run(`macro_rules! knob { ($(#[$m:meta])* $n:ident, $id:literal = $v:literal, $lo:literal..$hi:literal) => { $(#[$m])* pub const $n: Def<f32> = def!(float $id = $v).range($lo, $hi); }; }
      knob!(/// doc\n A, "kite.a" = 0.5, -1.0..1.0);\n knob!(B, "kite.b" = 0.5, 0.0..1.0);\n${LIST}`), [/^k\/src\/lib\.rs:6: kite\.b is not/]],
    ["a table by index and field, one row not listed", run(`macro_rules! kind { ($n:literal) => { Kind { s: Def::<f32>::new(concat!("kite.", $n, ".s"), 1.0), w: Def::<f32>::new(concat!("kite.", $n, ".w"), 1.0) } }; }
      macro_rules! all { ($($i:literal),*) => { [$( &KINDS[$i].s as &dyn AnyDef, &KINDS[$i].w, )*] }; }
      const KINDS: [Kind; 3] = [kind!("a"), kind!("b"), kind!("c")]; const ALL: [&dyn AnyDef; 4] = all!(0, 1); pub const TUNABLES: &[&dyn AnyDef] = &ALL;`), [/kite\.c\.s is not/, /kite\.c\.w is not/]],
    ["a list built by code is an error, never a pass", run(`${A}pub const TUNABLES: &[&dyn AnyDef] = &{ join() };`), [/kite\.a is not in/, /cannot be followed here: .*join/]],
    ["`use x::{self as y}`", run(`pub mod maths { use sf_tunables::*; pub const M: Def<f32> = def!(float "kite.m" = 1.0); }\npub mod top { use crate::maths::{self as m}; pub const TUNABLES: &[&dyn AnyDef] = &[&m::M]; }\npub use top::TUNABLES;`), []],
    ["a function that finishes a def", run(`const fn gp(d: Def<f32>, s: Source) -> Def<f32> { d.source(s) }\npub const A: Def<f32> = gp(def!(float "kite.a" = 1.0).range(0.0, 1.0), Source::Guess);\n${LIST}`), []],
    ["a list that leads nowhere", run(A, '("kite", kite::GONE)'), [/kite\.a is not in/, /cannot be followed here: .*kite :: GONE/]],
    ["a name code makes", run(`${A}${LIST}fn f() { Def::new(&format!("kite.{x}"), 1.0); }`), [/whose name this script cannot read/]],
    ["another crate's or module's own `Def` and `Spec`", run(`${A}${LIST}pub mod other { pub struct Def; pub struct Spec; fn f() { Def::new("no", 1); Spec::float("no", 1); } }`), []],
    ["test code", run(`${A}${LIST}#[cfg(test)] mod tests;\n#[cfg(all(test, windows))] pub const T: Def<f32> = def!(float "kite.t" = 1.0);\n#[cfg(test)] mod t { const U: X = def!(float "kite.u" = 1.0); }`, undefined, { "k/src/tests.rs": 'const V: X = def!(float "kite.v" = 1.0);' }), []],
    ["what `not(test)` or a feature marks still counts", run(`${A}${LIST}#[cfg(not(test))] pub const N: Def<f32> = def!(float "kite.n" = 1.0);\n#[cfg(any(test, feature = "dev"))] pub const O: Def<f32> = def!(float "kite.o" = 1.0);`), [/kite\.n is not/, /kite\.o is not/]],
    ["comments and strings declare nothing", run(`${A}${LIST}// def!(float "kite.c" = 1.0)\n/* /* */ def!(float "kite.d" = 1.0) */ const S: &str = r#"def!(float "kite.e" = 1.0)"#; const C: char = '"'; fn f<'a>() {}`), []],
    ["a console variable", run(`${A}${LIST}use sf_tunables::Spec as VarSpec;\nfn f() { add(VarSpec::bool("kite.draw", true).help("x")); }`), [/^k\/src\/lib\.rs:6: kite\.draw is declared at run time/]],
    ["an opt-out with a reason, over an attribute, on a console variable", run(`${A}${LIST}// tunables: not in the catalog (made up)\n#[rustfmt::skip]\npub const B: Def<f32> =\n def!(float "kite.b" = 1.0);\nfn f() {\n let c = 1;\n // tunables: not in the catalog (made up)\n sf_tunables::Spec::bool("kite.draw", true); }`), []],
    ["an opt-out without a reason", run(`${A}${LIST}// tunables: not in the catalog\npub const B: Def<f32> = def!(float "kite.b" = 1.0);`), [/kite\.b is not/, /needs a reason/]],
    ["a stale opt-out, and one at nothing", run(`// tunables: not in the catalog (made up)\n${A}${LIST}\n// tunables: not in the catalog (made up)\nfn f() {}`), [/opt-out of kite\.a is stale/, /no declaration at it/]],
    ["the crate above the catalog's: its own list, one not in it", above('("e::worldgen", worldgen::TUNABLES)'), [/^e\/src\/lib\.rs:3: exterior\.b .*add it to TUNABLES/]],
    ["its list is gone", above(null), [/exterior\.a is not/, /exterior\.b is not/, /quality_presets::CATALOG is not there/]],
    ["a list twice in one catalog", run(A + LIST, '("kite", kite::TUNABLES), ("kite", kite::TUNABLES)'), [/TUNABLES\) stands in the catalog twice/]],
    ["two lists of one catalog that share a def", run(`${A}${LIST}pub const SOME: &[&dyn AnyDef] = &[&A];`, '("kite", kite::TUNABLES), ("kite::some", kite::SOME)'), []],
    ["a list in both catalogs", above('("e::worldgen", &[&worldgen::A, &worldgen::B]), ("kite", kite::TUNABLES)'), [/^e\/src\/lib\.rs: in this catalog and in d\/src\/perf\/tunables\.rs too, keep one: kite\.a$/]],
    ["the roots are gone", run(A + LIST, undefined, { "d/src/live_switches.rs": "" }), [/kite\.tail is not/, /live_switches::LIVE is not there/]],
    ["a module file that is not there, `include!` of Rust", run(`${A}${LIST}pub mod lost;\nfn f() { include!("more.rs"); }`), [/include! of Rust/, /module lost: no file/]],
  ];
  let bad = 0;
  for (const [what, { errors }, want] of cases) {
    const ok = errors.length === want.length && want.every((w) => errors.some((e) => w.test(e)));
    if (!ok) { bad++; console.error(`FAIL ${what}\n  want ${want.length ? want.join("\n       ") : "no error"}\n  got  ${errors.join("\n       ") || "no error"}`); }
  }
  console.log(`tunables-catalog --self-test: ${cases.length - bad} of ${cases.length} ok`);
  return bad ? 1 : 0;
}

// ---- command line ---------------------------------------------------------------------------------------------

const mode = process.argv[2];
if (process.argv.length !== 3 || !["--check", "--self-test", "--list"].includes(mode)) {
  console.error(`usage: node tools/tunables-catalog.mjs --check | --self-test | --list`);
  process.exit(2);
}
if (mode === "--self-test") process.exit(selfTest());

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const dirs = ["superfargoth/crates", "bevyrrowind/crates", "bevyrrowind/apps"].flatMap((d) => readdirSync(join(root, d), { withFileTypes: true }).filter((e) => e.isDirectory()).map((e) => `${d}/${e.name}`)).sort();
const result = analyse((p) => (existsSync(join(root, p)) ? readFileSync(join(root, p), "utf8").replace(/\r\n?/g, "\n") : null), dirs);
if (mode === "--list") {
  console.log(result.catalogued.join("\n"));
  process.exit(result.errors.length ? 1 : 0);
}
for (const e of result.errors) console.error(`FAIL ${e}`);
if (result.errors.length) {
  console.error(`${result.errors.length} problem(s). A tunable that must stay out: \`// tunables: not in the catalog (reason)\` at its declaration (tools/tunables-catalog.mjs).`);
  process.exit(1);
}
console.log(`tunables-catalog --check: ok (${result.catalogued.length} tunables in the catalog, ${result.optedOut.length} opted out; ${result.files} files of ${result.linked} crates; not linked by the game: ${result.outside.join(", ")})`);
