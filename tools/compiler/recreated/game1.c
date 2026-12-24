/* rebuilt pieces of the game's own C module -- per-tune song_* setup functions */
#ifdef __cplusplus
extern "C" {
#define INL inline
#else
#define INL
#endif
extern int sound_device, large_sound_set, current_sound_set;
extern void sound_reinit(void), load_sound_set(int), play_song(char *, int);
extern void song_stop_wait(void), sound_unload_all(void), sound_close(void);
#ifdef __cplusplus
}
#endif
INL void song(char *n) { play_song(n, 1); }
INL void song0(char *n) { play_song(n, 0); }

void f2f75c(void)
{
    if (large_sound_set == 1) {
        if (current_sound_set != 5) {
            if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
            sound_reinit(); load_sound_set(5); current_sound_set = 5;
        }
    } else if (current_sound_set != 1) {
        if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
        sound_reinit(); load_sound_set(1); current_sound_set = 1;
    }
    song("ditty");
}

void f2f80c(void)
{
    if (large_sound_set == 1) {
        if (current_sound_set != 5) {
            if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
            sound_reinit(); load_sound_set(5); current_sound_set = 5;
        }
    } else if (current_sound_set != 1) {
        if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
        sound_reinit(); load_sound_set(1); current_sound_set = 1;
    }
    song("getready");
}

void f2f8bc(void)
{
    if (large_sound_set == 1) {
        if (current_sound_set != 5) {
            if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
            sound_reinit(); load_sound_set(5); current_sound_set = 5;
        }
    } else if (current_sound_set != 1) {
        if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
        sound_reinit(); load_sound_set(1); current_sound_set = 1;
    }
    song0("getreadylittle");
}

void f2f96c(void)
{
    if (large_sound_set == 1) {
        if (current_sound_set != 5) {
            if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
            sound_reinit(); load_sound_set(5); current_sound_set = 5;
        }
    } else if ((current_sound_set != 1) && (current_sound_set != 3)) {
        if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
        sound_reinit(); load_sound_set(1); current_sound_set = 1;
    }
    song0("lostlife");
}

void f2fa24(void)
{
    if (large_sound_set == 1) {
        if (current_sound_set != 5) {
            if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
            sound_reinit(); load_sound_set(5); current_sound_set = 5;
        }
    } else if (current_sound_set != 1) {
        if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
        sound_reinit(); load_sound_set(1); current_sound_set = 1;
    }
    song0("gameover");
}

void f2fad4(void)
{
    if (large_sound_set == 1) {
        if (current_sound_set != 5) {
            if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
            sound_reinit(); load_sound_set(5); current_sound_set = 5;
        }
    } else {
        if (current_sound_set != 2) {
            if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
            sound_reinit(); load_sound_set(2); current_sound_set = 2;
        }
        song("playoff");
    }
}

void f2fb84(void)
{
    if (large_sound_set == 1) {
        if (current_sound_set != 5) {
            if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
            sound_reinit(); load_sound_set(5); current_sound_set = 5;
        }
    } else if ((current_sound_set != 2) && (current_sound_set != 3)) {
        if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
        sound_reinit(); load_sound_set(2); current_sound_set = 2;
    }
    song0("winner");
}

void f2fc3c(void)
{
    if (large_sound_set == 1) {
        if (current_sound_set != 5) {
            if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
            sound_reinit(); load_sound_set(5); current_sound_set = 5;
        }
    } else {
        if (current_sound_set != 3) {
            if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
            sound_reinit(); load_sound_set(3); current_sound_set = 3;
        }
        song("bonuslevel");
    }
}

void f2fcec(void)
{
    if (current_sound_set != 4) {
        if (sound_device != 0) { song_stop_wait(); sound_unload_all(); sound_close(); }
        sound_reinit(); load_sound_set(4); current_sound_set = 4;
    }
    song0("wingame");
}
