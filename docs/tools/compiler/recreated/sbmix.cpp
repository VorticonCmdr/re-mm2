
extern "C" {
/* Sound Blaster software-mixer driver adapter (mirrors the GUS mixer adapter) */

struct mixer { unsigned f0, f4; };
extern struct mixer sb_mixer;
extern unsigned char *sb_volume_table;
extern void *sb_song_callback;

extern void mixer_init(struct mixer *);
extern void mixer_set_period(struct mixer *, unsigned, unsigned);
extern void mixer_set_volume(struct mixer *, unsigned, unsigned);
extern void mixer_change_sample(struct mixer *, unsigned, unsigned, unsigned, unsigned);
extern void mixer_play_sample(struct mixer *, unsigned, unsigned, unsigned, unsigned, unsigned);
extern void mixer_make_volume_table(unsigned char *, unsigned);
extern void sb_set_fill_callback(void *);
extern void *alloc_dos_memory(unsigned);
extern int mixer_fill_buffer(struct mixer *, unsigned, unsigned, void *, unsigned char *);

void f43cd0(void *p) { sb_song_callback = p; }

void f43ce0(void) { sb_song_callback = 0; }

void f43cf0(unsigned a, unsigned b) { mixer_set_period(&sb_mixer, a, b); }

void f43d10(unsigned a, unsigned b) { mixer_set_volume(&sb_mixer, a, b); }

void f43d30(unsigned p1, unsigned p2, unsigned p3, unsigned p4)
{ mixer_change_sample(&sb_mixer, p1, p2, p3, p4); }

void f43d50(unsigned p1, unsigned p2, unsigned p3, unsigned p4, unsigned p5)
{ mixer_play_sample(&sb_mixer, p1, p2, p3, p4, p5); }

/* fill callback of the Sound Blaster driver */
int f43d70(unsigned a, unsigned b)
{ return mixer_fill_buffer(&sb_mixer, a, b, sb_song_callback, sb_volume_table); }

void f43d90(unsigned a, unsigned b)
{
    sb_mixer.f0 = a;
    sb_mixer.f4 = b;
    mixer_init(&sb_mixer);
    if (sb_volume_table == 0) {
        sb_volume_table = (unsigned char *)alloc_dos_memory(0x2100);
        if (sb_volume_table == 0) return;
    }
    mixer_make_volume_table(sb_volume_table, a);
    sb_set_fill_callback((void *)f43d70);
}

void f43de0(void) { sb_set_fill_callback(0); }

}
