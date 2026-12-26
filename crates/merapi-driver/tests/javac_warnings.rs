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
