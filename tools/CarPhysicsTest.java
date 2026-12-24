// Runs the game's own car code in Ghidra's emulator and compares it with docs/physics.md.
// Works on emulator memory only; the program is not changed. No arguments.
import ghidra.app.script.GhidraScript;
import ghidra.app.emulator.EmulatorHelper;
import java.util.*;

public class CarPhysicsTest extends GhidraScript {
    static final long RET = 0x12c000L, SP = 0x12b000L, MAP = 0x110000L, SURF = 0xa5b4cL;
    static final long X = 0x80dc5L, Y = 0x80dd7L, DIR = 0x80de9L, STATE = 0x80dfbL, ANGLE = 0x80e0dL, SPEED = 0x80e1fL,
        TURN = 0x80e55L, TOP = 0x80e67L, ACC = 0x80e79L, DRAG = 0x80e8bL, GRIP = 0x80e9dL, SLIDE = 0x80eafL,
        HEIGHT = 0x80ed3L, VSPEED = 0x80ee5L, CUR = 16;
    EmulatorHelper e; int frame, bit, pass, fail;

    void w(long a, int v) { e.writeMemory(toAddr(a), new byte[]{(byte) v, (byte) (v >> 8)}); }
    void d(long a, long v) { w(a, (int) v); w(a + 2, (int) (v >> 16)); }
    int r(long a) throws Exception { byte[] b = e.readMemory(toAddr(a), 2); return (short) ((b[0] & 255) | (b[1] & 255) << 8); }
    void call(long f) throws Exception {
        e.writeRegister("ESP", SP); d(SP, RET); e.writeRegister("EIP", f);
        if (!e.run(monitor) || e.getExecutionAddress().getOffset() != RET) throw new Exception("stopped at " + e.getExecutionAddress() + " " + e.getLastError());
    }
    // A jeep on an open floor. Map column 33 (X 1056 to 1087) holds one surface code.
    void init(int dir, int speed, int surface) {
        if (e != null) e.dispose();
        e = new EmulatorHelper(currentProgram); e.setBreakpoint(toAddr(RET)); frame = 100; bit = 1;
        d(0x82693L, MAP); d(0x82697L, SURF); d(0x8268fL, 0x74a80L);
        byte[] s = new byte[0x1000]; Arrays.fill(s, (byte) 0xff); Arrays.fill(s, 0x300, 0x310, (byte) surface); e.writeMemory(toAddr(SURF), s);
        byte[] m = new byte[0x5000]; Arrays.fill(m, 33 * 128, 34 * 128, (byte) 0x30); e.writeMemory(toAddr(MAP), m);
        w(0x80d6dL, 64); w(0x80d6bL, 0x800); w(0x80d6fL, 0x800); w(0x65d30L, 0); w(0x8166bL, 1); w(0x8162fL, 5);
        w(0x8166dL, 0xffb0); w(0x8166fL, 0x50); w(0x81705L, 60); w(0x82c45L, 1); w(0x82c75L, 1); w(0x80ef7L, 3); w(0x80f99L, 0xff);
        w(ACC, 10); w(DRAG, 3); w(GRIP, 20); w(TOP, 384); w(TURN, 4);
        w(X, 700); w(Y, 1000); w(DIR, dir); w(STATE, dir); w(ANGLE, dir * 32); w(SLIDE, dir * 32); w(SPEED, speed);
    }
    void tick(int controls) throws Exception {
        frame++; bit = (bit << 1) & 255; if (bit == 0) bit = 1;
        w(0x806a6L, frame); w(0x806a4L, bit); w(0x806b6L, controls);
        call(0x157abL); call(0x320d2L);
    }
    void run(int controls, int n) throws Exception { for (int i = 0; i < n; i++) tick(controls); }
    void check(String what, int got, int want) { boolean ok = got == want; if (ok) pass++; else fail++; println((ok ? "ok   " : "FAIL ") + what + ": " + got + (ok ? "" : ", expected " + want)); }
    void hit(int stale) throws Exception {
        init(8, 384, 0xff); w(X, 1000); w(X + 2, 1015); w(Y + 2, 1000); w(DIR + 2, 8); w(STATE + 2, 8); w(ANGLE + 2, 256); w(SPEED + 2, 100);
        w(ANGLE + CUR, stale); w(SLIDE + CUR, stale); call(0x30ee8L);
    }

    public void run() throws Exception {
        if (!currentProgram.getName().equals("_MM2_flat.bin")) { println("WRONG PROGRAM"); return; }
        try {
            init(8, 0, 0xff); tick(0x10); int a = r(SPEED); run(0x10, 9); check("accelerate, 9 ticks", r(SPEED) - a, 63);
            init(8, 380, 0xff); run(0x10, 5); check("top speed", r(SPEED), 384);
            init(8, 384, 0xff); run(0, 5); check("coast, 5 ticks", r(SPEED), 369);
            init(8, 384, 0xff); run(0x40, 5); check("brake, 5 ticks", r(SPEED), 329);
            init(8, 384, 0xff); run(0x10, 16); check("pixels in 16 ticks at 384", r(X) - 700, 96);
            init(8, 384, 0xff); run(0x18, 12); check("steering steps in 12 ticks", r(DIR), 11);
            init(8, 384, 0x20); w(X, 1020); while (r(ANGLE) == 256) tick(0x10); check("wall hit: speed", r(SPEED), 288); check("wall hit: travel angle", r(ANGLE), 768); check("wall hit: direction", r(DIR), 8);
            init(8, 384, 0x23); w(X, 1020); int peak = 0; for (int i = 0; i < 40; i++) { tick(0x10); peak = Math.max(peak, r(HEIGHT)); } check("ramp: peak height at 384", peak, 83);
            init(8, 384, 0x22); w(X, 1020); peak = 0; for (int i = 0; i < 12; i++) { tick(0x10); peak = Math.max(peak, r(HEIGHT)); } check("bump: peak height at 384", peak, 9);
            init(8, 384, 0x21); w(X, 1020); run(0x10, 5); check("hole: car_state", r(STATE), 0x20);
            init(8, 384, 0x3f); w(X, 1020); run(0x10, 5); check("explode: car_state", r(STATE), 0x3b);
            init(8, 384, 0x45); w(X, 1020); run(0x10, 5); check("slow: speed", r(SPEED), 64);
            init(8, 200, 0xff); w(0x80f99L, 8); call(0x157abL); check("slope facing down: speed", r(SPEED), 202);
            init(8, 200, 0xff); w(0x80f99L, 0x18); call(0x157abL); check("slope facing up: speed", r(SPEED), 192);
            hit(256); check("collision: rear car", r(SPEED), 55); check("collision: front car", r(SPEED + 2), 428);
            hit(0); check("collision with old slide angle 0 (game bug): rear car", r(SPEED), 1024);
            println("passed " + pass + ", failed " + fail);
        } finally { if (e != null) e.dispose(); }
    }
}
