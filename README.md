# Squid Tools

![A deadpan squid displays four handmade tools, including a stone with a tiny crank and a knotted wooden tube.](art/squid-tools.png)

Small Unix text utilities and a recursive search tool built with [Squid](https://github.com/mewhhaha/squid-lang).

## Use the same command names

Load the optional native modules once in **zsh** or **GNU bash** on Linux x86-64. Keep GNU coreutils, GNU `sed`, GNU `grep` and ripgrep on your path.

```zsh
make modules bash-modules
source ./aliases.zsh    # in zsh
source ./aliases.bash   # in GNU bash (or set BASH_ENV for non-interactive bash)
```

```zsh
head -n 40 src/tools.sq
tail -n 10 src/tools.sq
wc -l src/tools.sq
cat src/main.rs
nl -ba src/main.rs
cut -c 1-80 src/main.rs
sed -n '1,40p' src/tools.sq
rg -n 'header|open_line' src/tools.sq > build/hits.txt
grep -rn 'open_line' src
```

This enables nine native shell builtins for the current shell. Existing shell aliases and functions can still shadow a builtin (for example Oh My Zsh's or `.bashrc`'s `grep` alias). Use `whence -w rg` in zsh or `type -t rg` in bash to check.

To install to `~/.local/share/squid-tools` and load automatically in both interactive shells and non-interactive agent shells (`zsh -lc` and `bash -c` via `BASH_ENV`):

```sh
make install
```

```zsh
# ~/.zshenv (reaches interactive zsh, login zsh -lc, and bash subprocesses via BASH_ENV)
export BASH_ENV="$HOME/.local/share/squid-tools/aliases.bash"
if [[ -z ${SQUID_TOOLS_DISABLE-} && -r "$HOME/.local/share/squid-tools/aliases.zsh" ]]; then
    source "$HOME/.local/share/squid-tools/aliases.zsh" 2>/dev/null || true
fi
```

In `~/.bashrc` or `~/.zshrc`, run `unalias grep 2>/dev/null` after your shell framework if an existing `grep` alias shadows the builtin. To undo in zsh, start a new shell or run:

```zsh
zmodload -u sqsearch sqcore
unfunction _squid_tools_original
```

In bash, run `enable -d cat head tail cut nl wc sed rg grep`. Set `SQUID_TOOLS_DISABLE=1` to bypass loading in either shell.

### Compatibility

The builtins and the nine named executables in `build/` accept the original command lines. Common forms run in Squid. Unsupported forms go to the installed original with the same argument list, environment and file descriptors. For example, `tail -f`, `cut -d : -f 1`, `wc -m`, `sed 's/a/b/'`, `rg -C2`, `grep -C2`, help, version output and invalid flags use the original. This also preserves locale-sensitive behavior, ripgrep configuration and interactive search formatting. Delegation has a small cost and requires the originals to remain available.

The [compatibility suite](tests/compat.py) checks stdout, stderr and status against the installed commands. It covers both C and UTF-8 locales, quoted paths, binary input, invalid expressions and missing files. Differences may remain across versions, filesystem races, signals or I/O errors. Unsorted directory results can arrive in a different order. The shell modules run in the current process, which changes process identity and job control.

### Build requirements

Use GNU Make 4.3+, Clang, Rust with Cargo (edition 2024) and [Squid 0.21.0](https://github.com/mewhhaha/squid-lang/releases/tag/v0.21.0) with a `wtime-aot` supporting `--backend c --cdylib`. The scanner uses `produce collect` to infer its destination from the return type. Use the standard library that comes with the compiler.

To build against a sibling Squid checkout, run

```sh
(cd ../squid-lang && just build && python3 scripts/goose_wtime.py)
export SQUID_HOME="$(cd ../squid-lang && pwd)"
export SQUIDC_BIN="$SQUID_HOME/compiler-goose/build/squidc-goose"
export WTIME_AOT_BIN="$SQUID_HOME/build/wtime-aot"
make test SQUID="$SQUID_HOME/build/squid"
```

Set `WTIME_AOT_BIN` to select a different executable. The build was verified with both Rust [Wtime at 2fe6f48](https://github.com/mewhhaha/wtime/tree/2fe6f4850de0eab6749ca071e729f93364f92e9d) and the Goose `wtime-aot` rewrite at [fe67ebca](https://github.com/mewhhaha/wtime/tree/fe67ebca8e1dbce73d00b117c06db9e77838128d) (all 103 paired workloads matched or beat Rust without reuse, with large-file `wc -l` 30.1% faster).

The zsh modules also require curl, sha256sum, autoconf, awk and the zsh build prerequisites. Make downloads the pinned zsh source archive, verifies its checksum and generates headers locally. To use your own matching generated headers, pass `ZSH_SRC=/path/to/zsh/Src` to Make. The bash modules (`make bash-modules`) use the installed `/usr/include/bash` headers (`BASH_INC=/usr/include/bash`). Use a new shell after rebuilding.

For standalone executables run `make`, then use `build/head`, `build/rg` and so on. The multicall development interface (`build/squid-tools wc -l README.md`) and the prefixed commands loaded by `source ./builtins.zsh` (`sq-*`) or `source ./builtins.bash` (`sq_*`) expose the smaller Squid implementations directly. Use the original names for automatic fallback.

## Search (`rg` and `grep`)

```sh
build/rg -n 'header|open_line' src/tools.sq
build/rg -n -g '*.sq' '^io ' src
build/rg --files --sort path src
printf 'ink\nINK\n' | build/rg -ic ink
build/grep -rn 'open_line' src
printf 'a\nb\n' | build/grep -v a
```

`rg` and `grep` share [Squid's SIMD scanner](src/search.sq), [Rust search host](src/rg.rs), and [fork-safe worker pool](src/pool.rs). `rg` reads a pipe, an explicit file or a directory tree (with ignore rules and globs). `grep` handles GNU basic (`-G`, default), extended (`-E`) and fixed-string (`-F`) patterns, `-v`, `-w`, `-x`, `-i`, `-n`, `-H`/`-h`, `-c`, `-l`, `-q`, `-s`, `-m`, repeatable `-e`, `-a`/`-I`, pipes, multiple files and recursive `-r`/`-R`, delegating backreferences, context lines, locale-sensitive non-ASCII edge cases and other unsupported options to GNU `grep`. Use `rg --help` / `grep --help` for the complete CLIs or `sq-rg --help` / `sq-grep --help` for the native subsets. Exit codes follow ripgrep and GNU grep (0 for matches, 1 for no matches, 2 for errors).

[Squid's SIMD scanner](src/search.sq) handles case-sensitive literals and up to eight literal alternatives of 1–255 bytes apiece. It checks the first and last bytes at 32 possible starts per iteration, verifies candidates and skips the rest of each matching line. The [Rust host](src/rg.rs) lends input blocks to Squid, merges duplicate lines and formats the output. It uses the Rust `regex` crate for other patterns and `ignore` for directory traversal, globs and ignore files.

For regexes that cannot cross a line boundary and have compatible anchors, the host searches a whole block at once. Other regexes run line by line. After reading 32 KiB (or up front for parallel searches), the host looks for required case-sensitive regex prefixes. When every possible match starts with one of up to four suitable prefixes, Squid filters the lines and Rust verifies each candidate against the full regex. Small searches skip the extra setup.

Directory walks (`rg` and `grep -r`/`-R`), multi-file searches (`>= 4` explicit files) and uncached large single files (`>= 512 KiB`) run concurrently across a fork-safe persistent worker pool with per-thread warm Wtime guests. The public `rg` interface delegates standard input, terminal output, multiple explicit paths, PCRE2, configuration files and other unsupported options to stock ripgrep; public `grep` handles pipes directly (delegating terminal output, `GREP_OPTIONS`, `POSIXLY_CORRECT` and non-UTF-8/C locales). When a search may need to fall back, the host stages up to 4 MiB of output. Binary or encoded input, a walk error or output exceeding that limit triggers delegation before anything is printed.

## Native operations

| Command | Supported operations |
| --- | --- |
| `cat [FILE ...]` | Concatenate inputs byte for byte. |
| `wc [-lwc]` | Count newlines, words and bytes. Combine flags to select columns. |
| `head [-n N]` | Print the first N lines. Defaults to 10. |
| `tail [-n N]` | Print the last N lines. Defaults to 10. |
| `nl [-ba]` | Number nonempty lines, or all lines with `-ba`. |
| `cut -b N[-M]` | Select a one-based byte position or range on each line. Use `-b 3-` for the third byte onward. `-c` also counts bytes. |
| `sed -n A[,B]p` | Print a one-based line or inclusive range (`Ap`, `A,Bp`, `A,$p`, `A,+Np`, optional `;Cq` and `-e`). |

The prefixed core commands use byte-oriented C-locale semantics. The public commands use the original tool when semantics may differ. For example, UTF-8 `cut -c` handles verified ASCII files up to 2 MiB locally and delegates streams, larger files and non-ASCII text. `sed -n` matches GNU `sed` pipe draining and missing-newline rules (including `;Cq` quit newlines) and delegates edits or complex scripts. GNU `nl` page markers work even across block boundaries.

## How it works

[Squid](src/tools.sq) handles line boundaries, counting, numbering, byte selection and line-range slicing. A [C host](src/host.c) parses arguments, opens files and passes blocks of up to 128 KiB through Squid ABI 8. Short `head`, `tail` and `sed` requests start with an 8 KiB read. `wc -l`, `cut` and `sed` borrow read-only input blocks; `cut` can return an unchanged block without copying it, and `sed` returns only the output byte offsets inside the borrowed block. Four 64-bit values carry state between calls, so words and lines can span blocks. `tail` scans regular files backwards and spools pipes to a temporary file only when the first block fills. Linux can move unchanged file data directly through `sendfile`. Squid uses SIMD to find line boundaries, count/skip newlines, copy contiguous ranges for `cut` and pack six-column line numbers for `nl`. Large regular files run concurrently across a fork-safe persistent pthread pool (per-thread warm Wtime guests) for `wc -l`, `cut`, uncached `nl` and high-offset `sed`.

The [zsh modules](src/zsh.c) and [bash loadable modules](src/bash.c) avoid launching a process per invocation. The host reopens inputs and rebuilds directory walks. In bash, `maybe_make_export_env()` propagates per-command environment assignments (such as `LC_ALL=...` or `RIPGREP_CONFIG_PATH=...`) into both the native path and delegated fallback. Both worker pools verify `getpid()` on dispatch and unload so subshell forks and pipelines remain deadlock-free and `zmodload -u` / `enable -d` join workers cleanly. For repeated regular-file calls to `nl`, `cut`, `wc -l`, `rg` and `grep`, the shell can reuse individual block results only after comparing the actual bytes and relevant incoming state. Search retains one compiled query and reuses a reset Squid instance even when the pattern changes. A changed pattern, format or incoming line number invalidates affected results.

**Data retention** is limited to about 6 MiB of core block data plus 4 MiB of search blocks, including input and output fragments, in shell memory. Pipes are never memoized. To prevent file block retention, run `export SQUID_TOOLS_CACHE=0` before using the tools. Use a fresh shell to discard prior process memory. [Edit checks](tests/reuse.zsh) cover same-size rewrites with restored timestamps, changed flags, parallel large-file paths and fallback after a partial scan.

Run `make test`, `make test-modules` and `make test-bash` with Python 3, zsh, GNU bash, rustfmt, GNU coreutils, GNU `sed`, GNU `grep` and stock ripgrep on your path. The [core tests](tests/compare.py) include binary data, long lines and parallel large-file checks, the [search tests](tests/search.py) cover `rg` and `grep` across pipes, ignores, directory walks, multi-file parallel search, exit codes and large files, the [bash tests](tests/bash.bash) cover `BASH_ENV`, temporary env vars, forks and `enable -d` unloading, and the [compatibility suite](tests/compat.py) runs across standalone CLI, zsh and bash modes.

## Benchmarks

With the original names loaded in zsh, all nine tools beat stock across **103 of 103 workloads** in the [recorded run](benchmarks/SPEED.md). **76 of 103 reached 10×**, including all 50 small and medium file cases. These are ratios of median elapsed times measured with warm files and redirected output.

| Tool | Median speedup | Block cache disabled | Cases |
| --- | ---: | ---: | ---: |
| `rg` | 32.65× | 26.45× | 45 |
| `grep` | 15.04× | 11.99× | 30 |
| `sed` | 23.11× | 27.25× | 4 |
| `head` | 16.61× | 21.10× | 4 |
| `tail` | 14.88× | 19.74× | 4 |
| `cat` | 20.53× | 23.48× | 4 |
| `wc` | 14.81× | 17.02× | 4 |
| `nl` | 17.86× | 9.08× | 4 |
| `cut` | 12.42× | 14.43× | 4 |

Each tool's median gives equal weight to its cases. Disabling the block cache still yielded 103 wins and 64 cases above 10×. The two runs have independent stock timings, so differences include scheduling noise. Pipelines reached 2.85–3.91×, compiler-tree `rg` content searches reached 4.64–5.55×, and `grep -rn` on the compiler tree reached 12.98× (13.51× without reuse). Standalone executables won 56 of 103 cases and none reached 10×. Delegation is a separate control and can be slower than stock.

In the [direct comparison with the previous build](benchmarks/README.md#previous-build), parallel directory search cut `compiler.tree` by 60.2% (60.9% without reuse), `compiler.regex` by 61.2% (63.1% without reuse), and synthetic tree `rg` cases by 39.5–48.0%. Parallel large-file scans cut uncached `cut` by 67.2%, `wc -l` by 50.3%, `nl` by 49.5%, and large-file `rg` by a median 32.3% (up to 62.1%). Parallel `wc -l` and `cut` also beat the previous cached single-threaded build by 48.8% and 34.8%.

Run `make bench-modules` to produce `build/SPEED.md` and `build/speed.json`. The timer compares the installed originals with the nine named executables and the same names loaded as builtins. It also runs the builtins with block reuse disabled. `make bench` measures standalone executables. Neither benchmark reads command history.

## What would the builtins save in my sessions?

Across **4,478 Codex, Claude Code and Antigravity sessions**, the study counted **1,783,905 calls** to these nine tools. `sed` led with 447,997 calls, followed closely by `rg` (427,497). `tail` accounted for 15h 27m and `grep` for 8h 00m of the 35h 43m attributed to the nine tools, including time spent waiting.

![Calls and attributed time by tool. sed led with 447,997 calls and tail had the most attributed time.](benchmarks/history.svg)

The [study data](benchmarks/usage.json) counts each pipeline stage but assigns elapsed time to the first command. Of 763,817 shell calls across all tools, 346,259 had usable timings. Speeding up a filter cannot recover time spent waiting for input.

![Projected savings by tool for 60 kB files. The model estimates about 1,096,756 eligible calls across nine tools.](benchmarks/savings.svg)

The [usage model](benchmarks/README.md#alias-model) projects **11m 17s of cumulative command time saved** on 60 kB files (22m 58s on 3 MB files). Loading the modules once per session costs about 2.1s in total, leaving **11m 15s**. `rg`, `sed` and `head` account for most of the estimate. The model applies [measured time differences](benchmarks/SPEED.md#estimated-seconds-saved-with-builtins) to sampled command forms across all calls, including untimed calls. The two graphs cover different populations. Overlapping commands, file sizes, query repetition and shell lifetimes affect how much sooner a session finishes.
