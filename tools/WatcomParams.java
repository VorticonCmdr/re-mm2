// Finds register/stack parameters of every function by data flow and, with "apply",
// sets the __watcall convention. Args: survey|apply  <output.csv>  <folder with watcall*.xml>
import ghidra.app.script.GhidraScript;
import ghidra.program.database.SpecExtension;
import ghidra.program.model.address.*;
import ghidra.program.model.data.*;
import ghidra.program.model.lang.*;
import ghidra.program.model.listing.*;
import ghidra.program.model.scalar.Scalar;
import ghidra.program.model.symbol.*;
import java.io.*;
import java.util.*;

public class WatcomParams extends GhidraScript {
    static final String[] R = {"EAX", "EDX", "EBX", "ECX", "ESI", "EDI", "EBP"};   // 4 bits (bytes) each
    static class Info {
        Function f; int uses; Set<Integer> rets = new TreeSet<>(); boolean indirect;
        int sites, cleaned, clean, written; Set<String> pops = new HashSet<>(); boolean noEpilogue;
        int regs() { int n = 0; for (int i = 0; i < 4; i++) if ((uses >> 4*i & 15) != 0) n = i+1; return n; }
        int gaps() { int g = 0; for (int i = 0; i < regs(); i++) if ((uses >> 4*i & 15) == 0) g++; return g; }
        boolean custom() { return (uses >> 16) != 0; }
        int ret() { return rets.size() == 1 ? rets.iterator().next() : rets.isEmpty() ? 0 : -1; }
    }
    Map<Address, Info> all = new LinkedHashMap<>();

    int bits(Object o) {
        if (!(o instanceof Register)) return 0;
        Register r = (Register) o; Register b = r.getBaseRegister();
        for (int i = 0; i < R.length; i++) if (b.getName().equals(R[i])) {
            int lo = r.getLeastSignificantBitInBaseRegister()/8, n = Math.max(1, r.getMinimumByteSize());
            return (((1 << n) - 1) << lo & 15) << 4*i;
        }
        return 0;
    }
    int union(Object[] os) { int m = 0; if (os != null) for (Object o : os) m |= bits(o); return m; }
    static int calleeRegs(Info c) { int m = 0, n = c.regs(); for (int i = 0; i < n; i++) m |= 15 << 4*i; return m | (c.uses & 0xfff0000); }

    int analyse(Info in) {
        int uses = 0;
        Map<Address, Integer> st = new HashMap<>();
        Deque<Address> q = new ArrayDeque<>();
        st.put(in.f.getEntryPoint(), 0); q.add(in.f.getEntryPoint());
        while (!q.isEmpty()) {
            Address a = q.poll(); Instruction i = getInstructionAt(a);
            if (i == null) continue;
            int d = st.get(a), rd = 0, wr = 0;
            String m = i.getMnemonicString().toUpperCase();
            FlowType ft = i.getFlowType();
            Object[] o0 = i.getNumOperands() > 0 ? i.getOpObjects(0) : new Object[0];
            Object[] o1 = i.getNumOperands() > 1 ? i.getOpObjects(1) : new Object[0];
            boolean same = o0.length == 1 && o1.length == 1 && o0[0] instanceof Register && o0[0].equals(o1[0]);
            List<Address> next = new ArrayList<>();
            if (ft.isCall()) {
                Address[] fl = i.getFlows();
                Info c = fl.length == 1 ? all.get(fl[0]) : null;
                rd = union(i.getInputObjects());
                if (c != null && !(isC(in.f) && !isC(c.f) && !isLib(c.f))) { rd |= calleeRegs(c); wr = calleeRegs(c) & 0xffff; } else in.indirect = true;
                wr |= 15;
                if (i.getFallThrough() != null) next.add(i.getFallThrough());
            } else {
                rd = union(i.getInputObjects()); wr = union(i.getResultObjects());
                if (m.equals("PUSH") && o0.length == 1 && o0[0] instanceof Register) {
                    if (in.noEpilogue || in.pops.contains(((Register) o0[0]).getBaseRegister().getName())) rd = 0;
                } else if (m.startsWith("PUSHA") || m.startsWith("POPA")) rd = 0;
                else if (same && (m.equals("XOR") || m.equals("SUB") || m.equals("SBB"))) rd = 0;
                else if (same && m.equals("MOV")) { rd = 0; wr = 0; }
                else if (m.equals("LEA") && o0.length == 1 && o1.length >= 1 && o0[0].equals(o1[0]) &&
                         (o1.length == 1 || (o1.length == 2 && o1[1] instanceof Scalar && ((Scalar) o1[1]).getValue() == 0))) { rd = 0; wr = 0; }
                else if (m.equals("AND") && o1.length == 1 && o1[0] instanceof Scalar && o0.length == 1 && o0[0] instanceof Register) {
                    long v = ((Scalar) o1[0]).getUnsignedValue(); int w = bits(o0[0]), keep = 0;
                    if (((Register) o0[0]).getMinimumByteSize() == 4) {
                        for (int k = 0; k < 28; k++) if ((w >> k & 1) != 0 && (v >> 8*(k%4) & 255) != 0) keep |= 1 << k;
                        rd = keep;
                    }
                }
                if (ft.isTerminal() && m.startsWith("RET")) in.rets.add(o0.length == 1 && o0[0] instanceof Scalar ? (int) ((Scalar) o0[0]).getUnsignedValue() : 0);
                if (i.getFallThrough() != null) next.add(i.getFallThrough());
                if (ft.isJump()) for (Reference r : i.getReferencesFrom()) if (r.getReferenceType().isJump()) {
                    Info c = all.get(r.getToAddress());
                    if (c != null && c != in) { uses |= calleeRegs(c) & ~(d | wr); in.rets.addAll(c.rets); }
                    else next.add(r.getToAddress());
                }
            }
            uses |= rd & ~d;
            d |= wr;
            for (Address n : next) {
                Info c = all.get(n);
                if (c != null && c != in) { uses |= calleeRegs(c) & ~d; in.rets.addAll(c.rets); continue; }   // falls into another function
                Integer old = st.get(n); int nw = old == null ? d : old & d;
                if (old == null || old != nw) { st.put(n, nw); q.add(n); }
            }
        }
        return uses;
    }

    void callers(Info in) {
        for (Reference r : getReferencesTo(in.f.getEntryPoint())) {
            if (!r.getReferenceType().isCall()) continue;
            Instruction i = getInstructionAt(r.getFromAddress()); if (i == null) continue;
            in.sites++;
            Instruction n = i.getNext();
            if (n != null && n.getMnemonicString().equals("ADD") && n.getOpObjects(0).length == 1 && n.getOpObjects(0)[0].toString().equals("ESP")
                && n.getOpObjects(1)[0] instanceof Scalar) { in.cleaned++; in.clean = (int) ((Scalar) n.getOpObjects(1)[0]).getUnsignedValue(); }
            int want = in.regs() == 0 ? 0 : 1 << 4*(in.regs()-1);
            Instruction p = i.getPrevious();
            for (int k = 0; k < 40 && p != null && !p.getFlowType().isCall() && !p.getFlowType().isTerminal(); k++, p = p.getPrevious())
                if ((union(p.getResultObjects()) & want) != 0) { in.written++; break; }
        }
    }

    // Compiled C; everything else below the runtime is hand-written assembly.
    boolean isC(Function f) {
        long a = f.getEntryPoint().getOffset();
        return a >= 0x2f660 && a < 0x30e70 || a >= 0x42e60 && a < 0x43de8 || a >= 0x44210 && a < 0x4b946;
    }
    boolean isLib(Function f) { for (FunctionTag t : f.getTags()) if (t.getName().equals("WATCOM_LIB")) return true; return false; }

    String classify(Info i) {
        if (i.custom()) return "custom";
        if (i.ret() < 0) return "mixed-ret";
        if (i.sites > 0 && i.cleaned*2 > i.sites && i.ret() == 0) return "caller-cleans";
        if (i.ret() > 0 && i.regs() < 4) return "stack+few-regs";
        if (i.gaps() > 0) return "gaps";
        return "watcall";
    }

    public void run() throws Exception {
        if (!currentProgram.getName().equals("_MM2_flat.bin")) { println("WRONG PROGRAM"); return; }
        String mode = getScriptArgs()[0];
        for (Function f : currentProgram.getFunctionManager().getFunctions(true)) {
            Info i = new Info(); i.f = f; all.put(f.getEntryPoint(), i);
            i.noEpilogue = true;      // ends in exit(): the pushes at the top are still register saves
            for (Instruction x : currentProgram.getListing().getInstructions(f.getBody(), true)) {
                if (x.getMnemonicString().startsWith("RET") || x.getMnemonicString().equals("POP")) i.noEpilogue = false;
                if (x.getMnemonicString().equals("POP") && x.getOpObjects(0).length == 1 && x.getOpObjects(0)[0] instanceof Register)
                    i.pops.add(((Register) x.getOpObjects(0)[0]).getBaseRegister().getName());
            }
        }
        int rounds = 0; boolean ch = true;
        while (ch && rounds++ < 40) { ch = false; for (Info i : all.values()) { int o = i.uses, r = i.rets.size(); i.uses |= analyse(i); if (i.uses != o || r != i.rets.size()) ch = true; } }
        println("rounds " + rounds);
        Map<String, Integer> stat = new TreeMap<>();
        try (PrintWriter w = new PrintWriter(getScriptArgs()[1])) {
            w.println("address,name,kind,class,regs,uses,ret,sites,sites_writing_last_reg,caller_cleans,indirect,size");
            for (Info i : all.values()) {
                callers(i); String c = classify(i); boolean lib = isLib(i.f);
                stat.merge((lib ? "lib " : isC(i.f) ? "C " : "asm ") + c, 1, Integer::sum);
                w.println(i.f.getEntryPoint() + "," + i.f.getName() + "," + (lib ? "lib" : isC(i.f) ? "C" : "asm") + "," + c + "," + i.regs() + "," + Integer.toHexString(i.uses) + "," + i.rets.toString().replace(", ", "/") + "," + i.sites + "," + i.written + "," + i.cleaned + ":" + i.clean + "," + i.indirect + "," + i.f.getBody().getNumAddresses());
            }
        }
        for (String k : stat.keySet()) println(k + " = " + stat.get(k));
        if (mode.equals("apply")) apply();
    }

    // name | convention | return | parameter types. V = varargs, D = floating point (always on the stack)
    static final String[] SIG = {
        "main_|R|int|int,char**", "atoi_|R|int|char*", "printf_|V|int|char*", "sscanf_|V|int|char*,char*",
        "getenv_|R|char*|char*", "malloc_|R|void*|uint", "free_|R|void|void*", "exit_|R|void|int", "_exit_|R|void|int",
        "fopen_|R|void*|char*,char*", "_fsopen_|R|void*|char*,char*,int", "fclose_|R|int|void*",
        "fread_|R|uint|void*,uint,uint,void*", "fseek_|R|int|void*,int,int", "ftell_|R|int|void*", "fgetc_|R|int|void*",
        "fputc_|R|int|int,void*", "fputs_|R|int|char*,void*", "open_|V|int|char*,int", "sopen_|V|int|char*,int,int",
        "lseek_|R|int|int,int,int", "tell_|R|int|int", "isatty_|R|int|int", "remove_|R|int|char*", "unlink_|R|int|char*",
        "strncmp_|R|int|char*,char*,uint", "strcmp_|R|int|char*,char*", "strnicmp_|R|int|char*,char*,uint",
        "memset_|R|void*|void*,int,uint", "tolower_|R|int|int", "toupper_|R|int|int", "itoa_|R|char*|int,char*,int",
        "utoa_|R|char*|uint,char*,int", "ltoa_|R|char*|int,char*,int", "ultoa_|R|char*|uint,char*,int", "getch_|R|int|", "getche_|R|int|",
        "int386_|R|int|int,void*,void*", "int386x_|R|int|int,void*,void*,void*", "segread_|R|void|void*",
        "pow_|D|double|double,double", "exp_|D|double|double", "floor_|D|double|double"};

    DataType type(String s) {
        int p = 0; while (s.endsWith("*")) { s = s.substring(0, s.length()-1); p++; }
        DataType d = s.equals("int") ? IntegerDataType.dataType : s.equals("uint") ? UnsignedIntegerDataType.dataType :
            s.equals("char") ? CharDataType.dataType : s.equals("double") ? DoubleDataType.dataType : VoidDataType.dataType;
        while (p-- > 0) d = new PointerDataType(d); return d;
    }

    void apply() throws Exception {
        String dir = getScriptArgs()[2];
        SpecExtension se = new SpecExtension(currentProgram);
        for (String n : new String[]{"watcall", "watcall_varargs"})
            se.addReplaceCompilerSpecExtension(new String(java.nio.file.Files.readAllBytes(java.nio.file.Paths.get(dir, n + ".xml"))), monitor);
        Map<String, String[]> sig = new HashMap<>();
        for (String s : SIG) { String[] p = s.split("\\|", -1); sig.put(p[0], p); }
        int known = 0, locked = 0, open = 0, fail = 0;
        for (Info i : all.values()) {
            Function f = i.f; String[] s = sig.get(f.getName());
            try {
                if (s != null) {
                    List<Variable> ps = new ArrayList<>(); int off = 4;
                    for (String t : s[3].isEmpty() ? new String[0] : s[3].split(",")) {
                        DataType d = type(t);
                        if (s[1].equals("D")) { ps.add(new ParameterImpl(null, d, new VariableStorage(currentProgram, off, d.getLength()), currentProgram)); off += d.getLength(); }
                        else ps.add(new ParameterImpl(null, d, currentProgram));
                    }
                    int pop = i.ret(), regs = i.regs();
                    if (s[1].equals("R") && (pop > 0 || regs > ps.size()) || s[1].equals("D") && pop != off-4) { println("SIGNATURE MISMATCH " + f.getName() + " regs " + regs + " ret " + pop); fail++; continue; }
                    if (s[1].equals("D")) f.updateFunction("__watcall", new ReturnParameterImpl(type(s[2]), currentProgram.getRegister("ST0"), currentProgram), ps, Function.FunctionUpdateType.CUSTOM_STORAGE, true, SourceType.IMPORTED);
                    else f.updateFunction(s[1].equals("V") ? "__watcall_varargs" : "__watcall", new ReturnParameterImpl(type(s[2]), currentProgram), ps, Function.FunctionUpdateType.DYNAMIC_STORAGE_FORMAL_PARAMS, true, SourceType.IMPORTED);
                    f.setVarArgs(s[1].equals("V")); known++; continue;
                }
                if (!isC(f)) continue;                                  // assembly and unnamed library code: leave alone
                if (f.getSignatureSource() == SourceType.USER_DEFINED) { println("kept user signature " + f.getName()); continue; }
                String c = classify(i);
                if (!c.equals("watcall") && !c.equals("stack+few-regs")) {   // convention only, parameters left to the decompiler
                    f.setCallingConvention("__watcall"); f.addTag("WATCALL_REVIEW"); open++;
                    println("review " + f.getEntryPoint() + " " + c + " " + Integer.toHexString(i.uses)); continue;
                }
                List<Variable> ps = new ArrayList<>(); boolean custom = i.ret() > 0 && i.regs() < 4;
                String[] rn = {"EAX", "EDX", "EBX", "ECX"};
                for (int k = 0; k < i.regs(); k++) ps.add(custom ? new ParameterImpl(null, Undefined4DataType.dataType, currentProgram.getRegister(rn[k]), currentProgram) : new ParameterImpl(null, Undefined4DataType.dataType, currentProgram));
                for (int k = 0; k < i.ret(); k += 4) ps.add(custom ? new ParameterImpl(null, Undefined4DataType.dataType, new VariableStorage(currentProgram, 4+k, 4), currentProgram) : new ParameterImpl(null, Undefined4DataType.dataType, currentProgram));
                f.updateFunction("__watcall", null, ps, custom ? Function.FunctionUpdateType.CUSTOM_STORAGE : Function.FunctionUpdateType.DYNAMIC_STORAGE_FORMAL_PARAMS, true, SourceType.ANALYSIS);
                f.removeTag("WATCALL_REVIEW"); f.addTag("WATCALL"); locked++;
            } catch (Exception e) { fail++; println("FAILED " + f.getName() + " " + e); }
        }
        for (Info i : all.values()) if (i.f.getName().equals("exit_")) i.f.setNoReturn(true);
        println("known signatures " + known + ", C functions with parameters set " + locked + ", for review " + open + ", failed " + fail);
    }
}
