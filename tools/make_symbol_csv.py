#!/usr/bin/env python3
"""match_libs.py JSON -> CSV.  usage: make_symbol_csv.py syms.json out.csv"""
import csv, json, sys
j = json.load(open(sys.argv[1])); lo, hi = j['code']
CODE_FILE, DATA_ADDR, DATA_FILE, DATA_END = 0x2c200, 0x60000, 0x71200, 0x83000
NOT_FUNC = {'___begtext', '_Alphabet', '__GETDS'}
def modof(a, src):
    c = [m for m in j['modules'] if m['addr'] <= a < m['addr'] + max(m['size'], 1)]
    return min(c, key=lambda m: m['size']) if c else None
rows = []
def add(a, name, kind, mod, lib, ev, note=''):
    off = a-lo+CODE_FILE if a < hi else (a-DATA_ADDR+DATA_FILE if DATA_ADDR <= a < DATA_END else None)
    rows.append([f'0x{a:08x}', '' if off is None else f'0x{off:x}', name, kind, mod, lib, ev, note])
for n, v in j['symbols'].items():
    name, _, local = n.partition('@') if '@' in n and not n.startswith(('IF@', '__@')) else (n, '', '')
    if name == 'main_':
        add(v['addr'], name, 'func', '(game)', '(game)', 'called by cmain386', 'game entry point, NOT library code'); continue
    m = modof(v['addr'], v['src'])
    kind = 'data' if v['addr'] >= hi or name in ('_Alphabet',) else 'label' if name in NOT_FUNC else 'func'
    ev = m['how'] if m else 'fixup'
    if m: mod, lib = m['module'], m['lib']
    elif name in ('_edata', '_end'): mod, lib = '(linker)', '(linker)'
    else:
        mod = local or '?'
        lib = next((x['lib'] for x in j['modules'] if x['module'] == mod), '?')
    add(v['addr'], name, kind, mod, lib, ev, 'static, local to module' if local else '')
add(0x4baf1, 'atoi_', 'func', 'atoi', 'CLIB3R.LIB', 'bytes', 'atol_ is byte-identical: could be either')
if len(sys.argv) > 3:
    for x in sys.argv[3:]:
        a, name, mod, lib = x.split(','); add(int(a, 16), name, 'func', mod, lib, 'jump target')
rows.sort(key=lambda r: (int(r[0], 16), r[2]))
w = csv.writer(open(sys.argv[2], 'w', newline=''), lineterminator='\n')
w.writerow('address file_offset name kind module library evidence note'.split()); w.writerows(rows)
print(len(rows), 'rows')
