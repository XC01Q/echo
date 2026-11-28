#!/usr/bin/env python3
"""Generate Echo AI desktop icons (PNG + multi-res ICO) and social-preview.png.

The app icon renderer is 100% pure Python (zlib + struct + analytical SDF) with
zero external dependencies, matching assets/branding/logo-mark.svg.
If Pillow is available, it also renders assets/branding/social-preview.png.
"""

from __future__ import annotations

import math
import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ICONS_DIR = ROOT / "src-tauri" / "icons"
BRANDING_DIR = ROOT / "assets" / "branding"


def clamp(v: float, lo: float = 0.0, hi: float = 1.0) -> float:
    return lo if v < lo else (hi if v > hi else v)


def lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t


def lerp_rgb(
    c1: tuple[float, float, float],
    c2: tuple[float, float, float],
    t: float,
) -> tuple[float, float, float]:
    t = clamp(t)
    return (lerp(c1[0], c2[0], t), lerp(c1[1], c2[1], t), lerp(c1[2], c2[2], t))


def alpha_over(
    dst: tuple[float, float, float, float],
    src_rgb: tuple[float, float, float],
    src_a: float,
) -> tuple[float, float, float, float]:
    """Porter-Duff 'source over' in premultiplied-friendly straight alpha."""
    sa = clamp(src_a)
    if sa <= 0.0:
        return dst
    dr, dg, db, da = dst
    out_a = sa + da * (1.0 - sa)
    if out_a <= 1e-6:
        return (0.0, 0.0, 0.0, 0.0)
    out_r = (src_rgb[0] * sa + dr * da * (1.0 - sa)) / out_a
    out_g = (src_rgb[1] * sa + dg * da * (1.0 - sa)) / out_a
    out_b = (src_rgb[2] * sa + db * da * (1.0 - sa)) / out_a
    return (out_r, out_g, out_b, out_a)


def sd_rounded_box(px: float, py: float, bx: float, by: float, r: float) -> float:
    """Signed distance to a centered rounded rectangle of half-extents (bx, by)."""
    qx = abs(px) - (bx - r)
    qy = abs(py) - (by - r)
    outside = math.hypot(max(qx, 0.0), max(qy, 0.0))
    inside = min(max(qx, qy), 0.0)
    return outside + inside - r


def sd_arc(
    px: float,
    py: float,
    radius: float,
    half_angle_rad: float,
    half_thick: float,
    flip_x: bool = False,
) -> float:
    """Signed distance to a symmetric rounded-cap circular arc centered on +X (or -X)."""
    x = -px if flip_x else px
    y = abs(py)
    cos_a = math.cos(half_angle_rad)
    sin_a = math.sin(half_angle_rad)
    # Check if point's angle is within [-half_angle, +half_angle]
    if x * sin_a > y * cos_a:
        # Closest point is on the circular arc
        return abs(math.hypot(x, y) - radius) - half_thick
    # Closest point is the rounded endcap at (radius * cos_a, radius * sin_a)
    dx = x - radius * cos_a
    dy = y - radius * sin_a
    return math.hypot(dx, dy) - half_thick


def render_logo_mark_rgba(size: int) -> bytearray:
    """Render Echo AI logo-mark at `size` x `size` into an RGBA bytearray."""
    scale = size / 512.0
    aa = 1.0  # 1-pixel analytical anti-aliasing ramp

    # Badge geometry in pixel space
    half_box = 236.0 * scale  # 472 / 2
    corner_r = 108.0 * scale

    border_half_box = 232.0 * scale  # 464 / 2
    border_r = 104.0 * scale
    border_half_w = max(0.7, 4.0 * scale)  # 8px total stroke at 512

    # Mark geometry
    outer_r = 138.0 * scale
    inner_r = 82.0 * scale
    arc_half_w = max(0.85, 13.0 * scale)  # 26px total stroke at 512
    core_r = max(1.4, 28.0 * scale)

    outer_angle = math.radians(52.0)
    inner_angle = math.radians(46.0)

    # Palette (matches src/index.css + logo-mark.svg)
    c_bg_tl = (23.0, 27.0, 38.0)     # #171b26
    c_bg_mid = (17.0, 20.0, 28.0)    # #11141c
    c_bg_br = (13.0, 15.0, 19.0)     # #0d0f13

    c_indigo = (99.0, 102.0, 241.0)  # #6366f1
    c_violet = (139.0, 92.0, 246.0)  # #8b5cf6
    c_b_top = (129.0, 140.0, 248.0)  # #818cf8
    c_i_a = (165.0, 180.0, 252.0)    # #a5b4fc
    c_i_b = (196.0, 181.0, 253.0)    # #c4b5fd
    c_white = (241.0, 245.0, 249.0)  # #f1f5f9
    c_core_edge = (199.0, 210.0, 254.0)  # #c7d2fe

    buf = bytearray(size * size * 4)
    center = (size - 1) * 0.5
    inv_span = 1.0 / max(1.0, 472.0 * scale)

    for y in range(size):
        py = y - center
        row_off = y * size * 4
        for x in range(size):
            px = x - center

            # 1. Badge fill
            d_box = sd_rounded_box(px, py, half_box, half_box, corner_r)
            box_cov = clamp(0.5 - d_box / aa)
            if box_cov <= 0.0:
                continue

            # Diagonal background gradient
            t_diag = clamp(((px + half_box) + (py + half_box)) * 0.5 * inv_span)
            if t_diag < 0.55:
                bg = lerp_rgb(c_bg_tl, c_bg_mid, t_diag / 0.55)
            else:
                bg = lerp_rgb(c_bg_mid, c_bg_br, (t_diag - 0.55) / 0.45)

            # Subtle radial ambient glow
            r_norm = math.hypot(px, py) / (256.0 * scale)
            if r_norm < 1.0:
                if r_norm < 0.55:
                    glow_a = lerp(0.22, 0.07, r_norm / 0.55)
                    glow_c = lerp_rgb(c_indigo, c_violet, r_norm / 0.55)
                else:
                    glow_a = lerp(0.07, 0.0, (r_norm - 0.55) / 0.45)
                    glow_c = c_violet
                bg = lerp_rgb(bg, glow_c, glow_a)

            pixel = (bg[0], bg[1], bg[2], box_cov)

            # 2. Gradient border
            d_border = abs(sd_rounded_box(px, py, border_half_box, border_half_box, border_r)) - border_half_w
            border_cov = clamp(0.5 - d_border / aa) * box_cov
            if border_cov > 0.0:
                if t_diag < 0.5:
                    b_col = lerp_rgb(c_b_top, c_indigo, t_diag * 2.0)
                    b_op = lerp(0.85, 0.55, t_diag * 2.0)
                else:
                    b_col = lerp_rgb(c_indigo, c_violet, (t_diag - 0.5) * 2.0)
                    b_op = lerp(0.55, 0.85, (t_diag - 0.5) * 2.0)
                pixel = alpha_over(pixel, b_col, border_cov * b_op)

            # 3. Outer echo arcs
            d_out = min(
                sd_arc(px, py, outer_r, outer_angle, arc_half_w, flip_x=False),
                sd_arc(px, py, outer_r, outer_angle, arc_half_w, flip_x=True),
            )
            out_cov = clamp(0.5 - d_out / aa) * box_cov
            if out_cov > 0.0:
                t_arc = clamp(((px + 136.0 * scale) + (py + 126.0 * scale)) / (524.0 * scale))
                pixel = alpha_over(pixel, lerp_rgb(c_indigo, c_violet, t_arc), out_cov)

            # 4. Inner echo arcs
            d_in = min(
                sd_arc(px, py, inner_r, inner_angle, arc_half_w, flip_x=False),
                sd_arc(px, py, inner_r, inner_angle, arc_half_w, flip_x=True),
            )
            in_cov = clamp(0.5 - d_in / aa) * box_cov
            if in_cov > 0.0:
                t_arc = clamp(((px + 86.0 * scale) + (py + 86.0 * scale)) / (344.0 * scale))
                pixel = alpha_over(pixel, lerp_rgb(c_i_a, c_i_b, t_arc), in_cov)

            # 5. Central acoustic core
            d_core = math.hypot(px, py) - core_r
            core_cov = clamp(0.5 - d_core / aa) * box_cov
            if core_cov > 0.0:
                t_core = clamp(math.hypot(px + 3.0 * scale, py + 5.0 * scale) / (core_r * 1.25))
                if t_core < 0.65:
                    core_col = lerp_rgb((255.0, 255.0, 255.0), c_white, t_core / 0.65)
                else:
                    core_col = lerp_rgb(c_white, c_core_edge, (t_core - 0.65) / 0.35)
                pixel = alpha_over(pixel, core_col, core_cov)

            idx = row_off + x * 4
            buf[idx] = int(clamp(pixel[0], 0.0, 255.0) + 0.5)
            buf[idx + 1] = int(clamp(pixel[1], 0.0, 255.0) + 0.5)
            buf[idx + 2] = int(clamp(pixel[2], 0.0, 255.0) + 0.5)
            buf[idx + 3] = int(clamp(pixel[3] * 255.0, 0.0, 255.0) + 0.5)

    return buf


def encode_png_rgba(width: int, height: int, rgba: bytes | bytearray) -> bytes:
    """Encode raw RGBA bytes into a valid PNG byte stream using pure Python."""
    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    stride = width * 4
    raw = bytearray((stride + 1) * height)
    for y in range(height):
        src_start = y * stride
        dst_start = y * (stride + 1)
        raw[dst_start] = 0  # Filter type 0 (None)
        raw[dst_start + 1 : dst_start + 1 + stride] = rgba[src_start : src_start + stride]

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    idat = zlib.compress(bytes(raw), level=9)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", idat)
        + chunk(b"IEND", b"")
    )


def build_ico(entries: list[tuple[int, bytes]]) -> bytes:
    """Build a multi-resolution ICO file embedding PNG-encoded RGBA images."""
    count = len(entries)
    header = struct.pack("<HHH", 0, 1, count)
    dir_entries = bytearray()
    payload = bytearray()
    offset = 6 + 16 * count

    for size, png_bytes in entries:
        w_byte = 0 if size >= 256 else size
        h_byte = 0 if size >= 256 else size
        dir_entries += struct.pack(
            "<BBBBHHII",
            w_byte,
            h_byte,
            0,      # color count (0 = truecolor)
            0,      # reserved
            1,      # color planes
            32,     # bits per pixel
            len(png_bytes),
            offset,
        )
        payload += png_bytes
        offset += len(png_bytes)

    return header + bytes(dir_entries) + bytes(payload)


def render_social_preview(out_path: Path) -> bool:
    """Render 1280x640 social-preview.png using Pillow if available."""
    try:
        from PIL import Image, ImageDraw, ImageFont
    except ImportError:
        print("Pillow not installed; skipping social-preview.png rasterization.")
        return False

    w, h = 1280, 640
    img = Image.new("RGBA", (w, h), (13, 15, 19, 255))
    px = img.load()

    # Background gradient + radial violet glows
    for y in range(h):
        ty = y / (h - 1)
        for x in range(w):
            tx = x / (w - 1)
            t = (tx + ty) * 0.5
            r = lerp(13.0, 20.0, t)
            g = lerp(15.0, 23.0, t)
            b = lerp(19.0, 31.0, t)

            # Subtle 40px grid
            if x % 40 == 0 or y % 40 == 0:
                r = lerp(r, 148.0, 0.045)
                g = lerp(g, 163.0, 0.045)
                b = lerp(b, 184.0, 0.045)

            # Primary radial glow behind mark
            d1 = math.hypot((x - w * 0.28) / (w * 0.52), (y - h * 0.46) / (h * 0.52))
            if d1 < 1.0:
                a1 = 0.24 * (1.0 - d1) ** 2
                r = lerp(r, 99.0, a1)
                g = lerp(g, 102.0, a1)
                b = lerp(b, 241.0, a1)

            # Secondary top-right glow
            d2 = math.hypot((x - w * 0.85) / (w * 0.40), (y - h * 0.18) / (h * 0.40))
            if d2 < 1.0:
                a2 = 0.16 * (1.0 - d2) ** 2
                r = lerp(r, 139.0, a2)
                g = lerp(g, 92.0, a2)
                b = lerp(b, 246.0, a2)

            px[x, y] = (int(r), int(g), int(b), 255)

    draw = ImageDraw.Draw(img, "RGBA")

    # Subtle outer frame
    draw.rounded_rectangle(
        [24, 24, w - 25, h - 25],
        radius=24,
        outline=(148, 163, 184, 32),
        width=2,
    )

    # Composite crisp SDF logo mark (220x220)
    mark_rgba = bytes(render_logo_mark_rgba(220))
    mark_img = Image.frombytes("RGBA", (220, 220), mark_rgba)
    img.alpha_composite(mark_img, (116, 210))

    # Load system fonts cleanly (fallback to Pillow default if unavailable)
    def load_font(candidates: list[str], size: int):
        for path in candidates:
            if Path(path).exists():
                return ImageFont.truetype(path, size)
        return ImageFont.load_default()

    title_font = load_font(
        [
            "C:/Windows/Fonts/segoeuib.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        ],
        84,
    )
    sub_font = load_font(
        [
            "C:/Windows/Fonts/segoeui.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ],
        31,
    )
    pill_font = load_font(
        [
            "C:/Windows/Fonts/consola.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        ],
        16,
    )

    draw.text((392, 200), "Echo AI", font=title_font, fill=(241, 245, 249, 255))
    draw.text(
        (394, 306),
        "Real-Time Multimodal AI Desktop Assistant",
        font=sub_font,
        fill=(148, 163, 184, 255),
    )

    pills = [
        ("Live Voice", 136, (99, 102, 241, 105), (165, 180, 252, 255)),
        ("Screen Context", 174, (139, 92, 246, 105), (196, 181, 253, 255)),
        ("Bring Your Key", 174, (148, 163, 184, 65), (203, 213, 225, 255)),
        ("Tauri + Rust", 166, (99, 102, 241, 80), (165, 180, 252, 255)),
    ]
    px_x = 394
    py_y = 390
    for label, pw, border_col, text_col in pills:
        draw.rounded_rectangle(
            [px_x, py_y, px_x + pw, py_y + 42],
            radius=21,
            fill=(28, 32, 43, 255),
            outline=border_col,
            width=2,
        )
        bbox = draw.textbbox((0, 0), label, font=pill_font)
        tw = bbox[2] - bbox[0]
        th = bbox[3] - bbox[1]
        draw.text(
            (px_x + (pw - tw) / 2, py_y + (42 - th) / 2 - 2),
            label,
            font=pill_font,
            fill=text_col,
        )
        px_x += pw + 16

    img.convert("RGB").save(out_path, format="PNG", optimize=True)
    return True


def main() -> None:
    ICONS_DIR.mkdir(parents=True, exist_ok=True)
    BRANDING_DIR.mkdir(parents=True, exist_ok=True)

    png_targets = {
        32: ICONS_DIR / "32x32.png",
        128: ICONS_DIR / "128x128.png",
        256: ICONS_DIR / "128x128@2x.png",
        512: ICONS_DIR / "icon.png",
    }

    rendered_pngs: dict[int, bytes] = {}
    for size in (16, 32, 48, 128, 256, 512):
        rgba = render_logo_mark_rgba(size)
        rendered_pngs[size] = encode_png_rgba(size, size, rgba)

    for size, path in png_targets.items():
        path.write_bytes(rendered_pngs[size])
        print(f"Wrote {path.relative_to(ROOT)} ({size}x{size}, {len(rendered_pngs[size])} bytes)")

    ico_entries = [(s, rendered_pngs[s]) for s in (16, 32, 48, 256)]
    ico_bytes = build_ico(ico_entries)
    ico_path = ICONS_DIR / "icon.ico"
    ico_path.write_bytes(ico_bytes)
    print(f"Wrote {ico_path.relative_to(ROOT)} (16,32,48,256; {len(ico_bytes)} bytes)")

    sp_path = BRANDING_DIR / "social-preview.png"
    if render_social_preview(sp_path):
        print(f"Wrote {sp_path.relative_to(ROOT)} (1280x640, {sp_path.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
