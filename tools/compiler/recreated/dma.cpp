#include <conio.h>
extern "C" {
/* rebuilt Sound Blaster / GUS DMA programming (module: dma) */

#pragma pack(1)

/* 4-bit ADPCM-style delta step table @0x7d254 (16 signed bytes) */
extern char spl2_steps[16];

/* per-DMA-channel descriptor; stride 0x54, base @0x7d268 */
typedef struct {
    char          pad00[8];   /* 0x00 */
    unsigned int  f08;        /* 0x08 mask value */
    unsigned int  f0c;        /* 0x0c mode value */
    unsigned int  f10;        /* 0x10 page port */
    unsigned int  f14;        /* 0x14 addr/count port */
    unsigned int  f18;        /* 0x18 count port */
    unsigned int  f1c;        /* 0x1c mask port */
    unsigned int  f20;        /* 0x20 mode port */
    unsigned int  f24;        /* 0x24 clear-ff port */
    unsigned char f28;        /* 0x28 mode base */
    char          pad29[7];
    unsigned char f30;        /* 0x30 computed mode */
    char          pad31[3];
    int           f34;        /* 0x34 page value */
    unsigned int  f38;        /* 0x38 address value */
    char          pad3c[24];  /* -> 0x54 */
} dma_chan;

extern dma_chan dma_tab[];

void cli_(void);
#pragma aux cli_ = "pushfd" "cli" modify exact [];
void sti_(void);
#pragma aux sti_ = "popfd" modify exact [];

/* OUT that yields the written value (full dword) in EAX */
unsigned int outv(unsigned int port, unsigned int val);
#pragma aux outv = "out dx,al" parm [edx] [eax] value [eax] modify exact [];

/* 0x43a30 : program a DMA channel (single mode) */
unsigned int f43a30(int param_1, int param_2, int param_3)
{
    int n = param_3 - 1;
    dma_chan *c = &dma_tab[param_1];
    unsigned int r;

    cli_();
    c->f30 = c->f28;
    c->f38 = param_2;
    c->f34 = param_2 >> 0x10;
    outp(c->f1c, c->f08);
    outp(c->f20, c->f30);
    outp(c->f24, 0);
    outp(c->f14, c->f38 & 0xff);
    outp(c->f14, (c->f38 >> 8) & 0xff);
    outp(c->f10, c->f34);
    outp(c->f24, 0);
    outp(c->f18, n & 0xff);
    outp(c->f18, (n >> 8) & 0xff);
    r = outv(c->f1c, c->f0c);
    sti_();
    return r;
}

/* 0x43ab0 : program a DMA channel (auto-init mode) */
unsigned int f43ab0(int param_1, int param_2, int param_3)
{
    int n = param_3 - 1;
    dma_chan *c = &dma_tab[param_1];
    unsigned int r;

    cli_();
    c->f30 = c->f28 | 0x10;
    c->f38 = param_2;
    c->f34 = param_2 >> 0x10;
    outp(c->f1c, c->f08);
    outp(c->f20, c->f30);
    outp(c->f24, 0);
    outp(c->f14, c->f38 & 0xff);
    outp(c->f14, (c->f38 >> 8) & 0xff);
    outp(c->f10, c->f34);
    outp(c->f24, 0);
    outp(c->f18, n & 0xff);
    outp(c->f18, (n >> 8) & 0xff);
    r = outv(c->f1c, c->f0c);
    sti_();
    return r;
}

/* 0x43b30 : read current DMA transfer address */
unsigned int f43b30(int param_1)
{
    dma_chan *c = &dma_tab[param_1];
    unsigned int v;

    cli_();
    outp(c->f24, 0);
    v = inp(c->f14);
    v |= inp(c->f14) << 8;
    v |= inp(c->f10) << 0x10;
    sti_();
    return v;
}

/* 0x43b70 : write the DMA mask register for a channel */
unsigned int f43b70(int param_1)
{
    dma_chan *c = &dma_tab[param_1];
    return outv(c->f1c, c->f08);
}

/* 0x43b90 : enable (unmask) a DMA channel */
void f43b90(int ch)
{
    dma_chan *c = &dma_tab[ch];
    outp(c->f1c, c->f0c);
}

}
