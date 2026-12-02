#!/usr/bin/env python3
"""Generate MaxTokens' icons with the Python standard library only.

Design: a dark rounded square with a ring gauge — the ring is a quota
window, the green arc how much is left (72%), the amber arc what is used,
separated by a notch. The same geometry renders the 1024 px app icon and
the 64 px tray icon.

    python3 tools/gen_icon.py            # writes assets/icon.png + assets/tray.png
    python3 tools/gen_icon.py --preview  # ASCII preview of the icon

Then (re)generate the platform icon set with the Tauri CLI (repo root,
after `npm ci` which installs @tauri-apps/cli):

    npx tauri icon assets/icon.png -o src-tauri/icons
"""

from __future__ import annotations

import argparse
import math
import struct
import sys
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Colours (sRGB, 0-255).
BG_TOP = (30, 41, 59)      # slate-800
BG_BOTTOM = (15, 23, 42)   # slate-900
TRACK = (71, 85, 105)      # slate-600
USED_A = (52, 211, 153)    # emerald-400
USED_B = (16, 185, 129)    # emerald-500
REST = (245, 158, 11)      # amber-500

LEFT_FRACTION = 0.72       # how much of the ring is "left" in the artwork
RING_CENTER = (0.5, 0.52)
RING_RADIUS = 0.30
RING_WIDTH = 0.115
CORNER_RADIUS = 0.22


def lerp(a, b, t):
    return tuple(int(round(a[i] + (b[i] - a[i]) * t)) for i in range(3))


def rounded_rect_sdf(x, y, cx, cy, half, r):
    qx = abs(x - cx) - half + r
    qy = abs(y - cy) - half + r
    return math.hypot(max(qx, 0.0), max(qy, 0.0)) + min(max(qx, qy), 0.0) - r


def sample(x: float, y: float):
    """One subsample at normalized coords (0..1). Returns (r, g, b, a)."""
    if rounded_rect_sdf(x, y, 0.5, 0.5, 0.5, CORNER_RADIUS) > 0.0:
        return (0.0, 0.0, 0.0, 0.0)
    color = lerp(BG_TOP, BG_BOTTOM, y)
    dx, dy = x - RING_CENTER[0], y - RING_CENTER[1]
    dist = math.hypot(dx, dy)
    if abs(dist - RING_RADIUS) < RING_WIDTH / 2:
        # Angle clockwise from 12 o'clock.
        angle = (math.degrees(math.atan2(dx, -dy)) + 360.0) % 360.0
        frac = angle / 360.0
        if frac < LEFT_FRACTION:
            color = lerp(USED_A, USED_B, frac / LEFT_FRACTION)
        elif frac > LEFT_FRACTION + 0.02:  # a small notch between left and used
            color = REST
        else:
            color = TRACK
    return (color[0], color[1], color[2], 255.0)


def render(size: int, ss: int) -> bytearray:
    out = bytearray()
    inv = 1.0 / size
    for py in range(size):
        out.append(0)  # PNG filter type: none
        for px in range(size):
            r = g = b = a = 0
            for sy in range(ss):
                y = (py + (sy + 0.5) / ss) * inv
                for sx in range(ss):
                    pr, pg, pb, pa = sample((px + (sx + 0.5) / ss) * inv, y)
                    r += pr
                    g += pg
                    b += pb
                    a += pa
            n = ss * ss
            if a:
                out += bytes((min(255, round(r / n)), min(255, round(g / n)), min(255, round(b / n)), min(255, round(a / n))))
            else:
                out += bytes((0, 0, 0, 0))
    return out


def write_png(path: Path, size: int, raw: bytearray) -> None:
    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b"")
    path.write_bytes(png)
    print(f"wrote {path} ({size}x{size}, {len(png)} bytes)")


def preview() -> None:
    size, ss = 36, 2
    inv = 1.0 / size
    ramp = " .:-=+*#%@"
    for py in range(size):
        row = ""
        for px in range(size):
            lum = 0.0
            for sy in range(ss):
                y = (py + (sy + 0.5) / ss) * inv
                for sx in range(ss):
                    r, g, b, a = sample((px + (sx + 0.5) / ss) * inv, y)
                    lum += (0.299 * r + 0.587 * g + 0.114 * b) * a / 255.0
            lum /= ss * ss
            row += ramp[min(len(ramp) - 1, int(lum / 256.0 * len(ramp)))]
        print(row)


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--preview", action="store_true", help="print an ASCII preview instead of writing files")
    args = ap.parse_args()
    if args.preview:
        preview()
        return
    assets = ROOT / "assets"
    assets.mkdir(exist_ok=True)
    write_png(assets / "icon.png", 1024, render(1024, 3))
    write_png(assets / "tray.png", 64, render(64, 8))


if __name__ == "__main__":
    sys.exit(main())
