#!/usr/bin/env python3
"""Generate MaxTokens' icons with the Python standard library only.

Design (Glyph B+ — Bold open gauge):
- A transparent, unboxed glyph shared by the app icon and tray icon: an open
  296° capacity gauge with a quiet slate track, a Fluent blue gradient fill, a
  gradient blue 4-point spark at the center, and a warm amber limit dot at the
  open end. No charcoal tile. The 10% stroke and larger dot/spark keep it
  crisp at 16 px.

    python3 tools/gen_icon.py            # writes icon.png/ico, tray.png/ico
    python3 tools/gen_icon.py --preview  # ASCII preview of the glyph

Outputs:
- `assets/icon.png` (1024 px) and `assets/icon.ico` (16–256 px) — the exe icon
  embedded by `src-gpui/build.rs` and shown in the flyout/About/empty state.
- `assets/tray.png` (64 px) and `assets/tray.ico` (16–64 px) — the Win32 tray
  icon (resource id 2).
"""

from __future__ import annotations

import argparse
import math
import struct
import sys
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Palette (sRGB, 0-255) — harmonized with the Fluent 2-derived tokens in src-gpui/src/theme.rs.
TRACK = (152, 162, 179)        # #98A2B3, drawn at 35% alpha
TRACK_ALPHA = 0.35

ARC_START = (12, 99, 182)      # deep Fluent brand blue (#0C63B6)
ARC_MID = (36, 146, 244)       # vibrant Fluent blue (#2492F4)
ARC_END = (128, 205, 255)      # luminous sky blue (#80CDFF)
ARC_STOPS = ((0.0, ARC_START), (0.55, ARC_MID), (1.0, ARC_END))

SPARK_TOP = (15, 108, 189)     # #0F6CBD
SPARK_BOTTOM = (88, 178, 252)  # #58B2FC
SPARK_STOPS = ((0.0, SPARK_TOP), (1.0, SPARK_BOTTOM))

DOT_START = (255, 138, 61)     # #FF8A3D
DOT_END = (242, 106, 18)       # #F26A12
DOT_STOPS = ((0.0, DOT_START), (1.0, DOT_END))

# Gauge geometry in a 0..1 canvas: open bottom gap, clockwise from 12 o'clock.
GAUGE_START_DEG = 212.0        # bottom-left cap
GAUGE_END_DEG = 148.0          # bottom-right cap / limit dot
GAUGE_SWEEP_DEG = (GAUGE_END_DEG - GAUGE_START_DEG) % 360.0   # 296°
FILL_FRACTION = 0.82           # blue arc covers 82% of the gauge

CENTER = (0.5, 0.5)
RADIUS = 0.326
HALF_WIDTH = 0.050             # 10% stroke (bolder than study B)
DOT_RADIUS = 0.054
SPARK_HALF = 0.150
SPARK_POWER = 0.57


def clamp(v: float, lo: float = 0.0, hi: float = 1.0) -> float:
    return lo if v < lo else hi if v > hi else v


def smoothstep(edge0: float, edge1: float, x: float) -> float:
    t = clamp((x - edge0) / (edge1 - edge0))
    return t * t * (3.0 - 2.0 * t)


def lerp_rgb(a: tuple[float, float, float], b: tuple[float, float, float], t: float) -> tuple[float, float, float]:
    t = clamp(t)
    return (
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    )


def gradient_rgb(t: float, stops: tuple[tuple[float, tuple[int, int, int]], ...]) -> tuple[float, float, float]:
    if t <= stops[0][0]:
        return tuple(float(c) for c in stops[0][1])  # type: ignore[return-value]
    for (t0, c0), (t1, c1) in zip(stops, stops[1:]):
        if t <= t1:
            return lerp_rgb(c0, c1, (t - t0) / (t1 - t0))
    return tuple(float(c) for c in stops[-1][1])  # type: ignore[return-value]


def over(
    dst: tuple[float, float, float, float],
    src_rgb: tuple[float, float, float],
    src_a: float,
) -> tuple[float, float, float, float]:
    """Porter-Duff source-over compositing with straight-alpha RGB + alpha in 0..1."""
    src_a = clamp(src_a)
    if src_a <= 0.0:
        return dst
    da = dst[3]
    out_a = src_a + da * (1.0 - src_a)
    if out_a <= 1e-9:
        return (0.0, 0.0, 0.0, 0.0)
    inv = 1.0 / out_a
    r = (src_rgb[0] * src_a + dst[0] * da * (1.0 - src_a)) * inv
    g = (src_rgb[1] * src_a + dst[1] * da * (1.0 - src_a)) * inv
    b = (src_rgb[2] * src_a + dst[2] * da * (1.0 - src_a)) * inv
    return (r, g, b, out_a)


def pt_on_circle(cx: float, cy: float, radius: float, deg_cw_from_top: float) -> tuple[float, float]:
    rad = math.radians(deg_cw_from_top)
    return (cx + math.sin(rad) * radius, cy - math.cos(rad) * radius)


def arc_sdf(
    x: float,
    y: float,
    cx: float,
    cy: float,
    radius: float,
    half_width: float,
    start_deg: float,
    sweep_deg: float,
) -> float:
    """Exact SDF of a rounded-cap circular arc."""
    dx, dy = x - cx, y - cy
    ang = (math.degrees(math.atan2(dx, -dy)) + 360.0) % 360.0
    rel = (ang - start_deg) % 360.0
    if rel <= sweep_deg:
        return abs(math.hypot(dx, dy) - radius) - half_width
    p0 = pt_on_circle(cx, cy, radius, start_deg)
    p1 = pt_on_circle(cx, cy, radius, (start_deg + sweep_deg) % 360.0)
    return min(math.hypot(x - p0[0], y - p0[1]), math.hypot(x - p1[0], y - p1[1])) - half_width


def spark_sdf(x: float, y: float, cx: float, cy: float, rx: float, ry: float, p: float) -> float:
    """Radial signed distance for a crisp concave 4-point star (superellipse p < 1)."""
    dx, dy = x - cx, y - cy
    rho = math.hypot(dx, dy)
    if rho <= 1e-9:
        return -min(rx, ry)
    ux, uy = dx / rho, dy / rho
    boundary = (abs(ux) / rx) ** p + (abs(uy) / ry) ** p
    boundary_radius = boundary ** (-1.0 / p)
    return rho - boundary_radius


def sample_glyph(x: float, y: float, px_size: float) -> tuple[float, float, float, float]:
    """One sample of the transparent, unboxed Glyph A mark."""
    aa = px_size * 0.75
    cx, cy = CENTER
    out = (0.0, 0.0, 0.0, 0.0)

    # 1. Quiet recessed track over the whole open gauge.
    track_d = arc_sdf(x, y, cx, cy, RADIUS, HALF_WIDTH, GAUGE_START_DEG, GAUGE_SWEEP_DEG)
    track_a = (1.0 - smoothstep(-aa, aa, track_d)) * TRACK_ALPHA
    if track_a > 0.0:
        out = over(out, TRACK, track_a)

    # 2. Fluent blue capacity fill.
    fill_sweep = GAUGE_SWEEP_DEG * FILL_FRACTION
    arc_d = arc_sdf(x, y, cx, cy, RADIUS, HALF_WIDTH, GAUGE_START_DEG, fill_sweep)
    arc_a = 1.0 - smoothstep(-aa, aa, arc_d)
    if arc_a > 0.0:
        arc_t = clamp((x - y + 0.7) / 1.4)
        out = over(out, gradient_rgb(arc_t, ARC_STOPS), arc_a)

    # 3. Warm amber limit dot at the end of the gauge.
    dot_x, dot_y = pt_on_circle(cx, cy, RADIUS, GAUGE_END_DEG)
    dot_d = math.hypot(x - dot_x, y - dot_y) - DOT_RADIUS
    dot_a = 1.0 - smoothstep(-aa, aa, dot_d)
    if dot_a > 0.0:
        dot_t = clamp((x + y - 1.39) / 0.16)
        out = over(out, gradient_rgb(dot_t, DOT_STOPS), dot_a)

    # 4. Gradient blue 4-point spark in the center.
    sp_d = spark_sdf(x, y, 0.5, 0.5, SPARK_HALF, SPARK_HALF, SPARK_POWER)
    sp_a = 1.0 - smoothstep(-aa, aa, sp_d)
    if sp_a > 0.0:
        sp_t = clamp((y - 0.37) / 0.26)
        out = over(out, gradient_rgb(sp_t, SPARK_STOPS), sp_a)

    return out


def render(size: int, ss: int, sampler) -> bytearray:
    out = bytearray()
    inv = 1.0 / size
    n = ss * ss
    for py in range(size):
        out.append(0)  # PNG filter type: none
        for px in range(size):
            # Accumulate in premultiplied alpha so edge pixels never get dark fringes.
            pr_sum = pg_sum = pb_sum = a_sum = 0.0
            for sy in range(ss):
                y = (py + (sy + 0.5) / ss) * inv
                for sx in range(ss):
                    r, g, b, a = sampler((px + (sx + 0.5) / ss) * inv, y, inv)
                    pr_sum += r * a
                    pg_sum += g * a
                    pb_sum += b * a
                    a_sum += a
            a_avg = a_sum / n
            if a_avg > 1e-6:
                inv_a = 1.0 / a_sum
                r_out = min(255, max(0, round(pr_sum * inv_a)))
                g_out = min(255, max(0, round(pg_sum * inv_a)))
                b_out = min(255, max(0, round(pb_sum * inv_a)))
                a_out = min(255, max(0, round(a_avg * 255.0)))
                out += bytes((r_out, g_out, b_out, a_out))
            else:
                out += bytes((0, 0, 0, 0))
    return out


def png_bytes(size: int, raw: bytearray) -> bytes:
    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b"")


def write_png(path: Path, size: int, raw: bytearray) -> None:
    png = png_bytes(size, raw)
    path.write_bytes(png)
    print(f"wrote {path} ({size}x{size}, {len(png)} bytes)")


def write_ico(path: Path, images: list[tuple[int, bytes]]) -> None:
    """A PNG-compressed ICO (Windows Vista+)."""
    count = len(images)
    header = struct.pack("<HHH", 0, 1, count)
    offset = 6 + 16 * count
    entries = b""
    blobs = b""
    for size, data in images:
        dim = 0 if size >= 256 else size
        entries += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset)
        blobs += data
        offset += len(data)
    path.write_bytes(header + entries + blobs)
    print(f"wrote {path} ({count} sizes, {len(header + entries + blobs)} bytes)")


def supersample(size: int) -> int:
    if size <= 64:
        return 6
    if size <= 128:
        return 4
    return 3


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
                    r, g, b, a = sample_glyph((px + (sx + 0.5) / ss) * inv, y, inv)
                    lum += ((0.299 * r + 0.587 * g + 0.114 * b) * a + 28.0 * (1.0 - a))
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
    write_png(assets / "icon.png", 1024, render(1024, 2, sample_glyph))
    write_png(assets / "tray.png", 64, render(64, 6, sample_glyph))
    icon_sizes = (16, 24, 32, 48, 64, 256)
    write_ico(
        assets / "icon.ico",
        [
            (size, png_bytes(size, render(size, supersample(size), sample_glyph)))
            for size in icon_sizes
        ],
    )
    tray_sizes = (16, 24, 32, 48, 64)
    write_ico(
        assets / "tray.ico",
        [
            (size, png_bytes(size, render(size, supersample(size), sample_glyph)))
            for size in tray_sizes
        ],
    )


if __name__ == "__main__":
    sys.exit(main())
