# Measuring Squid Tools

[Builtin results](SPEED.md) · [Timings](speed.json) · [CPU samples](cpu.json) · [Aggregate call counts](usage.json)

## Reproduce the builtin comparison

From the repository root, keep GNU coreutils, GNU `sed`, GNU `grep` and ripgrep on your path. See the [build requirements](../README.md#build-requirements).

```sh
make test test-modules
make bench-modules
python3 -B benchmarks/cpu.py
zsh -f benchmarks/pipelines.zsh > build/pipelines.csv
```

The default run produces `build/speed.json` and `build/SPEED.md`. The [recorded implementation](https://github.com/mewhhaha/squid-tools/tree/50561b6) also used a clean [Squid source tree](https://github.com/mewhhaha/squid-lang/tree/6b73811c14d6cafc5bd7d55c182eef4ba1bb22d9) for 13 project cases.

```sh
make bench-modules BENCH_ARGS='--rounds 40 --project ../squid-lang'
```

The driver compares stdout and exit status before timing, sorting lines for unordered directory results. Each case rotates command order within one persistent `zsh -f` shell. It discards four warm-up rounds. The main run uses 40 rounds, 12 for large files and 120 for delegation. The timer includes redirection to `/dev/null`. File data is warm in the OS cache. The module load is measured separately in fresh shells.

The main series compares the absolute path to the installed original, the named executable under `build/` and the original command name after loading [aliases.zsh](../aliases.zsh). The second series compares stock and the same builtin with `SQUID_TOOLS_CACHE=0` in another shell. This disables block reuse. Process state and the last compiled search pattern can still be reused. Each series has its own stock reference. Ratios across series can differ even for tools that never reuse blocks. Output is staged for compatible searches, and the timing script makes delegated builtin calls fail the run outside the explicit fallback control.

Ordinary searches repeat one query. Two more cases alternate `open_line` with `header` and `^io .*input` with `^func .*header`, forcing the last-query cache to miss. Every invocation rereads the input needed for the command. The denominator of 103 includes 88 synthetic workloads (`rg`, `grep`, `sed`, and six coreutils), two changing queries, nine standard library searches and four compiler tree searches. Two additional controls time `-C1` delegation to stock ripgrep and GNU grep.

[The driver](run.py) repeats the [fixed source fixture](fixtures/source.sq) 1, 16 and 512 times. Pipe cases use a zsh builtin producer writing the small fixture. Utility cases use `head -n 40`, `tail -n 40`, `wc -l`, `cat`, `nl -ba`, `cut -c 1-80` and `sed -n 1,40p`, plus `grep -v open_line` on pipes. Search cases use three queries per class, including misses. The synthetic tree has 256 files, one in 16 with an extra matching line. [The project check](project.py) uses `std/io.sq`, `std/regex.sq`, `std/bytes.sq` and the complete `compiler-goose/src` tree.

## Previous build

[Paired samples](revisions.json) compare [9fb6ead](https://github.com/mewhhaha/squid-tools/tree/9fb6ead) (the prior seven-tool single-threaded build) with [50561b6](https://github.com/mewhhaha/squid-tools/tree/50561b6) across all 69 shared workloads. The [driver](revisions.py) alternates two persistent zsh processes, one per build, reversing their order each round. It checks both against stock before timing, rejects delegation and excludes two warm-up batches. Each case has 12 batches of four calls per side. In the JSON, `1` enables block reuse and `0` disables it. Each pair is previous and current elapsed time in microseconds.

Small and medium single-file calls stayed essentially flat (overall median across all 69 cases was −0.7% with reuse and +0.0% without it), while every concurrent multi-file and uncached large-file workload accelerated sharply. The table shows selected medians in microseconds. Negative changes mean less time.

| Case | Reuse enabled | Change | Reuse disabled | Change |
| --- | ---: | ---: | ---: | ---: |
| `wc.large.file` | 100.5 → 51.5 | -48.8% | 105.0 → 52.2 | -50.3% |
| `cut.large.file` | 101.8 → 66.4 | -34.8% | 233.9 → 76.7 | -67.2% |
| `nl.large.file` | 116.2 → 99.7 | -14.2% | 908.5 → 458.8 | -49.5% |
| `rg.large.alternation.2` | 112.8 → 130.6 | +15.7% | 1,152.3 → 436.2 | -62.1% |
| `rg.large.regex.1` | 101.1 → 123.3 | +22.0% | 814.7 → 394.4 | -51.6% |
| `rg.tree` | 1,130.0 → 614.4 | -45.6% | 1,160.2 → 628.5 | -45.8% |
| `rg.count` | 1,080.8 → 653.5 | -39.5% | 1,180.0 → 619.6 | -47.5% |
| `rg.list` | 1,101.8 → 645.2 | -41.4% | 1,183.2 → 615.5 | -48.0% |
| `compiler.tree` | 1,875.2 → 747.1 | -60.2% | 1,918.5 → 750.9 | -60.9% |
| `compiler.regex` | 2,402.1 → 932.2 | -61.2% | 2,337.7 → 863.8 | -63.1% |
| `compiler.glob` | 489.8 → 476.4 | -2.7% | 452.3 → 461.1 | +1.9% |

For another comparison, point the driver at a directory containing the earlier `aliases.zsh`, `builtins.zsh` and `build/modules/*.so`. Run `python3 -B benchmarks/revisions.py /path/to/previous --project ../squid-lang` after building the current modules.

## CPU cross-check

System load varied during wall-time runs, which can exaggerate the benefit of avoiding a process launch. [The CPU check](cpu.py) uses child resource usage to measure combined user and system CPU time for the shell and its children. Each side pays for a fresh shell and module setup once per batch of 64 calls. The table shows medians of four batch averages per side, in microseconds per command, using the 59,872-byte file. It also includes a startup control and one small pipe.

| Command | Stock CPU | Builtin CPU | Ratio |
| --- | ---: | ---: | ---: |
| External vs builtin `true` | 459.3 | 24.1 | 19.1× |
| `head -n 40` | 512.3 | 35.0 | 14.6× |
| `tail -n 40` | 528.5 | 37.8 | 14.0× |
| `wc -l` | 678.2 | 34.5 | 19.6× |
| `cat` | 483.5 | 29.1 | 16.6× |
| `cut -c 1-80` | 546.9 | 36.3 | 15.1× |
| `nl -ba` | 650.6 | 38.8 | 16.8× |
| `sed -n 1,40p` | 601.7 | 31.1 | 19.4× |
| `rg` literal | 1487.0 | 37.1 | 40.1× |
| `rg` alternation | 1536.0 | 37.8 | 40.6× |
| `rg` regex | 1633.1 | 40.8 | 40.1× |
| `grep` literal | 626.9 | 40.6 | 15.4× |
| `grep` alternation | 638.6 | 39.3 | 16.2× |
| `grep` regex | 658.0 | 41.5 | 15.9× |
| `print … \| head -n 40` | 710.0 | 259.8 | 2.7× |

## Search pipelines

The [pipeline check](pipelines.zsh) compares output for four ways to answer each query, then rotates their order over 40 rounds after four warm-ups. It searches the 59,872-byte fixture for `return`. The [raw samples](pipelines.csv) use microseconds. These examples are outside the 103-case score and the savings model.

| Query | Stock pipe | Builtin pipe | Stock single command | Builtin single command |
| --- | ---: | ---: | ---: | ---: |
| First 40 matches | 1501.9 | 369.9 | 1485.8 | 61.9 |
| Count matches | 1592.4 | 363.8 | 1472.8 | 46.3 |

Using builtins on both sides still requires zsh to fork a producer. Asking search for the result directly with `-m 40` or `-c` avoids the pipe. Compared with stock ripgrep using those same options the builtins were 24.0× and 31.8× faster. These substitutions assume one plain-text file with matches. They can change exit status, output for zero matches, and the scope of counts or limits on multiple files.

## Remaining limits

Reusing verified blocks is a small change to the existing streaming path. It helps repeated `nl`, `cut` and search operations at a cost of about 10 MiB of retained data per shell at capacity. The cache always compares current bytes, which limits its speed on large files. It also checks the state entering each block. A same-size edit with the same timestamp therefore cannot reuse a stale result.

More work on a filter alone cannot remove the upstream process in a shell pipeline. Combining operations is cheap when search already supports them. General pipeline fusion would need a new interface and rules for errors and partial reads. A persistent index could reduce repeated directory reads, with extra memory, file tracking and invalidation costs. Neither benefit is assumed in the results.

## Earlier standalone comparison

[Historical report](RESULTS.md) · [Timings](results.json) · [Source tree checks](project.json)

These files describe the standalone version at [4b79b7c](https://github.com/mewhhaha/squid-tools/tree/4b79b7c/benchmarks). That version used a zsh function for selected searches, a `-F` control and 2,000 additional fallback pairs. Use the scripts from that revision for the historical experiment. `make bench` in the current revision measures the current named executables directly.

## Alias model

We start with 4,478 sessions in the private agent-cli-stats snapshot at `1e671b3`. The [history chart](history.svg) sums calls and attributed milliseconds per tool from [usage.json](usage.json). It counts every recognized pipeline stage. For calls to these nine tools as pipeline producers, the study attributed elapsed time to the first command, including pipeline and wrapper costs. For compound commands it split elapsed time across producers using their mean solo durations as weights where available. It excluded missing timings and durations over 30 minutes.

The [savings chart](savings.svg) uses the same calculation as [the timing report](SPEED.md#estimated-seconds-saved-with-builtins). It uses call counts and sampled arguments from the study, with timing differences from the benchmark. Estimated eligible counts exclude the fallback group. The figures round each total independently. To regenerate both charts from the committed aggregates without reading any histories, run `python3 -B benchmarks/charts.py` from the repository root.

The optional [usage sampler](usage.py) classifies every fortieth Codex database row by row ID, plus the available Claude Code and Antigravity histories. The histories continued growing after the count snapshot. The sampler reads local histories only when explicitly run with a path to the private statistics checkout. It never executes a past command. We retain counts by tool, agent and argument shape. We exclude redirects, variable expansion and ambiguous argument lists from substitutions. This is a shell parsing heuristic. We cannot recover the actual file size, terminal, environment, or input stream from those counts.

For each agent and tool, multiply the recorded total by the fraction of sampled calls in each recognized group. Multiply those estimates by the median paired difference for the benchmark representing that group and sum. Each search class weights its three queries equally. The three size scenarios vary the files and hold pipes fixed. All eligible searches are represented by numbered searches. The directory runs are standalone comparisons.

The current model applies measured single-file and pipe differences to recognized calls. Other `rg` and `grep` calls use their `-C1` fallbacks as proxies and never receive a positive saving. The model assigns zero change to unrecognized coreutils and `sed` calls, so it omits their fallback overhead. Directory runs stay separate. Summed command time overstates waiting time for overlapping commands. Different input sizes, shell settings, locales and machine load can all change the results.
