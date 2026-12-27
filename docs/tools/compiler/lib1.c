/* rebuilt pieces of the CD and sound libraries */
#include <string.h>
#include <conio.h>
void f43950(void); void f42f00(unsigned, unsigned char *, unsigned char *, unsigned char *);
extern int playing, paused, pos0, pos1, end1, end0;
extern int cd_get_position(void);
extern void cd_stop_play(void), cd_play_range(int, int), cd_lock_door(int);
extern void cd_read_volume(unsigned char *), cd_write_volume(unsigned char *);
extern int disc_info(void); extern void track_info(short);
extern unsigned char first, last, ctrl; extern int tstart, leadout;
#pragma pack(1)
extern int cards, tab[]; extern int p_voice, p_reg, p_word, p_mix; extern int mixc;
void f42f00(unsigned int a, unsigned char *m, unsigned char *s, unsigned char *f)
{ *f = a; *s = (a & 0xff00) >> 8; *m = (a & 0xff0000) >> 16; }
int f42f30(unsigned int a)
{ unsigned char f, s, m; f42f00(a, &m, &s, &f); return m * 4500 + s * 75 + f - 150; }
int f42fa0(int a) { return ((a >> 4) << 16) + (a & 15); }
int f437e0(int t)
{
    f43950();
    playing = 0; paused = 0;
    if (!disc_info()) return 0;
    {
        if (t < first || t > last) return 0;
        track_info((short)t);
        if (ctrl == 0x40) return 0;
        pos0 = tstart;
        if (t + 1 > last) end1 = leadout;
        else { track_info((short)(t + 1)); end1 = tstart; track_info((short)t); }
        cd_lock_door(1);
        cd_play_range(pos0, end1);
        playing = 1;
        return 1;
    }
}
void f438f0(void) { if (playing && !paused) { pos1 = cd_get_position(); cd_stop_play(); } paused = 1; }
void f43920(void) { if (playing && paused) cd_play_range(pos1, end1); paused = 0; }
void f43950(void) { cd_stop_play(); cd_lock_door(0); playing = 0; paused = 0; }
void f43970(int v)
{ unsigned char b[9]; if (v < 0) v ^= v; if (v > 255) v = 255; cd_read_volume(b); b[2] = v; b[4] = v; cd_write_volume(b); }
void f45880(void) { mixc &= ~2; outp(p_mix, mixc); }
void f458a0(void) { mixc |= 2; outp(p_mix, mixc); }

extern int freqtab[], nvoice;
void cli_(void);
#pragma aux cli_ = "pushfd" "cli";
void sti_(void);
#pragma aux sti_ = "popfd";
void f45830(int v, unsigned hz)
{
    unsigned r = freqtab[nvoice], fc;
    fc = (((hz << 9) + (r >> 1)) / r) << 1;
    cli_(); outp(p_voice, v); outp(p_reg, 1); outpw(p_word, fc); sti_();
}
extern int in_use, song_dev, open_mask;
extern void s1(void), s2(void), s3(void), song_stop(void), set1(void *), set2(void *), set3(void *), tick(void);
int f47c90(unsigned d)
{
    if (d == 0) return 0;
    if (d & (d - 1)) return 0;
    if (!(open_mask & d)) return 0;
    song_stop();
    switch (song_dev) { case 2: s3(); break; case 4: s1(); break; case 16: s2(); break; }
    song_dev = 0;
    switch (d) {
    case 4: set1(tick); song_dev = d; return 0;
    case 16: set2(tick); song_dev = d; return 0;
    case 2: set3(tick); song_dev = d; return 0;
    }
    return -10;
}
extern unsigned char *rq, *rv; extern unsigned char drive; extern short stat;
extern int farptr(void *); extern void sendrq(unsigned char *);
void f43050(unsigned char *out)
{
    rv[0] = 4; rq[0] = 0x1e; rq[1] = drive; rq[2] = 3;
    *(int *)(rq + 22) = 0; *(short *)(rq + 20) = *(int *)(rq + 22); rq[13] = rq[20];
    *(int *)(rq + 14) = farptr(rv); *(short *)(rq + 18) = 9; sendrq(rq);
    stat = *(short *)(rq + 3); memcpy(out, rv, 9);
}
void f43100(unsigned char *in)
{
    memcpy(rv, in, 9); rv[0] = 3; rq[0] = 0x1e; rq[1] = drive; rq[2] = 12;
    *(int *)(rq + 22) = 0; *(short *)(rq + 20) = *(int *)(rq + 22); rq[13] = rq[20];
    *(int *)(rq + 14) = farptr(rv); *(short *)(rq + 18) = 9; sendrq(rq);
    stat = *(short *)(rq + 3);
}
