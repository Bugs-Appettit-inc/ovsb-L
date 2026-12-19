import os, subprocess, sys, unittest
sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))
from ovsb_l import compile_src, VM, Err, gen_adapter, CEmit

ROOT = os.path.join(os.path.dirname(__file__), "..")
def run_src(src, stdin="", profile="host"):
    prog, w = compile_src(src, profile)
    vm = VM(prog, stdin_data=stdin); code = vm.run()
    return code, "".join(vm.out), w, vm

class TestLang(unittest.TestCase):
    def test_hello(self):
        src = open(os.path.join(ROOT, "examples/hello.ovsb")).read()
        code, out, w, vm = run_src(src)
        self.assertEqual(code, 0); self.assertIn("fib(15)=610", out); self.assertIn("3.0000", out)
    def test_python_like_surface(self):
        code, out, w, vm = run_src(
            "def main():\n"
            "    total = 0\n"
            "    for i in range(1, 6):\n"
            "        if i == 3:\n"
            "            continue\n"
            "        elif i > 4:\n"
            "            total = total + 100\n"
            "        else:\n"
            "            total = total + i\n"
            "    print(total)\n"
            "    print(\"\\n\")\n")
        self.assertIn("107\n", out)
    def test_unique_features(self):
        src = ("register vga: int @ 0xB8000\n"
               "def main():\n"
               "    total = 0\n"
               "    repeat 5:\n"
               "        total = total +| 2000000000\n"
               "    print(total)\n"
               "    print(\"\\n\")\n"
               "    vga = 0x0741\n"
               "    print(vga)\n"
               "    print(\"\\n\")\n"
               "    only os:\n"
               "        print(\"os-only\\n\")\n"
               "    only not os:\n"
               "        print(\"not-os\\n\")\n")
        code, out, w, vm = run_src(src)
        self.assertIn("2147483647\n", out); self.assertIn("1857\n", out)
        self.assertIn("not-os", out); self.assertNotIn("os-only", out)
        code, out, w, vm = run_src(src, profile="os")
        self.assertIn("os-only", out); self.assertNotIn("not-os", out)
        # saturating fix multiply clamps instead of wrapping
        code, out, w, vm = run_src(
            "def main():\n    x: fix = 30000.0\n    print(x *| 2.0)\n    print(\"\\n\")\n")
        self.assertIn("32768.0000", out)
    def test_pretty_aliases(self):
        code, out, w, vm = run_src(
            "mmio vga: int @ 0xB8000\nstatic hits: int = 0\n"
            "def main():\n    bounded 3:\n        hits = hits + 1\n"
            "    print(hits)\n    print(\"\\n\")\n"
            "    gate not os:\n        print(\"gate-ok\\n\")\n")
        self.assertIn("3\n", out); self.assertIn("gate-ok", out)
    def test_warnings_bits(self):
        prog, w = compile_src("def main():\n    x: int = 1 << 40\n    print(x)\n")
        self.assertTrue(any("shift" in x for x in w))
    def test_manual_suppress_and_asm_validation(self):
        code, out, w, vm = run_src(
            "def main():\n    manual:\n        x: int = 1 << 40\n        print(x)\n        asm \"nop\"\n")
        self.assertEqual(w, [])
        with self.assertRaises(Err):
            compile_src("def main():\n    asm \"mov rax, 1\"\n")
    def test_errors(self):
        for src in ["def main():\n    print(nope)\n",
                    "def main():\n    x: int = 1 / 0\n",
                    "def main(\n",
                    "def main():\n    print(1, 2)\n",
                    "def main():\nprint(1)\n",
                    "def main():\n    print(1)\n  print(2)\n"]:
            with self.assertRaises(Err, msg=src): compile_src(src)
    def test_old_syntax_rejected(self):
        for src in ["fn main() { }",
                    "rotina principal()\n  escreve(\"x\")\nfim\n",
                    "def main() { }",
                    "def main():\n    let x: i32 = 1;\n"]:
            with self.assertRaises(Err, msg=src): compile_src(src)
    def test_mcu_blocked(self):
        with self.assertRaises(Err):
            compile_src("def main():\n    print(\"x\")\n", "mcu")
    def test_adapter_math(self):
        adapter, rep = gen_adapter()
        src = adapter + """
def main():
    print("sin0=")
    print(math_sin(0.0))
    print(" sin_pi2=")
    print(math_sin(1.5708))
    print(" cos0=")
    print(math_cos(0.0))
    print(" sqrt2=")
    print(math_sqrt(2.0))
    print(" sqrt9=")
    print(math_sqrt(9.0))
    print("\\n")
"""
        code, out, w, vm = run_src(src)
        self.assertIn("sin_pi2=1.0000", out); self.assertIn("cos0=1.0000", out)
        self.assertIn("sqrt9=3.0000", out)
        self.assertTrue("sqrt2=1.414" in out, out)
        self.assertIn("log", rep["blocked_bare_metal"])
    def test_ovsb_osl(self):
        src = open(os.path.join(ROOT, "examples/ovsb_osl.ovsb")).read()
        code, out, w, vm = run_src(
            src, stdin="help\ninfo\nticks\nmem\necho hello world\nsum 40 2\nver\nxyz\nexit\n",
            profile="os")
        self.assertIn("Ovsb OSL boot ok", out); self.assertIn("commands:", out)
        self.assertIn("ticks=", out); self.assertIn("mem[0]=", out)
        self.assertIn("hello world", out); self.assertIn("42\n", out)
        self.assertIn("unknown command", out); self.assertIn("bye", out)
    def test_linux_compat_staging(self):
        src = open(os.path.join(ROOT, "examples/ovsb_osl.ovsb")).read()
        code, out, w, vm = run_src(
            src,
            stdin="uname -a\nid\nenv\nps\nsched\npwd\ncd proc\nls\n"
                  "cat /proc/cpuinfo\ncd ..\nmount\ndf\ndmesg\n"
                  "syscalls\nsyscall 39\nsyscall 999\ngui\nip\nexit\n",
            profile="os")
        for needle in ["linux-compat-model", "uid=1000", "PATH=/bin",
                       "staging task table", "sched done", "/proc",
                       "cpuinfo meminfo", "model name:", "ramfs on /",
                       "staging log", "getpid=39", "syscall 39 -> 1",
                       "-38 ENOSYS", "gui staging", "eth0 down"]:
            self.assertIn(needle, out)
    def test_ball_deterministic(self):
        src = open(os.path.join(ROOT, "examples/ball.ovsb")).read()
        outs = []
        for _ in range(3):
            code, out, w, vm = run_src(src, profile="frame")
            outs.append(out)
            self.assertGreater(sum(1 for v in vm.fb if v), 100)
        self.assertEqual(outs[0], outs[1]); self.assertEqual(outs[1], outs[2])
        self.assertIn("bounces=15", outs[0])
    def test_c_lowering_compiles(self):
        for name, profile in [("hello", "host"), ("ball", "frame"), ("ovsb_osl", "os")]:
            src = open(os.path.join(ROOT, f"examples/{name}.ovsb")).read()
            prog, w = compile_src(src, profile)
            c = CEmit(prog, profile).emit()
            cpath = f"/tmp/ovsb_{name}.c"; bpath = f"/tmp/ovsb_{name}"
            open(cpath, "w").write(c)
            r = subprocess.run(["gcc", "-O2", "-std=c11", "-o", bpath, cpath],
                               capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)
            inp = "help\nsum 40 2\nexit\n" if name == "ovsb_osl" else ""
            r2 = subprocess.run([bpath], input=inp, capture_output=True, text=True, timeout=20)
            self.assertEqual(r2.returncode, 0, r2.stderr)
            if name == "hello": self.assertIn("fib(15)=610", r2.stdout)
            if name == "ball": self.assertIn("f3599", r2.stdout)
            if name == "ovsb_osl": self.assertIn("42", r2.stdout)

if __name__ == "__main__":
    unittest.main(verbosity=2)
