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

/* 0x439d0 : 4-bit delta decoder */
void f439d0(int param_1, unsigned char *param_2, int param_3, char *param_4)
{
    int i;

    i = 0;
    if (0 < param_3) {
        do {
            *param_4 += spl2_steps[*param_2 & 0xf];
            *(char *)(param_1 + i++) = *param_4;
            if (i >= param_3) {
                return;
            }
            *param_4 += spl2_steps[(int)(unsigned)*param_2 >> 4];
            *(char *)(param_1 + i++) = *param_4;
            param_2 = param_2 + 1;
        } while (i < param_3);
    }
    return;
}

}
