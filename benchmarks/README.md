# Measuring Squid Tools

[Builtin results](SPEED.md) · [Timings](speed.json) · [CPU samples](cpu.json) · [Aggregate call counts](usage.json)

## Reproduce the builtin comparison

From the repository root, keep GNU coreutils and ripgrep on your path. See the [build requirements](../README.md#build-requirements).

```sh
make test test-modules
make bench-modules
python3 -B benchmarks/cpu.py
zsh -f benchmarks/pipelines.zsh > build/pipelines.csv
```

The default run produces `build/speed.json` and `build/SPEED.md`. The [recorded implementation](https://github.com/mewhhaha/squid-tools/tree/c14a04b) also used a clean [Squid source tree](https://github.com/mewhhaha/squid-lang/tree/6b73811c14d6cafc5bd7d55c182eef4ba1bb22d9) for 12 project cases.

```sh
make bench-modules BENCH_ARGS='--rounds 40 --project ../squid-lang'
```

The driver compares stdout and exit status before timing, sorting lines for unordered directory results. Each case rotates command order within one persistent `zsh -f` shell. It discards four warm-up rounds. The main run uses 40 rounds, 12 for large files and 120 for delegation. The timer includes redirection to `/dev/null`. File data is warm in the OS cache. The module load is measured separately in fresh shells.

The main series compares the absolute path to the installed original, the named executable under `build/` and the original command name after loading [aliases.zsh](../aliases.zsh). The second series compares stock and the same builtin with `SQUID_TOOLS_CACHE=0` in another shell. This disables block reuse. Process state and the last compiled search pattern can still be reused. Each series has its own stock reference. Ratios across series can differ even for tools that never reuse blocks. Output is staged for compatible searches, and the timing script makes delegated builtin calls fail the run outside the explicit fallback control.

Ordinary searches repeat one query. Two more cases alternate `open_line` with `header` and `^io .*input` with `^func .*header`, forcing the last-query cache to miss. Every invocation rereads the input needed for the command. The denominator of 69 includes 55 synthetic workloads, two changing queries, nine standard library searches and three compiler tree searches. One additional control times the `-C1` fallback to stock ripgrep.

[The driver](run.py) repeats the [fixed source fixture](fixtures/source.sq) 1, 16 and 512 times. Pipe cases use a zsh builtin producer writing the small fixture. Utility cases use `head -n 40`, `tail -n 40`, `wc -l`, `cat`, `nl -ba` and `cut -c 1-80`. Search cases use three queries per class, including misses. The synthetic tree has 256 files, one in 16 with an extra matching line. [The project check](project.py) uses `std/io.sq`, `std/regex.sq`, `std/bytes.sq` and the complete `compiler-goose/src` tree.

## CPU cross-check

System load varied during the wall-time run, which can exaggerate the benefit of avoiding a process launch. [The CPU check](cpu.py) uses child resource usage to measure combined user and system CPU time for the shell and its children. Each side pays for a fresh shell and module setup once per batch of 64 calls. The table shows medians of four batch averages per side, in microseconds per command, using the 59,872-byte file. It also includes a startup control and one small pipe.

| Command | Stock CPU | Builtin CPU | Ratio |
| --- | ---: | ---: | ---: |
| External vs builtin `true` | 536.1 | 33.5 | 16.0× |
| `head -n 40` | 551.9 | 41.7 | 13.2× |
| `tail -n 40` | 556.0 | 44.8 | 12.4× |
| `wc -l` | 739.4 | 46.8 | 15.8× |
| `cat` | 568.9 | 46.4 | 12.2× |
| `cut -c 1-80` | 601.5 | 46.1 | 13.1× |
| `nl -ba` | 880.1 | 52.3 | 16.8× |
| `rg` literal | 1403.1 | 49.7 | 28.2× |
| `rg` alternation | 1480.5 | 47.1 | 31.4× |
| `rg` regex | 1540.5 | 56.2 | 27.4× |
| `print … \| head -n 40` | 739.1 | 271.9 | 2.7× |

## Search pipelines

The [pipeline check](pipelines.zsh) compares output for four ways to answer each query, then rotates their order over 40 rounds after four warm-ups. It searches the 59,872-byte fixture for `return`. The [raw samples](pipelines.csv) use microseconds. These examples are outside the 69-case score and the savings model.

| Query | Stock pipe | Builtin pipe | Stock single command | Builtin single command |
| --- | ---: | ---: | ---: | ---: |
| First 40 matches | 1317.2 | 403.7 | 1294.5 | 54.0 |
| Count matches | 1392.3 | 383.0 | 1260.1 | 42.7 |

Using builtins on both sides still requires zsh to fork a producer. Asking search for the result directly with `-m 40` or `-c` avoids the pipe. Compared with stock ripgrep using those same options the builtins were 24.0× and 29.5× faster. These substitutions assume one plain-text file with matches. They can change exit status, output for zero matches, and the scope of counts or limits on multiple files.

## Remaining limits

Reusing verified blocks is a small change to the existing streaming path. It helps repeated `nl`, `cut` and search operations at a cost of about 10 MiB of retained data per shell at capacity. The cache always compares current bytes, which limits its speed on large files. It also checks the state entering each block. A same-size edit with the same timestamp therefore cannot reuse a stale result.

More work on a filter alone cannot remove the upstream process in a shell pipeline. Combining operations is cheap when search already supports them. General pipeline fusion would need a new interface and rules for errors and partial reads. A persistent index could reduce repeated directory reads, with extra memory, file tracking and invalidation costs. Neither benefit is assumed in the results.

## Earlier standalone comparison

[Historical report](RESULTS.md) · [Timings](results.json) · [Source tree checks](project.json)

These files describe the standalone version at [4b79b7c](https://github.com/mewhhaha/squid-tools/tree/4b79b7c/benchmarks). That version used a zsh function for selected searches, a `-F` control and 2,000 additional fallback pairs. Use the scripts from that revision for the historical experiment. `make bench` in the current revision measures the current named executables directly.

## Alias model

We start with 4,478 sessions in the private agent-cli-stats snapshot at `1e671b3`. The [history chart](history.svg) sums calls and attributed milliseconds per tool from [usage.json](usage.json). It counts every recognized pipeline stage. For 309,104 calls to these seven tools as pipeline producers, the study attributed elapsed time to the first command, including pipeline and wrapper costs. For compound commands it split elapsed time across producers using their mean solo durations as weights where available. It excluded missing timings and durations over 30 minutes.

The [savings chart](savings.svg) uses the same calculation as [the timing report](SPEED.md#estimated-seconds-saved-with-builtins). It uses call counts and sampled arguments from the study, with timing differences from the benchmark. Estimated eligible counts exclude the fallback group. The figures round each total independently. To regenerate both charts from the committed aggregates without reading any histories, run `python3 -B benchmarks/charts.py` from the repository root.

The optional [usage sampler](usage.py) classifies every fortieth Codex database row by row ID, plus the available Claude Code and Antigravity histories. The histories continued growing after the count snapshot. The sampler reads local histories only when explicitly run with a path to the private statistics checkout. It never executes a past command. We retain counts by tool, agent and argument shape. We exclude redirects, variable expansion and ambiguous argument lists from substitutions. This is a shell parsing heuristic. We cannot recover the actual file size, terminal, environment, or input stream from those counts.

For each agent and tool, multiply the recorded total by the fraction of sampled calls in each recognized group. Multiply those estimates by the median paired difference for the benchmark representing that group and sum. Each search class weights its three queries equally. The three size scenarios vary the files and hold pipes fixed. All eligible searches are represented by numbered searches. The directory runs are standalone comparisons.

The current model applies measured single-file and pipe differences to recognized calls. Other `rg` calls use the `-C1` fallback as a proxy and never receive a positive saving. The model assigns zero change to unrecognized coreutils calls, so it omits their fallback overhead. Directory runs stay separate. Summed command time overstates waiting time for overlapping commands. Different input sizes, shell settings, locales and machine load can all change the results.
