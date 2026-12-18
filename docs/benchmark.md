# Benchmark

Target: about 5M lines of code in under 10 minutes, without git, on a current laptop. Memory stays bounded because each file is read, extracted and dropped before the next one is held (see `src/engine/mod.rs`).

## How to run

```sh
scripts/bench.sh            # builds release, generates 5M lines, scans, prints one line
scripts/bench.sh 1000000    # another size
CORPUS=/path/to/tree scripts/bench.sh   # your own tree instead of the synthetic one
THREADS=4 scripts/bench.sh  # pass --threads
```

The script measures one `codecensus scan <corpus> --no-git --out <dir>` with `/usr/bin/time` (`-l` on macOS, `-v` on Linux): wall-clock seconds and peak resident set size (maximum RSS). Corpus generation and the build are not timed. Set `WORK` to an existing directory to choose where the script puts its temporary files.

## The corpus

There is no large public corpus that works offline, so the corpus is generated: `examples/gen_corpus.rs` writes a deterministic tree (same arguments, same bytes) of Java, C#, JavaScript, TypeScript and PHP files of about 500 lines each, in nested directories. Each file has a class with about 14 to 22 methods of loops and branches, so the parser, the metrics and the dependency graph all do real work. It is small and regular compared with a real codebase, so treat the numbers as a floor for the scan itself. A real tree has more varied syntax, long files and manifests. Run `CORPUS=...` on a tree of your own to compare.

## Results

Machine: Apple M5 (10 cores), 16 GiB RAM, macOS 27.2.1, rustc 1.98.1, release build, default thread count, warm file cache, one run each.

| Corpus | Files | Lines of code | Wall time | Peak RSS |
| ------ | ----- | ------------- | --------- | -------- |
| synthetic, 200k | 375 | 193,381 | 2.5 s | 78 MiB |
| synthetic, 1M | 1,882 | 965,096 | 9.7 s | 121 MiB |
| synthetic, 5M | 9,429 | 4,823,355 | 30.9 s | 389 MiB |
| 234 MiB of comment-only Java (4,000 files) | 4,000 | 4,000 | 6.5 s | 68 MiB |

The 5M run is about 20 times under the 10-minute target.

## Explaining the numbers

- Time per line is roughly flat from 1M to 5M (about 6 to 10 microseconds per line of code with 10 threads), so the scan is linear in the corpus. The 1M row is slightly slower per line than the 5M row. This is a guess, not measured: the run order may favor the later runs through a warm cache.
- Memory is bounded by streaming, not by the corpus text. The last row has 234 MiB of source text and peaks at 68 MiB, which is the baseline (tokenizer tables, catalogs) plus a few files in flight per thread. With `--threads 1` the same corpus peaks at 73 MiB, so in-flight text is small next to the baseline. A file is read up to `--max-file-size` (2 MiB by default) and its text is dropped when its extractors return.
- What does grow is the small per-file partials that extractors keep until `finish` (per-function metrics, graph edges, coverage records): about 60 bytes per line of code in the synthetic corpus (389 MiB at 4.8M lines against 78 MiB at 0.2M). A tree with many more functions per line would grow faster. Memory is therefore bounded per file and linear in the number of extracted facts. It does not depend on file contents, and it is not constant.
- The comment-only row has few lines of code but much text, and its time (6.5 s on 10 threads, 22.9 s with `--threads 1`) is spent reading and tokenizing that text. Token counts are part of the report.
