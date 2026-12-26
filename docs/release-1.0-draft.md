# Merapi 1.0 (draft)

> Draft. Replace every `TO FILL` and check every figure on the release commit. The release workflow reads the final text from `docs/release-v1.0.0.md` and refuses a text with this paragraph, a `TO FILL` or a relative link (`scripts/check-release-notes.sh`).

Merapi is a Java compiler written in Rust. It takes the command line of `javac`, reports the same errors and warnings, and writes equivalent class files, faster. This is its first final release.

## What Merapi does

- **Compiles Java 8 to 28.** All the language features up to JDK 28 (early access), `--release 8` to `--release 28`, and the preview features of the JDK in use.
- **Takes the options of `javac`.** Modules, `-Xlint`, `-Werror`, `-h`, `-parameters` and argument files included. The [option table](https://github.com/RoiSoleil/merapi/blob/v1.0.0/docs/javac-options.md) gives the status of each option.
- **Runs annotation processors and plug-ins.** Lombok, MapStruct, Immutables, AutoValue and Error Prone run in the `javac` of your JDK, then Merapi compiles the result.
- **Works with Maven and Gradle.** In the JVM of Maven or in a separate process with Maven; in a separate process with Gradle, on Linux and macOS.
- **Can follow the Eclipse compiler.** `--mode=ecj` takes the options of ECJ and gives its verdicts and messages, null and resource leak analyses included. The optional warnings of ECJ, such as unused parameters, missing `//$NON-NLS$` tags or invalid Javadoc, are available too. This mode is supported, within the limits below.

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

On 2026-12-26, Merapi `97f921763` compiled the sources of 227 open source projects in the settings of `javac` 17, 21, 25 and 27 and of ECJ 3.47.100. It accepted and refused the same sources as the reference compiler in the 782 comparisons. Release: TO FILL.

### Single modules

On 2026-12-02, Merapi `5478e9b` was 5.6 to 17.6 times faster from the command line than a `javac` already warm in a JVM. The modules are Commons Lang, Commons Collections, Jackson Core, Jackson Databind and Guava, on JDK 21 and 12 CPUs. [Details](https://github.com/RoiSoleil/merapi/blob/v1.0.0/PLAN.md#warm-javac-benchmark-2026-12-02).

## Known limits

Keep a `javac` build as a reference when you adopt Merapi, and compare the results of the tests.

### `javac` mode

- **Class files are equivalent.** They are often identical to those of `javac`, but this is not guaranteed.
- **No partial output.** When a compilation fails, Merapi writes no class file. `javac` can leave the classes that it finished before the first error.
- **Missing class files.** When a superclass is missing from the class path, Merapi refuses a few calls that `javac` accepts, such as `Collections.addAll(new ArrayList<Y>(), y)` when the superclass of `Y` is missing.
- **Rare differences of verdict.** Where the answer of `javac` depends on the order of the sources, or where `javac` crashes, Merapi follows the Java specification. PLAN.md [lists the cases](https://github.com/RoiSoleil/merapi/blob/v1.0.0/PLAN.md#milestone-results).
- **Options without effect.** `-Xdoclint` checks nothing and `-verbose` prints nothing. The boot class path and extension directory options do not change where classes are found.
- **Partial warnings.** `-Xlint:classfile`, `-Xlint:module` and `-Xlint:preview` do not report everything.
- **Annotation processors.** The `init` method of a processor can run twice. The gain in speed is smaller than without processors.
- **Compiler API.** Calls through `javax.tools` with a custom file manager, or with processor objects, use the compiler of the JDK.
- **Help texts.** `--help`, `-X` and `--help-lint` print the text of JDK 27, whatever the JDK in use.
- **JDK 17.** In constant strings, some `float` and `double` values have fewer digits, as with JDK 19 and later: `8.41E21` instead of `8.409999999999999E21`.
- **Gradle on Windows.** The script that prepares a JDK for Gradle only exists for Linux and macOS.
- **Maven 4.** Not tested with maven-compiler-plugin 4.

### Eclipse mode

- **The reference is ECJ 3.47.100.** Another version of ECJ can give other messages.
- **Class files follow `javac`**, not ECJ.
- **Raw types and complex generic calls.** A few calls get another verdict than with ECJ. PLAN.md [lists the known ones](https://github.com/RoiSoleil/merapi/blob/v1.0.0/PLAN.md#milestone-results).
- **Bugs of ECJ are not copied** when they depend on the order of the sources or make ECJ fail.
- **More than 100 problems in a file.** By default, ECJ keeps 100 problems per file. When many optional warnings are enabled, as with `-warn:all`, Merapi does not always keep the same ones. `-maxProblems` raises the limit.
- **Javadoc.** The code in `{@snippet}` and the Markdown comments (`///`) are not checked.
- **Annotation processors.** Their notes are not printed, and their warnings can have another position or layout. Without `-s`, the generated sources go to the directory of `-d`, not to the current directory.
- **Options without effect.** `-Xemacs`, `-verbose`, `-log`, `-time`, `-progress` and `-repeat` are accepted and do nothing.

[ECJ compatibility](https://github.com/RoiSoleil/merapi/blob/v1.0.0/docs/ecj-mode.md) gives the details.

## Coming from a preview

- Replace the archive, and the version of `merapi-maven` in your POM.
- The archives now contain `NOTICE` and `THIRD-PARTY-LICENSES.txt`, and each release has a `SHA256SUMS` file.

## License

[Eclipse Public License 2.0](https://github.com/RoiSoleil/merapi/blob/v1.0.0/LICENSE). [NOTICE](https://github.com/RoiSoleil/merapi/blob/v1.0.0/NOTICE) names the parts that come from the Eclipse Compiler for Java.
