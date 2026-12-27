#include <conio.h>
#include <stdio.h>
#include <i86.h>
#include <string.h>
extern unsigned short stat; extern unsigned char last; extern void info(void);
int f43590(void)
{
    int n = 0;
    do { info(); n++; } while (stat == 0x8102 && n < 500);
    if (n == 500) return 0;
    if (last > 30) last = 35;
    return 1;
}
extern signed char peek(int); extern void poke(int, unsigned char);
void f46e90(int a, int e)
{
    int i, n = 128;
    if (e - a < n) n = e - a;
    for (i = 0; i < n; i++) poke(a + i, (unsigned char)(peek(a + i) * i / n));
}
void f46ee0(int a, int e)
{
    int i, n = 128;
    if (e - a < n) n = e - a;
    for (i = 0; i < n; i++) poke(e - 1 - i, (unsigned char)(peek(e - 1 - i) * i / n));
}
typedef struct { unsigned char vol, b1, b2, b3; int pos, step; void *s[2]; int x[2]; } V;
typedef struct { int n, rate, tick; V v[32]; } M;
extern void vclear(M *, int);
void f442a0(M *m) { int i; m->tick = 0; for (i = 0; i < m->n; i++) vclear(m, i); }
void f442d0(M *m, int c, int p)
{
    if (c < 0 || c >= m->n) return;
    if (p < 113) p = 113; else if (p > 856) p = 856;
    m->v[c].step = ((0x36a040 / p) << 15) / m->rate;
}
void f44330(M *m, int c, int v)
{
    if (c < 0 || c >= m->n) return;
    if (v < 0) v = 0; else if (v > 64) v = 64;
    m->v[c].vol = v;
}
extern unsigned short base, dport, cnt;
void f49290(unsigned short n) { while (n--) { inp(dport); cnt++; } }
extern int beeps; typedef struct { int a, b, c, d, e, vol, z; } BV; extern BV bv[];
void f477c0(int c, int v)
{
    if (c < 0 || c >= beeps) return;
    if (v < 0) v = 0; else if (v > 64) v = 64;
    bv[c].vol = v; bv[c].z = 0;
}
int f435e0(int n)
{
    union REGS r;
    r.x.eax = 0x100; r.x.ebx = (n + 15) >> 4;
    int386(0x31, &r, &r);
    if (r.x.cflag) return 0;
    return (r.x.eax & 0xffff) << 4;
}
extern void work(void); extern int zz[], qq[];
void loop1(void) { int i; for (i = 0; i < 384; i++) zz[i * 4] = 0; }
void loop2(void) { int i; for (i = 0; i < 512; i++) zz[i] = qq[i]; }
void local1(char *p) { char b[16]; int i; for (i = 0; i < 16; i++) b[i] = p[i]; outp(1, b[p[0]]); _fmemcpy(p, b, 9); }
