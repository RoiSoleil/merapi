use std::path::Path;
use std::process::{Command, Output};

use merapi_testkit::{Jdk, jdk};

fn shown(output: &Output) -> (bool, String) {
    let text = String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n");
    (output.status.success(), text)
}

fn compare_on(jdk: &Jdk, work: &Path, args: &[&str]) {
    let javac = Command::new(jdk.javac())
        .current_dir(work)
        .args(["-d", "expected"])
        .args(args)
        .output()
        .unwrap();
    let merapi = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work)
        .env("JAVA_HOME", &jdk.home)
        .args(["--mode=javac", "-d", "found"])
        .args(args)
        .output()
        .unwrap();
    assert_eq!(shown(&merapi), shown(&javac), "{} {args:?}", jdk.feature);
}

fn compare(source: &str, args: &[&str]) {
    compare_since(17, source, args);
}

fn compare_since(since: u32, source: &str, args: &[&str]) {
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("Main.java"), source).unwrap();
    let args: Vec<&str> = args.iter().copied().chain(["Main.java"]).collect();
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= since) {
        compare_on(jdk, work.path(), &args);
    }
}

#[test]
fn where_clauses_show_the_annotations_javac_shows() {
    let source = "import java.lang.annotation.*;
import java.util.*;

@Target(ElementType.TYPE_USE)
@interface N { }

class Main {
    <T> T annotated(Class<T> type, @N Object a, Object value) { return (T) value; }

    <T> T variables(List<@N T> a, List<@N Object> b, @N List<T> c, Object value) { return (T) value; }

    <T> T arrays(@N T[] a, @N Object[] b, Object value) { return (T) value; }
}
";
    compare_since(21, source, &["-Xlint:unchecked"]);
}

#[test]
fn raw_types_of_record_components_are_reported() {
    let source = "import java.util.*;

record Implicit(List<Class> l, Map.Entry e) { }

record Compact(List l) { static Class s; Compact { } }

record Canonical(List<Class> l) { Canonical(List<Class> l) { this.l = l; } }

record Accessor(List<Class> l) { public List<Class> l() { return l; } }

record Variable(List<Class>... l) { }

record Quiet(@SuppressWarnings(\"rawtypes\") Class c, Class d) { }

record QuietConstructor(List<Class> l) { @SuppressWarnings(\"rawtypes\") QuietConstructor { } }

@SuppressWarnings(\"rawtypes\")
record QuietRecord(Class c) { }

class Main { record Member(Class c) { } }
";
    compare(source, &["-Xlint:rawtypes,unchecked"]);
}

#[test]
fn ambiguous_overloads_follow_the_order_of_each_jdk() {
    let source = "import java.util.function.*;

class Main {
    void m(Function<String, String> f) { }
    void m(UnaryOperator<String> f) { }
    void m(Consumer<String> f) { }
    static void s(Consumer<String> f) { }
    static void s(Predicate<String> f) { }
    void s(Function<String, String> f) { }
    @SuppressWarnings(\"overloads\") void q(Consumer<String> f) { }
    void q(Predicate<String> f) { }
    void q(Function<String, String> f) { }
}

class First extends Main {
    void m(Predicate<String> f) { }
    void m(Consumer<String> f) { }
    void q(ToLongFunction<String> f) { }
}

class Second extends Main {
    void m(ToLongFunction<String> f) { }
    void q(ToLongFunction<String> f) { }
}

interface Shape {
    void i(Consumer<String> f);
    void i(Predicate<String> f);
}

class Square implements Shape {
    public void i(Consumer<String> f) { }
    public void i(Predicate<String> f) { }
    <T> void g(Function<T, T> f) { }
    <T> void g(Consumer<T> f) { }
}
";
    compare(source, &["-Xlint:overloads"]);
}

#[test]
fn unused_resources_in_loops_are_reported_on_each_pass() {
    let source = "import java.io.*;

class Main {
    static Reader open() { return null; }

    void assigned() throws IOException {
        int c;
        while ((c = System.in.read()) != -1) {
            try (Reader first = open(); Reader second = open()) { c++; }
        }
    }

    void nested() throws IOException {
        int a;
        int b;
        do {
            for (;;) {
                try (Reader inner = open()) { b = 1; }
                if (b > 0) break;
            }
            try (Reader outer = open()) { a = b; }
        } while (a > 0);
    }

    void once(int c) throws IOException {
        while (c > 0) {
            try (Reader r = open()) { c--; }
        }
        try (Reader last = open()) { }
    }
}
";
    compare(source, &["-Xlint:try"]);
}

#[test]
fn member_types_in_class_headers_belong_to_the_enclosing_class() {
    let source = "class Main<T> {
    class Inner { }

    class Sub<X extends Inner> extends Main implements Comparable<Inner> {
        Inner field;
        public int compareTo(Inner i) { return 0; }
    }

    static class Nested extends Main { Inner field; }

    void m() {
        class Local extends Main implements Comparable<Inner> {
            public int compareTo(Inner i) { return 0; }
        }
    }
}

class Other extends Main { Inner field; }
";
    compare(source, &["-Xlint:rawtypes"]);
}

#[test]
fn implicit_files_skipped_by_annotation_processing_are_reported() {
    let processor = "import java.util.*;
import javax.annotation.processing.*;
import javax.lang.model.element.*;

@SupportedAnnotationTypes(\"*\")
public class P extends AbstractProcessor {
    public boolean process(Set<? extends TypeElement> found, RoundEnvironment round) { return false; }
}
";
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 21) {
        let work = tempfile::tempdir().unwrap();
        let root = work.path();
        std::fs::create_dir_all(root.join("processors/META-INF/services")).unwrap();
        std::fs::create_dir(root.join("sources")).unwrap();
        let services = "processors/META-INF/services/javax.annotation.processing.Processor";
        for (name, text) in [
            ("P.java", processor),
            (services, "P"),
            ("Main.java", "class Main { Implied i; }"),
            ("sources/Implied.java", "class Implied { }"),
        ] {
            std::fs::write(root.join(name), text).unwrap();
        }
        let mut javac = Command::new(jdk.javac());
        javac.current_dir(root);
        javac.args(["-proc:none", "-d", "processors", "P.java"]);
        assert!(javac.status().unwrap().success());
        for args in [
            &["-processorpath", "processors"][..],
            &["-cp", "processors"],
            &["-processorpath", "processors", "-implicit:class"],
            &["-processorpath", "processors", "-proc:none"],
        ] {
            let args = [args, &["-sourcepath", "sources", "Main.java"]].concat();
            compare_on(jdk, root, &args);
        }
    }
}
