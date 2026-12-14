# Squid Tools in a persistent zsh

Each speedup divides the stock median by the candidate median. A value below 1× means the candidate was slower. The 10× counts use unrounded times. [Method](README.md) · [Raw samples](speed.json)

| Workload | Executable ≥10× | Builtin ≥10× |
| --- | ---: | ---: |
| small file | 0/15 | 15/15 |
| medium file | 0/15 | 14/15 |
| large file | 0/15 | 4/15 |
| Pipelines | 0/6 | 0/6 |
| Synthetic tree | 0/4 | 1/4 |
| Changing queries | 0/2 | 2/2 |
| Standard library | 0/9 | 9/9 |
| Compiler tree | 0/3 | 1/3 |
| Total excluding delegation | 0/69 | 46/69 |

## Estimated seconds saved with builtins

The [usage model](README.md#alias-model) assumes 4,478 sessions. It substitutes prefixed commands for compatible coreutils calls and the guarded function for search. It uses median paired differences, caps delegation savings at zero and holds pipe size fixed. Positive numbers mean savings. Results exclude shell setup and assume serial commands. Repeated search patterns and the load on this machine can inflate the estimate.

| Tool | small | medium | large |
| --- | ---: | ---: | ---: |
| rg | +268.7 | +281.4 | +174.3 |
| head | +948.0 | +947.0 | +943.0 |
| tail | +243.1 | +243.0 | +242.3 |
| cat | +67.9 | +57.5 | +35.7 |
| wc | +24.8 | +24.7 | +24.0 |
| nl | +23.3 | +28.8 | +777.9 |
| cut | +178.4 | +178.4 | +178.6 |
| All seven | +1,754.2 | +1,760.9 | +2,375.7 |

Loading the modules and search function took a median 707 µs per shell (3.2 seconds if loaded once per session). Shell startup itself is excluded.

## Median wall times in microseconds

Search includes the zsh function for single files and changing queries in the builtin column. The executable columns call binaries directly. In the delegation row the function calls stock ripgrep. Tree rows use the search implementation directly in all columns.

| Case | Rounds | stock | executable | builtin | previous | Stock / executable | Stock / builtin |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| rg.small.literal.0 | 40 | 2,352.7 | 1,713.3 | 136.7 | 1,545.4 | 1.37× | 17.21× |
| rg.small.literal.1 | 40 | 2,110.5 | 1,367.2 | 110.9 | 1,315.8 | 1.54× | 19.04× |
| rg.small.literal.2 | 40 | 2,436.5 | 1,371.5 | 118.6 | 1,377.1 | 1.78× | 20.54× |
| rg.small.alternation.0 | 40 | 3,313.8 | 2,209.1 | 139.1 | 2,042.1 | 1.50× | 23.82× |
| rg.small.alternation.1 | 40 | 2,429.6 | 1,668.8 | 107.5 | 1,493.1 | 1.46× | 22.60× |
| rg.small.alternation.2 | 40 | 2,836.8 | 1,855.0 | 133.8 | 1,738.3 | 1.53× | 21.21× |
| rg.small.regex.0 | 40 | 3,226.2 | 2,639.7 | 117.7 | 1,962.3 | 1.22× | 27.42× |
| rg.small.regex.1 | 40 | 2,931.4 | 1,888.4 | 144.0 | 2,016.2 | 1.55× | 20.36× |
| rg.small.regex.2 | 40 | 2,269.9 | 1,448.2 | 113.4 | 1,670.8 | 1.57× | 20.02× |
| head.small.file | 40 | 858.1 | 1,037.1 | 33.7 | 996.7 | 0.83× | 25.43× |
| tail.small.file | 40 | 943.7 | 1,399.5 | 39.2 | 1,098.8 | 0.67× | 24.06× |
| wc.small.file | 40 | 1,175.8 | 1,059.2 | 36.2 | 1,096.5 | 1.11× | 32.44× |
| cat.small.file | 40 | 1,050.2 | 1,144.9 | 28.4 | 1,430.3 | 0.92× | 37.02× |
| cut.small.file | 40 | 885.8 | 1,005.3 | 38.1 | 1,002.7 | 0.88× | 23.22× |
| nl.small.file | 40 | 827.9 | 980.5 | 42.9 | 1,020.9 | 0.84× | 19.29× |
| rg.medium.literal.0 | 40 | 2,902.0 | 1,787.3 | 147.7 | 1,528.7 | 1.62× | 19.65× |
| rg.medium.literal.1 | 40 | 2,186.3 | 1,421.8 | 157.4 | 1,729.4 | 1.54× | 13.89× |
| rg.medium.literal.2 | 40 | 2,846.1 | 2,125.1 | 138.5 | 1,930.0 | 1.34× | 20.55× |
| rg.medium.alternation.0 | 40 | 2,877.8 | 1,523.9 | 189.7 | 1,544.4 | 1.89× | 15.17× |
| rg.medium.alternation.1 | 40 | 2,182.4 | 1,621.5 | 135.7 | 1,624.0 | 1.35× | 16.09× |
| rg.medium.alternation.2 | 40 | 2,354.7 | 1,715.5 | 196.7 | 1,518.7 | 1.37× | 11.97× |
| rg.medium.regex.0 | 40 | 3,702.4 | 2,770.1 | 167.0 | 2,641.8 | 1.34× | 22.17× |
| rg.medium.regex.1 | 40 | 3,182.9 | 2,261.4 | 213.9 | 2,269.9 | 1.41× | 14.88× |
| rg.medium.regex.2 | 40 | 2,838.6 | 1,480.7 | 156.3 | 1,710.7 | 1.92× | 18.16× |
| head.medium.file | 40 | 820.3 | 1,026.7 | 50.1 | 1,031.8 | 0.80× | 16.38× |
| tail.medium.file | 40 | 943.4 | 1,119.4 | 52.7 | 1,198.1 | 0.84× | 17.90× |
| wc.medium.file | 40 | 1,157.6 | 1,082.8 | 56.1 | 1,123.0 | 1.07× | 20.62× |
| cat.medium.file | 40 | 884.9 | 1,166.3 | 28.8 | 1,098.4 | 0.76× | 30.67× |
| cut.medium.file | 40 | 886.2 | 1,194.1 | 78.4 | 1,255.2 | 0.74× | 11.30× |
| nl.medium.file | 40 | 1,109.7 | 1,139.3 | 124.5 | 1,597.6 | 0.97× | 8.92× |
| rg.large.literal.0 | 12 | 3,677.4 | 2,584.5 | 966.5 | 2,487.2 | 1.42× | 3.80× |
| rg.large.literal.1 | 12 | 3,540.8 | 2,839.9 | 1,331.2 | 2,624.8 | 1.25× | 2.66× |
| rg.large.literal.2 | 12 | 1,938.8 | 1,631.7 | 508.1 | 1,582.1 | 1.19× | 3.82× |
| rg.large.alternation.0 | 12 | 3,689.2 | 3,442.5 | 1,939.8 | 3,285.5 | 1.07× | 1.90× |
| rg.large.alternation.1 | 12 | 1,965.3 | 1,608.1 | 506.8 | 1,622.6 | 1.22× | 3.88× |
| rg.large.alternation.2 | 12 | 4,506.7 | 3,085.0 | 1,849.1 | 2,721.9 | 1.46× | 2.44× |
| rg.large.regex.0 | 12 | 2,965.6 | 2,354.9 | 705.4 | 2,283.9 | 1.26× | 4.20× |
| rg.large.regex.1 | 12 | 3,601.7 | 3,152.3 | 1,537.8 | 3,024.8 | 1.14× | 2.34× |
| rg.large.regex.2 | 12 | 2,512.8 | 1,676.3 | 640.2 | 1,744.5 | 1.50× | 3.93× |
| head.large.file | 12 | 604.5 | 747.0 | 48.2 | 746.0 | 0.81× | 12.55× |
| tail.large.file | 12 | 840.3 | 1,060.7 | 64.8 | 957.4 | 0.79× | 12.96× |
| wc.large.file | 12 | 1,089.8 | 1,076.9 | 284.3 | 1,277.2 | 1.01× | 3.83× |
| cat.large.file | 12 | 560.4 | 661.6 | 34.2 | 884.4 | 0.85× | 16.38× |
| cut.large.file | 12 | 8,289.9 | 6,311.1 | 590.6 | 17,877.9 | 1.31× | 14.04× |
| nl.large.file | 12 | 33,000.3 | 9,812.0 | 4,123.7 | 46,080.1 | 3.36× | 8.00× |
| head.small.pipe | 40 | 5,069.3 | 5,016.4 | 1,840.0 | 5,589.6 | 1.01× | 2.76× |
| tail.small.pipe | 40 | 4,518.3 | 5,003.5 | 1,263.1 | 4,655.7 | 0.90× | 3.58× |
| wc.small.pipe | 40 | 5,107.2 | 5,238.9 | 1,572.3 | 4,714.7 | 0.97× | 3.25× |
| cat.small.pipe | 40 | 4,288.4 | 5,285.5 | 1,761.0 | 4,963.3 | 0.81× | 2.44× |
| cut.small.pipe | 40 | 4,577.4 | 4,804.4 | 1,674.4 | 5,543.2 | 0.95× | 2.73× |
| nl.small.pipe | 40 | 4,225.9 | 4,647.6 | 1,678.5 | 5,275.0 | 0.91× | 2.52× |
| rg.fallback | 120 | 6,291.9 | 4,959.5 | 6,835.6 | 4,889.5 | 1.27× | 0.92× |
| rg.tree | 40 | 20,362.4 | 11,774.9 | 5,597.6 | 12,835.9 | 1.73× | 3.64× |
| rg.files | 40 | 22,170.3 | 7,232.2 | 763.2 | 8,576.5 | 3.07× | 29.05× |
| rg.count | 40 | 19,542.6 | 12,045.0 | 4,914.2 | 13,629.9 | 1.62× | 3.98× |
| rg.list | 40 | 19,576.4 | 11,829.7 | 4,978.7 | 11,938.8 | 1.65× | 3.93× |
| rg.changing.literal | 40 | 4,824.0 | 3,750.4 | 196.1 | 3,998.5 | 1.29× | 24.60× |
| rg.changing.regex | 40 | 7,049.7 | 6,402.6 | 395.7 | 5,977.7 | 1.10× | 17.82× |
| rg.project.literal.0 | 40 | 6,050.2 | 4,347.3 | 166.8 | 4,609.8 | 1.39× | 36.28× |
| rg.project.alternation.0 | 40 | 5,780.6 | 4,007.3 | 155.9 | 4,093.6 | 1.44× | 37.07× |
| rg.project.regex.0 | 40 | 7,181.0 | 5,161.6 | 165.9 | 5,401.3 | 1.39× | 43.28× |
| rg.project.literal.1 | 40 | 5,343.0 | 3,839.0 | 176.0 | 3,374.3 | 1.39× | 30.37× |
| rg.project.alternation.1 | 40 | 6,814.0 | 4,625.4 | 205.4 | 4,788.9 | 1.47× | 33.17× |
| rg.project.regex.1 | 40 | 7,914.9 | 5,652.7 | 212.7 | 5,518.7 | 1.40× | 37.22× |
| rg.project.literal.2 | 40 | 6,706.7 | 5,435.6 | 209.7 | 5,311.5 | 1.23× | 31.98× |
| rg.project.alternation.2 | 40 | 6,922.2 | 5,196.3 | 233.4 | 5,239.1 | 1.33× | 29.66× |
| rg.project.regex.2 | 40 | 8,652.8 | 6,664.4 | 255.0 | 6,847.1 | 1.30× | 33.93× |
| compiler.tree | 40 | 22,761.6 | 20,604.5 | 14,961.0 | 19,216.5 | 1.10× | 1.52× |
| compiler.glob | 40 | 21,875.6 | 8,629.3 | 1,128.2 | 8,922.6 | 2.54× | 19.39× |
| compiler.regex | 40 | 15,422.0 | 11,829.7 | 8,561.4 | 11,666.5 | 1.30× | 1.80× |

AMD Ryzen 7 7800X3D 8-Core Processor · Linux-7.3.8-1-cachyos-x86_64-with-glibc2.44

squid 0.15.0 (wtime 0.1.17) · ripgrep 16.0.0 (rev 669cb4c755) · wc (GNU coreutils) 9.12 · zsh 5.9.2 (x86_64-pc-linux-gnu) · rustc 1.96.0-nightly (3645249d7 2026-03-16) · clang version 23.1.5

One-minute system load went from 30.7 to 38.1. Scheduling delays affect fresh processes especially strongly. Rerun on the target machine.

Squid project revision `6b73811c14d6cafc5bd7d55c182eef4ba1bb22d9`.
