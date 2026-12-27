**Preview release, not a final release.** Merapi is a Java compiler written in Rust that aims to be a drop-in `javac` replacement.

See the [README](https://github.com/RoiSoleil/merapi#readme) for installation, Maven and Gradle setup, and [known limitations](https://github.com/RoiSoleil/merapi#known-limitations). Keep a `javac` build to compare generated classes and test results.

Archives:

- `linux-x86_64`, `linux-aarch64`, `macos-aarch64`, `macos-x86_64` (`.tar.gz`) and `windows-x86_64` (`.zip`);
- each contains `merapi`, the `javac` alias, the README, the license and notice files and, in `lib/`, `merapi-maven.jar` (the `merapi` compiler of the Maven compiler plug-in, running in the Maven JVM, with the native libraries of every platform; also `io.github.roisoleil:merapi-maven` on Maven Central for final releases), `merapi-api.jar` and the native library (Merapi as a `javax.tools.JavaCompiler`); Linux and macOS archives also contain `merapi-jdk.sh` for Gradle;
- `SHA256SUMS` has the checksum of each archive (`sha256sum --check --ignore-missing SHA256SUMS`). The programs are not signed.

A JDK (21 or later for annotation processing) must be installed: Merapi uses `JAVA_HOME` or the JDK on `PATH`.
