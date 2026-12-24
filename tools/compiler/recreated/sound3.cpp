#include <string.h>
extern "C" {
/* sound3 — sound configuration: block rate, unload, channel map,
   quality, sample/song name tables, options. */


struct chan { unsigned int dev; unsigned int val; };
struct name_entry { char name[0x20]; };

/* --- globals --- */
extern unsigned int open_sound_devices;   /* 0x18395c */
extern int song_dev;                       /* 0x183960 */

extern int block_rate_val;                 /* 0x7df8c */
extern int quality_lo;                     /* 0x7df94 */
extern int quality_hi;                     /* 0x7df60 */
extern int opt_100;                        /* 0x7df88 */
extern int opt_200;                        /* 0x7df64 */
extern int opt_100_now;                    /* 0x7df90 */
extern int opt_200_now;                    /* 0x7df68 */

extern struct chan sound_channel_map[];    /* 0x186f80 */

extern struct name_entry song_names[];     /* 0x183974 */
extern struct name_entry sample_names[];   /* 0x183f78 */
extern int song_count;                     /* 0x183f74 */
extern int sample_count;                   /* 0x186f78 */
extern int sample_cursor;                  /* 0x7dfa4 */
extern int next_sample_cursor;             /* 0x7dfa8 (songs) */
extern int sound_show_timing;              /* 0x186f7c */
extern int timer_running;                  /* 0x183970 */
extern void (*timer_hook_a)(void);         /* 0x17ff64 */
extern void (*timer_hook_b)(void);         /* 0x17ff68 */

/* --- callees --- */
extern void sb_set_block_rate(int);
extern void gus_mixer_clear_song_callback(void);
extern void sb_mixer_clear_song_callback(void);
extern void mixer_forget_samples(void);
extern void gus_stop_song_timer(void);
extern void gus_silence_all(void);
extern void beep_silence_all(void);
extern void sound_pool_reset(void);
extern void song_reset_stack(void);
extern void sound_clear_channel_map(void);
extern unsigned int song_map_channel(unsigned int, int);
extern unsigned int gus_switch_input(unsigned int, unsigned int, unsigned int);
extern unsigned int sb_set_volumes(unsigned int, unsigned int, unsigned int);
extern int strcmp_(char *, char *);
extern void gus_set_volume_step(int, int);
extern void gus_set_pan(unsigned int, int);
extern void timer_open(void);
extern void timer_close(void);
extern void timer_set_rate(int);           /* 0x44db0 */
extern void timer_set_next_rate(int);      /* 0x44df0 */
extern void timer_set_divider(int);        /* 0x44e00 */
extern void timer_reset_rate(void);        /* 0x44e20 */
extern void timer_set_polled(int);         /* 0x44b80 */
extern void timer_poll(void);              /* 0x44b90 */
extern void gus_stream_set_callback(void *);
extern void sb_set_fill_callback(void *);
extern int cd_is_playing(void);
extern void cd_replay(void);
extern int cd_set_subunit(int);
extern int cd_set_drive(signed char);
extern int cd_get_volume(void);


unsigned int f489f0(unsigned int devices, int rate)
{
  int i;

  if (rate < 1) rate = 1;
  if (rate > 200) rate = 200;
  for (i = 0; i < 32; i++) {
    if (devices & (1 << i)) {
      switch (1 << i) {
      case 0x10:
      case 0x200:
        sb_set_block_rate(rate);
        devices &= ~(1 << i);
        break;
      case 4:
      case 0x100:
        block_rate_val = rate;
        devices &= ~(1 << i);
        break;
      case 1:
      case 2:
        break;
      }
    }
  }
  return devices;
}


void f48aa0(void)
{
  int i;

  switch (song_dev) {
  case 4:
    gus_mixer_clear_song_callback();
    break;
  case 0x10:
    sb_mixer_clear_song_callback();
    break;
  case 2:
    gus_stop_song_timer();
    break;
  }
  song_dev = 0;
  song_reset_stack();
  for (i = 0; i < 32; i++) {
    if (open_sound_devices & (1 << i)) {
      switch (1 << i) {
      case 4:
      case 0x10:
        mixer_forget_samples();
        break;
      case 2:
        gus_silence_all();
        break;
      case 1:
        beep_silence_all();
        break;
      }
    }
  }
  sound_pool_reset();
  song_count = 0;
  sample_count = 0;
}


unsigned int f48b50(unsigned int param_1, int param_2)
{
  sound_clear_channel_map();
  if ((param_2 < -1) || (param_2 >= 0x40)) {
    return 0;
  }
  return song_map_channel(param_1, param_2);
}


unsigned int f48b70(int param_1, unsigned int param_2, unsigned int param_3)
{
  sound_clear_channel_map();
  if ((param_2 & param_2 - 1) != 0) {
    return 0;
  }
  if ((param_1 < 0) || (param_1 >= 0x40)) {
    return 0;
  }
  sound_channel_map[param_1].dev = param_2;
  sound_channel_map[param_1].val = param_3;
  return 1;
}


/* sound_set_pan: GUS channels only */
int f48bb0(int ch, int pan)
{
  unsigned int dev, val;

  sound_clear_channel_map();
  if (ch < 0 || ch >= 0x40) return 0;
  dev = sound_channel_map[ch].dev;
  val = sound_channel_map[ch].val;
  switch (dev) {
  case 2:
    gus_set_pan(val, pan);
    break;
  default:
    return 0;
  }
  return 1;
}


/* sound_show_timing_on */
void f48bf0(void)
{
  sound_show_timing = 1;
}


/* sound_show_timing_off */
void f48c00(void)
{
  sound_show_timing = 0;
}


unsigned int f48c10(unsigned int param_1, unsigned int param_2, unsigned int param_3,
                    unsigned int param_4)
{
  switch (param_1) {
  case 2:
  case 4:
    return gus_switch_input(param_2, param_3, param_4);
  case 0x10:
    return sb_set_volumes(param_2, param_3, param_4);
  }
  return 0;
}


unsigned int f48c40(unsigned int devices, unsigned int quality)
{
  int i;

  if (quality <= 4) {
    for (i = 0; i < 32; i++) {
      if (devices & (1 << i)) {
        switch (1 << i) {
        case 4:
          quality_lo = quality;
          devices &= ~(1 << i);
          break;
        case 0x10:
          quality_hi = quality;
          devices &= ~(1 << i);
          break;
        }
      }
    }
  }
  return devices;
}


/* sound_start_timer: rate in Hz, first interrupts faster by percent */
void f48cb0(int rate, int percent)
{
  percent = rate * (percent + 100) / 100;
  if (timer_running == 0) {
    timer_open();
    timer_set_rate(percent * 3);
    timer_set_next_rate(rate * 3);
    timer_set_divider(3);
    timer_running = 1;
  }
}


/* sound_set_timer_hook_a */
void f48d10(void (*fn)(void))
{
  timer_hook_a = fn;
}


/* sound_set_timer_hook_b */
void f48d20(void (*fn)(void))
{
  timer_hook_b = fn;
}


/* sound_stop_timer */
void f48d30(void)
{
  if (timer_running != 0) {
    timer_reset_rate();
    timer_close();
    timer_running = 0;
  }
}


int f48d50(char *name)
{
  int i;

  for (i = 0; i < sample_count; i++)
    if (strcmp_(sample_names[i].name, name) == 0) return i;
  if (sample_count >= 0x180) return -6;
  i = sample_count++;
  strcpy(sample_names[i].name, name);
  return i;
}


int f48de0(char *name)
{
  int i;

  for (i = 0; i < sample_count; i++)
    if (strcmp_(sample_names[i].name, name) == 0) return i;
  return -8;
}


int f48e30(char *name)
{
  int i;

  for (i = 0; i < song_count; i++)
    if (strcmp_(song_names[i].name, name) == 0) return i;
  if (song_count >= 0x30) return -7;
  i = song_count++;
  strcpy(song_names[i].name, name);
  return i;
}


int f48ec0(char *name)
{
  int i;

  for (i = 0; i < song_count; i++)
    if (strcmp_(song_names[i].name, name) == 0) return i;
  return -9;
}


/* sound_find_sample_number: counts from 1 */
int f48f10(char *name)
{
  int i;

  i = f48de0(name);
  if (i < 0) return i;
  return i + 1;
}


/* sound_next_sample: name and number (from 1) */
int f48f20(char *name, int *number)
{
  if (sample_cursor < 0 || sample_cursor >= sample_count) {
    sample_cursor = -1;
    return -8;
  }
  *number = sample_cursor + 1;
  strcpy(name, sample_names[sample_cursor++].name);
  return 0;
}


/* sound_first_sample */
int f48f90(char *name, int *number)
{
  sample_cursor = 0;
  return f48f20(name, number);
}


int f48fa0(char *name, int *index)
{
  if (next_sample_cursor < 0 || next_sample_cursor >= song_count) {
    next_sample_cursor = -1;
    return -9;
  }
  *index = next_sample_cursor;
  strcpy(name, song_names[next_sample_cursor++].name);
  return 0;
}


/* sound_first_song */
int f49000(char *name, int *index)
{
  next_sample_cursor = 0;
  return f48fa0(name, index);
}


void f49010(int n)
{
  timer_set_polled(n);
}


void f49020(void)
{
  timer_poll();
}


/* sound_set_fill_callback: codes 100h and 200h */
int f49030(int device, void *fn)
{
  switch (device) {
  case 0x200:
    sb_set_fill_callback(fn);
    return 0;
  case 0x100:
    gus_stream_set_callback(fn);
    return 0;
  default:
    return -1;
  }
}


/* same argument list as f490a0; only the last value is used */
int f49060(int option, int, int, int, int, int value)
{
  switch (option) {
  case 0x100:
    opt_100 = value;
    return 0;
  case 0x200:
    opt_200 = value;
    return 0;
  }
  return -1;
}


int f490a0(int option, int *type, int *min, int *max, int *def, int *value)
{
  switch (option) {
  case 0x200:
    *type = 8;
    *min = 0;
    *max = 1;
    *def = 0;
    *value = opt_200_now;
    return 0;
  case 0x100:
    *type = 8;
    *min = 0;
    *max = 1;
    *def = 0;
    *value = opt_100_now;
    return 0;
  }
  return -1;
}


int f49140(int device, int volume)
{
  switch (device) {
  case 0x100:
    gus_set_volume_step(0, volume * 511 / 64);
    return 0;
  }
  return -1;
}


/* more CD wrappers, the others are in cdwrap.cpp */
int f491a0(void) { return cd_is_playing(); }

void f491b0(void) { cd_replay(); }

int f491c0(int n) { return cd_set_subunit(n); }

int f491d0(signed char c) { return cd_set_drive(c); }

int f491f0(void) { return cd_get_volume(); }

}
