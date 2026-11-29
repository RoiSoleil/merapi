# Merapi

Merapi is a Java compiler written in Rust that aims to be a drop-in replacement for `javac`: same command line, same class files, same diagnostics, much faster.

> **Preview.** Merapi is not finished. It compiles most real projects it was validated on (about 93% of the first 800 projects of the [ecj-non-regression-test](https://github.com/RoiSoleil/ecj-non-regression-test) corpus build with it, with the same test results as `javac`), but it still has known gaps. Always keep a `javac` build to compare with, and please report what fails.

## What works

- Java source levels 8 to 27, `--release 8` to `--release 27`, modules (`module-info.java`, module path, `--add-*`, `--patch-module`).
- Generics, lambdas, method references, records, sealed types, switch patterns, flexible constructor bodies and the other language features of recent JDKs.
- The `javac` command line, `-Xlint` categories, `-Werror`, `-parameters`, `-h`, `@argfiles`.
- Annotation processors (MapStruct, Immutables, AutoValue, Lombok…) and `-Xplugin` plug-ins such as Error Prone: they run in an embedded `javac` of your JDK, then Merapi compiles the result.
- A `javax.tools.JavaCompiler` implementation (not shipped in this preview archive).

Merapi is typically 3 to 30 times faster than a cold `javac` on a full module.

## Requirements

A JDK must be installed: Merapi reads the platform classes (and `ct.sym` for `--release`) from it, and starts it when annotation processors or plug-ins are needed. Merapi uses the JDK given by `JAVA_HOME`, or the one found on `PATH`. Annotation processing needs a JDK 21 or later.

## Install

Download the archive for your platform from the [releases page](https://github.com/RoiSoleil/merapi/releases) and unpack it: either a preview (`v0.1.0-preview.N`) or [`latest`](https://github.com/RoiSoleil/merapi/releases/tag/latest), rebuilt from the newest commit of `main` on every push. It contains:

- `merapi` (`merapi.exe`): the compiler;
- `javac` (`javac.exe`): the same compiler under the name `javac`, which makes it behave exactly like `javac` (messages, exit codes);
- `merapi-jdk.sh` (Linux and macOS): a script that builds a "JDK" whose `javac` is Merapi, for build tools that want a full JDK.

## Use from the command line

```sh
merapi -d out $(find src -name '*.java')      # Merapi-style diagnostics
javac  -d out $(find src -name '*.java')      # the javac alias: javac-identical output
```

`--mode=javac`, `--mode=ecj` and `--mode=merapi` choose the behaviour explicitly. When the output is not a terminal, diagnostics use the `javac` format.

## Use with Maven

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

Gradle wants a real JDK layout. On Linux and macOS, build one whose `javac` is Merapi:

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
