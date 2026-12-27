#include <conio.h>
extern "C" {
/* rebuilt GUS voice playback module (gus4) — Watcom C++ 10.0a, wpp386 -4r -s -oilt -oo */

/* flags helpers */
void cli_(void);
#pragma aux cli_ = "pushfd" "cli";
void sti_(void);
#pragma aux sti_ = "popfd";

/* port globals (dword access -> int) */
extern int p_sel;      /* 0x1817c4 voice/register select */
extern int p_reg;      /* 0x1817c8 register select */
extern int p_data;     /* 0x1817cc data port */
extern int p_dram_hi;  /* 0x1817d0 dram addr high / status */

/* data globals */
extern int gus_nvoices;   /* 0x181770 */
extern int gus_vol[];     /* 0x181800 */
extern int gus_per[];     /* 0x181804 */
extern int gus_base[];    /* 0x181808 */
extern int gus_free_base; /* 0x1820c4 */
extern int gus_mem_size;  /* 0x1820c8 */

/* per-sample table at 0x17ff6c, 16 bytes each */
struct gsamp { int f0; int f4; int f8; unsigned char fc; unsigned char pad[3]; };
extern struct gsamp gus_samples[];

struct chan { int vol; int per; int base; };
extern struct chan chn[];   /* 0x181800 */

/* callees */
extern void gus_delay(void);
extern void gus_set_frequency(int voice, int freq);
extern void gus_ramp_volume(int voice, int vol);
extern void gus_set_pan(int voice, int pan);
extern void gus_stop_voice(int voice);
extern char *getenv_(const char *name);
extern int sscanf_(const char *str, const char *fmt, ...);

/* forward decls (same TU) */
void f45f10(int voice, int period);
void f45f80(int voice, int vol);
void f46070(int param_1, int param_2, int param_3, int param_4, int param_5);
int f46240(int param_1);
int f46250(int param_1);

/* DRAM address for 16-bit samples */
static inline int cv(int address)
{
    int hold = address;
    address = address >> 1;
    address &= 0x1ffff;
    address |= hold & 0xc0000;
    return address;
}
/* load a voice's addresses; returns the mode */
static inline unsigned char prime(int voice, int start, int begin, int end, unsigned char mode)
{
    int c, b, a, t;
    unsigned char v;
    if (begin > end) { t = begin; begin = end; end = t; mode |= 0x40; }
    if (mode & 4) { a = cv(start); b = cv(begin); c = cv(end); }
    else { a = start; b = begin; c = end; }
    cli_();
    outp(p_sel, voice);
    outp(p_reg, 0x8d);
    v = inp(p_dram_hi);
    if (mode & 1) v |= 4; else v &= ~4;
    outp(p_reg, 0x0d);
    outp(p_dram_hi, v);
    gus_delay();
    outp(p_dram_hi, v);
    outp(p_reg, 0x0b); outpw(p_data, (a & 0x7f) << 9);
    outp(p_reg, 0x0a); outpw(p_data, (a >> 7) & 0x1fff);
    outp(p_reg, 2); outpw(p_data, (b >> 7) & 0x1fff);
    outp(p_reg, 3); outpw(p_data, (b & 0x7f) << 9);
    outp(p_reg, 4); outpw(p_data, (c >> 7) & 0x1fff);
    outp(p_reg, 5); outpw(p_data, (c & 0x7f) << 9);
    sti_();
    return mode;
}
/* start a loaded voice */
static inline void go(int voice, unsigned char mode)
{
    cli_();
    mode &= 0xfc;
    outp(p_sel, voice);
    outp(p_reg, 0);
    outp(p_dram_hi, mode);
    sti_();
}
void f45d70(int voice, int start, int begin, int end, unsigned char mode)
{
    mode = prime(voice, start, begin, end, mode);
    go(voice, mode);
}

void f45f10(int voice, int period)
{
    if (voice >= 0 && voice < gus_nvoices) {
        if (period < 0x71) period = 0x71;
        else if (period > 0x358) period = 0x358;
        if (period != gus_per[voice * 3]) {
            gus_set_frequency(voice, 0x36a040 / period);
            gus_per[voice * 3] = period;
        }
    }
}

void f45f80(int voice, int vol)
{
    if (voice >= 0 && voice < gus_nvoices) {
        if (vol < 0) vol = 0;
        else if (vol > 0x40) vol = 0x40;
        if (vol != gus_vol[voice * 3]) {
            gus_ramp_volume(voice, (vol * 0x1ff) / 0x40);
            gus_vol[voice * 3] = vol;
        }
    }
}

void f45ff0(int ch, int val)   /* gus_set_period */
{
    if (ch >= 0 && ch < gus_nvoices / 2) {
        f45f10(ch * 2 + gus_base[ch * 3], val);
    }
}

void f46030(int ch, int val)   /* gus_set_volume */
{
    if (ch >= 0 && ch < gus_nvoices / 2) {
        f45f80(ch * 2 + gus_base[ch * 3], val);
    }
}

void f46070(int ch, int smp, int off, int vol, int per)
{
    int old, v;
    if (ch >= 0 && ch < gus_nvoices / 2 && smp >= 0 && smp <= 0x180) {
        smp--;
        old = ch * 2 + chn[ch].base;
        v = ch * 2 + (chn[ch].base ^ 1);
        if (smp >= 0 && gus_samples[smp].f0 >= 0) {
            gus_stop_voice(v);
            f45f10(v, per);
            f45f80(v, vol);
            if (off > gus_samples[smp].f8 - gus_samples[smp].f0) off = gus_samples[smp].f8 - gus_samples[smp].f0;
            f45d70(v, gus_samples[smp].f0 + off, gus_samples[smp].f4, gus_samples[smp].f8, gus_samples[smp].fc);
        }
        f45f80(old, 0);
        chn[ch].base ^= 1;
    }
}

void f46170(int param_1, int param_2, int param_3, int param_4)   /* gus_change_voice */
{
    f46070(param_1, param_2, 0, param_3, param_4);
}

void f46180(unsigned *p1, int *p2, int *p3, int *p4, int *p5)   /* gus_read_ultrasnd */
{
    char *s;
    s = getenv_("ULTRASND");
    if (s != 0) {
        sscanf_(s, "%x,%d,%d,%d,%d", p1, p2, p3, p4, p5);
    }
}

void f461c0(int pan)   /* gus_set_stereo */
{
    int i;
    for (i = 0; i < gus_nvoices / 2; i++) {
        if (i % 4 == 1 || i % 4 == 2) {
            gus_set_pan(i * 2, pan);
            gus_set_pan(i * 2 + 1, pan);
        } else {
            gus_set_pan(i * 2, -pan);
            gus_set_pan(i * 2 + 1, -pan);
        }
    }
}

int f46240(int param_1)   /* gus_memory_bank */
{
    return param_1 / 0x40000;
}

int f46250(int param_1)   /* gus_bank_address */
{
    return param_1 << 0x12;
}

int f46260(int param_1)   /* gus_alloc */
{
    int iVar1;
    int iVar2;

    iVar1 = f46240(gus_free_base);
    iVar2 = f46240(gus_free_base + param_1);
    if (iVar1 != iVar2) {
        iVar1 = f46240(gus_free_base);
        gus_free_base = f46250(iVar1 + 1);
    }
    iVar1 = gus_free_base;
    gus_free_base = gus_free_base + ((param_1 + 0xff) & 0xffffff00);
    iVar2 = gus_free_base;
    if (gus_mem_size < iVar2) iVar1 = -5;
    return iVar1;
}

}
