#!/usr/bin/env python3
"""Bake some of the original's 3D models into data/models.txt.

The follow and first person views draw them flat shaded, one colour a polygon.
Each polygon keeps the mean colour of its texture, or takes the army's colour
at the texture's own brightness, by what the texture shows (`paint`).

Model files (.gmod, `g1_base_object_loader_class::load` in golg__obj3d.cpp):
the section directory of the levels, then sections 18 (quads), 19 (texture
names) and 20 (vertices, per animation frame; the first is used).

Lines written, in the model's own units (10 to a map cell in the original):
  model NAME
  v X Y Z                    x ahead, z up
  p own R G B V V V [V]      the texture's own colour
  p body PERCENT V V V [V]   the army's colour, this bright
  p mark PERCENT V V V [V]   the army's lighter colour, this bright

Usage: tools/models.py [references/Golgotha dir]  (needs Pillow)
"""
import os
import re
import struct
import sys

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
REF = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "../../../references/Golgotha")
FORK = os.path.join(REF, "golgotha-forever")
OUT = os.path.join(HERE, "../data/models.txt")

MODELS = ["supertankbase", "supertanktop_full", "peon_body", "peon_turret", "garage", "heli_body", "heli_blades"]
QUADS, TEXTURES, VERTS = 18, 19, 20

files = {os.path.splitext(f)[0].lower(): f for f in sorted(os.listdir(os.path.join(FORK, "textures")))}


def mean_rgb(stem):
    img = Image.open(os.path.join(FORK, "textures", files[stem])).convert("RGB")
    return img.resize((1, 1), Image.Resampling.BOX).getpixel((0, 0))


def paint(stem):
    """What colours a polygon with this texture; None leaves it out."""
    if stem == "pink":  # the colour key: a hole
        return None
    if re.search(r"tread|underbelly|exaust|hole|window|vents|blades|^factory|^iron|smoketop$", stem):
        # (the garage's brick walls have windows in them, but are walls)
        return "body" if stem.startswith("bricksmokeside") else "own"
    # the original painted its "tint" textures in the player's colour
    return "mark" if re.search(r"^tint|^cpod|^crockets", stem) else "body"


def load(name):
    data = open(os.path.join(FORK, "objects", name + ".gmod"), "rb").read()
    count = struct.unpack_from("<I", data, 4)[0]
    sections = dict(struct.unpack_from("<II", data, 8 + 8 * i) for i in range(count))
    at = sections[TEXTURES]
    n = struct.unpack_from("<H", data, at)[0]
    at += 2
    stems = []
    for _ in range(n):
        size = struct.unpack_from("<H", data, at)[0]
        path = data[at + 2 : at + 2 + size].split(b"\0")[0].decode("latin1")
        stems.append(os.path.splitext(re.split(r"[/\\]", path)[-1])[0].lower())
        at += 2 + size
    at = sections[QUADS] + 2
    quads = []
    for i in range(n):
        # four of (vertex, u, v), then scale, flags and the normal
        refs = [struct.unpack_from("<H", data, at + 10 * j)[0] for j in range(4)]
        quads.append(([r for r in refs if r != 0xFFFF], stems[i]))
        at += 58
    at = sections[VERTS]
    nv, _, size = struct.unpack_from("<HHH", data, at)
    at += 6 + size + 2
    return [struct.unpack_from("<3f", data, at + 24 * i) for i in range(nv)], quads


out = ["# Golgotha's models (public domain), baked by tools/models.py"]
for name in MODELS:
    verts, quads = load(name)
    quads = [(refs, paint(stem), mean_rgb(stem)) for refs, stem in quads if paint(stem)]
    light = [sum(c) / 3 for _, kind, c in quads if kind != "own"]
    middle = sum(light) / len(light) if light else 1
    out.append(f"model {name}")
    out += ["v %.3f %.3f %.3f" % v for v in verts]
    for refs, kind, c in quads:
        how = "%d %d %d" % c if kind == "own" else "%d" % max(70, min(130, round(100 * sum(c) / 3 / middle)))
        out.append(f"p {kind} {how} " + " ".join(map(str, refs)))
    print(name, len(verts), "vertices,", len(quads), "polygons")
open(OUT, "w").write("\n".join(out) + "\n")
