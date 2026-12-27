#include <conio.h>
#include <i86.h>
#include <stdio.h>
#include <stdlib.h>
extern "C" {
/* Sound Blaster module 3: playback start, interrupt handlers, irq/dma detection. */

void cli_(void);
#pragma aux cli_ = "pushfd" "cli";
void sti_(void);
#pragma aux sti_ = "popfd";

extern int            sound_show_timing;   /* 0x186f7c */
extern unsigned short g180;                /* 0x187180 max rate   */
extern unsigned short g182;                /* 0x187182 min rate   */
extern unsigned short g184;                /* 0x187184            */
extern unsigned short g188;                /* 0x187188 auto flag  */
extern unsigned short g18a;                /* 0x18718a mixer flag */
extern unsigned short g18c;                /* 0x18718c ver major  */
extern unsigned short g18e;                /* 0x18718e ver minor  */
extern unsigned short base;                /* 0x187190 base port  */
extern unsigned short sb_dma_channel;      /* 0x187192            */
extern unsigned short sb_irq;              /* 0x187194            */
extern unsigned short sb_rate;             /* 0x187196            */
extern int            g198;                /* 0x187198            */
extern char          *sb_buffers[2];       /* 0x1871a0            */
extern volatile int   sb_int_count;        /* 0x1871a8            */

extern void          *old_int_handler;     /* 0x7dfac */
extern unsigned short old_int_seg;         /* 0x7dfb0 */
extern unsigned short sb_block_rate;       /* 0x7dfb8 */
extern int            max_block;           /* 0x7dfbc */
extern int            sb_block_size;       /* 0x7dfc0 */
extern volatile int   cur_buf;             /* 0x7dfc4 */
extern int            irq_vector_table[];  /* 0x7dfc8 */

/* interrupt entry stubs */
extern void __interrupt __far isr_single(void);   /* 0x491f8 */
extern void __interrupt __far isr_auto(void);     /* 0x49216 */
extern void __interrupt __far isr_test(void);     /* 0x49234 */

/* --- callees in other modules --- */
extern void f49260(int, int, int, int);
extern unsigned char f49310(int);
extern int  f493c0(void);
extern void f493f0(void);
extern void f49400(void);
extern void f49410(unsigned char);
extern int  f494a0(void);
extern int  f495e0(void);
extern int  f49750(int);
extern void f497a0(int);
extern void f497d0(void *, int);
extern void f49820(void *, int);
extern int  f49840(void);
extern void f49850(void);
extern int  f499a0(void);
extern void f49a00(void *, int);
extern void f4a750(int, void **, unsigned short *);
extern void f4a7a0(int, void *, int);
extern unsigned f4a960(void);
extern void f4a980(unsigned short);
extern void f4aa90(void);

int f49de0(int port, int dma, int irq);

/* end of interrupt to the controller(s) */
inline void eoi(int irq)
{
    cli_();
    if (irq < 8) {
        outp(0x20, irq + 0x60);
    } else {
        outp(0x20, 0x62);
        outp(0xa0, irq + 0x58);
    }
    sti_();
}

/* sb_start */
int f49a20(int rate, int port, int dma, int irq)
{
    unsigned short mask;

    if (irq > 7) return 0;
    if (f49de0(port, dma, irq) == 0) return 0;
    g198 = 0;
    base = port;
    sb_irq = irq;
    sb_dma_channel = dma;
    if (sb_dma_channel > 3) return 0;
    if (f495e0() == 0) return 0;
    if (f499a0() == 0) return 0;
    if (g184 ) f493c0();
    f493f0();
    if (rate < g182) rate = g182;
    else if (rate > g180) rate = g180;
    f4a750(irq_vector_table[sb_irq], &old_int_handler, &old_int_seg);
    if (!g188)
        f4a7a0(irq_vector_table[sb_irq], (void *)isr_single, FP_SEG(isr_single));
    else
        f4a7a0(irq_vector_table[sb_irq], (void *)isr_auto, FP_SEG(isr_auto));
    mask = f4a960();
    f4a980(mask & ~(1 << sb_irq));
    eoi(sb_irq);
    sb_rate = f49750(rate);
    cur_buf = 0;
    sb_block_size = (sb_rate / sb_block_rate + 1) & ~1;
    if (sb_block_size < 0x80) sb_block_size = 0x80;
    if (sb_block_size > max_block) sb_block_size = max_block;
    sb_buffers[1] = sb_buffers[0] + sb_block_size;
    if (!g188) {
        f49a00(sb_buffers[0], sb_block_size);
        f49a00(sb_buffers[1], sb_block_size);
        f497d0(sb_buffers[0], sb_block_size);
    } else {
        f49a00(sb_buffers[0], sb_block_size);
        f49a00(sb_buffers[1], sb_block_size);
        f49820(sb_buffers[0], sb_block_size * 2);
        f497a0(sb_block_size);
        f49410(0x1c);
    }
    return sb_rate;
}

/* sb_interrupt_single */
void f49c70(void)
{
    inp(base + 0xe);
    f497d0(sb_buffers[cur_buf ^ 1], sb_block_size);
    if (sound_show_timing) f49260(0, 0x3f, 0, 0);
    f49a00(sb_buffers[cur_buf], sb_block_size);
    cur_buf ^= 1;
    sb_int_count++;
    if (sound_show_timing) f49260(0, 0, 0, 0);
    eoi(sb_irq);
}

/* sb_interrupt_auto */
void f49d30(void)
{
    inp(base + 0xe);
    if (sound_show_timing) f49260(0, 0x3f, 0, 0);
    if (f49840() < (int)sb_buffers[1]) cur_buf = 1;
    else cur_buf = 0;
    f49a00(sb_buffers[cur_buf], sb_block_size);
    sb_int_count++;
    if (sound_show_timing) f49260(0, 0, 0, 0);
    eoi(sb_irq);
}

/* sb_test_irq_dma */
int f49de0(int port, int dma, int irq)
{
    int i;
    unsigned short mask;
    base = port;
    sb_dma_channel = dma;
    sb_irq = irq;
    if (f495e0() == 0) return 0;
    if (f499a0() == 0) return 0;
    f4a750(irq_vector_table[sb_irq], &old_int_handler, &old_int_seg);
    f4a7a0(irq_vector_table[sb_irq], (void *)isr_test, FP_SEG(isr_test));
    mask = f4a960();
    f4a980(mask & ~(1 << sb_irq));
    eoi(sb_irq);
    sb_int_count = 0;
    f49400();
    f49750(10000);
    f497d0(sb_buffers[0], 1000);
    for (i = 0; i < 36; i++) {
        if (sb_int_count >= 4) break;
        f4aa90();
    }
    f495e0();
    f49850();
    f4a7a0(irq_vector_table[sb_irq], old_int_handler, old_int_seg);
    f4a980(mask);
    eoi(sb_irq);
    if (sb_int_count < 4) return 0;
    return 1;
}

/* sb_block_interrupt */
int f49f60(void)
{
    if (sound_show_timing) f49260(0, 0, 0x3f, 0);
    inp(base + 0xe);
    f497d0(sb_buffers[0], 0x100);
    sb_int_count++;
    eoi(sb_irq);
    if (sound_show_timing) f49260(0, 0, 0, 0);
    return 1;
}

/* sb_read_blaster: BLASTER=A220 I5 D1 T4 */
void f4a000(int *port, int *dma, int *irq, int *type)
{
    char *p = getenv("BLASTER");
    if (p == NULL) return;
    while (*p) {
        while (*p == ' ' || *p == '\t') p++;
        switch (*p) {
        case 'A': case 'a': sscanf(p + 1, "%x", port); break;
        case 'I': case 'i': sscanf(p + 1, "%d", irq); break;
        case 'D': case 'd': sscanf(p + 1, "%d", dma); break;
        case 'T': case 't': sscanf(p + 1, "%d", type); break;
        }
        while (*p && *p != ' ' && *p != '\t') p++;
    }
}

/* sb_detect */
int f4a100(int *port, int *dma, int *irq, int quiet)
{
    int ports[] = { 0x220, 0x240, 0x260, 0x280, -1 };
    int irqs[] = { 2, 3, 5, 7, -1 };
    int dmas[] = { 0, 1, 3, -1 };
    int i, j, k;
    unsigned short mask;

    if (f499a0() == 0) return 0;
    *port = -1;
    *dma = -1;
    *irq = -1;
    if (!quiet) { printf("scanning address "); fflush(stdout); }
    i = 0;
    while (ports[i] >= 0) {
        base = ports[i];
        if (!quiet) { printf("."); fflush(stdout); }
        if (f495e0()) break;
        i++;
    }
    if (ports[i] < 0) {
        if (!quiet) printf(" failed\n");
        return 0;
    }
    if (!quiet) printf(" ok (%xh)\n", base);
    *port = base;
    if (!quiet) { printf("reading version ."); fflush(stdout); }
    if (f494a0() == 0) {
        if (!quiet) printf(" failed\n");
        return 0;
    }
    if (!quiet) printf(" ok (%d.%02d)\n", g18c, g18e);
    if (g18a) {
        if (!quiet) { printf("reading irq ....."); fflush(stdout); }
        switch (f49310(0x80) & 0xf) {
        case 1: sb_irq = *irq = 2; break;
        case 2: sb_irq = *irq = 5; break;
        case 4: sb_irq = *irq = 7; break;
        case 8: sb_irq = *irq = 10; break;
        default:
            if (!quiet) printf(" failed (card is not correctly initialised)\n");
            return 0;
        }
        if (!quiet) printf(" ok (%d)\n", sb_irq);
        if (!quiet) { printf("reading dma ....."); fflush(stdout); }
        /* the mask 0xb clears bits 5-7, so dma 5, 6 and 7 are never recognised here */
        switch (f49310(0x81) & 0xb) {
        case 1: sb_dma_channel = *dma = 0; break;
        case 2: sb_dma_channel = *dma = 1; break;
        case 8: sb_dma_channel = *dma = 3; break;
        case 0x20: sb_dma_channel = *dma = 5; break;
        case 0x40: sb_dma_channel = *dma = 6; break;
        case 0x80: sb_dma_channel = *dma = 7; break;
        default:
            if (!quiet) printf(" failed (card is not correctly initialised)\n");
            return 0;
        }
        if (!quiet) printf(" ok (%d)\n", sb_dma_channel);
        return 1;
    }
    if (!quiet) { printf("scanning irq+dma "); fflush(stdout); }
    i = 0;
    while (irqs[i] >= 0) {
        sb_irq = irqs[i];
        f4a750(irq_vector_table[sb_irq], &old_int_handler, &old_int_seg);
        f4a7a0(irq_vector_table[sb_irq], (void *)isr_test, FP_SEG(isr_test));
        mask = f4a960();
        f4a980(mask & ~(1 << sb_irq));
        j = 0;
        while (dmas[j] >= 0) {
            eoi(sb_irq);
            sb_dma_channel = dmas[j];
            if (!quiet) { printf("."); fflush(stdout); }
            sb_int_count = 0;
            f495e0();
            f49400();
            f49750(10000);
            f497d0(sb_buffers[0], 1000);
            for (k = 0; k < 18; k++) {
                if (sb_int_count >= 4) break;
                f4aa90();
            }
            f495e0();
            f49850();
            if (sb_int_count >= 4) {
                if (!quiet) printf(" ok (%d,%d)\n", sb_irq, sb_dma_channel);
                f4a7a0(irq_vector_table[sb_irq], old_int_handler, old_int_seg);
                f4a980(mask);
                eoi(sb_irq);
                *dma = sb_dma_channel;
                *irq = sb_irq;
                return 1;
            }
            j++;
        }
        f4a7a0(irq_vector_table[sb_irq], old_int_handler, old_int_seg);
        f4a980(mask);
        eoi(sb_irq);
        i++;
    }
    if (!quiet) printf(" failed\n");
    return 0;
}

}
