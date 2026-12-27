#include <conio.h>
#include <i86.h>
extern "C" {
/* rebuilt PIT / retrace timing + interrupt task list (module: timer) */

#pragma pack(1)

/* ---- port I/O helpers (house style) ---- */
unsigned char outb_(unsigned port, unsigned char val);
#pragma aux outb_ = "out dx,al" parm [edx] [al] value [al] modify exact [];

/* ---- interrupt-flag helpers ---- */
void cli_(void);
#pragma aux cli_ = "pushfd" "cli";
void sti_(void);
#pragma aux sti_ = "popfd";

/* ---- task table entry: delay + function (8 bytes, @0x17fee0) ---- */
typedef int (*taskfn)(void);
typedef struct { int delay; taskfn func; } timer_task;

/* ---- module globals ---- */
union divu { unsigned int d; unsigned short w; };

union divu timer_orig;        /* 0x17fec4 */
union divu timer_reload;      /* 0x17fec8 */
int        timer_reload_val;  /* 0x17fecc */
int        timer_task_count;  /* 0x17fed0 */
int        timer_users;       /* 0x17fed4 */
int        timer_div_rate;    /* 0x17fed8 */
int        timer_div_ctr;     /* 0x17fedc */
timer_task timer_tasks[16];   /* 0x17fee0 */
int        timer_flag;        /* 0x17ff60 */
void     (*timer_hook_a)(void); /* 0x17ff64 */
void     (*timer_hook_b)(void); /* 0x17ff68 */

int            saved_vec_off; /* 0x7d514 */
unsigned short saved_vec_seg; /* 0x7d518 */

extern int sound_show_timing; /* 0x186f7c */

/* ---- external asm stubs ---- */
extern void far timer_irq_entry(void); /* 0x449e4 */
extern void timer_tick_stub(void); /* 0x44a02 */

/* ---- external callees ---- */
extern int  timer_divisor(int hz);
extern int  timer_set_divisor(unsigned div);
extern void get_interrupt_vector(int vec, int *off, unsigned short *seg);
extern void set_interrupt_vector(int vec, int off, unsigned seg);
extern int  printf(const char *, ...);
extern void exit(int);

/* forward decls for intra-module calls */
unsigned char f44a10(unsigned p1, unsigned p2, unsigned p3, unsigned p4);
void f44a40(void);
int  f44bf0(taskfn fn);
void f44c90(void);
void f44d10(void);

/* 0x44a10 : set VGA DAC border colour */
unsigned char f44a10(unsigned p1, unsigned p2, unsigned p3, unsigned p4)
{
    outb_(0x3c8, (unsigned char)p1);
    outb_(0x3c9, (unsigned char)p2);
    outb_(0x3c9, (unsigned char)p3);
    return outb_(0x3c9, (unsigned char)p4);
}

/* 0x44a40 : wait for vertical retrace */
void f44a40(void)
{
    if (sound_show_timing != 0) {
        f44a10(0, 0x3f, 0, 0x3f);
    }
    do { } while ((inp(0x3da) & 8) != 0);
    do { } while ((inp(0x3da) & 8) == 0);
    if (sound_show_timing != 0) {
        f44a10(0, 0, 0, 0);
    }
}

/* 0x44a90 : service the timer interrupt task list */
void f44a90(void)
{
    int i;

    if (timer_div_rate != 0) {
        timer_div_ctr++;
        if (timer_div_ctr >= timer_div_rate) {
            timer_div_ctr = 0;
            timer_set_divisor(0);
            if (timer_hook_b)
                timer_hook_b();
            else
                f44a40();
            timer_set_divisor(timer_reload.w);
            if (timer_hook_a)
                timer_hook_a();
        }
    }
    for (i = 1; i < timer_task_count; i++) {
        timer_tasks[i].delay -= timer_reload_val;
        while (timer_tasks[i].delay < 0)
            timer_tasks[i].delay += timer_tasks[i].func();
    }
    if (timer_task_count != 0) {
        timer_tasks[0].delay -= timer_reload_val;
        if (timer_tasks[0].delay < 0) {
            timer_tasks[0].delay += timer_tasks[0].func();
            return;
        }
    }
    outb_(0x20, 0x60);
}

/* 0x44b80 : set the time between two polled calls; not 0 = no timer interrupt */
void f44b80(int time)
{
    if (time < 0)
        time = 0;
    timer_flag = time;
}

/* 0x44b90 : run the tasks in polled mode */
void f44b90(void)
{
    int i;

    for (i = 0; i < timer_task_count; i++) {
        timer_tasks[i].delay -= timer_flag;
        while (timer_tasks[i].delay < 0)
            timer_tasks[i].delay += timer_tasks[i].func();
    }
}

/* 0x44bf0 : add a task to the table */
int f44bf0(taskfn fn)
{
    if (timer_task_count >= 0x10) {
        return 0;
    }
    timer_tasks[timer_task_count].delay = 0;
    timer_tasks[timer_task_count].func = fn;
    timer_task_count = timer_task_count + 1;
    return 1;
}

/* 0x44c30 : remove a task from the table */
int f44c30(taskfn fn)
{
    int i;

    cli_();
    for (i = 0; i < timer_task_count; i++) {
        if (timer_tasks[i].func == fn) {
            timer_task_count--;
            if (timer_task_count != 0)
                timer_tasks[i] = timer_tasks[timer_task_count];
            sti_();
            return 1;
        }
    }
    sti_();
    return 0;
}

/* 0x44c90 : install the timer IRQ handler (200 Hz) */
void f44c90(void)
{
    timer_task_count = 0;
    timer_reload.d = timer_divisor(200) & 0xffff;
    timer_reload_val = timer_reload.d;
    timer_orig.d = 0x10000;
    f44bf0((taskfn)&timer_tick_stub);
    get_interrupt_vector(8, &saved_vec_off, &saved_vec_seg);
    set_interrupt_vector(8, (int)FP_OFF((void far *)timer_irq_entry),
                          FP_SEG((void far *)timer_irq_entry));
    timer_set_divisor((unsigned)timer_reload.w);
}

/* 0x44d10 : restore the original timer IRQ handler */
void f44d10(void)
{
    cli_();
    timer_set_divisor((unsigned)timer_orig.w);
    set_interrupt_vector(8, saved_vec_off, (unsigned)saved_vec_seg);
    sti_();
}

/* 0x44d40 : open (reference-counted) */
void f44d40(void)
{
    timer_users = timer_users + 1;
    if ((timer_users == 1) && (timer_flag == 0)) {
        f44c90();
    }
}

/* 0x44d70 : close (reference-counted) */
void f44d70(void)
{
    timer_users = timer_users - 1;
    if ((timer_users == 0) && (timer_flag == 0)) {
        f44d10();
    }
    if (timer_users < 0) {
        printf("error: unmatched close_timer()\n");
        exit(-1);
    }
}

/* 0x44db0 : set the timer interrupt rate */
void f44db0(int hz)
{
    if (timer_flag == 0) {
        cli_();
        timer_reload.d = timer_divisor(hz) & 0xffff;
        timer_reload_val = timer_reload.d;
        timer_set_divisor(timer_reload.w);
        sti_();
    }
}

/* 0x44df0 : set only the time counted per interrupt */
void f44df0(int hz)
{
    timer_reload_val = timer_divisor(hz) & 0xffff;
}

/* 0x44e00 : wait for the retrace every n interrupts, 0 = never */
void f44e00(int n)
{
    cli_();
    timer_div_rate = n;
    timer_div_ctr = 0;
    sti_();
}

/* 0x44e20 : back to the installed rate, no retrace wait */
void f44e20(void)
{
    timer_reload_val = timer_reload.d;
    timer_div_rate = 0;
}

}
