SQUID ?= squid
CC = clang
CFLAGS ?= -O3 -march=native
GUEST_FLAGS = $(CFLAGS) -ffp-contract=off -DWT_LINEAR_MEMORY_NO_THP=1
ZSH_SRC ?= build/zsh-zsh-5.9.2/Src
BASH_INC ?= /usr/include/bash
TOOLS = cat wc head tail nl cut sed
BINS = $(addprefix build/,$(TOOLS))

.PHONY: all clean test bench
all: $(BINS) build/rg build/grep

build/rg target/release/libsquid_rg.a &: src/main.rs src/search.sq src/scanner.rs src/pool.rs src/rg.rs Cargo.toml Cargo.lock build.rs
	mkdir -p build
	SQUID=$(SQUID) CC=$(CC) CFLAGS="$(CFLAGS)" cargo build --locked --release
	cp target/release/rg build/rg

build/grep: build/rg
	ln -sf rg $@

build/tools.wasm: src/tools.sq
	mkdir -p build
	$(SQUID) build $< $@

build/squid-tools: build/tools.wasm src/host.c Makefile
	rm -rf build/aot
	$(SQUID) aot $< --backend c --cdylib -o build/aot
	$(CC) $(GUEST_FLAGS) -Ibuild/aot src/host.c build/aot/*.c -lm -lpthread -o $@

$(BINS): build/squid-tools
	ln -sf squid-tools $@

test: all
	$(SQUID) fmt --check src
	$(SQUID) lint --deny-warnings src
	python3 tests/compare.py
	cargo fmt --check
	python3 tests/search.py
	python3 tests/compat.py

bench: all
	python3 benchmarks/run.py
	python3 -B benchmarks/report.py build/results.json

clean:
	rm -rf build target

# Optional in-process commands. Use generated headers for the exact shell
# version. Make the two sets of generated Wtime symbols private.
.PHONY: modules bash-modules test-modules test-bash bench-modules
modules: all build/modules/sqcore.so build/modules/sqsearch.so
bash-modules: all build/modules/sqcore_bash.so build/modules/sqsearch_bash.so

build/zsh.tar.gz:
	mkdir -p build
	curl -fsSL https://codeload.github.com/zsh-users/zsh/tar.gz/refs/tags/zsh-5.9.2 -o $@.tmp
	echo "e10993e2cc3d43b770c6ceeb56919c18f428697b5f4c6833ede8977df10ac8ae  $@.tmp" | sha256sum -c
	mv $@.tmp $@

build/zsh-zsh-5.9.2/Src/zsh.mdh: build/zsh.tar.gz
	tar -xzf $< -C build
	cd build/zsh-zsh-5.9.2 && ./Util/preconfig && ./configure --enable-multibyte --enable-dynamic
	$(MAKE) -C build/zsh-zsh-5.9.2/Src headers

MODULE_FLAGS = -fPIC -shared -Wl,-Bsymbolic,--exclude-libs,ALL -I$(ZSH_SRC)
build/modules/sqcore.so: src/zsh.c build/squid-tools $(ZSH_SRC)/zsh.mdh Makefile
	mkdir -p build/modules
	$(CC) $(MODULE_FLAGS) $(GUEST_FLAGS) -DSQUID_MODULE src/zsh.c src/host.c build/aot/*.c -lm -lpthread -o $@.tmp
	mv $@.tmp $@

build/modules/sqsearch.so: src/zsh.c target/release/libsquid_rg.a $(ZSH_SRC)/zsh.mdh Makefile
	mkdir -p build/modules
	$(CC) $(MODULE_FLAGS) $(CFLAGS) -DSQUID_SEARCH src/zsh.c target/release/libsquid_rg.a -lm -ldl -lpthread -o $@.tmp
	mv $@.tmp $@

BASH_FLAGS = -fPIC -shared -Wl,-Bsymbolic,--exclude-libs,ALL -I$(BASH_INC) -I$(BASH_INC)/include -I$(BASH_INC)/builtins
build/modules/sqcore_bash.so: src/bash.c build/squid-tools Makefile
	mkdir -p build/modules
	$(CC) $(BASH_FLAGS) $(GUEST_FLAGS) -DSQUID_MODULE src/bash.c src/host.c build/aot/*.c -lm -lpthread -o $@.tmp
	mv $@.tmp $@

build/modules/sqsearch_bash.so: src/bash.c target/release/libsquid_rg.a Makefile
	mkdir -p build/modules
	$(CC) $(BASH_FLAGS) $(CFLAGS) -DSQUID_SEARCH src/bash.c target/release/libsquid_rg.a -lm -ldl -lpthread -o $@.tmp
	mv $@.tmp $@

test-modules: modules
	zsh -f tests/modules.zsh
	zsh -f tests/reuse.zsh
	zsh -f tests/aliases.zsh
	python3 tests/compat.py --modules
	SQUID_BUILTINS=1 python3 tests/compare.py
	SQUID_BUILTINS=1 python3 tests/search.py

test-bash: bash-modules
	bash --noprofile --norc tests/bash.bash
	python3 tests/compat.py --bash

PREFIX ?= $(HOME)/.local/share/squid-tools
.PHONY: install
install: modules bash-modules
	mkdir -p $(PREFIX)/bin $(PREFIX)/modules
	install -m 755 build/squid-tools $(PREFIX)/bin/squid-tools
	for tool in $(TOOLS); do ln -sf squid-tools $(PREFIX)/bin/$$tool; done
	install -m 755 build/rg $(PREFIX)/bin/rg
	ln -sf rg $(PREFIX)/bin/grep
	install -m 755 build/modules/sqcore.so $(PREFIX)/modules/sqcore.so
	install -m 755 build/modules/sqsearch.so $(PREFIX)/modules/sqsearch.so
	install -m 755 build/modules/sqcore_bash.so $(PREFIX)/modules/sqcore_bash.so
	install -m 755 build/modules/sqsearch_bash.so $(PREFIX)/modules/sqsearch_bash.so
	install -m 644 aliases.zsh builtins.zsh aliases.bash builtins.bash $(PREFIX)/

bench-modules: modules
	python3 -B benchmarks/speed.py $(BENCH_ARGS)
	python3 -B benchmarks/speed_report.py build/speed.json > build/SPEED.md
