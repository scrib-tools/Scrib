#!/usr/bin/env node
// review_gate.mjs: enforces CONTRIBUTING "Look first, then one review, then one wide test run" (owner 2026-12-08).
// Node >= 18, no dependencies.
//
//   node tools/review_gate.mjs hook                           Claude Code PreToolUse hook on the Agent tool (stdin JSON)
//   node tools/review_gate.mjs look <scene> "<owner's words>" record the owner's look on the current branch
//   node tools/review_gate.mjs status                         what is recorded, and the last log lines
//
// The hook refuses a review agent when the owner's look at the branch is not recorded, or when the branch already had its
// review. On main, where branches don't separate the work, a look counts for 24 h and a review per session.
// Way through for a real exception (saves, data a bug could destroy, nothing the owner can see): a line
// `REVIEW-GATE: <reason>` in the agent's prompt. It is logged, so the owner can audit it.
// State: `.sessions/review-gate.json`, log: `.sessions/review-gate.log` (untracked, this machine only).
// Installed on the owner's machine in `.claude/settings.local.json` (untracked):
//   "hooks": { "PreToolUse": [{ "matcher": "Agent", "hooks": [{ "type": "command",
//     "command": "node \"$CLAUDE_PROJECT_DIR/tools/review_gate.mjs\" hook", "timeout": 15 }] }] }
import { appendFileSync, existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const dir = process.env.SCRIB_REVIEW_GATE_DIR ?? join(root, '.sessions');
const stateFile = join(dir, 'review-gate.json');
const logFile = join(dir, 'review-gate.log');
const MIN_REASON = 15; // characters: "ok" is not a reason
const MAIN_LOOK_MS = 24 * 3600 * 1000;

const now = () => new Date().toISOString();
const load = () => (existsSync(stateFile) ? JSON.parse(readFileSync(stateFile, 'utf8')) : {});
function save(state) {
  mkdirSync(dir, { recursive: true });
  writeFileSync(`${stateFile}.tmp`, `${JSON.stringify(state, null, 2)}\n`);
  renameSync(`${stateFile}.tmp`, stateFile);
}
function log(line) {
  mkdirSync(dir, { recursive: true });
  appendFileSync(logFile, `${now()}\t${line.replace(/\s+/g, ' ')}\n`);
}
const branch = () => process.env.SCRIB_REVIEW_GATE_BRANCH
  ?? execFileSync('git', ['-C', root, 'rev-parse', '--abbrev-ref', 'HEAD'], { encoding: 'utf8' }).trim();

/** A review agent: the reviewer role, or any agent whose short description starts with "review". */
const isReview = (input) => /(^|:)reviewer$/.test(input.subagent_type ?? '') || /^\s*(re-?)?review\b/i.test(input.description ?? '');

function deny(reason) {
  console.log(JSON.stringify({
    hookSpecificOutput: { hookEventName: 'PreToolUse', permissionDecision: 'deny', permissionDecisionReason: reason },
  }));
}

function hook() {
  const call = JSON.parse(readFileSync(0, 'utf8'));
  const input = call.tool_input ?? {};
  if (call.tool_name !== 'Agent' || !isReview(input)) return;
  const name = branch();
  const onMain = name === 'main';
  const state = load();
  const entry = (state[name] ??= {});
  const reviews = (entry.reviews ??= []);
  const session = call.session_id ?? 'unknown';
  const done = reviews.find((r) => !onMain || r.session === session);
  const looked = entry.look && (!onMain || Date.now() - Date.parse(entry.look.at) < MAIN_LOOK_MS);
  const why = done
    ? `${name} already had its review (${done.at}, "${done.what}"). One review and one fix round per session or branch.`
    : looked ? '' : `the owner's look at ${name} is not recorded. The owner sees it first, then comes the one review.`;
  const reason = /^[ \t]*REVIEW-GATE:[ \t]*(\S.*)$/m.exec(input.prompt ?? '')?.[1].trim() ?? '';
  if (why && reason.length < MIN_REASON) {
    log(`refused\t${name}\t${input.description ?? ''}\t${done ? 'second review' : 'no look'}`);
    deny(`Review refused: ${why} Rule: CONTRIBUTING.md "Look first, then one review, then one wide test run". `
      + `After a real look by the owner, record their words: node tools/review_gate.mjs look <scene> "<words>". For a real `
      + `exception (saves, data a bug could destroy, nothing the owner can see), put a line "REVIEW-GATE: <reason>" in the prompt; it is logged for the owner.`);
    return;
  }
  reviews.push({ at: now(), session, what: input.description ?? '', ...(why ? { exception: reason } : {}) });
  save(state);
  log(`${why ? 'exception' : 'allowed'}\t${name}\t${input.description ?? ''}\t${why ? reason : ''}`);
}

const [cmd, ...args] = process.argv.slice(2);
if (cmd === 'hook') {
  try {
    hook();
  } catch (e) {
    // A broken gate never blocks work, but says so.
    console.log(JSON.stringify({ systemMessage: `review_gate.mjs failed and let the call through: ${e.message}` }));
  }
} else if (cmd === 'look' && args.length === 2 && args.every((a) => a.trim())) {
  const state = load();
  const name = branch();
  (state[name] ??= {}).look = { at: now(), scene: args[0], words: args[1] };
  save(state);
  log(`look\t${name}\t${args[0]}\t${args[1]}`);
  console.log(`look recorded on ${name}: ${args[0]}`);
} else if (cmd === 'status') {
  console.log(JSON.stringify(load(), null, 2));
  if (existsSync(logFile)) console.log(readFileSync(logFile, 'utf8').trimEnd().split('\n').slice(-10).join('\n'));
} else {
  console.error('usage: node tools/review_gate.mjs hook | look <scene> "<owner\'s words>" | status');
  process.exit(2);
}
