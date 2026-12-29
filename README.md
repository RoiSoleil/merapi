# Merapi

[![CI](https://github.com/RoiSoleil/merapi/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/RoiSoleil/merapi/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/RoiSoleil/merapi?include_prereleases&sort=semver)](https://github.com/RoiSoleil/merapi/releases)
[![Maven Central](https://img.shields.io/maven-central/v/io.github.roisoleil/merapi-maven?label=maven%20central)](https://central.sonatype.com/artifact/io.github.roisoleil/merapi-maven)
[![License](https://img.shields.io/github/license/RoiSoleil/merapi)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-1.100.1%2B-orange?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Java](https://img.shields.io/badge/Java-8--28-red?logo=openjdk&logoColor=white)](#what-works)
[![Platforms](https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey)](https://github.com/RoiSoleil/merapi/releases)

<!-- bmc-badge:start -->
[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-support-FFDD00?logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/heliosgillr)
<!-- bmc-badge:end -->

Merapi is a Java compiler written in Rust that aims to be a drop-in replacement for `javac`: same command line, equivalent class files, diagnostics in the same format, much faster.

> Keep a `javac` build as a reference when you adopt Merapi: compare the generated classes and the test results, and report any differences. See [known limitations](#known-limitations).

## What works

- Java source levels 8 to 28 (JDK 28 early access), `--release 8` to `--release 28`, modules (`module-info.java`, module path, `--add-*`, `--patch-module`).
- Generics, lambdas, method references, records, sealed types, switch patterns, flexible constructor bodies, value classes (JDK 28 preview) and the other language features of recent JDKs.
- The `javac` command line, `-Xlint` categories, `-Werror`, `-parameters`, `-h`, `@argfiles`.
- Annotation processors (MapStruct, Immutables, AutoValue, Lombok…) and `-Xplugin` plug-ins such as Error Prone: they run in an embedded `javac` of your JDK, then Merapi compiles the result.
- A `javax.tools.JavaCompiler` implementation, and a Maven compiler plug-in integration that runs Merapi, and the annotation processors, inside the Maven JVM.

### Performance on real projects

Merapi compiles **4.3 times faster** than `javac` (median of 995 projects). Full builds are **1.36 times faster** (median of 998 projects), because Maven also downloads dependencies and runs other plug-ins. Source: [CI run of December 27, 2026](https://github.com/RoiSoleil/ecj-non-regression-test/actions/runs/52141068671) on Linux, Merapi 0.1.0 (`ceb0c28ca`).

- The gain depends on the size of the project. When Merapi needs at least one second, it is 2.74 times faster (median of 567 projects).
- With annotation processors or plug-ins, compilation is 2.06 times faster (median of 381 projects). Without them, it is 6.04 times faster (612 projects).
- Merapi compiled faster than `javac` on 975 of the 995 projects. Its peak memory was 20.8% lower at the median.
- These figures replace an earlier one, 2.86 times. That measure counted the downloads between two Maven modules as compilation, for both compilers.

Each project used the same JDK for both compilers, and all 999 projects built with both on Linux. On Windows, Merapi built 975 of them the same day, without a `javac` build to compare with: see the [release notes](docs/release-v1.0.0.md#real-projects). On 52 projects, 2,015,031 unit tests ran with both compilers, and 48 projects gave the same results; 2 others differ by chance and 2 are not proven. Of 1,498,682 class files compared, 99.38% are identical byte for byte, and this comparison found defects, most of them now fixed. These online builds are not comparable with the [warm and cold module benchmarks](PLAN.md#warm-javac-benchmark-2026-12-02).

## Requirements

A JDK must be installed: Merapi reads the platform classes (and `ct.sym` for `--release`) from it, and starts it when annotation processors or plug-ins are needed. Merapi uses the JDK given by `JAVA_HOME`, or the one found on `PATH`.

| JDK | Compilation without processors | Annotation processors, plug-ins, `-Xprint` | In the Maven JVM |
|---|---|---|---|
| 17 | yes | no | no |
| 21 and later | yes | yes | yes |

The [continuous integration](.github/workflows/ci.yml) runs the tests with JDK 21 and 25. The [fixture lists](tests/fixtures) also cover JDK 26, 27 and 28 early access. The JDK is the one that Merapi runs with: `--release` still accepts 8 and later.

Building from source requires Rust 1.100.1 or later. The workspace uses the stable Rust channel. Run `rustup update stable` to update an existing toolchain.

## Install

Download the archive for your platform from the [releases page](https://github.com/RoiSoleil/merapi/releases) and unpack it: either a release or [`latest`](https://github.com/RoiSoleil/merapi/releases/tag/latest), rebuilt from the newest commit of `main` on every push. Check it with the `SHA256SUMS` file of the same page: `sha256sum --check --ignore-missing SHA256SUMS` on Linux, `shasum -a 256 --check --ignore-missing SHA256SUMS` on macOS, and on Windows compare its line with the hash of `Get-FileHash <archive>`. The programs are not signed. On Linux, Merapi needs glibc 2.34 or later, as in Ubuntu 22.04, Debian 12 and RHEL 9; the native library of `merapi-maven` too. The archive contains:

- `merapi` (`merapi.exe`): the compiler;
- `javac` (`javac.exe`): the same compiler under the name `javac`, which selects `--mode=javac`;
- `bin/merapi` (`bin/merapi.exe`): the compiler again, for tools such as SDKMAN that put `bin` on the `PATH`;
- `merapi-jdk.sh` (Linux and macOS): a script that builds a "JDK" whose `javac` is Merapi, for build tools that want a full JDK;
- `lib/merapi-maven.jar`: the `merapi` compiler of the Maven compiler plug-in, with native libraries for the platforms built by the release workflow;
- `lib/merapi-api.jar` and `lib/libmerapi_jni.so` (`libmerapi_jni.dylib`, `merapi_jni.dll`): Merapi as a `javax.tools.JavaCompiler` named `merapi`, for tools that load compilers through `ServiceLoader`;
- `LICENSE`, `NOTICE` and `THIRD-PARTY-LICENSES.txt`.

## Use from the command line

```sh
merapi -d out $(find src -name '*.java')      # Merapi-style diagnostics
/path/to/merapi/javac -d out $(find src -name '*.java')  # Merapi's javac alias
```

`--mode=javac`, `--mode=ecj` and `--mode=merapi` choose the behaviour explicitly. When the output is not a terminal, diagnostics use the `javac` format.

`--jobs=N` sets the number of worker threads (default: one per CPU). `--times` prints the time spent in each compilation phase on standard error. See the [other options and environment variables of Merapi](docs/javac-options.md#merapi-options).

## Use with Maven

### In the Maven JVM (recommended)

Merapi runs inside Maven's own JVM, like the default in-process `javac`: no process is started per module, and annotation processors run in the already warm JVM. The artifact `io.github.roisoleil:merapi-maven` is one jar with the native libraries of every platform. Final releases are on Maven Central, from version 1.0.0. For the `latest` build, or without access to Central, install the jar from `lib/` (it carries its POM) in your local repository:

```sh
mvn install:install-file -Dfile=/path/to/merapi/lib/merapi-maven.jar
```

then select the `merapi` compiler of maven-compiler-plugin 3.13.0 or later, with the version of your Merapi release. The version of the jar in `lib/` is in its `META-INF/maven/io.github.roisoleil/merapi-maven/pom.properties`:

```xml
<plugin>
  <groupId>org.apache.maven.plugins</groupId>
  <artifactId>maven-compiler-plugin</artifactId>
  <version>3.15.0</version>
  <configuration>
    <compilerId>merapi</compilerId>
  </configuration>
  <dependencies>
    <dependency>
      <groupId>io.github.roisoleil</groupId>
      <artifactId>merapi-maven</artifactId>
      <version>1.0.0</version>
    </dependency>
  </dependencies>
</plugin>
```

- Maven must run on a JDK 21 or later: Merapi compiles against the JDK that runs Maven, as the in-process `javac` does.
- Annotation processors and `-Xplugin` plug-ins run in the Maven JVM, as with `javac`. Plug-ins that need `--add-opens` (Error Prone) need them in `.mvn/jvm.config`, as with `javac`.
- From JDK 24, add `--enable-native-access=ALL-UNNAMED` to `.mvn/jvm.config` (or `MAVEN_OPTS`) to silence the JVM's warning about loading Merapi's native library.
- Unlike `javac`, Merapi reuses the class loader of the processor path between modules when it only holds audited versions of Lombok, MapStruct and Spring Boot's configuration processor. Beside other processors, or on the class path, only Lombok's classes are reused. `-Dmerapi.processor-loaders=off` (in `MAVEN_OPTS`) gives each compilation a new one. See [the conditions](docs/jvm-bridge.md#7-javaxtools).
- In large modules with few annotated files, `<arg>-XDmerapi.processing=annotated</arg>` in `compilerArgs` (or `-Dmerapi.processing=annotated` in `MAVEN_OPTS`) gives the processors only the annotated units; other types are read on demand. If a processor needs all the units (`getRootElements`, a processor for `*` such as Lombok's), Merapi runs the full round instead. See [the details](docs/jvm-bridge.md#only-the-annotated-units--xdmerapiprocessingannotated).
- `-Dmerapi.attach=false` (in `MAVEN_OPTS`) hands the compilations with annotation processors or plug-ins to the JDK's `javac` instead.
- A JDK toolchain, or `<fork>true</fork>`, makes the plug-in start a compiler process: use the fork mode below then.
- maven-compiler-plugin 4 (Maven 4) looks compilers up by `javax.tools` name: the same dependency with `<compilerId>merapi</compilerId>` selects Merapi there (not tested yet).

### In a separate process

Fork the compiler and point it at the `javac` alias:

```xml
<plugin>
  <groupId>org.apache.maven.plugins</groupId>
  <artifactId>maven-compiler-plugin</artifactId>
  <configuration>
    <fork>true</fork>
    <executable>/path/to/merapi/javac</executable>
  </configuration>
</plugin>
```

or, without touching the POM:

```sh
mvn -Dmaven.compiler.fork=true -Dmaven.compiler.executable=/path/to/merapi/javac clean verify
```

## Use with Gradle

Gradle's in-process compiler is always the JDK's `javac` (it cannot load another `javax.tools` compiler), so Merapi runs in a forked compiler process. Gradle wants a real JDK layout. On Linux and macOS, build one whose `javac` is Merapi:

```sh
/path/to/merapi/merapi-jdk.sh /path/to/merapi/merapi "$JAVA_HOME" ~/merapi-jdk
```

then in `build.gradle.kts`:

```kotlin
tasks.withType<JavaCompile>().configureEach {
    options.isFork = true
    options.forkOptions.javaHome = file(System.getProperty("user.home") + "/merapi-jdk")
}
```

## Known limitations

- **Options and warnings.** Native compilation accepts `-Xdoclint` and `-verbose` without running doclint or printing the verbose trace. Legacy boot class path and extension directory options do not change native lookup. Coverage of `-Xlint:classfile`, `module` and `preview` is partial. See the [option table](docs/javac-options.md).
- **Class lookup and diagnostics.** A nested class named using its binary name (`Outer$Inner`) can resolve in Merapi where `javac` rejects it depending on class loading order. Use `Outer.Inner` in source. Cyclic inheritance can also produce fewer follow-up errors. See [the M7 examples](PLAN.md#milestone-results).
- **Annotation processing.** If the initial processor probe falls back to the full host after `init()`, initialization can run twice, repeating side effects. Processing also reduces typical speedups: in the run above, compilation is 2.06 times faster with annotation processors or plug-ins, and 6.04 times faster without them (medians). See [how the probe works](docs/jvm-bridge.md#compilations-no-processor-claims).
- **Compiler API.** Some `javax.tools` requests, including custom file managers and processor instances supplied via `setProcessors`, run through the JDK compiler. See [API fallback rules](docs/jvm-bridge.md#7-javaxtools).
- **ECJ mode.** This mode is supported, with written limits. Its reference is ECJ 3.47.100. A call with explicit type arguments, such as `C.<Integer>m(1)`, can select another method than with ECJ, without an error. A few calls with raw types get another verdict, the class files follow `javac`, and the messages for a file with syntax errors often differ from those of ECJ. See [ECJ compatibility](docs/ecj-mode.md).

If something does not compile with Merapi but does with `javac`, rerun with `javac` to confirm, then open an issue with the first error lines and, if possible, a small reproducer.

## License

[Eclipse Public License 2.0](LICENSE). [NOTICE](NOTICE) names the parts that come from the Eclipse Compiler for Java, and [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) gives the licenses of the linked Rust crates.
