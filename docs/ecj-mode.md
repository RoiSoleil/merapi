# `ecj` mode

`merapi --mode=ecj` (or a binary named `ecj`) behaves like ECJ's batch compiler, `org.eclipse.jdt.internal.compiler.batch.Main`. The mode is supported, within the differences listed in this note and in [PLAN.md](../PLAN.md#milestone-results). This note covers how it is built and tested, and the design of its analyses. ECJ sources are referenced from `~/git/eclipse.jdt.core` (`org.eclipse.jdt.core.compiler.batch/src/org/eclipse/jdt/internal/compiler`).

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
- Without `-cp`, the default class path follows `Main.handleClasspath`: entries come from the `java.class.path` property, here the process `CLASSPATH` environment variable (the native analogue of the JVM launch classpath), split on the path separator; entries rejected by `FileSystem.getClasspath` (neither an existing directory nor an archive-shaped name) are `configure.incorrectClasspath` pending errors, and an unset or empty variable adds the `configure.noClasspath` pending error and falls back to `user.dir`.
- The path entries are searched in the order of `Main.setPaths`: `-endorseddirs`, `-bootclasspath` or the JDK, `-extdirs`, `-sourcepath`, `-cp`. Each entry gives its source file or its class file, whichever is newer (`FileSystem.internalFindClass`, `ClasspathDirectory.findClassInternal`), and its access rules. The jars of the class path bring those of their `Class-Path` header (`ClasspathJar.fetchLinkedJars`, `ManifestAnalyzer`), with the same rules. A `-bootclasspath` without `jrt-fs.jar` leaves only its own entries as the system classes. The files of `-extdirs` and `-endorseddirs` are taken in the order of their names, where ECJ follows the order of the file system. With `--release` older than the JDK, `-bootclasspath` has no effect, as in ECJ.
- `[-d directory]` after a source directory or a path entry gives the output directory of its sources, and `[-d none]` writes none (`Main.outputClassFiles`).
- Annotation processing is on at every source level unless `-proc:none` comes last (`Main.configure`). The processors are searched as `EclipseFileManager.handleOption` does: `--processor-module-path`, then `-processorpath`, then the last of `-cp` and `--module-path`, then `CLASSPATH`. `ecj::processing_args` gives the result to the shared pipeline as `-processorpath`, so a class path without a `META-INF/services/javax.annotation.processing.Processor` starts no JVM. Without `-s`, the generated sources go to the current directory. The messages of the processors come after the other problems (`Main.loggingExtraProblems`, `BaseMessagerImpl.createProblem`), and their errors do not stop the generation of the class files.
- `ecj::report::EcjReport` decides what is printed:
  - It finds each diagnostic's ECJ problem through its ECJ template, ignoring Javadoc problems; a template shared with a mandatory problem stays mandatory.
  - It gives the diagnostic the severity of the problem's option, or drops it when that option is `ignore`.
  - It drops warnings that have no ECJ counterpart.
  - It prints problems per compilation unit sorted by source start (`CompilationResult.getAllProblems`), capped by `maxProblemPerUnit`.
- `-d none` generates class files without writing them.
- `ecj::session` follows `Main.Logger` for `-log` (text and XML), `-verbose`, `-repeat` and `-progress`. The problem categories of the XML log come from `ProblemReporter.getProblemCategory` through `tables.sh`.
- `-nowarn:[folders]` drops the optional problems of the files below these folders, but not the task tags (`ProblemHandler.handle`, `Main.shouldIgnoreOptionalProblems`).

Deliberate divergences:

- the placeholder `compiler.version` of an unbuilt bundle is replaced by Merapi's version;
- code nested more than 131072 syntax nodes deep, or 1000 classes deep, and a constant that needs more than 30000 others are refused with an `Internal compiler error`, as ECJ does when its stack overflows, but without the source line and the trace;
- `-Xemacs` and `-time` are accepted and ignored;
- a log file in a directory that cannot be written is ignored without a message, where ECJ stops with "cannot open .log file";
- `-d ""` writes in the current directory, where ECJ tries the root of the file system and reports each class;
- `-verbose` lists the types that the sources name, in the order of ECJ with a single thread; ECJ also lists the types that it reads to look up methods and to compare types;
- in an XML log (`-log file.xml`), the arguments of a problem are those of its message, where ECJ gives qualified names; the class files of a unit are in the order of the source;
- the annotation processors run in the `javac` of the JDK: a processor that throws, a missing one or a malformed service file fails the compilation as in ECJ, with the message of `javac`; `-XprintRounds` and `-XprintProcessorInfo` print the text of `javac` on the standard error; Lombok on the class path works without the `-javaagent` that ECJ needs;
- processors that are only discovered (`-cp`, `--module-path` or `CLASSPATH`) never stop a compilation that ECJ accepts because of the JDK. With a JDK older than 21, Merapi cannot run them: it names their jars and compiles without them. A Lombok that fails in `init`, because it is too old for the JDK, is ignored and the other processors run (`OptionalLombok`): without its agent, Lombok does nothing in ECJ. These two messages are plain lines on the standard error, like the messages of ECJ on the class path: they are not problems, so `-failOnWarning` does not count them, and `-proc:none` removes them. With `-processor`, `-processorpath`, `--processor-module-path` or `-proc:only`, both cases are errors. Any other processor that fails stops the compilation, as in ECJ;
- beyond `maxProblemPerUnit` problems in a unit, the ones that are kept can differ when many optional warnings are enabled;
- after a syntax error, the text or the number of the messages often differs. In 2657 fixtures damaged at random and compiled with `-proceedOnError` (2026-12-27, `db8c7d5e9`), the output differed for 37%, with one more "Internal compiler error" for 3, and the exit code for 3, such as `public package p;` in a file, which Merapi accepts;
- the rare cases listed in [PLAN.md](../PLAN.md#known-differences-in-10);
- a method with more than 65535 slots of local variables is refused, as in javac. ECJ 3.47.100 gives no slot to the unused variables and accepts such a method when the used ones fit; with `-preserveAllLocals` it refuses it too ("Too many local variables");
- anonymous classes are numbered in the order of the text. ECJ can give other numbers, for example to those of the lambdas in the arguments of a generic method, and javac follows another order;
- class files follow javac, except where a program can see the difference: a compound assignment through access methods reads the field before it evaluates the operand, as `FieldReference.generateCompoundAssignment` does, and javac reads it afterwards; a null receiver is rejected by `getClass()` (`ReferenceExpression.generateCode`), so the `NullPointerException` has the message of ECJ; `$deserializeLambda$` also compares the instantiated method type (`CodeStream.generateSyntheticBodyForDeserializeLambda`), as javac 27 does;
- a conditional or switch expression of the null type is evaluated in a string concatenation: ECJ drops it, with its side effects and exceptions, as in `"x" + switch (n) { default -> { k++; yield null; } }`;
- `run(() -> switch (n) { default -> p ? 'a' : switch (n) { default -> aLong; }; })` with the overloads `run(Supplier<Integer>)` and `run(DoubleSupplier)` is accepted: ECJ selects the first one, since `SwitchExpression.Results.add` ignores a failed conditional result, and then rejects the call. It accepts the same lambda without the outer switch;
- javac's `rawtypes` lint follows `rawTypeReference`: in ECJ mode raw array creations are not reported, casts and explicit method type arguments are, and the message uses ECJ's short names and spans (`ProblemReporter.rawTypeReference`, `unsafeRawInvocation`).

### Verdicts that follow ECJ against the JLS

Where ECJ departs from the JLS in a deterministic way, `ecj` mode does the same, with ECJ's message and span. Bugs of ECJ that depend on order, crash or contradict themselves are not emulated; they are listed in `PLAN.md`. The rules below were checked with ECJ 3.37.0, 3.42.0, 3.44.0, 3.46.0, 3.47.0 and 3.47.100, which agree.

- **Compound assignment** (`CompoundAssignment.resolveType`). `a += "x"` needs an `a` of type `String` or exactly `Object`: `CharSequence`, `Comparable<String>`, `Serializable` and type variables are rejected (JLS 15.26.2 allows them). The operands are unboxed first, and a boxed `a` must unbox to the type of the result: `Character c; c += 1` is rejected.
- **Values whose type is captured from `? extends int[]`** (`Scope.getMethod`). Only the members of `Object` are found, so `list.get(0).clone()` is not visible (JLS 10.7 makes it public); `length` and iteration work on the expression itself. A local variable or a `for` variable declared with `var` has the type `Object` for such a value; a binding of a record pattern keeps the array type, since ECJ crashes there.
- **Most specific method with an explicitly typed lambda** (`Scope.mostSpecificMethodBinding`), when one function type returns a primitive type and the other a reference type:
  - against a method that is not generic in this parameter (`LambdaExpression.sIsMoreSpecific`), the reference type wins if no result is a standalone primitive expression, the primitive type if all are;
  - against a generic one (`InferenceContext18.isMoreSpecificThan`), the results are ignored: only `long <: T` is reduced, which holds if `T` has no bound, is the only type parameter and is used by no other parameter.
  - So `r(() -> id(4L))` is ambiguous between `<T> r(Supplier<T>)` and `r(LongSupplier)`.
- **Most specific method with variable arity.** The first parameter beyond the arguments only excludes a method when that of the other one is a proper subtype. `m(1)` selects `m(Integer, int...)` rather than `m(Object, String...)`; javac reports an ambiguity (JLS 15.12.2.5).
  With a generic other method, the parameter beyond the arguments only counts if that method declares it (`InferenceContext18.isMoreSpecificThan`): `f(2L)` selects `f(Number, int...)` rather than `<X> f(X...)`, where javac reports an ambiguity.
- **Explicit type arguments with overloads, one of them generic** (`Scope.mostSpecificMethodBinding`). ECJ keeps the methods that are not generic and compares the declared signatures, the `genericMethod()` of each candidate: with `void m(Number a)` and `<A> void m(A a)`, `<Integer>m(1)` calls the first method.
- **Outer instance of a local class** (`BlockScope.getEmulationPath`). `new C()` takes the innermost enclosing instance whose class is the outer class of `C` or a subclass, as for a member class. In a local class `N extends X` declared next to `C` in a method of `X`, `new C()` gives `N.this` to `C`; JLS 15.9.2 and javac give `X.this`.
- **Accessors of record patterns in field initializers** (`CodeStream.handleRecordAccessorExceptions`). An accessor that fails gives a `MatchException`, as JLS 14.30.2 requires; javac 21 to 27 let the exception of the accessor out of a field initializer.
- **Two explicitly typed lambdas for the same wildcard** (`InferenceVariable.get`). The inference variables of `InferenceContext18.inferFunctionalInterfaceParameterization` are named after the wildcard and the call, so two arguments whose parameters are the same interface with the same `? super T` must declare the same type. `f("a", (String s) -> 1, (Object s) -> 2)` is not applicable to `<T> f(T, Function<? super T, ?>, Function<? super T, ?>)`; an implicit lambda or another interface is accepted. This holds from 3.37.0 to 3.47.100; the next three rules were only checked with 3.47.100.
- **Exhaustive switch on an intersection** (`SwitchStatement.complainIfNotExhaustiveSwitch`). An intersection is neither sealed nor an enum: without a type pattern that covers it, a default is needed even if every permitted type is listed. A type variable with several bounds is sealed if one of them is.
- **Constant labels** (`SwitchStatement.gatherLabelExpression`, `CaseStatement.resolveConstantLabel`). `case null, default` does not dominate a constant that follows it. A constant variable of type `String` is allowed for a selector of type `Object`, `CharSequence` or `? super String`, but a string literal is not.
- **Local variables read from a static context** (`Scope.getBinding`, `NameReference.checkLocalStaticClassVariables`). Constants are allowed from a local enum, interface or static member, unlike from a local record. An inner class of a local enum may read any effectively final variable.
- **Members of an intersection type** (`IntersectionTypeBinding18.canBeSeenBy`). All its types must be visible to select a member, also through an array: after `var x = flag ? new p.A() : new p.B()`, `x.hi()` fails with "The type H & I is not visible" when `p.H` is not public. Assigning or casting `x` is allowed.

## 3. ECJ-only warnings

The test bases enable several warnings by default (`AbstractRegressionTest.getCompilerOptions`): unused private members, unused imports, local and field hiding, accidental boolean assignment, synthetic access, unnecessary else, dead code. These analyses have no javac counterpart.

They live in `merapi-check` and run only when the ECJ options map enables them, so that javac mode pays nothing.

Done:

- **Uses.** With `CheckOptions::record_uses`, attribution records every use of a field, method, method reference, type, local and import, with its position, in `Sources::uses` (`unused.rs`). A use inside the member itself does not count, as in `ASTNode.isFieldUseDeprecated` and its siblings.
- **Unused private members** (`unused.rs`): `ProblemReporter.unusedPrivateField/Method/Constructor/Type`.
  - A field only written to is unused (`Reference.reportOnlyUselesslyReadPrivateField`).
  - Local and anonymous types count as private (`isOrEnclosedByPrivateType`).
  - Exempt: enum constants, serialization members, every member of a class with a `native` method, non-private overriding methods, JUnit `@MethodSource` targets (`TypeDeclaration.getJUnitMethodSourceValues`), members of a private type reachable through a non-private subtype (`SourceTypeBinding.tagIndirectlyAccessibleMembers`), members with a non-standard annotation (`excludeDueToAnnotation`).
  - Private constructors follow `complainOnUnusedPrivateConstructor`.
- **Unused locals**: `ProblemReporter.unusedLocalVariable`, as `BlockScope.computeLocalVariablePositions` raises it. Catch parameters have their own option and `_` is never reported; before Java 22, resources and case-label or record-pattern bindings count as used.
  - Unless unused variables are preserved, the initializer of an unused one is discarded, so `int q = p++` also leaves `p` unused (`LocalDeclaration.generateCode`).
- **Documentation comments** (`ecj_doc_parser.rs`, `ecj_doc_references.rs`, `ecj_javadoc.rs`): `AbstractCommentParser` and `JavadocParser` for the syntax, `Javadoc.resolve` and the `Javadoc*Reference` nodes for the references, and the missing comments and tags, with the options for their visibility, overriding methods and descriptions.
- **Unused signatures** (`unused.rs`, `ecj_thrown.rs`): parameters (`MethodScope.checkUnusedParameters`), catch parameters, type parameters and declared exceptions (`ExceptionHandlingFlowContext.complainIfUnusedExceptionHandlers`), with their options for overriding methods and documentation comments.
- **Optional analyses** (`ecj_analyses.rs`, `ecj_members.rs`), all off by default:
  - boxing, assigned parameters, unqualified fields, redundant superinterfaces, switches without a `default`;
  - string literals without `//$NON-NLS-n$` (`CompilationUnitDeclaration.reportNLSProblems`) and task tags (`Scanner.checkTaskTag`);
  - redundant type arguments (`AllocationExpression.checkTypeArgumentRedundancy`), found by attributing the creation again with a diamond;
  - methods that can be static (`MethodDeclaration.analyseCode`, `Scope.tagAsAccessingEnclosingInstanceStateOf`), synthetic accesses (`manageSyntheticAccessIfNecessary`), documented deprecations without `@Deprecated`, overridden deprecated methods.
- **Hiding** (`hiding.rs`): `ProblemReporter.localVariableHiding`, `fieldHiding` and `typeHiding(TypeParameter, ...)`, with `specialParameterHidingField` and the serialization exemptions.
- **Dead code** (`ecjflow`): reported by the port of ECJ's flow analysis (section 4), with `Statement.complainIfUnreachable`, `fakeReachable`, `optimizedBooleanConstant`, `deadCodeInTrivialIfStatement` and `isKnowDeadCodePattern`, including the dead branches found by null analysis. Unused locals are silenced by flow errors in their method, since ECJ never runs `computeLocalVariablePositions` there. A compound assignment or `++`/`--` in unreachable code leaves its local used: ECJ decrements `useFlag` during analysis and restores it only in `generateCode` (`Reference.reportOnlyUselesslyReadLocal`), which never runs for dead code.
- **Static access** (`lints.rs`): `NonStaticAccessToStaticField/Method` and `IndirectAccessToStaticField/Method`, raised where `FieldReference`, `QualifiedNameReference`, `MessageSend` and `ReferenceExpression` resolve, replace javac's `static` lint in ECJ mode.
- **Javadoc references** with `doc.comment.support` mark imports used; null annotations only stay neutral for `excludeDueToAnnotation` when annotation-based null analysis is enabled.
- **Unused imports**: `CompilationUnitDeclaration.checkUnusedImports`, only for units without errors. Same-package top-level imports and duplicates are unused. On-demand imports are reported by their package or type name.
- **Error taint**, after `ignoreFurtherInvestigation`: an error inside a method silences that method's reports, an error at type level the whole type, a syntax error the whole unit. These reports are computed even when errors stop javac's pipeline before flow analysis, as ECJ reports them with `-proceedOnError`.
- **`@SuppressWarnings`** (`EcjReport`), after `CompilationUnitDeclaration.finalizeProblems`:
  - the problem's `IrritantSet` token or `all` drops it;
  - the first type of a unit also covers its imports;
  - mandatory errors are never suppressed, optional errors only with `suppressOptionalErrors`.

Historical full-suite measurements: 6799/13783 (49%), up from 6625/13783 before these warnings; 7565/13783 (54.9%) raw and 7565/13189 (57.4%) excluding bytecode comparisons after the initial flow and null analysis work (section 4). These are not current pass rates. Later targeted runs reached 431/433 in `MethodVerifyTest` and 271/282 in `SealedTypesTests`; the 2 and 11 remaining failures respectively compared disassembled bytecode.

Out of scope (user decision, 2026-12-08): tests that compare ECJ's own disassembled bytecode (`AbstractRegressionTest.checkDisassembledClassFile`, reported as "unexpected bytecode sequence" or "Wrong contents"). `ecj` mode emits javac's bytecode, so these comparisons are not targeted; every other test is. The pass rate is reported both raw and excluding them: 6799/13783 (49.3%) raw, 6799/13189 (51.6%) without the 594 bytecode failures. Failing bytecode comparisons per class: `TypeAnnotationTest` 141, `JSR308SpecSnippetTests` 47, `RecordsRestrictedClassTest` 44, `GenericTypeTest` 39, `StackMapAttributeTest` 36, `BooleanTest` 33, `ForeachStatementTest` 30, `JSR335ClassFileTest` 27, `JEP181NestTest` 26, `InnerEmulationTest` 22, `TryStatementTest` 22, `InnerEmulationTest_1_5` 15, `SealedTypesTests` 14, `CastTest` 10, `MethodParametersAttributeTest` 10, `EnumTest` 8, `LocalEnumTest` 7, `ArrayTest` 5, `ForStatementTest` 5, `StringConcatTest` 5, `SwitchTest` 5, `LineNumberAttributeTest` 4, `NullReferenceTest` 4, `AnnotationTest` 3, `DebugAttributeTest` 3, `EnclosingMethodAttributeTest` 3, `FlowAnalysisTest` 3, `InterfaceMethodsTest` 3, `SwitchPatternTest` 3, `ConstantTest` 2, `ModuleCompilationTests` 2, `ProgrammingProblemsTest` 2, and one each in `AutoBoxingTest`, `BootstrapMethodAttributeTest`, `Compliance_1_3`, `Compliance_1_4`, `Compliance_1_5`, `Compliance_CLDC`, `Jsr14Test`, `MethodVerifyTest`, `RepeatableAnnotationTest`, `SerializableLambdaTest`, `VarargsTest`.

Problem ranges (`ecj_spans.rs`): javac points at one position where ECJ underlines a source range. In `ecj` mode the common problems are widened to ECJ's ranges: unhandled exceptions (the invocation, allocation or `throw`), the default constructor problem (the type name), unreachable code (the statement), undefined or ambiguous methods (the selector), type mismatches and casts (the whole expression), `return` with a value in a `void` method. ECJ also runs flow analysis when attribution failed (`AbstractMethodDeclaration.analyseCode` skips only methods marked `ignoreFurtherInvestigation`), so `ecj` mode always runs it and drops flow problems inside members with errors.

Restricted identifiers: a type reference or declaration named `yield`, `record`, `sealed` or `permits` is `RestrictedTypeName` (`ProblemReporter.validateRestrictedKeywords`), with the Java version of the feature, and does not stop the compilation as javac's syntax error does.

`ecjflow/walk.rs` checks unnecessary `else` branches and unused labels. The ECJ reporter handles `unusedWarningToken`.

Known differences: the body of `{@snippet}` and the Markdown comments (`///`) are not validated; a generic class whose own deprecation ECJ reports in `{@link #member}`, depending on whether its parameterized type was created before the annotation was read (`ParameterizedTypeBinding` copies the modifiers), is never reported; ECJ infers a few creations with a generic varargs argument that javac cannot, so their type arguments are not reported as redundant; a type variable inferred from arguments and a target with opposite null annotations keeps none, where ECJ keeps those of the arguments; before Java 22, `_` as a lambda parameter silences the other reports of its unit.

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

  Checks: argument and return contracts (`nullityMismatch*`), override compatibility, redundant annotations, unchecked conversions from legacy types, and external annotations (`-annotationpath`) through the `.eea` format of `ExternalAnnotationProvider`. They come from the directories and archives of the option, or with `-annotationpath CLASSPATH` from the path entries, and apply to class files and to the sources of the command line (`Main.getCompilationUnits`). The annotations of type parameters and of `super` lines are not read.
- **Status.** The four steps are ported in `merapi-check/src/ecjflow`: `nulls.rs`, `nullwalk.rs`, `nullbounds.rs`, `nulldefaults.rs` and `nulloverride.rs` hold the annotations. Step 1 is in `merapi-check/src/ecjflow`: `info.rs` holds `UnconditionalFlowInfo` (256-bit words, extra words beyond) and `ConditionalFlowInfo`; `walk.rs` follows each `analyseCode` with ECJ's flow contexts (`LoopingFlowContext`, `SwitchFlowContext`, `FinallyFlowContext`, `ExceptionHandlingFlowContext`, `InsideStatementWithFinallyBlockFlowContext`), their `conditionalLevel`, deferred null checks and `initsOnFinally`; `facts.rs` takes what the syntax lacks (unboxing, string concatenation, static fields, constants) from the attributed IR. Local and anonymous types are analysed inline with a copy of the enclosing flow (`TypeDeclaration.internalAnalyseCode`). Assertion utilities (`MessageSend.detectAssertionUtility`), `expressionNonNullComparison`, switch expression null status and "Comparing identical expressions" (`Expression.getDirectBinding`) are covered. Measured: `NullReferenceTest` 581/595, `NullReferenceTestAsserts` 28/32, `FlowAnalysisTest` 82/118.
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
- **Status.** Steps 1 and 2 and the local part of step 3 are ported in `merapi-check/src/ecjflow/leak.rs`, driven by the flow walker: tracking variables and their closing-state bits, the whitelists of `TypeConstants` (wrappers, resource-free, fluent, `CloseMethodRecord` helpers, `java.nio.file.Files`), `BlockScope.checkUnclosedCloseables` with the `IteratorForReporting` stages and ECJ's scope layout, `LoopingFlowContext.recordExitAgainstResource`, and the `useAnnotations` branches of `FakedTrackingVariable` (owning state, `@Owning` parameters, fields and returns, `ShouldMarkMethodAsOwning`). Owning tags are read from source declarations by annotation name and arity. The field and override checks (`OwningFieldShouldImplementClose`, `NotOwningResourceField`, `StaticResourceField`, `OverrideReducingParamterOwning`, `OverrideAddingReturnOwning`) and the owning tags of binary methods are done too. Measured: `ResourceLeakTests` 169/179, `ResourceLeakAnnotatedTests` 184/214. A `@NotOwning` closeable class counts as resource-free (source classes only).
