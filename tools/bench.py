#!/usr/bin/env python3
"""Real metrics from the run. Credits: bugsappetit."""
import hashlib, json, os, platform, statistics, subprocess, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))
from ovsb_l import compile_src, VM, gen_adapter

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
def timed(fn, n=3):
    vals = []
    for _ in range(n):
        t0 = time.perf_counter(); r = fn(); vals.append((time.perf_counter() - t0) * 1000)
    return r, {"ms": [round(v, 2) for v in vals], "median_ms": round(statistics.median(vals), 2),
               "max_ms": round(max(vals), 2)}

def main():
    os.makedirs(os.path.join(ROOT, "build"), exist_ok=True)
    os.makedirs(os.path.join(ROOT, "logs"), exist_ok=True)
    results = {"host": platform.platform(), "python": platform.python_version(),
               "credits": "bugsappetit"}
    for name, profile, stdin in [("hello", "host", ""), ("ovsb_osl", "os", "help\nticks\nmem\nexit\n"),
                                 ("ball", "frame", "")]:
        src = open(os.path.join(ROOT, f"examples/{name}.ovsb")).read()
        (prog, warnings), ct = timed(lambda: compile_src(src, profile))
        def run():
            vm = VM(prog, stdin_data=stdin); code = vm.run()
            return code, "".join(vm.out), vm
        (code, out, vm), rt = timed(run)
        results[name] = {"profile": profile, "compile": ct, "run": rt, "exit": code,
                         "warnings": warnings, "steps": vm.steps,
                         "out_sha256": hashlib.sha256(out.encode()).hexdigest(),
                         "out": out}
        if name == "ball":
            results[name]["fb_pixels_on"] = sum(1 for v in vm.fb if v)
            results[name]["fb_sha256"] = hashlib.sha256(bytes(v & 0xff for v in vm.fb)).hexdigest()
            ppm = os.path.join(ROOT, "build/ball_frame3599.ppm")
            with open(ppm, "wb") as f:
                f.write(b"P6\n160 120\n255\n")
                for v in vm.fb:
                    f.write(bytes((255, 180, 40)) if v else bytes((16, 20, 32)))
            results[name]["ppm"] = "build/ball_frame3599.ppm"
    adapter, rep = gen_adapter()
    open(os.path.join(ROOT, "build/math_adapter.ovsb"), "w").write(adapter)
    open(os.path.join(ROOT, "build/math_adapter_report.json"), "w").write(json.dumps(rep, indent=2) + "\n")
    results["adapter"] = rep
    # C lowering sizes
    for name, profile in [("hello", "host"), ("ball", "frame"), ("ovsb_osl", "os")]:
        src = open(os.path.join(ROOT, f"examples/{name}.ovsb")).read()
        prog, _ = compile_src(src, profile)
        from ovsb_l import CEmit
        cpath = os.path.join(ROOT, f"build/{name}.c"); bpath = os.path.join(ROOT, f"build/{name}")
        open(cpath, "w").write(CEmit(prog, profile).emit())
        r = subprocess.run(["gcc", "-O2", "-std=c11", "-o", bpath, cpath], capture_output=True, text=True)
        results[name]["c_bytes"] = os.path.getsize(cpath)
        results[name]["bin_bytes"] = os.path.getsize(bpath) if r.returncode == 0 else None
        results[name]["gcc_ok"] = r.returncode == 0
    out = os.path.join(ROOT, "logs/bench.json")
    open(out, "w").write(json.dumps(results, indent=2) + "\n")
    for k in ("hello", "ovsb_osl", "ball"):
        r = results[k]
        print(f"{k}: compile_med={r['compile']['median_ms']}ms run_med={r['run']['median_ms']}ms "
              f"bin={r['bin_bytes']}B sha={r['out_sha256'][:12]}")
    print("ball fb_sha256=" + results["ball"]["fb_sha256"])
    print("logs/bench.json written")

if __name__ == "__main__":
    main()
