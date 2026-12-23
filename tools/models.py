#!/usr/bin/env python3
"""Bake the original's 3D models, and some of ours, into data/models.txt.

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
import functools
import math
import os
import re
import struct
import sys

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
REF = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "../../../references/Golgotha")
FORK = os.path.join(REF, "golgotha-forever")
OUT = os.path.join(HERE, "../data/models.txt")

# The original's models to bake, and which textures (by name, tried in this
# order) stay as they are, take the army's lighter colour, or its own colour.
# Whatever matches nothing stays as it is; so does everything about scenery.
OWN = r"tread|underbelly|exaust|hole|window|vents|blades|wheel|axel|glass|solid_black|engback|bottomfront|grills"
ARMY = {
    "supertankbase supertanktop_full peon_body peon_turret": (r"^tint", r"."),
    "heli_body heli_blades": (r"^cpod|^crockets", r"."),
    "rocket_truck rocket_truck_top": (r"sidetop|camotop", r"camo"),
    "elec_body elec_gun elec_wheel": (r"sidemid|door", r"^tint"),
    "trike_body trike_wheels": (r"^tintjet|^tintm113", r"m113|jet|rust"),
    "engineer_body engineer_back_wheels engineer_front_wheels": (r"straps|hatch|truktop", r"^truk"),
    "buster_body buster_rocket": (r"rocketsides", r"."),
    "bomb_truck": (r"radioactive", r"hubs|doors|borders"),
    "bridger_wheels": (r"$^", r"."),
    "super_cobra_body super_cobra_turret": (r"straps|mainbarrel|hatches", r"cobra"),
    "jet_body jet_engines": (r"^tind", r"."),
    "bomber": (r"engine", r"metal|panels"),
    "moneyplane": (r"engineside", r"wing"),
    "aagun_base aagun_turret": (r"straps", r"."),
    "tower_missile_bottom tower_missile_base tower_missile_launcher": (r"side-panels|wingtop", r"hubs|frnt"),
    "tower_electric_bottom tower_electric_base tower_electric_pod tower_electric_fingers": (r"cromeng|missles", r"hubs"),
    "supergun_base supergun_barrel": (r"^barrel", r"cement|buldiron"),
    "garage": (r"$^", r"^bricksmokeside"),
    "airbase": (r"radar", r"cement"),
    "bank": (r"$^", r"roof"),
    "mainbasepad": (r"platform", r"misslarm"),
    "takeover_pad": (r"$^", r"honycob|tankball"),
    "battleship": (r"$^", r"scararm"),
    "aircraftcarrier": (r"$^", r"topside"),
}
SCENERY = """chunk_supertankbase chunk_supertanktop chunk_peon_body chunk_peon_turret chunk_peon_barrel
    chunk_missiletruck_body chunk_missiletruck_launcher chunk_missiletruck_tread chunk_chopper_body
    chunk_chopper_tail chunk_chopper_blade chunk_trike_body chunk_trike_wheels chunk_trike_tread
    chunk_engineer_front chunk_engineer_rear chunk_engineer_tire garage_charred repair_base repair_turret repair_boom
    greecehouses1 greecehouses2 greecehouses3 ruinsruin ruinsruin2 building2squnderconst
    buildwarehouseloadingdock ruinsonepillar silobigfull2x2 ruinswall1 ruinswall2 ruinswall3 ruinstwopillar
    ruinstwopillar2 cabin_small deco_barrerblock jeruswallfull1 jeruswallfull2 bigwhitetent armycratebig armycratesml
    onelargecrate threelargecrates ruinsoneonly ruinstwoonly ruinscorner ruinspad greeceship1 greecetug deco_oilwell
    toilet deco_oiltanksandwell mainbasefull010698 deco_bridgebeam greecedockfull dockslant floorpad
    deco_metalbridgepole jerustemple1 templebigfull3x4 greclighthouse francecastle bridge_end waterpumpbuild
    builduglystuccolittlewin buildorange2backdoors moneycrate crate_health crate_missiles crate_bullets
    crate_minigun crate_money""".split()
MODELS = {name: rule for names, rule in ARMY.items() for name in names.split()} | {name: None for name in SCENERY}
# The crates' symbols average out to the same brown, so their lids take the
# color of what is in them (`Cargo::color` in src/world/crates.rs), the sides
# a little of it.
CRATES = {"crate_health": (90, 150, 255), "crate_missiles": (240, 240, 235), "crate_bullets": (240, 80, 60),
          "crate_minigun": (250, 215, 70), "crate_money": (90, 220, 110)}
QUADS, TEXTURES, VERTS = 18, 19, 20

files = {os.path.splitext(f)[0].lower(): f for f in sorted(os.listdir(os.path.join(FORK, "textures")))}


@functools.lru_cache(None)
def mean_rgb(stem):
    img = Image.open(os.path.join(FORK, "textures", files[stem])).convert("RGB")
    return img.resize((1, 1), Image.Resampling.BOX).getpixel((0, 0))


def fresh(c, stem):
    """A building's colour: a texture's mean is duller than the texture, so
    it gets some of its light and colour back; roof tiles are terracotta."""
    if stem == "charredvehicle":  # near black, and its shapes would not show
        return (66, 54, 49)
    if stem.startswith("tiletop"):
        return (204, 98, 72)
    grey = sum(c) / 3
    return tuple(max(0, min(250, round((grey + (v - grey) * 1.4) * 1.3))) for v in c)


def paint(stem, rule):
    """What colours a polygon with this texture; None leaves it out."""
    if stem == "pink":  # the colour key: a hole
        return None
    if rule:
        if re.search(OWN, stem) and not re.search(r"^bricksmokeside|^brocket", stem):
            return "own"
        for kind, pattern in zip(("mark", "body"), rule):
            if re.search(pattern, stem):
                return kind
    return "own"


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


class Shape:
    """A model of our own, polygon by polygon."""

    def __init__(self):
        self.verts, self.polys = [], []

    def poly(self, how, *points):
        self.polys.append((how, range(len(self.verts), len(self.verts) + len(points))))
        self.verts += points

    def box(self, side, top, x0, x1, y0, y1, z0, z1):
        self.prism(side, top, [(x0, y0), (x1, y0), (x1, y1), (x0, y1)], z0, z1)

    def prism(self, side, top, ring, z0, z1, taper=1.0, middle=None):
        """Upright walls on a ring of points, drawn in towards `middle`."""
        mx, my = middle or (sum(p[0] for p in ring) / len(ring), sum(p[1] for p in ring) / len(ring))
        upper = [(mx + (x - mx) * taper, my + (y - my) * taper) for x, y in ring]
        for i in range(len(ring)):
            j = (i + 1) % len(ring)
            wall = [(*ring[i], z0), (*ring[j], z0), (*upper[j], z1), (*upper[i], z1)]
            self.poly(side, *(wall if taper else wall[:3]))
        if taper and len(ring) <= 4:
            self.poly(top, *((x, y, z1) for x, y in upper))

    def loft(self, how, a, b, close=True):
        """Skin between two rings of as many 3D points; closed at the ends."""
        for i in range(len(a)):
            j = (i + 1) % len(a)
            self.poly(how, a[i], a[j], b[j], b[i])
        if close and len(a) == 4:
            self.poly(how, *a)
            self.poly(how, *b)

    def gable(self, wall, roof, x0, x1, y0, y1, eaves, ridge, along=True):
        """A house with a ridge along x (or across it)."""
        turn = (lambda x, y, z: (x, y, z)) if along else (lambda x, y, z: (y, x, z))
        if not along:
            x0, x1, y0, y1 = y0, y1, x0, x1
        m = (y0 + y1) / 2
        for y in (y0, y1):
            self.poly(wall, turn(x0, y, 0), turn(x1, y, 0), turn(x1, y, eaves), turn(x0, y, eaves))
            self.poly(roof, turn(x0, y, eaves), turn(x1, y, eaves), turn(x1, m, ridge), turn(x0, m, ridge))
        for x in (x0, x1):
            self.poly(wall, turn(x, y0, 0), turn(x, y1, 0), turn(x, y1, eaves), turn(x, y0, eaves))
            self.poly(wall, turn(x, y0, eaves), turn(x, y1, eaves), turn(x, m, ridge))


def ring(x, y, r, n, turn=0.0):
    return [(x + r * math.cos(turn + math.tau * i / n), y + r * math.sin(turn + math.tau * i / n)) for i in range(n)]


def palm(height, lean, turn):
    """The original's palms are see-through pictures on crossed squares,
    which one colour a polygon cannot show: a trunk and eight fronds, each
    rising from the crown and hanging down at its tip."""
    s = Shape()
    bark = "own 118 90 62"
    foot, waist, head = (0.0, 0.0), (lean * 0.35, height * 0.5), (lean, height)
    for (xa, za), (xb, zb), ra, rb in [(foot, waist, 0.2, 0.15), (waist, head, 0.15, 0.11)]:
        a, b = ring(xa, 0, ra, 4), ring(xb, 0, rb, 4)
        for i in range(4):
            j = (i + 1) % 4
            s.poly(bark, (*a[i], za), (*a[j], za), (*b[j], zb), (*b[i], zb))
    for i in range(8):
        at = turn + math.tau * i / 8
        c, d = math.cos(at), math.sin(at)
        lift = 0.45 if i % 2 else 0.1
        spot = lambda out, side, z: (lean + c * out - d * side, d * out + c * side, height + z)
        green = "own 74 150 66" if i % 2 else "own 48 116 52"
        s.poly(green, spot(0, 0, 0), spot(0.75, 0.3, lift), spot(0.75, -0.3, lift))
        s.poly(green, spot(0.75, 0.3, lift), spot(0.75, -0.3, lift), spot(1.55, 0, lift - 0.75))
    return s


def slab(x, y, z, rx, ry):
    """Four corners round a point, level."""
    return [(x + rx, y - ry, z), (x + rx, y + ry, z), (x - rx, y + ry, z), (x - rx, y - ry, z)]


def cranium():
    """A Nephilim's skull, looking along x."""
    bone, skull = "own 214 204 178", Shape()
    skull.loft(bone, slab(0.13, 0, 0.0, 0.13, 0.1), slab(0.12, 0, 0.18, 0.15, 0.16))
    skull.loft(bone, slab(0.06, 0, 0.18, 0.22, 0.2), slab(0.04, 0, 0.42, 0.23, 0.22), close=False)
    skull.loft(bone, slab(0.04, 0, 0.42, 0.23, 0.22), slab(0.0, 0, 0.56, 0.12, 0.12))
    for y in (-0.1, 0.1):
        skull.poly("own 26 20 22", (0.29, y - 0.065, 0.24), (0.29, y + 0.065, 0.24), (0.285, y + 0.055, 0.36), (0.285, y - 0.055, 0.36))
    skull.poly("own 60 50 46", (0.275, -0.07, 0.07), (0.275, 0.07, 0.07), (0.28, 0.07, 0.11), (0.28, -0.07, 0.11))
    return skull


def giant_bones():
    """The dead in the digs, map cells, as `sprites::paint_bones` lays them
    out: on their backs, heads along x, half in the ground. They were
    greater than any that still walk, but the skull is the same."""
    bone, worn = "own 214 204 178", "own 168 158 134"

    skull = cranium()  # face up, crown ahead
    skull.verts = [((z - 0.28) * 4.3, y * 4.3, x * 4.3 - 0.2) for x, y, z in skull.verts]
    yield "giant_skull", skull

    spine = Shape()
    for i in range(10):
        x = -2.44 + i * 0.5
        spine.box(worn, bone, x, x + 0.36, -0.2, 0.2, -0.3, 0.3)
        spine.box(worn, bone, x + 0.08, x + 0.28, -0.42, 0.42, -0.3, 0.14)
    yield "giant_spine", spine

    def rib(s, side, line):
        """A rib through points (out, up), swept back as it goes out."""
        rings = []
        for i, (out, up) in enumerate(line):
            r = 0.13 - 0.02 * i
            x = -0.9 * (min(out, 2.0) / 2) ** 2 - 0.12 * i
            rings.append([(x + r, side * out, up - r), (x + r, side * out, up + r), (x - r, side * out, up + r), (x - r, side * out, up - r)])
        for i in range(len(rings) - 1):
            s.loft(bone if i else worn, rings[i], rings[i + 1], close=i == len(rings) - 2)

    pair = Shape()
    for side in (1, -1):
        rib(pair, side, [(0.25, 0.1), (1.2, 0.3), (1.85, 0.95), (1.75, 1.65), (1.2, 2.1)])
    yield "giant_ribs", pair
    lone = Shape()  # fallen flat, its ends in the ground
    rib(lone, 1, [(0.2, -0.05), (0.8, 0.2), (1.5, 0.22), (2.1, -0.05)])
    yield "giant_rib", lone


def heap(colors, n, radius, high):
    """A heap of broken stone."""
    s = Shape()
    for i in range(n):
        a, r = i * 2.4, radius * math.sqrt(i / n)
        size, z = 0.62 - 0.32 * i / n, high * (1 - 0.87 * r / radius) + 0.03 * (i * 5 % 3)
        x, y = r * math.cos(a), r * math.sin(a)
        side, top = colors[i % len(colors)], colors[(i + 1) % len(colors)]
        s.prism(side, top, ring(x, y, size, 4 + i % 2, a), -0.2, z, taper=0.6)
        if i % 2:  # five sides have no lid of their own
            lid = ring(x, y, size * 0.6, 5, a)
            for k in range(1, 4):
                s.poly(top, (*lid[0], z), (*lid[k], z), (*lid[k + 1], z))
    return s


def more():
    """The rest of what is Calvary's own, map cells."""
    yield "rubble", heap(["own 150 132 108", "own 120 104 86", "own 178 160 132", "own 104 91 76"], 24, 1.6, 0.65)

    gold, deep, light = "own 214 168 58", "own 158 116 40", "own 255 226 140"
    box = Shape()  # a relic in its shrine: a gabled gold box on feet
    for x in (-0.26, 0.18):
        for y in (-0.16, 0.08):
            box.box(deep, deep, x, x + 0.08, y, y + 0.08, 0, 0.07)
    box.box(gold, light, -0.28, 0.28, -0.18, 0.18, 0.07, 0.3)
    for y in (-0.19, 0.19):  # arcading along the sides
        for x in (-0.2, -0.05, 0.1):
            box.poly(deep, (x, y, 0.1), (x + 0.1, y, 0.1), (x + 0.1, y, 0.25), (x, y, 0.25))
    for side in (1, -1):
        box.poly(light, (-0.3, side * 0.2, 0.3), (0.3, side * 0.2, 0.3), (0.3, 0, 0.47), (-0.3, 0, 0.47))
    for x in (-0.28, 0.28):
        box.poly(gold, (x, -0.18, 0.3), (x, 0.18, 0.3), (x, 0, 0.45))
    box.box(light, light, -0.02, 0.02, -0.02, 0.02, 0.45, 0.62)
    box.box(light, light, -0.02, 0.02, -0.07, 0.07, 0.53, 0.57)
    yield "relic", box

    lip = Shape()  # a cornice: a wave of snow about to break, downhill along x
    snow, under = "own 244 248 252", "own 168 186 208"
    outline = [(-0.9, -0.2), (-0.35, 0.42), (0.15, 0.62), (0.5, 0.5), (0.42, 0.36), (0.12, 0.3), (-0.05, -0.2)]
    cuts = []
    for i in range(7):
        y = -1.75 + 3.5 * i / 6
        k = math.sqrt(max(0.05, 1 - (y / 1.85) ** 2)) * (1 + 0.06 * (i * 3 % 4 - 1.5))
        cuts.append([(x * k - 0.1 * (1 - k), y, z * k) for x, z in outline])
    for a, b in zip(cuts, cuts[1:]):
        for j in range(len(outline) - 1):
            lip.poly(snow if j < 3 else under, a[j], a[j + 1], b[j + 1], b[j])
    for end in (cuts[0], cuts[-1]):
        for j in range(1, len(outline) - 1):
            lip.poly(under, end[0], end[j], end[j + 1])
    yield "cornice", lip

    wood, plank, sand = "own 120 90 58", "own 160 126 84", ["own 196 170 126", "own 176 150 110"]
    dig = Shape()  # the dig: a shored shaft, its winch and what came out of it
    for x0, x1, y0, y1 in [(-0.75, 0.75, -0.75, -0.6), (-0.75, 0.75, 0.6, 0.75), (-0.75, -0.6, -0.6, 0.6), (0.6, 0.75, -0.6, 0.6)]:
        dig.box(wood, plank, x0, x1, y0, y1, -0.2, 0.1)
    for y in (-0.68, 0.6):
        dig.box(wood, plank, -0.04, 0.04, y, y + 0.08, 0, 1.0)
    dig.box(wood, plank, -0.05, 0.05, -0.72, 0.72, 1.0, 1.1)
    dig.box("own 90 84 78", "own 110 104 96", -0.09, 0.09, -0.16, 0.16, 0.9, 1.0)
    for x, y, r in [(1.35, 0.4, 0.55), (1.25, -0.6, 0.42), (-1.3, -0.5, 0.5)]:
        dig.prism(sand[0], sand[1], ring(x, y, r, 7, r), -0.1, r * 0.8, taper=0)
    yield "digsite", dig

    duomo = Shape()  # Turin's: white front, the Shroud's chapel domed behind, brick campanile
    white, tile, brick, lead = "own 226 220 206", "own 186 104 76", "own 168 112 86", "own 112 122 130"
    duomo.gable(white, tile, -0.9, 0.45, -0.38, 0.38, 0.62, 0.86)
    duomo.prism(white, white, ring(0.75, 0, 0.48, 8, math.pi / 8), 0, 0.95)
    duomo.prism(lead, lead, ring(0.75, 0, 0.5, 8, math.pi / 8), 0.95, 1.3, taper=0.62)
    duomo.prism(lead, lead, ring(0.75, 0, 0.31, 8, math.pi / 8), 1.3, 1.55, taper=0.4)
    duomo.prism(white, lead, ring(0.75, 0, 0.12, 4), 1.55, 1.8, taper=0)
    duomo.box(brick, brick, -0.95, -0.65, 0.5, 0.8, 0, 1.55)
    duomo.prism(white, lead, [(-0.93, 0.52), (-0.67, 0.52), (-0.67, 0.78), (-0.93, 0.78)], 1.55, 1.85, taper=0)
    for y in (-0.2, -0.05, 0.1):
        duomo.poly("own 92 74 62", (-0.905, y, 0), (-0.905, y + 0.1, 0), (-0.905, y + 0.1, 0.26), (-0.905, y, 0.26))
    yield "building_duomo", duomo


def keyhole():
    """The broken paving round the pit (`sprites::in_keyhole` is its shape),
    and the heap of stone that is left once it is closed; map cells."""
    crust = ["own 74 62 80", "own 92 78 96", "own 60 50 68"]
    rim = Shape()
    n = 15
    for i in range(n):
        a0, a1 = math.tau * i / n + 0.03, math.tau * (i + 1) / n - 0.03
        h, inner, outer = 0.06 + 0.04 * (i * 7 % 4), 1.5 + 0.05 * (i * 5 % 3), 1.95 + 0.08 * (i * 3 % 4)
        at = lambda r, a: (r * math.cos(a), r * math.sin(a))
        slab = [at(inner, a0), at(outer, a0), at(outer, a1), at(inner, a1)]
        rim.prism(crust[i % 3], crust[(i + 1) % 3], slab, -0.3, h, taper=0.93)
    yield "keyhole_rim", rim
    yield "keyhole_shut", heap(crust, 16, 1.35, 0.62)


def reindeer():
    """A reindeer in parts, map cells, looking along x: `models::reindeer`
    puts them together."""
    coat, dark, pale, horn = "own 122 92 64", "own 84 62 44", "own 216 206 188", "own 206 190 158"
    body = Shape()  # from the middle of the belly line
    body.loft(pale, [(-0.29, y, z) for y, z in [(-0.06, 0.06), (0.06, 0.06), (0.06, 0.2), (-0.06, 0.2)]],
              [(-0.2, y, z) for y, z in [(-0.1, 0.0), (0.1, 0.0), (0.1, 0.25), (-0.1, 0.25)]])
    body.loft(coat, [(-0.2, y, z) for y, z in [(-0.1, 0.0), (0.1, 0.0), (0.1, 0.25), (-0.1, 0.25)]],
              [(0.16, y, z) for y, z in [(-0.11, -0.04), (0.11, -0.04), (0.1, 0.27), (-0.1, 0.27)]])
    body.loft(pale, [(0.16, y, z) for y, z in [(-0.11, -0.04), (0.11, -0.04), (0.1, 0.27), (-0.1, 0.27)]],
              [(0.27, y, z) for y, z in [(-0.05, 0.05), (0.05, 0.05), (0.05, 0.22), (-0.05, 0.22)]])
    yield "reindeer_body", body
    head = Shape()  # neck and head from the withers, antlers swept up
    head.loft(pale, [(0.02, y, z) for y, z in [(-0.06, -0.1), (0.06, -0.1), (0.05, 0.06), (-0.05, 0.06)]],
              [(0.17, y, z) for y, z in [(-0.04, 0.1), (0.04, 0.1), (0.04, 0.22), (-0.04, 0.22)]])
    head.loft(coat, [(0.14, y, z) for y, z in [(-0.05, 0.12), (0.05, 0.12), (0.045, 0.25), (-0.045, 0.25)]],
              [(0.36, y, z) for y, z in [(-0.03, 0.08), (0.03, 0.08), (0.03, 0.14), (-0.03, 0.14)]])
    for side in (1, -1):
        line = [(0.16, 0.03, 0.24), (0.08, 0.12, 0.38), (0.1, 0.2, 0.52), (0.2, 0.2, 0.62)]
        w = 0.016
        for (x0, y0, z0), (x1, y1, z1) in zip(line, line[1:]):
            head.poly(horn, (x0 - w, side * y0, z0), (x0 + w, side * y0, z0), (x1 + w, side * y1, z1), (x1 - w, side * y1, z1))
            head.poly(horn, (x0, side * y0 - w, z0), (x0, side * y0 + w, z0), (x1, side * y1 + w, z1), (x1, side * y1 - w, z1))
        head.poly(horn, (0.08, side * 0.12, 0.36), (0.08, side * 0.12, 0.41), (0.24, side * 0.1, 0.44))
        head.poly(horn, (0.1, side * 0.2, 0.5), (0.1, side * 0.2, 0.55), (-0.03, side * 0.22, 0.62))
    yield "reindeer_head", head
    for name, how, a, b, length in [("reindeer_leg", coat, 0.045, 0.03, 0.18), ("reindeer_shank", dark, 0.026, 0.024, 0.18)]:
        s = Shape()
        s.loft(how, slab(0, 0, 0.03, a, a * 0.8), slab(0, 0, -length, b, b))
        yield name, s


def nephilim():
    """A Nephilim in parts, map cells, each hung from its own joint and
    looking along x: `models::giant` puts them together in a pose. Gaunt and
    ashen, the bone showing at skull, ribs and spine."""
    skin, dark, bone = "own 142 134 125", "own 104 97 92", "own 214 204 178"

    body = Shape()  # from the hips up to the neck
    body.loft(dark, slab(0.0, 0, -0.2, 0.19, 0.4), slab(0.0, 0, 0.12, 0.17, 0.3))
    body.loft(skin, slab(0.0, 0, 0.12, 0.17, 0.3), slab(0.03, 0, 0.5, 0.24, 0.46), close=False)
    body.loft(skin, slab(0.03, 0, 0.5, 0.24, 0.46), slab(0.02, 0, 0.92, 0.27, 0.72), close=False)
    body.loft(skin, slab(0.02, 0, 0.92, 0.27, 0.72), slab(0.04, 0, 1.12, 0.14, 0.34))
    for z, half, out in [(0.46, 0.3, 0.275), (0.62, 0.38, 0.29), (0.78, 0.44, 0.3)]:
        for y0, y1 in [(-half, -0.05), (0.05, half)]:  # ribs over the chest
            body.poly("own 236 226 198", (out, y0, z), (out, y1, z), (out, y1, z + 0.07), (out, y0, z + 0.07))
    for z in (0.2, 0.4, 0.6, 0.8, 1.0):  # the spine, in knobs
        back = 0.14 + 0.13 * min(1, max(0, (z - 0.12) / 0.5)) if z < 0.95 else 0.2
        body.box(bone, bone, -back - 0.07, -back + 0.03, -0.05, 0.05, z, z + 0.11)
    yield "nephilim_body", body

    skull = cranium()  # from the top of the neck
    skull.loft(dark, slab(-0.02, 0, -0.1, 0.09, 0.1), slab(0.03, 0, 0.12, 0.09, 0.1))
    yield "nephilim_skull", skull

    def limb(name, how, a, b, length, end=None):
        s = Shape()
        s.loft(how, slab(0, 0, 0.04, a, a), slab(0, 0, -length, b, b))
        if end:
            end(s)
        yield name, s

    def hand(s):
        s.loft(bone, slab(0.02, 0, -0.62, 0.1, 0.07), slab(0.05, 0, -0.9, 0.06, 0.1))

    yield from limb("nephilim_arm", skin, 0.16, 0.1, 0.68)
    yield from limb("nephilim_forearm", dark, 0.12, 0.07, 0.64, hand)
    yield from limb("nephilim_thigh", skin, 0.17, 0.13, 0.75)
    yield from limb("nephilim_shin", dark, 0.14, 0.09, 0.68)
    foot = Shape()  # from the ankle, 0.12 over the ground
    foot.loft(bone, slab(0.09, 0, -0.12, 0.27, 0.15), slab(0.0, 0, 0.06, 0.12, 0.1))
    yield "nephilim_foot", foot


def ours():
    """Models of our own, for what the original has none we can use."""
    yield "palmtree1", palm(2.9, 0.1, 0.0)
    yield "palmtree2", palm(2.6, -0.7, 0.3)
    yield "palmtree3", palm(3.5, -0.5, 0.6)

    pine = Shape()  # map cells
    pine.prism("own 92 68 46", "own 92 68 46", ring(0, 0, 0.06, 4), 0, 0.35)
    for r, z0, z1, green in [(0.42, 0.25, 0.95, "own 34 84 52"), (0.33, 0.65, 1.3, "own 42 98 60"), (0.22, 1.05, 1.65, "own 54 116 72")]:
        pine.prism(green, green, ring(0, 0, r, 6, r), z0, z1, taper=0)
    yield "pinetree", pine

    wall = Shape()  # a broken length of brick, map cells
    brick, cap = "own 150 106 84", "own 178 130 104"
    for x0, x1, z in [(-0.9, -0.35, 0.7), (-0.35, 0.4, 0.55), (0.4, 0.9, 0.75)]:
        wall.box(brick, cap, x0, x1, -0.16, 0.16, 0, z)
    yield "brickwall", wall

    deck = Shape()  # the bridge a bridger becomes, coloured as the original's
    deck.box("own 140 101 21", "own 132 113 106", -0.55, 0.55, -0.5, 0.5, -0.05, 0.1)
    for y in (-0.5, 0.44):
        deck.box("own 140 101 21", "own 176 134 48", -0.55, 0.55, y, y + 0.06, 0.1, 0.17)
    yield "deck", deck

    gun = Shape()  # the turret's twin guns (`aagun_barrels` is an empty model)
    for y in (-0.42, 0.24):
        gun.box("mark 85", "mark 110", 0.8, 2.3, y, y + 0.18, 1.45, 1.63)
    yield "aagun_guns", gun

    nave = Shape()  # the cathedral, map cells, west front at the back
    stone, copper = "own 190 182 162", "own 104 146 126"
    nave.gable(stone, copper, -4.5, 3.0, -1.2, 1.2, 2.0, 3.1)
    nave.gable(stone, copper, 0.2, 1.9, -3.0, 3.0, 2.0, 2.95, along=False)
    apse = [(3.0 + 1.4 * math.cos(a), 1.2 * math.sin(a)) for a in (i * math.pi / 5 - math.pi / 2 for i in range(6))]
    nave.prism(stone, stone, apse, 0, 1.8, middle=(3.0, 0.0))
    nave.prism(copper, copper, [(x, y) for x, y in apse], 1.8, 2.8, taper=0, middle=(3.0, 0.0))
    for y in (-1.1, 1.1):
        nave.box(stone, stone, -4.9, -3.7, y - 0.6, y + 0.6, 0, 3.4)
        nave.prism("own 84 118 104", copper, ring(-4.3, y, 0.7, 4, math.pi / 4), 3.4, 5.4, taper=0)
    yield "cathedral", nave

    yield from nephilim()
    yield from giant_bones()
    yield from keyhole()
    yield from reindeer()
    yield from more()


out = ["# Golgotha's models (public domain) and some of ours, baked by tools/models.py"]
total = 0
for name, rule in MODELS.items():
    verts, quads = load(name)
    built = rule is None or name == "bank"
    quads = [(refs, paint(stem, rule), fresh(mean_rgb(stem), stem) if built else mean_rgb(stem)) for refs, stem in quads if paint(stem, rule)]
    if name in CRATES:
        lid = max(v[2] for v in verts)
        tint = [1.0 if all(verts[r][2] == lid for r in refs) else 0.3 for refs, _, _ in quads]
        quads = [(refs, kind, tuple(round(a + (b - a) * t) for a, b in zip(c, CRATES[name]))) for (refs, kind, c), t in zip(quads, tint)]
    light = [sum(c) / 3 for _, kind, c in quads if kind != "own"]
    middle = sum(light) / len(light) if light else 1
    out.append(f"model {name}")
    out += ["v %.2f %.2f %.2f" % v for v in verts]
    for refs, kind, c in quads:
        how = "%d %d %d" % c if kind == "own" else "%d" % max(70, min(130, round(100 * sum(c) / 3 / middle)))
        out.append(f"p {kind} {how} " + " ".join(map(str, refs)))
    total += len(quads)
for name, shape in ours():
    out.append(f"model {name}")
    out += ["v %.3f %.3f %.3f" % v for v in shape.verts]
    out += [f"p {how} " + " ".join(map(str, refs)) for how, refs in shape.polys]
    total += len(shape.polys)
print(sum(l.startswith("model") for l in out), "models,", total, "polygons")
open(OUT, "w").write("\n".join(out) + "\n")
