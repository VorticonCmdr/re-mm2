#include <conio.h>
#include <i86.h>
extern "C" {

extern int int386_(int, void *, void *);
#pragma aux int386_ parm [eax edx ebx] modify exact [eax];
extern int int386x_(int, void *, void *, void *);
#pragma aux int386x_ parm [eax edx ebx ecx] modify exact [eax];

int f4a8b0(int);
int f4a900(int);

void cli_(void);
#pragma aux cli_ = "pushfd" "cli" modify exact [];
void sti_(void);
#pragma aux sti_ = "popfd" modify exact [];

/* get_interrupt_vector @0x4a750 */
void f4a750(int vec, unsigned *ofs, unsigned short *seg)
{
    union REGS r;
    struct SREGS s;
    r.x.eax = vec + 0x3500;
    s.es = 0;
    s.ds = 0;
    int386x_(0x21, &r, &r, &s);
    *seg = (short)s.es;
    *ofs = r.x.ebx;
}

/* set_interrupt_vector @0x4a7a0 */
void f4a7a0(int vec, unsigned ofs, unsigned short seg)
{
    union REGS r;
    struct SREGS s;
    r.x.eax = vec + 0x2500;
    r.x.edx = ofs;
    s.ds = seg;
    s.es = 0;
    int386x_(0x21, &r, &r, &s);
}

/* get_real_mode_vector @0x4a7e0, DPMI 200h */
void f4a7e0(int vec, unsigned short *ofs, unsigned short *seg)
{
    union REGS r;
    r.x.eax = 0x200;
    r.h.bl = vec;
    int386_(0x31, &r, &r);
    *seg = r.x.ecx;
    *ofs = r.x.edx;
}

/* set_real_mode_vector @0x4a820, DPMI 201h */
void f4a820(int vec, unsigned short ofs, unsigned short seg)
{
    union REGS r;
    r.x.eax = 0x201;
    r.h.bl = vec;
    r.x.ecx = seg;
    r.x.edx = ofs;
    int386_(0x31, &r, &r);
}

/* lock_memory @0x4a860 */
int f4a860(int lin, int len)
{
    union REGS r;
    int l = lin;
    r.w.ax = 0x600;
    r.w.bx = l >> 16;
    r.w.cx = l;
    r.w.si = len >> 16;
    r.w.di = len;
    int386_(0x31, &r, &r);
    return r.x.cflag == 0;
}

/* alloc_dos_memory @0x4a8b0 */
int f4a8b0(int size)
{
    union REGS r;
    r.x.eax = 0x100;
    r.x.ebx = (size + 15) >> 4;
    int386_(0x31, &r, &r);
    if (r.x.cflag) return 0;
    return (r.x.eax & 0xffff) << 4;
}

/* shift_right_16_b @0x4a900 */
int f4a900(int x)
{
    return x >> 16;
}

/* alloc_dma_buffer @0x4a910 */
int f4a910(int size, int align)
{
    int p;
    size = (size + align - 1) & -align;
    p = f4a8b0(size * 2 + align - 1);
    if (p == 0) return 0;
    p = (p + align - 1) & -align;
    if (f4a900(p) != f4a900(p + size - 1)) p += size;
    return p;
}

/* pic_read_mask @0x4a960 */
unsigned short f4a960(void)
{
    unsigned a = inp(0xa1);
    return (a << 8) | inp(0x21);
}

/* pic_write_mask @0x4a980 */
void f4a980(unsigned param_1)
{
    outp(0xa1, (unsigned short)param_1 >> 8);
    outp(0x21, param_1);
}

/* timer_divisor @0x4a9a0 */
unsigned f4a9a0(unsigned param_1)
{
    unsigned uVar1 = 0x1234dc / param_1;
    if (uVar1 == 0) uVar1 = 1;
    if (uVar1 >= 0x10000) uVar1 = 0;
    return uVar1;
}

/* timer_rate @0x4a9d0: Hz for a divisor, 0 stands for 65536 */
int f4a9d0(int div)
{
    int n;
    div &= 0xffff;
    if (div == 0) n = 0x10000;
    else n = div;
    return 0x1234dc / n;
}

/* timer_set_divisor @0x4aa00 */
void f4aa00(unsigned param_1)
{
    cli_();
    outp(0x43, 0x34);
    outp(0x40, param_1);
    outp(0x40, (unsigned short)param_1 >> 8);
    sti_();
}

/* timer_set_rate_b @0x4aa30: returns the rate really set */
int f4aa30(unsigned rate)
{
    unsigned d = (unsigned short)f4a9a0(rate);
    f4aa00(d);
    return f4a9d0(d);
}

/* cmos_seconds @0x4aa50: BCD, read again while the clock is updating */
int f4aa50(void)
{
    unsigned short s;
    for (;;) {
        cli_();
        outp(0x70, 0);
        s = inp(0x71) & 0xff;
        outp(0x70, 10);
        if ((inp(0x71) & 0x80) == 0) break;
        sti_();
    }
    sti_();
    return s;
}

/* timer_wait_tick @0x4aa90 */
void f4aa90(void)
{
    unsigned t = *(volatile unsigned *)0x46c;
    while (*(volatile unsigned *)0x46c == t) ;
}

}
