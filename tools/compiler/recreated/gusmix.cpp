
extern "C" {
/* GUS "mixer" driver adapter: thin shims forwarding to mixer_* / gus_* routines */

typedef struct { int field0; int field4; } mixer_t;

extern mixer_t mixerstate;      /* 0x0017f11c */
extern void *gus_dos_mem;       /* 0x0017f2e8 */
extern int gus_song_cb;         /* 0x0017f2ec */

extern void mixer_set_period(mixer_t *, int, int);
extern void mixer_set_volume(mixer_t *, int, int);
extern void mixer_change_sample(mixer_t *, int, int, int, int);
extern void mixer_play_sample(mixer_t *, int, int, int, int, int);
extern void mixer_init(mixer_t *);
extern void mixer_make_volume_table(void *, int);
extern void gus_stream_set_callback(void *);
extern void *alloc_dos_memory(unsigned);
extern int mixer_fill_buffer(mixer_t *, int, int, int, void *);

void f43bb0(int cb) { gus_song_cb = cb; }

void f43bc0(void) { gus_song_cb = 0; }

void f43bd0(int a, int b) { mixer_set_period(&mixerstate, a, b); }

void f43bf0(int a, int b) { mixer_set_volume(&mixerstate, a, b); }

void f43c10(int a, int b, int c, int d) { mixer_change_sample(&mixerstate, a, b, c, d); }

void f43c30(int a, int b, int c, int d, int e) { mixer_play_sample(&mixerstate, a, b, c, d, e); }

/* fill callback of the GUS stream */
int f43c50(int a, int b) { return mixer_fill_buffer(&mixerstate, a, b, gus_song_cb, gus_dos_mem); }

void f43c70(int p1, int p2)
{
    mixerstate.field0 = p1;
    mixerstate.field4 = p2;
    mixer_init(&mixerstate);
    if (gus_dos_mem == 0) {
        gus_dos_mem = alloc_dos_memory(0x2100);
        if (gus_dos_mem == 0) return;
    }
    mixer_make_volume_table(gus_dos_mem, p1);
    gus_stream_set_callback((void *)f43c50);
}

void f43cc0(void) { gus_stream_set_callback(0); }

}
