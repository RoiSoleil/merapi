use std::fs;
use std::path::Path;
use std::process::Command;

use merapi_testkit::jdk;

const SOURCES: [(&str, &str); 9] = [
    ("one/module-info.java", "module one { exports p; }"),
    (
        "one/p/Hidden.java",
        "package p; interface Hidden { String toString(); }",
    ),
    (
        "one/p/Shown.java",
        "package p; public interface Shown extends Hidden { }",
    ),
    (
        "one/p/internal/Kept.java",
        "package p.internal; public interface Kept { String toString(); int hashCode(); }",
    ),
    (
        "one/p/Exported.java",
        "package p; public interface Exported extends p.internal.Kept { }",
    ),
    (
        "one/p/Outer.java",
        "package p; public class Outer { \
         interface Nested { String toString(); } \
         private interface Secret { boolean equals(Object other); } \
         public interface First extends Nested { } \
         public interface Second extends Secret { } \
         public static java.util.function.Function<Shown, String> near() { return Shown::toString; } }",
    ),
    (
        "one/p/Several.java",
        "package p; public interface Several extends Hidden, p.internal.Kept { }",
    ),
    ("two/module-info.java", "module two { requires one; }"),
    (
        "two/q/Main.java",
        r#"
package q;

import java.io.*;
import java.util.function.*;
import p.*;

public class Main {
    interface F<A, B> extends Function<A, B>, Serializable { }
    interface S<A> extends Supplier<A>, Serializable { }
    static class All implements Shown, Exported, Outer.First, Outer.Second, Several, Serializable {
        public String toString() { return "all"; }
        public int hashCode() { return 7; }
        public boolean equals(Object other) { return other instanceof All; }
    }

    static Object call(Object lambda, Object value) {
        return lambda instanceof Function
            ? ((Function<Object, Object>) lambda).apply(value)
            : ((Supplier<Object>) lambda).get();
    }

    static void check(String name, Supplier<Object> made, Object value) throws Exception {
        String text = name;
        try {
            Object lambda = made.get();
            text += " " + call(lambda, value);
            if (lambda instanceof Serializable) {
                ByteArrayOutputStream bytes = new ByteArrayOutputStream();
                new ObjectOutputStream(bytes).writeObject(lambda);
                InputStream in = new ByteArrayInputStream(bytes.toByteArray());
                text += " " + call(new ObjectInputStream(in).readObject(), value);
            }
        } catch (IllegalAccessError | InvalidObjectException | ClassCastException e) {
            text += " " + e.getClass().getName();
        }
        System.out.println(text);
    }

    static <T extends Shown> Function<T, String> generic() { return T::toString; }

    public static void main(String[] args) throws Exception {
        All all = new All();
        Shown shown = all;
        Exported exported = all;
        Outer.Second second = all;
        check("unbound", () -> { Function<Shown, String> f = Shown::toString; return f; }, all);
        check("bound", () -> { Supplier<String> f = shown::toString; return f; }, all);
        check("serialized", () -> { F<Shown, String> f = Shown::toString; return f; }, all);
        check("captured", () -> { S<String> f = shown::toString; return f; }, all);
        check("other", () -> { F<Shown, Integer> f = Shown::hashCode; return f; }, all);
        check("module", () -> { Function<Exported, String> f = Exported::toString; return f; }, all);
        check("export", () -> { S<Integer> f = exported::hashCode; return f; }, all);
        check("nested", () -> { F<Outer.First, String> f = Outer.First::toString; return f; }, all);
        check("secret", () -> { Predicate<Object> f = second::equals; Supplier<Object> g = () -> f.test(all); return g; }, all);
        check("several", () -> { F<Several, String> f = Several::toString; return f; }, all);
        check("generic", () -> generic(), all);
        check("near", () -> Outer.near(), all);
    }
}
"#,
    ),
];

fn compile(mut command: Command, root: &Path, out: &Path, module: &str) {
    let files: Vec<_> = SOURCES
        .iter()
        .filter(|(name, _)| name.starts_with(module))
        .map(|(name, _)| root.join(name))
        .collect();
    let output = command
        .args(["-nowarn", "-p"])
        .arg(out.join("one"))
        .arg("-d")
        .arg(out.join(module))
        .args(&files)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{module}: {errors}");
}

#[test]
fn references_to_object_methods_of_inaccessible_interfaces_run_like_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    for (name, text) in SOURCES {
        let file = work.path().join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let run = |out: &Path, modules: bool| {
        let path = std::env::join_paths([out.join("one"), out.join("two")]).unwrap();
        let mut command = Command::new(jdk.java());
        if modules {
            command.arg("-p").arg(path).args(["-m", "two/q.Main"]);
        } else {
            command.arg("-cp").arg(path).arg("q.Main");
        }
        let output = command.output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{errors}");
        String::from_utf8(output.stdout).unwrap()
    };
    let javac = work.path().join("javac");
    for module in ["one", "two"] {
        compile(Command::new(jdk.javac()), work.path(), &javac, module);
    }
    let expected = [run(&javac, true), run(&javac, false)];
    assert!(!expected[0].contains("IllegalAccessError"), "{expected:?}");
    for options in [&["--mode=javac"][..], &["--mode=ecj", "-21"]] {
        let out = work.path().join(options[0]);
        for module in ["one", "two"] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
            command.args(options).env("JAVA_HOME", &jdk.home);
            compile(command, work.path(), &out, module);
        }
        let actual = [run(&out, true), run(&out, false)];
        assert_eq!(actual, expected, "{options:?}");
    }
}
