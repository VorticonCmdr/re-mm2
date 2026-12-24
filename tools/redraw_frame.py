#!/usr/bin/env python3
"""Redraw one race frame from the data files with the rules in graphics.md and compare it with the game's picture.

  redraw_frame.py dump FILE                          save the drawing state of the stopped game
  redraw_frame.py compare FILE MM2 GRFS.PCX PNG...   redraw it and count different pixels
        options after the PNGs: half (tracks 19, 30, 50), nosprites, nodepth (leave out the depth rule)

For dump, the game must run in dosbox-automation (see dosbox_race.py) and be stopped at draw_sprite_list
(0x148f5, live 0x1ed8f5) while hide_sprites (0x82ccf) is 0. The frame shows on the screen two stops later.
"""
import os, pickle, struct, sys, zlib
sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import mm2_formats
SPR, SPRLEN = 0x10f9a8, 0x53000          # the three decoded sprite sheets

def dump(path):
    import dosbox_race as r
    def mem(a, n):                       # a is a live address
        out = b''
        while n: k = min(n, 32768); out += r.read_many((a, k))[0]; a += k; n -= k
        return out
    g = lambda a, n: mem(a + r.DATA, n)
    s = dict(list=g(0x7fe80, 0x804), w=g(0x65c90, 0xc0), pal=g(0x80705, 768), shadow=g(0x162a60, 256),
             frames=g(0x7f680, 0x800), spr=g(SPR, SPRLEN), ptrbase=r.DATA)
    tiles, track_map = struct.unpack('<I4xI', g(0x162a00, 12))
    s['tiles'] = mem(tiles, 0x314 + 320 * 1248); s['map'] = mem(track_map, 0x8000)
    pickle.dump(s, open(path, 'wb'))
    print('sprites', struct.unpack('<I', s['list'][0x800:])[0] // 12, 'camera', struct.unpack_from('<II', s['w'], 12))

def png(d):
    p, idat, pal = 8, b'', None
    while p < len(d):
        n, t = struct.unpack('>I4s', d[p:p+8]); c = d[p+8:p+8+n]; p += 12 + n
        if t == b'IHDR': w, h, _, ct = struct.unpack('>IIBB', c[:10])
        if t == b'PLTE': pal = c
        if t == b'IDAT': idat += c
    raw = zlib.decompress(idat); bpp = {2: 3, 3: 1, 6: 4}[ct]; st = w * bpp; rows = []; prev = bytearray(st)
    for y in range(h):
        f = raw[y*(st+1)]; l = bytearray(raw[y*(st+1)+1:(y+1)*(st+1)])
        for i in range(st if f else 0):
            a = l[i-bpp] if i >= bpp else 0; b = prev[i]; c = prev[i-bpp] if i >= bpp else 0; e = a + b - c
            q = (abs(e-a), abs(e-b), abs(e-c)); l[i] = (l[i] + [0, a, b, (a+b)//2, (a, b, c)[q.index(min(q))]][f]) & 255
        rows.append(l); prev = l
    return w, h, [[tuple((pal[3*r[x]:3*r[x]+3] if bpp == 1 else r[x*bpp:x*bpp+3])) for x in range(w)] for r in rows]

def redraw(s, sheet, half, sprites, depth):
    W, H = struct.unpack_from('<II', s['w'], 0x1c); cx, cy = struct.unpack_from('<II', s['w'], 12); fine = cx & 15
    _, ph, px, _ = mm2_formats.pcx(open(sheet, 'rb').read()); T = 16 if half else 32; cy = cy // 2 if half else cy
    t = s['tiles'][0x314:]; at = lambda y, x: (800 + y) * 320 + 192 + x
    pat = [[t[at(y, (x & 16) + x % 4 * 4 + x % 16 // 4)] for x in range(32)] for y in range(32)]
    print('camera', cx, cy, 'pattern moved by', [(a, b) for a in range(32) for b in range(32)
          if all(pat[(y+b) % 32][(x+a) % 32] == px[at(y, x)] for y in range(32) for x in range(32))])
    mw, mh = struct.unpack('>HH', s['map'][:4]); img = [bytearray(W + 16) for _ in range(H)]
    for y in range(H):
        for x in range(W + 16):
            wx, wy = cx - fine + x, cy + y
            k = struct.unpack_from('<H', s['map'], 4 + 2 * (wx // T % mw * mh + wy // T % mh))[0]
            q = (k // 10 * 32 + wy % T) * 320 + k % 10 * 32 + wx % T
            img[y][x] = (px[q] if q < len(px) else 0) or pat[wy % 32][wx % 32]
    n = struct.unpack('<I', s['list'][0x800:])[0] // 12 if sprites else 0
    for i in reversed(range(n)):
        X, Y, shape, flags, car, kind = struct.unpack_from('<6H', s['list'], 12 * i)
        p, w, h = struct.unpack_from('<IBxB', s['frames'], 8 * shape); p -= s['ptrbase'] + SPR
        if kind: X += 4 * w; Y += h // 2
        left = X - 128 - (4 * w - 1) + fine; top = Y - 128 - (h - 1) // 2; colour = 0 if car == 0xffff else 4 * car
        for y in range(max(0, -top), min(h, H - top)):
            for x in range(max(0, -left), min(8 * w, W + 16 - left)):
                sx = 8 * w - 1 - x if flags & 1 else x; sy = h - 1 - y if flags & 2 else y
                v = s['spr'][p + 320 * sy + 80 * (sx & 3) + (sx >> 2)]; d = img[top+y][left+x]
                if kind == 2: img[top+y][left+x] = s['shadow'][d] if v else d
                elif v > d if depth and flags < 16 else v: img[top+y][left+x] = v | colour
    return [r[fine:fine+W] for r in img]

def main(a):
    if a[:1] == ['dump'] and len(a) == 2: return dump(a[1])
    if a[:1] != ['compare'] or len(a) < 5: sys.exit(__doc__)
    o = [x for x in a[4:] if x in ('half', 'nosprites', 'nodepth')]; s = pickle.load(open(a[1], 'rb'))
    img = redraw(s, os.path.join(a[2], 'GRFS', a[3]), 'half' in o, 'nosprites' not in o, 'nodepth' not in o)
    for f in a[4:]:
        if f in o: continue
        w, h, rgb = png(open(f, 'rb').read())
        if (w, h) != (len(img[0]), len(img)): sys.exit('the picture must have the size of the game screen')
        bad = [(x, y) for y in range(h) for x in range(w) if tuple(v >> 2 for v in rgb[y][x]) != tuple(s['pal'][3*img[y][x]:3*img[y][x]+3])]
        print(len(bad), 'different pixels of', w * h, 'in x %d-%d y %d-%d' % (min(bad)[0], max(bad)[0], min(q[1] for q in bad), max(q[1] for q in bad)) if bad else '')
if __name__ == '__main__': main(sys.argv[1:])
