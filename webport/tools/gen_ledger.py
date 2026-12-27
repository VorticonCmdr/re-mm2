#!/usr/bin/env python3
"""Generate webport/ledger.csv from docs/game_symbols.csv.

The ledger is the coverage spine of the port: every function of the game+libraries
gets a disposition (PORT / REPLACE / OMIT) and a subsystem. Dispositions here are a
first-pass classification from address range + name; they are refined by hand as each
subsystem is ported (edit ledger.csv directly, this script only (re)seeds missing rows).

Usage:
  python3 webport/tools/gen_ledger.py            # seed/update webport/ledger.csv
  python3 webport/tools/gen_ledger.py --force     # overwrite every row from scratch

Columns: addr,name,region,subsystem,disposition,reason,rust_path,parity_test,status
  disposition: PORT | REPLACE | OMIT
  status:      todo | wip | done   (set by hand / CI as work lands)
Re-run is idempotent: existing rows keep their hand-edited rust_path/parity_test/status
and any disposition/subsystem/reason that was changed from the auto value, unless --force.
"""
import csv, os, sys, re

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SRC  = os.path.join(ROOT, "docs", "game_symbols.csv")
OUT  = os.path.join(ROOT, "webport", "ledger.csv")

REGIONS = [
    ("asm_low",   0x10010, 0x2f65f),   # game logic, hand-written asm
    ("c_game",    0x2f660, 0x30e6f),   # the game's own C module
    ("asm_high",  0x30e70, 0x42e5f),   # game logic, hand-written asm
    ("cpp_lib",   0x42e60, 0x4b945),   # CD + sound libraries (byte-exact C++ exists)
]

def region_of(a):
    for nm, lo, hi in REGIONS:
        if lo <= a <= hi:
            return nm
    return "other"

# --- REPLACE-BY-PLATFORM: talks to DOS/DPMI/BIOS/VGA/sound-card/timer/input hardware.
# The browser provides these; the logic above the device layer is still PORTed.
REPLACE_RE = re.compile(r"""(?x)
    isr | interrupt | _irq | \bpit\b | int8 | int9 | int2[0-9a-f] | int_?[0-9a-f]{2} |
    dpmi | mscdex | dos_mem | real_far | far_pointer |
    keyboard | \bkey_isr | joystick | \bjoy_ | mouse |
    vga | palette | retrace | vblank | vertical_blank | crtc | start_address |
    dma_ | \bgus_(reset|detect|init|poke|peek|io|dram|ram|voice_|set_|get_|ramp|irq) |
    ultrasound | \bsb_(reset|detect|init|dsp|dma|irq|write|read|speaker|mixer_write) |
    blaster | \bdsp_ | beep | speaker | outp | outq | inp_ | port_ |
    timer_(isr|install|restore|set_rate|interrupt) | install_timer | restore_timer |
    install_keyboard | restore_keyboard | restore_interrupts
""")

# --- OMIT: Watcom C runtime equivalents (Rust std) or never-reached paths.
OMIT_RE = re.compile(r"(?x) ^(_?mem(cpy|set|move|cmp)|strcpy|strlen|strcmp|malloc|free|"
                     r"calloc|realloc|printf|sprintf|atexit|_exit)\b")
COPY_PROT_RE = re.compile(r"(?x) copy_protect | manual_code | protection | reverse_of_manual")

SUBSYS_RULES = [
    ("copy_protection", re.compile(r"protect|manual_code|reverse_of_manual")),
    ("cd",       re.compile(r"\bcd_|cdrom|redbook|\bmsf\b|mscdex")),
    ("video",    re.compile(r"\bfmv\b|\bzlo\b|video|logo_anim|sslogo")),
    ("sound",    re.compile(r"song|music|\bmus\b|\bsfx\b|sample|mixer|\bmix\b|voice|note|"
                            r"\bgus|ultrasound|\bsb_|blaster|\bdsp|beep|speaker|dma_|spl2|sound")),
    ("input",    re.compile(r"keyboard|\bkey_|joystick|\bjoy_|mouse|input")),
    ("timer",    re.compile(r"\btimer\b|\bpit\b|int8|tick|\bisr\b|interrupt")),
    ("graphics", re.compile(r"vga|palette|retrace|vblank|draw|sprite|blit|tile|screen|"
                            r"render|redraw|camera|zoom|shadow|scroll|pixel|pan")),
    ("physics",  re.compile(r"\bcar_|physics|collis|surface|speed|steer|crash|bounce|accel")),
    ("tracks",   re.compile(r"track|\bmap_|load_map|course|\bobject|direction")),
    ("cpu_ai",   re.compile(r"\bcpu_|driver|choose_controls")),
    ("menus",    re.compile(r"menu|option|league|party|\bselect|stats|ghost|record|nvr|save|setting")),
    ("fileio",   re.compile(r"\bload_|read_file|write_file|\bfile|\bpcx\b|\bwrd\b|\bshr\b|"
                            r"decompress|unpack|archive|control_bin")),
    ("memory",   re.compile(r"malloc|_free|alloc|\bmem_")),
    ("system",   re.compile(r"\bdos|dpmi|windows|\bexit|atexit|real_far|far_pointer")),
    ("gameflow", re.compile(r"race|round|restart|main_|init_game|game_loop|update_race|random")),
]

def classify(addr, name, region):
    a = addr
    low = name.lower()
    # subsystem
    subsys = "unclassified"
    for nm, rx in SUBSYS_RULES:
        if rx.search(low):
            subsys = nm
            break
    if subsys == "unclassified":
        subsys = {"c_game": "gameflow", "cpp_lib": "sound"}.get(region, "game_logic")
    # disposition + reason
    if OMIT_RE.search(low):
        return subsys, "OMIT", "Watcom C runtime; use Rust std"
    if COPY_PROT_RE.search(low):
        return "copy_protection", "OMIT", "copy protection never reached (see copy-protection.md); port or stub later"
    if REPLACE_RE.search(low):
        return subsys, "REPLACE", "talks to DOS/BIOS/VGA/sound-card/timer/input hardware; browser API replaces the device layer"
    return subsys, "PORT", ""

def load_src():
    out = []
    with open(SRC, newline="") as f:
        for r in csv.DictReader(f):
            if r["kind"] != "func":
                continue
            a = int(r["address"], 16)
            out.append((a, r["name"]))
    out.sort()
    return out

def main():
    force = "--force" in sys.argv
    src = load_src()
    prev = {}
    if os.path.exists(OUT) and not force:
        with open(OUT, newline="") as f:
            for r in csv.DictReader(f):
                prev[r["addr"]] = r
    rows = []
    for a, name in src:
        addr = f"0x{a:x}"
        region = region_of(a)
        subsys, disp, reason = classify(a, name, region)
        p = prev.get(addr)
        if p:  # preserve hand edits
            row = {
                "addr": addr, "name": name, "region": region,
                "subsystem": p.get("subsystem") or subsys,
                "disposition": p.get("disposition") or disp,
                "reason": p.get("reason") if p.get("reason") is not None else reason,
                "rust_path": p.get("rust_path", ""),
                "parity_test": p.get("parity_test", ""),
                "status": p.get("status") or "todo",
            }
        else:
            row = {"addr": addr, "name": name, "region": region, "subsystem": subsys,
                   "disposition": disp, "reason": reason, "rust_path": "", "parity_test": "",
                   "status": "todo"}
        rows.append(row)
    cols = ["addr","name","region","subsystem","disposition","reason","rust_path","parity_test","status"]
    with open(OUT, "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=cols)
        w.writeheader()
        w.writerows(rows)
    # summary
    from collections import Counter
    byd = Counter(r["disposition"] for r in rows)
    bys = Counter(r["subsystem"] for r in rows)
    print(f"wrote {OUT}: {len(rows)} functions")
    print("disposition:", dict(byd))
    print("subsystem:", dict(sorted(bys.items(), key=lambda kv:-kv[1])))

if __name__ == "__main__":
    main()
