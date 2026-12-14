SQUID ?= squid
CC = clang
CFLAGS ?= -O3
TOOLS = cat wc head tail nl cut
BINS = $(addprefix build/,$(TOOLS))

.PHONY: all clean test
all: $(BINS)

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

clean:
	rm -rf build
