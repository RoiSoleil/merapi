use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use merapi_testkit::Jdk;

const ANNOTATIONS: &str = r#"
import java.lang.annotation.*;
import java.lang.reflect.*;
import java.util.*;
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.PARAMETER) @interface OnParameter { String value() default ""; int[] n() default {}; }
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.FIELD) @interface OnField { long value() default 1; }
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.METHOD) @interface OnAccessor { Class<?> value() default Object.class; }
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.RECORD_COMPONENT) @interface OnComponent { }
@Retention(RetentionPolicy.RUNTIME) @Target({ElementType.PARAMETER, ElementType.RECORD_COMPONENT}) @interface DefaultValue { String value() default ""; }
@Retention(RetentionPolicy.RUNTIME) @Target({ElementType.PARAMETER, ElementType.FIELD}) @interface Min { long value(); }
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface Mark { int value() default 0; }
@Retention(RetentionPolicy.CLASS) @Target({ElementType.PARAMETER, ElementType.METHOD}) @interface Invisible { }
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.PARAMETER) @Repeatable(Tags.class) @interface Tag { int value(); }
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.PARAMETER) @interface Tags { Tag[] value(); }
"#;

const RECORDS: &str = r#"
public class Main {
    record Limits(@Min(1) @DefaultValue("100") int max, @DefaultValue String name) { }
    record All(@OnParameter(value = "a\"\n", n = {1, 2}) @OnField(3) @OnAccessor(String.class) @OnComponent @Mark(5) @Invisible int x, @OnAccessor String y, int z) { }
    record Compact(@DefaultValue("5") @OnField int max) { Compact { max++; } }
    record Explicit(@OnParameter @OnAccessor @OnField int x) { Explicit(@OnParameter("e") int x) { this.x = x; } @OnAccessor(Integer.class) public int x() { return x; } }
    record Repeated(@Tag(1) @Tag(2) @OnField int x, @OnParameter @Tag(3) @Mark String @Mark(2) ... rest) { }
    record Generic<@Mark T extends Comparable<T>>(@OnParameter T x, @OnParameter List<? extends @Mark(3) T> y) { record Inner(@OnParameter @OnComponent long q) { } }

    public static void main(String[] args) {
        for (Class<?> type : new Class<?>[] {Limits.class, All.class, Compact.class, Explicit.class, Repeated.class, Generic.class, Generic.Inner.class}) {
            Constructor<?> constructor = type.getDeclaredConstructors()[0];
            System.out.println(constructor.toGenericString() + Arrays.deepToString(constructor.getParameterAnnotations()) + Arrays.toString(constructor.getAnnotatedParameterTypes()));
            for (RecordComponent component : type.getRecordComponents()) {
                try {
                    System.out.println(component + Arrays.toString(component.getAnnotations()) + component.getAnnotatedType()
                            + Arrays.toString(component.getAccessor().getAnnotations()) + component.getAccessor().getAnnotatedReturnType()
                            + Arrays.toString(type.getDeclaredField(component.getName()).getAnnotations()));
                } catch (NoSuchFieldException e) {
                    throw new AssertionError(e);
                }
            }
        }
    }
}
"#;

const PROCESSOR: &str = r#"
import java.util.Set;
import javax.annotation.processing.*;
import javax.lang.model.SourceVersion;
import javax.lang.model.element.TypeElement;
@SupportedAnnotationTypes("*")
public class Generating extends AbstractProcessor {
    private boolean done;
    @Override public SourceVersion getSupportedSourceVersion() { return SourceVersion.latest(); }
    @Override public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment round) {
        if (!done && processingEnv.getOptions().containsKey("generate")) {
            done = true;
            try (var out = processingEnv.getFiler().createSourceFile("Generated").openWriter()) {
                out.write("class Generated { }");
            } catch (java.io.IOException e) {
                throw new java.io.UncheckedIOException(e);
            }
        }
        return false;
    }
}
"#;

const LIBRARY: &str = r#"
package lib;
import java.lang.annotation.*;
import java.util.*;
public class Lib {
    @Retention(RetentionPolicy.RUNTIME) public @interface Seen { String s() default "d"; int[] n() default {}; Class<?>[] c() default {}; RetentionPolicy r() default RetentionPolicy.CLASS; Nested nested() default @Nested; long l() default 1; double d() default 0; char ch() default 'c'; boolean z() default false; }
    @Retention(RetentionPolicy.RUNTIME) public @interface Nested { int value() default 1; }
    @Retention(RetentionPolicy.CLASS) public @interface Hidden { }
    @Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) public @interface Mark { int value() default 0; }
    public static class Base {
        @Seen(s = "\u00e9\u0000", n = {1, 2}, c = {int.class, String[].class, void.class}, r = RetentionPolicy.SOURCE, nested = @Nested(3), l = 5, d = 2.5, ch = 'x', z = true) @Hidden
        public String get(@Seen @Hidden int a, String b, @Nested(2) long c) { return null; }
        public @Mark(1) List<@Mark(2) String> list(@Mark(3) List<@Mark(4) ?> p) { return null; }
    }
    public static class Generic<E> { @Deprecated public E same(@Seen E e) { return e; } }
}
"#;

const BRIDGES: &str = r#"
import java.lang.reflect.Method;
import java.util.*;
import lib.Lib;
public class Main {
    interface Wider { Object get(int a, String b, long c); Collection<String> list(List<?> p); }
    interface Same { String same(String s); }
    static class Bridged extends Lib.Base implements Wider { }
    static class Specialized extends Lib.Generic<String> implements Same { }

    public static void main(String[] args) {
        class Local { @Lib.Seen(s = "local") public String same(@Lib.Nested(7) String s) { return s; } }
        interface Loose { Object same(String s); }
        class Derived extends Local implements Loose { }
        for (Class<?> type : new Class<?>[] {Bridged.class, Specialized.class, Derived.class}) {
            Method[] methods = type.getDeclaredMethods();
            Arrays.sort(methods, Comparator.comparing(Method::toString));
            for (Method method : methods) {
                System.out.println(method + " " + method.isBridge() + Arrays.toString(method.getAnnotations())
                        + Arrays.deepToString(method.getParameterAnnotations()) + method.getAnnotatedReturnType()
                        + Arrays.toString(method.getAnnotatedParameterTypes()));
            }
        }
    }
}
"#;

const COMPILED_BRIDGES: &[&str] = &[
    "public java.lang.Object Main$Bridged.get(int,java.lang.String,long) true[][[], [], []]java.lang.Object[int, java.lang.String, long]",
    "public java.util.Collection Main$Bridged.list(java.util.List) true[][[]]java.util.Collection[java.util.List]",
    "public java.lang.String Main$Specialized.same(java.lang.String) true[][[]]java.lang.String[java.lang.String]",
];

fn jdk() -> Option<Jdk> {
    let jdk = merapi_testkit::jdk::latest().filter(|j| j.feature >= 21);
    assert!(
        jdk.is_some() || std::env::var_os("CI").is_none(),
        "no JDK found on CI"
    );
    jdk
}

fn javac(jdk: &Jdk, dir: &Path, args: &[&str]) {
    let output = Command::new(jdk.javac())
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{args:?}: {errors}");
}

fn classes(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap())
        .map(|e| {
            let name = e.file_name().into_string().unwrap();
            (name, fs::read(e.path()).unwrap())
        })
        .filter(|(name, _)| name.ends_with(".class"))
        .collect()
}

fn compare(jdk: &Jdk, dir: &Path, class_path: &str, args: &[&str]) {
    compare_modes(jdk, dir, class_path, args, <[String]>::to_vec);
}

fn compare_modes(
    jdk: &Jdk,
    dir: &Path,
    class_path: &str,
    args: &[&str],
    ecj: impl Fn(&[String]) -> Vec<String>,
) {
    let run = |mut command: Command, out: &str| {
        let _ = fs::remove_dir_all(dir.join(out));
        let output = command
            .current_dir(dir)
            .env("JAVA_HOME", &jdk.home)
            .env("MERAPI_CACHE_DIR", dir.join("cache"))
            .env_remove("CLASSPATH")
            .args(["-nowarn", "-cp", class_path, "-d", out])
            .args(args)
            .arg("Main.java")
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{out} {args:?}: {errors}");
        let path = std::env::join_paths([dir.join(out), dir.join("library")]).unwrap();
        let output = Command::new(jdk.java())
            .arg("-cp")
            .arg(path)
            .arg("Main")
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{out} {args:?}: {errors}");
        let text = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
        text.lines().map(str::to_string).collect::<Vec<_>>()
    };
    let expected = run(Command::new(jdk.javac()), "javac");
    for mode in ["javac", "ecj"] {
        let mut merapi = Command::new(env!("CARGO_BIN_EXE_merapi"));
        merapi.arg(format!("--mode={mode}"));
        if mode == "ecj" {
            merapi.arg("-21");
        }
        let wanted = match mode {
            "ecj" => ecj(&expected),
            _ => expected.clone(),
        };
        assert_eq!(
            run(merapi, "merapi"),
            wanted,
            "{mode} {class_path} {args:?}"
        );
        if mode == "javac" {
            assert!(
                classes(&dir.join("merapi")) == classes(&dir.join("javac")),
                "{class_path} {args:?}: the classes differ"
            );
        }
    }
}

fn lombok(jdk: &Jdk) -> Option<PathBuf> {
    let home = std::env::home_dir()?;
    let versions = home.join(".m2/repository/org/projectlombok/lombok");
    let version = if jdk.feature > 25 {
        "1.18.48"
    } else {
        "1.18.42"
    };
    let jar = versions.join(version).join(format!("lombok-{version}.jar"));
    jar.is_file().then_some(jar)
}

#[test]
fn processors_keep_the_annotations_of_record_components() {
    let Some(jdk) = jdk() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let dir = work.path();
    let services = dir.join("processor/META-INF/services");
    fs::create_dir_all(&services).unwrap();
    fs::write(dir.join("Generating.java"), PROCESSOR).unwrap();
    javac(
        &jdk,
        dir,
        &["-proc:none", "-d", "processor", "Generating.java"],
    );
    fs::write(
        services.join("javax.annotation.processing.Processor"),
        "Generating\n",
    )
    .unwrap();
    fs::write(dir.join("Main.java"), format!("{ANNOTATIONS}{RECORDS}")).unwrap();
    compare(&jdk, dir, "none", &["-proc:none"]);
    compare(&jdk, dir, "processor", &["-proc:full"]);
    compare(&jdk, dir, "processor", &["-proc:full", "-Agenerate"]);
    if let Some(jar) = lombok(&jdk) {
        compare(&jdk, dir, jar.to_str().unwrap(), &["-proc:full"]);
        let getter = "@lombok.Getter class Holder { private int x; }\n";
        fs::write(
            dir.join("Main.java"),
            format!("{ANNOTATIONS}{getter}{RECORDS}"),
        )
        .unwrap();
        compare(&jdk, dir, jar.to_str().unwrap(), &["-proc:full"]);
    }
}

#[test]
fn bridges_copy_the_annotations_of_compiled_methods() {
    let Some(jdk) = jdk() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let dir = work.path();
    fs::write(dir.join("Lib.java"), LIBRARY).unwrap();
    fs::write(dir.join("Main.java"), BRIDGES).unwrap();
    for release in ["8", "21"] {
        let _ = fs::remove_dir_all(dir.join("library"));
        javac(
            &jdk,
            dir,
            &["--release", release, "-d", "library", "Lib.java"],
        );
        compare_modes(&jdk, dir, "library", &["-proc:none"], |javac| {
            let copied = javac.iter().filter(|line| line.contains("Main$1Derived"));
            let compiled = COMPILED_BRIDGES.iter().map(|line| line.to_string());
            compiled.chain(copied.cloned()).collect()
        });
    }
}
