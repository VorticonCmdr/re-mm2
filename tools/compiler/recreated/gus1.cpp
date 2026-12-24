#include <conio.h>
extern "C" {
/* Gravis UltraSound low-level (gus1 module) */

void cli_(void);
#pragma aux cli_ = "pushfd" "cli";
void sti_(void);
#pragma aux sti_ = "popfd";

/* GUS port globals (dword access -> int) */
extern int p_sel;      /* 0x1817c4 voice/register select */
extern int p_reg;      /* 0x1817c8 register select */
extern int p_data;     /* 0x1817cc data port */
extern int p_dram_hi;  /* 0x1817d0 dram addr high */
extern int p_delay;    /* 0x1817d8 delay read port */
extern int p_dram_io;  /* 0x1817ec dram data port */

extern int (*song_timer_active)(void); /* 0x1820c0 song tick function, returns a time in 1/65536 s units */
extern int gus_free_base;     /* 0x1820c4 */
extern int gus_mem_size;      /* 0x1820c8 */
extern int gus_nvoices;       /* 0x181770 */
extern int gus_voicebuf;      /* 0x181800 */
extern int gus_ramptab[];     /* 0x1818c0 */
extern int gus_voltab[];      /* 0x7d5c4 */

extern int gus_memory_size(void);
extern void timer_open(void);
extern void timer_close(void);
extern void timer_add_task(int (*)(void));
extern void timer_remove_task(int (*)(void));
extern void gus_stop_ramp(int voice);
extern void gus_start_ramp(int voice, int cur, int target, int rate, int flags);

void f44f90(int reg, int v);   /* gus_write_volume (fwd) */

void f44e80(void)   /* gus_reset_memory */
{
    gus_free_base = 0;
    gus_mem_size = gus_memory_size();
}

void f44ea0(void)   /* gus_clear_voices */
{
    int nh, off, lim;
    nh = gus_nvoices / 2;
    off = 0;
    lim = nh * 0xc;
    if (lim > 0) {
        do {
            *(int *)((int)&gus_voicebuf + off) = 0;
            *(int *)((int)&gus_voicebuf + off + 4) = 0x71;
            *(int *)((int)&gus_voicebuf + off + 8) = 0;
            off += 0xc;
        } while (off < lim);
    }
}

int f44ef0(void)   /* gus_song_tick: timer task, returns the delay in timer ticks */
{
    int t;
    if (song_timer_active != 0) t = song_timer_active();
    else t = 0x51e;
    return t * 0x1234dc >> 16;
}

void f44f10(int (*param)(void))   /* gus_start_song_timer */
{
    song_timer_active = param;
    timer_open();
    timer_add_task(f44ef0);
}

unsigned f44f30(int reg)   /* gus_read_volume */
{
    unsigned r;
    cli_();
    outp(p_sel, reg);
    outp(p_reg, 0x89);
    r = inpw(p_data) >> 4;
    sti_();
    return r & 0xfff;
}

void f44f70(int reg, int step)   /* gus_set_volume_step (falls through) */
{
    if (step < 0) step = 0;
    if (step > 0x1ff) step = 0x1ff;
    f44f90(reg, gus_voltab[step]);
}

void f44f90(int reg, int v)   /* gus_write_volume */
{
    if (v < 0) v = 0;
    if (v > 0xfff) v = 0xfff;
    cli_();
    outp(p_sel, reg);
    outp(p_reg, 9);
    outpw(p_data, v << 4);
    sti_();
    /* return value (register word) left in EAX by the OUT */
}

void f44fd0(int voice, int v)   /* gus_ramp_volume */
{
    unsigned cur;
    if (v < 0) v = 0;
    if (v > 0x1ff) v = 0x1ff;
    gus_stop_ramp(voice);
    cur = f44f30(voice);
    gus_start_ramp(voice, cur, gus_ramptab[v], 10, 0);
}

void f45020(void)   /* gus_stop_song_timer */
{
    if (song_timer_active != 0) {
        song_timer_active = 0;
        timer_remove_task(f44ef0);
        timer_close();
    }
}

unsigned char f45050(void)   /* gus_delay */
{
    int i;
    unsigned char r;
    i = 0;
    do {
        r = inp(p_delay);
        i++;
    } while (i < 7);
    return r;
}

void f45070(int addr, unsigned char data)   /* gus_poke (K&R) */
{
    cli_();
    outp(p_reg, 0x43);
    outpw(p_data, addr);
    outp(p_reg, 0x44);
    outp(p_dram_hi, addr >> 16);
    outp(p_dram_io, data);
    sti_();
}

void f450b0(int addr, unsigned char *p, int n)   /* gus_poke_block */
{
    while (--n != -1) {
        f45070(addr++, *p++);
    }
}

unsigned char f450d0(int addr)   /* gus_peek */
{
    unsigned char r;
    cli_();
    outp(p_reg, 0x43);
    outpw(p_data, addr);
    outp(p_reg, 0x44);
    outp(p_dram_hi, addr >> 16);
    r = inp(p_dram_io);
    sti_();
    return r;
}

}
