//! ovsb-L toolchain: lexer, parser, checker, VM, C lowering, adapters.
//! Credits: bugsappetit.
//!
//! Python-like surface, English only. ovsb particulars: typed `fix` Q16.16,
//! `reserve` (static globals), `register` MMIO, `repeat` bounded loops,
//! saturating `+|` `-|` `*|`, `only`/`gate` profile blocks, `manual:`/`asm`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

pub const KEYWORDS: &[&str] = &[
    "def", "reserve", "if", "elif", "else", "while", "for", "in", "range", "return", "True",
    "False", "asm", "manual", "break", "continue", "pass", "and", "or", "not", "vec", "repeat",
    "register", "only", "bounded", "mmio", "gate", "static",
];

#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    Int,
    Fix,
    Bool,
    Void,
    Str,
    Vec(Box<Type>, usize),
}

impl Type {
    pub fn name(&self) -> String {
        match self {
            Type::Int => "int".into(),
            Type::Fix => "fix".into(),
            Type::Bool => "bool".into(),
            Type::Void => "void".into(),
            Type::Str => "str".into(),
            Type::Vec(inner, n) => format!("vec[{}, {}]", n, inner.name()),
        }
    }
    fn scalar(&self) -> bool {
        matches!(self, Type::Int | Type::Fix | Type::Bool)
    }
}

pub struct Profile {
    pub entry: &'static str,
    pub blocked: &'static [&'static str],
    pub max_src: usize,
}

pub fn profile(name: &str) -> Option<Profile> {
    Some(match name {
        "host" => Profile {
            entry: "main",
            blocked: &[],
            max_src: 10_000_000,
        },
        "desktop" => Profile {
            entry: "main",
            blocked: &[],
            max_src: 10_000_000,
        },
        "os" => Profile {
            entry: "kmain",
            blocked: &[],
            max_src: 2_000_000,
        },
        "mcu" => Profile {
            entry: "reset_handler",
            blocked: &["print_str", "fb_set", "fb_clear"],
            max_src: 262_144,
        },
        "frame" => Profile {
            entry: "frame_loop",
            blocked: &["read_char"],
            max_src: 2_000_000,
        },
        _ => return None,
    })
}

pub const PROFILE_NAMES: &[&str] = &["host", "desktop", "os", "mcu", "frame"];

/// Builtin signature: (return type, parameter types).
pub fn builtin(name: &str) -> Option<(Type, &'static [Type])> {
    use Type::*;
    Some(match name {
        "print_str" => (Void, &[Str]),
        "print_int" | "print_fix" | "print_char" => (Void, &[Int]),
        "read_char" | "ticks" | "fb_w" | "fb_h" => (Int, &[]),
        "mem_peek" => (Int, &[Int]),
        "mem_poke" => (Void, &[Int, Int]),
        "fb_clear" => (Void, &[Int]),
        "fb_set" => (Void, &[Int, Int, Int]),
        "exit" => (Void, &[Int]),
        "fix_from_int" => (Fix, &[Int]),
        "fix_to_int" => (Int, &[Fix]),
        _ => return None,
    })
}

#[derive(Debug, Clone)]
pub struct Err {
    pub msg: String,
    pub line: usize,
    pub col: usize,
}

impl Err {
    pub fn new(msg: impl Into<String>, line: usize) -> Self {
        Err {
            msg: msg.into(),
            line,
            col: 1,
        }
    }
    pub fn at(msg: impl Into<String>, line: usize, col: usize) -> Self {
        Err {
            msg: msg.into(),
            line,
            col,
        }
    }
}

impl fmt::Display for Err {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.col, self.msg)
    }
}
impl std::error::Error for Err {}

pub type Res<T> = Result<T, Err>;

// ---------------- Lexer ----------------

#[derive(Debug, Clone, PartialEq)]
pub enum TokKind {
    Id,
    Kw,
    Int(i64),
    Fix(i64),
    Str(String),
    Sym(String),
    Indent,
    Dedent,
    Nl,
    Eof,
}

#[derive(Debug, Clone)]
pub struct Tok {
    pub kind: TokKind,
    pub val: String,
    pub line: usize,
    pub col: usize,
}

fn expand_tabs(raw: &str) -> String {
    let mut out = String::new();
    let mut col = 0usize;
    for ch in raw.chars() {
        if ch == '\t' {
            let n = 4 - (col % 4);
            for _ in 0..n {
                out.push(' ');
            }
            col += n;
        } else {
            out.push(ch);
            col += 1;
        }
    }
    out
}

fn lex_line(text: &str, line: usize) -> Res<Vec<Tok>> {
    let chars: Vec<char> = text.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        let col = i + 1;
        if ch == ' ' || ch == '\t' || ch == '\r' {
            i += 1;
            continue;
        }
        if ch == '#' {
            break;
        }
        if ch == '"' {
            let mut j = i + 1;
            let mut out = String::new();
            while j < chars.len() && chars[j] != '"' {
                if chars[j] == '\\' {
                    j += 1;
                    let esc = if j < chars.len() { chars[j] } else { '\0' };
                    out.push(match esc {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        '0' => '\0',
                        '"' => '"',
                        '\\' => '\\',
                        other => other,
                    });
                    j += 1;
                } else {
                    out.push(chars[j]);
                    j += 1;
                }
            }
            if j >= chars.len() {
                return Err(Err::at("unterminated string", line, col));
            }
            toks.push(Tok {
                kind: TokKind::Str(out.clone()),
                val: out,
                line,
                col,
            });
            i = j + 1;
            continue;
        }
        if ch == '\'' {
            if i + 2 >= chars.len() || chars[i + 2] != '\'' {
                return Err(Err::at("invalid char literal", line, col));
            }
            let v = chars[i + 1] as i64;
            toks.push(Tok {
                kind: TokKind::Int(v),
                val: v.to_string(),
                line,
                col,
            });
            i += 3;
            continue;
        }
        if ch.is_ascii_digit() {
            let rest: String = chars[i..].iter().collect();
            if rest.len() > 2 && (rest.starts_with("0x") || rest.starts_with("0X")) {
                let hex: String = rest[2..]
                    .chars()
                    .take_while(|c| c.is_ascii_hexdigit())
                    .collect();
                if !hex.is_empty() {
                    let v = i64::from_str_radix(&hex, 16).unwrap_or(i64::MAX);
                    toks.push(Tok {
                        kind: TokKind::Int(v),
                        val: v.to_string(),
                        line,
                        col,
                    });
                    i += 2 + hex.len();
                    continue;
                }
            }
            let mut j = i;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            if j + 1 < chars.len() && chars[j] == '.' && chars[j + 1].is_ascii_digit() {
                let mut k = j + 1;
                while k < chars.len() && chars[k].is_ascii_digit() {
                    k += 1;
                }
                let txt: String = chars[i..k].iter().collect();
                let v = (txt.parse::<f64>().unwrap_or(0.0) * 65536.0).round_ties_even() as i64;
                toks.push(Tok {
                    kind: TokKind::Fix(v),
                    val: v.to_string(),
                    line,
                    col,
                });
                i = k;
            } else {
                let txt: String = chars[i..j].iter().collect();
                let v: i64 = txt.parse().unwrap_or(i64::MAX);
                toks.push(Tok {
                    kind: TokKind::Int(v),
                    val: v.to_string(),
                    line,
                    col,
                });
                i = j;
            }
            continue;
        }
        if ch.is_alphabetic() || ch == '_' {
            let mut j = i;
            while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            let txt: String = chars[i..j].iter().collect();
            let kind = if KEYWORDS.contains(&txt.as_str()) {
                TokKind::Kw
            } else {
                TokKind::Id
            };
            toks.push(Tok {
                kind,
                val: txt,
                line,
                col,
            });
            i = j;
            continue;
        }
        let two: String = chars[i..usize::min(i + 2, chars.len())].iter().collect();
        if ["==", "!=", "<=", ">=", "<<", ">>", "->", "+|", "-|", "*|"].contains(&two.as_str()) {
            toks.push(Tok {
                kind: TokKind::Sym(two.clone()),
                val: two,
                line,
                col,
            });
            i += 2;
            continue;
        }
        if "()[],:=<>+-*/%&|^~@".contains(ch) {
            toks.push(Tok {
                kind: TokKind::Sym(ch.to_string()),
                val: ch.to_string(),
                line,
                col,
            });
            i += 1;
            continue;
        }
        return Err(Err::at(format!("invalid character {:?}", ch), line, col));
    }
    Ok(toks)
}

/// Python-style indentation: INDENT/DEDENT tokens, one statement per line.
pub fn lex(src: &str) -> Res<Vec<Tok>> {
    let mut toks = Vec::new();
    let mut stack: Vec<usize> = vec![0];
    for (idx, raw) in src.split('\n').enumerate() {
        let lineno = idx + 1;
        let expanded = expand_tabs(raw);
        let stripped = expanded.trim();
        if stripped.is_empty() || stripped.starts_with('#') {
            continue;
        }
        let indent = expanded.len() - expanded.trim_start_matches(' ').len();
        if indent > *stack.last().unwrap() {
            stack.push(indent);
            toks.push(Tok {
                kind: TokKind::Indent,
                val: "INDENT".into(),
                line: lineno,
                col: 1,
            });
        } else if indent < *stack.last().unwrap() {
            while !stack.is_empty() && indent < *stack.last().unwrap() {
                stack.pop();
                toks.push(Tok {
                    kind: TokKind::Dedent,
                    val: "DEDENT".into(),
                    line: lineno,
                    col: 1,
                });
            }
            if stack.is_empty() || *stack.last().unwrap() != indent {
                return Err(Err::at("inconsistent indentation", lineno, indent + 1));
            }
        }
        let n = expanded.chars().count();
        toks.extend(lex_line(&expanded, lineno)?);
        toks.push(Tok {
            kind: TokKind::Nl,
            val: "\n".into(),
            line: lineno,
            col: n + 1,
        });
    }
    let last = src.matches('\n').count() + 1;
    while stack.len() > 1 {
        stack.pop();
        toks.push(Tok {
            kind: TokKind::Dedent,
            val: "DEDENT".into(),
            line: last,
            col: 1,
        });
    }
    toks.push(Tok {
        kind: TokKind::Eof,
        val: String::new(),
        line: last,
        col: 1,
    });
    Ok(toks)
}

// ---------------- AST ----------------

#[derive(Debug, Clone)]
pub enum Expr {
    Int(i64, usize),
    Fix(i64, usize),
    Bool(bool, usize),
    Str(String, usize),
    Var(String, usize),
    Index(Box<Expr>, Box<Expr>, usize),
    Un(String, Box<Expr>, usize),
    Bin {
        op: String,
        l: Box<Expr>,
        r: Box<Expr>,
        line: usize,
        fixy: bool,
    },
    Call {
        name: String,
        args: Vec<Expr>,
        line: usize,
    },
    ArrLit(Vec<Expr>, usize),
}

impl Expr {
    pub fn line(&self) -> usize {
        match self {
            Expr::Int(_, l)
            | Expr::Fix(_, l)
            | Expr::Bool(_, l)
            | Expr::Str(_, l)
            | Expr::Var(_, l)
            | Expr::Index(_, _, l)
            | Expr::Un(_, _, l)
            | Expr::ArrLit(_, l) => *l,
            Expr::Bin { line, .. } | Expr::Call { line, .. } => *line,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Block(Vec<Stmt>, usize),
    Let {
        name: String,
        ty: Type,
        init: Expr,
        line: usize,
    },
    Assign {
        target: Expr,
        val: Expr,
        decl: bool,
        line: usize,
    },
    Expr(Expr, usize),
    If {
        cond: Expr,
        then: Vec<Stmt>,
        els: Option<Vec<Stmt>>,
        line: usize,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
        line: usize,
    },
    For {
        name: String,
        start: Option<Expr>,
        end: Expr,
        body: Vec<Stmt>,
        line: usize,
    },
    Repeat {
        count: Expr,
        body: Vec<Stmt>,
        line: usize,
    },
    Only {
        profile: String,
        neg: bool,
        body: Vec<Stmt>,
        line: usize,
    },
    Return(Option<Expr>, usize),
    Break(usize),
    Continue(usize),
    Pass(usize),
    Asm(String, usize),
    Bits(Vec<Stmt>, usize),
}

impl Stmt {
    pub fn line(&self) -> usize {
        match self {
            Stmt::Block(_, l)
            | Stmt::Expr(_, l)
            | Stmt::Return(_, l)
            | Stmt::Break(l)
            | Stmt::Continue(l)
            | Stmt::Pass(l)
            | Stmt::Asm(_, l)
            | Stmt::Bits(_, l) => *l,
            Stmt::Let { line, .. }
            | Stmt::Assign { line, .. }
            | Stmt::If { line, .. }
            | Stmt::While { line, .. }
            | Stmt::For { line, .. }
            | Stmt::Repeat { line, .. }
            | Stmt::Only { line, .. } => *line,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Item {
    Fn {
        name: String,
        params: Vec<(String, Type)>,
        ret: Type,
        body: Vec<Stmt>,
        line: usize,
    },
    Global {
        name: String,
        ty: Type,
        init: Option<Expr>,
        line: usize,
    },
    Register {
        name: String,
        ty: Type,
        addr: i64,
        line: usize,
    },
}

impl Item {
    pub fn name(&self) -> &str {
        match self {
            Item::Fn { name, .. } | Item::Global { name, .. } | Item::Register { name, .. } => name,
        }
    }
    pub fn line(&self) -> usize {
        match self {
            Item::Fn { line, .. } | Item::Global { line, .. } | Item::Register { line, .. } => {
                *line
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Program {
    pub items: Vec<Item>,
}

// ---------------- Parser ----------------

pub struct Parser {
    t: Vec<Tok>,
    i: usize,
}

impl Parser {
    pub fn new(t: Vec<Tok>) -> Self {
        Parser { t, i: 0 }
    }
    fn peek(&self) -> &Tok {
        &self.t[self.i]
    }
    fn next(&mut self) -> Tok {
        let x = self.t[self.i].clone();
        if self.i + 1 < self.t.len() {
            self.i += 1;
        }
        x
    }
    fn accept(&mut self, val: &str) -> bool {
        if self.peek().val == val {
            self.next();
            true
        } else {
            false
        }
    }
    fn expect(&mut self, val: &str) -> Res<Tok> {
        let x = self.next();
        if x.val != val {
            return Err(Err::at(
                format!("expected {:?}, got {:?}", val, x.val),
                x.line,
                x.col,
            ));
        }
        Ok(x)
    }
    fn expect_id(&mut self) -> Res<Tok> {
        let x = self.next();
        if x.kind != TokKind::Id {
            return Err(Err::at(
                format!("expected identifier, got {:?}", x.val),
                x.line,
                x.col,
            ));
        }
        Ok(x)
    }
    fn skip_nl(&mut self) {
        while self.peek().kind == TokKind::Nl {
            self.next();
        }
    }
    fn line_end(&mut self) -> Res<()> {
        if self.peek().kind == TokKind::Nl {
            self.skip_nl();
            return Ok(());
        }
        if matches!(self.peek().kind, TokKind::Eof | TokKind::Dedent) {
            return Ok(());
        }
        let x = self.peek().clone();
        Err(Err::at(
            format!("expected end of line, got {:?}", x.val),
            x.line,
            x.col,
        ))
    }
    pub fn parse_program(&mut self) -> Res<Program> {
        let mut items = Vec::new();
        self.skip_nl();
        while self.peek().kind != TokKind::Eof {
            match self.peek().val.as_str() {
                "def" => items.push(self.parse_fn()?),
                "reserve" | "static" => items.push(self.parse_global()?),
                "register" | "mmio" => items.push(self.parse_register()?),
                _ => {
                    let x = self.peek().clone();
                    return Err(Err::at("expected def, reserve or register", x.line, x.col));
                }
            }
            self.skip_nl();
        }
        Ok(Program { items })
    }
    fn parse_type(&mut self) -> Res<Type> {
        let x = self.next();
        Ok(match x.val.as_str() {
            "int" => Type::Int,
            "fix" => Type::Fix,
            "bool" => Type::Bool,
            "void" => Type::Void,
            "str" => Type::Str,
            "vec" => {
                self.expect("[")?;
                let n = self.next();
                let size = match n.kind {
                    TokKind::Int(v) if v >= 0 => v as usize,
                    _ => return Err(Err::at("vec size must be an integer", n.line, n.col)),
                };
                self.expect(",")?;
                let inner = self.parse_type()?;
                self.expect("]")?;
                Type::Vec(Box::new(inner), size)
            }
            _ => return Err(Err::at(format!("unknown type {:?}", x.val), x.line, x.col)),
        })
    }
    fn parse_global(&mut self) -> Res<Item> {
        let st = self.next();
        let name = self.expect_id()?;
        self.expect(":")?;
        let ty = self.parse_type()?;
        let mut init = None;
        if self.accept("=") {
            if self.accept("[") {
                let mut vals = Vec::new();
                if !self.accept("]") {
                    loop {
                        vals.push(self.parse_expr()?);
                        if self.accept("]") {
                            break;
                        }
                        self.expect(",")?;
                    }
                }
                init = Some(Expr::ArrLit(vals, st.line));
            } else {
                init = Some(self.parse_expr()?);
            }
        }
        self.line_end()?;
        Ok(Item::Global {
            name: name.val,
            ty,
            init,
            line: st.line,
        })
    }
    fn parse_register(&mut self) -> Res<Item> {
        // Unique: memory-mapped register. register vga: int @ 0xB8000
        let st = self.next();
        let name = self.expect_id()?;
        self.expect(":")?;
        let ty = self.parse_type()?;
        self.expect("@")?;
        let addr = self.next();
        let addr = match addr.kind {
            TokKind::Int(v) => v,
            _ => {
                return Err(Err::at(
                    "register address must be an integer literal",
                    addr.line,
                    addr.col,
                ))
            }
        };
        self.line_end()?;
        Ok(Item::Register {
            name: name.val,
            ty,
            addr,
            line: st.line,
        })
    }
    fn parse_fn(&mut self) -> Res<Item> {
        let st = self.expect("def")?;
        let name = self.expect_id()?;
        self.expect("(")?;
        let mut params = Vec::new();
        if !self.accept(")") {
            loop {
                let p = self.expect_id()?;
                self.expect(":")?;
                let ty = self.parse_type()?;
                params.push((p.val, ty));
                if self.accept(")") {
                    break;
                }
                self.expect(",")?;
            }
        }
        let mut ret = Type::Void;
        if self.accept("->") {
            ret = self.parse_type()?;
        }
        self.expect(":")?;
        self.line_end()?;
        let body = self.parse_block()?;
        Ok(Item::Fn {
            name: name.val,
            params,
            ret,
            body,
            line: st.line,
        })
    }
    fn parse_block(&mut self) -> Res<Vec<Stmt>> {
        self.skip_nl();
        let x = self.peek().clone();
        if x.kind != TokKind::Indent {
            return Err(Err::at("expected an indented block", x.line, x.col));
        }
        self.next();
        let mut stmts = Vec::new();
        while !matches!(self.peek().kind, TokKind::Dedent | TokKind::Eof) {
            stmts.push(self.parse_stmt()?);
            self.skip_nl();
        }
        if self.peek().kind == TokKind::Dedent {
            self.next();
        }
        if stmts.is_empty() {
            return Err(Err::at("empty block (use pass)", x.line, x.col));
        }
        Ok(stmts)
    }
    fn parse_if_tail(&mut self, line: usize) -> Res<Stmt> {
        // current token is `if` or `elif`
        self.next();
        let cond = self.parse_expr()?;
        self.expect(":")?;
        self.line_end()?;
        let then = self.parse_block()?;
        let mut els = None;
        if self.peek().val == "elif" {
            els = Some(vec![self.parse_if_tail(line)?]);
        } else if self.accept("else") {
            self.expect(":")?;
            self.line_end()?;
            els = Some(self.parse_block()?);
        }
        Ok(Stmt::If {
            cond,
            then,
            els,
            line,
        })
    }
    fn parse_stmt(&mut self) -> Res<Stmt> {
        let x = self.peek().clone();
        match x.val.as_str() {
            "if" | "elif" => return self.parse_if_tail(x.line),
            "while" => {
                self.next();
                let cond = self.parse_expr()?;
                self.expect(":")?;
                self.line_end()?;
                let body = self.parse_block()?;
                return Ok(Stmt::While {
                    cond,
                    body,
                    line: x.line,
                });
            }
            "for" => {
                self.next();
                let name = self.expect_id()?;
                self.expect("in")?;
                self.expect("range")?;
                self.expect("(")?;
                let first = self.parse_expr()?;
                let (start, end) = if self.accept(",") {
                    (Some(first), self.parse_expr()?)
                } else {
                    (None, first)
                };
                self.expect(")")?;
                self.expect(":")?;
                self.line_end()?;
                let body = self.parse_block()?;
                return Ok(Stmt::For {
                    name: name.val,
                    start,
                    end,
                    body,
                    line: x.line,
                });
            }
            "return" => {
                self.next();
                let val = if matches!(
                    self.peek().kind,
                    TokKind::Nl | TokKind::Eof | TokKind::Dedent
                ) {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                self.line_end()?;
                return Ok(Stmt::Return(val, x.line));
            }
            "break" | "continue" | "pass" => {
                self.next();
                self.line_end()?;
                return Ok(match x.val.as_str() {
                    "break" => Stmt::Break(x.line),
                    "continue" => Stmt::Continue(x.line),
                    _ => Stmt::Pass(x.line),
                });
            }
            "asm" => {
                self.next();
                let t = self.next();
                let text = match t.kind {
                    TokKind::Str(s) => s,
                    _ => return Err(Err::at("asm expects a string", t.line, t.col)),
                };
                self.line_end()?;
                return Ok(Stmt::Asm(text, x.line));
            }
            "repeat" | "bounded" => {
                // Unique: bounded loop, count evaluated once. repeat 10:
                self.next();
                let count = self.parse_expr()?;
                self.expect(":")?;
                self.line_end()?;
                let body = self.parse_block()?;
                return Ok(Stmt::Repeat {
                    count,
                    body,
                    line: x.line,
                });
            }
            "only" | "gate" => {
                // Unique: compile-time profile block. only os: / only not mcu:
                self.next();
                let neg = self.accept("not");
                let prof = self.next();
                if prof.kind != TokKind::Id {
                    return Err(Err::at(
                        "only/gate expects a profile name",
                        prof.line,
                        prof.col,
                    ));
                }
                self.expect(":")?;
                self.line_end()?;
                let body = self.parse_block()?;
                return Ok(Stmt::Only {
                    profile: prof.val,
                    neg,
                    body,
                    line: x.line,
                });
            }
            "manual" => {
                self.next();
                self.expect(":")?;
                self.line_end()?;
                let body = self.parse_block()?;
                return Ok(Stmt::Bits(body, x.line));
            }
            _ => {}
        }
        // typed declaration: name: type = expr
        if x.kind == TokKind::Id && self.t.get(self.i + 1).map(|t| t.val.as_str()) == Some(":") {
            self.next();
            self.next();
            let ty = self.parse_type()?;
            self.expect("=")?;
            let init = self.parse_expr()?;
            self.line_end()?;
            return Ok(Stmt::Let {
                name: x.val,
                ty,
                init,
                line: x.line,
            });
        }
        let expr = self.parse_expr()?;
        if self.accept("=") {
            let val = self.parse_expr()?;
            self.line_end()?;
            return Ok(Stmt::Assign {
                target: expr,
                val,
                decl: false,
                line: x.line,
            });
        }
        self.line_end()?;
        Ok(Stmt::Expr(expr, x.line))
    }
    fn parse_expr(&mut self) -> Res<Expr> {
        self.parse_or()
    }
    fn bin<F>(&mut self, mut sub: F, ops: &[&str]) -> Res<Expr>
    where
        F: FnMut(&mut Self) -> Res<Expr>,
    {
        let mut left = sub(self)?;
        while ops.contains(&self.peek().val.as_str()) {
            let op = self.next();
            let right = sub(self)?;
            let norm = match op.val.as_str() {
                "and" => "&&".to_string(),
                "or" => "||".to_string(),
                other => other.to_string(),
            };
            left = Expr::Bin {
                op: norm,
                l: Box::new(left),
                r: Box::new(right),
                line: op.line,
                fixy: false,
            };
        }
        Ok(left)
    }
    fn parse_or(&mut self) -> Res<Expr> {
        self.bin(|s| s.parse_and(), &["or"])
    }
    fn parse_and(&mut self) -> Res<Expr> {
        self.bin(|s| s.parse_bitor(), &["and"])
    }
    fn parse_bitor(&mut self) -> Res<Expr> {
        self.bin(|s| s.parse_bitxor(), &["|"])
    }
    fn parse_bitxor(&mut self) -> Res<Expr> {
        self.bin(|s| s.parse_bitand(), &["^"])
    }
    fn parse_bitand(&mut self) -> Res<Expr> {
        self.bin(|s| s.parse_eq(), &["&"])
    }
    fn parse_eq(&mut self) -> Res<Expr> {
        self.bin(|s| s.parse_rel(), &["==", "!="])
    }
    fn parse_rel(&mut self) -> Res<Expr> {
        self.bin(|s| s.parse_shift(), &["<", ">", "<=", ">="])
    }
    fn parse_shift(&mut self) -> Res<Expr> {
        self.bin(|s| s.parse_add(), &["<<", ">>"])
    }
    fn parse_add(&mut self) -> Res<Expr> {
        self.bin(|s| s.parse_mul(), &["+", "-", "+|", "-|"])
    }
    fn parse_mul(&mut self) -> Res<Expr> {
        self.bin(|s| s.parse_unary(), &["*", "/", "%", "*|"])
    }
    fn parse_unary(&mut self) -> Res<Expr> {
        let x = self.peek().clone();
        if ["-", "not", "~"].contains(&x.val.as_str()) {
            self.next();
            let op = if x.val == "not" {
                "!".to_string()
            } else {
                x.val
            };
            let e = self.parse_unary()?;
            return Ok(Expr::Un(op, Box::new(e), x.line));
        }
        self.parse_postfix()
    }
    fn parse_postfix(&mut self) -> Res<Expr> {
        let mut e = self.parse_primary()?;
        while self.accept("[") {
            let idx = self.parse_expr()?;
            self.expect("]")?;
            let line = e.line();
            e = Expr::Index(Box::new(e), Box::new(idx), line);
        }
        Ok(e)
    }
    fn parse_primary(&mut self) -> Res<Expr> {
        let x = self.next();
        match x.kind {
            TokKind::Int(v) => return Ok(Expr::Int(v, x.line)),
            TokKind::Fix(v) => return Ok(Expr::Fix(v, x.line)),
            TokKind::Str(s) => return Ok(Expr::Str(s, x.line)),
            _ => {}
        }
        match x.val.as_str() {
            "True" => return Ok(Expr::Bool(true, x.line)),
            "False" => return Ok(Expr::Bool(false, x.line)),
            "(" => {
                let e = self.parse_expr()?;
                self.expect(")")?;
                return Ok(e);
            }
            _ => {}
        }
        if x.kind == TokKind::Id {
            if self.accept("(") {
                let mut args = Vec::new();
                if !self.accept(")") {
                    loop {
                        args.push(self.parse_expr()?);
                        if self.accept(")") {
                            break;
                        }
                        self.expect(",")?;
                    }
                }
                let name = if x.val == "int_from_fix" {
                    "fix_to_int".into()
                } else {
                    x.val
                };
                return Ok(Expr::Call {
                    name,
                    args,
                    line: x.line,
                });
            }
            return Ok(Expr::Var(x.val, x.line));
        }
        Err(Err::at(
            format!("unexpected expression {:?}", x.val),
            x.line,
            x.col,
        ))
    }
}

fn prune_only_stmts(stmts: &mut Vec<Stmt>, profile_name: &str) {
    let mut out = Vec::new();
    for mut st in stmts.drain(..) {
        match st {
            Stmt::Only {
                profile: p,
                neg,
                mut body,
                ..
            } => {
                let keep = (p == profile_name) != neg;
                if keep {
                    prune_only_stmts(&mut body, profile_name);
                    out.extend(body);
                }
            }
            _ => {
                prune_only_stmt(&mut st, profile_name);
                out.push(st);
            }
        }
    }
    *stmts = out;
}

fn prune_only_stmt(st: &mut Stmt, profile_name: &str) {
    match st {
        Stmt::Block(b, _) | Stmt::Bits(b, _) => prune_only_stmts(b, profile_name),
        Stmt::If { then, els, .. } => {
            prune_only_stmts(then, profile_name);
            if let Some(e) = els {
                prune_only_stmts(e, profile_name);
            }
        }
        Stmt::While { body, .. }
        | Stmt::For { body, .. }
        | Stmt::Repeat { body, .. }
        | Stmt::Only { body, .. } => prune_only_stmts(body, profile_name),
        _ => {}
    }
}

// ---------------- Checker ----------------

struct FnSig {
    params: Vec<(String, Type)>,
    ret: Type,
}

pub struct Checker {
    profile_name: String,
    pub warnings: Vec<String>,
    fns: HashMap<String, FnSig>,
    globals: HashMap<String, Type>,
}

impl Checker {
    pub fn new(prog: &Program, profile_name: &str) -> Res<Self> {
        let mut fns = HashMap::new();
        let mut globals = HashMap::new();
        for it in &prog.items {
            match it {
                Item::Fn {
                    name,
                    params,
                    ret,
                    line,
                    ..
                } => {
                    if fns.contains_key(name) {
                        return Err(Err::new(format!("function redeclared {}", name), *line));
                    }
                    fns.insert(
                        name.clone(),
                        FnSig {
                            params: params.clone(),
                            ret: ret.clone(),
                        },
                    );
                }
                Item::Global { name, ty, line, .. } | Item::Register { name, ty, line, .. } => {
                    if globals.contains_key(name) {
                        return Err(Err::new(format!("global redeclared {}", name), *line));
                    }
                    globals.insert(name.clone(), ty.clone());
                }
            }
        }
        if !fns.contains_key("main") {
            return Err(Err::new("def main() is missing", 1));
        }
        Ok(Checker {
            profile_name: profile_name.into(),
            warnings: Vec::new(),
            fns,
            globals,
        })
    }
    fn warn(&mut self, msg: String, line: usize) {
        self.warnings
            .push(format!("warning linha {}: {}", line, msg));
    }
    pub fn check(&mut self, prog: &mut Program) -> Res<()> {
        for it in &mut prog.items {
            match it {
                Item::Register { .. } => {}
                Item::Global { ty, init, line, .. } => {
                    if let Some(Expr::ArrLit(vals, _)) = init {
                        let size = match ty {
                            Type::Vec(_, n) => *n,
                            _ => return Err(Err::new("list initializer needs a vec type", *line)),
                        };
                        if vals.len() > size {
                            return Err(Err::new("list longer than vec", *line));
                        }
                        for v in vals {
                            self.expr(v, &HashMap::new(), false)?;
                        }
                    } else if let Some(e) = init {
                        self.expr(e, &HashMap::new(), false)?;
                    }
                }
                Item::Fn {
                    params, ret, body, ..
                } => {
                    let env: HashMap<String, Type> = params.iter().cloned().collect();
                    let ret = ret.clone();
                    self.block(body, &env, &ret, false)?;
                }
            }
        }
        Ok(())
    }
    fn block(
        &mut self,
        stmts: &mut [Stmt],
        env: &HashMap<String, Type>,
        ret: &Type,
        in_bits: bool,
    ) -> Res<()> {
        let mut env = env.clone();
        for st in stmts {
            self.stmt(st, &mut env, ret, in_bits)?;
        }
        Ok(())
    }
    fn stmt(
        &mut self,
        st: &mut Stmt,
        env: &mut HashMap<String, Type>,
        ret: &Type,
        in_bits: bool,
    ) -> Res<()> {
        match st {
            Stmt::Block(b, _) => self.block(b, env, ret, in_bits),
            Stmt::Let {
                name,
                ty,
                init,
                line,
            } => {
                if env.contains_key(name) {
                    return Err(Err::new(format!("redeclaration {}", name), *line));
                }
                self.expr(init, env, in_bits)?;
                env.insert(name.clone(), ty.clone());
                Ok(())
            }
            Stmt::Assign {
                target,
                val,
                decl,
                line,
            } => {
                let vt = self.expr(val, env, in_bits)?;
                let tt = match target {
                    Expr::Var(name, _)
                        if !env.contains_key(name) && !self.globals.contains_key(name) =>
                    {
                        env.insert(name.clone(), vt.clone());
                        *decl = true;
                        vt.clone()
                    }
                    _ => self.expr(target, env, in_bits)?,
                };
                if !tt.scalar() || !vt.scalar() {
                    return Err(Err::new("invalid assignment type", *line));
                }
                Ok(())
            }
            Stmt::Expr(e, _) => self.expr(e, env, in_bits).map(|_| ()),
            Stmt::If {
                cond, then, els, ..
            } => {
                self.expr(cond, env, in_bits)?;
                self.block(then, env, ret, in_bits)?;
                if let Some(e) = els {
                    self.block(e, env, ret, in_bits)?;
                }
                Ok(())
            }
            Stmt::While { cond, body, .. } => {
                self.expr(cond, env, in_bits)?;
                self.block(body, env, ret, in_bits)
            }
            Stmt::Repeat { count, body, .. } => {
                self.expr(count, env, in_bits)?;
                self.block(body, env, ret, in_bits)
            }
            Stmt::For {
                name,
                start,
                end,
                body,
                ..
            } => {
                if let Some(s) = start {
                    self.expr(s, env, in_bits)?;
                }
                self.expr(end, env, in_bits)?;
                let mut env2 = env.clone();
                env2.insert(name.clone(), Type::Int);
                self.block(body, &env2, ret, in_bits)
            }
            Stmt::Return(val, line) => {
                if let Some(v) = val {
                    self.expr(v, env, in_bits)?;
                } else if *ret != Type::Void {
                    return Err(Err::new(
                        "return without value in a function returning a value",
                        *line,
                    ));
                }
                Ok(())
            }
            Stmt::Asm(text, line) => {
                let mn = text.trim().split_whitespace().next().unwrap_or("");
                if !["nop", "ret", "cli", "sti", "hlt"].contains(&mn) {
                    return Err(Err::new(
                        format!("asm not validated: {:?} (immediate validation failed)", mn),
                        *line,
                    ));
                }
                if !in_bits {
                    self.warn(
                        "asm outside manual: manual layer, misuse may cause UB".into(),
                        *line,
                    );
                }
                Ok(())
            }
            Stmt::Bits(b, _) => self.block(b, env, ret, true),
            Stmt::Break(_) | Stmt::Continue(_) | Stmt::Pass(_) => Ok(()),
            Stmt::Only { .. } => Ok(()), // pruned before checking
        }
    }
    fn expr(&mut self, e: &mut Expr, env: &HashMap<String, Type>, in_bits: bool) -> Res<Type> {
        match e {
            Expr::Int(v, line) => {
                if *v > 0x7fff_ffff && !in_bits {
                    self.warn(format!("literal {} outside i32, truncated", v), *line);
                }
                Ok(Type::Int)
            }
            Expr::Fix(_, _) => Ok(Type::Fix),
            Expr::Bool(_, _) => Ok(Type::Bool),
            Expr::Str(_, _) => Ok(Type::Str),
            Expr::ArrLit(_, line) => Err(Err::new("list literal only in reserve", *line)),
            Expr::Var(name, line) => {
                if let Some(t) = env.get(name) {
                    return Ok(t.clone());
                }
                if let Some(t) = self.globals.get(name) {
                    return Ok(t.clone());
                }
                Err(Err::new(format!("undeclared variable {}", name), *line))
            }
            Expr::Index(base, idx, line) => {
                let bt = self.expr(base, env, in_bits)?;
                self.expr(idx, env, in_bits)?;
                match bt {
                    Type::Vec(inner, _) => Ok(*inner),
                    _ => Err(Err::new("indexing a non-vec", *line)),
                }
            }
            Expr::Un(_, inner, _) => self.expr(inner, env, in_bits),
            Expr::Bin {
                op,
                l,
                r,
                line,
                fixy,
            } => {
                let lt = self.expr(l, env, in_bits)?;
                let rt = self.expr(r, env, in_bits)?;
                if (op == "<<" || op == ">>") && !in_bits {
                    if let Expr::Int(v, _) = **r {
                        if v >= 32 {
                            self.warn(
                                format!("shift {} >= 32: result masked, check bits", v),
                                *line,
                            );
                        }
                    }
                }
                if op == "/" || op == "%" {
                    if let Expr::Int(0, _) = **r {
                        return Err(Err::new("literal division by zero", *line));
                    }
                }
                *fixy = lt == Type::Fix || rt == Type::Fix;
                if ["==", "!=", "<", ">", "<=", ">=", "&&", "||"].contains(&op.as_str()) {
                    Ok(Type::Bool)
                } else if *fixy {
                    Ok(Type::Fix)
                } else {
                    Ok(Type::Int)
                }
            }
            Expr::Call { name, args, line } => {
                let line = *line;
                if name == "print" {
                    if args.len() != 1 {
                        return Err(Err::new("print: exactly one argument", line));
                    }
                    let at = self.expr(&mut args[0], env, in_bits)?;
                    *name = match at {
                        Type::Str => "print_str".into(),
                        Type::Fix => "print_fix".into(),
                        _ => "print_int".into(),
                    };
                    if profile(&self.profile_name)
                        .map(|p| p.blocked.contains(&name.as_str()))
                        .unwrap_or(false)
                    {
                        return Err(Err::new(
                            format!("{} blocked in profile {}", name, self.profile_name),
                            line,
                        ));
                    }
                    return Ok(Type::Void);
                }
                if let Some((ret, params)) = builtin(name) {
                    if profile(&self.profile_name)
                        .map(|p| p.blocked.contains(&name.as_str()))
                        .unwrap_or(false)
                    {
                        return Err(Err::new(
                            format!("{} blocked in profile {}", name, self.profile_name),
                            line,
                        ));
                    }
                    if args.len() != params.len() {
                        return Err(Err::new(format!("{}: wrong arity", name), line));
                    }
                    for a in args.iter_mut() {
                        self.expr(a, env, in_bits)?;
                    }
                    if name == "mem_peek" && !in_bits {
                        if let Expr::Int(v, _) = args[0] {
                            if v % 4 != 0 {
                                self.warn("mem_peek unaligned (addr % 4 != 0)".into(), line);
                            }
                        }
                    }
                    return Ok(ret);
                }
                let sig = match self.fns.get(name) {
                    Some(s) => (s.params.len(), s.ret.clone()),
                    None => {
                        return Err(Err::new(format!("undeclared function {}", name), line));
                    }
                };
                if args.len() != sig.0 {
                    return Err(Err::new(format!("{}: wrong arity", name), line));
                }
                for a in args.iter_mut() {
                    self.expr(a, env, in_bits)?;
                }
                Ok(sig.1)
            }
        }
    }
}

pub fn compile_src(src: &str, profile_name: &str) -> Res<(Program, Vec<String>)> {
    let prof = profile(profile_name)
        .ok_or_else(|| Err::new(format!("unknown profile {}", profile_name), 1))?;
    if src.len() > prof.max_src {
        return Err(Err::new(
            format!("source above profile limit {}", profile_name),
            1,
        ));
    }
    let mut prog = Parser::new(lex(src)?).parse_program()?;
    for it in &mut prog.items {
        if let Item::Fn { body, .. } = it {
            prune_only_stmts(body, profile_name);
        }
    }
    let mut checker = Checker::new(&prog, profile_name)?;
    checker.check(&mut prog)?;
    Ok((prog, checker.warnings))
}

pub fn ir_dump(prog: &Program) -> String {
    let mut lines = Vec::new();
    for it in &prog.items {
        match it {
            Item::Fn {
                name, params, ret, ..
            } => lines.push(format!(
                "def {}({}) -> {}",
                name,
                params
                    .iter()
                    .map(|(n, t)| format!("{}: {}", n, t.name()))
                    .collect::<Vec<_>>()
                    .join(", "),
                ret.name()
            )),
            Item::Register { name, ty, addr, .. } => {
                lines.push(format!("register {}: {} @ {:#x}", name, ty.name(), addr))
            }
            Item::Global { name, ty, .. } => lines.push(format!("reserve {}: {}", name, ty.name())),
        }
    }
    lines.join("\n") + "\n"
}

pub fn wrap32(v: i64) -> i32 {
    v as i32
}

// ---------------- VM ----------------

#[derive(Clone)]
pub enum Value {
    Int(i32),
    Str(String),
    Arr(Rc<RefCell<Vec<i32>>>),
}

impl Value {
    fn int(&self) -> i32 {
        match self {
            Value::Int(v) => *v,
            _ => 0,
        }
    }
}

enum Flow {
    Normal,
    Break,
    Continue,
    Return(i32),
}

enum VmErr {
    Err(Err),
    Exit(i32),
}

impl From<Err> for VmErr {
    fn from(e: Err) -> Self {
        VmErr::Err(e)
    }
}

type VmRes<T> = Result<T, VmErr>;

/// Deterministic tree VM over the checked AST; integer/fix math only.
pub struct Vm {
    prog: Program,
    globals: HashMap<String, Value>,
    registers: HashMap<String, i64>,
    reg_mem: HashMap<i64, i32>,
    pub out: String,
    stdin: Vec<u8>,
    stdin_pos: usize,
    pub ticks: i32,
    mem: Vec<u8>,
    pub fb_w: usize,
    pub fb_h: usize,
    pub fb: Vec<i32>,
    pub exit_code: i32,
    pub steps: u64,
}

impl Vm {
    pub fn new(prog: Program, stdin_data: &str) -> Res<Self> {
        Self::with_fb(prog, stdin_data, 160, 120, 65536).map_err(|e| match e {
            VmErr::Err(e) => e,
            VmErr::Exit(c) => Err::new(format!("exit {}", c), 1),
        })
    }
    fn with_fb(
        prog: Program,
        stdin_data: &str,
        fb_w: usize,
        fb_h: usize,
        mem_size: usize,
    ) -> VmRes<Self> {
        let mut mem = vec![0u8; mem_size];
        let mut i = 0;
        while i + 4 <= usize::min(256, mem_size) {
            let v = (0x4f56_5342u32).wrapping_add(i as u32);
            mem[i..i + 4].copy_from_slice(&v.to_le_bytes());
            i += 4;
        }
        let registers: HashMap<String, i64> = prog
            .items
            .iter()
            .filter_map(|it| match it {
                Item::Register { name, addr, .. } => Some((name.clone(), *addr)),
                _ => None,
            })
            .collect();
        let mut vm = Vm {
            prog,
            globals: HashMap::new(),
            registers,
            reg_mem: HashMap::new(),
            out: String::new(),
            stdin: stdin_data.as_bytes().to_vec(),
            stdin_pos: 0,
            ticks: 0,
            mem,
            fb_w,
            fb_h,
            fb: vec![0; fb_w * fb_h],
            exit_code: 0,
            steps: 0,
        };
        // Global initializers evaluate in declaration order.
        let inits: Vec<(String, Type, Option<Expr>)> = vm
            .prog
            .items
            .iter()
            .filter_map(|it| match it {
                Item::Global { name, ty, init, .. } => {
                    Some((name.clone(), ty.clone(), init.clone()))
                }
                Item::Register { name, ty, .. } => Some((name.clone(), ty.clone(), None)),
                _ => None,
            })
            .collect();
        for (name, ty, init) in inits {
            if vm.registers.contains_key(&name) {
                vm.globals.insert(name, Value::Int(0));
                continue;
            }
            if let Type::Vec(_, n) = ty {
                let mut vals = vec![0i32; n];
                if let Some(Expr::ArrLit(exprs, _)) = init {
                    for (j, e) in exprs.iter().enumerate() {
                        vals[j] = vm.eval(e, &HashMap::new())?.int();
                    }
                }
                vm.globals
                    .insert(name, Value::Arr(Rc::new(RefCell::new(vals))));
            } else {
                let v = match init {
                    Some(e) => vm.eval(&e, &HashMap::new())?,
                    None => Value::Int(0),
                };
                vm.globals.insert(name, v);
            }
        }
        Ok(vm)
    }
    pub fn run(&mut self) -> Res<i32> {
        match self.call("main", Vec::new()) {
            Ok(_) => Ok(self.exit_code),
            Err(VmErr::Exit(code)) => {
                self.exit_code = code;
                Ok(code)
            }
            Err(VmErr::Err(e)) => Err(e),
        }
    }
    fn fn_item(&self, name: &str) -> Option<(Vec<String>, Vec<Stmt>)> {
        self.prog.items.iter().find_map(|it| match it {
            Item::Fn {
                name: n,
                params,
                body,
                ..
            } if n == name => Some((params.iter().map(|p| p.0.clone()).collect(), body.clone())),
            _ => None,
        })
    }
    fn call(&mut self, name: &str, args: Vec<Value>) -> VmRes<i32> {
        let (params, body) = self
            .fn_item(name)
            .ok_or_else(|| VmErr::Err(Err::new(format!("undeclared function {}", name), 1)))?;
        let mut env: HashMap<String, Value> = params.into_iter().zip(args.into_iter()).collect();
        match self.block(&body, &mut env)? {
            Flow::Return(v) => Ok(v),
            _ => Ok(0),
        }
    }
    fn step(&mut self) -> VmRes<()> {
        self.steps += 1;
        if self.steps > 50_000_000 {
            return Err(Err::new("step limit exceeded", 1).into());
        }
        Ok(())
    }
    fn block(&mut self, stmts: &[Stmt], env: &mut HashMap<String, Value>) -> VmRes<Flow> {
        for st in stmts {
            match self.stmt(st, env)? {
                Flow::Normal => {}
                f => return Ok(f),
            }
        }
        Ok(Flow::Normal)
    }
    fn stmt(&mut self, st: &Stmt, env: &mut HashMap<String, Value>) -> VmRes<Flow> {
        self.step()?;
        match st {
            Stmt::Block(b, _) | Stmt::Bits(b, _) => self.block(b, env),
            Stmt::Let { name, init, .. } => {
                let v = self.eval(init, env)?;
                env.insert(name.clone(), v);
                Ok(Flow::Normal)
            }
            Stmt::Assign {
                target, val, line, ..
            } => {
                let v = self.eval(val, env)?;
                match target {
                    Expr::Var(name, _) => {
                        if let Some(addr) = self.registers.get(name).copied() {
                            self.reg_mem.insert(addr, v.int());
                        } else if env.contains_key(name) {
                            env.insert(name.clone(), v);
                        } else {
                            self.globals.insert(name.clone(), v);
                        }
                    }
                    Expr::Index(base, idx, _) => {
                        let arr = self.eval_ref(base, env)?;
                        let i = self.eval(idx, env)?.int();
                        let mut arr = arr.borrow_mut();
                        if i < 0 || i as usize >= arr.len() {
                            return Err(
                                Err::new(format!("index out of bounds {}", i), *line).into()
                            );
                        }
                        arr[i as usize] = v.int();
                    }
                    _ => return Err(Err::new("invalid assignment target", *line).into()),
                }
                Ok(Flow::Normal)
            }
            Stmt::Expr(e, _) => {
                self.eval(e, env)?;
                Ok(Flow::Normal)
            }
            Stmt::If {
                cond, then, els, ..
            } => {
                if self.eval(cond, env)?.int() != 0 {
                    self.block(then, env)
                } else if let Some(e) = els {
                    self.block(e, env)
                } else {
                    Ok(Flow::Normal)
                }
            }
            Stmt::While { cond, body, .. } => {
                while self.eval(cond, env)?.int() != 0 {
                    self.ticks += 1;
                    self.step()?;
                    match self.block(body, env)? {
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        _ => {}
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::For {
                name,
                start,
                end,
                body,
                ..
            } => {
                let lo = match start {
                    Some(s) => self.eval(s, env)?.int(),
                    None => 0,
                };
                let hi = self.eval(end, env)?.int();
                env.insert(name.clone(), Value::Int(lo));
                while env.get(name).map(|v| v.int()).unwrap_or(0) < hi {
                    self.ticks += 1;
                    self.step()?;
                    match self.block(body, env)? {
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        _ => {}
                    }
                    let cur = env.get(name).map(|v| v.int()).unwrap_or(0);
                    env.insert(name.clone(), Value::Int(cur.wrapping_add(1)));
                }
                Ok(Flow::Normal)
            }
            Stmt::Repeat { count, body, line } => {
                let n = self.eval(count, env)?.int();
                if n < 0 {
                    return Err(Err::new("repeat count is negative", *line).into());
                }
                for _ in 0..n {
                    self.ticks += 1;
                    self.step()?;
                    match self.block(body, env)? {
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        _ => {}
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::Pass(_) | Stmt::Asm(_, _) | Stmt::Only { .. } => Ok(Flow::Normal),
            Stmt::Return(val, _) => {
                let v = match val {
                    Some(e) => self.eval(e, env)?.int(),
                    None => 0,
                };
                Ok(Flow::Return(v))
            }
            Stmt::Break(_) => Ok(Flow::Break),
            Stmt::Continue(_) => Ok(Flow::Continue),
        }
    }
    fn eval_ref(&mut self, e: &Expr, env: &HashMap<String, Value>) -> VmRes<Rc<RefCell<Vec<i32>>>> {
        if let Expr::Var(name, _) = e {
            if let Some(Value::Arr(a)) = env.get(name) {
                return Ok(a.clone());
            }
            if let Some(Value::Arr(a)) = self.globals.get(name) {
                return Ok(a.clone());
            }
        }
        Err(Err::new("invalid reference", e.line()).into())
    }
    fn eval(&mut self, e: &Expr, env: &HashMap<String, Value>) -> VmRes<Value> {
        match e {
            Expr::Int(v, _) => Ok(Value::Int(wrap32(*v))),
            Expr::Fix(v, _) => Ok(Value::Int(*v as i32)),
            Expr::Bool(v, _) => Ok(Value::Int(if *v { 1 } else { 0 })),
            Expr::Str(s, _) => Ok(Value::Str(s.clone())),
            Expr::ArrLit(_, line) => Err(Err::new("list literal only in reserve", *line).into()),
            Expr::Var(name, _) => {
                if let Some(addr) = self.registers.get(name) {
                    return Ok(Value::Int(*self.reg_mem.get(addr).unwrap_or(&0)));
                }
                if let Some(v) = env.get(name) {
                    return Ok(v.clone());
                }
                Ok(self.globals.get(name).cloned().unwrap_or(Value::Int(0)))
            }
            Expr::Index(base, idx, line) => {
                let arr = self.eval_ref(base, env)?;
                let i = self.eval(idx, env)?.int();
                let arr = arr.borrow();
                if i < 0 || i as usize >= arr.len() {
                    return Err(Err::new(format!("index out of bounds {}", i), *line).into());
                }
                Ok(Value::Int(arr[i as usize]))
            }
            Expr::Un(op, inner, _) => {
                let v = self.eval(inner, env)?.int();
                Ok(Value::Int(match op.as_str() {
                    "-" => v.wrapping_neg(),
                    "!" => {
                        if v == 0 {
                            1
                        } else {
                            0
                        }
                    }
                    _ => !v,
                }))
            }
            Expr::Bin {
                op,
                l,
                r,
                line,
                fixy,
            } => {
                if op == "&&" {
                    let a = self.eval(l, env)?.int();
                    let b = if a != 0 { self.eval(r, env)?.int() } else { 0 };
                    return Ok(Value::Int(if a != 0 && b != 0 { 1 } else { 0 }));
                }
                if op == "||" {
                    let a = self.eval(l, env)?.int();
                    let b = if a == 0 { self.eval(r, env)?.int() } else { 1 };
                    return Ok(Value::Int(if a != 0 || b != 0 { 1 } else { 0 }));
                }
                let a = self.eval(l, env)?.int() as i64;
                let b = self.eval(r, env)?.int() as i64;
                let sat = |v: i64| v.clamp(-0x8000_0000, 0x7fff_ffff) as i32;
                let v: i32 = match op.as_str() {
                    "+|" => sat(a + b),
                    "-|" => sat(a - b),
                    "*|" => sat(if *fixy { (a * b) >> 16 } else { a * b }),
                    "+" => wrap32(a + b),
                    "-" => wrap32(a - b),
                    "*" => wrap32(if *fixy { (a * b) >> 16 } else { a * b }),
                    "/" => {
                        if b == 0 {
                            return Err(Err::new("division by zero", *line).into());
                        }
                        wrap32(if *fixy { (a << 16) / b } else { a / b })
                    }
                    "%" => {
                        if b == 0 {
                            return Err(Err::new("division by zero", *line).into());
                        }
                        wrap32(((a % b) + b) % b)
                    }
                    "<<" => wrap32(a << (b & 31)),
                    ">>" => wrap32(a >> (b & 31)),
                    "&" => wrap32(a & b),
                    "|" => wrap32(a | b),
                    "^" => wrap32(a ^ b),
                    "==" => (a == b) as i32,
                    "!=" => (a != b) as i32,
                    "<" => (a < b) as i32,
                    ">" => (a > b) as i32,
                    "<=" => (a <= b) as i32,
                    ">=" => (a >= b) as i32,
                    _ => 0,
                };
                Ok(Value::Int(v))
            }
            Expr::Call { name, args, line } => {
                let mut vals = Vec::new();
                for a in args {
                    vals.push(self.eval(a, env)?);
                }
                if builtin(name).is_some() {
                    self.builtin(name, &vals, *line)
                } else {
                    let ints: Vec<Value> = vals;
                    Ok(Value::Int(self.call(name, ints)?))
                }
            }
        }
    }
    fn builtin(&mut self, name: &str, args: &[Value], line: usize) -> VmRes<Value> {
        let a = |i: usize| args.get(i).map(|v| v.int()).unwrap_or(0);
        Ok(Value::Int(match name {
            "print_str" => {
                if let Some(Value::Str(s)) = args.get(0) {
                    self.out.push_str(s);
                }
                0
            }
            "print_int" => {
                self.out.push_str(&a(0).to_string());
                0
            }
            "print_fix" => {
                self.out.push_str(&format!("{:.4}", a(0) as f64 / 65536.0));
                0
            }
            "print_char" => {
                self.out.push((a(0) & 0xff) as u8 as char);
                0
            }
            "read_char" => {
                if self.stdin_pos >= self.stdin.len() {
                    -1
                } else {
                    let v = self.stdin[self.stdin_pos] as i32;
                    self.stdin_pos += 1;
                    v
                }
            }
            "ticks" => {
                self.ticks += 1;
                self.ticks
            }
            "mem_peek" => {
                let addr = a(0);
                if addr < 0 || addr as usize + 4 > self.mem.len() {
                    return Err(Err::new(format!("mem_peek out of memory {}", addr), line).into());
                }
                i32::from_le_bytes(
                    self.mem[addr as usize..addr as usize + 4]
                        .try_into()
                        .unwrap(),
                )
            }
            "mem_poke" => {
                let addr = a(0);
                if addr < 0 || addr as usize + 4 > self.mem.len() {
                    return Err(Err::new(format!("mem_poke out of memory {}", addr), line).into());
                }
                self.mem[addr as usize..addr as usize + 4].copy_from_slice(&a(1).to_le_bytes());
                0
            }
            "fb_clear" => {
                self.fb = vec![a(0); self.fb_w * self.fb_h];
                0
            }
            "fb_set" => {
                let (x, y, v) = (a(0), a(1), a(2));
                if x >= 0 && (x as usize) < self.fb_w && y >= 0 && (y as usize) < self.fb_h {
                    let idx = y as usize * self.fb_w + x as usize;
                    self.fb[idx] = v;
                }
                0
            }
            "fb_w" => self.fb_w as i32,
            "fb_h" => self.fb_h as i32,
            "exit" => return Err(VmErr::Exit(a(0))),
            "fix_from_int" => a(0).wrapping_shl(16),
            "fix_to_int" => a(0) >> 16,
            _ => return Err(Err::new(format!("builtin {}", name), line).into()),
        }))
    }
    pub fn snapshot_frame(&self) -> Vec<u8> {
        self.fb.iter().map(|v| (v & 0xff) as u8).collect()
    }
}

// ---------------- C lowering (AOT per profile) ----------------

fn c_type(t: &Type) -> &'static str {
    match t {
        Type::Int | Type::Fix | Type::Bool => "int32_t",
        _ => "void",
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub struct CEmit<'a> {
    prog: &'a Program,
    profile_name: &'a str,
    registers: HashMap<String, i64>,
}

impl<'a> CEmit<'a> {
    pub fn new(prog: &'a Program, profile_name: &'a str) -> Self {
        let registers = prog
            .items
            .iter()
            .filter_map(|it| match it {
                Item::Register { name, addr, .. } => Some((name.clone(), *addr)),
                _ => None,
            })
            .collect();
        CEmit {
            prog,
            profile_name,
            registers,
        }
    }
    pub fn emit(&self) -> String {
        let mut l: Vec<String> = [
            "/* generated by ovsb-L; credits: bugsappetit */",
            "#include <stdint.h>",
            "#include <stdio.h>",
            "#include <stdlib.h>",
            "#include <string.h>",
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
            "static int32_t ovsb_sat(int64_t v){return v>2147483647?2147483647:v<-2147483647-1?-2147483647-1:(int32_t)v;}",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        for it in &self.prog.items {
            if let Item::Global { name, ty, init, .. } = it {
                if let Type::Vec(_, n) = ty {
                    let mut vals: Vec<String> = Vec::new();
                    if let Some(Expr::ArrLit(exprs, _)) = init {
                        vals = exprs.iter().map(|e| self.expr(e)).collect();
                    }
                    while vals.len() < *n {
                        vals.push("0".into());
                    }
                    l.push(format!(
                        "static int32_t {}[{}]={{ {} }};",
                        name,
                        n,
                        vals.join(",")
                    ));
                } else {
                    let init = init
                        .as_ref()
                        .map(|e| self.expr(e))
                        .unwrap_or_else(|| "0".into());
                    l.push(format!("static int32_t {}={};", name, init));
                }
            }
        }
        let fns: Vec<(&String, &Vec<(String, Type)>, &Type, &Vec<Stmt>)> = self
            .prog
            .items
            .iter()
            .filter_map(|it| match it {
                Item::Fn {
                    name,
                    params,
                    ret,
                    body,
                    ..
                } => Some((name, params, ret, body)),
                _ => None,
            })
            .collect();
        for (name, params, ret, _) in &fns {
            let ps = if params.is_empty() {
                "void".to_string()
            } else {
                params
                    .iter()
                    .map(|p| format!("int32_t {}", p.0))
                    .collect::<Vec<_>>()
                    .join(",")
            };
            l.push(format!("static {} ovsb_{}({});", c_type(ret), name, ps));
        }
        for (name, params, ret, body) in &fns {
            let ps = if params.is_empty() {
                "void".to_string()
            } else {
                params
                    .iter()
                    .map(|p| format!("int32_t {}", p.0))
                    .collect::<Vec<_>>()
                    .join(",")
            };
            l.push(format!("static {} ovsb_{}({}){{", c_type(ret), name, ps));
            l.extend(self.block(body, 1));
            if **ret != Type::Void {
                l.push("  return 0;".into());
            }
            l.push("}".into());
        }
        let entry = profile(self.profile_name)
            .map(|p| p.entry)
            .unwrap_or("main");
        match entry {
            "main" => l.push("int main(void){ovsb_main();return 0;}".into()),
            "kmain" => {
                l.push("void kmain(void){ovsb_main();} int main(void){kmain();return 0;}".into())
            }
            "reset_handler" => l.push(
                "void reset_handler(void){ovsb_main();} int main(void){reset_handler();return 0;}"
                    .into(),
            ),
            _ => l.push(
                "void frame_loop(void){ovsb_main();} int main(void){frame_loop();return 0;}".into(),
            ),
        }
        l.join("\n") + "\n"
    }
    fn block(&self, stmts: &[Stmt], ind: usize) -> Vec<String> {
        stmts.iter().flat_map(|st| self.stmt(st, ind)).collect()
    }
    fn stmt(&self, st: &Stmt, ind: usize) -> Vec<String> {
        let p = "  ".repeat(ind);
        match st {
            Stmt::Block(b, _) => {
                let mut l = vec![format!("{}{{", p)];
                l.extend(self.block(b, ind + 1));
                l.push(format!("{}}}", p));
                l
            }
            Stmt::Let { name, init, .. } => {
                vec![format!("{}int32_t {}={};", p, name, self.expr(init))]
            }
            Stmt::Assign {
                target, val, decl, ..
            } => vec![format!(
                "{}{}{}={};",
                p,
                if *decl { "int32_t " } else { "" },
                self.expr(target),
                self.expr(val)
            )],
            Stmt::Expr(e, _) => vec![format!("{}{};", p, self.expr(e))],
            Stmt::If {
                cond, then, els, ..
            } => {
                let mut l = vec![format!("{}if({}){{", p, self.expr(cond))];
                l.extend(self.block(then, ind + 1));
                l.push(format!("{}}}", p));
                if let Some(e) = els {
                    l.push(format!("{}else{{", p));
                    l.extend(self.block(e, ind + 1));
                    l.push(format!("{}}}", p));
                }
                l
            }
            Stmt::While { cond, body, .. } => {
                let mut l = vec![format!("{}while({}){{", p, self.expr(cond))];
                l.extend(self.block(body, ind + 1));
                l.push(format!("{}}}", p));
                l
            }
            Stmt::For {
                name,
                start,
                end,
                body,
                ..
            } => {
                let lo = start
                    .as_ref()
                    .map(|e| self.expr(e))
                    .unwrap_or_else(|| "0".into());
                let mut l = vec![format!(
                    "{}for(int32_t {}={};{}<{};{}++){{",
                    p,
                    name,
                    lo,
                    name,
                    self.expr(end),
                    name
                )];
                l.extend(self.block(body, ind + 1));
                l.push(format!("{}}}", p));
                l
            }
            Stmt::Pass(_) => vec![format!("{}/* pass */", p)],
            Stmt::Repeat { count, body, line } => {
                let mut l = vec![format!(
                    "{}for(int32_t ovsb_r{}=0;ovsb_r{}<{};ovsb_r{}++){{",
                    p,
                    line,
                    line,
                    self.expr(count),
                    line
                )];
                l.extend(self.block(body, ind + 1));
                l.push(format!("{}}}", p));
                l
            }
            Stmt::Return(val, _) => match val {
                Some(e) => vec![format!("{}return {};", p, self.expr(e))],
                None => vec![format!("{}return;", p)],
            },
            Stmt::Break(_) => vec![format!("{}break;", p)],
            Stmt::Continue(_) => vec![format!("{}continue;", p)],
            Stmt::Asm(text, _) => {
                vec![format!(
                    "{}/* validated asm: {} (no-op on host) */",
                    p, text
                )]
            }
            Stmt::Bits(b, _) => self.block(b, ind),
            Stmt::Only { .. } => Vec::new(),
        }
    }
    fn expr(&self, e: &Expr) -> String {
        match e {
            Expr::Int(v, _) => wrap32(*v).to_string(),
            Expr::Fix(v, _) => v.to_string(),
            Expr::Bool(v, _) => {
                if *v {
                    "1".into()
                } else {
                    "0".into()
                }
            }
            Expr::Str(s, _) => json_escape(s),
            Expr::ArrLit(_, _) => "0".into(),
            Expr::Var(name, _) => {
                if let Some(addr) = self.registers.get(name) {
                    format!("(*(volatile int32_t*){}u)", addr)
                } else {
                    name.clone()
                }
            }
            Expr::Index(base, idx, _) => format!("{}[{}]", self.expr(base), self.expr(idx)),
            Expr::Un(op, inner, _) => format!("({}{})", op, self.expr(inner)),
            Expr::Bin { op, l, r, fixy, .. } => {
                let a = self.expr(l);
                let b = self.expr(r);
                match op.as_str() {
                    "+|" => format!("ovsb_sat((int64_t)({})+({}))", a, b),
                    "-|" => format!("ovsb_sat((int64_t)({})-({}))", a, b),
                    "*|" => {
                        if *fixy {
                            format!("ovsb_sat((((int64_t)({})*({}))>>16)))", a, b)
                        } else {
                            format!("ovsb_sat((int64_t)({})*({}))", a, b)
                        }
                    }
                    "*" if *fixy => format!("((int32_t)(((int64_t)({})*({}))>>16))", a, b),
                    "/" if *fixy => format!("((int32_t)(((int64_t)({})<<16)/({})))", a, b),
                    "<<" | ">>" => format!("(({}){}(({})&31))", a, op, b),
                    _ => format!("(({}){}({}))", a, op, b),
                }
            }
            Expr::Call { name, args, .. } => {
                let fname = if name == "exit" {
                    "ovsb_exit".to_string()
                } else if builtin(name).is_some() {
                    name.clone()
                } else {
                    format!("ovsb_{}", name)
                };
                format!(
                    "{}({})",
                    fname,
                    args.iter()
                        .map(|a| self.expr(a))
                        .collect::<Vec<_>>()
                        .join(",")
                )
            }
        }
    }
}

pub fn emit_c(prog: &Program, profile_name: &str) -> String {
    CEmit::new(prog, profile_name).emit()
}

// ---------------- Adapter: python.math -> ovsb-L ----------------

pub const ADAPTER_OK: &[&str] = &["sin", "cos", "sqrt"];
pub const ADAPTER_BLOCKED: &[(&str, &str)] = &[
    (
        "log",
        "series/precision outside this round bare-metal budget",
    ),
    ("exp", "same as log"),
    ("pow", "real exponent, no safe lowering"),
    ("tan", "singularity without guard"),
    ("asin", "restricted domain, no dedicated LUT"),
    ("acos", "restricted domain, no dedicated LUT"),
    ("atan2", "quadrants, no dedicated LUT"),
    ("sinh", "hyperbolic, outside subset"),
    ("gamma", "outside subset"),
    ("erf", "outside subset"),
];

pub fn gen_adapter() -> (String, String) {
    let lut: Vec<String> = (0..65)
        .map(|i| {
            let v = ((i as f64 / 64.0 * std::f64::consts::PI / 2.0).sin() * 65536.0)
                .round_ties_even() as i64;
            v.to_string()
        })
        .collect();
    let src = [
        "# generated adapter: python.math -> ovsb-L (Q16.16/LUT)".to_string(),
        "# credits: bugsappetit".to_string(),
        format!("reserve SINE_LUT: vec[65, int] = [{}]", lut.join(",")),
        "def math_sin(x: fix) -> fix:".into(),
        "    two_pi: fix = 6.2832".into(),
        "    half_pi: fix = 1.5708".into(),
        "    pi: fix = 3.1416".into(),
        "    v = x".into(),
        "    while v > pi:".into(),
        "        v = v - two_pi".into(),
        "    while v < 0.0 - pi:".into(),
        "        v = v + two_pi".into(),
        "    sign: fix = 1.0".into(),
        "    if v < 0.0:".into(),
        "        sign = 0.0 - 1.0".into(),
        "        v = 0.0 - v".into(),
        "    if v > half_pi:".into(),
        "        v = pi - v".into(),
        "    pos = v / half_pi * 64.0".into(),
        "    idx = int_from_fix(pos)".into(),
        "    if idx >= 64:".into(),
        "        return sign".into(),
        "    frac = pos - fix_from_int(idx)".into(),
        "    a: fix = SINE_LUT[idx]".into(),
        "    b: fix = SINE_LUT[idx + 1]".into(),
        "    return sign * (a + (b - a) * frac)".into(),
        "def math_cos(x: fix) -> fix:".into(),
        "    return math_sin(x + 1.5708)".into(),
        "def math_sqrt(x: fix) -> fix:".into(),
        "    if x <= 0.0:".into(),
        "        return 0.0".into(),
        "    g: fix = x".into(),
        "    if g > 1.0:".into(),
        "        g = x / 2.0".into(),
        "    else:".into(),
        "        g = 1.0".into(),
        "    for i in range(24):".into(),
        "        g = (g + x / g) / 2.0".into(),
        "    return g".into(),
        "".into(),
    ]
    .join("\n");
    let lowered = ADAPTER_OK
        .iter()
        .map(|k| format!("    {}: \"Q16.16/LUT\"", json_escape(k)))
        .collect::<Vec<_>>()
        .join(",\n");
    let blocked = ADAPTER_BLOCKED
        .iter()
        .map(|(k, v)| format!("    {}: {}", json_escape(k), json_escape(v)))
        .collect::<Vec<_>>()
        .join(",\n");
    let report = format!(
        "{{\n  \"lowered\": {{\n{}\n  }},\n  \"blocked_bare_metal\": {{\n{}\n  }},\n  \"lut_entries\": 65,\n  \"lut_bytes\": 260\n}}\n",
        lowered, blocked
    );
    (src, report)
}
