#!/usr/bin/env python3
"""Identify Watcom library modules/symbols in a flattened LE image.

usage: python3 -I match_libs.py _MM2_.EXE out.json LIB [LIB...]

1. every CODE segment of every OMF module is searched for in the image, with
   relocated bytes masked; unique hits with >= 24 fixed bytes are seeds
2. fixups inside placed segments are solved for the address of their targets,
   which places further modules and names data symbols. Every address obtained
   more than once must agree; disagreements are reported as conflicts.
"""
import json, os, re, sys
from collections import defaultdict
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from le_flatten import flatten

def parse(d, lib):
    mods, m, p, page, last = [], None, 0, 1, None
    if d[0] == 0xF0:
        page = int.from_bytes(d[1:3], 'little') + 3; p = page
    while p + 3 <= len(d):
        t = d[p]; n = int.from_bytes(d[p+1:p+3], 'little')
        b = d[p+3:p+2+n]; end = p+3+n; q = 0
        if t == 0xF1: break
        def idx():
            nonlocal q
            v = b[q]; q += 1
            if v & 0x80: v = ((v & 0x7f) << 8) | b[q]; q += 1
            return v
        def off():
            nonlocal q
            w = 4 if (t & 1 or m['easy']) else 2
            v = int.from_bytes(b[q:q+w], 'little'); q += w; return v
        def name():
            nonlocal q
            l = b[q]; s = b[q+1:q+1+l].decode('latin1'); q += 1+l; return s
        T = t & 0xFE
        if t == 0x80:
            q = 0; nm = name().replace('\\', '/').split('/')[-1]
            m = dict(name=nm, lib=lib, ln=[''], seg=[None], data=[None], cov=[None],
                     pub=[], ext=[None], fix=[], easy=False, thr={}, base={})
            mods.append(m); last = None
        elif T == 0x88 and len(b) > 1 and b[1] == 0xAA: m['easy'] = True
        elif T == 0x96:
            while q < len(b): m['ln'].append(name())
        elif T == 0x98:
            a = b[q]; q += 1
            if a >> 5 == 0: q += 3
            L = off(); sn = idx(); cl = idx()
            m['seg'].append((m['ln'][sn], m['ln'][cl], L))
            m['data'].append(bytearray(L)); m['cov'].append(set())
        elif T in (0x90, 0xB6):
            idx(); s = idx()
            if s == 0: q += 2
            while q < len(b):
                nm = name(); o = off(); idx(); m['pub'].append((nm, s, o, T == 0xB6))
        elif T in (0x8C, 0xB4):
            while q < len(b):
                nm = name(); idx(); m['ext'].append((nm, T == 0xB4))
        elif T == 0xB0:                                   # COMDEF
            while q < len(b):
                nm = name(); idx(); k = b[q]; q += 1
                for _ in range(2 if k == 0x61 else 1):
                    c = b[q]; q += 1 + {0x81: 2, 0x84: 3, 0x88: 4}.get(c, 0)
                m['ext'].append((nm, False))
        elif T == 0xA0:
            s = idx(); o = off(); x = b[q:]
            m['data'][s][o:o+len(x)] = x; m['cov'][s].update(range(o, o+len(x)))
            last = (s, o)
        elif T == 0xA2: last = None
        elif T == 0x9C:
            while q < len(b):
                c = b[q]
                if c & 0x80:
                    r = ((c & 3) << 8) | b[q+1]; loc = (c >> 2) & 15; q += 2
                    w = {0:1, 1:2, 2:2, 3:4, 4:1, 5:4 if m['easy'] else 2, 6:6, 9:4, 11:6, 13:4}[loc]
                    f = b[q]; q += 1
                    if not f & 0x80 and (f >> 4) & 7 < 3: idx()
                    if f & 8: meth, ti = m['thr'].get(f & 3, (None, None))
                    else: meth, ti = f & 3, idx()
                    disp = 0 if f & 4 else off()
                    if last: m['fix'].append((last[0], last[1]+r, w, not c & 0x40, meth, ti, disp))
                else:
                    q += 1
                    if c & 0x40:
                        if (c >> 2) & 7 < 3: idx()
                    else: m['thr'][c & 3] = ((c >> 2) & 3, idx())
        elif T == 0x8A: end = (end + page - 1)//page*page
        p = end
    return mods

def main():
    img, lo, objs, entry, _, _ = flatten(open(sys.argv[1], 'rb').read())
    img = bytes(img); codeend = objs[0]['vsize']
    mods = []
    for f in sys.argv[3:]: mods += parse(open(f, 'rb').read(), os.path.basename(f))
    defs = defaultdict(list)
    for m in mods:
        for nm, s, o, local in m['pub']:
            if not local: defs[nm].append((m, s, o))
        m['mask'] = [set() for _ in m['seg']]
        for s, o, w, *_ in m['fix']: m['mask'][s].update(range(o, o+w))
    def solid(m, s): return [i for i in sorted(m['cov'][s]) if i not in m['mask'][s]]
    def verify(m, s, a):
        return 0 <= a-lo and a-lo+m['seg'][s][2] <= len(img) and all(img[a-lo+i] == m['data'][s][i] for i in solid(m, s))
    syms, conflicts, queue, ambiguous = {}, [], [], []
    def place(m, s, a, how):
        if s in m['base']:
            if m['base'][s] != a: conflicts.append(('segment', m['lib'], m['name'], s, hex(m['base'][s]), hex(a)))
            return
        iscode = m['seg'][s][1].upper() == 'CODE'
        if iscode and not verify(m, s, a):
            conflicts.append(('bytes', m['lib'], m['name'], s, hex(a), how)); return
        m['base'][s] = a; m.setdefault('how', {})[s] = how; queue.append((m, s))
    def setsym(nm, a, src):
        e = syms.setdefault(nm, dict(addr=a, refs=0, src=[]))
        if e['addr'] != a: conflicts.append(('symbol', nm, hex(e['addr']), hex(a), src)); return
        e['refs'] += 1
        if len(e['src']) < 4: e['src'].append(src)
    seeds = []
    for m in mods:
        for s in range(1, len(m['seg'])):
            if m['seg'][s][1].upper() != 'CODE': continue
            ok = solid(m, s)
            if len(ok) < 24: continue
            st = set(ok); d = m['data'][s]
            rx = b''.join(re.escape(d[i:i+1]) if i in st else b'.' for i in range(m['seg'][s][2]))
            h = [x.start()+lo for x in re.finditer(b'(?='+rx+b')', img[:codeend], re.S)]
            if len(h) == 1:
                key = (h[0], bytes(d))
                rivals = [r for r in mods if r is not m and any(
                    r['seg'][k][1].upper() == 'CODE' and r['seg'][k][2] == len(d) and
                    r['data'][k] == d and r['mask'][k] == m['mask'][s] and {x[0] for x in r['pub']} != {x[0] for x in m['pub']}
                    for k in range(1, len(r['seg'])))]
                if rivals: ambiguous.append((m['lib'], m['name'], hex(h[0]))); continue
                seeds.append((h[0], m['seg'][s][2], m, s))
            elif h: ambiguous.append((m['lib'], m['name'], [hex(x) for x in h]))
    nested = []
    def inside(a, L): return [x for x in seeds if x[0] <= a and a+L <= x[0]+x[1] and x[1] > L]
    for x in seeds:
        o = inside(x[0], x[1])
        if o: nested.append((x[2]['name'], hex(x[0]), 'inside '+o[0][2]['name']))
        else: place(x[2], x[3], x[0], 'bytes')
    def propagate():
        while queue:
            m, s = queue.pop(0); base = m['base'][s]
            for nm, ps, o, local in m['pub']:
                if ps == s: setsym(nm + ('@'+m['name'] if local else ''), base+o, 'def:'+m['name'])
            for fs, o, w, selfrel, meth, ti, disp in m['fix']:
                if fs != s or w != 4 or meth not in (0, 2): continue
                if not all(k in m['cov'][s] for k in range(o, o+4)): continue
                add = int.from_bytes(m['data'][s][o:o+4], 'little')
                v = int.from_bytes(img[base-lo+o:base-lo+o+4], 'little')
                t = (v - add - disp + (base+o+4 if selfrel else 0)) & 0xffffffff
                if meth == 0: place(m, ti, t, 'fixup')
                else:
                    nm, local = m['ext'][ti]
                    if local: setsym(nm+'@'+m['name'], t, 'ref:'+m['name']); continue
                    setsym(nm, t, 'ref:'+m['name'])
                    for dm, ds, do in defs.get(nm, []):
                        if len(defs[nm]) == 1 or verify(dm, ds, t-do): place(dm, ds, t-do, 'fixup')
    propagate()
    # Small modules: only in still-uncovered code between placed modules, and only
    # if they are the sole candidate there after checking fixups against known symbols.
    def agree(m, s, a):
        good = bad = 0
        for nm, ps, o, local in m['pub']:
            if ps == s and not local and nm in syms:
                if syms[nm]['addr'] == a+o: good += 1
                else: bad += 1
        for fs, o, w, selfrel, meth, ti, disp in m['fix']:
            if fs != s or w != 4 or meth != 2: continue
            nm, local = m['ext'][ti]
            v = int.from_bytes(img[a-lo+o:a-lo+o+4], 'little') - int.from_bytes(m['data'][s][o:o+4], 'little') - disp
            v = (v + (a+o+4 if selfrel else 0)) & 0xffffffff
            if not local and nm in syms:
                if syms[nm]['addr'] == v: good += 1
                else: bad += 1
        return good, bad
    while True:
        iv = sorted((a, a+m['seg'][s][2]) for m in mods for s, a in m['base'].items() if m['seg'][s][1].upper() == 'CODE')
        gaps, e = [], iv[0][1]
        for a, b in iv:
            if a > e: gaps.append((e, a))
            e = max(e, b)
        libstart = min(x[0] for x in seeds)
        gaps = [g for g in gaps if g[1] > libstart and any(img[g[0]-lo:g[1]-lo])]
        gaps = [(max(g[0], libstart), g[1]) for g in gaps]
        found, ambiguous2 = [], []
        for g0, g1 in gaps:
            for a in range(g0, g1):
                c = []
                for m in mods:
                    for s in range(1, len(m['seg'])):
                        L = m['seg'][s][2]
                        if m['seg'][s][1].upper() != 'CODE' or s in m['base'] or not L or a+L > g1: continue
                        n = len(solid(m, s))
                        if n < 4 or not verify(m, s, a): continue
                        good, bad = agree(m, s, a)
                        if bad == 0 and (good or n >= 12): c.append((good, n, m, s))
                if len(c) == 1: found.append((a, c[0]))
                elif c: ambiguous2.append((hex(a), [(x[2]['name'], x[0], x[1]) for x in c]))
        if not found: break
        a, (good, n, m, s) = found[0]
        place(m, s, a, 'gap (%d symbol agreements)' % good); propagate()
    placed = []
    for m in mods:
        for s, a in m['base'].items():
            sn, cl, L = m['seg'][s]
            placed.append(dict(lib=m['lib'], module=m['name'], seg=sn, cls=cl, addr=a, size=L, how=m['how'][s], solid=len(solid(m, s))))
    placed.sort(key=lambda r: r['addr'])
    out = dict(symbols={k: v for k, v in sorted(syms.items(), key=lambda x: x[1]['addr'])}, modules=placed,
               conflicts=conflicts, ambiguous=ambiguous, ambiguous_gaps=ambiguous2, nested=nested,
               gaps=[(hex(a), b-a, img[a-lo:b-lo].hex()) for a, b in gaps], code=[lo, lo+codeend], entry=entry)
    json.dump(out, open(sys.argv[2], 'w'), indent=1)
    print('modules', len(placed), 'symbols', len(syms), 'conflicts', len(conflicts), 'ambiguous', ambiguous)
    print('nested (rejected)', nested); print('ambiguous gaps', ambiguous2); print('gaps left', [(hex(a), b-a, img[a-lo:b-lo].hex()) for a, b in gaps])
    for c in conflicts[:40]: print('  CONFLICT', c)
if __name__ == '__main__': main()
