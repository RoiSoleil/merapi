use std::process::Command;

use merapi_testkit::jdk;

const SOURCE: &str = r#"import java.util.*;

interface S3<X> { <T extends X> List<T> m(Class<T> c); }

class B3<X> implements S3<X> { public <T extends X> List m(Class<T> c) { return null; } }

interface I6 { List<String> l(); }

class W6 { Object o = new I6() { public List l() { return null; } }; }

class Outer<T> {
    class Inner implements I6 { public List l() { return null; } }
    static class SN implements I6 { public List l() { return null; } }
}

abstract class Gen<E> implements I6 { public List l() { return null; } }

interface I7<Q> { List<Q> l(); }

class W7 { Object o = new I7<String>() { public List l() { return null; } }; }

interface S { <T> List<T> make(Class<T> c); }

class B implements S { public <T> List make(Class<T> c) { return null; } }
"#;

const EXPECTED: &[&str] = &[
    "Type safety: The return type List for m(Class<T>) from the type B3<X> needs unchecked conversion to conform to List<T> from the type S3<X>",
    "Type safety: The return type List for l() from the type new I6(){} needs unchecked conversion to conform to List<String> from the type I6",
    "Type safety: The return type List for l() from the type Outer<T>.Inner needs unchecked conversion to conform to List<String> from the type I6",
    "Type safety: The return type List for l() from the type Outer.SN needs unchecked conversion to conform to List<String> from the type I6",
    "Type safety: The return type List for l() from the type Gen<E> needs unchecked conversion to conform to List<String> from the type I6",
    "Type safety: The return type List for l() from the type new I7<String>(){} needs unchecked conversion to conform to List<Q> from the type I7<Q>",
    "Type safety: The return type List for make(Class<T>) from the type B needs unchecked conversion to conform to List<T> from the type S",
];

#[test]
fn unchecked_override_messages_read_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("E.java"), SOURCE).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .args(["--mode=ecj", "-Xlint:unchecked", "-d", "none", "E.java"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let lines: Vec<&str> = stderr
        .lines()
        .chain(stdout.lines())
        .filter(|l| l.starts_with("Type safety: The return type"))
        .collect();
    assert_eq!(lines, EXPECTED, "{stderr}{stdout}");
}
