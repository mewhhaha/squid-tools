SQUID ?= squid
CC = clang
CFLAGS ?= -O3
TOOLS = cat wc head tail nl cut
BINS = $(addprefix build/,$(TOOLS))

.PHONY: all clean test bench
all: $(BINS) build/rg

build/rg: src/search.sq src/scanner.rs src/rg.rs Cargo.toml Cargo.lock build.rs Makefile
	mkdir -p build
	SQUID=$(SQUID) CC=$(CC) cargo build --locked --release
	cp target/release/rg $@

build/tools.wasm: src/tools.sq
	mkdir -p build
	$(SQUID) build $< $@

build/squid-tools: build/tools.wasm src/host.c Makefile
	rm -rf build/aot
	$(SQUID) aot $< --backend c --cdylib -o build/aot
	$(CC) $(CFLAGS) -ffp-contract=off -DWT_LINEAR_MEMORY_NO_THP=1 -Ibuild/aot src/host.c build/aot/*.c -lm -o $@

$(BINS): build/squid-tools
	ln -sf squid-tools $@

test: all
	$(SQUID) fmt --check src
	$(SQUID) lint --deny-warnings src
	python3 tests/compare.py
	cargo fmt --check
	python3 tests/search.py
	zsh -f tests/aliases.zsh

bench: all
	python3 benchmarks/run.py
	python3 benchmarks/report.py build/results.json

clean:
	rm -rf build target
