#!/usr/bin/env python3
"""Read and check the data files of Micro Machines 2 (DOS). See docs/file-formats.md.

  python3 -I mm2_formats.py check <MM2 folder> [<CD folder>]
  python3 -I mm2_formats.py map   <MM2 folder> KITCHEN1 KITCHENB out.png
  python3 -I mm2_formats.py surface <MM2 folder> KITCHEN1 COLLIS1 out.png
  python3 -I mm2_formats.py video <file.zlo> <frame number> out.png
  python3 -I mm2_formats.py logo  <sslogo.fmv> <frame number> out.png
  python3 -I mm2_formats.py course <coursxxx.dat> out.png
  python3 -I mm2_formats.py save  <nvrfile.dat>

Only reads the game files; writes nothing except the named PNG.
"""
import glob, os, struct, sys, zlib


def u16(b, o): return struct.unpack_from('<H', b, o)[0]
def u32(b, o): return struct.unpack_from('<I', b, o)[0]


def read(path):
    with open(path, 'rb') as f:
        return f.read()


def write_png(path, w, h, pixels, palette):
    def chunk(tag, data):
        return struct.pack('>I', len(data)) + tag + data + struct.pack('>I', zlib.crc32(tag + data))
    rows = b''.join(b'\0' + bytes(pixels[y * w:(y + 1) * w]) for y in range(h))
    with open(path, 'wb') as f:
        f.write(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 3, 0, 0, 0))
                + chunk(b'PLTE', bytes(palette)) + chunk(b'IDAT', zlib.compress(rows)) + chunk(b'IEND', b''))


# ---------------------------------------------------------------- pictures
def rle(b, p, size):
    """PCX run-length code. Returns (pixels, position after the last byte used)."""
    out = bytearray()
    while len(out) < size:
        v = b[p]; p += 1
        if v >= 0xC0:
            out += bytes([b[p]]) * (v & 0x3F); p += 1
        else:
            out.append(v)
    return out, p


def pcx(b):
    x0, y0, x1, y1 = struct.unpack_from('<4H', b, 4)
    w, h, line = x1 - x0 + 1, y1 - y0 + 1, u16(b, 66)
    raw, p = rle(b, 128, line * h)
    if len(raw) != line * h:
        raise ValueError('run crosses the end of the picture')
    return w, h, b''.join(bytes(raw[y * line:y * line + w]) for y in range(h)), b[-768:]


def logo_frames(b):
    count = next(i for i in range(len(b) // 4) if i and u32(b, 4 * i) == 0)
    return [u32(b, 4 * i) for i in range(count)]


def logo_picture(b, offset):
    p = 0x230 + offset
    x1, y1 = u16(b, p + 8), u16(b, p + 10)
    w, h = x1 + 1, y1 + 1
    out, end = rle(b, p + 16, w * h)
    if len(out) != w * h:
        raise ValueError('run crosses the end of the picture')
    return w, h, out, end


# ---------------------------------------------------------------- video
# Prefix codes 1..51, taken from the decoder at 0x42560. (xy) = one bit: 0 -> x, 1 -> y.
# A = pixel of the line above, L = literal byte, 1/2/3 = that byte of the table entry.
CODES = ['', 'A', 'L', '1', '(AL)', '(A1)', '(L1)', '(12)', '(A(L1))', '(A(12))', '(L(A1))',
 '(L(12))', '(1(AL))', '(1(A2))', '(1(L2))', '(1(23))', '(A(L(12)))', '(A(1(L2)))',
 '(A(1(23)))', '(L(A(12)))', '(L(1(A2)))', '(L(1(23)))', '(1(A(L2)))', '(1(A(23)))',
 '(1(L(A2)))', '(1(L(23)))', '(1(2(AL)))', '(1(2(A3)))', '(1(2(L3)))', '((AL)(12))',
 '((A1)(23))', '((L1)(23))', '(A(L(1(23))))', '(A(1(L(23))))', '(A(1(2(L3))))',
 '(L(A(1(23))))', '(L(1(A(23))))', '(L(1(2(A3))))', '(1(A(L(23))))', '(1(A(2(L3))))',
 '(1(L(A(23))))', '(1(L(2(A3))))', '(1(2(A(L3))))', '(1(2(L(A3))))', '(1(2(3(AL))))',
 '(A((L1)(23)))', '(L((A1)(23)))', '(1((AL)(23)))', '((AL)(1(23)))', '((A1)(2(L3)))',
 '((L1)(2(A3)))', '((12)(3(AL)))']


def build(text):
    def go(i):
        if text[i] != '(':
            return text[i], i + 1
        a, i = go(i + 1)
        b, i = go(i)
        return (a, b), i + 1
    return go(0)[0] if text else None


TREES = [build(c) for c in CODES]


class Video:
    """One .ZLO file. The CODEMASTERS file has 16-bit frame lengths, the others 32-bit."""
    W, H = 320, 240

    def __init__(self, b, wide):
        self.b, self.wide = b, wide
        self.palette, self.pos = b[:768], 768
        self.tables = [[[0, 0, 0, 0] for _ in range(256)] for _ in range(100)]
        self.pix = bytearray(self.W * self.H)

    def at_end(self):
        return u16(self.b, self.pos) == 0xFFFF

    def bit(self):
        if not self.nbits:
            self.word = u32(self.b, self.p); self.p += 4; self.nbits = 32
        self.nbits -= 1
        return self.word >> self.nbits & 1

    def byte(self):
        self.p += 1
        return self.b[self.p - 1]

    def half(self, x0, y0, planes, table):
        """24 lines of 4 pixels in the given planes, each predicted from the line above."""
        b, pix = self.b, self.pix
        row = list(b[self.p:self.p + 4]); self.p += 4
        for y in range(24):
            if y:
                for i in range(4):
                    entry = table[row[i]]
                    node = TREES[entry[0]]
                    if node is None:
                        raise ValueError('unknown code')
                    while type(node) is tuple:
                        node = node[self.bit()]
                    if node == 'L': row[i] = self.byte()
                    elif node != 'A': row[i] = entry[int(node)]
            base = (y0 + y) * self.W + x0
            for i in range(4):
                for q in planes:
                    pix[base + 4 * i + q] = row[i]

    def frame(self):
        """Decode the next frame. Returns the number of bytes left over (normally 0)."""
        start = self.pos
        size = u32(self.b, start) if self.wide else u16(self.b, start)
        self.p = start + (4 if self.wide else 2)
        self.nbits = 0
        fine = self.bit()
        for by in range(10):
            for bx in range(10):
                which = self.bit() << 1 | self.bit()
                if not which:
                    continue
                table = self.tables[by * 10 + bx]
                for _ in range(self.byte()):
                    entry = table[self.byte()]
                    n = (self.b[self.p] >> 6) + 1
                    entry[0] = self.b[self.p] & 0x3F
                    entry[1:n] = self.b[self.p + 1:self.p + n]
                    self.p += n
                for planes in ((0, 1), (2, 3)) + (((1,), (3,)) if fine else ()):
                    for side in (0, 1):
                        if which & (2 >> side):
                            self.half(bx * 32 + side * 16, by * 24, planes, table)
        self.pos = start + size
        return self.pos - self.p


# ---------------------------------------------------------------- maps and courses
def track_map(b):
    w, h = b[1], b[3]
    n = w * h
    if len(b) != 4 + 4 * n:
        raise ValueError('size')
    v = struct.unpack_from('<%dH' % (2 * n), b, 4)
    return w, h, v[:n], v[n:]


def direction_map(b):
    w, h = b[1], b[3]
    n = w * h
    if len(b) != 4 + 2 * n:
        raise ValueError('size')
    return w, h, b[4:4 + n], b[4 + n:]


COURSE_HEAD = 0x304C


def course(b):
    d = dict(name=b[:16].decode('latin1').rstrip(), weather=b[0x10], engine=u16(b, 0x11),
             acceleration=b[0x13], grip=b[0x14], length=u16(b, 0x16), colours_1=b[0x18], colours_2=b[0x19],
             squares=b[0x1B:0x28C], cars=b[0x28C:0x244C], preview=b[0x244C:0x2FEC])
    out = bytearray()
    for p in range(COURSE_HEAD, len(b) - 1, 2):
        out += bytes([b[p]]) * b[p + 1]
    d['picture'] = out
    return d


def record(b, o):
    t, n = u16(b, o), u32(b, o + 2)
    hundredths = (t & 0x3FFF) * 2
    letters = ''.join(chr((n >> k & 31) + 64) for k in (27, 22, 17, 12, 7, 2))
    return hundredths, (t >> 14) << 2 | n & 3, letters


# ---------------------------------------------------------------- sound
def chunks(b):
    p = 0
    while p < len(b):
        size = u32(b, p + 4)
        if size < 8 or p + size > len(b):
            raise ValueError('chunk length')
        yield b[p:p + 4], b[p:p + size]
        p += size


def song_rows(c):
    """Walk the event stream of a SONG chunk; returns (rows, bytes used)."""
    channels, wait, p, rows = u32(c, 0x448), [0] * 32, 0x454, 0
    while p < len(c):
        for ch in range(channels):
            if wait[ch]:
                wait[ch] -= 1
                continue
            if c[p] & 0x80:
                wait[ch] = c[p] & 0x7F; p += 1
            elif c[p + 1] & 0x80:
                p += 2
            else:
                p += 4
        rows += 1
    return rows, p


# ---------------------------------------------------------------- commands
def check(folder, cd=None):
    bad = 0

    def test(ok, text):
        nonlocal bad
        bad += not ok
        print('ok  ' if ok else 'BAD ', text)

    def group(title, files, fn):
        fails, notes = [], []
        for f in files:
            try:
                r = fn(read(f))
                if r is not True and r is not None:
                    notes.append('%s: %s' % (os.path.basename(f), r))
            except Exception as e:
                fails.append('%s (%s: %s)' % (os.path.basename(f), type(e).__name__, e))
        test(files and not fails, '%s: %d files' % (title, len(files)) + (' FAILED ' + ', '.join(fails) if fails else ''))
        for n in notes:
            print('       ' + n)

    def need(ok, text='check'):
        if not ok:
            raise ValueError(text)

    P = lambda *a: sorted(glob.glob(os.path.join(folder, *a)))

    def c_map(b):
        w, h, tiles, surface = track_map(b)
        need(max(tiles) < 390 and max(surface) < 256, 'tile number')
    group('MAPS/*.WRD size and tile numbers', P('MAPS', '*.WRD'), c_map)

    paths = [f for f in P('MAPS', '1PLMAPS', '*') if os.path.isfile(f)]
    group('MAPS/1PLMAPS size', paths, lambda b: direction_map(b) and None)
    same = 0
    for f in paths:
        name = os.path.basename(f).split('.')[0].replace('BATHROO', 'BATH').replace('MUSICRO', 'MUSIC')
        m = [g for g in P('MAPS', '*.WRD') if os.path.basename(g)[:-4] in (name, name + 'C', name + 'T')]
        if m:
            low = track_map(read(m[0]))[2]
            tiles = direction_map(read(f))[2]
            same += len(low) == len(tiles) and sum(a & 255 == b for a, b in zip(low, tiles)) > .95 * len(low)
    print('       first plane is the low byte of the track map (over 95%% of tiles) in %d of %d' % (same, len(paths)))

    group('DATA/COLLIS*.DAT size 4096', P('DATA', 'COLLIS*.DAT'), lambda b: need(len(b) == 4096))
    def c_pcx(b):
        w, h, px, pal = pcx(b)
        need(b[0] == 10 and b[-769] == 12, 'header or palette mark')
    for d in ('GRFS', 'SPRITES', 'PRESENT'):
        group(d + '/*.PCX decode', P(d, '*.PCX'), c_pcx)

    def c_course(b):
        d = course(b)
        need(len(d['picture']) == 0x52800, 'picture size')
        need(max(d['squares']) < 30, 'square number %d' % max(d['squares']))
    group('CONSTRUC courses', P('CONSTRUC', '*.*'), c_course)
    if cd:
        group('CD courses', sorted(glob.glob(os.path.join(cd, 'MM2CDAT', '*.DAT'))), c_course)

    def c_logo(b):
        fr = logo_frames(b)
        ends = []
        for i, o in enumerate(fr):
            w, h, px, end = logo_picture(b, o)
            need(w == 320 and h in (68, 116), 'picture size')
            nxt = 0x230 + fr[i + 1] if i + 1 < len(fr) else len(b)
            ends.append(nxt - end)
        return '%d pictures; unused bytes after each: %s' % (len(fr), sorted(set(ends)))
    group('PRESENT/SSLOGO.FMV', P('PRESENT', 'SSLOGO.FMV'), c_logo)

    def c_snd(b):
        n = {}
        text = ''
        for tag, c in chunks(b):
            n[tag.decode('latin1')] = n.get(tag.decode('latin1'), 0) + 1
            if tag in (b'SMPL', b'SPL2'):
                start, end = u32(c, 0x28), u32(c, 0x2C)
                need(len(c) - 0x30 == (end if tag == b'SMPL' else (end + 1) // 2), 'sample length')
                need(start <= end, 'loop')
            elif tag == b'BEEP':
                need(len(c) == 0x34 + 4 * u32(c, 0x2C), 'beep length')
            elif tag == b'SONG':
                rows, used = song_rows(c)
                text = '; song %d channels, %d rows (%d event bytes, loops to byte %d)' % (u32(c, 0x448), rows, u32(c, 0x450), u32(c, 0x44C))
                need(used == len(c) == 0x454 + u32(c, 0x450), 'event stream')
            else:
                need(False, 'tag %r' % tag)
        return ', '.join('%d %s' % (v, k) for k, v in n.items()) + text
    group('MUSIC files', P('MUSIC', '*.MUS') + P('MUSIC', '*.SFX'), c_snd)

    group('NVRFILE.DAT size', P('PRESENT', 'NVRFILE.DAT'), lambda b: need(len(b) == 0x410 and b[:8] == b'rsahtese'))
    group('CONRECS.DAT size', P('PRESENT', 'CONRECS.DAT'), lambda b: need(len(b) == 999 * 12))

    if cd:
        for f in sorted(glob.glob(os.path.join(cd, 'FMV', '*.ZLO'))):
            name = os.path.basename(f).upper()
            b = read(f)
            if len(b) < 1000:
                continue
            try:
                v = Video(b, name != 'CM.ZLO')
                n, left = 0, set()
                while not v.at_end():
                    left.add(v.frame()); n += 1
                test(left <= {0, 1, 2, 3}, 'FMV/%s: %d frames decoded; unused bytes per frame %s; %d bytes after the end mark'
                     % (name, n, sorted(left), len(b) - v.pos - (4 if v.wide else 2)))
            except Exception as e:
                test(False, 'FMV/%s: frame %d: %s %s' % (name, n, type(e).__name__, e))
    print('%d problem(s)' % bad)
    return bad


def show_map(folder, name, graphics, out):
    w, h, tiles, _ = track_map(read(os.path.join(folder, 'MAPS', name + '.WRD')))
    gw, gh, g, pal = pcx(read(os.path.join(folder, 'GRFS', graphics + '.PCX')))
    s = 8                       # every 4th pixel
    px = bytearray(w * s * h * s)
    for x in range(w):
        for y in range(h):
            t = tiles[x * h + y]
            gx, gy = t % 10 * 32, t // 10 * 32
            for j in range(s):
                for i in range(s):
                    px[(y * s + j) * w * s + x * s + i] = g[(gy + j * 4) * gw + gx + i * 4]
    write_png(out, w * s, h * s, px, pal)


def show_surface(folder, name, collis, out):
    w, h, _, tiles = track_map(read(os.path.join(folder, 'MAPS', name + '.WRD')))
    codes = read(os.path.join(folder, 'DATA', collis + '.DAT'))
    pal = b''.join(bytes((i * 67 & 255, i * 101 + 60 & 255, i * 29 + 90 & 255)) for i in range(256))
    px = bytearray(w * 8 * h * 8)
    for x in range(w):
        for y in range(h):
            for j in range(8):
                for i in range(8):
                    px[(y * 8 + j) * w * 8 + x * 8 + i] = codes[tiles[x * h + y] * 16 + j // 2 * 4 + i // 2]
    write_png(out, w * 8, h * 8, px, pal)


def main(a):
    if len(a) >= 3 and a[1] == 'check':
        return 1 if check(a[2], a[3] if len(a) > 3 else None) else 0
    if len(a) == 6 and a[1] == 'map':
        show_map(*a[2:])
    elif len(a) == 6 and a[1] == 'surface':
        show_surface(*a[2:])
    elif len(a) == 5 and a[1] == 'video':
        v = Video(read(a[2]), not a[2].upper().endswith('CM.ZLO'))
        for _ in range(int(a[3]) + 1):
            v.frame()
        write_png(a[4], v.W, v.H, v.pix, v.palette)
    elif len(a) == 5 and a[1] == 'logo':
        b = read(a[2])
        fr = logo_frames(b)
        end = logo_picture(b, fr[0])[3]
        w, h, px, _ = logo_picture(b, fr[int(a[3])])
        write_png(a[4], w, h, px, b[end + 1:end + 769])
    elif len(a) == 4 and a[1] == 'course':
        d = course(read(a[2]))
        print({k: v for k, v in d.items() if not isinstance(v, (bytes, bytearray))})
        grey = bytes(v for i in range(256) for v in (i, i, i))
        write_png(a[3], 320, 1056, d['picture'], grey)
    elif len(a) == 3 and a[1] == 'save':
        b = read(a[2])
        for i in range(16):
            print(b[0xCA + 6 * i:0xD0 + 6 * i].decode('latin1'), struct.unpack_from('<6H', b, 0xA + 12 * i))
        for title, base, n in (('laps', 0x12A, 58), ('races', 0x25A, 54)):
            r = {record(b, base + 6 * i) for i in range(n)}
            print(title, n, 'records,', len(r), 'different:', sorted(r)[:5])
    else:
        print(__doc__)
        return 2
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv))
