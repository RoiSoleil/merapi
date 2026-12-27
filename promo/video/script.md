# Merapi: video script

This is the transcript of the video of Merapi 1.0.0. The sources below are the files of the [v1.0.0 tag](https://github.com/RoiSoleil/merapi/tree/v1.0.0). The figures come from the [run of December 27, 2026](https://github.com/RoiSoleil/ecj-non-regression-test/actions/runs/52141068671) on Linux. Check the [current benchmark](../../README.md#performance-on-real-projects) and the [current limitations](../../README.md#known-limitations) before using these claims again.

Format: 1920x1080, 30 fps, about 77 s, English voice-over and burned-in captions.
Style: dark obsidian background, lava and amber accents, code panels, motion graphics drawn in HTML/CSS.

The narration text lives in `make_audio.py` (`text` is spoken, `caption` is shown when it differs).
Timings come from `timeline.json`, which `make_audio.py` derives from the length of each voice-over segment.
Every claim is taken from `README.md`, `PLAN.md` and `docs/release-v1.0.0.md`.

## 01 Intro (0:00-0:07)

**Visual:** the Molten Walls M reveals from the bottom, its lava glows, the wordmark `merapi` rises letter by letter.
Mono tagline `A JAVA COMPILER WRITTEN IN RUST`, then `Drop-in replacement for javac — equivalent class files, diagnostics in the same format, much faster.`

**Voice-over:** Meet Merapi: a Java compiler written in Rust, built as a drop-in replacement for javac.

## 02 Drop-in (0:07-0:22)

**Visual:** a terminal types `merapi -d out $(find src -name '*.java')`, lists the class files, runs the program,
then repeats the build through the `javac` alias. Footer chips: `--release 8 … 28`, `--mode=javac · ecj · merapi`, `@argfiles`.
Cards: `Same command line` (the options of javac, argument files included), `Equivalent class files` (same behaviour, not always the same bytes),
`Familiar diagnostics` (errors and warnings in the format of javac); `ALIAS javac → merapi` (Merapi under the name javac);
`MAVEN <compilerId>merapi</compilerId>` (runs inside the Maven JVM); `GRADLE forkOptions.javaHome = …/merapi-jdk` (Linux and macOS);
`try one module first`.

**Voice-over:**
> No rewrites, no migration. Keep your build as it is.
> Same command line, equivalent class files, diagnostics in the same format.
> Use the javac alias, point Maven or Gradle at it, or try one module first.

## 03 Speed (0:22-0:31)

**Visual:** two bars to scale, `Compilation time, median per project (javac = 100%)`: `merapi` stops at 23%, `javac` goes on to 100%.
`4.3× faster compilation` / `median of 995 real projects · Linux run, December 27, 2026`, then `Full build: 1.36× · Compilation with annotation processors: 2.06×`.

**Voice-over:** On real projects, Merapi compiles four point three times faster than javac at the median. The full build is one point three six times faster.

## 04 Compatibility (0:31-0:54)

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

## 05 Tested against javac (0:54-1:09)

**Visual:** `DIFFERENTIAL TESTS AGAINST JAVAC`: JDK 21, 25, 26, 27 and 28 EA light up, then `jtreg langtools` (positive & negative suites),
`JDT Core` (ECJ regression tests) and what the oracle compares (acceptance, diagnostics, javap shapes, runtime output).
A ring counts to `999`: `of 999 real projects build on Linux with javac and with Merapi`, then `peak memory: 20.8% lower at the median`.
Footer: `known limits are listed in the release notes`.

**Voice-over:**
> Compatibility is tested differentially against javac twenty-one, twenty-five, twenty-six, twenty-seven and twenty-eight EA, with the jtreg and JDT Core suites.
> On Linux, all nine hundred and ninety-nine real projects build with both compilers.

## 06 Outro (1:09-1:17)

**Visual:** the M and the wordmark, `MERAPI 1.0 AVAILABLE NOW`, the URL types out `github.com/RoiSoleil/merapi`, `Try it on your next Java build.`

**Voice-over:** Merapi one point zero is available now. Try it on your next Java build, and tell me what breaks.

## Sources of the claims

| Claim | Source |
|---|---|
| Java compiler in Rust, drop-in for javac; same command line, diagnostics in the same format | `README.md` intro; release notes intro |
| Compilation 4.3× faster (median of 995 projects, bars 23% and 100%); full build 1.36× (998 projects); compilation with annotation processors or plug-ins 2.06× (381 projects) | `README.md`, Performance on real projects; release notes, Real projects |
| Java 8–28 (28 early access), `--release 8` to `--release 28`, modules, generics, lambdas, records, sealed types, switch patterns | `README.md`, What works |
| Processors (MapStruct, Immutables, AutoValue, Lombok) and `-Xplugin` plug-ins such as Error Prone run in an embedded javac; JDK 21+ | `README.md`, What works and Requirements |
| `javax.tools.JavaCompiler` named `merapi` via `ServiceLoader`, `merapi-api.jar` + native library | `README.md`, Install |
| Maven: `<compilerId>merapi</compilerId>`, runs inside the Maven JVM | `README.md`, Use with Maven |
| Gradle: fork, `options.forkOptions.javaHome` pointing at the JDK built by `merapi-jdk.sh` (Linux, macOS) | `README.md`, Use with Gradle |
| `javac` alias, which selects `--mode=javac`; `--mode`; `@argfiles` | `README.md`, Use from the command line; `docs/javac-options.md` |
| Equivalent class files (same behaviour, not always the same bytes) | `PLAN.md`, Bytecode target; release notes, Known limits |
| Differential oracle against javac 21 and 25 (CI), 26, 27 and 28 EA; acceptance, diagnostics, javap shapes, runtime output | `tests/fixtures/expected-raw-*.txt`, `PLAN.md` (oracle, M11), `.github/workflows/ci.yml` |
| jtreg langtools positive and negative runners; JDT Core regression tests | `PLAN.md`, M5, M9b, M10 |
| On Linux, all 999 projects build with both compilers; the tests of the projects were not run | Release notes, Real projects |
| Peak memory 20.8% lower (median of 995 projects) | `README.md`, Performance on real projects; release notes, Real projects |
