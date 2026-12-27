#include <conio.h>
#include <string.h>
extern "C" {
/* Sound Blaster module 2: rate/block setup, DMA control, buffers, fill callbacks, shutdown */

/* --- cli/sti helpers (house style) --- */
void cli_(void);
#pragma aux cli_ = "pushfd" "cli";
void sti_(void);
#pragma aux sti_ = "popfd";

/* --- externs: callees in other modules --- */
extern void sb_write_dsp(unsigned char);
extern void dma_program_single(int, void *, int);
extern void dma_program_auto(int, void *, int);
extern int dma_read_address(int);
extern void dma_mask_channel(int);
extern void sb_reset(void);
extern void sb_speaker_off(void);
extern void set_interrupt_vector(int, int, unsigned);
extern int pic_read_mask(void);
extern void pic_write_mask(int);
extern int alloc_dos_memory(int);
extern void *memset_(void *, int, unsigned);

/* --- globals --- */
extern unsigned short sb_dma_channel;     /* 0x187192 */
extern unsigned short sb_irq;             /* 0x187194 */
extern int old_int_handler;               /* 0x7dfac */
extern unsigned short old_int_seg;        /* 0x7dfb0 */
extern int irq_vector_table[];            /* 0x7dfc8 */
extern int sb_block_size;                 /* 0x7dfc0 */
extern int sb_dma_started;                /* 0x7dfc4 */
extern short sb_block_rate;               /* 0x7dfb8 */
extern int sb_buf0, sb_buf1;              /* 0x1871a0, 0x1871a4 */
extern void (*sb_fill_callback)(void);    /* 0x1871ac */

/* forward */
int f49900(int x);
int f49940(void);
void f49910(void);

int f49750(int rate)
{
    int tc = (0x10000 - 256000000 / rate) >> 8;
    int actual = 256000000 / (0x10000 - (tc << 8));
    sb_write_dsp(0x40);
    sb_write_dsp(tc);
    return actual;
}

void f497a0(int len)
{
    unsigned short n = len - 1;
    sb_write_dsp(0x48);
    sb_write_dsp(n);
    sb_write_dsp(n >> 8);
}

void f497d0(void *buf, int len)
{
    dma_program_single(sb_dma_channel, buf, len);
    cli_();
    sb_write_dsp(0x14);
    sb_write_dsp((unsigned char)((char)len - 1));
    sb_write_dsp((len - 1) >> 8);
    sti_();
}

void f49820(void *buf, int len)
{
    dma_program_auto(sb_dma_channel, buf, len);
}

int f49840(void)
{
    return dma_read_address(sb_dma_channel);
}

void f49850(void)
{
    sb_write_dsp(0xd0);
    dma_mask_channel(sb_dma_channel);
}

void f49870(void)
{
    int irq;
    unsigned short mask;
    sb_reset();
    sb_speaker_off();
    f49850();
    mask = pic_read_mask();
    pic_write_mask((unsigned short)(mask | (1 << sb_irq)));
    set_interrupt_vector(irq_vector_table[sb_irq], old_int_handler, old_int_seg);
    irq = sb_irq;
    cli_();
    if (irq < 8) {
        outp(0x20, irq + 0x60);
    } else {
        outp(0x20, 0x62);
        outp(0xa0, irq + 0x58);
    }
    sti_();
}

int f49900(int x)
{
    return x >> 16;
}

void f49910(void)
{
    int i = 0;
    if (sb_block_size > 0) {
        do {
            *(unsigned char *)(sb_buf0 + i) = 0x80;
            *(unsigned char *)(sb_buf1 + i) = 0x80;
            i++;
        } while (i < sb_block_size);
    }
}

int f49940(void)
{
    int ptr = alloc_dos_memory(sb_block_size * 4);
    if (ptr == 0)
        return 0;
    while (f49900(ptr) != f49900(sb_block_size * 2 + ptr - 1))
        ptr = sb_block_size + ptr;
    sb_buf0 = ptr;
    sb_buf1 = sb_block_size + ptr;
    return 1;
}

int f499a0(void)
{
    if (sb_dma_started == -1) {
        if (f49940() == 0)
            return 0;
        sb_dma_started = 0;
    }
    f49910();
    return 1;
}

void f499d0(int n)
{
    if (n < 1) n = 1;
    if (n > 0x118) n = 0x118;
    sb_block_rate = (short)n;
}

void f499f0(void (*cb)(void))
{
    sb_fill_callback = cb;
}

void f49a00(void *buf, unsigned n)
{
    if (sb_fill_callback != 0) {
        (*sb_fill_callback)();
        return;
    }
    memset_(buf, 0x80, n);
}

}
