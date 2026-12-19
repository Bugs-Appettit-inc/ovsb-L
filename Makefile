CARGO ?= $(shell command -v cargo || echo $$HOME/.cargo/bin/cargo)
CC ?= gcc
BIN := target/release/ovsb-l

all: adapter hello os ball test bench

compiler: $(BIN)

$(BIN): Cargo.toml src/lib.rs src/main.rs
	$(CARGO) build --release

adapter: compiler
	./$(BIN) adapter --out build/math_adapter.ovsb --report build/math_adapter_report.json

hello: compiler
	./$(BIN) emit-c examples/hello.ovsb --profile host --out build/hello.c
	$(CC) -O2 -std=c11 -o build/hello build/hello.c
	./build/hello

os: compiler
	./$(BIN) emit-c examples/ovsb_osl.ovsb --profile os --out build/ovsb_osl.c
	$(CC) -O2 -std=c11 -o build/ovsb_osl build/ovsb_osl.c
	printf 'help\ninfo\nopen /tmp/nota w\nwrite 3 hello-fd\nclose 3\nopen /tmp/nota r\nread 3 20\nsum 40 2\nexit\n' | ./build/ovsb_osl

ball: compiler
	./$(BIN) emit-c examples/ball.ovsb --profile frame --out build/ball.c
	$(CC) -O2 -std=c11 -o build/ball build/ball.c
	./build/ball

test:
	$(CARGO) test --release

bench: compiler
	python3 tools/bench.py

.PHONY: all compiler adapter hello os ball test bench
