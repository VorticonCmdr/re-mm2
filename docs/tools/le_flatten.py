#!/usr/bin/env python3
"""Flatten a DOS/4GW LE executable into a relocated raw image.

usage: python3 -I le_flatten.py _MM2_.EXE out.bin
The image starts at the base of object 1; gaps between objects are zero filled.
Uninitialised data after the last file-backed page is NOT included.
"""
import struct, sys

def flatten(d):
    o = struct.unpack_from('<I', d, 0x3c)[0]
    assert d[o:o+2] == b'LE'
    u = lambda x: struct.unpack_from('<I', d, o+x)[0]
    psz, npages, lastsz = u(0x28), u(0x14), u(0x2c)
    objs = []
    for i in range(u(0x44)):
        vs, base, fl, pi, pn, _ = struct.unpack_from('<6I', d, o+u(0x40)+24*i)
        objs.append(dict(vsize=vs, base=base, flags=fl, first=pi, pages=pn))
    lo = objs[0]['base']
    hi = max(b['base'] + min(b['vsize'], b['pages']*psz) for b in objs)
    img = bytearray(hi - lo + psz)
    fpt, frt, data = o+u(0x68), o+u(0x6c), u(0x80)
    stats = {}
    fixlocs = []
    for b in objs:
        for k in range(b['pages']):
            lp = b['first'] + k                       # logical page, 1-based
            e = d[o+u(0x48)+4*(lp-1):][:4]
            phys = (e[0] << 16) | (e[1] << 8) | e[2]
            if e[3] == 0 and phys:
                n = lastsz if phys == npages else psz
                src = data + (phys-1)*psz
                a = b['base'] - lo + k*psz
                img[a:a+n] = d[src:src+n]
    for b in objs:                                    # second pass: fixups
        for k in range(b['pages']):
            lp = b['first'] + k
            s, e = struct.unpack_from('<II', d, fpt+4*(lp-1))
            p, end = frt+s, frt+e
            page = b['base'] + k*psz
            while p < end:
                src, fl = d[p], d[p+1]; p += 2
                if src & 0x20: cnt = d[p]; p += 1; so = None
                else: so = [struct.unpack_from('<h', d, p)[0]]; p += 2
                assert fl & 3 == 0, 'non-internal fixup'
                if fl & 0x40: ob = struct.unpack_from('<H', d, p)[0]; p += 2
                else: ob = d[p]; p += 1
                t = src & 15; to = 0
                if t != 2:
                    if fl & 0x10: to = struct.unpack_from('<I', d, p)[0]; p += 4
                    else: to = struct.unpack_from('<H', d, p)[0]; p += 2
                assert not fl & 4, 'additive fixup'
                if so is None:
                    so = list(struct.unpack_from('<%dh' % cnt, d, p)); p += 2*cnt
                tgt = objs[ob-1]['base'] + to
                for q in so:
                    a = page + q
                    stats[t] = stats.get(t, 0) + 1
                    if t == 7: v = struct.pack('<I', tgt)
                    elif t == 8: v = struct.pack('<I', (tgt-(a+4)) & 0xffffffff)
                    elif t == 5: v = struct.pack('<H', tgt & 0xffff)
                    else: continue                    # selector fixups: left alone
                    for i, c in enumerate(v):         # may straddle a page
                        if 0 <= a-lo+i < len(img): img[a-lo+i] = c
                    if t == 7: fixlocs.append(a)
            assert p == end
    entry = objs[u(0x18)-1]['base'] + u(0x1c)
    return img[:hi-lo], lo, objs, entry, stats, fixlocs

if __name__ == '__main__':
    img, lo, objs, entry, st, _ = flatten(open(sys.argv[1], 'rb').read())
    open(sys.argv[2], 'wb').write(img)
    print('base', hex(lo), 'size', hex(len(img)), 'entry', hex(entry), 'fixups by type', st)
    for b in objs: print({k: hex(v) for k, v in b.items()})
