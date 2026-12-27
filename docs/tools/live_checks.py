#!/usr/bin/env python3
"""Check camera, left-behind rule, restarts, random numbers and bonus race in the real game.

  live_checks.py race <players> <track>    menu to race (as in dosbox_race.py)
  live_checks.py camera <seconds>          compare the camera target and steps with our rule
  live_checks.py behind <p1> <p2> <p3> <p4>  four players: spread the cars, set position numbers, who goes?

The game must run in dosbox-automation, see dosbox_race.py. Everything here writes only to the game's memory.
"""
import struct, sys, time
sys.dont_write_bytecode = True
import dosbox_race as r

def words(*names):
    """Words read in one go, so they belong to the same moment."""
    out = r.read_many(*[(r.adr(n), 2 * k) for n, k in names])
    return [struct.unpack('<%dH' % (len(b) // 2), b) for b in out]
W, H, MW, MH = 0x82cc9, 0x82ccb, 0x80d6b, 0x80d6f
def snap():
    f, x, y, a, s, p, c, t, sp, o, fo, so, sm, scr = words(('race_frame', 1), ('car_x', 4), ('car_y', 4), ('car_active', 4), ('car_state', 4),
        ('car_progress', 4), ('camera_x', 1), ('camera_target_x', 2), ('camera_max_speed', 1), ('round_over', 1), ('round_first_out', 1),
        ('round_second_out', 1), ('small_scale_track', 1), (0x80f87, 4))
    cy = words(('camera_y', 1))[0]
    return dict(f=f[0], x=x, y=y, a=a, s=s, p=p, c=(c[0], cy[0]), t=t, sp=sp[0], over=o[0], first=fo[0], second=so[0], small=sm[0], on=scr)

def camera(sec):
    w, h, mw, mh = (v[0] for v in words((W, 1), (H, 1), (MW, 1), (MH, 1))); print('screen', w, h, 'map', mw, mh, 'small', r.get('small_scale_track'))
    L = []; end = time.time() + sec
    while time.time() < end:
        q = snap()
        if not L or q['f'] != L[-1]['f']: L.append(q)
    good = bad = 0; step = 0
    for i, q in enumerate(L):
        if q['over'] or q['small']: continue
        ok = [k for k in range(4) if 0 < q['a'][k] < 5 and q['s'][k] < 0x49]
        if not ok: continue
        e = [(min(v) + max(v)) // 2 + 8 - (d - 16) // 2 for v, d in (([q['x'][k] for k in ok], w), ([q['y'][k] for k in ok], h))]
        e = [v + m if v < 0 else v for v, m in zip(e, (mw, mh))]
        if tuple(e) == q['t']: good += 1
        else:
            bad += 1
            if bad < 6: print('differs: frame', q['f'], 'we', e, 'game', q['t'])
        if i and q['f'] == L[i-1]['f'] + 1: step = max(step, *(min(abs(a - b), m - abs(a - b)) for a, b, m in zip(q['c'], L[i-1]['c'], (mw, mh))))
    print('frames', len(L), 'target same', good, 'different', bad, 'largest step', step)

def ready():
    """Wait for a round that is running with all four cars on the ground."""
    end = time.time() + 25
    while time.time() < end:
        q = snap()
        if not q['over'] and max(q['s']) < 0x20 and not q['first']: return q
        time.sleep(.03)
    sys.exit('no new round')
def behind(prog):
    ready()
    r.put('round_start_wait', 60); q = snap(); print('before', q)
    x0, y0 = q['x'][0], q['y'][0]
    for i, (dx, dy) in enumerate([(-300, 0), (-300, 30), (300, 0), (300, 30)]): r.place(i + 1, x0 + dx, y0 + dy)
    for i, p in enumerate(prog): r.put('car_progress', p, i)
    time.sleep(.6)
    for i, p in enumerate(prog): r.put('car_progress', p, i)
    q = snap(); print('set   ', q); r.put('round_start_wait', 1); end = time.time() + 1.5; last = None
    while time.time() < end:
        q = snap(); k = (q['first'], q['second'], q['over'] > 0)
        if k != last: print('frame', q['f'], 'first out', k[0], 'second out', k[1], 'over', k[2], 'progress', [v & 255 for v in q['p']], 'on screen', q['on'], 'state', [hex(v) for v in q['s']]); last = k

if __name__ == '__main__':
    a = sys.argv[1:]
    if a[:1] == ['race']: r.race(int(a[1]), int(a[2]))
    elif a[:1] == ['camera']: camera(float(a[1]))
    elif a[:1] == ['behind']: behind([int(v) for v in a[1:5]])
    else: sys.exit(__doc__)
