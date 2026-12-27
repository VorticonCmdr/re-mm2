"""Whole races in every mode: the port's `RaceScene::tick` against the original `update_race`.

    python race.py FLAT_BINARY GAME_DIR TICKS [SEEDS] [track=N,N...] [course=N,N...] [mode=NAME] [skip=lapspeech]

The port drives (its computer driver plus random disturbances) and writes down the controls. The
original gets the same controls: `race_setup` and `update_race` run in the emulator, with the track's
own files; only drawing and sound are left out. All words the port keeps, the list of sprites to
draw and the sounds asked for, with the pitch of the engines, are compared every tick.
`course=` takes the player's own courses, `COURSnnn.DAT`, in place of tracks.
`skip=lapspeech` silences the remarks of update_laps_* in the original, for a port without them.
"""
import os, struct, subprocess, sys, tempfile
args = [a for a in sys.argv[1:] if '=' not in a]
options = dict(a.split('=') for a in sys.argv[1:] if '=' in a)
import rounds as R
from rounds import uc, rw, put, LO, HI

GAME, TICKS, SEEDS = args[1], int(args[2]), int(args[3]) if len(args) > 3 else 1
RECORD = 5 + HI - LO
RET = b'\xc3'
# load_track (its map part is run below) and the drawing of the list
for a in (0x105FA, 0x148F5): uc.mem_write(a, RET)
for a in (0x19B49, 0x19B7D, 0x19BB1): uc.mem_write(a, R.IMAGE[a - R.BASE:a - R.BASE + 1])  # the list of sprites
uc.mem_write(0x37662, R.IMAGE[0x37662 - R.BASE:0x37663 - R.BASE])  # play_crash_sound draws random numbers
uc.mem_write(0x1D2A4, RET)  # blank_palette
uc.hook_add(R.UC_HOOK_CODE, R.stop, None, 0x14AEE, 0x14AEE)


def pitch():
    channel, period = (struct.unpack('<I', uc.mem_read(a, 4))[0] for a in (0x65D40, 0x65D48))
    R.log.append(f'Pitch({channel},{period & 0xFFFF:x})')


uc.mem_write(0x2FD54, RET)  # set_effect_pitch
uc.hook_add(R.UC_HOOK_CODE, lambda *_: pitch(), None, 0x2FD54, 0x2FD54)
uc.hook_add(R.UC_HOOK_CODE, lambda *_: R.log.append(f'EngineOff({R.reg(R.UC_X86_REG_EAX)})'), None, 0x369EC, 0x369EC)
CLEAN = bytes(uc.mem_read(0, 0x190000))
PICTURES = 0x200000  # the buffer of the tile pictures, which track 34 writes to
uc.mem_map(PICTURES, 0x80000)


def text(a): return bytes(uc.mem_read(a, 80)).split(b'\0')[0].decode()


def pointer(table, track): return struct.unpack('<I', uc.mem_read(table + 4 * track, 4))[0]


def read(name):
    path = GAME
    for part in name.split('\\'):
        path = os.path.join(path, next(f for f in os.listdir(path) if f.lower() == part.lower()))
    return open(path, 'rb').read()


def load(name, a):
    data = read(name)
    uc.mem_write(a, data)
    return data


def setup(track, mode, level, ghost, course=None):
    n, team, h2h = MODES[mode]
    uc.mem_write(0, CLEAN)
    R.call(0x19262)
    # Row 17 of the last menu picture: an angle just outside a turn makes the original read it.
    uc.mem_write(0x84600, b'\x5b' * 0x100)
    put(0x8162F, track); put(0x8166B, n); put(0x8164B, team); put(0x81715, h2h)
    put(0x82CC9, 320); put(0x82CCB, 224); put(0x816DD, uc.mem_read(0x75B08 + track, 1)[0])
    uc.mem_write(0x816CF, struct.pack('<I', 0x78010 + 18 * level))
    if n == 1:  # the values of the computer cars belong to the race, 0x13854
        race = next(a for a in RACES if struct.unpack('<H', uc.mem_read(a, 2))[0] == track) if mode in ('1p', 'early win') else RACES[0]
        uc.mem_write(0x816CF, bytes(uc.mem_read(race + 10, 4)))
        put(0x81711, mode in ('time trial', 'ghost')); put(0x82B03, 3)
        uc.mem_write(0x815FD, bytes([1, 2, 3, 4, 5, 6, 0, 4, 5, 6, 7, 8]))
        if mode == 'early win':
            put(0x82C65, 1)
            uc.mem_write(0x7D1C0, bytes([9]) * 55)
            values, = struct.unpack('<I', uc.mem_read(race + 10, 4))
            for c in range(3): put(values + 18 * c + 6, rw(values + 18 * c + 6) // 4)
        if ghost:
            put(0x8172D, 1)
            uc.mem_write(0x81737, ghost)
    if course: return setup_course(course)
    load(text(pointer(0x78D84, track)), 0xA5B4C)
    m = load(text(pointer(0x7BC7A, track)), 0xA6B4C)
    uc.mem_write(0x162A08, struct.pack('<I', 0xA6B4C))
    if pointer(0x7C0C8, track): load(text(pointer(0x7C0C8, track)), 0xACF50)
    uc.mem_write(0x162A10, struct.pack('<I', 0xACF50))
    put(0x80D69, m[1]); put(0x80D6D, m[3])
    uc.mem_write(0x80D71, struct.pack('<I', m[1] * m[3]))
    shapes = bytes(uc.mem_read(0x6024C + 16 * track, 16))
    uc.mem_write(0x82693, struct.pack('<I', 0xA6B4C + 4 + 2 * m[1] * m[3]))
    uc.mem_write(0x816A1, shapes[12:])
    uc.mem_write(0x7F674, struct.pack('<I', PICTURES))
    for flag in (0x17EFA0, 0x17EFCC, 0x65D30): put(flag, 1)  # speech and sounds are loaded and on
    R.call(0x18200)
    if mode == 'bonus':
        R.call(0x14A32, 0x14AEE)
        put(0x98540, 0)
    else:
        start()


def start():
    R.call(0x14975)
    put(0x98540, 1)  # 0x13ee4
    uc.mem_write(0x986DA, NAMES)
    for c in range(4): put(0x82757 + 6 * c, c)


def setup_course(number):
    """race_custom_course (0x2dccf): track 54 is built from a course file."""
    uc.mem_write(0xB0354, read(f'CONSTRUC\\COURS{number:03}.DAT')[:0x304C])
    for a in (0x18E25, 0x190A7, 0x18F9A, 0x1072D, 0x10634, 0x108E3): uc.mem_write(a, RET)  # files and pictures
    uc.mem_write(0x7F674, struct.pack('<I', PICTURES))
    uc.mem_write(0x162A08, struct.pack('<I', 0xA6B4C))
    for flag in (0x17EFA0, 0x17EFCC, 0x65D30): put(flag, 1)
    uc.mem_write(0x806C8, bytes(uc.mem_read(0x10354, 4)))  # the seed of the program's start
    uc.reg_write(R.UC_X86_REG_EAX, 0)
    R.call(0x2D704)
    R.call(0x2DDF4)
    load(text(pointer(0x78D84, 0)), 0xA5B4C)
    uc.mem_write(0x816A1, bytes(uc.mem_read(0x6024C + 16 * 54 + 12, 4)))
    start()


NAMES = b'SPIDERJEZ   MR XX JO 007'

# The tracks of the challenge; head-to-head has no others.
CHALLENGE = [struct.unpack('<H', uc.mem_read(0x77EB2 + 14 * r, 2))[0] for r in range(25)]

# Compared: everything the port writes in src/race.rs.
CARS = {'active': 0x80DB3, 'x': 0x80DC5, 'y': 0x80DD7, 'dir': 0x80DE9, 'state': 0x80DFB, 'speed': 0x80E1F,
        'slide': 0x80EAF, 'progress': 0x80EC1, 'height': 0x80ED3, 'vspeed': 0x80EE5, 'laps_left': 0x80EF7,
        'on_screen': 0x80F75, 'in_view': 0x80F87, 'acceleration': 0x80E79, 'drag': 0x80E8B,
        'grip': 0x80E9D, 'top_speed': 0x80E67, 'turn_delay': 0x80E55, 'travel': 0x80E0D, 'slippery': 0x8108D}
WORDS = {'rng': 0x806C4, 'rng2': 0x806C5, 'frame': 0x806A6, 'countdown': 0x81139, 'speech_delay': 0x82CFB,
         'round_over': 0x8161B, 'winner': 0x8161D, 'first_out': 0x8161F, 'last_car': 0x81621, 'second_out': 0x81623,
         'third_out': 0x81625, 'start_wait': 0x81627, 'playoff': 0x8162B, 'race_result': 0x8162D,
         'all_out': 0x8112D, 'round_pending': 0x8112F, 'respawn_order': 0x82CA7, 'last_round_frame': 0x82D15,
         'team_score': 0x80D09, 'camera_x': 0x80D99, 'camera_y': 0x80D9B, 'target_x': 0x81127, 'target_y': 0x81129,
         'arrived': 0x8112B, 'camera_max': 0x81629}


OTHERS = ('last_round_frame', 'over', 'early_win', 'won_early', 'clock0', 'all_out', 'clock_wait', 'place0', 'place1', 'place2', 'place3')
ONE = {'shown_for': 0x81615, 'clock_wait': 0x81713, 'over': 0x81619, 'early_win': 0x816F5, 'won_early': 0x82CAB,
       'brake': 0x82CBD, **{f'place{c}': 0x80FE3 + 2 * c for c in range(4)}, **{f'order{c}': 0x8106D + 2 * c for c in range(4)},
       **{f'{k}{i}': a + 2 * i for k, a in (('clock', 0x815F1), ('shown', 0x815F7), ('best', 0x81609), ('crossing', 0x8160F)) for i in range(3)}}
MODES = {'1p': (1, 0, 0), 'early win': (1, 0, 0), 'time trial': (1, 0, 0), 'ghost': (1, 0, 0), 'bonus': (1, 0, 0), **R.MODES}
# The races of the challenge and of the super league, 14 bytes each.
RACES = [0x77EB2 + 14 * r for r in range(25)] + [0x77DD2 + 14 * r for r in range(16)]


def cars(mode): return {'1p': 4, 'early win': 4, 'time trial': 1, 'bonus': 1, 'ghost': 3}.get(mode, MODES[mode][0])


def fields(n, one):
    f = dict(WORDS, **(ONE if one else {}))
    for c in range(n):
        f.update({f'c{c}_{k}': a + 2 * c for k, a in CARS.items()})
        f.update({f'score{c}': 0x80D0B + 2 * c, f'c{c}_screen_x': 0x810A7 + 4 * c, f'c{c}_screen_y': 0x810A9 + 4 * c})
    return f


def race(track, mode, seed, course=None):
    ghost, number = None, [str(course)] if course else []
    with tempfile.TemporaryDirectory() as d:
        if mode == 'ghost':  # another drive of the same track
            subprocess.run([R.HERE + '/target/release/rounds', 'race', GAME, str(track), 'time trial', str(TICKS), str(seed + 100), d + '/g', *number], check=True)
            ghost = open(d + '/g.recording', 'rb').read()
            open(d + '/o.ghost', 'wb').write(ghost)
        subprocess.run([R.HERE + '/target/release/rounds', 'race', GAME, str(track), mode, str(TICKS), str(seed), d + '/o', *number], check=True)
        port = open(d + '/o', 'rb').read()
        recording = open(d + '/o.recording', 'rb').read() if os.path.exists(d + '/o.recording') else None
        drawn = open(d + '/o.sprites', 'rb').read()
        sounds = open(d + '/o.sounds').read().split('\n')
    setup(track, mode, CHALLENGE.index(track) if track in CHALLENGE else 0, ghost, course)
    n = MODES[mode][0]
    names, ticks, first = fields(cars(mode), n == 1), len(port) // RECORD, {}
    if mode == 'bonus':  # it has its own clock and its own end
        for k in OTHERS: names.pop(k)
    rounds, shown, ended, at_sprite, total, early, heard = 0, 0, False, 0, 0, 0, 0
    for t in range(ticks):
        r = port[t * RECORD:(t + 1) * RECORD]
        if t:
            uc.mem_write(0x806B6, r[:4])
            put(0x80680, 0)
            for a, camera in ((0x65C9C, 0x80D99), (0x65CA0, 0x80D9B)): uc.mem_write(a, struct.pack('<I', rw(camera)))  # 0x10e97
            R.log.clear()
            R.call(0x19E3F)  # handle_pause
            R.call(0x14BB1 if mode == 'bonus' else 0x13FF2)
            asked = ''.join(e + ';' for e in R.log if e.startswith(('Play', 'Stop', 'Pitch', 'Engine')))
            heard += asked.count(';')
            if asked != sounds[t - 1]: first.setdefault('sounds', (t, asked, sounds[t - 1]))
            ended = R.reg(R.UC_X86_REG_EAX) != 0
            zoom = rw(0x98540)
            if zoom and rw(0x80DFB) < 0x20: put(0x98540, (zoom + 1) % 8)  # 0x13fa8: the start zoom
            if ended != (r[4] == 0): first.setdefault('race end', (t, ended, r[4] == 0))
            size, = struct.unpack_from('<H', drawn, at_sprite)
            p = list(struct.iter_unpack('<6H', drawn[at_sprite + 2:at_sprite + 2 + 12 * size]))
            at_sprite += 2 + 12 * size
            o = list(struct.iter_unpack('<6H', uc.mem_read(0x7FE80, rw(0x80680))))
            total += len(o)
            if zoom == 7 and rw(0x98540) == 0 and n == 1 and not rw(0x81711): R.call(0x3916A)  # 0x36e31
            if o != p:
                k = next((k for k, (a, b) in enumerate(zip(o, p)) if a != b), min(len(o), len(p)))
                first.setdefault('sprites', (t, f'{len(o)} [{k}] {o[k:k + 2]}', f'{len(p)} {p[k:k + 2]}'))
        mem = bytes(uc.mem_read(LO, HI - LO))
        for k, a in names.items():
            o, = struct.unpack_from('<h', mem, a - LO); p, = struct.unpack_from('<h', r, 5 + a - LO)
            if o != p: first.setdefault(k, (t, o, p))
        early = max(early, rw(0x816F5) if n == 1 else 0)
        rounds += rw(0x8161B) == 1 or (rw(0x8161B) == 5 and shown == 0)
        shown = rw(0x8161B)
        if ended: break
    if recording and recording != bytes(uc.mem_read(0x81B3B, 0x400)): first['recording'] = (ticks, 'differs', '')
    at = min((v[0] for v in first.values()), default=None)
    end = f'{rounds} rounds{", won early" if early else ""}{", race ended" if ended else ""}'
    print(f'{"course" if course else "track"} {course or track:2} {mode:13} seed {seed}: {ticks - 1} ticks, {total} sprites, {heard} sounds, {end}: ' + (
        'all identical' if not first else f'first difference at tick {at}: ' +
        ', '.join(f'{k} {o}/{p}' for k, (t, o, p) in first.items() if t == at)), flush=True)
    return bool(first)


def possible(track, mode):
    if (mode == 'bonus') != (track > 54): return False
    if mode in ('1p', 'early win'): return track in [struct.unpack('<H', uc.mem_read(a, 2))[0] for a in RACES]
    return mode != 'head-to-head' or track in CHALLENGE


if __name__ == '__main__':
    tracks = [int(t) for t in options.get('track', '0,25,48').split(',')]
    tracks = [t for t in tracks if pointer(0x7BC7A, t)]
    courses = [int(c) for c in options['course'].split(',')] if 'course' in options else []
    modes = [options['mode']] if 'mode' in options else list(MODES)
    if courses:
        races = [(54, m, s, c) for c in courses for m in modes if m not in ('1p', 'early win', 'head-to-head', 'bonus') for s in range(1, SEEDS + 1)]
    else:
        races = [(t, m, s) for t in tracks for m in modes if possible(t, m) for s in range(1, SEEDS + 1)]
    sys.exit(any([race(*r) for r in races]))
