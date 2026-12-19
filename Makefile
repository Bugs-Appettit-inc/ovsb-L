PY ?= python3
CC ?= gcc

all: adapter hello os ball test bench

adapter:
	$(PY) ovsb_l.py adapter --out build/math_adapter.ovsb --report build/math_adapter_report.json

hello:
	$(PY) ovsb_l.py emit-c examples/hello.ovsb --profile host --out build/hello.c
	$(CC) -O2 -std=c11 -o build/hello build/hello.c
	./build/hello

os:
	$(PY) ovsb_l.py emit-c examples/ovsb_osl.ovsb --profile os --out build/ovsb_osl.c
	$(CC) -O2 -std=c11 -o build/ovsb_osl build/ovsb_osl.c
	printf 'help\ninfo\nopen /tmp/nota w\nwrite 3 hello-fd\nclose 3\nopen /tmp/nota r\nread 3 20\nsum 40 2\nexit\n' | ./build/ovsb_osl

ball:
	$(PY) ovsb_l.py emit-c examples/ball.ovsb --profile frame --out build/ball.c
	$(CC) -O2 -std=c11 -o build/ball build/ball.c
	./build/ball

test:
	$(PY) -m unittest discover -s tests -v

bench:
	$(PY) tools/bench.py
