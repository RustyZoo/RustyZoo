#!/usr/bin/env python3
"""RustyZoo app icon: hand-placed pixel art, native 16, 24 and 32 grids.

    python3 build.py   # writes png/, rustyzoo.ico and the layers of AppIcon.icon
    and AppIconDebug.icon

Nearest neighbour only: every larger size is an integer upscale of a native grid.
"""
import pathlib
import shutil

from PIL import Image, ImageChops, ImageFilter

OUT = pathlib.Path(__file__).resolve().parent

PAL = {
    '.': None,
    'k': '#1f2416',
    'h': '#fff8e2', 'p': '#f1e8cf', 'q': '#bdbba0', 'Q': '#7f8676',
    'L': '#a9c25a', 'l': '#6c9238', 'G': '#416a31', 'g': '#2d4a22', 'd': '#1b2f24',
    'O': '#f3b45c', 'o': '#df7a3a', 'r': '#b04e2a', 'R': '#6c2c2e',
    'Y': '#fff0b0', 'y': '#f0cd68', 'b': '#c4923a', 'B': '#7a6232',
}

# native 16: two stone pillars with brass caps, arched rust sign with RZ, four bars
GATE16 = [
    '.kk...kkkk...kk.',
    'kYbk.kooork.kYbk',
    'kbBkkoorrrrkkbBk',
    'kkkkorrrrrrRkkkk',
    'khqkpprrpppRkhqk',
    'khqkprprrrpRkhqk',
    'khqkpprrrprRkhqk',
    'khqkprprprrRkhqk',
    'khqkprprpppRkhqk',
    'khqkRRRRRRRRkhqk',
    'kqqkkkkkkkkkkqqk',
    'khqkGyGyyGyGkhqk',
    'khqkGkGkkGkGkhqk',
    'khqkgkgkkgkgkhqk',
    'khqkgkgkkgkgkhqk',
    'kkkkkkkkkkkkkkkk',
]

# native 24 (ICO only)
GATE24 = [
    '..kk.....kkkkkk.....kk..',
    '.kYbk..kkooooorkk..kYbk.',
    '.kbBk.koorrrrrrrrk.kbBk.',
    'kkkkkkorrrrrrrrrrrkkkkkk',
    'kyyybkoppprrrppppRkyyybk',
    'kkkkkkopRRprrrRRpRkkkkkk',
    'khpqQkopRrpRrrrprRkhpqQk',
    'khpqQkoppprRrrprRRkhpqQk',
    'khpqQkopRpRrrprRrRkhpqQk',
    'khpqQkopRrprrppppRkhpqQk',
    'khpqQkrRRRRRRRRRRRkhpqQk',
    'kqqqqkkkkkkkkkkkkkkqqqqk',
    'khpqQkyGyGGyyGGyGykhpqQk',
    'khpqQkkGkGGkkGGkGkkhpqQk',
    'khpqQkkGkGGkkGGkGkkhpqQk',
    'khpqQkkGkGGkkGGkGkkhpqQk',
    'khpqQkkGkGGkkGGkGkkhpqQk',
    'kqqqqkkkkkkkkkkkkkkqqqqk',
    'khpqQkkgkggkkggkgkkhpqQk',
    'khpqQkkgkggkkggkgkkhpqQk',
    'khpqQkkgkggkkggkgkkhpqQk',
    'khpqQkkgkggkkggkgkkhpqQk',
    'khpqQkkgkggkkggkgkkhpqQk',
    'kkkkkkkkkkkkkkkkkkkkkkkk',
]

# native 32
GATE32 = [
    '..kkkk......kkkkkkkk......kkkk..',
    '.kYybbk...kkooooooorkk...kYybbk.',
    '.kybbBk..koorrrrrrrrrrk..kybbBk.',
    '..kBBk..korrrrrrrrrrrrrk..kBBk..',
    'kkkkkkkkoppppprrrpppppprkkkkkkkk',
    'kyyyyybkoppRRpprrrRRRppRkyyyyybk',
    'kbbbbbBkoppRrppRrrrrppRRkbbbbbBk',
    'kkkkkkkkopppppRRrrrppRRRkkkkkkkk',
    'khpppqQkoppRppRrrrppRRrRkhpppqQk',
    'khpppqQkoppRrpprrppRRrrRkhpppqQk',
    'khpppqQkoppRrppRrppRrrrRkhpppqQk',
    'khpppqQkoppRrppRrppppppRkhpppqQk',
    'khpppqQkrRRRRRRRRRRRRRRRkhpppqQk',
    'kqqqqqqkkkkkkkkkkkkkkkkkkqqqqqqk',
    'khpppqQkyGyGyGGyyGGyGyGykhpppqQk',
    'khpppqQkkGkGkGGkkGGkGkGkkhpppqQk',
    'khpppqQkkGkGkGGkkGGkGkGkkhpppqQk',
    'khpppqQkkGkGkGGkkGGkGkGkkhpppqQk',
    'khpppqQkkkkkkkkkkkkkkkkkkhpppqQk',
    'kqqqqqqkkGkGkGGkkGGkGkGkkqqqqqqk',
    'khpppqQkkGkGkGGkkGGkGkGkkhpppqQk',
    'khpppqQkkGkGkGGkkGGkGkGkkhpppqQk',
    'khpppqQkkgkgkggkkggkgkgkkhpppqQk',
    'khpppqQkkgkgkggkkggkgkgkkhpppqQk',
    'khpppqQkkgkgkggkkggkgkgkkhpppqQk',
    'kqqqqqqkkgkgkggkkggkgkgkkqqqqqqk',
    'khpppqQkkkkkkkkkkkkkkkkkkhpppqQk',
    'khpppqQkkgkgkggkkggkgkgkkhpppqQk',
    'khpppqQkkgkgkggkkggkgkgkkhpppqQk',
    'khpppqQkkgkgkggkkggkgkgkkhpppqQk',
    'khpppqQkkgkgkggkkggkgkgkkhpppqQk',
    'kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk',
]

def rgb(h):
    return tuple(int(h[i:i + 2], 16) for i in (1, 3, 5))


def sprite(rows):
    n = len(rows)
    assert all(len(r) == n for r in rows), [i for i, r in enumerate(rows) if len(r) != n]
    im = Image.new('RGBA', (n, n))
    im.putdata([rgb(PAL[c]) + (255,) if PAL[c] else (0, 0, 0, 0) for r in rows for c in r])
    return im


def up(im, k):
    return im.resize((im.width * k, im.height * k), Image.NEAREST)


def sizes(s16, s24, s32):
    """Every exported size -> RGBA image, nearest neighbour from the native grids."""
    out = {16: s16, 24: s24, 32: s32, 48: up(s16, 3), 64: up(s32, 2)}
    out.update({n: up(s32, n // 32) for n in (128, 256, 512, 1024)})
    return out


def layers(s32):
    """Icon Composer layers, 1024 square: a two-tone sky and grass, and the gate upscaled 20 times, centred."""
    bg = Image.new('RGBA', (1024, 1024), rgb(PAL['Y']) + (255,))
    bg.paste(rgb(PAL['L']) + (255,), (0, 704, 1024, 1024))
    fg = Image.new('RGBA', (1024, 1024))
    fg.paste(up(s32, 20), (192, 192))
    return bg, fg


FONT = {'D': '110101101101110', 'E': '111100110100111', 'V': '101101101101010'}  # 3x5, row by row


def debug_layers(s32):
    """Dev-build layers: blueprint gradient with a grid, the gate as a one-pixel outline, a DEV badge."""
    bg = Image.new('RGBA', (1024, 1024))
    for y in range(32):
        bg.paste((20 + y, 60 + 2 * y, 130 + 3 * y, 255), (0, y * 32, 1024, y * 32 + 32))
    for i in range(0, 1024, 64):
        bg.paste((200, 225, 255, 255), (i, 0, i + 4, 1024))
        bg.paste((200, 225, 255, 255), (0, i, 1024, i + 4))
    a = Image.new('L', (1024, 1024))
    a.paste(up(s32, 20).getchannel('A'), (192, 192))
    fg = Image.new('RGBA', (1024, 1024))
    ring = ImageChops.subtract(a.filter(ImageFilter.MaxFilter(41)), a)  # 41 = one native pixel (20) each side
    g = Image.new('L', (1024, 1024))
    g.paste(up(s32, 20).convert('L').point(lambda v: 100 if v > 60 else 0), (192, 192))  # ghost of the art, dark lines left out
    fg.paste((255, 255, 255, 255), (0, 0), g)
    fg.paste((255, 255, 255, 255), (0, 0), ring)
    fg.paste(rgb(PAL['O']) + (255,), (382, 864, 642, 1004))
    for n, ch in enumerate('DEV'):
        for i, bit in enumerate(FONT[ch]):
            if bit == '1':
                x, y = 402 + (n * 4 + i % 3) * 20, 884 + i // 3 * 20
                fg.paste(rgb(PAL['k']) + (255,), (x, y, x + 20, y + 20))
    return bg, fg


def main():
    ex = sizes(sprite(GATE16), sprite(GATE24), sprite(GATE32))
    (OUT / 'png').mkdir(exist_ok=True)
    for n in (16, 32, 48, 64, 128, 256, 512, 1024):
        ex[n].save(OUT / 'png' / f'rustyzoo-{n}.png', optimize=True)
    ico = [16, 24, 32, 48, 64, 128, 256]
    ex[256].save(OUT / 'rustyzoo.ico', sizes=[(n, n) for n in ico], append_images=[ex[n] for n in ico])
    bg, fg = layers(sprite(GATE32))
    bg.save(OUT / 'AppIcon.icon' / 'Assets' / 'background.png', optimize=True)
    fg.save(OUT / 'AppIcon.icon' / 'Assets' / 'foreground.png', optimize=True)
    dbg = OUT / 'AppIconDebug.icon'
    (dbg / 'Assets').mkdir(parents=True, exist_ok=True)
    shutil.copy(OUT / 'AppIcon.icon' / 'icon.json', dbg / 'icon.json')
    for name, im in zip(('background', 'foreground'), debug_layers(sprite(GATE32))):
        im.save(dbg / 'Assets' / f'{name}.png', optimize=True)


if __name__ == '__main__':
    main()
