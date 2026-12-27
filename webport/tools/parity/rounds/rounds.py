"""Compare the port's round rules with the original machine code.

    python rounds.py FLAT_BINARY [CASES]

FLAT_BINARY is the game's loaded image starting at 0x10000. Needs the Python package `unicorn` and
`cargo build --release` in this folder. Every case fills the game's memory with random but plausible
values, runs a function of the original in the emulator and its translation (src/main.rs), and
compares all memory from 0x80600 to 0x82e00 and every sound and picture asked for.
"""
import collections, os, random, struct, subprocess, sys, tempfile
from unicorn import Uc, UC_ARCH_X86, UC_MODE_32, UC_HOOK_CODE
from unicorn.x86_const import UC_X86_REG_EAX, UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDX, UC_X86_REG_EIP, UC_X86_REG_ESP

HERE = os.path.dirname(os.path.abspath(__file__))
IMAGE = open(sys.argv[1], 'rb').read()
CASES = int(sys.argv[2]) if len(sys.argv) > 2 and sys.argv[2].isdigit() else 5000
TICKS = int(sys.argv[3]) if len(sys.argv) > 3 and sys.argv[3].isdigit() else 2000
BASE, LO, HI, STOP, STACK = 0x10000, 0x80600, 0x82E00, 0x1000, 0x8000

uc = Uc(UC_ARCH_X86, UC_MODE_32)
uc.mem_map(0, 0x190000)
uc.mem_write(BASE, IMAGE)
uc.mem_write(0x82C1D, b'\1\0')  # sounds are not muted
START = bytes(uc.mem_read(LO, HI - LO))
log = []


def rw(a): return struct.unpack('<H', uc.mem_read(a, 2))[0]
def reg(r): return uc.reg_read(r) & 0xFFFF


def heard():
    # 0x82c1d is 0 while the ghost of a time trial drives; update_engine_sounds is compared elsewhere
    caller, = struct.unpack('<I', uc.mem_read(uc.reg_read(UC_X86_REG_ESP), 4))
    return rw(0x82C1D) != 0 and not 0x365F9 <= caller < 0x36A47


def speech():  # play_speech keeps its pause, its sound is not wanted
    caller, = struct.unpack('<I', uc.mem_read(uc.reg_read(UC_X86_REG_ESP), 4))
    if rw(0x82CFB) == 0 and heard() and not ('skip=lapspeech' in sys.argv and 0x347B8 <= caller < 0x34CA9):
        uc.mem_write(0x82CFB, b'\x78\0')
        log.append(f'PlaySpeech({reg(UC_X86_REG_EAX):x})')


def stop_sounds():
    for a in (0x8170D, 0x8264D, 0x8264F, 0x82651, 0x82653): uc.mem_write(a, b'\0\0')
    log.append('StopSounds')


def sprite():
    x, y = (struct.unpack('<h', struct.pack('<H', reg(r)))[0] for r in (UC_X86_REG_EAX, UC_X86_REG_EBX))
    log.append(f'{x} {y} {reg(UC_X86_REG_ECX):x} {reg(UC_X86_REG_EDX):x}')


drawing_car = False
HOOKS = {
    0x198B2: speech,
    0x19954: lambda: heard() and log.append(f'PlaySfx({reg(UC_X86_REG_EAX) & 255:x})'),
    0x19A43: lambda: log.append(f'PlayMusic({reg(UC_X86_REG_EAX) & 255:x})'),
    0x19AB7: stop_sounds,
    0x19B7D: lambda: drawing_car or sprite(),
    0x19B49: lambda: None,  # the lap counter
    0x19BB1: lambda: None,  # shadows
    0x37662: lambda: None,  # play_crash_sound, proven elsewhere
}
for a, f in HOOKS.items():
    uc.mem_write(a, b'\xc3')
    uc.hook_add(UC_HOOK_CODE, lambda u, addr, size, f: f(), f, a, a)


# Unicorn does not always notice an end address inside code it has run before, so hooks stop it.
stopped, end = [], STOP


def stop(u, addr, *_):
    if addr in (STOP, end):
        stopped.append(addr)
        u.emu_stop()


for a in (STOP, 0x1427F, 0x142C0):
    uc.hook_add(UC_HOOK_CODE, stop, None, a, a)


def call(a, until=STOP):
    """Run from `a` to its return (True) or to `until` (False)."""
    global end
    end = until
    uc.mem_write(STACK, struct.pack('<I', STOP))
    uc.reg_write(UC_X86_REG_ESP, STACK)
    stopped.clear()
    try:
        uc.emu_start(a, until, count=100000000)
    except Exception:
        print('failed at', hex(uc.reg_read(UC_X86_REG_EIP)), 'in', hex(a), 'track', rw(0x8162F))
        raise
    return until == STOP or stopped == [STOP]


def draw(c):
    global drawing_car
    drawing_car = True
    if rw(0x80DB3 + 2 * c): call((0x3701A, 0x3719A, 0x37323, 0x374CB)[c])
    drawing_car = False


RESPAWN = (0x32D9D, 0x33321, 0x33572, 0x33783)
VEHICLES = 0x78AAE


def drive(frame):
    for c in range(4):
        def f(a, c=c): return a + 2 * c
        v = rw(f(0x80EE5))
        if 0 < v < 0x8000: put(f(0x80EE5), v - 1)
        if rw(f(0x80DB3)) == 0 or rw(f(0x80DFB)) >= 0x20 or rw(0x8161B): continue
        h = (frame * 4 + c) * 0x9E3779B1 % 2**32 >> 16
        fast = (frame >> 7) + c
        put(f(0x80DC5), rw(f(0x80DC5)) + (h & 7) - 3)
        y = rw(f(0x80DD7)) - (1 + fast % 4 + (h >> 3 & 1))
        put(f(0x80DD7), y + 0x1000 if y < 0 else y)
        p = rw(f(0x80EC1))
        put(f(0x80EC1), p & 0xFF00 | (p + (h & 0xFF < 40 + 20 * (fast % 4))) & 0xFF)
        if h % 700 == 0: put(f(0x80DFB), 0x3B)


def put(a, v): uc.mem_write(a, struct.pack('<H', v & 0xFFFF))


def tick():
    """The calls of `update_race` that belong to the rounds, in its order."""
    call(0x10E31)
    ended = call(0x141BF, 0x1427F)
    if ended: return False
    drive(rw(0x806A6))
    call(0x14288 if rw(0x8161B) == 0 else 0x1428A, 0x142C0)
    if rw(0x8166B) == 2:
        call(0x37D6B)
        call(0x39C50)
    call(0x39D1C)
    call(0x1A01E)
    call(0x35CB7)
    for c in range(4):
        if rw(0x80DB3 + 2 * c):
            draw(c)
            call(RESPAWN[c])
    call(0x38831)
    return True


FUNCTIONS = {
    'check_round_won': (1, lambda: call(0x33A8A)),
    'update_round_score': (2, lambda: call(0x38831)),
    'update_round_end': (3, lambda: call(0x39D1C)),
    'show_playoff_message': (4, lambda: call(0x39C50)),
    'check_race_finished': (5, lambda: call(0x37D6B)),
    **{f'respawn_car_p{c + 1}': (6 + c, lambda c=c: call(RESPAWN[c])) for c in range(4)},
    'check_all_cars_out': (10, lambda: call(0x35CB7)),
    **{f'draw_car_p{c + 1} (view)': (11 + c, lambda c=c: draw(c)) for c in range(4)},
    'update_camera_target': (15, lambda: call(0x1A01E)),
}


# Words the port does not keep: scratch, the sprite list, the car slots 5 to 8 (never used), and
# 0x81097, which only update_round_score writes and nothing reads.
IGNORE = [(0x80680, 0x80684), (0x806A4, 0x806A5), (0x806A8, 0x806AA), (0x806B6, 0x806BA),
          (0x80D05, 0x80D07), (0x80D29, 0x80D41), (0x81097, 0x810A7), (0x81637, 0x81639), (0x82673, 0x826A3),
          (0x82C1B, 0x82C1D), (0x82C8D, 0x82C9F), (0x82CF9, 0x82CFB)]
for field in (0x80DE9, 0x80DFB, 0x80EC1, 0x80EF7, 0x80F75, 0x80F87):
    IGNORE.append((field + 8, field + 18))
IGNORE += [(0x80F09 + 16, 0x80F09 + 36), (0x80F2D + 32, 0x80F2D + 72)]
KEEP = bytearray(b'\1' * (HI - LO))
for a, b in IGNORE: KEEP[a - LO:b - LO] = bytes(b - a)

pick = random.choice
MODES = {'2p': (2, 0, 0), '3p': (3, 0, 0), '4p': (4, 0, 0), '4p teams': (4, 1, 0), 'head-to-head': (2, 0, 1)}


def near(*values): return max(0, pick(values) + pick((-1, 0, 0, 0, 1)))


def state(mode, name):
    """Random race memory. Returns the memory and the drivers' names."""
    n, team, h2h = MODES[mode]
    seq = name == 'sequence'
    m = bytearray(START)
    def p(a, v): struct.pack_into('<H', m, a - LO, v & 0xFFFF)
    m[0x806C4 - LO:0x806C7 - LO] = random.randbytes(3)
    p(0x8166B, n); p(0x8164B, team); p(0x81715, h2h); p(0x81711, 0)
    track = random.randrange(0x35)
    while track in (0x20, 0x33): track = random.randrange(0x35)
    p(0x8162F, track)
    p(0x82CC9, 320); p(0x82CCB, pick((200, 224, 240)))
    p(0x82CAD, 0x8C)
    vehicle, = struct.unpack_from('<I', IMAGE, VEHICLES - BASE + 4 * track)
    struct.pack_into('<I', m, 0x816D3 - LO, vehicle)
    shapes, = struct.unpack_from('<I', IMAGE, 0x6024C - BASE + 16 * track + 12)
    struct.pack_into('<I', m, 0x816A1 - LO, shapes)
    small = track in (19, 30, 50)
    edge = pick((0, 1))
    p(0x816DD, small); p(0x81701, edge); p(0x81703, edge)
    p(0x80D6B, 0); p(0x80D6F, 0x1000)
    frame = random.randrange(-4, 6000)
    p(0x806A6, frame); p(0x82D15, frame - pick((0, 0x12C, 0x12D, 0x257, 0x258, random.randrange(2000))))
    p(0x81139, 0 if seq else pick((0, 0, 40)))
    p(0x82CFB, pick((0, 0, 50)))
    cx, cy = random.randrange(0, 700), random.randrange(200, 3700)
    p(0x80D99, cx); p(0x80D9B, cy)
    p(0x81127, cx + random.randrange(-40, 40)); p(0x81129, cy + random.randrange(-40, 40))
    p(0x8112B, pick((0, 1)))
    p(0x8112D, 0 if seq else pick((0, 1, 1)))
    p(0x8112F, 0 if seq else pick((0, 0, 1)))
    out = random.sample(range(1, n + 1), 2) if n == 4 else [random.randrange(1, n + 1), 0]
    outs = 0 if seq or n == 2 else random.randrange(n - 1)
    over = random.randrange(1, 0x2C0)
    if name == 'update_round_score': over = pick((over, 0x259, 0x2BD, 0x2BD)); outs = n - 2
    if name == 'update_round_end': over = pick((over, 1, 1, near(0x94, 0x154)))
    if name.startswith('check_ro'): over = pick((0, 0, 0, 0, over))
    if name[:4] in ('upda', 'draw', 'resp') and 'round' not in name: over = pick((0, 0, over))
    if name == 'show_playoff_message': over = pick((0, over))
    winner = random.randrange(n)
    if name == 'update_round_score' and n > 2:
        winner = pick([c for c in range(n) if c + 1 not in out[:outs]])
    p(0x8161B, 0 if seq else over); p(0x8161D, winner)
    p(0x8161F, out[0] if outs > 0 else 0); p(0x81623, out[1] if outs > 1 else 0)
    p(0x81625, pick(range(n + 1)))
    p(0x81621, pick((0, winner + 1)) if name != 'update_round_score' else winner + 1)
    p(0x81627, 0 if name == 'check_round_won' and random.random() < .8 else pick((0, 0, 1, 4)))
    p(0x8162B, 0 if seq else pick((0, 1, 5, near(0x90, 0x94, 0x15C), random.randrange(0x400), 0x7FFC, 0xFFF0)))
    p(0x8162D, 0 if seq else pick((0, 0, 0, random.randrange(1, n + 1))))
    p(0x80D09, 4 if seq else random.randrange(1, 8))
    for c in range(4):
        p(0x80D0B + 2 * c, 0 if n == 2 else pick((4, 4, 1)) if n == 3 and seq else {3: near(1, 4, 7), 4: near(6, 10, 11) - pick((0, 0, 8))}[n])
    p(0x82CA7, random.randrange(n + 1))
    base = random.randrange(256)
    for c in range(4):
        a = 2 * c
        p(0x80DB3 + a, c + 1 if c < n else 0); m[0x815E9 + c - LO] = c < n
        p(0x80DC5 + a, cx + random.randrange(-60, 380)); p(0x80DD7 + a, cy + random.randrange(-60, 300))
        s = random.randrange(32) if seq else pick((random.randrange(32), random.randrange(32), 0x33, 0x41, 0x4F, 0x48, 0x49, near(0x20), random.randrange(0x50)))
        if name in ('respawn_car_p1',) and random.random() < .7: s = pick((0x33, 0x41, 0x4F)) 
        p(0x80DFB + a, s); p(0x80DE9 + a, s if s < 32 else random.randrange(32))
        p(0x80E1F + a, random.randrange(500)); p(0x80EAF + a, random.randrange(1024))
        p(0x80EC1 + a, random.randrange(8) << 8 | pick((base, base + random.randrange(-20, 20), random.randrange(256), near(0x8C), 0)) & 255)
        p(0x80ED3 + a, pick((0, 0, random.randrange(100)))); p(0x80EE5 + a, pick((0, 0, random.randrange(-30, 30))))
        p(0x80EF7 + a, 3 if seq else random.randrange(4))
        struct.pack_into('<4B', m, 0x80F09 + 4 * c - LO, *(random.randrange(2) for _ in range(4)))
        x, y = random.randrange(900), random.randrange(3900)
        struct.pack_into('<4h', m, 0x80F2D + 8 * c - LO, x, y, x + random.randrange(-60, 300), y + random.randrange(-200, 200))
        p(0x80F75 + a, pick((0, 0, 1))); p(0x80F87 + a, pick((0, 0, 1)))
        p(0x80F99 + a, pick((0xFF, 0x21, 0)))
        p(0x80FF3 + a, random.randrange(30)); p(0x8103B + a, random.randrange(20))
        p(0x810A7 + 4 * c, near(0x98, 0x188, 0x100)); p(0x810A9 + 4 * c, near(0x98, 0x124, 0xD0))
    names = b''
    drivers = b''.join(''.join(pick('ABCXYZ') for _ in range(random.randrange(7))).ljust(6).encode() for _ in range(16))
    for c in range(4):
        d = random.randrange(16)
        p(0x82757 + 6 * c, d)
        names += drivers[6 * d:6 * d + 6]
    return bytes(m), names, drivers


def original(m, drivers, run, ticks):
    log.clear()
    uc.mem_write(LO, m)
    uc.mem_write(0x986DA, drivers)
    for _ in range(ticks):
        if run() is False: break
    return bytes(uc.mem_read(LO, HI - LO)), '\n'.join(log)


def first_difference(a, b):
    a, b = a.split('\n'), b.split('\n')
    i = next((i for i in range(min(len(a), len(b))) if a[i] != b[i]), min(len(a), len(b)))
    return i, a[max(0, i - 1):i + 2], b[max(0, i - 1):i + 2]


def compare(name, number, run, mode, cases, ticks=1):
    done, blob = [], b''
    parts = []
    for _ in range(cases):
        m, names, drivers = state(mode, name)
        done.append((m, original(m, drivers, run, ticks)))
        parts.append(struct.pack('<BH', number, ticks) + m + names)
    with tempfile.TemporaryDirectory() as d:
        open(d + '/in', 'wb').write(b''.join(parts))
        subprocess.run([HERE + '/target/release/rounds', d + '/in', d + '/out'], check=True)
        port = open(d + '/out', 'rb').read()
    at, bad, words, example, changed = 0, 0, collections.Counter(), None, 0
    events = collections.Counter()
    for i, (m, (mem, text)) in enumerate(done):
        got = port[at:at + HI - LO]; at += HI - LO
        length, = struct.unpack_from('<I', port, at); at += 4
        got_text = port[at:at + length].decode(); at += length
        diff = [a for a in range(HI - LO) if mem[a] != got[a] and KEEP[a]] if mem != got else []
        changed += mem != m or text != ''
        if '-v' in sys.argv:
            for line in text.split('\n'): events[line.split('(')[0] if '(' in line else 'picture'] += 1
        if diff or text != got_text:
            bad += 1
            for a in {LO + a - (LO + a + 1) % 2 for a in diff}: words[a] += 1
            words['log'] += text != got_text
            example = example or (i, [(hex(LO + a), mem[a], got[a]) for a in diff[:8]], first_difference(text, got_text))
    kind = f'{cases} sequences of {ticks} ticks' if ticks > 1 else f'{cases} states ({changed} of them changed)'
    print(f'{name:24} {mode:13} {kind}: {"all identical" if not bad else f"{bad} DIFFERENT"}', flush=True)
    if events: print('   ', dict(events))
    if bad:
        print('   ', [(hex(a) if a != 'log' else a, n) for a, n in words.most_common(12)])
        print('    first:', example)
    return bad


if __name__ == '__main__':
    random.seed(1)
    bad = 0
    only = [a[5:] for a in sys.argv if a.startswith('only=')]
    for mode in MODES:
        for name, (number, run) in FUNCTIONS.items():
            if name in ('check_race_finished', 'show_playoff_message') and MODES[mode][0] != 2: continue
            if only and only[0] not in name: continue
            bad += compare(name, number, run, mode, CASES)
        if not only or only[0] == 'sequence':
            bad += compare('sequence', 0, tick, mode, max(1, CASES // 50), TICKS)
    sys.exit(bad != 0)
