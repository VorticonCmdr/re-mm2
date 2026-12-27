// Runs the game's own track code in Ghidra's emulator and compares it with docs/tracks.md.
// Works on emulator memory only; the program is not changed. No arguments.
import ghidra.app.script.GhidraScript;
import ghidra.app.emulator.EmulatorHelper;
import java.util.*;

public class TrackCodeTest extends GhidraScript {
    static final long RET = 0x12c000L, SP = 0x12b000L, MAP = 0x110000L, SURF = 0xa5b4cL;
    static final long X = 0x80dc5L, Y = 0x80dd7L, DIR = 0x80de9L, STATE = 0x80dfbL, ANGLE = 0x80e0dL, SPEED = 0x80e1fL,
        VSPEED = 0x80ee5L, CODE = 0x80f99L, TIMER = 0x80ff3L, OUT1 = 0x8161fL, OUT2 = 0x81623L, ROUND_OVER = 0x8161bL, WINNER = 0x8161dL;
    EmulatorHelper e; int pass, fail;

    void w(long a, int v) { e.writeMemory(toAddr(a), new byte[]{(byte) v, (byte) (v >> 8)}); }
    void d(long a, long v) { w(a, (int) v); w(a + 2, (int) (v >> 16)); }
    int r(long a) throws Exception { byte[] b = e.readMemory(toAddr(a), 2); return (short) ((b[0] & 255) | (b[1] & 255) << 8); }
    void call(long f) throws Exception {
        e.writeRegister("ESP", SP); d(SP, RET); e.writeRegister("EIP", f);
        if (!e.run(monitor) || e.getExecutionAddress().getOffset() != RET) throw new Exception("stopped at " + e.getExecutionAddress() + " " + e.getLastError());
    }
    // All cars stand on one surface code; sound off; camera far away.
    void init(int track, int players, int surface) {
        if (e != null) e.dispose();
        e = new EmulatorHelper(currentProgram); e.setBreakpoint(toAddr(RET));
        d(0x82693L, MAP); d(0x82697L, SURF); d(0x162a08L, 0x114000L); d(0x80d7dL, 0x118000L);
        byte[] s = new byte[0x1000]; Arrays.fill(s, (byte) surface); e.writeMemory(toAddr(SURF), s);
        w(0x80d6dL, 64); w(0x80d6bL, 0x800); w(0x80d6fL, 0x800); w(0x8162fL, track); w(NUM, players);
        w(0x80d99L, 0); w(0x80d9bL, 0);
        for (int i = 0; i < 4; i++) { w(X + 2 * i, 700); w(Y + 2 * i, 1000); w(DIR + 2 * i, 8); w(STATE + 2 * i, 8); e.writeMemory(toAddr(CODE + 2 * i), new byte[]{(byte) surface}); }
    }
    long NUM;
    void check(String what, int got, int want) { boolean ok = got == want; if (ok) pass++; else fail++; println((ok ? "ok   " : "FAIL ") + what + ": " + got + (ok ? "" : ", expected " + want)); }

    int pocket(int track, long handler) throws Exception {
        init(track, 1, 0x38); w(STATE, 0x2a); int n = 0;
        do { call(handler); n++; } while (r(SPEED) != 0x180 && n < 400);
        return n;
    }
    // Four players; the wait of one car has two frames left, so this call must throw it out of the pocket.
    void launch(long handler, int car) throws Exception {
        init(2, 4, 0xff); w(0x816d7L, 1); w(TIMER + 2 * car, 2); w(STATE + 2 * car, 0x26); call(handler); call(handler);
    }
    // Three players: car 2 is already out, car 3 finishes its wait, car 1 is left behind. Car 3 should win.
    void third(long handler) throws Exception {
        init(2, 3, 0xff); w(OUT1, 2); w(STATE + 2, 0x49); w(STATE + 4, 0x2a); w(TIMER + 4, 2); call(handler);
    }

    int bit;
    void forces(int speed, int wind, int river) {
        init(7, 1, 0xff); w(0x8166bL, 1); w(0x82c45L, 1); w(0x82c75L, 1); w(0x80ef7L, 3); w(0x8166dL, 0xffb0); w(0x8166fL, 0x50); w(0x81705L, 60);
        d(0x8268fL, 0x74a80L); w(0x80e79L, 10); w(0x80e8bL, 3); w(0x80e9dL, 20); w(0x80e67L, 384); w(0x80e55L, 4);
        w(ANGLE, 256); w(0x80eafL, 256); w(SPEED, speed); d(0x81671L, wind * 24); d(0x81675L, wind * 3); w(0x81679L, river); bit = 1;
    }
    void drive(int controls, int n) throws Exception {
        for (int i = 1; i <= n; i++) { bit = (bit << 1) & 255; if (bit == 0) bit = 1; w(0x806a6L, i); w(0x806a4L, bit); w(0x806b6L, controls); call(0x157abL); }
    }

    public void run() throws Exception {
        if (!currentProgram.getName().equals("_MM2_flat.bin")) { println("WRONG PROGRAM"); return; }
        NUM = getSymbols("num_players", null).get(0).getAddress().getOffset();
        try {
            init(1, 1, 0x38); int n = 0;
            while (r(STATE) < 0x20 && n < 400) { n++; w(0x806a6L, n); call(0x320d2L); call(0x3a25eL); }
            println("info platform: car falls after " + n + " frames"); check("platform: step at the fall", r(0x811e7L), 6);
            init(1, 1, 0x38); w(0x81617L, 0); w(0x811e7L, 6); call(0x320d2L); check("fallen platform acts as a hole", r(STATE), 0x20);

            init(6, 1, 0x44); n = 0;
            while (r(STATE) < 0x20 && n < 400) { n++; w(0x806a6L, n); call(0x320d2L); call(0x3dfeeL); }
            check("hot surface 44h: frames until the car explodes", n, 21); check("hot surface: state", r(STATE), 0x3b);

            check("pinball1 hole: frames until launch", pocket(2, 0x3e9d4L), 100); check("  X", r(X), 0x302); check("  Y", r(Y), 0x998); check("  direction", r(DIR), 2);
            check("pooltab1 pocket: frames", pocket(18, 0x3ab8dL), 100); check("  X", r(X), 0xd6); check("  Y", r(Y), 0x4f2);
            check("pooltab3 pocket: frames", pocket(20, 0x3b9e1L), 130); check("  X", r(X), 0x608); check("  Y", r(Y), 0x714);
            check("pooltab4 pocket: frames", pocket(21, 0x3c50bL), 90); check("  X", r(X), 0xf6); check("  Y", r(Y), 0x464);

            for (int c = 0; c < 4; c++) { launch(0x3ab8dL, c); check("pooltab1, 4 players, launch speed of car " + (c + 1), r(SPEED + 2 * c), 0x180); }
            for (int c = 0; c < 4; c++) { launch(0x3e9d4L, c); check("pinball1, 4 players, launch speed of car " + (c + 1) + (c % 2 == 1 ? " (game bug)" : ""), r(SPEED + 2 * c), c % 2 == 1 ? 0 : 0x180); }

            third(0x3e9d4L); check("pinball1, 3 players, last car left: round_over", r(ROUND_OVER), 1); check("  round_winner", r(WINNER), 2);
            third(0x3ab8dL); check("pooltab1, same case (game bug): round_over", r(ROUND_OVER), 0); check("  first car out is overwritten", r(OUT1), 1);
            third(0x3b9e1L); check("pooltab3, same case (game bug): round_over", r(ROUND_OVER), 0);
            third(0x3c50bL); check("pooltab4, same case (game bug): round_over", r(ROUND_OVER), 0);

            init(24, 1, 0x38); w(X, 1250); w(Y, 208); for (int i = 0; i < 4; i++) if (i > 0) e.writeMemory(toAddr(CODE + 2 * i), new byte[]{0});
            call(0x3d319L); int minX = 9999, maxX = 0, minY = 9999, maxY = 0; n = 0; int far = 0;
            for (int i = 1; i <= 128; i++) { call(0x3d319L); int x = r(X), y = r(Y); if (x < minX) { minX = x; far = i; } maxX = Math.max(maxX, x); minY = Math.min(minY, y); maxY = Math.max(maxY, y); }
            println("info record: X " + minX + " to " + maxX + ", Y " + minY + " to " + maxY + ", opposite side after " + far + " frames");
            println("info record: X, Y after 128 frames " + r(X) + ", " + r(Y));
            e.writeMemory(toAddr(CODE), new byte[]{0}); call(0x3d319L); check("leaving the record: speed", r(SPEED), 0x180);

            init(47, 1, 0xff); w(0x811ebL, 1); w(0x811e3L, 1559); w(0x811e5L, 656); w(X, 1500); w(Y, 556); w(ANGLE, 256); w(SPEED, 300); call(0x40cd7L);
            check("vice pushes the car: speed", r(SPEED), 0x100); println("info vice: angle 256 becomes " + r(ANGLE));

            init(45, 1, 0xff); call(0x423c0L); int h = r(0x80ed3L); call(0x3de78L); check("helicopter: height during the car update", h, 6); check("helicopter: height afterwards", r(0x80ed3L), 0);
            forces(0, 0, 1); int y0 = r(Y); drive(0, 64); println("info river: a standing boat moves " + (r(Y) - y0) + " pixels in 64 frames, X change " + (r(X) - 700));
            forces(384, 0, 0); drive(0x10, 64); int free = r(ANGLE); forces(384, 1, 0); drive(0x10, 64); println("info wind: angle after 64 frames at full speed, without " + free + ", with " + r(ANGLE) + ", Y " + r(Y));
            println("passed " + pass + ", failed " + fail);
        } finally { if (e != null) e.dispose(); }
    }
}
