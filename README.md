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

[Squid](src/tools.sq) handles line boundaries, counting, numbering and byte selection. A [C host](src/host.c) parses arguments, opens files and passes 32 KiB blocks through Squid ABI 8. Four 64-bit values carry state between calls, so words and lines can span blocks. `tail` scans regular files backwards and spools pipes to a temporary file before scanning.

Run `make test` with Python 3, zsh, rustfmt, GNU coreutils and stock ripgrep on your path. The [search comparisons](tests/search.py) cover files, pipes, long lines, ignore rules, exit codes and multiple paths. The [comparison suite](tests/compare.py) checks stdout byte for byte using both pipes and files, including binary input, long lines and missing final newlines. It also checks usage errors, reading from the output file and early exit from an open pipe.

## Benchmarks and optional zsh routing

[Results and estimated savings](benchmarks/RESULTS.md) · [Reproduction and assumptions](benchmarks/README.md)

The optional `rg` function is the only shortcut I'd use for speed on this machine. Of 427,497 recorded ripgrep calls, an estimated 152,663 fit the single-file shortcut. Applying measured differences to that mix gives **77 seconds saved** with 60 kB files, or **130 seconds saved** with queries from three real Squid files. Replacing compatible calls to all seven commands would **add about 130 seconds** in the 60 kB scenario.

![Estimated seconds saved across 4,478 sessions for 60 kB files. Search saves 77 seconds. Head and tail add 94 and 80 seconds respectively.](benchmarks/aliases.svg)

These are estimates of cumulative command time on a busy machine. Actual file sizes, shell settings and overlapping commands will change how much anyone waits.

Run `make bench` to measure the tools on this machine. It uses the checked-in usage counts and does not read your local command history.

To try the single-file search shortcut in the current zsh session, keep stock ripgrep on your path and run the following from this checkout.

```zsh
source ./aliases.zsh
rg -n 'header|open_line' src/tools.sq | head
unfunction rg
```

The function selects Squid Tools for `rg [-n] PATTERN FILE` with redirected output, a recognized source or text extension, and no ripgrep configuration. It assumes plain text. Other calls go to `command rg`. This leaves interactive terminal output, directory searches and unsupported options with stock ripgrep. Avoid putting the whole build directory first on your path.
