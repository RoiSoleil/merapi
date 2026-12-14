# Merapi plan

Merapi is a Java compiler written in Rust that aims to be a drop-in, faster replacement for `javac`.

## 1. Goal

Level 3: a real `javac` competitor.

- Language: Java 21 up to the latest release, including `--enable-preview` features, tracked at every JDK release.
- Targets: `--release` / `-source` / `-target` from 8 to the latest.
- Same command line as `javac`, every option, same defaults (`-g`, `-d`, `-s`, `-h`, `-sourcepath`, `-parameters`, `-implicit`, `-proc`, `-processorpath`, `--module-path`, `--add-exports`, `-Xlint:*`, `-Werror`, `@argfiles`, ...).
- Annotation processing, `com.sun.source` (Trees, TaskListener, `-Xplugin`) and `javax.tools` work, so Lombok, MapStruct, Dagger, Error Prone, NullAway and Checker Framework run unchanged.
- Faster than `javac` from the first milestone: faster than a cold `javac` immediately, faster than a warm `javac` (Gradle daemon) as the target.
- Usable later as an IDE compiler (error-tolerant, incremental), like ECJ in Eclipse.

## 2. Decisions

| Topic | Decision |
|---|---|
| License | EPL-2.0. ECJ algorithms may be ported (source cited). `javac` mechanisms are mirrored, its GPL code is never copied. |
| JDK API | Read from the installed JDK: `lib/modules` (jimage) and `lib/ct.sym` for `--release`. No embedded API. |
| Modules (JPMS) | Supported from the start: resolution is module-aware, the classpath is the unnamed module. |
| Modes | Three compatibility modes: `merapi` (default), `javac`, `ecj` (section 3.4). |
| Diagnostics | Per mode: rustc-style in `merapi` mode, `javac` format in `javac` mode, ECJ format in `ecj` mode. `--diagnostics=human|javac|ecj` overrides the format only. English only at first. |
| Warnings | Every `-Xlint` category with the same triggers as `javac`, plus `-Werror`. |
| Bytecode | Equivalent to `javac` (same behaviour, signatures, attributes, reflection view), not byte-identical. Deterministic output. |
| Integration | Binary `merapi`, plus `javac` and `ecj` aliases that select their mode. Maven `<fork>`/`<executable>`, Gradle `forkOptions.executable`. A Java jar exposes `javax.tools.JavaCompiler` and `com.sun.source` over Merapi through JNI. |
| Annotation processing | Embedded JVM through the `jni` crate, started only when processors or plug-ins are requested. The installed JDK's `javac` front-end runs in it as the processing host (rounds, `javax.lang.model`, `Filer`, `Messager`, Lombok, `-Xplugin`), Merapi compiles the result natively; a `javax.lang.model` facade over Merapi's model is a later optimisation for processors that only use the public API (`docs/jvm-bridge.md`). |
| Platforms | Linux x86_64 and aarch64, macOS (x86_64, aarch64), Windows x86_64. |
| Dependencies | Proven crates allowed (rayon, salsa, jni, clap, miette/ariadne, memchr, ...). |
| Rust | Latest stable edition, Cargo workspace. |
| Rusty-JavaC | Audited, not reused: start from scratch (section 9). |

## 3. Architecture

### 3.1 Workspace

| Crate | Role |
|---|---|
| `merapi-span` | File ids, spans, line maps, interned names (`Symbol`), arenas. |
| `merapi-diag` | Diagnostic model, rustc-style renderer, `javac`-format renderer, lint categories, `-Werror`. |
| `merapi-syntax` | `logos` lexer (unicode escapes, text blocks), error-tolerant recursive-descent parser producing a lossless `rowan` tree, typed AST views. |
| `merapi-classfile` | Class file reader (lazy, zero-copy) and writer, constant pool, attributes, signatures. |
| `merapi-jimage` | `lib/modules` reader (memory-mapped) and `ct.sym` reader. |
| `merapi-model` | Symbols: modules, packages, classes, members, from source and from binaries, behind one interface. |
| `merapi-db` | Query database (salsa): every phase is a memoized query keyed by file or symbol, so batch, incremental and IDE modes share one engine. |
| `merapi-resolve` | Module graph, package/type/member name resolution, imports, access control. |
| `merapi-types` | Type system: subtyping, capture, erasure, wildcards, JLS 18 inference, overload resolution. |
| `merapi-check` | Attribution of bodies, constant folding, definite assignment, reachability, exception checking, all language rules and lints. |
| `merapi-lower` | Desugaring: inner/local/anonymous classes, nestmates, enums, records, lambdas and method references, switch on strings/enums/patterns, string concatenation, try-with-resources, assertions, bridge methods. |
| `merapi-codegen` | Bytecode generation, StackMapTable computation, `--release` target constraints. |
| `merapi-jvm` | Embedded JVM (JNI): annotation processing rounds, `-Xplugin`, TaskListener callbacks; its Java support classes are in `java/merapi-bridge`. |
| `merapi-driver` | `javac`-compatible CLI, argfiles, output, exit codes, parallel scheduling. |
| `merapi-jni` | JNI library behind `java/merapi-api`, the Java jar exposing Merapi as a `javax.tools.JavaCompiler`. |
| `merapi-testkit` | Oracle harness against `javac`, corpus runners, benchmarks. |

### 3.2 Performance principles (from day one)

- Parallel everything that is independent: lexing/parsing per file, header resolution per type, body checking per method, codegen per class (rayon).
- Interned names, arena-allocated trees, compact ids instead of pointers, no `String` clones on hot paths.
- Lazy and memory-mapped binary reading: a JDK class is decoded only when a member is looked up.
- Query memoization (salsa) gives incremental recompilation and a daemon mode for free.
- One process, no JVM started unless annotation processors or plugins are present.
- Benchmarks run in CI from milestone M1; a performance regression is a bug.

### 3.3 Pipeline

`argfiles/options → module graph → parse (parallel) → enter declarations → resolve headers (supertypes, signatures) → annotation processing rounds (JVM, if any) → attribute and check bodies (parallel) → flow analysis → lower → codegen + StackMapTable (parallel) → write classes`

### 3.4 Compatibility modes

One engine, three behaviours, selected by `--mode=merapi|javac|ecj` or by the name the binary is invoked with (`merapi`, `javac`, `ecj`).

| Aspect | `merapi` (default) | `javac` | `ecj` |
|---|---|---|---|
| Command line | `javac` options plus Merapi's own (`--mode`, `--diagnostics`, `--jobs`, ...) | Exactly `javac`'s options | Exactly ECJ's batch options (`-warn:`, `-err:`, `-info:`, `-properties`, `-proceedOnError`, ...) |
| Diagnostics | rustc-style, with codes, labels, notes and fix suggestions | `javac` format and messages, keyed like `compiler.properties` | ECJ format and messages, keyed by ECJ problem ids |
| Errors on invalid code | Strict JLS | Same as `javac`, including its known deviations | Same as ECJ, including its known deviations |
| Warnings | Curated default set, every `javac` and ECJ analysis available | `-Xlint` categories and defaults | ECJ tokens and defaults, null and resource analyses |
| Error recovery | Keeps going, reports everything | Stops like `javac` (`-Xmaxerrs`) | `-proceedOnError` semantics (class files with problem methods) |
| Bytecode | Merapi's own choices, behaviour equivalent to `javac` | Shape close to `javac` | Shape close to ECJ |

Where the JLS leaves room or `javac` and ECJ disagree, `merapi` mode follows the JLS; when the JLS itself is unclear it follows `javac` as the reference implementation, and documents the case. Mode differences live in policy tables and renderers, never in duplicated analysis code.

## 4. Testing

- **javac as the oracle**: every fixture is compiled by `javac` and Merapi; compare acceptance/rejection, error positions and keys (mapped), produced class files through `javap -v` normalisation, and runtime output on the JVM.
- **JDT Core tests**: the Java sources embedded in ECJ regression tests (`GenericTypeTest`, `LambdaExpressionsTest`, `SwitchPatternTest`, `RecordsRestrictedClassTest`, ...) are extracted into a corpus (EPL, can live in the repo).
- **Real-world release gate: [ecj-non-regression-test](https://github.com/RoiSoleil/ecj-non-regression-test)**. It already builds the JDK modules and about a thousand open source projects (`projects.json`) with released ECJ, head ECJ and `javac`, records compile errors and compares performance (`scripts/metrics.py`, `scripts/perf-compare.py`). Merapi is added as a new label there (Maven through `<fork>`/`<executable>`, Gradle through `forkOptions.executable`). Eventually every project that `javac` compiles must compile with Merapi and pass its tests, and Merapi must beat `javac` in its performance report.
- **JDT Core suite in `ecj` mode**: the `org.eclipse.jdt.core.tests.compiler` regression tests run with Merapi in `ecj` mode, with the exact expected problem logs (messages, positions, severities) and runtime output. The same sources also run in `javac` mode through a runner in the style of JDT's javac mode (`AbstractRegressionTest.runJavac`, `JavacTestOptions`), where ECJ's `Excuse` entries follow `javac`.
- **Per-mode oracles**: `javac` mode is checked against `javac`, `ecj` mode against ECJ, `merapi` mode against the JLS-based expectations of the corpus.
- **ECJ-only features** are implemented too, so 100% of the suite is in scope: annotation-based null analysis, resource leak analysis, ECJ options (`-warn:`, `-err:`, `-info:`, `-properties`, ...) and ECJ-only warnings.
- **OpenJDK jtreg langtools tests**: GPL, never vendored; fetched at test time, run locally.
- **Real projects**: the project ladder below, build with Merapi, run the project's own test suite.
- **Fuzzing**: parser and class file reader fuzzed with `cargo fuzz`.
- CI (GitHub Actions): unit tests, fixture oracle, small projects, benchmarks, on Linux/macOS/Windows and JDK 21/25/latest. Locally: jtreg, JDT corpus, big projects.

## 5. Project ladder

The rungs are taken from ecj-non-regression-test's `projects.json`, so each one is measured by the same runner, against `javac` and ECJ. Each rung must build with Merapi and pass its own tests; the final rung is the whole of `projects.json`.

1. Hand-written fixtures and `Hello World`.
2. Apache Commons CLI.
3. Apache Commons Lang 3.
4. Apache Commons Collections 4 (heavy generics).
5. Jackson Core and Databind.
6. Guava.
7. JUnit 5.
8. A Lombok + MapStruct project (annotation processing).
9. A project built with Error Prone (`-Xplugin`, `com.sun.source`).
10. Spring Framework.
11. The JDK modules built by ecj-non-regression-test (`java.base`, `java.xml`, `java.net.http`, `java.desktop`).
12. Every project of ecj-non-regression-test that `javac` compiles.

## 6. Milestones

| Milestone | Content | Exit criteria |
|---|---|---|
| M0 Foundations | Workspace, spans/interning/arenas, diagnostics renderers, CI, oracle harness, benchmark harness. | CI green on 3 OSes; harness compares a fixture with `javac`. |
| M1 Hello World end to end | Lexer + full Java 25 parser (error-tolerant), class file writer, jimage reader, minimal resolution, codegen with StackMapTable, CLI skeleton. | `Hello World` and simple arithmetic/loops compile and run; faster than cold `javac`. |
| M2 Core language | Classes, interfaces, fields, methods, constructors, statics, arrays, control flow, exceptions, strings, constant folding, definite assignment, overloads (non-generic). | JDT/jtreg subset for these features matches `javac`; rung 2. |
| M3 Types and generics | Generic declarations, signatures, wildcards, capture, JLS 18 inference, bridges, raw types, unchecked warnings. | Rungs 3 and 4. |
| M4 Nested and functional | Inner/local/anonymous classes, nestmates, lambdas, method references, enums, records, sealed, var. | Rungs 5 and 6. |
| M5 Modern Java | Pattern matching (`instanceof`, switch, records, unnamed), switch expressions, text blocks, flexible constructor bodies, module imports, preview features of the latest JDK. | jtreg langtools for these features. |
| M6 Modules and releases | `module-info.java`, `--module-path`, `--add-*`, `ct.sym`, `--release 8..latest`, multi-release outputs. | Modular test projects; `--release 8` builds of rungs 2-4. |
| M7 Full CLI and lints | Every `javac` option, all `-Xlint` categories, `-Werror`, `-h` headers, `-parameters`, `-g` variants, javac-format diagnostics. | Option parity table complete; rung 7. |
| M8 JVM bridge | Embedded JVM, annotation processing rounds, `javax.lang.model`, `com.sun.source`, `-Xplugin`, `javax.tools` jar. | Rungs 8 and 9; Maven and Gradle integration documented. |
| M9 Scale | Incremental/daemon mode, memory and parallelism tuning, warm-`javac` benchmark. | Rung 10; faster than warm `javac` on rungs 3-6. |
| M9b ECJ mode | Annotation-based null analysis, resource leak analysis, ECJ command-line options, messages and warnings, JDT Core runner. | ECJ-specific test classes (`NullAnnotationTest`, `ResourceLeakTests`, `BatchCompilerTest`, ...) pass in `ecj` mode. |
| M10 Completeness | Remaining jtreg and JDT failures, JDK modules, the whole ecj-non-regression-test corpus. | Rungs 11 and 12; jtreg langtools pass rate tracked toward parity; JDT Core compiler suite passes in `ecj` mode. |
| M11 Java 28 | JDK 28 early-access support: `--release 28`/`-source 28`, its `ct.sym` and class file version, the language features and preview features of JDK 28 as they land in the EA builds, javac 28's diagnostics and lints. | The oracle runs against `javac` 28 EA; JDK 28 jtreg langtools tests for the new features pass. |
| M12 Speed and memory | A final optimization pass on wall time, CPU and memory footprint, measured on the ladder rungs, the in-process Maven mode, the daemon and the ecj-non-regression-test corpus: profile every phase (perf, samply, heap profiles), cut allocations and resident memory (about 200 MB resident for 2.2 MB of sources on Jackson Core today), serial work, per-invocation costs and the embedded JVM's startup and JIT. | At least 6x warm `javac` on every rung 3-6 (CLI and in process), lower peak RSS than today on every rung, no rung slower than before. |

### Status (2026-12-02)

| Milestone | Status | Measured |
|---|---|---|
| M0 | Done | CI green on Linux x86_64/aarch64, macOS, Windows, JDK 21 and 25. |
| M1 | Done | Hello World and the basic fixtures run under `-Xverify:all`. |
| M2 | Done | Oracle fixtures identical to `javac`. |
| M3 | Done | Oracle fixtures identical to `javac`. |
| M4 | Done | Oracle fixtures identical to `javac`. |
| M5 | Done | jtreg positive runner (`tests/jtreg-positive.sh`): 885/923 (95%). |
| M6 | Done | `--release 8..27` through `ct.sym`, `-source`/`-target` validation, `module-info` compilation, module graph, `--module-path` (exploded, modular and automatic jars), `--module-source-path`, `-m`, `--add-modules`/`--add-exports`/`--add-reads`/`--limit-modules`/`--patch-module`, `--upgrade-module-path`, `--system`, the single module inferred from `module-info.java` on the source path or `module-info.class` in the class output, javac's package visibility diagnostics, multi-release jars read for the target. Rungs 2-4 built by Maven with Merapi and `maven.compiler.release=8` (JDK 21 and 27): Commons CLI 994 tests, Commons Lang 3 92032 (JDK 21) / 100939 (JDK 27) tests, Commons Collections 4 22257 tests, all passing except the 9 `FastDatePrinterTimeZonesTest` failures that javac's build has too (time zone data of the test JDK). |
| M7 | Done | Option parity table in `docs/javac-options.md`: every javac option is parsed and validated like `Option`/`Arguments`; `-Werror`/`-Werror:`, `-Xmaxerrs`/`-Xmaxwarns`, `-nowarn`, `-Xdiags`, `-Xstdout`, `-h`, `-parameters`, `-g` keys, `--help-lint`/`-X`. Lint plumbing mirrors `Lint`/`Log`/`WarningAggregator` (defaults, `@SuppressWarnings` by declaration range, aggregated notes, JDK 26 lint deferral, untagged warnings of older javac). Lints done: auxiliaryclass, cast, dangling-doc-comments, dep-ann, deprecation (members and types, javadoc `@deprecated`), divzero, empty, exports, fallthrough, finally, identity (value-based `synchronized`, `@RequiresIdentity`), lossy-conversions, missing-explicit-ctor, opens, output-file-clash, overloads, overrides, path (including manifest `Class-Path`), rawtypes, removal, requires-automatic, requires-transitive-automatic, restricted, serial, static, strictfp, text-blocks, this-escape (javac 21/22 and 25+ analyzers), try, unchecked, varargs, `sun.proprietary`, classfile (`ClassReader`: future attributes, missing annotation methods, unknown enum constants, untagged and outside the lint before javac 27, `InnerClasses` entries inconsistent with source from javac 26, parameter annotation counts from javac 24 with the `MethodParameters`/enum/local constructor heuristics; annotation completers replayed in `Annotate` queue order, class files first read while completing annotations reported where javac reads them, raw output naming javac's `currentClassFile`; javac 21-23 reject mismatched parameter annotation counts as a bad class file (`ClassReader.readParameterAnnotations`/`setParameters`: `bad.runtime.invisible.param.annotations`, or `bad.class.file` from an `ArrayIndexOutOfBoundsException`), reported as `cant.access` where the class or its owner is first named (imports, qualified and simple type names), like a class file containing the wrong class; remaining divergences: javac then leaks the stale `parameterAnnotations` into the next class it reads, breaking classes such as `java.lang.Object` in an order only javac's lazy completion of every class, JDK classes included, determines (`ClassReader.readParameterAnnotations` throws `bad.runtime.invisible.param.annotations` without resetting `parameterAnnotations`; fixed in javac 24 by JDK-8334870, which resets it; fixtures use -nowarn there, and `lints/classfile-order-imports` and `lints/classfile-order-shared-imports` stay `min-jdk 25`: by the owner's decision this javac bug is not emulated); classfile warnings are interleaved with attribution diagnostics in the order javac first completes each class). Lint fixtures give javac's exact stderr with JDK 21, 25, 26, 27 and 28; costly lints only run when enabled. `-XDrawDiagnostics` done like `RawDiagnosticFormatter`: every message carries its `compiler.properties` key and raw arguments (nested fragments, kind names, qualified types, deferred argument positions), checked by the raw oracle (`tests/fixtures/expected-raw-<feature>.txt`: JDK 21 538/612 fixtures, 25 544/616, 27 554/636; remaining gaps are Merapi's verbose inference and method reference explanations, see `docs/javac-options.md`). Rung 7 done: JUnit 5 r5.11.4 (not in `projects.json`) built by Gradle forked to Merapi with its `-Xlint:all -Werror` (51 `JavaCompile` tasks including the `--module-source-path`/`--patch-module` `compileModule` ones; `-Xlint:-path` added for javac and Merapi since forking puts non-existent class path entries on the command line) and its tests pass: 4943 tests, 110 skipped, 0 failures in `jupiter-tests`, `platform-tests` and `junit-vintage-engine`, the same totals as the same build forked to javac 21 (`platform-tooling-support-tests` and `documentation` excluded: they need external tools). Supertype cycles: by the owner's decision, the cascade javac derives from a cycle is not emulated. `Check.noteCyclic` (`handleCyclic` in later JDKs) replaces each supertype of the class on the cycle with `Types.createErrorType(ClassSymbol)`, which makes the supertype symbol erroneous (kind `ERR`, `ErrorScope` members, `ErrorType` type) for the rest of the compilation. For an interface on the cycle that supertype is `java.lang.Object`. After that, members inherited from a poisoned class are no longer found (`Resolve.findMethod`), and `Object` written as a type no longer resolves. `Infer.checkCompatibleUpperBounds` rejects every inference variable bounded only by `Object`, because `syms.objectType.isErroneous()` becomes true. `Types.asSuper` loses its `Object` shortcut, so method arguments and non-identifier assignments to `Object` fail when the supertype chain reaches an erroneous class; identifiers and method calls stay silent, since `Attr.checkIdInternal` returns early when `pt.isErroneous()`. The code is already rejected by both compilers, and Merapi reports the same cycle error. For binary cycles it also reports the `Object` type errors. The reference fixtures pin this gap: their javac 27 output is identical on JDK 21, 25, 26 and 28, and none of them is in the expected lists. `errors/cyclic-object-cascade-members` (interface cycle, then `hashCode()`, `r.toString()` and `new Object()`): javac 6 errors, Merapi 1. `errors/cyclic-object-cascade-inference` (`<Z> g(Z)`, `new ArrayList<>()`, `List.of`, `Collections.emptyList()`): javac 5, Merapi 1. `errors/cyclic-class-member-lookup` (class cycle, then `toString()` inherited through it): javac 2, Merapi 1. `errors/bad-class-file-anon-supertype-cycle-object-cascade` (binary cycle, then `m(a)`, `new pc.A() {}` assigned and passed to `Object`): javac 7, Merapi 3. |
| M8 | Done | `merapi-jvm`: lazy embedded JVM, Java bridge compiled at build time and defined from memory; annotation processing through the javac host (`docs/jvm-bridge.md`), generated sources compiled natively, `processing/*` oracle fixtures identical to `javac`; units edited by Lombok or other tree-editing processors re-emitted with their line numbers. Rung 8: Baeldung's `mapstruct`, `mapstruct-2` and `mapstruct-3` (Lombok + MapStruct, Maven with `<fork>`) build with Merapi and pass their 174 tests. `-Xplugin` through the host (Error Prone 2.50 on Commons Lang: the same 88 errors and 100 shown warnings as javac, same wall time). Rung 9: Guava at the ladder commit compiles (1911 class files, the same 76 warning lines as javac 21), and Spring Framework (rung 10, M9) builds with its Error Prone 2.9 + NullAway `-Xplugin` through the host. `merapi-api.jar` + `merapi_jni`: Merapi as a `javax.tools.JavaCompiler` (same results and diagnostic positions as `JavacTool` on the test cases), running processing and plug-ins in the calling JVM and delegating to `JavacTool` for non-file inputs; `merapi-maven.jar` (plexus `compilerId` `merapi`) runs it in the Maven JVM (`tests/maven`). Maven and Gradle integration documented in the README. |
| M9 | Done | Warm-`javac` benchmark (`tests/bench/rungs.sh`, `tests/bench/warm.sh`): Merapi is faster than warm `javac` on rungs 3-6, 5.6x to 17.6x for the CLI and 5.8x to 14.5x in process (table below). Rung 10: Spring Framework 6.2.8 built by Gradle 8.14.2 forked to a Merapi JDK (`scripts/merapi-jdk.sh` over JDK 21, toolchain 21 for every task, `-Werror` removed for both compilers since `javac` 21 also fails on its `serial`/`deprecation` lints, `-J--add-exports` for Error Prone): the 57 `JavaCompile` tasks that have sources (`compileJava`, `compileTestJava`, `compileTestFixturesJava`, `compileJmhJava`, the multi-release `compileJava21Java`/`compileJava21TestJava`) pass with the same warnings as `javac` except the `[path]` warnings for `Class-Path` manifest entries (known gap of M7), and the tests compiled by Merapi give the same results as the `javac` build: `spring-core` 5098 tests and 5102 in `java21Test` (30 skipped each), `spring-context` 4048 (61 skipped), no failure. CLI daemon with a warm host JVM for processors and plug-ins (`docs/jvm-bridge.md` §9). Next: the owner's target of 6x warm `javac` on every rung (jackson-core is at 5.6x/5.8x: per-invocation costs, see below), then incremental compilation steps 2-3: a parse-tree cache across compilations, and Zinc/ECJ-like recompilation of the dependents of the classes whose API hash changed. |
| M9b | In progress | JDT Core runner (`tests/jdt`, `docs/ecj-mode.md`): the regression tests of `org.eclipse.jdt.core.tests.compiler` run against `merapi --mode=ecj`. A patched `AbstractRegressionTest.runTest` and `AbstractBatchCompilerTest.invokeCompiler` delegate compilation; ECJ's own log comparison and `TestVerifier` stay in place; each Merapi process is capped at 2 GB. ECJ's batch command line is ported from `Main.configure`: `-warn:`/`-err:`/`-info:` tokens, `-properties`, compliance flags, `-d none`, `-proceedOnError`, `-failOnWarning`, `-maxProblems`, classpath brackets, usage and version texts. Messages and options come from tables generated from the ECJ build. Problem severities come from the ECJ options map, keyed by the problem's irritant. Problems are printed per unit in source order. Measured at compliance 21 with JDK 25 (ECJ itself: 292/300, 178/179, 368/368 and 98/98 on the first four): `NullAnnotationTest` 91/300, `ResourceLeakTests` 86/179, `BatchCompilerTest` 151/368, `Compliance_1_5` 58/98, `NullReferenceTest` 275/595, `GenericTypeTest` 697/1496, `LambdaExpressionsTest` 270/302, `SwitchPatternTest` 194/374, `RecordsRestrictedClassTest` 162/440. All classes together: 6513/13752 (47%); 6799/13783 (49%) once the ECJ-only warnings enabled by the test bases are reported (unused private members, locals and imports, `@SuppressWarnings`, hiding, raw types, dead code, Javadoc references). Out of scope by user decision (2026-12-08): the 594 failures that compare ECJ's own disassembled bytecode ("unexpected bytecode sequence" / "Wrong contents", `checkDisassembledClassFile`) do not count toward the target, since `ecj` mode keeps emitting javac's bytecode; the classes are listed in `docs/ecj-mode.md`. Excluding them: 6799/13189 (51.6%). Every other test stays at the 100% target. With the port of ECJ's flow and null analysis (`ecjflow`, `docs/ecj-mode.md` section 4): 7565/13783 (54.9%) raw, 7565/13189 (57.4%) without the bytecode comparisons; `NullReferenceTest` 581/595, `NullReferenceTestAsserts` 28/32, `FlowAnalysisTest` 82/118. With unnecessary casts and the resource leak analysis (`ecjflow/leak.rs`, `docs/ecj-mode.md` section 5, including the `@Owning` annotation mode): 7888/13783 (57.2%) raw; `ResourceLeakTests` 169/179, `ResourceLeakAnnotatedTests` 184/214, `CastTest` 84/102. Next: `@Owning` field trackers and contract checks, the remaining problem ranges and messages, then annotation-based null analysis. The runner found two Merapi hangs, now fixed in javac mode too: cyclic inheritance through static imports, which grew past 12 GB, and record pattern instantiation on a raw type variable bound, which spun forever. |
| M10 | In progress | jtreg langtools (JDK 27, `test/langtools/tools/javac` of the local JDK checkout, 2 jobs, Merapi capped at 2 GB): positive runner (`tests/jtreg-positive.sh`) 1039/1044 (99.5%), left: `T8177097b` (capture of a method reference's return type), `IntersectionFunctionalButComponentsNotTest` (functional descriptor of an intersection whose components are not functional), 3 tests whose `@run` class is compiled by another `@compile` line (runner limit); negative acceptance runner (`tests/jtreg-negative.sh`, replays every `@compile` line, compares error/no error until raw diagnostics land) 970/1139 (85%), 166 accepted negatives, mainly `-Werror` lints (20), inherited clashes (`types.incompatible`, `name.clash.same.erasure.no.override`: `Check.checkClashes` over the members closure), type annotation checks in method bodies, `ref.ambiguous`. Rung 11: `java.base`, `java.xml`, `java.net.http`, `java.desktop` of JDK 25 (sources of `~/git/stress-jdk/src`, `--patch-module`, as `compile-jdk.sh`) compile with Merapi without errors, 3.6 s/1.5 s/0.3 s/2.0 s against 40 s/17 s/8 s/36 s for `javac` 25, at most 1.2 GB resident; the same classes as `javac` except `module-info.class` (javac compiles the patch directory's `module-info.java` implicitly), and `javap -p -s` shapes identical for `java.xml` and `java.net.http`, on 2026-12-10 the same measurement on current JDK sources: `java.base` compiles with both compilers to exactly the same 7424 class files, and the lambda/anonymous/accessor method names match javap class for class (only constant pool order differs); `java.desktop` differences (`access$` numbering, one kept `this$0`) from the earlier measurement were not re-measured. Rung 12: the ecj-non-regression-test campaign (`~/nrt-campaign/REPORT.md`, 2026-11-29) had 748/1000 projects done, 85.9% of the comparable ones compiling with Merapi; not rerun here. Update 2026-12-10 (rates above measured 2026-12-07): the inference false-accepts T6638712a-e are fixed (post-instantiation re-check of standalone arguments in `Infer.instantiateMethod` order), `-XDfailcomplete` completion points match javac (`T6794959` field types at enter, `T5024091` StringBuilder for inline concatenation, incl. `+=` and targets below major 53), and switch pattern bindings end their LocalVariableTable ranges at the case end. Still failing: `MinContextOpTest` (nested poly argument re-check after the merged context solves), primitive patterns for preview 23-27 remain unimplemented. |
| M11 | In progress | JDK 28-ea+27 (2026-12-04, `~/jdks/jdk-28-ea`): `-source`/`-target`/`--release 28`, class file major 72, `--release 8..27` from its `ct.sym`, `--enable-preview` only with `--release 28` (`JDKPlatformProvider`). javac 28 emulation: primitive patterns preview removed (`selector type ... is not allowed`, class-or-array and `not applicable` errors, no primitive type tests in record patterns), `missing case:`/`missing cases:`, `case _ when` rejected, `synchronized (null)`, early reads of `this.f`/`C.this.f` and through `super`/nested classes, `value` as a restricted type name. JEP 401 value classes (preview): `value` modifier, flags and checks, strict fields of value classes and records (flow error before `super()`), late `super()` (`SuperThisChecker`), early construction context of value classes and records, captured locals and outer instances in their initializers, local proxy variables and larval frames, `InnerClasses` identity bit, `LoadableDescriptors`, the JDK's `META-INF/preview` classes, serial lints of value classes, `preview.feature.use.classfile` for class path and platform class files, "declared using a preview feature" warnings (record components included). jtreg sweeps with `--enable-preview --release 28` (`tests/jtreg-harness.sh`, jtreg's `-compilejdk` with merapi as `bin/javac`, so `@modules`, `@library`, `@build`, processors and `/ref` outputs run as in the JDK): `patterns`, `switchextra`, `switchexpr`, `switchnull`, `SuperInit`, `valhalla`, `lint` agree with javac, except `patterns/Annotations` (type annotations inside method bodies are now generated: locals and patterns, catch clauses, lambda parameters, casts/instanceof/new/array expressions, invocation type arguments, method/constructor references and the INNER_TYPE propagation of anonymous classes; remaining losses are the mref-to-lambda path, intersection casts and deeper declarator-dimension paths) and `valhalla/value-objects/ValueCreationTest` (it checks javap's constant pool indexes, and merapi does not follow javac's constant pool order); `patterns/T8332463b` fails with the EA javac itself. Found and fixed through them: raw `Messager` output, the `source.no.*` release note fragments (javac 22+), launcher `-J` options with a separate value, `jdk.internal.ValueBased`/`RequiresIdentity` on source declarations (`--patch-module java.base`), once-per-compilation `reifiable.types.instanceof`, `yield` statements after a switch expression below `-source 14`, `illegal.ref.to.restricted.type` warnings, captured types in unchecked cast warnings, receiver parameters of local classes in a prologue. Human-readable diagnostics qualify clashing class names per diagnostic like `RichDiagnosticFormatter.ClassNameSimplifier`. javac 21's `Lower` capture of the constructor's outer instance (`val$this$n`) by anonymous classes is reproduced for javac 21. The `Analyzer` jtreg tests `DoNoRunAnalyzersWhenException` and `TestGetScopeResult` do not apply: they replace javac's internal `Attr`/`Analyzer` components through its `Context` (crashing `Attr`, `JavacTaskImpl` scopes), which a different compiler cannot provide. `-XDfind` (`Analyzer`): the diamond, lambda, method and local analyzers, queued per class and flushed after flow like `JavaCompiler.flow`, rewrites reattributed with javac's version differences (`var` rewrite up to javac 26, explicit constructor calls from javac 22, synthesized generic anonymous constructors); the `-XDfind` jtreg tests agree with javac, and `-XDfind=all` leaves every fixture's class files unchanged. Lower's `no.encl.instance.of.type.in.scope` errors are reported after flow, and dropped when earlier errors stop the compilation, as `CompileStates` does. javac's foreach over a type variable bounded by `G<?>` uses the formal bound only the first time (later loops, including javac's own speculative reattributions, see `Object`); ECJ mode keeps the formal bound. Oracle with `javac` 28 EA: 942/944 fixtures (30 need another JDK), raw diagnostics 890/944 (`expected-raw-28.txt`). Missing: `RichDiagnosticFormatter`'s `where T is a type-variable` clauses are only produced by the diagnostics that build them explicitly (an `incompatible types` error naming a class type variable has none); code type annotations and javac's constant pool order (above); the order of several `preview.feature.use.classfile` warnings under `-Xlint:preview` follows merapi's eager header completion, not javac's lazy class reading (a nested record loads `java.lang.Record` before the outer class member types). Update 2026-12-10: type annotations inside method bodies are generated (see above); the implicit constructor of a class with no explicit constructor gets no LineNumberTable entry like javac; `-XDstringConcat=inline` is honored by the code generator. |
| M12 | Not started | |

#### Warm-`javac` benchmark (2026-12-02)

`tests/bench/warm.sh` at `5478e9b`, release build, JDK 21, 12 CPUs (6 cores), idle machine. Cells: wall / CPU (user + sys) / peak RSS. `javac` cold: best of 10 processes; warm: best of iterations 8-19 in one JVM through `javax.tools` (`WarmBench`). Merapi CLI: best of 20 runs (hyperfine, wall only; CPU and RSS from `/usr/bin/time`); in process: `MerapiCompiler` through JNI, same protocol as warm `javac`.

| Rung | Files | `javac` cold | `javac` warm | Merapi CLI | Merapi in process | CLI / warm | In process / warm |
|---|---|---|---|---|---|---|---|
| Commons Lang 3 | 264 | 2560 ms / 10.5 s / 291 MB | 589 ms / 920 ms / 981 MB | 75 ms / 660 ms / 222 MB | 85 ms / 630 ms / 419 MB | 7.8x | 6.9x |
| Commons Lang 3 tests | 364 | 6790 ms / 27.5 s / 726 MB | 3594 ms / 4840 ms / 1493 MB | 205 ms / 2000 ms / 343 MB | 248 ms / 2180 ms / 549 MB | 17.6x | 14.5x |
| Commons Collections 4 | 367 | 2700 ms / 11.1 s / 288 MB | 693 ms / 1080 ms / 889 MB | 87 ms / 750 ms / 200 MB | 97 ms / 770 ms / 403 MB | 8.0x | 7.1x |
| Jackson Core | 140 | 1760 ms / 7.1 s / 245 MB | 346 ms / 480 ms / 694 MB | 62 ms / 510 ms / 215 MB | 60 ms / 460 ms / 416 MB | 5.6x | 5.8x |
| Jackson Databind | 577 | 3710 ms / 15.4 s / 383 MB | 1145 ms / 1500 ms / 1129 MB | 162 ms / 1500 ms / 295 MB | 185 ms / 1520 ms / 556 MB | 7.1x | 6.2x |
| Guava | 611 | 5260 ms / 22.2 s / 437 MB | 2054 ms / 3230 ms / 1160 MB | 216 ms / 2050 ms / 311 MB | 251 ms / 2220 ms / 580 MB | 9.5x | 8.2x |

`--times` of the two weakest rungs (CLI): Jackson Core 58 ms: arguments 5.3, parse 13.0, model 3.0, enter 3.0, complete 7.2, attribute 14.7, flow 2.7, lower 3.6, generate 5.5; Jackson Databind 155 ms: arguments 10.5, parse 16.2, model 3.6, enter 12.4, complete 21.1, attribute 61.7, flow 3.6, lower 10.3, generate 14.4. On Jackson Core the main thread is on CPU for about 16 ms (enter, `complete_all`, module and platform opening) and the rest is parallel phases bounded by 6 physical cores. With 12 threads, reading the sources takes 4.6 ms against 2 ms with one thread and parsing 12.7 ms against 7 ms with 6 threads: the first touches of mimalloc's transparent huge pages (about 100 faults of 2 MB, 140 ms of system CPU per run) are paid in the early parallel phases. Turning them off (`MIMALLOC_ALLOW_THP=0`) halves that system time and speeds up read and parse, but slows the later phases and the process exit, for a slightly worse wall time. The remaining levers are the memory footprint (about 200 MB resident for 2.2 MB of sources) and the serial enter/complete work, whose import resolution depends on the completion order.

Run `JAVA_HOME=/path/to/jdk MERAPI_BIN=/path/to/merapi tests/bench/rung11.sh /path/to/extracted/src [module...]` with the matching JDK `src.zip` extracted into a directory containing `java.base/module-info.java` and its sibling modules. The script compiles the same patch sources into fresh directories, checks implicit module descriptor generation, and compares class lists and `javap -p -s` declarations. To compare existing output trees, run `python3 tests/bench/compare-classes.py --javap "$JAVA_HOME/bin/javap" reference candidate`.

The oracle compares 244 fixtures with `javac` 27 (and the 223 that run on JDK 21 with `javac` 21): acceptance, diagnostics lines, `javap` shapes, annotation attributes and runtime output; all are identical.

A triage of 10 real projects (Apache Commons, Gson, Jsoup) found 3 silent miscompilations, all fixed, and 13 error families, most fixed. The ladder rungs have not yet been measured with the ecj-non-regression-test runner.

Known gaps: type annotations inside method bodies are emitted for locals and patterns, catches, lambda parameters, casts/instanceof/new/array expressions, invocation type arguments, method/constructor references and anonymous-class INNER_TYPE propagation (remaining losses: the mref-to-lambda path, intersection casts, deeper declarator-dimension paths); primitive patterns are not implemented (they must stay preview-only in javac 23..27: javac 28 removes them, JDK-8397218); `var` below source 10 is an ordinary type name with javac's warning for locals, fields and type arguments only, and the parser still rejects `var` arrays and classes named `var` there; with `-g`, `LocalVariableTable` ranges have been aligned on javac for switch pattern bindings (they end at the case end, `Code.setUndefined`), other alive-range ends may still differ; some `LineNumberTable` entries still differ (Guava: 140 classes, e.g. lambda bodies in field initializers); a boxed postfix operator on a qualified super field uses one inc/dec accessor where javac's `lowerBoxedPostop` uses a getter and a setter; `sun.proprietary` warnings follow the source order instead of javac's completion-driven `todo` order (Guava); `ecj` mode (M9b): no annotation-based null analysis yet, no `@Owning` field trackers; classpath access rules are parsed but not enforced; ECJ's bytecode is not reproduced.

Milestones overlap: once M1 lands, front-end, type system, codegen and test corpora progress in parallel worktrees.

## 7. Working mode

- Claude works autonomously and continuously on this plan, self-relaunching, using the full Max 5x quota; the user follows through commits.
- Direct commits on `main`, each reviewed with `/code-review` before push.
- Parallel agents in isolated git worktrees, one per crate/area, never two on the same files.
- Every design decision and language rule is grounded in the sources, cited in the commit message, with any deliberate divergence stated:
  - the JLS and JVMS of the targeted versions (docs.oracle.com/javase/specs);
  - `javac`: `~/git/jdk` (sparse clone of openjdk/jdk: `src/jdk.compiler`, `src/java.compiler`, `test/langtools`);
  - ECJ: `~/git/eclipse.jdt.core` (compiler and `org.eclipse.jdt.core.tests.compiler`);
  - the tests of both, which show the edge cases and the expected diagnostics.
- From M1 on, ecj-non-regression-test gets a `merapi` label, and its results drive the priorities: the most frequent failure families first.
- Progress is tracked in this file: each milestone gets a status and the measured pass rates.

## 8. Risks

- Scope: level 3 is very large; the milestones keep the compiler usable at every step.
- JLS 18 inference and overload resolution are the main compatibility risk: ported carefully from the specification, cross-checked with `javac` and ECJ.
- Annotation processors relying on `javac` internals (Lombok) need a faithful `com.sun.tools.javac` facade, not just the public API.
- JNI on four platforms: JVM discovery (`JAVA_HOME`, `libjvm` location) differs per OS.
- Usage limits may throttle progress; work is split into small, resumable tasks.

## 9. Rusty-JavaC audit

[Rusty-JavaC](https://github.com/Eatgrapes/Rusty-JavaC) (MIT, 0.2.3, ~17.6k lines, 119 commits in May 2026, inactive since) was audited on 2026-11-27, built and tested, and run on small programs compared with `javac`.

Findings:

- Single crate, sequential file-by-file compilation, one top-level class per file, string-based type model.
- No JDK class reading (no jimage, no `ct.sym`, no `--release`, no modules): JDK API and class hierarchy are hand-written tables.
- No generic inference, no flow analysis, no definite assignment, no member/local classes, no method references, no switch patterns.
- Backend delegated to `rust-asm`, whose frame computation uses a hard-coded class hierarchy (wrong frames for user classes).
- Tests only check that `javac` accepts the fixtures; produced bytecode is never run or compared.
- Small generic, lambda, inner-class and pattern programs hang, fail with `VerifyError`, or are rejected.

Decision: **start from scratch**, no code copied. Ideas kept: a `logos` lexer and a `rowan` lossless syntax tree (as in rust-analyzer) for the error-tolerant front-end; rustc-style diagnostics. StackMapTable frames are computed by Merapi from its own type model, as `com.sun.tools.javac.jvm.Code` does in `javac`.
