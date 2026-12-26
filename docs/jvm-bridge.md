# JVM bridge (M8)

Annotation processors, `-Xplugin` plug-ins and `javax.tools` clients are Java code. Merapi runs
them in a JVM embedded in the `merapi` process through JNI, started only when one of them is
requested. Without processors and plug-ins no JVM is loaded and the native pipeline is unchanged.

## 1. How Java code sees the program

Two designs were considered.

**A. A Merapi facade.** A Java library implements `javax.lang.model` (`Element`, `TypeMirror`,
`Elements`, `Types`, `AnnotationMirror`), `javax.annotation.processing` (`Filer`, `Messager`,
`RoundEnvironment`) and `com.sun.source` (`Trees`, `TaskListener`) over JNI handles into Merapi's
model and syntax trees.

**B. javac as the processing host.** The embedded JVM runs the installed JDK's own `javac`
front-end (`JavacTool` → `JavacTaskImpl`) on the same command line, for the phases the Java code
needs. Processors and plug-ins see javac's real model, trees and internals. Merapi then compiles
the program natively, including the generated sources.

Decision: **B now, A later as an optimisation.**

- Rungs 8 and 9 are Lombok and Error Prone. Both cast to `com.sun.tools.javac` internals:
  Lombok's `LombokProcessor.init` unwraps the environment to `JavacProcessingEnvironment` and edits
  `JCTree`s with `TreeMaker`; Error Prone's `ErrorProneAnalyzer` is a `TaskListener` that needs
  `JCCompilationUnit`, `Symbol`, `Type`, `Context`, `Attr` and `Types`. Those are concrete classes
  of `jdk.compiler`; a facade cannot be substituted for them. NullAway and Checker Framework are
  in the same situation. Only B runs them.
- Exact semantics for free: rounds, deferred diagnostics, `Filer` rules, `-Xprint`,
  `-XprintRounds`, the `processing` lint, `--release` views of the platform, multi-round
  generation of types referenced before they exist. These are the behaviours projects depend on
  and the hardest to reproduce in a facade.
- Cost is paid only by projects with processors or plug-ins, and stays bounded: javac's
  `-proc:only` runs parse, enter and processing but no attribution, flow, desugaring or
  generation, which are most of javac's time. The host runs on its own thread, so Merapi can
  parses the original sources on its rayon workers meanwhile.
- A (the facade, as written in the plan) remains the route for processors that use only the
  public API (MapStruct, AutoValue, Dagger, Immutables) to avoid javac's front-end entirely. It is
  deferred to M9 and can coexist: the host is the fallback whenever a processor or plug-in needs
  javac internals.

The plan's decision row is updated accordingly.

## 2. Embedded JVM

- Crate `merapi-jvm`, `jni` crate bindings. `libjvm` is loaded with `libloading` from the JDK that
  Merapi already uses (`JAVA_HOME`, else the `javac`/`java` on the `PATH`):
  `lib/server/libjvm.so`, `lib/server/libjvm.dylib`, `bin/server/jvm.dll` (loaded with the altered
  search path so its sibling DLLs resolve), with `client` as a fallback. Nothing links against
  `libjvm`, so `merapi` starts without a JDK on the library path.
- Started lazily, once per process (JNI allows one VM per process), on a dedicated thread with
  Merapi's worker stack size, like the `java` launcher which never runs the VM on the primordial
  thread. `-J<flag>` options become VM options (`-J-Xmx2g`, `-J--add-opens=...` that Error Prone
  needs), as the `javac` launcher does.
- The host is only started when a processor can be discovered (see §4), and it starts cheaply:
  C1 only (`-XX:TieredStopAtLevel=1`) when fewer than 500 source files are compiled, since the
  host's work is then short; from 500 files, and with plug-ins, it keeps the default tiered
  compiler of the `javac` launcher, as the processors' run on the program becomes long enough
  for C2 to pay off (on a generated Lombok, MapStruct and Immutables module: 31 files 1.23 s with
  C1 against 1.63 s tiered, 396 files 4.19 s against 4.05 s, 1,500 files 11.1 s against 8.1 s,
  5,640 files 38.4 s against 22.2 s). It also uses a
  dynamic CDS archive of the classes it loads (javac's, the JDK's), kept in Merapi's cache
  directory (`MERAPI_CACHE_DIR`, else the platform cache directory) under a name keyed by the
  JDK (path and `release` file) and Merapi's version. The first run records it with
  `-XX:ArchiveClassesAtExit` into a per-process draft that is renamed into place after
  `DestroyJavaVM`, so concurrent builds never read a partial archive; if a processor keeps a
  non-daemon thread running, Merapi stops waiting after 5 s and exits without the archive, and
  drafts older than an hour are removed. The archive state is decided once per process, and
  the key includes the size and time of `lib/modules`, so a JDK reinstalled in place gets a new
  archive. Later runs map it with `-XX:SharedArchiveFile`. `-J` options come after Merapi's, so
  `-J-XX:TieredStopAtLevel=4` (or any other VM option but `-XX:+UsePerfData`, see below) wins. JVM logging is disabled (`-Xlog:disable`) so CDS messages never
  reach the compiler's output. On the campaign's Pf4j, VertxAuth and Markitdown builds this
  takes the host invocations from 0.43-1.1 s to 0.25-0.75 s, below javac's own time.
- The host runs with `-XX:-UsePerfData` (a divergence from the `javac` launcher: `jps` and
  `jstat` do not see it), placed after the `-J` options so that `-J-XX:+UsePerfData` cannot
  turn it back on (`_JAVA_OPTIONS`, which HotSpot applies after the options it is given, still
  can). HotSpot's `PerfMemory` creates its `hsperfdata` file through
  `open_directory_secure_cwd`, which `fchdir`s the whole process into `/tmp/hsperfdata_<user>`
  and back while the VM starts; Merapi's own threads resolve relative source paths at the same
  time. Merapi also captures the working directory when each compilation starts (per call of
  the driver, so `javax.tools` clients compiling repeatedly in one process are not mixed up)
  and reads files through that directory joined with the path as given, so the system
  resolves `..` after a symbolic link as it does for javac. Files are compared by their
  canonical path (javac's `toRealPath`), with the `\\?\` prefix Windows' canonicalization adds
  removed so that it matches the paths the host returns; a path that cannot be canonicalized
  is compared by its lexically normalized form, which keeps `..` after a drive-relative
  prefix such as `C:..`. Diagnostics keep the spelling of the command line.
- Otherwise the VM is not destroyed: the process ends through `System.exit` with Merapi's exit
  code, as the `javac` launcher does, so processors' shutdown hooks run.
- Java support code lives in `java/merapi-bridge` (package `org.merapi.bridge`). The build script
  of `merapi-jvm` compiles it with the build JDK's `javac -source 21 -target 21` (with
  `--add-exports` for the `com.sun.tools.javac.tree` and `util` packages it extends, whose API
  used here is the same from JDK 21 to 28) and embeds the class files
  in the binary; at run time a small class loader defines them from memory, so no jar is written
  or looked up. Without a JDK 21+ at build time, the build warns and the binary reports that the
  bridge is unavailable when a processor is requested.

## 3. Threading

- All JNI calls are made from the host thread, which owns the VM. Rayon workers never call into
  Java: the native pipeline does not wait on the host until it needs the processing results.
- javac itself is single-threaded per task, as in `JavacTaskImpl`.
- When the facade (A) arrives, Java-to-Rust calls will only read Merapi's model, which is
  immutable after header resolution and `Sync`; handles are indices into arenas, never pointers.

## 4. Annotation processing

Before starting the host, Merapi discovers processors natively over the same search path as
`JavacProcessingEnvironment.initProcessorLoader` (`-processorpath`, else the class path;
`META-INF/services/javax.annotation.processing.Processor` in directories and jars, following
manifest `Class-Path`); `-processor`, `--processor-module-path`, `-Xprint`, class names and
`-Xplugin` always start it. With no processor javac does not process (`atLeastOneProcessor`), so
Merapi compiles natively, and with `-proc:only` prints javac's
`proc.proc-only.requested.no.procs` warning. Maven's compiler plug-in passes `-proc:full` on
every compilation, which is why this matters. When the host runs, attribution does not start
before the rounds end: processors can generate types the sources use and edit trees, so only
parsing overlaps with the host.

Processing follows the default of the JDK Merapi runs on, as a drop-in `javac` must. With JDK 23
and later it is enabled exactly when javac enables it
(`JavaCompiler.explicitAnnotationProcessingRequested`): `-processor`,
`-processorpath`/`--processor-path`, `--processor-module-path`, `-proc:only`, `-proc:full`,
`-A...` or `-Xprint`; never with `-proc:none`. With JDK 21 and 22 processors found on the class
path also run without any option, and javac then prints its `implicit.annotation.processing`
note (an `options` lint note, silenced by `-Xlint:-options` or `-nowarn`), which Merapi prints
too before the host's diagnostics. Lombok projects built on JDK 21 with Lombok only on the class
path rely on this.

The host runs `javac` with the user's command line, with `-proc:only` and `-implicit:none` added
and the Merapi-only options removed, so the rest is javac's own logic:

- Discovery: `JavacProcessingEnvironment.initProcessorLoader` (ServiceLoader on
  `--processor-module-path`, `-processorpath`, else the class path), `-processor` names,
  `-A` options and their validation, `-proc:` modes, `-s` and the `Filer`
  (`JavacFiler`: sources to `SOURCE_OUTPUT`, classes and resources to `CLASS_OUTPUT`, the
  duplicate-file and `FilerException` rules).
- Rounds: `JavacProcessingEnvironment.doProcessing` and `Round`: each round enters the generated
  sources, the final round has `processingOver()`, an error from a processor or an unrecoverable
  error stops processing, deferred "cannot find symbol" errors on types that a later round
  generates are dropped.
- Diagnostics: a `DiagnosticListener` returns javac's diagnostics to Rust with their kind, code,
  file, offset, line, column and message; they are rendered by Merapi's emitter in the selected
  format (javac's format in `javac` mode, so `Messager` output is byte-identical). Only
  diagnostics javac reports for processing are kept (`compiler.*.proc.*`, every error); javac's
  lint warnings on the sources are dropped because Merapi reports its own.
- Errors during processing stop the compilation, as in javac where `JavaCompiler.processAnnotations`
  sets the error state before attribution. `-proc:only` stops after the host.
- Re-entry: the paths of the sources written through the `Filer` (recorded by a forwarding file
  manager) are added to Merapi's source list and compiled natively with the others; class files
  and resources written by processors are already in `-d`, and the class output directory is
  then also searched for types, as javac finds them as entered symbols.

### Cached file manager

`CachingJavacFileManager` uses the index for eligible class path listings and lookups.
It delegates to javac when the index cannot reproduce the requested behavior. In particular,
`disabled` checks `fileManager.deferClose` so javac controls deferred closing, and
`-XDrawDiagnostics` because `RawDiagnosticFormatter.formatArgument` shortens the name of a
`PathFileObject` only. `-Xlint` keeps the index: listings do not matter to the collision checks of
`-Xlint:output-file-clash`, and only `PathFileObject` writes files.
This is separate from the processor discovery probe below.

Javac asks each directory of the class path for each package a source names. `DirectoryNames`
answers from the names of the directories, read once, but only while no processor can create
files: from the first `ENTER` event to the first `ANALYZE` event, outside the rounds, and only
if the host's own task listeners are the only ones (a plug-in or a listener added by a processor
turns it off). It is cleared at each round and each time an output file is requested. A name
that differs by case only, or a name outside ASCII, is still asked to the file system.

### Compilations no processor claims

Javac calls a processor only when one of its supported annotation types is present on the root
elements (`JavacProcessingEnvironment.discoverAndRunProcs`, with the set computed by
`ComputeAnnotationSet`), or when it supports `*`. Most modules of a multi-module build have none
of these annotations, so when processors are found Merapi first starts a probe instead of the
host, on the JVM thread, while it parses natively:

- The probe creates javac's task like the host but instantiates no processor. It finds the
  processor classes as `JavacProcessingEnvironment.initProcessorIterator` does (the `-processor`
  names through the processor class loader, otherwise the `Processor` services of the processor
  path through `ServiceLoader.stream()`, which loads the classes without creating them) and reads
  their supported types where `AbstractProcessor.getSupportedAnnotationTypes` does, from their
  own `@SupportedAnnotationTypes`, turned into patterns as `importStringToPattern` does. A
  processor that overrides `getSupportedAnnotationTypes`, is not an `AbstractProcessor`, comes
  from a named module or supports `*`, a module-prefixed type below source 9, `-Xprint`,
  `--processor-module-path` or a platform with its own processors make the probe continue as the
  host at once.
- After parsing, Merapi sends the annotation names written on the root declarations, resolved
  through the imports, the package and `java.lang`. When one matches a supported type (except,
  on members and parameters, annotations of the class path whose only target is `TYPE_USE`), the probe continues as the
  host in the same javac task, so javac creates and initializes the processors once, in its
  own order, and the host overlaps the native parsing as without a probe.
- Otherwise Merapi enters and attributes natively and computes the annotations present, in
  `ComputeAnnotationSet`'s order: root classes with the `@Inherited` annotations of their
  superclasses (`ClassSymbol.getAnnotationMirrors`, class files included), type parameters,
  record components, member classes, fields, methods and their type parameters and parameters,
  then annotated `package-info` files; not local or anonymous classes, nor type annotations. The
  probe matches the keys (`module/name`, as `unmatchedAnnotations`) with the same patterns as
  `ProcessorState.annotationSupported`.
- A match continues as the host, after a restart of the native pipeline, and so do an error, a
  warning from the attribution phase other than the lints javac reports after processing, a
  `module-info` root, annotations in the unnamed package or missing binary superclasses.
  Warnings of the parsing and entering phases stay: javac reports them before what processing
  prints, so the probe's diagnostics follow them.
  `-XprintRounds`, `-XprintProcessorInfo`, `-verbose`, `-XD` options, plug-ins, class names,
  `-proc:only` and the ECJ mode keep the host without a probe. `-XDuseUnsharedTable`, which
  maven-compiler-plugin's in-process javac arguments add (`JavacCompiler.buildCompilerArguments`
  of plexus-compiler-javac), only selects javac's name table implementation and keeps the probe.
- When no processor matches, the probe runs javac's `discoverAndRunProcs` itself on the same
  annotation set, which creates and initializes every processor as javac does when nothing is
  claimed, then `JavacFiler.warnIfUnclosedFiles` and `warnIfUnmatchedOptions`, so the
  `proc.annotations.without.processors` lint, the unrecognized `-A` warning and the processors'
  `init` messages are javac's, and the host is skipped. What the processors print on the
  standard streams during that call is held back and printed only when the host is skipped.
- Element lookups from `init` do not enter the sources: `JavacTaskImpl.ensureEntered` finds no
  source left to enter, and the first lookup only sets up the modules
  (`JavaCompiler.initModules` with no unit), so classes of the class path and the JDK resolve
  as in javac. The root classes and packages then hold a completer that stops the probe, and
  so do the `PARSE` and `ENTER` task events and every output file the Filer asks for, before
  anything is written.

In the skipped case the probe registers a `FastElements` subclass of `JavacElements` in the
`Context` before `JavacProcessingEnvironment` is created (so its `elementUtils` is that instance
without mutating a final field). It resolves processor `init()` type lookups on the class path
from bounded per-jar entry, source-name and class-byte caches, keyed by the jar path, size,
modification time, file key and change time (`unix:ctime` where available; elsewhere a CRC of
the archive central directory), plus the target release. A class found in a jar or directory has
its package completed from the cached package listing (including nested class files so
`ClassReader` finds their class files);
multi-release selection follows `Target.multiReleaseValue()` only for names ending in lowercase
`.jar`, as `JavacFileManager.ArchiveContainer` does. An explicit `--sourcepath` is supported as
in `ClassFinder.scanUserPaths`: the class path contributes classes only and each source-path root
is a source-only directory or archive slot that contributes `.java` files only, checked fresh on
every lookup so generated source directories filled during rounds are seen. Missing source-path
roots are empty. A type or package with a matching source file on the source path, or with a
source file on the class path when no `--sourcepath` is given, falls back to javac so `-Xprefer`
and implicit source resolution stay javac's. Module options (`--module-path`,
`--module-source-path`, `--processor-module-path`, `--system`, `--module`,
`--add-modules`/`--limit-modules`, boot class paths), sources (`.java`) on the class path or in
the package, non-archive class path entries, root classes and packages, platform and nested JDK
types, class path packages owned by platform modules, and malformed archives fall back to
javac; under `--release` JDK types and packages are also checked in the target's `ct.sym` before
the fast path. The
attached in-process bridge class loader is created once per `JavaVM` generation (pointer and
JVM start time) and reused, so the bridge and these caches persist across compilations in the
Maven JVM; when the runtime bean cannot provide the start time, the loader is not cached. When
a different generation is seen, the previous global reference is deliberately not deleted,
since its JVM may already be gone, so replacing a still-live entry leaks one reference; the
probe still instantiates and initializes processors for every compilation.

Divergence, in the skipped case only: javac initializes the processors after parsing and
entering the sources, the probe before, since entering them in javac would cost most of what the
skip saves. When `init` looks up a root class or package, writes with the Filer, reports an
error, writes to javac's output, or warns under `-Werror`, the probe falls back to a fresh host,
which initializes the processors a second time; the output of the first `init` is dropped.
Side effects of the first `init` that outlive it stay: a handler it adds to the root logger,
for example, is added again by the second `init`, so each record is printed twice. A stream it
keeps writes, once the probe is over, to the stream javac's process would have had: the real
standard error, or the standard output of the current call.

`--times` shows `probe` for this step, and `processing` when the host runs.

### Only the annotated units (`-XDmerapi.processing=annotated`)

By default the host enters every unit, as javac does. With `-XDmerapi.processing=annotated` it only
enters the units that carry an annotation supported by a processor, and javac reads the source of
another unit when a processor or a declaration needs its types. It is for large modules with few
annotated files. The results are those of the full round, or the full round runs.

- **Roots.** After parsing, Merapi sends the types, superclasses and annotation names of each unit.
  `AnnotatedRoots.select` keeps, in the order of the command line, the units that mention a
  supported annotation, the subclasses (by simple name) of the types that carry one that may be
  `@Inherited`, `package-info` and `module-info`, and the first unit that uses each annotation
  type, so that the set of annotations present is javac's, in its order. It also keeps the units
  for which javac warns before the processors run, since the host reports these warnings: those
  with a warning of the parser, `strictfp` or an import of `sun` or `com.sun`, and, with
  `-Xlint:auxiliaryclass`, those that use or declare an auxiliary class used in another file.
- **Other units.** Before the roots are entered, the top level types of all the units are
  registered in their packages in the order `Enter.visitClassDef` would give them. The types of the
  other units get their source as `classfile` and the completer of `ClassFinder`, so
  `JavaCompiler.readSourceFile` reads them on demand: `PackageElement.getEnclosedElements`,
  auxiliary classes, doc comments and source annotations are those of the full round.
  They are also initial inputs of `JavacFiler`, which refuses to generate a type they declare.
- **Check.** Merapi attributes the whole program anyway. It then computes the annotations present
  (`ComputeAnnotationSet`) for all the units and for the roots: both must be the same list, and no
  other unit may have a supported annotation, inherited ones included. The processors' messages
  and output are held until then.
- **Files.** Before the `Filer` opens an output file, read or written, `Backup` keeps its bytes and
  date, or notes that it and its directories did not exist. They are put back before the full
  round, or if Merapi panics before the check. An output that cannot be read is not opened: the
  full round runs. A processor that ends the JVM leaves its files, as with javac.
- **Back to the full round.** The files are put back and every unit is processed when the
  check fails; when a unit that was not entered has another warning that javac may report before
  the processors run; when a processor calls `RoundEnvironment.getRootElements`, or asks for the elements of
  an annotation it does not support; when there is an error, in the round or in the
  declarations and bodies of any unit (a flow error does not matter); when a processor changed
  trees or replaced the file manager. The processors then run twice, and what they do outside the
  `Filer`, the `Messager` and the standard streams is done twice. In a caller's JVM, what they
  printed is also printed twice if it is the last check that fails. When a processor throws, the
  stack trace has one more frame of `Host.process`.
- **Never tried**, the full round runs at once: when the probe above is not possible (a processor
  that supports `*`, as Lombok, or overrides `getSupportedAnnotationTypes`, a plug-in, `-proc:only`,
  other `-XD` options), when processing is only implicit (JDK 21 and 22 without a processing option),
  with `--module-source-path`, `--patch-module` or `-m`, with a syntax error or a type declared
  twice, and when more than 70 % of the units would be roots.
- **Cost of a referenced unit.** Javac completes all that a source imports or names in its
  declarations, and so on. In a module whose types all refer to one another, a few annotated units
  can bring in most of the sources, and little is saved. Compiled declarations would stop there,
  but would hide source annotations, doc comments and trees from the processors.
- **Not covered.** The order in which a processor iterates over a `HashSet<Name>` can change with
  `-XDuseUnsharedTable` (which Maven adds), where a name hashes to its index in the table; a
  processor that reaches the other units through `Trees` or javac's internals sees them unread.

`--times` shows `annotated.units`, `annotated.roots` and `annotated.read` (sources javac parsed), or
`full.<reason>` when the full round ran after all. In a JVM, `-Dmerapi.processing=annotated` sets the
option for each compilation that does not set it. `-XDmerapi.processing=all` is the default, and
javac ignores the option.

## 5. Lombok and other tree-editing processors

Lombok edits javac's trees in place during processing (new members, changed bodies for
`@NonNull`, `@SneakyThrows`, `@Cleanup`, `val`, class modifiers for `@Value`/`@UtilityClass`).
Merapi compiling the original sources would miss all of it, so the host re-emits, after the last
round, the compilation units whose trees a processor changed, and Merapi compiles that text in
place of the original file (a delombok inside the host, `org.merapi.bridge.Reemitter`):

- A `TaskListener` records each unit at `ENTER` finished (after `TypeEnter`, so the flags that
  `Enter.visitClassDef` writes back and the default constructors javac adds are part of the
  baseline): per class its modifiers, members and their source ranges, and a fingerprint of each
  member. Units that import `lombok` or use a `lombok.` annotation on a type, member or parameter
  get a fingerprint of the whole member tree (node identities, flags, names, literals); the others
  a shallow one (the member, its modifier flags and annotation list, its body statement list,
  parameter, type and initializer nodes), which keeps the cost near zero. A processor other than
  Lombok that replaces a node deeper inside a method body, without touching its statement list,
  is not detected in such units: the edit is then missing from Merapi's compilation.
- After the rounds, members whose fingerprint changed are printed with javac's `Pretty`
  (`sourceOutput`) through a subclass that starts every statement, expression, `.` selector,
  binary operator and closing brace of a block on the line of the original node, and pads to the
  original last line. Line numbers inside the rewritten members, and so the `LineNumberTable` and
  stack traces, are the original ones.
- New members are printed on one line just before the next original member and its doc
  comment (javac's member order,
  so the class file's field and method order is javac's), or before the closing brace. An implicit
  record constructor that a processor rewrote (`@NonNull` components) is printed as an explicit
  canonical one, with the field assignments `Lower.visitMethodDef` adds.
- The host sends with each text a table from its offsets to the original ones
  (`org.merapi.bridge.Origins`): copied ranges, and for the printed members the position of each
  tree (`JCTree.pos`, `TreeInfo.getStartPos` of declarations, `TreeInfo.endPos` of blocks), found by
  parsing the printed text with javac's parser and walking both trees together. A printed member
  whose trees all have one position, as most of Lombok's, is a single range and is not parsed. The
  code generator
  takes line numbers from this table (`Code.statBegin`; a tree at `NOPOS` starts no line), so
  Lombok's members have the line of their annotation or field, as with javac. The body of a
  generated constructor has no closing brace position: its `return` is where `Gen.normalizeMethod`
  puts it, after the initializers. When these are only initializer blocks, javac 22 and later use
  the last position of a shared `TreeMaker`, which depends on the classes compiled before and is not
  reproduced.
- Changed class modifiers are re-emitted from the current annotations, the original keywords and
  the flags the processor added. javac-generated members (`GENERATEDCONSTR`, `GENERATED_MEMBER`)
  and enum constants are never printed.
- Diagnostics in a rewritten unit are mapped back to the original file with the same table, else to
  the same line and the column of the same token on the original line, so javac-format output
  (source line and caret) is the one javac prints. Only one error is reported per original
  position, as `Log.shouldReport` does.
  From JDK 26 a lint suppressed by the declaration around the original position is dropped, as
  `LintMapper` finds it by position: a generated `@Deprecated` member hides the `deprecation`
  warnings of all the code at the position of its annotation.
- A processor can replace the file manager javac writes class files through: Lombok's
  `InterceptingJavaFileManager` removes the calls to `Lombok.sneakyThrow` from the bytecode. When
  the `JavaFileManager` of the host's `Context` changed, the class files Merapi generates go through
  the new one, in memory, before they are written: those that mention `lombok/Lombok` for Lombok's
  (its transformations ignore the others), all of them otherwise. They go through it in one thread
  and in javac's order, and the messages it prints (Lombok warns about a `sneakyThrow` call that is
  not thrown) are reported with the class, so `-Werror` counts them.
- Line ends are `\r\n`, `\r` or `\n`, as for javac's `Log` line map.
- Fallback: if a unit cannot be re-emitted (an exception while printing) or Merapi cannot parse
  the re-emitted text, javac compiles the whole program in the host with the user's command line
  (processors and plug-ins run again there), so the result is javac's; in `merapi` mode a note
  says which unit caused it and why. In-process (javax.tools, Maven `compilerId=merapi`) the
  note is always reported, even with `-nowarn` like a javac mandatory note, to the
  `DiagnosticListener` as a `NOTE` (code `M0135`) or else to the error stream; notes never
  count for `-Werror`. The `javac` command keeps javac's output and prints no note.

`lombok.config` is honoured by Lombok itself. Lombok releases that do not support the running
JDK fail exactly as with javac (Lombok 1.18.46 on JDK 27).

## 6. Plug-ins and `com.sun.source`

`-Xplugin:` is handled by the host: `BasicJavacTask.initPlugins` loads the plug-ins through the
processor class loader (`JavacProcessingEnvironment.getServiceLoader`), so the `plug-in not found`
error and the plug-in's own option errors are javac's, and the `TaskListener`s they register
receive javac's own events and trees (`com.sun.source.util.Trees`, `TreePath`, `JCTree`). Error
Prone, NullAway and the Checker Framework's javac plug-in therefore run unchanged; their checks are
written against javac's `Symbol`/`Type`/`JCTree`, so this is the realistic path.

- With plug-ins the host does not add `-proc:only` (processing, when enabled, happens in the same
  task, otherwise `-proc:none`), keeps the user's `--should-stop`/`-XDshould-stop.*` and
  `-XDcompilePolicy` options, and adds `-XDshould-stop.ifNoError=FLOW`: javac attributes and
  analyses (`ANALYZE` events fire in `JavaCompiler.flow`) but does not desugar or write classes.
- When the first `ANALYZE` event starts (processing is over), the host calls back into Rust over
  JNI (`Host.early`, a native method registered with `RegisterNatives`) with the processing
  results: generated files, re-emitted units, diagnostics so far. Merapi then compiles natively
  while javac attributes in the host; the rest of the host's diagnostics is collected before
  Merapi generates code, so a plug-in error stops class generation as in javac
  (`shouldStop(GENERATE)`), and at the end of the compilation in every other case.
- Diagnostics: before `ANALYZE`, as for processing; after it, only those whose key is not one of
  javac's (`com.sun.tools.javac.resources.compiler`), plus `compiler.*.proc.*` (what
  `Trees.printMessage` reports): javac's own attribution errors and lints are Merapi's to report.
  The host's `-Xmaxerrs`/`-Xmaxwarns` are lifted so that Merapi applies the user's limits to the
  merged diagnostics, as javac's `Log` does.
- An exception from a plug-in's `init` or from a `TaskListener` propagates out of
  `JavacTask.call` like out of `javac.Main` (`PropagatedException`, `ClientCodeException`): Merapi
  prints it as an uncaught exception, exits with 1 and writes no class file. Only exceptions
  thrown from `JavacProcessingEnvironment.callProcessor` or a processor's initialization get the
  annotation processor message and exit code 3.
- Units are re-emitted from the trees as they are when the first `ANALYZE` event starts, so
  edits a plug-in makes up to then (at `PARSE` or `ENTER`) are compiled; edits made during or
  after attribution are not.
- When the host stops before the native compilation (an error before `ANALYZE`), all of its
  diagnostics are reported, javac's own attribution errors included.
- Messages are formatted with the task's `Log` formatter (`RichDiagnosticFormatter`, installed by
  `JavaCompiler`), not with `Diagnostic.getMessage`, so type names are the simple names javac
  prints.
- Wall time with Error Prone is javac's: the host's attribution and checks dominate, Merapi's
  compilation runs in parallel with it.
- Plug-ins with `autoStart()` are only looked for when `-Xplugin` or processing starts the host
  (a divergence: javac also loads them from the class path without any option).

## 7. `javax.tools`

`merapi-api.jar` (Java sources in `java/merapi-api`, built by the `merapi-jni` build script with
`javac --release 21`) provides `org.merapi.api.MerapiCompiler implements javax.tools.JavaCompiler`,
registered as a `ServiceLoader` provider of `javax.tools.JavaCompiler` and `javax.tools.Tool`
under the name `merapi`. The native side is the `merapi_jni` library (crate `merapi-jni`, a
`cdylib` over `merapi-driver`), found through `-Dmerapi.library`, `MERAPI_LIBRARY`, next to the
jar, embedded in the jar, or `java.library.path`. It is built with `cargo build --profile release-jni -p merapi-jni`:
that profile unwinds on panic (the CLI's `release` profile aborts), so a Merapi panic, including
one on a rayon worker, becomes an `IllegalStateException` or exit code 4 instead of killing the
JVM (Maven, a Gradle daemon, an IDE).

- `run(in, out, err, args)` and `getTask(...).call()` run Merapi's driver in `javac` mode in the
  calling JVM, on a thread with Merapi's stack size, with `java.home` as the JDK (an invalid one
  is an error, not a fallback to `JAVA_HOME`).
- `getTask` follows `JavacTool`: options are checked at `getTask` (`IllegalArgumentException` for
  invalid options only), the file manager's locations (`CLASS_OUTPUT`, `SOURCE_OUTPUT`,
  `NATIVE_HEADER_OUTPUT`, `CLASS_PATH`, `SOURCE_PATH`, `MODULE_PATH`) become options unless an
  option sets them (also as `--flag=value`), the charset given to `getStandardFileManager`
  becomes `-encoding`, a `null` file manager means javac's default one (class path from
  `java.class.path`).
- Output follows javac's `Log` writers in API mode: everything goes to the task's writer (or
  `System.err`); with a `DiagnosticListener` the diagnostics go to the listener only and the
  error/warning counts are not printed, as `JavaCompiler.printCount` skips them when a listener
  is set.
- Diagnostics: kind (`MANDATORY_WARNING` for the deprecation, removal, unchecked and preview
  lints, as javac's `MandatoryWarningHandler`), source (also for the aggregated notes about one
  file, which have no position, like `logMandatoryNote`), UTF-16 offsets, line, and the column
  with tabs expanded every 8 (`DiagnosticSource.getColumnNumber(pos, true)`). `getPosition` and
  `getStartPosition` are both the start of Merapi's label, which is javac's preferred position
  (the caret); `getEndPosition` is its end.
- Annotation processing and `-Xplugin` run in the calling JVM (attach mode): the host of §4-6
  runs on a new thread attached to that JVM (`AttachCurrentThread` on the `JavaVM` of the
  calling `JNIEnv`), so a Maven or Gradle build reuses its own warm JVM, as `JavacTool` does
  there, instead of starting one per compilation. Per compilation:
  - the bridge classes are defined in a fresh class loader (its `BridgeLoader` class itself in
    a fresh `SecureClassLoader`, so nothing is defined in the system class loader and
    concurrent or repeated compilations never clash), whose parent is the system class loader
    that defines `jdk.compiler`;
  - the `jdk.compiler` packages the bridge uses are opened to that loader's unnamed module
    only, by calling `Module.implAddOpens(String, Module)` through JNI (which does not check
    access), the method that `jdk.internal.module.Modules.addOpens` reaches through
    `JavaLangAccess` when the launcher applies `--add-opens`
    (`ModuleBootstrap.addExtraExportsOrOpens`); it has the same signature on JDK 21 to 28. No
    command-line flag is needed and processors get no more access than under `JavacTool`;
  - the host thread takes the caller's context class loader (a Maven plug-in's realm), which
    is what processors see on the calling thread under `JavacTool`;
  - `System.out` is not redirected (the CLI host captures it to keep it ordered with Merapi's
    output): builds compile modules concurrently (`-T1C`), so processors print to the JVM's
    `System.out` as with `JavacTool`;
  - `-J` options and the CDS archive do not apply: the JVM is the caller's. Plug-ins that need
    `--add-opens` (Error Prone) need them on that JVM, as with `JavacTool`
    (`.mvn/jvm.config`).
  - divergence: javac creates the class loader of the processor path for each compilation and
    closes it (`BaseFileManager.getClassLoader`,
    `JavacProcessingEnvironment.initProcessorLoader`, `JavaCompiler.close`). Merapi keeps up to
    eight idle ones, so a multi-module build loads and compiles its processors once
    (`ProcessorLoaders`). This only happens when every jar with `META-INF/services/` on
    `-processorpath` is a version audited for static state, recognized by a digest of its
    entries: some versions of Lombok, `lombok-mapstruct-binding`, MapStruct and
    `spring-boot-configuration-processor`. One other processor, or a jar with a manifest
    `Class-Path` or sealed packages, gives a new loader to that compilation. So do directories
    and processors found on the class path, except for Lombok's classes (below), and in all
    cases the processor module path, `-processor`, `-XDprocloader` and
    `-XDaccessInternalAPI`. A loader serves one compilation at a time. It
    is dropped after an error, and never reused with other jars, a changed jar, other
    `lombok.*` or `shadow.*` system properties, or another default locale or time zone.

    An idle loader keeps its classes but no open jar: `ProcessorLoaders.Shared` opens the jars
    when a compilation takes it and closes them when the compilation ends, when javac would
    close its own loader (resources read through `jar:` URLs are closed once no compilation
    of the JVM uses a processor loader, reused or not, so that a parallel compilation does not
    lose the `JarFile` that `JarFileFactory` shares). A loader whose jars changed before they
    were opened again, or that was asked for a class while idle, is dropped.
    This matters on Windows, where `ZipFile.Source` opens a jar through `RandomAccessFile`,
    whose `winFileHandleOpen` does not pass `FILE_SHARE_DELETE`: a jar kept open can be neither
    deleted, renamed nor replaced, for as long as an IDE or `mvnd` runs. Lombok's own jar stays
    open after its first use, as with javac: its `ShadowClassLoader` reads it through `jar:`
    URLs, which `JarFileFactory` caches for the life of the JVM. A changed jar is recognized on
    Windows by its file identifier and change time (`Host.stamp`), since
    `BasicFileAttributes.fileKey` is null there; on a file system without them, loaders are not
    reused.

    Lombok is reused on its own when the rest of the path cannot be: beside processors that are
    not audited, beside directories, or on the class path. The compilation then gets a new
    loader (`ProcessorLoaders.Compilation`) with javac's whole list of URLs, so `getResources`,
    `ServiceLoader` and the order of the processors are javac's, but it asks a reused loader of
    Lombok's jar alone for the `lombok.*` classes of that jar. That loader asks the loader of
    the compilation for everything else, so Lombok sees the same classes and resources as with
    javac. The path is examined when the first `lombok.*` class is requested, so compilations
    without Lombok pay nothing. The contents of a jar are read once per JVM, and a jar of the
    class path keeps the stamp taken when javac read its manifest in the same compilation. Lombok
    is not shared when:
    - another jar or a directory of the path has classes in the packages of Lombok's jar, a
      `META-INF/ShadowClassLoader` file or a `SCL.lombok` directory, which Lombok's
      `ShadowClassLoader` would read (`lombok-mapstruct-binding` only has `lombok.mapstruct`,
      which Lombok's jar does not have); a directory is refused as soon as it has a `lombok`
      entry;
    - the manifest `Class-Path` of a jar names an existing jar that is not on the path itself;
    - Lombok's jar is not an audited version.

    The reused loader is dropped after the compilation if Lombok loaded a class of the rest of
    the path (the JVM remembers it), or if a processor asked for an internal class of
    `lombok.launch`. It is not used for a path that has a class Lombok looked for in vain
    before. When a processor installs its own file manager, the loader of the compilation stays
    open to write the classes, and its Lombok is not reused. The visible difference with javac
    is that `getClassLoader()` differs between Lombok's classes and the other processors'.

    `-Dmerapi.processor-loaders=` selects the mode, read for each compilation: `verified` is the
    above and the default when attached to the caller's JVM; `off`, the default elsewhere (the
    command line, the daemon), gives a new loader to each compilation, as javac does; `all`
    skips the audit and accepts `-processor`, for experiments only, since static state can leak
    between modules. `mapstruct-plus-processor`, for example, was audited and refused: it keeps
    `-A` options in static fields, and numbers its adapter classes in a static initializer, so
    a reused loader gives several modules the same class names.

  `-Dmerapi.attach=false` restores the previous behaviour: compilations with processors or
  plug-ins are then handed to `JavacTool`, as they also are when the host cannot be set up in
  the JVM (no `jdk.compiler`, no bridge, `implAddOpens` missing in a future JDK).
- The native library is loaded once per class loader. When neither `-Dmerapi.library`,
  `MERAPI_LIBRARY` nor a library next to the jar is found, the library embedded in the jar
  (`org/merapi/api/native/<os>-<arch>/`, as in `merapi-maven.jar`) is extracted to
  `jni/<key>/` under Merapi's cache directory (`MERAPI_CACHE_DIR`, symbolic links resolved, else
  the platform cache directory as for the CDS archive), or under `<java.io.tmpdir>/merapi-<user>`
  when that directory cannot be used (no home, `sudo -E` with the user's cache). The key is the
  CRC and size of the jar entry, read from the jar's directory without inflating the library.
  On POSIX systems `jni` and its subdirectories are created `0700` and must belong to the
  current user and not be writable by others (the temporary root too, as it sits in a shared
  directory), and the cache root must not be writable by others unless it is sticky and the
  user's (the user is looked up by `user.name`, else is the owner of a file Merapi creates, for
  uids without a passwd entry); an extracted or copied library is reused when the size and time recorded next to
  it after writing it still match, so it is not read again by each class loader. On Windows the
  per-user `LOCALAPPDATA` or `TEMP` is relied upon. When `System.load` reports that the library
  is already loaded in another class loader (another Maven plug-in realm loading `merapi-api`),
  a numbered copy under `jni/<key>-copies/<n>/` is loaded (at most 64), since a JNI library is
  bound to one class loader; copies are reused by later builds. The key of an extracted library
  is its own; a library given by `-Dmerapi.library` or `MERAPI_LIBRARY` is keyed by a SHA-256 of
  its content, so a rebuilt library never reuses an old copy. Directories are touched when
  used, and those of other libraries unused for 30 days are removed.
- If the library cannot be loaded at all, `MerapiCompiler` prints one warning with its causes and
  hands every compilation to `JavacTool`, so a build never fails because of Merapi's native
  side; a library given explicitly by `-Dmerapi.library` or `MERAPI_LIBRARY` that cannot be
  loaded is an error instead, as it is a configuration mistake.
  From JDK 24 `System.load` prints the restricted-method warning unless the JVM runs with
  `--enable-native-access=ALL-UNNAMED`.
- The compilation is handed to the JDK's `JavacTool` whenever Merapi cannot honour it natively:
  processor instances (`setProcessors`), `addModules`, class names, a file manager that is not
  javac's standard one, non-file compilation units, and file manager locations Merapi does not
  map (processor paths, module source path, upgrade module path, patch module path, a platform
  class path or system modules other than those of `java.home`). Clients that cast the task to
  `JavacTask` must use `JavacTool` directly.
- Divergence: `Diagnostic.getMessage` returns the message javac's command line prints (simple
  type names, `RichDiagnosticFormatter`), where `JavacTool` returns the default formatter's fully
  qualified names; `getCode` returns Merapi's diagnostic code.

## 8. Maven

`merapi-maven.jar` (sources in `java/merapi-maven`, built with Maven) is the `merapi` compiler of
maven-compiler-plugin 3.13 to 3.16 (plexus-compiler 2.15 to 2.17): a Sisu component
`@Named("merapi")` that extends plexus' `JavacCompiler` and only replaces its in-process compiler
(`JavacCompiler.inProcessCompiler()`) by a `JavaxToolsCompiler` whose `newJavaCompiler()` returns
`MerapiCompiler`. The command line is therefore the one `JavacCompiler.buildCompilerArguments`
builds for the in-process `javac`, the task is created as `JavaxToolsCompiler.compileInProcess`
does (standard file manager with the source encoding, `getTask(null, fileManager, collector,
args, null, units)`), and diagnostics become `CompilerMessage`s through the same code. The source
files go to `MerapiCompiler` as names, not as `units`: creating the `JavaFileObject`s asks for the
real path of every file (`JavacFileManager.getJavaFileObjectsFromPaths`), which on Windows is one
`FindFirstFile` per path component, and `toUri()` reads the attributes of the file again. The file
objects are only created for the files with diagnostics and when `javac` compiles instead. Fork mode
(`<fork>true</fork>`, toolchains) still runs an executable. The jar also contains `merapi-api`
and the native libraries of every platform the release was built for
(`org/merapi/api/native/<os>-<arch>/`): the release workflow builds a single jar from the
libraries of all its jobs, ships it in every archive and, for `v*` tags without a pre-release suffix (`v1.0.0`, not `v1.0.0-rc.1`: a Central
release cannot be withdrawn), publishes it on Maven
Central as `io.github.roisoleil:merapi-maven` (sources and javadoc jars, GPG signatures, through
the Central Portal's `central-publishing-maven-plugin`). For `latest`, platforms whose job did not
run are listed in the release notes and missing from the jar.
The component class is compiled for Java 8, as Sisu's index scanner in Maven 3.9 cannot read
newer class files; it loads `MerapiCompiler` (Java 21) reflectively.

maven-compiler-plugin 4 (Maven 4) selects `compilerId` among the `javax.tools.JavaCompiler`
services of the plug-in's class loader by `name()`, so the same artifact should be selected there
without the plexus component (not tested: no Maven 4 available).

Gradle's in-process compiler (`JdkJavaCompiler`) always uses the JDK's `JavacTool`, with no way to
plug another `javax.tools` compiler, so Gradle keeps the forked `javac` alias (README).

`tests/maven/run.sh` builds a reactor (a module without processors, Lombok, MapStruct,
Immutables, and one using them all with test sources, plus `COPIES` copies of the library modules and an optional generated module of `BIG`
files) with the in-process `javac`, Merapi in the Maven JVM and Merapi forked; it checks that the
program runs, that `javap -p -s -constants` shapes are `javac`'s and that in-process and forked
Merapi write the same bytes, and prints the best build time of each mode.

## 9. CLI daemon

Each forked `javac` (Maven `<fork>true</fork>`, toolchains, Gradle's forked alias) otherwise
starts the host JVM again, and most of that JVM's CPU goes to the JIT compiling javac and the
processors again. With `MERAPI_DAEMON=1` (also `true`, `yes`, `on`), `merapi` on Unix hands the
compilation to a per-user daemon that keeps the host JVM, its loaded and JIT-compiled JDK and
bridge classes, between compilations. It is off by default. A process outliving the build,
CPU spent outside the forked process (profilers and `time` of the build only see the client)
and the JVM-side differences below are not what a `javac` user expects. Windows keeps the
forked path for now.

- References: Gradle's compiler daemons (`WorkerDaemonClientsManager` reuses an idle daemon
  with compatible fork options and starts another when all are busy) and the former `sjavac`
  server of the JDK (`com.sun.tools.sjavac.client.SjavacClient` starts the server in the
  background when its port file is missing; `server.RequestHandler` streams the log back as
  typed lines followed by `LINE_TYPE_RC`; `server.IdleResetSjavac` stops it when idle).
- One daemon runs one compilation at a time, so the working directory (set with `chdir` per
  request) and the environment are its own. The client takes the first free slot
  (non-blocking `flock` on `<key>-<n>.lock`) and starts that slot's daemon (detached with
  `setsid`, in `/`, with every descriptor above 2 closed so that it holds none of the
  client's pipes, such as a `make` jobserver or a CI wrapper waiting for EOF) if its socket
  does not answer. When every slot is taken, it compiles in its own
  process. Parallel builds therefore get up to `MERAPI_DAEMON_MAX` daemons (default: the
  number of CPUs, at most 4).
- The key covers Merapi's version and commit, the binary (path, size, time), the JDK found as
  for the host (`JAVA_HOME`, else the `PATH`), the `-J` options (javac 18
  and later refuse them in `JDK_JAVAC_OPTIONS` and `@argfiles`, javac 17 ignores them there), and the variables read when the JVM starts:
  `CLASSPATH` (the host's `env.class.path`), `LANG`, `LC_ALL`, `LC_CTYPE`, `LC_MESSAGES` (the
  JVM's default locale, so javac's messages, and its `stderr.encoding`), `JAVA_TOOL_OPTIONS`
  and `_JAVA_OPTIONS`. Other VM options, `-J-Xmx` included, therefore get their own daemons
  and never share a JVM started differently. VM options whose effect belongs to one process
  keep the forked path: output written by the VM itself (`-Xlog`, `-verbose`,
  `-XX:+Print*`, `-XX:+Trace*`, `-XX:+Log*`, `-XX:+Verbose*`, `-Xcheck`), agents and
  debuggers (`-javaagent`, `-agentlib`, `-agentpath`, `-Xdebug`, `-Xrunjdwp`), crash and OOM
  handling (`-XX:OnError`, `-XX:OnOutOfMemoryError`, `-XX:*HeapDump*`, `-XX:ErrorFile`,
  `-XX:+CrashOnOutOfMemoryError`, `-XX:+ExitOnOutOfMemoryError`), recordings and archives
  (`-XX:StartFlightRecording`, `-XX:FlightRecorderOptions`, `-XX:NativeMemoryTracking`,
  `-XX:ArchiveClassesAtExit`, `-XX:+AutoCreateSharedArchive`, `-Xshare:dump`). This applies
  whether they come from `-J` or from `JAVA_TOOL_OPTIONS`/`_JAVA_OPTIONS`. `--release` and
  `--system` do not change the host JVM and are not part of the key. The rest of the
  environment is not part of the key (it would differ between every two shells): Merapi's
  own code reads the request's, but processors calling `System.getenv()` see the one of the
  client that started the daemon.
- The JVM caches `user.dir` when it starts (`java.io.UnixFileSystem.userDir`,
  `sun.nio.fs.UnixFileSystem.defaultDirectory`, both final instance fields, checked on JDK 21, 27 and 28).
  Before every host run, the daemon points both at the request's directory through JNI
  (which ignores `final`; neither class is one whose final fields HotSpot trusts), sets
  `needToResolveAgainstDefaultDirectory`, and sets the `user.dir` property. Relative paths of
  javac's file manager and `new File("x").getAbsolutePath()` or
  `Paths.get("x").toAbsolutePath()` in processors then resolve as in a forked run
  (`processors_do_not_leak_between_compilations` checks all three from two directories
  sharing one daemon). On a JDK without these fields, the daemon answers that compilation
  with a refusal (the client compiles it again in its own process) and refuses every
  later one. As a second guard, the key also includes the working directory when a
  relative path can reach the host. That covers relative source files, `-d`, `-s`, `-h`,
  class, source, processor and module paths, `--system`, `--patch-module`, boot class path
  options, and no class path at all (javac then uses `.`). Maven and Gradle pass absolute
  paths, so the modules of a build share a daemon.
- Sockets, locks, pid files and the daemon's log live in `MERAPI_DAEMON_DIR`, else
  `$XDG_RUNTIME_DIR/merapi`, else `/tmp/merapi-<uid>`. The directory must belong to the user
  and not be accessible to anyone else, and the socket paths must fit in `sun_path` (at most
  100 bytes here), otherwise the daemon is not used.
- The request carries `argv[0]` (so the `javac`/`ecj` aliases keep their mode), the
  arguments as given (argument files are read by the daemon, in the client's directory), the
  working directory, the whole environment (the driver reads `JDK_JAVAC_OPTIONS`,
  `CLASSPATH`, `NO_COLOR`, `JAVA_HOME`... from it, without changing the daemon's own
  environment) and whether stderr is a terminal. The reply is the sequence of stdout and
  stderr writes in their order (stdout through a `LineWriter`, as Rust's `stdout`, so
  `2>&1` interleaves as in the forked run), then the exit code. The daemon acknowledges a
  request as soon as it has read it. The client gives up on a daemon that takes more than 5
  s to accept the request or to acknowledge it (stopped, deadlocked), but not during the
  compilation itself, which may last minutes: a daemon that dies then closes the socket. The
  client keeps the writes until the exit code arrives: a stale or silent socket, a daemon
  that dies or panics, or any protocol error makes it compile in its own process with no
  partial output. It also removes the socket of a daemon that failed, which then exits,
  and the next client starts a new daemon in that slot.
- When the client goes away during its compilation (Ctrl-C, `kill`, a build timeout), the
  daemon exits at once instead of finishing it, as the forked compiler would have been
  killed: it does not go on writing class files for a build that has stopped. Like a killed
  `javac`, it can leave the class files it had already written.
- Every compilation gets a new `JavacTask` from `ToolProvider`, so a new processor class
  loader, as `JavacProcessingEnvironment` creates and closes one per task. Processor
  classes, and their static fields, do not survive between compilations. The test
  `processors_do_not_leak_between_compilations` checks this with a processor that counts its
  `init` calls in a static field. JDK and bridge classes stay loaded and compiled. The
  daemon's host always runs with C1 only (`-XX:TieredStopAtLevel=1`, whatever the number of
  sources or plug-ins, so that every request asks for the same VM; `-J` can override it and
  then gets its own daemon). The processors' classes are loaded again by every compilation,
  so C2 recompiles them every time. On a generated 20-module Maven build (Lombok, MapStruct
  and Immutables, 40 files per module, forked), the tiered daemon spent 70-90 s of CPU per
  warm build, as much as the forked runs, against 26-33 s with C1 only. The daemon maps the
  CDS archive if there is one but never records it.
- `System.err` of processors is forwarded to the request's stderr as it is written
  (`Host.err`, a native method). `System.out` is captured as in the forked run. Output that
  does not go through them, such as native code writing to the descriptors or threads a
  processor leaves running after its compilation, ends in the daemon's log
  (`<key>-<n>.log`).
- Unavoidable differences from a forked run, all on the JVM side:
  - `System.getenv()` and the system properties other than `user.dir` are those of the
    client that started the daemon.
  - Warnings that a JVM prints once (for instance JDK 24+'s `sun.misc.Unsafe` warning, or
    the VM's own warnings about `-J` options) only appear in the daemon's first compilation
    or in its log.
  - State that processors put outside their class loader survives between compilations:
    system properties, `java.util.logging` configuration, threads they start, thread-locals
    of the host thread, caches in JDK classes. This also keeps their class loaders alive.
  - Identity hash codes depend on the JVM's history. A fresh JVM repeats them from one run
    to the next, a long-lived one does not. Processors that order their work by them can
    report in another order than the forked run. On Hippo4j, Lombok's "Generating
    equals/hashCode" warnings came out in a different order within a module (the same
    warnings, and byte-identical class files). javac used in process through `javax.tools`
    behaves the same way.
- Measurements (12 CPUs shared with other jobs, Maven 3.9 forking the `javac` alias, JDK 21,
  best of three warm builds; CPU counts the Maven tree and the daemon):
  - Hippo4j: 77 modules, Lombok. Forked: 60-70 s wall, 127-138 s CPU. Daemon: 24 s wall,
    53 s CPU. javac forked: 94-142 s wall, 339-419 s CPU.
  - The generated 20-module build above. Forked: 33-45 s wall, 57-71 s CPU. Daemon: 19-20 s
    wall, 30-31 s CPU.
  - The first build also starts the daemon and costs about as much as a forked build.
- The daemon exits after `MERAPI_DAEMON_IDLE` seconds without a compilation (default 600).
  It also exits when its socket is removed or replaced, after a compilation that leaves it
  above `MERAPI_DAEMON_MAX_RSS` MB of resident memory (default 4096), and after a panic. It
  takes the slot's lock before exiting when idle, so it never leaves while a client holds the
  slot.
