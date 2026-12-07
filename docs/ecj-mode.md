# `ecj` mode

`merapi --mode=ecj` (or a binary named `ecj`) behaves like ECJ's batch compiler, `org.eclipse.jdt.internal.compiler.batch.Main`. This note covers how the mode is built and tested, and the design of the analyses that are still to come. ECJ sources are referenced from `~/git/eclipse.jdt.core` (`org.eclipse.jdt.core.compiler.batch/src/org/eclipse/jdt/internal/compiler`).

## 1. JDT Core runner

`tests/jdt` runs the regression tests of `org.eclipse.jdt.core.tests.compiler` against Merapi.

- `build.sh` compiles the test plug-in, the JDT model and the batch compiler from the local checkout with `javac` 25, using the p2 bundles of the Maven repository as class path (no Tycho, no OSGi). `merapi.patch` is applied to copies of three test bases; the checkout itself is never modified.
- The patch makes the private `AbstractRegressionTest.runTest` worker, which every `runConformTest`, `runNegativeTest` and `Runner` call goes through, and `AbstractBatchCompilerTest.invokeCompiler` call `MerapiBridge` when `-Dmerapi.binary` is set.
  - `MerapiBridge` writes the test files, turns the options map into a `-properties` file (read the way `Main.initializeWarnings` reads it) and runs `merapi --mode=ecj -proceedOnError`.
  - It then rebuilds `Util.getProblemLog` from the batch output: numbering per unit, relative paths with `\`.
  - The comparison (`checkCompilerLog`) and the run of the class files (`TestVerifier`) remain ECJ's own code.
- Every Merapi process runs under `systemd-run --user --scope -p MemoryMax=2G -p MemorySwapMax=0`, with a 30 s and RSS watchdog. A process killed this way is reported as an error, so runaway compilations show up as test errors.
- `run.sh <classes|all>` writes `PASS`/`FAIL`/`ERROR` per test and per-class rates into `target/jdt/results`.
  - `ECJ=1` runs the same harness with ECJ itself, as a baseline.
  - `COMPLIANCE` (default 21) and `FILTER` (test names) narrow the run.
  - Run the whole thing under a `MemoryMax=4G` scope.
- `tables.sh` regenerates `crates/merapi-driver/src/ecj/tables.rs` from the ECJ build:
  - the `CompilerOptions` default map;
  - every `IProblem` id with its template, irritant option key (`ProblemReporter.getIrritant`, `CompilerOptions.optionKeyFromIrritant`) and `@SuppressWarnings` token;
  - the batch messages bundle.

## 2. Command line and reporting

- `ecj::cli::configure` ports `Main.configure`, `handleErrorOrWarningToken`, `setSeverity`, `enableAll`/`disableAll`, `initializeWarnings`, `processPaths` and `validateOptions`. The result is a `Config`: ECJ's options map plus the paths and flags.
- `ecj::javac_args` translates the `Config` into the options of the shared pipeline: output, paths, source/target, encoding, debug attributes, and the javac lint categories that have an ECJ counterpart.
- `ecj::report::EcjReport` decides what is printed:
  - It finds each diagnostic's ECJ problem through its ECJ template, ignoring Javadoc problems; a template shared with a mandatory problem stays mandatory.
  - It gives the diagnostic the severity of the problem's option, or drops it when that option is `ignore`.
  - It drops warnings that have no ECJ counterpart.
  - It prints problems per compilation unit sorted by source start (`CompilationResult.getAllProblems`), capped by `maxProblemPerUnit`.
- `-d none` generates class files without writing them.

Deliberate divergences:

- the placeholder `compiler.version` of an unbuilt bundle is replaced by Merapi's version;
- the default class path is `.` rather than the JVM's `java.class.path`;
- classpath access rules (`[+p/*;-q/*]`) are parsed but not enforced;
- `-log`, `-repeat`, `-time` and `-progress` are accepted and ignored;
- javac's `rawtypes` lint stays off, because it reports raw array creations that `ProblemReporter.rawTypeReference` does not.

## 3. ECJ-only warnings (next)

The test bases enable several warnings by default (`AbstractRegressionTest.getCompilerOptions`): unused private members, unused imports, local and field hiding, accidental boolean assignment, synthetic access, unnecessary else, dead code. These analyses have no javac counterpart, and their absence is the largest source of log differences after Javadoc.

They belong in `merapi-check`, run only when the ECJ options map enables them, so that javac mode pays nothing:

- **Unused private members** (`unusedPrivateMember`): mark `isUsed` the way ECJ's bindings do.
  - A field is used when it is read; writes do not count.
  - Methods are used when invoked, and constructors when an instance is created, in the attributed IR of the whole compilation unit.
  - Report at the declaration name, with `ProblemReporter.unusedPrivateField/Method/Constructor/Type`'s exemptions: serialization members, `serialVersionUID`, private no-argument constructors.
- **Unused imports** come from resolution: record which import each simple name resolved through.
- **Dead code** follows `Statement.isKnowCompletion` / `FlowInfo.DEAD_END`. Merapi's `flow::alive` already knows unreachable code; ECJ reports the constant-false branch of an `if`.

## 4. Null analysis (`NullReferenceTest`, `NullAnnotationTest`)

The design mirrors `org.eclipse.jdt.internal.compiler.flow`.

- **State.** Per local variable, the four `nullBit1..nullBit4` words of `UnconditionalFlowInfo` encode the 16 states of its table:
  - start, potentially unknown/null/non-null and their combinations;
  - definitely unknown/null/non-null;
  - protected null/non-null.

  Merapi keeps the same encoding as four `Bits` sets next to the definite-assignment sets of `assign.rs`, indexed by the same local ids, so merges (`mergedWith`, `addPotentialNullInfoFrom`, `addInitializationsFrom`) are word operations, as in ECJ. Fields get slots only for `syntacticNullAnalysisForFields`.
- **Transfer.** Each statement and expression form, under the name of its ECJ `analyseCode`, has its rule: assignments (`markAsDefinitelyNull/NonNull/Unknown`), `== null` and `!= null` conditions (split into `initsWhenTrue`/`initsWhenFalse` through `ConditionalFlowInfo`), `instanceof`, dereferences (`checkNPE`), loops (`LoopingFlowContext.recordUsingNullReference` with deferred checks), `try`/`finally` (`FinallyFlowContext`), and `assert` (`includeNullInfoFromAsserts`).
- **Reports** map onto the existing problem ids (`NullLocalVariableReference`, `PotentialNullLocalVariableReference`, `RedundantNullCheckOnNonNullLocalVariable`, ...), whose severities already come from the options map through `EcjReport`.
- **Annotations.** `annotation.nullanalysis` enables them:
  - `@NonNull`/`@Nullable`/`@NonNullByDefault` resolved by configured name;
  - declaration and type annotations (`NullAnnotationMatching`, `ImplicitNullAnnotationVerifier` for inheritance);
  - defaults applied per scope (`Binding.DefaultLocation*`);
  - flow facts seeded from annotated parameters, fields and method returns.

  Checks: argument and return contracts (`nullityMismatch*`), override compatibility, redundant annotations, unchecked conversions from legacy types, and external annotations (`-annotationpath`) through the `.eea` format of `ExternalAnnotationProvider`.
- **Steps.**
  1. Local flow without annotations, measured on `NullReferenceTest`.
  2. Declaration annotations (`NullAnnotationTest`).
  3. Type annotations (`NullTypeAnnotationTest`).
  4. External annotations.

## 5. Resource leak analysis (`ResourceLeakTests`)

The design mirrors `FakedTrackingVariable`.

- **Tracking.** Each local of a type that implements `AutoCloseable` gets a tracking slot, and so does each allocation or method call whose result is a closeable: a fake local named after the expression, as `getCloseTrackingVariable` and `analyseCloseableAllocation` create. The slot's null bits carry the close status:
  - non-null means closed;
  - null means open;
  - potentially null means possibly open.
- **Transfer.**
  - `close()` calls, try-with-resources, and passing to outside code (`markPassedToOutside`: argument, field store, return) change the status.
  - Wrappers (`new BufferedReader(reader)`) link inner and outer tracker (`innerTracker`/`outerTracker`), so that closing the outer one also closes the inner one.
  - Resource-free closeables (`java.io.StringReader`, `ByteArrayInputStream`, ... from `TypeConstants.JAVA_IO_RESOURCE_FREE_CLOSEABLES`) are exempt.
  - `@Owning`/`@NotOwning` follow the 2023 owning annotations when `annotation.resourceanalysis` is on.
- **Reports.** At assignments over a live tracker (`cleanUpAfterAssignment`), at returns and at method end (`reportRecordedErrors` with the merged status), the analysis reports `UnclosedCloseable` ("Resource leak: '{0}' is never closed"), `PotentiallyUnclosedCloseable` or `ExplicitlyClosedAutoCloseable`. Each report sits at the location recorded by `recordErrorLocation`.
- **Steps.**
  1. Locals and try-with-resources.
  2. Wrappers and outside passing.
  3. Fields and owning annotations.
