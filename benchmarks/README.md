# Measuring Squid Tools

[Builtin results](SPEED.md) · [Timings](speed.json) · [CPU samples](cpu.json) · [Aggregate call counts](usage.json)

## Reproduce the builtin comparison

From the repository root, keep GNU coreutils and ripgrep on your path. See the [build requirements](../README.md#run-inside-zsh).

```sh
make test test-modules
make bench-modules
python3 -B benchmarks/cpu.py
zsh -f benchmarks/pipelines.zsh > build/pipelines.csv
```

The default run produces `build/speed.json` and `build/SPEED.md`. It compares stock tools, the current executables and the zsh builtins. The recorded run also used a clean [Squid source tree](https://github.com/mewhhaha/squid-lang/tree/6b73811c14d6cafc5bd7d55c182eef4ba1bb22d9) and the executables from [4b79b7c](https://github.com/mewhhaha/squid-tools/tree/4b79b7c) in `build/base`. Their hashes match the [earlier run](results.json). Both extra arguments are optional.

```sh
make bench-modules BENCH_ARGS='--rounds 40 --project ../squid-lang --baseline build/base'
```

The driver checks stdout and exit status against stock before timing, sorting lines for unordered directory results. Each case rotates command order within one persistent `zsh -f` shell. It discards four warm-up rounds. The main run uses 40 rounds, 12 for large files and 120 for delegation. The timer includes redirection to `/dev/null`. File data is warm in the OS cache. The builtin column includes the shell function for single-file searches. Other builtin cases call `sq-*` directly. Both executable columns use direct calls throughout. The module load is measured separately in fresh shells.

Ordinary searches repeat one query. Two additional cases alternate `open_line` with `header` and `^io .*input` with `^func .*header`, forcing the last-query cache to miss. Every invocation rereads the input. The denominator of 69 includes the original 55 workloads, the two changing queries, nine standard library searches and three compiler tree searches. One additional control times the optional function delegating `-F` to stock ripgrep.

## CPU cross-check

System load varied during the wall-time run, which can exaggerate the benefit of avoiding a process launch. [The CPU check](cpu.py) uses child resource usage to measure combined user and system CPU time for the shell and its children. Each side pays for a fresh shell and module setup once per batch of 64 calls. The table shows medians of four batch averages per side, in microseconds per command, using the 59,872-byte file. It also includes a startup control and one small pipe.

| Command | Stock CPU | Builtin CPU | Ratio |
| --- | ---: | ---: | ---: |
| External vs builtin `true` | 722.6 | 47.7 | 15.2× |
| `head -n 40` | 745.8 | 61.6 | 12.1× |
| `tail -n 40` | 739.0 | 52.7 | 14.0× |
| `wc -l` | 1036.7 | 65.8 | 15.8× |
| `cat` | 711.5 | 53.6 | 13.3× |
| `cut -c 1-80` | 824.1 | 69.1 | 11.9× |
| `nl -ba` | 904.4 | 93.7 | 9.7× |
| `rg` literal | 1647.0 | 100.9 | 16.3× |
| `rg` alternation | 1765.7 | 131.1 | 13.5× |
| `rg` regex | 1900.7 | 130.2 | 14.6× |
| `print … \| head -n 40` | 926.5 | 385.7 | 2.4× |

## Search pipelines

The [pipeline check](pipelines.zsh) compares output for four ways to answer each query, then rotates their order over 40 rounds after four warm-ups. It searches the 59,872-byte fixture for `return`. The [raw samples](pipelines.csv) use microseconds. These examples are outside the 69-case score and the savings model.

| Query | Stock pipe | Builtin pipe | Stock single command | Builtin single command |
| --- | ---: | ---: | ---: | ---: |
| First 40 matches | 2411.5 | 691.9 | 2229.7 | 81.9 |
| Count matches | 1875.2 | 503.9 | 1698.4 | 81.3 |

Using builtins on both sides still requires zsh to fork a producer. Asking search for the result directly with `-m 40` or `-c` avoids the pipe. Compared with stock ripgrep using those same options the builtins were 27.2× and 20.9× faster. These substitutions assume one plain-text file with matches. They can change exit status, output for zero matches, and the scope of counts or limits on multiple files.

## Remaining limits

The lower-effort improvement was to copy whole spans and avoid unnecessary per-byte work. On the large file, the new standalone `nl` took 9.8 ms versus 46.1 ms for the previous executable. Standalone `cut` took 6.3 ms versus 17.9 ms. These timings include scheduler delays. The larger change was to share the hosts with native zsh modules, which removes startup costs at the expense of a version-specific build and less process isolation.

More work on a filter alone cannot remove the upstream process in a shell pipeline. Combining operations is cheap when search already supports them. General pipeline fusion would need a new interface and rules for errors and partial reads. A persistent index could reduce repeated directory reads, with extra memory, file tracking and invalidation costs. Neither benefit is assumed in the results.

## Earlier standalone comparison

[Historical report](RESULTS.md) · [Timings](results.json) · [Source tree checks](project.json)

From the repository root, keep stock ripgrep and GNU coreutils on your path. Use Python 3, zsh and the build prerequisites in the [main README](../README.md).

```sh
make test
make bench
```

For the recorded run and optional real-source comparison, use a clean [Squid checkout](https://github.com/mewhhaha/squid-lang/tree/6b73811c14d6cafc5bd7d55c182eef4ba1bb22d9) alongside this repository.

```sh
python3 benchmarks/run.py --rounds 80
python3 -B benchmarks/project.py ../squid-lang
python3 -B benchmarks/fallback.py
python3 benchmarks/report.py build/results.json build/project.json build/aliases.svg build/fallback.json
```

## Measurements

Each case checks exit status and stdout first. Directory comparisons sort lines because stock ripgrep walks files concurrently. The timer alternates stock-first and candidate-first in a persistent `zsh -f` process. Each timed command starts a fresh process, with output redirected to `/dev/null` and input in the filesystem cache. Four pairs warm each case. The largest inputs use one quarter of the rounds and the fallback control uses three times the rounds. The recorded run adds ten 200-pair blocks of the same fallback command because the initial control had high variance. All 2,240 pairs contribute to the pooled estimate. The machine was shared and busy. Compare paired changes within a row, not absolute times across rows.

[The driver](run.py) repeats the [fixed source fixture](fixtures/source.sq) 1, 16 and 512 times. Pipe cases use a zsh builtin producer writing the small fixture. Utility cases use `head -n 40`, `tail -n 40`, `wc -l`, `cat`, `nl -ba` and `cut -c 1-80`. Search cases use three queries per class, including misses. The synthetic tree has 256 files, one in 16 with an extra matching line. [The project check](project.py) uses `std/io.sq`, `std/regex.sq`, `std/bytes.sq` and the complete `compiler-goose/src` tree.

## Alias model

We start with 4,478 sessions in the private agent-cli-stats snapshot at `1e671b3`. Timings in that snapshot include pipeline and wrapper costs. Only invocation counts enter this model. The checked-in aggregate is sufficient to rerun the report without access to any agent history.

The optional [usage sampler](usage.py) classifies every fortieth Codex database row by row ID, plus the available Claude Code and Antigravity histories. The histories continued growing after the count snapshot. The sampler reads local histories only when explicitly run with a path to the private statistics checkout. It never executes a past command. We retain counts by tool, agent and argument shape. We exclude redirects, variable expansion and ambiguous argument lists from substitutions. This is a shell parsing heuristic. We cannot recover the actual file size, terminal, environment, or input stream from those counts.

For each agent and tool, multiply the recorded total by the fraction of sampled calls in each recognized group. Multiply those estimates by the median paired difference for the benchmark representing that group and sum. Each search class weights its three queries equally. The three size scenarios vary the files and hold pipes fixed. The project scenario substitutes the real standard library queries. All eligible searches are represented by numbered searches. The directory runs are standalone comparisons.

The zsh function is measured on single-file searches. Other `rg` calls use a measured `-F` fallback as a proxy for dispatch overhead. For the six coreutils we model directly invoking the selected binaries or prefixed builtins with compatible arguments. This assumes a shell that picks the right implementation for free. No permanent aliases are installed. Summed process time can overstate human waiting time when commands overlap, run in pipelines or execute in the background. A shell that never loads the function sees no savings.
