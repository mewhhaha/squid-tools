# Squid Tools under the original command names

Each speedup divides the stock median by the candidate median. A value below 1× means the candidate was slower. Both runs check every command against the installed original. The no-reuse run disables the block cache and has its own stock reference. [Method](README.md) · [Raw samples](speed.json)

| Command | Wins | ≥10× | Median ratio | Wins without reuse | ≥10× without reuse | Median without reuse |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| rg | 45/45 | 30/45 | 23.96× | 45/45 | 30/45 | 22.37× |
| head | 4/4 | 3/4 | 17.33× | 4/4 | 3/4 | 20.35× |
| tail | 4/4 | 3/4 | 16.13× | 4/4 | 3/4 | 18.25× |
| cat | 4/4 | 3/4 | 20.38× | 4/4 | 3/4 | 22.32× |
| wc | 4/4 | 2/4 | 13.29× | 4/4 | 2/4 | 14.76× |
| nl | 4/4 | 3/4 | 18.08× | 4/4 | 1/4 | 6.40× |
| cut | 4/4 | 3/4 | 13.02× | 4/4 | 2/4 | 12.36× |
| All | 69/69 | 47/69 | 18.77× | 69/69 | 44/69 | 19.26× |

The median ratio gives each case for that tool equal weight. One control that delegates to stock ripgrep is shown separately. The timing harness rejects delegation in all other builtin cases.

| Workload | Executable wins | Executable ≥10× | Builtin wins | Builtin ≥10× |
| --- | ---: | ---: | ---: | ---: |
| small file | 10/15 | 0/15 | 15/15 | 15/15 |
| medium file | 10/15 | 0/15 | 15/15 | 15/15 |
| large file | 12/15 | 0/15 | 15/15 | 6/15 |
| Pipelines | 1/6 | 0/6 | 6/6 | 0/6 |
| Synthetic tree | 4/4 | 0/4 | 4/4 | 1/4 |
| Changing queries | 2/2 | 0/2 | 2/2 | 1/2 |
| Standard library | 9/9 | 0/9 | 9/9 | 9/9 |
| Compiler tree | 3/3 | 0/3 | 3/3 | 0/3 |
| Total excluding delegation | 51/69 | 0/69 | 69/69 | 47/69 |

## Estimated seconds saved with builtins

The [usage model](README.md#alias-model) assumes 4,478 sessions. It uses median paired differences, caps delegation savings at zero and holds pipe size fixed. Positive numbers mean savings. The estimate assumes serial commands. Repeated searches and machine load can inflate savings.

| Tool | small | medium | large | Medium without reuse |
| --- | ---: | ---: | ---: | ---: |
| rg | +208.9 | +238.2 | +439.5 | +244.5 |
| head | +128.8 | +130.6 | +128.6 | +159.9 |
| tail | +46.3 | +47.2 | +46.4 | +49.1 |
| cat | +49.0 | +36.1 | +31.5 | +37.5 |
| wc | +6.3 | +6.6 | +6.3 | +6.2 |
| nl | +14.5 | +20.3 | +144.2 | +17.3 |
| cut | +31.4 | +31.4 | +31.4 | +27.9 |
| All seven | +485.2 | +510.3 | +827.9 | +542.5 |

Loading the modules took a median 674 µs per shell (3.0 seconds if loaded once per session). Shell startup itself is excluded.

## Median wall times in microseconds

Stock and executable columns run fresh processes. The builtin uses the identical command name, arguments and redirections in a persistent zsh. The final column is the ratio of the two medians from a separate run with block reuse disabled.

| Case | Rounds | stock | executable | builtin | Stock / executable | Stock / builtin | Stock / builtin without reuse |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| rg.small.literal.0 | 40 | 1,977.6 | 1,360.3 | 40.5 | 1.45× | 48.79× | 38.27× |
| rg.small.literal.1 | 40 | 1,333.0 | 858.4 | 30.3 | 1.55× | 44.02× | 38.80× |
| rg.small.literal.2 | 40 | 1,503.5 | 912.4 | 34.3 | 1.65× | 43.79× | 48.35× |
| rg.small.alternation.0 | 40 | 1,392.8 | 872.9 | 33.0 | 1.60× | 42.18× | 34.86× |
| rg.small.alternation.1 | 40 | 1,753.8 | 1,045.2 | 37.2 | 1.68× | 47.15× | 41.77× |
| rg.small.alternation.2 | 40 | 1,276.6 | 860.2 | 31.6 | 1.48× | 40.41× | 36.46× |
| rg.small.regex.0 | 40 | 1,580.1 | 1,033.2 | 34.7 | 1.53× | 45.55× | 47.10× |
| rg.small.regex.1 | 40 | 1,463.3 | 920.9 | 32.9 | 1.59× | 44.47× | 45.15× |
| rg.small.regex.2 | 40 | 1,689.6 | 1,118.7 | 37.7 | 1.51× | 44.85× | 43.67× |
| head.small.file | 40 | 530.4 | 649.6 | 28.3 | 0.82× | 18.77× | 21.57× |
| tail.small.file | 40 | 521.5 | 634.1 | 32.2 | 0.82× | 16.20× | 19.86× |
| wc.small.file | 40 | 765.3 | 661.8 | 27.9 | 1.16× | 27.44× | 27.98× |
| cat.small.file | 40 | 765.6 | 878.1 | 29.9 | 0.87× | 25.59× | 29.99× |
| cut.small.file | 40 | 601.9 | 697.0 | 30.4 | 0.86× | 19.80× | 20.50× |
| nl.small.file | 40 | 555.2 | 659.9 | 31.8 | 0.84× | 17.44× | 17.94× |
| rg.medium.literal.0 | 40 | 1,319.3 | 843.8 | 45.1 | 1.56× | 29.28× | 32.12× |
| rg.medium.literal.1 | 40 | 1,321.3 | 877.0 | 45.4 | 1.51× | 29.09× | 23.36× |
| rg.medium.literal.2 | 40 | 1,309.6 | 859.9 | 41.0 | 1.52× | 31.94× | 35.02× |
| rg.medium.alternation.0 | 40 | 1,587.3 | 949.9 | 49.5 | 1.67× | 32.08× | 18.59× |
| rg.medium.alternation.1 | 40 | 1,360.1 | 879.2 | 44.6 | 1.55× | 30.51× | 30.22× |
| rg.medium.alternation.2 | 40 | 1,972.2 | 1,241.4 | 61.6 | 1.59× | 32.00× | 18.39× |
| rg.medium.regex.0 | 40 | 2,171.8 | 1,418.1 | 58.4 | 1.53× | 37.18× | 42.14× |
| rg.medium.regex.1 | 40 | 1,781.7 | 1,257.9 | 60.2 | 1.42× | 29.60× | 22.33× |
| rg.medium.regex.2 | 40 | 1,702.0 | 1,063.9 | 52.8 | 1.60× | 32.23× | 34.14× |
| head.medium.file | 40 | 630.0 | 757.7 | 31.9 | 0.83× | 19.72× | 21.44× |
| tail.medium.file | 40 | 669.4 | 823.5 | 38.4 | 0.81× | 17.44× | 22.67× |
| wc.medium.file | 40 | 902.8 | 761.6 | 41.7 | 1.19× | 21.64× | 24.12× |
| cat.medium.file | 40 | 567.7 | 658.9 | 24.3 | 0.86× | 23.34× | 27.07× |
| cut.medium.file | 40 | 596.5 | 665.3 | 37.7 | 0.90× | 15.84× | 18.52× |
| nl.medium.file | 40 | 767.5 | 864.9 | 41.0 | 0.89× | 18.72× | 7.79× |
| rg.large.literal.0 | 12 | 2,013.6 | 1,415.8 | 256.2 | 1.42× | 7.86× | 4.25× |
| rg.large.literal.1 | 12 | 2,688.8 | 1,882.3 | 388.7 | 1.43× | 6.92× | 4.19× |
| rg.large.literal.2 | 12 | 2,135.0 | 1,646.9 | 344.2 | 1.30× | 6.20× | 6.55× |
| rg.large.alternation.0 | 12 | 2,916.0 | 2,068.2 | 338.4 | 1.41× | 8.62× | 3.17× |
| rg.large.alternation.1 | 12 | 1,746.7 | 1,571.3 | 228.9 | 1.11× | 7.63× | 8.64× |
| rg.large.alternation.2 | 12 | 7,215.5 | 6,239.5 | 906.9 | 1.16× | 7.96× | 2.61× |
| rg.large.regex.0 | 12 | 2,741.9 | 2,276.7 | 474.0 | 1.20× | 5.78× | 6.92× |
| rg.large.regex.1 | 12 | 3,355.6 | 2,248.6 | 326.2 | 1.49× | 10.29× | 2.92× |
| rg.large.regex.2 | 12 | 3,732.3 | 3,685.5 | 386.2 | 1.01× | 9.66× | 5.67× |
| head.large.file | 12 | 520.6 | 645.5 | 32.8 | 0.81× | 15.88× | 19.26× |
| tail.large.file | 12 | 541.8 | 634.4 | 33.7 | 0.85× | 16.06× | 16.64× |
| wc.large.file | 12 | 898.8 | 893.7 | 181.7 | 1.01× | 4.95× | 5.39× |
| cat.large.file | 12 | 502.5 | 605.1 | 28.8 | 0.83× | 17.42× | 17.57× |
| cut.large.file | 12 | 1,591.2 | 918.6 | 155.9 | 1.73× | 10.20× | 6.21× |
| nl.large.file | 12 | 5,404.0 | 1,832.8 | 176.5 | 2.95× | 30.61× | 5.01× |
| head.small.pipe | 40 | 677.0 | 782.5 | 245.8 | 0.87× | 2.75× | 2.88× |
| tail.small.pipe | 40 | 875.1 | 982.9 | 274.8 | 0.89× | 3.18× | 3.07× |
| wc.small.pipe | 40 | 1,009.8 | 886.7 | 255.3 | 1.14× | 3.95× | 3.87× |
| cat.small.pipe | 40 | 734.9 | 867.1 | 260.5 | 0.85× | 2.82× | 2.61× |
| cut.small.pipe | 40 | 775.7 | 891.4 | 281.7 | 0.87× | 2.75× | 2.91× |
| nl.small.pipe | 40 | 669.7 | 755.9 | 240.1 | 0.89× | 2.79× | 2.90× |
| rg.fallback | 120 | 1,307.6 | 1,855.5 | 1,377.2 | 0.70× | 0.95× | 0.97× |
| rg.tree | 40 | 7,018.0 | 2,991.9 | 1,704.0 | 2.35× | 4.12× | 4.08× |
| rg.files | 40 | 7,059.2 | 1,873.3 | 536.9 | 3.77× | 13.15× | 13.31× |
| rg.count | 40 | 6,127.1 | 3,006.9 | 1,599.3 | 2.04× | 3.83× | 3.96× |
| rg.list | 40 | 6,875.4 | 2,951.6 | 1,620.3 | 2.33× | 4.24× | 4.07× |
| rg.changing.literal | 40 | 1,531.5 | 1,023.4 | 84.4 | 1.50× | 18.15× | 34.81× |
| rg.changing.regex | 40 | 1,661.7 | 1,250.3 | 196.2 | 1.33× | 8.47× | 10.29× |
| rg.project.literal.0 | 40 | 1,443.4 | 910.2 | 42.7 | 1.59× | 33.82× | 35.15× |
| rg.project.alternation.0 | 40 | 1,416.7 | 881.1 | 37.4 | 1.61× | 37.85× | 33.40× |
| rg.project.regex.0 | 40 | 1,880.0 | 1,197.5 | 46.1 | 1.57× | 40.75× | 37.52× |
| rg.project.literal.1 | 40 | 1,322.9 | 871.9 | 56.4 | 1.52× | 23.46× | 25.31× |
| rg.project.alternation.1 | 40 | 1,382.5 | 894.3 | 57.7 | 1.55× | 23.96× | 22.37× |
| rg.project.regex.1 | 40 | 1,464.5 | 1,004.0 | 60.9 | 1.46× | 24.04× | 28.49× |
| rg.project.literal.2 | 40 | 1,427.9 | 971.7 | 69.1 | 1.47× | 20.65× | 23.12× |
| rg.project.alternation.2 | 40 | 1,430.5 | 917.7 | 66.6 | 1.56× | 21.47× | 21.57× |
| rg.project.regex.2 | 40 | 1,640.0 | 1,154.9 | 69.0 | 1.42× | 23.76× | 18.03× |
| compiler.tree | 40 | 7,468.9 | 4,682.3 | 3,270.5 | 1.60× | 2.28× | 2.23× |
| compiler.glob | 40 | 6,575.7 | 1,897.2 | 769.4 | 3.47× | 8.55× | 8.65× |
| compiler.regex | 40 | 9,576.0 | 6,671.1 | 4,497.1 | 1.44× | 2.13× | 2.14× |

AMD Ryzen 7 7800X3D 8-Core Processor · Linux-7.3.8-1-cachyos-x86_64-with-glibc2.44

squid 0.15.0 (wtime 0.1.17) · ripgrep 16.0.0 (rev 669cb4c755) · wc (GNU coreutils) 9.12 · zsh 5.9.2 (x86_64-pc-linux-gnu) · rustc 1.96.0-nightly (3645249d7 2026-03-16) · clang version 23.1.5

One-minute system load went from 18.1 to 18.1. Scheduling delays affect fresh processes especially strongly. Rerun on the target machine.

Squid project revision `6b73811c14d6cafc5bd7d55c182eef4ba1bb22d9`.
