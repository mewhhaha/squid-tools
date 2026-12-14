# Squid Tools under the original command names

Each speedup divides the stock median by the candidate median. A value below 1× means the candidate was slower. Both runs check every command against the installed original. The no-reuse run disables the block cache and has its own stock reference. [Method](README.md) · [Raw samples](speed.json)

| Command | Wins | ≥10× | Median ratio | Wins without reuse | ≥10× without reuse | Median without reuse |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| rg | 45/45 | 31/45 | 29.65× | 45/45 | 29/45 | 20.84× |
| head | 4/4 | 3/4 | 14.08× | 4/4 | 3/4 | 17.75× |
| tail | 4/4 | 3/4 | 12.41× | 4/4 | 3/4 | 14.30× |
| cat | 4/4 | 3/4 | 17.80× | 4/4 | 3/4 | 21.13× |
| wc | 4/4 | 2/4 | 14.35× | 4/4 | 2/4 | 10.95× |
| nl | 4/4 | 3/4 | 18.48× | 4/4 | 1/4 | 6.43× |
| cut | 4/4 | 3/4 | 14.03× | 4/4 | 2/4 | 8.02× |
| All | 69/69 | 48/69 | 18.39× | 69/69 | 43/69 | 17.84× |

The median ratio gives each case for that tool equal weight. One control that delegates to stock ripgrep is shown separately. The timing harness rejects delegation in all other builtin cases.

| Workload | Executable wins | Executable ≥10× | Builtin wins | Builtin ≥10× |
| --- | ---: | ---: | ---: | ---: |
| small file | 10/15 | 0/15 | 15/15 | 15/15 |
| medium file | 10/15 | 0/15 | 15/15 | 15/15 |
| large file | 11/15 | 0/15 | 15/15 | 7/15 |
| Pipelines | 1/6 | 0/6 | 6/6 | 0/6 |
| Synthetic tree | 4/4 | 0/4 | 4/4 | 1/4 |
| Changing queries | 2/2 | 0/2 | 2/2 | 1/2 |
| Standard library | 9/9 | 0/9 | 9/9 | 9/9 |
| Compiler tree | 3/3 | 0/3 | 3/3 | 0/3 |
| Total excluding delegation | 50/69 | 0/69 | 69/69 | 48/69 |

## Estimated seconds saved with builtins

The [usage model](README.md#alias-model) assumes 4,478 sessions. It uses median paired differences, caps delegation savings at zero and holds pipe size fixed. Positive numbers mean savings. The estimate assumes serial commands. Repeated searches and machine load can inflate savings.

| Tool | small | medium | large | Medium without reuse |
| --- | ---: | ---: | ---: | ---: |
| rg | +190.9 | +194.7 | +414.5 | +184.2 |
| head | +170.9 | +169.7 | +170.0 | +128.9 |
| tail | +38.0 | +37.8 | +37.9 | +61.3 |
| cat | +30.7 | +31.5 | +34.3 | +33.5 |
| wc | +7.0 | +7.0 | +7.1 | +5.4 |
| nl | +14.2 | +17.6 | +162.8 | +16.5 |
| cut | +29.6 | +29.6 | +29.7 | +44.8 |
| All seven | +481.2 | +488.0 | +856.2 | +474.6 |

Loading the modules took a median 453 µs per shell (2.0 seconds if loaded once per session). Shell startup itself is excluded.

## Median wall times in microseconds

Stock and executable columns run fresh processes. The builtin uses the identical command name, arguments and redirections in a persistent zsh. The final column is the ratio of the two medians from a separate run with block reuse disabled.

| Case | Rounds | stock | executable | builtin | Stock / executable | Stock / builtin | Stock / builtin without reuse |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| rg.small.literal.0 | 40 | 1,239.9 | 802.3 | 30.6 | 1.55× | 40.47× | 36.06× |
| rg.small.literal.1 | 40 | 1,701.2 | 1,148.9 | 39.5 | 1.48× | 43.11× | 37.54× |
| rg.small.literal.2 | 40 | 1,303.0 | 837.9 | 31.2 | 1.55× | 41.72× | 43.87× |
| rg.small.alternation.0 | 40 | 1,287.5 | 816.3 | 31.7 | 1.58× | 40.60× | 36.80× |
| rg.small.alternation.1 | 40 | 1,684.1 | 1,168.5 | 39.6 | 1.44× | 42.55× | 48.40× |
| rg.small.alternation.2 | 40 | 1,237.3 | 782.5 | 30.5 | 1.58× | 40.54× | 35.02× |
| rg.small.regex.0 | 40 | 1,399.6 | 933.5 | 30.3 | 1.50× | 46.22× | 40.76× |
| rg.small.regex.1 | 40 | 1,346.9 | 830.4 | 30.3 | 1.62× | 44.48× | 32.79× |
| rg.small.regex.2 | 40 | 1,200.3 | 770.0 | 29.8 | 1.56× | 40.28× | 33.57× |
| head.small.file | 40 | 548.0 | 658.8 | 29.8 | 0.83× | 18.39× | 20.56× |
| tail.small.file | 40 | 508.5 | 634.2 | 32.5 | 0.80× | 15.63× | 18.25× |
| wc.small.file | 40 | 703.5 | 615.2 | 25.5 | 1.14× | 27.57× | 26.14× |
| cat.small.file | 40 | 484.2 | 577.9 | 23.8 | 0.84× | 20.31× | 23.65× |
| cut.small.file | 40 | 485.9 | 593.5 | 27.3 | 0.82× | 17.80× | 19.71× |
| nl.small.file | 40 | 528.3 | 632.9 | 29.8 | 0.83× | 17.73× | 18.04× |
| rg.medium.literal.0 | 40 | 1,422.4 | 958.9 | 43.2 | 1.48× | 32.96× | 22.88× |
| rg.medium.literal.1 | 40 | 1,252.2 | 848.1 | 41.7 | 1.48× | 30.01× | 19.72× |
| rg.medium.literal.2 | 40 | 1,245.5 | 829.2 | 41.5 | 1.50× | 30.02× | 33.44× |
| rg.medium.alternation.0 | 40 | 1,399.0 | 898.2 | 42.0 | 1.56× | 33.34× | 15.00× |
| rg.medium.alternation.1 | 40 | 1,367.2 | 870.2 | 38.9 | 1.57× | 35.18× | 27.85× |
| rg.medium.alternation.2 | 40 | 1,359.6 | 839.9 | 42.9 | 1.62× | 31.68× | 13.74× |
| rg.medium.regex.0 | 40 | 1,448.2 | 990.5 | 38.7 | 1.46× | 37.38× | 26.66× |
| rg.medium.regex.1 | 40 | 1,473.1 | 981.1 | 40.2 | 1.50× | 36.67× | 17.39× |
| rg.medium.regex.2 | 40 | 1,276.9 | 827.6 | 38.6 | 1.54× | 33.06× | 24.89× |
| head.medium.file | 40 | 503.8 | 627.6 | 35.8 | 0.80× | 14.09× | 17.84× |
| tail.medium.file | 40 | 497.3 | 616.9 | 38.9 | 0.81× | 12.80× | 14.49× |
| wc.medium.file | 40 | 697.6 | 626.1 | 30.9 | 1.11× | 22.59× | 18.10× |
| cat.medium.file | 40 | 499.6 | 598.7 | 22.1 | 0.83× | 22.65× | 24.20× |
| cut.medium.file | 40 | 548.0 | 664.9 | 34.8 | 0.82× | 15.74× | 10.53× |
| nl.medium.file | 40 | 658.2 | 695.1 | 34.2 | 0.95× | 19.24× | 8.40× |
| rg.large.literal.0 | 12 | 1,685.3 | 1,388.7 | 184.4 | 1.21× | 9.14× | 3.17× |
| rg.large.literal.1 | 12 | 2,154.0 | 1,785.5 | 282.0 | 1.21× | 7.64× | 2.23× |
| rg.large.literal.2 | 12 | 1,368.8 | 1,144.4 | 146.4 | 1.20× | 9.35× | 4.64× |
| rg.large.alternation.0 | 12 | 2,873.2 | 2,412.1 | 358.2 | 1.19× | 8.02× | 1.92× |
| rg.large.alternation.1 | 12 | 1,466.4 | 1,178.7 | 183.7 | 1.24× | 7.98× | 3.91× |
| rg.large.alternation.2 | 12 | 3,306.0 | 2,650.4 | 345.6 | 1.25× | 9.57× | 2.23× |
| rg.large.regex.0 | 12 | 1,843.2 | 1,611.6 | 246.0 | 1.14× | 7.49× | 2.80× |
| rg.large.regex.1 | 12 | 2,793.9 | 2,516.4 | 278.8 | 1.11× | 10.02× | 1.97× |
| rg.large.regex.2 | 12 | 5,842.9 | 5,339.5 | 247.8 | 1.09× | 23.58× | 2.34× |
| head.large.file | 12 | 508.4 | 612.7 | 36.1 | 0.83× | 14.08× | 17.67× |
| tail.large.file | 12 | 505.6 | 663.3 | 42.1 | 0.76× | 12.01× | 14.12× |
| wc.large.file | 12 | 864.4 | 988.7 | 141.6 | 0.87× | 6.10× | 3.45× |
| cat.large.file | 12 | 552.1 | 587.9 | 36.1 | 0.94× | 15.28× | 18.61× |
| cut.large.file | 12 | 2,831.6 | 1,508.8 | 229.7 | 1.88× | 12.33× | 5.50× |
| nl.large.file | 12 | 6,109.1 | 1,880.4 | 273.3 | 3.25× | 22.35× | 4.46× |
| head.small.pipe | 40 | 891.9 | 1,035.0 | 286.3 | 0.86× | 3.11× | 2.90× |
| tail.small.pipe | 40 | 698.4 | 811.2 | 261.1 | 0.86× | 2.68× | 3.15× |
| wc.small.pipe | 40 | 1,302.5 | 1,092.1 | 345.5 | 1.19× | 3.77× | 3.79× |
| cat.small.pipe | 40 | 652.6 | 748.3 | 228.6 | 0.87× | 2.85× | 2.96× |
| cut.small.pipe | 40 | 753.6 | 778.6 | 263.3 | 0.97× | 2.86× | 3.13× |
| nl.small.pipe | 40 | 1,075.4 | 1,227.1 | 356.1 | 0.88× | 3.02× | 3.01× |
| rg.fallback | 120 | 1,306.1 | 1,859.3 | 1,325.4 | 0.70× | 0.99× | 0.94× |
| rg.tree | 40 | 5,307.8 | 2,605.7 | 1,490.2 | 2.04× | 3.56× | 3.66× |
| rg.files | 40 | 5,355.1 | 1,527.9 | 437.7 | 3.50× | 12.23× | 12.59× |
| rg.count | 40 | 5,802.0 | 2,870.8 | 1,481.7 | 2.02× | 3.92× | 3.57× |
| rg.list | 40 | 5,793.9 | 2,723.9 | 1,450.5 | 2.13× | 3.99× | 3.88× |
| rg.changing.literal | 40 | 1,342.4 | 934.5 | 101.3 | 1.44× | 13.25× | 18.91× |
| rg.changing.regex | 40 | 1,511.1 | 1,082.9 | 192.2 | 1.40× | 7.86× | 9.78× |
| rg.project.literal.0 | 40 | 1,326.4 | 854.4 | 33.5 | 1.55× | 39.60× | 40.29× |
| rg.project.alternation.0 | 40 | 1,407.4 | 869.0 | 34.8 | 1.62× | 40.43× | 35.58× |
| rg.project.regex.0 | 40 | 1,576.9 | 1,010.8 | 32.5 | 1.56× | 48.45× | 39.31× |
| rg.project.literal.1 | 40 | 1,303.4 | 880.0 | 44.6 | 1.48× | 29.24× | 29.46× |
| rg.project.alternation.1 | 40 | 1,537.9 | 976.0 | 52.2 | 1.58× | 29.45× | 36.44× |
| rg.project.regex.1 | 40 | 1,434.9 | 968.2 | 48.4 | 1.48× | 29.65× | 25.35× |
| rg.project.literal.2 | 40 | 1,404.3 | 951.5 | 54.2 | 1.48× | 25.89× | 26.31× |
| rg.project.alternation.2 | 40 | 2,190.5 | 1,251.3 | 57.0 | 1.75× | 38.44× | 20.84× |
| rg.project.regex.2 | 40 | 1,566.4 | 1,096.2 | 55.7 | 1.43× | 28.14× | 24.36× |
| compiler.tree | 40 | 7,549.9 | 5,256.3 | 4,182.3 | 1.44× | 1.81× | 1.80× |
| compiler.glob | 40 | 5,499.7 | 1,750.8 | 651.8 | 3.14× | 8.44× | 9.25× |
| compiler.regex | 40 | 5,851.5 | 5,113.0 | 3,854.2 | 1.14× | 1.52× | 1.49× |

AMD Ryzen 7 7800X3D 8-Core Processor · Linux-7.3.8-1-cachyos-x86_64-with-glibc2.44

squid 0.15.0 (wtime 0.1.17) · ripgrep 16.0.0 (rev 669cb4c755) · wc (GNU coreutils) 9.12 · zsh 5.9.2 (x86_64-pc-linux-gnu) · rustc 1.96.0-nightly (3645249d7 2026-03-16) · clang version 23.1.5

One-minute system load went from 12.5 to 13.3. Scheduling delays affect fresh processes especially strongly. Rerun on the target machine.

Squid project revision `6b73811c14d6cafc5bd7d55c182eef4ba1bb22d9`.
