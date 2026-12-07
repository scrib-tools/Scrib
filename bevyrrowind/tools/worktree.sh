#!/usr/bin/env bash
# Git worktrees: OFF since 2026-12-08 (owner: one checkout, one build folder; CONTRIBUTING.md "Parallel sessions").
# A worktree is a second checkout on its own branch, so one session's half-done edit never breaks another's build.
#
#   bash bevyrrowind/tools/worktree.sh take <slot> <name> [base]  # reuse a warm worktree: branch wt/<name> from base (main)
#   bash bevyrrowind/tools/worktree.sh new <name> [base]   # refuses unless SCRIB_WT_MAX (default 0) allows it
#   bash bevyrrowind/tools/worktree.sh init [dir]          # give an existing worktree (e.g. an Agent-tool one) its target
#   bash bevyrrowind/tools/worktree.sh list
#   bash bevyrrowind/tools/worktree.sh rm <name|dir>       # removes the checkout and its build folder; keeps the branch
#
# Each worktree needs its OWN target folder. Cargo names a path crate's artifacts by its path relative to the
# workspace root and checks freshness by mtime, so two checkouts sharing one target would reuse each other's
# builds of the same crate. The build folder is C:\cargo-target\scrib-wt\<name> (D: is nearly full), reached
# through `target` junctions like the main checkout's. A new worktree's first build compiles the whole workspace
# (2026-12-01: 18-30 min, 20-40 GB). Until 2026-12-08 worktrees were a fixed pool (owner 2026-12-01): at most 3 (the
# build-agent cap) exist, each keeps its build folder warm for good, and new work takes a clean slot with `take`
# (a branch switch: only what differs from that slot's last build recompiles). `new` refuses once the pool is full.
# Builds still go through tools/cargo_turn.sh, which uses the main checkout's queue from any worktree.
set -e
main="$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")"
wt_root="${SCRIB_WT_ROOT:-D:/Gamedev/scrib-wt}"
tgt_root="${SCRIB_WT_TARGETS:-C:/cargo-target/scrib-wt}"

junction() { # <link> <target>: a directory junction (no admin needed), never a copy
    [ -e "$1" ] && return 0
    MSYS2_ARG_CONV_EXCL="*" cmd /c mklink /J "$(cygpath -w "$1")" "$(cygpath -w "$2")" > /dev/null
}
unjunction() { # remove only the link, never what it points to (CLAUDE.local.md: never rm -rf a junction)
    [ -e "$1" ] || [ -L "$1" ] || return 0
    MSYS2_ARG_CONV_EXCL="*" cmd /c rmdir "$(cygpath -w "$1")"
}

init() {
    local dir name t
    dir="$(cd "${1:-.}" && git rev-parse --show-toplevel)"
    [ "$(cd "$dir" && pwd -W 2>/dev/null || pwd)" != "$(cd "$main" && pwd -W 2>/dev/null || pwd)" ] \
        || { echo "worktree: $dir is the main checkout" >&2; exit 1; }
    name="$(basename "$dir")"
    t="$tgt_root/$name"
    mkdir -p "$t"
    for link in target bevyrrowind/target superfargoth/target; do junction "$dir/$link" "$t"; done
    # Machine notes are untracked; the worktree's sessions need them too.
    [ -f "$main/CLAUDE.local.md" ] && [ ! -f "$dir/CLAUDE.local.md" ] && cp "$main/CLAUDE.local.md" "$dir/"
    echo "worktree: $dir builds into $t"
}

pool_size() { git -C "$main" worktree list --porcelain | grep -c '^worktree ' | awk '{print $1 - 1}'; }

case "$1" in
    take)
        [ -n "$2" ] && [ -n "$3" ] || { echo "usage: worktree.sh take <slot name|dir> <name> [base]" >&2; exit 2; }
        dir="$2"; [ -d "$dir" ] || dir="$wt_root/$2"
        [ -d "$dir" ] || { echo "worktree: no slot $2 (worktree.sh list)" >&2; exit 1; }
        if [ -n "$(git -C "$dir" status --porcelain --untracked-files=no)" ]; then
            echo "worktree: slot $dir has uncommitted changes; commit or stash them first (never discard someone's work)" >&2
            exit 1
        fi
        base="${4:-main}"
        if git -C "$main" show-ref --verify --quiet "refs/heads/wt/$3"; then
            git -C "$dir" checkout "wt/$3" && git -C "$dir" merge --no-edit "$base"
        else
            git -C "$dir" checkout -b "wt/$3" "$base"
        fi
        echo "worktree: slot $dir now on wt/$3 (its build folder stays warm). Merge into main from the main checkout when done."
        ;;
    new)
        [ -n "$2" ] || { echo "usage: worktree.sh new <name> [base]" >&2; exit 2; }
        max="${SCRIB_WT_MAX:-0}"
        if [ "$(pool_size)" -ge "$max" ]; then
            echo "worktree: refused ($(pool_size) of $max allowed). Work on a branch in the main checkout (owner 2026-12-08):" >&2
            echo "  git checkout -b wt/$2" >&2
            git -C "$main" worktree list >&2
            exit 1
        fi
        dir="$wt_root/$2"
        mkdir -p "$wt_root"
        git -C "$main" worktree add -b "wt/$2" "$dir" "${3:-HEAD}"
        init "$dir"
        echo "worktree: branch wt/$2. Work and build there; merge into main from the main checkout when done."
        ;;
    init) init "$2" ;;
    list) git -C "$main" worktree list ;;
    rm)
        [ -n "$2" ] || { echo "usage: worktree.sh rm <name|dir>" >&2; exit 2; }
        dir="$2"; [ -d "$dir" ] || dir="$wt_root/$2"
        dir="$(cd "$dir" && pwd)"; name="$(basename "$dir")"
        for link in target bevyrrowind/target superfargoth/target; do unjunction "$dir/$link"; done
        # A slot's "animation packs" may be a link to the main checkout's: unlink it, or the removal could follow it.
        [ -L "$dir/animation packs" ] && unjunction "$dir/animation packs"
        git -C "$main" worktree remove "$dir"
        rm -rf "${tgt_root:?}/$name"
        # clippy/check build in <target>-check (cargo_turn.sh check lane).
        rm -rf "${tgt_root:?}/${name:?}-check"
        echo "worktree: removed $dir and its build folders; the branch is kept (git branch -d wt/$name when merged)"
        ;;
    *) sed -n '2,15p' "$0"; exit 2 ;;
esac
