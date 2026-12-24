// Prepares the flat MM2 image and applies docs/watcom_symbols.csv.
// Arg 0: absolute path of the CSV. Safe to run again.
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.*;
import ghidra.program.model.listing.*;
import ghidra.program.model.mem.*;
import ghidra.program.model.symbol.*;
import java.nio.file.*;
import java.util.*;

public class ApplyWatcomSymbols extends GhidraScript {
    public void run() throws Exception {
        if (!currentProgram.getName().equals("_MM2_flat.bin")) { println("WRONG PROGRAM " + currentProgram.getName()); return; }
        Memory mem = currentProgram.getMemory();
        if (mem.getBlocks().length == 1) {
            currentProgram.setImageBase(toAddr(0x10000L), true);
            MemoryBlock b = mem.getBlock(toAddr(0x10000L));
            mem.split(b, toAddr(0x60000L));
            MemoryBlock d = mem.getBlock(toAddr(0x60000L));
            b = mem.getBlock(toAddr(0x10000L));
            b.setName("CODE_obj1"); b.setRead(true); b.setWrite(false); b.setExecute(true);
            d.setName("DATA_obj2"); d.setRead(true); d.setWrite(true); d.setExecute(false);
            long end = d.getEnd().getOffset() + 1;
            MemoryBlock u = mem.createUninitializedBlock("BSS_obj2", toAddr(end), 0x60000L + 0x12c3e0L - end, false);
            u.setRead(true); u.setWrite(true); u.setExecute(false);
        }
        int funcs = 0, labels = 0, failed = 0;
        FunctionManager fm = currentProgram.getFunctionManager();
        SymbolTable st = currentProgram.getSymbolTable();
        List<String> lines = Files.readAllLines(Paths.get(getScriptArgs()[0]));
        for (int pass = 0; pass < 2; pass++) for (String l : lines.subList(1, lines.size())) {
            String[] f = l.split(",", -1);
            Address a = toAddr(Long.decode(f[0]));
            boolean game = f[4].equals("(game)");
            if (pass == 0) {
                if (f[3].equals("func")) disassemble(a);
                boolean have = false;
                for (Symbol s : st.getSymbols(a)) if (s.getName().equals(f[2])) have = true;
                if (!have) st.createLabel(a, f[2], SourceType.IMPORTED);
                labels++;
            } else if (f[3].equals("func")) {
                Function fn = fm.getFunctionAt(a);
                if (fn == null) fn = createFunction(a, f[2]);
                if (fn == null) { failed++; println("no function at " + a + " " + f[2]); continue; }
                funcs++;
                if (!game) {
                    fn.addTag("WATCOM_LIB");
                    if (fn.getComment() == null) fn.setComment("Watcom 10.0a " + f[5] + ", module " + f[4] + (f[7].isEmpty() ? "" : " (" + f[7] + ")"));
                }
            }
        }
        // After auto-analysis, a second run also tags the nameless helpers in the runtime range.
        int extra = 0;
        for (Function fn : fm.getFunctions(new AddressSet(toAddr(0x4b946L), toAddr(0x543beL)), true)) {
            boolean t = false;
            for (FunctionTag g : fn.getTags()) if (g.getName().equals("WATCOM_LIB")) t = true;
            if (!t) { fn.addTag("WATCOM_LIB"); extra++; }
        }
        println("extra helpers tagged " + extra);
        currentProgram.getSymbolTable().addExternalEntryPoint(toAddr(0x4bb48L));
        println("labels " + labels + " function rows " + funcs + " failed " + failed);
        for (MemoryBlock b : mem.getBlocks()) println(b.getName() + " " + b.getStart() + "-" + b.getEnd());
    }
}
