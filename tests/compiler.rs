//! Rust compiler test suite (port of the former Python suite).
//! Credits: bugsappetit.

use ovsb_l::{compile_src, emit_c, gen_adapter, Vm};
use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn example(name: &str) -> String {
    std::fs::read_to_string(root().join("examples").join(name)).unwrap()
}

fn run_src(src: &str, stdin: &str, profile: &str) -> (i32, String, Vec<String>, Vm) {
    let (prog, warnings) = compile_src(src, profile).unwrap();
    let mut vm = Vm::new(prog, stdin).unwrap();
    let code = vm.run().unwrap();
    (code, vm.out.clone(), warnings, vm)
}

#[test]
fn hello() {
    let (code, out, _, _) = run_src(&example("hello.ovsb"), "", "host");
    assert_eq!(code, 0);
    assert!(out.contains("fib(15)=610"), "{}", out);
    assert!(out.contains("3.0000"), "{}", out);
}

#[test]
fn python_like_surface() {
    let (_, out, _, _) = run_src(
        "def main():\n    total = 0\n    for i in range(1, 6):\n        if i == 3:\n            continue\n        elif i > 4:\n            total = total + 100\n        else:\n            total = total + i\n    print(total)\n    print(\"\\n\")\n",
        "",
        "host",
    );
    assert!(out.contains("107\n"), "{}", out);
}

#[test]
fn unique_features() {
    let src = "register vga: int @ 0xB8000\ndef main():\n    total = 0\n    repeat 5:\n        total = total +| 2000000000\n    print(total)\n    print(\"\\n\")\n    vga = 0x0741\n    print(vga)\n    print(\"\\n\")\n    only os:\n        print(\"os-only\\n\")\n    only not os:\n        print(\"not-os\\n\")\n";
    let (_, out, _, _) = run_src(src, "", "host");
    assert!(out.contains("2147483647\n"), "{}", out);
    assert!(out.contains("1857\n"), "{}", out);
    assert!(out.contains("not-os"), "{}", out);
    assert!(!out.contains("os-only"), "{}", out);
    let (_, out, _, _) = run_src(src, "", "os");
    assert!(out.contains("os-only"), "{}", out);
    assert!(!out.contains("not-os"), "{}", out);
    // saturating fix multiply clamps instead of wrapping
    let (_, out, _, _) = run_src(
        "def main():\n    x: fix = 30000.0\n    print(x *| 2.0)\n    print(\"\\n\")\n",
        "",
        "host",
    );
    assert!(out.contains("32768.0000"), "{}", out);
}

#[test]
fn pretty_aliases() {
    let (_, out, _, _) = run_src(
        "mmio vga: int @ 0xB8000\nstatic hits: int = 0\ndef main():\n    bounded 3:\n        hits = hits + 1\n    print(hits)\n    print(\"\\n\")\n    gate not os:\n        print(\"gate-ok\\n\")\n",
        "",
        "host",
    );
    assert!(out.contains("3\n"), "{}", out);
    assert!(out.contains("gate-ok"), "{}", out);
}

#[test]
fn warnings_bits() {
    let (_, w) = compile_src("def main():\n    x: int = 1 << 40\n    print(x)\n", "host").unwrap();
    assert!(w.iter().any(|x| x.contains("shift")), "{:?}", w);
}

#[test]
fn manual_suppress_and_asm_validation() {
    let (_, _, w, _) = run_src(
        "def main():\n    manual:\n        x: int = 1 << 40\n        print(x)\n        asm \"nop\"\n",
        "",
        "host",
    );
    assert!(w.is_empty(), "{:?}", w);
    assert!(compile_src("def main():\n    asm \"mov rax, 1\"\n", "host").is_err());
}

#[test]
fn errors() {
    for src in [
        "def main():\n    print(nope)\n",
        "def main():\n    x: int = 1 / 0\n",
        "def main(\n",
        "def main():\n    print(1, 2)\n",
        "def main():\nprint(1)\n",
        "def main():\n    print(1)\n  print(2)\n",
    ] {
        assert!(compile_src(src, "host").is_err(), "{}", src);
    }
}

#[test]
fn old_syntax_rejected() {
    for src in [
        "fn main() { }",
        "rotina principal()\n  escreve(\"x\")\nfim\n",
        "def main() { }",
        "def main():\n    let x: i32 = 1;\n",
    ] {
        assert!(compile_src(src, "host").is_err(), "{}", src);
    }
}

#[test]
fn mcu_blocked() {
    assert!(compile_src("def main():\n    print(\"x\")\n", "mcu").is_err());
}

#[test]
fn adapter_math() {
    let (adapter, report) = gen_adapter();
    let src = adapter
        + "\ndef main():\n    print(\"sin0=\")\n    print(math_sin(0.0))\n    print(\" sin_pi2=\")\n    print(math_sin(1.5708))\n    print(\" cos0=\")\n    print(math_cos(0.0))\n    print(\" sqrt2=\")\n    print(math_sqrt(2.0))\n    print(\" sqrt9=\")\n    print(math_sqrt(9.0))\n    print(\"\\n\")\n";
    let (_, out, _, _) = run_src(&src, "", "host");
    assert!(out.contains("sin_pi2=1.0000"), "{}", out);
    assert!(out.contains("cos0=1.0000"), "{}", out);
    assert!(out.contains("sqrt9=3.0000"), "{}", out);
    assert!(out.contains("sqrt2=1.414"), "{}", out);
    assert!(report.contains("\"log\""), "{}", report);
}

#[test]
fn ovsb_osl() {
    let (_, out, _, _) = run_src(
        &example("ovsb_osl.ovsb"),
        "help\ninfo\nticks\nmem\necho hello world\nsum 40 2\nver\nxyz\nexit\n",
        "os",
    );
    for needle in [
        "Ovsb OSL boot ok",
        "commands:",
        "ticks=",
        "mem[0]=",
        "hello world",
        "42\n",
        "unknown command",
        "bye",
    ] {
        assert!(out.contains(needle), "missing {:?} in {}", needle, out);
    }
}

#[test]
fn linux_compat_staging() {
    let (_, out, _, _) = run_src(
        &example("ovsb_osl.ovsb"),
        "uname -a\nid\nenv\nps\nsched\npwd\ncd proc\nls\ncat /proc/cpuinfo\ncd ..\nmount\ndf\ndmesg\nsyscalls\nsyscall 39\nsyscall 999\ngui\nip\nexit\n",
        "os",
    );
    for needle in [
        "linux-compat-model",
        "uid=1000",
        "PATH=/bin",
        "staging task table",
        "sched done",
        "/proc",
        "cpuinfo meminfo",
        "model name:",
        "ramfs on /",
        "staging log",
        "getpid=39",
        "syscall 39 -> 1",
        "-38 ENOSYS",
        "gui staging",
        "eth0 down",
    ] {
        assert!(out.contains(needle), "missing {:?} in {}", needle, out);
    }
}

#[test]
fn fd_table_ramfs() {
    let (_, out, _, _) = run_src(
        &example("ovsb_osl.ovsb"),
        "open /tmp/nota w\nwrite 3 hello-fd-42\nclose 3\nopen /tmp/nota r\nread 3 5\nread 3 99\nread 3 5\nclose 3\nread 3 5\nclose 3\nopen /nope r\nopen /readme.txt w\nopen /tmp r\ncd tmp\nls\nexit\n",
        "os",
    );
    for needle in [
        "fd=3",
        "write -> 11",
        "data:hello\nread -> 5",
        "data:-fd-42\nread -> 6",
        "data:\nread -> 0",
        "read -> -9 EBADF",
        "close -> -9 EBADF",
        "open -> -2 ENOENT",
        "open -> -13 EACCES",
        "open -> -21 EISDIR",
        "nota size=11",
    ] {
        assert!(out.contains(needle), "missing {:?} in {}", needle, out);
    }
}

#[test]
fn fd_syscalls_and_limits() {
    let opens = "open /tmp/nota rw\n".repeat(9);
    let stdin = format!(
        "syscall 2 /tmp/nota w\nsyscall 1 3 abcdef\nsyscall 3 3\nsyscall 2 /tmp/nota r\nsyscall 0 3 4\nsyscall 0 3 4\nsyscall 3 3\nsyscall 0 3 4\nsyscall 2 /missing r\nsyscall 2\nsyscall 999\nopen /tmp/nota w\nread 3 1\nclose 3\n{}fds\nexit\n",
        opens
    );
    let (_, out, _, _) = run_src(&example("ovsb_osl.ovsb"), &stdin, "os");
    for needle in [
        "syscall 2 -> 3 (open ramfs)",
        "syscall 1 -> 6 (write ramfs)",
        "data:abcd\nsyscall 0 -> 4 (read ramfs)",
        "data:ef\nsyscall 0 -> 2 (read ramfs)",
        "syscall 0 -> -9 EBADF",
        "syscall 2 -> -2 ENOENT",
        "syscall 2 -> -22 EINVAL",
        "-38 ENOSYS",
        "read -> -9 EBADF",
        "open -> -24 EMFILE",
        "fd 10 file=/tmp/nota",
    ] {
        assert!(out.contains(needle), "missing {:?} in {}", needle, out);
    }
}

#[test]
fn ball_deterministic() {
    let src = example("ball.ovsb");
    let mut outs = Vec::new();
    let mut frames = Vec::new();
    for _ in 0..3 {
        let (_, out, _, vm) = run_src(&src, "", "frame");
        assert!(vm.fb.iter().filter(|v| **v != 0).count() > 100);
        outs.push(out);
        frames.push(vm.snapshot_frame());
    }
    assert_eq!(outs[0], outs[1]);
    assert_eq!(outs[1], outs[2]);
    assert_eq!(frames[0], frames[1]);
    assert_eq!(frames[1], frames[2]);
    assert!(outs[0].contains("bounces=15"), "{}", outs[0]);
}

#[test]
fn c_lowering_compiles() {
    for (name, profile) in [("hello", "host"), ("ball", "frame"), ("ovsb_osl", "os")] {
        let src = example(&format!("{}.ovsb", name));
        let (prog, _) = compile_src(&src, profile).unwrap();
        let c = emit_c(&prog, profile);
        let dir = std::env::temp_dir().join(format!("ovsb-l-test-{}-{}", name, std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cpath = dir.join(format!("{}.c", name));
        let bpath = dir.join(name);
        std::fs::write(&cpath, c).unwrap();
        let r = Command::new("gcc")
            .args(["-O2", "-std=c11", "-o"])
            .arg(&bpath)
            .arg(&cpath)
            .output()
            .unwrap();
        assert!(
            r.status.success(),
            "gcc {}: {}",
            name,
            String::from_utf8_lossy(&r.stderr)
        );
        let mut cmd = Command::new(&bpath);
        cmd.stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped());
        let mut child = cmd.spawn().unwrap();
        if name == "ovsb_osl" {
            use std::io::Write;
            child
                .stdin
                .as_mut()
                .unwrap()
                .write_all(b"help\nsum 40 2\nexit\n")
                .unwrap();
        }
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "run {}", name);
        let stdout = String::from_utf8_lossy(&out.stdout);
        match name {
            "hello" => assert!(stdout.contains("fib(15)=610"), "{}", stdout),
            "ball" => assert!(stdout.contains("f3599"), "{}", stdout),
            _ => assert!(stdout.contains("42"), "{}", stdout),
        }
    }
}
