# whodunnit (Rust)

**Before you rewrite a line, find out who wrote it — and why.**

This is the Rust port of [whodunnit](../whodunnit). Same CLI, same output, one static binary.

```console
$ whodunnit

  2 hunks · 2 files · 8 lines about to be rewritten

  src/api/auth.py
    3 commits have touched this file

    @@ -15,4 → +15,3   4 old lines rewritten
       15 - with _refresh_lock:
       16 - cached = client.cache.get(token)
       17 - if cached and cached["expires_at"] - REFRESH_SKEW > time.time…
          - … 1 more line
    oldest  Sam Lee             3y ago     fix token refresh race under concurrent workers
    newest  Kim Park            2y ago     refresh 30s early to avoid expiry races
    owners  Sam Lee, Kim Park  · 2 commits
    risk    ! load-bearing — 4 lines untouched for 3y
    dig     git log -L 15,18:src/api/auth.py
```

## Why a second implementation

The Python version needs a Python. This one does not: **one 493 KB static binary**, no interpreter, no runtime, no shared-library roulette. Copy it onto a stripped Alpine container or a 2014 build server and it runs.

```console
$ file whodunnit
whodunnit: ELF 64-bit LSB pie executable, x86-64, static-pie linked
```

And it is about **2.2× faster** end to end, mostly because there is no interpreter to boot before the three `git` subprocesses start.

| | Python | Rust |
| --- | --- | --- |
| Startup + 3 git calls (100 runs) | 11.9 s | 5.5 s |
| Artifact | 21 KB script + interpreter | 493 KB static binary |
| Dependencies | stdlib + git | std only + git |
| Crates pulled from crates.io | — | **0** |

## Design constraints

The whole point of the original is that you can read the entire thing before you trust it. That property survives the rewrite:

- **No dependencies at all.** No `clap`, no `serde`, no `regex`, no `anyhow`. Argument parsing, JSON writing, hunk-header parsing and blame parsing are all a few dozen lines each. `cargo build` touches zero network.
- **`opt-level = "z"`, LTO, `panic = "abort"`, stripped** — the release profile exists to make the binary small, not to chase benchmarks.
- **`-D warnings` clean under clippy**, `rustfmt` formatted, `rust-version = "1.70"`.

## Install

```console
cargo install --path .
# or, from a release tarball
install -m755 whodunnit-linux-x86_64 ~/.local/bin/whodunnit
```

## Usage

```console
whodunnit                    # archaeology on your pending changes
whodunnit --staged           # only what is staged
whodunnit --base main        # what this branch removes, relative to main
whodunnit -f src/api.py      # owners, bus factor, oldest surviving lines
whodunnit --json             # machine-readable, for CI
whodunnit --min-lines 5      # ignore small hunks
```

Identical to the Python CLI, including `--color auto|always|never` and the `NO_COLOR` convention.

## Layout

| File | Lines | What |
| --- | --- | --- |
| `src/main.rs` | 223 | arg parsing, orchestration, exit codes |
| `src/git.rs` | 355 | `git` plumbing, diff parser, blame porcelain parser (+ unit tests) |
| `src/report.rs` | 457 | risk heuristics, table rendering, JSON writer (+ unit tests) |
| `src/color.rs` | 51 | ANSI escapes |

1,086 lines of implementation, 222 lines of end-to-end tests.

## Tests

```console
$ cargo test
running 12 tests ... ok    # parsers, age formatting, risk ladder, JSON escaping
running 7 tests ... ok     # end-to-end against throwaway real git repos
```

The integration tests build actual repositories with backdated commits, modify a file, run the binary, and assert it names the right author.

## Output parity

Every mode (`pending`, `--file`, `--json`) is byte-for-byte identical to the Python implementation, and the JSON is semantically equal. That was the acceptance test for this port: if the two binaries ever disagree, one of them is wrong.

## License

MIT.
