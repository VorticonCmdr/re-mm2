extern "C" {
/* song-a: module/tracker music engine, per-tick note/effect processing */

struct channel {                    /* 0x2c bytes */
    unsigned char wait;             /* 00  ticks until the next event */
    unsigned char note;             /* 01 */
    unsigned char sample;           /* 02 */
    unsigned char effect;           /* 03 */
    unsigned char param;            /* 04 */
    unsigned char new_sample;       /* 05 */
    unsigned char last_sample;      /* 06 */
    unsigned char finetune;         /* 07 */
    unsigned char slide_speed;      /* 08 */
    unsigned char action;           /* 09  0 update, 1 change voice, 2 play */
    signed char volume;             /* 0a */
    char pad0b;
    short period;                   /* 0c */
    short target;                   /* 0e  period to slide to */
    int offset;                     /* 10  sample start offset */
    short vib_speed;                /* 14 */
    short vib_depth;                /* 16 */
    short vib_pos;                  /* 18 */
    short trem_speed;               /* 1a */
    short trem_depth;               /* 1c */
    short trem_pos;                 /* 1e */
    short unused20;                 /* 20 */
    signed char out_volume;         /* 22 */
    char pad23;
    short out_period;               /* 24 */
    short pad26;
    unsigned voice;                 /* 28 */
};

struct instrument {                 /* 0x22 bytes */
    char name[0x20];
    unsigned char finetune;         /* 20 */
    unsigned char volume;           /* 21 */
};

struct song_data {
    char head[0x28];
    struct instrument inst[31];     /* 028 */
    char unused446[2];
    int channels;                   /* 448 */
    int loop_start;                 /* 44c */
    unsigned length;                /* 450 */
    unsigned char events[1];        /* 454 */
};

struct song {
    struct channel chan[32];        /* 000 */
    struct song_data *data;         /* 580 */
    unsigned pos;                   /* 584 */
    int channels;                   /* 588 */
    unsigned char tick;             /* 58c */
    unsigned char speed;            /* 58d */
    unsigned char tempo;            /* 58e */
    unsigned char no_tempo;         /* 58f */
    unsigned char unused590;        /* 590  the timer callback tests it, only ever 0 */
    unsigned char deep_vibrato;     /* 591 */
    char pad592[2];
    unsigned mode;                  /* 594 */
    unsigned samples[32];           /* 598 */
};

extern struct song *song_state;
extern int song_volume;
extern unsigned char song_playing;       /* 0x1871b0 */
extern struct song_data *song_table[];   /* 0x18a278 */
extern short song_sine_table[];
extern short song_period_table[16][36];

extern void sound_set_period(unsigned, unsigned);
extern void sound_set_volume(unsigned, unsigned);
extern void sound_play_from(unsigned, unsigned, unsigned, unsigned, unsigned);
extern void sound_change_voice(unsigned, unsigned, unsigned, unsigned);
extern void song_stop(void);
extern int song_pop(void);

/* select song and reset the player */
int f4ab50(int id, int mode)
{
    int i;
    struct channel *p;
    struct song_data *data = song_table[id];

    song_state->data = data;
    song_state->mode = mode;
    song_state->channels = data->channels;
    song_state->pos = 0;
    for (i = 0; i < song_state->channels; i++) {
        p = &song_state->chan[i];
        p->wait = 0;
        p->note = 0;
        p->sample = 0;
        p->effect = 0;
        p->param = 0;
        p->new_sample = 0;
        p->last_sample = 0;
        p->finetune = 0;
        p->volume = 0;
        p->period = 0;
        p->target = 0;
        p->offset = 0;
        p->slide_speed = 0;
        p->vib_speed = 0;
        p->vib_depth = 0;
        p->vib_pos = 0;
        p->trem_speed = 0;
        p->trem_depth = 0;
        p->trem_pos = 0;
        p->unused20 = 0x40;
        p->out_volume = 0;
        p->out_period = 0;
    }
    for (i = 0; i < 32; i++)
        song_state->chan[i].voice = -1;
    song_state->tick = 0;
    song_state->speed = 6;
    song_state->tempo = 125;
    song_state->no_tempo = 0;
    song_state->unused590 = 0;
    song_state->deep_vibrato = 0;
    song_playing = 0;
    return 0;
}

/* read event */
void f4acb0(int ch)
{
    struct channel *p = &song_state->chan[ch];
    unsigned char *q = &song_state->data->events[song_state->pos];
    unsigned char b;

    if (p->wait) {
        p->wait--;
    } else {
        b = *q++;
        if (b & 0x80) {
            p->wait = b & 0x7f;
            song_state->pos++;
        } else {
            p->note = b;
            b = *q++;
            if (b & 0x80) {
                p->new_sample = b & 0x7f;
                song_state->pos += 2;
            } else {
                p->new_sample = b;
                p->effect = *q++;
                p->param = *q++;
                song_state->pos += 4;
            }
        }
    }
    p->action = 0;
    if (p->new_sample) {
        p->sample = p->new_sample;
        p->last_sample = p->new_sample;
        p->out_volume = p->volume = song_state->data->inst[p->sample - 1].volume;
        p->finetune = song_state->data->inst[p->sample - 1].finetune;
        p->offset = 0;
        p->action = 1;
    }
    if (p->note) {
        p->vib_pos = 0;
        p->trem_pos = 0;
        if (p->effect == 7 || p->effect == 8) {
            p->target = song_period_table[p->finetune][p->note - 1];
        } else if (p->effect == 0x10) {
            p->period = song_period_table[p->finetune][p->note - 1];
            p->action = 0;
        } else {
            if (p->effect == 5)
                p->finetune = p->param & 0xf;
            if (p->effect == 6)
                p->offset += p->param << 8;
            p->out_period = p->period = song_period_table[p->finetune][p->note - 1];
            p->action = 2;
        }
    }
    switch (p->effect) {
    case 0:
        p->out_volume = p->volume = p->param;
        break;
    case 0x12:
        if (p->param > 0x1f && !song_state->no_tempo)
            song_state->tempo = p->param;
        else
            song_state->speed = p->param;
        break;
    case 3:
        p->period -= p->param;
        if (p->period < 0x71) p->period = 0x71;
        p->out_period = p->period;
        break;
    case 4:
        p->period += p->param;
        if (p->period > 0x358) p->period = 0x358;
        p->out_period = p->period;
        break;
    case 2:
        p->volume -= p->param;
        if (p->volume < 0) p->volume = 0;
        p->out_volume = p->volume;
        break;
    case 1:
        p->volume += p->param;
        if (p->volume > 0x40) p->volume = 0x40;
        p->out_volume = p->volume;
        break;
    }
}

/* find note: index of the first period not above the given one */
int f4af90(int period, int finetune)
{
    int i;
    for (i = 0; i < 36; i++)
        if (period >= song_period_table[finetune][i])
            return i;
    return -1;
}

/* slide to note */
void f4afd0(int ch)
{
    struct channel *p = &song_state->chan[ch];
    if (!p->target) return;
    if (p->period < p->target) {
        p->period += p->slide_speed;
        if (p->period >= p->target) {
            p->period = p->target;
            p->target = 0;
        }
    } else {
        p->period -= p->slide_speed;
        if (p->period <= p->target) {
            p->period = p->target;
            p->target = 0;
        }
    }
    p->out_period = p->period;
}

/* tremolo */
void f4b040(int ch)
{
    struct channel *p = &song_state->chan[ch];
    int v = song_sine_table[p->trem_pos] * p->trem_depth;
    p->out_volume = p->volume + (v >> 6);
    p->trem_pos = (p->trem_pos + p->trem_speed) & 0x3f;
}

/* vibrato */
void f4b080(int ch)
{
    struct channel *p = &song_state->chan[ch];
    int v = song_sine_table[p->vib_pos] * p->vib_depth;
    if (song_state->deep_vibrato)
        p->out_period = p->period + (v >> 6);
    else
        p->out_period = p->period + (v >> 7);
    p->vib_pos = (p->vib_pos + p->vib_speed) & 0x3f;
}

/* volume slide */
void f4b0e0(int ch)
{
    struct channel *p = &song_state->chan[ch];
    if (p->param >> 4) {
        p->volume += p->param >> 4;
        if (p->volume > 0x40) p->volume = 0x40;
    } else {
        p->volume -= p->param & 0xf;
        if (p->volume < 0) p->volume = 0;
    }
    p->out_volume = p->volume;
}

/* effects between events */
void f4b170(int ch)
{
    struct channel *p = &song_state->chan[ch];
    int n;

    switch (p->effect) {
    case 0xb:
        switch (song_state->tick % 3) {
        case 0:
            p->out_period = p->period;
            break;
        case 1:
            n = f4af90(p->period, p->finetune);
            if (n >= 0)
                p->out_period = song_period_table[p->finetune][n + (p->param >> 4)];
            break;
        case 2:
            n = f4af90(p->period, p->finetune);
            if (n >= 0)
                p->out_period = song_period_table[p->finetune][n + (p->param & 0xf)];
            break;
        }
        break;
    case 0xc:
        p->period -= p->param;
        if (p->period < 0x71) p->period = 0x71;
        p->out_period = p->period;
        break;
    case 0xd:
        p->period += p->param;
        if (p->period > 0x358) p->period = 0x358;
        p->out_period = p->period;
        break;
    case 7:
        if (p->param) p->slide_speed = p->param;
        f4afd0(ch);
        break;
    case 9:
        if (p->param >> 4) p->vib_speed = p->param >> 4;
        if (p->param & 0xf) p->vib_depth = p->param & 0xf;
        f4b080(ch);
        break;
    case 0x13:
        if (p->param >> 4) p->trem_speed = p->param >> 4;
        if (p->param & 0xf) p->trem_depth = p->param & 0xf;
        f4b040(ch);
        break;
    case 8:
        f4afd0(ch);
        f4b0e0(ch);
        break;
    case 0xa:
        f4b080(ch);
    case 0xe:
        f4b0e0(ch);
        break;
    case 0xf:
        if (p->param && song_state->tick % p->param == 0)
            p->action = 2;
        break;
    case 0x11:
        if (song_state->tick == p->param) {
            p->volume = 0;
            p->out_volume = p->volume;
        }
        break;
    case 0x10:
        if (song_state->tick == p->param) {
            p->out_period = p->period;
            p->action = 2;
        }
        break;
    }
}

/* tick */
void f4b3b0(void)
{
    int i, sum;
    struct channel *p;

    if (song_state->pos >= song_state->data->length) {
        for (i = 0, sum = 0; i < song_state->channels; i++)
            sum += song_state->chan[i].wait;
        if (sum == 0) {
            switch (song_state->mode & 3) {
            case 0:
                song_stop();
                return;
            case 1:
                song_state->pos = song_state->data->loop_start;
                return;
            case 2:
                if (song_pop()) return;
            default:
                song_stop();
                return;
            }
        }
    }

    for (i = 0; i < song_state->channels; i++) {
        p = &song_state->chan[i];
        p->out_volume = p->volume;
        p->out_period = p->period;
    }

    if (++song_state->tick >= song_state->speed) {
        song_state->tick = 0;
        for (i = 0; i < song_state->channels; i++)
            f4acb0(i);
    } else {
        for (i = 0; i < song_state->channels; i++)
            f4b170(i);
    }

    for (i = 0; i < song_state->channels; i++) {
        p = &song_state->chan[i];
        if (p->action) {
            if (p->action == 1)
                sound_change_voice(p->voice, song_state->samples[p->sample], p->out_volume, p->out_period);
            else if (p->action == 2)
                sound_play_from(p->voice, song_state->samples[p->sample], p->offset,
                                p->out_volume * song_volume >> 6, p->out_period);
            p->action = 0;
        } else {
            sound_set_volume(p->voice, song_volume * p->out_volume >> 6);
            sound_set_period(p->voice, p->out_period);
        }
    }
}

}
