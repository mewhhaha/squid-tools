# Squid Tools

![A deadpan squid displays four handmade tools, including a stone with a tiny crank and a knotted wooden tube.](art/squid-tools.png)

Small Unix text utilities written in [Squid](https://github.com/mewhhaha/squid-lang).

## Try it

On Linux x86-64, use Make, Clang and [Squid 0.15.0](https://github.com/mewhhaha/squid-lang/releases) with a `wtime-aot` that supports `--backend c --cdylib`. If you have multiple versions, set `WTIME_AOT_BIN` to the desired executable. The build was tested with [Wtime at 2fe6f48](https://github.com/mewhhaha/wtime/tree/2fe6f4850de0eab6749ca071e729f93364f92e9d).

```sh
make
printf 'crank\n\nknotted tube\ntwo-tooth saw\n' | build/tail -n 2 | build/nl
```

```text
     1	knotted tube
     2	two-tooth saw
```

Each command is a link to one native executable. You can also run `build/squid-tools wc -l README.md`. Nothing gets installed into your system path.

## What's in the workshop

| Command | Supported operations |
| --- | --- |
| `cat [FILE ...]` | Concatenate inputs byte for byte. |
| `wc [-lwc]` | Count newlines, words and bytes. Combine flags to select columns. |
| `head [-n N]` | Print the first N lines. Defaults to 10. |
| `tail [-n N]` | Print the last N lines. Defaults to 10. |
| `nl [-ba]` | Number nonempty lines, or all lines with `-ba`. |
| `cut -b N[-M]` | Select a one-based byte position or range on each line. Use `-b 3-` for the third byte onward. |

Omit the filename or use `-` for standard input. Only `cat` takes multiple files. These commands cover a subset of GNU coreutils. They work on bytes, use LF line endings and follow C-locale word counting. `nl` treats the input as a single body without page directives.

## How it works

[Squid](src/tools.sq) handles line boundaries, counting, numbering and byte selection. A [C host](src/host.c) parses arguments, opens files and passes 32 KiB blocks through Squid ABI 8. Four 64-bit values carry state between calls, so words and lines can span blocks. `tail` scans regular files backwards and spools pipes to a temporary file before scanning.

Run `make test` with Python 3 and GNU coreutils installed. The [comparison suite](tests/compare.py) checks stdout byte for byte using both pipes and files, including binary input, long lines and missing final newlines. It also checks usage errors, reading from the output file and early exit from an open pipe.
