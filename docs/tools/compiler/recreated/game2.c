/* rebuilt pieces of the game's own C module (game2) */

extern int sound_device, effect_channels, current_sound_set, music_channels;
extern int large_sound_set, want_large_pool, want_large_set;
extern int cd_available, cd_music_on, cd_volume_level, cd_volume, speech_on;
extern int running_under_windows;
extern int screen_width, screen_height, arg_unknown;

extern char large_pool[], small_pool[];

extern char *getenv_(char *);
extern void sound_set_quality(int, int);
extern void sound_set_block_rate(int, int);
extern void sound_set_channels(int, int);
extern void sound_set_stereo(int);
extern int sound_pool_create(void *);
extern int sound_open(int);
extern int sound_detect(int, int);
extern void sound_map_channel(int, int, int);
extern void sound_start_device(int);
extern void sound_set_mixer_volume(int, int, int, int);
extern void song_set_volume_wrapper(int);

extern void song_stop_wait(void), sound_unload_all(void), sound_close(void);
extern void sound_reinit(void), load_sound_set(int), sound_init_devices(void);

extern void song_stop_wrapper(void), song_start_wrapper(void);
extern int sound_find_song(char *);
extern void song_prepare(int, int);
extern void song_map_channel_wrapper(int, int);

extern void cd_set_volume(int), cd_play_track(int);
extern void cd_stop(void), cd_pause(void), cd_resume(void);
extern int cd_init(void);

extern int printf_(const char *, ...);
extern int getch_(void);
extern void exit_(int);
extern int atoi_(char *);

extern void check_windows(void), game_init_and_run(void), restore_interrupts(void);
extern void set_video_mode(int), flush_keyboard_buffer(void);

void f2fdac(void)   /* load_race_sounds */
{
    if (large_sound_set == 1) {
        if (current_sound_set != 5) {
            if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
            sound_reinit(); load_sound_set(5); current_sound_set = 5;
        }
    } else if (current_sound_set != 2) {
        if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
        sound_reinit(); load_sound_set(2); current_sound_set = 2;
    }
}

void f2fe40(void)   /* load_bonus_sounds */
{
    if (large_sound_set == 1) {
        if (current_sound_set != 5) {
            if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
            sound_reinit(); load_sound_set(5); current_sound_set = 5;
        }
    } else if (current_sound_set != 3) {
        if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
        sound_reinit(); load_sound_set(3); current_sound_set = 3;
    }
}

void f301e8(char *name, int loop)   /* play_song */
{
    int i;
    if (sound_device != 0 && music_channels != 0) {
        song_stop_wrapper();
        song_prepare(sound_find_song(name), loop);
        for (i = 0; i < music_channels; i++) song_map_channel_wrapper(i, i);
        song_start_wrapper();
    }
}

void f30488(void)   /* sound_init_devices */
{
    int i;
    if (sound_device == 0) {
        if (getenv_("ULTRASND") != 0) sound_device = 4;
        else if (getenv_("BLASTER") != 0) sound_device = 0x10;
        else sound_device = 1;
    }
    if (sound_device == 1) music_channels = 0;
    else music_channels = 4;
    sound_set_quality(sound_device, 2);
    sound_set_block_rate(sound_device, 0x46);
    sound_set_channels(sound_device, music_channels + effect_channels);
    sound_set_stereo(sound_device);
    large_sound_set = want_large_set;
    if (want_large_pool == 1) {
        if (sound_pool_create(large_pool) == 0) {
            large_sound_set = 0;
            if (sound_pool_create(small_pool) == 0) {
                sound_init_devices(); sound_device = 0; return;
            }
        }
    }
    if (want_large_pool == 0) {
        large_sound_set = 0;
        if (sound_pool_create(small_pool) == 0) {
            sound_init_devices(); sound_device = 0; return;
        }
    }
    if (sound_open(sound_device) != 0) {
        if (sound_detect(sound_device, 0) != 0) { sound_device = 0; return; }
        if (sound_open(sound_device) != 0) { sound_device = 0; return; }
    }
    for (i = 0; i < music_channels + effect_channels; i++)
        sound_map_channel(i, sound_device, i);
    sound_start_device(sound_device);
    sound_set_mixer_volume(sound_device, 0, 0x100, 0x100);
    sound_set_mixer_volume(sound_device, 1, 0x100, 0x100);
    song_set_volume_wrapper(0x20);
}

void f306bc(void)   /* sound_reinit */
{
    int i;
    if (sound_device == 0) {
        if (getenv_("ULTRASND") != 0) sound_device = 4;
        else if (getenv_("BLASTER") != 0) sound_device = 0x10;
        else sound_device = 1;
    }
    if (sound_device == 1) music_channels = 0;
    else music_channels = 4;
    sound_set_quality(sound_device, 2);
    sound_set_block_rate(sound_device, 0x46);
    sound_set_channels(sound_device, music_channels + effect_channels);
    sound_set_stereo(sound_device);
    if (sound_open(sound_device) != 0) {
        if (sound_detect(sound_device, 0) != 0) { sound_device = 0; return; }
        if (sound_open(sound_device) != 0) { sound_device = 0; return; }
    }
    for (i = 0; i < music_channels + effect_channels; i++)
        sound_map_channel(i, sound_device, i);
    sound_start_device(sound_device);
    sound_set_mixer_volume(sound_device, 0, 0x100, 0x100);
    sound_set_mixer_volume(sound_device, 1, 0x100, 0x100);
    song_set_volume_wrapper(0x20);
}

void f30920(void)   /* cd_play_track3 */
{
    if (cd_available != 1 || cd_music_on != 1) return;
    if (cd_volume_level == 1) cd_set_volume(0xff);
    if (cd_volume_level == 2) cd_set_volume(0xa0);
    if (cd_volume_level == 3) cd_set_volume(0x50);
    cd_play_track(3);
}

void f3098c(void)   /* cd_play_track4 */
{
    if (cd_available != 1 || cd_music_on != 1) return;
    if (cd_volume_level == 1) cd_set_volume(0xff);
    if (cd_volume_level == 2) cd_set_volume(0xa0);
    if (cd_volume_level == 3) cd_set_volume(0x50);
    cd_play_track(4);
}

void f309f8(void)   /* cd_play_track5 */
{
    if (cd_available != 1 || cd_music_on != 1) return;
    if (cd_volume_level == 1) cd_set_volume(0xff);
    if (cd_volume_level == 2) cd_set_volume(0xa0);
    if (cd_volume_level == 3) cd_set_volume(0x50);
    cd_play_track(5);
}

void f30a64(void)   /* cd_play_track6 */
{
    if (cd_available != 1 || cd_music_on != 1) return;
    if (cd_volume_level == 1) cd_set_volume(0xff);
    if (cd_volume_level == 2) cd_set_volume(0xa0);
    if (cd_volume_level == 3) cd_set_volume(0x50);
    cd_play_track(6);
}

void f30b04(void)   /* cd_stop_music */
{
    if (cd_available == 1 && cd_music_on == 1) cd_stop();
}

void f30b34(void)   /* cd_pause_music */
{
    if (cd_available == 1 && cd_music_on == 1) cd_pause();
}

void f30b64(void)   /* cd_resume_music */
{
    if (cd_available == 1 && cd_music_on == 1) cd_resume();
}

int f30c24(int argc, char **argv)   /* main_ */
{
    if ((unsigned)argc > 1) arg_unknown = atoi_(argv[1]);
    if ((unsigned)argc > 2) screen_width = atoi_(argv[2]) & 0xfffffff0;
    if ((unsigned)argc > 3) screen_height = atoi_(argv[3]);
    if (screen_width == 0 || screen_width > 0x140) screen_width = 0x140;
    if (screen_height == 0 || screen_height > 0xf0) screen_height = 0xf0;
    if (screen_width < 0x90) screen_width = 0x90;
    if (screen_height < 0x80) screen_height = 0x80;
    want_large_set = 1;
    cd_music_on = 1;
    cd_volume_level = 1;
    want_large_pool = 1;
    if (cd_volume_level == 1) cd_volume_level = 2;
    running_under_windows = 0;
    cd_available = 0;
    speech_on = 1;
    check_windows();
    if (running_under_windows != 1) {
        if (want_large_set == 1) cd_available = cd_init();
        if (cd_available == 1) {
            cd_volume = 0xff;
            cd_set_volume(0xff);
            cd_stop();
        }
        game_init_and_run();
        restore_interrupts();
        set_video_mode(3);
        printf_("                Thankyou for playing Micro Machines 2\n");
        printf_("\n");
        printf_("                   We hope you enjoyed yourself!!!\n");
        printf_("\n");
        if (want_large_set == 1) {
            printf_("\n");
            printf_("Why not try installing some special Micro Machines 2 Wallpaper and\n");
            printf_("Sound Effects into your Windows setup?  With your Micro Machines 2\n");
            printf_("CD in your CD drive type EXTRAS [enter]\n");
        }
        flush_keyboard_buffer();
        getch_();
        exit_(0);
    }
    printf_("Micro Machines 2 will not run correctly under this version of\n");
    printf_("Windows.   You must exit from Windows to DOS or boot your computer\n");
    printf_("up directly in DOS before running the game.\n");
    flush_keyboard_buffer();
    getch_();
    exit_(0);
}
