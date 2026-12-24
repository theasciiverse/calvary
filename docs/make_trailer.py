#!/usr/bin/env python3
"""Cuts the trailer on the project page (docs/trailer.mp4 and .webp).

The scenes are played and drawn by the game itself, first:
    SHOTS=docs/trailer.txt CHASE_OUT=DIR cargo test --release photo -- --ignored
then this puts them together with captions, Gene Rosenburg's Nephilim Battle
and the sounds each scene made, from data/:
    python3 docs/make_trailer.py DIR
Needs ffmpeg, numpy, Pillow and fontTools (with brotli).
"""
import io, os, subprocess, sys
import numpy as np
from fontTools.ttLib import TTFont
from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
DATA, DIR = os.path.join(HERE, "..", "data"), sys.argv[1]
W, H, FPS, RATE = 1600, 896, 30, 44100
AMBER, SAND, INK = (255, 176, 46), (230, 227, 218), (7, 9, 12)

# a card: (seconds, None, 0, lines); a scene: (seconds, name, from second, lines)
CUT = [
    (2.2, None, 0, ["2048"]),
    (5.6, "basrah", 0.3, ["They sent you to Iraq to avenge a murder."]),
    (5.4, "giza", 0.0, ["You found what she was murdered for."]),
    (2.0, None, 0, ["Drive the supertank."]),
    (4.2, "barrel", 0.0, []),
    (3.6, "vesuvius", 0.6, []),
    (2.0, None, 0, ["Command the army."]),
    (4.4, "army", 0.0, []),
    (4.4, "loire", 0.2, []),
    (2.2, None, 0, ["Forty battles", "to the place of the skull."]),
    (4.0, "gotthard", 0.6, []),
    (4.0, "jerusalem", 0.4, []),
    (3.4, None, 0, ["There were giants in the earth", "in those days."]),
    (9.4, "rise", 0.6, []),
    (5.4, "giants", 0.0, []),
    (4.0, "skull", 0.4, []),
    (6.5, None, 0, "END"),
]


def font(name, size):
    f = TTFont(os.path.join(HERE, "fonts", name))
    f.flavor = None
    b = io.BytesIO()
    f.save(b)
    b.seek(0)
    return ImageFont.truetype(b, size)


BIG, SMALL = font("BigShouldersStencil-800-latin.woff2", 118), font("IBMPlexSans-600-latin.woff2", 34)
CAPTION = font("BigShouldersStencil-800-latin.woff2", 66)
LETTERS = {
    "C": [" ####", "#    ", "#    ", "#    ", " ####"], "A": [" ### ", "#   #", "#####", "#   #", "#   #"],
    "L": ["#    ", "#    ", "#    ", "#    ", "#####"], "V": ["#   #", "#   #", "#   #", " # # ", "  #  "],
    "R": ["#### ", "#   #", "#### ", "#  # ", "#   #"], "Y": ["#   #", " # # ", "  #  ", "  #  ", "  #  "],
}
SHADES = ["#ffd27a", "#ffc04d", "#ffb02e", "#e0922a", "#b87420"]


def middle(d, y, text, f, fill):
    d.text((W / 2, y), text, font=f, fill=fill, anchor="mm")


def card(lines):
    im = Image.new("RGB", (W, H), INK)
    d = ImageDraw.Draw(im)
    if lines == "END":
        p, x0 = 26, (W - 41 * 26) // 2
        for y in range(5):
            for x, c in enumerate(" ".join(LETTERS[l][y] for l in "CALVARY")):
                if c == "#":
                    d.rectangle((x0 + x * p, 250 + y * 30, x0 + x * p + p - 1, 279 + y * 30), fill=SHADES[y])
        middle(d, 480, "Golgotha, the lost tank epic of 1998, is resurrected.", SMALL, AMBER)
        middle(d, 560, "Free for Linux, macOS and Windows. In your terminal.", SMALL, SAND)
        middle(d, 650, "theasciiverse.github.io/calvary", SMALL, SAND)
    else:
        for i, l in enumerate(lines):
            middle(d, H / 2 + (i - (len(lines) - 1) / 2) * 124, l, BIG, AMBER)
    return np.asarray(im, np.float32)


def overlay(lines):
    """A caption as its picture and how much of it covers each pixel."""
    im, a = Image.new("RGB", (W, H), INK), Image.new("L", (W, H), 0)
    for i, l in enumerate(lines):
        y = H - 92 - (len(lines) - 1 - i) * 74
        for dx, dy in ((-3, 0), (3, 0), (0, -3), (0, 3), (0, 6), (4, 5), (-4, 5)):
            middle(ImageDraw.Draw(a), y + dy, l, CAPTION, 255) if not (dx or dy) else ImageDraw.Draw(a).text((W / 2 + dx, y + dy), l, font=CAPTION, fill=255, anchor="mm")
        middle(ImageDraw.Draw(a), y, l, CAPTION, 255)
        middle(ImageDraw.Draw(im), y, l, CAPTION, AMBER)
    return np.asarray(im, np.float32), np.asarray(a, np.float32)[..., None] / 255


def sound(path):
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", path, "-f", "f32le", "-ac", "2", "-ar", str(RATE), "-"], capture_output=True, check=True).stdout
    return np.frombuffer(raw, np.float32).reshape(-1, 2)


def audio(total):
    mix = np.zeros((int(total * RATE) + RATE, 2), np.float32)
    music = sound(os.path.join(DATA, "music", "Norway_Nephelim_Battle.mp3"))[: len(mix)]
    mix[: len(music)] += music * 0.75
    at, known = 0.0, {}
    for secs, name, start, _ in CUT:
        last = {}
        for l in open(os.path.join(DIR, name + ".sounds")) if name else []:
            t, volume, path = l.split()
            t = float(t) - start
            # as the game: the same sound not twice within 70 ms
            if not 0 <= t < secs or t - last.get(path, -1) < 0.07:
                continue
            last[path] = t
            s = known.setdefault(path, sound(os.path.join(DATA, "sfx", path)))
            i, n = int((at + t) * RATE), int((secs - t + 0.35) * RATE)
            s = s[: min(n, len(mix) - i)].copy()
            tail = min(len(s), RATE // 5)
            s[-tail:] *= np.linspace(1, 0, tail)[:, None]
            mix[i : i + len(s)] += s * float(volume) * 0.4
        at += secs
    mix = mix[: int(total * RATE)]
    fade = int(3.5 * RATE)
    mix[-fade:] *= np.linspace(1, 0, fade)[:, None] ** 1.5
    return np.tanh(mix)


def frames():
    for secs, name, start, lines in CUT:
        n = round(secs * FPS)
        still = overlay(lines) if name and lines else None
        if name:
            p = subprocess.Popen(["ffmpeg", "-v", "error", "-ss", str(start), "-i", os.path.join(DIR, name + ".mp4"), "-frames:v", str(n), "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], stdout=subprocess.PIPE)
        else:
            whole = card(lines)
        for i in range(n):
            if not name:
                k = min(1, (i + 1) / 8, (n - i) / 6 if lines != "END" else (n - i) / 40)
                yield (whole * k + np.float32(INK) * (1 - k)).astype(np.uint8).tobytes()
                continue
            raw = p.stdout.read(W * H * 3)
            assert len(raw) == W * H * 3, f"{name} is too short: frame {i} of {n}"
            if still:
                f = np.frombuffer(raw, np.uint8).reshape(H, W, 3).astype(np.float32)
                k = still[1] * min(1, i / 10, (n - i) / 10)
                raw = (f * (1 - k) + still[0] * k).astype(np.uint8).tobytes()
            yield raw


total = sum(round(c[0] * FPS) for c in CUT) / FPS
wav = os.path.join(DIR, "mix.f32")
audio(total).tofile(wav)
out = os.path.join(HERE, "trailer.mp4")
enc = subprocess.Popen(["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", str(FPS), "-i", "-",
                        "-f", "f32le", "-ar", str(RATE), "-ac", "2", "-i", wav, "-c:v", "libx264", "-preset", "slow", "-crf", "22", "-pix_fmt", "yuv420p",
                        "-c:a", "aac", "-b:a", "160k", "-movflags", "+faststart", out], stdin=subprocess.PIPE)
for f in frames():
    enc.stdin.write(f)
enc.stdin.close()
assert enc.wait() == 0
print(f"{out}: {total:.1f} s, {os.path.getsize(out) / 1e6:.1f} MB")
