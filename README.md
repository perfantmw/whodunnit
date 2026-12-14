<p align="center"> <img src="assets/banner.png" alt="whodunnit — before you rewrite a line" width="100%"> </p>
Before you rewrite a line, find out who wrote it — and why.
git blame tells you who touched a line last. whodunnit tells you what a line survived.
Zero dependencies. Pure git plumbing. Runs offline. Nothing leaves your machine.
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

That second read is the whole point. You thought you were removing a redundant lock. You were removing a race-condition fix that two people had independently maintained, and the oldest line predates the last two refactors of that file. whodunnit says so before you commit — not in a review thread three days later.
The problem
Every codebase has lines that look like noise but are load-bearing:
a sleep(0.05) that fixes a flaky test nobody remembers
a -1 offset that corrects an off-by-one in a vendor SDK
a lock that prevents a race that cost someone a weekend in 2023
A normal diff review shows you the shape of the change. It does not show that the four lines you are deleting were a deliberate fix, written by someone still on the team, untouched for three years. So you delete them. Then you find out.
Install
Pick the artifact for the machine that will run it — there is no interpreter to install on any of them.
Platform
Artifact
Target
Size
Linux x86_64
whodunnit-linux-x86_64
x86_64-unknown-linux-musl, static
493 KB
Linux ARM64
whodunnit-linux-aarch64
aarch64-unknown-linux-musl, static
437 KB
Windows x86_64
whodunnit-windows-x86_64.exe
x86_64-pc-windows-gnu, UCRT
421 KB
macOS Intel / Apple Silicon
built on a macOS runner
*-apple-darwin
~450 KB
Any OS with Python 3.9+
whodunnit-0.1.0-py3-none-any.whl
pure stdlib
12 KB

# Linux / macOS
install -m755 whodunnit-linux-x86_64 ~/.local/bin/whodunnit

# Windows — no installer, one exe on PATH
move whodunnit-windows-x86_64.exe "$env:LOCALAPPDATA\Microsoft\WindowsApps\whodunnit.exe"

# Universal fallback
pipx install whodunnit

From source:
cargo install --path .        # Rust, zero crates
pip install .                 # Python, zero dependencies

Requires a working git (≥ 1.8) and at least one commit in the repository you point it at.
Usage
whodunnit                    # archaeology on your pending changes (staged + unstaged)
whodunnit --staged           # only what is staged for the next commit
whodunnit --base main        # what this branch removes, relative to main
whodunnit -f src/api.py      # whole-file report: owners, bus factor, oldest surviving lines
whodunnit --json             # machine-readable, for CI or your own tooling
whodunnit --min-lines 5      # ignore small hunks, focus on real deletions
whodunnit --color never      # plain text (also honours NO_COLOR)

Whole-file mode
whodunnit -f answers a different question: if I have to refactor this file, how much history am I stepping on?
$ whodunnit -f src/api/auth.py

  src/api/auth.py
    24 lines · 3 authors · 3 commits

    bus factor 2 — Sam Lee, Kim Park hold the majority

    owners
      Sam Lee      ############## 11 lines · 46%
      Kim Park     ######### 7 lines · 29%
      Dana Okafor  ######## 6 lines · 25%

    oldest surviving lines
      3y ago    Dana Okafor      fetch oauth tokens from the issuer
      3y ago    Sam Lee          fix token refresh race under concurrent workers
      2y ago    Kim Park         refresh 30s early to avoid expiry races

JSON
$ whodunnit --json --min-lines 3 | jq '.hunks[] | {path, risk, authors}'
{
  "path": "src/api/auth.py",
  "risk": "load-bearing",
  "authors": ["Sam Lee", "Kim Park"]
}

How it works
git diff -U0 gives the hunks you are about to rewrite, including the exact removed line text.
For each hunk, git blame --porcelain -L start,end REV -- path resolves every old line to the commit that introduced it.
Those commits collapse into a per-hunk summary: oldest line, newest line, owners, commit count.
A small heuristic turns that into a risk label.
Risk
Meaning
low risk
recent, single owner, small hunk
shared code
more than one owner
load-bearing
old lines, multiple owners — someone deliberately put this here
high blast radius
10+ lines, 3+ owners
big delete
40+ lines in one hunk

Nothing is uploaded, no API key, no LLM, no network. It is git reading its own graph.
Why not just git blame?
Because blame answers "who touched this line last", which is useless when the last touch was a lint fix. whodunnit is built around the diff: it takes the lines you are about to remove, follows them back, and reports the age and ownership of the whole block — then hands you the git log -L command that shows the original reasoning.
In CI
Warn a PR when it deletes load-bearing code:
- run: pipx install whodunnit
- run: whodunnit --base origin/main --min-lines 3 --json > archaeology.json
- name: Warn on load-bearing deletions
  run: |
    python - <<'PY'
    import json
    hunks = json.load(open("archaeology.json"))["hunks"]
    for h in hunks:
        if h["risk"] in ("load-bearing", "high blast radius"):
            print(f"::warning file={h['path']}::{h['lines']} old lines owned by "
                  f"{', '.join(h['authors'])} are being rewritten")
    PY

Two implementations
The same product, twice, on purpose.

Rust
Python
Artifact
493 KB static binary
21 KB script + interpreter
External deps
0 crates
stdlib only
100 runs (same repo)
5.5 s
11.9 s
Tests
19
17
Output
byte-for-byte identical
reference implementation

The Rust port exists because the Python one needs a Python. The acceptance test for the port was diff on all three output modes, plus JSON equality — if the two binaries ever disagree, one of them is wrong.
Neither pulls a third-party package: argument parsing, JSON escaping, hunk-header parsing and blame parsing are hand-written in both. cargo build touches zero network. That is a deliberate constraint — a few hundred lines you can read before you trust it.
Layout
Path
What
src/main.rs
arg parsing, orchestration, exit codes
src/git.rs
git plumbing, diff parser, blame porcelain parser
src/report.rs
risk heuristics, table rendering, JSON writer
src/color.rs
ANSI escapes + Windows VT enablement
tests/cli.rs
end-to-end against throwaway real repositories
scripts/build-all.sh
builds Linux x86_64 / ARM64 / Windows from one box
whodunnit.py
the Python implementation, single file

Cross-compiling
scripts/build-all.sh reproduces the shipped artifacts with llvm-mingw:
export LLVM_MINGW=/opt/llvm-mingw
./scripts/build-all.sh

The script documents two non-obvious traps: rustc's windows-gnu spec asks for -lgcc / -lgcc_eh while llvm-mingw ships compiler-rt instead, and musl targets link through cc by default, which cannot emit ARM64.
macOS is absent from the script on purpose — you cannot cross-compile to darwin without the Apple SDK. Those artifacts come from a macos-latest CI runner.
Limits, honestly
Renames confuse blame. The tool follows the path as it exists at the base revision; heavy rename churn produces misses rather than wrong answers.
Squashed or migrated history makes everything look young. If the repo was imported from elsewhere, ages are lies.
Risk labels are heuristics tuned for ordinary application code. It is an attention allocator, not a security tool.
And what was actually executed, since a binary you have not run is a claim:
Artifact
Built
Executed
Linux x86_64
yes
yes — output diffed byte-for-byte against Python
Windows x86_64
yes
no Windows host — PE headers and imports verified; CI windows-latest runs the suite natively
Linux ARM64
yes
no aarch64 host or qemu — static linkage verified, same tested source
macOS
CI only
no — needs a Mac

Roadmap
--html report for PR comments
--author filter: "what would I be deleting that I wrote myself"
squash-aware blame (.git-blame-ignore-revs support)
License
MIT. Go delete something.

中文速览
whodunnit 解决一个具体问题：你准备删掉的这几行，是不是别人三年前故意加上去的？
普通 diff 只告诉你「改了什么」。它告诉你的还有：这些行是谁写的、多久没动过、涉及几个作者、风险等级，并直接给出追查原始提交的命令 git log -L。
whodunnit                 # 分析当前未提交的改动
whodunnit --base main     # 分析本分支相对 main 删了什么
whodunnit -f src/api.py   # 整文件报告：作者占比、bus factor、最老的存活行

零依赖、不联网、不调模型。Python 与 Rust 双实现，Rust 版是单个静态二进制，输出与 Python 版逐字节一致。MIT 协议。

官网：https://4mgvbdk4v23wz.doubao.link/app/app_17kzc7651az
Official website:https://4mgvbdk4v23wz.doubao.link/app/app_17kzc7651az
