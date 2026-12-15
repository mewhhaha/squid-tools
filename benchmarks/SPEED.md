# Squid Tools under the original command names

Each speedup divides the stock median by the candidate median. A value below 1× means the candidate was slower. Both runs check every command against the installed original. The no-reuse run disables the block cache and has its own stock reference. [Method](README.md) · [Raw samples](speed.json)

| Command | Wins | ≥10× | Median ratio | Wins without reuse | ≥10× without reuse | Median without reuse |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| rg | 45/45 | 34/45 | 32.65× | 45/45 | 29/45 | 26.45× |
| grep | 30/30 | 21/30 | 15.04× | 30/30 | 16/30 | 11.99× |
| sed | 4/4 | 3/4 | 23.11× | 4/4 | 3/4 | 27.25× |
| head | 4/4 | 3/4 | 16.61× | 4/4 | 3/4 | 21.10× |
| tail | 4/4 | 3/4 | 14.88× | 4/4 | 3/4 | 19.74× |
| cat | 4/4 | 3/4 | 20.53× | 4/4 | 3/4 | 23.48× |
| wc | 4/4 | 3/4 | 14.81× | 4/4 | 3/4 | 17.02× |
| nl | 4/4 | 3/4 | 17.86× | 4/4 | 1/4 | 9.08× |
| cut | 4/4 | 3/4 | 12.42× | 4/4 | 3/4 | 14.43× |
| All | 103/103 | 76/103 | 16.70× | 103/103 | 64/103 | 18.50× |

The median ratio gives each case for that tool equal weight. Delegation controls are shown separately. The timing harness rejects delegation in all other builtin cases.

| Workload | Executable wins | Executable ≥10× | Builtin wins | Builtin ≥10× |
| --- | ---: | ---: | ---: | ---: |
| small file | 10/25 | 0/25 | 25/25 | 25/25 |
| medium file | 11/25 | 0/25 | 25/25 | 25/25 |
| large file | 14/25 | 0/25 | 25/25 | 14/25 |
| Pipelines | 1/8 | 0/8 | 8/8 | 0/8 |
| Synthetic tree | 5/5 | 0/5 | 5/5 | 0/5 |
| Changing queries | 2/2 | 0/2 | 2/2 | 2/2 |
| Standard library | 9/9 | 0/9 | 9/9 | 9/9 |
| Compiler tree | 4/4 | 0/4 | 4/4 | 1/4 |
| Total excluding delegation | 56/103 | 0/103 | 103/103 | 76/103 |

## Estimated seconds saved with builtins

The [usage model](README.md#alias-model) assumes 4,478 sessions. It uses median paired differences, caps delegation savings at zero and holds pipe size fixed. Positive numbers mean savings. The estimate assumes serial commands. Repeated searches and machine load can inflate savings.

| Tool | small | medium | large | Medium without reuse |
| --- | ---: | ---: | ---: | ---: |
| rg | +214.3 | +222.6 | +294.5 | +227.2 |
| grep | +17.4 | +17.5 | +17.8 | +18.0 |
| sed | +196.7 | +203.9 | +714.6 | +199.9 |
| head | +116.2 | +116.1 | +115.8 | +109.3 |
| tail | +35.0 | +35.0 | +35.1 | +35.6 |
| cat | +29.7 | +31.5 | +30.1 | +31.6 |
| wc | +5.2 | +5.2 | +5.4 | +5.2 |
| nl | +13.6 | +18.0 | +138.3 | +16.8 |
| cut | +26.8 | +26.8 | +26.8 | +25.8 |
| All nine | +655.0 | +676.6 | +1,378.3 | +669.3 |

Loading the modules took a median 463 µs per shell (2.1 seconds if loaded once per session). Shell startup itself is excluded.

## Median wall times in microseconds

Stock and executable columns run fresh processes. The builtin uses the identical command name, arguments and redirections in a persistent zsh. The final column is the ratio of the two medians from a separate run with block reuse disabled.

| Case | Rounds | stock | executable | builtin | Stock / executable | Stock / builtin | Stock / builtin without reuse |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| rg.small.literal.0 | 40 | 1,437.7 | 811.1 | 29.4 | 1.77× | 48.83× | 46.08× |
| grep.small.literal.0 | 40 | 602.2 | 747.1 | 30.6 | 0.81× | 19.66× | 19.36× |
| rg.small.literal.1 | 40 | 1,427.2 | 782.8 | 29.3 | 1.82× | 48.67× | 44.35× |
| grep.small.literal.1 | 40 | 624.7 | 788.2 | 30.6 | 0.79× | 20.39× | 21.86× |
| rg.small.literal.2 | 40 | 1,336.6 | 819.7 | 29.2 | 1.63× | 45.76× | 55.83× |
| grep.small.literal.2 | 40 | 618.5 | 778.4 | 29.7 | 0.79× | 20.84× | 22.67× |
| rg.small.alternation.0 | 40 | 1,471.9 | 810.9 | 27.5 | 1.82× | 53.45× | 50.22× |
| grep.small.alternation.0 | 40 | 621.1 | 780.8 | 29.2 | 0.80× | 21.27× | 19.78× |
| rg.small.alternation.1 | 40 | 1,454.0 | 795.0 | 28.8 | 1.83× | 50.40× | 52.89× |
| grep.small.alternation.1 | 40 | 627.8 | 786.1 | 28.8 | 0.80× | 21.76× | 19.85× |
| rg.small.alternation.2 | 40 | 1,478.1 | 825.0 | 29.3 | 1.79× | 50.40× | 46.26× |
| grep.small.alternation.2 | 40 | 628.5 | 798.5 | 32.8 | 0.79× | 19.17× | 18.98× |
| rg.small.regex.0 | 40 | 1,617.3 | 1,019.8 | 31.1 | 1.59× | 51.98× | 58.28× |
| grep.small.regex.0 | 40 | 644.0 | 826.6 | 34.6 | 0.78× | 18.63× | 19.21× |
| rg.small.regex.1 | 40 | 1,549.8 | 910.9 | 33.7 | 1.70× | 45.94× | 48.43× |
| grep.small.regex.1 | 40 | 688.3 | 917.0 | 34.6 | 0.75× | 19.91× | 21.21× |
| rg.small.regex.2 | 40 | 1,390.3 | 809.1 | 28.8 | 1.72× | 48.19× | 55.77× |
| grep.small.regex.2 | 40 | 607.5 | 809.0 | 30.9 | 0.75× | 19.68× | 20.76× |
| head.small.file | 40 | 474.1 | 577.6 | 24.1 | 0.82× | 19.69× | 21.93× |
| tail.small.file | 40 | 487.3 | 572.2 | 29.4 | 0.85× | 16.55× | 19.42× |
| wc.small.file | 40 | 721.2 | 604.4 | 24.8 | 1.19× | 29.09× | 29.41× |
| cat.small.file | 40 | 469.7 | 534.4 | 19.8 | 0.88× | 23.73× | 26.39× |
| cut.small.file | 40 | 489.5 | 585.9 | 26.6 | 0.84× | 18.41× | 21.41× |
| nl.small.file | 40 | 512.0 | 609.5 | 27.2 | 0.84× | 18.84× | 18.46× |
| sed.small.file | 40 | 569.5 | 589.1 | 24.9 | 0.97× | 22.86× | 25.71× |
| rg.medium.literal.0 | 40 | 1,451.3 | 864.9 | 42.9 | 1.68× | 33.82× | 29.38× |
| grep.medium.literal.0 | 40 | 630.1 | 840.5 | 41.8 | 0.75× | 15.06× | 12.67× |
| rg.medium.literal.1 | 40 | 1,475.0 | 861.2 | 43.6 | 1.71× | 33.81× | 26.45× |
| grep.medium.literal.1 | 40 | 625.7 | 863.6 | 41.1 | 0.72× | 15.21× | 11.31× |
| rg.medium.literal.2 | 40 | 1,428.0 | 825.4 | 40.4 | 1.73× | 35.34× | 40.06× |
| grep.medium.literal.2 | 40 | 706.8 | 887.8 | 41.5 | 0.80× | 17.04× | 18.50× |
| rg.medium.alternation.0 | 40 | 1,436.0 | 890.7 | 45.7 | 1.61× | 31.45× | 20.09× |
| grep.medium.alternation.0 | 40 | 638.2 | 868.3 | 44.3 | 0.74× | 14.39× | 9.49× |
| rg.medium.alternation.1 | 40 | 1,525.3 | 844.6 | 41.6 | 1.81× | 36.66× | 38.62× |
| grep.medium.alternation.1 | 40 | 681.9 | 832.7 | 41.0 | 0.82× | 16.63× | 18.25× |
| rg.medium.alternation.2 | 40 | 1,576.4 | 933.3 | 48.3 | 1.69× | 32.65× | 18.41× |
| grep.medium.alternation.2 | 40 | 634.2 | 870.5 | 43.4 | 0.73× | 14.62× | 8.96× |
| rg.medium.regex.0 | 40 | 1,702.9 | 1,072.4 | 41.0 | 1.59× | 41.53× | 40.57× |
| grep.medium.regex.0 | 40 | 645.3 | 912.1 | 41.0 | 0.71× | 15.74× | 14.23× |
| rg.medium.regex.1 | 40 | 1,644.6 | 1,001.7 | 43.7 | 1.64× | 37.59× | 21.75× |
| grep.medium.regex.1 | 40 | 698.1 | 1,013.8 | 46.5 | 0.69× | 15.02× | 9.34× |
| rg.medium.regex.2 | 40 | 1,455.3 | 810.0 | 40.5 | 1.80× | 35.91× | 33.09× |
| grep.medium.regex.2 | 40 | 628.7 | 824.3 | 41.6 | 0.76× | 15.11× | 15.85× |
| head.medium.file | 40 | 480.4 | 557.1 | 29.1 | 0.86× | 16.52× | 21.56× |
| tail.medium.file | 40 | 481.5 | 600.7 | 32.7 | 0.80× | 14.74× | 20.68× |
| wc.medium.file | 40 | 697.3 | 633.1 | 36.4 | 1.10× | 19.18× | 22.53× |
| cat.medium.file | 40 | 502.7 | 615.0 | 23.6 | 0.82× | 21.30× | 26.39× |
| cut.medium.file | 40 | 565.9 | 621.1 | 38.1 | 0.91× | 14.83× | 15.59× |
| nl.medium.file | 40 | 680.4 | 768.5 | 40.3 | 0.89× | 16.89× | 9.51× |
| sed.medium.file | 40 | 593.3 | 560.4 | 25.4 | 1.06× | 23.37× | 28.79× |
| rg.large.literal.0 | 12 | 1,842.4 | 1,477.6 | 183.6 | 1.25× | 10.04× | 6.45× |
| grep.large.literal.0 | 12 | 691.3 | 1,439.1 | 179.9 | 0.48× | 3.84× | 2.94× |
| rg.large.literal.1 | 12 | 2,218.7 | 1,610.2 | 222.7 | 1.38× | 9.96× | 5.89× |
| grep.large.literal.1 | 12 | 711.8 | 1,518.1 | 198.7 | 0.47× | 3.58× | 1.98× |
| rg.large.literal.2 | 12 | 1,467.6 | 1,265.5 | 153.4 | 1.16× | 9.57× | 8.75× |
| grep.large.literal.2 | 12 | 1,437.4 | 1,254.6 | 140.2 | 1.15× | 10.25× | 8.02× |
| rg.large.alternation.0 | 12 | 2,506.5 | 1,742.5 | 240.7 | 1.44× | 10.41× | 4.92× |
| grep.large.alternation.0 | 12 | 667.3 | 1,713.9 | 208.6 | 0.39× | 3.20× | 1.52× |
| rg.large.alternation.1 | 12 | 1,663.4 | 1,220.9 | 155.2 | 1.36× | 10.72× | 8.34× |
| grep.large.alternation.1 | 12 | 1,692.5 | 1,322.0 | 154.3 | 1.28× | 10.97× | 8.98× |
| rg.large.alternation.2 | 12 | 2,744.7 | 1,849.4 | 282.8 | 1.48× | 9.71× | 4.98× |
| grep.large.alternation.2 | 12 | 720.3 | 1,782.8 | 267.0 | 0.40× | 2.70× | 1.59× |
| rg.large.regex.0 | 12 | 1,988.6 | 1,501.9 | 166.3 | 1.32× | 11.96× | 7.96× |
| grep.large.regex.0 | 12 | 737.1 | 1,470.0 | 149.8 | 0.50× | 4.92× | 3.26× |
| rg.large.regex.1 | 12 | 2,717.5 | 1,852.9 | 212.8 | 1.47× | 12.77× | 5.43× |
| grep.large.regex.1 | 12 | 769.3 | 1,825.9 | 221.7 | 0.42× | 3.47× | 1.72× |
| rg.large.regex.2 | 12 | 1,790.5 | 1,409.2 | 180.1 | 1.27× | 9.94× | 6.59× |
| grep.large.regex.2 | 12 | 682.7 | 1,411.3 | 177.5 | 0.48× | 3.85× | 3.04× |
| head.large.file | 12 | 457.9 | 557.4 | 27.4 | 0.82× | 16.70× | 20.64× |
| tail.large.file | 12 | 513.9 | 620.7 | 34.2 | 0.83× | 15.02× | 20.06× |
| wc.large.file | 12 | 861.8 | 862.2 | 82.5 | 1.00× | 10.45× | 11.51× |
| cat.large.file | 12 | 482.8 | 536.2 | 24.4 | 0.90× | 19.76× | 20.58× |
| cut.large.file | 12 | 1,730.6 | 1,059.5 | 173.0 | 1.63× | 10.00× | 13.27× |
| nl.large.file | 12 | 5,159.3 | 1,992.3 | 139.4 | 2.59× | 37.02× | 8.64× |
| sed.large.file | 12 | 2,132.4 | 669.8 | 31.4 | 3.18× | 68.02× | 90.33× |
| head.small.pipe | 40 | 608.8 | 722.1 | 206.1 | 0.84× | 2.95× | 2.80× |
| tail.small.pipe | 40 | 594.5 | 705.2 | 205.6 | 0.84× | 2.89× | 3.05× |
| wc.small.pipe | 40 | 798.6 | 692.1 | 204.1 | 1.15× | 3.91× | 3.84× |
| cat.small.pipe | 40 | 580.4 | 693.4 | 204.0 | 0.84× | 2.85× | 2.88× |
| cut.small.pipe | 40 | 617.0 | 737.5 | 211.7 | 0.84× | 2.91× | 2.85× |
| nl.small.pipe | 40 | 629.2 | 737.9 | 216.6 | 0.85× | 2.90× | 2.98× |
| sed.small.pipe | 40 | 673.5 | 703.9 | 204.6 | 0.96× | 3.29× | 3.31× |
| grep.small.pipe | 40 | 755.0 | 948.1 | 217.7 | 0.80× | 3.47× | 3.45× |
| rg.fallback | 120 | 1,475.2 | 1,953.6 | 1,516.9 | 0.76× | 0.97× | 0.99× |
| grep.fallback | 120 | 590.1 | 1,090.3 | 638.6 | 0.54× | 0.92× | 0.98× |
| rg.tree | 40 | 5,155.4 | 1,942.9 | 796.6 | 2.65× | 6.47× | 7.27× |
| rg.files | 40 | 2,878.8 | 1,477.6 | 444.2 | 1.95× | 6.48× | 7.01× |
| rg.count | 40 | 4,537.1 | 1,990.0 | 855.7 | 2.28× | 5.30× | 7.03× |
| rg.list | 40 | 5,300.0 | 1,973.7 | 826.5 | 2.69× | 6.41× | 7.07× |
| grep.tree | 40 | 2,217.9 | 1,564.0 | 442.6 | 1.42× | 5.01× | 5.08× |
| rg.changing.literal | 40 | 1,421.0 | 862.2 | 73.1 | 1.65× | 19.45× | 30.72× |
| rg.changing.regex | 40 | 1,780.6 | 1,081.3 | 171.2 | 1.65× | 10.40× | 13.70× |
| rg.project.literal.0 | 40 | 1,429.0 | 817.4 | 34.8 | 1.75× | 41.05× | 39.37× |
| rg.project.alternation.0 | 40 | 1,434.1 | 819.1 | 31.2 | 1.75× | 45.92× | 47.68× |
| rg.project.regex.0 | 40 | 1,763.1 | 1,018.9 | 36.6 | 1.73× | 48.18× | 47.49× |
| rg.project.literal.1 | 40 | 1,471.8 | 848.9 | 41.5 | 1.73× | 35.48× | 34.08× |
| rg.project.alternation.1 | 40 | 1,470.9 | 877.3 | 45.2 | 1.68× | 32.56× | 29.77× |
| rg.project.regex.1 | 40 | 1,517.5 | 948.4 | 46.1 | 1.60× | 32.89× | 34.28× |
| rg.project.literal.2 | 40 | 1,418.6 | 823.6 | 50.8 | 1.72× | 27.93× | 29.09× |
| rg.project.alternation.2 | 40 | 1,459.1 | 874.5 | 50.9 | 1.67× | 28.67× | 25.72× |
| rg.project.regex.2 | 40 | 1,795.4 | 1,102.9 | 51.9 | 1.63× | 34.62× | 24.70× |
| compiler.tree | 40 | 5,128.7 | 2,244.6 | 992.1 | 2.28× | 5.17× | 5.55× |
| compiler.glob | 40 | 2,834.9 | 1,647.4 | 680.1 | 1.72× | 4.17× | 4.80× |
| compiler.regex | 40 | 5,248.4 | 2,385.1 | 1,132.1 | 2.20× | 4.64× | 5.29× |
| compiler.grep | 40 | 7,492.5 | 1,707.1 | 577.4 | 4.39× | 12.98× | 13.51× |

AMD Ryzen 7 7800X3D 8-Core Processor · Linux-7.3.8-1-cachyos-x86_64-with-glibc2.44

squid 0.15.0 (wtime 0.1.17) · ripgrep 16.0.0 · grep (GNU grep) 3.12-modified · sed (GNU sed) 4.10 · wc (GNU coreutils) 9.12 · zsh 5.9.2 (x86_64-pc-linux-gnu) · rustc 1.96.0-nightly (3645249d7 2026-03-16) · clang version 23.1.5

One-minute system load went from 1.6 to 1.8. Scheduling delays affect fresh processes especially strongly. Rerun on the target machine.

Squid project revision `6b73811c14d6cafc5bd7d55c182eef4ba1bb22d9`.
