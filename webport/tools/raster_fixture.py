#!/usr/bin/env python3
"""Generate differential fixtures for the Rust race-frame rasterizer.

Builds a small synthetic drawing state `s` (the same dict `redraw_frame.py dump` makes),
calls the validated reference `redraw()` for several scenarios, and writes both the raw
inputs and the expected output pixels under crates/mm2_core/tests/fixtures/raster/. The Rust
integration test (tests/raster.rs) loads the same bytes, runs `render_frame`, and asserts the
pixels are identical.

Run with plain `python3` (NOT -I): redraw_frame imports mm2_formats, adding its own directory
to sys.path.

  python3 webport/tools/raster_fixture.py
"""
import os, struct, sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))              # .../mm2
sys.path.insert(0, os.path.join(ROOT, 'docs', 'tools'))
import redraw_frame                                        # adds its own dir for mm2_formats

OUT = os.path.join(HERE, '..', 'crates', 'mm2_core', 'tests', 'fixtures', 'raster')
OUT = os.path.abspath(OUT)

# --- geometry / layout the whole fixture shares -----------------------------------------
W, H = 48, 32
CX, CY = 5, 4                      # fine = cx & 15 = 5 (non-zero fine horizontal scroll)
MW, MH = 4, 4                      # tiny 4x4 track map
PTRBASE = 0x100000
SPR_BASE = redraw_frame.SPR        # must match the constant redraw() subtracts (0x10f9a8)
GRFS_W, GRFS_H = 320, 832          # 320 wide (10 tiles/row); tall enough for the y=800 pattern

TILE_PX = 32


def grfs_pixels():
    """A 320x832 GRFS picture. Tiles 0..3 carry the track; everything else is 0."""
    px = bytearray(GRFS_W * GRFS_H)

    def put(tile, fn):
        gx, gy = (tile % 10) * TILE_PX, (tile // 10) * TILE_PX
        for y in range(TILE_PX):
            for x in range(TILE_PX):
                px[(gy + y) * GRFS_W + gx + x] = fn(x, y) & 0xFF

    put(0, lambda x, y: 0 if (x == 0 or y == 0) else 20 + (x + 3 * y) % 80)   # plain ground
    put(1, lambda x, y: 0 if (x + y) % 3 == 0 else 40 + (x * y) % 60)         # holes -> pattern
    put(2, lambda x, y: 150 + (x + y) % 50)                                   # high scenery
    put(3, lambda x, y: 60 + (x + 2 * y) % 40)
    return bytes(px)


def encode_pcx(px, w, h):
    """Minimal 8-bit PCX (header + RLE body + 0x0C marker + 768 palette) that both
    mm2_formats.pcx and crates/mm2_core/src/fileio/pcx.rs decode back to `px`."""
    hdr = bytearray(128)
    hdr[0] = 0x0A            # id
    hdr[1] = 5               # version
    hdr[2] = 1               # RLE
    hdr[3] = 8               # bits per plane
    struct.pack_into('<4H', hdr, 4, 0, 0, w - 1, h - 1)   # x0,y0,x1,y1
    hdr[65] = 1              # planes
    struct.pack_into('<H', hdr, 66, w)                    # bytes per line (= width, no padding)
    body = bytearray()
    for y in range(h):
        row = px[y * w:(y + 1) * w]
        i = 0
        while i < len(row):
            v = row[i]
            run = 1
            while i + run < len(row) and row[i + run] == v and run < 63:
                run += 1
            if run > 1 or v >= 0xC0:
                body += bytes([0xC0 | run, v])
            else:
                body.append(v)
            i += run
    pal = bytes((i // 3) & 0xFF for i in range(768))      # arbitrary; not used for index output
    return bytes(hdr) + bytes(body) + b'\x0C' + pal


def tiles_blob():
    """0x314-byte header + a 320x832 planar area; only the 32x32 pattern region (x192,y800)
    needs real data (colour 0 in a tile shows it through)."""
    b = bytearray(0x314 + GRFS_W * GRFS_H)
    td = memoryview(b)[0x314:]
    for y in range(32):
        for x in range(32):
            col = (x & 16) + x % 4 * 4 + x % 16 // 4
            td[(800 + y) * GRFS_W + 192 + col] = (100 + (y * 7 + col) % 50) & 0xFF
    return bytes(b)


def map_blob():
    b = bytearray(4 + 2 * MW * MH)
    b[1], b[3] = MW, MH                       # big-endian w,h (high bytes stay 0)
    tiles = {0: 0, 1: 3, 4: 1, 5: 2}          # map index col*mh+row -> GRFS tile number
    for idx, k in tiles.items():
        struct.pack_into('<H', b, 4 + 2 * idx, k)
    return bytes(b)


def w_blob():
    b = bytearray(0xC0)
    struct.pack_into('<II', b, 12, CX, CY)    # camera
    struct.pack_into('<II', b, 0x1C, W, H)    # screen size
    return bytes(b)


def shadow_blob():
    # Ground (<128) -> one of 12 dark greys; 128+ unchanged (shadows spare cars/high scenery).
    return bytes(i if i >= 128 else 144 + i % 12 for i in range(256))


# --- sprite sheet + shape table ---------------------------------------------------------
# shape -> (sheet offset, width/8, height, pixel function(sx, sy))
SHAPES = {
    0: (0x0000, 1, 8, lambda sx, sy: 0 if (sx == 0 or sy == 0) else 128 + (sx * sy) % 8),
    1: (0x1000, 2, 8, lambda sx, sy: 0 if (sx + sy) % 5 == 0 else 180 + (sx + sy) % 40),
    2: (0x2000, 1, 8, lambda sx, sy: 0 if (sx + sy) % 4 == 0 else 5 + (sx * sy) % 10),
}


def spr_and_frames():
    spr = bytearray(0x3000)
    frames = bytearray(8 * 4)
    for shape in range(4):
        off, w8, h, fn = SHAPES.get(shape, SHAPES[0])
        struct.pack_into('<IBxB', frames, 8 * shape, PTRBASE + SPR_BASE + off, w8, h)
        for sy in range(h):
            for sx in range(8 * w8):
                spr[off + 320 * sy + 80 * (sx & 3) + (sx >> 2)] = fn(sx, sy) & 0xFF
    return bytes(spr), bytes(frames)


# sprite_list entries: (X, Y, shape, flags, car, kind)
SPRITES = [
    (136, 136, 0, 0, 0xFFFF, 0),   # plain sprite, no car colour, centred
    (146, 136, 0, 1, 0, 0),        # mirrored left-right (flag 1), car 1
    (160, 136, 1, 3, 2, 0),        # mirrored both ways (flag 3), car 3, wider shape
    (136, 149, 2, 0, 0xFFFF, 0),   # low colours over ground: lost under the depth rule
    (140, 150, 0, 0, 0xFFFF, 2),   # shadow (kind 2)
    (161, 149, 0, 16, 1, 0),       # flag >= 16: always in front, ignores depth
    (130, 140, 1, 0, 3, 1),        # kind 1: position is the upper-left corner, car 4
]


def list_blob():
    b = bytearray(0x804)
    for i, (x, y, shape, flags, car, kind) in enumerate(SPRITES):
        struct.pack_into('<6H', b, 12 * i, x, y, shape, flags, car, kind)
    struct.pack_into('<I', b, 0x800, 12 * len(SPRITES))   # the list stores its own byte length
    return bytes(b)


CASES = [
    # name, half, sprites, depth
    ('full', False, True, True),
    ('nodepth', False, True, False),
    ('nosprites', False, False, True),
    ('half', True, True, True),
]


def main():
    os.makedirs(OUT, exist_ok=True)
    spr, frames = spr_and_frames()
    grfs = encode_pcx(grfs_pixels(), GRFS_W, GRFS_H)
    tiles = tiles_blob()
    mp = map_blob()
    wb = w_blob()
    pal = bytes((i // 3) & 0xFF for i in range(768))  # dummy palette (only indices compared)
    shadow = shadow_blob()
    lst = list_blob()

    # Shared inputs at the fixture root.
    for name, data in [('tiles.bin', tiles), ('grfs.pcx', grfs), ('map.bin', mp),
                       ('w.bin', wb), ('pal.bin', pal), ('shadow.bin', shadow),
                       ('frames.bin', frames), ('list.bin', lst), ('spr.bin', spr)]:
        open(os.path.join(OUT, name), 'wb').write(data)

    sheet = os.path.join(OUT, 'grfs.pcx')
    s = dict(list=lst, w=wb, pal=pal, shadow=shadow, frames=frames, spr=spr,
             ptrbase=PTRBASE, tiles=tiles, map=mp)

    for name, half, sprites, depth in CASES:
        d = os.path.join(OUT, name)
        os.makedirs(d, exist_ok=True)
        img = redraw_frame.redraw(s, sheet, half, sprites, depth)
        assert len(img) == H and all(len(r) == W for r in img), 'unexpected frame size'
        expected = bytes(b for row in img for b in row)
        open(os.path.join(d, 'expected.bin'), 'wb').write(expected)
        meta = struct.pack('<IIBBB', PTRBASE, SPR_BASE, half, sprites, depth)
        open(os.path.join(d, 'meta.bin'), 'wb').write(meta)
        nonzero = sum(1 for v in expected if v)
        print('%-10s %dx%d  %d/%d non-zero pixels' % (name, W, H, nonzero, W * H))

    print('wrote fixtures to', OUT)


if __name__ == '__main__':
    main()
