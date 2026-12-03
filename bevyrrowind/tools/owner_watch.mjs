#!/usr/bin/env node
// What happened in the owner's window, as a short timeline (owner 2026-12-03: "you're absolutely blind to whatever is
// happening here"). Reads the log of an `owner_launch.sh` run and keeps what a check is about: the owner's actions in
// the kit, game events (hits, pushes, Delirium, combat, AI, animation...), warnings and errors; drops the noise (audio
// one-shots, pipeline compiles, texture rebinds, tunables catalog warnings, joint dumps, kit sliders that didn't move).
//
//   node bevyrrowind/tools/owner_watch.mjs                 # timeline of the latest launch so far, then exit
//   node bevyrrowind/tools/owner_watch.mjs --follow        # stream it until the owner closes the game, then exit
//   node bevyrrowind/tools/owner_watch.mjs --grep "delirium|hit push"   # narrow further (regex, case-insensitive)
//   node bevyrrowind/tools/owner_watch.mjs <path/to/last.log | owner dir>
//
// The session talking to the owner starts `--follow` in the background right after the launch: its end is the signal
// that the window closed, and its output is the run's timeline. The full timeline is also written next to the log
// (`timeline.txt`). The latest launch is the one `owner_launch.sh` recorded in `$TEMP/bw-owner-latest`.
import { readFileSync, writeFileSync, existsSync, statSync, readdirSync, openSync, readSync, closeSync } from "node:fs";
import { join, dirname } from "node:path";
import { execFileSync } from "node:child_process";
import { tmpdir } from "node:os";

const args = process.argv.slice(2);
const follow = args.includes("--follow");
const gi = args.indexOf("--grep");
const narrow = gi >= 0 ? new RegExp(args[gi + 1], "i") : null;
const pathArg = args.find((a, i) => !a.startsWith("--") && !(gi >= 0 && i === gi + 1));

const TEMP = process.env.TEMP || tmpdir();
function latestDir() {
    const ptr = join(TEMP, "bw-owner-latest");
    if (existsSync(ptr)) {
        const d = readFileSync(ptr, "utf8").split(/\r?\n/)[0].trim();
        if (d && existsSync(d)) return d;
    }
    const dirs = readdirSync(TEMP).filter((d) => d.startsWith("bw-owner-") && existsSync(join(TEMP, d, "last.log")));
    dirs.sort((a, b) => statSync(join(TEMP, b, "last.log")).mtimeMs - statSync(join(TEMP, a, "last.log")).mtimeMs);
    return dirs.length ? join(TEMP, dirs[0]) : null;
}
let log = pathArg ? (pathArg.endsWith(".log") ? pathArg : join(pathArg, "last.log")) : null;
if (!log) {
    const d = latestDir();
    if (!d) {
        console.error("owner_watch: no owner launch found in %TEMP%");
        process.exit(2);
    }
    log = join(d, "last.log");
}
const dir = dirname(log);

// Modules whose INFO lines are noise for a check. Their WARN/ERROR lines still show.
const NOISE = [
    /^sf_audio_bevy/, /pipeline_watch$/, /^bevy_pbr::precache/, /^sf_texture_bevy/, /^sf_world_bevy::(catalog_warm|mesh_slabs|compile_pool)/,
    /^sf_diag_bevy::textures/, /^delirium::nmrs/, /^bevy_winit/, /^bevy_render::renderer/, /^wgpu/, /^naga/,
];
// Periodic gauges (printed every few seconds whatever happens): kept out of the timeline, their last value is
// printed at the end. Key = the line's words before its first number.
const GAUGES = [/^physics: \d+ bodies/, /^walkers\b/, /^shapes: \d+ sets/, /^greeting: \d+ (in reach|greeted)/, /^head track:/,
    /^reveal: loading \+/, /^actors: \d+ re-homed/, /^pipelines:/];
const gauges = new Map();
const NOISE_MSG = [/is declared but not in mw_devtools_bevy::perf::tunables::CATALOG/, /^\[kit\] .*: (.+) -> \1$/];
// eslint-disable-next-line no-control-regex
const ANSI = /\x1b\[[0-9;]*m/g;
const LINE = /^(\d{4}-\d\d-\d\dT(\d\d):(\d\d):(\d\d)\.\d+Z)\s+(TRACE|DEBUG|INFO|WARN|ERROR)\s+([\w:]+):\s?(.*)$/;

let t0 = null;
let last = null;
let repeat = 0;
const timeline = [];
const emit = (s) => {
    timeline.push(s);
    if (follow) console.log(s);
};
const flushRepeat = () => {
    if (repeat > 0) emit(`        (x${repeat + 1})`);
    repeat = 0;
};
const clock = (h, m, s) => {
    const t = (+h) * 3600 + (+m) * 60 + (+s);
    if (t0 === null) t0 = t;
    const d = Math.max(0, t - t0);
    return `${String(Math.floor(d / 60)).padStart(2, "0")}:${String(d % 60).padStart(2, "0")}`;
};
let header = 0;
// Loading is not the check: until the scene is ready only errors show (warnings are counted), and the clock starts
// at the ready line, so 00:00 is the moment the owner can play.
const READY = /ready.*after start|reveal: loading held/;
let ready = false;
let startupWarns = 0;
function take(raw) {
    const l = raw.replace(ANSI, "").replace(/\r$/, "");
    if (!l.trim()) return;
    const m = l.match(LINE);
    if (!m) {
        // The launcher's header (scene, command, look for) and panics / backtraces.
        if (t0 === null && header < 4) {
            header++;
            emit(l);
        } else if (/panicked|^thread '|^error[:[]/i.test(l)) emit(`  !! ${l}`);
        return;
    }
    const [, , h, mi, s, level, target, msg] = m;
    const loud = level === "WARN" || level === "ERROR";
    if (level === "DEBUG" || level === "TRACE") return;
    if (!ready) {
        if (READY.test(msg)) {
            ready = true;
            emit(`00:00 ready: ${msg}${startupWarns ? ` (loading: ${startupWarns} warnings not shown)` : ""}`);
            clock(h, mi, s);
        } else if (level === "ERROR") emit(`  loading ERROR ${target}: ${msg}`);
        else if (level === "WARN") startupWarns++;
        return;
    }
    if (NOISE_MSG.some((r) => r.test(msg))) return;
    if (!loud && NOISE.some((r) => r.test(target))) return;
    if (!loud && GAUGES.some((r) => r.test(msg))) {
        gauges.set(msg.split(/\d/)[0].trim(), `${clock(h, mi, s)} ${msg}`);
        return;
    }
    const short = target.replace(/_bevy\b/g, "").split("::").slice(-1)[0];
    const text = `${loud ? `${level} ` : ""}${short}: ${msg}`;
    if (narrow && !narrow.test(`${target} ${msg}`)) {
        clock(h, mi, s);
        return;
    }
    if (text === last) {
        repeat++;
        return;
    }
    flushRepeat();
    last = text;
    emit(`${clock(h, mi, s)} ${text}`);
}

function gameRunning() {
    // The owner's exe lives in its own %TEMP% folder: match on the path, so an agent's headless `bake` doesn't count.
    try {
        const out = execFileSync("powershell", ["-NoProfile", "-Command",
            "Get-CimInstance Win32_Process -Filter \"Name='bevyrrowind.exe'\" | ForEach-Object { $_.ExecutablePath }"], { encoding: "utf8" });
        const want = dir.replace(/\//g, "\\").toLowerCase();
        return out.split(/\r?\n/).some((p) => p.trim() && p.toLowerCase().startsWith(want));
    } catch {
        return false;
    }
}

const finish = (why) => {
    flushRepeat();
    if (gauges.size) {
        emit("-- gauges, last value --");
        for (const g of gauges.values()) emit(`   ${g}`);
    }
    writeFileSync(join(dir, "timeline.txt"), `${timeline.join("\n")}\n`);
    if (!follow) console.log(timeline.join("\n"));
    console.log(`owner_watch: ${why}; ${timeline.length} lines kept (full: ${join(dir, "timeline.txt")})`);
};

if (!follow) {
    readFileSync(log, "utf8").split("\n").forEach(take);
    finish(gameRunning() ? "game still open" : "game closed");
    process.exit(0);
}

// Follow: read what's there, then poll for growth until the owner's exe is gone.
let pos = 0;
let rest = "";
const pump = () => {
    if (!existsSync(log)) return;
    const size = statSync(log).size;
    if (size <= pos) return;
    const fd = openSync(log, "r");
    const buf = Buffer.alloc(size - pos);
    readSync(fd, buf, 0, buf.length, pos);
    closeSync(fd);
    pos = size;
    const parts = (rest + buf.toString("utf8")).split("\n");
    rest = parts.pop();
    parts.forEach(take);
};
console.log(`owner_watch: following ${log}`);
let misses = 0;
const tick = () => {
    pump();
    if (gameRunning()) misses = 0;
    else if (++misses >= 3) {
        pump();
        if (rest) take(rest);
        finish("game closed");
        process.exit(0);
    }
    setTimeout(tick, 2000);
};
tick();
