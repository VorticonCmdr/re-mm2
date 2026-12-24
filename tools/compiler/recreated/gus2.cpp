#include <conio.h>
#include <string.h>
extern "C" {
/* rebuilt GUS module (gus2) — Watcom C++ 10.0a, wpp386 -4r -s -oilt -oo */

/* flags helpers */
void cli_(void);
#pragma aux cli_ = "pushfd" "cli";
void sti_(void);
#pragma aux sti_ = "popfd";

/* DRAM access + delay helpers (callees) */
extern unsigned char gus_peek(unsigned addr);
extern void gus_poke(unsigned addr, unsigned val);
extern void gus_delay(void);
extern void gus_write_volume(unsigned voice, int vol);

/* varargs / stdio helpers */
extern int printf_(const char *fmt, ...);
extern void fflush_(void *fp);

/* port globals */
extern unsigned p_b8, p_bc, p_c0, p_voice, p_reg, p_word, p_data, p_stat;
extern unsigned p_d8, p_dc, p_e0, p_e4, p_e8, p_ec;
extern unsigned v_f4, v_f8;

/* data */
extern int nvoice;
extern unsigned freqtab[];
extern unsigned ramptab[];
extern char str_scanning[], str_dot[], str_failed[], str_ok[];
extern char outbuf_7e596;

int f45110(void)   /* gus_memory_size */
{
    unsigned char orig = gus_peek(0);
    unsigned char b;
    int c;
    int i, addr;
    gus_poke(0, 0xaa);
    if (gus_peek(0) == 0xaa) goto init;
    return 0;
latch:
    gus_poke(addr, b);
    addr += 0x400;
    i++;
    if (addr < 0x100000) goto top;
    goto done;
init:
    gus_poke(0, 0);
    i = 1;
    addr = 0x400;
top:
    c = gus_peek(0);
    if (c != 0) goto done;
    b = gus_peek(addr);
    gus_poke(addr, 0xaa);
    c = gus_peek(addr);
    if (c == 0xaa) goto latch;
done:
    gus_poke(0, orig);
    return i << 10;
}

int f451c0(void)   /* gus_test_memory */
{
    unsigned char orig0 = gus_peek(0);
    unsigned char orig1 = gus_peek(1);
    unsigned char a, b;
    gus_poke(0, 0xaa);
    gus_poke(1, 0x55);
    a = gus_peek(0);
    b = gus_peek(1);
    gus_poke(0, orig0);
    gus_poke(1, orig1);
    if (a == 0xaa && b == 0x55) return 1;
    return 0;
}

int f45250(void)   /* gus_detect */
{
    outp(p_reg, 0x4c);
    outp(p_data, 0);
    gus_delay();
    gus_delay();
    outp(p_reg, 0x4c);
    outp(p_data, 1);
    gus_delay();
    gus_delay();
    return f451c0();
}

unsigned char f45290(int start, int end, int ms)   /* gus_ramp_rate */
{
    unsigned gap, us, i, range, inc, val;
    unsigned char rate;
    gap = (start > end) ? start - end : end - start;
    us = ms * 1000 / gap;
    range = 4;
    val = ramptab[nvoice];
    for (i = 0; i < 3; i++) {
        if (us < val) { range = i; break; }
        val <<= 3;
    }
    if (range == 4) { range = 3; inc = 1; }
    else inc = (val + (val >> 1)) / us;
    rate = range << 6;
    rate |= inc & 0x3f;
    return rate;
}

void f45320(int voice)   /* gus_stop_ramp */
{
    unsigned char v;
    cli_();
    outp(p_voice, voice);
    outp(p_reg, 0x8d);
    v = inp(p_data);
    v |= 3;
    outp(p_reg, 0x0d);
    outp(p_data, v);
    gus_delay();
    outp(p_data, v);
    sti_();
}

void f45370(unsigned voice, int from, int to, int vol, unsigned char flags)  /* gus_start_ramp */
{
    unsigned char rate, st;
    int begin;
    if (from == to) return;
    rate = f45290(from, to, vol);
    flags &= 0x78;
    begin = from;
    if (from > to) { from = to; to = begin; flags |= 0x40; }
    if (from < 0x40) from = 0x40;
    if (to > 0xfc0) to = 0xfc0;
    outp(p_voice, voice);
    outp(p_reg, 6); outp(p_data, rate);
    outp(p_reg, 7); outp(p_data, (unsigned char)(from >> 4));
    outp(p_reg, 8); outp(p_data, (unsigned char)(to >> 4));
    gus_write_volume(voice, begin);
    outp(p_reg, 0x8d);
    st = inp(p_data);
    if (st & 4) flags |= 4;
    outp(p_reg, 0x0d);
    outp(p_data, flags);
    gus_delay();
    outp(p_data, flags);
}

int f45460(unsigned *out_port, int a1, int a2, int a3, int a4, int quiet)   /* gus_scan_ports */
{
    int ports[9] = { 0x200, 0x210, 0x220, 0x230, 0x240, 0x250, 0x260, 0x270, -1 };
    int i, base;
    if (quiet == 0) { printf_(str_scanning); fflush_(&outbuf_7e596); }
    i = 0;
    while (ports[i] >= 0) {
        base = ports[i];
        if (quiet == 0) { printf_(str_dot); fflush_(&outbuf_7e596); }
        p_b8 = base;
        p_bc = base + 0x101;
        p_c0 = base + 0x100;
        p_voice = base + 0x102;
        p_reg = base + 0x103;
        p_word = base + 0x104;
        p_data = base + 0x105;
        p_stat = base + 6;
        p_d8 = base + 0x107;
        p_dc = base;
        p_e0 = base + 8;
        p_e4 = base + 9;
        p_e8 = base + 0xb;
        p_ec = p_d8;
        if (f45250() != 0) break;
        i++;
    }
    if (ports[i] < 0) {
        if (quiet == 0) printf_(str_failed);
        return 0;
    }
    if (quiet == 0) printf_(str_ok, base);
    *out_port = base;
    return 1;
}

int f455d0(void)   /* gus_reset */
{
    unsigned pr, pw, pd;
    int i, v;
    v_f4 = 0;
    v_f8 = 0;
    pr = p_reg;
    pw = p_word;
    pd = p_data;
    gus_poke(0, 0);
    gus_poke(1, 0);
    cli_();
    outp(pr, 0x4c);
    outp(pd, 0);
    i = 0; do { gus_delay(); i++; } while (i < 10);
    outp(pr, 0x4c);
    outp(pd, 1);
    i = 0; do { gus_delay(); i++; } while (i < 10);
    outp(p_c0, 3);
    i = 0; do { gus_delay(); i++; } while (i < 10);
    outp(p_c0, 0);
    outp(pr, 0x41); outp(pd, 0);
    outp(pr, 0x45); outp(pd, 0);
    outp(pr, 0x49); outp(pd, 0);
    outp(pr, 0x0e); outp(pd, (unsigned char)(((unsigned char)nvoice - 1) | 0xc0));
    inp(p_stat);
    outp(pr, 0x41); inp(pd);
    outp(pr, 0x49); inp(pd);
    outp(pr, 0x8f); inp(pd);
    v = 0;
    if (nvoice <= 0) goto after_loop;
    goto part1;
part2:
    outp(pr, 6); outp(pd, 1);
    outp(pr, 7); outp(pd, 0x10);
    outp(pr, 8); outp(pd, 0xe0);
    outp(pr, 9); outpw(pw, 0);
    outp(pr, 0x0a); outpw(pw, 0);
    outp(pr, 0x0b); outpw(pw, 0);
    outp(pr, 0x0c); outp(pd, 7);
    v++;
    if (v >= nvoice) goto after_loop;
part1:
    outp(p_voice, (unsigned char)v);
    outp(pr, 0); outp(pd, 3);
    outp(pr, 0x0d); outp(pd, 3);
    gus_delay();
    outp(pr, 1); outpw(pw, 0x400);
    outp(pr, 2); outpw(pw, 0);
    outp(pr, 3); outpw(pw, 0);
    outp(pr, 4); outpw(pw, 0);
    outp(pr, 5); outpw(pw, 0);
    goto part2;
after_loop:
    inp(p_stat);
    outp(pr, 0x41); inp(pd);
    outp(pr, 0x49); inp(pd);
    outp(pr, 0x8f); inp(pd);
    outp(pr, 0x4c); outp(pd, 7);
    sti_();
    return 1;
}

void f457e0(unsigned voice, int pan)   /* gus_set_pan */
{
    pan = pan / 16 + 8;
    if (pan < 0) pan = 0;
    if (pan > 15) pan = 15;
    cli_();
    outp(p_voice, voice);
    outp(p_reg, 0x0c);
    outp(p_data, pan);
    sti_();
}

void f45830(int v, unsigned hz)   /* gus_set_frequency */
{
    unsigned r, fc;
    { int i = nvoice; r = freqtab[i]; }
    fc = (hz * 0x200 + (r >> 1)) / r;
    fc = fc + fc;
    cli_();
    outp(p_voice, v);
    outp(p_reg, 1);
    outpw(p_word, fc);
    sti_();
}

}
