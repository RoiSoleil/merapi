# Local differential-testing tools

On the development machine, helpers for investigating javac/ECJ parity, performance work
and multi-agent coordination are installed in `~/.local/bin` (shared code in
`~/.local/lib/merapi_tools.py`, state and caches in `~/.local/share/merapi`). They are not
part of the Cargo build and are not shipped with Merapi; if a command is missing on another
machine, use the repository scripts (`tests/bench`, `tests/jdt`, `tests/fixtures`) instead.

## `merapi-probe`

Compile the same sources with javac, Merapi (`--mode=javac` and `--mode=ecj`) and the
external ECJ jar, then diff exits, stdout and stderr. It picks the newest
`target/{debug,release}/merapi` by default (or `MERAPI_BIN`), the newest installed JDK
(or `--jdk N|PATH`), and `~/git/test/ecj-master.jar` (or `ECJ_JAR`/`--ecj-jar`). Merapi
runs under a 4 GiB `systemd-run` scope by default.

```sh
merapi-probe Foo.java --release 21
merapi-probe --snippet 'class S { int f() { return "x"; } }' --release 21
merapi-probe tests/fixtures/basic/record-basic
merapi-probe Foo.java --modes javac,mjavac --javap --check
```

Useful options: `--modes javac,mjavac,mecj,ecj,merapi,all`, `--no-ecj`, `--source N`,
`--release N`, `--arg '-Xlint:all'`, extra compiler arguments after `--`, `--fixture DIR`,
`--verbose`, `--keep`, `--check` (exit 1 when a reference/Merapi pair differs).
Environment: `MERAPI_BIN`, `ECJ_JAR`, `MERAPI_PROBE_JDK`, `MERAPI_PROBE_MEMORY`,
`MERAPI_TOOLS_NO_CAP=1` (skip the memory cap).

## `merapi-upstream`

Search the local javac and ECJ source checkouts for a symbol, a file path fragment or a
definition. Roots are `~/git/jdk/src/jdk.compiler/share/classes` (override
`MERAPI_JAVAC_SRC`) and
`~/git/eclipse.jdt.core/org.eclipse.jdt.core.compiler.batch/src` (override
`MERAPI_ECJ_SRC`).

```sh
merapi-upstream Attr --kind javac --def --context 2
merapi-upstream resolve --kind ecj --def --max 10
merapi-upstream comp/Attr --kind javac
merapi-upstream --map
```

`--def` keeps type, method, constructor and field definitions; `--files` lists matching
file names; `--regex`, `--ignore-case`, `--max N`. `--map` prints the Merapi ↔ javac ↔ ECJ
source map stored in `~/.local/share/merapi/MAP.md`.

## `merapi-quick`

Run the fixture oracle on the fixtures whose path contains a substring, after building
debug `merapi` (skip with `--no-build`). It sets `MERAPI_ORACLE_FILTER` and the usual
memory-capped Cargo test runner.

```sh
merapi-quick basic/record-basic
merapi-quick diamond --jdk 27 --no-build
```

With one or more `.java` paths it delegates to `merapi-probe`.

The oracle tests (`crates/merapi-driver/tests/oracle.rs`) accept `MERAPI_ORACLE_FILTER`:
comma-separated substrings matched against fixture names (`basic/record-basic,errors/diamond`).
In filtered mode the specified fixtures are still checked for regressions, but passing
fixtures are not reported as newly passing against the complete expected list.
`MERAPI_ORACLE_WRITE_RAW` refuses to run together with a filter so a subset never rewrites
`expected-raw-*.txt`.

## `merapi-triage`

Differential scan, clustering, log triage and automatic reduction of Java files.

```sh
merapi-triage scan a/Foo.java dir/ --mode javac --raw --json /tmp/scan.jsonl
merapi-triage scan --files-from list.txt --mode ecj --jobs 4 --json /tmp/ecj.jsonl
merapi-triage cluster /tmp/scan.jsonl --examples --top 20
merapi-triage log build.log --examples
merapi-triage reduce Bad.java --mode javac --release 21 --output /tmp/Bad.min/Bad.java
```

- `scan` classifies each file as `match`, `accept` (reference rejects, Merapi accepts),
  `reject`, `diag` (same success state, different output), `crash` or `timeout`. Results
  are cached in `~/.local/share/merapi/scan-cache` keyed by source content, directory,
  compiler arguments, JDK, ECJ/Merapi binary fingerprint (`--no-cache` bypasses it).
- `cluster` groups JSONL records by mode/kind/signature; `log` parses javac and ECJ
  diagnostics out of any build or test log.
- `reduce` is a line-based ddmin: it keeps the original mismatch kind and (for `diag`) the
  normalized first-difference signature and success state, so it does not shrink into an
  unrelated parse error. Default output is `<stem>.min/<original name>` so public classes
  still compile. Options: `--max-calls`, `--time-budget`, `--relaxed`.

## `merapi-claim`

Coordinates test identifiers and work areas between agents through
`~/.local/share/merapi/state` (override `MERAPI_STATE_DIR`).

```sh
merapi-claim test-id --note "diamond bounds"   # prints the next Mxxxx
merapi-claim claim crates/merapi-check/src/attr.rs "fix X" --owner session-id
merapi-claim list
merapi-claim release C0001
```

`claim` refuses an overlapping active area unless `--force` is given. Use this instead of
picking an `Mxxxx` code or editing the same files by hand.

## `merapi-status`

Show branch/HEAD versus `origin/main`, dirty files, recent worktrees, active claims, next
test ID and free disk space.

```sh
merapi-status
merapi-status --fetch --worktrees 10
merapi-status --markdown
merapi-status --update-current
```

With local `CURRENT.md` present, `--update-current` rewrites the block between
`<!-- auto:status -->` and `<!-- /auto:status -->`.

## `merapi-cleanup`

Dry-run by default. Lists old `*-probes`/`*-harness` directories in `$HOME`, `target`
directories of clean worktrees untouched for `--days N`, and clean worktrees merged into
`origin/main`. It never touches the main checkout or the current worktree, and skips
locked, dirty or recently used targets/worktrees.

```sh
merapi-cleanup --days 7 --probes --sizes
merapi-cleanup --days 7 --targets --worktrees
merapi-cleanup --yes --probes --days 7
```

## `merapi-build`

Build `cargo build --release --bin merapi` once per commit and keep a copy in
`~/.local/share/merapi/bin/merapi-<sha>` (plus `latest` symlink), shared between
worktrees. A later invocation for the same clean commit reuses the shared binary and
refreshes `target/release/merapi`; `--force` rebuilds, `--no-repo-copy` skips the copy.
