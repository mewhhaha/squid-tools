# Benchmark results

Positive values mean time saved. Negative values mean extra time. The estimates use the recorded call mix and synthetic inputs. They do not measure historical session duration.

## Estimated seconds saved across the recorded history

| Tool | Recorded calls | Modeled substitutions | Small | Medium | Large |
| --- | ---: | ---: | ---: | ---: | ---: |
| `rg` | 427,497 | 152,663 | +96.5 | +122.6 | +12.9 |
| `head` | 323,058 | 288,976 | -77.4 | -78.5 | -84.4 |
| `tail` | 219,519 | 85,147 | -40.6 | -43.1 | -41.5 |
| `cat` | 175,846 | 66,571 | -11.7 | -15.1 | -37.8 |
| `wc` | 20,417 | 8,447 | +7.1 | +7.1 | +6.6 |
| `nl` | 29,584 | 28,332 | -8.6 | -22.6 | -224.0 |
| `cut` | 70,109 | 66,155 | -53.9 | -54.0 | -54.2 |
| All seven |  |  | -88.7 | -83.6 | -422.4 |

Only the `rg` row includes a measured shell guard and fallback. Other rows model direct path substitution for recognizable argument shapes, with zero cost assigned to unmatched calls. The combined scenario assumes serial execution. Pipeline stages can overlap.

## What the optional rg function would change

| History | Small | Medium | Large |
| --- | ---: | ---: | ---: |
| agy | +1.3 | +1.8 | +0.6 |
| claude-code | +0.1 | +0.1 | +0.0 |
| codex | +95.1 | +120.7 | +12.2 |

The function would delegate about 274,834 calls to stock ripgrep. The model counts a fallback penalty but ignores any apparent speedup from calling the same binary (+0.0 s total).

Resampling timing pairs within each search case gives approximate 95% intervals of small +23 to +106 s, medium +54 to +143 s, large -103 to +73 s. These cover timing scatter only. They assume independent pairs and a fixed workload mix.

## Measured wall time in milliseconds

Each column uses medians. The savings column uses the median **paired** difference, so subtracting the first two columns may give a different number. Search classes average three query medians.

| Search | Stock | Squid Tools | Saved |
| --- | ---: | ---: | ---: |
| small literal | 2.416 | 1.569 | +0.570 |
| small alternation | 2.178 | 1.456 | +0.675 |
| small regex | 3.064 | 2.132 | +0.616 |
| medium literal | 4.389 | 3.330 | +0.982 |
| medium alternation | 3.880 | 2.695 | +0.824 |
| medium regex | 3.597 | 2.804 | +0.768 |
| large literal | 4.095 | 2.544 | +0.515 |
| large alternation | 4.932 | 3.792 | +0.956 |
| large regex | 4.928 | 5.405 | -0.461 |
| Recursive matches | 17.923 | 8.827 | +8.552 |
| File list with glob | 16.701 | 5.561 | +11.359 |
| Recursive counts | 18.140 | 9.343 | +8.660 |
| Matching paths | 15.463 | 7.318 | +7.167 |
| Delegate -F to stock | 5.146 | 5.208 | +0.032 |

| Utility | Stock | Squid Tools | Saved |
| --- | ---: | ---: | ---: |
| `head` small | 0.830 | 0.942 | -0.112 |
| `head` medium | 2.214 | 2.176 | -0.170 |
| `head` large | 2.344 | 3.251 | -0.485 |
| `head` pipe | 3.028 | 3.191 | -0.279 |
| `tail` small | 2.138 | 2.162 | -0.049 |
| `tail` medium | 2.511 | 3.079 | -0.464 |
| `tail` large | 1.414 | 1.417 | -0.201 |
| `tail` pipe | 2.925 | 3.319 | -0.510 |
| `cat` small | 2.818 | 2.882 | -0.176 |
| `cat` medium | 2.015 | 2.251 | -0.227 |
| `cat` large | 2.280 | 3.231 | -0.569 |
| `cat` pipe | 3.997 | 4.219 | -0.213 |
| `wc` small | 2.603 | 2.212 | +0.152 |
| `wc` medium | 2.990 | 2.873 | +0.133 |
| `wc` large | 2.249 | 2.207 | -0.095 |
| `wc` pipe | 5.500 | 4.656 | +1.075 |
| `nl` small | 2.343 | 2.977 | -0.297 |
| `nl` medium | 2.382 | 3.089 | -0.801 |
| `nl` large | 16.772 | 25.463 | -8.067 |
| `nl` pipe | 3.765 | 4.009 | -0.580 |
| `cut` small | 2.195 | 2.429 | -0.185 |
| `cut` medium | 2.656 | 3.281 | -0.525 |
| `cut` large | 5.445 | 13.342 | -6.413 |
| `cut` pipe | 3.554 | 4.356 | -0.816 |

## Run details

AMD Ryzen 7 7800X3D 8-Core Processor · Linux-7.3.8-1-cachyos-x86_64-with-glibc2.44

squid 0.15.0 (wtime 0.1.17) · ripgrep 16.0.0 (rev 669cb4c755) · wc (GNU coreutils) 9.12 · zsh 5.9.2 (x86_64-pc-linux-gnu) · rustc 1.96.0-nightly (3645249d7 2026-03-16) · clang version 23.1.5

One-minute system load went from 31.2 to 31.0. Across 56 cases, 5,610 pairs were timed after four warm-up pairs per case. The three file sizes were 3,742, 59,872 and 1,915,904 bytes.

[Method and limitations](README.md) · [Raw timings](results.json) · [Aggregate usage](usage.json)

## Squid project cross-check

Squid `6b73811c14` with 100 pairs per single-file query and 40 per compiler tree query. Times are in milliseconds.

| Search | Stock | Squid Tools | Saved |
| --- | ---: | ---: | ---: |
| Standard library literal | 1.975 | 1.410 | +0.544 |
| Standard library alternation | 2.067 | 1.423 | +0.625 |
| Standard library regex | 2.150 | 1.558 | +0.605 |
| Compiler tree | 7.878 | 6.111 | +1.967 |
| Compiler glob | 7.634 | 2.400 | +5.246 |
| Compiler regex | 8.486 | 14.249 | -5.352 |

Using these three files for the alias model gives +92.7 seconds across the recorded history. Directory searches are excluded because the function delegates them. [Project timings](project.json)
