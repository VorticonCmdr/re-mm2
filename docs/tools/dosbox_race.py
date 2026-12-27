#!/usr/bin/env python3
"""Start races and move cars in the real game, running in dosbox-automation.

  dosbox_race.py hole  2 4      four players on pinball1, cars 2 and 4 in the hole
  dosbox_race.py pool  2        three players on pooltab1, car 2 already out, car 3 in the pocket
  dosbox_race.py river | hot    one player: current on track 43, hot surface on track 6

The game must be at its main menu, on the first item. Every run changes the game's memory: it
sets the track number and moves cars. See tracks.md, "Checks in the running game".
Environment: DOSBOX_URL (default http://127.0.0.1:8386), DOSBOX_API_TOKEN (if the server wants one).
"""
import base64, csv, json, os, struct, sys, threading, time, urllib.request

URL = os.environ.get('DOSBOX_URL', 'http://127.0.0.1:8386')
DATA = 0x1ce000            # live address minus Ghidra address, data object (code: 0x1d9000)
CSV = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'game_symbols.csv')
SYM = {r[1]: int(r[0], 16) for r in csv.reader(open(CSV)) if r and r[0].startswith('0x')}

def call(method, path, body=None):
    q = urllib.request.Request(URL + path, method=method, data=None if body is None else json.dumps(body).encode(),
        headers={'Content-Type': 'application/json', 'Authorization': 'Bearer ' + os.environ.get('DOSBOX_API_TOKEN', 'x')})
    return json.loads(urllib.request.urlopen(q, timeout=30).read())
def adr(n): return (SYM[n] if isinstance(n, str) else n) + DATA
def read_many(*areas):
    ops = [dict(op='mem_read', offset=a, len=n) for a, n in areas]
    return [base64.b64decode(r['data']) for r in call('POST', '/api/v1/batch', {'ops': ops})['results']]
def get(n, i=0): return struct.unpack('<h', read_many((adr(n) + 2 * i, 2))[0])[0]
def get4(n): return struct.unpack('<4h', read_many((adr(n), 8))[0])
def put(n, v, i=0):
    d = base64.b64encode(struct.pack('<H', v & 0xffff)).decode()
    call('POST', '/api/v1/batch', {'ops': [dict(op='mem_write', offset=adr(n) + 2 * i, data=d)]})
def key(k, hold=80, gap=100):
    call('POST', '/api/v1/input/sequence', {'events': [
        dict(type='key', key='KBD_' + k, pressed=True, delay_ms=gap),
        dict(type='key', key='KBD_' + k, pressed=False, delay_ms=hold)]})
    time.sleep((hold + gap) / 1000 + .15)

def race(players, track):
    """Menu to race with the default drivers, then swap the track before it is loaded."""
    if get('menu_selection') != 0: sys.exit('go to the first item of the main menu first')
    for _ in range(players - 1): key('down')
    put('track_number', 0)
    for _ in range(40):
        key('enter'); time.sleep(.7)
        if get('track_number'): break
    if players > 1: key('enter'); time.sleep(2)
    else: put('track_number', track); key('enter'); time.sleep(1.5)
    put('track_number', track); old = get('race_frame'); key('enter')
    for _ in range(80):
        time.sleep(.2); f = get('race_frame')
        if f != old and f > 10 and not get('start_countdown') and max(get4('car_state')[:players]) < 0x20: break
    else: sys.exit('the race did not start')
    print('track', get('track_number'), 'players', get('num_players'), 'frame', f)

def record(seconds, action=None):
    """One line whenever a timer, a surface, a launch, a result or a car leaving the race changes."""
    base = SYM['car_x']; out = []; seen = None
    def loop():
        nonlocal seen
        end = time.time() + seconds
        while time.time() < end:
            f, c, o = read_many((adr('race_frame'), 2), (adr(base), 0x240), (adr('round_over'), 10))
            f = struct.unpack('<H', f)[0]
            if f == seen: continue
            seen = f; w = lambda n: struct.unpack_from('<4h', c, SYM[n] - base)
            out.append((f, w('car_x'), w('car_y'), w('car_state'), w('car_speed'), w('pocket_timer'),
                        [c[SYM['car_surface'] - base + 2 * i] for i in range(4)], struct.unpack('<5h', o)))
    t = threading.Thread(target=loop); t.start(); time.sleep(.1)
    if action: action()
    t.join(); last = None
    for f, x, y, s, v, tm, sf, o in out:
        k = (o[0] > 0, o[1:], sf, [(t > 0, abs(q) >= 300, 0 if a < 0x20 else 1 if a < 0x34 else 2) for t, q, a in zip(tm, v, s)])
        if k != last:
            print(f'{f:5}', ' | '.join(f'{i+1}: {x[i]},{y[i]} state {s[i]&0xffff:02x} surf {sf[i]:02x} speed {v[i]} timer {tm[i]}' for i in range(4)),
                  '| over %d winner %d first %d last %d second %d' % o)
        last = k
    return out
def place(car, x, y): put('car_x', x, car - 1); put('car_y', y, car - 1)

def main(a):
    if a[:1] == ['hole']:
        cars = [int(c) for c in a[1:]]; race(4, 2)
        def go():
            for c, (x, y) in enumerate([(420, 2380), (440, 2350), (460, 2380), (440, 2320)], 1):
                place(c, *((424 + 26 * (cars.index(c) % 2), 2468) if c in cars else (x, y)))
        record(6, go)
    elif a[:1] == ['pool']:
        out = int(a[1]); race(3, 18)
        put(0x81627, 200)                      # pause the "left behind" rule while the camera moves
        put('car_state', 0x49, out - 1); put('round_first_out', out)
        place(out, 366, 2194); place(3 - out, 366, 2214); place(3, 256, 2304); time.sleep(.15)
        put(0x81627, 1); record(6)
    elif a == ['river']: 
        race(1, 43); r = record(1.6); print('frames', r[-1][0] - r[0][0], 'moved down', r[-1][2][0] - r[0][2][0])
    elif a == ['hot']: race(1, 6); record(1.6, lambda: place(1, 2368, 1088))
    else: sys.exit(__doc__)
if __name__ == '__main__': main(sys.argv[1:])
