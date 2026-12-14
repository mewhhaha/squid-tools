# Benchmark results

Positive values mean time saved. Negative values mean extra time. The estimates use the recorded call mix and synthetic inputs. They do not measure historical session duration.

## Estimated seconds saved across the recorded history

| Tool | Recorded calls | Modeled substitutions | Small | Medium | Large |
| --- | ---: | ---: | ---: | ---: | ---: |
| `rg` | 427,497 | 152,663 | +71.4 | +77.0 | +125.6 |
| `head` | 323,058 | 288,976 | -89.4 | -94.0 | -75.6 |
| `tail` | 219,519 | 85,147 | -79.4 | -79.8 | -83.1 |
| `cat` | 175,846 | 66,571 | -5.0 | -12.3 | -31.3 |
| `wc` | 20,417 | 8,447 | -0.4 | -0.4 | -3.4 |
| `nl` | 29,584 | 28,332 | -4.8 | -14.9 | -344.0 |
| `cut` | 70,109 | 66,155 | -5.6 | -5.6 | -5.7 |
| All seven |  |  | -113.2 | -130.1 | -417.6 |

Only the `rg` row includes a measured shell guard and fallback. Other rows model direct path substitution for recognizable argument shapes, with zero cost assigned to unmatched calls. The combined scenario assumes serial execution. Pipeline stages can overlap.

## What the optional rg function would change

| History | Small | Medium | Large |
| --- | ---: | ---: | ---: |
| agy | +0.2 | +0.2 | +0.7 |
| claude-code | +0.0 | +0.0 | +0.0 |
| codex | +71.2 | +76.8 | +124.9 |

The function would delegate about 274,834 calls to stock ripgrep. The model counts a fallback penalty but ignores any apparent speedup from calling the same binary (-27.6 s total).

Resampling timing pairs within each search case gives approximate 95% intervals of small +28 to +115 s, medium +56 to +126 s, large -67 to +311 s. These cover timing scatter only. They assume independent pairs and a fixed workload mix.

## Measured wall time in milliseconds

Each column uses medians. The savings column uses the median **paired** difference, so subtracting the first two columns may give a different number. Search classes average three query medians.

| Search | Stock | Squid Tools | Saved |
| --- | ---: | ---: | ---: |
| small literal | 5.232 | 4.411 | +0.767 |
| small alternation | 5.672 | 4.122 | +0.689 |
| small regex | 4.021 | 3.255 | +0.610 |
| medium literal | 5.027 | 4.170 | +0.647 |
| medium alternation | 3.435 | 2.603 | +0.673 |
| medium regex | 5.519 | 4.739 | +0.697 |
| large literal | 6.518 | 6.433 | -0.121 |
| large alternation | 9.478 | 8.610 | +1.086 |
| large regex | 8.811 | 8.260 | +1.102 |
| Recursive matches | 19.487 | 10.181 | +7.407 |
| File list with glob | 17.560 | 6.406 | +10.808 |
| Recursive counts | 22.789 | 9.359 | +11.870 |
| Matching paths | 21.223 | 9.355 | +11.010 |
| Delegate -F to stock | 4.724 | 4.941 | -0.100 |

| Utility | Stock | Squid Tools | Saved |
| --- | ---: | ---: | ---: |
| `head` small | 3.274 | 3.578 | -0.009 |
| `head` medium | 2.443 | 2.592 | -0.258 |
| `head` large | 3.793 | 3.269 | +0.728 |
| `head` pipe | 4.432 | 4.764 | -0.330 |
| `tail` small | 0.831 | 0.967 | -0.134 |
| `tail` medium | 1.752 | 2.372 | -0.200 |
| `tail` large | 2.654 | 3.529 | -0.725 |
| `tail` pipe | 5.194 | 6.187 | -0.996 |
| `cat` small | 2.546 | 2.777 | -0.074 |
| `cat` medium | 1.360 | 1.522 | -0.185 |
| `cat` large | 1.409 | 1.514 | -0.471 |
| `cat` pipe | 4.009 | 4.193 | -0.276 |
| `wc` small | 2.718 | 2.699 | +0.095 |
| `wc` medium | 1.666 | 1.845 | +0.101 |
| `wc` large | 3.782 | 5.344 | -1.282 |
| `wc` pipe | 4.650 | 5.128 | -0.103 |
| `nl` small | 2.000 | 2.212 | -0.167 |
| `nl` medium | 2.877 | 3.342 | -0.531 |
| `nl` large | 16.331 | 28.578 | -12.405 |
| `nl` pipe | 4.650 | 4.966 | -0.256 |
| `cut` small | 1.774 | 1.062 | -0.106 |
| `cut` medium | 2.031 | 2.058 | -0.276 |
| `cut` large | 4.842 | 8.010 | -5.028 |
| `cut` pipe | 4.351 | 4.853 | -0.084 |

## Run details

AMD Ryzen 7 7800X3D 8-Core Processor · Linux-7.3.8-1-cachyos-x86_64-with-glibc2.44

squid 0.15.0 (wtime 0.1.17) · ripgrep 16.0.0 (rev 669cb4c755) · wc (GNU coreutils) 9.12 · zsh 5.9.2 (x86_64-pc-linux-gnu) · rustc 1.96.0-nightly (3645249d7 2026-03-16) · clang version 23.1.5

One-minute system load went from 32.3 to 35.8. Across 56 cases, 3,740 pairs were timed after four warm-up pairs per case. The three file sizes were 3,742, 59,872 and 1,915,904 bytes.

The first 240 fallback pairs were noisy. The report pools them with [2,000 additional pairs](fallback.json) from the same command. Each extra 0.1 ms of delegation cost reduces estimated savings by 27.5 seconds.

[Method and limitations](README.md) · [Raw timings](results.json) · [Aggregate usage](usage.json)

## Squid project cross-check

Squid `6b73811c14` with 100 pairs per single-file query and 40 per compiler tree query. Times are in milliseconds.

| Search | Stock | Squid Tools | Saved |
| --- | ---: | ---: | ---: |
| Standard library literal | 5.338 | 4.143 | +1.267 |
| Standard library alternation | 4.680 | 3.720 | +0.872 |
| Standard library regex | 5.997 | 4.634 | +1.091 |
| Compiler tree | 21.583 | 15.183 | +5.336 |
| Compiler glob | 19.968 | 6.872 | +12.739 |
| Compiler regex | 20.325 | 17.297 | +3.275 |

The selected file searches alone save an estimated 157.5 seconds. Using these three files for the alias model gives +130.0 seconds across the recorded history after delegation. Directory searches are excluded because the function delegates them. [Project timings](project.json)
