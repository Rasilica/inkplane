"""Packs the icons of the npm package `lucide-static` into one file: lucide.py PACKAGE_FOLDER OUT.zst

One line for each icon: its names, words to find it by, and what is inside its SVG, between tabs."""
import json, pathlib, re, subprocess, sys

package, out = pathlib.Path(sys.argv[1]), sys.argv[2]
tags = json.loads((package / "tags.json").read_text())


def inside(path):
    text = path.read_text()
    return re.sub(r"\s+", " ", text[text.index(">", text.index("<svg")) + 1 : text.rindex("</svg>")]).replace("> <", "><").replace(" />", "/>").strip()


names = {}
for file in sorted((package / "icons").glob("*.svg")):
    names.setdefault(inside(file), []).append(file.stem)
lines = []
for body, found in names.items():
    # The name that has tags is the current one, the others are older.
    found.sort(key=lambda name: (name not in tags, name))
    lines.append("\t".join([",".join(found), ",".join(t.replace(",", " ") for t in tags.get(found[0], [])), body]))
subprocess.run(["zstd", "-19", "--ultra", "-22", "-q", "-f", "-o", out], input="\n".join(sorted(lines)).encode(), check=True)
