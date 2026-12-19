# Merapi: video script

This is the transcript of the published `v0.1.0-preview.1` video. References to the README below refer to the [release snapshot](https://github.com/RoiSoleil/merapi/blob/v0.1.0-preview.1/README.md). The cold-module timings and the first 800 projects are historical. See the [current benchmark](../../README.md#performance-on-real-projects) and [current limitations](../../README.md#known-limitations-of-this-preview) before reusing these claims.

Format: 1920x1080, 30 fps, about 74 s, English voice-over and burned-in captions.
Style: dark obsidian background, lava and amber accents, code panels, motion graphics drawn in HTML/CSS.

The narration text lives in `make_audio.py` (`text` is spoken, `caption` is shown when it differs).
Timings come from `timeline.json`, which `make_audio.py` derives from the length of each voice-over segment.
Every claim is taken from the repository `README.md` and `PLAN.md`.

## 01 Intro (0:00-0:07)

**Visual:** the Molten Walls M reveals from the bottom, its lava glows, the wordmark `merapi` rises letter by letter.
Mono tagline `A JAVA COMPILER WRITTEN IN RUST`, then `Drop-in replacement for javac — equivalent class files, same diagnostics, much faster.`

**Voice-over:** Meet Merapi: a Java compiler written in Rust, built as a drop-in replacement for javac.

## 02 Drop-in (0:07-0:21)

**Visual:** a terminal types `merapi -d out $(find src -name '*.java')`, lists the class files, runs the program,
then repeats the build through the `javac` alias. Footer chips: `--release 8 … 28`, `--mode=javac · ecj · merapi`, `@argfiles`.
Cards: `Same command line` (every javac option, parsed like javac), `Equivalent class files` (same behaviour & signatures, deterministic),
`Same diagnostics` (javac messages & exit codes); `ALIAS javac → merapi` (javac-identical output);
`MAVEN <compilerId>merapi</compilerId>` (runs inside the Maven JVM); `GRADLE forkOptions.javaHome = …/merapi-jdk` (Linux and macOS);
`try one module first`.

**Voice-over:**
> No rewrites, no migration. Keep your build as it is.
> Same command line, equivalent class files, same diagnostics.
> Use the javac alias, point Maven or Gradle at it, or try one module first.

## 03 Speed (0:21-0:27)

**Visual:** two bars race, `cold javac` crawls, `merapi` fills with sparks. `3–30× faster` / `than a cold javac on a full module`,
then the caveat `With annotation processors, about as fast as javac: the processing runs in javac.`

**Voice-over:** And on a full module, Merapi is typically three to thirty times faster than a cold javac.

## 04 Compatibility (0:27-0:50)

**Visual, part 1:** `Expr.java` types in line by line (it compiles with javac and Merapi):

```java
sealed interface Expr permits Num, Add {
    static int eval(Expr expr) {
        return switch (expr) {
            case Num(var value) -> value;
            case Add(var left, var right) -> eval(left) + eval(right);
        };
    }
}
record Num(int value) implements Expr {}
record Add(Expr left, Expr right) implements Expr {}
```

`Java 8–27 + 28 EA` and chips `modules`, `generics`, `lambdas`, `records`, `sealed types`, `switch patterns`.

**Visual, part 2:** pipeline `Your Java sources` → `run in an embedded javac` (MapStruct, Lombok, AutoValue, Error Prone)
→ `Merapi compiles the result` → `.class files, equivalent to javac's`. Side card `Bring your processors and plug-ins`
(MapStruct, Lombok, AutoValue, Immutables, Error Prone, -Xplugin; JDK 21+). Then tiles: Maven compiler plug-in in-process,
Gradle fork into merapi-jdk, `javax.tools.JavaCompiler` through `ServiceLoader`.

**Voice-over:**
> Java eight through twenty-seven, plus twenty-eight EA: modules, generics, lambdas, records, sealed types, switch patterns.
> Annotation processors like MapStruct and Lombok, and plug-ins like Error Prone, run in an embedded javac. Then Merapi compiles the result.
> It also plugs into Maven in-process, and exposes a standard Java compiler API.

## 05 Tested against javac (0:50-1:06)

**Visual:** `DIFFERENTIAL TESTS AGAINST JAVAC`: JDK 21, 25, 27 and 28 EA light up, then `jtreg langtools` (positive & negative suites),
`JDT Core` (ECJ regression tests) and what the oracle compares (acceptance, diagnostics, javap shapes, runtime output).
A ring counts to `~93%`: `of the first 800 projects of a real-world corpus build with the same test results as javac`
(ecj-non-regression-test corpus). Footer: `preview: known gaps are listed in the README`.

**Voice-over:**
> Compatibility is tested differentially against javac twenty-one, twenty-five, twenty-seven and twenty-eight EA, with the jtreg and JDT Core suites.
> About ninety-three percent of the first eight hundred projects of a real-world corpus build with the same test results as javac.

## 06 Outro (1:06-1:14)

**Visual:** the M and the wordmark, `PREVIEW AVAILABLE NOW`, the URL types out `github.com/RoiSoleil/merapi`, `Try it on your next Java build.`

**Voice-over:** Merapi is available now as a preview. Try it on your next Java build, and tell me what breaks.

## Sources of the claims

| Claim | Source |
|---|---|
| Java compiler in Rust, drop-in for javac; same command line and diagnostics | `README.md` intro |
| 3–30× faster than a cold javac on a full module | `README.md` ("Merapi is typically 3 to 30 times faster…"); `PLAN.md` warm-javac benchmark table |
| About as fast as javac with annotation processors | `README.md`, Known limitations |
| Java 8–28 (28 early access), `--release 8` to `--release 28`, modules, generics, lambdas, records, sealed types, switch patterns | `README.md`, What works |
| Processors (MapStruct, Immutables, AutoValue, Lombok) and `-Xplugin` plug-ins such as Error Prone run in an embedded javac; JDK 21+ | `README.md`, What works and Requirements |
| `javax.tools.JavaCompiler` named `merapi` via `ServiceLoader`, `merapi-api.jar` + native library | `README.md`, Install |
| Maven: `<compilerId>merapi</compilerId>`, runs inside the Maven JVM | `README.md`, Use with Maven |
| Gradle: fork, `options.forkOptions.javaHome` pointing at the JDK built by `merapi-jdk.sh` (Linux, macOS) | `README.md`, Use with Gradle |
| `javac` alias with javac-identical output; `--mode`; `@argfiles` | `README.md`, Use from the command line; `docs/javac-options.md` |
| Equivalent class files (same behaviour and signatures, not byte-identical), deterministic output | `PLAN.md`, Bytecode target |
| Differential oracle against javac 21, 25 (CI), 27 and 28 EA; acceptance, diagnostics, javap shapes, runtime output | `PLAN.md` (oracle, M11), `.github/workflows/ci.yml` |
| jtreg langtools positive and negative runners; JDT Core regression tests | `PLAN.md`, M5, M9b, M10 |
| About 93% of the first 800 ecj-non-regression-test projects build with the same test results as javac | `README.md`, Preview note |
