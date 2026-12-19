#!/usr/bin/env python3
"""Real metrics from the Rust compiler binary. Credits: bugsappetit.

The compiler itself is Rust (src/lib.rs + src/main.rs); this script
only drives target/release/ovsb-l and gcc and records measured times.
"""
import hashlib, json, os, platform, statistics, subprocess, time

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
BIN = os.path.join(ROOT, "target", "release", "ovsb-l")

def timed(cmd, inp="", n=3):
    vals, last = [], None
    for _ in range(n):
        t0 = time.perf_counter()
        last = subprocess.run(cmd, input=inp, capture_output=True, text=True, cwd=ROOT)
        vals.append((time.perf_counter() - t0) * 1000)
    return last, {"ms": [round(v, 2) for v in vals],
                  "median_ms": round(statistics.median(vals), 2),
                  "max_ms": round(max(vals), 2)}

def main():
    os.makedirs(os.path.join(ROOT, "build"), exist_ok=True)
    os.makedirs(os.path.join(ROOT, "logs"), exist_ok=True)
    results = {"host": platform.platform(), "compiler": "rust",
               "binary_bytes": os.path.getsize(BIN), "credits": "bugsappetit"}
    for name, profile, stdin in [("hello", "host", ""),
                                 ("ovsb_osl", "os", "help\nticks\nmem\nexit\n"),
                                 ("ball", "frame", "")]:
        src = f"examples/{name}.ovsb"
        _, ct = timed([BIN, "check", src, "--profile", profile])
        run_cmd = [BIN, "run", src, "--profile", profile] + (["--stdin"] if stdin else [])
        r, rt = timed(run_cmd, inp=stdin)
        results[name] = {"profile": profile, "compile": ct, "run": rt,
                         "exit": r.returncode,
                         "out_sha256": hashlib.sha256(r.stdout.encode()).hexdigest(),
                         "out": r.stdout}
        cpath = os.path.join(ROOT, f"build/{name}.c")
        bpath = os.path.join(ROOT, f"build/{name}")
        subprocess.run([BIN, "emit-c", src, "--profile", profile, "--out", cpath],
                       check=True, capture_output=True, text=True, cwd=ROOT)
        g = subprocess.run(["gcc", "-O2", "-std=c11", "-o", bpath, cpath],
                           capture_output=True, text=True)
        results[name]["c_bytes"] = os.path.getsize(cpath)
        results[name]["bin_bytes"] = os.path.getsize(bpath) if g.returncode == 0 else None
        results[name]["gcc_ok"] = g.returncode == 0
    subprocess.run([BIN, "adapter", "--out", "build/math_adapter.ovsb",
                    "--report", "build/math_adapter_report.json"],
                   check=True, capture_output=True, text=True, cwd=ROOT)
    results["adapter"] = json.load(open(os.path.join(ROOT, "build/math_adapter_report.json")))
    out = os.path.join(ROOT, "logs/bench.json")
    open(out, "w").write(json.dumps(results, indent=2) + "\n")
    for k in ("hello", "ovsb_osl", "ball"):
        r = results[k]
        print(f"{k}: compile_med={r['compile']['median_ms']}ms run_med={r['run']['median_ms']}ms "
              f"bin={r['bin_bytes']}B sha={r['out_sha256'][:12]}")
    print("logs/bench.json written")

if __name__ == "__main__":
    main()
