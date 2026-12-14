# Squid Tools

![A deadpan squid displays four handmade tools, including a stone with a tiny crank and a knotted wooden tube.](art/squid-tools.png)

Small Unix text utilities and a recursive search tool built with [Squid](https://github.com/mewhhaha/squid-lang).

## Use the same command names

Load the optional native modules once in **zsh 5.9.2** on Linux x86-64. Keep GNU coreutils and ripgrep on your path.

```zsh
make modules
source ./aliases.zsh

head -n 40 src/tools.sq
tail -n 10 src/tools.sq
wc -l src/tools.sq
cat src/main.rs
nl -ba src/main.rs
cut -c 1-80 src/main.rs
rg -n 'header|open_line' src/tools.sq > build/hits.txt
```

This enables seven zsh builtins for the current shell. Nothing is installed and no startup files are changed. Existing shell aliases and functions can still shadow a builtin. Use `whence -w rg` to check. To undo, start a new shell or run the following.

```zsh
zmodload -u sqsearch sqcore
unfunction _squid_tools_original
```

### Compatibility

The builtins and the seven named executables in `build/` accept the original command lines. Common forms run in Squid. Unsupported forms go to the installed original with the same argument list, environment and file descriptors. For example, `tail -f`, `cut -d : -f 1`, `wc -m`, `rg -C2`, help, version output and invalid flags use the original. This also preserves locale-sensitive behavior, ripgrep configuration and interactive search formatting. Delegation has a small cost and requires the originals to remain available.

The [compatibility suite](tests/compat.py) checks stdout, stderr and status against the installed commands. It covers both C and UTF-8 locales, quoted paths, binary input, invalid expressions and missing files. Differences may remain across versions, filesystem races, signals or I/O errors. Unsorted directory results can arrive in a different order. The shell modules run in the current process, which changes process identity and job control.

### Build requirements

Use GNU Make 4.3+, Clang, Rust with Cargo (edition 2024) and [Squid 0.15.0](https://github.com/mewhhaha/squid-lang/releases) with a `wtime-aot` supporting `--backend c --cdylib`. Set `WTIME_AOT_BIN` to select an executable. The build was tested with [Wtime at 2fe6f48](https://github.com/mewhhaha/wtime/tree/2fe6f4850de0eab6749ca071e729f93364f92e9d).

The zsh modules also require curl, sha256sum, autoconf, awk and the zsh build prerequisites. Make downloads the pinned zsh source archive, verifies its checksum and generates headers locally. To use your own matching generated headers, pass `ZSH_SRC=/path/to/zsh/Src` to Make. Use a new shell after rebuilding.

For standalone executables run `make`, then use `build/head`, `build/rg` and so on. The multicall development interface (`build/squid-tools wc -l README.md`) and the prefixed commands loaded by `source ./builtins.zsh` expose the smaller Squid implementations directly. Use the original names for automatic fallback.

## Search

```sh
build/rg -n 'header|open_line' src/tools.sq
build/rg -n -g '*.sq' '^io ' src
build/rg --files --sort path src
printf 'ink\nINK\n' | build/rg -ic ink
```

Search reads a pipe, an explicit file or a directory tree. With no paths or redirected input, it searches the current directory. Use `rg --help` for the complete CLI or `sq-rg --help` for the native subset. Exit codes follow ripgrep, with 0 for matches, 1 for no matches and 2 for errors.

[Squid's SIMD scanner](src/search.sq) handles case-sensitive literals and up to eight literal alternatives of 1–255 bytes apiece. It checks the first and last bytes at 32 possible starts per iteration, verifies candidates and skips the rest of each matching line. The [Rust host](src/rg.rs) lends input blocks to Squid, merges duplicate lines and formats the output. It uses the Rust `regex` crate for other patterns and `ignore` for directory traversal, globs and ignore files.

For regexes that cannot cross a line boundary and have compatible anchors, the host searches a whole block at once. Other regexes run line by line. After reading 32 KiB, the host looks for required case-sensitive regex prefixes. When every possible match starts with one of up to four suitable prefixes, Squid filters the lines and Rust verifies each candidate against the full regex. Small searches skip the extra setup.

Native search is single-threaded. The public interface uses stock ripgrep for standard input, terminal output, multiple explicit paths, PCRE2, configuration files and other unsupported options. When a search may need to fall back, the host stages up to 4 MiB of output. Binary or encoded input, a walk error or output exceeding that limit can trigger delegation before anything is printed.

## Native operations

| Command | Supported operations |
| --- | --- |
| `cat [FILE ...]` | Concatenate inputs byte for byte. |
| `wc [-lwc]` | Count newlines, words and bytes. Combine flags to select columns. |
| `head [-n N]` | Print the first N lines. Defaults to 10. |
| `tail [-n N]` | Print the last N lines. Defaults to 10. |
| `nl [-ba]` | Number nonempty lines, or all lines with `-ba`. |
| `cut -b N[-M]` | Select a one-based byte position or range on each line. Use `-b 3-` for the third byte onward. `-c` also counts bytes. |

The prefixed core commands use byte-oriented C-locale semantics. The public commands use the original tool when semantics may differ. For example, UTF-8 `cut -c` handles verified ASCII files up to 2 MiB locally and delegates streams, larger files and non-ASCII text. GNU `nl` page markers work even across block boundaries.

## How it works

[Squid](src/tools.sq) handles line boundaries, counting, numbering and byte selection. A [C host](src/host.c) parses arguments, opens files and passes blocks of up to 128 KiB through Squid ABI 8. Short `head` and `tail` requests start with an 8 KiB read. `wc -l` and `cut` borrow read-only input blocks, and `cut` can return an unchanged block without copying it. Four 64-bit values carry state between calls, so words and lines can span blocks. `tail` scans regular files backwards and spools pipes to a temporary file only when the first block fills. Linux can move unchanged file data directly through `sendfile`. Squid uses SIMD to find line boundaries, copies contiguous ranges for `cut` and packs six-column line numbers for `nl`.

The [zsh modules](src/zsh.c) avoid launching a process per invocation. The host reopens inputs and rebuilds directory walks. For repeated regular-file calls to `nl`, `cut`, `wc -l` and `rg`, the shell can reuse individual block results only after comparing the actual bytes and relevant incoming state. Search retains one compiled query and reuses a reset Squid instance even when the pattern changes. A changed pattern, format or incoming line number invalidates affected results.

**Data retention** is limited to about 6 MiB of core block data plus 4 MiB of search blocks, including input and output fragments, in shell memory. Pipes are never memoized. To prevent file block retention, run `export SQUID_TOOLS_CACHE=0` before using the tools. Use a fresh shell to discard prior process memory. [Edit checks](tests/reuse.zsh) cover same-size rewrites with restored timestamps, changed flags and fallback after a partial scan.

Run `make test` and `make test-modules` with Python 3, zsh, rustfmt, GNU coreutils and stock ripgrep on your path. The [core tests](tests/compare.py) include binary data and long lines. The [search tests](tests/search.py) cover pipes, ignores, directory walks, exit codes and multiple paths.

## Benchmarks

With the original names loaded in zsh, all seven tools beat stock across **69 of 69 workloads** in the [recorded run](benchmarks/SPEED.md). **47 of 69 reached 10×**, including all 30 small and medium file cases. These are ratios of median elapsed times measured with warm files and redirected output on a shared machine.

| Tool | Median speedup | Block cache disabled | Cases |
| --- | ---: | ---: | ---: |
| `rg` | 23.96× | 22.37× | 45 |
| `head` | 17.33× | 20.35× | 4 |
| `tail` | 16.13× | 18.25× | 4 |
| `cat` | 20.38× | 22.32× | 4 |
| `wc` | 13.29× | 14.76× | 4 |
| `nl` | 18.08× | 6.40× | 4 |
| `cut` | 13.02× | 12.36× | 4 |

Each tool's median gives equal weight to its cases. Disabling the block cache still yielded 69 wins and 44 cases above 10×. The two runs have independent stock timings, so differences include scheduling noise. Pipelines reached 2.75–3.95× and compiler-tree content searches reached 2.1–2.3×. Standalone executables won 51 of 69 cases and none reached 10×. Delegation is a separate control and can be slower than stock.

In the [direct comparison with the previous build](benchmarks/README.md#previous-build), large-file `wc -l` took 49.5% less time and `cut` took 37.8% less with block reuse disabled. Across nine large-file `rg` cases, the median reduction was 29.7%. Small commands had mixed results.

Run `make bench-modules` to produce `build/SPEED.md` and `build/speed.json`. The timer compares the installed originals with the seven named executables and the same names loaded as builtins. It also runs the builtins with block reuse disabled. `make bench` measures standalone executables. Neither benchmark reads command history.

## What would the builtins save in my sessions?

Across **4,478 Codex, Claude Code and Antigravity sessions**, the study counted **1,266,030 calls** to these seven tools. `rg` was the most frequent. `tail` accounted for 15h 27m of the 25h 37m attributed to the seven tools, including time spent waiting.

![Calls and attributed time by tool. rg led with 427,497 calls and tail had the most attributed time.](benchmarks/history.svg)

The [study data](benchmarks/usage.json) counts each pipeline stage but assigns elapsed time to the first command. Of 763,817 shell calls across all tools, 346,259 had usable timings. Speeding up a filter cannot recover time spent waiting for input.

![Projected savings by tool for 60 kB files. The model estimates about 696,000 eligible calls across seven tools.](benchmarks/savings.svg)

The [usage model](benchmarks/README.md#alias-model) projects **8m 30s of cumulative command time saved**. Loading the modules once per session costs about 3s in total, leaving **8m 27s**. `rg` and `head` account for most of the estimate. The model applies [measured time differences](benchmarks/SPEED.md#estimated-seconds-saved-with-builtins) to sampled command forms across all calls, including untimed calls. The two graphs cover different populations. Overlapping commands, file sizes, query repetition and shell lifetimes affect how much sooner a session finishes.
