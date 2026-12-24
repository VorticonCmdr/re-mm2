#include <conio.h>
extern "C" {
/* song-b: module-music player control, stack and loader */

/* --- globals --- */
extern char *song_state;          /* 0x7e548: pointer to running song state */
extern int   song_volume;         /* 0x7e54c: 0..64 */
extern unsigned char song_base[]; /* 0x1871b4: base of song state stack */
extern unsigned char song_playing;/* 0x1871b0: playing flag (byte) */
extern int   song_depth;          /* 0x18a274: stack depth */
extern volatile int song_stop_flag;      /* 0x18a338 */
extern void *song_table[];        /* 0x18a278: loaded-song pointer table */
extern char  song_tag[];          /* 0x7f2cc: "SONG" */
extern char  pool_tag[];          /* 0x7f2d1 */

extern int   sound_show_timing;   /* 0x186f7c */

/* --- callees --- */
extern void f4b3b0(void);         /* song_tick, in song-a */
extern void sound_play_from(unsigned a, unsigned b, unsigned c, unsigned d, unsigned e);
extern int  sound_find_sample(int name);
extern int  ftell_(void *f);
extern unsigned fread_(void *p, unsigned sz, unsigned n, void *f);
extern int  strncmp_(const char *a, const char *b, unsigned n);
extern int  fseek_(void *f, int off, int whence);
extern int  sound_add_song_name(void *name);
extern int printf(const char *, ...);
extern unsigned sound_pool_alloc(void *tag, unsigned size);

/* debug print of the song state; nothing calls it */
void f4aab0(void)
{
    printf("%08x %08x %02d %02d %d\n", *(int *)(song_state + 0x580), *(int *)(song_state + 0x584),
           *(unsigned char *)(song_state + 0x58c), *(unsigned char *)(song_state + 0x58d), song_playing);
}

unsigned char f4aaf0(int a, int b, int c, int d)
{
    outp(0x3c8, a);
    outp(0x3c9, b);
    outp(0x3c9, c);
    outp(0x3c9, d);
    return d;
}

int f4ab20(int ch, unsigned val)
{
    if (ch < 0 || ch >= 0x20) return 0;
    *(unsigned *)(song_state + ch * 0x2c + 0x28) = val;
    return 1;
}

void f4b590(void)
{
    int i;
    for (i = 0; i < *(int *)(song_state + 0x588); i++)
        sound_play_from(*(unsigned *)(song_state + i * 0x2c + 0x28), 0, 0, 0, 0x71);
}

/* timer callback: one player tick, returns the timer divisor until the next one */
int f4b5d0(void)
{
    int next = 0x51e;
    if (sound_show_timing) f4aaf0(0, 0, 0x3f, 0x3f);
    if (song_stop_flag) {
        f4b590();
        song_stop_flag = 0;
    } else if (song_playing && *(int *)(song_state + 0x580)) {
        if (song_state[0x58d] || song_state[0x590])
            f4b3b0();
        next = 0x7d0000 / (*(unsigned char *)(song_state + 0x58e) * 50);
    }
    if (sound_show_timing) f4aaf0(0, 0, 0, 0);
    return next;
}

int f4b680(void *fp)
{
    char buf[0x454];
    int fpos;
    int id;
    void *mem;

    fpos = ftell_(fp);
    if (fread_(buf, 0x454, 1, fp) != 1) {
        id = -3;
    } else {
        if (strncmp_(buf, song_tag, 4) != 0) return -3;
        if (0x20 < *(int *)(buf + 0x448)) return -3;
        id = sound_add_song_name(buf + 8);
        if (id >= 0) {
            mem = (void *)sound_pool_alloc(pool_tag, *(unsigned *)(buf + 4));
            if (mem == 0) return -4;
            fseek_(fp, fpos, 0);
            if (fread_(mem, *(unsigned *)(buf + 4), 1, fp) != 1) return -4;
            song_table[id] = mem;
            id = 0;
        }
    }
    return id;
}

void f4b780(int v)
{
    if (v < 0) v = 0;
    else if (0x40 < v) v = 0x40;
    song_volume = v;
}

int f4b7a0(void)
{
    return song_volume;
}

void f4b7b0(void)
{
    song_playing = 0;
    song_depth = 0;
    song_state = (char *)song_base;
}

void f4b7d0(void)
{
    song_playing = 0;
    song_stop_flag = 1;
}

/* stop the song and wait until the timer callback has silenced it */
void f4b7f0(void)
{
    song_playing = 0;
    song_stop_flag = 1;
    while (song_stop_flag) ;
}

int f4b820(void)
{
    int i, s;
    if (!*(int *)(song_state + 0x580)) return 0;
    *(int *)(song_state + 0x598) = 0;
    for (i = 0; i < 31; i++) {
        s = sound_find_sample(*(int *)(song_state + 0x580) + 0x28 + i * 0x22);
        if (s < 0) s = 0; else s++;
        *(int *)(song_state + i * 4 + 0x59c) = s;
    }
    song_playing = 1;
    return 1;
}

int f4b8a0(void)
{
    int i = song_depth + 1;
    if (i >= 8) return 0;
    song_depth = i;
    song_state = (char *)(song_base + i * 0x618);
    return 1;
}

int f4b8f0(void)
{
    if (song_depth <= 0) return 0;
    song_depth = song_depth - 1;
    song_state = (char *)(song_base + song_depth * 0x618);
    return 1;
}

int f4b940(void)
{
    return song_depth;
}

}
