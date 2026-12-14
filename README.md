# Squid Tools

![A deadpan squid displays four handmade tools, including a stone with a tiny crank and a knotted wooden tube.](art/squid-tools.png)

Small Unix text utilities and a recursive search tool built with [Squid](https://github.com/mewhhaha/squid-lang).

## Try it

On Linux x86-64, use Make, Clang, Rust with Cargo (edition 2024) and [Squid 0.15.0](https://github.com/mewhhaha/squid-lang/releases) with a `wtime-aot` that supports `--backend c --cdylib`. If you have multiple versions, set `WTIME_AOT_BIN` to the desired executable. The build was tested with [Wtime at 2fe6f48](https://github.com/mewhhaha/wtime/tree/2fe6f4850de0eab6749ca071e729f93364f92e9d).

```sh
make
printf 'crank\n\nknotted tube\ntwo-tooth saw\n' | build/tail -n 2 | build/nl
```

```text
     1	knotted tube
     2	two-tooth saw
```

The six core utilities share one executable. You can also run `build/squid-tools wc -l README.md`. Search has its own binary, `build/rg`. Nothing gets installed into your system path.

## Run inside zsh

For repeated commands, build the optional native modules and load them once in a **zsh 5.9.2** session. The seven prefixed commands leave your system tools alone.

```zsh
make modules
source ./builtins.zsh
sq-head -n 40 src/tools.sq
sq-tail -n 10 src/tools.sq
sq-wc -l src/tools.sq
sq-cat src/main.rs
sq-nl -ba src/main.rs
sq-cut -c 1-80 src/main.rs
sq-rg -n 'header|open_line' src/tools.sq
```

This Linux build needs GNU Make 4.3+, curl, sha256sum, autoconf, awk and the zsh build prerequisites. It downloads the pinned zsh source archive, verifies its checksum and generates headers locally. To use matching headers you already generated, pass `ZSH_SRC=/path/to/zsh/Src` to Make. The modules use the native zsh ABI and run inside your shell. Start a new shell after rebuilding them. Run `make test-modules` to compare them against the originals and exercise repeated calls and error recovery in one shell.

## Search

```sh
build/rg -n 'header|open_line' src/tools.sq
build/rg -n -g '*.sq' '^io ' src
build/rg --files --sort path src
printf 'ink\nINK\n' | build/rg -ic ink
```

Search reads a pipe, an explicit file or a directory tree. With no paths or redirected input, it searches the current directory. Use `build/rg --help` for the supported flags. Exit codes follow ripgrep, with 0 for matches, 1 for no matches and 2 for errors.

[Squid's SIMD scanner](src/search.sq) handles case-sensitive literals and up to eight literal alternatives of 1–255 bytes apiece. It checks possible starts and ends 16 positions at a time, verifies candidates and skips the rest of each matching line. The [Rust host](src/rg.rs) lends input blocks to Squid, merges duplicate lines and formats the output. It uses the Rust `regex` crate for other patterns and `ignore` for directory traversal, globs and ignore files.

After scanning 128 KiB, the host looks for required regex prefixes. When every possible match starts with one of up to four suitable prefixes, Squid filters the lines and Rust verifies each candidate against the full regex. Small searches skip the extra setup.

This is a single-threaded subset for plain text and redirected output. Use stock ripgrep for context lines, terminal styling, PCRE2, multiline search, configuration files and encoding detection. Squid Tools stops at a block containing NUL unless you pass `-a`. Binary diagnostics and directory ordering may differ from ripgrep.

## What's in the workshop

| Command | Supported operations |
| --- | --- |
| `cat [FILE ...]` | Concatenate inputs byte for byte. |
| `wc [-lwc]` | Count newlines, words and bytes. Combine flags to select columns. |
| `head [-n N]` | Print the first N lines. Defaults to 10. |
| `tail [-n N]` | Print the last N lines. Defaults to 10. |
| `nl [-ba]` | Number nonempty lines, or all lines with `-ba`. |
| `cut -b N[-M]` | Select a one-based byte position or range on each line. Use `-b 3-` for the third byte onward. `-c` also counts bytes. |

Omit the filename or use `-` for standard input. Only `cat` takes multiple files. These commands cover a subset of GNU coreutils. They work on bytes, use LF line endings and follow C-locale word counting. `nl` treats the input as a single body without page directives.

## How it works

[Squid](src/tools.sq) handles line boundaries, counting, numbering and byte selection. A [C host](src/host.c) parses arguments, opens files and passes 32 KiB blocks through Squid ABI 8. Four 64-bit values carry state between calls, so words and lines can span blocks. `tail` scans regular files backwards and spools pipes to a temporary file only when the first block fills. Linux can move unchanged file data directly through `sendfile`. Squid uses SIMD to find line boundaries, copies contiguous ranges for `cut` and packs six-column line numbers for `nl`.

The [zsh modules](src/zsh.c) call the same hosts as the executables. They avoid starting a process for each invocation. The core module reuses a Squid instance. Search retains the last compiled query with its matching flags. Each invocation reads current input, opens files again and starts a fresh directory walk when needed. No file contents or command results are cached.

Run `make test` with Python 3, zsh, rustfmt, GNU coreutils and stock ripgrep on your path. The [search comparisons](tests/search.py) cover files, pipes, long lines, ignore rules, exit codes and multiple paths. The [comparison suite](tests/compare.py) checks stdout byte for byte using both pipes and files, including binary input, long lines and missing final newlines. It also checks usage errors, reading from the output file and early exit from an open pipe.

## Benchmarks and optional zsh routing

Run `make bench-modules` to compare stock commands, fresh executables and builtins. The report goes to `build/SPEED.md`. Run `make bench` for the standalone comparison. Both use aggregate counts from 4,478 sessions and leave your local command history alone.

To try the single-file search shortcut in the current zsh session, keep stock ripgrep on your path and run the following from this checkout.

```zsh
source ./aliases.zsh
rg -n 'header|open_line' src/tools.sq > build/hits.txt
unfunction rg
```

The function selects Squid Tools for `rg [-n] PATTERN FILE` with redirected output, a recognized source or text extension, and no ripgrep configuration. With the modules loaded it calls `sq-rg`. Otherwise it starts `build/rg`. It assumes plain text. Other calls go to `command rg`. This leaves interactive terminal output, directory searches and unsupported options with stock ripgrep. Avoid putting the whole build directory first on your path.
