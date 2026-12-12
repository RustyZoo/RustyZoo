The pixel grids in `build.py` are the source of the icon; everything else here is generated.
`python3 build.py` (needs Pillow) regenerates every file in `png/` and `rustyzoo.ico`.

`dmg/` holds the disk image backgrounds, written by `packaging/macos/dmg/background.py`.
