#!/usr/bin/env python3
"""Compile rebuilt sources with Watcom 10.0a in DOSBox and compare them with the game, byte by byte.

usage: match.py [-v] [-o "OPTIONS"] [-f ADDR] FILE...

FILE.cpp is compiled as C++ (wpp386, the CD and sound libraries), FILE.c as C (wcc386, the game's own part).
A function named fXXXXX is compared with address XXXXX, including the filler bytes behind it.
Bytes the linker fills in are not compared, but the address the game has there is worked out: every name must
always stand for the same address (CONFLICT if not), and a name fXXXXX must stand for XXXXX.
Strings, tables and jump tables of our own are compared as well (DATA if they differ).
  -f ADDR  show our code next to the game's   -v  list the address found for every name   -o  other options

Environment: MM2_DOSBOX = DOSBox program, MM2_WCC = folder with watcom/BINB, watcom/BIN and watcom/H
"""
import os, re, shutil, struct, subprocess, sys, tempfile
HERE = os.path.dirname(os.path.realpath(__file__)); ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE); sys.dont_write_bytecode = True
from match_libs import parse
from le_flatten import flatten
WCC = os.environ.get('MM2_WCC', ROOT + '/dosbox-test/wcc')
OPTS = {'.c': ('wcc386', '-4r -s -d2 -oe'), '.cpp': ('wpp386', '-4r -s -oilt -oo')}

def image():
    r = flatten(open(ROOT + '/game/MM2/_MM2_.EXE', 'rb').read())
    return bytes(next(x for x in (r if isinstance(r, tuple) else (r,)) if isinstance(x, (bytes, bytearray))))
IMG = image()

def build(jobs, timeout=300):
    """jobs: (source text, extension, options or None) -> (functions, compiler messages) for each, in one DOSBox run"""
    d = os.path.realpath(tempfile.mkdtemp(prefix='mm2match')); bat = ['@echo off']; out = []
    try:
        for i, (src, ext, o) in enumerate(jobs):
            cc, std = OPTS[ext]; open('%s/s%d%s' % (d, i, ext), 'w').write(src)
            bat.append('%s s%d%s %s -zq -fo=o%d.obj > l%d.log' % (cc, i, ext, o or std, i, i))
        open(d + '/c.bat', 'w').write('\r\n'.join(bat + ['exit', '']))
        open(d + '/d.conf', 'w').write('[sdl]\noutput=texture\n[render]\nglshader=none\n[cpu]\ncputype=pentium\ncpu_cycles=max\n[autoexec]\n'
            'mount c %s\nmount d %s\nset PATH=C:\\WATCOM\\BINB;C:\\WATCOM\\BIN;Z:\\\nset INCLUDE=C:\\WATCOM\\H\nd:\ncall c.bat\nexit\n' % (WCC, d))
        subprocess.run([os.environ['MM2_DOSBOX'], '--noprimaryconf', '--nolocalconf', '-conf', d + '/d.conf'], stdout=subprocess.DEVNULL,
                       stderr=subprocess.DEVNULL, timeout=timeout, env=dict(os.environ, SDL_VIDEODRIVER='dummy', SDL_AUDIODRIVER='dummy'))
        have = {x.lower(): d + '/' + x for x in os.listdir(d)}
        for i in range(len(jobs)):
            log = open(have['l%d.log' % i], errors='replace').read() if 'l%d.log' % i in have else 'compiler did not run'
            obj = have.get('o%d.obj' % i); out.append((functions(obj) if obj and 'Error!' not in log else {}, log))
    finally: shutil.rmtree(d)
    return out

def functions(path):
    """address -> (differing bytes, our code, game code, linker bytes, [(name, address in the game)])"""
    m = parse(open(path, 'rb').read(), '')[0]; res = {}; own = []
    pubs = sorted((s, o, n) for n, s, o, _ in m['pub'] if m['seg'][s] and m['seg'][s][1] == 'CODE')
    for k, (s, o, n) in enumerate(pubs):
        a = re.match(r'f([0-9a-f]{5})_$', n)
        if not a: continue
        at = int(a[1], 16); e = pubs[k + 1][1] if k + 1 < len(pubs) and pubs[k + 1][0] == s else m['seg'][s][2]
        c = bytes(m['data'][s][o:e]); g = IMG[at - 0x10000:at - 0x10000 + len(c)]; skip = set(); links = []
        for f in m['fix']:
            if f[0] != s or not o <= f[1] < e: continue
            q = f[1] - o; skip |= set(range(q, q + f[2]))
            if f[2] != 4 or q + 4 > len(g): continue
            v = struct.unpack('<I', g[q:q + 4])[0] + (at + q + 4 if f[3] else 0)
            if f[4] == 0: own.append(('%05x' % at, f[5], (f[6] + struct.unpack('<I', c[q:q + 4])[0]) & 0xffffffff, v & 0xffffffff)); continue
            if f[4] == 2: links.append((m['ext'][f[5]][0], (v - f[6] - struct.unpack('<I', c[q:q + 4])[0]) & 0xffffffff))
        res['%05x' % at] = (sum(x != y and i not in skip for i, (x, y) in enumerate(zip(c, g))), c, g, skip, links, [])
    # references into our own segments: code must lie at the matching address, constants must have the same bytes in the game
    for at, seg, off, v in own:
        if m['seg'][seg][1] == 'CODE':
            here = [(o, int(n[1:6], 16)) for s, o, n in pubs if s == seg and o <= off and re.match(r'f[0-9a-f]{5}_$', n)]
            if here and here[-1][1] + off - here[-1][0] != v: res[at][5].append('jump target %x, should be %x' % (here[-1][1] + off - here[-1][0], v))
            continue
        cov = m['cov'][seg]; ends = [x for _, s, x, _ in own if s == seg and x > off]
        ends += [o for _, s, o, _ in m['pub'] if s == seg and o > off]; end = min(ends + [len(m['data'][seg])])
        fixed = {f[1] + k for f in m['fix'] if f[0] == seg for k in range(f[2])}
        bad = [x for x in range(off, end) if x in cov and x not in fixed and IMG[v - 0x10000 + x - off:v - 0x10000 + x - off + 1] != m['data'][seg][x:x + 1]]
        if bad: res[at][5].append('constant at %x differs from byte %d of %d: ours %s game %s' % (v, bad[0] - off, end - off,
                                  bytes(m['data'][seg][off:end])[:24].hex(), IMG[v - 0x10000:v - 0x10000 + min(24, end - off)].hex()))
    return res

def conflicts(res):
    """names that stand for more than one address in the exact functions, or for the wrong function"""
    seen = {}
    for a, r in res.items():
        if r[0] == 0:
            for n, v in r[4]: seen.setdefault(n, set()).add(v)
    bad = {n: v for n, v in seen.items() if len(v) > 1 or (re.match(r'f[0-9a-f]{5}_$', n) and v != {int(n[1:6], 16)})}
    return seen, bad

def show(at, r):
    from capstone import Cs, CS_ARCH_X86, CS_MODE_32
    md = Cs(CS_ARCH_X86, CS_MODE_32)
    x, y = [[(i.address, i.mnemonic + ' ' + i.op_str, i.size) for i in md.disasm(c, int(at, 16))] for c in (r[1], r[2])]
    print('%s: %d of %d bytes differ' % (at, r[0], len(r[1]))); print('  %-52s | %s' % ('ours', 'game'))
    linked = lambda t: any(j in r[3] for j in range(t[0] - int(at, 16), t[0] - int(at, 16) + t[2]))
    for i in range(max(len(x), len(y))):
        p, q = [(z[i] if i < len(z) else None) for z in (x, y)]
        same = p and q and (p == q or (p[0] == q[0] and p[2] == q[2] and linked(p) and p[1].split()[0] == q[1].split()[0]))
        print('%s %-52s | %s' % (' ' if same else '*', '%x %s' % p[:2] if p else '', '%x %s' % q[:2] if q else ''))

def main(a):
    verbose = opts = only = None; files = []
    while a:
        x = a.pop(0)
        if x == '-v': verbose = True
        elif x == '-o': opts = a.pop(0)
        elif x == '-f': only = a.pop(0).lower().replace('0x', '')
        else: files.append(x)
    if not files: sys.exit(__doc__)
    exact = total = fail = 0
    for path, (res, log) in zip(files, build([(open(f).read(), os.path.splitext(f)[1], opts) for f in files])):
        seen, bad = conflicts(res); ok = [k for k in res if res[k][0] == 0]; exact += len(ok); total += len(res)
        print('%-12s %d of %d exact%s' % (os.path.basename(path), len(ok), len(res), '' if res else ' - DOES NOT COMPILE'))
        for l in log.splitlines():
            if 'Error!' in l or (verbose and 'Warning!' in l) or not res: print('   ' + l)
        for k, r in res.items():
            if r[0]: print('   DIFFERENT f%s %d of %d bytes' % (k, r[0], len(r[1])))
        data = [(k, x) for k in ok for x in sorted(set(res[k][5]))]
        for k, x in data: print('   DATA f%s: %s' % (k, x))
        for n, v in bad.items(): print('   CONFLICT %s is %s' % (n, ' '.join('%x' % x for x in sorted(v))))
        fail |= not res or len(ok) < len(res) or bool(bad) or bool(data)
        if verbose:
            for n, v in sorted(seen.items()): print('   %-32s %s' % (n, ' '.join('%x' % x for x in sorted(v))))
        if only in res: show(only, res[only])
    if len(files) > 1: print('total %d of %d exact' % (exact, total))
    return int(fail)

if __name__ == '__main__': sys.exit(main(sys.argv[1:]))
