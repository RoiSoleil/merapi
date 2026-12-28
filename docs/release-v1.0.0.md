# Merapi 1.0

Merapi is a Java compiler written in Rust. It takes the command line of `javac`, reports errors and warnings in the same format, and writes equivalent class files, faster. This is its first final release.

## What Merapi does

- **Compiles Java 8 to 28.** All the language features up to JDK 28 (early access), `--release 8` to `--release 28`, and the preview features of the JDK in use.
- **Takes the options of `javac`.** Modules, `-Xlint`, `-Werror`, `-h`, `-parameters` and argument files included. The [option table](https://github.com/RoiSoleil/merapi/blob/v1.0.0/docs/javac-options.md) gives the status of each option.
- **Runs annotation processors and plug-ins.** Lombok, MapStruct, Immutables, AutoValue and Error Prone run in the `javac` of your JDK, then Merapi compiles the result.
- **Works with Maven and Gradle.** In the JVM of Maven or in a separate process with Maven; in a separate process with Gradle, on Linux and macOS.
- **Can follow the Eclipse compiler.** `--mode=ecj` takes the options of ECJ and follows its rules and its messages, null and resource leak analyses included. The optional warnings of ECJ, such as unused parameters, missing `//$NON-NLS$` tags or invalid Javadoc, are available too. This mode is supported, within the limits below.

## Supported JDKs

Merapi needs an installed JDK, found through `JAVA_HOME` or `PATH`. It reads the Java API from it.

| JDK | Compile | Annotation processors, plug-ins, `-Xprint` | In the JVM of Maven |
|---|---|---|---|
| 17 | yes | no | no |
| 21 or later | yes | yes | yes |

The JDK does not limit the target: with JDK 21, `--release 8` works as with `javac`.

## Install

1. Download the archive of your platform: Linux (x86_64, aarch64), macOS (aarch64, x86_64) or Windows (x86_64).
2. Check it with the `SHA256SUMS` file of the same page. On Linux: `sha256sum --check --ignore-missing SHA256SUMS`. On macOS: `shasum -a 256 --check --ignore-missing SHA256SUMS`. On Windows, `(Get-FileHash merapi-v1.0.0-windows-x86_64.zip).Hash` in PowerShell must give the value of the file in `SHA256SUMS`; upper or lower case does not matter.
3. Unpack it, then run `merapi`, or `javac` from the same directory.

The programs are not signed. macOS and Windows can ask for a confirmation the first time.

For Maven and Gradle, follow the [README](https://github.com/RoiSoleil/merapi/blob/v1.0.0/README.md#use-with-maven). The Maven artifact is `io.github.roisoleil:merapi-maven:1.0.0`. The same file is in the archives, as `lib/merapi-maven.jar`.

## Measurements

### Real projects

Each project was built with `javac` and with Merapi, on the same JDK.

| Measure, on Linux | 2026-12-19 | 2026-12-27 |
|---|---|---|
| Projects built by both compilers | 996 of 999 | 999 of 999 |
| Compilation time, median | 4.20 times faster than `javac` | 4.30 times faster |
| Projects compiled faster by Merapi | 940 of 992 | 975 of 995 |
| Full build time, median | 1.31 times faster | 1.36 times faster |
| Peak memory, median | 12.4% lower | 20.8% lower |
| Compilation time with annotation processors or plug-ins, median | 1.79 times faster | 2.06 times faster |
| Compilation time without them, median | 5.71 times faster | 6.04 times faster |

Sources: [run of 2026-12-19](https://github.com/RoiSoleil/ecj-non-regression-test/actions/runs/50450319105), Merapi `f40214e1`, and [run of 2026-12-27](https://github.com/RoiSoleil/ecj-non-regression-test/actions/runs/52141068671), Merapi `ceb0c28ca`. Both runs were on Linux. The figures were not measured again on this release, which contains several later fixes. Most of them come from the comparison of its classes, described below, with those of `javac`.

- **Only the compilation is 4.3 times faster.** The full build is 1.36 times faster, because Maven also downloads dependencies and runs other plug-ins.
- **The gain depends on the size of the project.** When Merapi needs at least one second, compilation is 2.74 times faster (median of 567 projects). With annotation processors or plug-ins, it is 2.06 times faster (381 projects).
- **The median has a margin.** Its 95% interval goes from 3.98 to 4.57. The test bench often uses a newer Maven compiler plug-in with Merapi. In the 736 projects with the same version on both sides, the median is 3.80.
- **The compilation times are corrected.** The previous measure, 2.86 then 2.80 times faster, counted downloads between two modules as compilation. It is corrected for both compilers and both runs.
- **The two sides did not always do the same work.** In 82 projects, the test bench asked only `javac` to run the annotation processors of the class path. In 10 projects, one of the builds waited for Maven Central, which limited the downloads. Without these projects, the median compilation is 4.35 times faster and the full build 1.36 times faster. The table keeps them.
- **48 projects have different numbers of classes, and the test bench explains them.** In 44, Merapi has more: the bench uses a newer Maven compiler plug-in with it, which adds `package-info` classes. In 4, Merapi has fewer: the bench did not run the annotation processors or the Groovy compiler with it.
- **A successful build does not prove that the class files are equivalent.** The unit tests and the class files were compared apart, below.

On Windows, Merapi built 975 of 999 projects in the [run of 2026-12-27](https://github.com/RoiSoleil/ecj-non-regression-test/actions/runs/52163269186), Merapi `ceb0c28ca`. The test bench did not use Merapi in 8 projects, and 16 builds failed. That run has no `javac` build to compare with.

- In 15 of the 16 failures, a step unrelated to the compiler failed, such as npm, protoc, Scala or a script.
- The last one, Checkstyle, was a defect of Merapi. With very long string concatenations, Merapi could stop the JVM of Maven after it wrote the classes. This release fixes it: Checkstyle builds on Windows in a [separate run](https://github.com/RoiSoleil/ecj-non-regression-test/actions/runs/52227813024), with 17,392 classes, [as many as `javac`](https://github.com/RoiSoleil/ecj-non-regression-test/actions/runs/52176723706). The full run was not repeated.

### Unit tests of real projects

On 2026-12-28, the test bench compiled 60 projects with `javac` and with Merapi `28e440388`, then ran their unit tests on Linux ([run](https://github.com/RoiSoleil/ecj-non-regression-test/actions/runs/52252719312)). 20 projects were chosen, and 40 were drawn at random. 52 of them ran tests with both compilers.

| Result | Projects |
|---|---|
| Same test results | 48 |
| Different test results | 2 |
| Not proven, another compiler wrote some of the classes | 2 |
| Excluded, no test ran | 8 |

2,015,031 tests ran on both sides. Guava alone has 1,725,926 of them. 1,973 tests fail with both compilers.

The 2 differences come from chance: Commons Math has tests with random numbers without a fixed seed, and Karate has a test that depends on the depth of the stack.

### Class files compared with `javac`

On 2026-12-28, the test bench compared the class files of 997 projects, compiled on Linux with `javac` and with Merapi `68cedbb5f` ([run](https://github.com/RoiSoleil/ecj-non-regression-test/actions/runs/52268612188)).

| Result | Class files |
|---|---|
| On both sides | 1,498,682 |
| Identical, byte for byte | 1,489,434 (99.38%) |
| Different only in details, such as line numbers or the order of the constants | 6,643 |
| Other differences that also appear between two runs of `javac` | 296 |
| Other differences | 2,309 |

In all, 1,528 class files change from one run of `javac` to another, those in the details included.

This comparison found defects that changed the behaviour of programs. For example, `v instanceof Long l ? Math.abs(l) : 2.0` gave a `Long` instead of a `Double`, the JVM refused the class of some methods whose `try` block only returns, and records lost annotations when a processor ran. This release fixes most of them, these three included. [PLAN.md](https://github.com/RoiSoleil/merapi/blob/v1.0.0/PLAN.md#known-differences-in-10) lists the known ones that remain. The 2,309 other class files were not all explained one by one, and the comparison was not repeated after the fixes.

### Same verdict as the reference compilers

On 2026-12-27, Merapi `cf6c2fd82` compiled the sources of 292 open source projects on one machine, in settings of `javac` 17, 21, 25 and 27 and of ECJ 3.47.100. It accepted and refused the same sources as the reference compiler in the 979 comparisons: 528 with `javac` and 451 with ECJ.

This local measure has a limit: many dependencies were not on the machine. The reference compiled the whole project in every setting for only 124 of the 292 projects. For the others, some or all of the comparisons only show that both compilers refuse the sources.

In a first run, 31 comparisons with ECJ gave different verdicts. Those class paths had a jar with packages of the JDK, such as `org.w3c.dom`. These jars were removed for the figures above, and Merapi gives the verdict of ECJ in this case since then.

This measure was not repeated later. The Linux run of 2026-12-27 shows one thing: `javac` and Merapi both accept the 999 projects.

### Single modules

On 2026-12-02, Merapi `5478e9b` was 5.6 to 17.6 times faster from the command line than a `javac` already warm in a JVM. The modules are Commons Lang, Commons Collections, Jackson Core, Jackson Databind and Guava, on JDK 21 and 12 CPUs. [Details](https://github.com/RoiSoleil/merapi/blob/v1.0.0/PLAN.md#warm-javac-benchmark-2026-12-02).

## Known limits

Keep a `javac` build as a reference when you adopt Merapi, and compare the results of the tests.

### Both modes

- **Extremely nested code.** Merapi refuses code nested more than 131,072 levels deep in the syntax tree, more than 1,000 classes inside each other, or a chain of more than 30,000 constants. In `javac` mode, it prints "The system is out of resources." with exit code 3, as `javac` does when its stack is full. In Eclipse mode, it prints "Internal compiler error". These limits do not depend on `-Xss`. Absurd code can still use up the memory.
- **An anonymous class in a `switch` in a conditional.** `q > 1 ? switch (q) { default -> new ArrayList<>() { }; } : null` is refused with "not implemented yet". Write the type argument: `new ArrayList<Integer>() { }`.

### `javac` mode

- **Class files are equivalent, not always identical.** When a compilation fails, Merapi writes no class file at all. `javac` can leave some. The name of a serializable lambda can differ: an object that holds one, written by classes of one compiler, can fail to load with the classes of the other. With JDK 21, a collection that holds an object of the wrong type can give a `ClassCastException` where the program of `javac` 21 goes on. The program of `javac` 27 fails too.
- **An abstract class and two interfaces.** A class extends an abstract class whose method `m` throws an exception, and implements two interfaces, one where `m` also throws and one where `m` is a default method without `throws`. Merapi can refuse a call to `m()` that `javac` accepts: "unreported exception".
- **Several bounds.** With `T extends I & J`, when both declare `m` with different generic parameters, Merapi can miss an exception that `javac` requires you to handle. When `I` redefines without `throws` a default method `m` of a common parent `H` that throws, Merapi refuses `t.m()` with `T extends J & I`, which `javac` accepts; write `T extends I & J`. It does not check the bounds of `T` in `HasName<T>::getName`.
- **Missing class files.** When a superclass is missing from the class path, Merapi refuses a few calls that `javac` accepts, such as `Collections.addAll(new ArrayList<Y>(), y)` when the superclass of `Y` is missing.
- **Answers that depend on the order of the sources.** Where `javac` changes its answer with this order, or crashes, Merapi follows the Java specification.
- **Options without effect.** `-Xdoclint` checks nothing, `-verbose` prints nothing, and `-bootclasspath` does not change where the Java API is found: use `--release`. With `-source 8 -target 8` alone, a class of your class path that also exists inside the JDK, such as `org.w3c.dom.xpath`, can be taken from the JDK: use `--release 8`.
- **Partial warnings.** `-Xlint:classfile`, `-Xlint:module` and `-Xlint:preview` do not report everything.
- **Annotation processors.** The `init` method of a processor runs twice when it reports an error and no processor applies to the sources. Compilation gains less speed than without processors.
- **Compiler API.** Calls through `javax.tools` with a custom file manager, or with processor objects, use the compiler of the JDK.
- **JDK in use.** `--help`, `-X` and `--help-lint` print the text of JDK 27. With JDK 17, some `float` and `double` values in constant strings have fewer digits, as with JDK 19 and later.

### Eclipse mode

- **The reference is ECJ 3.47.100.** Another version can give other messages. The class files follow `javac`, not ECJ.
- **Explicit type arguments can call another method than with ECJ, without an error.** With `static void m(Number n)` and `static <A> void m(A a)`, `C.<Integer>m(1)` calls the generic method, and ECJ calls `m(Number)`: the program behaves differently. Merapi can also refuse such a call as ambiguous. Remove the type argument: the call `C.m(1)` selects the same method as ECJ.
- **Annotation processors.** Merapi finds them on the class path, as ECJ does. With JDK 17, or with a Lombok too old for the JDK, it prints a message and compiles without them, so the generated code is missing; when you name them with `-processor` or `-processorpath`, the compilation fails. Without `-s`, the generated sources go to the current directory, as with ECJ.
- **Files with syntax errors.** Merapi refuses them, as ECJ does, with very rare exceptions. The text and the number of the messages often differ. With `-proceedOnError`, a badly broken file can print one more line, `internal compiler error`.
- **Raw types and complex generic calls.** A few calls get another verdict than with ECJ, for example `id(new ArrayList<>(id(raw)))`, which only ECJ refuses.
- **Exceptions.** ECJ accepts `try { throw null; } catch (IOException e) { }`, and `t.m()` with `T extends I & J` when only one of the bounds throws. Merapi can refuse them. The case of the common parent `H`, described for `javac` mode, is refused in this mode too.
- **Bugs of ECJ are not copied** when they depend on the order of the sources or make ECJ fail. ECJ also accepts `new ArrayList<>(l)` from a `List<List>` to a `List<List<String>>`; Merapi refuses it, as `javac` does.
- **More than 100 problems in a file.** ECJ keeps 100 problems per file. With many optional warnings, as with `-warn:all`, Merapi does not always keep the same ones. `-maxProblems` raises the limit.
- **Optional warnings.** A few are missing, such as "The allocated object is never used" for a variable that is never read. The code in `{@snippet}` and the Markdown comments (`///`) are not checked.
- **Options without effect.** `-Xemacs`, `-verbose`, `-log`, `-time`, `-progress`, `-repeat` and `-bootclasspath` are accepted and do nothing.

### Maven and Gradle

- **Gradle on Windows.** The script that prepares a JDK for Gradle only exists for Linux and macOS.
- **Maven 4.** Not tested with maven-compiler-plugin 4.

PLAN.md [lists the rare cases](https://github.com/RoiSoleil/merapi/blob/v1.0.0/PLAN.md#known-differences-in-10) of both modes. [ECJ compatibility](https://github.com/RoiSoleil/merapi/blob/v1.0.0/docs/ecj-mode.md) gives the details.

## Coming from a preview

- Replace the archive, and the version of `merapi-maven` in your POM.
- The archives now contain `NOTICE` and `THIRD-PARTY-LICENSES.txt`, and each release has a `SHA256SUMS` file.

## License

[Eclipse Public License 2.0](https://github.com/RoiSoleil/merapi/blob/v1.0.0/LICENSE). [NOTICE](https://github.com/RoiSoleil/merapi/blob/v1.0.0/NOTICE) names the parts that come from the Eclipse Compiler for Java.
