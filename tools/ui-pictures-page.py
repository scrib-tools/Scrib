#!/usr/bin/env python3
"""The pictures of `ui_pictures` (bevyrrowind/crates/mw_boot_bevy/examples/ui_pictures.rs) as one self-contained page, before beside now.

python3 tools/ui-pictures-page.py <page.html> --now <folder>/quiet [--before <folder>/morrowind] [--note "<hash, date>"]

Without --before the page's own "before" pictures are kept, so later runs need only the new ones. Needs Pillow. Stays under 8 MB.
"""
import argparse, base64, html, io, pathlib, re, sys
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from PIL import Image

STATES = ["rest", "hover", "click", "keys", "pad", "long", "1280x720", "2560x1440", "text-75", "text-150"]
WORDS = {"rest": "at rest", "hover": "mouse on it", "click": "clicked", "keys": "arrow keys", "pad": "pad", "long": "long names",
         "text-75": "text 75 %", "text-150": "text 150 %"}
LIMIT = 8_000_000

args = argparse.ArgumentParser()
args.add_argument("page", type=pathlib.Path)
args.add_argument("--now", type=pathlib.Path, required=True)
args.add_argument("--before", type=pathlib.Path)
args.add_argument("--note", default="")
args = args.parse_args()


def shrunk(job):
    file, width, quality = job
    with Image.open(file) as picture:
        picture = picture.convert("RGB")
        picture.thumbnail((width, width))
        out = io.BytesIO()
        picture.save(out, "WEBP", quality=quality, method=4)
    return "data:image/webp;base64," + base64.b64encode(out.getvalue()).decode()


def folder(side, root, quality):
    """Every picture of a run: the resting one large, the other states small."""
    jobs = {}
    for screen in sorted(p for p in root.iterdir() if p.is_dir()):
        for state in STATES if side == "now" else ["rest"]:
            if (file := screen / f"{state}.png").exists():
                jobs[f"{side}/{screen.name}/{state}"] = (file, 960 if state == "rest" else 480, quality)
    with ThreadPoolExecutor(4) as pool:
        return dict(zip(jobs, pool.map(shrunk, jobs.values())))


def page(quality):
    if args.before:
        shots = folder("before", args.before, quality)
    elif args.page.exists():
        shots = dict(re.findall(r'data-key="(before/[^"]+)" src="([^"]+)"', args.page.read_text(encoding="utf-8")))
    else:
        sys.exit("no --before, and no page yet to keep the old ones of")
    shots |= folder("now", args.now, quality)
    screens = sorted({key.split("/")[1] for key in shots})

    def picture(side, screen, state):
        src = shots.get(f"{side}/{screen}/{state}")
        name = WORDS.get(state, state)
        if not src:
            return f"<figure><p>{'new in the pictures' if side == 'before' else 'no picture'}</p><figcaption>{name}</figcaption></figure>"
        return f'<figure><img loading="lazy" alt="{screen}, {name}" data-key="{side}/{screen}/{state}" src="{src}"><figcaption>{name}</figcaption></figure>'

    rows, total = [], 0
    for screen in screens:
        file = args.now / screen / "findings.tsv"
        lines = file.read_text(encoding="utf-8").splitlines() if file.exists() else []
        # A row fifty times on the screen is one fault, and what a program found nothing to press on is none.
        counted = Counter(line for line in lines if not line.endswith("nothing to press"))
        found = [line + (f"\t{n} times" if n > 1 else "") for line, n in counted.items()]
        total += len(found)
        faults = "".join(f"<li>{html.escape(line.replace(chr(9), ' · '))}</li>" for line in found)
        faults = f"<details><summary>{len(found)} faults a program can see</summary><ul>{faults}</ul></details>" if found else ""
        states = "".join(picture("now", screen, s) for s in STATES[1:] if f"now/{screen}/{s}" in shots)
        rows.append(f'<section id="{screen}"><h2>{screen.replace("-", " ")}</h2><div class="pair"><div><h3>Before</h3>{picture("before", screen, "rest")}</div>'
                    f'<div><h3>Now</h3>{picture("now", screen, "rest")}</div></div><details><summary>The other states, now</summary><div class="states">{states}</div></details>{faults}</section>')
    menu = " ".join(f'<a href="#{s}">{s.replace("-", " ")}</a>' for s in screens)
    return f"""<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Every screen, before and now</title>
<style>
body{{margin:0;background:#17181b;color:#d6d8de;font:16px/1.5 system-ui,sans-serif;padding:24px}}
h1{{font-size:24px;margin:0}} h2{{font-size:19px;margin:40px 0 8px}} h3{{font-size:14px;font-weight:400;margin:0 0 4px;color:#9698a0}}
a{{color:#b4c8ec;margin-right:10px;display:inline-block}} p{{max-width:80ch}}
.pair{{display:grid;grid-template-columns:1fr 1fr;gap:12px}} .states{{display:grid;grid-template-columns:repeat(auto-fill,minmax(300px,1fr));gap:12px;margin:8px 0}}
@media(max-width:800px){{.pair{{grid-template-columns:1fr}}}}
figure{{margin:0}} img{{width:100%;display:block;cursor:zoom-in}} figcaption{{font-size:13px;color:#9698a0}} summary{{cursor:pointer;margin:8px 0}} li{{font-size:14px;overflow-wrap:anywhere}}
img.big{{position:fixed;inset:0;width:100vw;height:100vh;object-fit:contain;background:#000;z-index:1;cursor:zoom-out}}
</style></head><body>
<h1>Every screen, before and now</h1>
<p>{html.escape(args.note)}</p>
<p>Drawn by the real interface with made-up things in it. The original game's art is not here: frames, book pages and item icons are plain stand-ins, and
the main menu's picture or video is missing. Before is the look the game started in until now. A click makes a picture large. {len(screens)} screens, {total} faults a program can see.</p>
<nav>{menu}</nav>
{"".join(rows)}
<script>document.addEventListener("click",e=>e.target.tagName==="IMG"&&e.target.classList.toggle("big"))</script>
</body></html>
"""


for quality in (72, 60, 48, 36, 24):
    text = page(quality)
    if len(text.encode()) < LIMIT:
        args.page.write_text(text, encoding="utf-8", newline="\n")
        print(f"{args.page}: {len(text.encode()) / 1e6:.1f} MB at quality {quality}")
        break
else:
    sys.exit("over 8 MB even at the lowest quality")
