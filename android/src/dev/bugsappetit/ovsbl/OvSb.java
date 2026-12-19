// ovsb-L interpreter for Android (pure Java, no Android deps: host-testable).
// Mirrors the Rust compiler's semantics: Python-like indentation, typed fix Q16.16,
// saturating +| -| *|, repeat/bounded, register/mmio, only/gate profile
// blocks, reserve/static globals, vec[N, T], manual/asm (validated, no-op).
// Credits: bugsappetit.
package dev.bugsappetit.ovsbl;

import java.util.*;

public final class OvSb {
    public interface Sink { void out(String s); }
    public static final class Result {
        public int exitCode; public long steps; public int ticks;
        public int[] fb; public int fbW = 160, fbH = 120; public boolean fbUsed;
    }
    public static final class Err extends RuntimeException {
        Err(String m, int line, int col) { super(line + ":" + col + ": " + m); }
        Err(String m) { super(m); }
    }

    // ---------------- lexer ----------------
    static final Set<String> KW = new HashSet<>(Arrays.asList(
        "def","reserve","if","elif","else","while","for","in","range","return",
        "True","False","asm","manual","break","continue","pass","and","or","not",
        "vec","repeat","register","only","bounded","mmio","gate","static"));
    static final class Tok {
        final String kind, val; final int line, col; long num;
        Tok(String k, String v, int l, int c) { kind=k; val=v; line=l; col=c; }
    }
    static List<Tok> lexLine(String text, int line, List<Tok> toks) {
        int i = 0;
        while (i < text.length()) {
            char ch = text.charAt(i); int col = i + 1;
            if (ch==' '||ch=='\t'||ch=='\r') { i++; continue; }
            if (ch=='#') break;
            if (ch=='"') {
                StringBuilder sb = new StringBuilder(); i++;
                boolean closed = false;
                while (i < text.length()) {
                    char c = text.charAt(i);
                    if (c=='"') { closed = true; i++; break; }
                    if (c=='\\' && i+1 < text.length()) {
                        char e = text.charAt(++i);
                        sb.append(e=='n'?'\n':e=='t'?'\t':e=='r'?'\r':e=='0'?'\0':e);
                        i++;
                    } else { sb.append(c); i++; }
                }
                if (!closed) throw new Err("unterminated string", line, col);
                toks.add(new Tok("str", sb.toString(), line, col)); continue;
            }
            if (ch=='\'') {
                if (i+2 >= text.length() || text.charAt(i+2) != '\'')
                    throw new Err("invalid char literal", line, col);
                Tok t = new Tok("int", "", line, col); t.num = text.charAt(i+1);
                toks.add(t); i += 3; continue;
            }
            if (Character.isDigit(ch)) {
                int j = i;
                if (ch=='0' && j+1 < text.length() && (text.charAt(j+1)=='x'||text.charAt(j+1)=='X')) {
                    j += 2; while (j < text.length() && Character.digit(text.charAt(j),16) >= 0) j++;
                    Tok t = new Tok("int","",line,col);
                    t.num = Long.parseLong(text.substring(i+2,j),16); toks.add(t); i = j; continue;
                }
                while (j < text.length() && Character.isDigit(text.charAt(j))) j++;
                boolean fix = j+1 < text.length() && text.charAt(j)=='.' && Character.isDigit(text.charAt(j+1));
                if (fix) { j++; while (j < text.length() && Character.isDigit(text.charAt(j))) j++; }
                String txt = text.substring(i,j);
                Tok t = new Tok(fix?"fix":"int","",line,col);
                t.num = fix ? Math.round(Double.parseDouble(txt)*65536.0) : Long.parseLong(txt);
                toks.add(t); i = j; continue;
            }
            if (Character.isLetter(ch) || ch=='_') {
                int j = i; while (j < text.length() && (Character.isLetterOrDigit(text.charAt(j))||text.charAt(j)=='_')) j++;
                String txt = text.substring(i,j);
                toks.add(new Tok(KW.contains(txt)?"kw":"id", txt, line, col)); i = j; continue;
            }
            String two = i+1 < text.length() ? text.substring(i,i+2) : "";
            if (Arrays.asList("==","!=","<=",">=","<<",">>","->","+|","-|","*|").contains(two)) {
                toks.add(new Tok("sym",two,line,col)); i += 2; continue;
            }
            if ("()[],:=<>+-*/%&|^~@".indexOf(ch) >= 0) {
                toks.add(new Tok("sym",String.valueOf(ch),line,col)); i++; continue;
            }
            throw new Err("invalid character '" + ch + "'", line, col);
        }
        return toks;
    }
    static List<Tok> lex(String src) {
        List<Tok> toks = new ArrayList<>(); Deque<Integer> stack = new ArrayDeque<>();
        stack.push(0);
        String[] lines = src.split("\n", -1);
        for (int ln = 0; ln < lines.length; ln++) {
            String raw = lines[ln].replace("\t","    ");
            String stripped = raw.trim();
            if (stripped.isEmpty() || stripped.startsWith("#")) continue;
            int indent = 0; while (indent < raw.length() && raw.charAt(indent)==' ') indent++;
            if (indent > stack.peek()) { stack.push(indent); toks.add(new Tok("indent","INDENT",ln+1,1)); }
            else if (indent < stack.peek()) {
                while (!stack.isEmpty() && indent < stack.peek()) { stack.pop(); toks.add(new Tok("dedent","DEDENT",ln+1,1)); }
                if (stack.isEmpty() || stack.peek() != indent)
                    throw new Err("inconsistent indentation", ln+1, indent+1);
            }
            lexLine(raw, ln+1, toks);
            toks.add(new Tok("nl","\n",ln+1,raw.length()+1));
        }
        while (stack.size() > 1) { stack.pop(); toks.add(new Tok("dedent","DEDENT",lines.length,1)); }
        toks.add(new Tok("eof","",lines.length,1));
        return toks;
    }

    // ---------------- AST ----------------
    static final class Node {
        String kind, name, op, type; long num; int line;
        List<Node> kids = new ArrayList<>(); List<String> params = new ArrayList<>();
        List<String> paramTypes = new ArrayList<>();
        Node(String k, int line) { kind=k; this.line=line; }
    }
    static final class Parser {
        final List<Tok> t; int i;
        Parser(List<Tok> t) { this.t=t; }
        Tok peek() { return t.get(i); }
        Tok next() { return t.get(i++); }
        boolean accept(String v) { if (peek().val.equals(v)) { i++; return true; } return false; }
        Tok expect(String v) { Tok x=next(); if (!x.val.equals(v)) throw new Err("expected '"+v+"', got '"+x.val+"'",x.line,x.col); return x; }
        Tok expectId() { Tok x=next(); if (!x.kind.equals("id")) throw new Err("expected identifier, got '"+x.val+"'",x.line,x.col); return x; }
        void skipNl() { while (peek().kind.equals("nl")) i++; }
        void lineEnd() {
            if (peek().kind.equals("nl")) { skipNl(); return; }
            if (peek().kind.equals("eof")||peek().kind.equals("dedent")) return;
            Tok x=peek(); throw new Err("expected end of line, got '"+x.val+"'",x.line,x.col);
        }
        List<Node> program() {
            List<Node> items = new ArrayList<>(); skipNl();
            while (!peek().kind.equals("eof")) {
                if (peek().val.equals("def")) items.add(fn());
                else if (peek().val.equals("reserve")||peek().val.equals("static")) items.add(global());
                else if (peek().val.equals("register")||peek().val.equals("mmio")) items.add(register());
                else { Tok x=peek(); throw new Err("expected def, reserve or register",x.line,x.col); }
                skipNl();
            }
            return items;
        }
        String type() {
            Tok x = next();
            switch (x.val) {
                case "int": return "i32"; case "fix": return "fix";
                case "bool": return "bool"; case "void": return "void"; case "str": return "str";
                case "vec": {
                    expect("["); Tok n=next();
                    if (!n.kind.equals("int")) throw new Err("vec size must be an integer",n.line,n.col);
                    expect(","); String inner=type(); expect("]");
                    return "vec["+n.num+","+inner+"]";
                }
                default: throw new Err("unknown type '"+x.val+"'",x.line,x.col);
            }
        }
        Node global() {
            Tok st=next(); Node g=new Node("global",st.line);
            g.name=expectId().val; expect(":"); g.type=type();
            if (accept("=")) {
                if (accept("[")) {
                    Node lit=new Node("arrlit",st.line);
                    if (!accept("]")) while (true) {
                        lit.kids.add(expr());
                        if (accept("]")) break; expect(",");
                    }
                    g.kids.add(lit);
                } else g.kids.add(expr());
            }
            lineEnd(); return g;
        }
        Node register() {
            Tok st=next(); Node g=new Node("register",st.line);
            g.name=expectId().val; expect(":"); g.type=type(); expect("@");
            Tok a=next();
            if (!a.kind.equals("int")) throw new Err("register address must be an integer literal",a.line,a.col);
            g.num=a.num; lineEnd(); return g;
        }
        Node fn() {
            Tok st=expect("def"); Node f=new Node("fn",st.line);
            f.name=expectId().val; expect("(");
            if (!accept(")")) while (true) {
                f.params.add(expectId().val); expect(":"); f.paramTypes.add(type());
                if (accept(")")) break; expect(",");
            }
            f.type = accept("->") ? type() : "void";
            expect(":"); lineEnd(); f.kids.add(block()); return f;
        }
        Node block() {
            skipNl(); Tok x=peek();
            if (!x.kind.equals("indent")) throw new Err("expected an indented block",x.line,x.col);
            next(); Node b=new Node("block",x.line);
            while (!peek().kind.equals("dedent") && !peek().kind.equals("eof")) {
                b.kids.add(stmt()); skipNl();
            }
            if (peek().kind.equals("dedent")) next();
            if (b.kids.isEmpty()) throw new Err("empty block (use pass)",x.line,x.col);
            return b;
        }
        Node stmt() {
            Tok x=peek();
            if (x.val.equals("if")||x.val.equals("elif")) {
                next(); Node n=new Node("if",x.line); n.kids.add(expr());
                expect(":"); lineEnd(); n.kids.add(block());
                if (peek().val.equals("elif")) {
                    Node els=new Node("block",x.line); els.kids.add(stmt()); n.kids.add(els);
                } else if (accept("else")) { expect(":"); lineEnd(); n.kids.add(block()); }
                return n;
            }
            if (x.val.equals("while")) {
                next(); Node n=new Node("while",x.line); n.kids.add(expr());
                expect(":"); lineEnd(); n.kids.add(block()); return n;
            }
            if (x.val.equals("for")) {
                next(); Node n=new Node("for",x.line); n.name=expectId().val;
                expect("in"); expect("range"); expect("(");
                Node first=expr();
                if (accept(",")) { n.kids.add(first); n.kids.add(expr()); }
                else { n.kids.add(null); n.kids.add(first); }
                expect(")"); expect(":"); lineEnd(); n.kids.add(block()); return n;
            }
            if (x.val.equals("return")) {
                next(); Node n=new Node("return",x.line);
                if (!peek().kind.equals("nl")&&!peek().kind.equals("eof")&&!peek().kind.equals("dedent"))
                    n.kids.add(expr());
                lineEnd(); return n;
            }
            if (x.val.equals("break")||x.val.equals("continue")||x.val.equals("pass")) {
                next(); lineEnd(); return new Node(x.val,x.line);
            }
            if (x.val.equals("asm")) {
                next(); Tok s=next();
                if (!s.kind.equals("str")) throw new Err("asm expects a string",s.line,s.col);
                lineEnd(); Node n=new Node("asm",x.line); n.name=s.val; return n;
            }
            if (x.val.equals("repeat")||x.val.equals("bounded")) {
                next(); Node n=new Node("repeat",x.line); n.kids.add(expr());
                expect(":"); lineEnd(); n.kids.add(block()); return n;
            }
            if (x.val.equals("only")||x.val.equals("gate")) {
                next(); Node n=new Node("only",x.line);
                n.num = accept("not") ? 1 : 0;
                Tok p=next();
                if (!p.kind.equals("id")) throw new Err("only/gate expects a profile name",p.line,p.col);
                n.name=p.val; expect(":"); lineEnd(); n.kids.add(block()); return n;
            }
            if (x.val.equals("manual")) {
                next(); expect(":"); lineEnd();
                Node n=new Node("bits",x.line); n.kids.add(block()); return n;
            }
            if (x.kind.equals("id") && t.get(i+1).val.equals(":")) {
                next(); next(); Node n=new Node("let",x.line); n.name=x.val;
                n.type=type(); expect("="); n.kids.add(expr()); lineEnd(); return n;
            }
            Node e=expr();
            if (accept("=")) {
                Node n=new Node("assign",x.line); n.kids.add(e); n.kids.add(expr());
                lineEnd(); return n;
            }
            lineEnd(); Node n=new Node("expr",x.line); n.kids.add(e); return n;
        }
        Node expr() { return bin(this::andE, "or"); }
        interface Sub { Node get(); }
        Node bin(Sub sub, String... ops) {
            Node left=sub.get();
            while (Arrays.asList(ops).contains(peek().val)) {
                Tok op=next(); Node n=new Node("bin",op.line);
                n.op = op.val.equals("and")?"&&":op.val.equals("or")?"||":op.val;
                n.kids.add(left); n.kids.add(sub.get()); left=n;
            }
            return left;
        }
        Node andE() { return bin(this::bitorE,"and"); }
        Node bitorE() { return bin(this::bitxorE,"|"); }
        Node bitxorE() { return bin(this::bitandE,"^"); }
        Node bitandE() { return bin(this::eqE,"&"); }
        Node eqE() { return bin(this::relE,"==","!="); }
        Node relE() { return bin(this::shiftE,"<",">","<=",">="); }
        Node shiftE() { return bin(this::addE,"<<",">>"); }
        Node addE() { return bin(this::mulE,"+","-","+|","-|"); }
        Node mulE() { return bin(this::unaryE,"*","/","%","*|"); }
        Node unaryE() {
            Tok x=peek();
            if (x.val.equals("-")||x.val.equals("not")||x.val.equals("~")) {
                next(); Node n=new Node("un",x.line);
                n.op = x.val.equals("not")?"!":x.val; n.kids.add(unaryE()); return n;
            }
            return postfix();
        }
        Node postfix() {
            Node e=primary();
            while (accept("[")) {
                Node n=new Node("index",e.line); n.kids.add(e); n.kids.add(expr());
                expect("]"); e=n;
            }
            return e;
        }
        Node primary() {
            Tok x=next();
            if (x.kind.equals("int")) { Node n=new Node("int",x.line); n.num=x.num; return n; }
            if (x.kind.equals("fix")) { Node n=new Node("fix",x.line); n.num=x.num; return n; }
            if (x.kind.equals("str")) { Node n=new Node("str",x.line); n.name=x.val; return n; }
            if (x.val.equals("True")) { Node n=new Node("bool",x.line); n.num=1; return n; }
            if (x.val.equals("False")) { Node n=new Node("bool",x.line); n.num=0; return n; }
            if (x.val.equals("(")) { Node e=expr(); expect(")"); return e; }
            if (x.kind.equals("id")) {
                if (accept("(")) {
                    Node n=new Node("call",x.line);
                    n.name = x.val.equals("int_from_fix") ? "fix_to_int" : x.val;
                    if (!accept(")")) while (true) {
                        n.kids.add(expr());
                        if (accept(")")) break; expect(",");
                    }
                    return n;
                }
                Node n=new Node("var",x.line); n.name=x.val; return n;
            }
            throw new Err("unexpected expression '"+x.val+"'",x.line,x.col);
        }
    }

    // ---------------- interpreter ----------------
    static final Map<String,String> BUILTIN_RET = new HashMap<>();
    static final Map<String,Integer> BUILTIN_ARITY = new HashMap<>();
    static {
        Object[][] b = {{"print_str","void",1},{"print_int","void",1},{"print_fix","void",1},
            {"print_char","void",1},{"read_char","i32",0},{"ticks","i32",0},
            {"mem_peek","i32",1},{"mem_poke","void",2},{"fb_clear","void",1},
            {"fb_set","void",3},{"fb_w","i32",0},{"fb_h","i32",0},{"exit","void",1},
            {"fix_from_int","fix",1},{"fix_to_int","i32",1}};
        for (Object[] r : b) { BUILTIN_RET.put((String)r[0],(String)r[1]); BUILTIN_ARITY.put((String)r[0],(Integer)r[2]); }
    }
    static final class Ret extends RuntimeException { Object v; Ret(Object v){this.v=v;} }
    static final class Brk extends RuntimeException {}
    static final class Cont extends RuntimeException {}
    static final class ExitEx extends RuntimeException { int code; ExitEx(int c){code=c;} }

    final Sink sink; final String stdin; int stdinPos;
    final Map<String,Node> fns = new HashMap<>(), globalsDecl = new HashMap<>(), registers = new HashMap<>();
    final Map<String,Object> globals = new HashMap<>();
    final Map<Long,Integer> regMem = new HashMap<>();
    final byte[] mem = new byte[65536];
    final Result res = new Result();
    static final long STEP_LIMIT = 20_000_000L;

    OvSb(Sink sink, String stdin) {
        this.sink=sink; this.stdin=stdin==null?"":stdin;
        res.fb = new int[res.fbW*res.fbH];
        for (int i=0;i<256;i+=4) {
            int v = 0x4f565342 + i;
            mem[i]=(byte)v; mem[i+1]=(byte)(v>>8); mem[i+2]=(byte)(v>>16); mem[i+3]=(byte)(v>>24);
        }
    }
    public static Result run(String src, String stdin, Sink sink) {
        OvSb vm = new OvSb(sink, stdin);
        List<Node> items = new Parser(lex(src)).program();
        for (Node it : items) {
            if (it.kind.equals("fn")) {
                if (vm.fns.put(it.name,it)!=null) throw new Err("function redeclared "+it.name,it.line,1);
            } else {
                if (vm.globalsDecl.put(it.name,it)!=null) throw new Err("global redeclared "+it.name,it.line,1);
                if (it.kind.equals("register")) vm.registers.put(it.name,it);
            }
        }
        if (!vm.fns.containsKey("main")) throw new Err("def main() is missing");
        Map<String,String> gtypes = new HashMap<>();
        for (Node g : vm.globalsDecl.values()) gtypes.put(g.name,g.type);
        for (Node g : vm.globalsDecl.values()) {
            if (g.kind.equals("register")) { vm.globals.put(g.name,0); continue; }
            if (g.type.startsWith("vec[")) {
                int n = Integer.parseInt(g.type.substring(4,g.type.indexOf(',')));
                int[] vals = new int[n];
                if (!g.kids.isEmpty() && g.kids.get(0).kind.equals("arrlit")) {
                    List<Node> lit = g.kids.get(0).kids;
                    if (lit.size()>n) throw new Err("list longer than vec",g.line,1);
                    for (int j=0;j<lit.size();j++) vals[j]=vm.num(vm.eval(lit.get(j),new HashMap<>(),gtypes));
                }
                vm.globals.put(g.name,vals);
            } else {
                vm.globals.put(g.name, g.kids.isEmpty()?0:vm.eval(g.kids.get(0),new HashMap<>(),gtypes));
            }
        }
        try { vm.call("main", new ArrayList<>()); }
        catch (ExitEx e) { vm.res.exitCode = e.code; }
        return vm.res;
    }
    int num(Object o) { return o instanceof Integer ? (Integer)o : 0; }
    String typeOf(Node e, Map<String,String> types) {
        switch (e.kind) {
            case "int": return "i32"; case "fix": return "fix";
            case "bool": return "bool"; case "str": return "str";
            case "var": {
                String t = types.get(e.name);
                if (t!=null) return t;
                Node g = globalsDecl.get(e.name);
                if (g!=null) return g.type;
                throw new Err("undeclared variable "+e.name,e.line,1);
            }
            case "index": {
                String bt = typeOf(e.kids.get(0),types);
                if (!bt.startsWith("vec[")) throw new Err("indexing a non-vec",e.line,1);
                return bt.substring(bt.indexOf(',')+1, bt.length()-1);
            }
            case "un": return typeOf(e.kids.get(0),types);
            case "bin": {
                if (Arrays.asList("==","!=","<",">","<=",">=","&&","||").contains(e.op)) return "bool";
                boolean fixy = typeOf(e.kids.get(0),types).equals("fix")||typeOf(e.kids.get(1),types).equals("fix");
                return fixy?"fix":"i32";
            }
            case "call": {
                if (e.name.equals("print")) return "void";
                String r = BUILTIN_RET.get(e.name);
                if (r!=null) return r;
                Node f = fns.get(e.name);
                if (f==null) throw new Err("undeclared function "+e.name,e.line,1);
                return f.type;
            }
            default: return "i32";
        }
    }
    Object call(String name, List<Object> args) {
        Node f = fns.get(name);
        Map<String,Object> env = new HashMap<>(); Map<String,String> types = new HashMap<>();
        for (int i=0;i<f.params.size();i++) { env.put(f.params.get(i),args.get(i)); types.put(f.params.get(i),f.paramTypes.get(i)); }
        try { block(f.kids.get(0),env,types); } catch (Ret r) { return r.v; }
        return 0;
    }
    void step(Node n) { if (++res.steps > STEP_LIMIT) throw new Err("step limit exceeded (infinite loop?)",n.line,1); }
    void block(Node b, Map<String,Object> env, Map<String,String> types) {
        for (Node st : b.kids) stmt(st,env,types);
    }
    void stmt(Node st, Map<String,Object> env, Map<String,String> types) {
        step(st);
        switch (st.kind) {
            case "block": block(st,env,types); break;
            case "let": // re-let in a loop overwrites, like the Python VM env
                env.put(st.name, eval(st.kids.get(0),env,types)); types.put(st.name,st.type); break;
            case "assign": {
                Object v = eval(st.kids.get(1),env,types); Node t = st.kids.get(0);
                if (t.kind.equals("var")) {
                    if (registers.containsKey(t.name)) regMem.put(registers.get(t.name).num,num(v));
                    else if (env.containsKey(t.name)) env.put(t.name,v);
                    else if (globalsDecl.containsKey(t.name)) globals.put(t.name,v);
                    else { env.put(t.name,v); types.put(t.name,typeOf(st.kids.get(1),types)); }
                } else if (t.kind.equals("index")) {
                    int[] arr = (int[])evalRef(t.kids.get(0),env,types);
                    int idx = num(eval(t.kids.get(1),env,types));
                    if (idx<0||idx>=arr.length) throw new Err("index out of bounds "+idx,st.line,1);
                    arr[idx]=num(v);
                } else throw new Err("invalid assignment target",st.line,1);
                break;
            }
            case "expr": eval(st.kids.get(0),env,types); break;
            case "if":
                if (num(eval(st.kids.get(0),env,types))!=0) block(st.kids.get(1),env,types);
                else if (st.kids.size()>2) block(st.kids.get(2),env,types);
                break;
            case "while":
                while (num(eval(st.kids.get(0),env,types))!=0) {
                    res.ticks++; step(st);
                    try { block(st.kids.get(1),env,types); }
                    catch (Brk b) { break; } catch (Cont c) { }
                } break;
            case "for": {
                int lo = st.kids.get(0)!=null?num(eval(st.kids.get(0),env,types)):0;
                int hi = num(eval(st.kids.get(1),env,types));
                env.put(st.name,lo); types.put(st.name,"i32");
                while (num(env.get(st.name))<hi) {
                    res.ticks++; step(st);
                    try { block(st.kids.get(2),env,types); }
                    catch (Brk b) { break; } catch (Cont c) { }
                    env.put(st.name,num(env.get(st.name))+1);
                } break;
            }
            case "repeat": {
                int n = num(eval(st.kids.get(0),env,types));
                if (n<0) throw new Err("repeat count is negative",st.line,1);
                for (int i=0;i<n;i++) {
                    res.ticks++; step(st);
                    try { block(st.kids.get(1),env,types); }
                    catch (Brk b) { break; } catch (Cont c) { }
                } break;
            }
            case "only": { // app profile is "host"
                boolean keep = st.name.equals("host") != (st.num==1);
                if (keep) block(st.kids.get(0),env,types);
                break;
            }
            case "bits": block(st.kids.get(0),env,types); break;
            case "asm": {
                String mn = st.name.trim().isEmpty()?"":st.name.trim().split("\\s+")[0];
                if (!Arrays.asList("nop","ret","cli","sti","hlt").contains(mn))
                    throw new Err("asm not validated: '"+mn+"' (immediate validation failed)",st.line,1);
                break;
            }
            case "pass": break;
            case "return": throw new Ret(st.kids.isEmpty()?0:eval(st.kids.get(0),env,types));
            case "break": throw new Brk();
            case "continue": throw new Cont();
            default: throw new Err("unknown statement "+st.kind,st.line,1);
        }
    }
    Object evalRef(Node e, Map<String,Object> env, Map<String,String> types) {
        if (e.kind.equals("var")) {
            if (env.containsKey(e.name)) return env.get(e.name);
            if (globals.containsKey(e.name)) return globals.get(e.name);
        }
        throw new Err("invalid reference",e.line,1);
    }
    Object eval(Node e, Map<String,Object> env, Map<String,String> types) {
        switch (e.kind) {
            case "int": case "bool": return (int)e.num;
            case "fix": return (int)e.num;
            case "str": return e.name;
            case "var": {
                if (registers.containsKey(e.name)) return regMem.getOrDefault(registers.get(e.name).num,0);
                if (env.containsKey(e.name)) return env.get(e.name);
                if (globals.containsKey(e.name)) return globals.get(e.name);
                throw new Err("undeclared variable "+e.name,e.line,1);
            }
            case "index": {
                int[] arr=(int[])evalRef(e.kids.get(0),env,types);
                int idx=num(eval(e.kids.get(1),env,types));
                if (idx<0||idx>=arr.length) throw new Err("index out of bounds "+idx,e.line,1);
                return arr[idx];
            }
            case "un": {
                int v=num(eval(e.kids.get(0),env,types));
                return e.op.equals("-")?-v:e.op.equals("!")?(v==0?1:0):~v;
            }
            case "bin": return bin(e,env,types);
            case "call": return callExpr(e,env,types);
            default: throw new Err("unknown eval "+e.kind,e.line,1);
        }
    }
    Object bin(Node e, Map<String,Object> env, Map<String,String> types) {
        String op=e.op;
        if (op.equals("&&")) return (num(eval(e.kids.get(0),env,types))!=0 && num(eval(e.kids.get(1),env,types))!=0)?1:0;
        if (op.equals("||")) return (num(eval(e.kids.get(0),env,types))!=0 || num(eval(e.kids.get(1),env,types))!=0)?1:0;
        int a=num(eval(e.kids.get(0),env,types)), b=num(eval(e.kids.get(1),env,types));
        boolean fixy = typeOf(e.kids.get(0),types).equals("fix")||typeOf(e.kids.get(1),types).equals("fix");
        switch (op) {
            case "+|": return sat((long)a+b);
            case "-|": return sat((long)a-b);
            case "*|": return sat(fixy?((long)a*b)>>16:(long)a*b);
            case "+": return a+b; case "-": return a-b;
            case "*": return fixy?(int)(((long)a*b)>>16):a*b;
            case "/":
                if (b==0) throw new Err("division by zero",e.line,1);
                return fixy?(int)(((long)a<<16)/b):a/b;
            case "%":
                if (b==0) throw new Err("division by zero",e.line,1);
                return a%b;
            case "<<": return a<<(b&31); case ">>": return a>>(b&31);
            case "&": return a&b; case "|": return a|b; case "^": return a^b;
            case "==": return a==b?1:0; case "!=": return a!=b?1:0;
            case "<": return a<b?1:0; case ">": return a>b?1:0;
            case "<=": return a<=b?1:0; case ">=": return a>=b?1:0;
            default: throw new Err("unknown op "+op,e.line,1);
        }
    }
    static int sat(long v) { return v>Integer.MAX_VALUE?Integer.MAX_VALUE:v<Integer.MIN_VALUE?Integer.MIN_VALUE:(int)v; }
    Object callExpr(Node e, Map<String,Object> env, Map<String,String> types) {
        if (e.name.equals("print")) {
            if (e.kids.size()!=1) throw new Err("print: exactly one argument",e.line,1);
            String t = typeOf(e.kids.get(0),types);
            Object v = eval(e.kids.get(0),env,types);
            if (t.equals("str")) sink.out(String.valueOf(v));
            else if (t.equals("fix")) sink.out(String.format(Locale.US,"%.4f",num(v)/65536.0));
            else sink.out(String.valueOf(num(v)));
            return 0;
        }
        List<Object> args = new ArrayList<>();
        for (Node a : e.kids) args.add(eval(a,env,types));
        if (BUILTIN_RET.containsKey(e.name)) {
            if (args.size()!=BUILTIN_ARITY.get(e.name))
                throw new Err(e.name+": wrong arity",e.line,1);
            return builtin(e.name,args,e);
        }
        Node f = fns.get(e.name);
        if (f==null) throw new Err("undeclared function "+e.name,e.line,1);
        if (args.size()!=f.params.size()) throw new Err(e.name+": wrong arity",e.line,1);
        return call(e.name,args);
    }
    Object builtin(String name, List<Object> a, Node e) {
        switch (name) {
            case "print_str": sink.out(String.valueOf(a.get(0))); return 0;
            case "print_int": sink.out(String.valueOf(num(a.get(0)))); return 0;
            case "print_fix": sink.out(String.format(Locale.US,"%.4f",num(a.get(0))/65536.0)); return 0;
            case "print_char": sink.out(String.valueOf((char)(num(a.get(0))&0xff))); return 0;
            case "read_char": return stdinPos<stdin.length()?stdin.charAt(stdinPos++):-1;
            case "ticks": return ++res.ticks;
            case "mem_peek": {
                int ad=num(a.get(0));
                if (ad<0||ad+4>mem.length) throw new Err("mem_peek out of memory "+ad,e.line,1);
                return (mem[ad]&0xff)|((mem[ad+1]&0xff)<<8)|((mem[ad+2]&0xff)<<16)|(mem[ad+3]<<24);
            }
            case "mem_poke": {
                int ad=num(a.get(0)), v=num(a.get(1));
                if (ad<0||ad+4>mem.length) throw new Err("mem_poke out of memory "+ad,e.line,1);
                mem[ad]=(byte)v; mem[ad+1]=(byte)(v>>8); mem[ad+2]=(byte)(v>>16); mem[ad+3]=(byte)(v>>24);
                return 0;
            }
            case "fb_clear": Arrays.fill(res.fb,num(a.get(0))); res.fbUsed=true; return 0;
            case "fb_set": {
                int x=num(a.get(0)), y=num(a.get(1));
                if (x>=0&&x<res.fbW&&y>=0&&y<res.fbH) res.fb[y*res.fbW+x]=num(a.get(2));
                res.fbUsed=true; return 0;
            }
            case "fb_w": return res.fbW;
            case "fb_h": return res.fbH;
            case "exit": throw new ExitEx(num(a.get(0)));
            case "fix_from_int": return num(a.get(0))<<16;
            case "fix_to_int": return num(a.get(0))>>16;
            default: throw new Err("builtin "+name,e.line,1);
        }
    }
}
