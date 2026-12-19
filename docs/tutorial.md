# Tutorial

Credits: bugsappetit.

## 1. Hello

```ovsb
def main():
    print("Hello, ovsb-L!\n")
```

Run it:

```sh
./target/release/ovsb-l run examples/hello.ovsb
./target/release/ovsb-l check examples/hello.ovsb
./target/release/ovsb-l ir examples/hello.ovsb
./target/release/ovsb-l emit-c examples/hello.ovsb --profile host --out build/hello.c
gcc -O2 -std=c11 -o build/hello build/hello.c && ./build/hello
```

## 2. Typed values and fixed point

```ovsb
def main():
    x: fix = 1.5
    print(x * 2.0)
    print("\n")
```

`fix` is Q16.16: an integer carrying 16 fractional bits. It exists so
physics and math work the same on host, OS staging and small targets
without depending on floating point hardware.

## 3. Functions, loops, conditions

Indentation opens blocks, like Python. Types are written, like Rust/C.

```ovsb
def fib(n: int) -> int:
    if n < 2:
        return n
    return fib(n - 1) + fib(n - 2)

def main():
    total = 0
    for i in range(0, 10):
        total = total + i
    while total > 100:
        total = total - 10
    print(fib(15))
    print("\n")
```

## 4. Static memory

```ovsb
reserve scores: vec[8, int]
reserve count: int = 0

def main():
    scores[0] = 42
    count = count + 1
    print(scores[0])
    print("\n")
```

There is no heap and no GC in v0. Dynamic text is built in a fixed
`vec[N, int]` of character codes, as the OSL shell does.

## 5. Unique features in one program

```ovsb
reserve vga_text: int = 0

def main():
    total = 2147483640
    repeat 4:
        total = total +| 100
    print(total)
    print("\n")
    only os:
        print("os profile only\n")
```

`+|` saturates instead of wrapping. `repeat N:` runs a fixed count.
`only os:` is pruned at compile time on other profiles.

## 6. The staging OS

```sh
printf 'help\nuname -a\nps\nsched\ncd proc\nls\ncat /proc/cpuinfo\nexit\n' | \
  ./target/release/ovsb-l run examples/ovsb_osl.ovsb --profile os --stdin
```

Then boot the same source bare-metal in QEMU: `python3 tools/qemu_os.py`.
See [Ovsb OSL port](ovsb-osl-port.md) and [QEMU](qemu.md).

## 7. Ball benchmark

```sh
./target/release/ovsb-l run examples/ball.ovsb --profile frame
python3 tools/bench_visual.py
```

Deterministic fixed-step physics, software raster, repeated hash.
