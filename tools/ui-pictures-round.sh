#!/bin/bash
# One round of the interface pictures (docs/briefs/ui/pictures.md): merge claude/ui, test, draw every screen, make the page, push the branch claude/ui-pictures;
# into claude/ui only when no code came in after the tests began. Red tests or a screen that is not drawn: no page, nothing more is pushed.
#   bash tools/ui-pictures-round.sh <folder for pictures and logs> ["<last lines of the commit message>"]
S=${1:?a folder for pictures and logs}; A=${2:-}; mkdir -p "$S"
cd "$(dirname "$0")/.." || exit 1
[ "$(git branch --show-current)" = claude/ui-pictures ] || { echo "only on claude/ui-pictures"; exit 1; }
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
join(){ git fetch -q; git merge -q --no-edit -m "Merge claude/ui into claude/ui-pictures [skip ci]" origin/claude/ui || { echo CONFLICT; exit 1; }; }
join; tested=$(git rev-parse HEAD); git push -q origin claude/ui-pictures; hash=$(git log -1 --format=%h origin/claude/ui); echo "drawing $hash"
turn="bash bevyrrowind/tools/cargo_turn.sh"
# One target folder: the two builds follow each other; what they built then runs side by side.
$turn build -p mw_boot_bevy --example ui_pictures > "$S"/build.log 2>&1 || { grep -A5 '^error' "$S"/build.log | head -40; exit 1; }
$turn test -p sf_ui_screens --no-run > "$S"/testbuild.log 2>&1 || { grep -A5 '^error' "$S"/testbuild.log | head -40; exit 1; }
$turn test -p mw_boot_bevy --lib --no-run > "$S"/themebuild.log 2>&1 || { grep -A5 '^error' "$S"/themebuild.log | head -40; exit 1; }
rm -rf "$S/ui/quiet"
target/debug/examples/ui_pictures "$S"/ui --theme quiet > "$S"/draw.log 2>&1 & drawing=$!
$turn test -p mw_boot_bevy --lib ui_theme > "$S"/theme.log 2>&1 & theme=$!
$turn test -p sf_ui_screens > "$S"/test.log 2>&1; green=$?
wait $theme || green=1
wait $drawing; drawn=$?
grep -E '^(error|test result|test .*FAILED)|panicked' "$S"/test.log "$S"/theme.log | head -20
grep -E 'screens in|panicked' "$S"/draw.log
[ $green = 0 ] && [ $drawn = 0 ] || { echo 'STOPPED: red tests or missing pictures, no page, nothing pushed'; exit 1; }
P=docs/reviews/ui-pictures-2026-12-25.html
python3 tools/ui-pictures-page.py $P --now "$S"/ui/quiet --note "$hash, 25 December, $(TZ=Asia/Bangkok date +%H:%M) Bangkok"
python3 - "$hash" "$(TZ=Asia/Bangkok date +%H:%M)" <<'P'
import re,sys
p='docs/briefs/ui/pictures.md'; s=open(p,encoding='utf-8').read(); h,t=sys.argv[1:]
s=re.sub(r'[0-9a-f]{9} \(25 December, \d\d:\d\d Bangkok\)',f'{h} (25 December, {t} Bangkok)',s)
s=re.sub(r'(### Faults to point at, in )[0-9a-f]{9}',r'\g<1>'+h,s)
open(p,'w',encoding='utf-8').write(s)
P
git commit -q -m "Every screen in pictures at $hash [skip ci]

$A" -- $P docs/briefs/ui/pictures.md
join
git push origin claude/ui-pictures 2>&1 | tail -1
if git diff --quiet "$tested" HEAD -- . ':!docs'; then git push origin HEAD:claude/ui 2>&1 | grep -E 'claude/ui$|rejected'; else echo "claude/ui got new code while this ran: not pushed there"; fi
cd "$S"/ui/quiet; grep -vE 'nothing to press|moves on hover' */findings.tsv | sed 's,/findings.tsv:,\t,' | cut -c1-170 | awk -F'\t' '{k=$1 FS $3; if(c[k]++<1) print}'
