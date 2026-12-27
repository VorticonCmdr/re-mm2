#include <conio.h>
extern "C" {

/* 28-byte PC-speaker voice (base 0x1838e4) */
typedef struct {
    int period;      /* +0  */
    int *cur;    /* +4  */
    int *start;  /* +8  */
    int *end;    /* +0xc */
    int step;        /* +0x10 */
    int vol;         /* +0x14 */
    int z;           /* +0x18 */
} VOICE;

/* 16-byte beep sample slot (base 0x1820e4) */
typedef struct {
    int *data;   /* +0  */
    int *loop;   /* +4  */
    int *end;    /* +8  */
    int flags;       /* +0xc */
} SAMP;

/* 0x34-byte BEEP chunk header read from file */
typedef struct {
    char magic[8];   /* +0    */
    char name[32];   /* +8    */
    int flags;       /* +0x28 */
    unsigned count;  /* +0x2c */
    int loopoff;     /* +0x30 */
} BEEPHDR;

extern int beeps;              /* 0x1820e0 */
extern SAMP samp[];            /* 0x1820e4 */
extern VOICE voice[];          /* 0x1838e4 */
extern int d183954;            /* 0x183954 */
extern int d7df40;             /* 0x7df40  */
extern int silence;            /* 0x7df44  */
extern int sysname;            /* 0x7df48  */
extern char beep_magic[];      /* 0x7eff4  */
extern char beep_tag[];        /* 0x7eff9  */

unsigned char f479e0(void);
extern void beep_set_volume(int c, int v);
extern void beep_set_period(int c, int p);
extern unsigned timer_divisor(int hz);
extern void speaker_off(void);
extern void speaker_on(void);
extern void speaker_set_frequency(int hz);
extern void beep_clear_voice(VOICE *v);
extern void timer_open(void);
extern void timer_close(void);
extern void timer_add_task(int (*fn)(void));
extern unsigned fread_(void *p, unsigned sz, unsigned n, void *f);
extern int strncmp_(char *a, char *b, unsigned n);
extern int sound_add_sample_name(char *name);
extern int sound_pool_alloc(void *tag, unsigned sz);

void f476e0(VOICE *v)
{
    v->period = 600;
    v->start = &silence;
    v->cur = v->start;
    v->end = &sysname;
    v->z = 0;
    v->vol = v->z;
}

void f47710(int c, int sample, int vol, int period)
{
    VOICE *vp;
    SAMP *sp;
    if (c >= 0 && c < beeps && sample >= 0 && sample <= 0x180) {
        beep_set_volume(c, vol);
        beep_set_period(c, period);
        vp = &voice[c];
        if (sample != 0 && samp[sample - 1].data != 0) {
            sp = &samp[sample] - 1;
            vp->cur = sp->data;
            vp->start = sp->loop;
            vp->end = sp->end;
            vp->step = sp->flags;
            return;
        }
        vp->start = &silence;
        vp->cur = vp->start;
        vp->end = &sysname;
        vp->step = 0x10000;
    }
}

void f477c0(int c, int v)
{
    if (c >= 0 && c < beeps) {
        if (v < 0) v = 0;
        else if (v > 0x40) v = 0x40;
        voice[c].vol = v;
        voice[c].z = 0;
    }
}

void f47800(int c, int p)
{
    if (c >= 0 && c < beeps)
        voice[c].period = 0x36a040 / p;
}

/* defined before its caller f47840: the optimizer moves f47840 in front of it */
void f47850(unsigned short divisor)
{
    outp(0x43, 0xb6);
    outp(0x42, divisor);
    outp(0x42, divisor >> 8);
}

void f47840(int hz)
{
    if (hz > 0)
        f47850(timer_divisor(hz));
}

unsigned char f47870(void)
{
    unsigned char v;
    v = inp(0x61) | 3;
    outp(0x61, v);
    return v;
}

void f47880(VOICE *v)
{
    if (*v->cur == (int)0x80000000 || v->vol + v->z < 0x40) {
        speaker_off();
        v->z += v->vol;
    } else {
        speaker_on();
        speaker_set_frequency(*v->cur * (v->period * v->step >> 16) >> 16);
        v->z += v->vol - 0x40;
    }
    v->cur += beeps;
    if (v->cur >= v->end)
        v->cur = v->start + (v->cur - v->end) % (v->end - v->start);
}

int f47930(void)   /* beep_tick: timer task, one voice per tick */
{
    f47880(&voice[d183954]);
    d183954 = (d183954 + 1) % beeps;
    return timer_divisor(200) & 0xffff;
}

int f47980(int n)
{
    VOICE *p;
    int i;
    beeps = n;
    d183954 = 0;
    i = 0;
    if (n > 0) {
        p = voice;
        do {
            beep_clear_voice(p);
            p++;
            i++;
        } while (i < beeps);
    }
    timer_open();
    timer_add_task(f47930);
    return 1;
}

unsigned char f479d0(void)
{
    timer_close();
    return f479e0();
}

unsigned char f479e0(void)
{
    unsigned char v;
    v = inp(0x61) & 0xfe;
    outp(0x61, v);
    return v;
}

int f479f0(void *file)
{
    int i;
    BEEPHDR h;

    if (d7df40) {
        for (i = 0; i < 0x180; i++) samp[i].data = 0;
        d7df40 = 0;
    }
    if (fread_(&h, sizeof h, 1, file) != 1) return -3;
    if (strncmp_(h.magic, beep_magic, 4) != 0) return -3;
    i = sound_add_sample_name(h.name);
    if (i < 0) return i;
    if (samp[i].data == 0) {
        int *data = (int *)sound_pool_alloc(beep_tag, h.count * 4);
        if (data == 0) return 0;
        samp[i].data = data;
        samp[i].loop = samp[i].data + h.loopoff;
        samp[i].end = samp[i].data + h.count;
        samp[i].flags = h.flags;
        fread_(samp[i].data, 4, h.count, file);
    }
    return 0;
}

void f47b10(void)
{
    VOICE *p;
    int i = 0;
    if (beeps > 0) {
        p = voice;
        do {
            beep_clear_voice(p);
            p++;
            i++;
        } while (i < beeps);
    }
    i = 0;
    do {
        *(int *)((char *)samp + i) = 0;
        i += 0x10;
    } while (i != 0x1800);
}

}
