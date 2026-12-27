extern "C" {
/* sound2: sound system open/close/load, song wrappers, fade, stereo and channel setup */

/* ---- globals ---- */
extern unsigned int   open_sound_devices;   /* 0x18395c */
extern unsigned int   snd_env_flags;        /* 0x183958 */
extern unsigned int   snd_song_active;      /* 0x183960 */
extern int            num_songs;            /* 0x183f74 */

extern int sb_channels;   /* 0x7df4c */
extern int sb_io;         /* 0x7df50 */
extern int sb_irq;        /* 0x7df54 */
extern int sb_dma;        /* 0x7df58 */
extern int sb_hdma;       /* 0x7df5c */
extern int sb_rate_q;     /* 0x7df60 */
extern int sb_rate2;      /* 0x7df64 */
extern int sb_handle;     /* 0x7df68 */

extern int gus_port;      /* 0x7df6c */
extern int gus_a;         /* 0x7df70 */
extern int gus_b;         /* 0x7df74 */
extern int gus_c;         /* 0x7df78 */
extern int gus_d;         /* 0x7df7c */
extern int gus_e;         /* 0x7df80 */
extern int gus_f;         /* 0x7df84 */
extern int gus_g;         /* 0x7df88 */
extern int gus_h;         /* 0x7df8c */
extern int gus_stream;    /* 0x7df90 */
extern int gus_q;         /* 0x7df94 */
extern int gus_mixarg;    /* 0x7df98 */
extern int beep_arg;      /* 0x7df9c */

/* ---- callees ---- */
extern void gus_mixer_open(int, int);           /* 0x43c70 */
extern void sb_mixer_clear_song_callback(void); /* 0x43ce0 */
extern void gus_mixer_close(void);              /* 0x43cc0 */
extern void sb_mixer_open(int, int);            /* 0x43d90 */
extern void sb_mixer_close(void);               /* 0x43de0 */
extern void gus_stop_song_timer(void);          /* 0x45020 */
extern int  gus_open(int, int, int, int, int, int, int); /* 0x45b60 */
extern int  gus_close(void);                    /* 0x45d40 */
extern void gus_read_ultrasnd(int *, int *, int *, int *, int *); /* 0x46180 */
extern int  gus_stream_open(int, int, int);     /* 0x475d0 */
extern int  beep_open(int);                     /* 0x47980 */
extern void beep_close(void);                   /* 0x479d0 */
extern void sound_clear_channel_map(void);      /* 0x47c40 */
extern void gus_set_mixer_volume(int, int);     /* 0x49140 */
extern int  sb_stereo_on(void);                 /* 0x49380 */
extern int  sb_stereo_off(void);                /* 0x493c0 */
extern void sb_shutdown(void);                  /* 0x49870 */
extern int  sb_start(int, int, int, int);       /* 0x49a20 */
extern void sb_read_blaster(int *, int *, int *, int *); /* 0x4a000 */

extern void timer_wait_tick(void);              /* 0x4aa90 */
extern void song_set_volume(int);               /* 0x4b780 */
extern int  song_get_volume(void);              /* 0x4b7a0 */
extern int  song_stop(void);                    /* 0x4b7d0 */
extern int  song_stop_and_wait(void);           /* 0x4b7f0 */
extern int  song_start_do(void);                /* 0x4b820 */
extern int  song_push_do(void);                 /* 0x4b8a0 */
extern int  song_pop_do(void);                  /* 0x4b8f0 */
extern int  song_stack_level(void);             /* 0x4b940 */
extern int  song_prepare_do(int, int);          /* 0x4ab50 */

/* file I/O */
extern void *fopen_(char *, char *);
extern int   ftell_(void *);
extern int   fclose_(void *);
extern int   fseek_(void *, int, int);
extern unsigned int fread_(void *, unsigned int, unsigned int, void *);
extern int   strncmp_(char *, char *, unsigned int);
extern int   printf_(char *, ...);
extern int   sound_load_song(void *);
extern int   sound_load_beep(void *);
extern int   sound_load_sample_mixer(void *, int);
extern int   sound_load_sample_gus(void *, int);

extern char  file_tag[];       /* 0x7f058 */
extern char  str_rb[];         /* 0x7f05d */
extern char  str_SONG[];       /* 0x7f060 */
extern char  str_SMPL[];       /* 0x7f065 */
extern char  str_SPL2[];       /* 0x7f06a */
extern char  str_other[];      /* 0x7f06f */
extern char  str_BEEP[];       /* 0x7f074 */
extern char  str_skip[];       /* 0x7f079 */

extern int  f48090(int);    /* sound_quality_to_rate, in sound1 */

/* sound_open @0x480c0 */
unsigned int f480c0(unsigned int dev)
{
    int i;

    sound_clear_channel_map();
    dev &= ~open_sound_devices;
    for (i = 0; i < 32; i++) {
        if (dev & (1 << i)) {
            switch (1 << i) {
            case 0x10:
                sb_mixer_clear_song_callback();
                if ((snd_env_flags & 0x210) == 0)
                    sb_read_blaster(&sb_io, &sb_irq, &sb_dma, &sb_hdma);
                sb_handle = sb_start(f48090(sb_rate_q), sb_io, sb_irq, sb_dma);
                if (sb_handle != 0) {
                    sb_mixer_open(sb_channels, sb_handle);
                    open_sound_devices |= 1 << i;
                    dev &= ~(1 << i);
                }
                break;
            case 0x200:
                if ((snd_env_flags & 0x210) == 0)
                    sb_read_blaster(&sb_io, &sb_irq, &sb_dma, &sb_hdma);
                sb_handle = sb_start(sb_rate2, sb_io, sb_irq, sb_dma);
                if (sb_handle != 0) {
                    open_sound_devices |= 1 << i;
                    dev &= ~(1 << i);
                }
                break;
            case 2:
                gus_stop_song_timer();
                if ((snd_env_flags & 0x106) == 0)
                    gus_read_ultrasnd(&gus_b, &gus_c, &gus_d, &gus_e, &gus_f);
                if (gus_open(gus_port, gus_a, gus_b, gus_c, gus_d, gus_e, gus_f)) {
                    open_sound_devices |= 1 << i;
                    dev &= ~(1 << i);
                }
                break;
            case 0x100:
                if ((snd_env_flags & 0x106) == 0)
                    gus_read_ultrasnd(&gus_b, &gus_c, &gus_d, &gus_e, &gus_f);
                if (gus_e > 7) break;
                if (gus_open(gus_port, gus_a, gus_b, gus_c, gus_d, gus_e, gus_f)) {
                    gus_stream = gus_stream_open(0, gus_g, gus_h);
                    if (gus_stream >= 0) {
                        open_sound_devices |= 1 << i;
                        dev &= ~(1 << i);
                    }
                }
                break;
            case 4:
                if ((snd_env_flags & 0x106) == 0)
                    gus_read_ultrasnd(&gus_b, &gus_c, &gus_d, &gus_e, &gus_f);
                if (gus_e > 7) break;
                if (gus_open(gus_port, gus_a, gus_b, gus_c, gus_d, gus_e, gus_f)) {
                    gus_stream = gus_stream_open(0, f48090(gus_q), gus_h);
                    if (gus_stream >= 0) {
                        gus_mixer_open(gus_mixarg, gus_stream);
                        gus_set_mixer_volume(0x100, 0x40);
                        open_sound_devices |= 1 << i;
                        dev &= ~(1 << i);
                    }
                }
                break;
            case 1:
                if (beep_open(beep_arg)) {
                    open_sound_devices |= 1 << i;
                    dev &= ~(1 << i);
                }
                break;
            }
        }
    }
    return dev;
}

/* sound_close @0x48440 */
unsigned int f48440(void)
{
    int i;

    for (i = 0; i < 32; i++) {
        if (open_sound_devices & (1 << i)) {
            switch (1 << i) {
            case 0x10:
            case 0x200:
                sb_shutdown();
                sb_mixer_close();
                open_sound_devices &= ~(1 << i);
                break;
            case 2:
            case 4:
            case 0x100:
                gus_close();
                gus_mixer_close();
                open_sound_devices &= ~(1 << i);
                break;
            case 1:
                beep_close();
                open_sound_devices &= ~(1 << i);
                break;
            }
        }
    }
    return open_sound_devices;
}

int f48790(void);

/* sound_load_file @0x48500 */
int f48500(char *name)
{
    void *f;
    int spl2, r, pos, len;

    f48790();
    f = fopen_(name, str_rb);
    if (f == 0) return -2;
    for (;;) {
        pos = ftell_(f);
        len = fread_(file_tag, 1, 4, f);
        if (len != 4) {
            fclose_(f);
            return len == 0 ? 0 : -3;
        }
        if (fread_(&len, 4, 1, f) != 1) {
            fclose_(f);
            return -3;
        }
        fseek_(f, pos, 0);
        if (!strncmp_(file_tag, str_SONG, 4)) {
            r = sound_load_song(f);
            if (r < 0) {
                fclose_(f);
                return r;
            }
        } else if (!strncmp_(file_tag, str_SMPL, 4) || !strncmp_(file_tag, str_SPL2, 4)) {
            spl2 = strncmp_(file_tag, str_other, 4) != 0;
            if (open_sound_devices & 0x14) {
                fseek_(f, pos, 0);
                r = sound_load_sample_mixer(f, spl2);
                if (r < 0) {
                    fclose_(f);
                    return r;
                }
            }
            if (open_sound_devices & 2) {
                fseek_(f, pos, 0);
                r = sound_load_sample_gus(f, spl2);
                if (r < 0) {
                    fclose_(f);
                    return r;
                }
            }
        } else if (!strncmp_(file_tag, str_BEEP, 4)) {
            if (open_sound_devices & 1) {
                fseek_(f, pos, 0);
                r = sound_load_beep(f);
                if (r < 0) {
                    fclose_(f);
                    return r;
                }
            }
        } else {
            printf_(str_skip, file_tag);
        }
        fseek_(f, pos + len, 0);
    }
}

/* song_stack_level_wrapper @0x48730 */
int f48730(void)
{
    return song_stack_level();
}

/* song_push @0x48740 */
int f48740(void)
{
    return song_push_do();
}

/* song_pop @0x48750 */
int f48750(void)
{
    return song_pop_do();
}

/* song_prepare @0x48760 */
int f48760(int idx, int data)
{
    if (idx < 0 || idx >= num_songs) return -9;
    return song_prepare_do(idx, data);
}

/* song_start_wrapper @0x48780 */
int f48780(void)
{
    return song_start_do();
}

/* song_stop_wait @0x48790 */
int f48790(void)
{
    int s = snd_song_active;
    if (s) return song_stop_and_wait();
    return s;
}

/* song_stop_wrapper @0x487a0 */
int f487a0(void)
{
    int s = snd_song_active;
    if (s) return song_stop();
    return s;
}

/* song_set_volume_wrapper @0x487b0 */
void f487b0(int v)
{
    song_set_volume(v);
}

/* song_get_volume_wrapper @0x487c0 */
int f487c0(void)
{
    return song_get_volume();
}

/* song_fade_volume @0x487d0 */
void f487d0(int target, int time)
{
    int i, base, diff;

    if (target < 0) target = 0;
    if (target > 0x40) target = 0x40;
    base = song_get_volume();
    diff = target - base;
    for (i = 0; i < time; i += 55) {
        song_set_volume(base + diff * i / time);
        timer_wait_tick();
    }
    song_set_volume(target);
}

/* sound_set_stereo @0x48850 */
unsigned int f48850(unsigned int dev)
{
    int i;

    for (i = 0; i < 32; i++) {
        if (dev & (1 << i)) {
            switch (1 << i) {
            case 0x10:
            case 0x200:
                if (sb_stereo_on()) dev &= ~(1 << i);
                break;
            case 2:
                dev &= ~(1 << i);
                break;
            }
        }
    }
    return dev;
}

/* sound_set_mono @0x488c0 */
unsigned int f488c0(unsigned int dev)
{
    int i;

    for (i = 0; i < 32; i++) {
        if (dev & (1 << i)) {
            switch (1 << i) {
            case 0x10:
            case 0x200:
                if (sb_stereo_off()) dev &= ~(1 << i);
                break;
            }
        }
    }
    return dev;
}

/* sound_set_channels @0x48910 */
unsigned int f48910(unsigned int dev, int n)
{
    int i;

    for (i = 0; i < 32; i++) {
        if (dev & (1 << i)) {
            switch (1 << i) {
            case 4:
                if (n >= 1 && n <= 16) {
                    gus_mixarg = n;
                    dev &= ~(1 << i);
                }
                break;
            case 0x10:
                if (n >= 1 && n <= 16) {
                    sb_channels = n;
                    dev &= ~(1 << i);
                }
                break;
            case 2:
                if (n >= 7 && n <= 16) {
                    gus_port = n;
                    dev &= ~(1 << i);
                }
                break;
            case 1:
                if (n >= 1 && n <= 4) {
                    beep_arg = n;
                    dev &= ~(1 << i);
                }
                break;
            }
        }
    }
    return dev;
}

}
