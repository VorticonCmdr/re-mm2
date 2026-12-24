
extern "C" {
/* cdwrap module: 6 tail-call wrappers around the real CD functions.
   Each compiles to a single 5-byte E9 JMP (tail call). */

extern int  cd_init(void);
extern int  cd_play_track(int track);
extern void cd_pause(void);
extern void cd_resume(void);
extern void cd_stop(void);
extern void cd_set_volume(int vol);

int f49150(void)
{
    return cd_init();
}

int f49160(int track)
{
    return cd_play_track(track);
}

void f49170(void)
{
    cd_pause();
}

void f49180(void)
{
    cd_resume();
}

void f49190(void)
{
    cd_stop();
}

void f491e0(int vol)
{
    cd_set_volume(vol);
}

}
