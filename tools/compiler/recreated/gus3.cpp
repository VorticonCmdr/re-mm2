#include <conio.h>
extern "C" {
/* rebuilt GUS module (gus3) — Watcom C++ 10.0a, wpp386 -4r -s -oilt -oo
   line/mic switches, IRQ+DMA setup, card start/open/shutdown, voice stop */

/* flags helpers */
void cli_(void);
#pragma aux cli_ = "pushfd" "cli";
void sti_(void);
#pragma aux sti_ = "popfd";

/* mixer control register image + port globals (same names as gus2) */
extern int mixc;                 /* 1817f0 */
extern unsigned p_b8, p_bc, p_c0, p_voice, p_reg, p_word, p_data, p_stat;
extern unsigned p_d8, p_dc, p_e0, p_e4, p_e8, p_ec;

/* config globals */
extern int g_mode;               /* 181770  (voices*2) */
extern int cfg_dma_a;            /* 181774 */
extern int cfg_dma_b;            /* 181778 */
extern int cfg_irq_a;            /* 18177c */
extern int cfg_irq_b;            /* 181780 */

/* state block (zeroed in open) */
extern int st_94, st_98, st_9c, st_a0, st_a4, st_a8, st_ac, st_b0, st_b4, st_fc;

/* tables */
struct irq_ent { unsigned char latch; unsigned char pad[0x53]; };
struct dma_ent { unsigned char latch; unsigned char pad[4]; };
extern struct irq_ent tab_irq[];  /* 7d26c */
extern struct dma_ent tab_dma[];  /* 7d528 */
extern int voicebuf;             /* 1818c0 */
extern int srctab;               /* 7d5c4 */

/* callees */
extern void gus_delay(void);                 /* 45050 */
extern int  gus_detect(void);                /* 45250 */
extern int  gus_reset(void);                 /* 455d0 */
extern void gus_reset_memory(void);          /* 44e80 */
extern void gus_clear_voices(void);          /* 44ea0 */
extern void gus_set_stereo(int);             /* 461c0 */
extern void gus_set_irq_dma(int, int, int, int); /* 45940 */
extern void gus_install_vectors(int, int);   /* 46b50 */
extern void gus_restore_vectors(int, int);   /* 46590 */
extern void gus_enable_irq(int, int);        /* 465e0 */
extern void gus_disable_irq(int, int);       /* 46700 */

/* --- line/mic toggles --- */
void f45880(void) { mixc &= ~2; outp(p_dc, mixc); }   /* line_out_on  */
void f458a0(void) { mixc |=  2; outp(p_dc, mixc); }   /* line_out_off */
void f458c0(void) { mixc &= ~1; outp(p_dc, mixc); }   /* line_in_on   */
void f458e0(void) { mixc |=  1; outp(p_dc, mixc); }   /* line_in_off  */
void f45900(void) { mixc |=  4; outp(p_dc, mixc); }   /* mic_on       */
void f45920(void) { mixc &= ~4; outp(p_dc, mixc); }   /* mic_off      */

/* --- gus_set_irq_dma --- */
void f45940(int p1, int p2, int p3, int p4)   /* gus_set_irq_dma */
{
    unsigned char dma1, dma2, irq1 = 0, irq2 = 0, irqc, dmac, m;
    cli_();
    dma1 = tab_dma[p3].latch;
    dma2 = tab_dma[p4].latch;
    dma2 <<= 3;
    if (p1) irq1 = tab_irq[p1].latch;
    if (p2) irq2 = tab_irq[p2].latch;
    irq2 <<= 3;
    irqc = 0; dmac = 0;
    m = mixc;
    dmac |= dma1;
    if (p3 == p4 && p3 != 0) dmac |= 0x40; else dmac |= dma2;
    irqc |= irq1;
    if (p1 == p2 && p1 != 0) irqc |= 0x40; else irqc |= irq2;
    outp(p_b8 + 0xf, 5);
    outp(p_dc, m);
    outp(p_e8, 0);
    outp(p_b8 + 0xf, 0);
    outp(p_dc, m);
    outp(p_e8, irqc | 0x80);
    outp(p_dc, m | 0x40);
    outp(p_e8, dmac);
    outp(p_dc, m);
    outp(p_e8, irqc);
    outp(p_dc, m | 0x40);
    outp(p_e8, dmac);
    outp(p_voice, 0);
    m |= 9;
    outp(p_dc, m);
    outp(p_voice, 0);
    mixc = m;
    sti_();
}

extern int gus_start(void);
/* --- gus_start --- */
int f45a80(void)
{
    mixc = 0xb;
    f458e0();
    f45920();
    f458a0();
    if (gus_reset()) {
        gus_set_irq_dma(cfg_dma_a, cfg_dma_b, cfg_irq_a, cfg_irq_b);
        gus_install_vectors(cfg_irq_a, cfg_irq_b);
        gus_enable_irq(cfg_irq_a, cfg_irq_b);
        f45880();
        return 1;
    }
    return 0;
}

/* --- gus_shutdown --- */
void f45af0(void)
{
    f458a0();
    f458e0();
    f45920();
    g_mode = 0xe;
    gus_disable_irq(cfg_irq_a, cfg_irq_b);
    gus_restore_vectors(cfg_irq_a, cfg_irq_b);
    gus_reset();
    gus_set_irq_dma(cfg_dma_a, cfg_dma_b, cfg_irq_a, cfg_irq_b);
}

/* --- gus_open --- */
int f45b60(int p1, int p2, int p3, int p4, int p5, int p6, int p7)
{
    int i;
    if (p1 < 7 || p1 > 0x10) return 0;
    i = 0;
    do {
        *(int *)((char *)&voicebuf + i) = *(int *)((char *)&srctab + i);
        i += 4;
    } while (i != 0x800);
    g_mode = p1 * 2;
    cfg_dma_a = p4;
    cfg_dma_b = p5;
    cfg_irq_a = p6;
    cfg_irq_b = p7;
    p_b8 = p3;
    p_bc = p3 + 0x101;
    p_c0 = p3 + 0x100;
    p_voice = p3 + 0x102;
    p_reg = p3 + 0x103;
    p_word = p3 + 0x104;
    p_data = p3 + 0x105;
    p_stat = p3 + 6;
    p_d8 = p3 + 0x107;
    p_dc = p3;
    p_e0 = p3 + 8;
    p_e4 = p3 + 9;
    p_e8 = p3 + 0xb;
    p_ec = p_d8;
    st_fc = 0;
    st_94 = 0;
    st_98 = 0;
    st_9c = 0;
    st_a0 = 0;
    st_a4 = 0;
    st_a8 = 0;
    st_ac = 0;
    st_b0 = 0;
    st_b4 = 0;
    gus_clear_voices();
    if (gus_detect() == 0) return 0;
    if (gus_start() == 0) return 0;
    gus_set_stereo(p2);
    gus_reset_memory();
    return 1;
}

/* --- gus_stop_voice --- */
void f45cb0(int v)
{
    unsigned char b;
    cli_();
    outp(p_voice, (unsigned char)v);
    outp(p_reg, 0x8d);
    b = inp(p_data);
    b &= 0xfb;
    outp(p_reg, 0xd);
    outp(p_data, b);
    gus_delay();
    outp(p_data, b);
    outp(p_reg, 0x80);
    b = inp(p_data);
    b = (b & 0xdc) | 3;
    outp(p_reg, 0);
    outp(p_data, b);
    gus_delay();
    outp(p_data, b);
    sti_();
}

/* --- gus_close --- */
void f45d40(void)
{
    int i = 0;
    if (g_mode > 0) {
        do {
            f45cb0(i);
            i++;
        } while (i < g_mode);
    }
    f45af0();
}

}
