# javac option parity

Every option of `com.sun.tools.javac.main.Option` (JDK 28) and its status in Merapi's `javac` mode.
Status values: **done** (same behaviour as javac, covered by oracle fixtures or driver tests),
**partial** (some checks or effects missing), **accepted** (recognized, with no native effect;
validation may differ), **planned** (milestone in parentheses).

## Standard options

| Option | Status | Notes |
|---|---|---|
| `@<file>` | done | Argument files, `JDK_JAVAC_OPTIONS`. |
| `-A<key>[=<value>]` | done | Passed to the processors run by the javac host (`docs/jvm-bridge.md`). |
| `--add-modules` | done | M6. |
| `--boot-class-path`, `-bootclasspath` | partial | Validated against `--release`/`-source` like `Arguments`; not used for lookup. |
| `--class-path`, `-classpath`, `-cp` | done | `CLASSPATH` fallback. |
| `-d` | done | Module subdirectories in multi-module mode. |
| `-deprecation` | done | Same as `-Xlint:deprecation`. |
| `--enable-preview` | done | Preview features depend on the JDK: string templates on 21–22, primitive patterns on 23–27, value classes on 28 EA. See [feature gates](../crates/merapi-check/src/features.rs). |
| `-encoding` | done | |
| `-endorseddirs`, `-extdirs` | partial | Validated, not used for lookup. |
| `-g`, `-g:none`, `-g:{lines,vars,source}` | done | Keys combine like `G_CUSTOM`; invalid keys are rejected. |
| `-h <dir>` | done | JNI headers like `JNIWriter` (driver test against javac). |
| `--help`, `-help`, `-?` | done | javac's text in `javac` mode. |
| `--help-extra`, `-X` | done | |
| `-implicit:{none,class}` | done | |
| `-J<flag>` | done | Options of the embedded JVM, started only for processors and plug-ins. Read by the launcher, so refused in an `@argfile` or `JDK_JAVAC_OPTIONS` since JDK 18 and ignored there before. |
| `--limit-modules` | done | M6. |
| `--module`, `-m` | done | M6. |
| `--module-path`, `-p` | done | M6. |
| `--module-source-path` | done | M6. |
| `--module-version` | done | |
| `-nowarn` | done | Keeps mandatory (aggregated) and strict warnings, like `Log.emitWarnings`. |
| `-parameters` | done | `MethodParameters` with names (runtime fixture). |
| `-proc:{none,only,full}`, `-processor`, `--processor-path`, `-processorpath`, `--processor-module-path` | done | Processors need a JDK 21 or later. JDK 21–22 can discover processors implicitly on the class path. JDK 23+ requires an explicit request such as `-proc:full`. `-proc:none` disables processing. See [the host and probe](jvm-bridge.md#compilations-no-processor-claims). |
| `-profile` | accepted | Value and target validated like `Arguments`; the profile does not limit the API. |
| `--release` | done | M6, `ct.sym`. |
| `-s` | done | `Filer` source output. |
| `--source`, `-source` | done | |
| `--source-path`, `-sourcepath` | done | |
| `--system` | done | M6: the image of the given JDK, `none` for no system modules; checked like `Locations.SystemModulesLocationHandler`. |
| `--target`, `-target` | done | |
| `--upgrade-module-path` | done | M6: its modules replace the system modules of the same name, like `ModuleFinder`. |
| `-verbose` | accepted | No verbose output. |
| `--version`, `-version`, `--full-version`, `-fullversion` | done | |
| `-Werror` | done | `warnings found and -Werror specified` where `JavaCompiler.errorCount()` reports it. |
| `-Werror:<key>(,<key>)*` | done | Only warnings of these categories count (`werrorLint`). |

## Extra options

| Option | Status | Notes |
|---|---|---|
| `--add-exports`, `--add-reads`, `--patch-module` | done | M6. |
| `--add-opens` | done | Warning `addopens.ignored` like javac. |
| `--default-module-for-created-files` | done | Passed to the javac host. |
| `--disable-line-doc-comments` | accepted | |
| `-Djava.endorsed.dirs=`, `-Djava.ext.dirs=` | partial | Validated like `-endorseddirs` and `-extdirs`, not used for lookup. |
| `--help-lint` | done | |
| `-Xbootclasspath:`, `-Xbootclasspath/a:`, `-Xbootclasspath/p:` | partial | Validated, not used for lookup. |
| `-Xdiags:{compact,verbose}` | done | Compact rewriting of single-candidate argument mismatches (`MethodResolutionDiagHelper`). |
| `-Xdoclint`, `-Xdoclint:`, `-Xdoclint/package:` | accepted | Values validated like `DocLint.isValidOption`; no doclint checks. |
| `-Xlint` | done | Every category. |
| `-Xlint:<key>(,<key>)*` | done | Set semantics of `Options.getLintCategoriesOf`, `all`, `none`, `-key`, aliases. |
| `-Xmaxerrs`, `-Xmaxwarns` | done | Non-positive values mean unlimited, ill-formed numbers are ignored, `count.*.recompile` lines. |
| `-Xpkginfo:{always,legacy,nonempty}` | done | |
| `-Xplugin:` | done | Plug-ins need a JDK 21 or later. They run in the javac host up to `FLOW`, in parallel with the native compilation (`docs/jvm-bridge.md`). |
| `-Xprefer:{source,newer}` | partial | `source` is honoured. |
| `-Xprint` | partial | Run by the javac host (JDK 21 or later); its output goes to stdout. |
| `-XprintRounds`, `-XprintProcessorInfo` | partial | Run by the javac host (JDK 21 or later). |
| `-Xstdout <file>` | done | Diagnostics go to the file. |

## Hidden options

| Option | Status | Notes |
|---|---|---|
| `-XD<key>[=<value>]` | partial | `should-stop.*` and `-XDrawDiagnostics` (see [Raw diagnostics](#raw-diagnostics)) honoured. |
| `--should-stop` | done | |
| `--debug`, `--diags` | accepted | |
| `--multi-release`, `--preview-mode`, `--inherit-runtime-environment` | accepted | |
| `-warnunchecked` | done | Same as `-Xlint:unchecked`. |
| `-moreinfo`, `-prompt`, `-doe`, `-printsource`, `-O`, `-Xjcov`, `-XXuserPathsFirst` | accepted | No effect. |

## Merapi options

These options and variables do not exist in javac.

| Option | Effect |
|---|---|
| `--mode={merapi,javac,ecj}` | Compatibility mode. The default follows the name of the executable: `javac` and `ecj` select their mode, any other name `merapi`. |
| `--diagnostics={human,javac,ecj}` | Format of the diagnostics, whatever the mode. |
| `--jobs=N` | Number of worker threads, one per CPU by default. |
| `--times` | Time spent in each phase, on standard error. |
| `-XDmerapi.processing=annotated` | Gives the processors only the annotated units ([conditions](jvm-bridge.md#only-the-annotated-units--xdmerapiprocessingannotated)). |

| Environment variable | Effect |
|---|---|
| `MERAPI_DAEMON=1` | Keeps the host JVM between compilations, on Unix. `MERAPI_DAEMON_DIR`, `MERAPI_DAEMON_IDLE`, `MERAPI_DAEMON_MAX` and `MERAPI_DAEMON_MAX_RSS` configure it ([daemon](jvm-bridge.md#9-cli-daemon)). |
| `MERAPI_CACHE_DIR` | Directory of the files that Merapi keeps between compilations. |

## Lint categories

Defaults, `@SuppressWarnings` support and the aggregated notes follow `Lint.LintCategory` and
`compiler.properties` flags. "done" means the javac checks of the category are implemented and
compared with javac 21, 25, 26, 27 and 28 by fixtures under `tests/fixtures/lints` (exact stderr).
Expensive checks (this-escape, overloads, exports, text-blocks, dangling-doc-comments, path,
output-file-clash) only run when their category is enabled.

| Category | Default | Status | Notes |
|---|---|---|---|
| `auxiliaryclass` | off | done | `Check.checkForBadAuxiliaryClassAccess` on type names; untagged before javac 25 like javac 21. |
| `cast` | off | done | |
| `classfile` | off | partial | `ClassReader` warnings for class path classes read by the compilation: `future.attr` (`AttributeReader.accepts`), `annotation.method.not.found(.reason)` and `unknown.enum.constant(.reason)` (`AnnotationDeproxy`, with javac 27's dropping of the warnings of missing annotation types), reported after attribution in class file path order. Only computed with `-Xlint:classfile`: javac 21-26 also report unknown enum constants without it. Not done: `inconsistent.inner.classes` (javac 27), the parameter annotation count warnings (javac 25+). |
| `dangling-doc-comments` | off | done | `JavacParser` comment queue replayed on the CST (javac 23+), deferred to the declaration's attribution. |
| `dep-ann` | on (source 9+) | done | Javadoc `@deprecated` is read. |
| `deprecation` | off, aggregated | done | Members and types, signatures before bodies; includes `deprecated.annotation.has.no.effect`. |
| `divzero` | off | done | |
| `empty` | off | done | |
| `exports` | off | done | `Check.checkLeaksNotAccessible`; checks exported API types, documented annotations and record component types. |
| `fallthrough` | off | done | |
| `finally` | off | done | |
| `identity` (`synchronization`) | on | done | `synchronized` on value-based classes (`synchronization` before javac 25); javac 25+ `Check.checkRequiresIdentity` for `@jdk.internal.RequiresIdentity` parameters and type parameters read from class files and `ct.sym` (declarations, casts, patterns, instance creations, calls, method references), with javac 25's own-declaration `@SuppressWarnings` gap. `@RequiresIdentity` on source declarations and explicit type arguments of constructors and method references are not checked. |
| `incubating` | on | done | M6. |
| `lossy-conversions` | off | done | Compound assignments and shift counts. |
| `missing-explicit-ctor` | off | done | |
| `module` | on | partial | M6 warnings. |
| `opens` | on | done | `package.empty.or.not.found` (M6). |
| `options` | on for javac's default-enabled warnings | done | |
| `output-file-clash` | off | done | Canonical paths of written class files, like `BaseFileManager.newOutputToPath`. |
| `overloads` | off | done | `Check.checkPotentiallyAmbiguousOverloads`. |
| `overrides` | off | done | `equals` without `hashCode`, varargs overriding. |
| `path` | off | done | Class path, source path and module path elements (`Locations.SearchPath.addFile`), with the manifest `Class-Path` entries of class path jars expanded recursively like `FSInfo.getJarClassPath` (CLI only, like the other path warnings). |
| `preview` | on | partial | Preview notes. |
| `processing` | off | done | Reported by the javac host. |
| `rawtypes` | off | done | |
| `removal` | on, aggregated | done | |
| `requires-automatic`, `requires-transitive-automatic` | off / on | done | `Check.checkModuleRequires` with `Log`'s fallback; untagged before javac 25. |
| `restricted` | off | done | Calls of `@Restricted` methods. |
| `serial` | off | done | `Check.SerialTypeVisitor`: classes (serialVersionUID, serialPersistentFields, instance fields, constructors, serialization method shapes, `Externalizable`), enums (with enum constant bodies), records and interfaces; `Externalizable` methods of enums and records from javac 22. |
| `static` | off | done | |
| `strictfp` | on (source 17+) | done | |
| `text-blocks` | off | done | `TextBlockSupport.checkWhitespace`; suppressible from javac 26. |
| `this-escape` | off | done | `ThisEscapeAnalyzer`, javac 21/22 and 25+ algorithms (23/24 emulated as 25). |
| `try` | off | done | |
| `unchecked` | off, aggregated | done | |
| `varargs` | off | done | Redundant `@SafeVarargs`, unsafe use of the varargs parameter. |
| `sun.proprietary` (not a category) | always | done | Strict: not affected by `-nowarn`, `-Xmaxwarns` or `@SuppressWarnings`. |

## Reporting

- Lint warnings inside a top-level declaration are reported after its attribution, like JDK 26+
  `Log` with `LintMapper`: errors of a class come before its lint warnings. Fixtures depending on
  this order need JDK 26 (`min-jdk`).
- Deprecation, removal and unchecked notes follow `WarningAggregator`, including the
  `.additional` notes once `-Xmaxwarns` is reached.

## Raw diagnostics

`-XDrawDiagnostics` mirrors `RawDiagnosticFormatter`: every message of the catalogs
(`merapi-diag`, `merapi-syntax`, `merapi-check` messages and lint messages) carries its
`compiler.properties` key and the place of each argument in its `raw` template, and diagnostics
print as `File.java:LINE:COL: <key>: <args>` (`- <key>: <args>` without a position), without
source line, caret, `[lint]` prefix or where clause; nested fragments are printed in parentheses
with their `compiler.misc` key, kinds as `kindname.*`, types and symbols by javac's base
`Printer` (qualified names, `compiler.misc.type.captureof: N, ?`,
`compiler.misc.anonymous.class: X`), deferred arguments as `@col` or `@line:col`. Raw
diagnostics imply `-Xdiags:verbose` unless `-Xdiags:compact` is given, as in `Resolve`.
Keys follow the javac version of the JDK in use where they differ (21/25 versus 26+).
Raw output only replaces the javac format: the human and ECJ formats and `DiagnosticListener`
messages stay localized. `-XDrawDiagnostics=<value>` is accepted, like javac's
`options.isSet("rawDiagnostics")`.

Coverage is measured by the `fixtures_raw_diagnostics_match_javac` oracle, which compiles every
fixture with `-XDrawDiagnostics` on both compilers (exact stderr for `exact-stderr` fixtures, the
sorted diagnostic lines otherwise); the matching fixtures are listed in
`tests/fixtures/expected-raw-<feature>.txt` (regenerated with `MERAPI_ORACLE_WRITE_RAW=1`).

Divergences:
- Launcher messages printed by `Main`/`Log.printLines` (invalid flags, missing files, invalid
  releases, `count.*.recompile`) stay plain text as in javac; Merapi-only messages (JVM bridge
  unavailable, javac fallback, code generation failures, `--mode`) have no javac key and are
  printed as plain text too.
- Arguments are rebuilt from the localized fragments Merapi produces: a fragment that no
  `compiler.misc` template matches is printed as text.
- Where Merapi's verbose explanations differ from javac's (some inference and method reference
  failures, declared signatures of constructor candidates), the raw output differs as well.
