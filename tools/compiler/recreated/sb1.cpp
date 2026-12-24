#include <conio.h>
extern "C" {

/* Sound Blaster low-level DSP/mixer I/O (library module, -4r -s -oilt -oo) */

extern unsigned short base;      /* 0x187190  SB base port                 */
extern unsigned short g180;      /* 0x187180  max rate                     */
extern unsigned short g182;      /* 0x187182  min rate                     */
extern unsigned short g184;      /* 0x187184                               */
extern unsigned short g186;      /* 0x187186  stereo capable               */
extern unsigned short g188;      /* 0x187188                               */
extern unsigned short g18a;      /* 0x18718a                               */
extern unsigned short g18c;      /* 0x18718c  dsp major                    */
extern unsigned short g18e;      /* 0x18718e  dsp minor                    */
extern unsigned short dport;     /* 0x18719c  delay poll port              */
extern unsigned short dcnt;      /* 0x18719e  delay counter                */

void f49290(unsigned n);
unsigned char f492d0(void);
unsigned char f49310(unsigned reg);
void f49340(unsigned reg, unsigned char val);
unsigned char f49410(unsigned char val);
int f494a0(void);

unsigned char f49260(unsigned a, unsigned b, unsigned c, unsigned d)
{
    outp(0x3c8, (unsigned char)a);
    outp(0x3c9, (unsigned char)b);
    outp(0x3c9, (unsigned char)c);
    outp(0x3c9, (unsigned char)d);
    return (unsigned char)d;
}

void f49290(unsigned n)
{
    unsigned short c = (unsigned short)n;
    while (--c != (unsigned short)-1) {
        (void)inp(dport);
        dcnt++;
    }
}

unsigned char f49410(unsigned char val)
{
    while (inp(base + 0xc) & 0x80)
        f49290(1);
    outp(base + 0xc, val);
    return val;
}

unsigned char f492d0(void)
{
    while ((inp(base + 0xe) & 0x80) == 0)
        f49290(1);
    return inp(base + 0xa);
}

unsigned char f49310(unsigned reg)
{
    outp(base + 4, (unsigned char)reg);
    f49290(10);
    return inp(base + 5);
}

void f49340(unsigned reg, unsigned char val)
{
    outp(base + 4, (unsigned char)reg);
    f49290(10);
    outp(base + 5, val);
    f49290(0x1e);
}

int f49380(void)
{
    if (!g186)
        return 0;
    f49340(0xe, (unsigned char)((f49310(0xe) & 0xfd) | 2));
    return 1;
}

int f493c0(void)
{
    if (!g186) return 0;
    f49340(0xe, (unsigned char)(f49310(0xe) & 0xfd));
    return 1;
}

unsigned char f493f0(void)
{
    return f49410(0xd1);
}

unsigned char f49400(void)
{
    return f49410(0xd3);
}


int f49440(int on)
{
    unsigned char v;
    if (!g186)
        return 0;
    if (on)
        v = (unsigned char)(f49310(0xe) & 0xdf);
    else
        v = (unsigned char)(f49310(0xe) | 0x20);
    f49340(0xe, v);
    return 1;
}

int f494a0(void)
{
    f49410(0xe1);
    f49290(100);
    g18c = f492d0() & 0xff;
    g18e = f492d0() & 0xff;
    switch (g18c) {
    case 0:
        return 0;
    case 1:
        g186 = 0; g184 = 0; g18a = 0; g188 = 0; g182 = 4000; g180 = 22000;
        break;
    default:
        g186 = 0; g184 = 0; g18a = 0; g188 = 1; g182 = 4000; g180 = 22000;
        return 1;
    case 3:
        g186 = 1; g184 = 1; g18a = 0; g188 = 1; g182 = 4000; g180 = 22000;
        return 1;
    case 4:
        g186 = 1; g184 = 1; g18a = 1; g188 = 1; g182 = 5000; g180 = 0xac44;
    }
    return 1;
}

int f495e0(void)
{
    int i;
    f49290(100);
    outp(base + 6, 1);
    f49290(100);
    outp(base + 6, 0);
    i = 0;
    while (1) {
        f49290(100);
        if ((inp(base + 0xe) & 0x80) != 0 && (inp(base + 0xa) & 0xff) == 0xaa)
            return f494a0();
        i++;
        if (i >= 100)
            return 0;
    }
}

/* set volumes; its switch table is at 0x49664, between f495e0 and this function */
int f49680(int ch, int left, int right)
{
    int v, l, r;
    if (!g186)
        return 0;
    if (left < 0) left = 0;
    if (left > 0x100) left = 0x100;
    if (right < 0) right = 0;
    if (right > 0x100) right = 0x100;
    l = left * 15 / 256; r = right * 15 / 256; v = (l << 4) | r;
    switch (ch) {
    case 0: f49340(0x22, v); break;
    case 1: f49340(0x04, v); break;
    case 2: f49340(0x26, v); break;
    case 3: f49340(0x2e, v); break;
    case 5: f49340(0x28, v);
    default: return 0;
    }
    return 1;
}

}
