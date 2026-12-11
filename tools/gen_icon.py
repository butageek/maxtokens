#!/usr/bin/env python3
"""Generate MaxTokens' icons with the Python standard library only.

Design (Concept 1 — Open Capacity Gauge + Spark):
- App icon (`assets/icon.png`, 1024 px): a Fluent 2 dark charcoal rounded
  tile with a subtle top specular rim, an open 296° circular capacity gauge
  (Fluent brand blue gradient arc with rounded caps over a recessed track
  ending in a warm amber limit dot), and a crisp 4-point geometric spark
  at the center.
- Tray icon (`assets/tray.png`, 64 px, plus `assets/tray.ico` at 16–64 px for
  the Win32 tray): an unboxed, full-bleed silhouette of
  the same open gauge + limit dot + spark with thicker strokes and balanced
  contrast so it stays razor-sharp at 16–32 px on both light and dark
  Windows 11 taskbars.

    python3 tools/gen_icon.py            # writes assets/icon.png, tray.png, tray.ico
    python3 tools/gen_icon.py --preview  # ASCII preview of the icon

The Windows executable icon is `assets/icon.ico` (a multi-size ICO, embedded
by `src-gpui/build.rs`; the tray loads it from the same asset). Regenerate it
from this PNG with an ICO exporter (e.g. ImageMagick:

    magick assets/icon.png -define icon:auto-resize=256,128,64,48,32,16 assets/icon.ico

) when the mark changes.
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
TILE_TOP = (38, 45, 56)
TILE_BOTTOM = (16, 20, 27)

ARC_START = (12, 99, 182)      # deep Fluent brand blue (#0C63B6)
ARC_MID = (36, 146, 244)       # vibrant Fluent blue (#2492F4)
ARC_END = (128, 205, 255)      # luminous sky blue (#80CDFF)

TRAY_ARC_START = (15, 108, 189)   # #0F6CBD — crisp on light & dark taskbars
TRAY_ARC_MID = (38, 142, 236)     # #268EEC
TRAY_ARC_END = (88, 178, 252)     # #58B2FC

TRACK_DARK = (32, 40, 52)
TRACK_RIM = (76, 90, 110)
TRAY_TRACK = (122, 134, 153)

LIMIT_CORE = (255, 114, 24)    # warm Fluent amber-orange (#FF7218)
LIMIT_EDGE = (232, 86, 10)     # deeper amber rim (#E8560A)

SPARK_TOP = (255, 255, 255)
SPARK_BOT = (224, 241, 255)
TRAY_SPARK = (34, 140, 235)    # high contrast on both #1C1C1C and #F3F3F3

# Gauge geometry: open bottom gap (centered at 180°), clockwise from 12 o'clock.
GAUGE_START_DEG = 212.0        # bottom-left cap (7:05 o'clock)
GAUGE_END_DEG = 148.0          # bottom-right cap / limit dot (4:55 o'clock)
GAUGE_SWEEP_DEG = (GAUGE_END_DEG - GAUGE_START_DEG) % 360.0   # 296°
FILL_FRACTION = 0.835          # blue arc sweeps ~83.5% of the gauge (~100° right cap)
FILL_END_DEG = (GAUGE_START_DEG + GAUGE_SWEEP_DEG * FILL_FRACTION) % 360.0

CORNER_RADIUS = 0.225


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


def rounded_rect_sdf(x: float, y: float, cx: float, cy: float, half: float, r: float) -> float:
    qx = abs(x - cx) - half + r
    qy = abs(y - cy) - half + r
    return math.hypot(max(qx, 0.0), max(qy, 0.0)) + min(max(qx, qy), 0.0) - r


def arc_sdf(
    x: float,
    y: float,
    cx: float,
    cy: float,
    radius: float,
    half_width: float,
    start_deg: float,
    sweep_deg: float,
) -> tuple[float, float]:
    """Exact SDF of a rounded-cap circular arc plus progress t in [0, 1]."""
    dx, dy = x - cx, y - cy
    ang = (math.degrees(math.atan2(dx, -dy)) + 360.0) % 360.0
    rel = (ang - start_deg) % 360.0
    if rel <= sweep_deg:
        dist = abs(math.hypot(dx, dy) - radius) - half_width
        return dist, rel / sweep_deg
    p0 = pt_on_circle(cx, cy, radius, start_deg)
    p1 = pt_on_circle(cx, cy, radius, (start_deg + sweep_deg) % 360.0)
    d0 = math.hypot(x - p0[0], y - p0[1])
    d1 = math.hypot(x - p1[0], y - p1[1])
    if d0 <= d1:
        return d0 - half_width, 0.0
    return d1 - half_width, 1.0


def spark_sdf(x: float, y: float, cx: float, cy: float, rx: float, ry: float, p: float = 0.56) -> float:
    """Approximate Euclidean SDF for a crisp concave 4-point star."""
    ax = abs(x - cx) / rx
    ay = abs(y - cy) / ry
    # Avoid 0^(p-1) blowup right on the axes.
    eps = 1e-6
    f = (ax + eps) ** p + (ay + eps) ** p
    # Scale by estimated gradient magnitude so AA width stays uniform.
    gx = p * ((ax + eps) ** (p - 1.0)) / rx
    gy = p * ((ay + eps) ** (p - 1.0)) / ry
    grad = math.hypot(gx, gy)
    return (f - 1.0) / max(grad, 1e-6)


def sample_app(x: float, y: float, px_size: float) -> tuple[float, float, float, float]:
    """One sample for the 1024 px Fluent 2 app icon."""
    aa = px_size * 0.75
    tile_d = rounded_rect_sdf(x, y, 0.5, 0.5, 0.492, CORNER_RADIUS)
    tile_a = 1.0 - smoothstep(-aa, aa, tile_d)
    if tile_a <= 0.0:
        return (0.0, 0.0, 0.0, 0.0)

    # Dark Fluent charcoal surface with gentle top-left lighting and cool ambient lift.
    base_t = clamp(0.75 * y + 0.25 * x)
    bg = lerp_rgb(TILE_TOP, TILE_BOTTOM, base_t)
    glow = math.exp(-((x - 0.5) ** 2 + (y - 0.34) ** 2) / 0.14)
    bg = lerp_rgb(bg, (48, 72, 102), 0.16 * glow)

    # Subtle 1px-style specular rim along the rounded tile border (brightest on top).
    rim_band = smoothstep(-0.014, -0.002, tile_d) * (1.0 - smoothstep(-0.001, aa, tile_d))
    top_light = clamp(1.0 - y * 1.45)
    bg = lerp_rgb(bg, (255, 255, 255), rim_band * (0.04 + 0.14 * top_light))
    out = (bg[0], bg[1], bg[2], tile_a)

    cx, cy = 0.5, 0.515
    radius = 0.312
    hw = 0.056

    # 1. Recessed full-gauge track underneath.
    track_d, _ = arc_sdf(x, y, cx, cy, radius, hw, GAUGE_START_DEG, GAUGE_SWEEP_DEG)
    track_a = (1.0 - smoothstep(-aa, aa, track_d)) * tile_a
    if track_a > 0.0:
        # Subtle recessed border rim around the track groove.
        edge = smoothstep(-0.012, -0.001, track_d)
        t_col = lerp_rgb(TRACK_DARK, TRACK_RIM, 0.35 * edge)
        out = over(out, t_col, track_a * 0.92)

    # 2. Soft drop shadow cast by the filled blue arc onto the tile/track.
    fill_sweep = GAUGE_SWEEP_DEG * FILL_FRACTION
    sh_d, _ = arc_sdf(x, y - 0.010, cx, cy, radius, hw * 1.03, GAUGE_START_DEG, fill_sweep)
    if sh_d < 0.035:
        sh_a = (1.0 - smoothstep(-0.005, 0.032, sh_d)) * 0.28 * tile_a
        out = over(out, (0, 0, 0), sh_a)

    # 3. Filled Fluent blue capacity arc with smooth 3-stop gradient + sheen.
    arc_d, arc_t = arc_sdf(x, y, cx, cy, radius, hw, GAUGE_START_DEG, fill_sweep)
    arc_a = (1.0 - smoothstep(-aa, aa, arc_d)) * tile_a
    if arc_a > 0.0:
        if arc_t < 0.45:
            col = lerp_rgb(ARC_START, ARC_MID, arc_t / 0.45)
        else:
            col = lerp_rgb(ARC_MID, ARC_END, (arc_t - 0.45) / 0.55)
        # Gentle top-lit bevel across stroke thickness.
        radial = clamp((math.hypot(x - cx, y - cy) - (radius - hw)) / (2.0 * hw))
        sheen = 0.14 * (1.0 - y) * smoothstep(0.15, 0.85, radial)
        col = lerp_rgb(col, (255, 255, 255), sheen)
        out = over(out, col, arc_a)

    # 4. Warm amber limit dot at the end of the recessed track.
    dot_x, dot_y = pt_on_circle(cx, cy, radius, GAUGE_END_DEG)
    dot_r = hw * 0.98
    dot_d = math.hypot(x - dot_x, y - dot_y) - dot_r
    # Subtle warm ambient halo right around the limit dot.
    if dot_d < 0.026:
        halo_a = (1.0 - smoothstep(0.0, 0.026, dot_d)) * 0.09 * tile_a
        out = over(out, LIMIT_CORE, halo_a)
    dot_a = (1.0 - smoothstep(-aa, aa, dot_d)) * tile_a
    if dot_a > 0.0:
        # Subtle top-left highlight inside the dot.
        hl = clamp(1.0 - math.hypot(x - (dot_x - dot_r * 0.25), y - (dot_y - dot_r * 0.25)) / (dot_r * 1.45))
        d_col = lerp_rgb(LIMIT_EDGE, LIMIT_CORE, hl)
        out = over(out, d_col, dot_a)

    # 5. Crisp 4-point white AI spark centered in the gauge.
    sx, sy = cx, cy - 0.010
    sp_d = spark_sdf(x, y, sx, sy, 0.106, 0.116, p=0.68)
    sp_a = (1.0 - smoothstep(-aa, aa, sp_d)) * tile_a
    if sp_a > 0.0:
        sp_col = lerp_rgb(SPARK_TOP, SPARK_BOT, clamp((y - (sy - 0.12)) / 0.24))
        out = over(out, sp_col, sp_a)

    return out


def sample_tray(x: float, y: float, px_size: float) -> tuple[float, float, float, float]:
    """One sample for the 64 px unboxed Windows 11 tray icon."""
    aa = px_size * 0.65
    out = (0.0, 0.0, 0.0, 0.0)

    cx, cy = 0.5, 0.515
    radius = 0.375
    hw = 0.088

    # 1. Recessed remaining track (balanced mid-slate readable on light & dark taskbars).
    track_d, _ = arc_sdf(x, y, cx, cy, radius, hw * 0.92, GAUGE_START_DEG, GAUGE_SWEEP_DEG)
    track_a = 1.0 - smoothstep(-aa, aa, track_d)
    if track_a > 0.0:
        out = over(out, TRAY_TRACK, track_a * 0.58)

    # 2. Filled Fluent blue capacity arc.
    fill_sweep = GAUGE_SWEEP_DEG * FILL_FRACTION
    arc_d, arc_t = arc_sdf(x, y, cx, cy, radius, hw, GAUGE_START_DEG, fill_sweep)
    arc_a = 1.0 - smoothstep(-aa, aa, arc_d)
    if arc_a > 0.0:
        if arc_t < 0.5:
            col = lerp_rgb(TRAY_ARC_START, TRAY_ARC_MID, arc_t / 0.5)
        else:
            col = lerp_rgb(TRAY_ARC_MID, TRAY_ARC_END, (arc_t - 0.5) / 0.5)
        out = over(out, col, arc_a)

    # 3. Warm amber limit dot (slightly oversized for 16 px legibility).
    dot_x, dot_y = pt_on_circle(cx, cy, radius, GAUGE_END_DEG)
    dot_r = hw * 1.08
    dot_d = math.hypot(x - dot_x, y - dot_y) - dot_r
    dot_a = 1.0 - smoothstep(-aa, aa, dot_d)
    if dot_a > 0.0:
        out = over(out, LIMIT_CORE, dot_a)

    # 4. Crisp 4-point spark at the center (mid-bright Fluent blue reads on light & dark).
    sx, sy = cx, cy - 0.010
    sp_d = spark_sdf(x, y, sx, sy, 0.155, 0.165, p=0.74)
    sp_a = 1.0 - smoothstep(-aa, aa, sp_d)
    if sp_a > 0.0:
        out = over(out, TRAY_SPARK, sp_a)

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
    """A PNG-compressed ICO (Windows Vista+): the tray app loads it through
    `LoadImageW`, and the shell can pick the nearest size for the taskbar DPI."""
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
                    r, g, b, a = sample_app((px + (sx + 0.5) / ss) * inv, y, inv)
                    lum += (0.299 * r + 0.587 * g + 0.114 * b) * a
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
    write_png(assets / "icon.png", 1024, render(1024, 2, sample_app))
    write_png(assets / "tray.png", 64, render(64, 6, sample_tray))
    tray_sizes = (16, 24, 32, 48, 64)
    write_ico(
        assets / "tray.ico",
        [(size, png_bytes(size, render(size, 6, sample_tray))) for size in tray_sizes],
    )


if __name__ == "__main__":
    sys.exit(main())
