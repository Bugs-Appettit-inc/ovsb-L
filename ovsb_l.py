#!/usr/bin/env python3
"""ovsb-L toolchain: lexer, parser, checker, bytecode VM, C lowering, adapters.
Creditos: bugsappetit."""
import argparse, hashlib, json, math, os, re, sys, time

# Python-like surface, English only. ovsb particulars: typed fix (Q16.16),
# reserve (static globals), manual/asm layers, profile entrypoints.
KEYWORDS={"def","reserve","if","elif","else","while","for","in","range","return",
 "True","False","asm","manual","break","continue","pass","and","or","not","vec",
 "repeat","register","only","bounded","mmio","gate","static"}
TYPES={"int":"i32","fix":"fix","bool":"bool","void":"void","str":"str"}
BUILTIN_ALIASES={"print_char":"print_char","int_from_fix":"fix_to_int"}
BUILTINS={
 "print_str":("void",["str"]),"print_int":("void",["i32"]),"print_fix":("void",["fix"]),
 "print_char":("void",["i32"]),"read_char":("i32",[]),"ticks":("i32",[]),
 "mem_peek":("i32",["i32"]),"mem_poke":("void",["i32","i32"]),
 "fb_clear":("void",["i32"]),"fb_set":("void",["i32","i32","i32"]),
 "fb_w":("i32",[]),"fb_h":("i32",[]),"exit":("void",["i32"]),
 "fix_from_int":("fix",["i32"]),"fix_to_int":("i32",["fix"]),
}
PROFILES={
 "host":{"entry":"main","blocked":[],"max_src":10_000_000},
 "desktop":{"entry":"main","blocked":[],"max_src":10_000_000},
 "os":{"entry":"kmain","blocked":[],"max_src":2_000_000},
 "mcu":{"entry":"reset_handler","blocked":["print_str","fb_set","fb_clear"],"max_src":262144},
 "frame":{"entry":"frame_loop","blocked":["read_char"],"max_src":2_000_000},
}

class Err(Exception):
    def __init__(self,msg,line=1,col=1): super().__init__(f"{line}:{col}: {msg}"); self.line=line; self.col=col

class Tok:
    __slots__=("kind","val","line","col")
    def __init__(s,k,v,l,c): s.kind,s.val,s.line,s.col=k,v,l,c
    def __repr__(s): return f"Tok({s.kind},{s.val!r},{s.line}:{s.col})"

def _lex_line(text,line):
    toks=[]; i=0
    while i<len(text):
        ch=text[i]; col=i+1
        if ch in " \t\r": i+=1; continue
        if ch=="#": break
        if ch=='"':
            j=i+1; out=""
            while j<len(text) and text[j]!='"':
                if text[j]=="\\":
                    j+=1; esc=text[j] if j<len(text) else ""
                    out+={"n":"\n","t":"\t","r":"\r","0":"\0",'"':'"', "\\":"\\"}.get(esc,esc); j+=1
                else: out+=text[j]; j+=1
            if j>=len(text): raise Err("unterminated string",line,col)
            toks.append(Tok("str",out,line,col)); i=j+1; continue
        if ch=="'":
            if i+2>=len(text) or text[i+2]!="'": raise Err("invalid char literal",line,col)
            toks.append(Tok("int",ord(text[i+1]),line,col)); i+=3; continue
        if ch.isdigit():
            m=re.match(r"0[xX][0-9a-fA-F]+|\d+\.\d+|\d+",text[i:]); txt=m.group(0)
            if "." in txt: toks.append(Tok("fix",int(round(float(txt)*65536)),line,col))
            else: toks.append(Tok("int",int(txt,0),line,col))
            i+=len(txt); continue
        if ch.isalpha() or ch=="_":
            m=re.match(r"[^\W\d]\w*",text[i:],re.UNICODE); txt=m.group(0)
            toks.append(Tok("kw" if txt in KEYWORDS else "id",txt,line,col)); i+=len(txt); continue
        two=text[i:i+2]
        if two in ("==","!=","<=",">=","<<",">>","->","+|","-|","*|"):
            toks.append(Tok("sym",two,line,col)); i+=2; continue
        if ch in "()[],:=<>+-*/%&|^~@":
            toks.append(Tok("sym",ch,line,col)); i+=1; continue
        raise Err(f"invalid character {ch!r}",line,col)
    return toks

def lex(src):
    """Python-style indentation: INDENT/DEDENT tokens, one statement per line."""
    toks=[]; stack=[0]
    for lineno,raw in enumerate(src.split("\n"),1):
        expanded=raw.expandtabs(4)
        stripped=expanded.strip()
        if not stripped or stripped.startswith("#"): continue
        indent=len(expanded)-len(expanded.lstrip(" "))
        if indent>stack[-1]:
            stack.append(indent); toks.append(Tok("indent","INDENT",lineno,1))
        elif indent<stack[-1]:
            while stack and indent<stack[-1]:
                stack.pop(); toks.append(Tok("dedent","DEDENT",lineno,1))
            if not stack or stack[-1]!=indent:
                raise Err("inconsistent indentation",lineno,indent+1)
        toks+=_lex_line(expanded,lineno)
        toks.append(Tok("nl","\n",lineno,len(expanded)+1))
    last=src.count("\n")+1
    while len(stack)>1:
        stack.pop(); toks.append(Tok("dedent","DEDENT",last,1))
    toks.append(Tok("eof","",last,1)); return toks

class Parser:
    def __init__(s,toks): s.t=toks; s.i=0
    def peek(s): return s.t[s.i]
    def next(s):
        x=s.t[s.i]; s.i+=1; return x
    def accept(s,val):
        if s.peek().val==val: s.i+=1; return True
        return False
    def expect(s,val):
        x=s.next()
        if x.val!=val: raise Err(f"expected {val!r}, got {x.val!r}",x.line,x.col)
        return x
    def expect_id(s):
        x=s.next()
        if x.kind!="id": raise Err(f"expected identifier, got {x.val!r}",x.line,x.col)
        return x
    def skip_nl(s):
        while s.peek().kind=="nl": s.i+=1
    def line_end(s):
        if s.peek().kind=="nl": s.skip_nl(); return
        if s.peek().kind in ("eof","dedent"): return
        x=s.peek(); raise Err(f"expected end of line, got {x.val!r}",x.line,x.col)
    def parse_program(s):
        items=[]; s.skip_nl()
        while s.peek().kind!="eof":
            if s.peek().val=="def": items.append(s.parse_fn())
            elif s.peek().val in ("reserve","static"): items.append(s.parse_global())
            elif s.peek().val in ("register","mmio"): items.append(s.parse_register())
            else:
                x=s.peek(); raise Err("expected def, reserve or register",x.line,x.col)
            s.skip_nl()
        return {"items":items}
    def parse_type(s):
        x=s.next()
        if x.val in TYPES: return TYPES[x.val]
        if x.val=="vec":
            s.expect("["); n=s.next()
            if n.kind!="int": raise Err("vec size must be an integer",n.line,n.col)
            s.expect(","); inner=s.parse_type(); s.expect("]")
            return ("arr",inner,n.val)
        raise Err(f"unknown type {x.val!r}",x.line,x.col)
    def parse_global(s):
        st=s.next(); name=s.expect_id(); s.expect(":"); ty=s.parse_type(); init=None
        if s.accept("="):
            if s.accept("["):
                vals=[]
                if not s.accept("]"):
                    while True:
                        vals.append(s.parse_expr())
                        if s.accept("]"): break
                        s.expect(",")
                init={"kind":"arrlit","vals":vals,"line":st.line}
            else: init=s.parse_expr()
        s.line_end(); return {"kind":"global","name":name.val,"type":ty,"init":init,"line":st.line}
    def parse_register(s):
        # Unique: memory-mapped register. register vga: int @ 0xB8000
        st=s.next(); name=s.expect_id(); s.expect(":"); ty=s.parse_type()
        s.expect("@"); addr=s.next()
        if addr.kind!="int": raise Err("register address must be an integer literal",addr.line,addr.col)
        s.line_end()
        return {"kind":"register","name":name.val,"type":ty,"addr":addr.val,"init":None,"line":st.line}
    def parse_fn(s):
        st=s.expect("def"); name=s.expect_id(); s.expect("("); params=[]
        if not s.accept(")"):
            while True:
                p=s.expect_id(); s.expect(":"); ty=s.parse_type(); params.append((p.val,ty))
                if s.accept(")"): break
                s.expect(",")
        ret="void"
        if s.accept("->"): ret=s.parse_type()
        s.expect(":"); s.line_end(); body=s.parse_block()
        return {"kind":"fn","name":name.val,"params":params,"ret":ret,"body":body,"line":st.line}
    def parse_block(s):
        s.skip_nl()
        x=s.peek()
        if x.kind!="indent": raise Err("expected an indented block",x.line,x.col)
        s.next(); stmts=[]
        while s.peek().kind not in ("dedent","eof"):
            stmts.append(s.parse_stmt()); s.skip_nl()
        if s.peek().kind=="dedent": s.next()
        if not stmts: raise Err("empty block (use pass)",x.line,x.col)
        return {"kind":"block","stmts":stmts,"line":stmts[0]["line"]}
    def parse_stmt(s):
        x=s.peek()
        if x.val=="if":
            s.next(); cond=s.parse_expr(); s.expect(":"); s.line_end()
            then=s.parse_block(); els=None
            if s.peek().val=="elif":
                # elif desugars to else: if ... (nested)
                els={"kind":"block","stmts":[s.parse_stmt()],"line":x.line}
            elif s.accept("else"):
                s.expect(":"); s.line_end(); els=s.parse_block()
            return {"kind":"if","cond":cond,"then":then,"else":els,"line":x.line}
        if x.val=="elif":
            s.next(); cond=s.parse_expr(); s.expect(":"); s.line_end()
            then=s.parse_block(); els=None
            if s.peek().val=="elif":
                els={"kind":"block","stmts":[s.parse_stmt()],"line":x.line}
            elif s.accept("else"):
                s.expect(":"); s.line_end(); els=s.parse_block()
            return {"kind":"if","cond":cond,"then":then,"else":els,"line":x.line}
        if x.val=="while":
            s.next(); cond=s.parse_expr(); s.expect(":"); s.line_end()
            return {"kind":"while","cond":cond,"body":s.parse_block(),"line":x.line}
        if x.val=="for":
            s.next(); name=s.expect_id(); s.expect("in"); s.expect("range"); s.expect("(")
            first=s.parse_expr(); start=None; end=first
            if s.accept(","): start=first; end=s.parse_expr()
            s.expect(")"); s.expect(":"); s.line_end()
            return {"kind":"for","name":name.val,"start":start,"end":end,
                    "body":s.parse_block(),"line":x.line}
        if x.val=="return":
            s.next(); val=None
            if s.peek().kind not in ("nl","eof","dedent"):
                val=s.parse_expr()
            s.line_end(); return {"kind":"return","val":val,"line":x.line}
        if x.val in ("break","continue","pass"):
            s.next(); s.line_end()
            return {"kind":x.val,"line":x.line}
        if x.val=="asm":
            s.next(); t=s.next()
            if t.kind!="str": raise Err("asm expects a string",t.line,t.col)
            s.line_end(); return {"kind":"asm","text":t.val,"line":x.line}
        if x.val in ("repeat","bounded"):
            # Unique: bounded loop, count evaluated once. repeat 10:
            s.next(); count=s.parse_expr(); s.expect(":"); s.line_end()
            return {"kind":"repeat","count":count,"body":s.parse_block(),"line":x.line}
        if x.val in ("only","gate"):
            # Unique: compile-time profile block. only os: / only not mcu:
            s.next(); neg=s.accept("not"); prof=s.next()
            if prof.kind!="id": raise Err("only/gate expects a profile name",prof.line,prof.col)
            s.expect(":"); s.line_end()
            return {"kind":"only","profile":prof.val,"neg":neg,"body":s.parse_block(),"line":x.line}
        if x.val=="manual":
            s.next(); s.expect(":"); s.line_end()
            return {"kind":"bits","body":s.parse_block(),"line":x.line}
        # typed declaration: name: type = expr
        if x.kind=="id" and s.t[s.i+1].val==":":
            s.next(); s.next(); ty=s.parse_type(); s.expect("="); init=s.parse_expr(); s.line_end()
            return {"kind":"let","name":x.val,"type":ty,"init":init,"line":x.line}
        expr=s.parse_expr()
        if s.accept("="):
            val=s.parse_expr(); s.line_end()
            return {"kind":"assign","target":expr,"val":val,"line":x.line}
        s.line_end(); return {"kind":"expr","expr":expr,"line":x.line}
    def parse_expr(s): return s.parse_or()
    def _bin(s,sub,ops):
        left=sub()
        while s.peek().val in ops:
            op=s.next(); right=sub()
            norm={"and":"&&","or":"||"}.get(op.val,op.val)
            left={"kind":"bin","op":norm,"l":left,"r":right,"line":op.line}
        return left
    def parse_or(s): return s._bin(s.parse_and,{"or"})
    def parse_and(s): return s._bin(s.parse_bitor,{"and"})
    def parse_bitor(s): return s._bin(s.parse_bitxor,{"|"})
    def parse_bitxor(s): return s._bin(s.parse_bitand,{"^"})
    def parse_bitand(s): return s._bin(s.parse_eq,{"&"})
    def parse_eq(s): return s._bin(s.parse_rel,{"==","!="})
    def parse_rel(s): return s._bin(s.parse_shift,{"<",">","<=",">="})
    def parse_shift(s): return s._bin(s.parse_add,{"<<",">>"})
    def parse_add(s): return s._bin(s.parse_mul,{"+","-","+|","-|"})
    def parse_mul(s): return s._bin(s.parse_unary,{"*","/","%","*|"})
    def parse_unary(s):
        x=s.peek()
        if x.val in ("-","not","~"):
            s.next(); op="!" if x.val=="not" else x.val
            return {"kind":"un","op":op,"e":s.parse_unary(),"line":x.line}
        return s.parse_postfix()
    def parse_postfix(s):
        e=s.parse_primary()
        while True:
            if s.accept("["):
                idx=s.parse_expr(); s.expect("]"); e={"kind":"index","base":e,"idx":idx,"line":e.get("line",1)}
            else: break
        return e
    def parse_primary(s):
        x=s.next()
        if x.kind=="int": return {"kind":"int","val":x.val,"line":x.line}
        if x.kind=="fix": return {"kind":"fix","val":x.val,"line":x.line}
        if x.kind=="str": return {"kind":"str","val":x.val,"line":x.line}
        if x.val=="True": return {"kind":"bool","val":1,"line":x.line}
        if x.val=="False": return {"kind":"bool","val":0,"line":x.line}
        if x.val=="(":
            e=s.parse_expr(); s.expect(")"); return e
        if x.kind=="id":
            if s.accept("("):
                args=[]
                if not s.accept(")"):
                    while True:
                        args.append(s.parse_expr())
                        if s.accept(")"): break
                        s.expect(",")
                return {"kind":"call","name":BUILTIN_ALIASES.get(x.val,x.val),"args":args,"line":x.line}
            return {"kind":"var","name":x.val,"line":x.line}
        raise Err(f"unexpected expression {x.val!r}",x.line,x.col)

def type_name(t):
    inv={"i32":"int","fix":"fix","bool":"bool","void":"void","str":"str"}
    return inv.get(t,t) if isinstance(t,str) else f"vec[{t[2]}, {type_name(t[1])}]"

class Checker:
    def __init__(s,prog,profile="host"):
        s.prog=prog; s.profile=profile; s.warnings=[]; s.fns={}; s.globals={}
        for it in prog["items"]:
            if it["kind"]=="fn":
                if it["name"] in s.fns: raise Err(f"function redeclared {it['name']}",it["line"])
                s.fns[it["name"]]=it
            else:
                if it["name"] in s.globals: raise Err(f"global redeclared {it['name']}",it["line"])
                s.globals[it["name"]]=it
        if "main" not in s.fns: raise Err("def main() is missing")
    def warn(s,msg,line): s.warnings.append(f"warning linha {line}: {msg}")
    def check(s):
        for g in s.globals.values():
            if g["kind"]=="register": continue
            if g["init"] and g["init"]["kind"]=="arrlit":
                if not isinstance(g["type"],tuple): raise Err("list initializer needs a vec type",g["line"])
                if len(g["init"]["vals"])>g["type"][2]: raise Err("list longer than vec",g["line"])
                for v in g["init"]["vals"]: s.expr(v,{},False)
            elif g["init"]: s.expr(g["init"],{},False)
        for f in s.fns.values():
            env=dict(f["params"]); s.block(f["body"],env,f,False)
        return s.warnings
    def block(s,b,env,fn,in_bits):
        env=dict(env)
        for st in b["stmts"]: s.stmt(st,env,fn,in_bits)
    def stmt(s,st,env,fn,in_bits):
        k=st["kind"]
        if k=="block": s.block(st,env,fn,in_bits)
        elif k=="let":
            if st["name"] in env: raise Err(f"redeclaration {st['name']}",st["line"])
            t=s.expr(st["init"],env,in_bits); env[st["name"]]=st["type"] or t; st["type"]=env[st["name"]]
        elif k=="assign":
            vt=s.expr(st["val"],env,in_bits)
            if st["target"]["kind"]=="var" and st["target"]["name"] not in env \
               and st["target"]["name"] not in s.globals:
                env[st["target"]["name"]]=vt; st["decl"]=True; tt=vt
            else:
                tt=s.expr(st["target"],env,in_bits)
            if tt not in ("i32","fix","bool") or vt not in ("i32","fix","bool"):
                raise Err("invalid assignment type",st["line"])
        elif k=="expr": s.expr(st["expr"],env,in_bits)
        elif k=="if":
            s.expr(st["cond"],env,in_bits); s.block(st["then"],env,fn,in_bits)
            if st["else"]: s.block(st["else"],env,fn,in_bits)
        elif k=="while": s.expr(st["cond"],env,in_bits); s.block(st["body"],env,fn,in_bits)
        elif k=="repeat":
            s.expr(st["count"],env,in_bits); s.block(st["body"],env,fn,in_bits)
        elif k=="for":
            if st["start"] is not None: s.expr(st["start"],env,in_bits)
            s.expr(st["end"],env,in_bits)
            env2=dict(env); env2[st["name"]]="i32"; s.block(st["body"],env2,fn,in_bits)
        elif k=="return":
            if st["val"] is not None: s.expr(st["val"],env,in_bits)
            elif fn["ret"]!="void": raise Err("return without value in a function returning a value",st["line"])
        elif k=="asm":
            mn=st["text"].strip().split()[0] if st["text"].strip() else ""
            if mn not in ("nop","ret","cli","sti","hlt"):
                raise Err(f"asm not validated: {mn!r} (immediate validation failed)",st["line"])
            if not in_bits: s.warn("asm outside manual: manual layer, misuse may cause UB",st["line"])
        elif k=="bits": s.block(st["body"],env,fn,True)
        elif k in ("break","continue","pass"): pass
        else: raise Err(f"unknown statement {k}",st.get("line",1))
    def expr(s,e,env,in_bits):
        k=e["kind"]
        if k=="int":
            if e["val"]>0x7fffffff and not in_bits: s.warn(f"literal {e['val']} outside i32, truncated",e["line"])
            return "i32"
        if k=="fix": return "fix"
        if k=="bool": return "bool"
        if k=="str": return "str"
        if k=="var":
            if e["name"] in env: return env[e["name"]]
            if e["name"] in s.globals: return s.globals[e["name"]]["type"]
            raise Err(f"undeclared variable {e['name']}",e["line"])
        if k=="index":
            bt=s.expr(e["base"],env,in_bits); s.expr(e["idx"],env,in_bits)
            if not isinstance(bt,tuple): raise Err("indexing a non-vec",e["line"])
            return bt[1]
        if k=="un": return s.expr(e["e"],env,in_bits)
        if k=="bin":
            lt=s.expr(e["l"],env,in_bits); rt=s.expr(e["r"],env,in_bits)
            if e["op"] in ("<<",">>") and e["r"]["kind"]=="int" and e["r"]["val"]>=32 and not in_bits:
                s.warn(f"shift {e['r']['val']} >= 32: result masked, check bits",e["line"])
            if e["op"] in ("/","%") and e["r"]["kind"]=="int" and e["r"]["val"]==0:
                raise Err("literal division by zero",e["line"])
            e["fixy"]="fix" in (lt,rt)
            if e["op"] in ("==","!=","<",">","<=",">=","&&","||"): return "bool"
            return "fix" if e["fixy"] else "i32"
        if k=="call":
            name=e["name"]
            if name=="print":
                if len(e["args"])!=1: raise Err("print: exactly one argument",e["line"])
                at=s.expr(e["args"][0],env,in_bits)
                e["name"]={"str":"print_str","fix":"print_fix"}.get(at,"print_int")
                if e["name"] in PROFILES[s.profile]["blocked"]:
                    raise Err(f"{e['name']} blocked in profile {s.profile}",e["line"])
                return "void"
            if name in BUILTINS:
                ret,params=BUILTINS[name]
                if name in PROFILES[s.profile]["blocked"]:
                    raise Err(f"{name} blocked in profile {s.profile}",e["line"])
                if len(e["args"])!=len(params): raise Err(f"{name}: wrong arity",e["line"])
                for a in e["args"]: s.expr(a,env,in_bits)
                if name=="mem_peek" and e["args"][0]["kind"]=="int" and e["args"][0]["val"]%4 and not in_bits:
                    s.warn("mem_peek unaligned (addr % 4 != 0)",e["line"])
                return ret
            if name not in s.fns: raise Err(f"undeclared function {name}",e["line"])
            f=s.fns[name]
            if len(e["args"])!=len(f["params"]): raise Err(f"{name}: wrong arity",e["line"])
            for a in e["args"]: s.expr(a,env,in_bits)
            return f["ret"]
        raise Err(f"unknown expression {k}",e.get("line",1))

def wrap32(v):
    v&=0xffffffff
    return v-0x100000000 if v>=0x80000000 else v

class VM:
    """Bytecode-ish tree VM over checked AST; deterministic integer/fix math."""
    def __init__(s,prog,stdin_data="",fb_w=160,fb_h=120,mem_size=65536):
        s.prog=prog; s.fns={i["name"]:i for i in prog["items"] if i["kind"]=="fn"}
        s.globals={}; s.reg_mem={}; s.registers={i['name']:i for i in prog['items'] if i['kind']=='register'}; s.out=[]; s.stdin=list(stdin_data.encode()); s.stdin_pos=0
        s.ticks=0; s.mem=bytearray(mem_size); s.fb_w=fb_w; s.fb_h=fb_h
        s.fb=[0]*(fb_w*fb_h); s.frames=[]; s.exit_code=0; s.steps=0
        for i in range(0,min(256,mem_size),4):
            s.mem[i:i+4]=(0x4f565342+i).to_bytes(4,"little")
        for g in [i for i in prog["items"] if i["kind"] in ("global","register")]:
            if g["kind"]=="register":
                s.globals[g["name"]]=0; continue
            if isinstance(g["type"],tuple):
                vals=[0]*g["type"][2]
                if g["init"] and g["init"]["kind"]=="arrlit":
                    for j,v in enumerate(g["init"]["vals"]): vals[j]=s.eval(v,{})
                s.globals[g["name"]]=vals
            else:
                s.globals[g["name"]]=s.eval(g["init"],{}) if g["init"] else 0
    def run(s):
        try: s.call("main",[])
        except _Exit as e: s.exit_code=e.code
        return s.exit_code
    def call(s,name,args):
        f=s.fns[name]; env={p[0]:a for p,a in zip(f["params"],args)}
        try: s.block(f["body"],env)
        except _Return as r: return r.val
        return 0
    def block(s,b,env):
        for st in b["stmts"]: s.stmt(st,env)
    def stmt(s,st,env):
        s.steps+=1
        if s.steps>50_000_000: raise Err("limite de passos excedido")
        k=st["kind"]
        if k=="block": s.block(st,env)
        elif k=="let": env[st["name"]]=s.eval(st["init"],env)
        elif k=="assign":
            v=s.eval(st["val"],env); t=st["target"]
            if t["kind"]=="var":
                if t["name"] in s.registers: s.reg_mem[s.registers[t["name"]]["addr"]]=wrap32(v)
                elif t["name"] in env: env[t["name"]]=v
                else: s.globals[t["name"]]=v
            elif t["kind"]=="index":
                arr=s.eval_ref(t["base"],env); idx=s.eval(t["idx"],env)
                if idx<0 or idx>=len(arr): raise Err(f"index out of bounds {idx}",st["line"])
                arr[idx]=v
            else: raise Err("invalid assignment target",st["line"])
        elif k=="expr": s.eval(st["expr"],env)
        elif k=="if":
            if s.eval(st["cond"],env): s.block(st["then"],env)
            elif st["else"]: s.block(st["else"],env)
        elif k=="while":
            while s.eval(st["cond"],env):
                s.ticks+=1; s.steps+=1
                if s.steps>50_000_000: raise Err("limite de passos excedido")
                try: s.block(st["body"],env)
                except _Break: break
                except _Continue: continue
        elif k=="for":
            lo=s.eval(st["start"],env) if st["start"] is not None else 0
            hi=s.eval(st["end"],env); env[st["name"]]=lo
            while env[st["name"]]<hi:
                s.ticks+=1; s.steps+=1
                if s.steps>50_000_000: raise Err("step limit exceeded")
                try: s.block(st["body"],env)
                except _Break: break
                except _Continue: pass
                env[st["name"]]+=1
        elif k=="repeat":
            n=s.eval(st["count"],env)
            if n<0: raise Err("repeat count is negative",st["line"])
            for _ in range(n):
                s.ticks+=1; s.steps+=1
                if s.steps>50_000_000: raise Err("step limit exceeded")
                try: s.block(st["body"],env)
                except _Break: break
                except _Continue: continue
        elif k=="pass": pass
        elif k=="return": raise _Return(s.eval(st["val"],env) if st["val"] is not None else 0)
        elif k=="break": raise _Break()
        elif k=="continue": raise _Continue()
        elif k=="asm": pass
        elif k=="bits": s.block(st["body"],env)
    def eval_ref(s,e,env):
        if e["kind"]=="var":
            if e["name"] in env: return env[e["name"]]
            return s.globals[e["name"]]
        raise Err("invalid reference",e.get("line",1))
    def eval(s,e,env):
        k=e["kind"]
        if k in ("int","fix","bool"): return wrap32(e["val"]) if k!="fix" else e["val"]
        if k=="str": return e["val"]
        if k=="var":
            if e["name"] in s.registers: return s.reg_mem.get(s.registers[e["name"]]["addr"],0)
            if e["name"] in env: return env[e["name"]]
            return s.globals[e["name"]]
        if k=="index":
            arr=s.eval_ref(e["base"],env); idx=s.eval(e["idx"],env)
            if idx<0 or idx>=len(arr): raise Err(f"index out of bounds {idx}",e["line"])
            return arr[idx]
        if k=="un":
            v=s.eval(e["e"],env)
            return wrap32(-v) if e["op"]=="-" else (0 if v else 1) if e["op"]=="!" else wrap32(~v)
        if k=="bin":
            op=e["op"]
            if op=="&&": return 1 if s.eval(e["l"],env) and s.eval(e["r"],env) else 0
            if op=="||": return 1 if s.eval(e["l"],env) or s.eval(e["r"],env) else 0
            a=s.eval(e["l"],env); b=s.eval(e["r"],env)
            # fix arithmetic detected by literal/typed nodes is approximated:
            # values are Q16.16 ints; mul/div need rescale when either side is fix-typed.
            fixy=e.get("fixy",False)
            if op in ("+|","-|","*|"):
                if op=="+|": r=a+b
                elif op=="-|": r=a-b
                else: r=(a*b)>>16 if fixy else a*b
                return max(-0x80000000,min(0x7fffffff,r))
            if op=="+": return wrap32(a+b)
            if op=="-": return wrap32(a-b)
            if op=="*": return wrap32((a*b)>>16) if fixy else wrap32(a*b)
            if op=="/":
                if b==0: raise Err("division by zero",e["line"])
                return wrap32(int(a*65536/b)) if fixy else wrap32(int(a/b))
            if op=="%":
                if b==0: raise Err("division by zero",e["line"])
                return wrap32(a%b)
            if op=="<<": return wrap32(a<<(b&31))
            if op==">>": return wrap32(a>>(b&31))
            if op=="&": return wrap32(a&b)
            if op=="|": return wrap32(a|b)
            if op=="^": return wrap32(a^b)
            if op=="==": return 1 if a==b else 0
            if op=="!=": return 1 if a!=b else 0
            if op=="<": return 1 if a<b else 0
            if op==">": return 1 if a>b else 0
            if op=="<=": return 1 if a<=b else 0
            if op==">=": return 1 if a>=b else 0
        if k=="call":
            args=[s.eval(a,env) for a in e["args"]]
            return s.builtin(e["name"],args,e) if e["name"] in BUILTINS else s.call(e["name"],args)
        raise Err(f"unknown eval {k}",e.get("line",1))
    def _is_fix(s,e,env):
        if e["kind"]=="fix": return True
        if e["kind"]=="call" and e["name"] in BUILTINS: return BUILTINS[e["name"]][0]=="fix"
        if e["kind"]=="bin": return s._is_fix(e["l"],env) or s._is_fix(e["r"],env)
        if e["kind"]=="un": return s._is_fix(e["e"],env)
        return False
    def builtin(s,name,args,e):
        if name=="print_str": s.out.append(str(args[0])); return 0
        if name=="print_int": s.out.append(str(args[0])); return 0
        if name=="print_fix": s.out.append(f"{args[0]/65536:.4f}"); return 0
        if name=="print_char": s.out.append(chr(args[0]&0xff)); return 0
        if name=="read_char":
            if s.stdin_pos>=len(s.stdin): return -1
            v=s.stdin[s.stdin_pos]; s.stdin_pos+=1; return v
        if name=="ticks": s.ticks+=1; return s.ticks
        if name=="mem_peek":
            a=args[0]
            if a<0 or a+4>len(s.mem): raise Err(f"mem_peek out of memory {a}",e["line"])
            return int.from_bytes(s.mem[a:a+4],"little",signed=True)
        if name=="mem_poke":
            a=args[0]
            if a<0 or a+4>len(s.mem): raise Err(f"mem_poke out of memory {a}",e["line"])
            s.mem[a:a+4]=(args[1]&0xffffffff).to_bytes(4,"little"); return 0
        if name=="fb_clear":
            s.fb=[args[0]]*(s.fb_w*s.fb_h); return 0
        if name=="fb_set":
            x,y,v=args
            if 0<=x<s.fb_w and 0<=y<s.fb_h: s.fb[y*s.fb_w+x]=v
            return 0
        if name=="fb_w": return s.fb_w
        if name=="fb_h": return s.fb_h
        if name=="exit": raise _Exit(args[0])
        if name=="fix_from_int": return wrap32(args[0]<<16)
        if name=="fix_to_int": return args[0]>>16
        raise Err(f"builtin {name}",e["line"])
    def snapshot_frame(s):
        s.frames.append(bytes((v&0xff) for v in s.fb))

class _Return(Exception):
    def __init__(s,v): s.val=v
class _Break(Exception): pass
class _Continue(Exception): pass
class _Exit(Exception):
    def __init__(s,c): s.code=c

# ---- C lowering (AOT por perfil) ----
def c_type(t): return "int32_t" if t in ("i32","fix","bool") else "void"
class CEmit:
    def __init__(s,prog,profile):
        s.prog=prog; s.profile=profile; s.fns={i["name"]:i for i in prog["items"] if i["kind"]=="fn"}
        s.globals={i["name"]:i for i in prog["items"] if i["kind"] in ("global","register")}
    def emit(s):
        L=["/* generated by ovsb-L; credits: bugsappetit */",
           "#include <stdint.h>","#include <stdio.h>","#include <stdlib.h>","#include <string.h>",
           "static int32_t ovsb_ticks_v=0; static unsigned char ovsb_mem[65536];",
           "static int32_t ovsb_fb[160*120];",
           "static void print_str(const char*s){fputs(s,stdout);}",
           "static void print_int(int32_t v){printf(\"%d\",v);}",
           "static void print_fix(int32_t v){printf(\"%.4f\",v/65536.0);}",
           "static void print_char(int32_t v){putchar(v&0xff);}",
           "static int32_t read_char(void){int c=getchar();return c==EOF?-1:c;}",
           "static int32_t ticks(void){return ++ovsb_ticks_v;}",
           "static int32_t mem_peek(int32_t a){int32_t v;memcpy(&v,ovsb_mem+a,4);return v;}",
           "static void mem_poke(int32_t a,int32_t v){memcpy(ovsb_mem+a,&v,4);}",
           "static void fb_clear(int32_t v){for(int i=0;i<160*120;i++)ovsb_fb[i]=v;}",
           "static void fb_set(int32_t x,int32_t y,int32_t v){if(x>=0&&x<160&&y>=0&&y<120)ovsb_fb[y*160+x]=v;}",
           "static int32_t fb_w(void){return 160;} static int32_t fb_h(void){return 120;}",
           "static void ovsb_exit(int32_t c){exit(c);}",
           "static int32_t fix_from_int(int32_t v){return v<<16;}",
           "static int32_t fix_to_int(int32_t v){return v>>16;}",
           "static int32_t ovsb_sat(int64_t v){return v>2147483647?2147483647:v<-2147483647-1?-2147483647-1:(int32_t)v;}"]
        for g in s.globals.values():
            if g["kind"]=="register": continue
            if isinstance(g["type"],tuple):
                vals=[]
                if g["init"] and g["init"]["kind"]=="arrlit":
                    vals=[s.expr(v) for v in g["init"]["vals"]]
                vals+=["0"]*(g["type"][2]-len(vals))
                L.append(f"static int32_t {g['name']}[{g['type'][2]}]={{ {','.join(vals)} }};")
            else:
                init=s.expr(g["init"]) if g["init"] else "0"
                L.append(f"static int32_t {g['name']}={init};")
        for f in s.fns.values():
            params=",".join(f"int32_t {p[0]}" for p in f["params"]) or "void"
            L.append(f"static {c_type(f['ret'])} ovsb_{f['name']}({params});")
        for f in s.fns.values():
            params=",".join(f"int32_t {p[0]}" for p in f["params"]) or "void"
            L.append(f"static {c_type(f['ret'])} ovsb_{f['name']}({params}){{")
            L+=s.block(f["body"],1)
            if f["ret"]!="void": L.append("  return 0;")
            L.append("}")
        entry=PROFILES[s.profile]["entry"]
        if entry=="main":
            L.append("int main(void){ovsb_main();return 0;}")
        elif entry=="kmain":
            L.append("void kmain(void){ovsb_main();} int main(void){kmain();return 0;}")
        elif entry=="reset_handler":
            L.append("void reset_handler(void){ovsb_main();} int main(void){reset_handler();return 0;}")
        else:
            L.append("void frame_loop(void){ovsb_main();} int main(void){frame_loop();return 0;}")
        return "\n".join(L)+"\n"
    def block(s,b,ind):
        L=[]
        for st in b["stmts"]: L+=s.stmt(st,ind)
        return L
    def stmt(s,st,ind):
        p="  "*ind; k=st["kind"]
        if k=="block": return [p+"{"]+s.block(st,ind+1)+[p+"}"]
        if k=="let": return [f"{p}int32_t {st['name']}={s.expr(st['init'])};"]
        if k=="assign":
            decl="int32_t " if st.get("decl") else ""
            return [f"{p}{decl}{s.expr(st['target'])}={s.expr(st['val'])};"]
        if k=="expr": return [f"{p}{s.expr(st['expr'])};"]
        if k=="if":
            L=[f"{p}if({s.expr(st['cond'])}){{"]+s.block(st["then"],ind+1)+[p+"}"]
            if st["else"]: L+=[p+"else{"]+s.block(st["else"],ind+1)+[p+"}"]
            return L
        if k=="while": return [f"{p}while({s.expr(st['cond'])}){{"]+s.block(st["body"],ind+1)+[p+"}"]
        if k=="for":
            lo=s.expr(st["start"]) if st["start"] is not None else "0"
            return [f"{p}for(int32_t {st['name']}={lo};{st['name']}<{s.expr(st['end'])};{st['name']}++){{"]+s.block(st["body"],ind+1)+[p+"}"]
        if k=="pass": return [p+"/* pass */"]
        if k=="repeat":
            return [f"{p}for(int32_t ovsb_r{st['line']}=0;ovsb_r{st['line']}<{s.expr(st['count'])};ovsb_r{st['line']}++){{"]+s.block(st["body"],ind+1)+[p+"}"]
        if k=="return": return [f"{p}return {s.expr(st['val'])};" if st["val"] is not None else p+"return;"]
        if k in ("break","continue"): return [p+k+";"]
        if k=="asm": return [p+f"/* validated asm: {st['text']} (no-op on host) */"]
        if k=="bits": return s.block(st["body"],ind)
        return []
    def expr(s,e):
        k=e["kind"]
        if k=="int": return str(wrap32(e["val"]))
        if k=="fix": return str(e["val"])
        if k=="bool": return str(e["val"])
        if k=="str": return json.dumps(e["val"])
        if k=="var":
            g=s.globals.get(e["name"])
            if g and g["kind"]=="register":
                return f"(*(volatile int32_t*){g['addr']}u)"
            return e["name"]
        if k=="index": return f"{s.expr(e['base'])}[{s.expr(e['idx'])}]"
        if k=="un": return f"({e['op']}{s.expr(e['e'])})"
        if k=="bin":
            a,b=s.expr(e["l"]),s.expr(e["r"]); op=e["op"]
            fixy=e.get("fixy",False)
            if op=="+|": return f"ovsb_sat((int64_t)({a})+({b}))"
            if op=="-|": return f"ovsb_sat((int64_t)({a})-({b}))"
            if op=="*|":
                return f"ovsb_sat((((int64_t)({a})*({b}))>>16))" if fixy else f"ovsb_sat((int64_t)({a})*({b}))"
            if op=="*" and fixy: return f"((int32_t)(((int64_t)({a})*({b}))>>16))"
            if op=="/" and fixy: return f"((int32_t)(((int64_t)({a})<<16)/({b})))"
            if op in ("<<",">>"): return f"(({a}){op}(({b})&31))"
            return f"(({a}){op}({b}))"
        if k=="call":
            name="ovsb_exit" if e["name"]=="exit" else e["name"] if e["name"] in BUILTINS else "ovsb_"+e["name"]
            return f"{name}({','.join(s.expr(a) for a in e['args'])})"
        return "0"

def _prune_only(node,profile):
    if isinstance(node,dict):
        if "stmts" in node:
            out=[]
            for st in node["stmts"]:
                if st["kind"]=="only":
                    keep=(st["profile"]==profile) != st["neg"]
                    if keep:
                        _prune_only(st["body"],profile); out+=st["body"]["stmts"]
                else:
                    _prune_only(st,profile); out.append(st)
            node["stmts"]=out
        else:
            for v in node.values(): _prune_only(v,profile)
    elif isinstance(node,list):
        for v in node: _prune_only(v,profile)

def compile_src(src,profile="host"):
    if len(src.encode())>PROFILES[profile]["max_src"]:
        raise Err(f"source above profile limit {profile}")
    prog=Parser(lex(src)).parse_program()
    _prune_only(prog,profile)
    warnings=Checker(prog,profile).check()
    return prog,warnings

def ir_dump(prog):
    lines=[]
    for it in prog["items"]:
        if it["kind"]=="fn": lines.append(f"def {it['name']}({', '.join(p[0]+': '+type_name(p[1]) for p in it['params'])}) -> {type_name(it['ret'])}")
        elif it["kind"]=="register": lines.append(f"register {it['name']}: {type_name(it['type'])} @ {hex(it['addr'])}")
        else: lines.append(f"reserve {it['name']}: {type_name(it['type'])}")
    return "\n".join(lines)+"\n"

# ---- Adaptadores python.math -> ovsb-L ----
ADAPTER_OK=["sin","cos","sqrt"]
ADAPTER_BLOCKED={"log":"series/precision outside this round bare-metal budget",
 "exp":"same as log","pow":"real exponent, no safe lowering","tan":"singularity without guard",
 "asin":"restricted domain, no dedicated LUT","acos":"restricted domain, no dedicated LUT",
 "atan2":"quadrants, no dedicated LUT","sinh":"hyperbolic, outside subset",
 "gamma":"outside subset","erf":"outside subset"}
def gen_adapter():
    lut=[int(round(math.sin(i/64*math.pi/2)*65536)) for i in range(65)]
    src=["# generated adapter: python.math -> ovsb-L (Q16.16/LUT)",
         "# credits: bugsappetit",
         f"reserve SINE_LUT: vec[65, int] = [{','.join(str(v) for v in lut)}]",
         "def math_sin(x: fix) -> fix:",
         "    two_pi: fix = 6.2832",
         "    half_pi: fix = 1.5708",
         "    pi: fix = 3.1416",
         "    v = x",
         "    while v > pi:",
         "        v = v - two_pi",
         "    while v < 0.0 - pi:",
         "        v = v + two_pi",
         "    sign: fix = 1.0",
         "    if v < 0.0:",
         "        sign = 0.0 - 1.0",
         "        v = 0.0 - v",
         "    if v > half_pi:",
         "        v = pi - v",
         "    pos = v / half_pi * 64.0",
         "    idx = int_from_fix(pos)",
         "    if idx >= 64:",
         "        return sign",
         "    frac = pos - fix_from_int(idx)",
         "    a: fix = SINE_LUT[idx]",
         "    b: fix = SINE_LUT[idx + 1]",
         "    return sign * (a + (b - a) * frac)",
         "def math_cos(x: fix) -> fix:",
         "    return math_sin(x + 1.5708)",
         "def math_sqrt(x: fix) -> fix:",
         "    if x <= 0.0:",
         "        return 0.0",
         "    g: fix = x",
         "    if g > 1.0:",
         "        g = x / 2.0",
         "    else:",
         "        g = 1.0",
         "    for i in range(24):",
         "        g = (g + x / g) / 2.0",
         "    return g",
         ""]
    report={"lowered":{k:"Q16.16/LUT" for k in ADAPTER_OK},
            "blocked_bare_metal":ADAPTER_BLOCKED,
            "lut_entries":65,"lut_bytes":65*4}
    return "\n".join(src),report

def main(argv=None):
    ap=argparse.ArgumentParser(prog="ovsb-l")
    sub=ap.add_subparsers(dest="cmd",required=True)
    for name in ("check","run","emit-c","ir"):
        p=sub.add_parser(name); p.add_argument("file"); p.add_argument("--profile",default="host",choices=list(PROFILES))
        p.add_argument("--stdin-file"); p.add_argument("--stdin",action="store_true"); p.add_argument("--out")
    p=sub.add_parser("adapter"); p.add_argument("--out",default="build/math_adapter.ovsb")
    p.add_argument("--report",default="build/math_adapter_report.json")
    a=ap.parse_args(argv)
    try:
        if a.cmd=="adapter":
            src,rep=gen_adapter()
            os.makedirs(os.path.dirname(a.out) or ".",exist_ok=True)
            open(a.out,"w").write(src); open(a.report,"w").write(json.dumps(rep,indent=2)+"\n")
            print(f"adapter: {a.out} lowered={','.join(ADAPTER_OK)} blocked={len(ADAPTER_BLOCKED)}")
            return 0
        src=open(a.file).read(); t0=time.perf_counter()
        prog,warnings=compile_src(src,a.profile); dt=(time.perf_counter()-t0)*1000
        for w in warnings: print(w,file=sys.stderr)
        if a.cmd=="check":
            print(f"ok {a.file} profile={a.profile} warnings={len(warnings)} compile_ms={dt:.2f}")
        elif a.cmd=="ir":
            out=ir_dump(prog)
            if a.out: open(a.out,"w").write(out)
            else: print(out,end="")
        elif a.cmd=="emit-c":
            out=CEmit(prog,a.profile).emit()
            if a.out: open(a.out,"w").write(out); print(f"emit-c {a.out} bytes={len(out)} profile={a.profile}")
            else: print(out,end="")
        elif a.cmd=="run":
            data=open(a.stdin_file).read() if a.stdin_file else sys.stdin.read() if a.stdin else ""
            vm=VM(prog,stdin_data=data); t1=time.perf_counter(); code=vm.run(); rt=(time.perf_counter()-t1)*1000
            sys.stdout.write("".join(vm.out))
            print(f"[ovsb-l run exit={code} steps={vm.steps} ticks={vm.ticks} run_ms={rt:.2f}]",file=sys.stderr)
            return code
        return 0
    except Err as e:
        print(f"erro {e}",file=sys.stderr); return 1
    except FileNotFoundError as e:
        print(f"file not found: {e.filename}",file=sys.stderr); return 1

if __name__=="__main__":
    raise SystemExit(main())
