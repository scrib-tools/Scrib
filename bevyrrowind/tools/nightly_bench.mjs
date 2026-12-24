#!/usr/bin/env node
// nightly_bench.mjs: benches the profiling build that is already there and says when the frame got slower than on the last good
// night (superfargoth/docs/specs/frame-budget.md section 6). Builds nothing. Node >= 18, no dependencies.
//
//   node bevyrrowind/tools/nightly_bench.mjs               one night: about 7 game windows, 4 more when something looks slower
//   node bevyrrowind/tools/nightly_bench.mjs --dry-run     what it would run, and why; starts and writes nothing
//   node bevyrrowind/tools/nightly_bench.mjs --exe <path>  another build than target/profiling/bevyrrowind.exe
//   node bevyrrowind/tools/nightly_bench.mjs --brief       the last night in one line, nothing when all is well (for a session hook)
//   node bevyrrowind/tools/nightly_bench.mjs --self-test   the rules, on a made-up launcher
//
// A night: the same program as last time (SHA-256) ends it at once. Else a private copy beside the build (the DLSS files are
// there) runs `perf suite` over SCENARIOS at PRESETS, one run each. The suite does the quiet checks; `--stop-when-busy` ends it
// without a window when somebody works, a lost focus ends the night (no retries), and a bench that holds the lock skips it. A run the suite dropped or could not check is no result and never a baseline.
//
// Slower: the median frame, a thread, the timed GPU or a budget line more than LIMIT_MS over the last good night. The worst case is
// then run again with the old and the new program in turn (old, new, old, new). Slower in both pairs and by more than LIMIT_MS in
// the mean: confirmed, one line in docs/bugs.md, and the night's numbers become the baseline. Not confirmed: the old one stays.
// Disturbed while confirming: the same program is benched again the next night, against the same old one, and what was suspected
// then is confirmed first. An old program that is gone or no longer runs can confirm nothing: the night is the new baseline.
// A night that measured only some cases is `partial`: said by --brief, and run again.
//
// Writes target/perf/nightly_<time>/ (the suite's reports), target/perf/nightly/history.csv, .sessions/NIGHTLY.md.

import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { appendFileSync, closeSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, openSync, readFileSync, readSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const SCENARIOS = ["balmora", "balmora_walk", "seyda_neen"];
const PRESETS = ["high", "medium"]; // each at its own upscaler
const RESOLUTION = "2560x1440";
const LIMIT_MS = 0.5;
const MAX_WAIT_MIN = 10; // for a quiet machine, before each run
const COLUMNS = ["date", "status", "scenario", "preset", "exe_sha256", "exe_built", "commit", "dirty", "setup", "frame_median", "frame_p99", "main_busy", "render_busy", "gpu_timed", "lines", "note"];
const COMPARED = { frame_median: "median frame", main_busy: "main thread", render_busy: "render thread", gpu_timed: "timed GPU" };
const GOOD = ["ok", "first", "regressed"]; // rows the next night compares with
const COPY = /^nightly-[0-9a-f]{12}(\.exe)?$/;
const SECTION = "## Diagnostics, perf, gates";

const cellName = (c) => `${c.scenario} ${c.preset}`;
const cells = () => SCENARIOS.flatMap((scenario) => PRESETS.map((preset) => ({ scenario, preset })));
const signed = (v) => `${v < 0 ? "" : "+"}${v.toFixed(2)}`;
const clean = (v) => String(v ?? "").replace(/[\r\n]+/g, " ").replaceAll(",", ";");

function readHistory(file) {
  if (!existsSync(file)) return [];
  const [head, ...rows] = readFileSync(file, "utf8").split(/\r?\n/).filter(Boolean);
  const names = head.split(",");
  return rows.map((r) => Object.fromEntries(r.split(",").map((v, i) => [names[i], v])));
}

function writeHistory(file, rows) {
  mkdirSync(dirname(file), { recursive: true });
  if (!existsSync(file)) writeFileSync(file, COLUMNS.join(",") + "\n");
  appendFileSync(file, rows.map((r) => COLUMNS.map((c) => clean(r[c])).join(",") + "\n").join(""));
}

const linesOf = (text) => new Map((text || "").split("; ").filter(Boolean).map((p) => [p.slice(0, p.lastIndexOf("=")), Number(p.slice(p.lastIndexOf("=") + 1))]));

// The numbers of one run's report (`sf_diag` Report).
function numbers(report) {
  const stat = (name) => report.counters?.[name]?.per_frame?.median;
  const fixed = (v) => (Number.isFinite(v) ? v.toFixed(3) : "");
  const m = report.meta ?? {};
  return {
    setup: clean([m.gpu, m.render, m.window ?? m.resolution, m.present].filter(Boolean).join(" / ")),
    frame_median: fixed(report.frames?.stats?.median),
    frame_p99: fixed(report.frames?.stats?.p99),
    main_busy: fixed(stat("main/busy/ms")),
    render_busy: fixed(stat("render/busy/ms")),
    gpu_timed: fixed(stat("gpu/timed/ms")),
    lines: (report.gates ?? []).filter((g) => ["max_sum", "max_rest"].includes(g.gate?.gate) && Number.isFinite(g.value)).map((g) => `${clean(g.gate.line)}=${g.value.toFixed(3)}`).join("; "),
  };
}

// The kept, fully checked runs of a finished suite: a map of run folder to report, and what was left out.
// A dropped run leaves its folder behind, so the summary decides, not the folder.
function readSuite(dir) {
  const kept = new Map(), out = [];
  let stopped = false;
  if (!existsSync(join(dir, "summary.md"))) {
    // No run was kept. Only a game that ended with an error has failed; closed by hand (exit 0) or anything unknown has not.
    const file = join(dir, "suite.log"), text = existsSync(file) ? readFileSync(file, "utf8") : "";
    return { kept, out, stopped, failed: /^ *failed: .*exit (?!.*\((exit code: )?0\))/m.test(text) };
  }
  const summary = readFileSync(join(dir, "summary.md"), "utf8");
  stopped = summary.includes("\n- **stopped early**: ");
  const dropped = [...summary.matchAll(/^- \*\*dropped\*\*: (.*)$/gm)].map((m) => m[1]);
  const unchecked = (/^- machine: not fully checked for (.*) \(/m.exec(summary)?.[1] ?? "").split(", ");
  const table = summary.slice(summary.indexOf("\n## "));
  for (const name of readdirSync(dir).sort()) {
    const at = /^(.+?)@(\d+x\d+)(?:_arm=(\w+)|_.*)?-(\d+)$/.exec(name);
    if (!at) continue;
    const label = `${at[1]} @ ${at[2]} #${at[4]}${at[3] ? ` [${at[3]}]` : ""}:`;
    const why = dropped.find((d) => d.startsWith(label));
    if (why) { out.push(why); continue; }
    if (at[4] === "0" || !table.includes(at[1])) continue; // the warm-up
    if (unchecked.includes(name)) { out.push(`${label} the machine could not be checked during it`); continue; }
    const file = readdirSync(join(dir, name)).filter((f) => f.endsWith(".json")).map((f) => join(dir, name, f))
      .map((f) => { try { return JSON.parse(readFileSync(f, "utf8")); } catch { return null; } }).find((r) => r?.frames?.stats);
    if (file) kept.set(`${at[1]}${at[3] ? ` ${at[3]}` : ""}`, file);
  }
  return { kept, out, stopped };
}

// What got slower by more than the limit, worst first.
function slower(now, before) {
  const found = [];
  const add = (what, key, a, b) => { if (a !== "" && b !== "" && b - a > LIMIT_MS) found.push({ what, key, delta: b - a, from: a, to: b }); };
  for (const [key, what] of Object.entries(COMPARED)) if (now[key] !== "" && before[key] !== "") add(what, key, Number(before[key]), Number(now[key]));
  const old = linesOf(before.lines);
  for (const [line, v] of linesOf(now.lines)) if (old.has(line)) add(line, `line:${line}`, old.get(line), v);
  return found.sort((a, b) => b.delta - a.delta);
}

const valueOf = (n, key) => (key.startsWith("line:") ? linesOf(n.lines).get(key.slice(5)) : n[key] === "" ? undefined : Number(n[key]));

// [old, new, old, new] of one number: slower in both pairs, and by more than the limit in the mean.
function confirmed(v) {
  const pairs = [v[1] - v[0], v[3] - v[2]];
  return pairs.every((d) => d > 0) && (pairs[0] + pairs[1]) / 2 > LIMIT_MS;
}

function suiteArgs(tag, scenarios, exe, out, extra) {
  return ["perf", "suite", tag, ...scenarios, "--resolution", RESOLUTION, "--env", "BEVYRROWIND_WINDOW=borderless", "--exe", exe, "--out", out,
    "--max-wait-min", String(MAX_WAIT_MIN), "--stop-when-busy", "--retries", "0", ...extra];
}
const nightArgs = (tag, exe, out) => suiteArgs(tag, SCENARIOS, exe, out, PRESETS.flatMap((p) => ["--arm", `${p}:--arg=--quality --arg=${p}`]));
const confirmArgs = (tag, cell, exe, out) => suiteArgs(tag, [cell.scenario], exe, out, ["--arg=--quality", `--arg=${cell.preset}`]);

// The bug line, under its section, with the next free number.
function addBug(root, text) {
  const file = join(root, "docs/bugs.md");
  const bugs = readFileSync(file, "utf8");
  const archive = join(root, "docs/archive/bugs-fixed.md");
  const all = bugs + (existsSync(archive) ? readFileSync(archive, "utf8") : "");
  const id = `BG-${Math.max(0, ...[...all.matchAll(/\bBG-(\d+)/g)].map((m) => Number(m[1]))) + 1}`;
  const eol = bugs.includes("\r\n") ? "\r\n" : "\n";
  const head = `${SECTION}${eol}`;
  if (!bugs.includes(head)) return null;
  writeFileSync(file, bugs.replace(head, () => `${head}- ${id} | open | ${text}${eol}`));
  return id;
}

// One night. `env`: root, exe, now (Date), sha(file), launch(program, args, logFile), git(...args), log.
function night(env, dryRun = false) {
  const { root, exe, now, log } = env;
  const date = now.toISOString().slice(0, 16).replace("T", " ");
  const tag = `nightly_${date.replace(/[-:]/g, "").replace(" ", "_")}`;
  const perf = join(root, "target/perf"), history = join(perf, "nightly/history.csv");
  const rows = readHistory(history);
  const tell = (status, text, more = []) => {
    log(`nightly: ${status}: ${text}`);
    if (!dryRun) {
      mkdirSync(join(root, ".sessions"), { recursive: true });
      writeFileSync(join(root, ".sessions/NIGHTLY.md"), [`${status} | ${date} UTC | ${text}`, "", ...more, ""].join("\n"));
    }
    return status;
  };
  const end = (status, text) => { // a night without a result
    if (!dryRun) writeHistory(history, [{ date, status, note: text }]);
    return tell(status, text);
  };

  if (!existsSync(exe)) return end("failed", `no build at ${exe}`);
  const sha = env.sha(exe);
  const has = (c, s) => rows.some((r) => r.exe_sha256 === s && r.status !== "disturbed" && r.scenario === c.scenario && r.preset === c.preset);
  if (cells().every((c) => has(c, sha))) { log("nightly: the same program as last time, nothing to do"); return "same"; }

  if (!dryRun && env.locked()) return end("skipped", "another bench holds the lock");

  const sameCase = (r, c) => r.scenario === c.scenario && r.preset === c.preset;
  const lastGood = (list, c, not) => list.filter((r) => GOOD.includes(r.status) && r.exe_sha256 !== not && sameCase(r, c)).pop();
  const copyOf = (s) => join(dirname(exe), `nightly-${s.slice(0, 12)}${exe.endsWith(".exe") ? ".exe" : ""}`);
  const mine = copyOf(sha), built = statSync(exe).mtime.toISOString();
  if (dryRun) { log(`${mine} ${nightArgs(tag, mine, perf).join(" ")}`); return "dry"; }
  copyFileSync(exe, mine);
  // The commit checked out when the program was built, by the reflog; the program itself does not say it.
  const commit = env.git("rev-parse", "--short=9", `HEAD@{${built}}`) || env.git("rev-parse", "--short=9", "HEAD") || "?";
  const dirty = env.git("status", "--porcelain", "-uno").split("\n").filter(Boolean).length;
  const base = { date, exe_sha256: sha, exe_built: built, commit, dirty };

  const suite = (name, args) => {
    const dir = join(perf, name);
    mkdirSync(dir, { recursive: true });
    env.launch(mine, args, join(dir, "suite.log"));
    return { dir, ...readSuite(dir) };
  };
  const { dir, kept, out, stopped } = suite(tag, nightArgs(tag, mine, perf));
  if (!kept.size) {
    const text = existsSync(join(dir, "suite.log")) ? readFileSync(join(dir, "suite.log"), "utf8") : "";
    const busy = /^.*(?:not started: |stopped: )(.*?)(?:; the suite ends here|; retry.*|; giving up.*)?$/m.exec(text)?.[1];
    if (busy) return end("skipped", busy);
    return end("failed", out[0] ?? `no run was kept, see ${dir}: ${text.trim().split("\n").pop()}`);
  }

  // Each case against its last good night.
  const result = [], suspects = [];
  for (const c of cells()) {
    const report = kept.get(cellName(c));
    if (!report) continue;
    const row = { ...base, ...c, ...numbers(report), status: "ok", note: "" };
    // Benched again (a disturbed or partial night): against the program before it, never against itself.
    const own = rows.filter((r) => r.exe_sha256 === sha && sameCase(r, c));
    const before = lastGood(rows, c, sha);
    if (own.some((r) => ["first", "regressed"].includes(r.status))) row.note = "already the baseline";
    else if (!before) row.status = "first";
    else if (before.setup !== row.setup) Object.assign(row, { status: "first", note: `another setup than before (${before.setup})` });
    else {
      const worse = slower(row, before);
      if (worse.length) { row.status = "unconfirmed"; suspects.push({ row, before, worse, again: own.some((r) => r.status === "disturbed") }); }
    }
    result.push(row);
  }

  const report = [];
  let status = "ok", text = `${result.length} of ${cells().length} cases measured, none slower by more than ${LIMIT_MS} ms`;
  if (result.length < cells().length) {
    status = "partial";
    if (out.length) text += `; left out: ${out[0]}`;
  }
  if (suspects.length) {
    status = "unconfirmed";
    // What an earlier night already suspected goes first, else noise in another case could hide it for good.
    suspects.sort((a, b) => b.again - a.again || b.worse[0].delta - a.worse[0].delta);
    const newBaseline = (list) => { for (const s of list) s.row.status = "first"; }; // nothing can ever confirm against it
    const gone = suspects.filter((s) => !existsSync(copyOf(s.before.exe_sha256)));
    newBaseline(gone);
    const { row, before, worse } = suspects.find((s) => !gone.includes(s)) ?? suspects[0];
    const top = worse[0], old = copyOf(before.exe_sha256);
    text = `${cellName(row)}: ${top.what} ${top.from.toFixed(2)} to ${top.to.toFixed(2)} ms (${signed(top.delta)})`;
    const disturbed = (why) => {
      status = "disturbed";
      for (const s of suspects) if (!gone.includes(s)) s.row.status = "disturbed";
      text += `; not confirmed, ${why}; the next night tries again`;
    };
    if (gone.length === suspects.length) {
      text += "; not confirmed, the program of that night is gone; this night is the new baseline";
    } else if (stopped) {
      disturbed("somebody uses the machine");
    } else {
      const seen = [];
      let why = "", broken = "";
      for (const [i, program] of [old, mine, old, mine].entries()) {
        let v;
        // A run that failed by itself is tried once more; one that was disturbed is not.
        for (const more of ["", "b"]) {
          if (env.locked()) { why = "another bench holds the lock"; break; }
          const name = `${tag}_confirm${i + 1}${more}`;
          const s = suite(name, confirmArgs(name, row, program, perf)), r = s.kept.get(row.scenario);
          v = r && valueOf(numbers(r), top.key);
          if (v !== undefined) break;
          if (!s.failed) { why = `only ${seen.length} of 4 runs of old and new in turn were clean`; break; }
          if (more) broken = program;
        }
        if (v === undefined) break;
        seen.push(v);
      }
      const shown = seen.map((v) => v.toFixed(2)).join(", ");
      if (why) disturbed(why);
      else if (broken === old) {
        newBaseline(suspects.filter((s) => s.before.exe_sha256 === before.exe_sha256));
        text += "; not confirmed, the program of that night no longer runs; this night is the new baseline";
      } else if (broken) text += "; not confirmed, the new program failed twice when run again";
      else if (!confirmed(seen)) text += `; not confirmed: old, new, old, new gave ${shown} ms`;
      else {
        status = "regressed";
        for (const s of suspects) s.row.status = "regressed"; // one line for one build; the report names each case
        text += `, confirmed: old, new, old, new gave ${shown} ms; commits ${before.commit}..${commit}${dirty ? `, ${dirty} files uncommitted` : ""}${suspects.length > 1 ? `; ${suspects.length - 1} more cases slower, not run again` : ""}`;
        const id = addBug(root, `The nightly check of ${date.slice(0, 10)}: ${text} | \`target/perf/${tag}/summary.md\`, history.csv beside it in \`nightly/\` | -`);
        if (id) text = `${id}: ${text}`;
      }
    }
    row.note = text;
    for (const s of suspects) for (const w of s.worse) report.push(`- ${cellName(s.row)}: ${w.what} ${w.from.toFixed(2)} to ${w.to.toFixed(2)} ms (${signed(w.delta)})`);
    if (suspects.length > 1) report.push("", "Only the case named first was run again.");
    if (gone.length) report.push("", `New baseline, the old program is gone: ${gone.map((s) => cellName(s.row)).join(", ")}.`);
  }
  report.push(...out.map((o) => `- left out: ${o}`));
  writeHistory(history, result);

  // Keep the programs the next night may need.
  const all = [...rows, ...result];
  const again = !cells().every((c) => all.some((r) => r.exe_sha256 === sha && r.status !== "disturbed" && sameCase(r, c)));
  const needed = cells().flatMap((c) => [lastGood(all, c), again && lastGood(all, c, sha)]).filter(Boolean);
  const keep = new Set([basename(mine), ...needed.map((r) => basename(copyOf(r.exe_sha256)))]);
  for (const f of readdirSync(dirname(exe))) if (COPY.test(f) && !keep.has(f)) rmSync(join(dirname(exe), f), { force: true });
  return tell(status, text, report);
}

function brief(root) {
  const file = join(root, ".sessions/NIGHTLY.md");
  const first = existsSync(file) ? readFileSync(file, "utf8").split("\n")[0] : "";
  return first && !first.startsWith("ok ") ? `Nightly check: ${first} (.sessions/NIGHTLY.md)` : "";
}

function hashFile(file) {
  const hash = createHash("sha256"), fd = openSync(file, "r"), block = Buffer.alloc(1 << 22);
  try { for (let n; (n = readSync(fd, block)) > 0; ) hash.update(block.subarray(0, n)); } finally { closeSync(fd); }
  return hash.digest("hex");
}

function selfTest() {
  let failed = 0;
  const is = (what, got, want) => { if (JSON.stringify(got) !== JSON.stringify(want)) { failed++; console.error(`FAILED ${what}\n  got  ${JSON.stringify(got)}\n  want ${JSON.stringify(want)}`); } };
  const world = (body) => {
    const root = mkdtempSync(join(tmpdir(), "nightly-"));
    try {
      const exe = join(root, "target/profiling/game.exe");
      for (const d of ["target/profiling", "docs/archive"]) mkdirSync(join(root, d), { recursive: true });
      writeFileSync(join(root, "docs/bugs.md"), `# Bugs\n\n${SECTION}\n- BG-7 | open | old | - | -\n`);
      writeFileSync(join(root, "docs/archive/bugs-fixed.md"), "- BG-9 | fixed\n");
      const w = { root, exe, now: new Date("2026-01-01T02:00:00Z"), sha: hashFile, git: (...a) => (a[0] === "status" ? "" : "abc123456"), log() {}, locked: () => w.lock, launches: [], programs: [] };
      // The made-up launcher: writes what the suite writes. `w.ms(program text, scenario, preset)` is the frame time.
      w.launch = (program, args, logFile) => {
        const at = (f) => args[args.indexOf(f) + 1];
        w.launches.push(args);
        const measured = readFileSync(at("--exe"), "utf8"), dir = join(at("--out"), args[2]);
        w.programs.push(measured);
        const arms = args.flatMap((a, i) => (a === "--arm" ? [args[i + 1].split(":")[0]] : []));
        const names = args.slice(3, args.indexOf("--resolution"));
        if (w.busy) return writeFileSync(logFile, "    not started: the machine stayed busy (GPU 80%); the suite ends here\n");
        if (w.broken || w.crash?.(measured, arms.length > 0)) return writeFileSync(logFile, w.broken ? "error: no such flag\n" : `    failed: no report (exit ExitStatus(ExitStatus(${w.exit ?? 101}))); see log.txt\n`);
        const lost = w.lostFocus?.(w.launches.length) ? ["- **stopped early**: the window lost the focus, 1 times in a row"] : [];
        if (lost.length && !arms.length) return writeFileSync(logFile, "    stopped: the window lost the focus; giving up the suite after 0 retries\n");
        for (const s of names) for (const p of arms.length ? arms : [args.at(-1).split("=")[1]]) {
          const run = arms.length ? `${s}@${RESOLUTION}_arm=${p}-1` : `${s}@${RESOLUTION}_--quality_${p}-1`;
          mkdirSync(join(dir, run), { recursive: true });
          const ms = w.ms(measured, s, p, w.launches.length), g = (v) => ({ per_frame: { median: v } });
          writeFileSync(join(dir, run, "exterior.json"), JSON.stringify({ meta: { gpu: w.gpu ?? "Card, 1.0", render: "raster" }, frames: { stats: { median: ms, p99: ms * 1.2 } }, counters: { "main/busy/ms": g(5), "render/busy/ms": g(6), "gpu/timed/ms": g(ms - 1) }, gates: [{ gate: { gate: "max_sum", line: "Water", max: 1 }, value: w.water?.(measured) ?? 0.4 }, { gate: { gate: "max_rest", line: "Rest", max: 1 }, value: 0.1 }, { gate: { gate: "max_frame_ms" }, value: 20 }] }));
          if (w.drop?.(s, p)) lost.push(`- **dropped**: ${s} @ ${RESOLUTION} #1${arms.length ? ` [${p}]` : ""}: other processes were busy (after 2 retries)`);
        }
        writeFileSync(join(dir, "summary.md"), `# Perf suite\n\n${lost.join("\n")}\n- machine: quiet, every kept run checked\n\n## Runs\n\n${names.map((n) => `| ${n} |`).join("\n")}\n`);
      };
      w.build = (text) => writeFileSync(exe, text);
      w.history = () => readHistory(join(root, "target/perf/nightly/history.csv"));
      w.bugs = () => readFileSync(join(root, "docs/bugs.md"), "utf8");
      w.next = () => { w.now = new Date(w.now.getTime() + 864e5); return night(w); };
      w.copies = () => readdirSync(dirname(exe)).filter((f) => COPY.test(f)).length;
      body(w);
    } finally { rmSync(root, { recursive: true, force: true }); }
  };

  world((w) => {
    w.ms = () => 10;
    is("no build", night(w), "failed");
    w.build("one");
    is("the first night", w.next(), "ok");
    is("one row per case", w.history().filter((r) => r.status === "first").length, 6);
    is("a budget line and a comma survive the file", [w.history().at(-1).lines, w.history().at(-1).setup], ["Water=0.400; Rest=0.100", "Card; 1.0 / raster"]);
    is("the same program", [w.next(), w.launches.length], ["same", 1]);
    is("all well says nothing", brief(w.root), "");
    // Really slower: confirmed, one bug line, a new baseline.
    w.build("two");
    w.ms = (program) => (program === "two" ? 11 : 10);
    is("a slower build", w.next(), "regressed");
    is("one night and four in turn", w.launches.length, 6);
    is("old and new in turn", w.programs.slice(2), ["one", "two", "one", "two"]);
    is("the next free number, in its section", w.bugs().includes(`${SECTION}\n- BG-10 | open | The nightly check of 2026-01-04: `), true);
    is("the brief names it", /BG-10: .* 10\.00 to 11\.00 ms \(\+1\.00\), confirmed/.test(brief(w.root)), true);
    w.build("three");
    w.ms = () => 11.2;
    w.next();
    is("the slower night is the new baseline", w.history().slice(-6).filter((r) => r.status === "ok").length, 6);
    is("one bug line", w.bugs().split("The nightly check").length, 2);
  });
  world((w) => {
    // A bad night, not a bad build: the old numbers stay the baseline and its program is kept.
    w.ms = () => 10;
    w.build("one"); night(w);
    w.build("two");
    w.ms = (_, s, p, launch) => (launch === 2 && s === "balmora" && p === "high" ? 12 : 10);
    is("not confirmed", [w.next(), w.bugs().includes("nightly")], ["unconfirmed", false]);
    is("the copy of the baseline stays", w.copies(), 2);
    w.build("three"); w.ms = () => 10.3;
    is("against the good night", w.next(), "ok");
    is("old copies go", w.copies(), 1);
  });
  world((w) => {
    // A budget line alone is enough.
    w.ms = () => 10;
    w.build("one"); night(w);
    w.build("two"); w.water = (p) => (p === "two" ? 1.2 : 0.4);
    is("a budget line", [w.next(), /Water 0\.40 to 1\.20/.test(brief(w.root))], ["regressed", true]);
  });
  world((w) => {
    w.ms = () => 10;
    w.build("one"); w.busy = true;
    is("a busy machine", [night(w), w.history().length, w.history()[0].note], ["skipped", 1, "the machine stayed busy (GPU 80%)"]);
    w.busy = false; w.drop = (s, p) => s === "balmora" && p === "high";
    is("tried again, a dropped run is no result", [w.next(), w.history().filter((r) => r.scenario).length], ["partial", 5]);
    is("a partly measured night is said", brief(w.root).includes("5 of 6 cases measured"), true);
    w.drop = null;
    is("a night with a hole is run again", w.next(), "ok");
    w.build("two"); w.broken = true;
    is("a failed suite", [w.next(), brief(w.root).includes("no such flag")], ["failed", true]);
    w.broken = false; w.gpu = "Other card"; w.ms = () => 20;
    is("another setup is not a slower game", [w.next(), w.launches.at(-1).includes("--arm")], ["ok", true]);
    w.build("three"); w.ms = () => 25;
    const old = readdirSync(dirname(w.exe)).find((f) => COPY.test(f));
    rmSync(join(dirname(w.exe), old));
    is("without the old program nothing is confirmed", [w.next(), brief(w.root).includes("is gone")], ["unconfirmed", true]);
  });
  world((w) => {
    // Somebody comes back: no more windows, and the same program is tried again.
    w.ms = () => 10;
    w.build("one"); w.lock = true;
    is("another bench runs", [night(w), w.launches.length], ["skipped", 0]);
    w.lock = false; w.next();
    w.build("two"); w.ms = (p) => (p === "two" ? 12 : 10); w.lostFocus = (n) => n === 2;
    is("the focus lost in the night", [w.next(), w.launches.length, w.bugs().includes("nightly")], ["disturbed", 2, false]);
    w.lostFocus = (n) => n === 5;
    is("the focus lost while confirming", [w.next(), w.launches.length], ["disturbed", 5]);
    w.lostFocus = null;
    is("the same program, confirmed at last", [w.next(), w.launches.length], ["regressed", 10]);
    is("no run is repeated by itself", w.launches.every((a) => a[a.indexOf("--retries") + 1] === "0"), true);
  });
  world((w) => {
    // A bench that starts between two confirming runs is not waited for.
    w.ms = () => 10;
    w.build("one"); night(w);
    w.build("two"); w.ms = (p) => (p === "two" ? 12 : 10);
    let asked = 0;
    w.locked = () => ++asked === 3;
    is("the lock taken while confirming", [w.next(), w.launches.length], ["disturbed", 3]);
  });
  world((w) => {
    // An old program that crashes is no disturbance: said once, then the new one is the baseline.
    w.ms = () => 10;
    w.build("one"); night(w);
    w.build("two"); w.ms = (p) => (p === "two" ? 12 : 10); w.crash = (p, whole) => p === "one" && !whole;
    w.exit = 0;
    is("a window closed by hand is no broken program", [w.next(), w.launches.length], ["disturbed", 3]);
    w.exit = 101; w.launches.length = 1;
    is("the old program no longer runs", [w.next(), w.launches.length, brief(w.root).includes("no longer runs")], ["unconfirmed", 4, true]);
    is("and is not tried every night", [w.next(), w.launches.length], ["same", 4]);
    w.build("three"); w.crash = (p, whole) => p === "three" && !whole; w.ms = (p) => (p === "three" ? 14 : 12);
    is("a new program that crashes keeps the old baseline", [w.next(), w.history().at(-1).status], ["unconfirmed", "unconfirmed"]);
  });
  world((w) => {
    // A suspicion survives a disturbed night, and noise in another case does not hide it.
    w.ms = () => 10;
    w.build("one"); night(w);
    w.build("two");
    const slow = (p, s, q) => p === "two" && s === "balmora" && q === "high";
    w.ms = (p, s, q) => (slow(p, s, q) ? 11 : 10); w.lostFocus = (n) => n === 3;
    is("disturbed", [w.next(), w.copies()], ["disturbed", 2]);
    w.lostFocus = null;
    w.ms = (p, s, q, n) => (slow(p, s, q) ? 11 : n === 4 && s === "seyda_neen" ? 13 : 10);
    is("the old suspicion first", [w.next(), brief(w.root).includes("balmora high: median frame")], ["regressed", true]);
  });
  world((w) => {
    // The old program is gone: every case gets the new baseline, not only the worst.
    w.ms = () => 10;
    w.build("one"); night(w);
    for (const f of readdirSync(dirname(w.exe))) if (COPY.test(f)) rmSync(join(dirname(w.exe), f));
    w.build("two"); w.ms = () => 12;
    is("the program is gone", [w.next(), w.history().slice(-6).every((r) => r.status === "first")], ["unconfirmed", true]);
    w.build("three");
    is("and is not said again", w.next(), "ok");
  });
  is("both pairs and the mean", [[10, 11, 10, 11], [10, 11.5, 10, 9.9], [10, 10.4, 10, 10.4]].map(confirmed), [true, false, false]);
  console.log(failed ? `${failed} failed` : "nightly_bench: self-test ok");
  return failed ? 1 : 0;
}

function main() {
  const args = process.argv.slice(2);
  if (args.includes("--self-test")) return selfTest();
  const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
  if (args.includes("--brief")) { const line = brief(root); if (line) console.log(line); return 0; }
  const known = args.filter((a, i) => a !== "--dry-run" && a !== "--exe" && args[i - 1] !== "--exe");
  if (known.length) { console.error(`unknown: ${known.join(" ")} (see the head of this file)`); return 2; }
  const target = process.env.CARGO_TARGET_DIR || join(root, "target");
  const exe = resolve(args.includes("--exe") ? args[args.indexOf("--exe") + 1] : join(target, "profiling", process.platform === "win32" ? "bevyrrowind.exe" : "bevyrrowind"));
  const status = night({
    root, exe, now: new Date(), sha: hashFile, log: console.log,
    git: (...a) => { const r = spawnSync("git", a, { cwd: root, encoding: "utf8" }); return r.status === 0 ? r.stdout.trim() : ""; },
    // The suite would wait for that bench without end. A lock whose process is gone is the suite's to take over.
    locked: () => {
      const lock = join(root, ".sessions/bench.lock");
      const pid = existsSync(lock) && Number(/\bpid\b\D*(\d+)/.exec(readFileSync(lock, "utf8"))?.[1]);
      if (!pid) return false;
      try { process.kill(pid, 0); return true; } catch (e) { return e.code === "EPERM"; }
    },
    // Scenario paths are relative to bevyrrowind/.
    launch: (program, a, logFile) => {
      const fd = openSync(logFile, "w");
      try {
        const r = spawnSync(program, a, { cwd: join(root, "bevyrrowind"), stdio: ["ignore", fd, fd], windowsHide: true });
        if (r.error) appendFileSync(logFile, `${r.error.message}\n`);
      } finally { closeSync(fd); }
    },
  }, args.includes("--dry-run"));
  return status === "failed" ? 1 : 0;
}

process.exitCode = main();
