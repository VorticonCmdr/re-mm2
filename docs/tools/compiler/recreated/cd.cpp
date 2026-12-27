#include <i86.h>
#include <string.h>
extern "C" {
/* MSCDEX CD-ROM audio control (module cd) */

/* shared driver request buffers (DOS-allocated) */
extern unsigned char *rq;      /* 0x17f0d8 */
extern unsigned char *rv;      /* 0x17f0ac */
extern unsigned char *rpos;    /* 0x17f0dc */
extern unsigned char *rdisc;   /* 0x17f0e4 */
extern unsigned char *dbuf;    /* 0x17f0e8 */
extern unsigned char *rtrk;    /* 0x17f0ec */
extern unsigned char *rlock;   /* 0x17f0f4 */
extern unsigned char *rplay;   /* 0x17f0fc */
extern unsigned char *rstop;   /* 0x17f100 */
extern unsigned char *b0e0;    /* 0x17f0e0 */
extern unsigned char *b0f0;    /* 0x17f0f0 */
extern unsigned char *b0f8;    /* 0x17f0f8 */
extern unsigned char *b104;    /* 0x17f104 */
extern unsigned char *b0a8;    /* 0x17f0a8 */

extern int  drive;             /* 0x17f108: subunit */
extern unsigned int  drive32;  /* 0x17f10c */
extern unsigned short stat;    /* 0x17f0d3 */

extern unsigned char first;    /* 0x17f0b9 */
extern unsigned char last;     /* 0x17f0ba */
extern unsigned char lo_m;     /* 0x17f0bb */
extern unsigned char lo_s;     /* 0x17f0bc */
extern unsigned char lo_f;     /* 0x17f0bd */
extern int  leadout;           /* 0x17f0be */
extern unsigned char discinfo[6]; /* 0x17f0c9 */

extern int  tstart;            /* 0x17f0b4 */
extern short trackno;          /* 0x17f0b2 */
extern unsigned char ctrl;     /* 0x17f0b8 */

extern unsigned char mnum;     /* 0x17f0b0 */
extern unsigned char mdrv;     /* 0x17f0b1 */

extern int cd_ready;           /* 0x17f0a4 */
extern int g110;               /* 0x17f110: playing */
extern int g114;               /* 0x17f114: paused */
extern int play_end;           /* 0x17f118 */
extern int pause_pos;          /* 0x7d248 */
extern int play_start;         /* 0x7d24c, -1 at start */

/* externs implemented elsewhere */
extern unsigned char *cd_alloc_dos_memory(unsigned); /* f435e0 */

/* forward decls for intra-module calls */
void f42e60(unsigned char *rqp);
int  f42f30(unsigned a);
short f43460(void);
void f433d0(void);
void f43370(int a, int b);
void f43440(void);
void f43950(void);

/* f42e60 cd_send_request: INT 2F AX=1510 via DPMI simulate-real-mode-int */
void f42e60(unsigned char *rqp)
{
    static struct {
        unsigned int edi, esi, ebp, resv, ebx, edx, ecx, eax;
        unsigned short flags, es, ds, fs, gs, ip, cs, sp, ss;
    } R;
    static union REGS r;
    static struct SREGS sr;

    R.eax = 0x1510;
    R.ecx = drive32;
    R.ebx = (unsigned)rqp & 0xf;
    R.es  = (unsigned short)((int)rqp >> 4);
    r.w.ax = 0x300;
    r.h.bl = 0x2f;
    r.h.bh = 0;
    r.w.cx = 0;
    {
        void __far *fp = (void __far *)&R;
        sr.es = FP_SEG(fp);
        r.x.edi = FP_OFF(fp);
    }
    do {
        int386x(0x31, &r, &r, &sr);
    } while ((*(unsigned short *)(rqp + 3) & 0x100) == 0);
}

/* f42f00 cd_split_msf */
void f42f00(unsigned a, unsigned char *m, unsigned char *s, unsigned char *f)
{
    *f = a;
    *s = (a & 0xff00) >> 8;
    *m = (a & 0xff0000) >> 16;
}

/* f42f30 cd_msf_to_sector */
int f42f30(unsigned a)
{
    unsigned char m, s, f;
    f42f00(a, &m, &s, &f);
    a = m * 4500;
    a += s * 75;
    a += f - 150;
    return a;
}

/* f42fa0 real_far_pointer: linear address to segment:offset */
int f42fa0(int a)
{
    return ((a >> 4) << 16) + (a & 15);
}

/* f42fb0 cd_get_position */
int f42fb0(void)
{
    unsigned char *p1, *p2;
    rq[0] = 0x1e; rq[1] = drive; rq[2] = 3;
    p1 = rq;
    *(int *)(rq + 22) = 0;
    p2 = rq;
    *(short *)(rq + 20) = *(short *)(p1 + 22);
    rq[13] = p2[20];
    *(int *)(rq + 14) = f42fa0((int)rpos);
    *(short *)(rq + 18) = 6;
    rpos[0] = 1; rpos[1] = 0;
    f42e60(rq);
    stat = *(short *)(rq + 3);
    return *(int *)(rpos + 2);
}

/* f43050 cd_read_volume */
void f43050(unsigned char *out)
{
    unsigned char *p1, *p2;
    rv[0] = 4; rq[0] = 0x1e; rq[1] = drive; rq[2] = 3;
    p1 = rq;
    *(int *)(rq + 22) = 0;
    p2 = rq;
    *(short *)(rq + 20) = *(short *)(p1 + 22);
    rq[13] = p2[20];
    *(int *)(rq + 14) = f42fa0((int)rv);
    *(short *)(rq + 18) = 9;
    f42e60(rq);
    stat = *(short *)(rq + 3);
    memcpy(out, rv, 9);
}

/* f43100 cd_write_volume */
void f43100(unsigned char *in)
{
    unsigned char *p1, *p2;
    memcpy(rv, in, 9);
    rv[0] = 3; rq[0] = 0x1e; rq[1] = drive; rq[2] = 12;
    p1 = rq;
    *(int *)(rq + 22) = 0;
    p2 = rq;
    *(short *)(rq + 20) = *(short *)(p1 + 22);
    rq[13] = p2[20];
    *(int *)(rq + 14) = f42fa0((int)rv);
    *(short *)(rq + 18) = 9;
    f42e60(rq);
    stat = *(short *)(rq + 3);
}

/* f431b0 cd_read_disc_info */
void f431b0(void)
{
    rdisc[0] = 0x1a; rdisc[1] = drive; rdisc[2] = 3; rdisc[13] = 0;
    *(short *)(rdisc + 20) = 0;
    *(int *)(rdisc + 22) = 0;
    *(int *)(rdisc + 14) = f42fa0((int)dbuf);
    *(short *)(rdisc + 18) = 7;
    dbuf[0] = 10;
    f42e60(rdisc);
    memcpy(discinfo, dbuf + 1, 6);
    first = dbuf[1];
    last = dbuf[2];
    f42f00(*(int *)(dbuf + 3), &lo_m, &lo_s, &lo_f);
    leadout = f42f30(*(int *)(dbuf + 3));
    stat = *(short *)(rdisc + 3);
}

/* f432a0 cd_read_track_info */
void f432a0(short track)
{
    unsigned char *p1, *p2;
    rq[0] = 0x1e; rq[1] = drive; rq[2] = 3; rq[13] = 0;
    p1 = rq;
    *(int *)(rq + 22) = 0;
    p2 = rq;
    *(short *)(rq + 20) = *(short *)(p1 + 22);
    rq[13] = p2[20];
    *(int *)(rq + 14) = f42fa0((int)rtrk);
    *(short *)(rq + 18) = 7;
    rtrk[0] = 0xb;
    rtrk[1] = (unsigned char)track;
    f42e60(rq);
    stat = *(short *)(rq + 3);
    tstart = f42f30(*(int *)(rtrk + 2));
    trackno = track;
    ctrl = rtrk[6] & 0xd0;
}

/* f43370 cd_request_play */
void f43370(int a, int b)
{
    rplay[0] = 0x16; rplay[1] = drive; rplay[2] = 0x84; rplay[13] = 0;
    *(int *)(rplay + 14) = a;
    *(int *)(rplay + 18) = b - a;
    f42e60(rplay);
    stat = *(short *)(rplay + 3);
}

/* f433d0 cd_request_stop */
void f433d0(void)
{
    rstop[0] = 0xd; rstop[1] = drive; rstop[2] = 0x85;
    f42e60(rstop);
    stat = *(short *)(rstop + 3);
}

/* f43410 cd_play_range */
void f43410(int a, int b)
{
    do {
        f43370(a, b);
    } while ((stat & 0x200) == 0);
}

/* f43440 cd_stop_play */
void f43440(void)
{
    do {
        f433d0();
    } while ((stat & 0x200) != 0);
}

/* f43460 cd_check_mscdex: INT 2F AX=1500 */
short f43460(void)
{
    static struct {
        unsigned int edi, esi, ebp, resv, ebx, edx, ecx, eax;
        unsigned short flags, es, ds, fs, gs, ip, cs, sp, ss;
    } R;
    static union REGS r;
    static struct SREGS sr;

    R.eax = 0x1500;
    R.ebx = 0;
    r.w.ax = 0x300;
    r.h.bl = 0x2f;
    r.h.bh = 0;
    r.w.cx = 0;
    {
        void __far *fp = (void __far *)&R;
        sr.es = FP_SEG(fp);
        r.x.edi = FP_OFF(fp);
    }
    int386x(0x31, &r, &r, &sr);
    if ((R.ebx & 0xffff) == 0)
        return 0;
    mnum = (unsigned char)R.ebx;
    mdrv = (unsigned char)R.ecx;
    drive32 = (unsigned char)mdrv;
    f431b0();
    return 1;
}

/* f43510 cd_lock_door */
void f43510(unsigned char lock)
{
    rq[0] = 0x1e; rq[1] = drive; rq[2] = 0xc; rq[13] = 0;
    *(int *)(rq + 14) = f42fa0((int)rlock);
    *(short *)(rq + 18) = 2;
    rlock[0] = 1;
    rlock[1] = lock;
    f42e60(rq);
    stat = *(short *)(rq + 3);
}

/* f43590 cd_read_disc_info_retry (part of cd module; sits before cd_init) */
int f43590(void)
{
    int n = 0;
    do {
        f431b0();
        n++;
    } while (stat == 0x8102 && n < 500);
    if (n == 500)
        return 0;
    if (last > 30)
        last = 35;
    return 1;
}

/* f435e0 cd_alloc_dos_memory (part of cd module; sits before cd_init) */
int f435e0(int n)
{
    union REGS r;
    r.x.eax = 0x100;
    r.x.ebx = (n + 15) >> 4;
    int386(0x31, &r, &r);
    if (r.x.cflag)
        return 0;
    return (r.x.eax & 0xffff) << 4;
}

/* f43630 cd_init */
int f43630(void)
{
    if (cd_ready == 0) {
        rq    = cd_alloc_dos_memory(0x1e);
        rpos  = cd_alloc_dos_memory(6);
        b0e0  = cd_alloc_dos_memory(0xb);
        rdisc = cd_alloc_dos_memory(0x1a);
        dbuf  = cd_alloc_dos_memory(7);
        rtrk  = cd_alloc_dos_memory(7);
        b0f0  = cd_alloc_dos_memory(5);
        rlock = cd_alloc_dos_memory(2);
        b0f8  = cd_alloc_dos_memory(0x18);
        rplay = cd_alloc_dos_memory(0x16);
        rstop = cd_alloc_dos_memory(0xd);
        b104  = cd_alloc_dos_memory(1);
        b0a8  = cd_alloc_dos_memory(0xb);
        rv    = cd_alloc_dos_memory(9);
        cd_ready = 1;
    }
    if (!f43460())
        return 0;
    g110 = 0;
    g114 = 0;
    f43440();
    return 1;
}

/* f43750 cd_is_playing */
int f43750(void)
{
    return g110;
}

/* f43760 cd_set_drive: drive letter, must be one of the MSCDEX drives.
   With the option -j (char is signed) plain char and 'a' give the same bytes. */
int f43760(signed char c)
{
    int n;
    if (c >= (signed char)'a' && c <= (signed char)'z') n = c - 'a';
    else if (c >= (signed char)'A' && c <= (signed char)'Z') n = c - 'A';
    else return 0;
    if (n < mdrv || n >= mdrv + mnum) return 0;
    drive32 = n;
    return 1;
}

/* f437c0 cd_set_subunit: 0 to 9 */
int f437c0(int n)
{
    if (n < 0 || n >= 10) return 0;
    drive = n;
    return 1;
}

/* f437e0 cd_play_track */
int f437e0(int track)
{
    f43950();
    g110 = 0;
    g114 = 0;
    if (!f43590()) return 0;
    if (track < first || track > last) return 0;
    f432a0((short)track);
    if (ctrl == 0x40) return 0;         /* data track */
    play_start = tstart;
    if (track + 1 > last) {
        play_end = leadout;
    } else {
        f432a0((short)(track + 1));
        play_end = tstart;
        f432a0((short)track);
    }
    f43510(1);
    f43410(play_start, play_end);
    g110 = 1;
    return 1;
}

/* f438b0 cd_replay: the last track again from its start */
void f438b0(void)
{
    if (play_start < 0) return;
    f43510(1);
    f43410(play_start, play_end);
    g114 = 0;
    g110 = 1;
}

/* f438f0 cd_pause */
void f438f0(void)
{
    if (g110 && !g114) {
        pause_pos = f42fb0();
        f43440();
    }
    g114 = 1;
}

/* f43920 cd_resume */
void f43920(void)
{
    if (g110 && g114) f43410(pause_pos, play_end);
    g114 = 0;
}

/* f43950 cd_stop */
void f43950(void)
{
    f43440();
    f43510(0);
    g110 = 0;
    g114 = 0;
}

/* f43970 cd_set_volume: 0 to 255 */
void f43970(int v)
{
    unsigned char b[9];
    if (v < 0) v = 0;
    if (v > 255) v = 255;
    f43050(b);
    b[2] = v;
    b[4] = v;
    f43100(b);
}

/* f439b0 cd_get_volume */
int f439b0(void)
{
    unsigned char b[9];
    f43050(b);
    return b[2];
}

}
