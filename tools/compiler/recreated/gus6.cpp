#include <conio.h>
#include <string.h>
extern "C" {
/* rebuilt GUS sample-upload / loader / input-switch / stream module (gus6)
   Watcom C++ 10.0a, -4r -s -oilt -oo */

#pragma pack(1)

/* flags helpers */
void cli_(void);
#pragma aux cli_ = "pushfd" "cli";
void sti_(void);
#pragma aux sti_ = "popfd";

/* port globals (dword access -> int) */
extern int p_sel;       /* 0x1817c4 */
extern int p_reg;       /* 0x1817c8 */
extern int p_data;      /* 0x1817cc */
extern int p_dram_hi;   /* 0x1817d0 */

/* config / state globals */
extern int cfg_dma_a;       /* 0x181774 */
extern volatile int gus_dma_flags;   /* 0x1817fc */
extern int gus_nvoices;     /* 0x181770 */
extern char *dma_buf;         /* 0x18176c  DMA scratch buffer */
extern int dma_buf_size;    /* 0x7d524 */

/* stream globals */
extern char *stream_buf;       /* 0x1820dc */
extern int stream_buf_size;  /* 0x7df10 */
extern int stream_voice;     /* 0x7df14 */
extern int stream_addr;      /* 0x1820cc */
extern int stream_len;       /* 0x1820d0 */
extern int stream_active;    /* 0x1820d4 */
extern void (*stream_cb)(char *buf, int len); /* 0x1820d8 */
extern void (*cb_v1)(int voice);  /* 0x18179c */

/* per-DMA-channel descriptor; stride 0x54, base @0x7d268 */
typedef struct {
    char          pad00[0x50];
    unsigned char f50;
    char          pad51[3];
} dma_chan;
extern dma_chan dma_tab[];

/* per-sample table at 0x17ff6c, 16 bytes each */
struct gsamp { int f0; int f4; int f8; unsigned char fc; unsigned char pad[3]; };
extern struct gsamp gus_samples[];

/* signature strings */
extern char sig1[];     /* 0x7ef8f */
extern char sig2[];     /* 0x7ef94 */

/* callees */
extern void gus_start_play_dma(unsigned v);
extern int  gus_dma_program(int a, int mode, int b, int chan);
extern void gus_wait_dma(void);
extern unsigned gus_poke(int addr, unsigned val);
extern unsigned char gus_peek(int addr);
extern void gus_poke_block(int addr, unsigned char *p, int n);
extern int  gus_alloc(int n);
extern unsigned char gus_delay(void);
extern int  sound_add_sample_name(char *p);
extern char *alloc_dma_buffer(int size, int align);
extern int fread_(void *ptr, unsigned size, unsigned n, void *file);
extern int  strncmp_(char *a, char *b, unsigned n);
extern void sound_unpack_spl2(void *dst, void *src, int n, char *acc);
extern void gus_play(int a, int b, int c, int d, int e);
extern void gus_reset_memory(void);
extern void gus_line_out_on(void);
extern void gus_line_out_off(void);
extern void gus_line_in_on(void);
extern void gus_line_in_off(void);
extern void gus_mic_on(void);
extern void gus_mic_off(void);
extern void gus_set_frequency(int v, int hz);
extern void gus_stop_voice(int v);
extern void gus_start_voice(int a, int b, int c, int d, int e);
extern void gus_set_stereo(int s);

/* forward decls (same TU) */
int f46c10(int buf, int len, unsigned addr, unsigned char flags, int wait);
int f46d10(int buf, int len, unsigned addr, unsigned char flags, int wait);
void f46dd0(void *file, int addr, unsigned count, int mode);

/* 0x46c10 : gus_start_upload */
int f46c10(int buf, int len, unsigned addr, unsigned char flags, int wait)
{
    dma_chan *c;
    int mode;
    int r, t;

    c = &dma_tab[cfg_dma_a];
    if (flags & 2) {
        if (flags & 1) mode = 3;
        else mode = 1;
    } else {
        if (flags & 1) mode = 4;
        else mode = 2;
    }
    flags &= 0xfe;
    r = gus_dma_program(buf, mode, len, cfg_dma_a);
    if (r == 1) {
        if (cfg_dma_a >= 4) {
            t = (int)addr >> 1;
            t &= 0x1ffff;
            addr &= 0xc0000;
            addr |= t;
        }
        cli_();
        outp(p_reg, 0x42);
        outpw(p_data, addr >> 4);
        sti_();
        gus_dma_flags |= 2;
        c->f50 = flags;
        gus_start_play_dma(flags);
        if (wait) gus_wait_dma();
        else gus_dma_flags |= 8;
        r = 1;
    }
    return r;
}

/* 0x46d10 : gus_upload_split */
int f46d10(int buf, int len, unsigned addr, unsigned char flags, int wait)
{
    unsigned addr2, end;
    int len2, buf2;
    int split;
    int r;

    split = 0;
    end = addr + len - 1;
    if ((addr >> 18) != (end >> 18)) {
        addr2 = (end >> 18) << 18;
        len2 = end - addr2;
        len -= len2;
        buf2 = buf + len;
        split = 1;
    }
    r = f46c10(buf, len, addr, flags, wait);
    if (r != 1) return r;
    if (split) {
        if (!wait) gus_wait_dma();
        r = f46c10(buf2, len2, addr2, flags, wait);
        if (r != 1) return r;
    }
    return 1;
}

/* 0x46db0 : gus_upload (thin wrapper) */
int f46db0(int buf, unsigned char flags, unsigned addr, int len, int wait)
{
    flags &= 0xfd;
    return f46d10(buf, len, addr, flags, wait);
}

/* 0x46dd0 : gus_upload_file */
void f46dd0(void *file, int addr, unsigned count, int mode)
{
    char acc;
    int chunk;
    int half;

    acc = 0;
    while (count != 0) {
        chunk = (int)count > dma_buf_size ? dma_buf_size : count;
        if (mode) {
            half = (chunk + 1) / 2;
            if (fread_(dma_buf + half, half, 1, file) != 1) return;
            sound_unpack_spl2(dma_buf, dma_buf + half, chunk, &acc);
        } else {
            if (fread_(dma_buf, chunk, 1, file) != 1) return;
        }
        gus_poke_block(addr, (unsigned char *)dma_buf, chunk);
        addr += chunk;
        count -= chunk;
    }
}

/* 0x46e90 : gus_ramp_sample_start, fades in the first 128 bytes */
void f46e90(int addr, int end)
{
    int i, n;

    n = 0x80;
    if (end - addr < n) n = end - addr;
    for (i = 0; i < n; i++)
        gus_poke(addr + i, (unsigned char)((signed char)gus_peek(addr + i) * i / n));
}

/* 0x46ee0 : gus_ramp_sample_end, fades out the last 128 bytes */
void f46ee0(int addr, int end)
{
    int i, n;

    n = 0x80;
    if (end - addr < n) n = end - addr;
    for (i = 0; i < n; i++)
        gus_poke(end - 1 - i, (unsigned char)((signed char)gus_peek(end - 1 - i) * i / n));
}

/* 0x46f30 : sound_load_sample_gus */
struct gus_hdr {
    char tag[8];
    char name[0x20];
    int  len0;
    int  len1;
};

int f46f30(void *file, int mode)
{
    struct gus_hdr hdr;
    int id, addr, len0, len1, n, i;

    if (dma_buf == 0) {
        dma_buf = alloc_dma_buffer(dma_buf_size, 0x100);
        if (dma_buf == 0) return -4;
        for (i = 0; i < 384; i++) gus_samples[i].f0 = -1;
    }
    if (fread_(&hdr, 0x30, 1, file) != 1) return -3;
    if (strncmp_((char *)&hdr, sig1, 4) != 0 &&
        strncmp_((char *)&hdr, sig2, 4) != 0) return -3;
    id = sound_add_sample_name(hdr.name);
    if (id < 0) return id;
    if (gus_samples[id].f0 >= 0) return 0;
    len0 = hdr.len0;
    len1 = hdr.len1;
    if (hdr.len0 == hdr.len1) gus_samples[id].fc = 0;
    else gus_samples[id].fc = 8;
    addr = gus_alloc(len1 + 0x20);
    if (addr < 0) return addr;
    gus_samples[id].f0 = addr;
    gus_samples[id].f4 = addr + hdr.len0;
    gus_samples[id].f8 = addr + len1;
    f46dd0(file, addr, len1, mode);
    if (gus_samples[id].fc & 8) {
        f46e90(gus_samples[id].f0, gus_samples[id].f4);
        n = len1 - len0;
        for (i = 0; i < 0x20; i++)
            gus_poke(gus_samples[id].f8 + i, gus_peek(gus_samples[id].f4 + i % n));
    } else {
        f46e90(gus_samples[id].f0, gus_samples[id].f8);
        f46ee0(gus_samples[id].f0, gus_samples[id].f8);
        for (i = 0; i < 0x20; i++)
            gus_poke(gus_samples[id].f8 + i, gus_peek(gus_samples[id].f0));
    }
    return 1;
}

/* 0x47140 : gus_silence_all */
void f47140(void)
{
    int i;
    int off;

    for (i = 0; i < gus_nvoices / 2; i++) {
        gus_play(i, 0, 0, 0, 0);
    }
    off = 0;
    do {
        *(int *)((char *)gus_samples + off) = -1;
        off += 0x10;
    } while (off != 0x1800);
    gus_reset_memory();
}

/* 0x471a0 : gus_switch_input */
int f471a0(unsigned input, int left, int right)
{
    if ((left + right) / 2 >= 0x80) {
        switch (input) {
        case 0: gus_line_out_on(); break;
        case 3: gus_line_in_on(); break;
        case 4: gus_mic_on(); break;
        default: return 0;
        }
    } else {
        switch (input) {
        case 0: gus_line_out_off(); break;
        case 3: gus_line_in_off(); break;
        case 4: gus_mic_off(); break;
        default: return 0;
        }
    }
    return 1;
}

/* 0x47220 : gus_read_position */
unsigned f47220(int voice)
{
    int hi, lo, a, b;
    unsigned pos, hold;
    unsigned char st;

    cli_();
    outp(p_sel, voice);
    outp(p_reg, 0x8a);
    hi = inpw(p_data);
    outp(p_reg, 0x8b);
    lo = inpw(p_data);
    outp(p_reg, 0x80);
    st = inp(p_dram_hi);
    sti_();
    a = hi >> 9;
    b = ((hi & 0x1ff) << 7) | ((lo >> 9) & 0x7f);
    pos = (a << 16) + b;
    if (st & 4) {
        hold = pos & 0xc0000;
        pos <<= 1;
        pos &= 0x3ffff;
        pos |= hold;
    }
    return pos & 0xfffff;
}

/* moves the loop of the stream voice. flags as in gus_start_voice: bit 0 = set the rollover bit (4) of register 0Dh, bits 2-7 = voice control.
   Flag 1: play on into the second half; else loop at the end of the second half. */
static inline void stream_set_loop(int voice, int start, unsigned char flags)
{
    int end;
    unsigned char ctl;
    if (flags & 1) end = stream_addr + stream_len + 0x1f;
    else end = stream_len * 2 + stream_addr + 0x1f;
    cli_();
    outp(p_sel, voice);
    outp(p_reg, 0x8d);
    ctl = inp(p_dram_hi);
    if (flags & 1) ctl |= 4;
    else ctl &= 0xfb;
    outp(p_reg, 0xd);
    outp(p_dram_hi, ctl);
    gus_delay();
    outp(p_dram_hi, ctl);
    outp(p_reg, 2);
    outpw(p_data, (start >> 7) & 0x1fff);
    outp(p_reg, 3);
    outpw(p_data, (start & 0x7f) << 9);
    outp(p_reg, 4);
    outpw(p_data, (end >> 7) & 0x1fff);
    outp(p_reg, 5);
    outpw(p_data, (end & 0x7f) << 9);
    outp(p_sel, voice);
    outp(p_reg, 0);
    outp(p_dram_hi, flags & 0xfc);
    sti_();
}

/* 0x472c0 : gus_stream_service, called with a voice number when a voice reaches its end; refills the half that is not playing */
void f472c0(int voice)
{
    int pos, start;

    if (voice != stream_voice) return;
    cb_v1 = 0;
    do {
        pos = f47220(voice);
    } while (pos != f47220(voice));
    stream_active = pos >= stream_addr + stream_len;
    start = stream_addr + 0x1f;
    switch (stream_active) {
    case 0:
        stream_set_loop(voice, start, 0x21);
        if (stream_cb) stream_cb(stream_buf, stream_len);
        else memset(stream_buf, 0x80, stream_len);
        gus_poke(stream_addr + 0x1f, (unsigned char)(*(stream_len - 1 + stream_buf) ^ 0x80));
        f46db0((int)stream_buf, 0x80, stream_addr + stream_len + 0x20, stream_len, 0);
        break;
    case 1:
        stream_set_loop(voice, start, 0x28);
        if (stream_cb) stream_cb(stream_buf, stream_len);
        else memset(stream_buf, 0x80, stream_len);
        f46db0((int)stream_buf, 0x80, stream_addr + 0x20, stream_len, 0);
        break;
    }
    stream_active ^= 1;
    cb_v1 = f472c0;
}

/* 0x475c0 : gus_stream_set_callback */
void f475c0(void (*param_1)(char *buf, int len))
{
    stream_cb = param_1;
}

/* 0x475d0 : gus_stream_open */
int f475d0(int voice, int rate, int div)
{
    int n;
    int addr;
    int i;

    if (stream_buf == 0) {
        stream_buf = alloc_dma_buffer(stream_buf_size, 0x100);
        if (stream_buf == 0) return -4;
    }
    n = rate / div;
    n = (n + 0x1f) & ~0x1f;
    if (n > stream_buf_size) n = stream_buf_size;
    gus_stop_voice(voice);
    addr = gus_alloc(n * 2 + 0x20);
    stream_addr = addr;
    stream_len = n;
    stream_active = 1;
    stream_cb = 0;
    stream_voice = voice;
    for (i = 0; i < stream_len * 2 + 0x20; i++) gus_poke(stream_addr + i, 0);
    gus_set_frequency(voice, rate);
    cb_v1 = f472c0;
    gus_set_stereo(0);
    gus_start_voice(voice, addr, addr + 0x1f, addr + n + 0x1f, 0x21);
    return rate;
}

}
