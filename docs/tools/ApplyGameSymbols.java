// Applies docs/game_symbols.csv to the MM2 program: names, comments, tag MM2_NAMED.
// Args: <csv> [check]. "check" changes nothing. Safe to run again. Never replaces a name it did not set.
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.*;
import ghidra.program.model.listing.*;
import ghidra.program.model.symbol.*;
import java.nio.file.*;
import java.util.*;

public class ApplyGameSymbols extends GhidraScript {
    public void run() throws Exception {
        if (!currentProgram.getName().equals("_MM2_flat.bin")) { println("WRONG PROGRAM"); return; }
        boolean check = getScriptArgs().length > 1;
        FunctionManager fm = currentProgram.getFunctionManager();
        SymbolTable st = currentProgram.getSymbolTable();
        // Analysis takes the buffer size 0x10ad4 (at 0x102b6) for an address and disassembles the timer ISR
        // one byte out of step there. Clear that before the ISR is made.
        if (!check && getInstructionAt(toAddr(0x10ad3L)) == null && getInstructionAt(toAddr(0x10ad4L)) != null) {
            clearListing(toAddr(0x10ad3L), toAddr(0x10b5dL));
            Function isr = fm.getFunctionAt(toAddr(0x10a67L));
            if (isr != null) fm.removeFunction(toAddr(0x10a67L));
            disassemble(toAddr(0x10ad3L));
            println("repaired timer_isr disassembly");
        }
        if (!check) repairTrackCode();
        int ok = 0, created = 0, bad = 0;
        Set<String> names = new HashSet<>();
        List<String> lines = Files.readAllLines(Paths.get(getScriptArgs()[0]));
        for (String l : lines.subList(1, lines.size())) {
            String[] f = l.split(",", 5);
            Address a = toAddr(Long.decode(f[0]));
            String name = f[1], ev = f[4].replaceAll("^\"|\"$", "");
            if (!names.add(name)) { println("DUPLICATE " + name); bad++; continue; }
            String note = (f[3].equals("likely") ? "Likely: " : "") + ev;
            Function fn = fm.getFunctionAt(a);
            if (f[2].equals("func")) {
                if (fn == null) {
                    Function in = fm.getFunctionContaining(a);
                    println("no function at " + a + " " + name + (in == null ? "" : " inside " + in.getName()));
                    if (check) { bad++; continue; }
                    if (getInstructionAt(a) == null) disassemble(a);
                    fn = createFunction(a, name);
                    if (fn == null) { println("FAILED " + a + " " + name); bad++; continue; }
                    created++;
                }
                String old = fn.getName();
                if (!old.startsWith("FUN_") && !old.startsWith("thunk_FUN_") && !old.equals(name)) { println("KEPT " + a + " " + old + " not " + name); bad++; continue; }
                if (!check) {
                    if (!old.equals(name)) fn.setName(name, SourceType.USER_DEFINED);
                    fn.setComment(note);
                    fn.addTag("MM2_NAMED");
                }
            } else {
                Symbol p = st.getPrimarySymbol(a);
                boolean dflt = p == null || p.getSource() == SourceType.DEFAULT || p.getSource() == SourceType.ANALYSIS;
                if (!dflt && !p.getName().equals(name)) { println("KEPT " + a + " " + p.getName() + " not " + name); bad++; continue; }
                if (f[2].equals("label") && getInstructionAt(a) == null) { println("NO CODE " + a + " " + name); bad++; continue; }
                if (!check) {
                    if (p == null || !p.getName().equals(name)) st.createLabel(a, name, SourceType.USER_DEFINED).setPrimary();
                    setPlateComment(a, note);
                }
            }
            ok++;
        }
        println((check ? "CHECK " : "APPLIED ") + "ok " + ok + " created " + created + " bad " + bad);
    }

    // The track code is only reached through two jump tables, and analysis takes numbers in it for addresses,
    // which leaves false data and instructions inside. Follow the flow and clear whatever is in the way.
    // 0x42560 to 0x4262f is a jump table; code after 0x42630 is not track code.
    void repairTrackCode() throws Exception {
        FunctionManager fm = currentProgram.getFunctionManager();
        Set<Long> todo = new TreeSet<>(), seen = new HashSet<>(), starts = new TreeSet<>();
        for (long t : new long[]{0x7c954L, 0x7ca44L}) for (int i = 0; i < 60; i++) {
            long h = getInt(toAddr(t + 4 * i)) & 0xffffffffL;
            if (h != 0) { todo.add(h); starts.add(h); }
        }
        int fixes = 0;
        while (!todo.isEmpty()) {
            long a = todo.iterator().next(); todo.remove(a);
            if (a < 0x3a12bL || a >= 0x42560L || !seen.add(a)) continue;
            Instruction in = getInstructionAt(toAddr(a));
            if (in == null) {
                clearListing(toAddr(a), toAddr(a + 15)); disassemble(toAddr(a)); fixes++;
                in = getInstructionAt(toAddr(a));
                if (in == null) { println("NO CODE at " + toAddr(a)); continue; }
                // The cleared bytes may have held good code that was already followed.
                for (long b = a - 15; b < a + 32; b++) seen.remove(b);
                seen.add(a);
            }
            if (in.getFallThrough() != null) todo.add(in.getFallThrough().getOffset());
            for (Address f : in.getFlows()) { todo.add(f.getOffset()); if (in.getFlowType().isCall()) starts.add(f.getOffset()); }
        }
        int made = 0;
        for (long a : starts) {
            if (a < 0x3a12bL || a >= 0x42560L) continue;
            Address at = toAddr(a);
            Function f = fm.getFunctionAt(at);
            AddressSetView body = ghidra.app.cmd.function.CreateFunctionCmd.getFunctionBody(currentProgram, at);
            if (f == null) { Function o = fm.getFunctionContaining(at); if (o != null && o.getEntryPoint().equals(at)) continue; if (createFunction(at, null) != null) made++; }
            else if (f.getBody().getNumAddresses() < body.getNumAddresses()) {
                try { f.setBody(body); made++; } catch (ghidra.program.database.function.OverlappingFunctionException x) { } // runs on into the next function
            }
        }
        println("track code: " + fixes + " places repaired, " + made + " functions made or completed");
    }
}
