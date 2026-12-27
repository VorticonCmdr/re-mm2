#include <conio.h>
extern "C" {

/* software sample mixer */

typedef struct {
    unsigned char vol, seg, x2, x3;
    int pos, step;
    char *start[2];
    char *end[2];
} V;                                 /* 0x1c bytes */

typedef struct {
    char *start[3];
    char *end[3];
} S;                                 /* sample header, 0x18 bytes, data behind it */

typedef struct {
    int n, rate, tick;
    V v[32];
} M;

extern S *mixer_samples[384];   /* 0x17f4c4 */
extern char silence[0x400];        /* 0x17fac4 */
extern char DAT_7ee6c[];           /* 0x7ee6c */
extern char DAT_7ee71[];           /* 0x7ee71 */
extern char DAT_7ee76[];           /* 0x7ee76 */
extern int sound_show_timing;      /* 0x186f7c */

extern void mixer_clear_voice(M *m, int c);
extern void mixer_set_period(M *m, int c, int p);
extern void mixer_set_volume(M *m, int c, int v);
extern void mixer_start_voice(M *m, int c, S *sample, int len, int vol, int period);
extern void mix_voice_first(char *src, char *dst, int pos, int step, char *table, int count);
extern void mix_voice_add(char *src, char *dst, int pos, int step, char *table, int count);
extern void mixer_advance_voice(V *v, int n);
extern unsigned char mixer_set_border_colour(int a, int b, int c, int d);
extern double pow_(double x, double y);
extern unsigned fread_(void *p, unsigned sz, unsigned n, void *f);
extern int strncmp_(char *a, char *b, unsigned n);
extern int sound_add_sample_name(char *name);
extern void *sound_pool_alloc(char *tag, unsigned sz);
extern void sound_unpack_spl2(char *dst, char *src, int n, char *flag);
extern void mixer_extend_loop(char *src, char *dst, int n, int count);

/* 0x44180 mixer_sample_ms: how long a sample lasts at this period, in ms */
int f44180(int s, int period)
{
    int rate;
    if (s == 0)
        return 0;
    if (s < 1 || s > 0x180)
        return -1;
    if (period < 113)
        period = 113;
    else if (period > 856)
        period = 856;
    rate = 0x36a040 / period;
    if (mixer_samples[s - 1] == 0)
        return -1;
    return (mixer_samples[s - 1]->end[0] - mixer_samples[s - 1]->start[0]) * 1000 / rate;
}

/* 0x44210 mixer_set_border_colour */
unsigned char f44210(int a, int b, int c, int d)
{
    outp(0x3c8, a);
    outp(0x3c9, b);
    outp(0x3c9, c);
    outp(0x3c9, d);
    return d;
}

/* 0x44240 mixer_clear_voice */
void f44240(M *m, int c)
{
    V *v;
    int i;
    if (c < 0 || c >= m->n)
        return;
    v = &m->v[c];
    v->vol = 0;
    v->seg = 0;
    v->pos = 0;
    v->step = 0;
    for (i = 0; i < 2; i++) {
        v->start[i] = silence;
        v->end[i] = silence + 1;
    }
}

/* 0x442a0 mixer_init */
void f442a0(M *m)
{
    int i;
    m->tick = 0;
    for (i = 0; i < m->n; i++)
        mixer_clear_voice(m, i);
}

/* 0x442d0 mixer_set_period */
void f442d0(M *m, int c, int period)
{
    if (c < 0 || c >= m->n)
        return;
    if (period < 113)
        period = 113;
    else if (period > 856)
        period = 856;
    m->v[c].step = ((0x36a040 / period) << 15) / m->rate;
}

/* 0x44330 mixer_set_volume */
void f44330(M *m, int c, int vol)
{
    if (c < 0 || c >= m->n)
        return;
    if (vol < 0)
        vol = 0;
    else if (vol > 64)
        vol = 64;
    m->v[c].vol = vol;
}

/* 0x44360 mixer_change_sample */
void f44360(M *m, int c, int s, int len, int vol)
{
    V *v;
    int i;
    if (c < 0 || c >= m->n || s < 0 || s > 0x180)
        return;
    s--;
    v = &m->v[c];
    if (s < 0 || mixer_samples[s] == 0) {
        v->vol = v->seg = v->step = v->pos = 0;
        for (i = 1; i < 2; i++) {
            v->start[i] = silence;
            v->end[i] = silence + 1;
        }
    } else {
        for (i = 1; i < 2; i++) {
            v->start[i] = mixer_samples[s]->start[i];
            v->end[i] = mixer_samples[s]->end[i];
        }
    }
}

/* 0x44400 mixer_start_voice */
void f44400(M *m, int c, S *sample, int len, int vol, int period)
{
    V *v;
    int i;
    if (c < 0 || c >= m->n)
        return;
    v = m->v + c;
    if (!sample) {
        v->vol = v->seg = v->step = v->pos = 0;
        for (i = 0; i < 2; i++) {
            v->start[i] = silence;
            v->end[i] = silence + 1;
        }
    } else {
        mixer_set_volume(m, c, vol);
        mixer_set_period(m, c, period);
        if (sample->end[0] - sample->start[0] < len)
            len = sample->end[0] - sample->start[0];
        for (i = 0; i < 2; i++) {
            v->start[i] = sample->start[i];
            v->end[i] = sample->end[i];
        }
        v->pos = len << 15;
        v->seg = 0;
    }
}

/* 0x444d0 mixer_play_sample */
void f444d0(M *m, int c, int s, int len, int vol, int period)
{
    if (c >= 0 && c < m->n && s >= 0 && s <= 0x180) {
        if (s != 0)
            mixer_start_voice(m, c, mixer_samples[s - 1], len, vol, period);
        else
            mixer_start_voice(m, c, 0, len, vol, period);
    }
}

/* 0x44520 mixer_make_volume_table */
void f44520(char (*table)[256], int voices)
{
    int level, i;
    float f;
    for (level = 0; level <= 64; level += 2) {
        f = pow_(level / 64.0f, (float)0.6);
        for (i = 0; i < 256; i++) {
            table[level / 2][i] = ((float)((signed char)i * f) + 128) / voices;
        }
    }
}
/* 0x445f0 mixer_init_silence: no caller in the game */
void f445f0(void)
{
    int i;
    for (i = 0; i < 0x400; i++)
        silence[i] = 0x80;
}

/* 0x44610 mixer_advance_voice */
void f44610(int param_1, int param_2)
{
    int iVar1;
    unsigned uVar2;
    unsigned seg;
    int step;
    seg = *(unsigned char *)(param_1 + 1);
    uVar2 = *(int *)(param_1 + 4);
    step = *(int *)(param_1 + 8);
    uVar2 = uVar2 + step * param_2;
    iVar1 = (uVar2 >> 0xf) -
            (*(int *)(param_1 + 0x14 + seg * 4) -
             *(int *)(param_1 + 0xc + seg * 4));
    if (iVar1 >= 0) {
        seg = 1;
        uVar2 = (uVar2 & 0x7fff) +
                (iVar1 % (*(int *)(param_1 + 0x14 + seg * 4) -
                          *(int *)(param_1 + 0xc + seg * 4))) * 0x8000;
    }
    *(unsigned char *)(param_1 + 1) = (unsigned char)seg;
    *(unsigned *)(param_1 + 4) = uVar2;
}

/* 0x44680 mixer_fill_buffer */
void f44680(M *m, char *dst, int count, int (*fn)(void), char *table)
{
    int left = count;
    int n, i;
    V *v;
    while (left > 0) {
        if (m->tick <= 0) {
            if (fn)
                m->tick += fn();
            else
                m->tick += 0x51e;
        }
        n = m->rate * m->tick >> 16;
        if (n == 0)
            n = 1;
        if (n > left)
            n = left;
        for (i = 0; i < m->n; i++) {
            v = &m->v[i];
            if (i == 0)
                mix_voice_first(v->start[v->seg], dst, v->pos, v->step, table + (v->vol >> 1) * 256, n);
            else
                mix_voice_add(v->start[v->seg], dst, v->pos, v->step, table + (v->vol >> 1) * 256, n);
            mixer_advance_voice(v, n);
        }
        left -= n;
        m->tick -= (n << 16) / m->rate;
        dst += n;
    }
}

/* 0x447a0 mixer_extend_loop */
void f447a0(int param_1, unsigned char *param_2, int param_3, int param_4)
{
    int b = param_1;
    int iVar2 = 0;
    /* Falls off the end: Watcom leaves the modulo idiv's quotient byproduct
       (iVar2 / param_3) in EAX as the return value. */
    if (param_4 > 0) {
        unsigned char *puVar1 = param_2;
        do {
            *puVar1++ = *(unsigned char *)(b + iVar2 % param_3);
            iVar2 = iVar2 + 1;
        } while (iVar2 < param_4);
    }
}

typedef struct { char magic[8]; char name[32]; int loop; int count; } HDR;
/* 0x447e0 sound_load_sample_mixer */
int f447e0(void *file, int packed)
{
    HDR hdr;
    int count;
    char *data;
    int idx;
    int loop;
    S *s;
    char flag;
    int n;

    if (sound_show_timing)
        mixer_set_border_colour(0, 0x3f, 0x3f, 0);
    if (fread_(&hdr, 0x30, 1, file) != 1)
        return -3;
    if (strncmp_(hdr.magic, DAT_7ee6c, 4) != 0 && strncmp_(hdr.magic, DAT_7ee71, 4) != 0)
        return -3;
    idx = sound_add_sample_name(hdr.name);
    if (idx < 0)
        return idx;
    if (mixer_samples[idx] == 0) {
        loop = hdr.loop;
        count = hdr.count;
        s = (S *)sound_pool_alloc(DAT_7ee76, count + 0x418);
        if (s == 0)
            return -4;
        data = (char *)(s + 1);
        if (packed) {
            flag = 0;
            n = (count + 1) / 2;
            if (fread_(data + n, n, 1, file) != 1)
                return -3;
            sound_unpack_spl2(data, data + n, count, &flag);
        } else {
            if (fread_(data, count, 1, file) != 1)
                return -3;
        }
        if (loop == count) {
            mixer_extend_loop(data, data + count, 1, 0x400);
            s->start[0] = data;
            s->end[0] = data + count;
            s->start[1] = data + count;
            s->end[1] = data + count + 1;
        } else {
            mixer_extend_loop(data + loop, data + count, count - loop, 0x400);
            s->start[0] = data;
            s->end[0] = data + count;
            s->start[1] = data + loop;
            s->end[1] = data + count;
        }
        mixer_samples[idx] = s;
        if (sound_show_timing)
            mixer_set_border_colour(0, 0, 0, 0);
    }
    return 0;
}

/* 0x449c0 mixer_forget_samples */
void f449c0(void)
{
    int i;
    i = 0;
    do {
        *(int *)((int)mixer_samples + i) = 0;
        i = i + 4;
    } while (i != 0x600);
}

}
