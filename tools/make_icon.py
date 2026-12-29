"""Draws the app icon, a fine silver omega on a graphite squircle, into
assets/app.ico and assets/app.png.

The artwork is defined here, in a 1024-unit square: no font or third-party
drawing is used. Needs numpy and Pillow.

    python tools/make_icon.py [preview.png]
"""

import io
import struct
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]


def style(size):
    """Hand-tuned per size: margin around the tile, the glyph's scale and its
    stroke widths at the sides, the top and the feet, and the edge's opacity."""
    if size <= 16:
        return dict(margin=0, scale=1.20, side=98, top=64, foot=64, edge=0.50)
    if size <= 20:
        return dict(margin=0, scale=1.18, side=88, top=56, foot=56, edge=0.50)
    if size <= 24:
        return dict(margin=0, scale=1.16, side=82, top=48, foot=48, edge=0.46)
    if size <= 32:
        return dict(margin=16, scale=1.10, side=74, top=40, foot=40, edge=0.42)
    if size <= 48:
        return dict(margin=44, scale=1.00, side=66, top=32, foot=32, edge=0.30)
    if size <= 64:
        return dict(margin=60, scale=0.95, side=62, top=30, foot=30, edge=0.24)
    return dict(margin=76, scale=0.88, side=56, top=26, foot=26, edge=0.16)


def bezier(p0, p1, p2, p3, n=80):
    t = np.linspace(0, 1, n)[:, None]
    p = [np.array(v, float) for v in (p0, p1, p2, p3)]
    u = 1 - t
    return (u**3 * p[0] + 3 * u * u * t * p[1] + 3 * u * t * t * p[2] + t**3 * p[3]).tolist()


def omega(side, top, foot, scale):
    """The outline of a high-contrast omega: heavy sides, a fine top and feet."""
    base = 788.0
    ft = base - foot
    left, right, high, mid = 222.0, 778.0, 190.0, 468.0
    points = [(left - 4, base), (left - 4, ft), (362, ft)]
    points += bezier((362, ft), (270, 688), (left, 590), (left, mid))
    points += bezier((left, mid), (left, 300), (340, high), (500, high))
    points += bezier((500, high), (660, high), (right, 300), (right, mid))
    points += bezier((right, mid), (right, 590), (730, 688), (638, ft))
    points += [(right + 4, ft), (right + 4, base), (556, base), (556, ft - 4)]
    inner_left, inner_right, inner_high = left + side, right - side, high + top
    points += bezier((556, ft - 4), (640, 694), (inner_right, 586), (inner_right, mid))
    points += bezier((inner_right, mid), (inner_right, 322), (604, inner_high), (500, inner_high))
    points += bezier((500, inner_high), (396, inner_high), (inner_left, 322), (inner_left, mid))
    points += bezier((inner_left, mid), (inner_left, 586), (360, 694), (444, ft - 4))
    points += [(444, base)]
    return [((x - 500) * scale + 512, (y - 489) * scale + 512) for x, y in points]


def squircle(x, y, half, n=5.0):
    """Negative inside a continuous-corner square centred in the canvas."""
    u, v = np.abs(x - 512) / half, np.abs(y - 512) / half
    return (u**n + v**n) ** (1 / n) * half - half


def mix(a, b, t):
    t = np.clip(t, 0, 1)[..., None]
    return np.asarray(a) * (1 - t) + np.asarray(b) * t


def draw(size):
    s = style(size)
    ss = 4 if size >= 128 else 8
    n = size * ss
    unit = 1024 / n
    y, x = (np.mgrid[0:n, 0:n] + 0.5) * unit
    half = 512 - s["margin"]
    d = squircle(x, y, half)
    inside = (d <= 0).astype(float)

    # Graphite, lit from above.
    colour = mix((58, 59, 64), (18, 18, 21), y / 1024)

    glyph = Image.new("L", (n, n), 0)
    outline = omega(s["side"], s["top"], s["foot"], s["scale"])
    ImageDraw.Draw(glyph).polygon([(px / unit, py / unit) for px, py in outline], fill=255)
    cover = (np.asarray(glyph, float) / 255)[..., None]
    silver = mix((255, 255, 255), (176, 180, 190), (y - 220) / 580)
    colour = colour * (1 - cover) + silver * cover

    # A lighter edge, about a pixel wide, so that the tile does not sink into a
    # dark taskbar.
    width = max(6.0, 1024 / size)
    ring = np.clip((d + width) / unit + 0.5, 0, 1) * inside
    colour = mix(colour, (255, 255, 255), ring * s["edge"])

    alpha = inside.copy()
    rgb = colour
    if s["margin"] > 40:
        cast = squircle(x, y - 18, half - 6)
        shade = np.exp(-np.clip(cast, 0, None) ** 2 / (2 * 22.0**2)) * 0.26
        alpha = inside + shade * (1 - inside)
        weight = np.where(alpha > 0, inside / np.maximum(alpha, 1e-6), 0)[..., None]
        rgb = colour * weight

    # Average the samples with premultiplied colour.
    pre = np.dstack([rgb * alpha[..., None], alpha])
    pre = pre.reshape(size, ss, size, ss, 4).mean(axis=(1, 3))
    a = pre[..., 3:]
    out = np.dstack([np.where(a > 0, pre[..., :3] / np.maximum(a, 1e-6), 0), a * 255])
    return Image.fromarray(np.clip(out + 0.5, 0, 255).astype(np.uint8), "RGBA")


def entry(image):
    """One picture of an .ico: a PNG at 256, a 32-bit bitmap below."""
    w, h = image.size
    if w >= 256:
        data = io.BytesIO()
        image.save(data, "PNG", optimize=True)
        return data.getvalue()
    header = struct.pack("<IiiHHIIiiII", 40, w, h * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    pixels = np.asarray(image)[::-1]
    bgra = pixels[..., [2, 1, 0, 3]].tobytes()
    stride = (w + 31) // 32 * 4
    mask = bytearray(stride * h)
    for row in range(h):
        for col in range(w):
            if pixels[row, col, 3] == 0:
                mask[row * stride + col // 8] |= 0x80 >> (col % 8)
    return header + bgra + bytes(mask)


def write_ico(path, images):
    blobs = [entry(i) for i in images]
    offset = 6 + 16 * len(blobs)
    table = struct.pack("<HHH", 0, 1, len(blobs))
    for image, blob in zip(images, blobs):
        side = image.width % 256
        table += struct.pack("<BBBBHHII", side, side, 0, 0, 1, 32, len(blob), offset)
        offset += len(blob)
    path.write_bytes(table + b"".join(blobs))


def preview(path, images):
    """Every size on a light and a dark ground, and the small ones enlarged."""
    width = sum(i.width for i in images) + 24 * (len(images) + 1)
    sheet = Image.new("RGB", (max(width, 900), 1000), (255, 255, 255))
    pen = ImageDraw.Draw(sheet)
    try:
        font = ImageFont.truetype("segoeui.ttf", 13)
    except OSError:
        font = ImageFont.load_default()
    for row, (ground, ink) in enumerate([((243, 243, 243), (0, 0, 0)), ((32, 32, 32), (255, 255, 255))]):
        top = row * 320
        pen.rectangle([0, top, sheet.width, top + 320], fill=ground)
        x = 24
        for image in images:
            sheet.paste(image, (x, top + 280 - image.height), image)
            pen.text((x, top + 290), str(image.width), fill=ink, font=font)
            x += image.width + 24
        big_x = 24
        base = 640 + row * 180
        pen.rectangle([0, base, sheet.width, base + 180], fill=ground)
        for image in images[:4]:
            zoomed = image.resize((image.width * 5, image.height * 5), Image.NEAREST)
            sheet.paste(zoomed, (big_x, base + 170 - zoomed.height), zoomed)
            big_x += zoomed.width + 24
    sheet.save(path)


def main():
    root = Path(__file__).resolve().parent.parent
    images = [draw(size) for size in SIZES]
    write_ico(root / "assets" / "app.ico", images)
    images[-1].save(root / "assets" / "app.png", optimize=True)
    if len(sys.argv) > 1:
        preview(sys.argv[1], images)


if __name__ == "__main__":
    main()
