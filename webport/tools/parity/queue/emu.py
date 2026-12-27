"""Runs the drawing steps of the original race code (unicorn) on random states and compares the
sprites they queue with the port's (examples/queue_check.rs).
usage: emu.py FLAT_IMAGE _MM2_.EXE CHECKER [cases per step] [seed]"""
import random, struct, subprocess, sys
from collections import Counter
from unicorn import *
from unicorn.x86_const import *

flat, exe, checker = sys.argv[1:4]
N = int(sys.argv[4]) if len(sys.argv) > 4 else 2000
R = random.Random(int(sys.argv[5]) if len(sys.argv) > 5 else 1)
r = R.randint
STOP, STACK = 0x300000, 0x3f0000
u = Uc(UC_ARCH_X86, UC_MODE_32)
u.mem_map(0, 0x400000)
image = open(flat, 'rb').read()
u.mem_write(0x10000, image)
for a in (0x37662, 0x198b2): u.mem_write(a, b'\xc3')  # play_crash_sound, play_speech
W = lambda a, v: u.mem_write(a, struct.pack('<H', v & 0xffff))
D = lambda a, v: u.mem_write(a, struct.pack('<I', v & 0xffffffff))
rd = lambda a, n, f='H': struct.unpack('<%d%s' % (n, f), u.mem_read(a, n * struct.calcsize(f)))
SMALL = (19, 30, 50)
VEHICLE = struct.unpack_from('<60I', image, 0x78aae - 0x10000)
FACING = [struct.unpack_from('<I', image, 0x6024c + 16 * i + 12 - 0x10000)[0] for i in range(60)]
# name, where the original starts and stops (0: its return)
STEPS = [('early win', 0x1402c, 0x14075), ('scores', 0x3916a, 0), ('places', 0, 0), ('laps', 0x37e71, 0),
         ('finish marks', 0x3832b, 0), ('lap time and clock', 0x37f0c, 0), ('launch smoke', 0x14492, 0x1451e),
         ('skid smoke', 0x16476, 0x16608), ('car 1', 0x3701a, 0), ('car 2', 0x3719a, 0), ('car 3', 0x37323, 0),
         ('car 4', 0x374cb, 0), ('smoke', 0x3824b, 0)]

def digits(): return [r(0, 4), r(0, 5), r(0, 9), r(0, 9), r(0, 9), r(0, 59)]

def case(step):
    track = R.choice([r(0, 31), r(33, 50), 52, r(54, 59), 15] + list(SMALL))
    players = R.choice([1, 1, 2, 3, 4])
    team = int(r(0, 5) == 0)
    if team: players = 4
    if step == 2: players, team = R.choice([3, 4]), 0
    if step in (4, 5): players, team = 1, 0
    tt = int(players == 1 and r(0, 3) == 0)
    cpu = int(players == 1 and r(0, 5) == 0)
    frame = R.choice([r(0, 65535), r(0, 63)])
    freeze = R.choice([0, 0, r(1, 100)])
    cam = r(0, 1800), r(0, 1800)
    size = R.choice([0, 2048]), R.choice([2048, 1536])
    view = R.choice([(320, 224), (320, 224), (320, 200), (256, 224), (288, 240)])
    cars = []
    for c in range(4):
        near = r(0, 3)
        x, y = (cam[0] + r(-180, 420), cam[1] + r(-180, 330)) if near else (r(0, 2047), r(0, 2047))
        state = R.choice([r(0, 31), r(0, 31), r(32, 0x4f)])
        cars.append([x, y, R.choice([0, 0, r(1, 40)]), R.choice([0, r(0, 500), 0x1e, 0x1f]), r(0, 31), state,
                     r(0, 1023), r(0, 1023), r(0, 9), R.choice([0, r(0, 0x64), 0x32, 0x33])])
    order = [0] * 4
    for i, c in enumerate(R.sample([1, 2, 3, 4], r(0, 4))): order[i] = c
    n = r(0, 4)
    first, second, third, last = [v if i < n else 0 for i, v in enumerate(R.sample([1, 2, 3, 4], 4))]
    if players <= 3:
        first, last = R.sample([1, 2, 3][:max(players, 2)], 2)
        second = third = 0
        if n < 2: last = 0
        if n < 1: first = 0
    if last and players == 4 and r(0, 1): last += 4
    puffs = []
    for _ in range(4):
        on = r(0, 1)
        for _ in range(2): puffs += [on * r(1, 4), cam[0] + r(-160, 400), cam[1] + r(-160, 330)]
    return ([step, track, players, tt, cpu, frame, freeze, *size, *view, int(track in SMALL), *cam] + sum(cars, []) +
            [R.choice([0, r(1, 400)]), r(0, 3), first, last, second, third] + digits() + digits() +
            [R.choice([0, r(1, 150)])] + R.choice([[0, 2, 4, 6], [6, 4, 2, 0], [2, 0, 6, 4]]) + order +
            [R.choice([0, 1, r(0, 0x60)]), R.choice([0, r(1, 300)])] +
            [team, r(0, 8)] + [r(0, 12) for _ in range(4)] + [r(0, 1), R.choice([1, 3])] + digits() + digits() + puffs +
            [r(0x41, 0x5f), r(0, 3), r(0, 1)])

def run(values):
    v = iter(values)
    g = lambda: next(v)
    u.mem_write(0x80690, image[0x80690 - 0x10000:0x83000 - 0x10000].ljust(0x83000 - 0x80690, b'\0'))
    step, track, players = g(), g(), g()
    W(0x8162f, track); W(0x8166b, players); W(0x81711, g()); W(0x81715, g()); W(0x806a6, g()); W(0x81139, g())
    W(0x80d6b, g()); W(0x80d6f, g()); W(0x82cc9, g()); W(0x82ccb, g()); W(0x816dd, g()); W(0x80d99, g()); W(0x80d9b, g())
    for i in range(4):
        for a in (0x80dc5, 0x80dd7, 0x80ed3, 0x80e1f, 0x80de9, 0x80dfb, 0x80e0d, 0x80eaf, 0x80ef7, 0x81131): W(a + 2 * i, g())
        W(0x80db3 + 2 * i, 1)
    for a in (0x8161b, 0x8161d, 0x8161f, 0x81621, 0x81623, 0x81625): W(a, g())
    for a in range(12): u.mem_write(0x815f1 + a, bytes([g()]))
    W(0x81615, g())
    for a in (0x80fe3, 0x8106d):
        for i in range(4): W(a + 2 * i, g())
    W(0x81619, g()); early = g(); W(0x816f5, early); W(0x8164b, g()); W(0x80d09, g())
    for i in range(4): W(0x80d0b + 2 * i, g())
    W(0x8162b, g()); W(0x82b03, g())
    for a in range(12): u.mem_write(0x815fd + a, bytes([g()]))
    for i in range(24): W(0x810c7 + 2 * i, g())
    W(0x80d3d, g()); W(0x80d3f, g())
    u.mem_write(0x806be, bytes([0x40 * g()]))
    W(0x80d05, 0xffff); D(0x80680, 0); D(0x816d3, VEHICLE[track]); D(0x816a1, FACING[track]); W(0x8166d, 0xffb0); W(0x8166f, 0x50)
    # update_car_motion works on a copy of the car
    for a in (0x80dc5, 0x80dd7, 0x80de9, 0x80dfb, 0x80e0d, 0x80e1f, 0x80eaf, 0x80ed3): W(a + 16, rd(a, 1)[0])
    name, start, stop = STEPS[step]
    if name == 'places': start = 0x385f1 if players == 4 else 0x3876c
    if early or name != 'early win':
        u.reg_write(UC_X86_REG_ESP, STACK); D(STACK, STOP)
        u.emu_start(start, stop or STOP)
    out = [','.join(map(str, rd(0x7fe80 + 12 * i, 6))) for i in range(rd(0x80680, 1, 'I')[0] // 12)]
    p = rd(0x810c7, 24)
    s = rd(0x810c7, 24, 'h')
    return ' '.join(out + [str([(p[3 * i], s[3 * i + 1], s[3 * i + 2]) for i in range(8)]).replace(' ', '')])

cases = [case(s) for s in range(len(STEPS)) for _ in range(N)]
port = subprocess.run([checker, exe], input='\n'.join(' '.join(map(str, c)) for c in cases) + '\n',
                      capture_output=True, text=True, check=True).stdout.splitlines()
good, sprites, shown = Counter(), Counter(), Counter()
for c, p in zip(cases, port, strict=True):
    want = run(c)
    sprites[c[0]] += want.count(' ')
    if want == p: good[c[0]] += 1
    elif shown[c[0]] < 2:
        shown[c[0]] += 1
        print(STEPS[c[0]][0], c, '\n original', want, '\n port    ', p)
for i, step in enumerate(STEPS): print(f'{step[0]}: {good[i]} of {N} states equal, {sprites[i]} sprites')
sys.exit(sum(good.values()) != len(cases))
