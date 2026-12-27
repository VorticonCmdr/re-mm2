// Runs the game's own CPU driver code in Ghidra's emulator and compares it with docs/cpu-drivers.md.
// Works on emulator memory only; the program is not changed. No arguments.
import ghidra.app.script.GhidraScript;
import ghidra.app.emulator.EmulatorHelper;
import java.util.*;

public class CpuDriverTest extends GhidraScript {
    static final long RET = 0x12c000L, SP = 0x12b000L, MAP = 0x110000L;
    EmulatorHelper e; int pass, fail;
    void w(long a, int v) { e.writeMemory(toAddr(a), new byte[]{(byte) v, (byte) (v >> 8)}); }
    void d(long a, long v) { w(a, (int) v); w(a + 2, (int) (v >> 16)); }
    int b(long a) throws Exception { return e.readMemory(toAddr(a), 1)[0] & 255; }
    // Car 2 in a one player race. tile = value in the direction map, everywhere.
    void init(int tile, int dir, int travel, int speed, int p0, int p1, int p2, int p3) {
        if (e != null) e.dispose();
        e = new EmulatorHelper(currentProgram); e.setBreakpoint(toAddr(RET));
        byte[] m = new byte[0x2000]; Arrays.fill(m, (byte) tile); e.writeMemory(toAddr(MAP), m);
        d(0x162a10L, MAP); d(0x80d71L, 0); w(0x80d6dL, 64); w(0x8162fL, 5); w(0x8166bL, 1);
        w(0x81139L, 0); w(0x82cabL, 0); w(0x82655L, 0); w(0x81715L, 0); w(0x8161bL, 0); w(0x80ef9L, 3);
        w(0x816b1L, p0); w(0x816b9L, p1); w(0x816c1L, p2); w(0x816c9L, p3);
        w(0x80dc7L, 320); w(0x80dd9L, 320); w(0x80ed5L, 0); w(0x80debL, dir); w(0x80dfdL, dir); w(0x80e0fL, travel); w(0x80e21L, speed);
        w(0x80fd3L, 0); w(0x80f9bL, 0xff);
    }
    int drive() throws Exception {
        e.writeRegister("ESP", SP); d(SP, RET); e.writeRegister("EIP", 0x35585L);
        if (!e.run(monitor) || e.getExecutionAddress().getOffset() != RET) throw new Exception("stopped at " + e.getExecutionAddress() + " " + e.getLastError());
        return b(0x806b7L);
    }
    void check(String what, int got, int want) { boolean ok = got == want; if (ok) pass++; else fail++; println((ok ? "ok   " : "FAIL ") + what + ": " + Integer.toHexString(got) + (ok ? "" : ", expected " + Integer.toHexString(want))); }
    public void run() throws Exception {
        if (!currentProgram.getName().equals("_MM2_flat.bin")) { println("WRONG PROGRAM"); return; }
        try {
            init(9, 8, 256, 100, 200, 384, 320, 24); check("on course: accelerate only", drive(), 0x11);
            init(9, 8, 240, 100, 200, 384, 320, 24); check("error 16, below limit 24: no steering", drive(), 0x11);
            init(9, 8, 224, 100, 200, 384, 320, 24); check("error 32, above limit 24: steers although it points the right way", drive(), 0x19);
            init(9, 0, 0, 100, 200, 384, 320, 24); check("target to the right", drive(), 0x19);
            init(25, 0, 0, 100, 200, 384, 320, 24); check("target to the left", drive(), 0x15);
            init(41, 8, 256, 160, 200, 384, 320, 24); check("lift tile at speed 160: accelerates", drive(), 0x11);
            init(41, 8, 256, 161, 200, 384, 320, 24); check("lift tile at speed 161: lets go", drive(), 0);
            init(41, 8, 256, 100, 200, 384, 320, 24); w(0x8162fL, 45); check("lift tile on track 45", drive(), 0x12);
            init(11, 8, 256, 250, 200, 284, 384, 32); check("error 64, speed 250, limits 200/284: brakes", drive(), 0x49);
            init(11, 8, 256, 284, 200, 284, 384, 32); check("the same at speed 284: brakes", drive(), 0x49);
            init(11, 8, 256, 286, 200, 284, 384, 32); check("the same at speed 286: does not brake", drive(), 0x19);
            init(17, 8, 256, 340, 200, 284, 384, 32); check("error 256 at speed 340: does not brake", drive(), 0x19);
            init(9, 4, 230, 250, 200, 384, 384, 24); w(0x80fd3L, 60); check("error falls from 60 to 26: lets go", drive(), 0x9);
            init(11, 10, 320, 330, 400, 484, 320, 24); check("direction 10, speed 330 above limit 320: lets go", drive(), 0x1);
            init(9, 8, 256, 330, 400, 484, 320, 24); check("direction 8, speed 330 above limit 320: accelerates", drive(), 0x11);
            init(1, 0, 512, 100, 200, 384, 320, 24); check("moving backwards: accelerates, no steering", drive(), 0x10);
            init(9, 8, 256, 100, 200, 384, 320, 24); w(0x82cabL, 1); check("race already won: brakes", drive(), 0x40);
            init(0, 8, 256, 100, 200, 384, 320, 24); drive(); check("no direction in the map: explodes", b(0x80dfdL), 0x3b);
            init(0, 8, 256, 100, 200, 384, 320, 24); w(0x80f9bL, 8); drive(); check("the same on a slope: does not", b(0x80dfdL), 8);
            for (int n : new int[]{8, 16}) {
                init(9, 8, 256, 100, 200, 384, 320, 24); w(0x82655L, n); StringBuilder s = new StringBuilder(); int mask = 0;
                for (int i = 0; i < n + 1; i++) if (drive() != 0) mask |= 1 << i;
                check("ticks with controls after a collision, wait " + n, mask, 1 << (n - 7) | 1 << n);
            }
            println("passed " + pass + ", failed " + fail);
        } finally { if (e != null) e.dispose(); }
    }
}
