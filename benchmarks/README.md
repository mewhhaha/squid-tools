# Measuring Squid Tools

[Results](RESULTS.md) · [Timings](results.json) · [Source tree checks](project.json) · [Aggregate call counts](usage.json)

## Reproduce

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

[The driver](run.py) repeats `src/tools.sq` 1, 16 and 512 times. Pipe cases use a zsh builtin producer writing the small fixture. Utility cases use `head -n 40`, `tail -n 40`, `wc -l`, `cat`, `nl -ba` and `cut -c 1-80`. Search cases use three queries per class, including misses. The synthetic tree has 256 files, one in 16 with an extra matching line. [The project check](project.py) uses `std/io.sq`, `std/regex.sq`, `std/bytes.sq` and the complete `compiler-goose/src` tree.

## Alias model

We start with 4,478 sessions in the private agent-cli-stats snapshot at `1e671b3`. Timings in that snapshot include pipeline and wrapper costs. Only invocation counts enter this model. The checked-in aggregate is sufficient to rerun the report without access to any agent history.

The optional [usage sampler](usage.py) classifies every fortieth Codex database row by row ID, plus the available Claude Code and Antigravity histories. The histories continued growing after the count snapshot. The sampler reads local histories only when explicitly run with a path to the private statistics checkout. It never executes a past command. We retain counts by tool, agent and argument shape. We exclude redirects, variable expansion and ambiguous argument lists from substitutions. This is a shell parsing heuristic. We cannot recover the actual file size, terminal, environment, or input stream from those counts.

For each agent and tool, multiply the recorded total by the fraction of sampled calls in each recognized group. Multiply those estimates by the median paired difference for the benchmark representing that group and sum. Each search class weights its three queries equally. The three size scenarios vary the files and hold pipes fixed. The project scenario substitutes the real standard library queries. All eligible searches are represented by numbered searches. The directory runs are standalone comparisons.

The zsh function is measured on single-file searches. Other `rg` calls use a measured `-F` fallback as a proxy for dispatch overhead. For the six coreutils we model directly invoking the selected binaries with compatible arguments. This assumes a shell that picks the right implementation for free. No permanent aliases are installed. Summed process time can overstate human waiting time when commands overlap, run in pipelines or execute in the background. A shell that never loads the function sees no savings.
