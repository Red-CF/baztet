# One-shot: append idle frames (8, 9) to every sprite set by recombination:
# idle0 = f0 body (tail up) + f4 legs (planted); idle1 = f5 body (tail down)
# + f4 legs. Zero new art strokes — the sheet's own recombination.
import re

SHEET = "crates/baztet/src/sprites/gato_silueta.txt"

lines = open(SHEET).read().split("\n")

# parse
sets = {}
current = None
for line in lines:
    if line.startswith("@@ "):
        m = re.match(r"@@ (\d+)x(\d+) (derecha|izquierda)", line)
        current = (m.group(1), m.group(3)) if m else None
        if current:
            sets[current] = []
    elif current is not None:
        sets[current].append(line)

LEG_ROWS = {"32": 3, "24": 2, "18": 2}
sizes = {"32": (32, 12), "24": (24, 9), "18": (18, 7)}

out = []
for (w, d), frames in sets.items():
    n_legs = LEG_ROWS[w]
    head = len(sizes[w][1]) - n_legs
    f0, f4, f5 = frames[0], frames[4], frames[5]
    idle0 = f0[:head] + f4[head:]
    idle1 = f5[:head] + f4[head:]
    for idx, frame in ((8, idle0), (9, idle1)):
        out.append(f"@@ {w}x{sizes[w][1]} {d} {idx}")
        out.extend(line[: sizes[w][0]].rstrip() for line in frame)

with open(SHEET, "a") as f:
    f.write("\n" + "\n".join(out) + "\n")
print(f"appended {len(sets) * 2} idle frames")
