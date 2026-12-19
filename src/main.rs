//! ovsb-l CLI. Credits: bugsappetit.

use ovsb_l::{
    compile_src, emit_c, gen_adapter, ir_dump, Vm, ADAPTER_BLOCKED, ADAPTER_OK, PROFILE_NAMES,
};
use std::io::Read;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

fn usage() -> String {
    format!(
        "usage: ovsb-l <check|run|emit-c|ir> <file> [--profile {}] [--stdin|--stdin-file f] [--out f]\n       ovsb-l adapter [--out f] [--report f]",
        PROFILE_NAMES.join("|")
    )
}

struct Args {
    cmd: String,
    file: Option<String>,
    profile: String,
    stdin: bool,
    stdin_file: Option<String>,
    out: Option<String>,
    report: Option<String>,
}

fn parse_args() -> Result<Args, String> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.is_empty() || argv[0] == "-h" || argv[0] == "--help" {
        return Err(usage());
    }
    let mut a = Args {
        cmd: argv[0].clone(),
        file: None,
        profile: "host".into(),
        stdin: false,
        stdin_file: None,
        out: None,
        report: None,
    };
    if !["check", "run", "emit-c", "ir", "adapter"].contains(&a.cmd.as_str()) {
        return Err(format!("unknown command {:?}\n{}", a.cmd, usage()));
    }
    let mut i = 1;
    while i < argv.len() {
        match argv[i].as_str() {
            "--profile" => {
                i += 1;
                a.profile = argv.get(i).cloned().ok_or("--profile needs a value")?;
                if !PROFILE_NAMES.contains(&a.profile.as_str()) {
                    return Err(format!(
                        "invalid profile {:?} (choose from {})",
                        a.profile,
                        PROFILE_NAMES.join(", ")
                    ));
                }
            }
            "--stdin" => a.stdin = true,
            "--stdin-file" => {
                i += 1;
                a.stdin_file = Some(argv.get(i).cloned().ok_or("--stdin-file needs a value")?);
            }
            "--out" => {
                i += 1;
                a.out = Some(argv.get(i).cloned().ok_or("--out needs a value")?);
            }
            "--report" => {
                i += 1;
                a.report = Some(argv.get(i).cloned().ok_or("--report needs a value")?);
            }
            other if !other.starts_with('-') && a.file.is_none() => a.file = Some(other.into()),
            other => return Err(format!("unexpected argument {:?}\n{}", other, usage())),
        }
        i += 1;
    }
    if a.cmd != "adapter" && a.file.is_none() {
        return Err(format!("{} needs a file\n{}", a.cmd, usage()));
    }
    Ok(a)
}

fn write_out(path: &str, content: &str) -> std::io::Result<()> {
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, content)
}

fn run() -> i32 {
    let a = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{}", e);
            return 2;
        }
    };
    if a.cmd == "adapter" {
        let out = a
            .out
            .clone()
            .unwrap_or_else(|| "build/math_adapter.ovsb".into());
        let report = a
            .report
            .clone()
            .unwrap_or_else(|| "build/math_adapter_report.json".into());
        let (src, rep) = gen_adapter();
        if let Err(e) = write_out(&out, &src).and_then(|_| write_out(&report, &rep)) {
            eprintln!("erro {}", e);
            return 1;
        }
        println!(
            "adapter: {} lowered={} blocked={}",
            out,
            ADAPTER_OK.join(","),
            ADAPTER_BLOCKED.len()
        );
        return 0;
    }
    let file = a.file.clone().unwrap();
    let src = match std::fs::read_to_string(&file) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("file not found: {}", file);
            return 1;
        }
        Err(e) => {
            eprintln!("erro {}", e);
            return 1;
        }
    };
    let t0 = Instant::now();
    let (prog, warnings) = match compile_src(&src, &a.profile) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("erro {}", e);
            return 1;
        }
    };
    let compile_ms = t0.elapsed().as_secs_f64() * 1000.0;
    for w in &warnings {
        eprintln!("{}", w);
    }
    match a.cmd.as_str() {
        "check" => {
            println!(
                "ok {} profile={} warnings={} compile_ms={:.2}",
                file,
                a.profile,
                warnings.len(),
                compile_ms
            );
            0
        }
        "ir" => {
            let out = ir_dump(&prog);
            match &a.out {
                Some(p) => match write_out(p, &out) {
                    Ok(()) => 0,
                    Err(e) => {
                        eprintln!("erro {}", e);
                        1
                    }
                },
                None => {
                    print!("{}", out);
                    0
                }
            }
        }
        "emit-c" => {
            let out = emit_c(&prog, &a.profile);
            match &a.out {
                Some(p) => match write_out(p, &out) {
                    Ok(()) => {
                        println!("emit-c {} bytes={} profile={}", p, out.len(), a.profile);
                        0
                    }
                    Err(e) => {
                        eprintln!("erro {}", e);
                        1
                    }
                },
                None => {
                    print!("{}", out);
                    0
                }
            }
        }
        "run" => {
            let data = if let Some(f) = &a.stdin_file {
                match std::fs::read_to_string(f) {
                    Ok(s) => s,
                    Err(_) => {
                        eprintln!("file not found: {}", f);
                        return 1;
                    }
                }
            } else if a.stdin {
                let mut buf = Vec::new();
                let _ = std::io::stdin().read_to_end(&mut buf);
                String::from_utf8_lossy(&buf).into_owned()
            } else {
                String::new()
            };
            let mut vm = match Vm::new(prog, &data) {
                Ok(vm) => vm,
                Err(e) => {
                    eprintln!("erro {}", e);
                    return 1;
                }
            };
            let t1 = Instant::now();
            let result = vm.run();
            let run_ms = t1.elapsed().as_secs_f64() * 1000.0;
            print!("{}", vm.out);
            match result {
                Ok(code) => {
                    eprintln!(
                        "[ovsb-l run exit={} steps={} ticks={} run_ms={:.2}]",
                        code, vm.steps, vm.ticks, run_ms
                    );
                    code
                }
                Err(e) => {
                    eprintln!("erro {}", e);
                    1
                }
            }
        }
        _ => 2,
    }
}

fn main() -> ExitCode {
    ExitCode::from(run().clamp(0, 255) as u8)
}
