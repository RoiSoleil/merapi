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
2. Check it with the `SHA256SUMS` file of the same page. On Linux: `sha256sum --check --ignore-missing SHA256SUMS`. On macOS: `shasum -a 256 --check --ignore-missing SHA256SUMS`.
3. Unpack it, then run `merapi`, or `javac` from the same directory.

The programs are not signed. macOS and Windows can ask for a confirmation the first time.

For Maven and Gradle, follow the [README](https://github.com/RoiSoleil/merapi/blob/v1.0.0/README.md#use-with-maven). The Maven artifact is `io.github.roisoleil:merapi-maven:1.0.0`. The same file is in the archives, as `lib/merapi-maven.jar`.

## Measurements

### Real projects

Each project was built with `javac` and with Merapi, on the same JDK.

| Measure | 2026-12-19 | Release |
|---|---|---|
| Projects built by both compilers | 996 of 999 | TO FILL |
| Compilation time, median | 2.86 times faster than `javac` | TO FILL |
| Projects compiled faster by Merapi | 917 of 992 | TO FILL |
| Full build time, median | 1.31 times faster | TO FILL |
| Peak memory, median | 12.4% lower | TO FILL |
| Compilation time with annotation processors or plug-ins, median | 1.59 times faster | TO FILL |
| Compilation time without them, median | 4.66 times faster | TO FILL |

Source: [run of 2026-12-19](https://github.com/RoiSoleil/ecj-non-regression-test/actions/runs/50450319105), Merapi `f40214e1`. A successful build does not prove that the class files are equivalent: 53 of the 992 pairs had different numbers of classes.

On Windows, Merapi built 976 of 999 projects in the [run of 2026-12-25](https://github.com/RoiSoleil/ecj-non-regression-test/actions/runs/51799274492), Merapi `917419a30`. 15 builds failed and 8 did not use Merapi. That run has no `javac` build to compare with.

### Same verdict as the reference compilers

On 2026-12-27, Merapi `cf6c2fd82` compiled the sources of 292 open source projects on one machine, in settings of `javac` 17, 21, 25 and 27 and of ECJ 3.47.100. It accepted and refused the same sources as the reference compiler in the 979 comparisons.

This local measure has a limit: many dependencies were not on the machine. The reference compiled the whole project in every setting for only 124 of the 292 projects. For the others, some or all of the comparisons only show that both compilers refuse the sources.

In a first run, 31 comparisons with ECJ gave different verdicts. Those class paths had a jar with packages of the JDK, such as `org.w3c.dom`. These jars were removed for the figures above, and Merapi gives the verdict of ECJ in this case since then.

On the release commit: TO FILL.

### Single modules

On 2026-12-02, Merapi `5478e9b` was 5.6 to 17.6 times faster from the command line than a `javac` already warm in a JVM. The modules are Commons Lang, Commons Collections, Jackson Core, Jackson Databind and Guava, on JDK 21 and 12 CPUs. [Details](https://github.com/RoiSoleil/merapi/blob/v1.0.0/PLAN.md#warm-javac-benchmark-2026-12-02).

## Known limits

Keep a `javac` build as a reference when you adopt Merapi, and compare the results of the tests.

### `javac` mode

- **Class files are equivalent, not always identical.** When a compilation fails, Merapi writes no class file at all. `javac` can leave some.
- **Explicit type arguments.** With `void m(String s)` and `<T> void m(T t)`, Merapi refuses `this.<String>m("b")` as ambiguous. With more parameters, it can select the generic method where `javac` selects the other one. Remove the type argument.
- **Several bounds.** With `T extends I & J`, when both declare `m` with different generic parameters, Merapi can miss an exception that `javac` requires you to handle. It does not check the bounds of `T` in `HasName<T>::getName`.
- **Missing class files.** When a superclass is missing from the class path, Merapi refuses a few calls that `javac` accepts, such as `Collections.addAll(new ArrayList<Y>(), y)` when the superclass of `Y` is missing.
- **Answers that depend on the order of the sources.** Where `javac` changes its answer with this order, or crashes, Merapi follows the Java specification.
- **Options without effect.** `-Xdoclint` checks nothing, `-verbose` prints nothing, and `-bootclasspath` does not change where the Java API is found: use `--release`.
- **Partial warnings.** `-Xlint:classfile`, `-Xlint:module` and `-Xlint:preview` do not report everything.
- **Annotation processors.** The `init` method of a processor runs twice when it reports an error and no processor applies to the sources. Compilation gains less speed than without processors.
- **Compiler API.** Calls through `javax.tools` with a custom file manager, or with processor objects, use the compiler of the JDK.
- **JDK in use.** `--help`, `-X` and `--help-lint` print the text of JDK 27. With JDK 17, some `float` and `double` values in constant strings have fewer digits, as with JDK 19 and later.

### Eclipse mode

- **The reference is ECJ 3.47.100.** Another version can give other messages. The class files follow `javac`, not ECJ.
- **Annotation processors must be named.** Merapi does not run a processor that is only on the class path, and says nothing: the generated classes are missing. Add `-processorpath`, `-processor` or `-proc:full`. The notes of the processors are not printed, and with JDK 21 their warnings are not printed either. Without `-s`, the generated sources go to the directory of `-d`.
- **Files with syntax errors.** Merapi refuses them, as ECJ does, with very rare exceptions. The text and the number of the messages often differ. With `-proceedOnError`, a badly broken file can print one more line, `internal compiler error`.
- **Raw types and complex generic calls.** A few calls get another verdict than with ECJ, for example `id(new ArrayList<>(id(raw)))`, which only ECJ refuses.
- **Exceptions.** ECJ accepts `try { throw null; } catch (IOException e) { }`, and `t.m()` with `T extends I & J` when only one of the bounds throws. Merapi can refuse them.
- **Explicit type arguments.** As in `javac` mode, `X.<String>k("b", "c")` can select the generic method.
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
