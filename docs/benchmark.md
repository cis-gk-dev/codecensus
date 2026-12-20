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

Machine: Apple M5 (10 cores), 16 GiB RAM, macOS 27.2.1, rustc 1.98.1, release build, default thread count, warm file cache. Each row is three runs of the same binary; the range is shown. "Before" is the build at schema 0.24.0, "after" is schema 0.25.0. Both were measured on the same day, one after the other.

| Corpus | Files | Lines of code | Before | After |
| ------ | ----- | ------------- | ------ | ----- |
| synthetic, 1M (`--no-git`) | 1,882 | 965,096 | 6.4 to 7.5 s | 2.5 to 3.6 s |
| synthetic, 5M (`--no-git`) | 9,429 | 4,823,355 | 56.8 to 60.3 s | 13.4 to 14.7 s |
| web app with installed `node_modules` (git) | 727,793 | 886,390 first-party | 77 to 96 s | 10.3 to 14.9 s |
| TypeScript monorepo, 6,666 commits (git) | 1,467 | 1,308,159 | 3.5 to 4.0 s | 2.5 to 2.6 s |

The two real trees are private and not in the repository. Their "after" runs predate the last change (the clones bucket fix), so they are an upper bound.

The 5M run is about 40 times under the 10-minute target.

## Explaining the numbers

- **Installed dependencies.** In the `node_modules` row, 573,116 of the files are installed packages: 3.5 GB of text against 78 MB of first-party text. Before 0.25.0 each of them was read, line-counted and tokenized, and tokenizing was 86% of extractor time. They are now listed and sized but not read (`gitignored` in `coverage.skipped`, which covers every file a `.gitignore` matches). What is left is the directory walk (about 4 s, bound by one `lstat` per file for its size; more threads make it slower), the first-party work and writing a report with 728k file records.
- **One parse per file.** Up to eight extractors parsed each source file with tree-sitter. The file's tree is now parsed once and shared. On the 1M corpus this halved CPU time (about 47 s to 23 s).
- **Clone buckets.** Grouping clone fingerprints searched a list once per occurrence, which is quadratic when a fingerprint occurs in thousands of files. The regular synthetic corpus does that, so before this fix the 5M run spent 26.6 s of 39 s in that single-threaded step and the scan was not linear in the corpus. It now sorts instead.
- **Git history** is read on its own thread while the extractors run, not after them. That saves about 0.7 s on the monorepo row.
- Memory is bounded by streaming, not by the corpus text. The last row has 234 MiB of source text and peaks at 68 MiB, which is the baseline (tokenizer tables, catalogs) plus a few files in flight per thread. With `--threads 1` the same corpus peaks at 73 MiB, so in-flight text is small next to the baseline. A file is read up to `--max-file-size` (2 MiB by default) and its text is dropped when its extractors return.
- What does grow is the small per-file partials that extractors keep until `finish` (per-function metrics, graph edges, coverage records): about 60 bytes per line of code in the synthetic corpus (389 MiB at 4.8M lines against 78 MiB at 0.2M). A tree with many more functions per line would grow faster. Memory is therefore bounded per file and linear in the number of extracted facts. It does not depend on file contents, and it is not constant.
- The comment-only row has few lines of code but much text, and its time (6.5 s on 10 threads, 22.9 s with `--threads 1`) is spent reading and tokenizing that text. Token counts are part of the report.
