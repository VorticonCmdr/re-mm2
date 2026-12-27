/* rebuilt pieces of the game's own C module */
#ifdef __cplusplus
extern "C" {
#define INL inline
#else
#define INL
#endif
extern int sound_device, large_sound_set, current_sound_set, music_channels, effect_channels;
extern int sample_channel, sample_period, sample_number;
extern int cd_available, cd_music_on, cd_volume, cd_volume_level;
extern void sound_init_devices(void), song_stop_wait(void), sound_unload_all(void), sound_close(void);
extern void sound_reinit(void), load_sound_set(int), play_song(char *, int);
extern void sound_set_period(int, int), sound_play(int, int, int, int);
extern void cd_vol(int), cd_play(int), cd_stopx(void);
extern void hushx(int, int);
extern void *mallocx(int);
extern int printf(const char *, ...);
extern void flushall_(void), exitx(int);
#ifdef __cplusplus
}
#endif
INL void song(char *n) { play_song(n, 1); }
INL void fx_period(int ch, int p) { if (ch < 0 || ch >= effect_channels) return; sound_set_period(ch + music_channels, p); }
INL void fx(int ch, int n, int v, int p) { if (ch < 0 || ch >= effect_channels) return; sound_play(ch + music_channels, n, v, p); }
void f2f660(void) { sound_init_devices(); }
void f2f67c(void) { if (sound_device) { song_stop_wait(); sound_unload_all(); sound_close(); } }
void f2f6ac(void)
{
    if (large_sound_set == 1) {
        if (current_sound_set != 5) {
            if (sound_device) { song_stop_wait(); sound_unload_all(); sound_close(); }
            sound_reinit(); load_sound_set(5); current_sound_set = 5;
        }
    } else if (current_sound_set != 0) {
        if (sound_device) { song_stop_wait(); sound_unload_all(); sound_close(); }
        sound_reinit(); load_sound_set(0); current_sound_set = 0;
    }
    song("mm2title");
}
void f2fd54(void) { fx_period(sample_channel, sample_period); }
void f2fed4(void) { load_sound_set(6); current_sound_set = 6; }
void f30030(void) { fx(sample_channel, sample_number, 63, sample_period); }
void f308b4(void)
{
    if (cd_available != 1 || cd_music_on != 1) return;
    if (cd_volume_level == 1) cd_vol(255);
    if (cd_volume_level == 2) cd_vol(160);
    if (cd_volume_level == 3) cd_vol(80);
    cd_play(2);
}
void f30ad0(void) { if (cd_available != 1 || cd_music_on != 1) return; cd_vol(cd_volume); }
void *f30b94(int n) { return mallocx(n); }
void f30be8(int e) { printf("Dos error code: %#x\n", e); flushall_(); exitx(e); }

extern int want_large_set, want_large_pool, sfx_table[], mus_table[];
extern int song_stop(void), start_device(int), load_file(int), hush(void);
extern void sp1(void), find(char *, int), prep(void), map(int, int), start(void);
void f30408(int n)
{
    if (sound_device != 1) song_stop();
    sound_unload_all();
    if (sound_device != 1) start_device(sound_device);
    if (n < 0 || n >= 18) return;
    if (load_file(sfx_table[n]) < 0) return;
    if (sound_device != 1) if (load_file(mus_table[n]) < 0) return;
}
void f30874(void) { hushx(0, 1000); }
void f2ff2c(void)
{
    if (large_sound_set == 1) fx(sample_channel, sample_number, 16, sample_period);
    else {
        if (current_sound_set != 2 && current_sound_set != 3) { if (sample_number >= 3) return; }
        fx(sample_channel, sample_number, 64, sample_period);
    }
}
