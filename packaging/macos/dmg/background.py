#!/usr/bin/env python3
"""Background of the RustyZoo disk image: soft cream, an arrow from the app slot to the Applications slot
and a line of text. Our own art (the palette of the icon, Liberation Sans from fonts/).

    python3 background.py   # writes ../../icon/dmg/background.png (660x400) and background@2x.png (1320x800)

Needs Pillow. dmgbuild finds background@2x.png next to background.png and combines both into one
Retina TIFF. The slots (centres at 180,190 and 480,190) are the ones of settings.py.
"""
import pathlib

from PIL import Image, ImageDraw, ImageFont

HERE = pathlib.Path(__file__).resolve().parent
OUT = HERE / "../../icon/dmg"  # the project art folder: the images are binary, outside the text lint
FONT = HERE / "../../../fonts/LiberationSans-Bold.ttf"
W, H = 660, 400


def draw(s):
    img = Image.new("RGB", (W * s, H * s), "#fff8e2")
    d = ImageDraw.Draw(img)
    # a soft band of green at the foot
    for y in range(H * s):
        t = max(0.0, (y / s - 250) / 150)
        c = tuple(round(a + (b - a) * t) for a, b in zip((0xFF, 0xF8, 0xE2), (0xDD, 0xE6, 0xB4)))
        d.line([(0, y), (W * s, y)], fill=c)
    ink = "#6c9238"
    # arrow between the slots: shaft, then head
    y, x0, x1 = 190 * s, 285 * s, 375 * s
    d.line([(x0, y), (x1 - 12 * s, y)], fill=ink, width=10 * s)
    d.polygon([(x1 - 22 * s, y - 24 * s), (x1 + 14 * s, y), (x1 - 22 * s, y + 24 * s)], fill=ink)
    font = ImageFont.truetype(str(FONT), 26 * s)
    d.text((W * s // 2, 62 * s), "Drag RustyZoo to Applications", font=font, fill="#416a31", anchor="mm")
    return img


if __name__ == "__main__":
    draw(1).save(OUT / "background.png", optimize=True)
    draw(2).save(OUT / "background@2x.png", optimize=True)
