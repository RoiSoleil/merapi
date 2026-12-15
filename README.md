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

Merapi is a Java compiler written in Rust that aims to be a drop-in replacement for `javac`: same command line, equivalent class files, same diagnostics, much faster.

> **Preview.** Merapi is not finished. It compiles most real projects it was validated on (about 93% of the first 800 projects of the [ecj-non-regression-test](https://github.com/RoiSoleil/ecj-non-regression-test) corpus build with it, with the same test results as `javac`), but it still has known gaps. Always keep a `javac` build to compare with, and please report what fails.

## What works

- Java source levels 8 to 28 (JDK 28 early access), `--release 8` to `--release 28`, modules (`module-info.java`, module path, `--add-*`, `--patch-module`).
- Generics, lambdas, method references, records, sealed types, switch patterns, flexible constructor bodies, value classes (JDK 28 preview) and the other language features of recent JDKs.
- The `javac` command line, `-Xlint` categories, `-Werror`, `-parameters`, `-h`, `@argfiles`.
- Annotation processors (MapStruct, Immutables, AutoValue, Lombok…) and `-Xplugin` plug-ins such as Error Prone: they run in an embedded `javac` of your JDK, then Merapi compiles the result.
- A `javax.tools.JavaCompiler` implementation, and a Maven compiler plug-in integration that runs Merapi, and the annotation processors, inside the Maven JVM.

Merapi is typically 3 to 30 times faster than a cold `javac` on a full module.

## Requirements

A JDK must be installed: Merapi reads the platform classes (and `ct.sym` for `--release`) from it, and starts it when annotation processors or plug-ins are needed. Merapi uses the JDK given by `JAVA_HOME`, or the one found on `PATH`. Annotation processing needs a JDK 21 or later.

Building from source requires Rust 1.100.1 or later. The workspace uses the stable Rust channel. Run `rustup update stable` to update an existing toolchain.

## Install

Download the archive for your platform from the [releases page](https://github.com/RoiSoleil/merapi/releases) and unpack it: either a preview (`v0.1.0-preview.N`) or [`latest`](https://github.com/RoiSoleil/merapi/releases/tag/latest), rebuilt from the newest commit of `main` on every push. It contains:

- `merapi` (`merapi.exe`): the compiler;
- `javac` (`javac.exe`): the same compiler under the name `javac`, which makes it behave exactly like `javac` (messages, exit codes);
- `merapi-jdk.sh` (Linux and macOS): a script that builds a "JDK" whose `javac` is Merapi, for build tools that want a full JDK;
- `lib/merapi-maven.jar`: the `merapi` compiler of the Maven compiler plug-in (it includes the native library for the archive's platform);
- `lib/merapi-api.jar` and `lib/libmerapi_jni.so` (`libmerapi_jni.dylib`, `merapi_jni.dll`): Merapi as a `javax.tools.JavaCompiler` named `merapi`, for tools that load compilers through `ServiceLoader`.

## Use from the command line

```sh
merapi -d out $(find src -name '*.java')      # Merapi-style diagnostics
javac  -d out $(find src -name '*.java')      # the javac alias: javac-identical output
```

`--mode=javac`, `--mode=ecj` and `--mode=merapi` choose the behaviour explicitly. When the output is not a terminal, diagnostics use the `javac` format.

`--jobs=N` sets the number of worker threads (default: one per CPU). `--times` prints the time spent in each compilation phase on standard error.

## Use with Maven

### In the Maven JVM (recommended)

Merapi runs inside Maven's own JVM, like the default in-process `javac`: no process is started per module, and annotation processors run in the already warm JVM. The artifact `io.github.roisoleil:merapi-maven` is published on Maven Central for each final release, not for previews (one jar with the native libraries of every platform). For the `latest` build, or without access to Central, install the jar shipped in `lib/` (it carries its POM) in your local repository:

```sh
mvn install:install-file -Dfile=/path/to/merapi/lib/merapi-maven.jar
```

then select the `merapi` compiler of maven-compiler-plugin 3.13.0 or later, with the version of your Merapi release (`0.1.0` for `latest`):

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
      <version>0.1.0</version>
    </dependency>
  </dependencies>
</plugin>
```

- Maven must run on a JDK 21 or later: Merapi compiles against the JDK that runs Maven, as the in-process `javac` does.
- Annotation processors and `-Xplugin` plug-ins run in the Maven JVM, in the same class loaders as with `javac`. Plug-ins that need `--add-opens` (Error Prone) need them in `.mvn/jvm.config`, as with `javac`.
- From JDK 24, add `--enable-native-access=ALL-UNNAMED` to `.mvn/jvm.config` (or `MAVEN_OPTS`) to silence the JVM's warning about loading Merapi's native library.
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

## Known limitations of this preview

- Some generic type inference cases are still rejected (`incompatible types`, `bad return type in lambda expression`, `inference variable … has incompatible bounds`) where `javac` accepts the code.
- Some `-Xlint` categories are missing (`this-escape`, `overloads`, `text-blocks`, `exports`, `requires-automatic`…), and the order of some warnings differs from `javac`.
- Preview string templates (JDK 21–22) are not supported.
- With annotation processors or plug-ins, the build is about as fast as `javac`, because the embedded `javac` does the processing.
- The `ecj` mode is incomplete.

If something does not compile with Merapi but does with `javac`, rerun with `javac` to confirm, then open an issue with the first error lines and, if possible, a small reproducer.

## License

[Eclipse Public License 2.0](LICENSE)
