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

fn ecj_problems(files: &[(&str, &str)], args: &[&str]) -> Option<Vec<String>> {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return None;
    };
    let work = tempfile::tempdir().unwrap();
    for (name, text) in files {
        std::fs::write(work.path().join(name), text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .arg("--mode=ecj")
        .args(args)
        .args(["-d", "none"])
        .args(files.iter().map(|(name, _)| name))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    Some(
        stdout
            .lines()
            .chain(stderr.lines())
            .filter(|l| {
                !l.starts_with('\t')
                    && !l.starts_with("----------")
                    && !l.contains(". ERROR in ")
                    && !l.contains(" problem")
            })
            .map(str::to_string)
            .collect(),
    )
}

#[test]
fn single_name_imports_cannot_be_resolved_like_ecj() {
    let Some(lines) = ecj_problems(
        &[("A.java", "import static Foo;\nimport Bar;\nclass A {}\n")],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "The import Foo cannot be resolved",
            "The import Bar cannot be resolved",
        ]
    );
}

const EARLY_ASSIGN: &str = "class B { int inheritedX; B(int i) {} }
class C extends B {
    int y = 3;
    int z;
    C(int s) { super(this.y = s); }
    C(long s) { super(z = 1); }
    C(short s) { super(this.z = 1); }
    C(byte s) { super(this.inheritedX = 1); }
    C(char s) { super(inheritedX = 1); }
    C(float s) { z = 1; super(0); }
    C(double s) { y = 1; super(0); }
    C(boolean s) { inheritedX = 1; super(0); }
}
";

#[test]
fn early_field_assignments_read_like_ecj_before_flexible_constructors() {
    let Some(lines) = ecj_problems(&[("C.java", EARLY_ASSIGN)], &["--release", "21"]) else {
        return;
    };
    let feature = "The Java feature 'Flexible Constructor Bodies' is only available with source level 25 and above";
    assert_eq!(
        lines,
        [
            "Cannot assign field 'y' in an early construction context, because it has an initializer",
            "Cannot refer to an instance field z while explicitly invoking a constructor",
            feature,
            "Cannot assign field 'inheritedX' from class 'B' in an early construction context",
            "Cannot refer to an instance field inheritedX while explicitly invoking a constructor",
            feature,
            feature,
            feature,
        ]
    );
}

#[test]
fn early_field_assignments_read_like_ecj_with_flexible_constructors() {
    let Some(lines) = ecj_problems(&[("C.java", EARLY_ASSIGN)], &["--release", "25"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "Cannot assign field 'y' in an early construction context, because it has an initializer",
            "Cannot assign field 'inheritedX' from class 'B' in an early construction context",
            "Cannot assign field 'inheritedX' from class 'B' in an early construction context",
            "Cannot assign field 'y' in an early construction context, because it has an initializer",
            "Cannot assign field 'inheritedX' from class 'B' in an early construction context",
        ]
    );
}

#[test]
fn receiver_parameters_read_like_ecj() {
    let source = "package p;
public class Outer {
  class Inner {
    Inner(Missing Outer.this) {}
    Inner(Outer Missing.this, int a) {}
    Inner(Outer p.Outer.this, long a) {}
    void m(Missing this) {}
    void n(Inner Missing.this) {}
    void o(Outer this) {}
  }
  Outer(Outer this, int x) {}
}
";
    let Some(lines) = ecj_problems(&[("Outer.java", source)], &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "Missing cannot be resolved to a type",
            "The explicit 'this' parameter is expected to be qualified with Outer",
            "The explicit 'this' parameter is expected to be qualified with Outer",
            "Missing cannot be resolved to a type",
            "The explicit 'this' parameter for a method cannot have a qualifying name",
            "The declared type of the explicit 'this' parameter is expected to be Outer.Inner",
            "Explicit 'this' parameter is allowed only in instance methods of non-anonymous classes and inner class constructors",
        ]
    );
}

#[test]
fn inaccessible_generic_casts_read_like_ecj() {
    let outer = "package p;
public class Outer {
  static class Node {}
  public static java.util.List<Node> nodes() { return null; }
}
";
    let user = "package q;
import p.Outer;
class Use {
  void a() { int x = \"s\"; }
  void m() {
    var n = Outer.nodes().get(0);
    Object o = Outer.nodes().get(0);
    System.out.println(n);
    System.out.println(o);
  }
}
";
    let Some(lines) = ecj_problems(
        &[("Outer.java", outer), ("Use.java", user)],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "Type mismatch: cannot convert from String to int",
            "The type Outer.Node is not visible",
        ]
    );
}

const FOREACH: &str = "import java.util.*;
class R {
    interface C {}
    static class G<T extends C> implements Iterable<T> {
        public Iterator<T> iterator() { return null; }
    }
    <W extends G<?>> void twice(W w, W w2) {
        for (C c : w) {}
        for (C c : w2) {}
    }
}
";

#[test]
fn foreach_over_type_variable_reuses_wildcard_bound_in_ecj_mode() {
    let Some(lines) = ecj_problems(&[("R.java", FOREACH)], &[]) else {
        return;
    };
    let lines: Vec<String> = lines
        .into_iter()
        .filter(|l| !l.contains(". WARNING in "))
        .collect();
    assert_eq!(
        lines,
        [
            "The value of the local variable c is not used",
            "The value of the local variable c is not used",
        ]
    );
}

#[test]
fn hidden_receiver_types_read_like_ecj() {
    let i = "package p;
interface I { void m(); }
";
    let j = "package p;
interface J extends I {}
";
    let a = "package p;
public class A implements I { public void m() {} }
";
    let b = "package p;
public class B implements I { public void m() {} }
";
    let fac = "package p;
public class Fac { public static J get() { return null; } }
";
    let user = "package q;
class Use {
  void f(boolean flag) {
    var x = flag ? new p.A() : new p.B();
    Runnable r = x::m;
    x.m();
    var y = p.Fac.get();
    Runnable s = y::m;
    y.m();
    java.util.function.Supplier<Object> t = y::toString;
  }
}
";
    let Some(lines) = ecj_problems(
        &[
            ("I.java", i),
            ("J.java", j),
            ("A.java", a),
            ("B.java", b),
            ("Fac.java", fac),
            ("Use.java", user),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "The type I does not define m() that is applicable here",
            "The type I is not visible",
            "The type J does not define m() that is applicable here",
            "The type J is not visible",
            "The type J does not define toString() that is applicable here",
        ]
    );
}

#[test]
fn final_assignments_after_errors_read_like_ecj() {
    let src = "class H {
  final int x = 1;
  void m() {
    final int b = 1;
    b = 2;
    this.x = 3;
  }
  void n() {
    final int c = 1;
    c = 2;
    String s = 1;
  }
}
";
    let Some(lines) = ecj_problems(&[("H.java", src)], &["--release", "25"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "The final local variable b cannot be assigned. It must be blank and not using a compound assignment",
            "The final field H.x cannot be assigned",
            "Type mismatch: cannot convert from int to String",
        ]
    );
}

#[test]
fn bound_mismatches_name_the_bounded_parameter_like_ecj() {
    let src = "class L {
  static class B<T extends Number & Comparable<T>> {}
  B<String> b;
}
";
    let Some(lines) = ecj_problems(&[("L.java", src)], &["--release", "25"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "Bound mismatch: The type String is not a valid substitute for the bounded parameter <T extends Number & Comparable<T>> of the type L.B<T>"
        ]
    );
}

#[test]
fn members_of_raw_supertypes_read_like_ecj() {
    let src =
        include_str!("../../../tests/fixtures/lints/rawtypes-inherited-member-types/src/R.java");
    let Some(lines) = ecj_problems(&[("R.java", src)], &["--release", "25"]) else {
        return;
    };
    let lines: Vec<String> = lines
        .into_iter()
        .filter(|l| !l.contains(". WARNING in "))
        .collect();
    let raw = "R is a raw type. References to generic type R<E> should be parameterized";
    let member = "The member type R.A<String> must be qualified with a parameterized type, since it is not static";
    assert_eq!(
        lines,
        [
            raw,
            raw,
            member,
            member,
            "R.A is a raw type. References to generic type R<E>.A<X> should be parameterized",
            raw,
            member,
            member,
        ]
    );
}

#[test]
fn inapplicable_single_candidates_read_like_ecj() {
    let src = "import java.util.function.Function;
class D {
  void one(int x) {}
  void vararg(int... xs) {}
  void fun(Function<String, Integer> f) {}
  void use() {
    one(\"s\");
    vararg(\"a\", \"b\");
    one();
    fun(s -> s);
  }
}
";
    let Some(lines) = ecj_problems(&[("D.java", src)], &["--release", "25"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "The method one(int) in the type D is not applicable for the arguments (String)",
            "The method vararg(int...) in the type D is not applicable for the arguments (String, String)",
            "The method one(int) in the type D is not applicable for the arguments ()",
            "Type mismatch: cannot convert from String to Integer",
        ]
    );
}

const EARLY_OUTER_CALL: &str = "public class M3 {
    class A {
        void m(int i) {}

        A(int k) {
            Runnable r = new Runnable() {
                public void run() {
                    int y;
                    m(y);
                }
            };
            super();
        }
    }
}
";

#[test]
fn early_outer_call_arguments_are_not_flow_analyzed_in_ecj_mode() {
    let Some(lines) = ecj_problems(&[("M3.java", EARLY_OUTER_CALL)], &["--release", "25"]) else {
        return;
    };
    assert!(lines.iter().all(|l| !l.contains("initialized")), "{lines:?}");
}
