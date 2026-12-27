#!/usr/bin/env python3
"""Compile the rebuilt C functions with Watcom 10.0a in DOSBox and compare them with the game, byte by byte.

usage: compiler_check.py FLAT_IMAGE WATCOM_PARENT DOSBOX [more options to try, one set per argument]

FLAT_IMAGE     output of le_flatten.py (loaded at 0x10000)
WATCOM_PARENT  folder with watcom/BINB, watcom/BIN (W32RUN.EXE, DOS4GW.EXE) and watcom/H from the 10.0a disc;
               a folder "check" is made in it
A function named fXXXXX in compiler/*.c is compared with address XXXXX. Bytes the linker fills in are ignored,
filler bytes behind a function are compared too.
"""
import os, re, shutil, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE); sys.dont_write_bytecode = True
from match_libs import parse
GAME, LIB = '-4r -s -d2 -oe', '-4r -s -oilt -zu'

def functions(path):
    m = parse(open(path, 'rb').read(), '')[0]
    pubs = sorted((s, o, n) for n, s, o, _ in m['pub'] if m['seg'][s] and m['seg'][s][1] == 'CODE')
    for k, (s, o, n) in enumerate(pubs):
        a = re.match(r'f([0-9a-f]{5})_$', n)
        if not a: continue
        e = pubs[k + 1][1] if k + 1 < len(pubs) and pubs[k + 1][0] == s else m['seg'][s][2]
        skip = {i for f in m['fix'] if f[0] == s for i in range(f[1] - o, f[1] - o + f[2])}
        yield int(a[1], 16), bytes(m['data'][s][o:e]), skip

def main(a):
    if len(a) < 4: sys.exit(__doc__)
    image = open(a[1], 'rb').read(); top = os.path.abspath(a[2]); work = os.path.join(top, 'check'); os.makedirs(work, exist_ok=True)
    jobs = [('game', GAME), ('lib1', LIB), ('lib2', LIB)] + [(s, o) for o in a[4:] for s in ('game', 'lib1', 'lib2')]
    bat = ['@echo off']
    for s in ('game', 'lib1', 'lib2'): shutil.copy(os.path.join(HERE, 'compiler', s + '.c'), work)
    for i, (s, o) in enumerate(jobs):
        p = os.path.join(work, 'C%03d.OBJ' % i)
        if os.path.exists(p): os.remove(p)
        bat.append('wcc386 %s.c %s -zq -fo=c%03d.obj >> c.log' % (s, o, i))
    open(os.path.join(work, 'c.bat'), 'w').write('\r\n'.join(bat + ['exit', '']))
    conf = os.path.join(top, 'check.conf')
    open(conf, 'w').write('[cpu]\ncputype = pentium\n[autoexec]\nmount c %s\nc:\nset PATH=C:\\WATCOM\\BINB;C:\\WATCOM\\BIN;Z:\\\n'
                          'set INCLUDE=C:\\WATCOM\\H\ncd \\check\ncall c.bat\nexit\n' % top)
    subprocess.run([a[3], '--noprimaryconf', '--nolocalconf', '-conf', conf], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=90)
    for i, (s, o) in enumerate(jobs):
        good, bad = [], []
        for at, code, skip in functions(os.path.join(work, 'C%03d.OBJ' % i)):
            g = image[at - 0x10000:at - 0x10000 + len(code)]
            (bad if any(x != y and k not in skip for k, (x, y) in enumerate(zip(code, g))) else good).append('%x' % at)
        print('%-5s %-28s same %2d: %s | different: %s' % (s, o, len(good), ' '.join(good), ' '.join(bad) or '-'))

main(sys.argv)
