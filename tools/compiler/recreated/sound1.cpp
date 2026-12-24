
extern "C" {
/* sound1 — device-independent sound API (dispatch layer) */

typedef void (*cb_t)(void);

struct chan { unsigned int dev; unsigned int val; };

/* --- globals --- */
extern unsigned int open_sound_devices;   /* 0x18395c */
extern unsigned int sound_detected;       /* 0x183958 */
extern unsigned int song_dev;             /* 0x183960 */
extern int pool_base;                     /* 0x183964 */
extern int pool_next;                     /* 0x183968 */
extern int pool_size;                     /* 0x18396c */
extern int map_dirty;                     /* 0x7dfa0 */
extern struct chan channel_map[];         /* 0x186f80 */

extern int gp0, gp1, gp2, gp3, gp4;       /* 0x7df74..0x7df84 (gp3 = 0x7df80) */
extern int sp0, sp1, sp2;                 /* 0x7df50..0x7df58 */

/* --- callees --- */
extern int mem_alloc(int);
extern void mem_free(int);
extern int lock_memory(int, int);
extern int mixer_sample_time(int, int);   /* 0x44180 */

extern void song_stop_wait(void);
extern void song_tick(void);
extern void gus_start_song_timer(cb_t);
extern void gus_stop_song_timer(void);
extern void gus_mixer_set_song_callback(cb_t);
extern void gus_mixer_clear_song_callback(void);
extern void sb_mixer_set_song_callback(cb_t);
extern void sb_mixer_clear_song_callback(void);

extern void beep_set_period(unsigned int, unsigned int);
extern void gus_set_period(unsigned int, unsigned int);
extern void gus_mixer_set_period(unsigned int, unsigned int);
extern void sb_mixer_set_period(unsigned int, unsigned int);

extern void beep_set_volume(unsigned int, unsigned int);
extern void gus_set_volume(unsigned int, unsigned int);
extern void gus_mixer_set_volume(unsigned int, unsigned int);
extern void sb_mixer_set_volume(unsigned int, unsigned int);

extern void beep_play(unsigned int, unsigned int, unsigned int, unsigned int);
extern void gus_play(unsigned int, unsigned int, unsigned int, unsigned int, unsigned int);
extern void gus_mixer_play(unsigned int, unsigned int, unsigned int, unsigned int, unsigned int);
extern void sb_mixer_play(unsigned int, unsigned int, unsigned int, unsigned int, unsigned int);

extern void gus_change_voice(unsigned int, unsigned int, unsigned int, unsigned int);
extern void gus_mixer_change_voice(unsigned int, unsigned int, unsigned int, unsigned int);
extern void sb_mixer_change_voice(unsigned int, unsigned int, unsigned int, unsigned int);

extern int gus_scan_ports(int*, int*, int*, int*, int*, int);
extern int sb_detect(int*, int*, int*, int);

void cli_(void);
#pragma aux cli_ = "pushfd" "cli";
void sti_(void);
#pragma aux sti_ = "popfd";


unsigned int f47b60(unsigned int size)
{
    if (pool_base != 0) mem_free(pool_base);
    pool_size = size;
    pool_base = mem_alloc(size);
    pool_next = pool_base;
    if (pool_base == 0) return 0;
    if (lock_memory(pool_base, pool_size) != 0) return 1;
    return 0;
}

/* sound_pool_set: use memory of the caller as the pool */
int f47bb0(int base, int size)
{
    pool_size = size;
    pool_base = pool_next = base;
    return lock_memory(base, size) != 0;
}

/* sound_pool_free: leaves pool_base and pool_next as they are */
void f47bd0(void)
{
    if (pool_base != 0) mem_free(pool_base);
    pool_size = 0;
}

int f47bf0(int unused, int n)
{
    int old = pool_next;
    n = (n + 3) & 0xfffffffc;
    pool_next = old + n;
    if (pool_base + pool_size < pool_next) goto ret0;
    if (pool_base != 0) goto ret_old;
ret0:
    return 0;
ret_old:
    return old;
}

void f47c30(void)
{
    pool_next = pool_base;
}

void f47c40(void)
{
    int i;
    if (map_dirty != 0) {
        i = 0;
        do {
            *(int *)((char *)channel_map + i) = 0;
            *(int *)((char *)channel_map + i + 4) = -1;
            i += 8;
        } while (i != 0x200);
        map_dirty = 0;
    }
}

int f47c90(unsigned int d)
{
    if (d == 0) return 0;
    if ((d & (d - 1)) == 0) {
        if ((open_sound_devices & d) == 0) return 0;
        song_stop_wait();
        switch (song_dev) {
            case 0: break;
            case 4:    gus_mixer_clear_song_callback(); break;
            case 0x10: sb_mixer_clear_song_callback(); break;
            case 2:    gus_stop_song_timer(); break;
        }
        song_dev = 0;
        switch (d) {
            case 4:    gus_mixer_set_song_callback(song_tick); song_dev = d; return 0;
            case 0x10: sb_mixer_set_song_callback(song_tick); song_dev = d; return 0;
            case 2:    gus_start_song_timer(song_tick); song_dev = d; return 0;
            default: return -10;
        }
    }
    return 0;
}

void f47d60(int ch, unsigned int period)
{
    unsigned int dev, val;
    if (ch < 0) return;
    dev = channel_map[ch].dev;
    val = channel_map[ch].val;
    switch (dev & open_sound_devices) {
    case 4: gus_mixer_set_period(val, period); break;
    case 0x10: sb_mixer_set_period(val, period); break;
    case 2: gus_set_period(val, period); break;
    case 1: beep_set_period(val, period); break;
    }
}

void f47dc0(int ch, unsigned int vol)
{
    unsigned int dev, val;
    if (ch < 0) return;
    dev = channel_map[ch].dev;
    val = channel_map[ch].val;
    switch (dev & open_sound_devices) {
    case 4: gus_mixer_set_volume(val, vol); break;
    case 0x10: sb_mixer_set_volume(val, vol); break;
    case 2: gus_set_volume(val, vol); break;
    case 1: beep_set_volume(val, vol); break;
    }
}

/* sound_sample_time: milliseconds a sample lasts at a period, -1 if not a software mixed channel */
int f47e20(int ch, int sample, int period)
{
    if (ch < 0) return -1;
    switch (channel_map[ch].dev & open_sound_devices) {
    case 4:
    case 0x10:
        return mixer_sample_time(sample, period);
    }
    return -1;
}

void f47e60(int ch, unsigned int sample, unsigned int start, unsigned int vol, unsigned int period)
{
    unsigned int dev;
    if (ch < 0) return;
    dev = channel_map[ch].dev; ch = channel_map[ch].val;
    switch (dev & open_sound_devices) {
    case 4: gus_mixer_play(ch, sample, start, vol, period); break;
    case 0x10: sb_mixer_play(ch, sample, start, vol, period); break;
    case 2: gus_play(ch, sample, start, vol, period); break;
    case 1: beep_play(ch, sample, vol, period); break;
    }
}

void f47ee0(int ch, unsigned int a, unsigned int b, unsigned int c)
{
    unsigned int dev, val;
    if (ch < 0) return;
    dev = channel_map[ch].dev;
    val = channel_map[ch].val;
    switch (dev & open_sound_devices) {
    case 4: gus_mixer_change_voice(val, a, b, c); break;
    case 0x10: sb_mixer_change_voice(val, a, b, c); break;
    case 2: gus_change_voice(val, a, b, c); break;
    case 1: beep_play(val, a, b, c); break;
    }
}

void f47f40(unsigned int ch, unsigned int sample, unsigned int vol, unsigned int period)
{
    cli_();
    f47e60(ch, sample, 0, vol, period);
    sti_();
}

unsigned int f47f60(unsigned int devices, int verbose)
{
    int i;

    devices &= ~open_sound_devices;
    for (i = 0; i < 32; i++) {
        if (devices & (1 << i)) {
            switch (1 << i) {
            case 1:
                devices &= ~(1 << i);
                sound_detected |= 1 << i;
                break;
            case 0x10:
            case 0x200:
                if (sb_detect(&sp0, &sp1, &sp2, verbose)) {
                    devices &= ~(1 << i);
                    sound_detected |= 1 << i;
                }
                break;
            case 4:
            case 0x100:
                if (gp3 > 7) break;
            case 2:
                if (gus_scan_ports(&gp0, &gp1, &gp2, &gp3, &gp4, verbose)) {
                    devices &= ~(1 << i);
                    sound_detected |= 1 << i;
                }
                break;
            }
        }
    }
    return devices;
}

unsigned int f48090(unsigned int q)
{
    switch (q) {
    case 0: return 8000;
    case 1: return 12000;
    case 2: return 16000;
    case 3: return 22000;
    case 4: return 44000;
    default: return 0;
    }
}

}
