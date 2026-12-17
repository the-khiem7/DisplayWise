"""Build assets/displaywise.ico from the split-screen mark (assets/mark.svg).

The mark is three rounded rectangles on a 64 x 64 grid, drawn here with the
same numbers as the vector file and scaled down from an 8x canvas.
Needs Pillow. Run from the repository root: python assets/source/make_icon.py
"""
import io
import struct
from PIL import Image, ImageDraw

SIZES = [16, 24, 32, 48, 64, 128, 256]
TEAL = (10, 127, 112, 255)


def draw(size):
    k = 8
    px = size * k
    s = px / 64.0
    layer = Image.new("RGBA", (px, px), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    d.rounded_rectangle([0, 0, px - 1, px - 1], radius=16 * s, fill=TEAL)
    white = Image.new("RGBA", (px, px), (0, 0, 0, 0))
    ImageDraw.Draw(white).rounded_rectangle([13 * s, 13 * s, 30 * s - 1, 51 * s - 1], radius=6 * s, fill=(255, 255, 255, 255))
    faded = Image.new("RGBA", (px, px), (0, 0, 0, 0))
    ImageDraw.Draw(faded).rounded_rectangle([34 * s, 13 * s, 51 * s - 1, 51 * s - 1], radius=6 * s, fill=(255, 255, 255, int(255 * 0.55)))
    layer = Image.alpha_composite(layer, white)
    layer = Image.alpha_composite(layer, faded)
    return layer.resize((size, size), Image.LANCZOS)


def main():
    pngs = []
    for size in SIZES:
        buf = io.BytesIO()
        draw(size).save(buf, "PNG")
        pngs.append((size, buf.getvalue()))
    out = struct.pack("<HHH", 0, 1, len(pngs))
    offset = 6 + 16 * len(pngs)
    body = b""
    for size, data in pngs:
        dim = 0 if size >= 256 else size
        out += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
        body += data
    with open("assets/displaywise.ico", "wb") as f:
        f.write(out + body)


main()
