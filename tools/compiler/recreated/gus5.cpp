#include <conio.h>
#include <i86.h>
extern "C" {
/* rebuilt GUS DMA transfer + interrupt handling (module gus5) */

void cli_(void);
#pragma aux cli_ = "pushfd" "cli" modify exact [];
void sti_(void);
#pragma aux sti_ = "popfd" modify exact [];
void sti_e(void);
#pragma aux sti_e = "popfd" modify exact [eax];

int in_(unsigned port);
#pragma aux in_ = "sub eax,eax" "in al,dx" parm [edx] value [eax] modify exact [eax];
void out_(unsigned port, int val);
#pragma aux out_ = "out dx,al" parm [edx][eax] modify exact [eax];
void outq_(unsigned port, unsigned char val);
#pragma aux outq_ = "out dx,al" parm [edx][al] modify exact [eax];
inline void outc_(unsigned port, unsigned char val) { outq_(port, val); }
void outr_(unsigned port, unsigned char val);
#pragma aux outr_ = "out dx,al" parm [edx][al] modify exact [];

#pragma pack(1)
typedef struct {
    unsigned char b0:1, busy:1, more:1, b3:1, pend:1;  /* 0x00: 2 busy, 4 second part to send, 0x10 set at start */
    unsigned char pad01[7];
    unsigned int f08;           /* 0x08 */
    unsigned int f0c;           /* 0x0c */
    unsigned int f10;           /* 0x10 */
    unsigned int f14;           /* 0x14 */
    unsigned int f18;           /* 0x18 */
    unsigned int f1c;           /* 0x1c */
    unsigned int f20;           /* 0x20 */
    unsigned int f24;           /* 0x24 */
    unsigned char f28;          /* 0x28 */
    unsigned char pad29[3];
    unsigned char f2c;          /* 0x2c */
    unsigned char pad2d[3];
    unsigned char f30;          /* 0x30 */
    unsigned char pad31[3];
    unsigned int f34;           /* 0x34 */
    unsigned int f38;           /* 0x38 */
    int f3c;                    /* 0x3c */
    int f40;                    /* 0x40 */
    int f44;                    /* 0x44 */
    int f48;                    /* 0x48 */
    int f4c;                    /* 0x4c */
    unsigned char f50;          /* 0x50 */
    unsigned char pad51[3];
} CHAN;

extern CHAN gch[];

typedef struct {
    unsigned char latch;        /* 0 */
    unsigned char mask;         /* 1 */
    unsigned char spec_eoi;     /* 2 */
    unsigned char ocr;          /* 3 */
    unsigned char imr;          /* 4 */
} IRQ;
extern IRQ irq_tab[];           /* 7d528 */
typedef void (__far *VECT)(void);

inline void send_eoi(int irq)
{
    outc_(irq_tab[irq].ocr, irq_tab[irq].spec_eoi);
}

extern int dma_play_chan;   /* 181774 */
extern int dma_rec_chan;    /* 181778 */
extern int irq1;            /* 18177c */
extern int irq2;            /* 181780 */
extern VECT vec1;           /* 181784 */
extern VECT vec2;           /* 18178c */
extern void (*cb_dma1)(void);   /* 181794 */
extern void (*cb_dma2)(void);   /* 181798 */
extern void (*cb_v1)(int);     /* 18179c */
extern void (*cb_v2)(int);     /* 1817a0 */
extern void (*cb_a4)(unsigned char);         /* 1817a4 */
extern void (*cb_a8)(unsigned char, unsigned char);/* 1817a8 */
extern void (*cb_ac)(void);     /* 1817ac */
extern void (*cb_b0)(void);     /* 1817b0 */
extern void (*cb_b4)(void);     /* 1817b4 */
extern unsigned p_bc;       /* 1817bc */
extern unsigned p_c0;       /* 1817c0 */
extern unsigned p_c4;       /* 1817c4 */
extern unsigned p_c8;       /* 1817c8 */
extern unsigned p_d0;       /* 1817d0 */
extern unsigned p_d4;       /* 1817d4 */
extern unsigned reg_f4;     /* 1817f4 */
extern volatile unsigned dma_state;  /* 1817fc */

extern void gus_stop_voice(int);
extern void set_interrupt_vector(unsigned, unsigned, unsigned);
extern void get_interrupt_vector(unsigned, unsigned *, unsigned *);

unsigned char f462c0(unsigned a)
{
    unsigned char b = a;
    b &= 0xc2;
    b |= 0x21;
    if (dma_play_chan >= 4) b |= 4;
    cli_();
    outc_(p_c8, 0x41);
    outr_(p_d0, b);
    sti_();
    return b;
}

unsigned char f462f0(unsigned a)
{
    unsigned char b = a;
    b &= 0x82;
    b |= 0x21;
    if (dma_rec_chan >= 4) b |= 4;
    cli_();
    outc_(p_c8, 0x49);
    outr_(p_d0, b);
    sti_();
    return b;
}

void f46320(CHAN *p, int rec)
{
    int u;
    p->more = 0;
    p->f3c = p->f40;
    p->f40 = p->f4c;
    u = p->f4c;
    out_(p->f1c, p->f08);
    outc_(p->f24, 0);
    out_(p->f14, p->f48 & 0xff);
    out_(p->f14, ((unsigned)p->f48 >> 8) & 0xff);
    out_(p->f10, p->f44);
    { unsigned _pt = p->f20; outc_(_pt, p->f30); }
    outc_(p->f24, 0);
    out_(p->f18, u & 0xff);
    out_(p->f18, (u >> 8) & 0xff);
    out_(p->f1c, p->f0c);
    if (rec != 0) {
        f462f0(p->f50);
        return;
    }
    f462c0(p->f50);
}

int f463d0(unsigned a, int mode, int c, int ch)
{
    CHAN *p;
    int cnt;
    unsigned end, eaddr, saddr, epage, spage, len;

    p = &gch[ch];
    if (p->busy) return 6;
    p->busy = 1; p->pend = 1;
    len = a;
    end = a + c - 1;
    spage = (a & 0xffff0000) >> 16;
    epage = (end & 0xffff0000) >> 16;
    if (ch >= 4) {
        len = a >> 1;
        end >>= 1;
        c >>= 1;
    }
    saddr = len & 0xffff;
    eaddr = end & 0xffff;
    if (spage != epage) {
        p->more = 1;
        p->f44 = epage;
        if (ch >= 4) {
            if (p->f44 & 1) p->f48 = 0x8000;
            else p->f48 = 0;
            eaddr &= 0x7fff;
        } else {
            p->f48 = 0;
        }
        p->f4c = eaddr;
        c = c - eaddr - 1;
    } else {
        p->more = 0;
    }
    if (mode == 3 && (p->more)) return 7;
    p->f34 = spage;
    p->f38 = saddr;
    p->f3c = 0;
    p->f40 = c;
    cnt = c - 1;
    switch (mode) {
    case 1: p->f30 = p->f2c; break;
    case 2: p->f30 = p->f28; break;
    case 3: p->f30 = p->f2c | 0x10; break;
    case 4: p->f30 = p->f28 | 0x10; break;
    }
    out_(p->f1c, p->f08);
    outc_(p->f20, p->f30);
    outc_(p->f24, 0);
    out_(p->f14, p->f38 & 0xff);
    out_(p->f14, (p->f38 >> 8) & 0xff);
    out_(p->f10, p->f34);
    outc_(p->f24, 0);
    out_(p->f18, cnt & 0xff);
    out_(p->f18, ((unsigned)cnt >> 8) & 0xff);
    out_(p->f1c, p->f0c);
    return 1;
}

void f46550(int vec, VECT h)
{
    set_interrupt_vector(vec, FP_OFF(h), FP_SEG(h));
}

VECT f46570(int vec)
{
    unsigned v[2];
    get_interrupt_vector(vec, &v[0], &v[1]);
    return (VECT)MK_FP(v[1], v[0]);
}

void f46590(int p1, int p2)
{
    if (p1 != 0) {
        if (p1 > 7) f46550(irq1, vec1);
        else f46550(irq1, vec1);
    }
    if (p1 != p2 && p2 != 0) {
        if (p2 > 7) f46550(irq2, vec2);
        else f46550(irq2, vec2);
    }
}

void f465e0(int p1, int p2)
{
    int b;
    if (p1 != 0) {
        b = in_(irq_tab[irq1].imr);
        outc_(irq_tab[irq1].imr, b & irq_tab[irq1].mask);
        send_eoi(irq1);
    }
    if (p2 != p1 && p2 != 0) {
        b = in_(irq_tab[irq2].imr);
        outc_(irq_tab[irq2].imr, b & irq_tab[irq2].mask);
        send_eoi(irq2);
    }
    if (p2 > 7 || p1 > 7) {
        b = in_(irq_tab[2].imr);
        outc_(irq_tab[2].imr, b & irq_tab[2].mask);
        send_eoi(2);
    }
}

void f46700(int p1, int p2)
{
    unsigned char b;
    if (p1 != 2 && p1 != 0) {
        b = in_(irq_tab[p1].imr);
        b |= ~irq_tab[p1].mask;
        outc_(irq_tab[p1].imr, b);
    }
    if (p2 != 2 && p2 != 0) {
        b = in_(irq_tab[p2].imr);
        b |= ~irq_tab[p2].mask;
        outc_(irq_tab[p2].imr, b);
    }
}

void f46770(void)
{
    unsigned char b;
    CHAN *p;

    cli_();
    outc_(p_c8, 0x41);
    b = in_(p_d0);
    sti_e();
    if (b & 0x40) {
        p = &gch[dma_play_chan];
        if (p->more) {
            f46320(p, 0);
        } else {
            p->busy = 0;
            dma_state &= ~2;
            p->f3c += p->f40;
            if (cb_dma1 != 0) (*cb_dma1)();
        }
    }
    cli_();
    outc_(p_c8, 0x49);
    b = in_(p_d0);
    sti_e();
    if (b & 0x40) {
        p = &gch[dma_rec_chan];
        if (p->more) {
            f46320(p, 1);
        } else {
            p->busy = 0;
            dma_state &= ~4;
            p->f3c += p->f40;
            if (cb_dma2 != 0) (*cb_dma2)();
        }
    }
}

void f46850(void)
{
    unsigned char src, ctl, vol;
    int voice;
    unsigned bit;
    unsigned wave_done = 0, vol_done = 0;

    for (;;) {
        cli_();
        outc_(p_c8, 0x8f);
        src = in_(p_d0);
        sti_e();
        voice = src & 0x1f;
        src &= 0xc0;
        if (src == 0xc0) break;
        bit = 1 << voice;
        if (!(src & 0x80)) {
            if (!(wave_done & bit)) {
                wave_done |= bit;
                outc_(p_c4, voice);
                outc_(p_c8, 0x80);
                ctl = in_(p_d0);
                outc_(p_c8, 0x8d);
                vol = in_(p_d0);
                if (!(ctl & 8) && !(vol & 4)) gus_stop_voice(voice);
                if (cb_v1 != 0) (*cb_v1)(voice);
            }
        }
        if (!(src & 0x40)) {
            if (!(vol_done & bit)) {
                vol_done |= bit;
                outc_(p_c4, voice);
                outc_(p_c8, 0x8d);
                vol = in_(p_d0);
                if (!(vol & 8)) gus_stop_voice(voice);
                if (cb_v2 != 0) (*cb_v2)(voice);
            }
        }
    }
}

void f46980(void)
{
    unsigned char b;
    int v, w;

    while ((b = in_(p_d4)) != 0) {
        if (b & 0x80) f46770();
        if (b & 3) {
            v = in_(p_c0);
            if ((b & 1) && cb_a4 != 0) (*cb_a4)(v);
            if (b & 2) {
                w = in_(p_bc);
                if (cb_a8 != 0) (*cb_a8)(v, w);
            }
        }
        if (b & 4) {
            cli_();
            outc_(p_c8, 0x45);
            out_(p_d0, reg_f4 & ~4);
            outc_(p_c8, 0x45);
            out_(p_d0, reg_f4);
            if (cb_ac != 0) (*cb_ac)();
            sti_e();
        }
        if (b & 8) {
            cli_();
            outc_(p_c8, 0x45);
            out_(p_d0, reg_f4 & ~8);
            outc_(p_c8, 0x45);
            out_(p_d0, reg_f4);
            if (cb_b0 != 0) (*cb_b0)();
            sti_e();
        }
        if (b & 0x60) f46850();
    }
    if (cb_b4 != 0) (*cb_b4)();
}

void f46ad0(void)
{
    int irq = irq1;
    send_eoi(irq);
    if (irq > 7) outc_(0x20, 0x20);
    f46980();
}

void f46b10(void)
{
    int irq = irq2;
    send_eoi(irq);
    if (irq > 7) outc_(0x20, 0x20);
    f46980();
}

extern void LAB_44e38(void);
extern void LAB_44e55(void);

void f46b50(int p1, int p2)
{
    int old = p1;
    if (p1 != 0) {
        if (p1 > 7) p1 += 0x68;
        else p1 += 8;
        vec1 = f46570(p1);
        f46550(p1, (VECT)LAB_44e38);
    }
    if (p2 != 0 && p2 != old) {
        if (p2 > 7) p2 += 0x68;
        else p2 += 8;
        vec2 = f46570(p2);
        f46550(p2, (VECT)LAB_44e55);
    }
}

void f46be0(void)
{
    dma_state = dma_state & 0xfffffff7;
    while ((dma_state & 2) != 0) ;
}

}
