use std::process::Command;

use merapi_testkit::jdk;

fn decode(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

fn exit_code(status: &std::process::ExitStatus) -> Option<i32> {
    status
        .code()
        .map(|code| if code < 0 { code & 0xFF } else { code })
}

fn normalize_paths(mut text: String, root: &std::path::Path) -> String {
    let canonical = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    for base in [canonical.as_path(), root] {
        for sep in ["/", "\\"] {
            text = text.replace(&format!("{}{sep}", base.display()), "");
        }
    }
    text.split('\n')
        .map(|line| {
            if line.contains(". ERROR in ") || line.contains(". WARNING in ") {
                line.replace('\\', "/")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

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
        .env("CLASSPATH", ".")
        .args(["--mode=ecj", "-Xlint:unchecked", "-d", "none", "E.java"])
        .output()
        .unwrap();
    let stderr = decode(&output.stderr);
    let stdout = decode(&output.stdout);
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
        let path = work.path().join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .arg("--mode=ecj")
        .args(args)
        .args(["-d", "none"])
        .args(files.iter().map(|(name, _)| name))
        .output()
        .unwrap();
    let stderr = decode(&output.stderr);
    let stdout = decode(&output.stdout);
    Some(
        stdout
            .lines()
            .chain(stderr.lines())
            .filter(|l| {
                !l.starts_with('\t')
                    && !l.starts_with("----------")
                    && !l.contains(". ERROR in ")
                    && !(l.contains(" problem")
                        && l.chars().next().is_some_and(|c| c.is_ascii_digit()))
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

#[test]
fn qualified_restricted_type_names_like_ecj() {
    let restricted = "'permits' is not a valid type name; it is a restricted identifier and not allowed as a type identifier in Java 17";
    let Some(lines) = ecj_problems(
        &[
            (
                "A.java",
                "class A { static class permits { public permits() {} } }\n",
            ),
            (
                "X.java",
                "class X { A.permits f; Object m(Object x) { return (A.permits) x; } Object n() { return new A.permits(); } }\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(lines, [restricted, restricted, restricted, restricted]);
    let Some(lines) = ecj_problems(
        &[("X.java", "class X { A.permits f; }\n")],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(lines, [restricted]);
    let Some(lines) = ecj_problems(
        &[
            (
                "Outer.java",
                "class Outer { class permits<T> { public permits() {} } }\n",
            ),
            (
                "X.java",
                "class X { Outer o; Object m() { return o.new permits<>(); } Object n() { return o.new permits<String>(); } }\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(lines, [restricted]);
}

#[test]
fn annotated_static_member_access_like_ecj() {
    let illegal = "Type annotations are not allowed on type names used to access static members";
    let ann = "import java.lang.annotation.ElementType;\nimport java.lang.annotation.Target;\n@Target(ElementType.TYPE_USE)\n@interface Ann {}\n";
    let a = "class A { static class Foo { public Foo() {} } class Inner {} }\n";
    let Some(lines) = ecj_problems(
        &[
            ("Ann.java", ann),
            ("A.java", a),
            (
                "X.java",
                "class X { @Ann A.Foo f; void m(@Ann A.Foo p) { Object o = (@Ann A.Foo) p; } }\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(lines, [illegal, illegal, illegal, illegal]);
    let Some(lines) = ecj_problems(
        &[
            ("Ann.java", ann),
            ("A.java", a),
            (
                "X.java",
                "class X { A.@Ann Foo f; @Ann A.Inner g; Object m(Object x) { return (@Ann A.Inner) x; } }\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(lines, Vec::<String>::new());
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
fn package_private_methods_read_like_ecj() {
    let Some(lines) = ecj_problems(
        &[
            ("P.java", "package a; public class P { void m() {} }\n"),
            (
                "A.java",
                "package a; public abstract class A { abstract void m(); }\n",
            ),
            ("R.java", "package b; class R extends a.P { void m() {} }\n"),
            ("B.java", "package b; class B extends a.A { }\n"),
            (
                "O.java",
                "package p; public class O { public abstract static class SA { abstract void sm(); } public static class SB { void sm() {} } }\n",
            ),
            (
                "P2.java",
                "package p; public abstract class P2 { abstract void m2(); }\n",
            ),
            (
                "Q.java",
                "package p; public abstract class Q<T> extends P2 { public void n() {} }\n",
            ),
            ("C.java", "package q; class C extends p.O.SA { }\n"),
            (
                "D.java",
                "package q; class D extends p.O.SB { public void sm() {} }\n",
            ),
            (
                "F.java",
                "package q; class F { Object o = new p.Q<String>() { }; }\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    let messages: Vec<&str> = lines
        .iter()
        .map(String::as_str)
        .filter(|line| !line.contains("WARNING in "))
        .collect();
    assert_eq!(
        messages,
        [
            "The method R.m() does not override the inherited method from P since it is private to a different package",
            "This class must implement the inherited abstract method A.m(), but cannot override it since it is not visible from B. Either make the type abstract or make the inherited method visible",
            "This class must implement the inherited abstract method O.SA.sm(), but cannot override it since it is not visible from C. Either make the type abstract or make the inherited method visible",
            "The method D.sm() does not override the inherited method from O.SB since it is private to a different package",
            "This class must implement the inherited abstract method P2.m2(), but cannot override it since it is not visible from new Q(){}. Either make the type abstract or make the inherited method visible",
        ]
    );
}

#[test]
fn package_collision_names_the_full_package_like_ecj() {
    let Some(lines) = ecj_problems(
        &[
            ("q.java", "package p; class q {}\n"),
            ("A.java", "package p.q.r; class A {}\n"),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(lines, ["The package p.q.r collides with a type"]);
}

#[test]
fn permits_without_sealed_reads_like_ecj() {
    let Some(lines) = ecj_problems(
        &[(
            "X.java",
            "public class X permits Y {\n  interface I permits Z {}\n}\nfinal class Y extends X {}\nfinal class Z implements X.I {}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "A type declaration X that has a permits clause should have a sealed modifier",
            "A type declaration I that has a permits clause should have a sealed modifier",
        ]
    );
}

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
fn missing_type_in_method_reference_names_original_parameters() {
    let source = "import java.util.List;
interface F { Object m(int i, String s); }
class Host { static <T extends MissingB> List<T> foo(int i, String s) { return null; } }
class X { F f = Host::foo; }
";
    let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "MissingB cannot be resolved to a type",
            "The method foo(int, String) from the type Host refers to the missing type MissingB",
        ]
    );
}

#[test]
fn inference_variable_method_reference_names_original_parameter() {
    let source = "interface I<T> { void doit(T t); }
class X {
	void foo(Zork z) { }
	<U> void acceptI(I<U> i) { }
	<U> void acceptII(I<U> i, U u) { }
	void test() {
		acceptI(this::foo);
		acceptII(this::foo, \"s\");
	}
}
";
    let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "Zork cannot be resolved to a type",
            "Inference for this invocation of method acceptI(I<U>) from the type X refers to the missing type Zork",
            "The type X does not define foo(U) that is applicable here",
            "Inference for this invocation of method acceptII(I<U>, U) from the type X refers to the missing type Zork",
            "The type X does not define foo(U) that is applicable here",
        ]
    );
}

#[test]
fn parenthesized_method_reference_span_reads_like_ecj() {
    ecj_exact(
        "interface I<Q> { void doit(Q q); }
class T {
	void foo(Zork z) { }
	<U> void acceptI(I<U> i) { }
	void test() {
		acceptI(((this::foo)));
	}
}
",
        r#"----------
1. ERROR in T.java (at line 3)
	void foo(Zork z) { }
	         ^^^^
Zork cannot be resolved to a type
----------
2. ERROR in T.java (at line 6)
	acceptI(((this::foo)));
	^^^^^^^
Inference for this invocation of method acceptI(I<U>) from the type T refers to the missing type Zork
----------
3. ERROR in T.java (at line 6)
	acceptI(((this::foo)));
	        ^^^^^^^^^^^^^
The type T does not define foo(U) that is applicable here
----------
3 problems (3 errors)
"#,
    );
}

#[test]
fn package_private_member_type_in_qualified_bound_like_ecj() {
    let files = [
        (
            "Sub.java",
            "package q; public class Sub<X> { static class Inner<Y> {} class Member<Y> {} }",
        ),
        (
            "QM.java",
            "class QM<T extends q.Sub.Inner<T>> { void m(T t) {} q.Sub<String>.Member<T> field; }",
        ),
    ];
    let Some(lines) = ecj_problems(&files, &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "The type q.Sub.Inner is not visible",
            "The type q.Sub.Member is not visible",
        ]
    );
}

#[test]
fn protected_member_type_in_qualified_bound_like_ecj() {
    let files = [
        (
            "Sub.java",
            "package q; public class Sub { protected static class Inner<Y> {} protected class Member<Y> {} }",
        ),
        (
            "QM.java",
            "class QM<T extends q.Sub.Inner<T>> { q.Sub.Member<T> field; }",
        ),
        (
            "Valid.java",
            "class Valid extends q.Sub { q.Sub.Inner<String> a; Valid.Inner<String> b; q.Sub.Member<String> c; }",
        ),
    ];
    let Some(lines) = ecj_problems(&files, &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "The type q.Sub.Inner is not visible",
            "The type q.Sub.Member is not visible",
        ]
    );
}

#[test]
fn protected_member_type_via_type_variable_in_declaration_like_ecj() {
    let files = [
        (
            "Base.java",
            "package p; public class Base { protected static class Prot {} protected class ProtNS {} public static class Open {} }",
        ),
        (
            "Client.java",
            "class Client<T extends p.Base> { T.Prot field; T.Prot m() { return null; } void n(T.Prot p) {} java.util.List<T.Prot> l; }\nclass Cross<T extends p.Base, U extends T> { U.Prot x; }\nclass CrossBound<T extends p.Base, U extends T.Prot> {}\nclass Outer { static class Inner<T extends p.Base> { <U extends T.Prot> void m() {} } }\nrecord Rec<T extends p.Base>(T.Prot x) {}\nclass Sub<T extends p.Base> extends p.Base { T.Prot ok; }\nclass Valid<T extends p.Base> { T.Open ok; }\n",
        ),
    ];
    let Some(lines) = ecj_problems(&files, &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "The type T.Prot is not visible",
            "The type T.Prot is not visible",
            "The type T.Prot is not visible",
            "The type T.Prot is not visible",
            "The type U.Prot is not visible",
            "The type T.Prot is not visible",
            "The type T.Prot is not visible",
            "The type T.Prot is not visible",
        ]
    );
}

#[test]
fn private_member_type_in_qualified_name_like_ecj() {
    let files = [
        (
            "A.java",
            "class A { private static class Hidden {} private class HiddenNS {} public static class Mid { private static class Deep {} private class DeepNS {} Deep deepOk; DeepNS deepNsOk; } Hidden ok; HiddenNS okNs; }",
        ),
        (
            "B.java",
            "class B { A.Hidden a; A.HiddenNS b; A.Mid.Deep c; A.Mid.DeepNS d; }",
        ),
        (
            "C.java",
            "class C<T extends A> { T.Hidden a; T.HiddenNS b; }",
        ),
    ];
    let Some(lines) = ecj_problems(&files, &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "The type A.Hidden is not visible",
            "The type A.HiddenNS is not visible",
            "The type A.Mid.Deep is not visible",
            "The type A.Mid.DeepNS is not visible",
            "The type T.Hidden is not visible",
            "The type T.HiddenNS is not visible",
        ]
    );
}

#[test]
fn inaccessible_member_type_inferred_for_diamond_anonymous_like_ecj() {
    let files = [
        (
            "A.java",
            "package p; public class A { private static class Hidden {} protected static class Prot {} static class Pkg {} public Hidden getHidden() { return null; } public Prot getProt() { return null; } public Pkg getPkg() { return null; } }",
        ),
        (
            "B.java",
            "class Sup<T> { Sup(T t) {} } class B { Object a = new Sup<>(new p.A().getHidden()) {}; Object b = new Sup<>(new p.A().getProt()) {}; Object c = new Sup<>(new p.A().getPkg()) {}; }",
        ),
    ];
    let Some(lines) = ecj_problems(&files, &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "The type p.A$Hidden is not visible",
            "The type p.A$Prot is not visible",
            "The type p.A$Pkg is not visible",
        ]
    );
    let files = [
        (
            "A.java",
            "class A { private class HiddenNS {} public static class Mid { private static class Deep {} public Deep get() { return null; } } public HiddenNS getNs() { return null; } }",
        ),
        (
            "B.java",
            "class Sup<T> { Sup(T t) {} } class B { Object a = new Sup<>(new A().getNs()) {}; Object b = new Sup<>(new A.Mid().get()) {}; }",
        ),
    ];
    let Some(lines) = ecj_problems(&files, &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "The type A$HiddenNS is not visible",
            "The type A$Mid$Deep is not visible",
        ]
    );
}

#[test]
fn qualified_member_missing_bound_does_not_tag_method_reference() {
    let source = "import java.util.List;
interface F { Object m(String s); }
class Outer { }
class H { static <T extends Outer.Missing> List<T> foo(String s) { return null; } }
class X { F f = H::foo; }
";
    let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
        return;
    };
    assert_eq!(lines, ["Outer.Missing cannot be resolved to a type"]);
    let source = "interface F { void m(String s); }
class H { static <T extends Outer.Missing> void foo(T t) { } }
class Outer { }
class X { F f = H::foo; }
";
    let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
        return;
    };
    assert_eq!(lines, ["Outer.Missing cannot be resolved to a type"]);
    let source = "import java.util.List;
interface F { Object m(String s); }
class Outer { static class Present { } }
class H { static <T extends Outer.Present.Missing> List<T> foo(String s) { return null; } }
class X { F f = H::foo; }
";
    let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        ["Outer.Present.Missing cannot be resolved to a type"]
    );
}

#[test]
fn directly_missing_bound_still_tags_method_reference() {
    let source = "import java.util.List;
interface F { Object m(String s); }
class H { static <T extends MissingB> List<T> foo(String s) { return null; } }
class X { F f = H::foo; }
";
    let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "MissingB cannot be resolved to a type",
            "The method foo(String) from the type H refers to the missing type MissingB",
        ]
    );
    let source = "import java.util.List;
interface F { Object m(String s); }
class H { static <T extends java.util.Missing> List<T> foo(String s) { return null; } }
class X { F f = H::foo; }
";
    let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "java.util.Missing cannot be resolved to a type",
            "The method foo(String) from the type H refers to the missing type Missing",
        ]
    );
    let source = "import java.util.List;
interface F { Object m(String s); }
class H { static <T extends List<java.util.Missing>> List<T> foo(String s) { return null; } }
class X { F f = H::foo; }
";
    let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "java.util.Missing cannot be resolved to a type",
            "The method foo(String) from the type H refers to the missing type Missing",
        ]
    );
    let source = "import java.util.List;
interface F { void m(String s); }
class H { static <T extends MissingB> List<T> foo(String s) { return null; } }
class X { F f = H::foo; }
";
    let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "MissingB cannot be resolved to a type",
            "The method foo(String) from the type H refers to the missing type MissingB",
        ]
    );
}

#[test]
fn missing_type_in_method_reference_renders_varargs_and_member_types() {
    let source = "import java.util.List;
interface F { Object m(String[] s); }
class H { static <T extends MissingB> List<T> foo(String... s) { return null; } }
class X { F f = H::foo; }
";
    let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "MissingB cannot be resolved to a type",
            "The method foo(String...) from the type H refers to the missing type MissingB",
        ]
    );
    let source = "import java.util.List;
import java.util.Map;
interface F { Object m(Map.Entry<String, List<Object>> e); }
class H { static <T extends MissingB> List<T> foo(Map.Entry<String, List<Object>> e) { return null; } }
class X { F f = H::foo; }
";
    let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "MissingB cannot be resolved to a type",
            "The method foo(Map.Entry<String,List<Object>>) from the type H refers to the missing type MissingB",
        ]
    );
}

#[test]
fn dangling_method_reference_renders_captured_descriptor_parameters() {
    let source = "import java.util.List;
interface F { Object m(List<? extends Object> l); }
class H { static <T extends MissingB> List<T> foo(List<? extends T> l) { return null; } }
class X { F f = H::foo; }
";
    let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "MissingB cannot be resolved to a type",
            "The type H does not define foo(List<capture#1-of ?>) that is applicable here",
        ]
    );
}

#[test]
fn nested_parameter_method_reference_stays_silent_like_ecj() {
    for param in [
        "List<? extends List<?>>",
        "List<? super List<?>>",
        "List<List<?>>",
    ] {
        let source = format!(
            "import java.util.List;\ninterface F {{ Object m(List a); }}\nclass H {{ static <T extends MissingB> List<T> foo({param} p) {{ return null; }} }}\nclass X {{ F f = H::foo; }}\n"
        );
        let Some(mut lines) = ecj_problems(&[("X.java", &source)], &["--release", "21"]) else {
            return;
        };
        lines.retain(|l| !l.contains("WARNING in"));
        assert_eq!(
            lines,
            [
                "List is a raw type. References to generic type List<E> should be parameterized",
                "MissingB cannot be resolved to a type",
            ],
            "{source}"
        );
    }
}

#[test]
fn nested_return_method_reference_dangles_like_ecj() {
    let source = "import java.util.List;
interface F { Object m(List a); }
class H { static <T extends MissingB> List<? extends List<?>> foo(List p) { return null; } }
class X { F f = H::foo; }
";
    let Some(mut lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
        return;
    };
    lines.retain(|l| !l.contains("WARNING in"));
    assert_eq!(
        lines,
        [
            "List is a raw type. References to generic type List<E> should be parameterized",
            "MissingB cannot be resolved to a type",
            "List is a raw type. References to generic type List<E> should be parameterized",
            "The type H does not define foo(List) that is applicable here",
        ]
    );
}

#[test]
fn method_type_variable_bounds_resolve_in_method_scope() {
    let cases: [(&str, Vec<&str>); 7] = [
        (
            "interface F { String m(String s); }\nclass H { static <T extends Comparable<? super T>> T foo(T t) { return t; } }\nclass X { F f = H::foo; }\n",
            vec![],
        ),
        (
            "interface F { String m(String s); }\nclass H { static <T extends Comparable<T>> T foo(T t) { return t; } }\nclass X { F f = H::foo; }\n",
            vec![],
        ),
        (
            "interface F { String m(String s); }\nclass H { static <S, T extends S> T foo(T t) { return t; } }\nclass X { F f = H::foo; }\n",
            vec![],
        ),
        (
            "interface F { Outer.Present m(Outer.Present p); }\nclass Outer { static class Present { } }\nclass H { static <S extends Outer, T extends S.Present> T foo(T t) { return t; } }\nclass X { F f = H::foo; }\n",
            vec![],
        ),
        (
            "import java.util.List;\ninterface F { Object m(String s); }\nclass Outer { static class Present { } }\nclass H { static <S extends Outer, T extends S.Present> List<T> foo(String s) { return null; } }\nclass X { F f = H::foo; }\n",
            vec![],
        ),
        (
            "interface F { String m(String s); }\nclass Outer { static class Present { } }\nclass H { static <S extends Outer, T extends S.Missing> T foo(T t) { return t; } }\nclass X { F f = H::foo; }\n",
            vec!["S.Missing cannot be resolved to a type"],
        ),
        (
            "interface F { String m(String s); }\nclass H { static <S, T extends S.Missing> T foo(T t) { return t; } }\nclass X { F f = H::foo; }\n",
            vec!["Illegal qualified access from the type parameter S"],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
}

#[test]
fn parenthesized_method_reference_counts_prior_captures() {
    let source = "import java.util.List;
interface F { Object m(Host<?> h); }
class Host<U extends MissingB> { U foo() { return null; } }
class X { void go(Object a, F f) { } void m() { List<?> l = null; go(l.get(0), ((Host::foo))); } }
";
    let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "MissingB cannot be resolved to a type",
            "The method foo() from the type Host<capture#2-of ?> refers to the missing type MissingB",
        ]
    );
}

#[test]
fn dangling_descriptor_parameters_reuse_equal_captures() {
    let source = "import java.util.List;
interface F { Object m(List<? extends Object> a, List<?> b); }
class H { static <T extends MissingB> List<T> foo(List<? extends T> l, List<? extends T> m) { return null; } }
class X { F f = H::foo; }
";
    let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "MissingB cannot be resolved to a type",
            "The type H does not define foo(List<capture#1-of ?>, List<capture#1-of ?>) that is applicable here",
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
    assert!(
        lines.iter().all(|l| !l.contains("initialized")),
        "{lines:?}"
    );
}

const INHERITED: &str = r#"interface I1 { default void m() {} }
interface I2 { default void m() {} }
class X implements I1, I2 {}
interface D1<T> { default void d(T t) {} }
interface D2 { default void d(String s) {} }
abstract class C3 implements D1<String>, D2 {}
interface K1 { default void k() {} }
interface K2 { void k(); }
interface L extends K1, K2 {}
interface J2<T> { void k(T t); }
interface I3 { default void k(String s) {} }
abstract class C2 implements J2<String>, I3 {}
interface G1<T> { default void g(java.util.List<? super T> c) {} }
interface G2<T> { void g(java.util.List<? super T> c); }
abstract class ZG<T> implements G1<T>, G2<T> {}
interface P1 { int p(int a, String b); }
interface P2 { String p(int a, String b); }
interface P3 { long p(int a, String b); }
abstract class PP implements P1, P2, P3 {}
interface Q1 { default int q() { return 0; } }
interface Q2 { String q(); }
abstract class QQ implements Q1, Q2 {}
class TV<T extends P1 & P2> {}
interface Get<T> { T get(); }
interface Self<S extends Get<? extends I1>> { S get(); }
interface Bound<B extends Self<B> & Get<? extends I1>> {}
interface W1 { default void w() {} }
interface W2 { default void w() {} }
class WBase implements W1 {}
class WX extends WBase implements W2 {}
abstract class WA { abstract String v(); }
interface W3 { default int v() { return 0; } }
abstract class WY extends WA implements W3 {}
abstract class WA2 { abstract String v(); }
interface W4 { int v(); }
abstract class WY2 extends WA2 implements W4 {}
enum WE implements W1, W2 { C { }, D; }
interface WG<T> { T get(); }
class WT<T extends WG<? extends Integer> & Get<? extends String>> {}
class WT2<T extends WG<? extends I1> & Get<? extends I1>> {}
class TB { void t(int x) {} }
interface T1 { default int t() { return 0; } }
interface T2 { default String t() { return null; } }
abstract class TC extends TB implements T1, T2 {}
abstract class TA { abstract String c(); }
interface TI { int c(); }
class TV2<T extends TA & TI> {}
abstract class TWA { abstract String v(); }
interface TW3 { default int v() { return 0; } }
class TWZ extends TWA implements TW3 {}
class TOuter<T> { class Inner implements W1 {} }
class TOX extends TOuter<String>.Inner implements W2 { TOX(TOuter<String> o) { o.super(); } }
abstract class NA<T> { abstract String v(T t); }
interface NI { default int v(String s) { return 0; } }
abstract class NX extends NA<String> implements NI {}
abstract class NAA { public abstract String w(); }
interface NIW { default int w() { return 0; } }
abstract class NAB extends NAA { public String w() { return ""; } }
abstract class NX2 extends NAB implements NIW {}
abstract class NAX extends NAA implements NIW {}
class NU {
    Object o = new NAX() { };
    Object p = new NAA() { public String w() { return ""; } };
}
enum NE implements NIW {
    C { };
    public abstract String w();
}
interface NRW { String w(); }
record NR(int x) implements NIW, NRW { }
interface NRI { String x(); long y(); }
record NR2(int x, int y) implements NRI {
    public int y() { return y; }
}
interface V1 { void v(String... s); }
class V2 { public void v(String[] s) {} }
class V3 extends V2 implements V1 {}
interface U1 { <N extends Number> N u(); }
class U2 { public Integer u() { return 1; } }
class U3 extends U2 implements U1 {}
interface H1<T> { Integer h(String s); }
interface H2<T> { default String h(String s) { return ""; } }
interface H3<T> { default <N extends Number> Integer h(java.util.List l) { return 1; } }
class H4<U> { protected int h(java.util.List l) { return 0; } }
abstract class H5 extends H4<String> implements H1<String>, H2<String>, H3<String> {}
interface GU { java.util.List<String> gu(); }
class GUS { public java.util.List gu() { return null; } }
class GUT extends GUS implements GU {}
interface GV { void gv(); }
class GW<E> implements GV {}
class GO<T> {
    class GI {
        public T gm(T t) { return null; }
        public String gm(java.util.List l) { return null; }
    }
}
class GC extends GO<java.util.List<String>>.GI {
    GC(GO<java.util.List<String>> o) { o.super(); }
}
interface JR { <T> T jr(java.util.List l); }
class JRC implements JR { public Object jr(java.util.List l) { return null; } }
"#;

const INHERITED_EXPECTED: &str = r#"----------
1. ERROR in X.java (at line 3)
	class X implements I1, I2 {}
	      ^
Duplicate default methods named m with the parameters () and () are inherited from the types I2 and I1
----------
2. ERROR in X.java (at line 6)
	abstract class C3 implements D1<String>, D2 {}
	               ^^
Duplicate default methods named d with the parameters (String) and (T) are inherited from the types D2 and D1<String>
----------
3. ERROR in X.java (at line 9)
	interface L extends K1, K2 {}
	          ^
The default method k() inherited from K1 conflicts with another method inherited from K2
----------
4. ERROR in X.java (at line 12)
	abstract class C2 implements J2<String>, I3 {}
	               ^^
The default method k(String) inherited from I3 conflicts with another method inherited from J2<String>
----------
5. ERROR in X.java (at line 19)
	abstract class PP implements P1, P2, P3 {}
	               ^^
The return types are incompatible for the inherited methods P1.p(int, String), P2.p(int, String), P3.p(int, String)
----------
6. ERROR in X.java (at line 22)
	abstract class QQ implements Q1, Q2 {}
	               ^^
The default method q() inherited from Q1 conflicts with another method inherited from Q2
----------
7. ERROR in X.java (at line 23)
	class TV<T extends P1 & P2> {}
	         ^
The return types are incompatible for the inherited methods P1.p(int, String), P2.p(int, String)
----------
8. ERROR in X.java (at line 26)
	interface Bound<B extends Self<B> & Get<? extends I1>> {}
	                ^
The return types are incompatible for the inherited methods Self<B>.get(), Get<? extends I1>.get()
----------
9. ERROR in X.java (at line 30)
	class WX extends WBase implements W2 {}
	      ^^
Duplicate default methods named w with the parameters () and () are inherited from the types W1 and W2
----------
10. ERROR in X.java (at line 33)
	abstract class WY extends WA implements W3 {}
	               ^^
The return types are incompatible for the inherited methods WA.v(), W3.v()
----------
11. ERROR in X.java (at line 36)
	abstract class WY2 extends WA2 implements W4 {}
	               ^^^
The return types are incompatible for the inherited methods W4.v(), WA2.v()
----------
12. ERROR in X.java (at line 37)
	enum WE implements W1, W2 { C { }, D; }
	     ^^
Duplicate default methods named w with the parameters () and () are inherited from the types W2 and W1
----------
13. ERROR in X.java (at line 39)
	class WT<T extends WG<? extends Integer> & Get<? extends String>> {}
	         ^
The return types are incompatible for the inherited methods WG<? extends Integer>.get(), Get<? extends String>.get()
----------
14. ERROR in X.java (at line 44)
	abstract class TC extends TB implements T1, T2 {}
	               ^^
Duplicate default methods named t with the parameters () and () are inherited from the types T2 and T1
----------
15. ERROR in X.java (at line 47)
	class TV2<T extends TA & TI> {}
	          ^
The return types are incompatible for the inherited methods TI.c(), TA.c()
----------
16. ERROR in X.java (at line 50)
	class TWZ extends TWA implements TW3 {}
	      ^^^
The type TWZ must implement the inherited abstract method TWA.v()
----------
17. ERROR in X.java (at line 52)
	class TOX extends TOuter<String>.Inner implements W2 { TOX(TOuter<String> o) { o.super(); } }
	      ^^^
Duplicate default methods named w with the parameters () and () are inherited from the types W1 and W2
----------
18. ERROR in X.java (at line 55)
	abstract class NX extends NA<String> implements NI {}
	               ^^
The return types are incompatible for the inherited methods NA<String>.v(String), NI.v(String)
----------
19. ERROR in X.java (at line 59)
	abstract class NX2 extends NAB implements NIW {}
	               ^^^
The return types are incompatible for the inherited methods NIW.w(), NAB.w()
----------
20. ERROR in X.java (at line 60)
	abstract class NAX extends NAA implements NIW {}
	               ^^^
The return types are incompatible for the inherited methods NAA.w(), NIW.w()
----------
21. ERROR in X.java (at line 62)
	Object o = new NAX() { };
	               ^^^^^
The type new NAX(){} must implement the inherited abstract method NAA.w()
----------
22. ERROR in X.java (at line 66)
	C { };
	^
The enum constant C must implement the abstract method w()
----------
23. ERROR in X.java (at line 67)
	public abstract String w();
	                ^^^^^^
The return type is incompatible with NIW.w()
----------
24. ERROR in X.java (at line 70)
	record NR(int x) implements NIW, NRW { }
	       ^^
The default method w() inherited from NIW conflicts with another method inherited from NRW
----------
25. ERROR in X.java (at line 72)
	record NR2(int x, int y) implements NRI {
	       ^^^
The return type is incompatible with NRI.x()
----------
26. ERROR in X.java (at line 73)
	public int y() { return y; }
	       ^^^
The return type is incompatible with NRI.y()
----------
27. WARNING in X.java (at line 77)
	class V3 extends V2 implements V1 {}
	      ^^
Varargs methods should only override or be overridden by other varargs methods unlike V2.v(String[]) and V1.v(String...)
----------
28. WARNING in X.java (at line 80)
	class U3 extends U2 implements U1 {}
	      ^^
Type safety: The return type Integer for u() from the type U2 needs unchecked conversion to conform to N from the type U1
----------
29. WARNING in X.java (at line 83)
	interface H3<T> { default <N extends Number> Integer h(java.util.List l) { return 1; } }
	                                                       ^^^^^^^^^^^^^^
List is a raw type. References to generic type List<E> should be parameterized
----------
30. WARNING in X.java (at line 84)
	class H4<U> { protected int h(java.util.List l) { return 0; } }
	                              ^^^^^^^^^^^^^^
List is a raw type. References to generic type List<E> should be parameterized
----------
31. ERROR in X.java (at line 85)
	abstract class H5 extends H4<String> implements H1<String>, H2<String>, H3<String> {}
	               ^^
The return types are incompatible for the inherited methods H3<String>.h(List), H4<String>.h(List)
----------
32. ERROR in X.java (at line 85)
	abstract class H5 extends H4<String> implements H1<String>, H2<String>, H3<String> {}
	               ^^
The default method h(String) inherited from H2<String> conflicts with another method inherited from H1<String>
----------
33. WARNING in X.java (at line 87)
	class GUS { public java.util.List gu() { return null; } }
	                   ^^^^^^^^^^^^^^
List is a raw type. References to generic type List<E> should be parameterized
----------
34. WARNING in X.java (at line 88)
	class GUT extends GUS implements GU {}
	      ^^^
Type safety: The return type List for gu() from the type GUS needs unchecked conversion to conform to List<String> from the type GU
----------
35. ERROR in X.java (at line 90)
	class GW<E> implements GV {}
	      ^^
The type GW<E> must implement the inherited abstract method GV.gv()
----------
36. WARNING in X.java (at line 94)
	public String gm(java.util.List l) { return null; }
	                 ^^^^^^^^^^^^^^
List is a raw type. References to generic type List<E> should be parameterized
----------
37. ERROR in X.java (at line 97)
	class GC extends GO<java.util.List<String>>.GI {
	      ^^
Duplicate methods named gm with the parameters (List) and (T) are defined by the type GO<List<String>>.GI
----------
38. WARNING in X.java (at line 100)
	interface JR { <T> T jr(java.util.List l); }
	                        ^^^^^^^^^^^^^^
List is a raw type. References to generic type List<E> should be parameterized
----------
39. WARNING in X.java (at line 101)
	class JRC implements JR { public Object jr(java.util.List l) { return null; } }
	                                 ^^^^^^
Type safety: The return type Object for jr(List) from the type JRC needs unchecked conversion to conform to T from the type JR
----------
40. WARNING in X.java (at line 101)
	class JRC implements JR { public Object jr(java.util.List l) { return null; } }
	                                           ^^^^^^^^^^^^^^
List is a raw type. References to generic type List<E> should be parameterized
----------
40 problems (30 errors, 10 warnings)
"#;

#[test]
fn inherited_method_problems_read_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("X.java"), INHERITED).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args([
            "--mode=ecj",
            "--release",
            "21",
            "-proceedOnError",
            "-d",
            "none",
            "X.java",
        ])
        .output()
        .unwrap();
    let text = decode(&output.stdout) + &decode(&output.stderr);
    let canonical =
        std::fs::canonicalize(work.path()).unwrap_or_else(|_| work.path().to_path_buf());
    let mut text = text.replace("\r\n", "\n");
    for root in [canonical, work.path().to_path_buf()] {
        text = text.replace(&format!("{}/", root.display()), "");
        text = text.replace(&format!("{}\\", root.display()), "");
    }
    assert_eq!(text, INHERITED_EXPECTED);
}

fn ecj_exact(source: &str, expected: &str) {
    ecj_exact_args(source, &[], expected);
}

fn ecj_exact_args(source: &str, args: &[&str], expected: &str) {
    ecj_exact_release(source, "21", args, expected);
}

fn ecj_exact_release(source: &str, release: &str, args: &[&str], expected: &str) {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("T.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--mode=ecj", "--release", release])
        .args(args)
        .args(["-d", "none", "T.java"])
        .output()
        .unwrap();
    let text = normalize_paths(
        decode(&output.stdout) + &decode(&output.stderr),
        work.path(),
    );
    assert_eq!(text, expected);
}

#[test]
fn missing_method_body_brace_reads_like_ecj() {
    ecj_exact(
        "public class T { void a() {\n void b() {}\n}\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() {
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "public class T { void a() {\n static {}\n}\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() {
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 2)
	static {}
	        ^
Syntax error on token "}", delete this token
----------
2 problems (2 errors)
"#,
    );
}

#[test]
fn recovered_static_initializer_reads_like_ecj() {
    ecj_exact(
        "public class T { void a() {\n static {}\n void b() {}\n}\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() {
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 2)
	static {}
	        ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 2)
	static {}
	        ^
Syntax error on token "}", delete this token
----------
3 problems (3 errors)
"#,
    );
    ecj_exact(
        "public class T { void a() {\n static {} static {}\n}\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() {
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 2)
	static {} static {}
	       ^
Syntax error, insert "}" to complete Block
----------
3. ERROR in T.java (at line 2)
	static {} static {}
	        ^
Syntax error on token "}", delete this token
----------
3 problems (3 errors)
"#,
    );
    ecj_exact(
        "public class T { void a() {\n static {}\n { int x = 1; }\n}\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() {
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 2)
	static {}
	        ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 4)
	}
	^
Syntax error, insert "}" to complete ClassBody
----------
3 problems (3 errors)
"#,
    );
    ecj_exact(
        "public class T { void a() {\n static {}\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() {
	               ^
Syntax error, insert "}" to complete ClassBody
----------
2. ERROR in T.java (at line 1)
	public class T { void a() {
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
3. ERROR in T.java (at line 2)
	static {}
	        ^
Syntax error on token "}", delete this token
----------
3 problems (3 errors)
"#,
    );
    ecj_exact(
        "public class T { void a() {\n static { int x = ; }\n}\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() {
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 2)
	static { int x = ; }
	             ^
Syntax error, insert ";" to complete BlockStatements
----------
3. ERROR in T.java (at line 2)
	static { int x = ; }
	               ^
Syntax error on token "=", VariableInitializer expected after this token
----------
3 problems (3 errors)
"#,
    );
}

#[test]
fn instance_recovery_modified_method_skips_block_insertion() {
    ecj_exact(
        "public class T { void a() { static {} { int y = 2; } public void b() {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public void b() {} }
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public void b() {} }
	                                    ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public void b() {} }
	                                                            ^^^^
Syntax error on token "void", record expected
----------
4. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public void b() {} }
	                                                                        ^
Syntax error, insert "}" to complete ClassBody
----------
4 problems (4 errors)
"#,
    );
}

#[test]
fn instance_recovery_throws_method_reports_scopes_at_parameter_close() {
    ecj_exact(
        "public class T { void a() { static {} { int y = 2; } public int b() throws Exception {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws Exception {} }
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws Exception {} }
	                                    ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws Exception {} }
	                                                                ^
Syntax error on token "b", AnnotationName expected after this token
----------
4. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws Exception {} }
	                                                                  ^
Syntax error, insert "[ ]" to complete Dimension
----------
5. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws Exception {} }
	                                                                  ^
Syntax error, insert ";" to complete LocalVariableDeclarationStatement
----------
6. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws Exception {} }
	                                                                  ^
Syntax error, insert "}" to complete Block
----------
6 problems (6 errors)
"#,
    );
    ecj_exact(
        "public class T { void a() { static {} { int y = 2; } public int[] b() throws Exception {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int[] b() throws Exception {} }
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int[] b() throws Exception {} }
	                                    ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int[] b() throws Exception {} }
	                                                                  ^
Syntax error on token "b", AnnotationName expected after this token
----------
4. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int[] b() throws Exception {} }
	                                                                    ^
Syntax error, insert "[ ]" to complete Dimension
----------
5. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int[] b() throws Exception {} }
	                                                                    ^
Syntax error, insert ";" to complete LocalVariableDeclarationStatement
----------
6. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int[] b() throws Exception {} }
	                                                                    ^
Syntax error, insert "}" to complete Block
----------
6 problems (6 errors)
"#,
    );
}

#[test]
fn instance_recovery_abstract_generic_reports_enum_scopes_at_signature() {
    ecj_exact(
        "public class T { void a() { static {} { int y = 2; } public abstract <X> void b(); }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public abstract <X> void b(); }
	             ^
The type T must be an abstract class to define abstract methods
----------
2. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public abstract <X> void b(); }
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
3. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public abstract <X> void b(); }
	                                    ^
Syntax error on token "}", delete this token
----------
4. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public abstract <X> void b(); }
	                                                     ^^^^^^
Syntax error, insert "enum Identifier" to complete EnumHeaderName
----------
5. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public abstract <X> void b(); }
	                                                     ^^^^^^
Syntax error, insert "EnumBody" to complete EnumDeclaration
----------
6. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public abstract <X> void b(); }
	                                                     ^^^^^^
Syntax error, insert "}" to complete Block
----------
7. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public abstract <X> void b(); }
	                                                                              ^^^
The abstract method b in type T can only be defined by an abstract class
----------
7 problems (7 errors)
"#,
    );
}

#[test]
fn instance_recovery_unclosed_public_ctor_reports_block_at_last_member() {
    ecj_exact(
        "public class T { void a() { static {} { int y = 2; } public T() {}\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public T() {}
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public T() {}
	                                    ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public T() {}
	                                                     ^^^^^^
Syntax error on token "public", record expected after this token
----------
4. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public T() {}
	                                                                 ^
Syntax error, insert "}" to complete Block
----------
5. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public T() {}
	                                                                 ^
Syntax error, insert "}" to complete ClassBody
----------
5 problems (5 errors)
"#,
    );
}

#[test]
fn second_static_initializer_at_eof_reads_like_ecj() {
    ecj_exact(
        "public class T { void a() {\n static {}\n static {}\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() {
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 2)
	static {}
	        ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 3)
	static {}
	^^^^^^
Syntax error on token(s), misplaced construct(s)
----------
4. ERROR in T.java (at line 3)
	static {}
	        ^
Syntax error, insert "}" to complete Block
----------
5. ERROR in T.java (at line 3)
	static {}
	        ^
Syntax error, insert "}" to complete ClassBody
----------
5 problems (5 errors)
"#,
    );
}

#[test]
fn instance_recovery_throws_tail_shapes_read_like_ecj() {
    ecj_exact(
        "public class T { void a() { static {} { int y = 2; } public int b() throws java.lang.Exception {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws java.lang.Exception {} }
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws java.lang.Exception {} }
	                                    ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws java.lang.Exception {} }
	                                                     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Syntax error on token(s), misplaced construct(s)
----------
4. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws java.lang.Exception {} }
	                                                                ^
Syntax error on token "b", AnnotationName expected after this token
----------
5. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws java.lang.Exception {} }
	                                                                    ^^^^^^
Syntax error on token "throws", @ expected
----------
6. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws java.lang.Exception {} }
	                                                                                                  ^
Syntax error, insert "}" to complete ClassBody
----------
6 problems (6 errors)
"#,
    );
    ecj_exact(
        "public class T { void a() { static {} { int y = 2; } public int b() throws Exception[] {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws Exception[] {} }
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws Exception[] {} }
	                                    ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws Exception[] {} }
	                                                   ^
Syntax error, insert "}" to complete Block
----------
4. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws Exception[] {} }
	                                                   ^
Syntax error, insert "}" to complete ClassBody
----------
5. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws Exception[] {} }
	                                                                    ^^^^^^
Syntax error on token "throws", @ expected
----------
6. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws Exception[] {} }
	                                                                                          ^
Syntax error on token "}", delete this token
----------
6 problems (6 errors)
"#,
    );
    ecj_exact(
        "public class T { void a() { static {} { int y = 2; } public int b() throws @Deprecated Exception, Error {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws @Deprecated Exception, Error {} }
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws @Deprecated Exception, Error {} }
	                                    ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws @Deprecated Exception, Error {} }
	                                                                ^
Syntax error on token "b", AnnotationName expected after this token
----------
4. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws @Deprecated Exception, Error {} }
	                                                                  ^
Syntax error, insert "[ ]" to complete Dimension
----------
5. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws @Deprecated Exception, Error {} }
	                                                                  ^
Syntax error, insert ";" to complete LocalVariableDeclarationStatement
----------
6. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws @Deprecated Exception, Error {} }
	                                                                           ^^^^^^^^^^^
Syntax error on tokens, Type expected instead
----------
7. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws @Deprecated Exception, Error {} }
	                                                                           ^^^^^^^^^^^
The annotation @Deprecated is disallowed for this location
----------
8. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws @Deprecated Exception, Error {} }
	                                                                                                        ^
Syntax error on token "{", ; expected
----------
8 problems (8 errors)
"#,
    );
    ecj_exact(
        "public class T { void a() { static {} { int y = 2; } public int b() throws Exception, Error {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws Exception, Error {} }
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws Exception, Error {} }
	                                    ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws Exception, Error {} }
	                                                                ^
Syntax error on token "b", AnnotationName expected after this token
----------
4. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws Exception, Error {} }
	                                                                ^^^^^^^^^^
Syntax error on tokens, delete these tokens
----------
5. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws Exception, Error {} }
	                                                                                            ^
Syntax error on token "{", ; expected
----------
5 problems (5 errors)
"#,
    );
    ecj_exact(
        "public class T { void a() { static {} { int y = 2; } public int b() throws java.util.List<String> {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws java.util.List<String> {} }
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws java.util.List<String> {} }
	                                    ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws java.util.List<String> {} }
	                                                                ^
Syntax error on token "b", AnnotationName expected after this token
----------
4. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws java.util.List<String> {} }
	                                                                  ^^^^^^^^
Syntax error on tokens, ClassInstanceCreationExpressionName expected instead
----------
5. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws java.util.List<String> {} }
	                                                                  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Syntax error on token(s), misplaced construct(s)
----------
6. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws java.util.List<String> {} }
	                                                                           ^^^^^^^^^^^^^^
Cannot use the parameterized type List<String> either in catch block or throws clause
----------
7. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws java.util.List<String> {} }
	                                                                                                   ^
Syntax error, insert ")" to complete TypeAnnotations
----------
8. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws java.util.List<String> {} }
	                                                                                                   ^
Syntax error, insert "[ ]" to complete Dimensions
----------
9. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws java.util.List<String> {} }
	                                                                                                   ^
Syntax error, insert ";" to complete LocalVariableDeclarationStatement
----------
10. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public int b() throws java.util.List<String> {} }
	                                                                                                     ^
Syntax error, insert "}" to complete ClassBody
----------
10 problems (10 errors)
"#,
    );
}

#[test]
fn instance_recovery_declared_annotation_throws_reads_like_ecj() {
    ecj_exact(
        "@interface Annot {}\npublic class T { void a() { static {} { int y = 2; } public int b() throws @Annot Exception, Error {} }\n",
        r#"----------
1. ERROR in T.java (at line 2)
	public class T { void a() { static {} { int y = 2; } public int b() throws @Annot Exception, Error {} }
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 2)
	public class T { void a() { static {} { int y = 2; } public int b() throws @Annot Exception, Error {} }
	                                    ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 2)
	public class T { void a() { static {} { int y = 2; } public int b() throws @Annot Exception, Error {} }
	                                                                ^
Syntax error on token "b", AnnotationName expected after this token
----------
4. ERROR in T.java (at line 2)
	public class T { void a() { static {} { int y = 2; } public int b() throws @Annot Exception, Error {} }
	                                                                  ^
Syntax error, insert "[ ]" to complete Dimension
----------
5. ERROR in T.java (at line 2)
	public class T { void a() { static {} { int y = 2; } public int b() throws @Annot Exception, Error {} }
	                                                                  ^
Syntax error, insert ";" to complete LocalVariableDeclarationStatement
----------
6. ERROR in T.java (at line 2)
	public class T { void a() { static {} { int y = 2; } public int b() throws @Annot Exception, Error {} }
	                                                                           ^^^^^^
Syntax error on tokens, Type expected instead
----------
7. ERROR in T.java (at line 2)
	public class T { void a() { static {} { int y = 2; } public int b() throws @Annot Exception, Error {} }
	                                                                           ^^^^^^
Annotation types that do not specify explicit target element types cannot be applied here
----------
8. ERROR in T.java (at line 2)
	public class T { void a() { static {} { int y = 2; } public int b() throws @Annot Exception, Error {} }
	                                                                                                   ^
Syntax error on token "{", ; expected
----------
8 problems (8 errors)
"#,
    );
}

#[test]
fn instance_recovery_unclosed_ctor_before_enum_reads_like_ecj() {
    ecj_exact(
        "public class T { void a() { static {} { int y = 2; } public T() {} enum U { A; public final <X> void z() {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public T() {} enum U { A; public final <X> void z() {} }
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public T() {} enum U { A; public final <X> void z() {} }
	                                    ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public T() {} enum U { A; public final <X> void z() {} }
	                                                     ^^^^^^
Syntax error on token "public", record expected after this token
----------
4. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public T() {} enum U { A; public final <X> void z() {} }
	                                                                                                            ^
Syntax error, insert "}" to complete Block
----------
5. ERROR in T.java (at line 1)
	public class T { void a() { static {} { int y = 2; } public T() {} enum U { A; public final <X> void z() {} }
	                                                                                                            ^
Syntax error, insert "}" to complete ClassBody
----------
5 problems (5 errors)
"#,
    );
}

#[test]
fn second_static_initializer_at_eof_keeps_body_diagnostics() {
    ecj_exact(
        "public class T { void a() {\n static {}\n static {f();}\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() {
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 2)
	static {}
	        ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 3)
	static {f();}
	^^^^^^
Syntax error on token(s), misplaced construct(s)
----------
4. ERROR in T.java (at line 3)
	static {f();}
	        ^
The method f() is undefined for the type T
----------
5. ERROR in T.java (at line 3)
	static {f();}
	            ^
Syntax error, insert "}" to complete Block
----------
6. ERROR in T.java (at line 3)
	static {f();}
	            ^
Syntax error, insert "}" to complete ClassBody
----------
6 problems (6 errors)
"#,
    );
    ecj_exact(
        "public class T { void a() {\n static {}\n static { int q = \"s\"; }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() {
	                          ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 2)
	static {}
	        ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 3)
	static { int q = "s"; }
	^^^^^^
Syntax error on token(s), misplaced construct(s)
----------
4. ERROR in T.java (at line 3)
	static { int q = "s"; }
	                 ^^^
Type mismatch: cannot convert from String to int
----------
5. ERROR in T.java (at line 3)
	static { int q = "s"; }
	                      ^
Syntax error, insert "}" to complete Block
----------
6. ERROR in T.java (at line 3)
	static { int q = "s"; }
	                      ^
Syntax error, insert "}" to complete ClassBody
----------
6 problems (6 errors)
"#,
    );
}

fn javac_exact(source: &str, expected: &str) {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("T.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--release", "21", "-d", "none", "T.java"])
        .output()
        .unwrap();
    let text = normalize_paths(
        decode(&output.stdout) + &decode(&output.stderr),
        work.path(),
    );
    assert_eq!(text, expected);
}

fn javac_mode_exact(source: &str, expected: &str) {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("T.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--mode=javac", "--release", "21", "-d", "none", "T.java"])
        .output()
        .unwrap();
    let text = normalize_paths(
        decode(&output.stdout) + &decode(&output.stderr),
        work.path(),
    );
    assert_eq!(text, expected);
}

#[test]
fn throws_inner_of_generic_outer_reads_like_ecj() {
    ecj_exact(
        "class A<T> {\n    class Inner extends Exception {}\n}\nclass T {\n    void m() throws A.Inner {}\n}\n",
        r#"----------
1. WARNING in T.java (at line 1)
	class A<T> {
	        ^
The type parameter T is hiding the type T
----------
2. WARNING in T.java (at line 2)
	class Inner extends Exception {}
	      ^^^^^
The serializable class Inner does not declare a static final serialVersionUID field of type long
----------
3. ERROR in T.java (at line 2)
	class Inner extends Exception {}
	                    ^^^^^^^^^
The generic class A<T>.Inner may not subclass java.lang.Throwable
----------
4. WARNING in T.java (at line 5)
	void m() throws A.Inner {}
	                ^^^^^^^
A.Inner is a raw type. References to generic type A<T>.Inner should be parameterized
----------
4 problems (1 error, 3 warnings)
"#,
    );
    ecj_exact(
        "class A<T> {\n    class Inner extends IllegalStateException {}\n}\nclass T {\n    void m() throws A.Inner {}\n}\n",
        r#"----------
1. WARNING in T.java (at line 1)
	class A<T> {
	        ^
The type parameter T is hiding the type T
----------
2. WARNING in T.java (at line 2)
	class Inner extends IllegalStateException {}
	      ^^^^^
The serializable class Inner does not declare a static final serialVersionUID field of type long
----------
3. ERROR in T.java (at line 2)
	class Inner extends IllegalStateException {}
	                    ^^^^^^^^^^^^^^^^^^^^^
The generic class A<T>.Inner may not subclass java.lang.Throwable
----------
4. WARNING in T.java (at line 5)
	void m() throws A.Inner {}
	                ^^^^^^^
A.Inner is a raw type. References to generic type A<T>.Inner should be parameterized
----------
4 problems (1 error, 3 warnings)
"#,
    );
    ecj_exact(
        "class A<T> {\n    class Inner {}\n}\nclass T {\n    void m() throws A.Inner {}\n}\n",
        r#"----------
1. WARNING in T.java (at line 1)
	class A<T> {
	        ^
The type parameter T is hiding the type T
----------
2. WARNING in T.java (at line 5)
	void m() throws A.Inner {}
	                ^^^^^^^
A.Inner is a raw type. References to generic type A<T>.Inner should be parameterized
----------
3. ERROR in T.java (at line 5)
	void m() throws A.Inner {}
	                ^^^^^^^
No exception of type A.Inner can be thrown; an exception type must be a subclass of Throwable
----------
3 problems (1 error, 2 warnings)
"#,
    );
    ecj_exact(
        "class A<T> {\n    class Inner {}\n}\nclass T {\n    void m() throws A<String>.Inner {}\n}\n",
        r#"----------
1. WARNING in T.java (at line 1)
	class A<T> {
	        ^
The type parameter T is hiding the type T
----------
2. ERROR in T.java (at line 5)
	void m() throws A<String>.Inner {}
	                ^^^^^^^^^^^^^^^
No exception of type A<String>.Inner can be thrown; an exception type must be a subclass of Throwable
----------
2 problems (1 error, 1 warning)
"#,
    );
}

#[test]
fn throws_parameterized_own_arguments_reads_like_ecj() {
    ecj_exact(
        "class MyE<E> {}\nclass T {\n    void m() throws MyE<String> {}\n}\n",
        r#"----------
1. ERROR in T.java (at line 3)
	void m() throws MyE<String> {}
	                ^^^
Cannot use the parameterized type MyE<String> either in catch block or throws clause
----------
1 problem (1 error)
"#,
    );
}

#[test]
fn throws_unbounded_wildcard_arguments_read_like_ecj() {
    ecj_exact(
        "class G<T> {}\nclass G2<T, U> {}\nclass Geeee<T> {}\nclass E<T> extends Exception { private static final long serialVersionUID = 1L; }\nclass C {\n  void a() throws G<?> {}\n  void b() throws G2<?,?> {}\n  void c() throws G<? extends Number> {}\n  void d() throws G<? super Number> {}\n  void e() throws G2<?, String> {}\n  void f() throws Geeee<?> {}\n  void g() throws E<?> {}\n}\n",
        r#"----------
1. ERROR in T.java (at line 4)
	class E<T> extends Exception { private static final long serialVersionUID = 1L; }
	                   ^^^^^^^^^
The generic class E<T> may not subclass java.lang.Throwable
----------
2. ERROR in T.java (at line 6)
	void a() throws G<?> {}
	                ^
No exception of type G<?> can be thrown; an exception type must be a subclass of Throwable
----------
3. ERROR in T.java (at line 7)
	void b() throws G2<?,?> {}
	                ^^
No exception of type G2<?,?> can be thrown; an exception type must be a subclass of Throwable
----------
4. ERROR in T.java (at line 8)
	void c() throws G<? extends Number> {}
	                ^
Cannot use the parameterized type G<? extends Number> either in catch block or throws clause
----------
5. ERROR in T.java (at line 9)
	void d() throws G<? super Number> {}
	                ^
Cannot use the parameterized type G<? super Number> either in catch block or throws clause
----------
6. ERROR in T.java (at line 10)
	void e() throws G2<?, String> {}
	                ^^
Cannot use the parameterized type G2<?,String> either in catch block or throws clause
----------
7. ERROR in T.java (at line 11)
	void f() throws Geeee<?> {}
	                ^^^^^
No exception of type Geeee<?> can be thrown; an exception type must be a subclass of Throwable
----------
7 problems (7 errors)
"#,
    );
    ecj_exact(
        "class E<T> extends Exception { private static final long serialVersionUID = 1L; }\nclass C { void m() { try {} catch (E<?> e) {} } }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	class E<T> extends Exception { private static final long serialVersionUID = 1L; }
	                   ^^^^^^^^^
The generic class E<T> may not subclass java.lang.Throwable
----------
2. ERROR in T.java (at line 2)
	class C { void m() { try {} catch (E<?> e) {} } }
	                                   ^
Unreachable catch block for E<?>. This exception is never thrown from the try statement body
----------
2 problems (2 errors)
"#,
    );
    ecj_exact(
        "class p { static class Outer<T> { class E<U> {} } }\nclass C { void m() throws p.Outer<String>.E<Long> {} }\n",
        r#"----------
1. ERROR in T.java (at line 2)
	class C { void m() throws p.Outer<String>.E<Long> {} }
	                          ^^^^^^^^^^^^^^^^^
Cannot use the parameterized type p.Outer<String>.E<Long> either in catch block or throws clause
----------
1 problem (1 error)
"#,
    );
}

#[test]
fn throws_erroneous_type_arguments_read_like_ecj() {
    ecj_exact(
        "class A { private static class P {} private static class Q {} static Object keep() { return new Object[] { P.class, Q.class }; } }\nclass G<T> {}\nclass C<U> {\n  void m() throws G<Missing> {}\n  void n() throws G<A.P, Missing> {}\n  void o() throws U.Missing<A.P> {}\n}\n",
        r#"----------
1. ERROR in T.java (at line 4)
	void m() throws G<Missing> {}
	                ^
Cannot use the parameterized type G<Missing> either in catch block or throws clause
----------
2. ERROR in T.java (at line 4)
	void m() throws G<Missing> {}
	                  ^^^^^^^
Missing cannot be resolved to a type
----------
3. ERROR in T.java (at line 5)
	void n() throws G<A.P, Missing> {}
	                ^
Incorrect number of arguments for type G<T>; it cannot be parameterized with arguments <A.P, Missing>
----------
4. ERROR in T.java (at line 5)
	void n() throws G<A.P, Missing> {}
	                  ^^^
The type A.P is not visible
----------
5. ERROR in T.java (at line 5)
	void n() throws G<A.P, Missing> {}
	                       ^^^^^^^
Missing cannot be resolved to a type
----------
6. ERROR in T.java (at line 6)
	void o() throws U.Missing<A.P> {}
	                ^^^^^^^^^
U.Missing cannot be resolved to a type
----------
7. ERROR in T.java (at line 6)
	void o() throws U.Missing<A.P> {}
	                          ^^^
The type A.P is not visible
----------
7 problems (7 errors)
"#,
    );
}

#[test]
fn throws_missing_qualified_arguments_stay_unrecovered_like_ecj() {
    ecj_exact(
        "class A { private static class P {} static class S {} static Object keep() { return P.class; } }\nclass G<T> {}\nclass C {\n  void m() throws G<A.S.Missing> {}\n  void n() throws G<java.util.List.Missing> {}\n  void o() throws G<A.Nope.Nope> {}\n  void p() throws G<java.lang.Nope> {}\n  void q() throws G<Nope.Inner> {}\n}\n",
        r#"----------
1. ERROR in T.java (at line 4)
	void m() throws G<A.S.Missing> {}
	                  ^^^^^^^^^^^
A.S.Missing cannot be resolved to a type
----------
2. ERROR in T.java (at line 5)
	void n() throws G<java.util.List.Missing> {}
	                  ^^^^^^^^^^^^^^^^^^^^^^
java.util.List.Missing cannot be resolved to a type
----------
3. ERROR in T.java (at line 6)
	void o() throws G<A.Nope.Nope> {}
	                  ^^^^^^
A.Nope cannot be resolved to a type
----------
4. ERROR in T.java (at line 7)
	void p() throws G<java.lang.Nope> {}
	                ^
Cannot use the parameterized type G<Nope> either in catch block or throws clause
----------
5. ERROR in T.java (at line 7)
	void p() throws G<java.lang.Nope> {}
	                  ^^^^^^^^^^^^^^
java.lang.Nope cannot be resolved to a type
----------
6. ERROR in T.java (at line 8)
	void q() throws G<Nope.Inner> {}
	                ^
Cannot use the parameterized type G<Inner> either in catch block or throws clause
----------
7. ERROR in T.java (at line 8)
	void q() throws G<Nope.Inner> {}
	                  ^^^^
Nope cannot be resolved to a type
----------
7 problems (7 errors)
"#,
    );
}

#[test]
fn throws_annotated_inaccessible_type_reads_like_ecj() {
    ecj_exact(
        "import java.lang.annotation.*;\n@Target(ElementType.TYPE_USE) @interface TA {}\nclass A { private static class P {} static Object keep() { return P.class; } }\nclass T1 { void m() throws @TA A.P {} }\n",
        r#"----------
1. ERROR in T.java (at line 4)
	class T1 { void m() throws @TA A.P {} }
	                           ^^^^^^^
No exception of type A.P can be thrown; an exception type must be a subclass of Throwable
----------
2. ERROR in T.java (at line 4)
	class T1 { void m() throws @TA A.P {} }
	                               ^^^
The type A.P is not visible
----------
2 problems (2 errors)
"#,
    );
}

#[test]
fn anonymous_generic_throwable_reads_like_ecj() {
    ecj_exact(
        "class A<T> { Object o = new Exception() {}; }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	class A<T> { Object o = new Exception() {}; }
	                            ^^^^^^^^^
The generic class new Exception(){} may not subclass java.lang.Throwable
----------
1 problem (1 error)
"#,
    );
    ecj_exact("class A<T> { static Object o = new Exception() {}; }\n", "");
}

#[test]
fn supertype_erroneous_type_arguments_read_like_javac() {
    javac_mode_exact(
        "class R3<T> implements String<T.Missing> {}\n",
        "T.java:1: error: interface expected here\nclass R3<T> implements String<T.Missing> {}\n                       ^\nT.java:1: error: cannot select from a type variable\nclass R3<T> implements String<T.Missing> {}\n                               ^\nT.java:1: error: type String does not take parameters\nclass R3<T> implements String<T.Missing> {}\n                             ^\n3 errors\n",
    );
    javac_mode_exact(
        "class R4<T> extends String<T.Missing> {}\n",
        "T.java:1: error: cannot inherit from final String\nclass R4<T> extends String<T.Missing> {}\n                    ^\nT.java:1: error: cannot select from a type variable\nclass R4<T> extends String<T.Missing> {}\n                            ^\nT.java:1: error: type String does not take parameters\nclass R4<T> extends String<T.Missing> {}\n                          ^\n3 errors\n",
    );
    javac_mode_exact(
        "class C5<T> {}\nclass R5<T> implements C5<T.Missing> {}\n",
        "T.java:2: error: interface expected here\nclass R5<T> implements C5<T.Missing> {}\n                       ^\nT.java:2: error: cannot select from a type variable\nclass R5<T> implements C5<T.Missing> {}\n                           ^\n2 errors\n",
    );
    javac_mode_exact(
        "final class F6 {}\nclass R6<T> extends F6<T.Missing> {}\n",
        "T.java:2: error: cannot inherit from final F6\nclass R6<T> extends F6<T.Missing> {}\n                    ^\nT.java:2: error: cannot select from a type variable\nclass R6<T> extends F6<T.Missing> {}\n                        ^\nT.java:2: error: type F6 does not take parameters\nclass R6<T> extends F6<T.Missing> {}\n                      ^\n3 errors\n",
    );
    javac_mode_exact(
        "class A<T> { Object o = new Exception() {}; }\n",
        "T.java:1: error: a generic class may not extend java.lang.Throwable\nclass A<T> { Object o = new Exception() {}; }\n                            ^\n1 error\n",
    );
}

#[test]
fn throws_inner_of_generic_outer_reads_like_javac() {
    javac_exact(
        "class A<T> {\n    class Inner extends Exception {}\n}\nclass T {\n    void m() throws A.Inner {}\n}\n",
        r#"T.java:2: error: a generic class may not extend `java.lang.Throwable`
    class Inner extends Exception {}
                        ^
1 error
"#,
    );
    javac_exact(
        "class A<T> {\n    class Inner {}\n}\nclass T {\n    void m() throws A.Inner {}\n}\n",
        r#"T.java:5: error: mismatched types: `A.Inner` cannot be converted to `Throwable`
    void m() throws A.Inner {}
                    ^
1 error
"#,
    );
    let expected = match jdk::latest().map(|jdk| jdk.feature) {
        Some(..25) => {
            r#"T.java:3: error: expected ';', found `<`
    void m() throws MyE<String> {}
                       ^
T.java:3: error: expected a type, found `{`
    void m() throws MyE<String> {}
                                ^
2 errors
"#
        }
        Some(25) => {
            r#"T.java:3: error: expected '{' or ';', found `<`
    void m() throws MyE<String> {}
                       ^
T.java:3: error: expected an expression, found `{`
    void m() throws MyE<String> {}
                                ^
T.java:4: error: unexpected end of file
}
 ^
3 errors
"#
        }
        _ => {
            r#"T.java:3: error: expected '{' or ';', found `<`
    void m() throws MyE<String> {}
                       ^
T.java:3: error: expected ';', found `{`
    void m() throws MyE<String> {}
                               ^
T.java:4: error: unexpected end of file
}
 ^
3 errors
"#
        }
    };
    javac_exact(
        "class MyE<E> {}\nclass T {\n    void m() throws MyE<String> {}\n}\n",
        expected,
    );
}

#[test]
fn nested_recovered_static_initializer_keeps_single_delete() {
    ecj_exact(
        "public class T { class U { void a() { static {} void b() {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { class U { void a() { static {} void b() {} }
	                                    ^
Syntax error, insert "}" to complete MethodBody
----------
2. ERROR in T.java (at line 1)
	public class T { class U { void a() { static {} void b() {} }
	                                              ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 1)
	public class T { class U { void a() { static {} void b() {} }
	                                                            ^
Syntax error, insert "}" to complete ClassBody
----------
3 problems (3 errors)
"#,
    );
}

#[test]
fn local_recovered_static_initializer_reports_method_body_only() {
    ecj_exact(
        "class X { public class T { void m() { class L { void a() { static {} } } } }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	class X { public class T { void m() { class L { void a() { static {} } } } }
	                                                         ^
Syntax error, insert "}" to complete MethodBody
----------
1 problem (1 error)
"#,
    );
}

#[test]
fn closed_method_static_initializer_keeps_legacy_single_delete() {
    ecj_exact(
        "public class T { void a() { static {} } }",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() { static {} } }
	                            ^^^^^^
Syntax error, insert "enum Identifier" to complete EnumHeader
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "public class T { void a() { static { int x = 1; } } }",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() { static { int x = 1; } } }
	                            ^^^^^^
Syntax error, insert "enum Identifier" to complete EnumHeaderName
----------
2. ERROR in T.java (at line 1)
	public class T { void a() { static { int x = 1; } } }
	                            ^^^^^^
Syntax error, insert "EnumBody" to complete BlockStatements
----------
2 problems (2 errors)
"#,
    );
}

#[test]
fn missing_class_body_brace_reads_like_ecj() {
    ecj_exact(
        "public class T { void m() {}\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void m() {}
	                           ^
Syntax error, insert "}" to complete ClassBody
----------
1 problem (1 error)
"#,
    );
}

#[test]
fn missing_method_and_class_body_braces_read_like_ecj() {
    ecj_exact(
        "public class T { void a() { int x = 1;\n",
        r#"----------
1. ERROR in T.java (at line 1)
	public class T { void a() { int x = 1;
	               ^
Syntax error, insert "}" to complete ClassBody
----------
2. ERROR in T.java (at line 1)
	public class T { void a() { int x = 1;
	                                     ^
Syntax error, insert "}" to complete MethodBody
----------
2 problems (2 errors)
"#,
    );
}

#[test]
fn deep_hierarchies_read_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let mut source = String::from("abstract class D0 { abstract void m(); }\n");
    for i in 1..70 {
        source.push_str(&format!("abstract class D{i} extends D{} {{ }}\n", i - 1));
    }
    source.push_str("class D70 extends D69 { }\n");
    std::fs::write(work.path().join("D70.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args([
            "--mode=ecj",
            "--release",
            "21",
            "-proceedOnError",
            "-d",
            "none",
            "D70.java",
        ])
        .output()
        .unwrap();
    let text = decode(&output.stdout) + &decode(&output.stderr);
    assert!(
        text.contains("The type D70 must implement the inherited abstract method D0.m()"),
        "{text}"
    );
}

#[test]
fn ecj_mode_reads_class_files_newer_than_the_jdk() {
    let Some(jdk) = jdk::discover().into_iter().find(|jdk| jdk.feature >= 9) else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/errors/class-file-version-newer/lib/pb/V.class");
    let mut bytes = std::fs::read(fixture).unwrap();
    let major = (44 + jdk.feature + 2) as u16;
    bytes[6..8].copy_from_slice(&major.to_be_bytes());
    let work = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(work.path().join("lib/pb")).unwrap();
    std::fs::write(work.path().join("lib/pb/V.class"), bytes).unwrap();
    std::fs::write(
        work.path().join("T.java"),
        "class T {\n    int a = pb.V.f();\n}\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .args(["--mode=ecj", "-cp", "lib", "-d", "none", "T.java"])
        .output()
        .unwrap();
    let stderr = decode(&output.stderr);
    let stdout = decode(&output.stdout);
    assert!(output.status.success(), "{stdout}{stderr}");
    assert!(
        !stdout.contains("version") && !stderr.contains("version"),
        "{stdout}{stderr}"
    );
}

#[test]
fn ecj_default_classpath_comes_from_the_environment() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(work.path().join("libsrc/dep")).unwrap();
    std::fs::write(
        work.path().join("libsrc/dep/Dep.java"),
        "package dep;\npublic class Dep {\n    public static int value() { return 1; }\n}\n",
    )
    .unwrap();
    let javac = jdk
        .home
        .join("bin")
        .join(if cfg!(windows) { "javac.exe" } else { "javac" });
    let compiled = Command::new(&javac)
        .current_dir(work.path())
        .args(["-d", "lib", "libsrc/dep/Dep.java"])
        .output()
        .unwrap();
    assert!(compiled.status.success(), "{}", decode(&compiled.stderr));
    std::fs::write(
        work.path().join("T.java"),
        "class T {\n    int a = dep.Dep.value();\n}\n",
    )
    .unwrap();
    let run = |classpath: Option<&str>| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        command
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args(["--mode=ecj", "-d", "none", "T.java"]);
        match classpath {
            Some(classpath) => {
                command.env("CLASSPATH", classpath);
            }
            None => {
                command.env_remove("CLASSPATH");
            }
        }
        command.output().unwrap()
    };
    let output = run(Some("lib"));
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert!(output.status.success(), "{text}");
    assert!(!text.contains("cannot be resolved"), "{text}");
    assert!(!text.contains("no classpath defined"), "{text}");
    let output = run(None);
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert!(!output.status.success(), "{text}");
    assert!(
        text.contains("no classpath defined, using default directory instead"),
        "{text}"
    );
    assert!(text.contains("cannot be resolved"), "{text}");
}

#[test]
fn ecj_mode_accepts_module_path_at_the_default_level() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::create_dir_all(root.join("libsrc/lib")).unwrap();
    std::fs::create_dir_all(root.join("libsrc/hidden")).unwrap();
    std::fs::create_dir_all(root.join("src/m/p")).unwrap();
    std::fs::write(
        root.join("libsrc/module-info.java"),
        "module lib { exports lib; }\n",
    )
    .unwrap();
    std::fs::write(
        root.join("libsrc/lib/Api.java"),
        "package lib;\npublic class Api {}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("libsrc/hidden/Hidden.java"),
        "package hidden;\npublic class Hidden {}\n",
    )
    .unwrap();
    let compiled = Command::new(jdk.javac())
        .current_dir(root)
        .args([
            "-d",
            "mods/lib",
            "libsrc/module-info.java",
            "libsrc/lib/Api.java",
            "libsrc/hidden/Hidden.java",
        ])
        .output()
        .unwrap();
    assert!(compiled.status.success(), "{}", decode(&compiled.stderr));
    std::fs::write(root.join("Plain.java"), "public class Plain {}\n").unwrap();
    let plain = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root)
        .env("JAVA_HOME", &jdk.home)
        .env_remove("CLASSPATH")
        .args([
            "--mode=ecj",
            "--module-path",
            "mods",
            "-d",
            "out",
            "Plain.java",
        ])
        .output()
        .unwrap();
    let text = decode(&plain.stderr) + &decode(&plain.stdout);
    assert!(plain.status.success(), "{text}");
    assert!(root.join("out/Plain.class").is_file(), "{text}");
    std::fs::write(root.join("Main.java"), "public class Main { lib.Api a; }\n").unwrap();
    for args in [
        &["--mode=ecj"][..],
        &["--mode=ecj", "--release", "8"][..],
        &["--mode=ecj", "--release", "21"][..],
        &["--mode=ecj", "-source", "17", "-target", "17"][..],
    ] {
        std::fs::remove_dir_all(root.join("out")).ok();
        let unnamed = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(root)
            .env("JAVA_HOME", &jdk.home)
            .env_remove("CLASSPATH")
            .args(args)
            .args(["--module-path", "mods", "-d", "out", "Main.java"])
            .output()
            .unwrap();
        let text = decode(&unnamed.stderr) + &decode(&unnamed.stdout);
        assert!(unnamed.status.success(), "{text}");
        assert!(!text.contains("cannot be resolved"), "{text}");
        assert!(!text.contains("is not accessible"), "{text}");
        assert!(root.join("out/Main.class").is_file(), "{text}");
    }
    std::fs::write(
        root.join("Main.java"),
        "public class Main { hidden.Hidden h; }\n",
    )
    .unwrap();
    std::fs::remove_dir_all(root.join("out")).ok();
    let hidden = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root)
        .env("JAVA_HOME", &jdk.home)
        .env_remove("CLASSPATH")
        .args(["--mode=ecj", "--release", "21"])
        .args(["--module-path", "mods", "-d", "out", "Main.java"])
        .output()
        .unwrap();
    let text = decode(&hidden.stderr) + &decode(&hidden.stdout);
    assert!(!hidden.status.success(), "{text}");
    assert!(
        text.contains("hidden cannot be resolved to a type"),
        "{text}"
    );
    assert!(
        !text.contains("The package hidden is not accessible"),
        "{text}"
    );
    assert!(!root.join("out/Main.class").is_file(), "{text}");
    std::fs::write(root.join("Main.java"), "public class Main { lib.Api a; }\n").unwrap();
    std::fs::remove_dir_all(root.join("out")).ok();
    let javac_mode = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root)
        .env("JAVA_HOME", &jdk.home)
        .env_remove("CLASSPATH")
        .args(["--release", "21"])
        .args(["--module-path", "mods", "-d", "out", "Main.java"])
        .output()
        .unwrap();
    let text = decode(&javac_mode.stderr) + &decode(&javac_mode.stdout);
    assert!(!javac_mode.status.success(), "{text}");
    assert!(text.contains("is not visible"), "{text}");
    assert!(!root.join("out/Main.class").is_file(), "{text}");
    std::fs::write(
        root.join("src/m/module-info.java"),
        "module m { requires lib; }\n",
    )
    .unwrap();
    std::fs::write(
        root.join("src/m/p/Main.java"),
        "package p;\npublic class Main { lib.Api a; }\n",
    )
    .unwrap();
    let named = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root)
        .env("JAVA_HOME", &jdk.home)
        .env_remove("CLASSPATH")
        .args([
            "--mode=ecj",
            "--release",
            "21",
            "--module-path",
            "mods",
            "-d",
            "out",
            "src/m/module-info.java",
            "src/m/p/Main.java",
        ])
        .output()
        .unwrap();
    let text = decode(&named.stderr) + &decode(&named.stdout);
    assert!(named.status.success(), "{text}");
    assert!(root.join("out/module-info.class").is_file(), "{text}");
    assert!(root.join("out/p/Main.class").is_file(), "{text}");
    let lowered = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root)
        .env("JAVA_HOME", &jdk.home)
        .env_remove("CLASSPATH")
        .args([
            "--mode=ecj",
            "-source",
            "17",
            "-target",
            "11",
            "-d",
            "out-lowered",
            "Plain.java",
        ])
        .output()
        .unwrap();
    let text = decode(&lowered.stderr) + &decode(&lowered.stdout);
    assert!(lowered.status.success(), "{text}");
    assert!(!text.contains("incompatible"), "{text}");
    let class = std::fs::read(root.join("out-lowered/Plain.class")).unwrap();
    assert_eq!(u16::from_be_bytes([class[6], class[7]]), 55);
}

#[test]
fn ecj_non_exported_package_forms_read_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "libsrc/module-info.java",
        "module a { exports p to d; exports r.t to d; }\n",
    );
    write(
        "libsrc/p/A.java",
        "package p;\npublic class A { public static class Inner {} public static int x; public static int m() { return 1; } }\n",
    );
    write(
        "libsrc/q/Q.java",
        "package q;\npublic class Q { public static int x; }\n",
    );
    write(
        "libsrc/r/s/S.java",
        "package r.s;\npublic class S { public static int x; }\n",
    );
    write(
        "libsrc/r/t/T.java",
        "package r.t;\npublic class T { public static int x; }\n",
    );
    let compiled = Command::new(jdk.javac())
        .current_dir(root)
        .args([
            "-d",
            "mods/a",
            "libsrc/module-info.java",
            "libsrc/p/A.java",
            "libsrc/q/Q.java",
            "libsrc/r/s/S.java",
            "libsrc/r/t/T.java",
        ])
        .output()
        .unwrap();
    assert!(compiled.status.success(), "{}", decode(&compiled.stderr));
    let run = |files: &[&str], args: &[&str]| -> (std::process::ExitStatus, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(root)
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args(args)
            .args(["-d", "none"])
            .args(files)
            .output()
            .unwrap();
        (
            output.status,
            normalize_paths(decode(&output.stdout) + &decode(&output.stderr), root),
        )
    };
    let ecj = |files: &[&str], extra: &[&str]| {
        let mut args = vec!["--mode=ecj", "--release", "21", "--module-path", "mods"];
        args.extend(extra.iter().copied());
        run(files, &args)
    };
    let expected = |lines: &[&str]| -> String {
        let mut text = lines.join("\n");
        text.push('\n');
        text
    };
    let unnamed = |source: &str| {
        write("Main.java", source);
        ecj(&["Main.java"], &[])
    };
    let (status, text) = unnamed("public class Main { q.Q q; }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\tpublic class Main { q.Q q; }",
            "\t                    ^",
            "q cannot be resolved to a type",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let (status, text) = unnamed("import q.Q;\npublic class Main { Q q; }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\timport q.Q;",
            "\t       ^",
            "The import q cannot be resolved",
            "----------",
            "2. ERROR in Main.java (at line 2)",
            "\tpublic class Main { Q q; }",
            "\t                    ^",
            "Q cannot be resolved to a type",
            "----------",
            "2 problems (2 errors)",
        ])
    );
    let (status, text) = unnamed("import q.*;\npublic class Main { Q q; }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\timport q.*;",
            "\t       ^",
            "The import q cannot be resolved",
            "----------",
            "2. ERROR in Main.java (at line 2)",
            "\tpublic class Main { Q q; }",
            "\t                    ^",
            "Q cannot be resolved to a type",
            "----------",
            "2 problems (2 errors)",
        ])
    );
    let (status, text) = unnamed("public class Main { p.A a; }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\tpublic class Main { p.A a; }",
            "\t                    ^^^",
            "The type p.A is not accessible",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let (status, text) = unnamed("import p.A;\npublic class Main { A a; }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\timport p.A;",
            "\t       ^^^",
            "The type p.A is not accessible",
            "----------",
            "2. ERROR in Main.java (at line 2)",
            "\tpublic class Main { A a; }",
            "\t                    ^",
            "A cannot be resolved to a type",
            "----------",
            "2 problems (2 errors)",
        ])
    );
    let (status, text) = unnamed("import p.*;\npublic class Main { A a; }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\timport p.*;",
            "\t       ^",
            "The package p is not accessible",
            "----------",
            "2. ERROR in Main.java (at line 2)",
            "\tpublic class Main { A a; }",
            "\t                    ^",
            "A cannot be resolved to a type",
            "----------",
            "2 problems (2 errors)",
        ])
    );
    let (status, text) = unnamed("public class Main { Object o = new p.A(); }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\tpublic class Main { Object o = new p.A(); }",
            "\t                                   ^^^",
            "The type p.A is not accessible",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let (status, text) = unnamed("public class Main { int x = p.A.x; }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\tpublic class Main { int x = p.A.x; }",
            "\t                            ^^^^^",
            "The type p.A.x is not accessible",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let (status, text) = unnamed("public class Main { int x = q.Q.x; }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\tpublic class Main { int x = q.Q.x; }",
            "\t                            ^^^^^",
            "The type q.Q.x is not accessible",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let (status, text) = unnamed("public class Main { r.s.S s; }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\tpublic class Main { r.s.S s; }",
            "\t                    ^^^",
            "r.s cannot be resolved to a type",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let (status, text) = unnamed("public class Main { r.t.T t; }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\tpublic class Main { r.t.T t; }",
            "\t                    ^^^^^",
            "The type r.t.T is not accessible",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let (status, text) = unnamed("public class Main { p.A.Inner a; }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\tpublic class Main { p.A.Inner a; }",
            "\t                    ^^^",
            "The type p.A is not accessible",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let (status, text) = unnamed("public class Main { int x = (p.A).x; }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\tpublic class Main { int x = (p.A).x; }",
            "\t                            ^^^^^",
            "The type p.A is not accessible",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let (status, text) = unnamed("public class Main { int x = (p.A.x); }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\tpublic class Main { int x = (p.A.x); }",
            "\t                            ^^^^^^^",
            "The type p.A.x is not accessible",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let (status, text) = unnamed("public class Main { int x = ((p.A.x)); }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\tpublic class Main { int x = ((p.A.x)); }",
            "\t                            ^^^^^^^^^",
            "The type p.A.x is not accessible",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let (status, text) = unnamed("public class Main { int x = (p.A).m(); }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\tpublic class Main { int x = (p.A).m(); }",
            "\t                            ^^^^^",
            "The type p.A is not accessible",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let (status, text) = unnamed("public class Main { int x = ((p.A).x); }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\tpublic class Main { int x = ((p.A).x); }",
            "\t                             ^^^^^",
            "The type p.A is not accessible",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let (status, text) = unnamed("public class Main { int x = (p.A).x.y; }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\tpublic class Main { int x = (p.A).x.y; }",
            "\t                            ^^^^^",
            "The type p.A is not accessible",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let (status, text) = unnamed("public class Main { int x = (r.s.S).x; }\n");
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Main.java (at line 1)",
            "\tpublic class Main { int x = (r.s.S).x; }",
            "\t                            ^^^^",
            "r.s cannot be resolved to a variable",
            "----------",
            "1 problem (1 error)",
        ])
    );
    write(
        "d/Main.java",
        "package d;\npublic class Main { int x = (p.A).x; }\n",
    );
    write("d/module-info.java", "module d { requires a; }\n");
    let (status, text) = ecj(&["d/module-info.java", "d/Main.java"], &[]);
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in d/Main.java (at line 2)",
            "\tpublic class Main { int x = (p.A).x; }",
            "\t                            ^^^^",
            "p.A cannot be resolved to a variable",
            "----------",
            "1 problem (1 error)",
        ])
    );
    write("d/Main.java", "package d;\npublic class Main { q.Q q; }\n");
    write("d/module-info.java", "module d { requires a; }\n");
    let (status, text) = ecj(&["d/module-info.java", "d/Main.java"], &[]);
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in d/Main.java (at line 2)",
            "\tpublic class Main { q.Q q; }",
            "\t                    ^^^",
            "The type q.Q is not accessible",
            "----------",
            "1 problem (1 error)",
        ])
    );
    write("d/Main.java", "package d;\npublic class Main { p.A a; }\n");
    let (status, text) = ecj(&["d/module-info.java", "d/Main.java"], &[]);
    assert!(status.success(), "{text}");
    assert_eq!(text, "");
    write("e/Main.java", "package e;\npublic class Main { p.A a; }\n");
    write("e/module-info.java", "module e { }\n");
    let (status, text) = ecj(&["e/module-info.java", "e/Main.java"], &[]);
    assert_eq!(exit_code(&status), Some(255), "{text}");
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in e/Main.java (at line 2)",
            "\tpublic class Main { p.A a; }",
            "\t                    ^^^",
            "The type p.A is not accessible",
            "----------",
            "1 problem (1 error)",
        ])
    );
    write("Main.java", "public class Main { p.A a; }\n");
    let (status, text) = ecj(&["Main.java"], &["--add-exports", "a/p=ALL-UNNAMED"]);
    assert!(status.success(), "{text}");
    assert_eq!(text, "");
    write("Main.java", "public class Main { q.Q q; }\n");
    let (status, text) = ecj(&["Main.java"], &["--add-exports", "a/q=ALL-UNNAMED"]);
    assert!(status.success(), "{text}");
    assert_eq!(text, "");
    let (status, text) = run(
        &["Main.java"],
        &["--release", "21", "--module-path", "mods"],
    );
    assert!(!status.success(), "{text}");
    assert_eq!(
        text,
        expected(&[
            "Main.java:1: error: package `q` is not visible: it is declared in module `a`, which is not in the module graph",
            "public class Main { q.Q q; }",
            "                    ^",
            "1 error",
        ])
    );
}

#[test]
fn ecj_module_info_below_source_9_is_a_syntax_error_and_other_units_compile() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::write(root.join("Plain.java"), "public class Plain {}\n").unwrap();
    let run = |module_info: &str, args: &[&str]| {
        std::fs::write(root.join("module-info.java"), module_info).unwrap();
        std::fs::remove_dir_all(root.join("out")).ok();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(root)
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args(args)
            .args(["-d", "out", "module-info.java", "Plain.java"])
            .output()
            .unwrap();
        let text = decode(&output.stderr) + &decode(&output.stdout);
        (output, text)
    };
    for args in [&["--mode=ecj"][..], &["--mode=ecj", "-source", "8"][..]] {
        let (output, text) = run("module m {}\n", args);
        assert!(!output.status.success(), "{text}");
        assert_eq!(exit_code(&output.status), Some(255), "{text}");
        assert!(
            text.contains("Syntax error on token \"module\", class expected"),
            "{text}"
        );
        assert!(text.contains("1 problem (1 error)"), "{text}");
        assert!(root.join("out/Plain.class").is_file(), "{text}");
        assert!(!root.join("out/module-info.class").exists(), "{text}");
    }
    let (output, text) = run("open module m {}\n", &["--mode=ecj", "-source", "8"]);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert!(
        text.contains("Syntax error on token \"m\", = expected"),
        "{text}"
    );
    assert!(
        text.contains("Syntax error, insert \";\" to complete CompilationUnit"),
        "{text}"
    );
    assert!(root.join("out/Plain.class").is_file(), "{text}");
    assert!(!root.join("out/module-info.class").exists(), "{text}");
    let (output, text) = run("module m { requires lib; }\n", &["--mode=ecj"]);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert!(
        text.contains("Syntax error on token \"module\", class expected"),
        "{text}"
    );
    assert!(text.contains("1 problem (1 error)"), "{text}");
    assert!(root.join("out/Plain.class").is_file(), "{text}");
    let (output, text) = run(
        "open module m { requires lib; }\n",
        &["--mode=ecj", "-source", "8"],
    );
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert!(
        text.contains("Syntax error on token \"m\", = expected"),
        "{text}"
    );
    assert!(
        text.contains("Syntax error on token(s), misplaced construct(s)"),
        "{text}"
    );
    assert!(
        text.contains("Syntax error on token \"}\", delete this token"),
        "{text}"
    );
    assert!(text.contains("3 problems (3 errors)"), "{text}");
    assert!(root.join("out/Plain.class").is_file(), "{text}");
    assert!(!root.join("out/module-info.class").exists(), "{text}");
    let (output, text) = run(
        "open module m { requires a; exports p; }\n",
        &["--mode=ecj"],
    );
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert!(
        text.contains("Syntax error on token \"a\", } expected"),
        "{text}"
    );
    assert!(text.contains("3 problems (3 errors)"), "{text}");
    let (output, text) = run("module\n", &["--mode=ecj", "-source", "8"]);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert!(
        text.contains("Syntax error, insert \"Identifier (\" to complete MethodHeaderName"),
        "{text}"
    );
    assert!(
        text.contains("Syntax error, insert \")\" to complete MethodDeclaration"),
        "{text}"
    );
    assert!(
        text.contains("Syntax error, insert \";\" to complete CompilationUnit"),
        "{text}"
    );
    assert!(text.contains("3 problems (3 errors)"), "{text}");
    assert!(root.join("out/Plain.class").is_file(), "{text}");
    let (output, text) = run("module {}\n", &["--mode=ecj"]);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert!(text.contains("2 problems (2 errors)"), "{text}");
    let (output, text) = run("module m\n", &["--mode=ecj"]);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert!(
        text.contains("Syntax error, insert \";\" to complete CompilationUnit"),
        "{text}"
    );
    assert!(text.contains("1 problem (1 error)"), "{text}");
    let (output, text) = run("open module m\n", &["--mode=ecj"]);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert!(
        text.contains("Syntax error on token \"m\", ; expected"),
        "{text}"
    );
    assert!(text.contains("1 problem (1 error)"), "{text}");
    let (output, text) = run(
        "module a.b { requires lib; }\n",
        &["--mode=ecj", "-source", "8"],
    );
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert!(
        text.contains("Syntax error on token(s), misplaced construct(s)"),
        "{text}"
    );
    assert!(
        text.contains("Syntax error, insert \"Identifier (\" to complete MethodHeaderName"),
        "{text}"
    );
    assert!(text.contains("3 problems (3 errors)"), "{text}");
    assert!(root.join("out/Plain.class").is_file(), "{text}");
    let (output, text) = run(
        "module m {}\n",
        &["--mode=javac", "-source", "8", "-target", "8"],
    );
    assert!(!output.status.success(), "{text}");
    assert!(
        text.contains("module-info.java:1: error: modules are not supported in -source 8"),
        "{text}"
    );
    assert!(!root.join("out/module-info.class").exists(), "{text}");
}

#[test]
fn ecj_missing_variable_initializer_reports_the_equals_token() {
    let expected = "Syntax error on token \"=\", VariableInitializer expected after this token";
    let cases: [(&str, usize); 3] = [
        ("public class T { int a = ; int b = ; }\n", 2),
        ("public class T { void a() { int x = ; int y = ; } }\n", 2),
        (
            "public class T { void a() { for (int i = ; i < 3; i++) {} } }\n",
            1,
        ),
    ];
    for (source, count) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, vec![expected; count], "{source}");
    }
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = "public class T { void a() { int x = ; } }\n";
    std::fs::write(work.path().join("T.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--mode=ecj", "--release", "21", "-d", "none", "T.java"])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    let caret = format!("\t{}^\n{expected}", " ".repeat(source.find('=').unwrap()));
    assert!(text.contains(&caret), "{text}");
    assert!(text.contains("1 problem (1 error)"), "{text}");
}

#[test]
fn ecj_broken_array_initializers_report_a_single_syntax_error() {
    let delete_comma = "Syntax error on token \",\", delete this token";
    let delete_two = "Syntax error on token \"2\", delete this token";
    let cases: [(&str, Vec<&str>); 16] = [
        ("class T { int[] a = {1, , 2}; }\n", vec![delete_comma]),
        (
            "class T { void m() { int[] a = {1,,2}; } }\n",
            vec![delete_comma],
        ),
        (
            "class T { int[] m() { return new int[] {1,,2}; } }\n",
            vec![delete_comma],
        ),
        (
            "class T { void m() { int[] a = new int[] {1,,2}; } }\n",
            vec![delete_comma],
        ),
        ("class T { int[] a = {1 2}; }\n", vec![delete_two]),
        (
            "class T { void m() { int[] a = {1 2,3}; } }\n",
            vec![delete_two],
        ),
        ("class T { int[] a = {,}; }\n", vec![]),
        ("class T { int[] a = {1,}; }\n", vec![]),
        ("class T { int[] a = {1,2}; }\n", vec![]),
        (
            "class T { int[][] a = {{1,,2},{3}}; }\n",
            vec![delete_comma],
        ),
        (
            "class T { int[][] a = {{1,2} {3}}; }\n",
            vec!["Syntax error on token \"}\", , expected after this token"],
        ),
        (
            "class T { int[] a = {1,,2,,3}; }\n",
            vec![delete_comma, delete_comma],
        ),
        (
            "class T { int[] a = {1,,,2}; }\n",
            vec!["Syntax error on token \",\", invalid VariableInitializer"],
        ),
        ("class T { int[] a = {,,}; }\n", vec![delete_comma]),
        (
            "class T { int[] a = {,1}; }\n",
            vec!["Syntax error on token \"1\", delete this token"],
        ),
        (
            "class T { int[] a={1,2; }\n",
            vec!["Syntax error, insert \"}\" to complete ArrayInitializer"],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let carets: [(&str, usize, &str); 3] = [
        (
            "class T { void m() { int[] a = {1, , 2}; } }\n",
            "class T { void m() { int[] a = {1, , 2}; } }\n"
                .find(", ,")
                .unwrap()
                + 2,
            delete_comma,
        ),
        (
            "class T { int[] a = {1 2}; }\n",
            "class T { int[] a = {1 2}; }\n".find(" 2").unwrap() + 1,
            delete_two,
        ),
        (
            "class T { int[][] a = {{1,2} {3}}; }\n",
            "class T { int[][] a = {{1,2} {3}}; }\n"
                .find("} {")
                .unwrap(),
            "Syntax error on token \"}\", , expected after this token",
        ),
    ];
    for (source, at, expected) in carets {
        let work = tempfile::tempdir().unwrap();
        std::fs::write(work.path().join("T.java"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args(["--mode=ecj", "--release", "21", "-d", "none", "T.java"])
            .output()
            .unwrap();
        let text = decode(&output.stderr) + &decode(&output.stdout);
        let caret = format!("\t{}^\n{expected}", " ".repeat(at));
        assert!(text.contains(&caret), "{text}");
        assert!(text.contains("1 problem (1 error)"), "{text}");
    }
}

#[test]
fn ecj_missing_semicolons_report_insert_or_expected_after_previous_token() {
    let class_body = "Syntax error, insert \";\" to complete ClassBodyDeclarations";
    let field = "Syntax error, insert \";\" to complete FieldDeclaration";
    let block = "Syntax error, insert \";\" to complete BlockStatements";
    let local = "Syntax error, insert \";\" to complete LocalVariableDeclarationStatement";
    let cases: [(&str, Vec<&str>); 10] = [
        (
            "public class T { int a int b int c; }\n",
            vec![class_body, field],
        ),
        ("public class T { int z; int a int b; }\n", vec![field]),
        ("public interface T { int a int b; }\n", vec![field]),
        (
            "enum E { A; int a int b int c; }\n",
            vec![class_body, field],
        ),
        (
            "public class T { void m() { int a int b int c; } }\n",
            vec![block, local],
        ),
        (
            "public class T { 3; int a int b; }\n",
            vec!["Syntax error on token \"3\", delete this token", field],
        ),
        (
            "public class T { void m() { 3; int a int b; } }\n",
            vec![
                "Syntax error, insert \"AssignmentOperator Expression\" to complete Expression",
                local,
            ],
        ),
        (
            "enum E { A; 3; int a int b; }\n",
            vec!["Syntax error on token \"3\", delete this token", field],
        ),
        (
            "import java.util.List\npublic class T { }\n",
            vec!["Syntax error on token \"List\", ; expected after this token"],
        ),
        (
            "package p\npublic class T { }\n",
            vec!["Syntax error on token \"p\", ; expected after this token"],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let run = |source: &str, ecj: bool| {
        let work = tempfile::tempdir().unwrap();
        std::fs::write(work.path().join("T.java"), source).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        command
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .arg("--release")
            .arg("21");
        if ecj {
            command.arg("--mode=ecj");
        }
        let output = command.args(["-d", "none", "T.java"]).output().unwrap();
        decode(&output.stderr) + &decode(&output.stdout)
    };
    let field_source = "public class T { int a int b; }\n";
    let text = run(field_source, true);
    let caret = format!(
        "\t{}^\n{class_body}",
        " ".repeat(field_source.find(" a ").unwrap() + 1)
    );
    assert!(text.contains(&caret), "{text}");
    assert!(text.contains("1 problem (1 error)"), "{text}");
    let import_source = "import java.util.List\npublic class T { }\n";
    let text = run(import_source, true);
    let caret = format!(
        "\t{}^^^^\nSyntax error on token \"List\", ; expected after this token",
        " ".repeat(import_source.find("List").unwrap())
    );
    assert!(text.contains(&caret), "{text}");
    assert!(text.contains("1 problem (1 error)"), "{text}");
    let text = run(field_source, false);
    assert!(text.contains("expected ';', found `int`"), "{text}");
}

#[test]
fn ecj_missing_close_paren_in_ctor_or_method_header_reports_insert() {
    let ctor = "Syntax error, insert \")\" to complete ConstructorDeclaration";
    let method = "Syntax error, insert \")\" to complete MethodDeclaration";
    let declarator =
        "Syntax error, insert \"... VariableDeclaratorId\" to complete SingleVariableDeclarator";
    let paren_x = "Syntax error on token \"x\", ) expected after this token";
    let paren_open = "Syntax error on token \"(\", ) expected after this token";
    let throw_expected = "Syntax error on token \"throws\", throw expected";
    let invalid_paren = "Syntax error on token \",\", invalid )";
    let byte_expected = "Syntax error on token \"throws\", byte expected";
    let lt_expected = "Syntax error on token \"throws\", < expected";
    let semi_expected_brace = "Syntax error on token \"{\", ; expected";
    let semi_expected_comma = "Syntax error on token \",\", ; expected";
    let delete_comma = "Syntax error on token \",\", delete this token";
    let insert_typearg = "Syntax error, insert \", TypeArgument1\" to complete TypeArgumentList1";
    let insert_super = "Syntax error, insert \"super ( ) ;\" to complete BlockStatements";
    let insert_gt = "Syntax error, insert \">\" to complete ReferenceType1";
    let cases: [(&str, Vec<&str>); 23] = [
        ("public class T { T( { } void m() {} }\n", vec![ctor]),
        ("public class T { T(int x { } void m() {} }\n", vec![ctor]),
        ("public class T { T( ; void m() {} }\n", vec![ctor]),
        (
            "public class T { T(int { } void m() {} }\n",
            vec![declarator, ctor],
        ),
        ("public class T { void m( { } void n() {} }\n", vec![method]),
        (
            "public class T { void m(int x { } void n() {} }\n",
            vec![method],
        ),
        (
            "public class T { T( throws E { } void m() {} }\n",
            vec![paren_open],
        ),
        (
            "public class T { T(int x throws E { } void m() {} }\n",
            vec![paren_x],
        ),
        (
            "public class T { void m(int x throws E { } void n() {} }\n",
            vec![paren_x],
        ),
        (
            "public class T { void m(int x throws E, F { } void n() {} }\n",
            vec![paren_x],
        ),
        (
            "public class T { T(int x throws E; void m() {} }\n",
            vec![paren_x, throw_expected],
        ),
        (
            "public class T { T( throws E; void m() {} }\n",
            vec![paren_open, throw_expected],
        ),
        (
            "public class T { T(int x, { } void m() {} }\n",
            vec![invalid_paren],
        ),
        (
            "public class T { void m(int x, { } void n() {} }\n",
            vec![invalid_paren],
        ),
        (
            "public class T { T(int x, throws E { } void m() {} }\n",
            vec![invalid_paren],
        ),
        (
            "public class T { T(int x throws E, F { } void m() {} }\n",
            vec![paren_x, byte_expected, semi_expected_brace],
        ),
        (
            "public class T { T(int x throws E, F; void m() {} }\n",
            vec![paren_x, byte_expected],
        ),
        (
            "public class T { T( throws E, F { } void m() {} }\n",
            vec![paren_open, byte_expected, semi_expected_brace],
        ),
        (
            "public class T { T(int x throws java.io.IOException, F { } void m() {} }\n",
            vec![
                paren_x,
                lt_expected,
                delete_comma,
                insert_typearg,
                insert_super,
            ],
        ),
        (
            "public class T { T(int x throws E<String>, F { } void m() {} }\n",
            vec![
                paren_x,
                lt_expected,
                delete_comma,
                insert_typearg,
                insert_super,
            ],
        ),
        (
            "public class T { T(int x throws java.io.IOException, F; void m() {} }\n",
            vec![paren_x, lt_expected, insert_gt, insert_super],
        ),
        (
            "public class T { T(int x, ; void m() {} }\n",
            vec![invalid_paren, semi_expected_comma],
        ),
        (
            "public class T { void m(int x, ; void n() {} }\n",
            vec![invalid_paren],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = "public class T { T( { } void m() {} }\n";
    std::fs::write(work.path().join("T.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--mode=ecj", "--release", "21", "-d", "none", "T.java"])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    let caret = format!("\t{}^\n{ctor}", " ".repeat(source.find('(').unwrap()));
    assert!(text.contains(&caret), "{text}");
    assert!(text.contains("1 problem (1 error)"), "{text}");
    let source = "public class T { T(int x, { } void m() {} }\n";
    std::fs::write(work.path().join("T.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--mode=ecj", "--release", "21", "-d", "none", "T.java"])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    let caret = format!(
        "\t{}^\n{invalid_paren}",
        " ".repeat(source.find(", {").unwrap())
    );
    assert!(text.contains(&caret), "{text}");
    assert!(text.contains("1 problem (1 error)"), "{text}");
}

#[test]
fn ecj_broken_generic_type_in_field_or_local_reports_insertions() {
    let gt = "Syntax error, insert \">\" to complete ReferenceType1";
    let header = "Syntax error, insert \"Identifier (\" to complete MethodHeaderName";
    let method = "Syntax error, insert \")\" to complete MethodDeclaration";
    let locals =
        "Syntax error, insert \"VariableDeclarators\" to complete LocalVariableDeclaration";
    let init = "Syntax error on token \"=\", VariableInitializer expected after this token";
    let cases: [(&str, Vec<&str>); 3] = [
        (
            "public class T { java.util.List< l; int b = ; }\n",
            vec![gt, header, method, init],
        ),
        ("public class T { List< l; }\n", vec![gt, header, method]),
        (
            "public class T { void m() { List< x; int y = ; } }\n",
            vec![gt, locals, init],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = "public class T { List< l; }\n";
    std::fs::write(work.path().join("T.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--mode=ecj", "--release", "21", "-d", "none", "T.java"])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    let at = source.find("< l").unwrap() + 2;
    let caret = format!("\t{}^\n{gt}", " ".repeat(at));
    assert!(text.contains(&caret), "{text}");
    assert!(text.contains("3 problems (3 errors)"), "{text}");
}

#[test]
fn ecj_broken_annotation_paren_reports_insertions() {
    let dot_class = "Syntax error, insert \". class\" to complete Expression";
    let paren = "Syntax error, insert \")\" to complete Modifiers";
    let cases: [(&str, Vec<&str>); 2] = [
        (
            "public class T { @Override( void a() {} void b() {} }\n",
            vec![dot_class, paren],
        ),
        (
            "public class T { @Override( int a() { return 1; } void b() {} }\n",
            vec![dot_class, paren],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        for message in expected {
            assert!(lines.iter().any(|l| l == message), "{source}: {lines:?}");
        }
        assert_eq!(lines.len(), 3, "{source}: {lines:?}");
    }
    let Some(lines) = ecj_problems(
        &[(
            "T.java",
            "public class T { @Override( int f; void m() {} }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert!(lines.iter().any(|l| l == paren), "field case: {lines:?}");
}

#[test]
fn ecj_broken_array_initializer_suppresses_the_enclosing_body() {
    let delete_comma = "Syntax error on token \",\", delete this token";
    let string_to_int = "Type mismatch: cannot convert from String to int";
    let int_to_string = "Type mismatch: cannot convert from int to String";
    let cases: [(&str, Vec<&str>); 28] = [
        (
            "class T { void m() { String[] a={1,,2}; } }\n",
            vec![delete_comma],
        ),
        ("class T { String[] a={1,,2}; }\n", vec![delete_comma]),
        (
            "class T { void m() { int[] a={\"s\",,2}; } }\n",
            vec![delete_comma],
        ),
        (
            "class T { void m() { int[] a={1,,\"s\"}; } }\n",
            vec![delete_comma],
        ),
        (
            "class T { void m() { int[] a={1,,2}; int[] c={\"x\"}; } }\n",
            vec![delete_comma],
        ),
        (
            "class T { void m() { int[] c={\"x\"}; int[] a={1,,2}; } }\n",
            vec![delete_comma],
        ),
        (
            "class T { void m() { int[] a={1,,2}; int y=undefinedVar; } }\n",
            vec![delete_comma],
        ),
        (
            "class T { void m() { int[] a={undefinedVar,,2}; } }\n",
            vec![delete_comma],
        ),
        (
            "class T { void m() { int[] a={1,,2}; } void n() { int[] c={\"x\"}; } }\n",
            vec![delete_comma, string_to_int],
        ),
        (
            "class T { int[] a={1,,2}; String[] b={1}; }\n",
            vec![delete_comma, int_to_string],
        ),
        (
            "class T { String[] a={1}, b={1,,2}; }\n",
            vec![int_to_string, delete_comma],
        ),
        (
            "class T { int[][] a={1 {2}}; }\n",
            vec!["Syntax error on token \"1\", , expected after this token"],
        ),
        (
            "class T { Runnable r=()->{ int[] a={1,,2}; int[] c={\"x\"}; }; String[] b={1}; }\n",
            vec![delete_comma, string_to_int, int_to_string],
        ),
        (
            "class T { void m() { int[] c={\"x\"}; } }\n",
            vec![string_to_int],
        ),
        (
            "class T { void m() { int[] c={\"x\"}; int y=undefinedVar; } }\n",
            vec![
                string_to_int,
                "undefinedVar cannot be resolved to a variable",
            ],
        ),
        (
            "class T { void m() { int[] a={1,,2}; } String[] b={1}; }\n",
            vec![delete_comma, int_to_string],
        ),
        (
            "class T { void m() { int[] before={\"x\"}; class L { Runnable f=()->{ int[] a={1,,2}; int[] c={\"x\"}; }; String[] g={1}; } int[] after={\"y\"}; } }\n",
            vec![delete_comma],
        ),
        (
            "class T { void m() { int[] before={\"x\"}; class L { String[] f={1,,2}; String[] g={1}; } int[] after={\"y\"}; } }\n",
            vec![delete_comma],
        ),
        (
            "class T { void m() { int[] before={\"x\"}; enum L { A(new String[]{1,,2}); String[] g={1}; } int[] after={\"y\"}; } }\n",
            vec![delete_comma],
        ),
        (
            "class T { void m() { int[] before={\"x\"}; class L { Object o=new Object(){ void n(){ int[] a={1,,2}; int[] c={\"x\"}; } }; String[] g={1}; } int[] after={\"y\"}; } }\n",
            vec![delete_comma],
        ),
        (
            "class T { void m() { int[] before={\"x\"}; Object o=new Object(){ String[] f={1,,2}; String[] g={1}; }; int[] after={\"y\"}; } }\n",
            vec![delete_comma],
        ),
        (
            "class T { void m() { int[] before={\"x\"}; Runnable r=()->{ class L { String[] f={1,,2}; String[] g={1}; } int[] d={\"y\"}; }; int[] after={\"z\"}; } }\n",
            vec![delete_comma],
        ),
        (
            "class T { static { int[] before={\"x\"}; class L { String[] f={1,,2}; String[] g={1}; } int[] after={\"y\"}; } String[] b={1}; }\n",
            vec![delete_comma, int_to_string],
        ),
        (
            "class T { void m() { int[] before={\"x\"}; class L { java.util.function.Supplier<String[]> s=()->new String[]{1,,2}; String[] g={1}; } int[] after={\"y\"}; } }\n",
            vec![delete_comma],
        ),
        (
            "class T { Runnable r=()->{ class L { String[] f={1,,2}; String[] g={1}; } int[] d={\"y\"}; }; String[] b={1}; }\n",
            vec![delete_comma, int_to_string, string_to_int, int_to_string],
        ),
        (
            "class T { class U { String[] f={1,,2}; String[] g={1}; } void m() { int[] c={\"x\"}; } }\n",
            vec![delete_comma, int_to_string, string_to_int],
        ),
        (
            "class T { Runnable r=()->{ class L { void n() { int[] a={1,,2}; int[] c={\"x\"}; } } int[] d={\"y\"}; }; String[] b={1}; }\n",
            vec![delete_comma, string_to_int, int_to_string],
        ),
        (
            "class T { Runnable r=()->{ Object o=new Object(){ void n(){ int[] a={1,,2}; int[] c={\"x\"}; } }; int[] d={\"y\"}; }; String[] b={1}; }\n",
            vec![delete_comma, string_to_int, int_to_string],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
}

#[test]
fn ecj_broken_body_suppresses_the_enclosing_body_beyond_array_initializers() {
    let missing_init = "Syntax error on token \"=\", VariableInitializer expected after this token";
    let expr_expected = "Syntax error on token \"=\", Expression expected after this token";
    let semi_on_eq = "Syntax error on token \"=\", ; expected";
    let delete_comma = "Syntax error on token \",\", delete this token";
    let insert_block = "Syntax error, insert \";\" to complete BlockStatements";
    let insert_local = "Syntax error, insert \";\" to complete LocalVariableDeclarationStatement";
    let insert_class_body = "Syntax error, insert \";\" to complete ClassBodyDeclarations";
    let insert_rparen_method = "Syntax error, insert \")\" to complete MethodDeclaration";
    let insert_rparen_ctor = "Syntax error, insert \")\" to complete ConstructorDeclaration";
    let string_to_int = "Type mismatch: cannot convert from String to int";
    let int_to_string = "Type mismatch: cannot convert from int to String";
    let cases: [(&str, Vec<&str>); 32] = [
        (
            "class T { void m() { int x=; int[] c={\"x\"}; } }\n",
            vec![missing_init],
        ),
        (
            "class T { void m() { int[] c={\"x\"}; int x=; } }\n",
            vec![missing_init],
        ),
        (
            "class T { void m() { int x=; int y=undefinedVar; } }\n",
            vec![missing_init],
        ),
        (
            "class T { void m() { int x=; } void n() { int[] c={\"x\"}; } }\n",
            vec![missing_init, string_to_int],
        ),
        (
            "class T { void m() throws UndefinedEx { int x=; } }\n",
            vec!["UndefinedEx cannot be resolved to a type", missing_init],
        ),
        (
            "class T { int x=; String[] b={1}; }\n",
            vec![missing_init, int_to_string],
        ),
        (
            "class T { String[] b={1}, x=; }\n",
            vec![int_to_string, missing_init],
        ),
        ("class T { int x=, y=undefinedVar; }\n", vec![delete_comma]),
        (
            "class T { void m() { int x; x=; int[] c={\"x\"}; } }\n",
            vec![expr_expected],
        ),
        (
            "class T { void m() { for(int x=;;) {} int[] c={\"x\"}; } }\n",
            vec![missing_init],
        ),
        (
            "class T { void m() { Runnable r=()->{ int x=; int[] c={\"x\"}; }; int[] d={\"y\"}; } }\n",
            vec![missing_init],
        ),
        (
            "class T { Runnable r=()->{ int x=; int[] c={\"x\"}; }; String[] b={1}; }\n",
            vec![missing_init, string_to_int, int_to_string],
        ),
        (
            "class T { static { int x=; int[] c={\"x\"}; } String[] b={1}; }\n",
            vec![missing_init, int_to_string],
        ),
        (
            "class T { T() { int x=; int[] c={\"x\"}; } }\n",
            vec![missing_init],
        ),
        (
            "class T { void m() { Object o=new Object(){ void n(){ int x=; int[] c={\"x\"}; } }; int[] d={\"y\"}; } }\n",
            vec![missing_init],
        ),
        (
            "class T { void m() { class L { void n(){ int x=; int[] c={\"x\"}; } } int[] d={\"y\"}; } }\n",
            vec![missing_init],
        ),
        (
            "class T { void m() { int[] c={\"x\"}; int x= } }\n",
            vec![semi_on_eq],
        ),
        (
            "class T { void m() { var x=; int[] c={\"x\"}; } }\n",
            vec![missing_init],
        ),
        (
            "class T { void m() { int y=1 int[] c={\"x\"}; } }\n",
            vec![insert_block],
        ),
        (
            "class T { void m() { int z; int y=1 int[] c={\"x\"}; } }\n",
            vec![insert_local],
        ),
        (
            "class T { void m() { int y int[] c={\"x\"}; } }\n",
            vec![insert_block],
        ),
        (
            "class T { void m() { int[] c={\"x\"}; int y=1 int z=2; } }\n",
            vec![insert_local],
        ),
        (
            "class T { void m() { int[] c={\"x\"}; int y=1 } }\n",
            vec![insert_local],
        ),
        (
            "class T { void m() { Runnable r=()->{ int y=1 int[] c={\"x\"}; }; int[] d={\"y\"}; } }\n",
            vec![insert_block],
        ),
        (
            "class T { Runnable r=()->{ int y=1 int[] c={\"x\"}; }; String[] b={1}; }\n",
            vec![insert_block, string_to_int, int_to_string],
        ),
        (
            "class T { int y=1 String[] b={1}; }\n",
            vec![insert_class_body, int_to_string],
        ),
        (
            "class T { void m() { int y=1 int[] c={\"x\"}; } void n() { int[] e={\"z\"}; } }\n",
            vec![insert_block, string_to_int],
        ),
        (
            "class T { void m() { int y=1; y+=; int[] c={\"x\"}; } }\n",
            vec!["Syntax error on token \"+=\", ++ expected"],
        ),
        (
            "class T { void m(int p { int[] c={\"x\"}; } }\n",
            vec![insert_rparen_method, string_to_int],
        ),
        (
            "class T { T( { int[] c={\"x\"}; } }\n",
            vec![insert_rparen_ctor, string_to_int],
        ),
        (
            "class T { void m() { Object o=new Object(){ void n(int p { int[] c={\"x\"}; } }; int[] d={\"y\"}; } }\n",
            vec![insert_rparen_method],
        ),
        (
            "class T { void m() { java.util.List< c; int[] d={\"x\"}; } }\n",
            vec![
                "Syntax error, insert \">\" to complete ReferenceType1",
                "Syntax error, insert \"VariableDeclarators\" to complete LocalVariableDeclaration",
            ],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
}

#[test]
fn ecj_missing_initializer_keeps_restricted_suppression_except_var_array() {
    let missing = "Syntax error on token \"=\", VariableInitializer expected after this token";
    let cases: [(&str, Vec<&str>); 4] = [
        (
            "public class T { void m() { var a, b = ; } }\n",
            vec![missing],
        ),
        (
            "public class T { void m() { var a, x[] = ; } }\n",
            vec![
                "'var' is not allowed as an element type of an array",
                missing,
            ],
        ),
        (
            "public class T { void m() { var x[] = ; } }\n",
            vec![
                "'var' is not allowed as an element type of an array",
                missing,
            ],
        ),
        (
            "public class T { void m() { sealed x = ; } }\n",
            vec![missing],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
}

#[test]
fn ecj_missing_rhs_after_assign_and_declarator_equals() {
    let expr_eq = "Syntax error on token \"=\", Expression expected after this token";
    let expr_star = "Syntax error on token \"*=\", Expression expected after this token";
    let init_eq = "Syntax error on token \"=\", VariableInitializer expected after this token";
    let semi_eq = "Syntax error on token \"=\", ; expected";
    let delete_semi = "Syntax error on token \";\", delete this token";
    let delete_comma = "Syntax error on token \",\", delete this token";
    let cases: [(&str, Vec<&str>); 20] = [
        (
            "public class T { void m(int x) { x = ; } }\n",
            vec![expr_eq],
        ),
        (
            "public class T { void m(int x) { x += ; } }\n",
            vec!["Syntax error on token \"+=\", ++ expected"],
        ),
        (
            "public class T { void m(int x) { x -= ; } }\n",
            vec!["Syntax error on token \"-=\", -- expected"],
        ),
        (
            "public class T { void m(int x) { x *= ; } }\n",
            vec![expr_star],
        ),
        (
            "public class T { void m(int x) { x = ; x = ; } }\n",
            vec![delete_semi, expr_eq],
        ),
        (
            "public class T { void m(int x,int y) { x = ; y; } }\n",
            vec![delete_semi],
        ),
        (
            "public class T { void n(int v) {} void m(int x) { n(x = ); } }\n",
            vec![expr_eq],
        ),
        (
            "public class T { void n(int v) {} void m(int x) { n(x += ); } }\n",
            vec!["Syntax error on token \"+=\", ++ expected"],
        ),
        (
            "public class T { void n(int v,int w) {} void m(int x,int y) { n(x += , y); } }\n",
            vec!["Syntax error on token \"+=\", ++ expected"],
        ),
        (
            "public class T { void m(int x) { for (x = ; x < 3; x++) {} } }\n",
            vec![expr_eq],
        ),
        (
            "public class T { void m(int x) { for (; x = ) {} } }\n",
            vec![semi_eq],
        ),
        ("public class T { int x = }\n", vec![semi_eq]),
        ("public class T { void m() { int x = } }\n", vec![semi_eq]),
        (
            "public class T { void m() { int x = ; x = 1; } }\n",
            vec![delete_semi],
        ),
        (
            "public class T { int x = , y = ; }\n",
            vec![delete_comma, expr_eq],
        ),
        (
            "public class T { void m() { try (int x = ;) {} catch (RuntimeException e) {} } }\n",
            vec![init_eq],
        ),
        (
            "public class T { void m() { try (int x = ) {} catch (RuntimeException e) {} } }\n",
            vec![init_eq],
        ),
        (
            "public class T { void m(int x) { x = , ; } }\n",
            vec!["Syntax error on token \",\", invalid Expression"],
        ),
        (
            "public class T { int x = , ; }\n",
            vec!["Syntax error on token \",\", invalid VariableInitializer"],
        ),
        (
            "public class T { void m(int x) { x = = ; } }\n",
            vec!["Syntax error on token \"=\", invalid Expression"],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = "public class T { void m(int x) { x += ; } }\n";
    std::fs::write(work.path().join("T.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--mode=ecj", "--release", "21", "-d", "none", "T.java"])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    let caret = format!(
        "\t{}^^\nSyntax error on token \"+=\", ++ expected",
        " ".repeat(source.find("+=").unwrap())
    );
    assert!(text.contains(&caret), "{text}");
    assert!(text.contains("1 problem (1 error)"), "{text}");
}

#[test]
fn ecj_eof_after_declarator_and_assignment_equals_inserts_closers() {
    let field = "Syntax error, insert \";\" to complete FieldDeclaration";
    let class_body = "Syntax error, insert \"}\" to complete ClassBody";
    let local = "Syntax error, insert \";\" to complete LocalVariableDeclarationStatement";
    let method_body = "Syntax error, insert \"}\" to complete MethodBody";
    let block = "Syntax error, insert \"}\" to complete Block";
    let var_decls =
        "Syntax error, insert \"VariableDeclarators\" to complete LocalVariableDeclaration";
    let cases: [(&str, Vec<&str>); 12] = [
        ("public class T { int x =", vec![field, class_body]),
        (
            "public class T { void m() { int x =",
            vec![class_body, local, method_body],
        ),
        (
            "public class T { void m() { int x; x =",
            vec![class_body, var_decls, local, method_body],
        ),
        (
            "public class T { int x = ; }\n",
            vec!["Syntax error on token \"=\", VariableInitializer expected after this token"],
        ),
        (
            "public class T { void m() { for (int i = ) ; } }\n",
            vec!["Syntax error, insert \"; ; ) Statement\" to complete BlockStatements"],
        ),
        (
            "public class T { void m() { for (int i =",
            vec![
                class_body,
                "Syntax error, insert \"; ; ) Statement\" to complete ForStatement",
                method_body,
            ],
        ),
        (
            "public class T { void m() { try (int x =",
            vec![
                class_body,
                "Syntax error on tokens, delete these tokens",
                "Syntax error, insert \"= VariableInitializer\" to complete Resource",
                "Syntax error, insert \")\" to complete ResourceSpecification",
                method_body,
            ],
        ),
        (
            "public class T { int x = 1",
            vec![
                "Syntax error, insert \";\" to complete ClassBodyDeclarations",
                class_body,
            ],
        ),
        (
            "public class T { void m() { int x = 1",
            vec![
                class_body,
                "Syntax error, insert \";\" to complete BlockStatements",
                method_body,
            ],
        ),
        (
            "public class T { void m() { int x; x = 1",
            vec![
                class_body,
                "Syntax error, insert \";\" to complete Statement",
                method_body,
            ],
        ),
        (
            "public class T { void m() { { int y =",
            vec![class_body, local, block, method_body],
        ),
        ("public class T { int x = ;", vec![field, class_body]),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let run = |source: &str, ecj: bool| {
        let work = tempfile::tempdir().unwrap();
        std::fs::write(work.path().join("T.java"), source).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        command
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .arg("--release")
            .arg("21");
        if ecj {
            command.arg("--mode=ecj");
        }
        let output = command.args(["-d", "none", "T.java"]).output().unwrap();
        decode(&output.stderr) + &decode(&output.stdout)
    };
    let local_source = "public class T { void m() { int x =";
    let text = run(local_source, true);
    let caret = format!(
        "\t{}^\n{class_body}",
        " ".repeat(local_source.find('{').unwrap())
    );
    assert!(text.contains(&caret), "{text}");
    assert!(text.contains("3 problems (3 errors)"), "{text}");
    let text = run(local_source, false);
    assert!(text.contains("unexpected end of file"), "{text}");
    assert!(!text.contains("insert"), "{text}");
}

#[test]
fn ecj_eof_after_present_resource_initializer_inserts_closers() {
    let class_body = "Syntax error, insert \"}\" to complete ClassBody";
    let delete = "Syntax error on tokens, delete these tokens";
    let method_body = "Syntax error, insert \"}\" to complete MethodBody";
    let rs = "Syntax error, insert \")\" to complete ResourceSpecification";
    let expect_id = "Syntax error on token \"x\", VariableDeclaratorId expected after this token";
    let present = vec![class_body, delete, method_body, rs];
    let assign = vec![class_body, delete, expect_id, method_body, rs];
    let cases: [(&str, Vec<&str>); 6] = [
        (
            "public class T { void m() { try (int x = 1",
            present.clone(),
        ),
        (
            "public class T { void m() { try (int x = 1 + 2",
            present.clone(),
        ),
        (
            "public class T { void m() { try (int x = 1;",
            present.clone(),
        ),
        (
            "public class T { void m() { try (int x = 1; int y = 2",
            present.clone(),
        ),
        (
            "public class T { void m() { int x; try (x = 1",
            assign.clone(),
        ),
        ("public class T { void m() { int x; try (x = 1;", assign),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(
        work.path().join("T.java"),
        "public class T { void m() { try (int x = 1",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--release", "21", "-d", "none", "T.java"])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert!(text.contains("unexpected end of file"), "{text}");
    assert!(!text.contains("insert"), "{text}");
    assert!(!text.contains("AutoCloseable"), "{text}");
}

#[test]
fn ecj_broken_invocation_arguments_report_insert_and_no_cascade() {
    let expr = "Syntax error, insert \")\" to complete Expression";
    let cases: [(&str, Vec<&str>); 12] = [
        ("public class T { void m() { foo( ; } }\n", vec![expr]),
        ("public class T { void m() { foo(1; } }\n", vec![expr]),
        (
            "public class T { void foo(int x) {} void m() { foo(unknownVar; } }\n",
            vec![expr],
        ),
        (
            "public class T { void foo(int a, int b) {} void m() { foo(1, unknownVar; } }\n",
            vec![expr],
        ),
        (
            "public class T { void foo(int x) {} void m() { foo(bar(1; } }\n",
            vec!["Syntax error, insert \")\" to complete ArgumentList", expr],
        ),
        (
            "public class T { void foo(int x) {} void m() { int y = foo(1; } }\n",
            vec!["Syntax error, insert \")\" to complete VariableInitializer"],
        ),
        (
            "public class T { int foo(int x) { return x; } void m() { int y = 1 + foo(1; } }\n",
            vec![expr],
        ),
        (
            "public class T { T(int x) {} void m() { new T(unknownVar; } }\n",
            vec![expr],
        ),
        (
            "public class T { T(int x) {} T() { this(1; } }\n",
            vec!["Syntax error, insert \") ;\" to complete BlockStatements"],
        ),
        (
            "public class T { T(int x) {} T() { super(1; } }\n",
            vec!["Syntax error, insert \") ;\" to complete BlockStatements"],
        ),
        (
            "public class T { void foo(int x) {} void m() { foo(unknownVar); } }\n",
            vec!["unknownVar cannot be resolved to a variable"],
        ),
        (
            "public class T { void foo(int a, int b) {} void m() { foo(1,; } }\n",
            vec!["Syntax error on token \",\", ) expected"],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
}

#[test]
fn ecj_broken_resource_initializer_reports_no_autocloseable_cascade() {
    let missing = "Syntax error on token \"=\", VariableInitializer expected after this token";
    let cases: [(&str, Vec<&str>); 8] = [
        (
            "public class T { void m() { try (int x = ;) { } } }\n",
            vec![missing],
        ),
        (
            "public class T { void m() { try (String x = ;) { } } }\n",
            vec![missing],
        ),
        (
            "public class T { void m() { try (Missing x = ;) { } } }\n",
            vec![missing],
        ),
        (
            "public class T { void m() { try (int x = ;) { undef(); } } }\n",
            vec![missing],
        ),
        (
            "public class T { void m() { try (int x = ;) { } catch (Exception e) { undef(); } } }\n",
            vec![missing],
        ),
        (
            "public class T { void m() { try (int x = ; int y = ;) { } } }\n",
            vec![missing, missing],
        ),
        (
            "public class T { void m() { try (int x = 1) { } } }\n",
            vec!["The resource type int does not implement java.lang.AutoCloseable"],
        ),
        (
            "public class T { void m() { try (Missing x = null) { undef(); } } }\n",
            vec![
                "Missing cannot be resolved to a type",
                "The method undef() is undefined for the type T",
            ],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
}

#[test]
fn ecj_empty_paren_condition_reports_the_open_paren_and_skips_the_statement() {
    let expected = "Syntax error on token \"(\", Expression expected after this token";
    let cases: [(&str, Vec<&str>); 7] = [
        (
            "public class T { void m() { if ( ) x(); } void x() {} }\n",
            vec![expected],
        ),
        (
            "public class T { void m() { if ( ) x(); } }\n",
            vec![expected],
        ),
        (
            "public class T { void m() { while ( ) { undef(); } } }\n",
            vec![expected],
        ),
        (
            "public class T { void m() { do { undef(); } while ( ); } }\n",
            vec![expected],
        ),
        (
            "public class T { void m() { synchronized ( ) { undef(); } } }\n",
            vec![expected],
        ),
        (
            "public class T { void m() { switch ( ) { case 1: undef(); break; } } }\n",
            vec![expected],
        ),
        (
            "public class T { void m() { if (unknownVar) undef(); } }\n",
            vec![
                "unknownVar cannot be resolved to a variable",
                "The method undef() is undefined for the type T",
            ],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
}

#[test]
fn ecj_empty_case_label_reports_the_case_token_and_skips_the_switch() {
    let expected = "Syntax error on token \"case\", CaseLabelElement expected after this token";
    let cases: [(&str, Vec<&str>); 5] = [
        (
            "public class T { void m() { switch (x) { case : break; } } }\n",
            vec![expected],
        ),
        (
            "public class T { void m() { int x = 1; switch (x) { case : break; } } }\n",
            vec![expected],
        ),
        (
            "public class T { void m() { int x = 1; switch (x) { case : undef(); break; } } }\n",
            vec![expected],
        ),
        (
            "public class T { void m() { switch (x) { case : break; } int y = ; } }\n",
            vec![
                expected,
                "Syntax error on token \"=\", VariableInitializer expected after this token",
            ],
        ),
        (
            "public class T { void m() { switch (unknownVar) { case 1: break; } } }\n",
            vec!["unknownVar cannot be resolved to a variable"],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
}

#[test]
fn ecj_broken_catch_clause_reports_and_skips_the_try() {
    let cases: [(&str, Vec<&str>); 6] = [
        (
            "public class T { void m() { try { } catch { } } }\n",
            vec!["Syntax error on token \"catch\", finally expected"],
        ),
        (
            "public class T { void m() { try { undef(); } catch { } } }\n",
            vec!["Syntax error on token \"catch\", finally expected"],
        ),
        (
            "public class T { void m() { try { } catch { } int y = ; } }\n",
            vec![
                "Syntax error on token \"catch\", finally expected",
                "Syntax error on token \"=\", VariableInitializer expected after this token",
            ],
        ),
        (
            "public class T { void m() { try { } catch (Exception) { } } }\n",
            vec!["Syntax error, insert \"VariableDeclaratorId\" to complete CatchFormalParameter"],
        ),
        (
            "public class T { void m() { try { } catch (Exception) { e.toString(); } } }\n",
            vec!["Syntax error, insert \"VariableDeclaratorId\" to complete CatchFormalParameter"],
        ),
        (
            "public class T { void m() { try { } catch (Missing e) { } } }\n",
            vec!["Missing cannot be resolved to a type"],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
}

#[test]
fn ecj_package_clash_from_requires_reads_like_ecj() {
    let Some(jdk) = jdk::latest().filter(|jdk| jdk.feature >= 25) else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("src/a/module-info.java", "module a {\n    exports p;\n}\n");
    write("src/a/p/A.java", "package p;\n\npublic class A {\n}\n");
    write("src/b/module-info.java", "module b {\n    exports p;\n}\n");
    write("src/b/p/B.java", "package p;\n\npublic class B {\n}\n");
    write(
        "src/c/module-info.java",
        "module c {\n    requires a;\n    requires b;\n}\n",
    );
    write(
        "src/c/q/C.java",
        "package q;\n\npublic class C {\n    p.A a;\n    p.B b;\n}\n",
    );
    let files = [
        "src/a/module-info.java",
        "src/a/p/A.java",
        "src/b/module-info.java",
        "src/b/p/B.java",
        "src/c/module-info.java",
        "src/c/q/C.java",
    ];
    let run = |mode: &str| {
        std::fs::remove_dir_all(root.join("out")).ok();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(root)
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .arg(format!("--mode={mode}"))
            .args([
                "--release",
                "25",
                "--module-source-path",
                "src",
                "-d",
                "out",
            ])
            .args(files)
            .output()
            .unwrap();
        let text = normalize_paths(decode(&output.stderr) + &decode(&output.stdout), root);
        (output, text)
    };
    let (output, text) = run("ecj");
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert_eq!(
        text,
        [
            "----------",
            "1. ERROR in src/c/module-info.java (at line 2)",
            "\trequires a;",
            "\t^^^^^^^^^^",
            "The package p is accessible from more than one module: a, b",
            "----------",
            "2. ERROR in src/c/module-info.java (at line 3)",
            "\trequires b;",
            "\t^^^^^^^^^^",
            "The package p is accessible from more than one module: a, b",
            "----------",
            "----------",
            "3. ERROR in src/c/q/C.java (at line 4)",
            "\tp.A a;",
            "\t^",
            "The package p is accessible from more than one module: a, b",
            "----------",
            "4. ERROR in src/c/q/C.java (at line 5)",
            "\tp.B b;",
            "\t^",
            "The package p is accessible from more than one module: a, b",
            "----------",
            "4 problems (4 errors)",
            "",
        ]
        .join("\n")
    );
    for class in [
        "out/a/module-info.class",
        "out/a/p/A.class",
        "out/b/module-info.class",
        "out/b/p/B.class",
    ] {
        assert!(root.join(class).is_file(), "{text}");
    }
    assert!(!root.join("out/c/module-info.class").exists(), "{text}");
    assert!(!root.join("out/c/q/C.class").exists(), "{text}");
    let (output, text) = run("javac");
    assert!(!output.status.success(), "{text}");
    assert!(
        text.contains("module c reads package p from both a and b"),
        "{text}"
    );
    assert!(!root.join("out/c/q/C.class").exists(), "{text}");
}

#[test]
fn ecj_package_clash_imports_cannot_be_resolved_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("src/a/module-info.java", "module a {\n    exports p;\n}\n");
    write("src/a/p/A.java", "package p;\n\npublic class A {\n}\n");
    write("src/a/p/X.java", "package p;\n\npublic class X {\n}\n");
    write("src/b/module-info.java", "module b {\n    exports p;\n}\n");
    write("src/b/p/B.java", "package p;\n\npublic class B {\n}\n");
    write("src/b/p/X.java", "package p;\n\npublic class X {\n}\n");
    write(
        "src/c/module-info.java",
        "module c {\n    requires a;\n    requires b;\n}\n",
    );
    write(
        "src/c/q/C.java",
        "package q;\n\nimport p.X;\n\npublic class C {\n    X x;\n}\n",
    );
    write(
        "src/c/q/D.java",
        "package q;\n\npublic class D {\n    p.X x;\n}\n",
    );
    write(
        "src/c/q/E.java",
        "package q;\n\nimport p.*;\n\npublic class E {\n    A a;\n}\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root)
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args([
            "--mode=ecj",
            "--release",
            "25",
            "--module-source-path",
            "src",
            "-d",
            "out",
            "src/a/module-info.java",
            "src/a/p/A.java",
            "src/a/p/X.java",
            "src/b/module-info.java",
            "src/b/p/B.java",
            "src/b/p/X.java",
            "src/c/module-info.java",
            "src/c/q/C.java",
            "src/c/q/D.java",
            "src/c/q/E.java",
        ])
        .output()
        .unwrap();
    let text = normalize_paths(decode(&output.stderr) + &decode(&output.stdout), root);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert_eq!(
        text,
        [
            "----------",
            "1. ERROR in src/c/module-info.java (at line 2)",
            "\trequires a;",
            "\t^^^^^^^^^^",
            "The package p is accessible from more than one module: a, b",
            "----------",
            "2. ERROR in src/c/module-info.java (at line 3)",
            "\trequires b;",
            "\t^^^^^^^^^^",
            "The package p is accessible from more than one module: a, b",
            "----------",
            "----------",
            "3. ERROR in src/c/q/C.java (at line 3)",
            "\timport p.X;",
            "\t       ^",
            "The package p is accessible from more than one module: a, b",
            "----------",
            "4. ERROR in src/c/q/C.java (at line 6)",
            "\tX x;",
            "\t^",
            "X cannot be resolved to a type",
            "----------",
            "----------",
            "5. ERROR in src/c/q/D.java (at line 4)",
            "\tp.X x;",
            "\t^",
            "The package p is accessible from more than one module: a, b",
            "----------",
            "----------",
            "6. ERROR in src/c/q/E.java (at line 3)",
            "\timport p.*;",
            "\t       ^",
            "The package p is accessible from more than one module: a, b",
            "----------",
            "7. ERROR in src/c/q/E.java (at line 6)",
            "\tA a;",
            "\t^",
            "A cannot be resolved to a type",
            "----------",
            "7 problems (7 errors)",
            "",
        ]
        .join("\n")
    );
}

#[test]
fn ecj_transitive_package_clash_drains_module_problems_first() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("src/a/module-info.java", "module a {\n    exports p;\n}\n");
    write("src/a/p/A.java", "package p;\n\npublic class A {\n}\n");
    write("src/b/module-info.java", "module b {\n    exports p;\n}\n");
    write("src/b/p/B.java", "package p;\n\npublic class B {\n}\n");
    write(
        "src/c/module-info.java",
        "module c {\n    requires transitive a;\n    requires transitive b;\n}\n",
    );
    write(
        "src/c/q/C.java",
        "package q;\n\npublic class C {\n    p.A a;\n    p.B b;\n}\n",
    );
    write(
        "src/d/module-info.java",
        "module d {\n    requires transitive c;\n}\n",
    );
    write(
        "src/d/r/D.java",
        "package r;\n\npublic class D {\n    p.A a;\n    p.B b;\n}\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root)
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args([
            "--mode=ecj",
            "--release",
            "25",
            "--module-source-path",
            "src",
            "-d",
            "out",
            "src/a/module-info.java",
            "src/a/p/A.java",
            "src/b/module-info.java",
            "src/b/p/B.java",
            "src/c/module-info.java",
            "src/c/q/C.java",
            "src/d/module-info.java",
            "src/d/r/D.java",
        ])
        .output()
        .unwrap();
    let text = normalize_paths(decode(&output.stderr) + &decode(&output.stdout), root);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    let clash = "The package p is accessible from more than one module: a, b";
    fn push_problem(
        expected: &mut Vec<String>,
        clash: &str,
        number: usize,
        file: &str,
        line: usize,
        source: &str,
        carets: usize,
    ) {
        expected.push(format!("{number}. ERROR in {file} (at line {line})"));
        expected.push(format!("\t{source}"));
        expected.push(format!("\t{}", "^".repeat(carets)));
        expected.push(clash.to_string());
        expected.push("----------".to_string());
    }
    let mut expected = vec!["----------".to_string()];
    push_problem(
        &mut expected,
        clash,
        1,
        "src/c/module-info.java",
        2,
        "requires transitive a;",
        21,
    );
    push_problem(
        &mut expected,
        clash,
        2,
        "src/c/module-info.java",
        3,
        "requires transitive b;",
        21,
    );
    expected.push("----------".to_string());
    push_problem(
        &mut expected,
        clash,
        3,
        "src/d/module-info.java",
        2,
        "requires transitive c;",
        21,
    );
    push_problem(
        &mut expected,
        clash,
        4,
        "src/d/module-info.java",
        2,
        "requires transitive c;",
        21,
    );
    expected.push("----------".to_string());
    push_problem(&mut expected, clash, 5, "src/c/q/C.java", 4, "p.A a;", 1);
    push_problem(&mut expected, clash, 6, "src/c/q/C.java", 5, "p.B b;", 1);
    expected.push("----------".to_string());
    push_problem(&mut expected, clash, 7, "src/d/r/D.java", 4, "p.A a;", 1);
    push_problem(&mut expected, clash, 8, "src/d/r/D.java", 5, "p.B b;", 1);
    expected.push("8 problems (8 errors)".to_string());
    expected.push(String::new());
    assert_eq!(text, expected.join("\n"));
    for class in [
        "out/a/module-info.class",
        "out/a/p/A.class",
        "out/b/module-info.class",
        "out/b/p/B.class",
    ] {
        assert!(root.join(class).is_file(), "{text}");
    }
    assert!(!root.join("out/c/module-info.class").exists(), "{text}");
    assert!(!root.join("out/c/q/C.class").exists(), "{text}");
    assert!(!root.join("out/d/module-info.class").exists(), "{text}");
    assert!(!root.join("out/d/r/D.class").exists(), "{text}");
}

#[test]
fn ecj_release_with_system_drains_one_problem_and_prints_usage() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("Plain.java"), "public class Plain {}\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env_remove("CLASSPATH")
        .args([
            "--mode=ecj",
            "--release",
            "21",
            "--system",
            "none",
            "-d",
            "none",
            "Plain.java",
        ])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert!(!output.status.success(), "{text}");
    assert!(
        text.contains("invalid location for system libraries: none"),
        "{text}"
    );
    assert!(!text.contains("1 problem"), "{text}");
    assert!(!text.contains("Usage: ecj"), "{text}");
    assert!(!text.contains("internal compiler error"), "{text}");
}

#[test]
fn ecj_module_source_path_without_destination_aborts_outside_module() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::create_dir(work.path().join("mods")).unwrap();
    std::fs::write(work.path().join("Plain.java"), "public class Plain {}\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env_remove("CLASSPATH")
        .args(["--mode=ecj", "--module-source-path", "mods", "Plain.java"])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert_eq!(
        text,
        "'Plain.java' does not belong to a module on the module source path\n"
    );
}

#[test]
fn ecj_module_source_path_without_destination_is_a_pending_error_inside_module() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("mods/mod1/module-info.java", "module mod1 {\n}\n");
    write(
        "mods/mod1/demo/Main.java",
        "package demo;\n\npublic class Main {\n}\n",
    );
    write(
        "mods/mod1/demo/Bad.java",
        "package demo;\npublic class Bad { Missing x; }\n",
    );
    let run = |file: &str, extra: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(root)
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args([
                "--mode=ecj",
                "--release",
                "25",
                "--module-source-path",
                "mods",
            ])
            .args(extra)
            .arg(file)
            .output()
            .unwrap();
        let text = normalize_paths(decode(&output.stderr) + &decode(&output.stdout), root);
        (output, text)
    };
    let (output, text) = run("mods/mod1/demo/Main.java", &[]);
    assert_eq!(exit_code(&output.status), Some(0), "{text}");
    assert_eq!(
        text,
        "destination path must be provided with module source path\n"
    );
    assert!(!root.join("mods/mod1/demo/Main.class").exists(), "{text}");
    assert!(!root.join("Main.class").exists(), "{text}");
    let (output, text) = run("mods/mod1/demo/Bad.java", &[]);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert_eq!(
        text,
        [
            "destination path must be provided with module source path",
            "----------",
            "1. ERROR in mods/mod1/demo/Bad.java (at line 2)",
            "\tpublic class Bad { Missing x; }",
            "\t                   ^^^^^^^",
            "Missing cannot be resolved to a type",
            "----------",
            "1 problem (1 error)",
            "",
        ]
        .join("\n")
    );
    let (output, text) = run("mods/mod1/demo/Main.java", &["-d", "none"]);
    assert_eq!(exit_code(&output.status), Some(0), "{text}");
    assert_eq!(text, "");
    assert!(root.join("none/mod1/demo/Main.class").is_file(), "{text}");
    assert!(root.join("none/mod1/module-info.class").is_file(), "{text}");
    let (output, text) = run("mods/mod1/demo/Main.java", &["-d", "out"]);
    assert_eq!(exit_code(&output.status), Some(0), "{text}");
    assert_eq!(text, "");
    assert!(root.join("out/mod1/demo/Main.class").is_file(), "{text}");
}

#[test]
fn ecj_module_source_path_outside_module_aborts_with_destination() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("mods/mod1/module-info.java", "module mod1 {\n}\n");
    write("outside/Plain.java", "public class Plain {\n}\n");
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root)
        .env("JAVA_HOME", &jdk.home)
        .env_remove("CLASSPATH")
        .args([
            "--mode=ecj",
            "--release",
            "25",
            "--module-source-path",
            "mods",
            "-d",
            "out",
            "outside/Plain.java",
        ])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert_eq!(
        text,
        "'outside/Plain.java' does not belong to a module on the module source path\n"
    );
}

#[test]
fn ecj_module_source_path_with_only_empty_entries_is_no_module_source_path() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let bad = [
        "----------",
        "1. ERROR in mods/mod1/demo/Bad.java (at line 2)",
        "\tpublic class Bad { Missing x; }",
        "\t                   ^^^^^^^",
        "Missing cannot be resolved to a type",
        "----------",
        "1 problem (1 error)",
        "",
    ]
    .join("\n");
    let does_not_belong =
        |file: &str| format!("'{file}' does not belong to a module on the module source path\n");
    let cases = if cfg!(windows) {
        [
            (
                "",
                None,
                "Plain.java",
                0,
                String::new(),
                Some("Plain.class"),
            ),
            (
                "",
                Some("out"),
                "mods/mod1/demo/Main.java",
                0,
                String::new(),
                Some("out/demo/Main.class"),
            ),
            ("", Some("none"), "Plain.java", 0, String::new(), None),
            (
                ":",
                None,
                "Plain.java",
                255,
                does_not_belong("Plain.java"),
                None,
            ),
            (
                ":",
                Some("out"),
                "Plain.java",
                255,
                does_not_belong("Plain.java"),
                None,
            ),
            (
                ":",
                Some("none"),
                "mods/mod1/demo/Main.java",
                255,
                does_not_belong("mods/mod1/demo/Main.java"),
                None,
            ),
            (
                ":",
                None,
                "mods/mod1/demo/Bad.java",
                255,
                does_not_belong("mods/mod1/demo/Bad.java"),
                None,
            ),
        ]
    } else {
        [
            (
                "",
                None,
                "Plain.java",
                0,
                String::new(),
                Some("Plain.class"),
            ),
            (
                "",
                Some("out"),
                "mods/mod1/demo/Main.java",
                0,
                String::new(),
                Some("out/demo/Main.class"),
            ),
            ("", Some("none"), "Plain.java", 0, String::new(), None),
            (
                ":",
                None,
                "Plain.java",
                0,
                String::new(),
                Some("Plain.class"),
            ),
            (
                ":",
                Some("out"),
                "Plain.java",
                0,
                String::new(),
                Some("out/Plain.class"),
            ),
            (
                ":",
                Some("none"),
                "mods/mod1/demo/Main.java",
                0,
                String::new(),
                None,
            ),
            (":", None, "mods/mod1/demo/Bad.java", 255, bad, None),
        ]
    };
    for (msp, dest, file, code, expected, class) in &cases {
        let work = tempfile::tempdir().unwrap();
        let root = work.path();
        let write = |relative: &str, text: &str| {
            let path = root.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("Plain.java", "public class Plain {\n}\n");
        write(
            "mods/mod1/module-info.java",
            "module mod1 {\n    exports demo;\n}\n",
        );
        write(
            "mods/mod1/demo/Main.java",
            "package demo;\n\npublic class Main {\n}\n",
        );
        write(
            "mods/mod1/demo/Bad.java",
            "package demo;\npublic class Bad { Missing x; }\n",
        );
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        command
            .current_dir(root)
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args(["--mode=ecj", "--release", "25", "--module-source-path", msp]);
        if let Some(dest) = dest {
            command.args(["-d", dest]);
        }
        let output = command.arg(file).output().unwrap();
        let text = normalize_paths(decode(&output.stderr) + &decode(&output.stdout), root);
        assert_eq!(
            exit_code(&output.status),
            Some(*code),
            "{msp:?} {dest:?} {file}: {text}"
        );
        assert_eq!(text, *expected, "{msp:?} {dest:?} {file}");
        match class {
            Some(class) => assert!(
                root.join(class).is_file(),
                "{msp:?} {dest:?} {file}: {text}"
            ),
            None => {
                assert!(!root.join("Plain.class").exists(), "{text}");
                assert!(!root.join("mods/mod1/demo/Main.class").exists(), "{text}");
                assert!(!root.join("out").exists(), "{text}");
                assert!(!root.join("none").exists(), "{text}");
            }
        }
    }
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::create_dir(root.join("src")).unwrap();
    std::fs::write(root.join("Plain.java"), "public class Plain {\n}\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root)
        .env("JAVA_HOME", &jdk.home)
        .env_remove("CLASSPATH")
        .args([
            "--mode=ecj",
            "--module-source-path",
            "",
            "-sourcepath",
            "src",
            "Plain.java",
        ])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert_eq!(
        text,
        "cannot specify both -source-path and --module-source-path\n"
    );
}

#[test]
fn ecj_module_source_path_with_bracket_entries_aborts_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    for msp in ["[foo]", "[]", ":[]:"] {
        for dest in [None, Some("out")] {
            for file in ["Plain.java", "mods/mod1/demo/Main.java"] {
                let work = tempfile::tempdir().unwrap();
                let root = work.path();
                let write = |relative: &str, text: &str| {
                    let path = root.join(relative);
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    std::fs::write(path, text).unwrap();
                };
                write("Plain.java", "public class Plain {\n}\n");
                write(
                    "mods/mod1/module-info.java",
                    "module mod1 {\n    exports demo;\n}\n",
                );
                write(
                    "mods/mod1/demo/Main.java",
                    "package demo;\n\npublic class Main {\n}\n",
                );
                let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
                command
                    .current_dir(root)
                    .env("JAVA_HOME", &jdk.home)
                    .env_remove("CLASSPATH")
                    .args(["--mode=ecj", "--release", "25", "--module-source-path", msp]);
                if let Some(dest) = dest {
                    command.args(["-d", dest]);
                }
                let output = command.arg(file).output().unwrap();
                let text = decode(&output.stderr) + &decode(&output.stdout);
                assert_eq!(
                    exit_code(&output.status),
                    Some(255),
                    "{msp:?} {dest:?} {file}: {text}"
                );
                assert_eq!(
                    text,
                    format!("'{file}' does not belong to a module on the module source path\n"),
                    "{msp:?} {dest:?} {file}"
                );
                assert!(!root.join("Plain.class").exists(), "{text}");
                assert!(!root.join("mods/mod1/demo/Main.class").exists(), "{text}");
                assert!(!root.join("out").exists(), "{text}");
            }
        }
    }
}

#[test]
fn ecj_module_source_path_deep_modules_compile() {
    let Some(jdk) = jdk::latest().filter(|jdk| jdk.feature >= 25) else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "srcs/group/sub/mod1/module-info.java",
        "module mod1 {\n    exports demo;\n}\n",
    );
    write(
        "srcs/group/sub/mod1/demo/Main.java",
        "package demo;\n\npublic class Main {\n}\n",
    );
    write(
        "srcs/group/sub/mod2/module-info.java",
        "module mod2 {\n    requires mod1;\n    exports demo2;\n}\n",
    );
    write(
        "srcs/group/sub/mod2/demo2/Second.java",
        "package demo2;\n\npublic class Second {\n    demo.Main m;\n}\n",
    );
    write(
        "srcs/mod0/module-info.java",
        "module mod0 {\n    exports demo0;\n}\n",
    );
    write(
        "srcs/mod0/demo0/Zero.java",
        "package demo0;\n\npublic class Zero {\n}\n",
    );
    let run = |args: &[String]| {
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(root)
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args(args)
            .output()
            .unwrap();
        let text = decode(&output.stderr) + &decode(&output.stdout);
        (output, text)
    };
    let args = |head: &[&str], files: &[&str]| -> Vec<String> {
        head.iter()
            .map(|s| s.to_string())
            .chain(files.iter().map(|s| s.to_string()))
            .collect()
    };
    let deep = [
        "srcs/group/sub/mod1/module-info.java",
        "srcs/group/sub/mod1/demo/Main.java",
        "srcs/group/sub/mod2/module-info.java",
        "srcs/group/sub/mod2/demo2/Second.java",
        "srcs/mod0/module-info.java",
        "srcs/mod0/demo0/Zero.java",
    ];
    let (output, text) = run(&args(
        &[
            "--mode=ecj",
            "--release",
            "25",
            "--module-source-path",
            "srcs",
            "-d",
            "out",
        ],
        &deep,
    ));
    assert_eq!(exit_code(&output.status), Some(0), "{text}");
    assert_eq!(text, "");
    for class in [
        "out/mod0/module-info.class",
        "out/mod0/demo0/Zero.class",
        "out/mod1/module-info.class",
        "out/mod1/demo/Main.class",
        "out/mod2/module-info.class",
        "out/mod2/demo2/Second.class",
    ] {
        assert!(root.join(class).is_file(), "{text}");
    }
    let (output, text) = run(&args(
        &[
            "--mode=ecj",
            "--release",
            "25",
            "--module-source-path",
            "srcs",
        ],
        &["srcs/group/sub/mod1/demo/Main.java"],
    ));
    assert_eq!(exit_code(&output.status), Some(0), "{text}");
    assert_eq!(
        text,
        "destination path must be provided with module source path\n"
    );
    let (output, text) = run(&args(
        &[
            "--mode=ecj",
            "--release",
            "25",
            "--module-source-path",
            "srcs",
            "-d",
            "none",
        ],
        &["srcs/group/sub/mod1/demo/Main.java"],
    ));
    assert_eq!(exit_code(&output.status), Some(0), "{text}");
    assert_eq!(text, "");
    assert!(root.join("none/mod1/demo/Main.class").is_file(), "{text}");
    assert!(root.join("none/mod1/module-info.class").is_file(), "{text}");
    let (output, text) = run(&args(
        &[
            "--release",
            "25",
            "--module-source-path",
            "srcs",
            "-d",
            "out-javac",
        ],
        &deep,
    ));
    assert_eq!(exit_code(&output.status), Some(1), "{text}");
    assert!(
        text.contains("not in a module on the module source path"),
        "{text}"
    );
    assert!(
        !root.join("out-javac/mod1/demo/Main.class").exists(),
        "{text}"
    );
}

#[test]
fn ecj_module_source_path_deep_modules_clash() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "srcs/grp/sub/a/module-info.java",
        "module a {\n    exports p;\n}\n",
    );
    write(
        "srcs/grp/sub/a/p/A.java",
        "package p;\n\npublic class A {\n}\n",
    );
    write(
        "srcs/grp/sub/b/module-info.java",
        "module b {\n    exports p;\n}\n",
    );
    write(
        "srcs/grp/sub/b/p/B.java",
        "package p;\n\npublic class B {\n}\n",
    );
    write(
        "srcs/grp/sub/c/module-info.java",
        "module c {\n    requires transitive a;\n    requires transitive b;\n}\n",
    );
    write(
        "srcs/grp/sub/c/q/C.java",
        "package q;\n\npublic class C {\n    p.A a;\n    p.B b;\n}\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root)
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args([
            "--mode=ecj",
            "--release",
            "25",
            "--module-source-path",
            "srcs",
            "-d",
            "out",
            "srcs/grp/sub/a/module-info.java",
            "srcs/grp/sub/a/p/A.java",
            "srcs/grp/sub/b/module-info.java",
            "srcs/grp/sub/b/p/B.java",
            "srcs/grp/sub/c/module-info.java",
            "srcs/grp/sub/c/q/C.java",
        ])
        .output()
        .unwrap();
    let text = normalize_paths(decode(&output.stderr) + &decode(&output.stdout), root);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    let clash = "The package p is accessible from more than one module: a, b";
    fn push_problem(
        expected: &mut Vec<String>,
        clash: &str,
        number: usize,
        file: &str,
        line: usize,
        source: &str,
        carets: usize,
    ) {
        expected.push(format!("{number}. ERROR in {file} (at line {line})"));
        expected.push(format!("\t{source}"));
        expected.push(format!("\t{}", "^".repeat(carets)));
        expected.push(clash.to_string());
        expected.push("----------".to_string());
    }
    let mut expected = vec!["----------".to_string()];
    push_problem(
        &mut expected,
        clash,
        1,
        "srcs/grp/sub/c/module-info.java",
        2,
        "requires transitive a;",
        21,
    );
    push_problem(
        &mut expected,
        clash,
        2,
        "srcs/grp/sub/c/module-info.java",
        3,
        "requires transitive b;",
        21,
    );
    expected.push("----------".to_string());
    push_problem(
        &mut expected,
        clash,
        3,
        "srcs/grp/sub/c/q/C.java",
        4,
        "p.A a;",
        1,
    );
    push_problem(
        &mut expected,
        clash,
        4,
        "srcs/grp/sub/c/q/C.java",
        5,
        "p.B b;",
        1,
    );
    expected.push("4 problems (4 errors)".to_string());
    expected.push(String::new());
    assert_eq!(text, expected.join("\n"));
    for class in [
        "out/a/module-info.class",
        "out/a/p/A.class",
        "out/b/module-info.class",
        "out/b/p/B.class",
    ] {
        assert!(root.join(class).is_file(), "{text}");
    }
    assert!(!root.join("out/c/module-info.class").exists(), "{text}");
    assert!(!root.join("out/c/q/C.class").exists(), "{text}");
}

#[test]
fn ecj_module_source_path_deep_class_module_compiles() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "gen/module-info.java",
        "module modc {\n    exports demo;\n}\n",
    );
    write(
        "gen/demo/Gen.java",
        "package demo;\n\npublic class Gen {\n}\n",
    );
    let built = Command::new(jdk.javac())
        .current_dir(root)
        .args(["-d", "gen-out", "gen/module-info.java", "gen/demo/Gen.java"])
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", decode(&built.stderr));
    let target = root.join("srcs/group/sub/modc");
    std::fs::create_dir_all(target.join("demo")).unwrap();
    std::fs::copy(
        root.join("gen-out/module-info.class"),
        target.join("module-info.class"),
    )
    .unwrap();
    write(
        "srcs/group/sub/modc/demo/C.java",
        "package demo;\n\npublic class C {\n}\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root)
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args([
            "--mode=ecj",
            "--release",
            "25",
            "--module-source-path",
            "srcs",
            "-d",
            "out",
            "srcs/group/sub/modc/demo/C.java",
        ])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert_eq!(exit_code(&output.status), Some(0), "{text}");
    assert_eq!(text, "");
    assert!(root.join("out/modc/demo/C.class").is_file(), "{text}");
    assert!(!root.join("out/modc/module-info.class").exists(), "{text}");
}

#[cfg(unix)]
#[test]
fn ecj_module_source_path_deep_symlink_duplicate_is_deduplicated() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "srcs/grp/sub/mod1/module-info.java",
        "module mod1 {\n    exports demo;\n}\n",
    );
    write(
        "srcs/grp/sub/mod1/demo/D.java",
        "package demo;\n\npublic class D {\n}\n",
    );
    std::fs::create_dir_all(root.join("srcs/other")).unwrap();
    std::os::unix::fs::symlink("../../grp/sub/mod1", root.join("srcs/other/mod1")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root)
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args([
            "--mode=ecj",
            "--release",
            "25",
            "--module-source-path",
            "srcs",
            "-d",
            "out",
            "srcs/grp/sub/mod1/module-info.java",
            "srcs/grp/sub/mod1/demo/D.java",
        ])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert_eq!(exit_code(&output.status), Some(0), "{text}");
    assert_eq!(text, "");
    assert!(root.join("out/mod1/module-info.class").is_file(), "{text}");
    assert!(root.join("out/mod1/demo/D.class").is_file(), "{text}");
    assert!(!root.join("out/other").exists(), "{text}");
}

#[test]
fn ecj_module_source_path_broken_module_info_recurses_to_submodule() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    for content in ["module {\n", "!!!\n", "", "class X {}\n"] {
        let work = tempfile::tempdir().unwrap();
        let root = work.path();
        let write = |relative: &str, text: &str| {
            let path = root.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("srcs/broken/module-info.java", content);
        write("srcs/broken/p/A.java", "package p;\npublic class A {}\n");
        write(
            "srcs/broken/sub/modgood/module-info.java",
            "module modgood { exports q; }\n",
        );
        write(
            "srcs/broken/sub/modgood/q/G.java",
            "package q;\npublic class G {}\n",
        );
        let run = |files: &[&str]| {
            std::fs::remove_dir_all(root.join("out")).ok();
            let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .current_dir(root)
                .env("JAVA_HOME", &jdk.home)
                .env("CLASSPATH", ".")
                .args([
                    "--mode=ecj",
                    "--release",
                    "25",
                    "--module-source-path",
                    "srcs",
                    "-d",
                    "out",
                ])
                .args(files)
                .output()
                .unwrap();
            let text = decode(&output.stderr) + &decode(&output.stdout);
            (output, text.replace("\r\n", "\n"))
        };
        let (output, text) = run(&[
            "srcs/broken/sub/modgood/module-info.java",
            "srcs/broken/sub/modgood/q/G.java",
        ]);
        assert_eq!(exit_code(&output.status), Some(0), "{content:?} {text}");
        assert_eq!(text, "", "{content:?}");
        assert!(
            root.join("out/modgood/module-info.class").is_file(),
            "{text}"
        );
        assert!(root.join("out/modgood/q/G.class").is_file(), "{text}");
        let (output, text) = run(&[
            "srcs/broken/module-info.java",
            "srcs/broken/p/A.java",
            "srcs/broken/sub/modgood/module-info.java",
            "srcs/broken/sub/modgood/q/G.java",
        ]);
        assert_eq!(exit_code(&output.status), Some(255), "{content:?} {text}");
        assert_eq!(
            text,
            "'srcs/broken/module-info.java' does not belong to a module on the module source path\n",
            "{content:?}"
        );
        assert!(!root.join("out").exists(), "{content:?}");
        let (output, text) = run(&["srcs/broken/p/A.java"]);
        assert_eq!(exit_code(&output.status), Some(255), "{content:?} {text}");
        assert_eq!(
            text, "'srcs/broken/p/A.java' does not belong to a module on the module source path\n",
            "{content:?}"
        );
        assert!(!root.join("out").exists(), "{content:?}");
    }
}

#[test]
fn ecj_module_source_path_named_broken_module_info_stops_the_descent() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "srcs/broken/module-info.java",
        "module broken {\n garbage !!!\n",
    );
    write("srcs/broken/p/A.java", "package p;\npublic class A {}\n");
    write(
        "srcs/broken/sub/modgood/module-info.java",
        "module modgood { exports q; }\n",
    );
    write(
        "srcs/broken/sub/modgood/q/G.java",
        "package q;\npublic class G {}\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root)
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args([
            "--mode=ecj",
            "--release",
            "25",
            "--module-source-path",
            "srcs",
            "-d",
            "out",
            "srcs/broken/module-info.java",
            "srcs/broken/p/A.java",
            "srcs/broken/sub/modgood/module-info.java",
            "srcs/broken/sub/modgood/q/G.java",
        ])
        .output()
        .unwrap();
    let text = normalize_paths(decode(&output.stderr) + &decode(&output.stdout), root);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert!(text.contains("srcs/broken/module-info.java"), "{text}");
    assert!(text.contains("garbage"), "{text}");
    assert!(root.join("out/broken/p/A.class").is_file(), "{text}");
    assert!(root.join("out/broken/q/G.class").is_file(), "{text}");
    assert!(!root.join("out/modgood").exists(), "{text}");
}

#[test]
fn ecj_module_source_path_name_mismatch_aborts() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    for base in ["srcs/wrongname", "srcs/grp/sub/wrongname"] {
        let work = tempfile::tempdir().unwrap();
        let root = work.path();
        let write = |relative: &str, text: &str| {
            let path = root.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            &format!("{base}/module-info.java"),
            "module rightname { exports p; }\n",
        );
        write(
            &format!("{base}/p/A.java"),
            "package p;\npublic class A {}\n",
        );
        write("srcs/good/module-info.java", "module good { exports g; }\n");
        write("srcs/good/g/G.java", "package g;\npublic class G {}\n");
        let run = |args: &[String]| {
            std::fs::remove_dir_all(root.join("out")).ok();
            let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .current_dir(root)
                .env("JAVA_HOME", &jdk.home)
                .env("CLASSPATH", ".")
                .args(args)
                .output()
                .unwrap();
            let text = decode(&output.stderr) + &decode(&output.stdout);
            (output, text.replace("\r\n", "\n"))
        };
        let head = [
            "--mode=ecj",
            "--release",
            "25",
            "--module-source-path",
            "srcs",
        ];
        let mut args: Vec<String> = head.iter().map(|s| s.to_string()).collect();
        args.extend([
            "-d".to_string(),
            "out".to_string(),
            format!("{base}/module-info.java"),
            format!("{base}/p/A.java"),
        ]);
        let (output, text) = run(&args);
        assert_eq!(exit_code(&output.status), Some(255), "{base} {text}");
        assert_eq!(
            text, "module name rightname does not match expected name wrongname\n",
            "{base}"
        );
        assert!(!root.join("out").exists(), "{base}");
        let mut args: Vec<String> = head.iter().map(|s| s.to_string()).collect();
        args.extend([
            "-d".to_string(),
            "out".to_string(),
            "srcs/good/module-info.java".to_string(),
            "srcs/good/g/G.java".to_string(),
        ]);
        let (output, text) = run(&args);
        assert_eq!(exit_code(&output.status), Some(255), "{base} {text}");
        assert_eq!(
            text, "module name rightname does not match expected name wrongname\n",
            "{base}"
        );
        assert!(!root.join("out").exists(), "{base}");
        let mut args: Vec<String> = head.iter().map(|s| s.to_string()).collect();
        args.push(format!("{base}/p/A.java"));
        let (output, text) = run(&args);
        assert_eq!(exit_code(&output.status), Some(255), "{base} {text}");
        assert_eq!(
            text, "module name rightname does not match expected name wrongname\n",
            "{base}"
        );
    }
}

#[test]
fn ecj_module_source_path_unreadable_module_info_class_recurses() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let cases: [(&str, Option<&[u8]>); 2] = [("corrupt", Some(b"not a class")), ("fake", None)];
    for (dirname, blob) in cases {
        let work = tempfile::tempdir().unwrap();
        let root = work.path();
        let write = |relative: &str, text: &str| {
            let path = root.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let forged = root.join(format!("srcs/{dirname}/module-info.class"));
        std::fs::create_dir_all(forged.parent().unwrap()).unwrap();
        if let Some(bytes) = blob {
            std::fs::write(&forged, bytes).unwrap();
        } else {
            write("Gen.java", "public class Gen {}\n");
            let built = Command::new(jdk.javac())
                .current_dir(root)
                .args(["-d", "gen-out", "Gen.java"])
                .output()
                .unwrap();
            assert!(built.status.success(), "{}", decode(&built.stderr));
            std::fs::copy(root.join("gen-out/Gen.class"), &forged).unwrap();
        }
        write(
            &format!("srcs/{dirname}/p/A.java"),
            "package p;\npublic class A {}\n",
        );
        write(
            &format!("srcs/{dirname}/sub/modgood/module-info.java"),
            "module modgood { exports q; }\n",
        );
        write(
            &format!("srcs/{dirname}/sub/modgood/q/G.java"),
            "package q;\npublic class G {}\n",
        );
        let run = |files: &[String]| {
            std::fs::remove_dir_all(root.join("out")).ok();
            let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .current_dir(root)
                .env("JAVA_HOME", &jdk.home)
                .env("CLASSPATH", ".")
                .args([
                    "--mode=ecj",
                    "--release",
                    "25",
                    "--module-source-path",
                    "srcs",
                    "-d",
                    "out",
                ])
                .args(files)
                .output()
                .unwrap();
            let text = decode(&output.stderr) + &decode(&output.stdout);
            (output, text.replace("\r\n", "\n"))
        };
        let base = format!("srcs/{dirname}");
        let (output, text) = run(&[
            format!("{base}/sub/modgood/module-info.java"),
            format!("{base}/sub/modgood/q/G.java"),
        ]);
        assert_eq!(exit_code(&output.status), Some(0), "{dirname} {text}");
        assert_eq!(text, "", "{dirname}");
        assert!(
            root.join("out/modgood/module-info.class").is_file(),
            "{text}"
        );
        assert!(root.join("out/modgood/q/G.class").is_file(), "{text}");
        let (output, text) = run(&[format!("{base}/p/A.java")]);
        assert_eq!(exit_code(&output.status), Some(255), "{dirname} {text}");
        assert_eq!(
            text,
            format!(
                "'srcs/{dirname}/p/A.java' does not belong to a module on the module source path\n"
            ),
            "{dirname}"
        );
        assert!(!root.join("out").exists(), "{dirname}");
    }
}

#[test]
fn ecj_module_source_path_class_module_uses_declared_name() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "gen/module-info.java",
        "module rightname {\n    exports p;\n}\n",
    );
    write("gen/p/Gen.java", "package p;\n\npublic class Gen {\n}\n");
    let built = Command::new(jdk.javac())
        .current_dir(root)
        .args(["-d", "gen-out", "gen/module-info.java", "gen/p/Gen.java"])
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", decode(&built.stderr));
    let target = root.join("srcs/wrongname");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::copy(
        root.join("gen-out/module-info.class"),
        target.join("module-info.class"),
    )
    .unwrap();
    write("srcs/wrongname/p/A.java", "package p;\npublic class A {}\n");
    write(
        "srcs/consumer/module-info.java",
        "module consumer { requires rightname; exports q; }\n",
    );
    write(
        "srcs/consumer/q/U.java",
        "package q;\nimport p.A;\npublic class U { A a; }\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root)
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args([
            "--mode=ecj",
            "--release",
            "25",
            "--module-source-path",
            "srcs",
            "-d",
            "out",
            "srcs/wrongname/p/A.java",
            "srcs/consumer/module-info.java",
            "srcs/consumer/q/U.java",
        ])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert_eq!(exit_code(&output.status), Some(0), "{text}");
    assert_eq!(text, "");
    assert!(
        root.join("out/consumer/module-info.class").is_file(),
        "{text}"
    );
    assert!(root.join("out/consumer/q/U.class").is_file(), "{text}");
    assert!(root.join("out/wrongname/p/A.class").is_file(), "{text}");
    assert!(!root.join("out/rightname").exists(), "{text}");
}

#[test]
fn ecj_module_source_path_module_info_name_is_exact_and_source_wins() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "srcs/uppermod/MODULE-INFO.JAVA",
        "module uppermod { exports p; }\n",
    );
    write("srcs/uppermod/p/A.java", "package p;\npublic class A {}\n");
    let run = |files: &[&str]| {
        std::fs::remove_dir_all(root.join("out")).ok();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(root)
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args([
                "--mode=ecj",
                "--release",
                "25",
                "--module-source-path",
                "srcs",
                "-d",
                "out",
            ])
            .args(files)
            .output()
            .unwrap();
        let text = decode(&output.stderr) + &decode(&output.stdout);
        (output, text)
    };
    let (output, text) = run(&["srcs/uppermod/p/A.java"]);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert_eq!(
        text,
        "'srcs/uppermod/p/A.java' does not belong to a module on the module source path\n"
    );
    assert!(!root.join("out").exists(), "{text}");
    write(
        "gen/module-info.java",
        "module bothmod {\n    exports p;\n}\n",
    );
    write("gen/p/Gen.java", "package p;\n\npublic class Gen {\n}\n");
    let built = Command::new(jdk.javac())
        .current_dir(root)
        .args(["-d", "gen-out", "gen/module-info.java", "gen/p/Gen.java"])
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", decode(&built.stderr));
    let target = root.join("srcs/bothmod");
    std::fs::create_dir_all(target.join("p")).unwrap();
    std::fs::copy(
        root.join("gen-out/module-info.class"),
        target.join("module-info.class"),
    )
    .unwrap();
    write("srcs/bothmod/module-info.java", "!!!\n");
    write("srcs/bothmod/p/A.java", "package p;\npublic class A {}\n");
    let (output, text) = run(&["srcs/bothmod/p/A.java"]);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert_eq!(
        text,
        "'srcs/bothmod/p/A.java' does not belong to a module on the module source path\n"
    );
    assert!(!root.join("out").exists(), "{text}");
    write(
        "srcs/bothmod/module-info.java",
        "module bothmod { exports p; }\n",
    );
    std::fs::write(target.join("module-info.class"), b"not a class").unwrap();
    let (output, text) = run(&["srcs/bothmod/module-info.java", "srcs/bothmod/p/A.java"]);
    assert_eq!(exit_code(&output.status), Some(0), "{text}");
    assert_eq!(text, "");
    assert!(
        root.join("out/bothmod/module-info.class").is_file(),
        "{text}"
    );
    assert!(root.join("out/bothmod/p/A.class").is_file(), "{text}");
    std::fs::remove_dir_all(root.join("out")).ok();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root)
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args([
            "--mode=ecj",
            "--release",
            "8",
            "--module-source-path",
            "srcs",
            "-d",
            "out",
            "srcs/bothmod/module-info.java",
            "srcs/bothmod/p/A.java",
        ])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert_eq!(
        text,
        "'srcs/bothmod/module-info.java' does not belong to a module on the module source path\n"
    );
    assert!(!root.join("out").exists(), "{text}");
}

#[cfg(unix)]
#[test]
fn ecj_module_source_path_symlink_alias_name_mismatch_aborts() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "srcs/grp/sub/mod1/module-info.java",
        "module mod1 { exports demo; }\n",
    );
    write(
        "srcs/grp/sub/mod1/demo/D.java",
        "package demo;\npublic class D {}\n",
    );
    std::fs::create_dir_all(root.join("srcs/other")).unwrap();
    std::os::unix::fs::symlink("../grp/sub/mod1", root.join("srcs/other/aliasname")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root)
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args([
            "--mode=ecj",
            "--release",
            "25",
            "--module-source-path",
            "srcs",
            "-d",
            "out",
            "srcs/grp/sub/mod1/module-info.java",
            "srcs/grp/sub/mod1/demo/D.java",
        ])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert_eq!(
        text.replace("\r\n", "\n"),
        "module name mod1 does not match expected name aliasname\n"
    );
    assert!(!root.join("out").exists(), "{text}");
}

#[test]
fn ecj_release_below_host_with_release_only_system_fails_to_init_packages() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    if jdk.feature <= 8 {
        return;
    }
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::write(
        root.join("Hello.java"),
        "public class Hello {\n    public static void main(String[] args) {}\n}\n",
    )
    .unwrap();
    let home = root.join("fakehome");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("release"),
        format!("JAVA_VERSION=\"{}\"\n", jdk.feature),
    )
    .unwrap();
    let modules_home = root.join("moduleshome");
    std::fs::create_dir_all(modules_home.join("lib")).unwrap();
    std::fs::write(
        modules_home.join("release"),
        format!("JAVA_VERSION=\"{}\"\n", jdk.feature),
    )
    .unwrap();
    std::fs::write(modules_home.join("lib/modules"), "").unwrap();
    let run = |release: Option<String>, system: &std::path::Path| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        command
            .current_dir(root)
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .arg("--mode=ecj");
        if let Some(release) = &release {
            command.args(["--release", release]);
        }
        command
            .arg("--system")
            .arg(system)
            .arg("Hello.java")
            .output()
            .unwrap()
    };
    let sep = if cfg!(windows) { "\\" } else { "/" };
    for system in [&home, &modules_home] {
        let output = run(Some("8".to_string()), system);
        let text = decode(&output.stderr) + &decode(&output.stdout);
        assert_eq!(exit_code(&output.status), Some(255), "{text}");
        assert_eq!(
            text,
            format!(
                "Failed to init packages for {}{sep}lib{sep}jrt-fs.jar\n",
                system.display()
            )
        );
    }
    for release in [None, Some(jdk.feature.to_string())] {
        let output = run(release, &home);
        let text = decode(&output.stderr) + &decode(&output.stdout);
        assert_eq!(exit_code(&output.status), Some(255), "{text}");
        assert_eq!(
            text,
            format!(
                "invalid location for system libraries: {}\n",
                home.display()
            )
        );
    }
}

#[test]
fn ecj_system_failure_without_classpath_has_no_pending_errors() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    if jdk.feature <= 8 {
        return;
    }
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::write(root.join("Hello.java"), "public class Hello {}\n").unwrap();
    let home = root.join("fakehome");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("release"),
        format!("JAVA_VERSION=\"{}\"\n", jdk.feature),
    )
    .unwrap();
    let sep = if cfg!(windows) { "\\" } else { "/" };
    let home_text = home.display().to_string();
    let invalid_home = format!("invalid location for system libraries: {home_text}\n");
    let failed_home = format!("Failed to init packages for {home_text}{sep}lib{sep}jrt-fs.jar\n");
    let feature = jdk.feature.to_string();
    let jar_home = root.join("jarhome");
    std::fs::create_dir_all(jar_home.join("lib")).unwrap();
    std::fs::write(
        jar_home.join("release"),
        format!("JAVA_VERSION=\"{}\"\n", jdk.feature),
    )
    .unwrap();
    std::fs::write(jar_home.join("lib").join("jrt-fs.jar"), "").unwrap();
    let jar_text = jar_home.display().to_string();
    let jar_invalid = format!("invalid location for system libraries: {jar_text}\n");
    let bogus = "invalid warning token: 'bogus'. Ignoring warning and compiling\n";
    let no_classpath = "no classpath defined, using default directory instead\n";
    let real_home = root.join("realjarhome");
    std::fs::create_dir_all(real_home.join("lib")).unwrap();
    std::fs::write(
        real_home.join("release"),
        format!("JAVA_VERSION=\"{}\"\n", jdk.feature),
    )
    .unwrap();
    let real_jar = jdk.home.join("lib").join("jrt-fs.jar");
    let has_real_jar = real_jar.is_file();
    if has_real_jar {
        std::fs::copy(&real_jar, real_home.join("lib").join("jrt-fs.jar")).unwrap();
    }
    let real_text = real_home.display().to_string();
    let real_invalid = format!("invalid location for system libraries: {real_text}\n");
    let mut cases: Vec<(Vec<&str>, &str, String)> = vec![
        (vec!["--system", &home_text], "", invalid_home.clone()),
        (
            vec!["--release", "8", "--system", &home_text],
            "",
            failed_home.clone(),
        ),
        (
            vec!["--release", &feature, "--system", &home_text],
            "",
            invalid_home.clone(),
        ),
        (
            vec!["-warn:bogus", "--system", &home_text],
            "",
            invalid_home.clone(),
        ),
        (
            vec!["--release", "8", "-warn:bogus", "--system", &home_text],
            "",
            failed_home.clone(),
        ),
        (
            vec!["-cp", "nosuch.jar", "--system", &home_text],
            "",
            invalid_home.clone(),
        ),
        (
            vec![
                "-encoding",
                "UTF-8",
                "-encoding",
                "ISO-8859-1",
                "--system",
                &home_text,
            ],
            "Found encoding ISO-8859-1. A different encoding was specified: UTF-8\n",
            invalid_home.clone(),
        ),
        (vec!["-cp", ".", "--system", &home_text], "", invalid_home),
        (
            vec!["--system", "nosuchhome"],
            "",
            "invalid location for system libraries: nosuchhome\n".to_string(),
        ),
        (
            vec!["-warn:bogus", "--system", "nosuchhome"],
            "",
            "invalid location for system libraries: nosuchhome\n".to_string(),
        ),
        (
            vec!["--system", "none"],
            "",
            "invalid location for system libraries: none\n".to_string(),
        ),
        (
            vec!["--system", &jar_text],
            "",
            format!("{no_classpath}{jar_invalid}"),
        ),
        (
            vec!["-warn:bogus", "--system", &jar_text],
            "",
            format!("{bogus}{no_classpath}{jar_invalid}"),
        ),
        (
            vec!["--release", "8", "-warn:bogus", "--system", &jar_text],
            "",
            format!("{bogus}{no_classpath}{jar_invalid}"),
        ),
        (
            vec!["--release", &feature, "-warn:bogus", "--system", &jar_text],
            "",
            format!("{bogus}{no_classpath}{jar_invalid}"),
        ),
        (
            vec!["-cp", ".", "-warn:bogus", "--system", &jar_text],
            "",
            format!("{bogus}{jar_invalid}"),
        ),
        (
            vec![
                "-encoding",
                "UTF-8",
                "-encoding",
                "ISO-8859-1",
                "-warn:bogus",
                "--system",
                &jar_text,
            ],
            "Found encoding ISO-8859-1. A different encoding was specified: UTF-8\nMultiple encoding specified: ISO-8859-1, UTF-8. The default encoding has been set to ISO-8859-1\n",
            format!("{bogus}{no_classpath}{jar_invalid}"),
        ),
    ];
    if has_real_jar {
        cases.push((
            vec!["-warn:bogus", "--system", &real_text],
            "",
            real_invalid.clone(),
        ));
        cases.push((
            vec!["--release", "8", "-warn:bogus", "--system", &real_text],
            "",
            real_invalid.clone(),
        ));
        cases.push((
            vec![
                "-encoding",
                "UTF-8",
                "-encoding",
                "ISO-8859-1",
                "-warn:bogus",
                "--system",
                &real_text,
            ],
            "Found encoding ISO-8859-1. A different encoding was specified: UTF-8\n",
            real_invalid,
        ));
    }
    for (args, stdout, stderr) in &cases {
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(root)
            .env("JAVA_HOME", &jdk.home)
            .env_remove("CLASSPATH")
            .arg("--mode=ecj")
            .args(args)
            .arg("Hello.java")
            .output()
            .unwrap();
        let out = decode(&output.stdout);
        let err = decode(&output.stderr);
        assert_eq!(exit_code(&output.status), Some(255), "{args:?}: {out}{err}");
        assert_eq!(&out, stdout, "{args:?}");
        assert_eq!(&err, stderr, "{args:?}");
    }
}

#[test]
fn ecj_system_path_forms_match_java_file_paths() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    if jdk.feature <= 8 {
        return;
    }
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::write(root.join("Hello.java"), "public class Hello {}\n").unwrap();
    std::fs::create_dir_all(root.join("fakehome")).unwrap();
    std::fs::write(
        root.join("fakehome/release"),
        format!("JAVA_VERSION=\"{}\"\n", jdk.feature),
    )
    .unwrap();
    std::fs::create_dir_all(root.join("sub")).unwrap();
    let root_text = if cfg!(windows) {
        root.display().to_string()
    } else {
        std::fs::canonicalize(root)
            .unwrap_or_else(|_| root.to_path_buf())
            .display()
            .to_string()
    };
    let sep = if cfg!(windows) { "\\" } else { "/" };
    let clean = format!("{root_text}{sep}fakehome");
    let dotted = format!("{root_text}{sep}.{sep}fakehome");
    let abs_clean = clean.clone();
    let abs_dot = format!("{root_text}/./fakehome");
    let abs_double = format!("{root_text}//fakehome");
    let abs_dotdot = format!("{root_text}/sub/../fakehome");
    let jrt = |home: &str| format!("{home}{sep}lib{sep}jrt-fs.jar");
    let run = |cwd: &std::path::Path, release: bool, system: &str, source: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        command
            .current_dir(cwd)
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .arg("--mode=ecj");
        if release {
            command.args(["--release", "8"]);
        }
        command
            .arg("--system")
            .arg(system)
            .arg(source)
            .output()
            .unwrap()
    };
    let combined = |output: &std::process::Output| decode(&output.stderr) + &decode(&output.stdout);
    let jrt_forms: &[(&str, String)] = &[
        ("fakehome", jrt(&clean)),
        ("./fakehome", jrt(&dotted)),
        (".//fakehome", jrt(&dotted)),
        ("fakehome//", jrt(&clean)),
        ("fakehome/.", jrt(&format!("{clean}{sep}."))),
        (abs_clean.as_str(), jrt(&clean)),
        (abs_dot.as_str(), jrt(&dotted)),
        (abs_double.as_str(), jrt(&clean)),
        (
            abs_dotdot.as_str(),
            jrt(&format!("{root_text}{sep}sub{sep}..{sep}fakehome")),
        ),
    ];
    for (system, expected) in jrt_forms {
        let output = run(root, true, system, "Hello.java");
        let text = combined(&output);
        assert_eq!(exit_code(&output.status), Some(255), "{text}");
        assert_eq!(text, format!("Failed to init packages for {expected}\n"));
    }
    let output = run(&root.join("sub"), true, "../fakehome", "../Hello.java");
    let text = combined(&output);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert_eq!(
        text,
        format!(
            "Failed to init packages for {root_text}{sep}sub{sep}..{sep}fakehome{sep}lib{sep}jrt-fs.jar\n"
        )
    );
    let boot_forms: &[(&str, String)] = &[
        ("fakehome", "fakehome".to_string()),
        ("./fakehome", format!(".{sep}fakehome")),
        (".//fakehome", format!(".{sep}fakehome")),
        ("fakehome//", "fakehome".to_string()),
        ("fakehome/.", format!("fakehome{sep}.")),
        ("fakehome/./", format!("fakehome{sep}.")),
        (abs_clean.as_str(), clean.clone()),
        (abs_dot.as_str(), dotted.clone()),
        (abs_double.as_str(), clean.clone()),
        (
            abs_dotdot.as_str(),
            format!("{root_text}{sep}sub{sep}..{sep}fakehome"),
        ),
    ];
    for (system, expected) in boot_forms {
        let output = run(root, false, system, "Hello.java");
        let text = combined(&output);
        assert_eq!(exit_code(&output.status), Some(255), "{text}");
        assert_eq!(
            text,
            format!("invalid location for system libraries: {expected}\n")
        );
    }
    let output = run(&root.join("sub"), false, "../fakehome", "../Hello.java");
    let text = combined(&output);
    assert_eq!(exit_code(&output.status), Some(255), "{text}");
    assert_eq!(
        text,
        format!("invalid location for system libraries: ..{sep}fakehome\n")
    );
    let abs_missing_dot = format!("{root_text}/./missinghome");
    for system in [
        "./missinghome",
        ".//missinghome",
        "miss//inghome",
        abs_missing_dot.as_str(),
    ] {
        let output = run(root, false, system, "Hello.java");
        let text = combined(&output);
        assert!(!output.status.success(), "{text}");
        assert_eq!(
            text,
            format!("invalid location for system libraries: {system}\n")
        );
    }
}

#[test]
fn ecj_system_none_alone_is_an_invalid_location() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("Plain.java"), "public class Plain {}\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env_remove("CLASSPATH")
        .args(["--mode=ecj", "--system", "none", "-d", "out", "Plain.java"])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert!(!output.status.success(), "{text}");
    assert!(
        text.contains("invalid location for system libraries: none"),
        "{text}"
    );
    assert!(!text.contains("1 problem"), "{text}");
    assert!(!text.contains("internal compiler error"), "{text}");
    assert!(!work.path().join("out/Plain.class").exists(), "{text}");
}

#[test]
fn ecj_release8_with_bootclasspath_compiles() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("Plain.java"), "public class Plain {}\n").unwrap();
    let boot = work.path().display().to_string();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env_remove("CLASSPATH")
        .args([
            "--mode=ecj",
            "--release",
            "8",
            "-bootclasspath",
            boot.as_str(),
            "-d",
            "out",
            "Plain.java",
        ])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert!(output.status.success(), "{text}");
    assert!(
        !text.contains("is not supported when --release is used"),
        "{text}"
    );
    let class = std::fs::read(work.path().join("out/Plain.class")).unwrap();
    assert_eq!(u16::from_be_bytes([class[6], class[7]]), 52);
}

#[test]
fn ecj_release_with_valid_system_compiles() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("Plain.java"), "public class Plain {}\n").unwrap();
    let release = jdk.feature.to_string();
    let home = jdk.home.display().to_string();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env_remove("CLASSPATH")
        .args([
            "--mode=ecj",
            "--release",
            release.as_str(),
            "--system",
            home.as_str(),
            "-d",
            "out",
            "Plain.java",
        ])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert!(output.status.success(), "{text}");
    assert!(
        !text.contains("is not supported when --release is used"),
        "{text}"
    );
    assert!(!text.contains("invalid location"), "{text}");
    assert!(work.path().join("out/Plain.class").exists(), "{text}");
}

#[test]
fn ecj_system_newer_than_host_jdk_compiles() {
    let jdks = jdk::discover();
    let Some(system) = jdks
        .iter()
        .filter(|j| (9..=27).contains(&j.feature))
        .max_by_key(|j| j.feature)
    else {
        return;
    };
    let Some(host) = jdks
        .iter()
        .filter(|j| j.feature >= 9 && j.feature < system.feature)
        .max_by_key(|j| j.feature)
    else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("Plain.java"), "public class Plain {}\n").unwrap();
    let home = system.home.display().to_string();
    let cases: [(Option<u32>, u16); 3] = [
        (None, 52),
        (Some(host.feature), (44 + host.feature) as u16),
        (Some(system.feature), (44 + system.feature) as u16),
    ];
    for (index, (release, major)) in cases.iter().enumerate() {
        let out = format!("out{index}");
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        command
            .current_dir(work.path())
            .env("JAVA_HOME", &host.home)
            .env_remove("CLASSPATH")
            .args(["--mode=ecj", "--system", home.as_str(), "-d", out.as_str()]);
        if let Some(release) = release {
            let value = release.to_string();
            command.args(["--release", value.as_str()]);
        }
        let output = command.arg("Plain.java").output().unwrap();
        let text = decode(&output.stderr) + &decode(&output.stdout);
        assert!(output.status.success(), "{text}");
        let class = std::fs::read(work.path().join(&out).join("Plain.class")).unwrap();
        assert_eq!(u16::from_be_bytes([class[6], class[7]]), *major, "{text}");
    }
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &host.home)
        .env_remove("CLASSPATH")
        .args(["--system", home.as_str(), "-d", "out-javac", "Plain.java"])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert!(!output.status.success(), "{text}");
    assert!(
        text.contains(&format!(
            "class file has wrong version {}.0, should be {}.0",
            44 + system.feature,
            44 + host.feature
        )),
        "{text}"
    );
}

#[test]
fn ecj_release8_with_valid_system_compiles() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("Plain.java"), "public class Plain {}\n").unwrap();
    let home = jdk.home.display().to_string();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env_remove("CLASSPATH")
        .args([
            "--mode=ecj",
            "--release",
            "8",
            "--system",
            home.as_str(),
            "-d",
            "out",
            "Plain.java",
        ])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert!(output.status.success(), "{text}");
    let class = std::fs::read(work.path().join("out/Plain.class")).unwrap();
    assert_eq!(u16::from_be_bytes([class[6], class[7]]), 52);
}

#[test]
fn ecj_upgrade_module_path_is_unrecognized_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("Plain.java"), "public class Plain {}\n").unwrap();
    for upgrade in [
        "--upgrade-module-path".to_string(),
        format!(
            "--upgrade-module-path={}",
            work.path().join("mods").display()
        ),
    ] {
        let mut args = vec!["--mode=ecj", "--release", "21"];
        if upgrade == "--upgrade-module-path" {
            args.push("--upgrade-module-path");
            args.push("mods");
        } else {
            args.push(&upgrade);
        }
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env_remove("CLASSPATH")
            .args(&args)
            .args(["-d", "out", "Plain.java"])
            .output()
            .unwrap();
        let text = decode(&output.stderr) + &decode(&output.stdout);
        assert_eq!(exit_code(&output.status), Some(255), "{text}");
        assert!(
            text.lines()
                .any(|line| line == "Unrecognized option : --upgrade-module-path"),
            "{text}"
        );
        assert!(!work.path().join("out/Plain.class").exists(), "{text}");
    }
}

fn ecj_full_text(file_name: &str, source: &str) -> Option<String> {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return None;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join(file_name), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--mode=ecj", "--release", "21", "-d", "none", file_name])
        .output()
        .unwrap();
    Some(normalize_paths(
        decode(&output.stdout) + &decode(&output.stderr),
        work.path(),
    ))
}

#[test]
fn hierarchy_cycles_read_like_ecj() {
    let expected = |lines: &[&str]| -> String {
        let mut text = lines.join("\n");
        text.push('\n');
        text
    };
    let Some(text) = ecj_full_text(
        "D1.java",
        "class A extends B {}\nclass B extends A {}\nclass C extends B {}\nclass D extends C {}\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in D1.java (at line 1)",
            "\tclass A extends B {}",
            "\t      ^",
            "The hierarchy of the type A is inconsistent",
            "----------",
            "2. ERROR in D1.java (at line 2)",
            "\tclass B extends A {}",
            "\t                ^",
            "Cycle detected: a cycle exists in the type hierarchy between B and A",
            "----------",
            "3. ERROR in D1.java (at line 3)",
            "\tclass C extends B {}",
            "\t      ^",
            "The hierarchy of the type C is inconsistent",
            "----------",
            "4. ERROR in D1.java (at line 4)",
            "\tclass D extends C {}",
            "\t      ^",
            "The hierarchy of the type D is inconsistent",
            "----------",
            "4 problems (4 errors)",
        ])
    );
    let Some(text) = ecj_full_text(
        "D5.java",
        "interface A extends C {}\ninterface B extends C {}\ninterface C extends A, B {}\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in D5.java (at line 1)",
            "\tinterface A extends C {}",
            "\t          ^",
            "The hierarchy of the type A is inconsistent",
            "----------",
            "2. ERROR in D5.java (at line 2)",
            "\tinterface B extends C {}",
            "\t                    ^",
            "Cycle detected: a cycle exists in the type hierarchy between B and C",
            "----------",
            "3. ERROR in D5.java (at line 3)",
            "\tinterface C extends A, B {}",
            "\t                    ^",
            "Cycle detected: a cycle exists in the type hierarchy between C and A",
            "----------",
            "3 problems (3 errors)",
        ])
    );
    let Some(text) = ecj_full_text(
        "D7.java",
        "class Outer {\n  static class A extends Outer.B {}\n  static class B extends Outer.A {}\n}\nclass C extends Outer.A {}\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in D7.java (at line 2)",
            "\tstatic class A extends Outer.B {}",
            "\t             ^",
            "The hierarchy of the type A is inconsistent",
            "----------",
            "2. ERROR in D7.java (at line 3)",
            "\tstatic class B extends Outer.A {}",
            "\t                       ^^^^^^^",
            "Cycle detected: a cycle exists in the type hierarchy between Outer.B and Outer.A",
            "----------",
            "3. ERROR in D7.java (at line 5)",
            "\tclass C extends Outer.A {}",
            "\t      ^",
            "The hierarchy of the type C is inconsistent",
            "----------",
            "3 problems (3 errors)",
        ])
    );
    assert!(!text.contains("cannot be resolved"), "{text}");
    assert!(!text.contains("cannot find"), "{text}");
    let Some(text) = ecj_full_text(
        "REV.java",
        "interface I1 extends K1 {}\ninterface K1 extends I1 {}\ninterface P1 extends P1 {}\ninterface P2 extends P2 {}\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in REV.java (at line 1)",
            "\tinterface I1 extends K1 {}",
            "\t          ^^",
            "The hierarchy of the type I1 is inconsistent",
            "----------",
            "2. ERROR in REV.java (at line 2)",
            "\tinterface K1 extends I1 {}",
            "\t                     ^^",
            "Cycle detected: a cycle exists in the type hierarchy between K1 and I1",
            "----------",
            "3. ERROR in REV.java (at line 3)",
            "\tinterface P1 extends P1 {}",
            "\t                     ^^",
            "Cycle detected: the type P1 cannot extend/implement itself or one of its own member types",
            "----------",
            "4. ERROR in REV.java (at line 4)",
            "\tinterface P2 extends P2 {}",
            "\t                     ^^",
            "Cycle detected: the type P2 cannot extend/implement itself or one of its own member types",
            "----------",
            "4 problems (4 errors)",
        ])
    );
    let Some(text) = ecj_full_text(
        "DENSE.java",
        "interface C extends C, A {}\ninterface A extends C, A {}\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in DENSE.java (at line 1)",
            "\tinterface C extends C, A {}",
            "\t                    ^",
            "Cycle detected: the type C cannot extend/implement itself or one of its own member types",
            "----------",
            "2. ERROR in DENSE.java (at line 2)",
            "\tinterface A extends C, A {}",
            "\t                    ^",
            "Cycle detected: a cycle exists in the type hierarchy between A and C",
            "----------",
            "3. ERROR in DENSE.java (at line 2)",
            "\tinterface A extends C, A {}",
            "\t                       ^",
            "Cycle detected: the type A cannot extend/implement itself or one of its own member types",
            "----------",
            "3 problems (3 errors)",
        ])
    );
    let Some(text) = ecj_full_text(
        "D7v3.java",
        "class Outer {\n  static class B extends Outer.A {}\n  static class A extends Outer.B {}\n  static class C extends Outer.B {}\n}\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in D7v3.java (at line 2)",
            "\tstatic class B extends Outer.A {}",
            "\t                       ^^^^^^^",
            "Cycle detected: a cycle exists in the type hierarchy between Outer.B and Outer.A",
            "----------",
            "2. ERROR in D7v3.java (at line 3)",
            "\tstatic class A extends Outer.B {}",
            "\t             ^",
            "The hierarchy of the type A is inconsistent",
            "----------",
            "3. ERROR in D7v3.java (at line 4)",
            "\tstatic class C extends Outer.B {}",
            "\t             ^",
            "The hierarchy of the type C is inconsistent",
            "----------",
            "3 problems (3 errors)",
        ])
    );
    let Some(text) = ecj_full_text(
        "D7v6.java",
        "class Outer {\n  static class C extends Outer.B {}\n  static class A extends Outer.B {}\n  static class B extends Outer.A {}\n}\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in D7v6.java (at line 2)",
            "\tstatic class C extends Outer.B {}",
            "\t             ^",
            "The hierarchy of the type C is inconsistent",
            "----------",
            "2. ERROR in D7v6.java (at line 3)",
            "\tstatic class A extends Outer.B {}",
            "\t             ^",
            "The hierarchy of the type A is inconsistent",
            "----------",
            "3. ERROR in D7v6.java (at line 4)",
            "\tstatic class B extends Outer.A {}",
            "\t                       ^^^^^^^",
            "Cycle detected: a cycle exists in the type hierarchy between Outer.B and Outer.A",
            "----------",
            "3 problems (3 errors)",
        ])
    );
    let Some(text) = ecj_full_text(
        "Q1.java",
        "class Outer extends Outer.A {\n  static class A extends Outer.B {}\n  static class B {}\n}\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in Q1.java (at line 1)",
            "\tclass Outer extends Outer.A {",
            "\t                    ^^^^^^^",
            "Cycle detected: the type Outer cannot extend/implement itself or one of its own member types",
            "----------",
            "2. ERROR in Q1.java (at line 2)",
            "\tstatic class A extends Outer.B {}",
            "\t             ^",
            "The hierarchy of the type A is inconsistent",
            "----------",
            "2 problems (2 errors)",
        ])
    );
    let Some(text) = ecj_full_text(
        "QA.java",
        "class X extends Outer.B {}\nclass Outer extends Outer.A {\n  static class A extends Outer.B {}\n  static class B {}\n}\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in QA.java (at line 1)",
            "\tclass X extends Outer.B {}",
            "\t      ^",
            "The hierarchy of the type X is inconsistent",
            "----------",
            "2. ERROR in QA.java (at line 2)",
            "\tclass Outer extends Outer.A {",
            "\t                    ^^^^^^^",
            "Cycle detected: the type Outer cannot extend/implement itself or one of its own member types",
            "----------",
            "3. ERROR in QA.java (at line 3)",
            "\tstatic class A extends Outer.B {}",
            "\t             ^",
            "The hierarchy of the type A is inconsistent",
            "----------",
            "3 problems (3 errors)",
        ])
    );
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
    };
    let javac = jdk
        .home
        .join("bin")
        .join(if cfg!(windows) { "javac.exe" } else { "javac" });
    write("stub/Src.java", "class Src {}\n");
    write(
        "stub/BinOuter.java",
        "class BinOuter extends Src {\n  static class Inner {}\n}\n",
    );
    let output = Command::new(&javac)
        .current_dir(root)
        .args(["-d", "lib", "stub/Src.java", "stub/BinOuter.java"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", decode(&output.stderr));
    let run = |file_name: &str, source: &str| -> String {
        write(file_name, source);
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(root)
            .env("JAVA_HOME", &jdk.home)
            .args([
                "--mode=ecj",
                "--release",
                "21",
                "-cp",
                "lib",
                "-d",
                "none",
                file_name,
            ])
            .output()
            .unwrap();
        normalize_paths(decode(&output.stdout) + &decode(&output.stderr), root)
    };
    assert_eq!(
        run(
            "QB.java",
            "class Src extends BinOuter {}\nclass X extends BinOuter.Inner {}\n"
        ),
        "----------\n1. ERROR in QB.java (at line 1)\n\tclass Src extends BinOuter {}\n\t                  ^^^^^^^^\nCycle detected: a cycle exists in the type hierarchy between Src and BinOuter\n----------\n2. ERROR in QB.java (at line 2)\n\tclass X extends BinOuter.Inner {}\n\t      ^\nThe hierarchy of the type X is inconsistent\n----------\n2 problems (2 errors)\n"
    );
    assert_eq!(
        run(
            "QB2.java",
            "class X extends BinOuter.Inner {}\nclass Src extends BinOuter {}\n"
        ),
        "----------\n1. ERROR in QB2.java (at line 1)\n\tclass X extends BinOuter.Inner {}\n\t      ^\nThe hierarchy of the type X is inconsistent\n----------\n2. ERROR in QB2.java (at line 2)\n\tclass Src extends BinOuter {}\n\t                  ^^^^^^^^\nCycle detected: a cycle exists in the type hierarchy between Src and BinOuter\n----------\n2 problems (2 errors)\n"
    );
}

#[test]
fn cyclic_type_variables_read_like_ecj() {
    let expected = |lines: &[&str]| -> String {
        let mut text = lines.join("\n");
        text.push('\n');
        text
    };
    let Some(text) = ecj_full_text(
        "TV.java",
        "class C<T extends T> {}\nclass D<A extends B, B extends A> {}\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in TV.java (at line 1)",
            "\tclass C<T extends T> {}",
            "\t                  ^",
            "Cycle detected: the type T cannot extend/implement itself or one of its own member types",
            "----------",
            "2. ERROR in TV.java (at line 2)",
            "\tclass D<A extends B, B extends A> {}",
            "\t                               ^",
            "Cycle detected: a cycle exists in the type hierarchy between B and A",
            "----------",
            "2 problems (2 errors)",
        ])
    );
    let Some(text) = ecj_full_text(
        "TVA.java",
        "import java.lang.annotation.*;\n@Target({ElementType.TYPE_USE,ElementType.TYPE_PARAMETER}) @Retention(RetentionPolicy.RUNTIME) @interface AU {}\nclass C<A extends @AU B, B extends A> {}\n",
    ) else {
        return;
    };
    assert!(!text.contains("Cycle detected"), "{text}");
    assert!(!text.contains("ERROR"), "{text}");
    let Some(text) = ecj_full_text(
        "TVB.java",
        "import java.lang.annotation.*;\n@Target({ElementType.TYPE_USE,ElementType.TYPE_PARAMETER}) @Retention(RetentionPolicy.RUNTIME) @interface AU {}\nclass C<A extends B, B extends @AU A> {}\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in TVB.java (at line 3)",
            "\tclass C<A extends B, B extends @AU A> {}",
            "\t                               ^^^^^",
            "Cycle detected: a cycle exists in the type hierarchy between B and A",
            "----------",
            "1 problem (1 error)",
        ])
    );
}

#[test]
fn cyclic_type_variables_on_annotation_and_enum_read_like_ecj() {
    let expected = |lines: &[&str]| -> String {
        let mut text = lines.join("\n");
        text.push('\n');
        text
    };
    let Some(text) = ecj_full_text("AN1.java", "@interface A<T extends T> {}\n") else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in AN1.java (at line 1)",
            "\t@interface A<T extends T> {}",
            "\t             ^^^^^^^^^^^",
            "Syntax error, annotation declaration cannot have type parameters",
            "----------",
            "2. ERROR in AN1.java (at line 1)",
            "\t@interface A<T extends T> {}",
            "\t                       ^",
            "Cycle detected: the type T cannot extend/implement itself or one of its own member types",
            "----------",
            "2 problems (2 errors)",
        ])
    );
    let Some(text) = ecj_full_text("AN2.java", "@interface X<A extends B, B extends A> {}\n")
    else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in AN2.java (at line 1)",
            "\t@interface X<A extends B, B extends A> {}",
            "\t             ^^^^^^^^^^^^^^^^^^^^^^^^",
            "Syntax error, annotation declaration cannot have type parameters",
            "----------",
            "2. ERROR in AN2.java (at line 1)",
            "\t@interface X<A extends B, B extends A> {}",
            "\t                                    ^",
            "Cycle detected: a cycle exists in the type hierarchy between B and A",
            "----------",
            "2 problems (2 errors)",
        ])
    );
    let Some(text) = ecj_full_text("AN3.java", "@interface A<T extends Comparable<T>> {}\n") else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in AN3.java (at line 1)",
            "\t@interface A<T extends Comparable<T>> {}",
            "\t             ^^^^^^^^^^^^^^^^^^^^^^^",
            "Syntax error, annotation declaration cannot have type parameters",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let Some(text) = ecj_full_text(
        "AN4.java",
        "@interface A<T extends Comparable<T>> { T value(); }\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in AN4.java (at line 1)",
            "\t@interface A<T extends Comparable<T>> { T value(); }",
            "\t             ^^^^^^^^^^^^^^^^^^^^^^^",
            "Syntax error, annotation declaration cannot have type parameters",
            "----------",
            "2. ERROR in AN4.java (at line 1)",
            "\t@interface A<T extends Comparable<T>> { T value(); }",
            "\t                                        ^",
            "Invalid type T for the annotation attribute A<T>.value; only primitive type, String, Class, annotation, enumeration are permitted or 1-dimensional arrays thereof",
            "----------",
            "2 problems (2 errors)",
        ])
    );
    let Some(text) = ecj_full_text("EN1.java", "enum E<T extends T> { X }\n") else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in EN1.java (at line 1)",
            "\tenum E<T extends T> { X }",
            "\t       ^^^^^^^^^^^",
            "Syntax error, enum declaration cannot have type parameters",
            "----------",
            "2. ERROR in EN1.java (at line 1)",
            "\tenum E<T extends T> { X }",
            "\t                 ^",
            "Cycle detected: the type T cannot extend/implement itself or one of its own member types",
            "----------",
            "2 problems (2 errors)",
        ])
    );
    let Some(text) = ecj_full_text("EN2.java", "enum E<A extends B, B extends A> { X }\n") else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in EN2.java (at line 1)",
            "\tenum E<A extends B, B extends A> { X }",
            "\t       ^^^^^^^^^^^^^^^^^^^^^^^^",
            "Syntax error, enum declaration cannot have type parameters",
            "----------",
            "2. ERROR in EN2.java (at line 1)",
            "\tenum E<A extends B, B extends A> { X }",
            "\t                              ^",
            "Cycle detected: a cycle exists in the type hierarchy between B and A",
            "----------",
            "2 problems (2 errors)",
        ])
    );
    let Some(text) = ecj_full_text("EN3.java", "enum E<T extends Comparable<T>> { X }\n") else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in EN3.java (at line 1)",
            "\tenum E<T extends Comparable<T>> { X }",
            "\t       ^^^^^^^^^^^^^^^^^^^^^^^",
            "Syntax error, enum declaration cannot have type parameters",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let Some(text) = ecj_full_text("EN4.java", "enum E<T extends Comparable<T>> { X; T v; }\n")
    else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in EN4.java (at line 1)",
            "\tenum E<T extends Comparable<T>> { X; T v; }",
            "\t       ^^^^^^^^^^^^^^^^^^^^^^^",
            "Syntax error, enum declaration cannot have type parameters",
            "----------",
            "1 problem (1 error)",
        ])
    );
}

#[test]
fn final_supertype_cycles_read_like_ecj() {
    let expected = |lines: &[&str]| -> String {
        let mut text = lines.join("\n");
        text.push('\n');
        text
    };
    let Some(text) = ecj_full_text("F1.java", "final class A extends A {}\n") else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in F1.java (at line 1)",
            "\tfinal class A extends A {}",
            "\t                      ^",
            "Cycle detected: the type A cannot extend/implement itself or one of its own member types",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let Some(text) = ecj_full_text(
        "F2.java",
        "final class B extends A {} class A extends B {}\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in F2.java (at line 1)",
            "\tfinal class B extends A {} class A extends B {}",
            "\t            ^",
            "The hierarchy of the type B is inconsistent",
            "----------",
            "2. ERROR in F2.java (at line 1)",
            "\tfinal class B extends A {} class A extends B {}",
            "\t                                           ^",
            "Cycle detected: a cycle exists in the type hierarchy between A and B",
            "----------",
            "2 problems (2 errors)",
        ])
    );
    let Some(text) = ecj_full_text(
        "F3.java",
        "final class F{} class A extends F implements I{} interface I extends I{}\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in F3.java (at line 1)",
            "\tfinal class F{} class A extends F implements I{} interface I extends I{}",
            "\t                                ^",
            "The type A cannot subclass the final class F",
            "----------",
            "2. ERROR in F3.java (at line 1)",
            "\tfinal class F{} class A extends F implements I{} interface I extends I{}",
            "\t                                                                     ^",
            "Cycle detected: the type I cannot extend/implement itself or one of its own member types",
            "----------",
            "2 problems (2 errors)",
        ])
    );
    let Some(text) = ecj_full_text("W1.java", "final class F{} class A extends F{}\n") else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in W1.java (at line 1)",
            "\tfinal class F{} class A extends F{}",
            "\t                                ^",
            "The type A cannot subclass the final class F",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let Some(text) = ecj_full_text(
        "W2.java",
        "class A extends B {} final class F{} class B extends F {} class C extends A {}\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in W2.java (at line 1)",
            "\tclass A extends B {} final class F{} class B extends F {} class C extends A {}",
            "\t      ^",
            "The hierarchy of the type A is inconsistent",
            "----------",
            "2. ERROR in W2.java (at line 1)",
            "\tclass A extends B {} final class F{} class B extends F {} class C extends A {}",
            "\t                                                     ^",
            "The type B cannot subclass the final class F",
            "----------",
            "3. ERROR in W2.java (at line 1)",
            "\tclass A extends B {} final class F{} class B extends F {} class C extends A {}",
            "\t                                                                ^",
            "The hierarchy of the type C is inconsistent",
            "----------",
            "3 problems (3 errors)",
        ])
    );
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("F1.java"), "final class A extends A {}\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["-d", "none", "F1.java"])
        .output()
        .unwrap();
    let text = decode(&output.stdout) + &decode(&output.stderr);
    assert!(text.contains("cannot extend final class `A`"), "{text}");
    assert!(text.contains("cyclic inheritance involving `A`"), "{text}");
}

#[test]
fn binary_hierarchy_cycles_read_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
    };
    let javac = jdk
        .home
        .join("bin")
        .join(if cfg!(windows) { "javac.exe" } else { "javac" });
    let compile = |args: &[&str]| {
        let output = Command::new(&javac)
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", decode(&output.stderr));
    };
    write("stub-b/B.java", "class B {}\n");
    compile(&["-d", "stub-b-classes", "stub-b/B.java"]);
    write("a/A.java", "class A extends B {}\n");
    compile(&["-cp", "stub-b-classes", "-d", "a-classes", "a/A.java"]);
    write("stub-a/A.java", "class A {}\n");
    compile(&["-d", "stub-a-classes", "stub-a/A.java"]);
    write("b/B.java", "class B extends A {}\n");
    compile(&["-cp", "stub-a-classes", "-d", "b-classes", "b/B.java"]);
    std::fs::create_dir_all(root.join("lib")).unwrap();
    std::fs::copy(root.join("a-classes/A.class"), root.join("lib/A.class")).unwrap();
    std::fs::copy(root.join("b-classes/B.class"), root.join("lib/B.class")).unwrap();
    let run = |file_name: &str, source: &str, classpath: &str| -> String {
        write(file_name, source);
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(root)
            .env("JAVA_HOME", &jdk.home)
            .args([
                "--mode=ecj",
                "--release",
                "21",
                "-cp",
                classpath,
                "-d",
                "none",
                file_name,
            ])
            .output()
            .unwrap();
        normalize_paths(decode(&output.stdout) + &decode(&output.stderr), root)
    };
    assert_eq!(
        run("V1.java", "class A extends B {}\n", "lib"),
        "----------\n1. ERROR in V1.java (at line 1)\n\tclass A extends B {}\n\t                ^\nCycle detected: a cycle exists in the type hierarchy between A and B\n----------\n1 problem (1 error)\n"
    );
    assert_eq!(
        run("V3.java", "class C extends A {}\n", "lib"),
        "----------\n1. ERROR in V3.java (at line 1)\n\tclass C extends A {}\n\t      ^\nThe hierarchy of the type C is inconsistent\n----------\n1 problem (1 error)\n"
    );
    fn forged_class(this: &str, sup: &str, ifaces: &[&str], is_interface: bool) -> Vec<u8> {
        fn u2(v: u16) -> [u8; 2] {
            v.to_be_bytes()
        }
        fn utf8(s: &str) -> Vec<u8> {
            let mut entry = vec![1u8];
            entry.extend(u2(s.len() as u16));
            entry.extend(s.as_bytes());
            entry
        }
        let mut entries: Vec<Vec<u8>> = vec![
            utf8(this),
            {
                let mut e = vec![7u8];
                e.extend(u2(1));
                e
            },
            utf8(sup),
            {
                let mut e = vec![7u8];
                e.extend(u2(3));
                e
            },
            utf8("<init>"),
            utf8("()V"),
            {
                let mut e = vec![12u8];
                e.extend(u2(5));
                e.extend(u2(6));
                e
            },
            {
                let mut e = vec![10u8];
                e.extend(u2(4));
                e.extend(u2(7));
                e
            },
            utf8("Code"),
        ];
        let mut iface_idx = Vec::new();
        for it in ifaces {
            entries.push(utf8(it));
            let mut e = vec![7u8];
            e.extend(u2(entries.len() as u16));
            entries.push(e);
            iface_idx.push(entries.len() as u16);
        }
        let mut out: Vec<u8> = vec![0xca, 0xfe, 0xba, 0xbe];
        out.extend(u2(0));
        out.extend(u2(65));
        out.extend(u2(entries.len() as u16 + 1));
        for entry in &entries {
            out.extend(entry);
        }
        out.extend(u2(if is_interface { 0x0601 } else { 0x0021 }));
        out.extend(u2(2));
        out.extend(u2(4));
        out.extend(u2(iface_idx.len() as u16));
        for idx in &iface_idx {
            out.extend(u2(*idx));
        }
        if is_interface {
            out.extend(u2(0));
            out.extend(u2(0));
            out.extend(u2(0));
        } else {
            let code: [u8; 5] = [0x2a, 0xb7, 0, 8, 0xb1];
            let mut code_attr: Vec<u8> = Vec::new();
            code_attr.extend(u2(9));
            code_attr.extend(((2 + 2 + 4 + code.len() + 2 + 2) as u32).to_be_bytes());
            code_attr.extend(u2(1));
            code_attr.extend(u2(1));
            code_attr.extend((code.len() as u32).to_be_bytes());
            code_attr.extend(code);
            code_attr.extend(u2(0));
            code_attr.extend(u2(0));
            let mut meth: Vec<u8> = Vec::new();
            meth.extend(u2(1));
            meth.extend(u2(5));
            meth.extend(u2(6));
            meth.extend(u2(1));
            meth.extend(code_attr);
            out.extend(u2(0));
            out.extend(u2(1));
            out.extend(meth);
            out.extend(u2(0));
        }
        out
    }
    std::fs::create_dir_all(root.join("libdeep")).unwrap();
    let write_class = |name: &str, bytes: Vec<u8>| {
        std::fs::write(root.join(format!("libdeep/{name}.class")), bytes).unwrap();
    };
    for i in 0..253 {
        let next = if i + 1 < 253 {
            format!("D{}", i + 1)
        } else {
            "M".to_string()
        };
        write_class(
            &format!("D{i}"),
            forged_class(&format!("D{i}"), &next, &[], false),
        );
    }
    write_class("M", forged_class("M", "P", &[], false));
    write_class("P", forged_class("P", "Q", &[], false));
    write_class("Q", forged_class("Q", "T", &[], false));
    write_class("T", forged_class("T", "S", &[], false));
    write_class("R", forged_class("R", "D0", &["M"], false));
    assert_eq!(
        run("VDeep.java", "class S extends R {}\n", "libdeep"),
        "----------\n1. ERROR in VDeep.java (at line 1)\n\tclass S extends R {}\n\t                ^\nCycle detected: a cycle exists in the type hierarchy between S and T\n----------\n1 problem (1 error)\n"
    );
    assert_eq!(
        run("VShallow.java", "class S extends M {}\n", "libdeep"),
        "----------\n1. ERROR in VShallow.java (at line 1)\n\tclass S extends M {}\n\t                ^\nCycle detected: a cycle exists in the type hierarchy between S and T\n----------\n1 problem (1 error)\n"
    );
    std::fs::create_dir_all(root.join("libpure")).unwrap();
    let write_pure = |name: &str, bytes: Vec<u8>| {
        std::fs::write(root.join(format!("libpure/{name}.class")), bytes).unwrap();
    };
    for i in 0..253 {
        let next = if i + 1 < 253 {
            format!("D{}", i + 1)
        } else {
            "M".to_string()
        };
        write_pure(
            &format!("D{i}"),
            forged_class(&format!("D{i}"), &next, &[], false),
        );
    }
    write_pure("M", forged_class("M", "P", &[], false));
    write_pure("P", forged_class("P", "Q", &[], false));
    write_pure("Q", forged_class("Q", "T", &[], false));
    write_pure("T", forged_class("T", "S", &[], false));
    write_pure("R", forged_class("R", "D0", &[], false));
    assert_eq!(
        run("VPure.java", "class S extends R {}\n", "libpure"),
        "----------\n1. ERROR in VPure.java (at line 1)\n\tclass S extends R {}\n\t                ^\nCycle detected: a cycle exists in the type hierarchy between S and T\n----------\n1 problem (1 error)\n"
    );
    std::fs::create_dir_all(root.join("libalt")).unwrap();
    for (name, sup) in [("B0", "S1"), ("B1", "S2"), ("B2", "S0")] {
        std::fs::write(
            root.join(format!("libalt/{name}.class")),
            forged_class(name, sup, &[], false),
        )
        .unwrap();
    }
    assert_eq!(
        run(
            "VAlt.java",
            "class S0 extends B0 {}\nclass S1 extends B1 {}\nclass S2 extends B2 {}\n",
            "libalt"
        ),
        "----------\n1. ERROR in VAlt.java (at line 1)\n\tclass S0 extends B0 {}\n\t      ^^\nThe hierarchy of the type S0 is inconsistent\n----------\n2. ERROR in VAlt.java (at line 2)\n\tclass S1 extends B1 {}\n\t      ^^\nThe hierarchy of the type S1 is inconsistent\n----------\n3. ERROR in VAlt.java (at line 3)\n\tclass S2 extends B2 {}\n\t                 ^^\nCycle detected: a cycle exists in the type hierarchy between S2 and S0\n----------\n3 problems (3 errors)\n"
    );
}

#[test]
fn ecj_incorrectly_formatted_addon_options_are_plain_errors() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("Plain.java"), "public class Plain {}\n").unwrap();
    for (option, value) in [
        ("--add-exports", "bogus"),
        ("--add-exports", "/b=c"),
        ("--add-reads", "bogus"),
        ("--add-reads", "a="),
        ("--add-reads", "=b"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args(["--mode=ecj", option, value, "-d", "none", "Plain.java"])
            .output()
            .unwrap();
        let stderr = decode(&output.stderr);
        let stdout = decode(&output.stdout);
        assert_eq!(exit_code(&output.status), Some(255), "{stdout}{stderr}");
        assert_eq!(
            stderr,
            format!("incorrectly formatted option: {option} {value}\n")
        );
        assert_eq!(stdout, "");
    }
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args([
            "--mode=ecj",
            "--add-exports",
            "a/b=c",
            "--add-exports",
            "a/b=d",
            "-d",
            "none",
            "Plain.java",
        ])
        .output()
        .unwrap();
    let stderr = decode(&output.stderr);
    let stdout = decode(&output.stdout);
    assert_eq!(exit_code(&output.status), Some(255), "{stdout}{stderr}");
    assert_eq!(
        stderr,
        "can specify a package in a module only once with --add-export\n"
    );
    assert_eq!(stdout, "");
}

#[test]
fn ecj_addon_forms_accepted_by_extraction_compile() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("Plain.java"), "public class Plain {}\n").unwrap();
    for (option, value) in [
        ("--add-exports", "a/b"),
        ("--add-exports", "a/b="),
        ("--add-exports", "a/=c"),
        ("--add-reads", "a=b=c"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args(["--mode=ecj", option, value, "-d", "none", "Plain.java"])
            .output()
            .unwrap();
        let stderr = decode(&output.stderr);
        let stdout = decode(&output.stdout);
        assert_eq!(exit_code(&output.status), Some(0), "{stdout}{stderr}");
        assert_eq!(stderr, "");
        assert_eq!(stdout, "");
    }
}

#[test]
fn ecj_release_exports_from_system_modules_are_plain_errors() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("Plain.java"), "public class Plain {}\n").unwrap();
    for (release, module) in [("21", "java.base"), ("21", "jdk.jdi"), ("8", "java.base")] {
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args([
                "--mode=ecj",
                "--release",
                release,
                "--add-exports",
                &format!("{module}/java.lang=y"),
                "-d",
                "none",
                "Plain.java",
            ])
            .output()
            .unwrap();
        let stderr = decode(&output.stderr);
        let stdout = decode(&output.stdout);
        assert_eq!(exit_code(&output.status), Some(255), "{stdout}{stderr}");
        assert_eq!(
            stderr,
            format!(
                "Exporting a package from system module '{module}' is not allowed with --release\n"
            )
        );
        assert_eq!(stdout, "");
    }
}

#[test]
fn ecj_release_add_reads_on_system_module_compiles() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(work.path().join("mods/mod1")).unwrap();
    std::fs::write(
        work.path().join("mods/mod1/module-info.java"),
        "module mod1 {\n}\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args([
            "--mode=ecj",
            "--release",
            "21",
            "--add-reads",
            "java.base=mod1",
            "-d",
            "none",
            "mods/mod1/module-info.java",
        ])
        .output()
        .unwrap();
    let stderr = decode(&output.stderr);
    let stdout = decode(&output.stdout);
    assert_eq!(exit_code(&output.status), Some(0), "{stdout}{stderr}");
    assert_eq!(stderr, "");
    assert_eq!(stdout, "");
}

#[test]
fn ecj_unknown_root_modules_are_plain_errors() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(work.path().join("mods/mod1")).unwrap();
    std::fs::write(
        work.path().join("mods/mod1/module-info.java"),
        "module mod1 {\n}\n",
    )
    .unwrap();
    std::fs::write(work.path().join("Plain.java"), "public class Plain {}\n").unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args(args)
            .output()
            .unwrap();
        let stderr = decode(&output.stderr);
        let stdout = decode(&output.stdout);
        (exit_code(&output.status), stdout, stderr)
    };
    for args in [
        &[
            "--mode=ecj",
            "--release",
            "21",
            "--add-modules",
            "bogusmod",
            "-d",
            "none",
            "mods/mod1/module-info.java",
        ][..],
        &[
            "--mode=ecj",
            "--release",
            "21",
            "--add-modules",
            "bogusmod,bogus2",
            "-d",
            "none",
            "mods/mod1/module-info.java",
        ][..],
        &[
            "--mode=ecj",
            "--release",
            "21",
            "--limit-modules",
            "bogusmod",
            "-d",
            "none",
            "Plain.java",
        ][..],
    ] {
        let (code, stdout, stderr) = run(args);
        assert_eq!(code, Some(255), "{stdout}{stderr}");
        assert_eq!(stderr, "invalid module name: bogusmod\n");
        assert_eq!(stdout, "");
    }
    let (code, stdout, stderr) = run(&[
        "--mode=ecj",
        "--release",
        "21",
        "-proc:none",
        "--add-modules",
        "bogusmod",
        "-d",
        "none",
        "mods/mod1/module-info.java",
    ]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    assert_eq!(stderr, "");
    assert_eq!(stdout, "");
}

#[test]
fn ecj_multiple_encodings_warn_on_stdout_in_sorted_order() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("Plain.java"), "public class Plain {}\n").unwrap();
    let run = |encodings: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        command
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .arg("--mode=ecj");
        for encoding in encodings {
            command.args(["-encoding", encoding]);
        }
        let output = command.args(["-d", "none", "Plain.java"]).output().unwrap();
        let stderr = decode(&output.stderr);
        let stdout = decode(&output.stdout);
        (exit_code(&output.status), stdout, stderr)
    };
    let (code, stdout, stderr) = run(&["UTF-8", "ISO-8859-1"]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    assert_eq!(stderr, "");
    assert_eq!(
        stdout,
        "Found encoding ISO-8859-1. A different encoding was specified: UTF-8\nMultiple encoding specified: ISO-8859-1, UTF-8. The default encoding has been set to ISO-8859-1\n"
    );
    let (code, stdout, stderr) = run(&["UTF-8", "ISO-8859-1", "US-ASCII"]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    assert_eq!(stderr, "");
    assert_eq!(
        stdout,
        "Found encoding ISO-8859-1. A different encoding was specified: UTF-8\nFound encoding US-ASCII. Different encodings were specified: ISO-8859-1, UTF-8\nMultiple encoding specified: ISO-8859-1, US-ASCII, UTF-8. The default encoding has been set to US-ASCII\n"
    );
}

#[test]
fn ecj_missing_file_has_no_usage_trailer() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    for args in [
        &["--mode=ecj", "-d", "none", "Missing.java"][..],
        &[
            "--mode=ecj",
            "-d",
            "none",
            "Missing.java",
            "AlsoMissing.java",
        ][..],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args(args)
            .output()
            .unwrap();
        let stderr = decode(&output.stderr);
        let stdout = decode(&output.stdout);
        assert_eq!(exit_code(&output.status), Some(255), "{stdout}{stderr}");
        assert_eq!(stdout, "");
        assert_eq!(
            stderr,
            args[3..]
                .iter()
                .map(|file| format!("File {file} is missing\n"))
                .collect::<String>()
        );
    }
}

#[test]
fn local_type_hiding_messages_read_like_ecj() {
    let Some(lines) = ecj_problems(
        &[("X.java", "class X {\n<X> void foo() {\nclass X {}\n}\n}\n")],
        &["--release", "21"],
    ) else {
        return;
    };
    let messages: Vec<&str> = lines
        .iter()
        .map(String::as_str)
        .filter(|line| !line.contains("WARNING in "))
        .collect();
    assert_eq!(
        messages,
        [
            "The type parameter X is hiding the type X",
            "The nested type X is hiding the type parameter X of the generic method foo() of type X",
            "The nested type X cannot hide an enclosing type",
        ]
    );
}

#[test]
fn ecj_missing_declarator_id_before_equals_reports_expected_after_previous_token() {
    let id = "VariableDeclaratorId expected after this token";
    let cases: [(&str, Vec<String>); 14] = [
        (
            "public class T { int = 3; int ok; }\n",
            vec![format!("Syntax error on token \"int\", {id}")],
        ),
        (
            "public class T { String = \"x\"; int ok; }\n",
            vec![format!("Syntax error on token \"String\", {id}")],
        ),
        (
            "public class T { java.lang.String = \"x\"; int ok; }\n",
            vec![format!("Syntax error on token \"String\", {id}")],
        ),
        (
            "public class T { java.util.List<String> = null; int ok; }\n",
            vec![format!("Syntax error on token \">\", {id}")],
        ),
        (
            "public class T { int[] = null; int ok; }\n",
            vec![format!("Syntax error on token \"]\", {id}")],
        ),
        (
            "public class T { int ok, = 3; }\n",
            vec![format!("Syntax error on token \",\", {id}")],
        ),
        (
            "public interface T { int = 3; int ok = 1; }\n",
            vec![format!("Syntax error on token \"int\", {id}")],
        ),
        (
            "public class T { void m() { @Deprecated int = 3; } }\n",
            vec![format!("Syntax error on token \"int\", {id}")],
        ),
        (
            "public class T { void m() { final int = 3; } }\n",
            vec![format!("Syntax error on token \"int\", {id}")],
        ),
        (
            "public class T { void m() { java.util.List<String> = null; } }\n",
            vec![format!("Syntax error on token \">\", {id}")],
        ),
        (
            "public class T { void m() { for (final int = 0; true;) {} } }\n",
            vec![format!("Syntax error on token \"int\", {id}")],
        ),
        (
            "public class T { int =; }\n",
            vec!["Syntax error on token \"=\", invalid VariableDeclarator".to_string()],
        ),
        (
            "public class T { void m() { int =; } }\n",
            vec!["Syntax error on token \"=\", invalid VariableDeclarator".to_string()],
        ),
        (
            "public class T { void m() { java.util.List<String> =; } }\n",
            vec!["Syntax error on token \"=\", invalid VariableDeclarator".to_string()],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = "public class T { int = 3; int ok; }\n";
    std::fs::write(work.path().join("T.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--mode=ecj", "--release", "21", "-d", "none", "T.java"])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    let caret = format!(
        "\t{}^^^\nSyntax error on token \"int\", {id}",
        " ".repeat(source.find("int =").unwrap())
    );
    assert!(text.contains(&caret), "{text}");
    assert!(text.contains("1 problem (1 error)"), "{text}");
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--release", "21", "-d", "none", "T.java"])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert!(text.contains("expected <identifier>, found `=`"), "{text}");
}

#[test]
fn ecj_missing_parameter_name_reports_like_ecj_parser() {
    let class_body = "Syntax error, insert \"}\" to complete ClassBody";
    let delete_final = "Syntax error on token \"}\", delete this token";
    let delete_tokens = "Syntax error on tokens, delete these tokens";
    let formal =
        "Syntax error, insert \"... VariableDeclaratorId\" to complete FormalParameterList";
    let single =
        "Syntax error, insert \"... VariableDeclaratorId\" to complete SingleVariableDeclarator";
    let list = "Syntax error, insert \"... VariableDeclaratorId\" to complete SingleVariableDeclaratorList";
    let components =
        "Syntax error, insert \"... VariableDeclaratorId\" to complete RecordComponentsopt";
    let cases: [(&str, Vec<&str>); 12] = [
        (
            "public class T { void m(int) {} }\n",
            vec![class_body, formal, delete_final],
        ),
        (
            "public class T { void m(int = 3) {} }\n",
            vec![class_body, delete_tokens, delete_final],
        ),
        (
            "public class T { void m(int, int ok) {} }\n",
            vec![class_body, list, delete_final],
        ),
        (
            "public class T { void m(int ok, int) {} }\n",
            vec![class_body, single, delete_final],
        ),
        (
            "public class T { void m(int) throws RuntimeException {} }\n",
            vec![formal],
        ),
        (
            "public class T { T(int) {} }\n",
            vec![class_body, formal, delete_tokens, delete_final],
        ),
        (
            "public class T { T(int = 3) {} }\n",
            vec![
                class_body,
                delete_tokens,
                "Syntax error, insert \". class\" to complete Expression",
                "Syntax error on token \")\", ; expected",
                delete_final,
            ],
        ),
        ("public record T(int) {}\n", vec![components]),
        ("public record T(int = 3) {}\n", vec![delete_tokens]),
        ("public record T(String b, int) {}\n", vec![single]),
        ("public interface T { void m(int); }\n", vec![formal]),
        (
            "public class T { void m(int...) {} }\n",
            vec![
                class_body,
                "Syntax error on token \"...\", VariableDeclaratorId expected after this token",
                delete_final,
            ],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
}

#[test]
fn ecj_unnamed_lambda_parameter_with_block_body_reports_like_ecj_parser() {
    let tokens = "Syntax error on tokens, TypeElidedUnnamedFormalParameter expected instead";
    let insert_paren = "Syntax error, insert \")\" to complete Expression";
    let after_paren =
        "Syntax error on token \")\", TypeElidedUnnamedFormalParameter expected after this token";
    let delete_final_param = "Syntax error on token \"final\", delete this token";
    let delete_tokens = "Syntax error on tokens, delete these tokens";
    let elided_mods = "Syntax error, modifiers and annotations are not allowed for the lambda parameter String as its type is elided";
    let type_annotations = "Syntax error, type annotations are illegal here";
    let formal_insert =
        "Syntax error, insert \"... VariableDeclaratorId\" to complete FormalParameterList";
    let eq_anchor = "Syntax error on token \"=\", ( expected after this token";
    let varargs_name =
        "Syntax error on token \"...\", VariableDeclaratorId expected after this token";
    let delete_comma = "Syntax error on token \",\", delete this token";
    let cases: [(&str, Vec<&str>); 19] = [
        (
            "public class T { void m() { java.util.function.Consumer<Integer> c = (int) -> {}; } }\n",
            vec![tokens, insert_paren],
        ),
        (
            "public class T { void m() { java.util.function.Consumer<int[]> c = (int[]) -> {}; } }\n",
            vec![tokens, insert_paren],
        ),
        (
            "public class T { void m() { java.util.function.IntConsumer c = (@Deprecated int) -> {}; } }\n",
            vec![tokens, insert_paren],
        ),
        (
            "public class T { interface F { void apply(int... a); } void m() { F f = (int...) -> {}; } }\n",
            vec![tokens, insert_paren],
        ),
        (
            "public class T { void m() { java.util.function.IntConsumer c = (final int) -> {}; } }\n",
            vec![delete_final_param, tokens, insert_paren],
        ),
        (
            "public class T { interface F { void apply(int i, long j); } void m() { F f = (int, long) -> {}; } }\n",
            vec![tokens, insert_paren],
        ),
        (
            "public class T { void m() { java.util.function.Consumer<java.util.List<String>> c = (java.util.List<String>) -> {}; } }\n",
            vec![after_paren],
        ),
        (
            "public class T { void m() { java.util.function.Consumer<String> c = (java.lang.String) -> {}; } }\n",
            vec![after_paren],
        ),
        (
            "public class T { void m() { java.util.function.Consumer<String[]> c = (String...) -> {}; } }\n",
            vec![delete_tokens, insert_paren],
        ),
        (
            "public class T { void m() { java.util.function.Consumer<String[]> c = (java.lang.String...) -> {}; } }\n",
            vec![tokens, insert_paren],
        ),
        (
            "public class T { void m() { java.util.function.Consumer<String[]> c = (final String...) -> {}; } }\n",
            vec![eq_anchor, varargs_name],
        ),
        (
            "public class T { void m() { java.util.function.Consumer<String[]> c = (@Deprecated String...) -> {}; } }\n",
            vec![eq_anchor, type_annotations, varargs_name],
        ),
        (
            "public class T { void m() { java.util.function.Consumer<String> c = (final String) -> {}; } }\n",
            vec![elided_mods],
        ),
        (
            "public class T { void m() { java.util.function.Consumer<String> c = (@Deprecated String) -> {}; } }\n",
            vec![elided_mods],
        ),
        (
            "public class T { interface F { void apply(String s, Integer i); } void m() { F f = (final String, Integer) -> {}; } }\n",
            vec![elided_mods],
        ),
        (
            "public class T { interface F { void apply(int i, String s); } void m() { F f = (int, String) -> {}; } }\n",
            vec![
                tokens,
                "Syntax error on token \",\", & expected",
                insert_paren,
            ],
        ),
        (
            "public class T { void m() { java.util.function.IntConsumer c = (@Deprecated final int) -> {}; } }\n",
            vec![eq_anchor, formal_insert],
        ),
        (
            "public class T { void m() { java.util.function.Consumer<String[]> c = (@Deprecated final String[]) -> {}; } }\n",
            vec![eq_anchor, formal_insert],
        ),
        (
            "public class T { interface F { void apply(int i, String s); } void m() { F f = (@Deprecated final int, String) -> {}; } }\n",
            vec![eq_anchor, delete_comma],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
}

#[test]
fn ecj_unnamed_lambda_expression_repairs_preserve_ranges() {
    ecj_exact(
        r#"class T {
void m0() { Object o = (int[]...) -> 1; }
void m1() { Object o = (int @Deprecated []...) -> 1; }
void m2() { Object o = (String @Deprecated [][], int) -> "s"; }
void m3() { Object o = (int) -> x -> x; }
void m4() { Object o = (int) -> i=2; }
void m5() { Object o = (String [] @Deprecated [], int) -> "s"; }
void m6() { Object o = (int) -> x == y; }
}
"#,
        r#"----------
1. ERROR in T.java (at line 2)
	void m0() { Object o = (int[]...) -> 1; }
	                       ^^^^^^^^^^
Syntax error on tokens, TypeElidedUnnamedFormalParameter expected instead
----------
2. ERROR in T.java (at line 3)
	void m1() { Object o = (int @Deprecated []...) -> 1; }
	                       ^^^^^^^^^^^^^^^^^^^^^^^
Syntax error on tokens, TypeElidedUnnamedFormalParameter expected instead
----------
3. ERROR in T.java (at line 4)
	void m2() { Object o = (String @Deprecated [][], int) -> "s"; }
	                        ^^^^^^^^^^^^^^^^^^^^^^^^
Syntax error on token(s), misplaced construct(s)
----------
4. ERROR in T.java (at line 4)
	void m2() { Object o = (String @Deprecated [][], int) -> "s"; }
	                               ^
Syntax error on token "@", < expected
----------
5. ERROR in T.java (at line 4)
	void m2() { Object o = (String @Deprecated [][], int) -> "s"; }
	                                                      ^^
Syntax error on token "->", - expected
----------
6. ERROR in T.java (at line 5)
	void m3() { Object o = (int) -> x -> x; }
	                             ^^
Syntax error on token "->", invalid (
----------
7. ERROR in T.java (at line 5)
	void m3() { Object o = (int) -> x -> x; }
	                                     ^
Syntax error, insert ")" to complete Expression
----------
8. ERROR in T.java (at line 6)
	void m4() { Object o = (int) -> i=2; }
	                             ^^
Syntax error on token "->", invalid (
----------
9. ERROR in T.java (at line 6)
	void m4() { Object o = (int) -> i=2; }
	                                  ^
Syntax error, insert ")" to complete Expression
----------
10. ERROR in T.java (at line 7)
	void m5() { Object o = (String [] @Deprecated [], int) -> "s"; }
	                       ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Syntax error on tokens, TypeElidedUnnamedFormalParameter expected instead
----------
11. ERROR in T.java (at line 8)
	void m6() { Object o = (int) -> x == y; }
	                             ^^
Syntax error on token "->", - expected
----------
11 problems (11 errors)
"#,
    );
}

#[test]
fn ecj_unnamed_lambda_body_repairs_preserve_ranges() {
    ecj_exact(
        r#"class T {
void m0() { Object o = (String s, int) -> x -> {}; }
void m1() { Object o = (String s, int) -> a = new int[] {1,2}; }
void m2() { Object o = (String @A [] @B [], int) -> 1; }
void m3() { Object o = (int[]...) -> 1+2; }
void m4() { Object o = (int, String) -> x -> x; }
void m5() { Object o = (String s, int) -> new int[] {1,2}; }
void m6() { Object o = (long @A []...) -> f(); }
void m7() { Object o = (int, String[]) -> a = 2; }
void m8() { Object o = (String @A [] @B [], int) -> 1+2; }
void m9() { Object o = (String @A [] @B [], int) -> i=2; }
void m10() { Object o = (String...) -> f(); }
}
"#,
        r#"----------
1. ERROR in T.java (at line 2)
	void m0() { Object o = (String s, int) -> x -> {}; }
	                        ^^^^^^
Syntax error on token "String", ( expected after this token
----------
2. ERROR in T.java (at line 2)
	void m0() { Object o = (String s, int) -> x -> {}; }
	                        ^^^^^^^^^
Syntax error on token(s), misplaced construct(s)
----------
3. ERROR in T.java (at line 2)
	void m0() { Object o = (String s, int) -> x -> {}; }
	                                       ^^
Syntax error on token "->", invalid (
----------
4. ERROR in T.java (at line 2)
	void m0() { Object o = (String s, int) -> x -> {}; }
	                                                ^
Syntax error, insert ")" to complete Expression
----------
5. ERROR in T.java (at line 3)
	void m1() { Object o = (String s, int) -> a = new int[] {1,2}; }
	                        ^^^^^^
Syntax error on token "String", ( expected after this token
----------
6. ERROR in T.java (at line 3)
	void m1() { Object o = (String s, int) -> a = new int[] {1,2}; }
	                        ^^^^^^^^^
Syntax error on token(s), misplaced construct(s)
----------
7. ERROR in T.java (at line 3)
	void m1() { Object o = (String s, int) -> a = new int[] {1,2}; }
	                                       ^^
Syntax error on token "->", invalid (
----------
8. ERROR in T.java (at line 3)
	void m1() { Object o = (String s, int) -> a = new int[] {1,2}; }
	                                                            ^
Syntax error, insert ")" to complete Expression
----------
9. ERROR in T.java (at line 4)
	void m2() { Object o = (String @A [] @B [], int) -> 1; }
	                       ^^^^^^^^^^^^^^^^^^^^^^^^^
Syntax error on tokens, TypeElidedUnnamedFormalParameter expected instead
----------
10. ERROR in T.java (at line 5)
	void m3() { Object o = (int[]...) -> 1+2; }
	                        ^^^^^^^^^
Syntax error on tokens, TypeElidedUnnamedFormalParameter expected instead
----------
11. ERROR in T.java (at line 5)
	void m3() { Object o = (int[]...) -> 1+2; }
	                                       ^
Syntax error, insert ")" to complete Expression
----------
12. ERROR in T.java (at line 6)
	void m4() { Object o = (int, String) -> x -> x; }
	                           ^
Syntax error on token ",", & expected
----------
13. ERROR in T.java (at line 6)
	void m4() { Object o = (int, String) -> x -> x; }
	                                     ^^
Syntax error on token "->", invalid (
----------
14. ERROR in T.java (at line 6)
	void m4() { Object o = (int, String) -> x -> x; }
	                                             ^
Syntax error, insert ")" to complete Expression
----------
15. ERROR in T.java (at line 7)
	void m5() { Object o = (String s, int) -> new int[] {1,2}; }
	                        ^^^^^^
Syntax error on token "String", ( expected after this token
----------
16. ERROR in T.java (at line 7)
	void m5() { Object o = (String s, int) -> new int[] {1,2}; }
	                        ^^^^^^^^^
Syntax error on token(s), misplaced construct(s)
----------
17. ERROR in T.java (at line 7)
	void m5() { Object o = (String s, int) -> new int[] {1,2}; }
	                                       ^^
Syntax error on token "->", - expected
----------
18. ERROR in T.java (at line 8)
	void m6() { Object o = (long @A []...) -> f(); }
	                        ^^^^^^^^^^^^^^
Syntax error on tokens, TypeElidedUnnamedFormalParameter expected instead
----------
19. ERROR in T.java (at line 8)
	void m6() { Object o = (long @A []...) -> f(); }
	                                            ^
Syntax error, insert ")" to complete Expression
----------
20. ERROR in T.java (at line 9)
	void m7() { Object o = (int, String[]) -> a = 2; }
	                           ^
Syntax error on token ",", & expected
----------
21. ERROR in T.java (at line 9)
	void m7() { Object o = (int, String[]) -> a = 2; }
	                                       ^^
Syntax error on token "->", invalid (
----------
22. ERROR in T.java (at line 9)
	void m7() { Object o = (int, String[]) -> a = 2; }
	                                              ^
Syntax error, insert ")" to complete Expression
----------
23. ERROR in T.java (at line 10)
	void m8() { Object o = (String @A [] @B [], int) -> 1+2; }
	                               ^^^^^^^^^^^^^^^^^^^^
Syntax error on tokens, ) expected instead
----------
24. ERROR in T.java (at line 11)
	void m9() { Object o = (String @A [] @B [], int) -> i=2; }
	                        ^^^^^^^^^^^^^^^^^^^^^^^^
Syntax error on tokens, TypeElidedUnnamedFormalParameter expected instead
----------
25. ERROR in T.java (at line 11)
	void m9() { Object o = (String @A [] @B [], int) -> i=2; }
	                                                      ^
Syntax error, insert ")" to complete Expression
----------
26. ERROR in T.java (at line 12)
	void m10() { Object o = (String...) -> f(); }
	                               ^^^^
Syntax error on tokens, delete these tokens
----------
27. ERROR in T.java (at line 12)
	void m10() { Object o = (String...) -> f(); }
	                                         ^
Syntax error, insert ")" to complete Expression
----------
27 problems (27 errors)
"#,
    );
}

#[test]
fn ecj_unnamed_lambda_statement_recovery_reports_like_ecj_parser() {
    let tokens = "Syntax error on tokens, TypeElidedUnnamedFormalParameter expected instead";
    let insert_bracket = "Syntax error, insert \"]\" to complete Expression";
    let insert_paren = "Syntax error, insert \")\" to complete Expression";
    let cast = "Syntax error, insert \") Expression\" to complete CastExpression";
    let block = "Syntax error, insert \";\" to complete BlockStatements";
    let empty = "Syntax error on token \",\", invalid EmptyStatement";
    let local = "Syntax error, insert \";\" to complete LocalVariableDeclarationStatement";
    let declarators =
        "Syntax error, insert \"VariableDeclarators\" to complete LocalVariableDeclaration";
    let instanceof = "Syntax error on token \",\", instanceof expected";
    let semi_arrow = "Syntax error on token \"->\", ; expected";
    let paren_after_int = "Syntax error on token \"int\", ) expected after this token";
    let paren_after_string = "Syntax error on token \"String\", ( expected after this token";
    let misplaced = "Syntax error on token(s), misplaced construct(s)";
    let eq_anchor = "Syntax error on token \"=\", ( expected after this token";
    let single =
        "Syntax error, insert \"... VariableDeclaratorId\" to complete SingleVariableDeclarator";
    let enum_name = "Syntax error, insert \"enum Identifier\" to complete EnumHeaderName";
    let enum_body = "Syntax error, insert \"EnumBody\" to complete BlockStatements";
    let amp = "Syntax error on token \",\", & expected";
    let arrow_expected = "Syntax error on token \"->\", - expected";
    let delete_final_param = "Syntax error on token \"final\", delete this token";
    let cases: [(&str, Vec<&str>); 27] = [
        (
            "public class T { void m() { java.util.function.Consumer<String[][]> c = (String[]...) -> {}; } }\n",
            vec![tokens, insert_bracket, insert_paren],
        ),
        (
            "public class T { void m() { java.util.function.Function<String[][],String> c = (String[]...) -> \"s\"; } }\n",
            vec![tokens],
        ),
        (
            "public class T { void m() { java.util.function.Function<String[],String> c = (String...) -> \"s\"; } }\n",
            vec![tokens],
        ),
        (
            "public class T { interface F { void apply(int i, String s); } void m() { F f = (int, String s) -> {}; } }\n",
            vec![cast, block, empty, local],
        ),
        (
            "public class T { interface F { void apply(int i, String s); } void m() { F f = (int i, String) -> {}; } }\n",
            vec![paren_after_int, block],
        ),
        (
            "public class T { interface F { void apply(String s, int i); } void m() { F f = (String, int) -> {}; } }\n",
            vec![instanceof, semi_arrow],
        ),
        (
            "public class T { interface F { void apply(String s, int i); } void m() { F f = (String s, int) -> {}; } }\n",
            vec![paren_after_string, misplaced, tokens, insert_paren],
        ),
        (
            "public class T { interface F { void apply(int i, String s); } void m() { F f = (int i, @Deprecated String) -> {}; } }\n",
            vec![eq_anchor, single],
        ),
        (
            "public class T { interface F { void apply(int i, long j); } void m() { F f = (final int, long) -> {}; } }\n",
            vec![misplaced, declarators, block],
        ),
        (
            "public class T { interface F { void apply(int i, long... j); } void m() { F f = (final int, long...) -> {}; } }\n",
            vec![misplaced, declarators, block],
        ),
        (
            "public class T { interface F { String apply(int i, long j); } void m() { F f = (final int, long) -> \"s\"; } }\n",
            vec![misplaced, enum_name, enum_body],
        ),
        (
            "public class T { interface F { String apply(int i, String s); } void m() { F f = (int, String s) -> \"s\"; } }\n",
            vec![cast, block, empty, declarators, local],
        ),
        (
            "public class T { interface F { void apply(String s, int i); } void m() { F f = (String s, int) -> \"s\"; } }\n",
            vec![
                paren_after_string,
                misplaced,
                "Syntax error on token \"->\", - expected",
            ],
        ),
        (
            "public class T { void m() { java.util.function.Consumer<String[][]> c = (String @Deprecated []...) -> {}; } }\n",
            vec![tokens, insert_paren],
        ),
        (
            "public class T { void m() { java.util.function.Consumer<String[][]> c = (java.lang.String @Deprecated []...) -> {}; } }\n",
            vec![tokens, insert_paren],
        ),
        (
            "public class T { interface F { void apply(java.util.List<String> l, int i); } void m() { F f = (java.util.List<String>, int) -> {}; } }\n",
            vec![tokens, insert_paren],
        ),
        (
            "public class T { interface F { void apply(String[] s, int i); } void m() { F f = (String[], int) -> {}; } }\n",
            vec![tokens, insert_bracket, insert_paren],
        ),
        (
            "public class T { interface F { void apply(String[] s, int i); } void m() { F f = (@Deprecated String[], int) -> {}; } }\n",
            vec![tokens, insert_bracket, insert_paren],
        ),
        (
            "public class T { interface F { void apply(java.util.List<String> l, int i); } void m() { F f = (@Deprecated java.util.List<String>, int) -> {}; } }\n",
            vec![tokens, insert_paren],
        ),
        (
            "public class T { interface F { void apply(String[] s, int i); } void m() { F f = (@Deprecated String[], int) -> \"s\"; } }\n",
            vec![tokens],
        ),
        (
            "public class T { interface F { void apply(java.util.List<String> l, int i); } void m() { F f = (java.util.List<String>, int) -> \"s\"; } }\n",
            vec![tokens],
        ),
        (
            "public class T { interface F { void apply(String[] s, int i); } void m() { F f = (String[], int) -> \"s\"; } }\n",
            vec![tokens],
        ),
        (
            "public class T { interface F { void apply(int i, String s); } void m() { F f = (int, String) -> \"s\"; } }\n",
            vec![amp, arrow_expected],
        ),
        (
            "public class T { interface F { void apply(int i, long j); } void m() { F f = (int, long) -> 1; } }\n",
            vec![tokens],
        ),
        (
            "public class T { interface F { void apply(int[] a, long j); } void m() { F f = (int[], long) -> 1; } }\n",
            vec![tokens],
        ),
        (
            "public class T { void m() { java.util.function.IntUnaryOperator f = (int) -> 1; } }\n",
            vec![arrow_expected],
        ),
        (
            "public class T { void m() { java.util.function.IntFunction<String> f = (final int) -> \"s\"; } }\n",
            vec![delete_final_param, arrow_expected],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
    let valid = [
        "public class T { interface F { String apply(int... a); } void m() { F f = (int... a) -> \"s\"; } }\n",
        "public class T { interface F { void apply(String... a); } void m() { F f = (String... a) -> {}; } }\n",
        "public class T { interface F { void apply(String[]... a); } void m() { F f = (String[]... a) -> {}; } }\n",
        "public class T { interface F { void apply(int i, String s); } void m() { F f = (int i, String s) -> {}; } }\n",
        "public class T { interface F { void apply(String s, int i); } void m() { F f = (String s, int i) -> {}; } }\n",
        "public class T { interface F { void apply(int i, long j); } void m() { F f = (final int i, long j) -> {}; } }\n",
        "public class T { void m() { java.util.function.BiConsumer<String,Integer> c = (String, Integer) -> {}; } }\n",
        "public class T { interface F { void apply(int i, String s); } void m() { F f = (int i, @Deprecated String s) -> {}; } }\n",
        "public class T { interface F { void apply(int i, long j); } void m() { F f = (@Deprecated final int i, long j) -> {}; } }\n",
    ];
    for source in valid {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert!(
            !lines.iter().any(|l| l.starts_with("Syntax error")),
            "{source}: {lines:?}"
        );
    }
}

#[test]
fn ecj_lambda_missing_explicit_parameter_types_report_like_ecj() {
    let cases: [(&str, Vec<&str>, &str); 4] = [
        (
            "interface F { void m(Object x); }\nclass X { F f = (MissingE y) -> {}; }\n",
            vec![
                "This lambda expression refers to the missing type MissingE",
                "MissingE cannot be resolved to a type",
            ],
            "\t                ^^^^^^^^^^^^^^^\nThis lambda expression refers to the missing type MissingE",
        ),
        (
            "interface G { void m(Object a, Object b); }\nclass X { G g = (MissingA a, MissingB b) -> {}; }\n",
            vec![
                "This lambda expression refers to the missing type MissingA",
                "MissingA cannot be resolved to a type",
                "MissingB cannot be resolved to a type",
            ],
            "\t                ^^^^^^^^^^^^^^^^^^^^^^^^^^^\nThis lambda expression refers to the missing type MissingA",
        ),
        (
            "interface H { void m(MissingP x); }\nclass X { H h = (H) (x -> {}); }\n",
            vec![
                "MissingP cannot be resolved to a type",
                "This lambda expression refers to the missing type MissingP",
            ],
            "\t                    ^^^^^\nThis lambda expression refers to the missing type MissingP",
        ),
        (
            "interface R { MissingP get(); }\nclass X { R r = (() -> null); }\n",
            vec![
                "MissingP cannot be resolved to a type",
                "This lambda expression refers to the missing type MissingP",
            ],
            "\t                ^^^^^^^^^^^^\nThis lambda expression refers to the missing type MissingP",
        ),
    ];
    for (source, expected, caret) in cases {
        let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
        let Some(jdk) = jdk::latest() else {
            return;
        };
        let work = tempfile::tempdir().unwrap();
        std::fs::write(work.path().join("X.java"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args(["--mode=ecj", "--release", "21", "-d", "none", "X.java"])
            .output()
            .unwrap();
        let text = decode(&output.stderr) + &decode(&output.stdout);
        assert!(text.contains(caret), "{text}");
    }
}

#[test]
fn ecj_lambda_signature_mismatch_reports_sam_signature_and_missing_types() {
    let m_int = "Lambda expression's signature does not match the signature of the functional interface method m(int)";
    let cases: [(&str, Vec<&str>, &str, bool); 7] = [
        (
            "interface F { void m(int a); }\nclass X { F f = (x, y) -> {}; }\n",
            vec![m_int],
            "\t                ^^^^^^^^^\nLambda expression's signature does not match the signature of the functional interface method m(int)",
            false,
        ),
        (
            "interface R { MissingP get(); }\nclass X { R r = (x) -> null; }\n",
            vec![
                "MissingP cannot be resolved to a type",
                "Lambda expression's signature does not match the signature of the functional interface method get()",
            ],
            "\t                ^^^^^^^^^^^\nLambda expression's signature does not match the signature of the functional interface method get()",
            false,
        ),
        (
            "interface F { MissingR m() ; } class X { F f = (MissingQ o) -> null; }\n",
            vec![
                "MissingR cannot be resolved to a type",
                "Lambda expression's signature does not match the signature of the functional interface method m()",
                "This lambda expression refers to the missing type MissingR",
                "MissingQ cannot be resolved to a type",
            ],
            "\t                                               ^^^^^^^^^^^^^^^^^^^^\nThis lambda expression refers to the missing type MissingR",
            true,
        ),
        (
            "interface F { void m() throws MissingT; } class X { F f = (MissingQ o) -> {}; }\n",
            vec![
                "MissingT cannot be resolved to a type",
                "Lambda expression's signature does not match the signature of the functional interface method m()",
                "This lambda expression refers to the missing type MissingT",
                "MissingQ cannot be resolved to a type",
            ],
            "\t                                                          ^^^^^^^^^^^^^^^\nThis lambda expression refers to the missing type MissingT",
            true,
        ),
        (
            "interface F { MissingR m(int a); } class X { F f = (x, y) -> null; }\n",
            vec![
                "MissingR cannot be resolved to a type",
                "Lambda expression's signature does not match the signature of the functional interface method m(int)",
            ],
            "\t                                                   ^^^^^^^^^^^^^^\nLambda expression's signature does not match the signature of the functional interface method m(int)",
            false,
        ),
        (
            "interface F { void m(java.util.List<java.lang.String> a, O.Inner b); }\nclass O { static class Inner {} }\nclass X { F f = (x) -> {}; }\n",
            vec![
                "Lambda expression's signature does not match the signature of the functional interface method m(List<String>, O.Inner)",
            ],
            "\t                ^^^^^^\nLambda expression's signature does not match the signature of the functional interface method m(List<String>, O.Inner)",
            false,
        ),
        (
            "interface F { void m(MissingP a); }\nclass X { F f = (x, y) -> null; }\n",
            vec![
                "MissingP cannot be resolved to a type",
                "Lambda expression's signature does not match the signature of the functional interface method m(MissingP)",
            ],
            "\t                ^^^^^^^^^^^^^^\nLambda expression's signature does not match the signature of the functional interface method m(MissingP)",
            false,
        ),
    ];
    for (source, expected, caret, has_missing) in cases {
        let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
        let Some(jdk) = jdk::latest() else {
            return;
        };
        let work = tempfile::tempdir().unwrap();
        std::fs::write(work.path().join("X.java"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args(["--mode=ecj", "--release", "21", "-d", "none", "X.java"])
            .output()
            .unwrap();
        let text = decode(&output.stderr) + &decode(&output.stdout);
        assert!(text.contains(caret), "{text}");
        assert_eq!(
            text.contains("This lambda expression refers to the missing type"),
            has_missing,
            "{source}"
        );
    }
}

#[test]
fn ecj_lambda_signature_mismatch_renders_varargs_and_declarator_dimensions() {
    let cases: [(&str, Vec<&str>, &str); 5] = [
        (
            "interface F { void m(MissingP... a); } class X { F f = () -> {}; }\n",
            vec![
                "MissingP cannot be resolved to a type",
                "Lambda expression's signature does not match the signature of the functional interface method m(MissingP[])",
            ],
            "\t                                                       ^^^^^\nLambda expression's signature does not match the signature of the functional interface method m(MissingP[])",
        ),
        (
            "interface F { void m(MissingP[]... a); } class X { F f = () -> {}; }\n",
            vec![
                "MissingP cannot be resolved to a type",
                "Lambda expression's signature does not match the signature of the functional interface method m(MissingP[][])",
            ],
            "\t                                                         ^^^^^\nLambda expression's signature does not match the signature of the functional interface method m(MissingP[][])",
        ),
        (
            "interface F { void m(String... a); } class X { F f = () -> {}; }\n",
            vec![
                "Lambda expression's signature does not match the signature of the functional interface method m(String[])",
            ],
            "\t                                                     ^^^^^\nLambda expression's signature does not match the signature of the functional interface method m(String[])",
        ),
        (
            "interface F { void m(String[]... a); } class X { F f = () -> {}; }\n",
            vec![
                "Lambda expression's signature does not match the signature of the functional interface method m(String[][])",
            ],
            "\t                                                       ^^^^^\nLambda expression's signature does not match the signature of the functional interface method m(String[][])",
        ),
        (
            "interface F { void m(MissingP a[]); } class X { F f = () -> {}; }\n",
            vec![
                "MissingP cannot be resolved to a type",
                "Lambda expression's signature does not match the signature of the functional interface method m(MissingP[])",
            ],
            "\t                                                      ^^^^^\nLambda expression's signature does not match the signature of the functional interface method m(MissingP[])",
        ),
    ];
    for (source, expected, caret) in cases {
        let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
        let Some(jdk) = jdk::latest() else {
            return;
        };
        let work = tempfile::tempdir().unwrap();
        std::fs::write(work.path().join("X.java"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args(["--mode=ecj", "--release", "21", "-d", "none", "X.java"])
            .output()
            .unwrap();
        let text = decode(&output.stderr) + &decode(&output.stdout);
        assert!(text.contains(caret), "{text}");
    }
}

#[test]
fn ecj_lambda_parameter_type_mismatched_reports_like_ecj() {
    let cases: [(&str, Vec<&str>, &str); 43] = [
        (
            "interface F { void m(Integer x); }\nclass X { F f = (String x) -> {}; }\n",
            vec!["Lambda expression's parameter x is expected to be of type Integer"],
            "\t                 ^^^^^^\nLambda expression's parameter x is expected to be of type Integer",
        ),
        (
            "interface F { void m(Integer a, Integer b); }\nclass X { F f = (Integer a, String b) -> {}; }\n",
            vec!["Lambda expression's parameter b is expected to be of type Integer"],
            "\t                            ^^^^^^\nLambda expression's parameter b is expected to be of type Integer",
        ),
        (
            "interface F { void m(Integer a, Integer b); }\nclass X { F f = (String a, Long b) -> {}; }\n",
            vec![
                "Lambda expression's parameter a is expected to be of type Integer",
                "Lambda expression's parameter b is expected to be of type Integer",
            ],
            "\t                           ^^^^\nLambda expression's parameter b is expected to be of type Integer",
        ),
        (
            "import java.util.List;\ninterface F { void m(List<Integer> x); }\nclass X { F f = (List<String> x) -> {}; }\n",
            vec!["Lambda expression's parameter x is expected to be of type List<Integer>"],
            "\t                 ^^^^\nLambda expression's parameter x is expected to be of type List<Integer>",
        ),
        (
            "interface F { void m(MissingP x); }\nclass X { F f = (String y) -> {}; }\n",
            vec![
                "MissingP cannot be resolved to a type",
                "Lambda expression's parameter y is expected to be of type MissingP",
            ],
            "\t                 ^^^^^^\nLambda expression's parameter y is expected to be of type MissingP",
        ),
        (
            "interface F { void m(Object x); }\nclass X { F f = (String a, Integer b) -> {}; }\n",
            vec![
                "Lambda expression's signature does not match the signature of the functional interface method m(Object)",
                "Lambda expression's parameter a is expected to be of type Object",
            ],
            "\t                 ^^^^^^\nLambda expression's parameter a is expected to be of type Object",
        ),
        (
            "import java.util.List;\ninterface F { void m(Object x); }\nclass X { F f = (List<MissingE> x) -> {}; }\n",
            vec![
                "This lambda expression refers to the missing type MissingE",
                "Lambda expression's parameter x is expected to be of type Object",
                "MissingE cannot be resolved to a type",
            ],
            "\t                 ^^^^\nLambda expression's parameter x is expected to be of type Object",
        ),
        (
            "interface F { void m(Integer[] x); }\nclass X { F f = (String[] x) -> {}; }\n",
            vec!["Lambda expression's parameter x is expected to be of type Integer[]"],
            "\t                 ^^^^^^^^\nLambda expression's parameter x is expected to be of type Integer[]",
        ),
        (
            "interface F { void m(Integer... x); }\nclass X { F f = (String... x) -> {}; }\n",
            vec!["Lambda expression's parameter x is expected to be of type Integer[]"],
            "\t                 ^^^^^^^^^\nLambda expression's parameter x is expected to be of type Integer[]",
        ),
        (
            "interface F { void m(MissingP x); }\nclass X { F f = (String a, Integer b) -> {}; }\n",
            vec![
                "MissingP cannot be resolved to a type",
                "Lambda expression's signature does not match the signature of the functional interface method m(MissingP)",
                "Lambda expression's parameter a is expected to be of type MissingP",
            ],
            "\t                 ^^^^^^\nLambda expression's parameter a is expected to be of type MissingP",
        ),
        (
            "interface F<T> { void m(T x); }\nclass X { <T> void a(F<T> f) { F<T> g = (String s) -> {}; } }\n",
            vec!["Incompatible type specified for lambda expression's parameter s"],
            "\t                                         ^^^^^^\nIncompatible type specified for lambda expression's parameter s",
        ),
        (
            "interface F<T> { void m(T x); }\nclass X { <T extends Number> void a(F<T> f) { F<T> g = (String s) -> {}; } }\n",
            vec!["Incompatible type specified for lambda expression's parameter s"],
            "\t                                                        ^^^^^^\nIncompatible type specified for lambda expression's parameter s",
        ),
        (
            "import java.util.function.Consumer;\nclass X { <T> void a(Consumer<T> f) { Consumer<T> g = (String s) -> {}; } }\n",
            vec!["Incompatible type specified for lambda expression's parameter s"],
            "\t                                                       ^^^^^^\nIncompatible type specified for lambda expression's parameter s",
        ),
        (
            "interface F { void m(String x); }\nclass X { F v = (void s, String x) -> {}; }\n",
            vec![
                "Lambda expression's signature does not match the signature of the functional interface method m(String)",
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
            ],
            "\t                ^^^^^^^^^^^^^^^^^^^^^^^^\nCannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
        ),
        (
            "interface F { void m(String x); }\nclass X { F v = (void s) -> {}; }\n",
            vec![
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
            ],
            "\t                ^^^^^^^^^^^^^^\nCannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
        ),
        (
            "interface F { void m(String a, String b); }\nclass X { F v = (void s, void t) -> {}; }\n",
            vec![
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {t}",
            ],
            "\t                ^^^^^^^^^^^^^^^^^^^^^^\nCannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {t}",
        ),
        (
            "interface F<T> { void m(T x); }\nclass X { <T> void a(F<T> f) { F<T> v = (void s, T x) -> {}; } }\n",
            vec![
                "Lambda expression's signature does not match the signature of the functional interface method m(T)",
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
            ],
            "\t                                        ^^^^^^^^^^^^^^^^^^^\nCannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
        ),
        (
            "import java.util.List;\ninterface F { void m(List<Integer> x); }\nclass X { F f = (List  <String> x) -> {}; }\n",
            vec!["Lambda expression's parameter x is expected to be of type List<Integer>"],
            "\t                 ^^^^\nLambda expression's parameter x is expected to be of type List<Integer>",
        ),
        (
            "interface F { void m(String x); }\nclass X { F v = ((void s) -> {}); }\n",
            vec![
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
            ],
            "\t                ^^^^^^^^^^^^^^^^\nCannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
        ),
        (
            "interface F { void m(String x); }\nclass X { F v = (((void s) -> {})); }\n",
            vec![
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
            ],
            "\t                ^^^^^^^^^^^^^^^^^^\nCannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
        ),
        (
            "interface F { void m(String x); }\nclass X { F v = ((((void s) -> {}))); }\n",
            vec![
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
            ],
            "\t                ^^^^^^^^^^^^^^^^^^^^\nCannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
        ),
        (
            "interface F { void m(String x); }\nclass X { F v = ((void s, String x) -> {}); }\n",
            vec![
                "Lambda expression's signature does not match the signature of the functional interface method m(String)",
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
            ],
            "\t                ^^^^^^^^^^^^^^^^^^^^^^^^^^\nCannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
        ),
        (
            "interface F { void m(String[] x); }\nclass X { F v = (void... s) -> {}; }\n",
            vec!["void[] is an invalid type"],
            "\t                 ^^^^^^^\nvoid[] is an invalid type",
        ),
        (
            "interface F { void m(String x); }\nclass X { F v = (void... s) -> {}; }\n",
            vec!["void[] is an invalid type"],
            "\t                 ^^^^^^^\nvoid[] is an invalid type",
        ),
        (
            "interface F { void m(String[] x); }\nclass X { F v = (void[] s) -> {}; }\n",
            vec!["void[] is an invalid type"],
            "\t                 ^^^^^^\nvoid[] is an invalid type",
        ),
        (
            "interface F { void m(String x); }\nclass X { F v = (void[] s) -> {}; }\n",
            vec!["void[] is an invalid type"],
            "\t                 ^^^^^^\nvoid[] is an invalid type",
        ),
        (
            "interface F { void m(String[] x); }\nclass X { F v = (void s[]) -> {}; }\n",
            vec!["void[] is an invalid type"],
            "\t                 ^^^^^^^^\nvoid[] is an invalid type",
        ),
        (
            "interface F { void m(String[] x); }\nclass X { F v = (void[][] s) -> {}; }\n",
            vec!["void[] is an invalid type"],
            "\t                 ^^^^^^^^\nvoid[] is an invalid type",
        ),
        (
            "interface F { void m(String[] x); }\nclass X { F v = (void s[][]) -> {}; }\n",
            vec!["void[] is an invalid type"],
            "\t                 ^^^^^^^^^^\nvoid[] is an invalid type",
        ),
        (
            "interface F { void m(String[] x); }\nclass X { F v = (void[]... s) -> {}; }\n",
            vec!["void[] is an invalid type"],
            "\t                 ^^^^^^^^^\nvoid[] is an invalid type",
        ),
        (
            "interface F { void m(String x); }\nclass X { F v = (void[] s, String x) -> {}; }\n",
            vec![
                "Lambda expression's signature does not match the signature of the functional interface method m(String)",
                "void[] is an invalid type",
            ],
            "\t                 ^^^^^^\nvoid[] is an invalid type",
        ),
        (
            "interface F { void m(String a, String b); }\nclass X { F v = (void[] s, void t) -> {}; }\n",
            vec![
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {t}",
                "void[] is an invalid type",
            ],
            "\t                 ^^^^^^\nvoid[] is an invalid type",
        ),
        (
            "interface F { void m(String a, String b); }\nclass X { F v = (void s, void[] t) -> {}; }\n",
            vec![
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
                "void[] is an invalid type",
            ],
            "\t                         ^^^^^^\nvoid[] is an invalid type",
        ),
        (
            "interface F { void m(String a, String b); }\nclass X { F v = (void[] s, void[] t) -> {}; }\n",
            vec!["void[] is an invalid type", "void[] is an invalid type"],
            "\t                           ^^^^^^\nvoid[] is an invalid type",
        ),
        (
            "interface F { void m(String a, String b); }\nclass X { F v = (void s, void... t) -> {}; }\n",
            vec![
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
                "void[] is an invalid type",
            ],
            "\t                         ^^^^^^^\nvoid[] is an invalid type",
        ),
        (
            "interface F { void m(String x); }\nclass X { F v = (void s) -> { Object o = s; }; }\n",
            vec![
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
                "s cannot be resolved to a variable",
            ],
            "\t                                         ^\ns cannot be resolved to a variable",
        ),
        (
            "interface F { void m(String a, String b); }\nclass X { F v = (void s, void t) -> { Object o = s; Object p = t; }; }\n",
            vec![
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {t}",
                "s cannot be resolved to a variable",
                "t cannot be resolved to a variable",
            ],
            "\t                                                               ^\nt cannot be resolved to a variable",
        ),
        (
            "interface F { void m(String a, String b); }\nclass X { F v = (void s, String t) -> { Object o = s; Object p = t; }; }\n",
            vec![
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
                "s cannot be resolved to a variable",
            ],
            "\t                                                   ^\ns cannot be resolved to a variable",
        ),
        (
            "interface F { void m(String[] x); }\nclass X { F v = (void[] s) -> { Object o = s; }; }\n",
            vec![
                "void[] is an invalid type",
                "s cannot be resolved to a variable",
            ],
            "\t                                           ^\ns cannot be resolved to a variable",
        ),
        (
            "interface F { void m(String[] x); }\nclass X { F v = (void... s) -> { Object o = s; }; }\n",
            vec![
                "void[] is an invalid type",
                "s cannot be resolved to a variable",
            ],
            "\t                                            ^\ns cannot be resolved to a variable",
        ),
        (
            "interface F { void m(String x); }\nclass X { F v = ((void s) -> { Object o = s; }); }\n",
            vec![
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
                "s cannot be resolved to a variable",
            ],
            "\t                                          ^\ns cannot be resolved to a variable",
        ),
        (
            "interface F { void m(String x); }\nclass X { Object s; F v = (void s) -> { Object o = s; }; }\n",
            vec![
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
            ],
            "\t                          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\nCannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
        ),
        (
            "interface F { void m(String x); }\nclass X { void a(String s) { F v = (void s) -> {}; } }\n",
            vec![
                "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
            ],
            "\t                                   ^^^^^^^^^^^^^^\nCannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {s}",
        ),
    ];
    for (source, expected, caret) in cases {
        let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
        let Some(jdk) = jdk::latest() else {
            return;
        };
        let work = tempfile::tempdir().unwrap();
        std::fs::write(work.path().join("X.java"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args(["--mode=ecj", "--release", "21", "-d", "none", "X.java"])
            .output()
            .unwrap();
        let text = decode(&output.stderr) + &decode(&output.stdout);
        assert!(text.contains(caret), "{text}");
    }
}

#[test]
fn ecj_mixed_var_and_void_lambda_parameters_stop_the_lambda() {
    let cases: [(&str, &str, Vec<String>); 3] = [
        (
            "interface F { void m(String a, String b); }\nclass X { F v = (void a, var b) -> { a.toString(); }; }\n",
            "a",
            vec!["'var' cannot be mixed with non-var parameters".to_string()],
        ),
        (
            "interface F { void m(String a, String b); }\nclass X { F v = (var a, void b) -> { b.toString(); }; }\n",
            "b",
            vec!["'var' cannot be mixed with non-var parameters".to_string()],
        ),
        (
            "interface F { void m(String a, String b); }\nclass X { F v = (void[] a, var b) -> { Object o = a; }; }\n",
            "a",
            vec![
                "void[] is an invalid type".to_string(),
                "'var' cannot be mixed with non-var parameters".to_string(),
            ],
        ),
    ];
    for (source, name, expected) in cases {
        let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
        assert!(
            !lines
                .iter()
                .any(|l| l == &format!("{name} cannot be resolved to a variable")),
            "{source}: {lines:?}"
        );
    }
}

#[test]
fn ecj_var_lambda_parameter_inferred_from_void_array_sam_stays_in_scope() {
    let sources = [
        "interface F { void m(void[] x); }\nclass X { F v = (var s) -> { Object o = s; }; }\n",
        "interface F { void m(void[] x); }\nclass X { F v = (@Deprecated var s) -> { Object o = s; }; }\n",
        "interface F { void m(void[] x); }\nclass X { F v = (final var s) -> { Object o = s; }; }\n",
        "interface F { void m(void[] x); }\nclass X { F v = (@Deprecated final var s) -> { Object o = s; }; }\n",
    ];
    let Some(jdk) = jdk::latest() else {
        return;
    };
    for source in sources {
        let work = tempfile::tempdir().unwrap();
        std::fs::write(work.path().join("X.java"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args(["--mode=ecj", "--release", "21", "-d", "none", "X.java"])
            .output()
            .unwrap();
        let text = decode(&output.stderr) + &decode(&output.stdout);
        assert!(!text.contains("s cannot be resolved"), "{source}\n{text}");
        assert!(
            text.contains("The value of the local variable o is not used"),
            "{source}\n{text}"
        );
    }
}

#[test]
fn ecj_lambda_wildcard_ground_type_mismatch_reports_like_ecj() {
    let cases: [(&str, Vec<&str>, &str); 3] = [
        (
            "interface F<T> { void m(T x); }\nclass X { <T> void a(F<? extends T> f) { F<? extends T> g = (String s) -> {}; } }\n",
            vec!["Type mismatch: cannot convert from F<String> to F<? extends T>"],
            "\t                                                            ^^^^^^^^^^^^^^^^\nType mismatch: cannot convert from F<String> to F<? extends T>",
        ),
        (
            "interface F<T> { void m(T x); }\nclass X { <T extends Number> void a(F<? extends T> f) { F<? extends T> g = (String s) -> {}; } }\n",
            vec!["Type mismatch: cannot convert from F<String> to F<? extends T>"],
            "\t                                                                           ^^^^^^^^^^^^^^^^\nType mismatch: cannot convert from F<String> to F<? extends T>",
        ),
        (
            "import java.util.function.Consumer;\nclass X { <T> void a(Consumer<? extends T> f) { Consumer<? extends T> g = (String s) -> {}; } }\n",
            vec!["Type mismatch: cannot convert from Consumer<String> to Consumer<? extends T>"],
            "\t                                                                          ^^^^^^^^^^^^^^^^\nType mismatch: cannot convert from Consumer<String> to Consumer<? extends T>",
        ),
    ];
    for (source, expected, caret) in cases {
        let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
        let Some(jdk) = jdk::latest() else {
            return;
        };
        let work = tempfile::tempdir().unwrap();
        std::fs::write(work.path().join("X.java"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args(["--mode=ecj", "--release", "21", "-d", "none", "X.java"])
            .output()
            .unwrap();
        let text = decode(&output.stderr) + &decode(&output.stdout);
        assert!(text.contains(caret), "{text}");
    }
}

#[test]
fn ecj_lambda_qualified_missing_sam_parameter_reports_like_ecj() {
    let cases: [(&str, Vec<&str>, &str); 11] = [
        (
            "interface F { void m(Map.Entry e); }\nclass X { F f = (String s) -> {}; }\n",
            vec![
                "Map cannot be resolved to a type",
                "Lambda expression's parameter s is expected to be of type Entry",
            ],
            "\t                 ^^^^^^\nLambda expression's parameter s is expected to be of type Entry",
        ),
        (
            "interface F { void m(Map.Entry<String,String> e); }\nclass X { F f = (String s) -> {}; }\n",
            vec![
                "Map cannot be resolved to a type",
                "The target type of this expression must be a functional interface",
            ],
            "\t                ^^^^^^^^^^^^^\nThe target type of this expression must be a functional interface",
        ),
        (
            "interface F<T> { void m(Map.Entry<T,T> e); }\nclass X { <T> void a(F<T> f) { F<T> g = (String s) -> {}; } }\n",
            vec![
                "Map cannot be resolved to a type",
                "The target type of this expression must be a functional interface",
            ],
            "\t                                        ^^^^^^^^^^^^^\nThe target type of this expression must be a functional interface",
        ),
        (
            "interface F { void m(Map.Entry<String,String> e); }\nclass X { F f = (s) -> {}; }\n",
            vec![
                "Map cannot be resolved to a type",
                "The target type of this expression must be a functional interface",
            ],
            "\t                ^^^^^^\nThe target type of this expression must be a functional interface",
        ),
        (
            "import java.util.Map;\ninterface F { void m(Map.Entry<String,MissingQ> e); }\nclass X { F f = (String s) -> {}; }\n",
            vec![
                "MissingQ cannot be resolved to a type",
                "Lambda expression's parameter s is expected to be of type Map.Entry<String,MissingQ>",
            ],
            "\t                 ^^^^^^\nLambda expression's parameter s is expected to be of type Map.Entry<String,MissingQ>",
        ),
        (
            "interface F { void m(java.util.List<? extends Map.Entry> e); }\nclass X { F f = (String s) -> {}; }\n",
            vec![
                "Map cannot be resolved to a type",
                "Lambda expression's parameter s is expected to be of type List<? extends Entry>",
            ],
            "\t                 ^^^^^^\nLambda expression's parameter s is expected to be of type List<? extends Entry>",
        ),
        (
            "import java.util.Map;\ninterface F<T> { void m(Map.Entry<T,MissingQ> e); }\nclass X { <T> void a(F<T> f) { F<T> g = (String s) -> {}; } }\n",
            vec![
                "MissingQ cannot be resolved to a type",
                "Lambda expression's parameter s is expected to be of type Map.Entry<T,MissingQ>",
            ],
            "\t                                         ^^^^^^\nLambda expression's parameter s is expected to be of type Map.Entry<T,MissingQ>",
        ),
        (
            "interface F { void m(MissingOuter<String>.Inner e); }\nclass X { F f = (String s) -> {}; }\n",
            vec![
                "MissingOuter cannot be resolved to a type",
                "The target type of this expression must be a functional interface",
            ],
            "\t                ^^^^^^^^^^^^^\nThe target type of this expression must be a functional interface",
        ),
        (
            "interface F { void m(A.B.C<String> e); }\nclass X { F f = (String s) -> {}; }\n",
            vec![
                "A cannot be resolved to a type",
                "The target type of this expression must be a functional interface",
            ],
            "\t                ^^^^^^^^^^^^^\nThe target type of this expression must be a functional interface",
        ),
        (
            "interface F { void m(java.util.List<Map.Entry<String,String>> e); }\nclass X { F f = (String s) -> {}; }\n",
            vec![
                "Map cannot be resolved to a type",
                "The target type of this expression must be a functional interface",
            ],
            "\t                ^^^^^^^^^^^^^\nThe target type of this expression must be a functional interface",
        ),
        (
            "interface F { void m(@Deprecated Map.Entry<String,String> e); }\nclass X { F f = (String s) -> {}; }\n",
            vec![
                "Map cannot be resolved to a type",
                "The target type of this expression must be a functional interface",
            ],
            "\t                ^^^^^^^^^^^^^\nThe target type of this expression must be a functional interface",
        ),
    ];
    for (source, expected, caret) in cases {
        let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
        let Some(jdk) = jdk::latest() else {
            return;
        };
        let work = tempfile::tempdir().unwrap();
        std::fs::write(work.path().join("X.java"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args(["--mode=ecj", "--release", "21", "-d", "none", "X.java"])
            .output()
            .unwrap();
        let text = decode(&output.stderr) + &decode(&output.stdout);
        assert!(text.contains(caret), "{text}");
    }
}

#[test]
fn ecj_type_without_declarator_reports_method_header_or_local_insertions() {
    let header = "Syntax error, insert \"Identifier (\" to complete MethodHeaderName";
    let method = "Syntax error, insert \")\" to complete MethodDeclaration";
    let annot_header = "Syntax error, insert \")\" to complete AnnotationMethodHeader";
    let locals =
        "Syntax error, insert \"VariableDeclarators\" to complete LocalVariableDeclaration";
    let body = "Syntax error, insert \";\" to complete ClassBodyDeclarations";
    let field = "Syntax error, insert \";\" to complete MethodDeclaration";
    let block = "Syntax error, insert \";\" to complete BlockStatements";
    let local = "Syntax error, insert \";\" to complete LocalVariableDeclarationStatement";
    let member = "Syntax error, insert \";\" to complete AnnotationTypeMemberDeclaration";
    let cases: [(&str, Vec<&str>); 10] = [
        ("public class T { int; int ok; }\n", vec![header, method]),
        ("public class T { String; int ok; }\n", vec![header, method]),
        ("public class T { int }\n", vec![header, method, body]),
        (
            "public class T { int ok; int }\n",
            vec![header, method, field],
        ),
        ("public interface T { int }\n", vec![header, method, field]),
        ("@interface T { int }\n", vec![header, annot_header, member]),
        (
            "public class T { void m() { int; int ok; } }\n",
            vec![locals],
        ),
        ("public class T { void m() { int } }\n", vec![locals, block]),
        (
            "public class T { void m() { int z; int } }\n",
            vec![locals, local],
        ),
        (
            "public class T { void m() { int {} } }\n",
            vec![locals, block],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
}

#[test]
fn ecj_local_primitive_type_before_equals_reports_insert_dot_class() {
    let dot_class = "Syntax error, insert \". class\" to complete Expression";
    let cases = [
        "public class T { void m() { int = 3; } }\n",
        "public class T { void m() { long = 3; } }\n",
        "public class T { void m() { int[] = null; } }\n",
        "public class T { void m() { String[] = null; } }\n",
    ];
    for source in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, [dot_class], "{source}");
    }
}

#[test]
fn ecj_void_member_without_parentheses_is_a_field_with_void_type() {
    let body = "Syntax error, insert \";\" to complete ClassBodyDeclarations";
    let field = "Syntax error, insert \";\" to complete FieldDeclaration";
    let block = "Syntax error, insert \";\" to complete BlockStatements";
    let void_m = "void is an invalid type for the variable m";
    let cases: [(&str, Vec<&str>); 7] = [
        ("public class T { void m; void n() {} }\n", vec![void_m]),
        (
            "public class T { void m {} void n() {} }\n",
            vec![body, void_m],
        ),
        ("public interface T { void m {} }\n", vec![field, void_m]),
        (
            "public class T { void m = x; }\n",
            vec![void_m, "x cannot be resolved to a variable"],
        ),
        (
            "public class T { void m, n; }\n",
            vec![void_m, "void is an invalid type for the variable n"],
        ),
        (
            "public class T { void m[]; }\n",
            vec!["void[] is an invalid type"],
        ),
        (
            "public class T { void m { int a int b; } }\n",
            vec![body, void_m, block],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = "public class T { void m; void n() {} }\n";
    std::fs::write(work.path().join("T.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--mode=ecj", "--release", "21", "-d", "none", "T.java"])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    let caret = format!(
        "\t{}^\n{void_m}",
        " ".repeat(source.find(" m;").unwrap() + 1)
    );
    assert!(text.contains(&caret), "{text}");
    assert!(text.contains("1 problem (1 error)"), "{text}");
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--release", "21", "-d", "none", "T.java"])
        .output()
        .unwrap();
    let text = decode(&output.stderr) + &decode(&output.stdout);
    assert!(text.contains("expected '(', found `;`"), "{text}");
}

#[test]
fn ecj_missing_supertype_before_body_reports_expected_after_keyword() {
    let ty = "Syntax error on token \"extends\", Type expected after this token";
    let iface = "Syntax error on token \"{0}\", InterfaceType expected after this token";
    let cases: [(&str, Vec<String>); 6] = [
        ("class T extends { }\n", vec![ty.to_string()]),
        ("@interface T extends { }\n", vec![ty.to_string()]),
        (
            "class T implements { }\n",
            vec![iface.replace("{0}", "implements")],
        ),
        (
            "interface T extends { }\n",
            vec![iface.replace("{0}", "extends")],
        ),
        (
            "record T(int a) implements { }\n",
            vec![iface.replace("{0}", "implements")],
        ),
        (
            "class T extends Object implements { }\n",
            vec![iface.replace("{0}", "implements")],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, expected, "{source}");
    }
}

#[test]
fn class_type_variable_bound_method_reference_reads_like_ecj() {
    ecj_exact(
        "interface F { Object m(Host<?> h); }\nclass Host<U extends MissingB> { U foo() { return null; } }\nclass X { F f = Host::foo; }\n",
        r#"----------
1. ERROR in T.java (at line 2)
	class Host<U extends MissingB> { U foo() { return null; } }
	                     ^^^^^^^^
MissingB cannot be resolved to a type
----------
2. ERROR in T.java (at line 3)
	class X { F f = Host::foo; }
	                ^^^^^^^^^
The method foo() from the type Host<capture#1-of ?> refers to the missing type MissingB
----------
2 problems (2 errors)
"#,
    );
    ecj_exact(
        "interface F { Object m(Host<?> h); }\nclass Host<U extends Comparable<MissingB>> { U foo() { return null; } }\nclass X { F f = Host::foo; }\n",
        r#"----------
1. ERROR in T.java (at line 2)
	class Host<U extends Comparable<MissingB>> { U foo() { return null; } }
	                                ^^^^^^^^
MissingB cannot be resolved to a type
----------
2. ERROR in T.java (at line 3)
	class X { F f = Host::foo; }
	                ^^^^^^^^^
The method foo() from the type Host<capture#1-of ?> refers to the missing type MissingB
----------
2 problems (2 errors)
"#,
    );
    let Some(lines) = ecj_problems(
        &[(
            "T.java",
            "interface F { Object m(Host<? super Number> h); }\nclass Host<U extends MissingB> { U foo() { return null; } }\nclass X { F f = Host::foo; }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert!(
        lines.iter().any(|l| l
            == "The method foo() from the type Host<capture#1-of ? super Number> refers to the missing type MissingB"),
        "{lines:?}"
    );
}

#[test]
fn class_type_variable_bound_super_wildcard_does_not_report_a_missing_method_type() {
    let Some(lines) = ecj_problems(
        &[(
            "T.java",
            "interface F { Object m(Host<? super Number> h); }\nclass Host<U extends Comparable<MissingB>> { U foo() { return null; } }\nclass X { F f = Host::foo; }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        lines,
        ["MissingB cannot be resolved to a type"],
        "{lines:?}"
    );
}

#[test]
fn class_type_variable_bound_method_references_number_captures_in_source_order() {
    ecj_exact(
        "interface F { Object m(Host<?> h); }\nclass Host<U extends MissingB> { U foo() { return null; } }\nclass X { F f = Host::foo; F g = Host::foo; }\n",
        r#"----------
1. ERROR in T.java (at line 2)
	class Host<U extends MissingB> { U foo() { return null; } }
	                     ^^^^^^^^
MissingB cannot be resolved to a type
----------
2. ERROR in T.java (at line 3)
	class X { F f = Host::foo; F g = Host::foo; }
	                ^^^^^^^^^
The method foo() from the type Host<capture#1-of ?> refers to the missing type MissingB
----------
3. ERROR in T.java (at line 3)
	class X { F f = Host::foo; F g = Host::foo; }
	                                 ^^^^^^^^^
The method foo() from the type Host<capture#2-of ?> refers to the missing type MissingB
----------
3 problems (3 errors)
"#,
    );
}

#[test]
fn class_type_variable_bound_capture_numbers_ignore_captureless_references() {
    let Some(lines) = ecj_problems(
        &[(
            "T.java",
            "interface F { Object m(Host<?> h); }\ninterface C { Integer m(String s); }\nclass Host<U extends MissingB> { U foo() { return null; } }\nclass X { C c = String::valueOf; F f = Host::foo; }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert!(
        lines.iter().any(|l| l
            == "The method foo() from the type Host<capture#1-of ?> refers to the missing type MissingB"),
        "{lines:?}"
    );
}

#[test]
fn class_type_variable_bound_capture_numbers_consume_multiple_captures() {
    ecj_exact(
        "interface F { Object m(Host2<?, ?> h); }\ninterface G { Object m(Host<?> h); }\nclass Host2<U extends MissingB, V> { U foo() { return null; } }\nclass Host<U extends MissingB> { U foo() { return null; } }\nclass X { F f = Host2::foo; }\nclass Y { G g = Host::foo; }\n",
        r#"----------
1. ERROR in T.java (at line 3)
	class Host2<U extends MissingB, V> { U foo() { return null; } }
	                      ^^^^^^^^
MissingB cannot be resolved to a type
----------
2. ERROR in T.java (at line 4)
	class Host<U extends MissingB> { U foo() { return null; } }
	                     ^^^^^^^^
MissingB cannot be resolved to a type
----------
3. ERROR in T.java (at line 5)
	class X { F f = Host2::foo; }
	                ^^^^^^^^^^
The method foo() from the type Host2<capture#1-of ?,capture#2-of ?> refers to the missing type MissingB
----------
4. ERROR in T.java (at line 6)
	class Y { G g = Host::foo; }
	                ^^^^^^^^^
The method foo() from the type Host<capture#3-of ?> refers to the missing type MissingB
----------
4 problems (4 errors)
"#,
    );
}

#[test]
fn class_type_variable_bound_capture_numbers_restart_per_compilation_unit() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(
        work.path().join("A.java"),
        "interface F { Object m(Host<?> h); }\nclass Host<U extends MissingB> { U foo() { return null; } }\nclass A { F f = Host::foo; }\n",
    )
    .unwrap();
    std::fs::write(
        work.path().join("B.java"),
        "interface G { Object m(Host2<?> h); }\nclass Host2<U extends MissingB> { U foo() { return null; } }\nclass B { G g = Host2::foo; }\n",
    )
    .unwrap();
    let run = |jobs: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args([
                "--mode=ecj",
                "--release",
                "21",
                jobs,
                "-d",
                "none",
                "A.java",
                "B.java",
            ])
            .output()
            .unwrap();
        decode(&output.stdout) + &decode(&output.stderr)
    };
    let one = run("--jobs=1");
    let eight = run("--jobs=8");
    assert_eq!(one, eight, "{one}\n{eight}");
    let mrefs: Vec<&str> = one
        .lines()
        .filter(|l| l.contains("refers to the missing type"))
        .collect();
    assert_eq!(mrefs.len(), 2, "{one}");
    assert!(
        mrefs
            .iter()
            .all(|l| l.contains("capture#1-of ?") && !l.contains("capture#2-of")),
        "{mrefs:?}"
    );
}

#[test]
fn invocation_wildcard_before_method_reference_numbers_captures_in_source_order() {
    ecj_exact(
        "interface F { Object m(Host<?> h); }\nclass Host<U extends MissingB> { U foo() { return null; } }\nclass X { void m() { java.util.List<?> l = null; Object o = l.get(0); F f = Host::foo; } }\n",
        r#"----------
1. ERROR in T.java (at line 2)
	class Host<U extends MissingB> { U foo() { return null; } }
	                     ^^^^^^^^
MissingB cannot be resolved to a type
----------
2. ERROR in T.java (at line 3)
	class X { void m() { java.util.List<?> l = null; Object o = l.get(0); F f = Host::foo; } }
	                                                                            ^^^^^^^^^
The method foo() from the type Host<capture#2-of ?> refers to the missing type MissingB
----------
2 problems (2 errors)
"#,
    );
}

#[test]
fn field_wildcard_before_method_reference_numbers_captures_in_source_order() {
    ecj_exact(
        "interface F { Object m(Host<?> h); }\nclass Host<U extends MissingB> { U foo() { return null; } }\nclass X { java.util.List<?> l; void m() { Object o = l.get(0); F f = Host::foo; } }\n",
        r#"----------
1. ERROR in T.java (at line 2)
	class Host<U extends MissingB> { U foo() { return null; } }
	                     ^^^^^^^^
MissingB cannot be resolved to a type
----------
2. ERROR in T.java (at line 3)
	class X { java.util.List<?> l; void m() { Object o = l.get(0); F f = Host::foo; } }
	                                                                     ^^^^^^^^^
The method foo() from the type Host<capture#2-of ?> refers to the missing type MissingB
----------
2 problems (2 errors)
"#,
    );
}

#[test]
fn cast_wildcard_before_method_reference_numbers_captures_in_source_order() {
    ecj_exact(
        "interface F { Object m(Host<?> h); }\nclass Host<U extends MissingB> { U foo() { return null; } }\nclass X { void m() { Object o = (java.util.List<?>) null; F f = Host::foo; } }\n",
        r#"----------
1. ERROR in T.java (at line 2)
	class Host<U extends MissingB> { U foo() { return null; } }
	                     ^^^^^^^^
MissingB cannot be resolved to a type
----------
2. ERROR in T.java (at line 3)
	class X { void m() { Object o = (java.util.List<?>) null; F f = Host::foo; } }
	                                                                ^^^^^^^^^
The method foo() from the type Host<capture#2-of ?> refers to the missing type MissingB
----------
2 problems (2 errors)
"#,
    );
}

#[test]
fn lambda_capture_before_method_reference_numbers_captures_in_source_order() {
    let Some(lines) = ecj_problems(
        &[(
            "T.java",
            "interface F { Object m(Host<?> h); }\nclass Host<U extends MissingB> { U foo() { return null; } }\nclass X { void m() { java.util.function.Function<Host<?>,Object> f = h -> h.foo(); F g = Host::foo; } }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert!(
        lines.iter().any(|l| l
            == "The method foo() from the type Host<capture#2-of ?> refers to the missing type MissingB"),
        "{lines:?}"
    );
}

#[test]
fn binary_class_bound_missing_type_is_indirectly_referenced_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(work.path().join("p1")).unwrap();
    std::fs::create_dir_all(work.path().join("p2")).unwrap();
    std::fs::write(
        work.path().join("p1/A.java"),
        "package p1;\npublic class A {}\n",
    )
    .unwrap();
    std::fs::write(
        work.path().join("p1/B.java"),
        "package p1;\nimport p1.A;\npublic class B<T extends A> {\n\tpublic void m(T t) {}\n}\n",
    )
    .unwrap();
    std::fs::write(
        work.path().join("p2/C.java"),
        "package p2;\nimport p1.B;\nclass C {\n\tvoid test(B<C> b) {\n\t\tb.m(this);\n\t}\n}\n",
    )
    .unwrap();
    let build = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args([
            "--mode=ecj",
            "--release",
            "21",
            "-d",
            "classes",
            "p1/A.java",
            "p1/B.java",
        ])
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", decode(&build.stderr));
    std::fs::remove_file(work.path().join("classes/p1/A.class")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args([
            "--mode=ecj",
            "--release",
            "21",
            "-cp",
            "classes",
            "-d",
            "none",
            "p2/C.java",
        ])
        .output()
        .unwrap();
    let stderr = decode(&output.stderr);
    let indirect =
        "The type p1.A cannot be resolved. It is indirectly referenced from required type p1.B";
    assert!(stderr.contains(indirect), "{stderr}");
    assert!(
        stderr.contains("Bound mismatch: The type C is not a valid substitute"),
        "{stderr}"
    );
    assert!(
        stderr.find(indirect).unwrap() < stderr.find("Bound mismatch").unwrap(),
        "{stderr}"
    );
}

#[test]
fn ecj_explicit_constructor_invocations_with_type_arguments_compile() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let cases: &[&[(&str, &str)]] = &[
        &[(
            "T.java",
            "public class T { <X> T(X x) {} T() { <String>this(\"a\"); } }\n",
        )],
        &[
            ("B.java", "class B { <X> B(X x) {} }\n"),
            (
                "U.java",
                "public class U extends B { U() { <String>super(\"a\"); } }\n",
            ),
        ],
    ];
    for files in cases {
        let work = tempfile::tempdir().unwrap();
        for (name, text) in *files {
            std::fs::write(work.path().join(name), text).unwrap();
        }
        for mode in ["--mode=ecj", "--mode=javac"] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
            command
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .env("CLASSPATH", ".")
                .args(["--release", "21", mode, "-d", "none"]);
            for (name, _) in *files {
                command.arg(name);
            }
            let output = command.output().unwrap();
            let text = decode(&output.stderr) + &decode(&output.stdout);
            assert!(
                output.status.success()
                    && !text.contains("ERROR")
                    && !text.contains("Syntax error"),
                "{mode} {files:?}: {text}"
            );
        }
    }
}

#[test]
fn illegal_qualified_access_from_type_parameter_like_ecj() {
    let message = "Illegal qualified access from the type parameter T";
    let unresolved = "T.Inner cannot be resolved to a type";
    let cases: &[(&str, &[&str], &str)] = &[
        (
            "class X<T> { T.Inner f; }\n",
            &[message],
            "\t             ^^^^^^^\nIllegal qualified access from the type parameter T",
        ),
        (
            "class X<T> { T.Inner[] f; }\n",
            &[message],
            "\t             ^^^^^^^^^\nIllegal qualified access from the type parameter T",
        ),
        (
            "class X<T> { T.Inner.Inner2 f; }\n",
            &[message],
            "\t             ^^^^^^^^^^^^^^\nIllegal qualified access from the type parameter T",
        ),
        (
            "class X { <T> T.Inner m() { return null; } }\n",
            &[message],
            "\t              ^^^^^^^\nIllegal qualified access from the type parameter T",
        ),
        (
            "class X<T> extends T.Inner {}\n",
            &[message],
            "\t                   ^^^^^^^\nIllegal qualified access from the type parameter T",
        ),
        (
            "class X<T> { @T.Inner int f; }\n",
            &[message],
            "\t              ^^^^^^^\nIllegal qualified access from the type parameter T",
        ),
        (
            "class X<T> { void m(T.Inner a, T.Other b) {} }\n",
            &[message, message],
            "",
        ),
        ("class X<T> { T[] a; java.util.List<T> b; }\n", &[], ""),
        (
            "class A { static class Inner {} }\nclass X<T extends A> { T.Inner f; }\n",
            &[],
            "",
        ),
        (
            "class X<T extends Object> { T.Inner f; }\n",
            &[unresolved],
            "\t                            ^^^^^^^\nT.Inner cannot be resolved to a type",
        ),
    ];
    for (source, expected, caret) in cases {
        let Some(text) = ecj_full_text("X.java", source) else {
            return;
        };
        let lines: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("Illegal qualified access") || l.starts_with(unresolved))
            .collect();
        assert_eq!(lines, *expected, "{source}\n{text}");
        if !caret.is_empty() {
            assert!(text.contains(caret), "{source}\n{text}");
        }
    }
}

#[test]
fn type_variable_bound_qualifiers_like_ecj() {
    let illegal = "Illegal qualified access from the type parameter T";
    let cases: &[(&str, &[&str], &[&str])] = &[
        (
            "class A { static class Inner { static class Inner2 {} } }\nclass B extends A {}\nclass C extends B {}\nclass X<T extends C> { T.Inner.Inner2 f; }\n",
            &[],
            &[],
        ),
        (
            "interface I { class Inner {} }\ninterface J extends I {}\nclass X<T extends J> { T.Inner f; }\n",
            &[],
            &[],
        ),
        (
            "class A { @interface Ann {} }\nclass B extends A {}\nclass X<T extends B> { @T.Ann int f; }\n",
            &[],
            &[],
        ),
        (
            "class X<T extends java.lang.Thread> { T.State f; }\n",
            &[],
            &[],
        ),
        (
            "class X<T extends java.util.ArrayList<String>> { T.Inner f; }\n",
            &["T.Inner cannot be resolved to a type"],
            &[],
        ),
        (
            "interface A { static class Inner {} }\ninterface B {}\nclass X<T extends B & A> { T.Inner f; }\n",
            &[],
            &[],
        ),
        (
            "class C {}\ninterface I { static class Inner {} }\nclass X<T extends C & I> { T.Inner f; }\n",
            &[],
            &[],
        ),
        (
            "interface A {}\ninterface B {}\nclass X<T extends B & A> { T.Inner f; }\n",
            &["T.Inner cannot be resolved to a type"],
            &[],
        ),
        (
            "class A { static class Inner {} }\nclass X<T extends A, U extends T.Inner> {}\n",
            &[],
            &[],
        ),
        (
            "class A { static class Inner {} }\nclass X<U extends T.Inner, T extends A> {}\n",
            &[illegal],
            &[],
        ),
        (
            "class X<T extends java.util.Map> { @T.Entry int f; }\n",
            &["T.Entry is not an annotation type"],
            &[],
        ),
        (
            "class X<T> { class T { static class Inner {} } T.Inner f; }\n",
            &[],
            &[],
        ),
        (
            "class X<T> { void m() { class T { static class Inner {} } T.Inner x = null; } }\n",
            &[],
            &[],
        ),
        (
            "class A { static class Inner {} }\nclass X<T> { <T extends A> T.Inner m() { return null; } }\n",
            &[],
            &[],
        ),
        (
            "class X<T> { <T> T.Inner m() { return null; } }\n",
            &[illegal],
            &[],
        ),
        ("class X<T> { @T.Inner void m() {} }\n", &[illegal], &[]),
        (
            "class A { static class Inner {} }\n@T.Inner class X<T extends A> {}\n",
            &["Cannot make a static reference to the non-static type T"],
            &[illegal],
        ),
        (
            "@T.Inner class X<T> {}\n",
            &["Cannot make a static reference to the non-static type T"],
            &[illegal],
        ),
        (
            "class X<@T.Inner T> {}\n",
            &["Cannot make a static reference to the non-static type T"],
            &[illegal],
        ),
        (
            "sealed class X<T> permits T.Inner {}\n",
            &["T cannot be resolved to a type"],
            &[illegal, "T.Inner cannot be resolved to a type"],
        ),
        (
            "class X { MissingA.MissingB.Inner f; }\n",
            &["MissingA cannot be resolved to a type"],
            &[illegal, "MissingB cannot be resolved"],
        ),
    ];
    for (source, present, absent) in cases {
        let Some(text) = ecj_full_text("X.java", source) else {
            return;
        };
        for line in *present {
            assert_eq!(
                text.matches(line).count(),
                1,
                "{source}\nexpected exactly one `{line}`\n{text}"
            );
        }
        for line in *absent {
            assert!(
                !text.contains(line),
                "{source}\nunexpected `{line}`\n{text}"
            );
        }
    }
}

#[test]
fn type_variable_bound_parameterization_like_ecj() {
    let silent: &[&str] = &[
        "class A<B> { class Inner {} }\nclass X<T extends A<String>> { T.Inner f; }\n",
        "class A<B> { class Inner {} }\nclass X<T extends A<String>> { java.util.List<T.Inner> l; }\n",
        "class A<B> { class Inner {} }\nclass X<T extends A<String>> { void m(T.Inner p) {} }\n",
        "class A<B> { class Inner {} }\nclass X<T extends A<String>> { T.Inner[] f; }\n",
        "class A<B> { class Inner { class Inner2 {} } }\nclass X<T extends A<String>> { T.Inner.Inner2 f; }\n",
        "class A<B> { class Inner {} }\nclass X<T extends A<String>> { T.Inner r() { return null; } Object o = (T.Inner) null; }\n",
        "class A<B> { class Inner {} }\nclass X<T extends A<String>> { java.util.List<? extends T.Inner> l; }\n",
    ];
    for source in silent {
        let Some(text) = ecj_full_text("X.java", source) else {
            return;
        };
        assert!(
            !text.contains("ERROR")
                && !text.contains("WARNING")
                && !text.contains("raw type")
                && !text.contains("cannot be resolved")
                && !text.contains("Illegal qualified"),
            "{source}\n{text}"
        );
    }
    let raw = "class A<B> { class Inner {} }\nclass X<T extends A> { T.Inner f; }\n";
    let Some(text) = ecj_full_text("X.java", raw) else {
        return;
    };
    assert!(text.contains("A is a raw type"), "{text}");
    assert!(text.contains("A.Inner is a raw type"), "{text}");
    assert!(!text.contains("ERROR"), "{text}");
    let allocation = "class A<B> { class Inner {} }\nclass X<T extends A<String>> { Object n = new T.Inner(); }\n";
    let Some(text) = ecj_full_text("X.java", allocation) else {
        return;
    };
    assert!(
        !text.contains("raw type")
            && !text.contains("cannot be resolved")
            && !text.contains("Illegal qualified"),
        "{text}"
    );
    let annotations: &[(&str, &str)] = &[
        (
            "class X<T extends java.lang.Thread> { @T.State int f; }\n",
            "Thread.State is not an annotation type",
        ),
        (
            "class H { static class N<K> {} }\nclass X<T extends H> { @T.N int f; }\n",
            "T.N is not an annotation type",
        ),
        (
            "class A<B> { class Inner {} }\nclass X<T extends A<String>> { @T.Inner int f; }\n",
            "A<String>.Inner is not an annotation type",
        ),
        (
            "class A<B> { static class Inner {} }\nclass X<T extends A<String>> { @T.Inner int f; }\n",
            "A.Inner is not an annotation type",
        ),
        (
            "class X<T extends java.util.HashMap<String,String>> { @T.Entry int f; }\n",
            "Map.Entry is not an annotation type",
        ),
        (
            "class X<T extends java.lang.Runnable & java.util.Map> { @T.Entry int f; }\n",
            "Map.Entry is not an annotation type",
        ),
        (
            "class A { static class N<K> {} }\nclass X<T extends A> { @T.N int f; }\n",
            "T.N is not an annotation type",
        ),
    ];
    for (source, expected) in annotations {
        let Some(text) = ecj_full_text("X.java", source) else {
            return;
        };
        assert_eq!(
            text.matches(expected).count(),
            1,
            "{source}\nexpected exactly one `{expected}`\n{text}"
        );
    }
}

#[test]
fn type_variable_permits_like_ecj() {
    ecj_exact(
        "sealed class X<U> permits U.Inner {}\n",
        r#"----------
1. ERROR in T.java (at line 1)
	sealed class X<U> permits U.Inner {}
	                          ^
U cannot be resolved to a type
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "class A { static class Inner {} }\nsealed class X<U extends A> permits U.Inner {}\n",
        r#"----------
1. ERROR in T.java (at line 2)
	sealed class X<U extends A> permits U.Inner {}
	                                    ^
U cannot be resolved to a type
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "class Outer<U> { sealed class X permits U.Inner {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	class Outer<U> { sealed class X permits U.Inner {} }
	                                        ^^^^^^^
Illegal qualified access from the type parameter U
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "class A { static class Inner {} }\nclass Outer<U extends A> { sealed class X permits U.Inner {} }\n",
        r#"----------
1. ERROR in T.java (at line 2)
	class Outer<U extends A> { sealed class X permits U.Inner {} }
	                                                  ^^^^^^^
Permitted type Inner does not declare Outer<U>.X as a direct supertype
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "class A {}\nclass Outer<U extends A> { sealed class X permits U.Inner {} }\n",
        r#"----------
1. ERROR in T.java (at line 2)
	class Outer<U extends A> { sealed class X permits U.Inner {} }
	                                                  ^^^^^^^
U.Inner cannot be resolved to a type
----------
1 problem (1 error)
"#,
    );
}

#[test]
fn type_variable_ambiguous_member_like_ecj() {
    ecj_exact(
        "interface I { class Inner {} }\ninterface J { class Inner {} }\nclass X<U extends I & J> { U.Inner f; }\n",
        r#"----------
1. ERROR in T.java (at line 3)
	class X<U extends I & J> { U.Inner f; }
	                           ^^^^^^^
The type U.Inner is ambiguous
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "interface I { class Inner { static class Inner2 {} } }\ninterface J { class Inner { static class Inner2 {} } }\nclass X<U extends I & J> { U.Inner.Inner2 f; }\n",
        r#"----------
1. ERROR in T.java (at line 3)
	class X<U extends I & J> { U.Inner.Inner2 f; }
	                           ^^^^^^^
The type U.Inner is ambiguous
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "interface I { @interface Inner {} }\ninterface J { @interface Inner {} }\nclass X<U extends I & J> { @U.Inner int f; }\n",
        r#"----------
1. ERROR in T.java (at line 3)
	class X<U extends I & J> { @U.Inner int f; }
	                            ^^^^^^^
The type U.Inner is ambiguous
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "class C { static class Inner {} }\ninterface I { class Inner {} }\nclass X<U extends C & I> { U.Inner f; }\n",
        r#"----------
1. ERROR in T.java (at line 3)
	class X<U extends C & I> { U.Inner f; }
	                           ^^^^^^^
The type U.Inner is ambiguous
----------
1 problem (1 error)
"#,
    );
}

#[test]
fn type_variable_declaration_annotations_like_ecj() {
    ecj_exact(
        "@U.Inner class X<U> {}\n",
        r#"----------
1. ERROR in T.java (at line 1)
	@U.Inner class X<U> {}
	 ^
Cannot make a static reference to the non-static type U
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "class X<@U.Inner U> {}\n",
        r#"----------
1. ERROR in T.java (at line 1)
	class X<@U.Inner U> {}
	         ^
Cannot make a static reference to the non-static type U
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "class A { @interface Inner {} }\nclass X<U extends A> { @U.Inner class Y {} }\n",
        r#"----------
1. ERROR in T.java (at line 2)
	class X<U extends A> { @U.Inner class Y {} }
	                        ^
Cannot make a static reference to the non-static type U
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "class X<U> { void m() { @U.Inner class Y {} } }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	class X<U> { void m() { @U.Inner class Y {} } }
	                         ^
Cannot make a static reference to the non-static type U
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "class X { <@U.Inner U> void m() {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	class X { <@U.Inner U> void m() {} }
	            ^^^^^^^
Illegal qualified access from the type parameter U
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "class X<U> { static class Y { @U.Inner int f; } }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	class X<U> { static class Y { @U.Inner int f; } }
	                               ^
Cannot make a static reference to the non-static type U
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "class X<U> { record R(@U.Inner int a) {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	class X<U> { record R(@U.Inner int a) {} }
	                       ^
Cannot make a static reference to the non-static type U
----------
1 problem (1 error)
"#,
    );
}

#[test]
fn type_variable_member_visibility_like_ecj() {
    ecj_exact(
        "class A { private static class Inner {} }\nclass X<U extends A> { U.Inner f; }\n",
        r#"----------
1. WARNING in T.java (at line 1)
	class A { private static class Inner {} }
	                               ^^^^^
The type A.Inner is never used locally
----------
2. ERROR in T.java (at line 2)
	class X<U extends A> { U.Inner f; }
	                       ^^^^^^^
The type U.Inner is not visible
----------
2 problems (1 error, 1 warning)
"#,
    );
    ecj_exact(
        "class A { private static class Inner {} }\nclass B extends A {}\nclass X<U extends B> { U.Inner f; }\n",
        r#"----------
1. WARNING in T.java (at line 1)
	class A { private static class Inner {} }
	                               ^^^^^
The type A.Inner is never used locally
----------
2. ERROR in T.java (at line 3)
	class X<U extends B> { U.Inner f; }
	                       ^^^^^^^
The type U.Inner is not visible
----------
2 problems (1 error, 1 warning)
"#,
    );
    ecj_exact(
        "class A { private @interface Inner {} }\nclass X<U extends A> { @U.Inner int f; }\n",
        r#"----------
1. WARNING in T.java (at line 1)
	class A { private @interface Inner {} }
	                             ^^^^^
The type A.Inner is never used locally
----------
2. ERROR in T.java (at line 2)
	class X<U extends A> { @U.Inner int f; }
	                        ^^^^^^^
The type U.Inner is not visible
----------
2 problems (1 error, 1 warning)
"#,
    );
}

#[test]
fn type_variable_array_bound_like_ecj() {
    ecj_exact(
        "class X<U extends String[]> { U.Inner f; }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	class X<U extends String[]> { U.Inner f; }
	                  ^^^^^^^^
The array type String[] cannot be used as a type parameter bound
----------
2. ERROR in T.java (at line 1)
	class X<U extends String[]> { U.Inner f; }
	                              ^^^^^^^
Illegal qualified access from the type parameter U
----------
2 problems (2 errors)
"#,
    );
    ecj_exact(
        "class X<U extends Object & String[]> { U.Inner f; }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	class X<U extends Object & String[]> { U.Inner f; }
	                           ^^^^^^^^
The array type String[] cannot be used as a type parameter bound
----------
2. ERROR in T.java (at line 1)
	class X<U extends Object & String[]> { U.Inner f; }
	                                       ^^^^^^^
U.Inner cannot be resolved to a type
----------
2 problems (2 errors)
"#,
    );
}

#[test]
fn type_variable_member_visibility_binary_bound_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::create_dir(work.path().join("p")).unwrap();
    std::fs::create_dir(work.path().join("bin")).unwrap();
    std::fs::write(
        work.path().join("p/A.java"),
        "package p; public class A { private static class Inner {} protected static class Prot {} static class Pkg {} public static class Pub {} }\n",
    )
    .unwrap();
    let compiled = Command::new(jdk.javac())
        .current_dir(work.path())
        .args(["-d", "bin", "p/A.java"])
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        decode(&compiled.stderr) + &decode(&compiled.stdout)
    );
    std::fs::write(
        work.path().join("X.java"),
        "class X<T extends p.A> { T.Inner a; T.Pkg b; T.Prot c; T.Pub d; }\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .args([
            "--mode=ecj",
            "--release",
            "21",
            "-cp",
            "bin",
            "-d",
            "none",
            "X.java",
        ])
        .output()
        .unwrap();
    let text = normalize_paths(
        decode(&output.stdout) + &decode(&output.stderr),
        work.path(),
    );
    assert_eq!(text.matches("is not visible").count(), 3, "{text}");
    assert!(text.contains("The type T.Inner is not visible"), "{text}");
    assert!(text.contains("The type T.Pkg is not visible"), "{text}");
    assert!(text.contains("The type T.Prot is not visible"), "{text}");
    assert!(!text.contains("T.Pub is not visible"), "{text}");
    let silent = [
        "interface I { class Inner {} }\ninterface J extends I {}\ninterface K extends I {}\nclass X<T extends J & K> { T.Inner f; }\n",
        "class A { @interface Inner {} }\nclass X { <@T.Inner T extends A> void m() {} }\n",
        "class A { public static class Inner {} }\nclass X<T extends A> { T.Inner f; }\n",
    ];
    for source in silent {
        let Some(text) = ecj_full_text("X.java", source) else {
            return;
        };
        assert!(
            !text.contains("ERROR")
                && !text.contains("is ambiguous")
                && !text.contains("is not visible"),
            "{source}\n{text}"
        );
    }
    let Some(text) = ecj_full_text(
        "X.java",
        "sealed class X<T> permits T.Inner {}\nclass T { static class Inner {} }\n",
    ) else {
        return;
    };
    assert!(
        text.contains("Permitted type Inner does not declare X<T> as a direct supertype")
            && !text.contains("T cannot be resolved to a type"),
        "{text}"
    );
}

#[test]
fn empty_statement_after_if_without_else_reported_once() {
    ecj_exact_args(
        r#"class H { void o() { if (true) ; } }
"#,
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	class H { void o() { if (true) ; } }
	                               ^
Empty control-flow statement
----------
1 problem (1 warning)
"#,
    );
}

#[test]
fn member_class_empty_statements_reported_once() {
    ecj_exact_args(
        r#"class N { static class K { void m(){ ; } void n(boolean b){ if (b) ; } } }
"#,
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	class N { static class K { void m(){ ; } void n(boolean b){ if (b) ; } } }
	                                     ^
Unnecessary semicolon
----------
2. WARNING in T.java (at line 1)
	class N { static class K { void m(){ ; } void n(boolean b){ if (b) ; } } }
	                                                                   ^
Empty control-flow statement
----------
2 problems (2 warnings)
"#,
    );
}

#[test]
fn fallthrough_after_infinite_loops_uses_liveness() {
    ecj_exact_args(
        r#"class F {
  void f(int x) {
    switch (x) {
      case 0: while (true) {}
      case 1: x++;
      case 2: for (;;) {}
      case 3: do {} while (true);
      case 4: x++; break;
    }
  }
}
"#,
        &["-warn:fallthrough"],
        r#"----------
1. WARNING in T.java (at line 6)
	case 2: for (;;) {}
	^^^^^^
Switch case may be entered by falling through previous case. If intended, add a new comment //$FALL-THROUGH$ on the line above
----------
1 problem (1 warning)
"#,
    );
}

#[test]
fn multi_catch_unreachable_spans_each_alternative() {
    ecj_exact_args(
        r#"import java.io.*;
import java.text.*;
class M2 {
  void m() {
    try {} catch (IOException | ParseException e) {}
  }
}
"#,
        &[],
        r#"----------
1. ERROR in T.java (at line 5)
	try {} catch (IOException | ParseException e) {}
	              ^^^^^^^^^^^
Unreachable catch block for IOException. This exception is never thrown from the try statement body
----------
2. ERROR in T.java (at line 5)
	try {} catch (IOException | ParseException e) {}
	                            ^^^^^^^^^^^^^^
Unreachable catch block for ParseException. This exception is never thrown from the try statement body
----------
2 problems (2 errors)
"#,
    );
}

#[test]
fn throws_clause_non_throwable_reads_like_ecj() {
    ecj_exact(
        r#"class T {
  void m() throws String { }
}
"#,
        r#"----------
1. ERROR in T.java (at line 2)
	void m() throws String { }
	                ^^^^^^
No exception of type String can be thrown; an exception type must be a subclass of Throwable
----------
1 problem (1 error)
"#,
    );
}

#[test]
fn throws_parameterized_and_invisible_members_read_like_ecj() {
    ecj_exact_args(
        "class A {\n    private static class P {}\n    private static class B {\n        static class C {}\n    }\n    private static class ThrowP extends Exception {}\n    static class Q {}\n}\nclass Gen<T> {}\nclass Ex<T> extends Exception {}\nclass NotGen {}\nclass C {\n    void m() throws A.P {}\n    void n() throws Gen<A.P> {}\n    void o() throws java.util.List<A.P> {}\n    void p() throws Ex<A.P> {}\n    void q() throws A.ThrowP {}\n    void r() throws A.B.C {}\n    void s() throws A.P, Gen<A.Q>, A.B.C {}\n    void u() throws A.P<> {}\n    void v() throws Gen<> {}\n    void w() throws NotGen<> {}\n}\nclass D<T extends A> { void t() throws T.P {} void t2() throws T.P<> {} }\n",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 10)
	class Ex<T> extends Exception {}
	                    ^^^^^^^^^
The generic class Ex<T> may not subclass java.lang.Throwable
----------
2. ERROR in T.java (at line 13)
	void m() throws A.P {}
	                ^^^
The type A.P is not visible
----------
3. ERROR in T.java (at line 13)
	void m() throws A.P {}
	                ^^^
No exception of type A.P can be thrown; an exception type must be a subclass of Throwable
----------
4. ERROR in T.java (at line 14)
	void n() throws Gen<A.P> {}
	                ^^^
Cannot use the parameterized type Gen<A.P> either in catch block or throws clause
----------
5. ERROR in T.java (at line 14)
	void n() throws Gen<A.P> {}
	                    ^^^
The type A.P is not visible
----------
6. ERROR in T.java (at line 15)
	void o() throws java.util.List<A.P> {}
	                ^^^^^^^^^^^^^^
Cannot use the parameterized type List<A.P> either in catch block or throws clause
----------
7. ERROR in T.java (at line 15)
	void o() throws java.util.List<A.P> {}
	                               ^^^
The type A.P is not visible
----------
8. ERROR in T.java (at line 16)
	void p() throws Ex<A.P> {}
	                ^^
Cannot use the parameterized type Ex<A.P> either in catch block or throws clause
----------
9. ERROR in T.java (at line 16)
	void p() throws Ex<A.P> {}
	                   ^^^
The type A.P is not visible
----------
10. ERROR in T.java (at line 17)
	void q() throws A.ThrowP {}
	                ^^^^^^^^
The type A.ThrowP is not visible
----------
11. ERROR in T.java (at line 18)
	void r() throws A.B.C {}
	                ^^^
The type A.B is not visible
----------
12. ERROR in T.java (at line 18)
	void r() throws A.B.C {}
	                ^^^^^
No exception of type A.B can be thrown; an exception type must be a subclass of Throwable
----------
13. ERROR in T.java (at line 19)
	void s() throws A.P, Gen<A.Q>, A.B.C {}
	                ^^^
The type A.P is not visible
----------
14. ERROR in T.java (at line 19)
	void s() throws A.P, Gen<A.Q>, A.B.C {}
	                ^^^
No exception of type A.P can be thrown; an exception type must be a subclass of Throwable
----------
15. ERROR in T.java (at line 19)
	void s() throws A.P, Gen<A.Q>, A.B.C {}
	                     ^^^
Cannot use the parameterized type Gen<A.Q> either in catch block or throws clause
----------
16. ERROR in T.java (at line 19)
	void s() throws A.P, Gen<A.Q>, A.B.C {}
	                               ^^^
The type A.B is not visible
----------
17. ERROR in T.java (at line 19)
	void s() throws A.P, Gen<A.Q>, A.B.C {}
	                               ^^^^^
No exception of type A.B can be thrown; an exception type must be a subclass of Throwable
----------
18. ERROR in T.java (at line 20)
	void u() throws A.P<> {}
	                ^^^
The type A.P is not visible
----------
19. ERROR in T.java (at line 21)
	void v() throws Gen<> {}
	                ^^^
Incorrect number of arguments for type Gen<T>; it cannot be parameterized with arguments <>
----------
20. ERROR in T.java (at line 22)
	void w() throws NotGen<> {}
	                ^^^^^^
The type NotGen is not generic; it cannot be parameterized with arguments <>
----------
21. ERROR in T.java (at line 24)
	class D<T extends A> { void t() throws T.P {} void t2() throws T.P<> {} }
	                                       ^^^
The type T.P is not visible
----------
22. ERROR in T.java (at line 24)
	class D<T extends A> { void t() throws T.P {} void t2() throws T.P<> {} }
	                                       ^^^
No exception of type A.P can be thrown; an exception type must be a subclass of Throwable
----------
23. ERROR in T.java (at line 24)
	class D<T extends A> { void t() throws T.P {} void t2() throws T.P<> {} }
	                                                               ^^^
The type T.P is not visible
----------
23 problems (23 errors)
"#,
    );
}

#[test]
fn throws_top_level_package_private_type_reports_non_throwable_like_ecj() {
    let Some(lines) = ecj_problems(
        &[
            ("p/H.java", "package p;\nclass H {}\n"),
            (
                "T.java",
                "class T { void h() throws p.H {} void h2() throws p.H<> {} }\n",
            ),
        ],
        &["--release", "21", "-nowarn"],
    ) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "The type p.H is not visible",
            "No exception of type H can be thrown; an exception type must be a subclass of Throwable",
            "The type p.H is not visible",
        ]
    );
}

#[test]
fn member_semicolons_read_like_ecj() {
    ecj_exact_args(
        r#"class C { ; int x; ; }
"#,
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	class C { ; int x; ; }
	          ^
Unnecessary semicolon
----------
2. WARNING in T.java (at line 1)
	class C { ; int x; ; }
	                   ^
Unnecessary semicolon
----------
2 problems (2 warnings)
"#,
    );
}

#[test]
fn enum_semicolons_read_like_ecj() {
    ecj_exact_args(
        "enum E { A; int x; ; }\n",
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	enum E { A; int x; ; }
	                   ^
Unnecessary semicolon
----------
1 problem (1 warning)
"#,
    );
    ecj_exact_args(
        "enum E { A; ; ; }\n",
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	enum E { A; ; ; }
	            ^
Unnecessary semicolon
----------
2. WARNING in T.java (at line 1)
	enum E { A; ; ; }
	              ^
Unnecessary semicolon
----------
2 problems (2 warnings)
"#,
    );
    ecj_exact_args(
        "enum E { A; void m() {} ; }\n",
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	enum E { A; void m() {} ; }
	                        ^
Unnecessary semicolon
----------
1 problem (1 warning)
"#,
    );
    ecj_exact_args("enum E { A; int x; }\n", &["-warn:semicolon"], "");
    ecj_exact_args("enum E { ; int x; }\n", &["-warn:semicolon"], "");
}

#[test]
fn top_level_semicolons_read_like_ecj() {
    ecj_exact_args(
        "; class C {}\n",
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	; class C {}
	^
Unnecessary semicolon
----------
1 problem (1 warning)
"#,
    );
    ecj_exact_args(
        ";; class C {}\n",
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	;; class C {}
	^
Unnecessary semicolon
----------
2. WARNING in T.java (at line 1)
	;; class C {}
	 ^
Unnecessary semicolon
----------
2 problems (2 warnings)
"#,
    );
    ecj_exact_args(
        "class C {} ;\n",
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	class C {} ;
	           ^
Unnecessary semicolon
----------
1 problem (1 warning)
"#,
    );
    ecj_exact_args(
        "package p;; class C {}\n",
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	package p;; class C {}
	          ^
Unnecessary semicolon
----------
1 problem (1 warning)
"#,
    );
    ecj_exact_args("package p; class C {}\n", &["-warn:semicolon"], "");
    ecj_exact_args(
        "import java.util.List; ; class C {}\n",
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	import java.util.List; ; class C {}
	                       ^
Unnecessary semicolon
----------
1 problem (1 warning)
"#,
    );
    ecj_exact_args(
        ";\n",
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	;
	^
Unnecessary semicolon
----------
1 problem (1 warning)
"#,
    );
}

#[test]
fn implicit_class_semicolons_reported_once_like_ecj() {
    ecj_exact_release(
        "void m() {} ;\n",
        "21",
        &["-warn:semicolon"],
        r#"----------
1. ERROR in T.java (at line 1)
	void m() {} ;
	^
The Java feature 'Compact Source Files and Instance Main Methods' is only available with source level 25 and above
----------
2. ERROR in T.java (at line 1)
	void m() {} ;
	^
Implicitly declared class must have a candidate main method
----------
3. WARNING in T.java (at line 1)
	void m() {} ;
	            ^
Unnecessary semicolon
----------
3 problems (2 errors, 1 warning)
"#,
    );
    for release in ["25", "27"] {
        if release == "27" && !jdk::latest().is_some_and(|j| j.feature >= 27) {
            continue;
        }
        ecj_exact_release(
            "void main() {} ;\n",
            release,
            &["-warn:semicolon"],
            r#"----------
1. WARNING in T.java (at line 1)
	void main() {} ;
	               ^
Unnecessary semicolon
----------
1 problem (1 warning)
"#,
        );
        ecj_exact_release(
            ";\nvoid main() {}\n",
            release,
            &["-warn:semicolon"],
            r#"----------
1. WARNING in T.java (at line 1)
	;
	^
Unnecessary semicolon
----------
1 problem (1 warning)
"#,
        );
    }
    ecj_exact_release(
        "void main() { ; }\n",
        "25",
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	void main() { ; }
	              ^
Unnecessary semicolon
----------
1 problem (1 warning)
"#,
    );
}

#[test]
fn semicolon_eof_order_reads_like_ecj() {
    ecj_exact_args(
        "class C { ;",
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	class C { ;
	          ^
Unnecessary semicolon
----------
2. ERROR in T.java (at line 1)
	class C { ;
	          ^
Syntax error, insert "}" to complete ClassBody
----------
2 problems (1 error, 1 warning)
"#,
    );
    ecj_exact_args(
        "enum E { A; ;",
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	enum E { A; ;
	            ^
Unnecessary semicolon
----------
2. ERROR in T.java (at line 1)
	enum E { A; ;
	            ^
Syntax error, insert "}" to complete EnumBody
----------
2 problems (1 error, 1 warning)
"#,
    );
    ecj_exact_args(
        "class C { void m() { ; ;",
        &["-warn:semicolon"],
        r#"----------
1. ERROR in T.java (at line 1)
	class C { void m() { ; ;
	        ^
Syntax error, insert "}" to complete ClassBody
----------
2. WARNING in T.java (at line 1)
	class C { void m() { ; ;
	                     ^
Unnecessary semicolon
----------
3. ERROR in T.java (at line 1)
	class C { void m() { ; ;
	                       ^
Syntax error, insert "}" to complete MethodBody
----------
4. WARNING in T.java (at line 1)
	class C { void m() { ; ;
	                       ^
Unnecessary semicolon
----------
4 problems (2 errors, 2 warnings)
"#,
    );
    ecj_exact_args(
        "class C { ; }\n",
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	class C { ; }
	          ^
Unnecessary semicolon
----------
1 problem (1 warning)
"#,
    );
    ecj_exact_args(
        "class C { class D { ;",
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	class C { class D { ;
	                    ^
Unnecessary semicolon
----------
2. ERROR in T.java (at line 1)
	class C { class D { ;
	                    ^
Syntax error, insert "}" to complete ClassBody
----------
3. ERROR in T.java (at line 1)
	class C { class D { ;
	                    ^
Syntax error, insert "}" to complete ClassBody
----------
3 problems (2 errors, 1 warning)
"#,
    );
    ecj_exact_args(
        "class C { class D { ; ;",
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	class C { class D { ; ;
	                    ^
Unnecessary semicolon
----------
2. WARNING in T.java (at line 1)
	class C { class D { ; ;
	                      ^
Unnecessary semicolon
----------
3. ERROR in T.java (at line 1)
	class C { class D { ; ;
	                      ^
Syntax error, insert "}" to complete ClassBody
----------
4. ERROR in T.java (at line 1)
	class C { class D { ; ;
	                      ^
Syntax error, insert "}" to complete ClassBody
----------
4 problems (2 errors, 2 warnings)
"#,
    );
    ecj_exact_args(
        "class C { void m() { class D { ;",
        &["-warn:semicolon"],
        r#"----------
1. ERROR in T.java (at line 1)
	class C { void m() { class D { ;
	        ^
Syntax error, insert "}" to complete ClassBody
----------
2. ERROR in T.java (at line 1)
	class C { void m() { class D { ;
	                               ^
Syntax error, insert "}" to complete ClassBody
----------
3. ERROR in T.java (at line 1)
	class C { void m() { class D { ;
	                               ^
Syntax error, insert "}" to complete MethodBody
----------
4. WARNING in T.java (at line 1)
	class C { void m() { class D { ;
	                               ^
Unnecessary semicolon
----------
4 problems (3 errors, 1 warning)
"#,
    );
    ecj_exact_args(
        "class C { void m() { class D { ; ;",
        &["-warn:semicolon"],
        r#"----------
1. ERROR in T.java (at line 1)
	class C { void m() { class D { ; ;
	        ^
Syntax error, insert "}" to complete ClassBody
----------
2. WARNING in T.java (at line 1)
	class C { void m() { class D { ; ;
	                               ^
Unnecessary semicolon
----------
3. ERROR in T.java (at line 1)
	class C { void m() { class D { ; ;
	                                 ^
Syntax error, insert "}" to complete ClassBody
----------
4. ERROR in T.java (at line 1)
	class C { void m() { class D { ; ;
	                                 ^
Syntax error, insert "}" to complete MethodBody
----------
5. WARNING in T.java (at line 1)
	class C { void m() { class D { ; ;
	                                 ^
Unnecessary semicolon
----------
5 problems (3 errors, 2 warnings)
"#,
    );
}

#[test]
fn implicit_recovery_suppresses_empty_statements_like_ecj() {
    ecj_exact_release(
        "void main() { ; ;",
        "25",
        &["-warn:semicolon"],
        r#"----------
1. ERROR in T.java (at line 1)
	void main() { ; ;
	                ^
Syntax error, insert "}" to complete MethodBody
----------
1 problem (1 error)
"#,
    );
    ecj_exact_release(
        "void a() { ; } void main() { ;",
        "25",
        &["-warn:semicolon"],
        r#"----------
1. ERROR in T.java (at line 1)
	void a() { ; } void main() { ;
	                             ^
Syntax error, insert "}" to complete MethodBody
----------
1 problem (1 error)
"#,
    );
    ecj_exact_release(
        "void main() { ; ; }\n",
        "25",
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	void main() { ; ; }
	              ^
Unnecessary semicolon
----------
2. WARNING in T.java (at line 1)
	void main() { ; ; }
	                ^
Unnecessary semicolon
----------
2 problems (2 warnings)
"#,
    );
    ecj_exact_release(
        "void main() { ; ; Unknown x; }\n",
        "25",
        &["-warn:semicolon"],
        r#"----------
1. WARNING in T.java (at line 1)
	void main() { ; ; Unknown x; }
	              ^
Unnecessary semicolon
----------
2. WARNING in T.java (at line 1)
	void main() { ; ; Unknown x; }
	                ^
Unnecessary semicolon
----------
3. ERROR in T.java (at line 1)
	void main() { ; ; Unknown x; }
	                  ^^^^^^^
Unknown cannot be resolved to a type
----------
3 problems (1 error, 2 warnings)
"#,
    );
}

#[test]
fn fallthrough_to_pattern_spans_label_like_ecj() {
    ecj_exact(
        "class T { void m(Object o) { switch (o) { case Integer i: System.out.println(i); case String s: System.out.println(s); break; default: break; } } }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	class T { void m(Object o) { switch (o) { case Integer i: System.out.println(i); case String s: System.out.println(s); break; default: break; } } }
	                                                                                 ^^^^^^^^^^^^^
Illegal fall-through to a pattern
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "class T { void m(Object o) { switch (o) { case Integer i: System.out.println(i); break; case String s: System.out.println(s); break; default: break; } } }\n",
        "",
    );
    ecj_exact(
        "class T { int m(Object o) { return switch (o) { case Integer i: yield i; case String s: yield s.length(); default: yield 0; }; } }\n",
        "",
    );
}

#[test]
fn switch_expression_fallthrough_reads_like_ecj() {
    ecj_exact_args(
        r#"class T {
  int m(int x) {
    return switch (x) {
      case 0: x++;
      case 1: yield x;
      default: yield 0;
    };
  }
}
"#,
        &["-warn:fallthrough"],
        r#"----------
1. WARNING in T.java (at line 5)
	case 1: yield x;
	^^^^^^
Switch case may be entered by falling through previous case. If intended, add a new comment //$FALL-THROUGH$ on the line above
----------
1 problem (1 warning)
"#,
    );
}

#[test]
fn documented_switch_expression_fallthrough_reads_like_ecj() {
    ecj_exact_args(
        r#"class T {
  int m(int x) {
    return switch (x) {
      case 0: x++;
              //$FALL-THROUGH$
      case 1: yield x;
      default: yield 0;
    };
  }
}
"#,
        &["-warn:fallthrough"],
        "",
    );
}

#[test]
fn unused_allocation_in_for_init_reads_like_ecj() {
    ecj_exact_args(
        r#"class T {
  boolean b;
  void m() {
    for (new Object(); b;) { }
  }
}
"#,
        &["-warn:unusedAllocation"],
        r#"----------
1. WARNING in T.java (at line 4)
	for (new Object(); b;) { }
	     ^^^^^^^^^^^^
The allocated object is never used
----------
1 problem (1 warning)
"#,
    );
}

#[test]
fn multi_catch_never_thrown_reports_only_unreached_alternative() {
    ecj_exact(
        r#"import java.io.*;
import java.text.*;
class T {
  void m() {
    try { throw new IOException(); } catch (IOException | ParseException e) {}
  }
}
"#,
        r#"----------
1. ERROR in T.java (at line 5)
	try { throw new IOException(); } catch (IOException | ParseException e) {}
	                                                      ^^^^^^^^^^^^^^
Unreachable catch block for ParseException. This exception is never thrown from the try statement body
----------
1 problem (1 error)
"#,
    );
}

#[test]
fn valid_multi_catch_generates_runnable_class_in_ecj_mode() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let out = work.path().join("out");
    std::fs::create_dir(&out).unwrap();
    std::fs::write(
        work.path().join("T.java"),
        r#"import java.io.*;
import java.text.*;
class T {
  static String m(boolean b) {
    try { if (b) throw new IOException(); throw new ParseException("x", 0); }
    catch (IOException | ParseException e) { return e.getClass().getSimpleName(); }
  }
  public static void main(String[] args) {
    System.out.println(m(true));
    System.out.println(m(false));
  }
}
"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--mode=ecj", "--release", "21", "-d"])
        .arg(&out)
        .arg("T.java")
        .output()
        .unwrap();
    let text = decode(&output.stdout) + &decode(&output.stderr);
    assert!(output.status.success(), "{text}");
    assert!(out.join("T.class").exists());
    let java = jdk
        .home
        .join("bin")
        .join(if cfg!(windows) { "java.exe" } else { "java" });
    let run = Command::new(java)
        .arg("-XX:-UsePerfData")
        .args(["-cp"])
        .arg(&out)
        .arg("T")
        .output()
        .unwrap();
    let stdout = decode(&run.stdout);
    let stderr = decode(&run.stderr);
    assert!(run.status.success(), "{stdout}{stderr}");
    assert_eq!(stdout, "IOException\nParseException\n");
}

fn ecj_problem_marks(
    files: &[(&str, &str)],
    args: &[&str],
) -> Option<Vec<(char, usize, usize, String)>> {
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
        .env("CLASSPATH", ".")
        .arg("--mode=ecj")
        .args(args)
        .args(["-d", "none"])
        .args(files.iter().map(|(name, _)| *name))
        .output()
        .unwrap();
    let lines: Vec<String> = (decode(&output.stdout) + &decode(&output.stderr))
        .split('\n')
        .map(|l| l.to_string())
        .collect();
    let mut marks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = &lines[i];
        let severity = if line.contains(". WARNING in ") {
            'W'
        } else if line.contains(". ERROR in ") {
            'E'
        } else {
            i += 1;
            continue;
        };
        let source = lines[i + 1].trim_start_matches('\t');
        let caret = lines[i + 2].trim_start_matches('\t');
        let message = lines[i + 3].clone();
        let start = caret.find('^').unwrap();
        let width = caret[start..].chars().take_while(|c| *c == '^').count();
        let _ = source;
        marks.push((severity, start, width, message));
        i += 4;
    }
    Some(marks)
}

fn marks(values: &[(char, usize, usize, &str)]) -> Vec<(char, usize, usize, String)> {
    values
        .iter()
        .map(|(s, c, w, m)| (*s, *c, *w, m.to_string()))
        .collect()
}

#[test]
fn unchecked_generic_method_invocation_reads_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\npublic class T { static <Tt> void g(List<Tt> x){} void m(){ List l = null; g(l); } }\n",
        )],
        &["--release", "21", "-warn:+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'W',
                60,
                4,
                "List is a raw type. References to generic type List<E> should be parameterized"
            ),
            (
                'W',
                75,
                4,
                "Type safety: Unchecked invocation g(List) of the generic method g(List<Tt>) of type T"
            ),
            (
                'W',
                77,
                1,
                "Type safety: The expression of type List needs unchecked conversion to conform to List<Object>"
            ),
        ])
    );
}

#[test]
fn unchecked_generic_member_invocation_reads_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\npublic class T { class U { <Tt> void g(List<Tt> x){} } void m(){ U u = new U(); List l = null; u.g(l); } }\n",
        )],
        &["--release", "21", "-warn:+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'W',
                80,
                4,
                "List is a raw type. References to generic type List<E> should be parameterized"
            ),
            (
                'W',
                95,
                6,
                "Type safety: Unchecked invocation g(List) of the generic method g(List<Tt>) of type T.U"
            ),
            (
                'W',
                99,
                1,
                "Type safety: The expression of type List needs unchecked conversion to conform to List<Object>"
            ),
        ])
    );
}

#[test]
fn unchecked_generic_constructor_invocation_reads_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\nimport java.util.ArrayList;\npublic class T { class D { <Tt> D(List<Tt> x){} } void m(){ D d = new D(new ArrayList()); } }\n",
        )],
        &["--release", "21", "-warn:+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            ('W', 62, 1, "The value of the local variable d is not used"),
            (
                'W',
                66,
                22,
                "Type safety: Unchecked invocation D(ArrayList) of the generic constructor D(List<Tt>) of type T.D"
            ),
            (
                'W',
                72,
                15,
                "Type safety: The expression of type ArrayList needs unchecked conversion to conform to List<Object>"
            ),
            (
                'W',
                76,
                9,
                "ArrayList is a raw type. References to generic type ArrayList<E> should be parameterized"
            ),
        ])
    );
}

#[test]
fn unchecked_static_generic_via_raw_instance_reads_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\nimport java.util.ArrayList;\npublic class T { static class C<Tt> { static <U> void f(List<U> x){} } void m(){ C c = null; c.f(new ArrayList()); } }\n",
        )],
        &["--release", "21", "-warn:+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'W',
                81,
                1,
                "T.C is a raw type. References to generic type T.C<Tt> should be parameterized"
            ),
            (
                'W',
                93,
                20,
                "The static method f(List<Object>) from the type T.C should be accessed in a static way"
            ),
            (
                'W',
                93,
                20,
                "Type safety: Unchecked invocation f(ArrayList) of the generic method f(List<U>) of type T.C"
            ),
            (
                'W',
                97,
                15,
                "Type safety: The expression of type ArrayList needs unchecked conversion to conform to List<Object>"
            ),
            (
                'W',
                101,
                9,
                "ArrayList is a raw type. References to generic type ArrayList<E> should be parameterized"
            ),
        ])
    );
}

#[test]
fn unchecked_explicit_raw_type_argument_reads_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "Z.java",
            "import java.util.List;\npublic class Z { static <Tt extends List<String>> void g(Tt x){} void m(){ Z.<List>g(null); } }\n",
        )],
        &["--release", "21", "-warn:+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'W',
                75,
                15,
                "Type safety: Unchecked invocation g(null) of the generic method g(Tt) of type Z"
            ),
            (
                'W',
                78,
                4,
                "List is a raw type. References to generic type List<E> should be parameterized"
            ),
        ])
    );
}

#[test]
fn raw_field_assignment_reads_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "public class T { static class C<Tt> { Tt f; } void m(){ C c = new C(); c.f = \"\"; String s = c.f; } }\n",
        )],
        &["--release", "21", "-warn:+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'W',
                56,
                1,
                "T.C is a raw type. References to generic type T.C<Tt> should be parameterized"
            ),
            (
                'W',
                66,
                1,
                "T.C is a raw type. References to generic type T.C<Tt> should be parameterized"
            ),
            (
                'W',
                73,
                1,
                "Type safety: The field f from the raw type T.C is assigned a value of type String. References to generic type T.C<Tt> should be parameterized"
            ),
            (
                'E',
                92,
                3,
                "Type mismatch: cannot convert from Object to String"
            ),
        ])
    );
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\npublic class T { static class C<Tt> { List<?> w; } void m(){ C c = new C(); c.w = null; } }\n",
        )],
        &["--release", "21", "-warn:+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'W',
                61,
                1,
                "T.C is a raw type. References to generic type T.C<Tt> should be parameterized"
            ),
            (
                'W',
                71,
                1,
                "T.C is a raw type. References to generic type T.C<Tt> should be parameterized"
            ),
            (
                'W',
                78,
                1,
                "Type safety: The field w from the raw type T.C is assigned a value of type null. References to generic type T.C<Tt> should be parameterized"
            ),
        ])
    );
}

#[test]
fn unchecked_raw_list_add_reads_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\npublic class T { void m(List l, Object o){ l.add(o); } }\n",
        )],
        &["--release", "21", "-warn:+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'W',
                24,
                4,
                "List is a raw type. References to generic type List<E> should be parameterized"
            ),
            (
                'W',
                43,
                8,
                "Type safety: The method add(Object) belongs to the raw type List. References to generic type List<E> should be parameterized"
            ),
        ])
    );
}

#[test]
fn unchecked_generic_varargs_invocation_reads_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\npublic class T { static class S { <U> void f(List<U>... xs){} } void m(){ S s = new S(); List l = null; s.f(l, l); } }\n",
        )],
        &["--release", "21", "-warn:+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'W',
                56,
                2,
                "Type safety: Potential heap pollution via varargs parameter xs"
            ),
            (
                'W',
                89,
                4,
                "List is a raw type. References to generic type List<E> should be parameterized"
            ),
            (
                'W',
                104,
                9,
                "Type safety: A generic array of List<Object> is created for a varargs parameter"
            ),
            (
                'W',
                104,
                9,
                "Type safety: Unchecked invocation f(List, List) of the generic method f(List<U>...) of type T.S"
            ),
            (
                'W',
                108,
                1,
                "Type safety: The expression of type List needs unchecked conversion to conform to List<Object>"
            ),
            (
                'W',
                111,
                1,
                "Type safety: The expression of type List needs unchecked conversion to conform to List<Object>"
            ),
        ])
    );
}

#[test]
fn unchecked_generic_invocation_primitive_arg_reads_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\npublic class T { static class S { <U> void f(List<U> x, int i){} } void m(){ S s = new S(); List l = null; s.f(l, 1); } }\n",
        )],
        &["--release", "21", "-warn:+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'W',
                92,
                4,
                "List is a raw type. References to generic type List<E> should be parameterized"
            ),
            (
                'W',
                107,
                9,
                "Type safety: Unchecked invocation f(List, int) of the generic method f(List<U>, int) of type T.S"
            ),
            (
                'W',
                111,
                1,
                "Type safety: The expression of type List needs unchecked conversion to conform to List<Object>"
            ),
        ])
    );
}

#[test]
fn unchecked_explicit_generic_constructor_this_reads_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\npublic class T { static class S { <U> S(List<U> x, int i){} S(List l){ this(l, 0); } } }\n",
        )],
        &["--release", "21", "-warn:+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'W',
                62,
                4,
                "List is a raw type. References to generic type List<E> should be parameterized"
            ),
            (
                'W',
                71,
                11,
                "Type safety: Unchecked invocation S(List, int) of the generic constructor S(List<U>, int) of type T.S"
            ),
            (
                'W',
                76,
                1,
                "Type safety: The expression of type List needs unchecked conversion to conform to List<Object>"
            ),
        ])
    );
}

#[test]
fn generic_member_without_raw_type_stays_silent_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[
            (
                "T.java",
                "public class T { static class S { <U> U f(U x){ return x; } } void m(){ S s = new S(); s.f(\"\"); } }\n",
            ),
            (
                "W.java",
                "import java.util.List;\npublic class W { static void m(List<?> x){} void n(){ List l = null; m(l); } }\n",
            ),
        ],
        &["--release", "21", "-warn:+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[(
            'W',
            54,
            4,
            "List is a raw type. References to generic type List<E> should be parameterized"
        )])
    );
}

#[test]
fn raw_field_boxing_assignment_stays_silent_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "public class T { static class Box<U> { U field; void put(Box b){ b.field = 1; } } }\n",
        )],
        &["--release", "21", "-warn:-raw", "-err:+unchecked"],
    ) else {
        return;
    };
    assert_eq!(actual, marks(&[]));
}

#[test]
fn raw_field_unboxing_assignment_stays_silent_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "public class T { static class Box<U> { int field; void put(Box b, Integer i){ b.field = i; } } }\n",
        )],
        &["--release", "21", "-warn:-raw", "-err:+unchecked"],
    ) else {
        return;
    };
    assert_eq!(actual, marks(&[]));
}

#[test]
fn raw_field_widening_renders_source_type_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "public class T { static class Box<U> { long field; void put(Box b){ b.field = 1; } } }\n",
        )],
        &["--release", "21", "-warn:-raw", "-err:+unchecked"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[(
            'E',
            70,
            5,
            "Type safety: The field field from the raw type T.Box is assigned a value of type int. References to generic type T.Box<U> should be parameterized"
        )])
    );
}

#[test]
fn unchecked_generic_invocation_parameterized_owner_arg_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\npublic class T { static class Outer<S> { class Inner<U> {} } static class S2 { <U> void f(List<U> x, Object y){} } void m(){ S2 s = new S2(); List l = null; Outer<String>.Inner<?> v = null; s.f(l, v); } }\n",
        )],
        &["--release", "21", "-warn:+unchecked,+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'W',
                142,
                4,
                "List is a raw type. References to generic type List<E> should be parameterized"
            ),
            (
                'W',
                190,
                9,
                "Type safety: Unchecked invocation f(List, T.Outer<String>.Inner<capture#1-of ?>) of the generic method f(List<U>, Object) of type T.S2"
            ),
            (
                'W',
                194,
                1,
                "Type safety: The expression of type List needs unchecked conversion to conform to List<Object>"
            ),
        ])
    );
}

#[test]
fn raw_field_two_captures_numbered_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.Map;\npublic class T { static class Box<X> { Object f; } void m(Box b, Map<?,?> a, Map<?,?> c){ b.f = a; b.f = c; } }\n",
        )],
        &["--release", "21", "-warn:-raw", "-err:+unchecked"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'E',
                92,
                1,
                "Type safety: The field f from the raw type T.Box is assigned a value of type Map<capture#1-of ?,capture#2-of ?>. References to generic type T.Box<X> should be parameterized"
            ),
            (
                'E',
                101,
                1,
                "Type safety: The field f from the raw type T.Box is assigned a value of type Map<capture#3-of ?,capture#4-of ?>. References to generic type T.Box<X> should be parameterized"
            ),
        ])
    );
}

#[test]
fn unchecked_generic_method_two_capture_args_numbered_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\npublic class T { static class S { <A,B> void f(List<A> x, Object y, Object z){} } void m(List l, List<? super String> w1, List<?> w2){ S s = new S(); s.f(l, w1, w2); } }\n",
        )],
        &["--release", "21", "-warn:-raw", "-err:+unchecked"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'E',
                150,
                14,
                "Type safety: Unchecked invocation f(List, List<capture#1-of ? super String>, List<capture#2-of ?>) of the generic method f(List<A>, Object, Object) of type T.S"
            ),
            (
                'E',
                154,
                1,
                "Type safety: The expression of type List needs unchecked conversion to conform to List<Object>"
            ),
        ])
    );
}

#[test]
fn unchecked_generic_constructor_two_capture_args_numbered_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\npublic class T { static class D { <A,B> D(List<A> x, Object y, Object z){} } void m(List l, List<? super String> w1, List<?> w2){ D d = new D(l, w1, w2); } }\n",
        )],
        &["--release", "21", "-warn:-raw", "-err:+unchecked"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            ('W', 132, 1, "The value of the local variable d is not used"),
            (
                'E',
                136,
                16,
                "Type safety: Unchecked invocation D(List, List<capture#1-of ? super String>, List<capture#2-of ?>) of the generic constructor D(List<A>, Object, Object) of type T.D"
            ),
            (
                'E',
                142,
                1,
                "Type safety: The expression of type List needs unchecked conversion to conform to List<Object>"
            ),
        ])
    );
}

#[test]
fn unchecked_generic_method_repeated_capture_arg_numbered_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\npublic class T { static class S { <A,B> void f(List<A> x, Object y, Object z){} } void m(List l, List<?> w){ S s = new S(); s.f(l, w, w); } }\n",
        )],
        &["--release", "21", "-warn:-raw", "-err:+unchecked"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'E',
                124,
                12,
                "Type safety: Unchecked invocation f(List, List<capture#1-of ?>, List<capture#2-of ?>) of the generic method f(List<A>, Object, Object) of type T.S"
            ),
            (
                'E',
                128,
                1,
                "Type safety: The expression of type List needs unchecked conversion to conform to List<Object>"
            ),
        ])
    );
}

#[test]
fn unchecked_generic_method_multi_capture_args_numbered_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\nimport java.util.Map;\npublic class T { static class S { <U> void f(List<U> x, Map<?,?> y, Map<?,?> z){} } void m(List l, Map<?,?> w1, Map<?,?> w2){ S s = new S(); s.f(l, w1, w2); } }\n",
        )],
        &["--release", "21", "-warn:-raw", "-err:+unchecked"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'E',
                141,
                14,
                "Type safety: Unchecked invocation f(List, Map<capture#1-of ?,capture#2-of ?>, Map<capture#3-of ?,capture#4-of ?>) of the generic method f(List<U>, Map<?,?>, Map<?,?>) of type T.S"
            ),
            (
                'E',
                145,
                1,
                "Type safety: The expression of type List needs unchecked conversion to conform to List<Object>"
            ),
        ])
    );
}

#[test]
fn raw_field_intersection_keeps_object_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "public class T { interface Z {} interface A {} static class Box<X> { Object f; } void m(Box b){ b.f = (Object & Z & A) null; } }\n",
        )],
        &["--release", "21", "-warn:-raw", "-err:+unchecked"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[(
            'E',
            98,
            1,
            "Type safety: The field f from the raw type T.Box is assigned a value of type Object & T.Z & T.A. References to generic type T.Box<X> should be parameterized"
        )])
    );
}

#[test]
fn raw_field_parenthesized_name_span_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "public class T { static class C<U> { U f; } void m(C c){ (c.f) = \"\"; } }\n",
        )],
        &["--release", "21", "-warn:-raw", "-err:+unchecked"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[(
            'E',
            60,
            1,
            "Type safety: The field f from the raw type T.C is assigned a value of type String. References to generic type T.C<U> should be parameterized"
        )])
    );
}

#[test]
fn static_method_wildcard_param_renders_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\npublic class T { static class S { static void m(List<?> x, int i){} } void n(){ S s = null; s.m(null, 1); } }\n",
        )],
        &["--release", "21", "-warn:+unchecked,+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[(
            'W',
            92,
            12,
            "The static method m(List<?>, int) from the type T.S should be accessed in a static way"
        )])
    );
}

#[test]
fn static_generic_method_capture_param_renders_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\npublic class T { static class S { static <U> void m(List<U> x){} } void n(){ S s = null; List<?> w = null; s.m(w); } }\n",
        )],
        &["--release", "21", "-warn:+unchecked,+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[(
            'W',
            107,
            6,
            "The static method m(List<capture#1-of ?>) from the type T.S should be accessed in a static way"
        )])
    );
}

#[test]
fn raw_field_wrapper_constants_stay_silent_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "public class T { static class Box<U> { Byte field; Short sfield; Character cfield; } void put(Box b){ b.field = 1; b.sfield = 2; b.cfield = 3; b.field = 'x'; } }\n",
        )],
        &["--release", "21", "-warn:-raw", "-err:+unchecked"],
    ) else {
        return;
    };
    assert_eq!(actual, marks(&[]));
}

#[test]
fn raw_field_wrapper_out_of_range_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "public class T { static class Box<U> { Byte field; } void put(Box b){ b.field = 300; } }\n",
        )],
        &["--release", "21", "-warn:-raw", "-err:+unchecked"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[('E', 80, 3, "Type mismatch: cannot convert from int to Byte")])
    );
}

#[test]
fn unchecked_generic_invocation_parameterized_owner_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\npublic class T { static class Box<U> { <V> void f(List<V> x){} } void m(){ Box<String> b = null; List l = null; b.f(l); } }\n",
        )],
        &["--release", "21", "-warn:+unchecked,+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'W',
                97,
                4,
                "List is a raw type. References to generic type List<E> should be parameterized"
            ),
            (
                'W',
                112,
                6,
                "Type safety: Unchecked invocation f(List) of the generic method f(List<V>) of type T.Box<String>"
            ),
            (
                'W',
                112,
                1,
                "Null pointer access: The variable b can only be null at this location"
            ),
            (
                'W',
                116,
                1,
                "Type safety: The expression of type List needs unchecked conversion to conform to List<Object>"
            ),
        ])
    );
}

#[test]
fn unchecked_static_generic_parameterized_owner_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\npublic class T { static class Outer<S> { static <V> void f(List<V> x){} } void m(){ Outer<String> o = null; List l = null; o.f(l); } }\n",
        )],
        &["--release", "21", "-warn:+unchecked,+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'W',
                108,
                4,
                "List is a raw type. References to generic type List<E> should be parameterized"
            ),
            (
                'W',
                123,
                6,
                "The static method f(List<Object>) from the type T.Outer<String> should be accessed in a static way"
            ),
            (
                'W',
                123,
                6,
                "Type safety: Unchecked invocation f(List) of the generic method f(List<V>) of type T.Outer<String>"
            ),
            (
                'W',
                127,
                1,
                "Type safety: The expression of type List needs unchecked conversion to conform to List<Object>"
            ),
        ])
    );
}

#[test]
fn unchecked_generic_member_parameterized_outer_owner_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\npublic class T { static class Outer<S> { class Inner { <V> void f(List<V> x){} } } void m(){ Outer<Integer>.Inner i = null; List l = null; i.f(l); } }\n",
        )],
        &["--release", "21", "-warn:+unchecked,+raw"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[
            (
                'W',
                124,
                4,
                "List is a raw type. References to generic type List<E> should be parameterized"
            ),
            (
                'W',
                139,
                6,
                "Type safety: Unchecked invocation f(List) of the generic method f(List<V>) of type T.Outer<Integer>.Inner"
            ),
            (
                'W',
                139,
                1,
                "Null pointer access: The variable i can only be null at this location"
            ),
            (
                'W',
                143,
                1,
                "Type safety: The expression of type List needs unchecked conversion to conform to List<Object>"
            ),
        ])
    );
}

#[test]
fn raw_field_super_object_renders_object_like_ecj() {
    let Some(actual) = ecj_problem_marks(
        &[(
            "T.java",
            "import java.util.List;\npublic class T { static class Box<X> { Object f; } void m(Box b, List<? super Object> w){ b.f = w; } }\n",
        )],
        &["--release", "21", "-warn:-raw", "-err:+unchecked"],
    ) else {
        return;
    };
    assert_eq!(
        actual,
        marks(&[(
            'E',
            92,
            1,
            "Type safety: The field f from the raw type T.Box is assigned a value of type List<Object>. References to generic type T.Box<X> should be parameterized"
        )])
    );
}

#[test]
fn abstract_method_diagnostics_like_ecj() {
    let expected = |lines: &[&str]| -> String {
        let mut text = lines.join("\n");
        text.push('\n');
        text
    };
    let cases: &[(&str, &str, &[&str])] = &[
        (
            "class A { public abstract void b(); }\n",
            "A.java",
            &[
                "----------",
                "1. ERROR in A.java (at line 1)",
                "\tclass A { public abstract void b(); }",
                "\t      ^",
                "The type A must be an abstract class to define abstract methods",
                "----------",
                "2. ERROR in A.java (at line 1)",
                "\tclass A { public abstract void b(); }",
                "\t                               ^^^",
                "The abstract method b in type A can only be defined by an abstract class",
                "----------",
                "2 problems (2 errors)",
            ],
        ),
        (
            "class A { public static abstract void b(); }\n",
            "A.java",
            &[
                "----------",
                "1. ERROR in A.java (at line 1)",
                "\tclass A { public static abstract void b(); }",
                "\t      ^",
                "The type A must be an abstract class to define abstract methods",
                "----------",
                "2. ERROR in A.java (at line 1)",
                "\tclass A { public static abstract void b(); }",
                "\t                                      ^^^",
                "The abstract method b in type A can only set a visibility modifier, one of public or protected",
                "----------",
                "3. ERROR in A.java (at line 1)",
                "\tclass A { public static abstract void b(); }",
                "\t                                      ^^^",
                "The abstract method b in type A can only be defined by an abstract class",
                "----------",
                "3 problems (3 errors)",
            ],
        ),
        (
            "class A { abstract void a(); abstract void b(); }\n",
            "A.java",
            &[
                "----------",
                "1. ERROR in A.java (at line 1)",
                "\tclass A { abstract void a(); abstract void b(); }",
                "\t      ^",
                "The type A must be an abstract class to define abstract methods",
                "----------",
                "2. ERROR in A.java (at line 1)",
                "\tclass A { abstract void a(); abstract void b(); }",
                "\t                        ^^^",
                "The abstract method a in type A can only be defined by an abstract class",
                "----------",
                "3. ERROR in A.java (at line 1)",
                "\tclass A { abstract void a(); abstract void b(); }",
                "\t                                           ^^^",
                "The abstract method b in type A can only be defined by an abstract class",
                "----------",
                "3 problems (3 errors)",
            ],
        ),
        (
            "abstract class A { public abstract final void m(); }\n",
            "A.java",
            &[
                "----------",
                "1. ERROR in A.java (at line 1)",
                "\tabstract class A { public abstract final void m(); }",
                "\t                                              ^^^",
                "The abstract method m in type A can only set a visibility modifier, one of public or protected",
                "----------",
                "1 problem (1 error)",
            ],
        ),
        (
            "abstract class A { public abstract transient void m(); }\n",
            "A.java",
            &[
                "----------",
                "1. ERROR in A.java (at line 1)",
                "\tabstract class A { public abstract transient void m(); }",
                "\t                                                  ^^^",
                "Illegal modifier for the method m; only public, protected, private, abstract, static, final, synchronized, native & strictfp are permitted",
                "----------",
                "1 problem (1 error)",
            ],
        ),
        (
            "class A { public abstract void b() {} }\n",
            "A.java",
            &[
                "----------",
                "1. ERROR in A.java (at line 1)",
                "\tclass A { public abstract void b() {} }",
                "\t      ^",
                "The type A must be an abstract class to define abstract methods",
                "----------",
                "2. ERROR in A.java (at line 1)",
                "\tclass A { public abstract void b() {} }",
                "\t                               ^^^",
                "The abstract method b in type A can only be defined by an abstract class",
                "----------",
                "3. ERROR in A.java (at line 1)",
                "\tclass A { public abstract void b() {} }",
                "\t                               ^^^",
                "Abstract methods do not specify a body",
                "----------",
                "3 problems (3 errors)",
            ],
        ),
        (
            "abstract class A { void m(); }\n",
            "A.java",
            &[
                "----------",
                "1. ERROR in A.java (at line 1)",
                "\tabstract class A { void m(); }",
                "\t                        ^^^",
                "This method requires a body instead of a semicolon",
                "----------",
                "1 problem (1 error)",
            ],
        ),
        (
            "interface I { abstract void m() {} }\n",
            "A.java",
            &[
                "----------",
                "1. ERROR in A.java (at line 1)",
                "\tinterface I { abstract void m() {} }",
                "\t                            ^^^",
                "Abstract methods do not specify a body",
                "----------",
                "1 problem (1 error)",
            ],
        ),
        (
            "class A { public abstract A() {} }\n",
            "A.java",
            &[
                "----------",
                "1. ERROR in A.java (at line 1)",
                "\tclass A { public abstract A() {} }",
                "\t                          ^^^",
                "Illegal modifier for the constructor in type A; only public, protected & private are permitted",
                "----------",
                "1 problem (1 error)",
            ],
        ),
        (
            "abstract class A { abstract A(); }\n",
            "A.java",
            &[
                "----------",
                "1. ERROR in A.java (at line 1)",
                "\tabstract class A { abstract A(); }",
                "\t                            ^^^",
                "Illegal modifier for the constructor in type A; only public, protected & private are permitted",
                "----------",
                "2. ERROR in A.java (at line 1)",
                "\tabstract class A { abstract A(); }",
                "\t                            ^^^",
                "This method requires a body instead of a semicolon",
                "----------",
                "2 problems (2 errors)",
            ],
        ),
        (
            "enum E { A, B; abstract void m(); }\n",
            "A.java",
            &[
                "----------",
                "1. ERROR in A.java (at line 1)",
                "\tenum E { A, B; abstract void m(); }",
                "\t         ^",
                "The enum constant A must implement the abstract method m()",
                "----------",
                "2. ERROR in A.java (at line 1)",
                "\tenum E { A, B; abstract void m(); }",
                "\t            ^",
                "The enum constant B must implement the abstract method m()",
                "----------",
                "2 problems (2 errors)",
            ],
        ),
        (
            "enum E { ; abstract void m(); }\n",
            "A.java",
            &[
                "----------",
                "1. ERROR in A.java (at line 1)",
                "\tenum E { ; abstract void m(); }",
                "\t                         ^^^",
                "The enum E can only define the abstract method m() if it also defines enum constants with corresponding implementations",
                "----------",
                "1 problem (1 error)",
            ],
        ),
        (
            "enum E { A { abstract void m(); }; abstract void m(); }\n",
            "A.java",
            &[
                "----------",
                "1. ERROR in A.java (at line 1)",
                "\tenum E { A { abstract void m(); }; abstract void m(); }",
                "\t         ^",
                "The enum constant A cannot define abstract methods",
                "----------",
                "2. ERROR in A.java (at line 1)",
                "\tenum E { A { abstract void m(); }; abstract void m(); }",
                "\t                           ^^^",
                "The method m cannot be abstract in the enum constant A",
                "----------",
                "2 problems (2 errors)",
            ],
        ),
        (
            "record R() { abstract void m(); }\n",
            "A.java",
            &[
                "----------",
                "1. ERROR in A.java (at line 1)",
                "\trecord R() { abstract void m(); }",
                "\t       ^",
                "The type R must be an abstract class to define abstract methods",
                "----------",
                "2. ERROR in A.java (at line 1)",
                "\trecord R() { abstract void m(); }",
                "\t                           ^^^",
                "The abstract method m in type R can only be defined by an abstract class",
                "----------",
                "2 problems (2 errors)",
            ],
        ),
        (
            "class B { Object o = new Object() { abstract void m(); }; }\n",
            "A.java",
            &[
                "----------",
                "1. ERROR in A.java (at line 1)",
                "\tclass B { Object o = new Object() { abstract void m(); }; }",
                "\t                         ^^^^^^^^",
                "The type new Object(){} must be an abstract class to define abstract methods",
                "----------",
                "2. ERROR in A.java (at line 1)",
                "\tclass B { Object o = new Object() { abstract void m(); }; }",
                "\t                                                  ^^^",
                "The abstract method m in type new Object(){} can only be defined by an abstract class",
                "----------",
                "2 problems (2 errors)",
            ],
        ),
        (
            "interface I { public abstract final void m(); }\n",
            "A.java",
            &[
                "----------",
                "1. ERROR in A.java (at line 1)",
                "\tinterface I { public abstract final void m(); }",
                "\t                                         ^^^",
                "Illegal modifier for the interface method m; only public, private, abstract, default, static and strictfp are permitted",
                "----------",
                "1 problem (1 error)",
            ],
        ),
        (
            "interface I { static abstract void m(); }\n",
            "A.java",
            &[
                "----------",
                "1. ERROR in A.java (at line 1)",
                "\tinterface I { static abstract void m(); }",
                "\t                                   ^^^",
                "Illegal combination of modifiers for the interface method m; only one of abstract, default, or static permitted",
                "----------",
                "1 problem (1 error)",
            ],
        ),
    ];
    for (source, file, lines) in cases {
        let Some(text) = ecj_full_text(file, source) else {
            return;
        };
        assert_eq!(text, expected(lines), "{source}");
    }
    let valid: &[&str] = &[
        "abstract class A { abstract void m(); }\n",
        "interface I { abstract void m(); void n(); }\n",
        "enum E { A { void m() {} }, B { void m() {} }; abstract void m(); }\n",
        "abstract class A { abstract void m(); } class B extends A { void m() {} }\n",
        "abstract class A { abstract void m(); } abstract class B extends A {}\n",
        "abstract class A { abstract void m(); } abstract class B extends A { abstract void m(); }\n",
        "abstract class A { abstract void m(); } class B { Object o = new A() { void m() {} }; }\n",
        "interface I { abstract class C { abstract void m(); } }\n",
        "interface I { void m(); } class B implements I { public void m() {} }\n",
        "@interface Ann { int value(); }\n",
    ];
    for source in valid {
        let Some(lines) = ecj_problems(&[("A.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, Vec::<String>::new(), "{source}");
    }
}

#[test]
fn name_clash_messages_read_like_ecj() {
    let expected = |lines: &[&str]| -> String {
        let mut text = lines.join("\n");
        text.push('\n');
        text
    };
    let Some(text) = ecj_full_text(
        "B.java",
        "interface I<E extends Comparable<E>> { void test(E element); }\nclass A implements I<Integer> { public void test(Integer i) {} }\npublic class B extends A { public void test(Comparable i) {} }\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in B.java (at line 3)",
            "\tpublic class B extends A { public void test(Comparable i) {} }",
            "\t                                       ^^^^^^^^^^^^^^^^^^",
            "Name clash: The method test(Comparable) of type B has the same erasure as test(E) of type I<E> but does not override it",
            "----------",
            "2. WARNING in B.java (at line 3)",
            "\tpublic class B extends A { public void test(Comparable i) {} }",
            "\t                                            ^^^^^^^^^^",
            "Comparable is a raw type. References to generic type Comparable<T> should be parameterized",
            "----------",
            "2 problems (1 error, 1 warning)",
        ])
    );
    let Some(text) = ecj_full_text(
        "E.java",
        "interface I<U>{ int compareTo(U o); }\nabstract class F<T extends F<T>> implements I<T>{ public final int compareTo(T o) { return 0; } }\npublic class E extends F<E> { public int compareTo(Object o) { return 0; } }\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in E.java (at line 3)",
            "\tpublic class E extends F<E> { public int compareTo(Object o) { return 0; } }",
            "\t                                         ^^^^^^^^^^^^^^^^^^^",
            "Name clash: The method compareTo(Object) of type E has the same erasure as compareTo(U) of type I<U> but does not override it",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let Some(text) = ecj_full_text(
        "X.java",
        "public enum X {\n\t;\n\tpublic int compareTo(Object o) { return 0; }\n}\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in X.java (at line 3)",
            "\tpublic int compareTo(Object o) { return 0; }",
            "\t           ^^^^^^^^^^^^^^^^^^^",
            "Name clash: The method compareTo(Object) of type X has the same erasure as compareTo(T) of type Comparable<T> but does not override it",
            "----------",
            "1 problem (1 error)",
        ])
    );
}

#[test]
fn static_instance_messages_read_like_ecj() {
    let expected = |lines: &[&str]| -> String {
        let mut text = lines.join("\n");
        text.push('\n');
        text
    };
    let Some(text) = ecj_full_text(
        "P.java",
        "public class P {\n\tstatic void sm(int c) {}\n\tvoid im(int c) {}\n}\nclass C extends P {\n\tvoid sm(int c) {}\n\tstatic void im(int c) {}\n}\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in P.java (at line 6)",
            "\tvoid sm(int c) {}",
            "\t     ^^^^^^^^^",
            "This instance method cannot override the static method from P",
            "----------",
            "2. ERROR in P.java (at line 7)",
            "\tstatic void im(int c) {}",
            "\t            ^^^^^^^^^",
            "This static method cannot hide the instance method from P",
            "----------",
            "2 problems (2 errors)",
        ])
    );
    let Some(text) = ecj_full_text(
        "A.java",
        "class Y<T> {}\nclass A {\n\tstatic void d(Y<Integer> y) {}\n\tvoid b(Y<Integer> y) {}\n}\nclass C extends A {\n\tvoid d(Y<String> y) {}\n\tvoid b(Y<String> y) {}\n}\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in A.java (at line 7)",
            "\tvoid d(Y<String> y) {}",
            "\t     ^^^^^^^^^^^^^^",
            "Name clash: The method d(Y<String>) of type C has the same erasure as d(Y<Integer>) of type A but does not hide it",
            "----------",
            "2. ERROR in A.java (at line 8)",
            "\tvoid b(Y<String> y) {}",
            "\t     ^^^^^^^^^^^^^^",
            "Name clash: The method b(Y<String>) of type C has the same erasure as b(Y<Integer>) of type A but does not override it",
            "----------",
            "2 problems (2 errors)",
        ])
    );
    let Some(text) = ecj_full_text(
        "I.java",
        "interface I<T> { void i(T t); }\nclass Q implements I<String> { public static void i(String t) {} }\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in I.java (at line 2)",
            "\tclass Q implements I<String> { public static void i(String t) {} }",
            "\t                                                  ^^^^^^^^^^^",
            "This static method cannot hide the instance method from I<String>",
            "----------",
            "1 problem (1 error)",
        ])
    );
    let Some(text) = ecj_full_text(
        "I.java",
        "class Y<T> {}\ninterface I { void i(Y<Integer> y); }\nclass Q implements I { public static void i(Y<String> y) {} }\n",
    ) else {
        return;
    };
    assert_eq!(
        text,
        expected(&[
            "----------",
            "1. ERROR in I.java (at line 3)",
            "\tclass Q implements I { public static void i(Y<String> y) {} }",
            "\t      ^",
            "The type Q must implement the inherited abstract method I.i(Y<Integer>)",
            "----------",
            "2. ERROR in I.java (at line 3)",
            "\tclass Q implements I { public static void i(Y<String> y) {} }",
            "\t                                          ^^^^^^^^^^^^^^",
            "Name clash: The method i(Y<String>) of type Q has the same erasure as i(Y<Integer>) of type I but does not hide it",
            "----------",
            "2 problems (2 errors)",
        ])
    );
}

#[test]
fn diamond_type_parameter_bounds_like_ecj() {
    let sub = ("Sub.java", "class Sub { static class Inner<X> {} }\n");
    let syntax = "Syntax error on token \"<\", ? expected after this token";
    let incorrect = "Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <>";
    for (qm, expected) in [
        (
            "class QM<T extends Sub.Inner<>> { void m(T t) {} }\n",
            &[syntax][..],
        ),
        (
            "class QM<T extends Sub.Inner<> & java.io.Serializable> { void m(T t) {} }\n",
            &[incorrect][..],
        ),
        (
            "class QM<T extends java.util.List<Sub.Inner<>>> { void m(T t) {} }\n",
            &[syntax][..],
        ),
        (
            "class QM<T extends java.util.List<Sub.Inner<> > & java.io.Serializable> { void m(T t) {} }\n",
            &[incorrect][..],
        ),
        (
            "class QM<T extends java.util.List<? extends Sub.Inner<>>> { void m(T t) {} }\n",
            &[syntax][..],
        ),
        (
            "class QM<T extends Sub.Inner<>[]> { void m(T t) {} }\n",
            &[incorrect][..],
        ),
    ] {
        let Some(lines) = ecj_problems(&[sub, ("QM.java", qm)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines.as_slice(), expected, "{qm}");
    }
    let Some(lines) = ecj_problems(
        &[
            sub,
            (
                "QM.java",
                "class QM<T extends Sub.Inner<T>> { Sub.Inner<String> f = new Sub.Inner<>(); <U> U pick(U u) { return u; } Sub.Inner<String> g = this.<Sub.Inner<String>>pick(f); }\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(lines, Vec::<String>::new());
}

fn ecj_output(source: &str, args: &[&str]) -> Option<String> {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return None;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("R.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--mode=ecj", "-21", "-d", "none"])
        .args(args)
        .arg("R.java")
        .output()
        .unwrap();
    let text = decode(&output.stdout) + &decode(&output.stderr);
    Some(normalize_paths(text, work.path()))
}

#[test]
fn binary_member_types_follow_inner_class_indexes_like_ecj() {
    let lib = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/errors/bad-class-file-supertype-cycle-erroneous/lib"
    );
    let Some(text) = ecj_output(
        "class R implements pc.A.I {\n    pc.A.I f;\n    pc.A a;\n    Object o = new pc.A.I() {};\n}\nclass S extends pc.A { I i; S.I k; }\n",
        &["-cp", lib],
    ) else {
        return;
    };
    assert_eq!(
        text,
        "----------\n\
1. ERROR in R.java (at line 1)\n\
\tclass R implements pc.A.I {\n\
\t                   ^^^^^^\n\
pc.A.I cannot be resolved to a type\n\
----------\n\
2. ERROR in R.java (at line 2)\n\
\tpc.A.I f;\n\
\t^^^^^^\n\
pc.A.I cannot be resolved to a type\n\
----------\n\
3. ERROR in R.java (at line 4)\n\
\tObject o = new pc.A.I() {};\n\
\t               ^^^^^^\n\
pc.A.I cannot be resolved to a type\n\
----------\n\
4. ERROR in R.java (at line 6)\n\
\tclass S extends pc.A { I i; S.I k; }\n\
\t                       ^\n\
I cannot be resolved to a type\n\
----------\n\
5. ERROR in R.java (at line 6)\n\
\tclass S extends pc.A { I i; S.I k; }\n\
\t                            ^^^\n\
S.I cannot be resolved to a type\n\
----------\n\
5 problems (5 errors)\n"
    );
}

#[test]
fn missing_member_type_imports_name_the_resolved_prefix_like_ecj() {
    let Some(text) = ecj_output(
        "import java.util.Map.Nope;\nimport java.util.Map.Nope.Deeper;\nimport static java.util.Map.Nope.f;\nimport java.util.Map.Entry;\nclass R { Entry<String, String> e; }\n",
        &[],
    ) else {
        return;
    };
    assert_eq!(
        text,
        "----------\n\
1. ERROR in R.java (at line 1)\n\
\timport java.util.Map.Nope;\n\
\t       ^^^^^^^^^^^^^^^^^^\n\
The import java.util.Map.Nope cannot be resolved\n\
----------\n\
2. ERROR in R.java (at line 2)\n\
\timport java.util.Map.Nope.Deeper;\n\
\t       ^^^^^^^^^^^^^^^^^^\n\
The import java.util.Map.Nope cannot be resolved\n\
----------\n\
3. ERROR in R.java (at line 3)\n\
\timport static java.util.Map.Nope.f;\n\
\t              ^^^^^^^^^^^^^^^^^^\n\
The import java.util.Map.Nope cannot be resolved\n\
----------\n\
3 problems (3 errors)\n"
    );
}

#[test]
fn nested_binary_names_are_rejected_like_ecj() {
    let lib = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/errors/binary-name-nested-access/lib"
    );
    let Some(text) = ecj_output(
        "package pc;\nclass R {\n    Outer$Pub a;\n    java.util.List<Outer$Pkg> b;\n    pc.Outer$Pub c;\n}\n",
        &["-cp", lib],
    ) else {
        return;
    };
    assert_eq!(
        text,
        "----------\n\
1. ERROR in R.java (at line 3)\n\
\tOuter$Pub a;\n\
\t^^^^^^^^^\n\
The nested type Outer$Pub cannot be referenced using its binary name\n\
----------\n\
2. ERROR in R.java (at line 4)\n\
\tjava.util.List<Outer$Pkg> b;\n\
\t               ^^^^^^^^^\n\
The nested type Outer$Pkg cannot be referenced using its binary name\n\
----------\n\
3. ERROR in R.java (at line 5)\n\
\tpc.Outer$Pub c;\n\
\t^^^^^^^^^^^^\n\
The nested type pc.Outer$Pub cannot be referenced using its binary name\n\
----------\n\
3 problems (3 errors)\n"
    );
}

#[test]
fn qualified_nested_binary_names_in_expressions_are_rejected_like_ecj() {
    let lib = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/errors/binary-flat-name-qualified-member/lib"
    );
    let Some(text) = ecj_output(
        "package pc;\nclass R {\n    void m() {\n        pc.L$In.m();\n        int i = pc.L$In.F;\n        Object c = pc.L$In.class;\n    }\n}\n",
        &["-cp", lib],
    ) else {
        return;
    };
    assert_eq!(
        text,
        "----------\n\
1. ERROR in R.java (at line 4)\n\
\tpc.L$In.m();\n\
\t^^^^^^^\n\
The nested type pc.L$In cannot be referenced using its binary name\n\
----------\n\
2. ERROR in R.java (at line 5)\n\
\tint i = pc.L$In.F;\n\
\t        ^^^^^^^\n\
The nested type pc.L$In cannot be referenced using its binary name\n\
----------\n\
3. ERROR in R.java (at line 6)\n\
\tObject c = pc.L$In.class;\n\
\t           ^^^^^^^\n\
The nested type pc.L$In cannot be referenced using its binary name\n\
----------\n\
3 problems (3 errors)\n"
    );
}

#[test]
fn missing_enclosing_class_of_local_binary_is_indirect_like_ecj() {
    let lib = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/errors/bad-class-file-enclosing-class-missing/lib"
    );
    let Some(text) = ecj_output("class R extends pc.Host$1L {}\n", &["-cp", lib]) else {
        return;
    };
    assert_eq!(
        text,
        "----------\n\
1. ERROR in R.java (at line 1)\n\
\tclass R extends pc.Host$1L {}\n\
\t                ^^^^^^^^^^\n\
The type pc.Nope cannot be resolved. It is indirectly referenced from required .class files\n\
----------\n\
2. ERROR in R.java (at line 1)\n\
\tclass R extends pc.Host$1L {}\n\
\t                ^^^^^^^^^^\n\
The nested type pc.Host$1L cannot be referenced using its binary name\n\
----------\n\
2 problems (2 errors)\n"
    );
}

#[test]
fn imported_nested_binary_names_follow_ecj_lookup_routes() {
    let lib = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/errors/binary-name-nested-access/lib"
    );
    let Some(single) = ecj_output(
        "package q;\nimport pc.Outer$Pub;\nclass R { Outer$Pub f; }\n",
        &["-cp", lib],
    ) else {
        return;
    };
    assert_eq!(
        single,
        "----------\n\
1. ERROR in R.java (at line 2)\n\
\timport pc.Outer$Pub;\n\
\t       ^^^^^^^^^^^^\n\
The import pc.Outer$Pub cannot be resolved\n\
----------\n\
2. ERROR in R.java (at line 3)\n\
\tclass R { Outer$Pub f; }\n\
\t          ^^^^^^^^^\n\
Outer$Pub cannot be resolved to a type\n\
----------\n\
2 problems (2 errors)\n"
    );
    let Some(on_demand) = ecj_output(
        "package q;\nimport pc.Outer$Pub;\nimport pc.*;\nclass R { Outer$Pub f; Outer$Pkg g; }\n",
        &["-cp", lib],
    ) else {
        return;
    };
    assert_eq!(
        on_demand,
        "----------\n\
1. ERROR in R.java (at line 2)\n\
\timport pc.Outer$Pub;\n\
\t       ^^^^^^^^^^^^\n\
The import pc.Outer$Pub cannot be resolved\n\
----------\n\
2. ERROR in R.java (at line 4)\n\
\tclass R { Outer$Pub f; Outer$Pkg g; }\n\
\t          ^^^^^^^^^\n\
The nested type Outer$Pub cannot be referenced using its binary name\n\
----------\n\
3. ERROR in R.java (at line 4)\n\
\tclass R { Outer$Pub f; Outer$Pkg g; }\n\
\t                       ^^^^^^^^^\n\
The nested type Outer$Pkg cannot be referenced using its binary name\n\
----------\n\
3 problems (3 errors)\n"
    );
}

#[test]
fn inherited_method_checks_like_ecj() {
    let cases: &[(&str, &str, &[&str])] = &[
        (
            "C.java",
            "interface I<T> { T m(); }\ninterface J extends I<String> { }\ninterface K extends I<Integer> { }\nclass C implements J, K { }\n",
            &[
                "The interface I cannot be implemented more than once with different arguments: I<Integer> and I<String>",
            ],
        ),
        (
            "R.java",
            "interface I { default String x() { return \"\"; } }\ninterface J { Object y(); }\ninterface K<T> { default T z() { return null; } }\nrecord R(int x, int y, int z) implements I, J, K<String> { }\nrecord S(int x) implements I { public int x() { return x; } }\n",
            &[
                "The return type is incompatible with K<String>.z()",
                "The return type is incompatible with J.y()",
                "The return type is incompatible with I.x()",
                "The return type is incompatible with I.x()",
            ],
        ),
        (
            "V.java",
            "class A { void m(int... a) {} void n(int[] a) {} }\nclass B extends A { void m(int[] a) {} void n(int... a) {} }\ninterface I { void k(String... s); }\ninterface J extends I { void k(String[] s); }\nabstract class C implements J { public void k(String... s) {} }\n",
            &[
                "1. WARNING in V.java (at line 2)",
                "Varargs methods should only override or be overridden by other varargs methods unlike B.m(int[]) and A.m(int...)",
                "2. WARNING in V.java (at line 2)",
                "Varargs methods should only override or be overridden by other varargs methods unlike B.n(int...) and A.n(int[])",
                "3. WARNING in V.java (at line 4)",
                "Varargs methods should only override or be overridden by other varargs methods unlike J.k(String[]) and I.k(String...)",
                "4. WARNING in V.java (at line 5)",
                "Varargs methods should only override or be overridden by other varargs methods unlike C.k(String...) and J.k(String[])",
            ],
        ),
        (
            "X.java",
            "abstract class X implements J {}\nclass X2 implements J {\n  public A foo(Number n) { return null; }\n}\ninterface I {\n  <T extends Exception & Cloneable> T foo(Number n);\n}\ninterface J extends I {\n  A foo(Number n);\n}\nabstract class A extends Exception implements Cloneable {\n\tprivate static final long serialVersionUID = 1L;\n}\n",
            &[
                "1. WARNING in X.java (at line 3)",
                "Type safety: The return type A for foo(Number) from the type X2 needs unchecked conversion to conform to T from the type I",
                "2. WARNING in X.java (at line 9)",
                "Type safety: The return type A for foo(Number) from the type J needs unchecked conversion to conform to T from the type I",
            ],
        ),
    ];
    for (name, text, expected) in cases {
        let Some(lines) = ecj_problems(&[(name, text)], &["--release", "21"]) else {
            return;
        };
        let lines: Vec<String> = lines
            .into_iter()
            .map(|l| match (l.find(" in "), l.rfind(['/', '\\'])) {
                (Some(i), Some(j)) if l.contains(". WARNING in ") && j > i => {
                    format!("{}{}", &l[..i + 4], &l[j + 1..])
                }
                _ => l,
            })
            .collect();
        assert_eq!(lines.as_slice(), *expected, "{name}");
    }
}

#[test]
fn duplicate_local_and_anonymous_members_like_ecj() {
    let Some(lines) = ecj_problems(
        &[(
            "A.java",
            "class A {\n  void m() {\n    class L {\n      class B {}\n      interface B {}\n    }\n    Object o = new Object() {\n      class C {}\n      enum C {}\n    };\n  }\n  Runnable r = new Runnable() {\n    public void run() {}\n    class D {}\n    class D {}\n  };\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "Duplicate nested type B",
            "Duplicate nested type C",
            "Duplicate nested type D",
        ]
    );
}

#[test]
fn duplicate_types_like_ecj() {
    let Some(lines) = ecj_problems(
        &[
            (
                "N.java",
                "public interface N {\n  interface M { }\n  class M { }\n  default void f() { class L {} class L {} }\n}\nclass O { }\ninterface O { }\n",
            ),
            ("T.java", "class A { T t; }\n"),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "Duplicate nested type M",
            "Duplicate nested type L",
            "The type O is already defined",
            "T cannot be resolved to a type",
        ]
    );
}

#[test]
fn annotation_members_cannot_override_like_ecj() {
    let Some(lines) = ecj_problems(
        &[(
            "A.java",
            "@interface A { int hashCode(); String toString(); Class<?> annotationType(); boolean equals(); }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "The annotation type A cannot override the method Annotation.hashCode()",
            "The annotation type A cannot override the method Annotation.toString()",
            "The annotation type A cannot override the method Annotation.annotationType()",
        ]
    );
}

#[test]
fn member_type_arguments_missing_like_ecj() {
    let Some(lines) = ecj_problems(
        &[(
            "X.java",
            "public class X<T> {\n  public class A<U> {\n    public class B<V> { }\n  }\n  void m() {\n    X<String>.A.B<String> bs;\n    X.A.B<String> b2;\n    X<String>.A b3;\n  }\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "The member type X<String>.A must be parameterized, since it is qualified with a parameterized type",
            "The member type X.A.B<String> must be qualified with a parameterized type, since it is not static",
            "The member type X<String>.A must be parameterized, since it is qualified with a parameterized type",
        ]
    );
}

#[test]
fn member_allocations_like_ecj() {
    let Some(lines) = ecj_problems(
        &[(
            "W.java",
            "public class W {\n  static void a() {\n    Item k = new Item();\n    int u;\n  }\n  static void b() {\n    new Item();\n    int x = \"\";\n  }\n  void c() {\n    G<Exception>.Item j = new G<Exception>.Item();\n  }\n  class Item {}\n}\nclass G<T> {\n  class Item {}\n  static void d() {\n    Item i;\n  }\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    let lines: Vec<String> = lines
        .into_iter()
        .filter(|l| !l.contains(". WARNING in "))
        .collect();
    assert_eq!(
        lines,
        [
            "The value of the local variable k is not used",
            "No enclosing instance of type W is accessible. Must qualify the allocation with an enclosing instance of type W (e.g. x.new A() where x is an instance of W).",
            "The value of the local variable u is not used",
            "Type mismatch: cannot convert from String to int",
            "Cannot allocate the member type G<Exception>.Item using a parameterized compound name; use its simple name and an enclosing instance of type G<Exception>",
            "Cannot make a static reference to the non-static type Item",
        ]
    );
}

#[test]
fn source_nested_binary_names_follow_ecj_package_members() {
    let Some(text) = ecj_output(
        "package pc;\nclass R {\n    static class In {}\n    void m() { Object o = new Object() {}; class Loc {} }\n    pc.R$1 a;\n    pc.R$In b;\n    pc.R$1Loc c;\n    R$In d;\n    R$1 e;\n}\n",
        &[],
    ) else {
        return;
    };
    assert_eq!(
        text,
        "----------\n\
1. ERROR in R.java (at line 5)\n\
\tpc.R$1 a;\n\
\t^^^^^^\n\
pc.R$1 cannot be resolved to a type\n\
----------\n\
2. ERROR in R.java (at line 6)\n\
\tpc.R$In b;\n\
\t^^^^^^^\n\
The nested type pc.R$In cannot be referenced using its binary name\n\
----------\n\
3. ERROR in R.java (at line 7)\n\
\tpc.R$1Loc c;\n\
\t^^^^^^^^^\n\
pc.R$1Loc cannot be resolved to a type\n\
----------\n\
4. ERROR in R.java (at line 8)\n\
\tR$In d;\n\
\t^^^^\n\
The nested type R$In cannot be referenced using its binary name\n\
----------\n\
5. ERROR in R.java (at line 9)\n\
\tR$1 e;\n\
\t^^^\n\
R$1 cannot be resolved to a type\n\
----------\n\
5 problems (5 errors)\n"
    );
}

#[test]
fn missing_enclosing_class_of_binary_member_is_reported_once_like_ecj() {
    let lib = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/errors/binary-name-missing-outer/lib"
    );
    let Some(fields) = ecj_output(
        "class R {\n    pc.Outer$Pub a;\n    pc.Outer$Pkg b;\n}\n",
        &["-cp", lib],
    ) else {
        return;
    };
    assert_eq!(
        fields,
        "----------\n\
1. ERROR in R.java (at line 1)\n\
\tclass R {\n\
\t^\n\
The type pc.Outer cannot be resolved. It is indirectly referenced from required .class files\n\
----------\n\
2. ERROR in R.java (at line 2)\n\
\tpc.Outer$Pub a;\n\
\t^^^^^^^^^^^^\n\
The nested type pc.Outer$Pub cannot be referenced using its binary name\n\
----------\n\
3. ERROR in R.java (at line 3)\n\
\tpc.Outer$Pkg b;\n\
\t^^^^^^^^^^^^\n\
The nested type pc.Outer$Pkg cannot be referenced using its binary name\n\
----------\n\
3 problems (3 errors)\n"
    );
    let Some(header) = ecj_output(
        "class S { pc.Outer$Pub a; }\nclass R extends pc.Outer$Pkg {}\n",
        &["-cp", lib],
    ) else {
        return;
    };
    assert_eq!(
        header,
        "----------\n\
1. ERROR in R.java (at line 1)\n\
\tclass S { pc.Outer$Pub a; }\n\
\t          ^^^^^^^^^^^^\n\
The nested type pc.Outer$Pub cannot be referenced using its binary name\n\
----------\n\
2. ERROR in R.java (at line 2)\n\
\tclass R extends pc.Outer$Pkg {}\n\
\t                ^^^^^^^^^^^^\n\
The type pc.Outer cannot be resolved. It is indirectly referenced from required .class files\n\
----------\n\
3. ERROR in R.java (at line 2)\n\
\tclass R extends pc.Outer$Pkg {}\n\
\t                ^^^^^^^^^^^^\n\
The nested type pc.Outer$Pkg cannot be referenced using its binary name\n\
----------\n\
3 problems (3 errors)\n"
    );
}

#[test]
fn unknown_members_on_selects_read_like_ecj() {
    ecj_exact(
        "class T<V extends T<V>> {
	T<V> y;
	V v;
	int[] arr;
	int a = y.nope + this.nope + super.nope + T.nope;
	int b = v.nope + arr.nope + new T<V>().nope;
	int c = this.none() + super.none() + T.this.none();
}
",
        r#"----------
1. ERROR in T.java (at line 5)
	int a = y.nope + this.nope + super.nope + T.nope;
	          ^^^^
nope cannot be resolved or is not a field
----------
2. ERROR in T.java (at line 5)
	int a = y.nope + this.nope + super.nope + T.nope;
	                      ^^^^
nope cannot be resolved or is not a field
----------
3. ERROR in T.java (at line 5)
	int a = y.nope + this.nope + super.nope + T.nope;
	                                   ^^^^
nope cannot be resolved or is not a field
----------
4. ERROR in T.java (at line 5)
	int a = y.nope + this.nope + super.nope + T.nope;
	                                            ^^^^
nope cannot be resolved or is not a field
----------
5. ERROR in T.java (at line 6)
	int b = v.nope + arr.nope + new T<V>().nope;
	          ^^^^
nope cannot be resolved or is not a field
----------
6. ERROR in T.java (at line 6)
	int b = v.nope + arr.nope + new T<V>().nope;
	                     ^^^^
nope cannot be resolved or is not a field
----------
7. ERROR in T.java (at line 6)
	int b = v.nope + arr.nope + new T<V>().nope;
	                                       ^^^^
nope cannot be resolved or is not a field
----------
8. ERROR in T.java (at line 7)
	int c = this.none() + super.none() + T.this.none();
	             ^^^^
The method none() is undefined for the type T<V>
----------
9. ERROR in T.java (at line 7)
	int c = this.none() + super.none() + T.this.none();
	                            ^^^^
The method none() is undefined for the type Object
----------
10. ERROR in T.java (at line 7)
	int c = this.none() + super.none() + T.this.none();
	                                            ^^^^
The method none() is undefined for the type T<V>
----------
10 problems (10 errors)
"#,
    );
}

#[test]
fn qualified_interface_super_reads_like_ecj() {
    ecj_exact(
        "interface T5 { int f = 0; default int def() { return 1; } }
interface T7 { int g = 0; }
interface T8 extends T7 { }
class S { static int h = 2; }
class X5 extends S implements T5, T8 {
	static int i = T5.super.f;
	static void m() { T5.super.def(); T5.super.nope(); }
	int g1 = T5.super.def() + T8.super.g;
	int g2 = S.super.h + T7.super.g;
	void n() { T5.super.f = 3; }
}
",
        r#"----------
1. ERROR in T.java (at line 6)
	static int i = T5.super.f;
	               ^^^^^^^^
Cannot use super in a static context
----------
2. ERROR in T.java (at line 6)
	static int i = T5.super.f;
	               ^^^^^^^^
No enclosing instance of the type T5 is accessible in scope
----------
3. ERROR in T.java (at line 7)
	static void m() { T5.super.def(); T5.super.nope(); }
	                  ^^^^^^^^
Cannot use super in a static context
----------
4. ERROR in T.java (at line 7)
	static void m() { T5.super.def(); T5.super.nope(); }
	                                  ^^^^^^^^
Cannot use super in a static context
----------
5. ERROR in T.java (at line 7)
	static void m() { T5.super.def(); T5.super.nope(); }
	                                           ^^^^
The method nope() is undefined for the type T5
----------
6. ERROR in T.java (at line 8)
	int g1 = T5.super.def() + T8.super.g;
	                          ^^^^^^^^
No enclosing instance of the type T8 is accessible in scope
----------
7. ERROR in T.java (at line 9)
	int g2 = S.super.h + T7.super.g;
	         ^^^^^^^
No enclosing instance of the type S is accessible in scope
----------
8. ERROR in T.java (at line 9)
	int g2 = S.super.h + T7.super.g;
	                     ^^^^^^^^
Illegal reference to super type T7, cannot bypass the more specific direct super type T8
----------
9. ERROR in T.java (at line 10)
	void n() { T5.super.f = 3; }
	           ^^^^^^^^
No enclosing instance of the type T5 is accessible in scope
----------
9 problems (9 errors)
"#,
    );
}

#[test]
fn member_type_arguments_missing_on_first_token_like_ecj() {
    ecj_exact(
        "class A<V> {
	public class Nested {
		public class In<U> {
			public class Inner<W> {}
		}
		public <X> void create() {
			new In.Inner<X>();
			Nested.In.Inner<X> w;
		}
	}
	static class SN { class In<U> { class Inner<W> {} } void m() { In.Inner<String> z; } }
}
",
        r#"----------
1. ERROR in T.java (at line 7)
	new In.Inner<X>();
	    ^^
The member type A<V>.Nested.In must be parameterized, since it is qualified with a parameterized type
----------
2. ERROR in T.java (at line 8)
	Nested.In.Inner<X> w;
	^^^^^^^^^
The member type A<V>.Nested.In must be parameterized, since it is qualified with a parameterized type
----------
3. ERROR in T.java (at line 11)
	static class SN { class In<U> { class Inner<W> {} } void m() { In.Inner<String> z; } }
	                                                               ^^^^^^^^
The member type A.SN.In.Inner<String> must be qualified with a parameterized type, since it is not static
----------
3 problems (3 errors)
"#,
    );
}

#[test]
fn checks_against_inherited_methods_like_ecj() {
    ecj_exact(
        "import java.io.IOException;
import java.util.List;
class X { final void foo() {} public void bar() {} void baz() throws IOException {} }
class XS extends X { @Override void foo() {} void bar() {} void baz() throws Exception, InterruptedException {} }
class G<T> { final void g(T t) {} protected void h(List<T> l) {} void k() {} }
class GS extends G<String> { void g(String s) {} void h(List<String> l) {} private void k() {} }
interface I { void i() throws IOException; }
class C implements I { void i() throws Exception {} }
class F { static final void s() {} }
class FS extends F { static void s() {} }
",
        r#"----------
1. ERROR in T.java (at line 4)
	class XS extends X { @Override void foo() {} void bar() {} void baz() throws Exception, InterruptedException {} }
	                                    ^^^^^
Cannot override the final method from X
----------
2. ERROR in T.java (at line 4)
	class XS extends X { @Override void foo() {} void bar() {} void baz() throws Exception, InterruptedException {} }
	                                                  ^^^^^
Cannot reduce the visibility of the inherited method from X
----------
3. ERROR in T.java (at line 4)
	class XS extends X { @Override void foo() {} void bar() {} void baz() throws Exception, InterruptedException {} }
	                                                                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Exception InterruptedException is not compatible with throws clause in X.baz()
----------
4. ERROR in T.java (at line 4)
	class XS extends X { @Override void foo() {} void bar() {} void baz() throws Exception, InterruptedException {} }
	                                                                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Exception Exception is not compatible with throws clause in X.baz()
----------
5. ERROR in T.java (at line 6)
	class GS extends G<String> { void g(String s) {} void h(List<String> l) {} private void k() {} }
	                                  ^^^^^^^^^^^
Cannot override the final method from G<String>
----------
6. ERROR in T.java (at line 6)
	class GS extends G<String> { void g(String s) {} void h(List<String> l) {} private void k() {} }
	                                                      ^^^^^^^^^^^^^^^^^
Cannot reduce the visibility of the inherited method from G<String>
----------
7. ERROR in T.java (at line 6)
	class GS extends G<String> { void g(String s) {} void h(List<String> l) {} private void k() {} }
	                                                                                        ^^^
Cannot reduce the visibility of the inherited method from G<String>
----------
8. ERROR in T.java (at line 8)
	class C implements I { void i() throws Exception {} }
	                            ^^^^^^^^^^^^^^^^^^^^
Exception Exception is not compatible with throws clause in I.i()
----------
9. ERROR in T.java (at line 8)
	class C implements I { void i() throws Exception {} }
	                            ^^^^^^^^^^^^^^^^^^^^
Cannot reduce the visibility of the inherited method from I
----------
10. ERROR in T.java (at line 10)
	class FS extends F { static void s() {} }
	                                 ^^^
Cannot override the final method from F
----------
10 problems (10 errors)
"#,
    );
}

#[test]
fn ambiguous_method_parameters_read_like_ecj() {
    ecj_exact(
        "class T {
	void foo(int a, int b) {}
	void foo(Number a, Number b) {}
	void m() { foo(Integer.valueOf(1), 2); }
}
",
        r#"----------
1. ERROR in T.java (at line 4)
	void m() { foo(Integer.valueOf(1), 2); }
	           ^^^
The method foo(int, int) is ambiguous for the type T
----------
1 problem (1 error)
"#,
    );
}

#[test]
fn duplicate_methods_like_ecj() {
    ecj_exact(
        "import java.util.List;
class T<A, B> {
	T() {}
	T() throws Exception {}
	void f(int... a) throws Exception {}
	void f(int[] a) {}
	void f(int[] a, A b) {}
	void g(List<A> l) {}
	void g(List<B> l) {}
	void g(List<String> l) {}
	class In { void h() {} void h() {} }
	static class SN<C> { void h() {} void h() {} }
	void loc() { class L<D> { void h() {} int h() { return 0; } } new Object() { void q() {} void q() {} }; }
}
enum E { A; void values() {} }
",
        r#"----------
1. ERROR in T.java (at line 3)
	T() {}
	^^^
Duplicate method T() in type T<A,B>
----------
2. ERROR in T.java (at line 4)
	T() throws Exception {}
	^^^^^^^^^^^^^^^^^^^^
Duplicate method T() in type T<A,B>
----------
3. ERROR in T.java (at line 5)
	void f(int... a) throws Exception {}
	     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Duplicate method f(int...) in type T<A,B>
----------
4. ERROR in T.java (at line 6)
	void f(int[] a) {}
	     ^^^^^^^^^^
Duplicate method f(int[]) in type T<A,B>
----------
5. ERROR in T.java (at line 8)
	void g(List<A> l) {}
	     ^^^^^^^^^^^^
Erasure of method g(List<A>) is the same as another method in type T<A,B>
----------
6. ERROR in T.java (at line 9)
	void g(List<B> l) {}
	     ^^^^^^^^^^^^
Erasure of method g(List<B>) is the same as another method in type T<A,B>
----------
7. ERROR in T.java (at line 10)
	void g(List<String> l) {}
	     ^^^^^^^^^^^^^^^^^
Erasure of method g(List<String>) is the same as another method in type T<A,B>
----------
8. ERROR in T.java (at line 11)
	class In { void h() {} void h() {} }
	                ^^^
Duplicate method h() in type T<A,B>.In
----------
9. ERROR in T.java (at line 11)
	class In { void h() {} void h() {} }
	                            ^^^
Duplicate method h() in type T<A,B>.In
----------
10. ERROR in T.java (at line 12)
	static class SN<C> { void h() {} void h() {} }
	                          ^^^
Duplicate method h() in type T.SN<C>
----------
11. ERROR in T.java (at line 12)
	static class SN<C> { void h() {} void h() {} }
	                                      ^^^
Duplicate method h() in type T.SN<C>
----------
12. WARNING in T.java (at line 13)
	void loc() { class L<D> { void h() {} int h() { return 0; } } new Object() { void q() {} void q() {} }; }
	                   ^
The type L<D> is never used locally
----------
13. ERROR in T.java (at line 13)
	void loc() { class L<D> { void h() {} int h() { return 0; } } new Object() { void q() {} void q() {} }; }
	                               ^^^
Duplicate method h() in type L<D>
----------
14. WARNING in T.java (at line 13)
	void loc() { class L<D> { void h() {} int h() { return 0; } } new Object() { void q() {} void q() {} }; }
	                               ^^^
The method h() from the type L<D> is never used locally
----------
15. ERROR in T.java (at line 13)
	void loc() { class L<D> { void h() {} int h() { return 0; } } new Object() { void q() {} void q() {} }; }
	                                          ^^^
Duplicate method h() in type L<D>
----------
16. ERROR in T.java (at line 13)
	void loc() { class L<D> { void h() {} int h() { return 0; } } new Object() { void q() {} void q() {} }; }
	                                                                                  ^^^
Duplicate method q() in type new Object(){}
----------
17. WARNING in T.java (at line 13)
	void loc() { class L<D> { void h() {} int h() { return 0; } } new Object() { void q() {} void q() {} }; }
	                                                                                  ^^^
The method q() from the type new Object(){} is never used locally
----------
18. ERROR in T.java (at line 13)
	void loc() { class L<D> { void h() {} int h() { return 0; } } new Object() { void q() {} void q() {} }; }
	                                                                                              ^^^
Duplicate method q() in type new Object(){}
----------
19. ERROR in T.java (at line 15)
	enum E { A; void values() {} }
	                 ^^^^^^^^
The enum E already defines the method values() implicitly
----------
19 problems (16 errors, 3 warnings)
"#,
    );
}

#[test]
fn final_type_parameter_bounds_warn_like_ecj() {
    ecj_exact(
        "class T<A extends String> {
	<U extends Integer> void m() {}
	<V extends Comparable<V>> void n() {}
	enum E { X }
	record R() {}
	<W extends E, Y extends R> void o() {}
}
",
        r#"----------
1. WARNING in T.java (at line 1)
	class T<A extends String> {
	                  ^^^^^^
The type parameter A should not be bounded by the final type String. Final types cannot be further extended
----------
2. WARNING in T.java (at line 2)
	<U extends Integer> void m() {}
	           ^^^^^^^
The type parameter U should not be bounded by the final type Integer. Final types cannot be further extended
----------
3. WARNING in T.java (at line 6)
	<W extends E, Y extends R> void o() {}
	           ^
The type parameter W should not be bounded by the final type T.E. Final types cannot be further extended
----------
4. WARNING in T.java (at line 6)
	<W extends E, Y extends R> void o() {}
	                        ^
The type parameter Y should not be bounded by the final type T.R. Final types cannot be further extended
----------
4 problems (4 warnings)
"#,
    );
}

#[test]
fn static_context_method_spans_like_ecj() {
    ecj_exact(
        "interface I {
	public static void foo() {
		bar();
		this.bar();
	}
	public default void bar () {
		this.foo();
	}
}
interface II extends I{
	public static void foobar() {
		super.bar();
	}
}
class C { void inst() {} static void st() { inst(); } }
",
        r#"----------
1. ERROR in T.java (at line 3)
	bar();
	^^^
Cannot make a static reference to the non-static method bar() from the type I
----------
2. ERROR in T.java (at line 4)
	this.bar();
	^^^^
Cannot use this in a static context
----------
3. ERROR in T.java (at line 7)
	this.foo();
	     ^^^
This static method of interface I can only be accessed as I.foo
----------
4. ERROR in T.java (at line 12)
	super.bar();
	^^^^^
Cannot use super in a static context
----------
5. ERROR in T.java (at line 15)
	class C { void inst() {} static void st() { inst(); } }
	                                            ^^^^
Cannot make a static reference to the non-static method inst() from the type C
----------
5 problems (5 errors)
"#,
    );
}

#[test]
fn generic_and_enum_duplicate_methods_read_like_ecj() {
    ecj_exact(
        "class A {
	<T> void m(T t) {}
	<T> void m(T t) {}
	<T extends Number> void n(T t, java.util.List<T> l) {}
	<U extends Number> void n(U u, java.util.List<U> l) {}
}
enum E { A; void valueOf(int i) {} void valueOf(int j) {} void values(int i) {} }
",
        r#"----------
1. ERROR in T.java (at line 2)
	<T> void m(T t) {}
	         ^^^^^^
Erasure of method m(T) is the same as another method in type A
----------
2. ERROR in T.java (at line 3)
	<T> void m(T t) {}
	         ^^^^^^
Erasure of method m(T) is the same as another method in type A
----------
3. ERROR in T.java (at line 4)
	<T extends Number> void n(T t, java.util.List<T> l) {}
	                        ^^^^^^^^^^^^^^^^^^^^^^^^^^^
Erasure of method n(T, List<T>) is the same as another method in type A
----------
4. ERROR in T.java (at line 5)
	<U extends Number> void n(U u, java.util.List<U> l) {}
	                        ^^^^^^^^^^^^^^^^^^^^^^^^^^^
Erasure of method n(U, List<U>) is the same as another method in type A
----------
5. ERROR in T.java (at line 7)
	enum E { A; void valueOf(int i) {} void valueOf(int j) {} void values(int i) {} }
	                 ^^^^^^^^^^^^^^
The enum E already defines the method valueOf(int) implicitly
----------
6. ERROR in T.java (at line 7)
	enum E { A; void valueOf(int i) {} void valueOf(int j) {} void values(int i) {} }
	                                        ^^^^^^^^^^^^^^
The enum E already defines the method valueOf(int) implicitly
----------
6 problems (6 errors)
"#,
    );
}

#[test]
fn redundant_interface_super_names_the_bypassing_type_like_ecj() {
    ecj_exact(
        "package p;
class Outer {
	interface J { default void m() {} }
	interface K extends J { default void m() {} }
	class C implements J, K {
		public void m() { J.super.m(); }
	}
}
",
        r#"----------
1. ERROR in T.java (at line 6)
	public void m() { J.super.m(); }
	                  ^^^^^^^
Illegal reference to super type Outer.J, cannot bypass the more specific direct super type p.Outer$K
----------
1 problem (1 error)
"#,
    );
}

#[test]
fn unsynchronized_overrides_warn_like_ecj() {
    ecj_exact_args(
        "class S { synchronized void foo(int... a) {} synchronized void bar() {} }
class U extends S {
	void foo(int... a) {}
	synchronized void bar() {}
	Object o = new S() { void bar() {} };
}
",
        &["-warn:+syncOverride"],
        r#"----------
1. WARNING in T.java (at line 3)
	void foo(int... a) {}
	     ^^^^^^^^^^^^^
The method U.foo(int...) is overriding a synchronized method without being synchronized
----------
2. WARNING in T.java (at line 5)
	Object o = new S() { void bar() {} };
	                          ^^^^^
The method new S(){}.bar() is overriding a synchronized method without being synchronized
----------
2 problems (2 warnings)
"#,
    );
}

#[test]
fn missing_override_annotations_warn_like_ecj() {
    ecj_exact_args(
        "interface I { void a(); default void d() {} }
interface J extends I { void a(); int hashCode(); }
abstract class A { abstract void x(); void y() {} static void z() {} }
class T extends A implements J {
	public void a() {}
	void x() {}
	@Override void y() {}
	static void z() {}
	public void d() {}
	enum En { K { void m() {} }; void m() {} }
}
record R(int x, String s) { public int x() { return x; } @Override public String s() { return s; } }
",
        &["-warn:+allOver-ann"],
        r#"----------
1. WARNING in T.java (at line 2)
	interface J extends I { void a(); int hashCode(); }
	                             ^^^
The method a() of type J should be tagged with @Override since it actually overrides a superinterface method
----------
2. WARNING in T.java (at line 2)
	interface J extends I { void a(); int hashCode(); }
	                                      ^^^^^^^^^^
The method hashCode() of type J should be tagged with @Override since it actually overrides a superinterface method
----------
3. WARNING in T.java (at line 5)
	public void a() {}
	            ^^^
The method a() of type T should be tagged with @Override since it actually overrides a superinterface method
----------
4. WARNING in T.java (at line 6)
	void x() {}
	     ^^^
The method x() of type T should be tagged with @Override since it actually overrides a superclass method
----------
5. WARNING in T.java (at line 9)
	public void d() {}
	            ^^^
The method d() of type T should be tagged with @Override since it actually overrides a superinterface method
----------
6. WARNING in T.java (at line 10)
	enum En { K { void m() {} }; void m() {} }
	                   ^^^
The method m() of type new T.En(){} should be tagged with @Override since it actually overrides a superclass method
----------
7. WARNING in T.java (at line 12)
	record R(int x, String s) { public int x() { return x; } @Override public String s() { return s; } }
	                                       ^^^
The component accessor method x() of record class R should be tagged with @Override
----------
7 problems (7 warnings)
"#,
    );
    ecj_exact_args(
        "record T(int x) {
	public int x() { return x; }
	public String toString() { return \"\"; }
}
",
        &["-err:+over-ann"],
        r#"----------
1. ERROR in T.java (at line 2)
	public int x() { return x; }
	           ^^^
The component accessor method x() of record class T should be tagged with @Override
----------
2. ERROR in T.java (at line 3)
	public String toString() { return ""; }
	              ^^^^^^^^^^
The method toString() of type T should be tagged with @Override since it actually overrides a superclass method
----------
2 problems (2 errors)
"#,
    );
}

#[test]
fn override_annotations_require_overriding_like_ecj() {
    ecj_exact(
        "import java.util.*;
interface I { void a(); default void d() {} static void s() {} }
abstract class A<E> { abstract void x(); void y() {} static void z() {} void g(E e) {} private void p() {} }
class T extends A<String> implements I {
	@Override public void a() {}
	@Override void x() {}
	@Override void y() {}
	@Override static void z() {}
	@Override public void d() {}
	@Override public static void s() {}
	@Override void g(String s) {}
	@Override void g(Object o) {}
	@Override void p() {}
	@Override void q() {}
	@Override public <U> void r(List<U> l) {}
	@Override public String toString() { return \"\"; }
	@Override public boolean equals(T t) { return false; }
	Object o = new A<Integer>() { @Override void x() {} @Override void w(int... a) {} };
}
interface J extends I { @Override void a(); @Override String toString(); @Override int foo(); @Override default void d() {} }
record R(int x) { @Override public int x() { return x; } @Override public int y() { return 0; } }
enum E { K { @Override void m() {} @Override void n() {} }; void m() {} }
",
        r#"----------
1. WARNING in T.java (at line 3)
	abstract class A<E> { abstract void x(); void y() {} static void z() {} void g(E e) {} private void p() {} }
	                 ^
The type parameter E is hiding the type E
----------
2. WARNING in T.java (at line 3)
	abstract class A<E> { abstract void x(); void y() {} static void z() {} void g(E e) {} private void p() {} }
	                                                                                                    ^^^
The method p() from the type A<E> is never used locally
----------
3. ERROR in T.java (at line 8)
	@Override static void z() {}
	                      ^^^
The method z() of type T must override or implement a supertype method
----------
4. ERROR in T.java (at line 10)
	@Override public static void s() {}
	                             ^^^
The method s() of type T must override or implement a supertype method
----------
5. ERROR in T.java (at line 12)
	@Override void g(Object o) {}
	               ^^^^^^^^^^^
Name clash: The method g(Object) of type T has the same erasure as g(E) of type A<E> but does not override it
----------
6. ERROR in T.java (at line 12)
	@Override void g(Object o) {}
	               ^^^^^^^^^^^
The method g(Object) of type T must override or implement a supertype method
----------
7. ERROR in T.java (at line 13)
	@Override void p() {}
	               ^^^
The method p() of type T must override or implement a supertype method
----------
8. ERROR in T.java (at line 14)
	@Override void q() {}
	               ^^^
The method q() of type T must override or implement a supertype method
----------
9. ERROR in T.java (at line 15)
	@Override public <U> void r(List<U> l) {}
	                          ^^^^^^^^^^^^
The method r(List<U>) of type T must override or implement a supertype method
----------
10. ERROR in T.java (at line 17)
	@Override public boolean equals(T t) { return false; }
	                         ^^^^^^^^^^^
The method equals(T) of type T must override or implement a supertype method
----------
11. ERROR in T.java (at line 18)
	Object o = new A<Integer>() { @Override void x() {} @Override void w(int... a) {} };
	                                                                   ^^^^^^^^^^^
The method w(int...) of type new A<Integer>(){} must override or implement a supertype method
----------
12. ERROR in T.java (at line 20)
	interface J extends I { @Override void a(); @Override String toString(); @Override int foo(); @Override default void d() {} }
	                                                                                       ^^^^^
The method foo() of type J must override or implement a supertype method
----------
13. ERROR in T.java (at line 21)
	record R(int x) { @Override public int x() { return x; } @Override public int y() { return 0; } }
	                                                                              ^^^
The method y() of type R must override or implement a supertype method
----------
14. ERROR in T.java (at line 22)
	enum E { K { @Override void m() {} @Override void n() {} }; void m() {} }
	                                                  ^^^
The method n() of type new E(){} must override or implement a supertype method
----------
14 problems (12 errors, 2 warnings)
"#,
    );
}

#[test]
fn overrides_without_super_invocation_warn_like_ecj() {
    ecj_exact_args(
        "class Y<E> { <U extends E> U foo() { return null; } void bar(int... a) {} static void st() {} void baz(E e) {} void q(java.util.List<String> l) {} void r() {} void s() {} }
class T<V> extends Y<V> {
	@Override <W extends V> W foo() { return null; }
	@Override void bar(int... a) { super.bar(a); }
	@Override void baz(V e) { Runnable r = () -> super.baz(e); }
	@Override void q(java.util.List l) { super.q(l); }
	@Override void r() { new Object() { void r() { T.super.r(); } }; }
	@Override void s() { T.super.s(); }
}
abstract class Z extends Y<String> { abstract void r(); }
",
        &["-warn:+super"],
        r#"----------
1. WARNING in T.java (at line 3)
	@Override <W extends V> W foo() { return null; }
	                          ^^^^^
The method T<V>.foo() is overriding a method without making a super invocation
----------
2. WARNING in T.java (at line 5)
	@Override void baz(V e) { Runnable r = () -> super.baz(e); }
	               ^^^^^^^^
The method T<V>.baz(V) is overriding a method without making a super invocation
----------
3. WARNING in T.java (at line 5)
	@Override void baz(V e) { Runnable r = () -> super.baz(e); }
	                                   ^
The value of the local variable r is not used
----------
4. WARNING in T.java (at line 6)
	@Override void q(java.util.List l) { super.q(l); }
	               ^^^^^^^^^^^^^^^^^^^
The method T<V>.q(List) is overriding a method without making a super invocation
----------
5. WARNING in T.java (at line 6)
	@Override void q(java.util.List l) { super.q(l); }
	                 ^^^^^^^^^^^^^^
List is a raw type. References to generic type List<E> should be parameterized
----------
6. WARNING in T.java (at line 6)
	@Override void q(java.util.List l) { super.q(l); }
	                                             ^
Type safety: The expression of type List needs unchecked conversion to conform to List<String>
----------
7. WARNING in T.java (at line 7)
	@Override void r() { new Object() { void r() { T.super.r(); } }; }
	               ^^^
The method T<V>.r() is overriding a method without making a super invocation
----------
8. WARNING in T.java (at line 7)
	@Override void r() { new Object() { void r() { T.super.r(); } }; }
	                                         ^^^
The method r() from the type new Object(){} is never used locally
----------
9. WARNING in T.java (at line 10)
	abstract class Z extends Y<String> { abstract void r(); }
	                                                   ^^^
The method Z.r() is overriding a method without making a super invocation
----------
9 problems (9 warnings)
"#,
    );
}

#[test]
fn static_methods_and_record_accessors_miss_super_invocations_like_ecj() {
    ecj_exact_args(
        "class Y { static void st() {} }
class T extends Y {
	static void st() {}
}
record R(int x) {
	public int x() { return x; }
}
",
        &["-warn:+super"],
        r#"----------
1. WARNING in T.java (at line 3)
	static void st() {}
	            ^^^^
The method T.st() is overriding a method without making a super invocation
----------
2. WARNING in T.java (at line 6)
	public int x() { return x; }
	           ^^^
The method R.x() is overriding a method without making a super invocation
----------
2 problems (2 warnings)
"#,
    );
}

#[test]
fn array_type_expected_covers_the_array_reference_like_ecj() {
    ecj_exact(
        "class T {
	int f(Object o) { return o.toString()[0]; }
	int g(Object o) { return o[0]; }
}
",
        r#"----------
1. ERROR in T.java (at line 2)
	int f(Object o) { return o.toString()[0]; }
	                         ^^^^^^^^^^^^^^^
The type of the expression must be an array type but it resolved to String
----------
2. ERROR in T.java (at line 3)
	int g(Object o) { return o[0]; }
	                         ^^^^
The type of the expression must be an array type but it resolved to Object
----------
2 problems (2 errors)
"#,
    );
}

#[test]
fn clone_on_captured_array_bounds_is_not_visible_like_ecj() {
    ecj_exact(
        "import java.util.List;
class T {
	int f(List<? extends int[]> l) { return l.get(0).clone()[0]; }
	Object g(List<? extends int[]> l) { return l.get(0).clone(); }
}
",
        r#"----------
1. ERROR in T.java (at line 3)
	int f(List<? extends int[]> l) { return l.get(0).clone()[0]; }
	                                        ^^^^^^^^^^^^^^^^^^^
The type of the expression must be an array type but it resolved to Object
----------
2. ERROR in T.java (at line 3)
	int f(List<? extends int[]> l) { return l.get(0).clone()[0]; }
	                                                 ^^^^^
The method clone() from the type Object is not visible
----------
3. ERROR in T.java (at line 4)
	Object g(List<? extends int[]> l) { return l.get(0).clone(); }
	                                                    ^^^^^
The method clone() from the type Object is not visible
----------
3 problems (3 errors)
"#,
    );
}

#[test]
fn missing_enclosing_class_reached_through_a_hierarchy_is_reported_once_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let src = work.path().join("libsrc/pc");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        src.join("Outer.java"),
        "package pc;\npublic class Outer {\n    public static class Pub {}\n}\n",
    )
    .unwrap();
    std::fs::write(
        src.join("Lib.java"),
        "package pc;\npublic class Lib extends Outer {}\n",
    )
    .unwrap();
    let lib = work.path().join("lib");
    let status = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .args(["--release", "21", "-d"])
        .arg(&lib)
        .args(["libsrc/pc/Outer.java", "libsrc/pc/Lib.java"])
        .status()
        .unwrap();
    assert!(status.success());
    std::fs::remove_file(lib.join("pc/Outer.class")).unwrap();
    let Some(text) = ecj_output(
        "class S {\n    pc.Outer$Pub a;\n}\nclass T extends pc.Lib {}\n",
        &["-cp", lib.to_str().unwrap()],
    ) else {
        return;
    };
    assert_eq!(
        text.matches("The type pc.Outer cannot be resolved").count(),
        1,
        "{text}"
    );
    assert!(
        text.contains("It is indirectly referenced from required type pc.Lib"),
        "{text}"
    );
}

const CTOR_CALL_REFS: &str = "interface I { default int m() { return 1; } }
class T implements I {
	int x;
	int k() { return 0; }
	T(int a) {}
	T() { this(I.super.m()); }
	T(String s) { this(super.hashCode()); }
	T(char c) { this(T.super.hashCode()); }
	T(long l) { this(k()); }
	T(float f) { this(T.this.x); }
}
";

#[test]
fn constructor_call_references_read_like_ecj() {
    ecj_exact(
        CTOR_CALL_REFS,
        r#"----------
1. ERROR in T.java (at line 6)
	T() { this(I.super.m()); }
	           ^^^^^^^
Cannot refer to 'this' nor 'super' while explicitly invoking a constructor
----------
2. ERROR in T.java (at line 6)
	T() { this(I.super.m()); }
	           ^^^^^^^
Cannot use 'I.super' in an early construction context
----------
3. ERROR in T.java (at line 7)
	T(String s) { this(super.hashCode()); }
	                   ^^^^^
Cannot use 'super' in an early construction context
----------
4. ERROR in T.java (at line 7)
	T(String s) { this(super.hashCode()); }
	                   ^^^^^
Cannot refer to 'this' nor 'super' while explicitly invoking a constructor
----------
5. ERROR in T.java (at line 8)
	T(char c) { this(T.super.hashCode()); }
	                 ^^^^^^^
Cannot refer to 'this' nor 'super' while explicitly invoking a constructor
----------
6. ERROR in T.java (at line 8)
	T(char c) { this(T.super.hashCode()); }
	                 ^^^^^^^
Cannot use 'T.super' in an early construction context
----------
7. ERROR in T.java (at line 9)
	T(long l) { this(k()); }
	                 ^
Cannot refer to an instance method while explicitly invoking a constructor
----------
8. ERROR in T.java (at line 10)
	T(float f) { this(T.this.x); }
	                  ^^^^^^
Cannot refer to 'this' nor 'super' while explicitly invoking a constructor
----------
8 problems (8 errors)
"#,
    );
}

#[test]
fn early_construction_super_is_reported_once_from_25() {
    ecj_exact_release(
        &CTOR_CALL_REFS.replace("\tT(float f) { this(T.this.x); }\n", ""),
        "25",
        &[],
        r#"----------
1. ERROR in T.java (at line 6)
	T() { this(I.super.m()); }
	           ^^^^^^^
Cannot use 'I.super' in an early construction context
----------
2. ERROR in T.java (at line 7)
	T(String s) { this(super.hashCode()); }
	                   ^^^^^
Cannot use 'super' in an early construction context
----------
3. ERROR in T.java (at line 8)
	T(char c) { this(T.super.hashCode()); }
	                 ^^^^^^^
Cannot use 'T.super' in an early construction context
----------
4. ERROR in T.java (at line 9)
	T(long l) { this(k()); }
	                 ^
Cannot refer to an instance method while explicitly invoking a constructor
----------
4 problems (4 errors)
"#,
    );
}

#[test]
fn invisible_members_read_like_ecj() {
    ecj_exact(
        r#"import java.util.List;
class A<E> {
	private A(int i) {}
	A() {}
	private int f;
	private static int sf;
	private void p(E e, List<? extends E> l) {}
	private static void sp() {}
	class In { private In() {} }
}
class T<X extends A<String>, Y> {
	void m(A<String> a, X x, Object o, Y y) {
		a.p(null, null);
		x.p("", null);
		o.clone();
		y.clone();
		int i = a.f + x.f + A.sf;
		A.sp();
		new A<String>(1);
		new A<String>() {};
		a.new In();
		o.finalize();
	}
}
class S extends A<String> {
	S() { super(1); }
	void q() { int k = f; }
}
class B { B() {} private B(int i) {} B(String s, int i) {} }
class C extends B {
	C() { super(1); }
	C(int x) { this(1, 2); }
}
"#,
        r#"----------
1. WARNING in T.java (at line 3)
	private A(int i) {}
	        ^^^^^^^^
The constructor A<E>(int) is never used locally
----------
2. WARNING in T.java (at line 5)
	private int f;
	            ^
The value of the field A<E>.f is not used
----------
3. WARNING in T.java (at line 6)
	private static int sf;
	                   ^^
The value of the field A<E>.sf is not used
----------
4. ERROR in T.java (at line 13)
	a.p(null, null);
	  ^
The method p(E, List<? extends E>) from the type A<String> is not visible
----------
5. ERROR in T.java (at line 14)
	x.p("", null);
	  ^
The method p(E, List<? extends E>) from the type A<String> is not visible
----------
6. ERROR in T.java (at line 15)
	o.clone();
	  ^^^^^
The method clone() from the type Object is not visible
----------
7. ERROR in T.java (at line 16)
	y.clone();
	  ^^^^^
The method clone() from the type Object is not visible
----------
8. ERROR in T.java (at line 17)
	int i = a.f + x.f + A.sf;
	          ^
The field A<String>.f is not visible
----------
9. ERROR in T.java (at line 17)
	int i = a.f + x.f + A.sf;
	                ^
The field A<String>.f is not visible
----------
10. ERROR in T.java (at line 17)
	int i = a.f + x.f + A.sf;
	                      ^^
The field A.sf is not visible
----------
11. ERROR in T.java (at line 18)
	A.sp();
	  ^^
The method sp() from the type A is not visible
----------
12. ERROR in T.java (at line 19)
	new A<String>(1);
	^^^^^^^^^^^^^^^^
The constructor A<String>(int) is not visible
----------
13. ERROR in T.java (at line 21)
	a.new In();
	^^^^^^^^^^
The constructor A<String>.In() is not visible
----------
14. ERROR in T.java (at line 22)
	o.finalize();
	  ^^^^^^^^
The method finalize() from the type Object is not visible
----------
15. ERROR in T.java (at line 26)
	S() { super(1); }
	      ^^^^^^^^^
The constructor A<String>(int) is not visible
----------
16. ERROR in T.java (at line 27)
	void q() { int k = f; }
	                   ^
The field A<String>.f is not visible
----------
17. WARNING in T.java (at line 29)
	class B { B() {} private B(int i) {} B(String s, int i) {} }
	                         ^^^^^^^^
The constructor B(int) is never used locally
----------
18. ERROR in T.java (at line 31)
	C() { super(1); }
	      ^^^^^^^^^
The constructor B(int) is not visible
----------
19. ERROR in T.java (at line 32)
	C(int x) { this(1, 2); }
	           ^^^^^^^^^^^
The constructor C(int, int) is undefined
----------
19 problems (15 errors, 4 warnings)
"#,
    );
}

#[test]
fn ambiguous_invocations_show_the_receiver_type_like_ecj() {
    ecj_exact(
        r#"class X<T> {
	X() {}
	X(String s) {}
	X(T t) {}
	void foo(String s) {}
	void foo(T t) {}
}
class NoErrorSubclass extends X<String> {}
class StringOnlySubClass extends X<String> {
	StringOnlySubClass(String s) { super(s); }
	@Override void foo(String s) { super.foo(s); }
}
class Test {
	Object o = new X<String>("xyz");
	void test(X<String> x) { x.foo("xyz"); }
}
"#,
        r#"----------
1. ERROR in T.java (at line 8)
	class NoErrorSubclass extends X<String> {}
	      ^^^^^^^^^^^^^^^
Duplicate methods named foo with the parameters (T) and (String) are defined by the type X<String>
----------
2. ERROR in T.java (at line 10)
	StringOnlySubClass(String s) { super(s); }
	                               ^^^^^^^^^
The constructor X<String>(String) is ambiguous
----------
3. ERROR in T.java (at line 11)
	@Override void foo(String s) { super.foo(s); }
	                                     ^^^
The method foo(String) is ambiguous for the type X<String>
----------
4. ERROR in T.java (at line 14)
	Object o = new X<String>("xyz");
	           ^^^^^^^^^^^^^^^^^^^^
The constructor X<String>(String) is ambiguous
----------
5. ERROR in T.java (at line 15)
	void test(X<String> x) { x.foo("xyz"); }
	                           ^^^
The method foo(String) is ambiguous for the type X<String>
----------
5 problems (5 errors)
"#,
    );
}

#[test]
fn inapplicable_calls_and_mismatches_show_captures_like_ecj() {
    ecj_exact(
        r#"import java.util.*;
class T {
	void foo(int i) {}
	void foo(String s) {}
	void foo(String s, int i) {}
	void m(List<? super Exception> l, ArrayList<? extends Integer> a, Map<String, Class<?>> c) {
		foo(1.0);
		foo(1, "");
		l.add(new Object());
		a.add(1);
		Map<String, Class<?>> d = new HashMap<String, Class>();
		List<? extends Number> n = null;
		List<Integer> e = n;
	}
}
"#,
        r#"----------
1. ERROR in T.java (at line 7)
	foo(1.0);
	^^^
The method foo(int) in the type T is not applicable for the arguments (double)
----------
2. ERROR in T.java (at line 8)
	foo(1, "");
	^^^
The method foo(String, int) in the type T is not applicable for the arguments (int, String)
----------
3. ERROR in T.java (at line 9)
	l.add(new Object());
	  ^^^
The method add(capture#1-of ? super Exception) in the type List<capture#1-of ? super Exception> is not applicable for the arguments (Object)
----------
4. ERROR in T.java (at line 10)
	a.add(1);
	  ^^^
The method add(int, capture#2-of ? extends Integer) in the type ArrayList<capture#2-of ? extends Integer> is not applicable for the arguments (int)
----------
5. ERROR in T.java (at line 11)
	Map<String, Class<?>> d = new HashMap<String, Class>();
	                          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Type mismatch: cannot convert from HashMap<String,Class> to Map<String,Class<?>>
----------
6. WARNING in T.java (at line 11)
	Map<String, Class<?>> d = new HashMap<String, Class>();
	                                              ^^^^^
Class is a raw type. References to generic type Class<T> should be parameterized
----------
7. ERROR in T.java (at line 13)
	List<Integer> e = n;
	                  ^
Type mismatch: cannot convert from List<capture#3-of ? extends Number> to List<Integer>
----------
7 problems (6 errors, 1 warning)
"#,
    );
}

#[test]
fn enum_constants_in_initializers_are_named_like_ecj() {
    ecj_exact(
        r#"enum X {
	BLEU,
	BLANC,
	ROUGE;
	{
		X x = BLEU.BLANC;
		X x2 = BLEU;
	}
	X dummy = BLEU;
	X() {
		X x = BLEU.BLANC;
		X x2 = BLEU;
	}
}
enum Y {
	A() {
		final Y a = A;
		final Y a2 = B.A;
		void foo() {}
	},
	B;
	void foo() {}
}
"#,
        r#"----------
1. ERROR in T.java (at line 6)
	X x = BLEU.BLANC;
	      ^^^^
Cannot refer to the static enum field X.BLEU within an initializer
----------
2. ERROR in T.java (at line 6)
	X x = BLEU.BLANC;
	           ^^^^^
Cannot refer to the static enum field X.BLANC within an initializer
----------
3. WARNING in T.java (at line 6)
	X x = BLEU.BLANC;
	           ^^^^^
The static field X.BLANC should be accessed in a static way
----------
4. ERROR in T.java (at line 7)
	X x2 = BLEU;
	       ^^^^
Cannot refer to the static enum field X.BLEU within an initializer
----------
5. ERROR in T.java (at line 9)
	X dummy = BLEU;
	          ^^^^
Cannot refer to the static enum field X.BLEU within an initializer
----------
6. ERROR in T.java (at line 11)
	X x = BLEU.BLANC;
	      ^^^^
Cannot refer to the static enum field X.BLEU within an initializer
----------
7. ERROR in T.java (at line 11)
	X x = BLEU.BLANC;
	           ^^^^^
Cannot refer to the static enum field X.BLANC within an initializer
----------
8. WARNING in T.java (at line 11)
	X x = BLEU.BLANC;
	           ^^^^^
The static field X.BLANC should be accessed in a static way
----------
9. ERROR in T.java (at line 12)
	X x2 = BLEU;
	       ^^^^
Cannot refer to the static enum field X.BLEU within an initializer
----------
10. ERROR in T.java (at line 17)
	final Y a = A;
	            ^
Cannot refer to the static enum field Y.A within an initializer
----------
11. ERROR in T.java (at line 18)
	final Y a2 = B.A;
	             ^
Cannot refer to the static enum field Y.B within an initializer
----------
12. ERROR in T.java (at line 18)
	final Y a2 = B.A;
	               ^
Cannot refer to the static enum field Y.A within an initializer
----------
13. WARNING in T.java (at line 18)
	final Y a2 = B.A;
	               ^
The static field Y.A should be accessed in a static way
----------
13 problems (10 errors, 3 warnings)
"#,
    );
}

#[test]
fn every_strictfp_keyword_is_reported_like_ecj() {
    ecj_exact(
        r#"public strictfp class T {
	strictfp void f() {}
	interface I { default strictfp void g() {} strictfp static void h() {} }
	strictfp enum E { A }
	strictfp record R() {}
	void m() {
		strictfp class L {}
	}
}
"#,
        r#"----------
1. WARNING in T.java (at line 1)
	public strictfp class T {
	       ^^^^^^^^
Floating-point expressions are always strictly evaluated from source level 17. Keyword 'strictfp' is not required.
----------
2. WARNING in T.java (at line 2)
	strictfp void f() {}
	^^^^^^^^
Floating-point expressions are always strictly evaluated from source level 17. Keyword 'strictfp' is not required.
----------
3. WARNING in T.java (at line 3)
	interface I { default strictfp void g() {} strictfp static void h() {} }
	                      ^^^^^^^^
Floating-point expressions are always strictly evaluated from source level 17. Keyword 'strictfp' is not required.
----------
4. WARNING in T.java (at line 3)
	interface I { default strictfp void g() {} strictfp static void h() {} }
	                                           ^^^^^^^^
Floating-point expressions are always strictly evaluated from source level 17. Keyword 'strictfp' is not required.
----------
5. WARNING in T.java (at line 4)
	strictfp enum E { A }
	^^^^^^^^
Floating-point expressions are always strictly evaluated from source level 17. Keyword 'strictfp' is not required.
----------
6. WARNING in T.java (at line 5)
	strictfp record R() {}
	^^^^^^^^
Floating-point expressions are always strictly evaluated from source level 17. Keyword 'strictfp' is not required.
----------
7. WARNING in T.java (at line 7)
	strictfp class L {}
	^^^^^^^^
Floating-point expressions are always strictly evaluated from source level 17. Keyword 'strictfp' is not required.
----------
8. WARNING in T.java (at line 7)
	strictfp class L {}
	               ^
The type L is never used locally
----------
8 problems (8 warnings)
"#,
    );
}

#[test]
fn override_checks_follow_ecj_edge_cases() {
    ecj_exact(
        "class A { void m(Object o) {} }
class T extends A {
	@Override void m(Missing x) {}
}
",
        r#"----------
1. ERROR in T.java (at line 3)
	@Override void m(Missing x) {}
	                 ^^^^^^^
Missing cannot be resolved to a type
----------
1 problem (1 error)
"#,
    );
    ecj_exact_args(
        "class Y<E> {
	void baz(E e) {}
	<U> void m(U u) {}
}
class T<V> extends Y<V> {
	@Override void baz(V e) { super.baz(e); }
	@Override <U> void m(U u) { super.m(u); }
}
",
        &["-warn:+super"],
        "",
    );
    ecj_exact_args(
        "record T(int x) {
	@SuppressWarnings(\"all\")
	public int x() { return x; }
}
record U(int y) {
	public int y() { return y; }
}
",
        &["-warn:+over-ann"],
        r#"----------
1. WARNING in T.java (at line 3)
	public int x() { return x; }
	           ^^^
The component accessor method x() of record class T should be tagged with @Override
----------
2. WARNING in T.java (at line 6)
	public int y() { return y; }
	           ^^^
The component accessor method y() of record class U should be tagged with @Override
----------
2 problems (2 warnings)
"#,
    );
}

#[test]
fn diamond_in_type_positions_like_ecj() {
    let sub = (
        "Sub.java",
        "class Sub { static class Inner<X> {} static class Plain {} }\ninterface II<X> {}\n",
    );
    let syntax = "Syntax error on token \"<\", ? expected after this token";
    let incorrect = "Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <>";
    let not_generic =
        "The type Sub.Plain is not generic; it cannot be parameterized with arguments <>";
    for (src, expected) in [
        ("class C { Sub.Inner<> f; }\n", &[incorrect][..]),
        ("class C { Sub.Plain<> f; }\n", &[not_generic][..]),
        (
            "class C { java.util.List<> f; }\n",
            &[
                "Incorrect number of arguments for type List<E>; it cannot be parameterized with arguments <>",
            ][..],
        ),
        (
            "class C { void m() { Sub.Inner<> x; } }\n",
            &[incorrect][..],
        ),
        (
            "class C { Sub.Inner<> m() { return null; } }\n",
            &[incorrect][..],
        ),
        ("class C { void m(Sub.Inner<> p) {} }\n", &[incorrect][..]),
        ("class C { C(Sub.Inner<> p) {} }\n", &[incorrect][..]),
        ("class C extends Sub.Inner<> {}\n", &[incorrect][..]),
        (
            "class C extends java.util.ArrayList<> {}\n",
            &[
                "Incorrect number of arguments for type ArrayList<E>; it cannot be parameterized with arguments <>",
            ][..],
        ),
        (
            "class C implements II<> {}\n",
            &[
                "Incorrect number of arguments for type II<X>; it cannot be parameterized with arguments <>",
            ][..],
        ),
        (
            "class C implements java.util.List<> {}\n",
            &[
                "Incorrect number of arguments for type List<E>; it cannot be parameterized with arguments <>",
            ][..],
        ),
        (
            "interface C extends II<> {}\n",
            &[
                "Incorrect number of arguments for type II<X>; it cannot be parameterized with arguments <>",
            ][..],
        ),
        (
            "class C { java.util.List<Sub.Inner<>> f; }\n",
            &[syntax][..],
        ),
        (
            "class C { java.util.List<Sub.Inner<> > f; }\n",
            &[incorrect][..],
        ),
        (
            "class C { java.util.List<java.util.List<Sub.Inner<>>> f; }\n",
            &[syntax][..],
        ),
        (
            "class C { java.util.List<java.util.List<Sub.Inner<> > > f; }\n",
            &[incorrect][..],
        ),
        (
            "class C { java.util.List<? extends Sub.Inner<>> f; }\n",
            &[syntax][..],
        ),
        (
            "class C { java.util.List<? extends Sub.Inner<> > f; }\n",
            &[incorrect][..],
        ),
        (
            "class C { java.util.List<? super Sub.Inner<> > f; }\n",
            &[incorrect][..],
        ),
        ("class C { Sub.Inner<>[] f; }\n", &[incorrect][..]),
        (
            "class C { java.util.List<Sub.Inner<>[]> f; }\n",
            &[incorrect][..],
        ),
        (
            "class C { java.util.Map<String, Sub.Inner<>> f; }\n",
            &[syntax][..],
        ),
        (
            "class C { java.util.Map<String, Sub.Inner<> > f; }\n",
            &[incorrect][..],
        ),
        (
            "@java.lang.annotation.Target({java.lang.annotation.ElementType.TYPE_USE, java.lang.annotation.ElementType.FIELD}) @interface TA {}\nclass C { @TA Sub.Inner<> f; }\n",
            &[incorrect][..],
        ),
        (
            "@java.lang.annotation.Target({java.lang.annotation.ElementType.TYPE_USE, java.lang.annotation.ElementType.FIELD}) @interface TA {}\nclass C { Sub.@TA Inner<> f; }\n",
            &[incorrect][..],
        ),
        (
            "class Outer<X> { class Inner<Y> {} }\nclass C { Outer<String>.Inner<> f; }\n",
            &[
                "Incorrect number of arguments for type Outer<String>.Inner; it cannot be parameterized with arguments <>",
            ][..],
        ),
        (
            "class Outer<X> { class Inner<Y> {} Inner<> f; }\n",
            &[
                "Incorrect number of arguments for type Outer<X>.Inner<Y>; it cannot be parameterized with arguments <>",
            ][..],
        ),
        (
            "class C<T> { T<> f; }\n",
            &["The type T is not generic; it cannot be parameterized with arguments <>"][..],
        ),
        ("record C(Sub.Inner<> f) {}\n", &[incorrect][..]),
        (
            "class C { void m() throws Sub.Inner<> {} }\n",
            &[incorrect][..],
        ),
        (
            "class C { boolean m(Object o) { return o instanceof Sub.Inner<>; } }\n",
            &[incorrect][..],
        ),
        (
            "class C { Sub.Inner<> a; Sub.Inner<> b; }\n",
            &[incorrect, incorrect][..],
        ),
        (
            "class C { Missing<> f; }\n",
            &["Missing cannot be resolved to a type"][..],
        ),
    ] {
        let Some(lines) = ecj_problems(&[sub, ("C.java", src)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines.as_slice(), expected, "{src}");
    }
    for src in [
        "class C { Sub.Inner<String> f = new Sub.Inner<>(); }\n",
        "class C { Object o = new Sub.Inner<>() {}; }\n",
        "class Outer<X> { class Inner<Y> {} }\nclass C { Object m(Outer<String> o) { return o.new Inner<>(); } }\n",
        "class C { Sub.Inner<String> f; <U> U pick(U u) { return u; } Object m() { return this.<Sub.Inner<String>>pick(f); } }\n",
    ] {
        let Some(lines) = ecj_problems(&[sub, ("C.java", src)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(lines, Vec::<String>::new(), "{src}");
    }
}

fn ecj_files_text(files: &[(&str, &str)], args: &[&str]) -> Option<String> {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return None;
    };
    let work = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = work.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .arg("--mode=ecj")
        .args(args)
        .args(["-d", "none"])
        .args(files.iter().map(|(name, _)| name))
        .output()
        .unwrap();
    let text = decode(&output.stdout) + &decode(&output.stderr);
    Some(normalize_paths(text, work.path()))
}

#[test]
fn unresolved_imports_name_the_first_missing_segment_like_ecj() {
    let Some(text) = ecj_files_text(
        &[
            (
                "A.java",
                r#"public class A {
  static class Hidden { static class Deep {} }
  static void m() {}
}
"#,
            ),
            (
                "C.java",
                r#"import A.Hidden;
import A.*;
import static A.m;
import A.Hidden.Deep;
import nopkg.X;
import nopkg.*;
import java.utilx.Y;
import java.util.Nope;
import java.util.Map.Nope.*;
import java.*;
class C { Hidden h; X x; Y y; Nope n; }
"#,
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. ERROR in C.java (at line 1)
	import A.Hidden;
	       ^
The import A cannot be resolved
----------
2. ERROR in C.java (at line 2)
	import A.*;
	       ^
The import A cannot be resolved
----------
3. ERROR in C.java (at line 3)
	import static A.m;
	              ^
The import A cannot be resolved
----------
4. ERROR in C.java (at line 4)
	import A.Hidden.Deep;
	       ^
The import A cannot be resolved
----------
5. ERROR in C.java (at line 5)
	import nopkg.X;
	       ^^^^^
The import nopkg cannot be resolved
----------
6. ERROR in C.java (at line 6)
	import nopkg.*;
	       ^^^^^
The import nopkg cannot be resolved
----------
7. ERROR in C.java (at line 7)
	import java.utilx.Y;
	       ^^^^^^^^^^
The import java.utilx cannot be resolved
----------
8. ERROR in C.java (at line 8)
	import java.util.Nope;
	       ^^^^^^^^^^^^^^
The import java.util.Nope cannot be resolved
----------
9. ERROR in C.java (at line 9)
	import java.util.Map.Nope.*;
	       ^^^^^^^^^^^^^^^^^^
The import java.util.Map.Nope cannot be resolved
----------
10. ERROR in C.java (at line 10)
	import java.*;
	       ^^^^
The package java is not accessible
----------
11. ERROR in C.java (at line 11)
	class C { Hidden h; X x; Y y; Nope n; }
	          ^^^^^^
Hidden cannot be resolved to a type
----------
12. ERROR in C.java (at line 11)
	class C { Hidden h; X x; Y y; Nope n; }
	                    ^
X cannot be resolved to a type
----------
13. ERROR in C.java (at line 11)
	class C { Hidden h; X x; Y y; Nope n; }
	                         ^
Y cannot be resolved to a type
----------
14. ERROR in C.java (at line 11)
	class C { Hidden h; X x; Y y; Nope n; }
	                              ^^^^
Nope cannot be resolved to a type
----------
14 problems (14 errors)
"#
    );
}

#[test]
fn explicit_type_argument_arity_reads_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "C.java",
            r#"import java.util.*;
class Outer<T> { class In<U> {} static class SIn<U> {} }
class C<T> {
  List<Map.Entry<String,Integer>, T[]> a;
  Map<? extends Number> b;
  Outer<String>.In<String,String> c;
  Outer.SIn<int[]> ok;
  Outer.SIn<String, ? super T> d;
  String<Integer> e;
  Object f = new ArrayList<String, String>();
  <M> void m(List<M, M> p) { class L<Z> {} L<String,String> l; }
  Outer<String,String>.In<String> g;
}
class D extends ArrayList<String,String> implements Comparable<String,Integer> {}
"#,
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. ERROR in C.java (at line 4)
	List<Map.Entry<String,Integer>, T[]> a;
	^^^^
Incorrect number of arguments for type List<E>; it cannot be parameterized with arguments <Map.Entry<String,Integer>, T[]>
----------
2. ERROR in C.java (at line 5)
	Map<? extends Number> b;
	^^^
Incorrect number of arguments for type Map<K,V>; it cannot be parameterized with arguments <? extends Number>
----------
3. ERROR in C.java (at line 6)
	Outer<String>.In<String,String> c;
	^^^^^^^^^^^^^^^^
Incorrect number of arguments for type Outer<String>.In; it cannot be parameterized with arguments <String, String>
----------
4. ERROR in C.java (at line 8)
	Outer.SIn<String, ? super T> d;
	^^^^^^^^^
Incorrect number of arguments for type Outer.SIn<U>; it cannot be parameterized with arguments <String, ? super T>
----------
5. ERROR in C.java (at line 9)
	String<Integer> e;
	^^^^^^
The type String is not generic; it cannot be parameterized with arguments <Integer>
----------
6. ERROR in C.java (at line 10)
	Object f = new ArrayList<String, String>();
	               ^^^^^^^^^
Incorrect number of arguments for type ArrayList<E>; it cannot be parameterized with arguments <String, String>
----------
7. ERROR in C.java (at line 11)
	<M> void m(List<M, M> p) { class L<Z> {} L<String,String> l; }
	           ^^^^
Incorrect number of arguments for type List<E>; it cannot be parameterized with arguments <M, M>
----------
8. ERROR in C.java (at line 11)
	<M> void m(List<M, M> p) { class L<Z> {} L<String,String> l; }
	                                         ^
Incorrect number of arguments for type L<Z>; it cannot be parameterized with arguments <String, String>
----------
9. ERROR in C.java (at line 12)
	Outer<String,String>.In<String> g;
	^^^^^
Incorrect number of arguments for type Outer<T>; it cannot be parameterized with arguments <String, String>
----------
10. ERROR in C.java (at line 14)
	class D extends ArrayList<String,String> implements Comparable<String,Integer> {}
	                ^^^^^^^^^
Incorrect number of arguments for type ArrayList<E>; it cannot be parameterized with arguments <String, String>
----------
11. ERROR in C.java (at line 14)
	class D extends ArrayList<String,String> implements Comparable<String,Integer> {}
	                                                    ^^^^^^^^^^
Incorrect number of arguments for type Comparable<T>; it cannot be parameterized with arguments <String, Integer>
----------
11 problems (11 errors)
"#
    );
}

#[test]
fn diamond_in_expression_type_heads_is_a_syntax_error_like_ecj() {
    let Some(text) = ecj_files_text(
        &[
            (
                "C1.java",
                "import java.io.Serializable;\nclass C1 {\n  Object a(Object o) { return (Sub.Inner<>[]) o; }\n  Object b(Object o) { return (Sub.Inner<> & Serializable) o; }\n  boolean c(Object o) { return o instanceof Sub.Inner<>; }\n  Object d() { java.util.function.Supplier<Object> s = Sub.Inner<>::new; return s; }\n  Object e() { return new Sub.Inner<>[3]; }\n  <T> T g() { return null; }\n  Object f() { return this.<Sub.Inner<>>g(); }\n  Object h(Object o) { return (Sub.Inner<>.Deep) o; }\n}\n",
            ),
            (
                "C2.java",
                "class C2 {\n  Object a(Object o) { return (java.util.Map<Sub.Inner<>, String>) o; }\n  Object b() { java.util.function.Function<Object,Object> s = Sub.Inner<>::m2; return s; }\n  Object c() { java.util.function.Supplier<Object> s = Sub.Inner<>[]::new; return s; }\n  Object d(Object o) { return (Sub.Inner<>) (o); }\n  Object e(Object o) { return (Sub.Inner<>) o + \"\"; }\n  void f(Object o) { Object x = (Sub.Inner<>) o; int y = 1; }\n}\n",
            ),
            (
                "C3.java",
                "class C3 {\n  Object a() { java.util.function.Supplier<Object> s = Sub.Inner<>.Deep::new; return s; }\n  Object b() { return Sub.Inner<>[].class; }\n  Object c() { java.util.function.Supplier<Object> s = java.util.ArrayList<>::new; return s; }\n  Object d() { return Sub.Inner<>::hashCode; }\n  void e() { Object x = Sub.Inner<>::new; int y = 1; }\n  Object f() { return java.util.List<>.class; }\n}\n",
            ),
            (
                "C4.java",
                "class C4 {\n  Object a() { java.util.function.Consumer<Sub.Inner.Deep> s = Sub.Inner<>.Deep::m; return s; }\n  Object b() { java.util.function.Function<Object,Object> s = Sub.Inner<>[]::clone; return s; }\n  Object c() { Object o = Sub.Inner<>; return o; }\n  boolean d(int x) { return x < Sub.Inner<>.class.hashCode(); }\n}\n",
            ),
            (
                "C5.java",
                "class C5 { Object m(Object o) { return (Sub.Inner<>) o; } }\n",
            ),
            ("C6.java", "class C6 { Object o = Sub.Inner<>.class; }\n"),
            (
                "Sub.java",
                "class Sub { static class Inner<X> { static class Deep { void m() {} } } }\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. ERROR in C1.java (at line 3)
	Object a(Object o) { return (Sub.Inner<>[]) o; }
	                                      ^
Syntax error on token "<", ? expected after this token
----------
2. ERROR in C1.java (at line 4)
	Object b(Object o) { return (Sub.Inner<> & Serializable) o; }
	                                      ^
Syntax error on token "<", ? expected after this token
----------
3. ERROR in C1.java (at line 5)
	boolean c(Object o) { return o instanceof Sub.Inner<>; }
	                                          ^^^^^^^^^
Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <>
----------
4. ERROR in C1.java (at line 6)
	Object d() { java.util.function.Supplier<Object> s = Sub.Inner<>::new; return s; }
	                                                               ^
Syntax error on token ">", invalid Name
----------
5. ERROR in C1.java (at line 7)
	Object e() { return new Sub.Inner<>[3]; }
	                        ^^^^^^^^^
Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <>
----------
6. ERROR in C1.java (at line 9)
	Object f() { return this.<Sub.Inner<>>g(); }
	                                   ^
Syntax error on token "<", ? expected after this token
----------
7. ERROR in C1.java (at line 10)
	Object h(Object o) { return (Sub.Inner<>.Deep) o; }
	                                      ^
Syntax error on token "<", ? expected after this token
----------
----------
8. ERROR in C2.java (at line 2)
	Object a(Object o) { return (java.util.Map<Sub.Inner<>, String>) o; }
	                                           ^^^^^^^^^
Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <>
----------
9. ERROR in C2.java (at line 3)
	Object b() { java.util.function.Function<Object,Object> s = Sub.Inner<>::m2; return s; }
	                                                                      ^
Syntax error on token ">", invalid Expression
----------
10. ERROR in C2.java (at line 4)
	Object c() { java.util.function.Supplier<Object> s = Sub.Inner<>[]::new; return s; }
	                                                               ^
Syntax error on token ">", byte expected
----------
11. ERROR in C2.java (at line 5)
	Object d(Object o) { return (Sub.Inner<>) (o); }
	                                      ^
Syntax error on token "<", ? expected after this token
----------
12. ERROR in C2.java (at line 6)
	Object e(Object o) { return (Sub.Inner<>) o + ""; }
	                                      ^
Syntax error on token "<", ? expected after this token
----------
13. ERROR in C2.java (at line 7)
	void f(Object o) { Object x = (Sub.Inner<>) o; int y = 1; }
	                                        ^
Syntax error on token "<", ? expected after this token
----------
----------
14. ERROR in C3.java (at line 2)
	Object a() { java.util.function.Supplier<Object> s = Sub.Inner<>.Deep::new; return s; }
	                                                               ^
Syntax error on token ">", invalid Name
----------
15. ERROR in C3.java (at line 3)
	Object b() { return Sub.Inner<>[].class; }
	                              ^
Syntax error on token ">", byte expected
----------
16. ERROR in C3.java (at line 4)
	Object c() { java.util.function.Supplier<Object> s = java.util.ArrayList<>::new; return s; }
	                                                                         ^
Syntax error on token ">", invalid Name
----------
17. ERROR in C3.java (at line 5)
	Object d() { return Sub.Inner<>::hashCode; }
	                              ^
Syntax error on token ">", invalid Expression
----------
18. ERROR in C3.java (at line 6)
	void e() { Object x = Sub.Inner<>::new; int y = 1; }
	                                ^
Syntax error on token ">", invalid Name
----------
19. ERROR in C3.java (at line 7)
	Object f() { return java.util.List<>.class; }
	                                   ^
Syntax error on token ">", byte expected
----------
----------
20. ERROR in C4.java (at line 2)
	Object a() { java.util.function.Consumer<Sub.Inner.Deep> s = Sub.Inner<>.Deep::m; return s; }
	                                                                       ^
Syntax error on token ">", invalid Expression
----------
21. ERROR in C4.java (at line 3)
	Object b() { java.util.function.Function<Object,Object> s = Sub.Inner<>[]::clone; return s; }
	                                                                      ^
Syntax error on token ">", byte expected
----------
22. ERROR in C4.java (at line 4)
	Object c() { Object o = Sub.Inner<>; return o; }
	                                  ^
Syntax error on token ">", invalid Expression
----------
23. ERROR in C4.java (at line 5)
	boolean d(int x) { return x < Sub.Inner<>.class.hashCode(); }
	                                        ^
Syntax error on token ">", byte expected
----------
----------
24. ERROR in C5.java (at line 1)
	class C5 { Object m(Object o) { return (Sub.Inner<>) o; } }
	                                                 ^
Syntax error on token "<", ? expected after this token
----------
----------
25. ERROR in C6.java (at line 1)
	class C6 { Object o = Sub.Inner<>.class; }
	                                ^
Syntax error on token ">", byte expected
----------
25 problems (25 errors)
"#
    );
}

#[test]
fn permitted_type_arguments_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[
            ("P1.java", "sealed class P1 permits Sub.Inner<> {}\n"),
            (
                "P2.java",
                "sealed interface C permits D<String>, E {}\nfinal class D<T> implements C {}\nfinal class E implements C {}\n",
            ),
            (
                "P3.java",
                "sealed interface F2 permits G2<>, H2 {}\nfinal class G2<T> implements F2 {}\nfinal class H2 implements F2 {}\n",
            ),
            (
                "P4.java",
                "sealed interface P4 permits D4<String,String> {}\nfinal class D4<T> implements P4 {}\n",
            ),
            ("Sub.java", "class Sub { static class Inner<X> {} }\n"),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. ERROR in P1.java (at line 1)
	sealed class P1 permits Sub.Inner<> {}
	                        ^^^^^^^^^
Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <>
----------
2. ERROR in P1.java (at line 1)
	sealed class P1 permits Sub.Inner<> {}
	                        ^^^^^^^^^
Permitted type Inner does not declare P1 as a direct supertype
----------
----------
3. ERROR in P2.java (at line 1)
	sealed interface C permits D<String>, E {}
	                             ^^^^^^
Type arguments are not allowed here
----------
----------
4. ERROR in P3.java (at line 1)
	sealed interface F2 permits G2<>, H2 {}
	                            ^^
Incorrect number of arguments for type G2<T>; it cannot be parameterized with arguments <>
----------
5. ERROR in P3.java (at line 2)
	final class G2<T> implements F2 {}
	                             ^^
The type G2 that implements the sealed interface F2 should be a permitted subtype of F2
----------
----------
6. ERROR in P4.java (at line 1)
	sealed interface P4 permits D4<String,String> {}
	                            ^^
Incorrect number of arguments for type D4<T>; it cannot be parameterized with arguments <String, String>
----------
7. ERROR in P4.java (at line 1)
	sealed interface P4 permits D4<String,String> {}
	                               ^^^^^^^^^^^^^
Type arguments are not allowed here
----------
8. ERROR in P4.java (at line 2)
	final class D4<T> implements P4 {}
	                             ^^
The type D4 that implements the sealed interface P4 should be a permitted subtype of P4
----------
8 problems (8 errors)
"#
    );
}

#[test]
fn qualified_inner_creation_of_invisible_member_types_reads_like_ecj() {
    let Some(text) = ecj_files_text(
        &[
            (
                "a/User.java",
                "package a;\n\nimport p.A;\n\nclass User {\n    Object hidden = new A().new Hidden();\n    Object pkg = new A().new Pkg();\n    Object prot = new A().new Prot();\n    Object anon = new A().new Hidden() {};\n    Object open = new A().new Open();\n}\n\nclass Sub extends A {\n    Object prot = new A().new Prot();\n    Object own = this.new Prot();\n}\n",
            ),
            (
                "p/A.java",
                "package p;\n\npublic class A {\n    private class Hidden {\n        public Hidden() {}\n    }\n\n    class Pkg {\n        public Pkg() {}\n    }\n\n    protected class Prot {\n        public Prot() {}\n    }\n\n    public class Open {\n        public Open() {}\n    }\n}\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. ERROR in a/User.java (at line 6)
	Object hidden = new A().new Hidden();
	                            ^^^^^^
The type A.Hidden is not visible
----------
2. ERROR in a/User.java (at line 7)
	Object pkg = new A().new Pkg();
	                         ^^^
The type A.Pkg is not visible
----------
3. ERROR in a/User.java (at line 8)
	Object prot = new A().new Prot();
	                          ^^^^
The type A.Prot is not visible
----------
4. ERROR in a/User.java (at line 9)
	Object anon = new A().new Hidden() {};
	                          ^^^^^^
The type A.Hidden is not visible
----------
4 problems (4 errors)
"#
    );
}

#[test]
fn invisible_member_types_in_expression_names_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[
            (
                "p/A.java",
                "package p;\n\npublic class A {\n    private static class Hidden {\n        public Hidden() {}\n        public static void foo() {}\n        public void bar() {}\n    }\n\n    static class Pkg {\n        public Pkg() {}\n        public static void foo() {}\n    }\n\n    public static Object h() {\n        return null;\n    }\n}\n",
            ),
            (
                "p/B.java",
                "package p;\n\npublic class B extends A {\n    protected static class Prot {\n        public static void foo() {}\n    }\n\n    public interface I {\n        class InI {\n            public static void foo() {}\n        }\n    }\n\n    void m() {\n        A.Pkg.foo();\n        B.Pkg.foo();\n    }\n}\n",
            ),
            (
                "q/Sub.java",
                "package q;\n\nclass Sub extends p.B {\n    private static class Own {\n        static void foo() {}\n    }\n\n    void m() {\n        p.B.Prot.foo();\n        Sub.Prot.foo();\n        Prot.foo();\n        p.B.I.InI.foo();\n        Sub.Own.foo();\n        Runnable r = p.B.Prot::foo;\n        Object c = p.B.Prot.class;\n    }\n\n    static class Nested {\n        void m() {\n            Sub.Own.foo();\n            p.B.Prot.foo();\n        }\n    }\n}\n\nclass Other {\n    void m() {\n        p.B.Prot.foo();\n        Sub.Prot.foo();\n    }\n}\n",
            ),
            (
                "q/User.java",
                "package q;\n\nimport java.util.function.Function;\nimport java.util.function.Supplier;\n\nclass User {\n    Supplier<Object> s = p.A.Hidden::new;\n    Supplier<Object> t = p.A.Pkg::new;\n    Runnable r = p.A.Hidden::foo;\n    Function<Integer, Object> a = p.A.Hidden[]::new;\n    Object c = p.A.Hidden.class;\n    void m() {\n        p.A.Hidden.foo();\n        p.A.Pkg.foo();\n    }\n}\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in p/A.java (at line 4)
	private static class Hidden {
	                     ^^^^^^
The type A.Hidden is never used locally
----------
2. WARNING in p/A.java (at line 5)
	public Hidden() {}
	       ^^^^^^^^
The constructor A.Hidden() is never used locally
----------
3. WARNING in p/A.java (at line 6)
	public static void foo() {}
	                   ^^^^^
The method foo() from the type A.Hidden is never used locally
----------
4. WARNING in p/A.java (at line 7)
	public void bar() {}
	            ^^^^^
The method bar() from the type A.Hidden is never used locally
----------
----------
5. WARNING in q/Sub.java (at line 8)
	void m() {
	     ^^^
The method Sub.m() does not override the inherited method from B since it is private to a different package
----------
6. WARNING in q/Sub.java (at line 14)
	Runnable r = p.B.Prot::foo;
	         ^
The value of the local variable r is not used
----------
7. WARNING in q/Sub.java (at line 15)
	Object c = p.B.Prot.class;
	       ^
The value of the local variable c is not used
----------
8. ERROR in q/Sub.java (at line 28)
	p.B.Prot.foo();
	^^^^^^^^
The type p.B.Prot is not visible
----------
9. ERROR in q/Sub.java (at line 29)
	Sub.Prot.foo();
	^^^^^^^^
The type Sub.Prot is not visible
----------
----------
10. ERROR in q/User.java (at line 7)
	Supplier<Object> s = p.A.Hidden::new;
	                     ^^^^^^^^^^
The type p.A.Hidden is not visible
----------
11. ERROR in q/User.java (at line 8)
	Supplier<Object> t = p.A.Pkg::new;
	                     ^^^^^^^
The type p.A.Pkg is not visible
----------
12. ERROR in q/User.java (at line 9)
	Runnable r = p.A.Hidden::foo;
	             ^^^^^^^^^^
The type p.A.Hidden is not visible
----------
13. ERROR in q/User.java (at line 10)
	Function<Integer, Object> a = p.A.Hidden[]::new;
	                              ^^^^^^^^^^
The type p.A.Hidden is not visible
----------
14. ERROR in q/User.java (at line 11)
	Object c = p.A.Hidden.class;
	           ^^^^^^^^^^
The type p.A.Hidden is not visible
----------
15. ERROR in q/User.java (at line 13)
	p.A.Hidden.foo();
	^^^^^^^^^^
The type p.A.Hidden is not visible
----------
16. ERROR in q/User.java (at line 14)
	p.A.Pkg.foo();
	^^^^^^^
The type p.A.Pkg is not visible
----------
16 problems (9 errors, 7 warnings)
"#
    );
}

#[test]
fn every_invisible_inferred_diamond_argument_reads_like_ecj() {
    let Some(text) = ecj_files_text(
        &[
            (
                "C.java",
                "import p.A;\nclass C {\n    Object o = new A.Box<>(A.h(), A.pk()) {};\n    Object n = new A.Box<>(A.l(A.h()), new A.Box<>(A.pk(), \"\") ) {};\n    Object ok = new A.Box<>(\"\", 1) {};\n}\n",
            ),
            (
                "p/A.java",
                "package p;\npublic class A {\n  private static class Hidden { public Hidden() {} }\n  private class HiddenNS { public HiddenNS() {} }\n  static class Pkg { public Pkg() {} }\n  protected static class Prot { public Prot() {} }\n  public static Hidden h() { return null; }\n  public static Pkg pk() { return null; }\n  public static <T> java.util.List<T> l(T t) { return null; }\n  public static class Box<X,Y> { public Box(X x, Y y) {} }\n  public static java.util.function.Function<Hidden, Pkg> fn() { return null; }\n}\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. ERROR in C.java (at line 3)
	Object o = new A.Box<>(A.h(), A.pk()) {};
	               ^^^^^^^^^^^^^^^^^^^^^^
The type p.A$Hidden is not visible
----------
2. ERROR in C.java (at line 3)
	Object o = new A.Box<>(A.h(), A.pk()) {};
	               ^^^^^^^^^^^^^^^^^^^^^^
The type p.A$Pkg is not visible
----------
3. ERROR in C.java (at line 4)
	Object n = new A.Box<>(A.l(A.h()), new A.Box<>(A.pk(), "") ) {};
	               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
The type p.A$Hidden is not visible
----------
4. ERROR in C.java (at line 4)
	Object n = new A.Box<>(A.l(A.h()), new A.Box<>(A.pk(), "") ) {};
	               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
The type p.A$Pkg is not visible
----------
----------
5. WARNING in p/A.java (at line 3)
	private static class Hidden { public Hidden() {} }
	                                     ^^^^^^^^
The constructor A.Hidden() is never used locally
----------
6. WARNING in p/A.java (at line 4)
	private class HiddenNS { public HiddenNS() {} }
	              ^^^^^^^^
The type A.HiddenNS is never used locally
----------
7. WARNING in p/A.java (at line 4)
	private class HiddenNS { public HiddenNS() {} }
	                                ^^^^^^^^^^
The constructor A.HiddenNS() is never used locally
----------
7 problems (4 errors, 3 warnings)
"#
    );
}

#[test]
fn invisible_descriptor_types_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[
            (
                "p/A.java",
                "package p;\n\nimport java.util.List;\n\npublic class A {\n    private static class Hidden {}\n\n    static class Pkg {}\n\n    public static Hidden h() {\n        return null;\n    }\n\n    public static Pkg pk() {\n        return null;\n    }\n\n    public static List<Hidden> hs() {\n        return null;\n    }\n}\n",
            ),
            (
                "q/User.java",
                "package q;\n\nimport java.util.List;\nimport p.A;\n\nclass User {\n    interface F<X> {\n        void f(X x);\n    }\n\n    <T> void take(F<T> f, T t) {}\n\n    <T> void takeList(F<? extends T> f, List<T> t) {}\n\n    void m() {\n        take(x -> {}, A.h());\n        take((x) -> System.out.println(x), A.pk());\n        take(System.out::println, A.h());\n        take(Object::hashCode, A.pk());\n        takeList(x -> {}, A.hs());\n        take(x -> {}, \"ok\");\n        take(String::length, \"ok\");\n    }\n}\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. ERROR in q/User.java (at line 16)
	take(x -> {}, A.h());
	     ^^^^
The type A.Hidden from the descriptor computed for the target context is not visible here.  
----------
2. ERROR in q/User.java (at line 17)
	take((x) -> System.out.println(x), A.pk());
	     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
The type A.Pkg from the descriptor computed for the target context is not visible here.  
----------
3. ERROR in q/User.java (at line 18)
	take(System.out::println, A.h());
	     ^^^^^^^^^^^^^^^^^^^
The type A.Hidden from the descriptor computed for the target context is not visible here.  
----------
4. ERROR in q/User.java (at line 19)
	take(Object::hashCode, A.pk());
	     ^^^^^^^^^^^^^^^^
The type A.Pkg from the descriptor computed for the target context is not visible here.  
----------
5. ERROR in q/User.java (at line 20)
	takeList(x -> {}, A.hs());
	         ^^^^
The type A.Hidden from the descriptor computed for the target context is not visible here.  
----------
5 problems (5 errors)
"#
    );
}

#[test]
fn invisible_member_type_imports_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[
            (
                "p/A.java",
                "package p; public class A { private static class Hidden {} }\n",
            ),
            (
                "q/B.java",
                "package q;\nimport p.A.Hidden;\nclass B { Hidden h; }\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in p/A.java (at line 1)
	package p; public class A { private static class Hidden {} }
	                                                 ^^^^^^
The type A.Hidden is never used locally
----------
----------
2. ERROR in q/B.java (at line 2)
	import p.A.Hidden;
	       ^^^^^^^^^^
The type p.A.Hidden is not visible
----------
3. ERROR in q/B.java (at line 3)
	class B { Hidden h; }
	          ^^^^^^
Hidden cannot be resolved to a type
----------
3 problems (2 errors, 1 warning)
"#
    );
}

#[test]
fn invisible_member_type_functional_targets_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[
            (
                "p/A.java",
                "package p;\n\npublic class A {\n    private static class Hidden {}\n\n    public static Hidden h() {\n        return null;\n    }\n}\n",
            ),
            (
                "q/User.java",
                "package q;\n\nimport p.A;\n\ninterface Sup<T> {\n    Sup<T> apply();\n}\n\nclass User {\n    Sup<A.Hidden> a = A.Hidden::new;\n    Sup<A.Hidden> b = () -> new A.Hidden();\n}\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. ERROR in q/User.java (at line 10)
	Sup<A.Hidden> a = A.Hidden::new;
	    ^^^^^^^^
The type A.Hidden is not visible
----------
2. ERROR in q/User.java (at line 10)
	Sup<A.Hidden> a = A.Hidden::new;
	                  ^^^^^^^^
The type A.Hidden is not visible
----------
3. ERROR in q/User.java (at line 11)
	Sup<A.Hidden> b = () -> new A.Hidden();
	    ^^^^^^^^
The type A.Hidden is not visible
----------
4. ERROR in q/User.java (at line 11)
	Sup<A.Hidden> b = () -> new A.Hidden();
	                  ^^^^^^^^^^^^^^^^^^^^
The type A.Hidden from the descriptor computed for the target context is not visible here.  
----------
5. ERROR in q/User.java (at line 11)
	Sup<A.Hidden> b = () -> new A.Hidden();
	                            ^^^^^^^^
The type A.Hidden is not visible
----------
5 problems (5 errors)
"#
    );
}

#[test]
fn invisible_member_type_anonymous_diamond_targets_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[
            (
                "A.java",
                "class A {\n    private static class Hidden {}\n\n    public Hidden get() {\n        return null;\n    }\n}\n",
            ),
            (
                "B.java",
                "class Sup<T> {\n    Sup(T t) {}\n}\n\nclass B {\n    Sup<A.Hidden> a = new Sup<>(null) {};\n    Object b = new Sup<>(new A().get()) {};\n}\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. ERROR in B.java (at line 6)
	Sup<A.Hidden> a = new Sup<>(null) {};
	    ^^^^^^^^
The type A.Hidden is not visible
----------
2. ERROR in B.java (at line 6)
	Sup<A.Hidden> a = new Sup<>(null) {};
	                      ^^^^^^^^^^^
The type A$Hidden is not visible
----------
3. ERROR in B.java (at line 7)
	Object b = new Sup<>(new A().get()) {};
	               ^^^^^^^^^^^^^^^^^^^^
The type A$Hidden is not visible
----------
3 problems (3 errors)
"#
    );
}

#[test]
fn inaccessible_member_type_allocations_skip_constructor_errors_like_ecj() {
    let Some(text) = ecj_files_text(
        &[
            (
                "p/A.java",
                "package p;\n\npublic class A {\n    private class HiddenNS {}\n\n    private static class Static {}\n\n    public HiddenNS get() {\n        return null;\n    }\n\n    public Static getStatic() {\n        return null;\n    }\n}\n",
            ),
            (
                "q/User.java",
                "package q;\n\nimport p.A;\n\nclass User {\n    Object a = new A().new HiddenNS();\n    Object b = new A.Static();\n}\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. ERROR in q/User.java (at line 6)
	Object a = new A().new HiddenNS();
	                       ^^^^^^^^
The type A.HiddenNS is not visible
----------
2. ERROR in q/User.java (at line 7)
	Object b = new A.Static();
	               ^^^^^^^^
The type A.Static is not visible
----------
2 problems (2 errors)
"#
    );
}

#[test]
fn invisible_raw_generic_diamond_arguments_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "C.java",
            "class A {\n    private static class Hidden<T> {}\n\n    public Hidden<String> getParam() {\n        return null;\n    }\n\n    @SuppressWarnings(\"rawtypes\")\n    public Hidden getRaw() {\n        return null;\n    }\n}\n\nclass Sup<T> {\n    Sup(T t) {}\n}\n\nclass B {\n    Object p = new Sup<>(new A().getParam()) {};\n    Object r = new Sup<>(new A().getRaw()) {};\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(text, "");
}

#[test]
fn invisible_generic_member_allocations_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A {\n    private static class Hidden<T> {\n        Hidden() {}\n    }\n}\n\nclass B {\n    Object a = new A.Hidden<>() {};\n    Object b = new A.Hidden<>();\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 2)
	private static class Hidden<T> {
	                     ^^^^^^
The type A.Hidden<T> is never used locally
----------
2. WARNING in T.java (at line 3)
	Hidden() {}
	^^^^^^^^
The constructor A.Hidden<T>() is never used locally
----------
3. ERROR in T.java (at line 8)
	Object a = new A.Hidden<>() {};
	               ^^^^^^^^
The type A.Hidden is not visible
----------
4. ERROR in T.java (at line 9)
	Object b = new A.Hidden<>();
	               ^^^^^^^^
The type A.Hidden is not visible
----------
4 problems (2 errors, 2 warnings)
"#
    );
}

#[test]
fn inaccessible_member_type_allocations_hide_constructor_diagnostics_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A {\n    private static class H {\n        public H(int x) {}\n    }\n\n    private static class Def {}\n\n    private static class NoCtor {\n        private NoCtor() {}\n    }\n\n    private static class Gen<T> {\n        public Gen(T t) {}\n    }\n}\n\nclass B {\n    Object bad = new A.H();\n    Object missing = new A.Def(1);\n    Object anon = new A.H() {};\n    Object anonDef = new A.Def() {};\n    Object noCtor = new A.NoCtor();\n    Object raw = new A.Gen(1);\n    Object dia = new A.Gen<>();\n    Object anonDia = new A.Gen<>(1) {};\n    Object explicit = new A.Gen<String>(1);\n    Object anonExplicit = new A.Gen<String>(1) {};\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 2)
	private static class H {
	                     ^
The type A.H is never used locally
----------
2. WARNING in T.java (at line 3)
	public H(int x) {}
	       ^^^^^^^^
The constructor A.H(int) is never used locally
----------
3. WARNING in T.java (at line 6)
	private static class Def {}
	                     ^^^
The type A.Def is never used locally
----------
4. WARNING in T.java (at line 8)
	private static class NoCtor {
	                     ^^^^^^
The type A.NoCtor is never used locally
----------
5. WARNING in T.java (at line 12)
	private static class Gen<T> {
	                     ^^^
The type A.Gen<T> is never used locally
----------
6. ERROR in T.java (at line 18)
	Object bad = new A.H();
	                 ^^^
The type A.H is not visible
----------
7. ERROR in T.java (at line 19)
	Object missing = new A.Def(1);
	                     ^^^^^
The type A.Def is not visible
----------
8. ERROR in T.java (at line 20)
	Object anon = new A.H() {};
	                  ^^^
The type A.H is not visible
----------
9. ERROR in T.java (at line 21)
	Object anonDef = new A.Def() {};
	                     ^^^^^
The type A.Def is not visible
----------
10. ERROR in T.java (at line 22)
	Object noCtor = new A.NoCtor();
	                    ^^^^^^^^
The type A.NoCtor is not visible
----------
11. WARNING in T.java (at line 23)
	Object raw = new A.Gen(1);
	             ^^^^^^^^^^^^
Type safety: The constructor A.Gen(Object) belongs to the raw type A.Gen. References to generic type A.Gen<T> should be parameterized
----------
12. ERROR in T.java (at line 23)
	Object raw = new A.Gen(1);
	                 ^^^^^
The type A.Gen is not visible
----------
13. WARNING in T.java (at line 23)
	Object raw = new A.Gen(1);
	                 ^^^^^
A.Gen is a raw type. References to generic type A.Gen<T> should be parameterized
----------
14. ERROR in T.java (at line 24)
	Object dia = new A.Gen<>();
	                 ^^^^^
The type A.Gen is not visible
----------
15. ERROR in T.java (at line 25)
	Object anonDia = new A.Gen<>(1) {};
	                     ^^^^^
The type A.Gen is not visible
----------
16. ERROR in T.java (at line 26)
	Object explicit = new A.Gen<String>(1);
	                      ^^^^^
The type A.Gen is not visible
----------
17. ERROR in T.java (at line 27)
	Object anonExplicit = new A.Gen<String>(1) {};
	                          ^^^^^
The type A.Gen is not visible
----------
17 problems (10 errors, 7 warnings)
"#
    );
}

#[test]
fn inaccessible_member_type_constructor_use_follows_unit_order_like_ecj() {
    let a = "package p; public class A { private static class Hidden { public Hidden() {} } }\n";
    let b = "package q; class B { Object o = new p.A.Hidden(); }\n";
    let Some(text) = ecj_files_text(&[("p/A.java", a), ("q/B.java", b)], &["--release", "21"])
    else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in p/A.java (at line 1)
	package p; public class A { private static class Hidden { public Hidden() {} } }
	                                                 ^^^^^^
The type A.Hidden is never used locally
----------
2. WARNING in p/A.java (at line 1)
	package p; public class A { private static class Hidden { public Hidden() {} } }
	                                                                 ^^^^^^^^
The constructor A.Hidden() is never used locally
----------
----------
3. ERROR in q/B.java (at line 1)
	package q; class B { Object o = new p.A.Hidden(); }
	                                    ^^^^^^^^^^
The type p.A.Hidden is not visible
----------
3 problems (1 error, 2 warnings)
"#
    );
    let Some(text) = ecj_files_text(&[("q/B.java", b), ("p/A.java", a)], &["--release", "21"])
    else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. ERROR in q/B.java (at line 1)
	package q; class B { Object o = new p.A.Hidden(); }
	                                    ^^^^^^^^^^
The type p.A.Hidden is not visible
----------
----------
2. WARNING in p/A.java (at line 1)
	package p; public class A { private static class Hidden { public Hidden() {} } }
	                                                 ^^^^^^
The type A.Hidden is never used locally
----------
2 problems (1 error, 1 warning)
"#
    );
    let same = "class A { private static class Hidden { public Hidden() {} } }\nclass B { Object o = new A.Hidden(); }\n";
    let Some(text) = ecj_files_text(&[("T.java", same)], &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 1)
	class A { private static class Hidden { public Hidden() {} } }
	                               ^^^^^^
The type A.Hidden is never used locally
----------
2. ERROR in T.java (at line 2)
	class B { Object o = new A.Hidden(); }
	                         ^^^^^^^^
The type A.Hidden is not visible
----------
2 problems (1 error, 1 warning)
"#
    );
}

#[test]
fn inaccessible_member_type_qualified_chains_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A { private static class Gen<U> { private static class Deep {} } }\nclass B { A.Gen<String>.Deep f; Object o = new A.Gen<String>.Deep(); }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 1)
	class A { private static class Gen<U> { private static class Deep {} } }
	                               ^^^
The type A.Gen<U> is never used locally
----------
2. WARNING in T.java (at line 1)
	class A { private static class Gen<U> { private static class Deep {} } }
	                                                             ^^^^
The type A.Gen.Deep is never used locally
----------
3. ERROR in T.java (at line 2)
	class B { A.Gen<String>.Deep f; Object o = new A.Gen<String>.Deep(); }
	          ^^^^^
The type A.Gen is not visible
----------
4. ERROR in T.java (at line 2)
	class B { A.Gen<String>.Deep f; Object o = new A.Gen<String>.Deep(); }
	                                               ^^^^^
The type A.Gen is not visible
----------
4 problems (2 errors, 2 warnings)
"#
    );
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A { private static class Hidden { public static class Deep {} } }\nclass B { A.Hidden.Deep f; Object o = new A.Hidden.Deep(); }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 1)
	class A { private static class Hidden { public static class Deep {} } }
	                               ^^^^^^
The type A.Hidden is never used locally
----------
2. WARNING in T.java (at line 1)
	class A { private static class Hidden { public static class Deep {} } }
	                                                            ^^^^
The type A.Hidden.Deep is never used locally
----------
3. ERROR in T.java (at line 2)
	class B { A.Hidden.Deep f; Object o = new A.Hidden.Deep(); }
	          ^^^^^^^^
The type A.Hidden is not visible
----------
4. ERROR in T.java (at line 2)
	class B { A.Hidden.Deep f; Object o = new A.Hidden.Deep(); }
	                                          ^^^^^^^^
The type A.Hidden is not visible
----------
4 problems (2 errors, 2 warnings)
"#
    );
}

#[test]
fn invisible_member_type_receiver_accesses_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A {\n    private static class Hidden {\n        int x;\n        void m() {}\n    }\n}\n\nclass B {\n    int f(A.Hidden h) { return h.x; }\n    void g(A.Hidden h) { h.m(); }\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 2)
	private static class Hidden {
	                     ^^^^^^
The type A.Hidden is never used locally
----------
2. WARNING in T.java (at line 3)
	int x;
	    ^
The value of the field A.Hidden.x is not used
----------
3. WARNING in T.java (at line 4)
	void m() {}
	     ^^^
The method m() from the type A.Hidden is never used locally
----------
4. ERROR in T.java (at line 9)
	int f(A.Hidden h) { return h.x; }
	      ^^^^^^^^
The type A.Hidden is not visible
----------
5. ERROR in T.java (at line 9)
	int f(A.Hidden h) { return h.x; }
	                           ^
The type A.Hidden is not visible
----------
6. ERROR in T.java (at line 10)
	void g(A.Hidden h) { h.m(); }
	       ^^^^^^^^
The type A.Hidden is not visible
----------
7. ERROR in T.java (at line 10)
	void g(A.Hidden h) { h.m(); }
	                     ^
The type A.Hidden is not visible
----------
7 problems (4 errors, 3 warnings)
"#
    );
}

#[test]
fn invisible_generic_member_raw_warning_order_reads_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A { private static class H<T> {} }\nclass B { A.H<Object> f; A.H g; A.H[] arr; Object o = new A.H(); }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 1)
	class A { private static class H<T> {} }
	                               ^
The type A.H<T> is never used locally
----------
2. ERROR in T.java (at line 2)
	class B { A.H<Object> f; A.H g; A.H[] arr; Object o = new A.H(); }
	          ^^^
The type A.H is not visible
----------
3. ERROR in T.java (at line 2)
	class B { A.H<Object> f; A.H g; A.H[] arr; Object o = new A.H(); }
	                         ^^^
The type A.H is not visible
----------
4. WARNING in T.java (at line 2)
	class B { A.H<Object> f; A.H g; A.H[] arr; Object o = new A.H(); }
	                         ^^^
A.H is a raw type. References to generic type A.H<T> should be parameterized
----------
5. ERROR in T.java (at line 2)
	class B { A.H<Object> f; A.H g; A.H[] arr; Object o = new A.H(); }
	                                ^^^
The type A.H is not visible
----------
6. WARNING in T.java (at line 2)
	class B { A.H<Object> f; A.H g; A.H[] arr; Object o = new A.H(); }
	                                ^^^
A.H is a raw type. References to generic type A.H<T> should be parameterized
----------
7. ERROR in T.java (at line 2)
	class B { A.H<Object> f; A.H g; A.H[] arr; Object o = new A.H(); }
	                                                          ^^^
The type A.H is not visible
----------
8. WARNING in T.java (at line 2)
	class B { A.H<Object> f; A.H g; A.H[] arr; Object o = new A.H(); }
	                                                          ^^^
A.H is a raw type. References to generic type A.H<T> should be parameterized
----------
8 problems (4 errors, 4 warnings)
"#
    );
}

#[test]
fn invisible_enum_member_instantiation_reads_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A { private enum En { X } enum Pub { Y } }\nclass B { Object a = new A.En() {}; Object b = new A.Pub() {}; Object c = new A.En(); Object d = new A.Pub(); }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 1)
	class A { private enum En { X } enum Pub { Y } }
	                       ^^
The type A.En is never used locally
----------
2. ERROR in T.java (at line 2)
	class B { Object a = new A.En() {}; Object b = new A.Pub() {}; Object c = new A.En(); Object d = new A.Pub(); }
	                         ^^^^
The type A.En is not visible
----------
3. ERROR in T.java (at line 2)
	class B { Object a = new A.En() {}; Object b = new A.Pub() {}; Object c = new A.En(); Object d = new A.Pub(); }
	                         ^^^^
Cannot instantiate the type A.En
----------
4. ERROR in T.java (at line 2)
	class B { Object a = new A.En() {}; Object b = new A.Pub() {}; Object c = new A.En(); Object d = new A.Pub(); }
	                                                   ^^^^^
Cannot instantiate the type A.Pub
----------
5. ERROR in T.java (at line 2)
	class B { Object a = new A.En() {}; Object b = new A.Pub() {}; Object c = new A.En(); Object d = new A.Pub(); }
	                                                                              ^^^^
The type A.En is not visible
----------
6. ERROR in T.java (at line 2)
	class B { Object a = new A.En() {}; Object b = new A.Pub() {}; Object c = new A.En(); Object d = new A.Pub(); }
	                                                                              ^^^^
Cannot instantiate the type A.En
----------
7. ERROR in T.java (at line 2)
	class B { Object a = new A.En() {}; Object b = new A.Pub() {}; Object c = new A.En(); Object d = new A.Pub(); }
	                                                                                                     ^^^^^
Cannot instantiate the type A.Pub
----------
7 problems (6 errors, 1 warning)
"#
    );
}

#[test]
fn inaccessible_member_type_type_arguments_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A {\n    private static class H {}\n    private static class G<T> {}\n    private enum En { X }\n}\nclass B {\n    A.H<String> f;\n    Object a = new A.H<String>();\n    Object b = new A.H<String>() {};\n    Object c = new A.G<String, Integer>();\n    Object d = new A.En<String>();\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 2)
	private static class H {}
	                     ^
The type A.H is never used locally
----------
2. WARNING in T.java (at line 3)
	private static class G<T> {}
	                     ^
The type A.G<T> is never used locally
----------
3. WARNING in T.java (at line 4)
	private enum En { X }
	             ^^
The type A.En is never used locally
----------
4. ERROR in T.java (at line 7)
	A.H<String> f;
	^^^
The type A.H is not visible
----------
5. ERROR in T.java (at line 8)
	Object a = new A.H<String>();
	               ^^^
The type A.H is not visible
----------
6. ERROR in T.java (at line 9)
	Object b = new A.H<String>() {};
	               ^^^
The type A.H is not visible
----------
7. ERROR in T.java (at line 10)
	Object c = new A.G<String, Integer>();
	               ^^^
The type A.G is not visible
----------
8. ERROR in T.java (at line 11)
	Object d = new A.En<String>();
	               ^^^^
The type A.En is not visible
----------
8 problems (5 errors, 3 warnings)
"#
    );
}

#[test]
fn inaccessible_qualifier_allocation_keeps_constructor_unused_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A {\n    private static class Gen<U> {\n        private static class Deep { public Deep() {} }\n        public Gen() {}\n    }\n}\nclass B { Object f = new A.Gen<String>.Deep(); }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 2)
	private static class Gen<U> {
	                     ^^^
The type A.Gen<U> is never used locally
----------
2. WARNING in T.java (at line 3)
	private static class Deep { public Deep() {} }
	                     ^^^^
The type A.Gen.Deep is never used locally
----------
3. WARNING in T.java (at line 3)
	private static class Deep { public Deep() {} }
	                                   ^^^^^^
The constructor A.Gen.Deep() is never used locally
----------
4. WARNING in T.java (at line 4)
	public Gen() {}
	       ^^^^^
The constructor A.Gen<U>() is never used locally
----------
5. ERROR in T.java (at line 7)
	class B { Object f = new A.Gen<String>.Deep(); }
	                         ^^^^^
The type A.Gen is not visible
----------
5 problems (1 error, 4 warnings)
"#
    );
}

#[test]
fn inaccessible_member_type_lambda_body_errors_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A {\n    private class Inner { Inner(Runnable r) {} }\n    private static class Static { Static(Runnable r) {} }\n}\nclass B {\n    Object q = new A().new Inner(() -> { int y = undefined; });\n    Object qa = new A().new Inner(() -> { int y = undefined; }) {};\n    Object u = new A.Static(() -> { int y = undefined; });\n    Object ua = new A.Static(() -> { int y = undefined; }) {};\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 3)
	private static class Static { Static(Runnable r) {} }
	                     ^^^^^^
The type A.Static is never used locally
----------
2. ERROR in T.java (at line 6)
	Object q = new A().new Inner(() -> { int y = undefined; });
	                       ^^^^^
The type A.Inner is not visible
----------
3. ERROR in T.java (at line 6)
	Object q = new A().new Inner(() -> { int y = undefined; });
	                                             ^^^^^^^^^
undefined cannot be resolved to a variable
----------
4. ERROR in T.java (at line 7)
	Object qa = new A().new Inner(() -> { int y = undefined; }) {};
	                        ^^^^^
The type A.Inner is not visible
----------
5. ERROR in T.java (at line 7)
	Object qa = new A().new Inner(() -> { int y = undefined; }) {};
	                                              ^^^^^^^^^
undefined cannot be resolved to a variable
----------
6. ERROR in T.java (at line 8)
	Object u = new A.Static(() -> { int y = undefined; });
	               ^^^^^^^^
The type A.Static is not visible
----------
7. ERROR in T.java (at line 8)
	Object u = new A.Static(() -> { int y = undefined; });
	                                        ^^^^^^^^^
undefined cannot be resolved to a variable
----------
8. ERROR in T.java (at line 9)
	Object ua = new A.Static(() -> { int y = undefined; }) {};
	                ^^^^^^^^
The type A.Static is not visible
----------
9. ERROR in T.java (at line 9)
	Object ua = new A.Static(() -> { int y = undefined; }) {};
	                                         ^^^^^^^^^
undefined cannot be resolved to a variable
----------
9 problems (8 errors, 1 warning)
"#
    );
}

#[test]
fn inaccessible_member_type_nonfunctional_lambda_targets_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A {\n    private class Inner { Inner(Object r) {} }\n    private static class Static { Static(Object r) {} }\n}\nclass B {\n    Object q = new A().new Inner(() -> 1);\n    Object qa = new A().new Inner(() -> 1) {};\n    Object u = new A.Static(() -> 1);\n    Object ua = new A.Static(() -> 1) {};\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 2)
	private class Inner { Inner(Object r) {} }
	                      ^^^^^^^^^^^^^^^
The constructor A.Inner(Object) is never used locally
----------
2. WARNING in T.java (at line 3)
	private static class Static { Static(Object r) {} }
	                     ^^^^^^
The type A.Static is never used locally
----------
3. WARNING in T.java (at line 3)
	private static class Static { Static(Object r) {} }
	                              ^^^^^^^^^^^^^^^^
The constructor A.Static(Object) is never used locally
----------
4. ERROR in T.java (at line 6)
	Object q = new A().new Inner(() -> 1);
	                       ^^^^^
The type A.Inner is not visible
----------
5. ERROR in T.java (at line 6)
	Object q = new A().new Inner(() -> 1);
	                             ^^^^^^^
The target type of this expression must be a functional interface
----------
6. ERROR in T.java (at line 7)
	Object qa = new A().new Inner(() -> 1) {};
	                        ^^^^^
The type A.Inner is not visible
----------
7. ERROR in T.java (at line 7)
	Object qa = new A().new Inner(() -> 1) {};
	                              ^^^^^^^
The target type of this expression must be a functional interface
----------
8. ERROR in T.java (at line 8)
	Object u = new A.Static(() -> 1);
	               ^^^^^^^^
The type A.Static is not visible
----------
9. ERROR in T.java (at line 8)
	Object u = new A.Static(() -> 1);
	                        ^^^^^^^
The target type of this expression must be a functional interface
----------
10. ERROR in T.java (at line 9)
	Object ua = new A.Static(() -> 1) {};
	                ^^^^^^^^
The type A.Static is not visible
----------
11. ERROR in T.java (at line 9)
	Object ua = new A.Static(() -> 1) {};
	                         ^^^^^^^
The target type of this expression must be a functional interface
----------
11 problems (8 errors, 3 warnings)
"#
    );
}

#[test]
fn inaccessible_member_type_void_lambda_returns_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A {\n    private class Inner { Inner(Runnable r) {} }\n    private static class Static { Static(Runnable r) {} }\n}\nclass B {\n    Object q = new A().new Inner(() -> 1);\n    Object qa = new A().new Inner(() -> 1) {};\n    Object u = new A.Static(() -> 1);\n    Object ua = new A.Static(() -> 1) {};\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 2)
	private class Inner { Inner(Runnable r) {} }
	                      ^^^^^^^^^^^^^^^^^
The constructor A.Inner(Runnable) is never used locally
----------
2. WARNING in T.java (at line 3)
	private static class Static { Static(Runnable r) {} }
	                     ^^^^^^
The type A.Static is never used locally
----------
3. WARNING in T.java (at line 3)
	private static class Static { Static(Runnable r) {} }
	                              ^^^^^^^^^^^^^^^^^^
The constructor A.Static(Runnable) is never used locally
----------
4. ERROR in T.java (at line 6)
	Object q = new A().new Inner(() -> 1);
	                       ^^^^^
The type A.Inner is not visible
----------
5. ERROR in T.java (at line 6)
	Object q = new A().new Inner(() -> 1);
	                                   ^
Void methods cannot return a value
----------
6. ERROR in T.java (at line 7)
	Object qa = new A().new Inner(() -> 1) {};
	                        ^^^^^
The type A.Inner is not visible
----------
7. ERROR in T.java (at line 7)
	Object qa = new A().new Inner(() -> 1) {};
	                                    ^
Void methods cannot return a value
----------
8. ERROR in T.java (at line 8)
	Object u = new A.Static(() -> 1);
	               ^^^^^^^^
The type A.Static is not visible
----------
9. ERROR in T.java (at line 8)
	Object u = new A.Static(() -> 1);
	                              ^
Void methods cannot return a value
----------
10. ERROR in T.java (at line 9)
	Object ua = new A.Static(() -> 1) {};
	                ^^^^^^^^
The type A.Static is not visible
----------
11. ERROR in T.java (at line 9)
	Object ua = new A.Static(() -> 1) {};
	                               ^
Void methods cannot return a value
----------
11 problems (8 errors, 3 warnings)
"#
    );
}

#[test]
fn inaccessible_member_type_array_and_type_variable_receivers_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A { private static class Hidden { int x; void m() {} } }\nclass B { int f(A.Hidden[] a) { return a.length; } }\nclass C<T extends A.Hidden> { int g(T t) { return t.x; } void h(T t) { t.m(); } }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 1)
	class A { private static class Hidden { int x; void m() {} } }
	                               ^^^^^^
The type A.Hidden is never used locally
----------
2. ERROR in T.java (at line 2)
	class B { int f(A.Hidden[] a) { return a.length; } }
	                ^^^^^^^^
The type A.Hidden is not visible
----------
3. ERROR in T.java (at line 2)
	class B { int f(A.Hidden[] a) { return a.length; } }
	                                       ^
The type A.Hidden is not visible
----------
4. ERROR in T.java (at line 3)
	class C<T extends A.Hidden> { int g(T t) { return t.x; } void h(T t) { t.m(); } }
	                  ^^^^^^^^
The type A.Hidden is not visible
----------
4 problems (3 errors, 1 warning)
"#
    );
}

#[test]
fn inaccessible_member_type_abstract_and_interface_instantiation_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A {\n    private static abstract class Abs { public Abs() {} }\n    private interface I {}\n    static abstract class PubAbs { PubAbs() {} }\n    static interface PubI {}\n}\nclass B {\n    Object a = new A.Abs();\n    Object b = new A.I();\n    Object c = new A.PubAbs();\n    Object d = new A.PubI();\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 2)
	private static abstract class Abs { public Abs() {} }
	                              ^^^
The type A.Abs is never used locally
----------
2. WARNING in T.java (at line 2)
	private static abstract class Abs { public Abs() {} }
	                                           ^^^^^
The constructor A.Abs() is never used locally
----------
3. WARNING in T.java (at line 3)
	private interface I {}
	                  ^
The type A.I is never used locally
----------
4. ERROR in T.java (at line 8)
	Object a = new A.Abs();
	               ^^^^^
The type A.Abs is not visible
----------
5. ERROR in T.java (at line 8)
	Object a = new A.Abs();
	               ^^^^^
Cannot instantiate the type A.Abs
----------
6. ERROR in T.java (at line 9)
	Object b = new A.I();
	               ^^^
The type A.I is not visible
----------
7. ERROR in T.java (at line 9)
	Object b = new A.I();
	               ^^^
Cannot instantiate the type A.I
----------
8. ERROR in T.java (at line 10)
	Object c = new A.PubAbs();
	               ^^^^^^^^
Cannot instantiate the type A.PubAbs
----------
9. ERROR in T.java (at line 11)
	Object d = new A.PubI();
	               ^^^^^^
Cannot instantiate the type A.PubI
----------
9 problems (6 errors, 3 warnings)
"#
    );
}

#[test]
fn inaccessible_member_type_cast_warnings_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A { private static class G<T> {} }\nclass B {\n    Object f(Object o) { return (A.G<String>) o; }\n    Object g(Object o) { return (A.G<String,Integer>) o; }\n    Object raw(Object o) { return (A.G) o; }\n    <T> T id(T t) { return t; }\n    Object h() { return this.<A.G<String,Integer>>id(null); }\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 1)
	class A { private static class G<T> {} }
	                               ^
The type A.G<T> is never used locally
----------
2. ERROR in T.java (at line 3)
	Object f(Object o) { return (A.G<String>) o; }
	                             ^^^
The type A.G is not visible
----------
3. ERROR in T.java (at line 4)
	Object g(Object o) { return (A.G<String,Integer>) o; }
	                             ^^^
The type A.G is not visible
----------
4. ERROR in T.java (at line 5)
	Object raw(Object o) { return (A.G) o; }
	                               ^^^
The type A.G is not visible
----------
5. WARNING in T.java (at line 5)
	Object raw(Object o) { return (A.G) o; }
	                               ^^^
A.G is a raw type. References to generic type A.G<T> should be parameterized
----------
6. ERROR in T.java (at line 7)
	Object h() { return this.<A.G<String,Integer>>id(null); }
	                          ^^^
The type A.G is not visible
----------
6 problems (4 errors, 2 warnings)
"#
    );
}

#[test]
fn inaccessible_member_type_cast_receiver_accesses_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A { private static class G<T> { int x; void m() {} } }\nclass B {\n    int f(Object o) { return ((A.G<String>) o).x; }\n    void g(Object o) { ((A.G<String>) o).m(); }\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 1)
	class A { private static class G<T> { int x; void m() {} } }
	                               ^
The type A.G<T> is never used locally
----------
2. WARNING in T.java (at line 1)
	class A { private static class G<T> { int x; void m() {} } }
	                                          ^
The value of the field A.G<T>.x is not used
----------
3. WARNING in T.java (at line 1)
	class A { private static class G<T> { int x; void m() {} } }
	                                                  ^^^
The method m() from the type A.G<T> is never used locally
----------
4. ERROR in T.java (at line 3)
	int f(Object o) { return ((A.G<String>) o).x; }
	                           ^^^
The type A.G is not visible
----------
5. ERROR in T.java (at line 4)
	void g(Object o) { ((A.G<String>) o).m(); }
	                     ^^^
The type A.G is not visible
----------
5 problems (2 errors, 3 warnings)
"#
    );
}

#[test]
fn inaccessible_member_type_parameterized_diagnostics_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A1 { private static class G<T> {} }\nclass B1 { boolean f(Object o) { return o instanceof A1.G<String>; } }\nclass A2 { private static class G<T> {} }\nclass B2 { boolean f(Object o) { return o instanceof A2.G<String,Integer> g; } }\nclass A3 { private static class G<T> extends Exception {} }\nclass B3 { void m() throws A3.G<String> {} }\nclass A4 { private static class G<T> extends Exception {} }\nclass B4 { void m() { try {} catch (A4.G<String> e) {} } }\nclass A5 { private static class H {} private static class G<T> {} }\nclass B5 { Object a = new A5.H[1]; Object b = new A5.H<String>[1]; Object c = new A5.G<String>[1]; Object d = new A5.G<String,Integer>[1]; }\nclass A6 { private static class G<T> { G() {} } }\nclass B6 { Object a = A6.G<String>::new; Object b = A6.G<String,Integer>::toString; }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 1)
	class A1 { private static class G<T> {} }
	                                ^
The type A1.G<T> is never used locally
----------
2. ERROR in T.java (at line 2)
	class B1 { boolean f(Object o) { return o instanceof A1.G<String>; } }
	                                                     ^^^^
The type A1.G is not visible
----------
3. WARNING in T.java (at line 3)
	class A2 { private static class G<T> {} }
	                                ^
The type A2.G<T> is never used locally
----------
4. ERROR in T.java (at line 4)
	class B2 { boolean f(Object o) { return o instanceof A2.G<String,Integer> g; } }
	                                                     ^^^^
The type A2.G is not visible
----------
5. WARNING in T.java (at line 5)
	class A3 { private static class G<T> extends Exception {} }
	                                ^
The serializable class G does not declare a static final serialVersionUID field of type long
----------
6. ERROR in T.java (at line 5)
	class A3 { private static class G<T> extends Exception {} }
	                                             ^^^^^^^^^
The generic class A3.G<T> may not subclass java.lang.Throwable
----------
7. ERROR in T.java (at line 6)
	class B3 { void m() throws A3.G<String> {} }
	                           ^^^^
The type A3.G is not visible
----------
8. WARNING in T.java (at line 7)
	class A4 { private static class G<T> extends Exception {} }
	                                ^
The serializable class G does not declare a static final serialVersionUID field of type long
----------
9. ERROR in T.java (at line 7)
	class A4 { private static class G<T> extends Exception {} }
	                                             ^^^^^^^^^
The generic class A4.G<T> may not subclass java.lang.Throwable
----------
10. ERROR in T.java (at line 8)
	class B4 { void m() { try {} catch (A4.G<String> e) {} } }
	                                    ^^^^
The type A4.G is not visible
----------
11. WARNING in T.java (at line 9)
	class A5 { private static class H {} private static class G<T> {} }
	                                ^
The type A5.H is never used locally
----------
12. WARNING in T.java (at line 9)
	class A5 { private static class H {} private static class G<T> {} }
	                                                          ^
The type A5.G<T> is never used locally
----------
13. ERROR in T.java (at line 10)
	class B5 { Object a = new A5.H[1]; Object b = new A5.H<String>[1]; Object c = new A5.G<String>[1]; Object d = new A5.G<String,Integer>[1]; }
	                          ^^^^
The type A5.H is not visible
----------
14. ERROR in T.java (at line 10)
	class B5 { Object a = new A5.H[1]; Object b = new A5.H<String>[1]; Object c = new A5.G<String>[1]; Object d = new A5.G<String,Integer>[1]; }
	                                                  ^^^^
The type A5.H is not visible
----------
15. ERROR in T.java (at line 10)
	class B5 { Object a = new A5.H[1]; Object b = new A5.H<String>[1]; Object c = new A5.G<String>[1]; Object d = new A5.G<String,Integer>[1]; }
	                                                                                  ^^^^
The type A5.G is not visible
----------
16. ERROR in T.java (at line 10)
	class B5 { Object a = new A5.H[1]; Object b = new A5.H<String>[1]; Object c = new A5.G<String>[1]; Object d = new A5.G<String,Integer>[1]; }
	                                                                                                                  ^^^^
The type A5.G is not visible
----------
17. WARNING in T.java (at line 11)
	class A6 { private static class G<T> { G() {} } }
	                                ^
The type A6.G<T> is never used locally
----------
18. WARNING in T.java (at line 11)
	class A6 { private static class G<T> { G() {} } }
	                                       ^^^
The constructor A6.G<T>() is never used locally
----------
19. ERROR in T.java (at line 12)
	class B6 { Object a = A6.G<String>::new; Object b = A6.G<String,Integer>::toString; }
	                      ^^^^
The type A6.G is not visible
----------
20. ERROR in T.java (at line 12)
	class B6 { Object a = A6.G<String>::new; Object b = A6.G<String,Integer>::toString; }
	                                                    ^^^^
The type A6.G is not visible
----------
20 problems (12 errors, 8 warnings)
"#
    );
}

#[test]
fn inaccessible_member_type_non_generic_cast_receiver_access_reads_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A { private static class H { int x; } }\nclass B { int f(Object o) { return ((A.H) o).x; } }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 1)
	class A { private static class H { int x; } }
	                               ^
The type A.H is never used locally
----------
2. WARNING in T.java (at line 1)
	class A { private static class H { int x; } }
	                                       ^
The value of the field A.H.x is not used
----------
3. ERROR in T.java (at line 2)
	class B { int f(Object o) { return ((A.H) o).x; } }
	                                   ^^^^^^^^^
The type A.H is not visible
----------
4. ERROR in T.java (at line 2)
	class B { int f(Object o) { return ((A.H) o).x; } }
	                                     ^^^
The type A.H is not visible
----------
4 problems (2 errors, 2 warnings)
"#
    );
}

#[test]
fn inaccessible_member_type_constructor_argument_errors_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A1 { private class H { H(Runnable r, int x) {} } }\nclass B1 { Object o = new A1().new H(() -> { int y = undefined; }); }\nclass A2 { private class H { H(Runnable r) {} } }\nclass B2 { Object o = new A2().new H(() -> { int y = undefined; }, 1); }\nclass A3 { private class H { H(String s, Runnable r) {} } }\nclass B3 { Object o = new A3().new H(1, () -> { int y = undefined; }); }\nclass A4 { private static class H { H(String s, Runnable r) {} } }\nclass B4 { Object o = new A4.H(1, () -> { int y = undefined; }); }\nclass A5 { private class H { H(Runnable r, int i) {} } }\nclass B5 { Object o = new A5().new H(true ? () -> { int y = undefined; } : () -> {}); }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 1)
	class A1 { private class H { H(Runnable r, int x) {} } }
	                             ^^^^^^^^^^^^^^^^^^^^
The constructor A1.H(Runnable, int) is never used locally
----------
2. ERROR in T.java (at line 2)
	class B1 { Object o = new A1().new H(() -> { int y = undefined; }); }
	                                   ^
The type A1.H is not visible
----------
3. ERROR in T.java (at line 2)
	class B1 { Object o = new A1().new H(() -> { int y = undefined; }); }
	                                                     ^^^^^^^^^
undefined cannot be resolved to a variable
----------
4. WARNING in T.java (at line 3)
	class A2 { private class H { H(Runnable r) {} } }
	                             ^^^^^^^^^^^^^
The constructor A2.H(Runnable) is never used locally
----------
5. ERROR in T.java (at line 4)
	class B2 { Object o = new A2().new H(() -> { int y = undefined; }, 1); }
	                                   ^
The type A2.H is not visible
----------
6. ERROR in T.java (at line 4)
	class B2 { Object o = new A2().new H(() -> { int y = undefined; }, 1); }
	                                                     ^^^^^^^^^
undefined cannot be resolved to a variable
----------
7. WARNING in T.java (at line 5)
	class A3 { private class H { H(String s, Runnable r) {} } }
	                             ^^^^^^^^^^^^^^^^^^^^^^^
The constructor A3.H(String, Runnable) is never used locally
----------
8. ERROR in T.java (at line 6)
	class B3 { Object o = new A3().new H(1, () -> { int y = undefined; }); }
	                                   ^
The type A3.H is not visible
----------
9. ERROR in T.java (at line 6)
	class B3 { Object o = new A3().new H(1, () -> { int y = undefined; }); }
	                                                        ^^^^^^^^^
undefined cannot be resolved to a variable
----------
10. WARNING in T.java (at line 7)
	class A4 { private static class H { H(String s, Runnable r) {} } }
	                                ^
The type A4.H is never used locally
----------
11. WARNING in T.java (at line 7)
	class A4 { private static class H { H(String s, Runnable r) {} } }
	                                    ^^^^^^^^^^^^^^^^^^^^^^^
The constructor A4.H(String, Runnable) is never used locally
----------
12. ERROR in T.java (at line 8)
	class B4 { Object o = new A4.H(1, () -> { int y = undefined; }); }
	                          ^^^^
The type A4.H is not visible
----------
13. ERROR in T.java (at line 8)
	class B4 { Object o = new A4.H(1, () -> { int y = undefined; }); }
	                                                  ^^^^^^^^^
undefined cannot be resolved to a variable
----------
14. WARNING in T.java (at line 9)
	class A5 { private class H { H(Runnable r, int i) {} } }
	                             ^^^^^^^^^^^^^^^^^^^^
The constructor A5.H(Runnable, int) is never used locally
----------
15. ERROR in T.java (at line 10)
	class B5 { Object o = new A5().new H(true ? () -> { int y = undefined; } : () -> {}); }
	                                   ^
The type A5.H is not visible
----------
16. ERROR in T.java (at line 10)
	class B5 { Object o = new A5().new H(true ? () -> { int y = undefined; } : () -> {}); }
	                                                            ^^^^^^^^^
undefined cannot be resolved to a variable
----------
16 problems (10 errors, 6 warnings)
"#
    );
}

#[test]
fn inaccessible_member_type_lambda_return_spans_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A { private class H { H(Runnable r) {} } }\nclass B {\n    Object a = new A().new H(() -> { return 1; });\n    Object b = new A().new H(() -> { return undefined; });\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 1)
	class A { private class H { H(Runnable r) {} } }
	                            ^^^^^^^^^^^^^
The constructor A.H(Runnable) is never used locally
----------
2. ERROR in T.java (at line 3)
	Object a = new A().new H(() -> { return 1; });
	                       ^
The type A.H is not visible
----------
3. ERROR in T.java (at line 3)
	Object a = new A().new H(() -> { return 1; });
	                                 ^^^^^^^^^
Void methods cannot return a value
----------
4. ERROR in T.java (at line 4)
	Object b = new A().new H(() -> { return undefined; });
	                       ^
The type A.H is not visible
----------
5. ERROR in T.java (at line 4)
	Object b = new A().new H(() -> { return undefined; });
	                                        ^^^^^^^^^
undefined cannot be resolved to a variable
----------
5 problems (4 errors, 1 warning)
"#
    );
}

#[test]
fn lambda_void_return_spans_read_like_javac_in_javac_modes() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(
        work.path().join("T.java"),
        "class T { Runnable r = () -> { return 1; }; Runnable s = () -> { return \"x\"; }; }\n",
    )
    .unwrap();
    for (mode, expected) in [
        (
            "--mode=javac",
            "T.java:1: error: incompatible types: bad return type in lambda expression\nclass T { Runnable r = () -> { return 1; }; Runnable s = () -> { return \"x\"; }; }\n                                      ^\n    unexpected return value\nT.java:1: error: incompatible types: bad return type in lambda expression\nclass T { Runnable r = () -> { return 1; }; Runnable s = () -> { return \"x\"; }; }\n                                                                        ^\n    unexpected return value\n2 errors\n",
        ),
        (
            "--mode=merapi",
            "T.java:1: error: mismatched types: bad return type in lambda expression\nclass T { Runnable r = () -> { return 1; }; Runnable s = () -> { return \"x\"; }; }\n                                      ^\n    unexpected return value\nT.java:1: error: mismatched types: bad return type in lambda expression\nclass T { Runnable r = () -> { return 1; }; Runnable s = () -> { return \"x\"; }; }\n                                                                        ^\n    unexpected return value\n2 errors\n",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .env("CLASSPATH", ".")
            .args([mode, "--release", "21", "-d", "none", "T.java"])
            .output()
            .unwrap();
        let text = decode(&output.stdout) + &decode(&output.stderr);
        assert_eq!(text, expected, "{mode}");
    }
}

#[test]
fn inaccessible_member_type_method_references_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "import java.util.function.Function;\nimport java.util.function.Supplier;\nclass A1 { private static class G<T> { G() {} } }\nclass B1 { Supplier<Object> s = A1.G<String>::new; }\nclass A2 { private static class G<T> { G() {} } }\nclass B2 { Supplier<Object> s = A2.G<String>::bad; }\nclass A3 { private static class G<T> { G(int x) {} } }\nclass B3 { Function<Object,Object> f = A3.G<String>::new; }\nclass A4 { private static class G<T> { static int x; } }\nclass B4 { Supplier<Object> s = A4.G<String>::missing; }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 3)
	class A1 { private static class G<T> { G() {} } }
	                                ^
The type A1.G<T> is never used locally
----------
2. WARNING in T.java (at line 3)
	class A1 { private static class G<T> { G() {} } }
	                                       ^^^
The constructor A1.G<T>() is never used locally
----------
3. ERROR in T.java (at line 4)
	class B1 { Supplier<Object> s = A1.G<String>::new; }
	                                ^^^^
The type A1.G is not visible
----------
4. WARNING in T.java (at line 5)
	class A2 { private static class G<T> { G() {} } }
	                                ^
The type A2.G<T> is never used locally
----------
5. WARNING in T.java (at line 5)
	class A2 { private static class G<T> { G() {} } }
	                                       ^^^
The constructor A2.G<T>() is never used locally
----------
6. ERROR in T.java (at line 6)
	class B2 { Supplier<Object> s = A2.G<String>::bad; }
	                                ^^^^
The type A2.G is not visible
----------
7. WARNING in T.java (at line 7)
	class A3 { private static class G<T> { G(int x) {} } }
	                                ^
The type A3.G<T> is never used locally
----------
8. WARNING in T.java (at line 7)
	class A3 { private static class G<T> { G(int x) {} } }
	                                       ^^^^^^^^
The constructor A3.G<T>(int) is never used locally
----------
9. ERROR in T.java (at line 8)
	class B3 { Function<Object,Object> f = A3.G<String>::new; }
	                                       ^^^^
The type A3.G is not visible
----------
10. WARNING in T.java (at line 9)
	class A4 { private static class G<T> { static int x; } }
	                                ^
The type A4.G<T> is never used locally
----------
11. WARNING in T.java (at line 9)
	class A4 { private static class G<T> { static int x; } }
	                                                  ^
The value of the field A4.G<T>.x is not used
----------
12. ERROR in T.java (at line 10)
	class B4 { Supplier<Object> s = A4.G<String>::missing; }
	                                ^^^^
The type A4.G is not visible
----------
12 problems (4 errors, 8 warnings)
"#
    );
}

#[test]
fn inaccessible_member_type_throws_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A1 { private static class H {} }\nclass B1 { void m() throws A1.H {} }\nclass A2 { private static class NotEx {} private static class G<T> {} }\nclass B2 { void m() throws A2.NotEx {} void n() throws A2.G<String> {} }\n@SuppressWarnings(\"rawtypes\")\nclass A3 { private static class G<T> {} }\n@SuppressWarnings(\"rawtypes\")\nclass B3 { void m() throws A3.G {} }\nclass A4 { private static class G<T> extends Exception {} }\nclass B4 { void m() throws A4.G<String> {} }\n@SuppressWarnings(\"rawtypes\")\nclass A5 { private static class G<T> extends Exception {} }\n@SuppressWarnings(\"rawtypes\")\nclass B5 { void m() throws A5.G {} }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 1)
	class A1 { private static class H {} }
	                                ^
The type A1.H is never used locally
----------
2. ERROR in T.java (at line 2)
	class B1 { void m() throws A1.H {} }
	                           ^^^^
The type A1.H is not visible
----------
3. ERROR in T.java (at line 2)
	class B1 { void m() throws A1.H {} }
	                           ^^^^
No exception of type A1.H can be thrown; an exception type must be a subclass of Throwable
----------
4. WARNING in T.java (at line 3)
	class A2 { private static class NotEx {} private static class G<T> {} }
	                                ^^^^^
The type A2.NotEx is never used locally
----------
5. WARNING in T.java (at line 3)
	class A2 { private static class NotEx {} private static class G<T> {} }
	                                                              ^
The type A2.G<T> is never used locally
----------
6. ERROR in T.java (at line 4)
	class B2 { void m() throws A2.NotEx {} void n() throws A2.G<String> {} }
	                           ^^^^^^^^
The type A2.NotEx is not visible
----------
7. ERROR in T.java (at line 4)
	class B2 { void m() throws A2.NotEx {} void n() throws A2.G<String> {} }
	                           ^^^^^^^^
No exception of type A2.NotEx can be thrown; an exception type must be a subclass of Throwable
----------
8. ERROR in T.java (at line 4)
	class B2 { void m() throws A2.NotEx {} void n() throws A2.G<String> {} }
	                                                       ^^^^
The type A2.G is not visible
----------
9. WARNING in T.java (at line 6)
	class A3 { private static class G<T> {} }
	                                ^
The type A3.G<T> is never used locally
----------
10. ERROR in T.java (at line 8)
	class B3 { void m() throws A3.G {} }
	                           ^^^^
The type A3.G is not visible
----------
11. ERROR in T.java (at line 8)
	class B3 { void m() throws A3.G {} }
	                           ^^^^
No exception of type A3.G can be thrown; an exception type must be a subclass of Throwable
----------
12. WARNING in T.java (at line 9)
	class A4 { private static class G<T> extends Exception {} }
	                                ^
The serializable class G does not declare a static final serialVersionUID field of type long
----------
13. ERROR in T.java (at line 9)
	class A4 { private static class G<T> extends Exception {} }
	                                             ^^^^^^^^^
The generic class A4.G<T> may not subclass java.lang.Throwable
----------
14. ERROR in T.java (at line 10)
	class B4 { void m() throws A4.G<String> {} }
	                           ^^^^
The type A4.G is not visible
----------
15. WARNING in T.java (at line 12)
	class A5 { private static class G<T> extends Exception {} }
	                                ^
The serializable class G does not declare a static final serialVersionUID field of type long
----------
16. ERROR in T.java (at line 12)
	class A5 { private static class G<T> extends Exception {} }
	                                             ^^^^^^^^^
The generic class A5.G<T> may not subclass java.lang.Throwable
----------
17. ERROR in T.java (at line 14)
	class B5 { void m() throws A5.G {} }
	                           ^^^^
The type A5.G is not visible
----------
17 problems (11 errors, 6 warnings)
"#
    );
}

#[test]
fn type_variable_with_inaccessible_member_bound_throws_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[(
            "T.java",
            "class A1 { private static class G<T> extends Exception {} }\nclass B1<T extends A1.G<String>> { void m() throws T {} }\nclass A2 { private static class H extends Exception {} }\nclass B2<T extends A2.H> { void m() throws T {} }\n@SuppressWarnings(\"rawtypes\")\nclass A3 { private static class G<T> extends Exception {} }\n@SuppressWarnings(\"rawtypes\")\nclass B3<T extends A3.G> { void m() throws T {} }\nclass A4 { private static class H {} }\nclass B4<T extends A4.H> { void m() throws T {} }\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. WARNING in T.java (at line 1)
	class A1 { private static class G<T> extends Exception {} }
	                                ^
The serializable class G does not declare a static final serialVersionUID field of type long
----------
2. ERROR in T.java (at line 1)
	class A1 { private static class G<T> extends Exception {} }
	                                             ^^^^^^^^^
The generic class A1.G<T> may not subclass java.lang.Throwable
----------
3. ERROR in T.java (at line 2)
	class B1<T extends A1.G<String>> { void m() throws T {} }
	                   ^^^^
The type A1.G is not visible
----------
4. ERROR in T.java (at line 2)
	class B1<T extends A1.G<String>> { void m() throws T {} }
	                                                   ^
No exception of type T can be thrown; an exception type must be a subclass of Throwable
----------
5. WARNING in T.java (at line 3)
	class A2 { private static class H extends Exception {} }
	                                ^
The serializable class H does not declare a static final serialVersionUID field of type long
----------
6. WARNING in T.java (at line 3)
	class A2 { private static class H extends Exception {} }
	                                ^
The type A2.H is never used locally
----------
7. ERROR in T.java (at line 4)
	class B2<T extends A2.H> { void m() throws T {} }
	                   ^^^^
The type A2.H is not visible
----------
8. WARNING in T.java (at line 6)
	class A3 { private static class G<T> extends Exception {} }
	                                ^
The serializable class G does not declare a static final serialVersionUID field of type long
----------
9. ERROR in T.java (at line 6)
	class A3 { private static class G<T> extends Exception {} }
	                                             ^^^^^^^^^
The generic class A3.G<T> may not subclass java.lang.Throwable
----------
10. ERROR in T.java (at line 8)
	class B3<T extends A3.G> { void m() throws T {} }
	                   ^^^^
The type A3.G is not visible
----------
11. WARNING in T.java (at line 9)
	class A4 { private static class H {} }
	                                ^
The type A4.H is never used locally
----------
12. ERROR in T.java (at line 10)
	class B4<T extends A4.H> { void m() throws T {} }
	                   ^^^^
The type A4.H is not visible
----------
13. ERROR in T.java (at line 10)
	class B4<T extends A4.H> { void m() throws T {} }
	                                           ^
No exception of type T can be thrown; an exception type must be a subclass of Throwable
----------
13 problems (8 errors, 5 warnings)
"#
    );
}

#[test]
fn interface_method_modifiers_are_checked_like_ecj() {
    ecj_exact(
        r#"interface T {
	native void foo3() {}
	default native void foo4() {}
	static default void foo5() {}
	synchronized void f() {}
	private default void g() {}
	public protected void h();
	abstract default void k() {}
	void varargs(String... s);
}
"#,
        r#"----------
1. ERROR in T.java (at line 2)
	native void foo3() {}
	            ^^^^^^
Abstract methods do not specify a body
----------
2. ERROR in T.java (at line 2)
	native void foo3() {}
	            ^^^^^^
Illegal modifier for the interface method foo3; only public, private, abstract, default, static and strictfp are permitted
----------
3. ERROR in T.java (at line 3)
	default native void foo4() {}
	                    ^^^^^^
Illegal modifier for the interface method foo4; only public, private, abstract, default, static and strictfp are permitted
----------
4. ERROR in T.java (at line 4)
	static default void foo5() {}
	                    ^^^^^^
Illegal combination of modifiers for the interface method foo5; only one of abstract, default, or static permitted
----------
5. ERROR in T.java (at line 5)
	synchronized void f() {}
	                  ^^^
Abstract methods do not specify a body
----------
6. ERROR in T.java (at line 5)
	synchronized void f() {}
	                  ^^^
Illegal modifier for the interface method f; only public, private, abstract, default, static and strictfp are permitted
----------
7. ERROR in T.java (at line 6)
	private default void g() {}
	                     ^^^
Illegal combination of modifiers for the private interface method g; additionally only one of static and strictfp is permitted
----------
8. ERROR in T.java (at line 7)
	public protected void h();
	                      ^^^
Illegal modifier for the interface method h; only public, private, abstract, default, static and strictfp are permitted
----------
9. ERROR in T.java (at line 8)
	abstract default void k() {}
	                      ^^^
Illegal combination of modifiers for the interface method k; only one of abstract, default, or static permitted
----------
9 problems (9 errors)
"#,
    );
}

#[test]
fn undefined_constructors_show_the_created_type_like_ecj() {
    ecj_exact(
        r#"import java.util.*;
class T<E> {
	T(E e) {}
	T(E e, int i) {}
	static class S<F> {
		S(F f) {}
	}
	void m(List<? extends Number> l) {
		new T<String>(1);
		new T<String>(new String[0], new ArrayList<String>());
		new S<Integer>("");
		new S<Integer>(l.get(0), 1);
	}
}
"#,
        r#"----------
1. ERROR in T.java (at line 9)
	new T<String>(1);
	^^^^^^^^^^^^^^^^
The constructor T<String>(int) is undefined
----------
2. ERROR in T.java (at line 10)
	new T<String>(new String[0], new ArrayList<String>());
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
The constructor T<String>(String[], ArrayList<String>) is undefined
----------
3. ERROR in T.java (at line 11)
	new S<Integer>("");
	^^^^^^^^^^^^^^^^^^
The constructor T.S<Integer>(String) is undefined
----------
4. ERROR in T.java (at line 12)
	new S<Integer>(l.get(0), 1);
	^^^^^^^^^^^^^^^^^^^^^^^^^^^
The constructor T.S<Integer>(capture#1-of ? extends Number, int) is undefined
----------
4 problems (4 errors)
"#,
    );
}

#[test]
fn unchecked_conversions_show_captures_like_ecj() {
    ecj_exact(
        r#"import java.util.*;
class T {
	<U extends Class> void bar2(List<? extends U> let) {
		Class<Object> c = let.get(0);
	}
	void bar3(List<? extends Class> lec) {
		Class<Object> c = lec.get(0);
	}
}
"#,
        r#"----------
1. WARNING in T.java (at line 3)
	<U extends Class> void bar2(List<? extends U> let) {
	           ^^^^^
Class is a raw type. References to generic type Class<T> should be parameterized
----------
2. WARNING in T.java (at line 3)
	<U extends Class> void bar2(List<? extends U> let) {
	           ^^^^^
The type parameter U should not be bounded by the final type Class. Final types cannot be further extended
----------
3. WARNING in T.java (at line 4)
	Class<Object> c = let.get(0);
	              ^
The value of the local variable c is not used
----------
4. WARNING in T.java (at line 4)
	Class<Object> c = let.get(0);
	                  ^^^^^^^^^^
Type safety: The expression of type capture#1-of ? extends U needs unchecked conversion to conform to Class<Object>
----------
5. WARNING in T.java (at line 6)
	void bar3(List<? extends Class> lec) {
	                         ^^^^^
Class is a raw type. References to generic type Class<T> should be parameterized
----------
6. WARNING in T.java (at line 7)
	Class<Object> c = lec.get(0);
	              ^
The value of the local variable c is not used
----------
7. WARNING in T.java (at line 7)
	Class<Object> c = lec.get(0);
	                  ^^^^^^^^^^
Type safety: The expression of type capture#2-of ? extends Class needs unchecked conversion to conform to Class<Object>
----------
7 problems (7 warnings)
"#,
    );
}

#[test]
fn canonical_constructors_less_visible_than_the_record_read_like_ecj() {
    ecj_exact(
        r#"public record T() {
	protected T() {}
	record P(int x) {
		private P {}
	}
}
"#,
        r#"----------
1. ERROR in T.java (at line 2)
	protected T() {}
	          ^^^
Cannot reduce the visibility of a canonical constructor T from that of the record
----------
2. ERROR in T.java (at line 4)
	private P {}
	        ^
Cannot reduce the visibility of a canonical constructor P from that of the record
----------
2 problems (2 errors)
"#,
    );
}

#[test]
fn constructor_calls_in_canonical_constructors_read_like_ecj() {
    ecj_exact(
        r#"record T(int x) {
	T(int x) {
		this(x, 0);
	}
	T(int x, int y) {
		this(x + y);
	}
	record C(int a) {
		C {
			super();
		}
	}
	record D(String s) {
		public D(String s) {
			super();
			this.s = s;
		}
	}
}
"#,
        r#"----------
1. ERROR in T.java (at line 3)
	this(x, 0);
	^^^^^^^^^^^
The body of a canonical constructor must not contain an explicit constructor call
----------
2. ERROR in T.java (at line 10)
	super();
	^^^^^^^^
The body of a compact constructor must not contain an explicit constructor call
----------
3. ERROR in T.java (at line 15)
	super();
	^^^^^^^^
The body of a canonical constructor must not contain an explicit constructor call
----------
3 problems (3 errors)
"#,
    );
}

#[test]
fn final_field_assignments_in_compact_constructors_read_like_ecj() {
    ecj_exact(
        r#"record T(int a, String b) {
	T {
		this.a = 1;
		this.b = "";
	}
}
"#,
        r#"----------
1. ERROR in T.java (at line 3)
	this.a = 1;
	^^^^^^
Illegal explicit assignment of a final field a in compact constructor
----------
2. ERROR in T.java (at line 4)
	this.b = "";
	^^^^^^
Illegal explicit assignment of a final field b in compact constructor
----------
2 problems (2 errors)
"#,
    );
}

#[test]
fn record_modifiers_are_checked_like_ecj() {
    ecj_exact(
        r#"class T {
	abstract record R() {}
	protected static final record OK() {}
}
abstract record Point(int x, int y) {}
private record Q() {}
final strictfp record Z() {}
"#,
        r#"----------
1. ERROR in T.java (at line 2)
	abstract record R() {}
	                ^
Illegal modifier for the record R; only public, private, protected, static, final and strictfp are permitted
----------
2. ERROR in T.java (at line 5)
	abstract record Point(int x, int y) {}
	                ^^^^^
Illegal modifier for the record Point; only public, final and strictfp are permitted
----------
3. ERROR in T.java (at line 6)
	private record Q() {}
	               ^
Illegal modifier for the record Q; only public, final and strictfp are permitted
----------
4. WARNING in T.java (at line 7)
	final strictfp record Z() {}
	      ^^^^^^^^
Floating-point expressions are always strictly evaluated from source level 17. Keyword 'strictfp' is not required.
----------
4 problems (3 errors, 1 warning)
"#,
    );
}

#[test]
fn canonical_constructor_signatures_are_matched_by_erasure_like_ecj() {
    ecj_exact(
        r#"import java.util.*;
class T {
	record Entry<T>(int value, Entry<T> entry) {
		Entry(int value, Entry entry) {
			this.value = value;
			this.entry = entry;
		}
	}
	record V(int... a) {
		V(int[] a) {
			this.a = a;
		}
	}
	record W(int[] a) {
		W(int... a) {
			this.a = a;
		}
	}
	record L(List<String> l) {
		L(List<Integer> l) {
			this.l = null;
		}
	}
}
record N(int i) {
	public N() {
		this.i = 10;
	}
	N(String s) {
		super();
	}
}
"#,
        r#"----------
1. WARNING in T.java (at line 3)
	record Entry<T>(int value, Entry<T> entry) {
	             ^
The type parameter T is hiding the type T
----------
2. WARNING in T.java (at line 4)
	Entry(int value, Entry entry) {
	                 ^^^^^
T.Entry is a raw type. References to generic type T.Entry<T> should be parameterized
----------
3. ERROR in T.java (at line 4)
	Entry(int value, Entry entry) {
	                 ^^^^^
Type or arity incompatibility in argument T.Entry of canonical constructor in record class
----------
4. WARNING in T.java (at line 6)
	this.entry = entry;
	             ^^^^^
Type safety: The expression of type T.Entry needs unchecked conversion to conform to T.Entry<T>
----------
5. ERROR in T.java (at line 10)
	V(int[] a) {
	  ^^^^^
Type or arity incompatibility in argument int[] of canonical constructor in record class
----------
6. ERROR in T.java (at line 15)
	W(int... a) {
	  ^^^^^^
Type or arity incompatibility in argument int[] of canonical constructor in record class
----------
7. ERROR in T.java (at line 20)
	L(List<Integer> l) {
	  ^^^^
Type or arity incompatibility in argument java.util.List<java.lang.Integer> of canonical constructor in record class
----------
8. ERROR in T.java (at line 26)
	public N() {
	       ^^^
A non-canonical constructor must invoke another constructor of the same class
----------
9. ERROR in T.java (at line 30)
	super();
	^^^^^^^^
A non-canonical constructor must invoke another constructor of the same class
----------
9 problems (6 errors, 3 warnings)
"#,
    );
}

#[test]
fn accessor_and_canonical_constructor_restrictions_read_like_ecj() {
    ecj_exact(
        r#"record T(int a, int b, int c, int d, int e) {
	int a() { return a; }
	public long b() { return b; }
	public <U> int c() { return c; }
	public static int d() { return 0; }
	public int e() throws Exception { return e; }
}
record P(int x) {
	public P(int x) throws Exception {
		this.x = x;
	}
}
record Q(int y) {
	Q {
		if (y < 0) return;
	}
}
"#,
        r#"----------
1. ERROR in T.java (at line 2)
	int a() { return a; }
	    ^^^
The accessor method must be declared public
----------
2. ERROR in T.java (at line 3)
	public long b() { return b; }
	       ^^^^
Illegal return type of accessor; should be the same as the declared type int of the record component
----------
3. ERROR in T.java (at line 4)
	public <U> int c() { return c; }
	               ^^^
The accessor method must not be generic
----------
4. ERROR in T.java (at line 5)
	public static int d() { return 0; }
	                  ^^^
The accessor method must not be static
----------
5. ERROR in T.java (at line 6)
	public int e() throws Exception { return e; }
	           ^^^^^^^^^^^^^^^^^^^^
Throws clause not allowed for explicitly declared accessor method
----------
6. ERROR in T.java (at line 9)
	public P(int x) throws Exception {
	       ^^^^^^^^^^^^^^^^^^^^^^^^^
Throws clause not allowed for canonical constructor P
----------
7. ERROR in T.java (at line 15)
	if (y < 0) return;
	           ^^^^^^^
The body of a compact constructor must not contain a return statement
----------
7 problems (7 errors)
"#,
    );
}

#[test]
fn incompatible_operand_types_read_like_ecj() {
    ecj_exact(
        r#"interface I {}
public class T {
	<U> boolean m(Class<U> clazz, T t, boolean z) {
		boolean b = I.class == T.class || T.class == I.class;
		boolean c = z == (T.class == I.class);
		boolean d = t.getClass() == clazz;
		boolean e = clazz == t.getClass();
		return b;
	}
}
"#,
        r#"----------
1. ERROR in T.java (at line 4)
	boolean b = I.class == T.class || T.class == I.class;
	            ^^^^^^^^^^^^^^^^^^
Incompatible operand types Class<I> and Class<T>
----------
2. ERROR in T.java (at line 4)
	boolean b = I.class == T.class || T.class == I.class;
	                                  ^^^^^^^^^^^^^^^^^^
Incompatible operand types Class<T> and Class<I>
----------
3. ERROR in T.java (at line 5)
	boolean c = z == (T.class == I.class);
	                 ^^^^^^^^^^^^^^^^^^^^
Incompatible operand types Class<T> and Class<I>
----------
3 problems (3 errors)
"#,
    );
}

#[test]
fn inaccessible_varargs_element_types_read_like_ecj() {
    let user = "import p.*;
public class X {
	void m() {
		new B().foo(null, null);
		new B(null, null);
	}
}
";
    let lib = "package p;
interface A {}
public class B implements A {
	public B() {}
	public <T extends A> B(T... o) {}
	public <T extends A> void foo(T... o) {}
	public void foo(Object... o) {}
}
";
    let Some(lines) = ecj_problems(&[("X.java", user), ("B.java", lib)], &["--release", "21"])
    else {
        return;
    };
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.contains("varargs element"))
            .collect::<Vec<_>>(),
        [
            "The method foo(T...) of type B is not applicable as the formal varargs element type T is not accessible here",
            "The constructor B(A...) of type B is not applicable as the formal varargs element type A is not accessible here",
        ]
    );
}

#[test]
fn annotation_method_bodies_stay_errors_in_ecj_mode() {
    let Some(lines) = ecj_problems(
        &[(
            "A.java",
            "@interface A { int x() { return 1; } }
",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert!(!lines.is_empty());
}

#[test]
fn compact_constructor_final_field_assignments_read_like_ecj() {
    ecj_exact(
        r#"record T(int a) {
	static final int S = 1;
	static T k() { return null; }
	T {
		T o = k();
		o.a = 1;
		o.S = 2;
		(o).a = 3;
		k().a = 4;
		T.S = 5;
		T.k().S = 6;
		System.out = null;
		this.a = 7;
		(this).a = 8;
		T.this.a = 9;
	}
}
"#,
        r#"----------
1. ERROR in T.java (at line 6)
	o.a = 1;
	  ^
The final field T.a cannot be assigned
----------
2. WARNING in T.java (at line 7)
	o.S = 2;
	  ^
The static field T.S should be accessed in a static way
----------
3. ERROR in T.java (at line 7)
	o.S = 2;
	  ^
The final field T.S cannot be assigned
----------
4. ERROR in T.java (at line 8)
	(o).a = 3;
	^^^^^
Illegal explicit assignment of a final field a in compact constructor
----------
5. ERROR in T.java (at line 9)
	k().a = 4;
	^^^^^
Illegal explicit assignment of a final field a in compact constructor
----------
6. ERROR in T.java (at line 10)
	T.S = 5;
	  ^
The final field T.S cannot be assigned
----------
7. ERROR in T.java (at line 11)
	T.k().S = 6;
	^^^^^^^
Illegal explicit assignment of a final field S in compact constructor
----------
8. WARNING in T.java (at line 11)
	T.k().S = 6;
	      ^
The static field T.S should be accessed in a static way
----------
9. ERROR in T.java (at line 12)
	System.out = null;
	       ^^^
The final field System.out cannot be assigned
----------
10. ERROR in T.java (at line 13)
	this.a = 7;
	^^^^^^
Illegal explicit assignment of a final field a in compact constructor
----------
11. ERROR in T.java (at line 14)
	(this).a = 8;
	^^^^^^^^
Illegal explicit assignment of a final field a in compact constructor
----------
12. ERROR in T.java (at line 15)
	T.this.a = 9;
	^^^^^^^^
Illegal explicit assignment of a final field a in compact constructor
----------
12 problems (10 errors, 2 warnings)
"#,
    );
}

#[test]
fn member_record_visibility_combinations_read_like_ecj() {
    ecj_exact(
        r#"class T {
	public private record R(int a) {}
	protected private record S(int a) {}
}
interface J {
	private record R(int a) {}
	protected record S(int a) {}
}
"#,
        r#"----------
1. ERROR in T.java (at line 2)
	public private record R(int a) {}
	                      ^
The member type R can only set one of public / protected / private
----------
2. ERROR in T.java (at line 3)
	protected private record S(int a) {}
	                         ^
The member type S can only set one of public / protected / private
----------
3. ERROR in T.java (at line 6)
	private record R(int a) {}
	               ^
The interface member type R can only be public
----------
4. ERROR in T.java (at line 7)
	protected record S(int a) {}
	                 ^
The interface member type S can only be public
----------
4 problems (4 errors)
"#,
    );
}

#[test]
fn interface_method_modifiers_below_source_9_read_like_ecj() {
    ecj_exact_release(
        r#"interface T {
	private void a() {}
	private strictfp void b();
	private void c();
	private static void d() {}
	protected void e();
	private default void f() {}
	strictfp void g();
}
"#,
        "8",
        &[],
        r#"----------
1. ERROR in T.java (at line 2)
	private void a() {}
	             ^^^
Abstract methods do not specify a body
----------
2. ERROR in T.java (at line 2)
	private void a() {}
	             ^^^
Illegal modifier for the interface method a; only public, abstract, default, static and strictfp are permitted
----------
3. ERROR in T.java (at line 3)
	private strictfp void b();
	                      ^^^
strictfp is not permitted for abstract interface method b
----------
4. ERROR in T.java (at line 3)
	private strictfp void b();
	                      ^^^
Illegal modifier for the interface method b; only public, abstract, default, static and strictfp are permitted
----------
5. ERROR in T.java (at line 4)
	private void c();
	             ^^^
Illegal modifier for the interface method c; only public, abstract, default, static and strictfp are permitted
----------
6. ERROR in T.java (at line 5)
	private static void d() {}
	                    ^^^
Illegal modifier for the interface method d; only public, abstract, default, static and strictfp are permitted
----------
7. ERROR in T.java (at line 6)
	protected void e();
	               ^^^
Illegal modifier for the interface method e; only public, abstract, default, static and strictfp are permitted
----------
8. ERROR in T.java (at line 7)
	private default void f() {}
	                     ^^^
Illegal modifier for the interface method f; only public, abstract, default, static and strictfp are permitted
----------
9. ERROR in T.java (at line 8)
	strictfp void g();
	              ^^^
strictfp is not permitted for abstract interface method g
----------
9 problems (9 errors)
"#,
    );
}

#[test]
fn disallowed_annotations_name_the_annotation_like_ecj() {
    ecj_exact(
        r#"import java.lang.annotation.*;
@Target({ElementType.TYPE}) @interface A {}
@Target({ElementType.TYPE}) @interface B { int v() default 0; }
record R(@A int i, @B() int j, @B(v = 1) int k) {}
class T {
	@A int f;
	@B() int g;
	void m(@B(v = 2) int p) {}
}
"#,
        r#"----------
1. ERROR in T.java (at line 4)
	record R(@A int i, @B() int j, @B(v = 1) int k) {}
	         ^^
The annotation @A is disallowed for this location
----------
2. ERROR in T.java (at line 4)
	record R(@A int i, @B() int j, @B(v = 1) int k) {}
	                   ^^
The annotation @B is disallowed for this location
----------
3. ERROR in T.java (at line 4)
	record R(@A int i, @B() int j, @B(v = 1) int k) {}
	                               ^^
The annotation @B is disallowed for this location
----------
4. ERROR in T.java (at line 6)
	@A int f;
	^^
The annotation @A is disallowed for this location
----------
5. ERROR in T.java (at line 7)
	@B() int g;
	^^
The annotation @B is disallowed for this location
----------
6. ERROR in T.java (at line 8)
	void m(@B(v = 2) int p) {}
	       ^^
The annotation @B is disallowed for this location
----------
6 problems (6 errors)
"#,
    );
}

#[test]
fn safe_varargs_record_components_read_like_ecj() {
    ecj_exact(
        r#"record R(@SafeVarargs String... s) {}
record Q(@SafeVarargs int a, String... b) {}
record P(@SafeVarargs String[] c) { public String[] c() { return c; } }
record O(@java.lang.SafeVarargs int d) {}
class T<T> {
	record Point<T>(T... args) {}
}
"#,
        r#"----------
1. ERROR in T.java (at line 1)
	record R(@SafeVarargs String... s) {}
	                                ^
@SafeVarargs annotation cannot be applied to record component without explicit accessor method s
----------
2. ERROR in T.java (at line 2)
	record Q(@SafeVarargs int a, String... b) {}
	                          ^
@SafeVarargs annotation cannot be applied to record component without explicit accessor method a
----------
3. ERROR in T.java (at line 4)
	record O(@java.lang.SafeVarargs int d) {}
	                                    ^
@SafeVarargs annotation cannot be applied to record component without explicit accessor method d
----------
4. WARNING in T.java (at line 5)
	class T<T> {
	        ^
The type parameter T is hiding the type T<T>
----------
5. WARNING in T.java (at line 6)
	record Point<T>(T... args) {}
	                     ^^^^
Type safety: Potential heap pollution via varargs parameter args
----------
5 problems (3 errors, 2 warnings)
"#,
    );
}

#[test]
fn incompatible_operand_captures_are_numbered_like_ecj() {
    ecj_exact(
        r#"import java.util.List;
public class T {
	<U> boolean m(Class<U> clazz, T t, T u, List<? extends Number> ln, List<? extends String> ls) {
		boolean a = t.getClass() == u.getClass().getSuperclass().getClass();
		boolean b = clazz == t.getClass();
		boolean c = ln == ls;
		boolean d = ln.get(0) == ls.get(0);
		return a;
	}
}
"#,
        r#"----------
1. ERROR in T.java (at line 4)
	boolean a = t.getClass() == u.getClass().getSuperclass().getClass();
	            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Incompatible operand types Class<capture#1-of ? extends T> and Class<capture#4-of ? extends Class>
----------
2. ERROR in T.java (at line 6)
	boolean c = ln == ls;
	            ^^^^^^^^
Incompatible operand types List<capture#6-of ? extends Number> and List<capture#7-of ? extends String>
----------
3. ERROR in T.java (at line 7)
	boolean d = ln.get(0) == ls.get(0);
	            ^^^^^^^^^^^^^^^^^^^^^^
Incompatible operand types capture#8-of ? extends Number and capture#9-of ? extends String
----------
3 problems (3 errors)
"#,
    );
}

#[test]
fn compact_constructor_returns_resolve_their_expression_like_ecj() {
    ecj_exact(
        r#"record T(int x) {
	T { return undefinedVar; }
}
record U(int y) {
	U { if (y < 0) return 1; return; }
}
"#,
        r#"----------
1. ERROR in T.java (at line 2)
	T { return undefinedVar; }
	    ^^^^^^^^^^^^^^^^^^^^
The body of a compact constructor must not contain a return statement
----------
2. ERROR in T.java (at line 2)
	T { return undefinedVar; }
	           ^^^^^^^^^^^^
undefinedVar cannot be resolved to a variable
----------
3. ERROR in T.java (at line 5)
	U { if (y < 0) return 1; return; }
	               ^^^^^^^^^
The body of a compact constructor must not contain a return statement
----------
4. ERROR in T.java (at line 5)
	U { if (y < 0) return 1; return; }
	               ^^^^^^^^^
Void methods cannot return a value
----------
5. ERROR in T.java (at line 5)
	U { if (y < 0) return 1; return; }
	                         ^^^^^^^
The body of a compact constructor must not contain a return statement
----------
5 problems (5 errors)
"#,
    );
}

#[test]
fn void_returns_of_unresolved_expressions_read_like_ecj() {
    ecj_exact(
        r#"class T { void m() { return undefinedVar; } }
"#,
        r#"----------
1. ERROR in T.java (at line 1)
	class T { void m() { return undefinedVar; } }
	                            ^^^^^^^^^^^^
undefinedVar cannot be resolved to a variable
----------
1 problem (1 error)
"#,
    );
}

#[test]
fn accessor_return_types_use_ecj_names() {
    ecj_exact(
        r#"import java.util.*;
record T<E>(Map.Entry<String, ? extends E> e, E[] a, List<? super Integer>[] l, int[][] i) {
	public Object e() { return null; }
	public Object a() { return null; }
	public Object l() { return null; }
	public Object i() { return null; }
}
"#,
        r#"----------
1. ERROR in T.java (at line 3)
	public Object e() { return null; }
	       ^^^^^^
Illegal return type of accessor; should be the same as the declared type Map.Entry<String,? extends E> of the record component
----------
2. ERROR in T.java (at line 4)
	public Object a() { return null; }
	       ^^^^^^
Illegal return type of accessor; should be the same as the declared type E[] of the record component
----------
3. ERROR in T.java (at line 5)
	public Object l() { return null; }
	       ^^^^^^
Illegal return type of accessor; should be the same as the declared type List<? super Integer>[] of the record component
----------
4. ERROR in T.java (at line 6)
	public Object i() { return null; }
	       ^^^^^^
Illegal return type of accessor; should be the same as the declared type int[][] of the record component
----------
4 problems (4 errors)
"#,
    );
}

#[test]
fn unresolved_accessor_return_types_read_like_ecj() {
    ecj_exact(
        r#"record T(Foo f, Foo g, int h) {
	public Foo f() { return null; }
	public Bar g() { return null; }
	public Foo h() { return 0; }
}
"#,
        r#"----------
1. ERROR in T.java (at line 1)
	record T(Foo f, Foo g, int h) {
	         ^^^
Foo cannot be resolved to a type
----------
2. ERROR in T.java (at line 1)
	record T(Foo f, Foo g, int h) {
	                ^^^
Foo cannot be resolved to a type
----------
3. ERROR in T.java (at line 2)
	public Foo f() { return null; }
	       ^^^
Foo cannot be resolved to a type
----------
4. ERROR in T.java (at line 2)
	public Foo f() { return null; }
	       ^^^
Illegal return type of accessor; should be the same as the declared type Foo of the record component
----------
5. ERROR in T.java (at line 3)
	public Bar g() { return null; }
	       ^^^
Bar cannot be resolved to a type
----------
6. ERROR in T.java (at line 3)
	public Bar g() { return null; }
	       ^^^
Illegal return type of accessor; should be the same as the declared type Foo of the record component
----------
7. ERROR in T.java (at line 4)
	public Foo h() { return 0; }
	       ^^^
Foo cannot be resolved to a type
----------
8. ERROR in T.java (at line 4)
	public Foo h() { return 0; }
	       ^^^
Illegal return type of accessor; should be the same as the declared type int of the record component
----------
8 problems (8 errors)
"#,
    );
}

#[test]
fn inaccessible_varargs_element_types_name_ecj_declaring_types() {
    let lib = r#"package p;
interface A {}
public class B<E> implements A {
	public B() {}
	public B(E e, A... a) {}
	public <T extends A> void foo(T... o) {}
	public void foo(Object... o) {}
	public void bar(E e, A... a) {}
	public static class C { public C(A... a) {} public C(int i, A... a) {} }
}
"#;
    for (user, expected) in [
        (
            r#"import p.*;
public class X extends B.C {
	X() { super(null, null); }
	X(int i) { this(); }
	X(String s) { super(1, null, null); }
	void m(B<String> b) {
		new B<String>().foo(null, null);
		b.bar("", null, null);
		new B<String>("", null, null);
		new B<>("", null, null);
	}
}
enum Y {
	K(null, null);
	Y(p.B.C... c) {}
}
"#,
            vec![
                "The constructor C(A...) of type B.C is not applicable as the formal varargs element type A is not accessible here",
                "The constructor C(int, A...) of type B.C is not applicable as the formal varargs element type A is not accessible here",
                "The method foo(T...) of type B<E> is not applicable as the formal varargs element type T is not accessible here",
                "The method bar(E, A...) of type B<E> is not applicable as the formal varargs element type A is not accessible here",
                "The constructor B(String, A...) of type B<String> is not applicable as the formal varargs element type A is not accessible here",
                "The type p.A is not visible",
            ],
        ),
        (
            r#"import p.*;
public class X {
	Object m() { return new B<>(""); }
	Object n() { return new B<String>(""); }
}
"#,
            vec![
                "The type p.A is not visible",
                "The constructor B(String, A...) of type B<String> is not applicable as the formal varargs element type A is not accessible here",
            ],
        ),
    ] {
        let Some(lines) = ecj_problems(
            &[("X.java", user), ("B.java", lib)],
            &["--release", "21", "-nowarn"],
        ) else {
            return;
        };
        assert_eq!(lines, expected);
    }
}

#[test]
fn void_returns_keep_resilient_method_types_like_ecj() {
    ecj_exact(
        r#"class A { private int p() { return 0; } int q(int i) { return 0; } }
class T {
	void m(A a) { return a.p(); }
	void n(A a) { return a.q(); }
	void o(A a) { return a.r(); }
	void k() { return undefinedVar; }
}
"#,
        r#"----------
1. ERROR in T.java (at line 3)
	void m(A a) { return a.p(); }
	              ^^^^^^^^^^^^^
Void methods cannot return a value
----------
2. ERROR in T.java (at line 3)
	void m(A a) { return a.p(); }
	                       ^
The method p() from the type A is not visible
----------
3. ERROR in T.java (at line 4)
	void n(A a) { return a.q(); }
	                       ^
The method q(int) in the type A is not applicable for the arguments ()
----------
4. ERROR in T.java (at line 5)
	void o(A a) { return a.r(); }
	                       ^
The method r() is undefined for the type A
----------
5. ERROR in T.java (at line 6)
	void k() { return undefinedVar; }
	                  ^^^^^^^^^^^^
undefinedVar cannot be resolved to a variable
----------
5 problems (5 errors)
"#,
    );
}

#[test]
fn unresolved_accessor_component_types_print_like_ecj() {
    ecj_exact(
        r#"import java.util.List;
record T(List<? extends Foo> l, Map<String, Bar> m, Foo [] a) {
	public Object l() { return null; }
	public Object m() { return null; }
	public Object a() { return null; }
}
"#,
        r#"----------
1. ERROR in T.java (at line 2)
	record T(List<? extends Foo> l, Map<String, Bar> m, Foo [] a) {
	                        ^^^
Foo cannot be resolved to a type
----------
2. ERROR in T.java (at line 2)
	record T(List<? extends Foo> l, Map<String, Bar> m, Foo [] a) {
	                                ^^^
Map cannot be resolved to a type
----------
3. ERROR in T.java (at line 2)
	record T(List<? extends Foo> l, Map<String, Bar> m, Foo [] a) {
	                                            ^^^
Bar cannot be resolved to a type
----------
4. ERROR in T.java (at line 2)
	record T(List<? extends Foo> l, Map<String, Bar> m, Foo [] a) {
	                                                    ^^^
Foo cannot be resolved to a type
----------
5. ERROR in T.java (at line 3)
	public Object l() { return null; }
	       ^^^^^^
Illegal return type of accessor; should be the same as the declared type List<? extends Foo> of the record component
----------
6. ERROR in T.java (at line 4)
	public Object m() { return null; }
	       ^^^^^^
Illegal return type of accessor; should be the same as the declared type Map of the record component
----------
7. ERROR in T.java (at line 5)
	public Object a() { return null; }
	       ^^^^^^
Illegal return type of accessor; should be the same as the declared type Foo[] of the record component
----------
7 problems (7 errors)
"#,
    );
}

#[test]
fn safe_varargs_is_matched_by_resolved_type_in_ecj_mode() {
    let Some(lines) = ecj_problems(
        &[
            (
                "SafeVarargs.java",
                r#"package p;
@interface SafeVarargs {}
"#,
            ),
            (
                "R.java",
                r#"package p;
record R(@SafeVarargs int a) {}
"#,
            ),
        ],
        &["--release", "21", "-nowarn"],
    ) else {
        return;
    };
    assert!(lines.is_empty(), "{lines:?}");
}

#[test]
fn diamond_inaccessible_varargs_is_reported_at_any_arity_like_ecj() {
    let Some(lines) = ecj_problems(
        &[
            (
                "X.java",
                r#"import p.*;
public class X {
	Object m() { return new B<>("", null); }
	Object n() { return new B<>(""); }
}
"#,
            ),
            (
                "B.java",
                r#"package p;
interface A {}
public class B<E> implements A {
	public B() {}
	public B(E e, A... a) {}
	public <T extends A> void foo(T... o) {}
	public void foo(Object... o) {}
	public void bar(E e, A... a) {}
	public static class C { public C(A... a) {} public C(int i, A... a) {} }
}
"#,
            ),
        ],
        &["--release", "21", "-nowarn"],
    ) else {
        return;
    };
    assert_eq!(
        lines,
        ["The type p.A is not visible", "The type p.A is not visible"]
    );
}

#[test]
fn qualified_and_annotated_component_types_print_like_ecj() {
    ecj_exact(
        r#"import java.lang.annotation.*;
@Target(ElementType.TYPE_USE) @interface Ann {}
record T(java.util.List<Foo> a, @Ann Map<String, Foo> b, java.util.List<? extends Foo> c, @Ann java.util.List<Foo> d) {
	public Object a() { return null; }
	public Object b() { return null; }
	public Object c() { return null; }
	public Object d() { return null; }
}
"#,
        r#"----------
1. ERROR in T.java (at line 3)
	record T(java.util.List<Foo> a, @Ann Map<String, Foo> b, java.util.List<? extends Foo> c, @Ann java.util.List<Foo> d) {
	                        ^^^
Foo cannot be resolved to a type
----------
2. ERROR in T.java (at line 3)
	record T(java.util.List<Foo> a, @Ann Map<String, Foo> b, java.util.List<? extends Foo> c, @Ann java.util.List<Foo> d) {
	                                     ^^^
Map cannot be resolved to a type
----------
3. ERROR in T.java (at line 3)
	record T(java.util.List<Foo> a, @Ann Map<String, Foo> b, java.util.List<? extends Foo> c, @Ann java.util.List<Foo> d) {
	                                                 ^^^
Foo cannot be resolved to a type
----------
4. ERROR in T.java (at line 3)
	record T(java.util.List<Foo> a, @Ann Map<String, Foo> b, java.util.List<? extends Foo> c, @Ann java.util.List<Foo> d) {
	                                                                                  ^^^
Foo cannot be resolved to a type
----------
5. ERROR in T.java (at line 3)
	record T(java.util.List<Foo> a, @Ann Map<String, Foo> b, java.util.List<? extends Foo> c, @Ann java.util.List<Foo> d) {
	                                                                                                              ^^^
Foo cannot be resolved to a type
----------
6. ERROR in T.java (at line 4)
	public Object a() { return null; }
	       ^^^^^^
Illegal return type of accessor; should be the same as the declared type List<Foo> of the record component
----------
7. ERROR in T.java (at line 5)
	public Object b() { return null; }
	       ^^^^^^
Illegal return type of accessor; should be the same as the declared type Map of the record component
----------
8. ERROR in T.java (at line 6)
	public Object c() { return null; }
	       ^^^^^^
Illegal return type of accessor; should be the same as the declared type List<? extends Foo> of the record component
----------
9. ERROR in T.java (at line 7)
	public Object d() { return null; }
	       ^^^^^^
Illegal return type of accessor; should be the same as the declared type List<Foo> of the record component
----------
9 problems (9 errors)
"#,
    );
}

#[test]
fn void_returns_decide_on_the_outermost_call_like_ecj() {
    ecj_exact(
        r#"class A { private int p() { return 0; } }
class T {
	void m(A a) { return undefinedVar + a.p(); }
	void n(A a) { return (a.p()); }
}
"#,
        r#"----------
1. ERROR in T.java (at line 3)
	void m(A a) { return undefinedVar + a.p(); }
	                     ^^^^^^^^^^^^
undefinedVar cannot be resolved to a variable
----------
2. ERROR in T.java (at line 3)
	void m(A a) { return undefinedVar + a.p(); }
	                                      ^
The method p() from the type A is not visible
----------
3. ERROR in T.java (at line 4)
	void n(A a) { return (a.p()); }
	              ^^^^^^^^^^^^^^^
Void methods cannot return a value
----------
4. ERROR in T.java (at line 4)
	void n(A a) { return (a.p()); }
	                        ^
The method p() from the type A is not visible
----------
4 problems (4 errors)
"#,
    );
}

#[test]
fn illegal_record_component_names_read_like_ecj() {
    ecj_exact(
        r#"record T(int a, int finalize, int hashCode, int toString, int getClass, int clone, int notify, int notifyAll, int wait) {}
record U(String s, Object equals) {}
"#,
        r#"----------
1. ERROR in T.java (at line 1)
	record T(int a, int finalize, int hashCode, int toString, int getClass, int clone, int notify, int notifyAll, int wait) {}
	                    ^^^^^^^^
Illegal component name finalize in record T;
----------
2. ERROR in T.java (at line 1)
	record T(int a, int finalize, int hashCode, int toString, int getClass, int clone, int notify, int notifyAll, int wait) {}
	                                  ^^^^^^^^
Illegal component name hashCode in record T;
----------
3. ERROR in T.java (at line 1)
	record T(int a, int finalize, int hashCode, int toString, int getClass, int clone, int notify, int notifyAll, int wait) {}
	                                                ^^^^^^^^
Illegal component name toString in record T;
----------
4. ERROR in T.java (at line 1)
	record T(int a, int finalize, int hashCode, int toString, int getClass, int clone, int notify, int notifyAll, int wait) {}
	                                                              ^^^^^^^^
Illegal component name getClass in record T;
----------
5. ERROR in T.java (at line 1)
	record T(int a, int finalize, int hashCode, int toString, int getClass, int clone, int notify, int notifyAll, int wait) {}
	                                                                            ^^^^^
Illegal component name clone in record T;
----------
6. ERROR in T.java (at line 1)
	record T(int a, int finalize, int hashCode, int toString, int getClass, int clone, int notify, int notifyAll, int wait) {}
	                                                                                       ^^^^^^
Illegal component name notify in record T;
----------
7. ERROR in T.java (at line 1)
	record T(int a, int finalize, int hashCode, int toString, int getClass, int clone, int notify, int notifyAll, int wait) {}
	                                                                                                   ^^^^^^^^^
Illegal component name notifyAll in record T;
----------
8. ERROR in T.java (at line 1)
	record T(int a, int finalize, int hashCode, int toString, int getClass, int clone, int notify, int notifyAll, int wait) {}
	                                                                                                                  ^^^^
Illegal component name wait in record T;
----------
8 problems (8 errors)
"#,
    );
}

#[test]
fn compact_constructor_heap_pollution_reads_like_ecj() {
    ecj_exact(
        r#"import java.util.List;

class T {
    record A<E>(String s, E... args) {
        A {
        }
    }

    record B<E>(@SafeVarargs E... args) {
        B {
        }
    }

    @SuppressWarnings("unchecked")
    record C<E>(E... args) {}
}
"#,
        r#"----------
1. WARNING in T.java (at line 4)
	record A<E>(String s, E... args) {
	                           ^^^^
Type safety: Potential heap pollution via varargs parameter args
----------
2. WARNING in T.java (at line 9)
	record B<E>(@SafeVarargs E... args) {
	                              ^^^^
Type safety: Potential heap pollution via varargs parameter args
----------
3. ERROR in T.java (at line 9)
	record B<E>(@SafeVarargs E... args) {
	                              ^^^^
@SafeVarargs annotation cannot be applied to record component without explicit accessor method args
----------
3 problems (1 error, 2 warnings)
"#,
    );
}

#[test]
fn type_modifier_errors_read_like_ecj() {
    ecj_exact(
        r#"class T {
    public private class A {}
    protected private interface B {}
    public protected enum C { X }
    private public @interface D {}
    public private static final class E {}
    public private abstract final class F {}
}
interface J {
    private class A {}
    protected interface B {}
    private enum C { X }
    protected @interface D {}
}
"#,
        r#"----------
1. ERROR in T.java (at line 2)
	public private class A {}
	                     ^
The member type A can only set one of public / protected / private
----------
2. ERROR in T.java (at line 3)
	protected private interface B {}
	                            ^
The member type B can only set one of public / protected / private
----------
3. ERROR in T.java (at line 4)
	public protected enum C { X }
	                      ^
The member type C can only set one of public / protected / private
----------
4. ERROR in T.java (at line 5)
	private public @interface D {}
	                          ^
The member type D can only set one of public / protected / private
----------
5. ERROR in T.java (at line 6)
	public private static final class E {}
	                                  ^
The member type E can only set one of public / protected / private
----------
6. ERROR in T.java (at line 7)
	public private abstract final class F {}
	                                    ^
The class F can be either abstract or final, not both
----------
7. ERROR in T.java (at line 7)
	public private abstract final class F {}
	                                    ^
The member type F can only set one of public / protected / private
----------
8. ERROR in T.java (at line 10)
	private class A {}
	              ^
The interface member type A can only be public
----------
9. ERROR in T.java (at line 11)
	protected interface B {}
	                    ^
The interface member type B can only be public
----------
10. ERROR in T.java (at line 12)
	private enum C { X }
	             ^
The interface member type C can only be public
----------
11. ERROR in T.java (at line 13)
	protected @interface D {}
	                     ^
The interface member type D can only be public
----------
11 problems (11 errors)
"#,
    );
}

#[test]
fn class_literal_comparisons_follow_ecj_castability() {
    ecj_exact(
        r#"import java.util.*;
class T {
    boolean a(ArrayList<String> t) { return t.getClass() == List.class; }
    boolean b(Object o) { return o.getClass() == List.class; }
    boolean c(String s) { return s.getClass() == Integer.class; }
    boolean d(ArrayList<String> t) { return t.getClass() == Integer.class; }
    boolean e(List<String> t) { return t.getClass() == ArrayList.class; }
    boolean f(Class<? extends ArrayList> c) { return c == List.class; }
    boolean g(Class<? extends Number> c) { return c == String.class; }
    boolean h(Class<? extends List> c) { return c == Runnable.class; }
}
"#,
        r#"----------
1. ERROR in T.java (at line 5)
	boolean c(String s) { return s.getClass() == Integer.class; }
	                             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Incompatible operand types Class<capture#3-of ? extends String> and Class<Integer>
----------
2. ERROR in T.java (at line 6)
	boolean d(ArrayList<String> t) { return t.getClass() == Integer.class; }
	                                        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Incompatible operand types Class<capture#4-of ? extends ArrayList> and Class<Integer>
----------
3. WARNING in T.java (at line 8)
	boolean f(Class<? extends ArrayList> c) { return c == List.class; }
	                          ^^^^^^^^^
ArrayList is a raw type. References to generic type ArrayList<E> should be parameterized
----------
4. ERROR in T.java (at line 9)
	boolean g(Class<? extends Number> c) { return c == String.class; }
	                                              ^^^^^^^^^^^^^^^^^
Incompatible operand types Class<capture#7-of ? extends Number> and Class<String>
----------
5. WARNING in T.java (at line 10)
	boolean h(Class<? extends List> c) { return c == Runnable.class; }
	                          ^^^^
List is a raw type. References to generic type List<E> should be parameterized
----------
5 problems (3 errors, 2 warnings)
"#,
    );
}

#[test]
fn static_member_types_are_qualified_like_ecj() {
    ecj_exact(
        r#"class T {
    static class Box<E> {}
    static class Plain {}
    interface I {}
    void m(Box<String> b, Plain p, I i) {
        Integer x = b;
        Integer y = p;
        Integer z = i;
        boolean c = b == p;
    }
}
"#,
        r#"----------
1. ERROR in T.java (at line 6)
	Integer x = b;
	            ^
Type mismatch: cannot convert from T.Box<String> to Integer
----------
2. ERROR in T.java (at line 7)
	Integer y = p;
	            ^
Type mismatch: cannot convert from T.Plain to Integer
----------
3. ERROR in T.java (at line 8)
	Integer z = i;
	            ^
Type mismatch: cannot convert from T.I to Integer
----------
4. ERROR in T.java (at line 9)
	boolean c = b == p;
	            ^^^^^^
Incompatible operand types T.Box<String> and T.Plain
----------
4 problems (4 errors)
"#,
    );
}

#[test]
fn record_component_types_keep_member_qualifiers_like_ecj() {
    ecj_exact(
        r#"import java.util.Map;
class T {
    record A(Map.Entry<Foo, String> e) {
        public Map.Entry<Foo, String> e() { return null; }
    }
    record B(java.util.Map.Entry<Foo, String> e) {
        public java.util.Map.Entry<Foo, String> e() { return null; }
    }
    record C(int clone) {}
}
"#,
        r#"----------
1. ERROR in T.java (at line 3)
	record A(Map.Entry<Foo, String> e) {
	                   ^^^
Foo cannot be resolved to a type
----------
2. ERROR in T.java (at line 4)
	public Map.Entry<Foo, String> e() { return null; }
	       ^^^^^^^^^
Illegal return type of accessor; should be the same as the declared type Map.Entry<Foo,String> of the record component
----------
3. ERROR in T.java (at line 4)
	public Map.Entry<Foo, String> e() { return null; }
	                 ^^^
Foo cannot be resolved to a type
----------
4. ERROR in T.java (at line 6)
	record B(java.util.Map.Entry<Foo, String> e) {
	                             ^^^
Foo cannot be resolved to a type
----------
5. ERROR in T.java (at line 7)
	public java.util.Map.Entry<Foo, String> e() { return null; }
	       ^^^^^^^^^^^^^^^^^^^
Illegal return type of accessor; should be the same as the declared type Map.Entry<Foo,String> of the record component
----------
6. ERROR in T.java (at line 7)
	public java.util.Map.Entry<Foo, String> e() { return null; }
	                           ^^^
Foo cannot be resolved to a type
----------
7. ERROR in T.java (at line 9)
	record C(int clone) {}
	             ^^^^^
Illegal component name clone in record C;
----------
7 problems (7 errors)
"#,
    );
}

#[test]
fn static_member_types_in_inner_classes_read_like_ecj() {
    ecj_exact_release(
        r#"class T {
    class I {
        static class S {}
    }
}
"#,
        "11",
        &[],
        r#"----------
1. ERROR in T.java (at line 3)
	static class S {}
	             ^
The member type S cannot be declared static; static types can only be declared in static or top level types
----------
1 problem (1 error)
"#,
    );
}

#[test]
fn compact_constructor_safevarargs_reads_like_ecj() {
    ecj_exact(
        r#"class T {
    record R<E>(E... args) {
        @SafeVarargs
        R {
        }
    }

    record S(String... args) {
        @SafeVarargs
        S {
        }
    }

    record U<E>(E... args) {
        @java.lang.SafeVarargs
        public U {
        }
    }
}
"#,
        r#""#,
    );
}

#[test]
fn members_of_anonymous_classes_read_like_ecj() {
    ecj_exact(
        r#"class T {
    Object o = new Object() {
        record R(int x) {}
        class C {}
        void m(R r, C c) { Integer i = r; Integer j = c; }
    };
    Runnable q = new Runnable() {
        public void run() {}
        record S() {}
        void m(S s) { Integer i = s; }
    };
}
"#,
        r#"----------
1. ERROR in T.java (at line 5)
	void m(R r, C c) { Integer i = r; Integer j = c; }
	                               ^
Type mismatch: cannot convert from new Object(){}.R to Integer
----------
2. ERROR in T.java (at line 5)
	void m(R r, C c) { Integer i = r; Integer j = c; }
	                                              ^
Type mismatch: cannot convert from new Object(){}.C to Integer
----------
3. ERROR in T.java (at line 10)
	void m(S s) { Integer i = s; }
	                          ^
Type mismatch: cannot convert from new Runnable(){}.S to Integer
----------
3 problems (3 errors)
"#,
    );
}

#[test]
fn interfaces_in_inner_classes_read_like_ecj() {
    ecj_exact_release(
        r#"class T {
    class I {
        static @interface A {}
        interface J {}
    }
}
"#,
        "11",
        &[],
        r#"----------
1. ERROR in T.java (at line 3)
	static @interface A {}
	                  ^
The member annotation A can only be defined inside a top-level class or interface or in a static context
----------
2. ERROR in T.java (at line 4)
	interface J {}
	          ^
The member interface J can only be defined inside a top-level class or interface or in a static context
----------
2 problems (2 errors)
"#,
    );
}

const MISSING_SUPERCLASS_LOOKUP: &str = r#"----------
1. ERROR in A1.java (at line 4)
	c.toString();
	^^^^^^^^^^^^
The type pc.Q1 cannot be resolved. It is indirectly referenced from required type pc.C1
----------
----------
2. ERROR in A2.java (at line 3)
	c.n();
	  ^
The method n() is undefined for the type C1
----------
3. ERROR in A2.java (at line 4)
	int x = c.f;
	          ^
f cannot be resolved or is not a field
----------
----------
4. ERROR in B1.java (at line 3)
	int x = c.f;
	        ^^^
The type pc.Q2 cannot be resolved. It is indirectly referenced from required type pc.C2
----------
5. ERROR in B1.java (at line 3)
	int x = c.f;
	          ^
f cannot be resolved or is not a field
----------
6. ERROR in B1.java (at line 4)
	int y = c.f;
	          ^
f cannot be resolved or is not a field
----------
----------
7. ERROR in B2.java (at line 3)
	c.self().toString();
	^^^^^^^^^^^^^^^^^^^
The type pc.Q3 cannot be resolved. It is indirectly referenced from required type pc.C3
----------
8. ERROR in B2.java (at line 4)
	String s = c.m();
	           ^^^^^
Type mismatch: cannot convert from void to String
----------
9. ERROR in B2.java (at line 5)
	String t = d.m();
	           ^^^^^
Type mismatch: cannot convert from void to String
----------
----------
10. ERROR in B3.java (at line 5)
	c.toString();
	^^^^^^^^^^^^
The type pc.Q4 cannot be resolved. It is indirectly referenced from required type pc.C4
----------
11. ERROR in B3.java (at line 8)
	c.n(c.k());
	^^^^^^^^^^
The type pc.Q8 cannot be resolved. It is indirectly referenced from required type pc.C8
----------
12. ERROR in B3.java (at line 8)
	c.n(c.k());
	  ^
The method n(int) is undefined for the type C8
----------
----------
13. ERROR in B4.java (at line 1)
	class B4 {
	^
The type pc.Q6 cannot be resolved. It is indirectly referenced from required type pc.C6
----------
14. ERROR in B4.java (at line 1)
	class B4 {
	^
The type pc.Q7 cannot be resolved. It is indirectly referenced from required type pc.C7
----------
----------
15. ERROR in B5.java (at line 4)
	int x = e.h;
	        ^^^
The type pd.I9 cannot be resolved. It is indirectly referenced from required type pd.E
----------
16. ERROR in B5.java (at line 4)
	int x = e.h;
	          ^
h cannot be resolved or is not a field
----------
16 problems (16 errors)
"#;

fn missing_superclass_ecj_output(
    fixture: &str,
    libs: &[&str],
    extra: &[(&str, &str)],
    skip: &[&str],
) -> Option<String> {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return None;
    };
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/errors")
        .join(fixture);
    let work = tempfile::tempdir().unwrap();
    let mut names = Vec::new();
    let src = if extra.is_empty() {
        &["src"][..]
    } else {
        &[][..]
    };
    for dir in libs.iter().chain(src) {
        std::fs::create_dir_all(work.path().join(dir)).unwrap();
        for entry in std::fs::read_dir(fixture.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_owned();
            let name_text = name.to_string_lossy().into_owned();
            if skip.contains(&name_text.as_str()) {
                continue;
            }
            std::fs::copy(&path, work.path().join(dir).join(&name)).unwrap();
            if *dir == "src" {
                names.push(name_text);
            }
        }
    }
    std::fs::create_dir_all(work.path().join("src")).unwrap();
    for (name, text) in extra {
        std::fs::write(work.path().join("src").join(name), text).unwrap();
        names.push(name.to_string());
    }
    names.sort();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path().join("src"))
        .env("JAVA_HOME", &jdk.home)
        .args([
            "--mode=ecj",
            "-21",
            "-cp",
            "../lib",
            "-d",
            "none",
            "-proceedOnError",
        ])
        .args(&names)
        .output()
        .unwrap();
    let text = decode(&output.stdout) + &decode(&output.stderr);
    Some(normalize_paths(text, &work.path().join("src")))
}

#[test]
fn missing_binary_superclass_in_member_lookup_like_ecj() {
    let Some(text) = missing_superclass_ecj_output(
        "binary-missing-superclass-member-lookup",
        &["lib/pc", "lib/pd"],
        &[],
        &[],
    ) else {
        return;
    };
    assert_eq!(text, MISSING_SUPERCLASS_LOOKUP);
}

#[test]
fn missing_binary_superclass_in_arguments_like_ecj() {
    let Some(text) = missing_superclass_ecj_output(
        "binary-missing-superclass-args",
        &["lib/pd"],
        &[],
        &["S5.java"],
    ) else {
        return;
    };
    assert_eq!(text, MISSING_SUPERCLASS_ARGS);
}

#[test]
fn missing_binary_superclasses_of_one_unit_are_all_reported_like_ecj() {
    let Some(text) = missing_superclass_ecj_output(
        "binary-missing-superclass-recovery",
        &["lib/pd"],
        &[("X1.java", MISSING_RECOVERY_X1)],
        &[],
    ) else {
        return;
    };
    assert_eq!(text, MISSING_RECOVERY_X1_OUT);
}

#[test]
fn missing_binary_superclass_in_resolution_skips_unit_analysis_like_ecj() {
    let Some(text) = missing_superclass_ecj_output(
        "binary-missing-superclass-recovery",
        &["lib/pd"],
        &[
            ("X8.java", MISSING_RECOVERY_X8),
            ("Y8.java", MISSING_RECOVERY_Y8),
        ],
        &[],
    ) else {
        return;
    };
    assert_eq!(text, MISSING_RECOVERY_X8_OUT);
}

#[test]
fn missing_binary_superclass_in_analysis_keeps_later_flow_errors_like_ecj() {
    let Some(text) = missing_superclass_ecj_output(
        "binary-missing-superclass-recovery",
        &["lib/pd"],
        &[("X9.java", MISSING_RECOVERY_X9)],
        &[],
    ) else {
        return;
    };
    assert_eq!(text, MISSING_RECOVERY_X9_OUT);
}

const MISSING_RECOVERY_X8: &str = r#"class X8 {
    void a(pd.E1 e) {
        e.foo();
    }

    void b(pd.AE g) {
        g.run();
    }
}
"#;

const MISSING_RECOVERY_Y8: &str = r#"class Y8 {
    void b(pd.AE g) {
        g.run();
    }
}
"#;

const MISSING_RECOVERY_X8_OUT: &str = r#"----------
1. ERROR in X8.java (at line 3)
	e.foo();
	^^^^^^^
The type pc.M1 cannot be resolved. It is indirectly referenced from required type pd.E1
----------
2. ERROR in X8.java (at line 3)
	e.foo();
	  ^^^
The method foo() is undefined for the type E1
----------
----------
3. ERROR in Y8.java (at line 1)
	class Y8 {
	^
The type pc.M3 cannot be resolved. It is indirectly referenced from required type pd.AE
----------
3 problems (3 errors)
"#;

const MISSING_RECOVERY_X9: &str = r#"class X9 {
    void a() {
        int unused = 1;
        int y;
        System.out.println(y);
    }

    void b(pd.AE g) {
        g.run();
    }

    void c() {
        int z;
        System.out.println(z);
        int unused2 = 1;
    }
}
"#;

const MISSING_RECOVERY_X9_OUT: &str = r#"----------
1. ERROR in X9.java (at line 1)
	class X9 {
	^
The type pc.M3 cannot be resolved. It is indirectly referenced from required type pd.AE
----------
2. ERROR in X9.java (at line 5)
	System.out.println(y);
	                   ^
The local variable y may not have been initialized
----------
3. ERROR in X9.java (at line 14)
	System.out.println(z);
	                   ^
The local variable z may not have been initialized
----------
3 problems (3 errors)
"#;

#[test]
fn missing_binary_superclass_taken_earlier_does_not_abort_unit_like_ecj() {
    let Some(text) = missing_superclass_ecj_output(
        "binary-missing-superclass-recovery",
        &["lib/pd"],
        &[
            ("K1.java", MISSING_RECOVERY_K1),
            ("K2.java", MISSING_RECOVERY_K2),
        ],
        &[],
    ) else {
        return;
    };
    assert_eq!(text, MISSING_RECOVERY_K_OUT);
}

const MISSING_RECOVERY_K1: &str = r#"class K1 {
    void a(pd.E1 e) {
        e.foo();
    }
}
"#;

const MISSING_RECOVERY_K2: &str = r#"class K2 {
    void a(pd.E1 e) {
        e.foo();
    }

    void b(pd.AE g) {
        g.run();
    }
}
"#;

const MISSING_RECOVERY_K_OUT: &str = r#"----------
1. ERROR in K1.java (at line 3)
	e.foo();
	^^^^^^^
The type pc.M1 cannot be resolved. It is indirectly referenced from required type pd.E1
----------
2. ERROR in K1.java (at line 3)
	e.foo();
	  ^^^
The method foo() is undefined for the type E1
----------
----------
3. ERROR in K2.java (at line 1)
	class K2 {
	^
The type pc.M3 cannot be resolved. It is indirectly referenced from required type pd.AE
----------
4. ERROR in K2.java (at line 3)
	e.foo();
	  ^^^
The method foo() is undefined for the type E1
----------
4 problems (4 errors)
"#;

#[test]
fn missing_binary_superclass_of_source_supertype_is_reported_like_ecj() {
    for (indirect, expected) in [
        ("H2.java", MISSING_HIERARCHY_DIRECT_FIRST_OUT),
        ("G2.java", MISSING_HIERARCHY_INDIRECT_FIRST_OUT),
    ] {
        let Some(text) = missing_superclass_ecj_output(
            "binary-missing-superclass-recovery",
            &["lib/pd"],
            &[
                ("H1.java", MISSING_HIERARCHY_H1),
                (indirect, MISSING_HIERARCHY_H2),
                ("H4.java", MISSING_HIERARCHY_H4),
            ],
            &[],
        ) else {
            return;
        };
        assert_eq!(text, expected, "{indirect}");
    }
}

const MISSING_HIERARCHY_H1: &str = r#"package q;

class H1 extends pd.E1 { }
"#;

const MISSING_HIERARCHY_H2: &str = r#"package q;

class H2 extends pd.C { }

class H3 extends H2 { }
"#;

const MISSING_HIERARCHY_H4: &str = r#"package q;

class H4 {
    void m(pd.E1 e, pd.G g) {
        e.foo();
        g.bar();
    }
}
"#;

const MISSING_HIERARCHY_DIRECT_FIRST_OUT: &str = r#"----------
1. ERROR in H1.java (at line 1)
	package q;
	^
The type pc.M1 cannot be resolved. It is indirectly referenced from required type pd.E1
----------
2. ERROR in H1.java (at line 3)
	class H1 extends pd.E1 { }
	      ^^
The hierarchy of the type H1 is inconsistent
----------
----------
3. ERROR in H2.java (at line 3)
	class H2 extends pd.C { }
	      ^^
The hierarchy of the type H2 is inconsistent
----------
4. ERROR in H2.java (at line 5)
	class H3 extends H2 { }
	      ^^
The hierarchy of the type H3 is inconsistent
----------
----------
5. ERROR in H4.java (at line 5)
	e.foo();
	  ^^^
The method foo() is undefined for the type E1
----------
6. ERROR in H4.java (at line 6)
	g.bar();
	^^^^^^^
The type pc.M2 cannot be resolved. It is indirectly referenced from required type pd.G
----------
7. ERROR in H4.java (at line 6)
	g.bar();
	  ^^^
The method bar() is undefined for the type G
----------
7 problems (7 errors)
"#;

const MISSING_HIERARCHY_INDIRECT_FIRST_OUT: &str = r#"----------
1. ERROR in G2.java (at line 3)
	class H2 extends pd.C { }
	      ^^
The hierarchy of the type H2 is inconsistent
----------
2. ERROR in G2.java (at line 5)
	class H3 extends H2 { }
	      ^^
The hierarchy of the type H3 is inconsistent
----------
----------
3. ERROR in H1.java (at line 3)
	class H1 extends pd.E1 { }
	      ^^
The hierarchy of the type H1 is inconsistent
----------
----------
4. ERROR in H4.java (at line 5)
	e.foo();
	  ^^^
The method foo() is undefined for the type E1
----------
5. ERROR in H4.java (at line 6)
	g.bar();
	^^^^^^^
The type pc.M2 cannot be resolved. It is indirectly referenced from required type pd.G
----------
6. ERROR in H4.java (at line 6)
	g.bar();
	  ^^^
The method bar() is undefined for the type G
----------
6 problems (6 errors)
"#;

fn missing_bound_ecj_output(units: &[(&str, &str)]) -> Option<String> {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return None;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let mut lib_files = Vec::new();
    for (name, text) in [
        ("pc/M.java", "package pc; public class M {}"),
        (
            "pd/B.java",
            "package pd; public class B extends pc.M { public static class Inner {} }",
        ),
        ("pd/D.java", "package pd; public class D extends B {}"),
        ("pc/N.java", "package pc; public class N {}"),
        ("pd/E.java", "package pd; public class E extends pc.N {}"),
        (
            "pd/G.java",
            "package pd; public class G<T extends pc.M> { public static void use() {} }",
        ),
    ] {
        let path = root.join("ls").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        lib_files.push(path);
    }
    let status = Command::new(jdk.javac())
        .args(["-d", "lib"])
        .args(&lib_files)
        .current_dir(root)
        .status()
        .unwrap();
    assert!(status.success());
    std::fs::remove_file(root.join("lib/pc/M.class")).unwrap();
    std::fs::remove_file(root.join("lib/pc/N.class")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    for (name, text) in units {
        std::fs::write(root.join("src").join(name), text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root.join("src"))
        .env("JAVA_HOME", &jdk.home)
        .args([
            "--mode=ecj",
            "-21",
            "-cp",
            "../lib",
            "-d",
            "none",
            "-proceedOnError",
        ])
        .args(units.iter().map(|(name, _)| *name))
        .output()
        .unwrap();
    let text = decode(&output.stdout) + &decode(&output.stderr);
    Some(normalize_paths(text, &root.join("src")))
}

#[test]
fn missing_supertype_of_binary_qualifier_is_reported_like_ecj() {
    for (units, expected) in [
        (&[("X.java", MISSING_BOUND_X)][..], MISSING_BOUND_OUT_X),
        (&[("C2.java", MISSING_BOUND_C2)][..], MISSING_BOUND_OUT_C2),
        (
            &[("X.java", MISSING_BOUND_X), ("Y.java", MISSING_BOUND_Y)][..],
            MISSING_BOUND_OUT_X_Y,
        ),
    ] {
        let Some(text) = missing_bound_ecj_output(units) else {
            return;
        };
        assert_eq!(text, expected, "{units:?}");
    }
}

#[test]
fn missing_supertypes_of_local_classes_follow_body_order_like_ecj() {
    for (units, expected) in [
        (
            &[("L1.java", MISSING_BOUND_L1), ("L2.java", MISSING_BOUND_L2)][..],
            MISSING_BOUND_OUT_L1_L2,
        ),
        (
            &[("L2.java", MISSING_BOUND_L2), ("L1.java", MISSING_BOUND_L1)][..],
            MISSING_BOUND_OUT_L2_L1,
        ),
        (&[("L3.java", MISSING_BOUND_L3)][..], MISSING_BOUND_OUT_L3),
        (
            &[("U1.java", MISSING_BOUND_U1), ("U2.java", MISSING_BOUND_U2)][..],
            MISSING_BOUND_OUT_U1_U2,
        ),
    ] {
        let Some(text) = missing_bound_ecj_output(units) else {
            return;
        };
        assert_eq!(text, expected, "{units:?}");
    }
}

const MISSING_BOUND_C2: &str = r#"class C2 extends pd.B.Inner {}
"#;

const MISSING_BOUND_L1: &str = r#"class L1 {
    void m() {
        class L extends pd.B {}
        new L();
    }
    int f() {
        int unused;
    }
}
"#;

const MISSING_BOUND_L2: &str = r#"class L2 {
    void m() {
        class L extends pd.B {}
    }
    int f() {
    }
}
"#;

const MISSING_BOUND_L3: &str = r#"class L3 {
    void m() {
        class L {
            class N extends pd.B {}
        }
    }
    int f() {
    }
}
"#;

const MISSING_BOUND_U1: &str = r#"class U1 {
    void m() {
        pd.G.use();
        pd.G<String> g = null;
    }
}
"#;

const MISSING_BOUND_U2: &str = r#"class U2 {
    void m() {
        class L extends pd.B {}
        new L();
    }
}
"#;

const MISSING_BOUND_X: &str = r#"class X extends pd.B.Inner {}
"#;

const MISSING_BOUND_Y: &str = r#"class Y extends pd.D {}
"#;

const MISSING_BOUND_OUT_X: &str = r#"----------
1. ERROR in X.java (at line 1)
	class X extends pd.B.Inner {}
	^
The type pc.M cannot be resolved. It is indirectly referenced from required type pd.B
----------
2. ERROR in X.java (at line 1)
	class X extends pd.B.Inner {}
	      ^
The hierarchy of the type X is inconsistent
----------
2 problems (2 errors)
"#;

const MISSING_BOUND_OUT_C2: &str = r#"----------
1. ERROR in C2.java (at line 1)
	class C2 extends pd.B.Inner {}
	^
The type pc.M cannot be resolved. It is indirectly referenced from required type pd.B
----------
2. ERROR in C2.java (at line 1)
	class C2 extends pd.B.Inner {}
	      ^^
The hierarchy of the type C2 is inconsistent
----------
2 problems (2 errors)
"#;

const MISSING_BOUND_OUT_X_Y: &str = r#"----------
1. ERROR in X.java (at line 1)
	class X extends pd.B.Inner {}
	^
The type pc.M cannot be resolved. It is indirectly referenced from required type pd.B
----------
2. ERROR in X.java (at line 1)
	class X extends pd.B.Inner {}
	      ^
The hierarchy of the type X is inconsistent
----------
----------
3. ERROR in Y.java (at line 1)
	class Y extends pd.D {}
	      ^
The hierarchy of the type Y is inconsistent
----------
3 problems (3 errors)
"#;

const MISSING_BOUND_OUT_L1_L2: &str = r#"----------
1. ERROR in L1.java (at line 1)
	class L1 {
	^
The type pc.M cannot be resolved. It is indirectly referenced from required type pd.B
----------
2. ERROR in L1.java (at line 3)
	class L extends pd.B {}
	      ^
The hierarchy of the type L is inconsistent
----------
----------
3. ERROR in L2.java (at line 3)
	class L extends pd.B {}
	      ^
The hierarchy of the type L is inconsistent
----------
4. ERROR in L2.java (at line 5)
	int f() {
	    ^^^
This method must return a result of type int
----------
4 problems (4 errors)
"#;

const MISSING_BOUND_OUT_L2_L1: &str = r#"----------
1. ERROR in L2.java (at line 1)
	class L2 {
	^
The type pc.M cannot be resolved. It is indirectly referenced from required type pd.B
----------
2. ERROR in L2.java (at line 3)
	class L extends pd.B {}
	      ^
The hierarchy of the type L is inconsistent
----------
----------
3. ERROR in L1.java (at line 3)
	class L extends pd.B {}
	      ^
The hierarchy of the type L is inconsistent
----------
4. ERROR in L1.java (at line 6)
	int f() {
	    ^^^
This method must return a result of type int
----------
4 problems (4 errors)
"#;

const MISSING_BOUND_OUT_L3: &str = r#"----------
1. ERROR in L3.java (at line 1)
	class L3 {
	^
The type pc.M cannot be resolved. It is indirectly referenced from required type pd.B
----------
2. ERROR in L3.java (at line 4)
	class N extends pd.B {}
	      ^
The hierarchy of the type N is inconsistent
----------
2 problems (2 errors)
"#;

const MISSING_BOUND_OUT_U1_U2: &str = r#"----------
1. ERROR in U1.java (at line 1)
	class U1 {
	^
The type pc.M cannot be resolved. It is indirectly referenced from required type pd.G
----------
2. ERROR in U1.java (at line 4)
	pd.G<String> g = null;
	     ^^^^^^
Bound mismatch: The type String is not a valid substitute for the bounded parameter <T extends M> of the type G<T>
----------
----------
3. ERROR in U2.java (at line 3)
	class L extends pd.B {}
	      ^
The hierarchy of the type L is inconsistent
----------
3 problems (3 errors)
"#;

#[test]
fn missing_supertypes_of_nested_local_and_qualified_classes_like_ecj() {
    for (units, expected) in [
        (
            &[("Y1.java", MISSING_BOUND_Y1), ("X1.java", MISSING_BOUND_X1)][..],
            MISSING_BOUND_OUT_Y1_X1,
        ),
        (
            &[("X1.java", MISSING_BOUND_X1), ("Y1.java", MISSING_BOUND_Y1)][..],
            MISSING_BOUND_OUT_X1_Y1,
        ),
        (
            &[("Y2.java", MISSING_BOUND_Y2), ("X1.java", MISSING_BOUND_X1)][..],
            MISSING_BOUND_OUT_Y2_X1,
        ),
        (&[("P1.java", MISSING_BOUND_P1)][..], MISSING_BOUND_OUT_P1),
        (&[("P2.java", MISSING_BOUND_P2)][..], MISSING_BOUND_OUT_P2),
        (
            &[("P3.java", MISSING_BOUND_P3), ("P4.java", MISSING_BOUND_P4)][..],
            MISSING_BOUND_OUT_P3_P4,
        ),
        (
            &[("P4.java", MISSING_BOUND_P4), ("P3.java", MISSING_BOUND_P3)][..],
            MISSING_BOUND_OUT_P4_P3,
        ),
        (&[("P5.java", MISSING_BOUND_P5)][..], MISSING_BOUND_OUT_P5),
        (&[("P6.java", MISSING_BOUND_P6)][..], MISSING_BOUND_OUT_P6),
    ] {
        let Some(text) = missing_bound_ecj_output(units) else {
            return;
        };
        assert_eq!(text, expected, "{units:?}");
    }
}

const MISSING_BOUND_P1: &str = r#"class P1 {
    void m() {
        class L {
            Object f = pd.G.use();
            class Inner extends pd.B {}
        }
    }
    int f() {
    }
}
"#;

const MISSING_BOUND_P2: &str = r#"class P2 {
    void m() {
        class L1 extends pd.B {}
        class L2 extends pd.E {}
    }
    int f() {
    }
}
"#;

const MISSING_BOUND_P3: &str = r#"class P3 extends pd.D {}
"#;

const MISSING_BOUND_P4: &str = r#"class P4 extends pd.B.Inner {}
"#;

const MISSING_BOUND_P5: &str = r#"class P5 {
    void m() {
        class L1 {}
        class L2 extends L1 {}
        class L3 extends pd.B {}
    }
    int f() {
    }
}
"#;

const MISSING_BOUND_P6: &str = r#"class P6 {
    void m() {
        class L extends pd.D {}
    }
}
class P7 extends pd.B {}
"#;

const MISSING_BOUND_OUT_P1: &str = r#"----------
1. ERROR in P1.java (at line 1)
	class P1 {
	^
The type pc.M cannot be resolved. It is indirectly referenced from required type pd.B
----------
2. ERROR in P1.java (at line 4)
	Object f = pd.G.use();
	           ^^^^^^^^^^
Type mismatch: cannot convert from void to Object
----------
3. ERROR in P1.java (at line 5)
	class Inner extends pd.B {}
	      ^^^^^
The hierarchy of the type Inner is inconsistent
----------
3 problems (3 errors)
"#;

const MISSING_BOUND_OUT_P2: &str = r#"----------
1. ERROR in P2.java (at line 1)
	class P2 {
	^
The type pc.M cannot be resolved. It is indirectly referenced from required type pd.B
----------
2. ERROR in P2.java (at line 1)
	class P2 {
	^
The type pc.N cannot be resolved. It is indirectly referenced from required type pd.E
----------
3. ERROR in P2.java (at line 3)
	class L1 extends pd.B {}
	      ^^
The hierarchy of the type L1 is inconsistent
----------
4. ERROR in P2.java (at line 4)
	class L2 extends pd.E {}
	      ^^
The hierarchy of the type L2 is inconsistent
----------
4 problems (4 errors)
"#;

const MISSING_BOUND_OUT_P3_P4: &str = r#"----------
1. ERROR in P3.java (at line 1)
	class P3 extends pd.D {}
	      ^^
The hierarchy of the type P3 is inconsistent
----------
----------
2. ERROR in P4.java (at line 1)
	class P4 extends pd.B.Inner {}
	      ^^
The hierarchy of the type P4 is inconsistent
----------
2 problems (2 errors)
"#;

const MISSING_BOUND_OUT_P4_P3: &str = r#"----------
1. ERROR in P4.java (at line 1)
	class P4 extends pd.B.Inner {}
	^
The type pc.M cannot be resolved. It is indirectly referenced from required type pd.B
----------
2. ERROR in P4.java (at line 1)
	class P4 extends pd.B.Inner {}
	      ^^
The hierarchy of the type P4 is inconsistent
----------
----------
3. ERROR in P3.java (at line 1)
	class P3 extends pd.D {}
	      ^^
The hierarchy of the type P3 is inconsistent
----------
3 problems (3 errors)
"#;

const MISSING_BOUND_OUT_P5: &str = r#"----------
1. ERROR in P5.java (at line 1)
	class P5 {
	^
The type pc.M cannot be resolved. It is indirectly referenced from required type pd.B
----------
2. ERROR in P5.java (at line 5)
	class L3 extends pd.B {}
	      ^^
The hierarchy of the type L3 is inconsistent
----------
2 problems (2 errors)
"#;

const MISSING_BOUND_OUT_P6: &str = r#"----------
1. ERROR in P6.java (at line 1)
	class P6 {
	^
The type pc.M cannot be resolved. It is indirectly referenced from required type pd.B
----------
2. ERROR in P6.java (at line 3)
	class L extends pd.D {}
	      ^
The hierarchy of the type L is inconsistent
----------
3. ERROR in P6.java (at line 6)
	class P7 extends pd.B {}
	      ^^
The hierarchy of the type P7 is inconsistent
----------
3 problems (3 errors)
"#;

const MISSING_BOUND_Y1: &str = r#"class Y extends X {}
"#;

const MISSING_BOUND_X1: &str = r#"class X extends pd.B {}
"#;

const MISSING_BOUND_Y2: &str = r#"class Y2 {
    void m() {
        class L extends X {}
    }
    int f() {
    }
}
"#;

const MISSING_BOUND_OUT_Y1_X1: &str = r#"----------
1. ERROR in Y1.java (at line 1)
	class Y extends X {}
	^
The type pc.M cannot be resolved. It is indirectly referenced from required type pd.B
----------
2. ERROR in Y1.java (at line 1)
	class Y extends X {}
	      ^
The hierarchy of the type Y is inconsistent
----------
----------
3. ERROR in X1.java (at line 1)
	class X extends pd.B {}
	      ^
The hierarchy of the type X is inconsistent
----------
3 problems (3 errors)
"#;

const MISSING_BOUND_OUT_X1_Y1: &str = r#"----------
1. ERROR in X1.java (at line 1)
	class X extends pd.B {}
	^
The type pc.M cannot be resolved. It is indirectly referenced from required type pd.B
----------
2. ERROR in X1.java (at line 1)
	class X extends pd.B {}
	      ^
The hierarchy of the type X is inconsistent
----------
----------
3. ERROR in Y1.java (at line 1)
	class Y extends X {}
	      ^
The hierarchy of the type Y is inconsistent
----------
3 problems (3 errors)
"#;

const MISSING_BOUND_OUT_Y2_X1: &str = r#"----------
1. ERROR in Y2.java (at line 3)
	class L extends X {}
	      ^
The hierarchy of the type L is inconsistent
----------
2. ERROR in Y2.java (at line 5)
	int f() {
	    ^^^
This method must return a result of type int
----------
----------
3. ERROR in X1.java (at line 1)
	class X extends pd.B {}
	^
The type pc.M cannot be resolved. It is indirectly referenced from required type pd.B
----------
4. ERROR in X1.java (at line 1)
	class X extends pd.B {}
	      ^
The hierarchy of the type X is inconsistent
----------
4 problems (4 errors)
"#;

#[test]
fn missing_binary_superclass_behind_found_member_is_silent_like_ecj() {
    for (first, first_text, expected) in [
        ("X2c.java", MISSING_RECOVERY_X2C, MISSING_RECOVERY_X2C_OUT),
        ("X6c.java", MISSING_RECOVERY_X6C, MISSING_RECOVERY_X6C_OUT),
    ] {
        let Some(text) = missing_superclass_ecj_output(
            "binary-missing-superclass-recovery",
            &["lib/pd"],
            &[(first, first_text), ("Y2.java", MISSING_RECOVERY_Y2)],
            &[],
        ) else {
            return;
        };
        assert_eq!(text, expected, "{first}");
    }
}

#[test]
fn missing_binary_superclass_in_resolution_drops_flow_errors_like_ecj() {
    let Some(text) = missing_superclass_ecj_output(
        "binary-missing-superclass-args",
        &["lib/pd"],
        &[("R1.java", MISSING_SUPERCLASS_R1)],
        &[],
    ) else {
        return;
    };
    assert_eq!(text, MISSING_SUPERCLASS_R1_OUT);
}

#[test]
fn missing_binary_superclass_in_analysis_keeps_flow_errors_like_ecj() {
    let Some(text) = missing_superclass_ecj_output(
        "binary-missing-superclass-args",
        &["lib/pd"],
        &[("R2.java", MISSING_SUPERCLASS_R2)],
        &[],
    ) else {
        return;
    };
    assert_eq!(text, MISSING_SUPERCLASS_R2_OUT);
}

const MISSING_SUPERCLASS_ARGS: &str = r#"----------
1. ERROR in S1.java (at line 1)
	class S1 {
	^
The type pc.A1 cannot be resolved. It is indirectly referenced from required type pd.E1
----------
----------
2. ERROR in S2.java (at line 1)
	class S2 {
	^
The type pc.A2 cannot be resolved. It is indirectly referenced from required type pd.E2
----------
----------
3. ERROR in S4.java (at line 3)
	c.take(() -> {
            undefinedA++;
        });
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
The type pc.A3 cannot be resolved. It is indirectly referenced from required type pd.E3
----------
4. ERROR in S4.java (at line 4)
	undefinedA++;
	^^^^^^^^^^
undefinedA cannot be resolved to a variable
----------
5. ERROR in S4.java (at line 7)
	undefinedB++;
	^^^^^^^^^^
undefinedB cannot be resolved to a variable
----------
6. ERROR in S4.java (at line 8)
	return x.nope();
	         ^^^^
The method nope() is undefined for the type String
----------
7. ERROR in S4.java (at line 10)
	c.take2(s -> s.nope());
	               ^^^^
The method nope() is undefined for the type String
----------
8. ERROR in S4.java (at line 12)
	int q = "s";
	        ^^^
Type mismatch: cannot convert from String to int
----------
8 problems (8 errors)
"#;

const MISSING_SUPERCLASS_R1: &str = r#"class R1 {
    void a(pd.E4 c) {
        c.foo();
    }

    void b() {
        int z;
        System.out.println(z);
    }

    void d() {
        int unused = 1;
    }
}
"#;

const MISSING_SUPERCLASS_R1_OUT: &str = r#"----------
1. ERROR in R1.java (at line 3)
	c.foo();
	^^^^^^^
The type pc.A4 cannot be resolved. It is indirectly referenced from required type pd.E4
----------
2. ERROR in R1.java (at line 3)
	c.foo();
	  ^^^
The method foo() is undefined for the type E4
----------
2 problems (2 errors)
"#;

const MISSING_SUPERCLASS_R2: &str = r#"class R2 {
    void b() {
        int z;
        System.out.println(z);
    }

    void a(pd.E2 c) {
        c.m();
        int w;
        System.out.println(w);
    }

    void d() {
        int unused = 1;
    }
}
"#;

const MISSING_SUPERCLASS_R2_OUT: &str = r#"----------
1. ERROR in R2.java (at line 1)
	class R2 {
	^
The type pc.A2 cannot be resolved. It is indirectly referenced from required type pd.E2
----------
2. ERROR in R2.java (at line 4)
	System.out.println(z);
	                   ^
The local variable z may not have been initialized
----------
3. ERROR in R2.java (at line 10)
	System.out.println(w);
	                   ^
The local variable w may not have been initialized
----------
3 problems (3 errors)
"#;

const MISSING_RECOVERY_X1: &str = r#"class X1 {
    void t(pd.E1 e1, pd.E2 e2) { e1.foo(); e2.bar(); }
}
"#;

const MISSING_RECOVERY_X1_OUT: &str = r#"----------
1. ERROR in X1.java (at line 2)
	void t(pd.E1 e1, pd.E2 e2) { e1.foo(); e2.bar(); }
	                             ^^^^^^^^
The type pc.M1 cannot be resolved. It is indirectly referenced from required type pd.E1
----------
2. ERROR in X1.java (at line 2)
	void t(pd.E1 e1, pd.E2 e2) { e1.foo(); e2.bar(); }
	                                ^^^
The method foo() is undefined for the type E1
----------
3. ERROR in X1.java (at line 2)
	void t(pd.E1 e1, pd.E2 e2) { e1.foo(); e2.bar(); }
	                                       ^^^^^^^^
The type pc.M2 cannot be resolved. It is indirectly referenced from required type pd.E2
----------
4. ERROR in X1.java (at line 2)
	void t(pd.E1 e1, pd.E2 e2) { e1.foo(); e2.bar(); }
	                                          ^^^
The method bar() is undefined for the type E2
----------
4 problems (4 errors)
"#;

const MISSING_RECOVERY_X2C: &str = r#"class X2c {
    int t() { return pd.F.c().f; }
}
"#;

const MISSING_RECOVERY_X2C_OUT: &str = r#"----------
1. ERROR in Y2.java (at line 2)
	void u(pd.E1 e) { e.foo(); }
	                    ^^^
The method foo() is undefined for the type E1
----------
1 problem (1 error)
"#;

const MISSING_RECOVERY_X6C: &str = r#"class X6c {
    void t() { pd.F.c().m("x"); }
}
"#;

const MISSING_RECOVERY_X6C_OUT: &str = r#"----------
1. ERROR in Y2.java (at line 2)
	void u(pd.E1 e) { e.foo(); }
	                    ^^^
The method foo() is undefined for the type E1
----------
1 problem (1 error)
"#;

const MISSING_RECOVERY_Y2: &str = r#"class Y2 {
    void u(pd.E1 e) { e.foo(); }
}
"#;

#[test]
fn source_path_files_missing_their_class_are_unresolved_like_ecj() {
    let sp = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/errors/sourcepath-bad-file-qualified/sp"
    );
    let Some(text) = ecj_output(
        "package pc;\nclass R extends A {\n    A a;\n    pc.A b;\n    Object o = new A();\n    void m() {\n        A.foo();\n        Z.foo();\n    }\n}\n",
        &["-sourcepath", sp],
    ) else {
        return;
    };
    assert_eq!(
        text,
        "----------\n\
1. ERROR in R.java (at line 2)\n\
\tclass R extends A {\n\
\t                ^\n\
A cannot be resolved to a type\n\
----------\n\
2. ERROR in R.java (at line 3)\n\
\tA a;\n\
\t^\n\
A cannot be resolved to a type\n\
----------\n\
3. ERROR in R.java (at line 4)\n\
\tpc.A b;\n\
\t^^^^\n\
pc.A cannot be resolved to a type\n\
----------\n\
4. ERROR in R.java (at line 5)\n\
\tObject o = new A();\n\
\t               ^\n\
A cannot be resolved to a type\n\
----------\n\
5. ERROR in R.java (at line 7)\n\
\tA.foo();\n\
\t^\n\
A cannot be resolved\n\
----------\n\
6. ERROR in R.java (at line 8)\n\
\tZ.foo();\n\
\t^\n\
Z cannot be resolved\n\
----------\n\
6 problems (6 errors)\n"
    );
}

#[test]
fn source_path_files_missing_their_class_behind_variable_names_like_ecj() {
    let sp = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/errors/sourcepath-bad-file-qualified/sp"
    );
    let Some(text) = ecj_output(
        "package pc;\nclass R {\n    int x = A.f;\n    int y = A;\n}\n",
        &["-sourcepath", sp],
    ) else {
        return;
    };
    assert_eq!(
        text,
        "----------\n\
1. ERROR in R.java (at line 3)\n\
\tint x = A.f;\n\
\t        ^\n\
A cannot be resolved to a variable\n\
----------\n\
2. ERROR in R.java (at line 4)\n\
\tint y = A;\n\
\t        ^\n\
A cannot be resolved to a variable\n\
----------\n\
2 problems (2 errors)\n"
    );
}

#[test]
fn lazily_attributed_names_inside_call_receivers_stay_variables_like_ecj() {
    let Some(text) = ecj_output(LAZY_RECEIVER_NAMES, &[]) else {
        return;
    };
    assert_eq!(text, LAZY_RECEIVER_NAMES_OUT);
}

const LAZY_RECEIVER_NAMES: &str = r#"class R {
    void m() { X.length(); }
    static final String X = "a" + Y;
}
class S {
    void m() { R.X.length(); Q.m(); }
}
class T {
    int k = U.X.length();
}
class U {
    static final String X = "b" + Z;
}
"#;

const LAZY_RECEIVER_NAMES_OUT: &str = r#"----------
1. ERROR in R.java (at line 3)
	static final String X = "a" + Y;
	                              ^
Y cannot be resolved to a variable
----------
2. ERROR in R.java (at line 6)
	void m() { R.X.length(); Q.m(); }
	                         ^
Q cannot be resolved
----------
3. ERROR in R.java (at line 12)
	static final String X = "b" + Z;
	                              ^
Z cannot be resolved to a variable
----------
3 problems (3 errors)
"#;

#[test]
fn erroneous_call_arguments_skip_method_lookup_errors_like_ecj() {
    let Some(text) = ecj_output(ERRONEOUS_CALL_ARGUMENTS, &[]) else {
        return;
    };
    assert_eq!(text, ERRONEOUS_CALL_ARGUMENTS_OUT);
}

const ERRONEOUS_CALL_ARGUMENTS: &str = r#"import java.util.*;

class R {
    void m(String s) {}

    private void priv(String s) {}

    void t(Nope x, List<Nope> l, Nope[] a) {
        foo(nope);
        foo(nope, 1);
        m(nope);
        this.bar(nope.x);
        new R().baz(1, nope);
        R.qux(nope);
        new R(nope);
        new Undef2(nope);
        m(nope, 2);
        foo(x);
        foo(l);
        foo(a);
        int y = undefined(1) + foo(nope);
        foo(undefined2(1));
        foo(new Nope());
        foo((Nope) null);
        foo((List<Nope>) null, 1, "a");
        this.<Nope>foo();
        this.<List<Nope>>foo();
        this.<String>gen2(nope);
        foo(String::valueOf, java.util.List::<String>of, ArrayList::new);
    }
}

class C {
    void t() {
        new R().priv(nope);
    }
}
"#;

const ERRONEOUS_CALL_ARGUMENTS_OUT: &str = r#"----------
1. ERROR in R.java (at line 8)
	void t(Nope x, List<Nope> l, Nope[] a) {
	       ^^^^
Nope cannot be resolved to a type
----------
2. ERROR in R.java (at line 8)
	void t(Nope x, List<Nope> l, Nope[] a) {
	                    ^^^^
Nope cannot be resolved to a type
----------
3. ERROR in R.java (at line 8)
	void t(Nope x, List<Nope> l, Nope[] a) {
	                             ^^^^
Nope cannot be resolved to a type
----------
4. ERROR in R.java (at line 9)
	foo(nope);
	    ^^^^
nope cannot be resolved to a variable
----------
5. ERROR in R.java (at line 10)
	foo(nope, 1);
	    ^^^^
nope cannot be resolved to a variable
----------
6. ERROR in R.java (at line 11)
	m(nope);
	  ^^^^
nope cannot be resolved to a variable
----------
7. ERROR in R.java (at line 12)
	this.bar(nope.x);
	         ^^^^
nope cannot be resolved to a variable
----------
8. ERROR in R.java (at line 13)
	new R().baz(1, nope);
	               ^^^^
nope cannot be resolved to a variable
----------
9. ERROR in R.java (at line 14)
	R.qux(nope);
	      ^^^^
nope cannot be resolved to a variable
----------
10. ERROR in R.java (at line 15)
	new R(nope);
	      ^^^^
nope cannot be resolved to a variable
----------
11. ERROR in R.java (at line 16)
	new Undef2(nope);
	    ^^^^^^
Undef2 cannot be resolved to a type
----------
12. ERROR in R.java (at line 16)
	new Undef2(nope);
	           ^^^^
nope cannot be resolved to a variable
----------
13. ERROR in R.java (at line 17)
	m(nope, 2);
	  ^^^^
nope cannot be resolved to a variable
----------
14. ERROR in R.java (at line 21)
	int y = undefined(1) + foo(nope);
	        ^^^^^^^^^
The method undefined(int) is undefined for the type R
----------
15. ERROR in R.java (at line 21)
	int y = undefined(1) + foo(nope);
	                           ^^^^
nope cannot be resolved to a variable
----------
16. ERROR in R.java (at line 22)
	foo(undefined2(1));
	    ^^^^^^^^^^
The method undefined2(int) is undefined for the type R
----------
17. ERROR in R.java (at line 23)
	foo(new Nope());
	        ^^^^
Nope cannot be resolved to a type
----------
18. ERROR in R.java (at line 24)
	foo((Nope) null);
	^^^
The method foo(Nope) is undefined for the type R
----------
19. ERROR in R.java (at line 24)
	foo((Nope) null);
	     ^^^^
Nope cannot be resolved to a type
----------
20. ERROR in R.java (at line 25)
	foo((List<Nope>) null, 1, "a");
	^^^
The method foo(List<Nope>, int, String) is undefined for the type R
----------
21. ERROR in R.java (at line 25)
	foo((List<Nope>) null, 1, "a");
	          ^^^^
Nope cannot be resolved to a type
----------
22. ERROR in R.java (at line 26)
	this.<Nope>foo();
	      ^^^^
Nope cannot be resolved to a type
----------
23. ERROR in R.java (at line 26)
	this.<Nope>foo();
	           ^^^
The method foo() is undefined for the type R
----------
24. ERROR in R.java (at line 27)
	this.<List<Nope>>foo();
	           ^^^^
Nope cannot be resolved to a type
----------
25. ERROR in R.java (at line 27)
	this.<List<Nope>>foo();
	                 ^^^
The method foo() is undefined for the type R
----------
26. ERROR in R.java (at line 28)
	this.<String>gen2(nope);
	                  ^^^^
nope cannot be resolved to a variable
----------
27. ERROR in R.java (at line 29)
	foo(String::valueOf, java.util.List::<String>of, ArrayList::new);
	^^^
The method foo(String::valueOf, java.util.List::<String>of, ArrayList::new) is undefined for the type R
----------
28. ERROR in R.java (at line 35)
	new R().priv(nope);
	             ^^^^
nope cannot be resolved to a variable
----------
28 problems (28 errors)
"#;

#[test]
fn undefined_method_arguments_print_like_ecj() {
    let Some(text) = ecj_output(UNDEFINED_METHOD_ARGUMENTS, &[]) else {
        return;
    };
    assert_eq!(text, UNDEFINED_METHOD_ARGUMENTS_OUT);
}

const UNDEFINED_METHOD_ARGUMENTS: &str = r#"import java.util.*;
@interface Ann {}
class R {
    void t(boolean b, Object x) {
        foo((List<? extends Number> l) -> 1);
        foo(new R()::bar);
        foo(((Object) x)::toString);
        foo((final String s) -> 1);
        foo((@Ann String s) -> 1);
        foo((final @Ann String s, int i) -> 1);
        foo(((Nope) null));
        foo((Nope[]) null);
        foo((Nope) (Nope) null);
        foo(nope2 == null ? null : null);
        foo(java.util.List :: of);
        foo(int[]::clone);
        foo(String[]::new);
        foo(super::toString);
        foo(this::toString);
        foo((x1, y1) -> 1);
        foo((var x2) -> 1);
        foo((int[] a, String... r) -> 1);
    }
}
"#;

const UNDEFINED_METHOD_ARGUMENTS_OUT: &str = r#"----------
1. ERROR in R.java (at line 5)
	foo((List<? extends Number> l) -> 1);
	^^^
The method foo((List<? extends Number> l) -> {}) is undefined for the type R
----------
2. ERROR in R.java (at line 6)
	foo(new R()::bar);
	^^^
The method foo(new R()::bar) is undefined for the type R
----------
3. ERROR in R.java (at line 7)
	foo(((Object) x)::toString);
	^^^
The method foo(((Object) x)::toString) is undefined for the type R
----------
4. ERROR in R.java (at line 8)
	foo((final String s) -> 1);
	^^^
The method foo((final String s) -> {}) is undefined for the type R
----------
5. ERROR in R.java (at line 9)
	foo((@Ann String s) -> 1);
	^^^
The method foo((@Ann String s) -> {}) is undefined for the type R
----------
6. ERROR in R.java (at line 10)
	foo((final @Ann String s, int i) -> 1);
	^^^
The method foo((final @Ann String s, int i) -> {}) is undefined for the type R
----------
7. ERROR in R.java (at line 11)
	foo(((Nope) null));
	^^^
The method foo(Nope) is undefined for the type R
----------
8. ERROR in R.java (at line 11)
	foo(((Nope) null));
	      ^^^^
Nope cannot be resolved to a type
----------
9. ERROR in R.java (at line 12)
	foo((Nope[]) null);
	^^^
The method foo(Nope[]) is undefined for the type R
----------
10. ERROR in R.java (at line 12)
	foo((Nope[]) null);
	     ^^^^
Nope cannot be resolved to a type
----------
11. ERROR in R.java (at line 13)
	foo((Nope) (Nope) null);
	^^^
The method foo(Nope) is undefined for the type R
----------
12. ERROR in R.java (at line 13)
	foo((Nope) (Nope) null);
	     ^^^^
Nope cannot be resolved to a type
----------
13. ERROR in R.java (at line 13)
	foo((Nope) (Nope) null);
	            ^^^^
Nope cannot be resolved to a type
----------
14. ERROR in R.java (at line 14)
	foo(nope2 == null ? null : null);
	    ^^^^^
nope2 cannot be resolved to a variable
----------
15. ERROR in R.java (at line 15)
	foo(java.util.List :: of);
	^^^
The method foo(java.util.List::of) is undefined for the type R
----------
16. ERROR in R.java (at line 16)
	foo(int[]::clone);
	^^^
The method foo(int[]::clone) is undefined for the type R
----------
17. ERROR in R.java (at line 17)
	foo(String[]::new);
	^^^
The method foo(String[]::new) is undefined for the type R
----------
18. ERROR in R.java (at line 18)
	foo(super::toString);
	^^^
The method foo(super::toString) is undefined for the type R
----------
19. ERROR in R.java (at line 19)
	foo(this::toString);
	^^^
The method foo(this::toString) is undefined for the type R
----------
20. ERROR in R.java (at line 20)
	foo((x1, y1) -> 1);
	^^^
The method foo((<no type> x1, <no type> y1) -> {}) is undefined for the type R
----------
21. ERROR in R.java (at line 21)
	foo((var x2) -> 1);
	^^^
The method foo((var x2) -> {}) is undefined for the type R
----------
22. ERROR in R.java (at line 22)
	foo((int[] a, String... r) -> 1);
	^^^
The method foo((int[] a, String... r) -> {}) is undefined for the type R
----------
22 problems (22 errors)
"#;

#[test]
fn explicit_source_path_files_missing_their_class_are_unresolved_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let pc = work.path().join("src/pc");
    std::fs::create_dir_all(&pc).unwrap();
    std::fs::write(pc.join("Q.java"), "package pc;\nclass Nope {}\n").unwrap();
    std::fs::write(pc.join("B.java"), "package pc;\nclass B { Q q; }\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--mode=ecj", "-21", "-d", "none", "-sourcepath", "src"])
        .args(["src/pc/Q.java", "src/pc/B.java"])
        .output()
        .unwrap();
    let text = normalize_paths(
        decode(&output.stdout) + &decode(&output.stderr),
        work.path(),
    );
    assert_eq!(
        text,
        "----------\n\
1. ERROR in src/pc/B.java (at line 2)\n\
\tclass B { Q q; }\n\
\t          ^\n\
Q cannot be resolved to a type\n\
----------\n\
1 problem (1 error)\n"
    );
}

#[test]
fn abstract_overload_with_substituted_parameter_stays_ambiguous_in_ecj_mode() {
    let source = "import java.util.Map;
class PermissionHelper {}
abstract class Tool<P, O> {
    public O apply(PermissionHelper h, Map<String, Object> m) { return null; }
    public abstract O apply(PermissionHelper h, P p);
}
class T {
    static <X> X any() { return null; }
    static PermissionHelper eq(PermissionHelper p) { return p; }
    void test(Tool<Map<String, Object>, String> t) {
        String s = t.apply(eq(new PermissionHelper()), any());
    }
}
";
    let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "The method apply(PermissionHelper, Map<String,Object>) is ambiguous for the type Tool<Map<String,Object>,String>"
        ]
    );
}

#[test]
fn diamond_annotated_type_parameter_bounds_read_like_ecj() {
    ecj_exact(
        r#"import java.lang.annotation.*;
@Target(ElementType.TYPE_USE) @interface TA {}
class Sub { static class Inner<X> {} static class Plain {} }
class A<T extends @TA Sub.Inner<> > { void m(T t) {} }
class B<T extends @TA Sub.Inner<String,String>> { void m(T t) {} }
class C<T extends @TA Sub.Plain<> > { void m(T t) {} }
class D<T extends @TA java.util.List<String>> { void m(T t) {} }
class E<T extends java.util.List<@TA Sub.Inner<> >> { void m(T t) {} }
class F<T extends @TA Sub.Inner<>> { void m(T t) {} }
class G<@TA T extends Sub.Inner<>> { void m() {} }
class H { <T extends @TA Sub.Inner<>> void m() {} }
class I { <T extends @TA Sub.Inner<>> int m() { return 0; } }
class J<T extends java.@TA util.List<String>> { void m(T t) {} }
class K<T extends java.@TA util.List<Sub.Inner<> > > { void m(T t) {} }
class L<T extends @TA java.lang.String<String>> { void m(T t) {} }
class M<T extends @TA Missing<> > { void m(T t) {} }
"#,
        r#"----------
1. ERROR in T.java (at line 4)
	class A<T extends @TA Sub.Inner<> > { void m(T t) {} }
	                  ^^^
Type annotations are not allowed on type names used to access static members
----------
2. ERROR in T.java (at line 4)
	class A<T extends @TA Sub.Inner<> > { void m(T t) {} }
	                  ^^^^^^^^^^^^^
Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <>
----------
3. ERROR in T.java (at line 5)
	class B<T extends @TA Sub.Inner<String,String>> { void m(T t) {} }
	                  ^^^
Type annotations are not allowed on type names used to access static members
----------
4. ERROR in T.java (at line 5)
	class B<T extends @TA Sub.Inner<String,String>> { void m(T t) {} }
	                  ^^^^^^^^^^^^^
Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <String, String>
----------
5. ERROR in T.java (at line 6)
	class C<T extends @TA Sub.Plain<> > { void m(T t) {} }
	                  ^^^
Type annotations are not allowed on type names used to access static members
----------
6. ERROR in T.java (at line 6)
	class C<T extends @TA Sub.Plain<> > { void m(T t) {} }
	                      ^^^^^^^^^
The type Sub.Plain is not generic; it cannot be parameterized with arguments <>
----------
7. ERROR in T.java (at line 7)
	class D<T extends @TA java.util.List<String>> { void m(T t) {} }
	                  ^^^
Illegally placed annotation: type annotations must directly precede the simple name of the type they are meant to affect (or the [] for arrays)
----------
8. ERROR in T.java (at line 8)
	class E<T extends java.util.List<@TA Sub.Inner<> >> { void m(T t) {} }
	                                 ^^^
Type annotations are not allowed on type names used to access static members
----------
9. ERROR in T.java (at line 8)
	class E<T extends java.util.List<@TA Sub.Inner<> >> { void m(T t) {} }
	                                 ^^^^^^^^^^^^^
Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <>
----------
10. ERROR in T.java (at line 9)
	class F<T extends @TA Sub.Inner<>> { void m(T t) {} }
	                  ^^^
Type annotation is illegal for a method that returns void
----------
11. ERROR in T.java (at line 9)
	class F<T extends @TA Sub.Inner<>> { void m(T t) {} }
	                               ^
Syntax error on token "<", ? expected after this token
----------
12. ERROR in T.java (at line 10)
	class G<@TA T extends Sub.Inner<>> { void m() {} }
	                               ^
Syntax error on token "<", ? expected after this token
----------
13. ERROR in T.java (at line 11)
	class H { <T extends @TA Sub.Inner<>> void m() {} }
	                     ^^^
Type annotation is illegal for a method that returns void
----------
14. ERROR in T.java (at line 11)
	class H { <T extends @TA Sub.Inner<>> void m() {} }
	                                  ^
Syntax error on token "<", ? expected after this token
----------
15. ERROR in T.java (at line 12)
	class I { <T extends @TA Sub.Inner<>> int m() { return 0; } }
	                                  ^
Syntax error on token "<", ? expected after this token
----------
16. ERROR in T.java (at line 13)
	class J<T extends java.@TA util.List<String>> { void m(T t) {} }
	                       ^^^
Syntax error, type annotations are illegal here
----------
17. ERROR in T.java (at line 14)
	class K<T extends java.@TA util.List<Sub.Inner<> > > { void m(T t) {} }
	                       ^^^
Syntax error, type annotations are illegal here
----------
18. ERROR in T.java (at line 14)
	class K<T extends java.@TA util.List<Sub.Inner<> > > { void m(T t) {} }
	                                     ^^^^^^^^^
Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <>
----------
19. ERROR in T.java (at line 15)
	class L<T extends @TA java.lang.String<String>> { void m(T t) {} }
	                  ^^^
Illegally placed annotation: type annotations must directly precede the simple name of the type they are meant to affect (or the [] for arrays)
----------
20. ERROR in T.java (at line 15)
	class L<T extends @TA java.lang.String<String>> { void m(T t) {} }
	                      ^^^^^^^^^^^^^^^^
The type String is not generic; it cannot be parameterized with arguments <String>
----------
21. ERROR in T.java (at line 16)
	class M<T extends @TA Missing<> > { void m(T t) {} }
	                      ^^^^^^^
Missing cannot be resolved to a type
----------
21 problems (21 errors)
"#,
    );
}

#[test]
fn fused_throws_clause_recovers_like_ecj() {
    ecj_exact(
        r#"class Sub { static class Inner<X> {} }
class T {
    void m() throws java.util.List<Sub.Inner<>> {}
}
"#,
        r#"----------
1. ERROR in T.java (at line 2)
	class T {
	        ^
Syntax error, insert "}" to complete ClassBody
----------
2. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {}
	                                        ^
Syntax error on token "<", ? expected after this token
----------
3. ERROR in T.java (at line 4)
	}
	^
Syntax error on token "}", delete this token
----------
3 problems (3 errors)
"#,
    );
}

#[test]
fn diamond_foreach_conversion_mismatch_reads_like_ecj() {
    ecj_exact(
        r#"class Sub { static class Inner<X> {} static class Plain {} }
class Outer<A> { class Inner<B> {} }
class T {
    void m(Iterable<String> it, Outer<Integer> o) {
        for (Sub.Inner<> x : it) {}
        for (Sub.Inner<String,String> y : it) {}
        for (Sub.Plain<> z : it) {}
        for (Sub.Inner<>[] a : it) {}
        for (Outer<Integer>.Inner<> b : it) {}
    }
    void n(Iterable<String> it) {
        for (Object<> o : it) {}
        for (String<> s : it) {}
        for (Missing<> q : it) {}
    }
}
class V<U> {
    void m(Iterable<String> it) {
        for (U<> x : it) {}
    }
}
"#,
        r#"----------
1. ERROR in T.java (at line 5)
	for (Sub.Inner<> x : it) {}
	     ^^^^^^^^^
Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <>
----------
2. ERROR in T.java (at line 5)
	for (Sub.Inner<> x : it) {}
	                     ^^
Type mismatch: cannot convert from element type String to Sub.Inner<X>
----------
3. ERROR in T.java (at line 6)
	for (Sub.Inner<String,String> y : it) {}
	     ^^^^^^^^^
Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <String, String>
----------
4. ERROR in T.java (at line 6)
	for (Sub.Inner<String,String> y : it) {}
	                                  ^^
Type mismatch: cannot convert from element type String to Sub.Inner<X>
----------
5. ERROR in T.java (at line 7)
	for (Sub.Plain<> z : it) {}
	     ^^^^^^^^^
The type Sub.Plain is not generic; it cannot be parameterized with arguments <>
----------
6. ERROR in T.java (at line 7)
	for (Sub.Plain<> z : it) {}
	                     ^^
Type mismatch: cannot convert from element type String to Sub.Plain
----------
7. ERROR in T.java (at line 8)
	for (Sub.Inner<>[] a : it) {}
	     ^^^^^^^^^
Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <>
----------
8. ERROR in T.java (at line 8)
	for (Sub.Inner<>[] a : it) {}
	                       ^^
Type mismatch: cannot convert from element type String to Sub.Inner<X>[]
----------
9. ERROR in T.java (at line 9)
	for (Outer<Integer>.Inner<> b : it) {}
	     ^^^^^^^^^^^^^^^^^^^^
Incorrect number of arguments for type Outer<Integer>.Inner; it cannot be parameterized with arguments <>
----------
10. ERROR in T.java (at line 9)
	for (Outer<Integer>.Inner<> b : it) {}
	                                ^^
Type mismatch: cannot convert from element type String to Outer<Integer>.Inner
----------
11. ERROR in T.java (at line 12)
	for (Object<> o : it) {}
	     ^^^^^^
The type Object is not generic; it cannot be parameterized with arguments <>
----------
12. ERROR in T.java (at line 13)
	for (String<> s : it) {}
	     ^^^^^^
The type String is not generic; it cannot be parameterized with arguments <>
----------
13. ERROR in T.java (at line 14)
	for (Missing<> q : it) {}
	     ^^^^^^^
Missing cannot be resolved to a type
----------
14. ERROR in T.java (at line 14)
	for (Missing<> q : it) {}
	                   ^^
Type mismatch: cannot convert from element type String to Missing
----------
15. ERROR in T.java (at line 19)
	for (U<> x : it) {}
	     ^
The type U is not generic; it cannot be parameterized with arguments <>
----------
16. ERROR in T.java (at line 19)
	for (U<> x : it) {}
	             ^^
Type mismatch: cannot convert from element type String to U
----------
16 problems (16 errors)
"#,
    );
}

#[test]
fn foreach_error_types_name_package_and_missing_prefixes_like_ecj() {
    ecj_exact(
        r#"class Sub { static class Inner<X> {} }
class T {
    void m(Iterable<String> it) {
        for (java.lang.String<> s : it) {}
        for (java.util.ArrayList<> a : it) {}
        for (java.util.List<> b : it) {}
        for (Missing.Inner x : it) {}
        for (Sub.Missing.Inner<> y : it) {}
        for (Sub.Inner<> c[] : it) {}
        for (Sub.Inner<>[] d[] : it) {}
    }
}
"#,
        r#"----------
1. ERROR in T.java (at line 4)
	for (java.lang.String<> s : it) {}
	     ^^^^^^^^^^^^^^^^
The type String is not generic; it cannot be parameterized with arguments <>
----------
2. ERROR in T.java (at line 5)
	for (java.util.ArrayList<> a : it) {}
	     ^^^^^^^^^^^^^^^^^^^
Incorrect number of arguments for type ArrayList<E>; it cannot be parameterized with arguments <>
----------
3. ERROR in T.java (at line 5)
	for (java.util.ArrayList<> a : it) {}
	                               ^^
Type mismatch: cannot convert from element type String to ArrayList<E>
----------
4. ERROR in T.java (at line 6)
	for (java.util.List<> b : it) {}
	     ^^^^^^^^^^^^^^
Incorrect number of arguments for type List<E>; it cannot be parameterized with arguments <>
----------
5. ERROR in T.java (at line 6)
	for (java.util.List<> b : it) {}
	                          ^^
Type mismatch: cannot convert from element type String to List<E>
----------
6. ERROR in T.java (at line 7)
	for (Missing.Inner x : it) {}
	     ^^^^^^^
Missing cannot be resolved to a type
----------
7. ERROR in T.java (at line 7)
	for (Missing.Inner x : it) {}
	                       ^^
Type mismatch: cannot convert from element type String to Missing
----------
8. ERROR in T.java (at line 8)
	for (Sub.Missing.Inner<> y : it) {}
	     ^^^^^^^^^^^
Sub.Missing cannot be resolved to a type
----------
9. ERROR in T.java (at line 8)
	for (Sub.Missing.Inner<> y : it) {}
	                             ^^
Type mismatch: cannot convert from element type String to Sub.Missing
----------
10. ERROR in T.java (at line 9)
	for (Sub.Inner<> c[] : it) {}
	     ^^^^^^^^^
Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <>
----------
11. ERROR in T.java (at line 9)
	for (Sub.Inner<> c[] : it) {}
	                       ^^
Type mismatch: cannot convert from element type String to Sub.Inner<X>[]
----------
12. ERROR in T.java (at line 10)
	for (Sub.Inner<>[] d[] : it) {}
	     ^^^^^^^^^
Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <>
----------
13. ERROR in T.java (at line 10)
	for (Sub.Inner<>[] d[] : it) {}
	                         ^^
Type mismatch: cannot convert from element type String to Sub.Inner<X>[][]
----------
13 problems (13 errors)
"#,
    );
}

#[test]
fn fused_throws_clause_recovery_follows_the_next_member() {
    let sub = "class Sub { static class Inner<X> {} }\n";
    let compile = |member: &str| {
        let source =
            format!("class T {{ void m() throws java.util.List<Sub.Inner<>> {{}} {member} }}\n");
        ecj_problems(
            &[("Sub.java", sub), ("T.java", &source)],
            &["--release", "21"],
        )
    };
    let syntax = "Syntax error on token \"<\", ? expected after this token";
    let insert_class = "Syntax error, insert \"}\" to complete ClassBody";
    let delete = "Syntax error on token \"}\", delete this token";
    for member in [
        "",
        "int x;",
        "final int x;",
        "@Deprecated int x;",
        "int x = 1;",
        "int[] x;",
        "String x;",
        "class N {}",
        "enum N { A }",
        "record N() {}",
        "{}",
        ";",
    ] {
        let Some(lines) = compile(member) else {
            return;
        };
        assert!(lines.iter().any(|l| l == syntax), "{member}: {lines:?}");
        assert!(
            lines.iter().any(|l| l == insert_class),
            "{member}: {lines:?}"
        );
        assert!(lines.iter().any(|l| l == delete), "{member}: {lines:?}");
    }
    for member in [
        "public int x;",
        "private int x;",
        "protected int x;",
        "static int x;",
        "volatile int x;",
        "transient int x;",
        "abstract int x;",
        "native int x;",
        "synchronized int x;",
        "strictfp int x;",
        "public static final int x;",
        "@Deprecated static int x;",
        "static @Deprecated int x;",
        "interface N {}",
        "void n() {}",
        "int n() { return 0; }",
        "@interface N {}",
        "T() {}",
    ] {
        let Some(lines) = compile(member) else {
            return;
        };
        assert!(lines.iter().any(|l| l == syntax), "{member}: {lines:?}");
        assert!(
            !lines.iter().any(|l| l == insert_class),
            "{member}: {lines:?}"
        );
        assert!(!lines.iter().any(|l| l == delete), "{member}: {lines:?}");
    }
    let Some(lines) = compile("static {}") else {
        return;
    };
    assert!(lines.iter().any(|l| l == syntax), "{lines:?}");
    assert!(
        lines
            .iter()
            .any(|l| l == "Syntax error, insert \"}\" to complete MethodBody"),
        "{lines:?}"
    );
    assert!(lines.iter().any(|l| l == delete), "{lines:?}");
    assert!(!lines.iter().any(|l| l == insert_class), "{lines:?}");
    for member in ["static { int z = 0; }", "static { int z = 0; } int y;"] {
        let Some(lines) = compile(member) else {
            return;
        };
        assert!(lines.iter().any(|l| l == syntax), "{member}: {lines:?}");
        assert!(
            lines
                .iter()
                .any(|l| l == "Syntax error on tokens, delete these tokens"),
            "{member}: {lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|l| l == "Syntax error, insert \"}\" to complete MethodBody"),
            "{member}: {lines:?}"
        );
        assert!(lines.iter().any(|l| l == delete), "{member}: {lines:?}");
        assert!(
            !lines.iter().any(|l| l == insert_class),
            "{member}: {lines:?}"
        );
    }
}

#[test]
fn fused_throws_residual_recovery_spans_like_ecj() {
    ecj_exact(
        r#"class Sub { static class Inner<X> {} }
class T {
    void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } void n() {}
}
"#,
        r#"----------
1. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } void n() {}
	                                        ^
Syntax error on token "<", ? expected after this token
----------
2. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } void n() {}
	                                             ^^^^^^^^
Syntax error on tokens, delete these tokens
----------
3. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } void n() {}
	                                                                   ^
Syntax error, insert "}" to complete MethodBody
----------
4. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } void n() {}
	                                                                   ^
Syntax error on token "}", delete this token
----------
5. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } void n() {}
	                                                                   ^
Syntax error on token "}", delete this token
----------
5 problems (5 errors)
"#,
    );
    ecj_exact(
        r#"class Sub { static class Inner<X> {} }
class T {
    void m() throws java.util.List<Sub.Inner<>> {} int x; static {}
}
"#,
        r#"----------
1. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} int x; static {}
	                                        ^
Syntax error on token "<", ? expected after this token
----------
2. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} int x; static {}
	                                             ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} int x; static {}
	                                                    ^
Syntax error, insert "}" to complete MethodBody
----------
4. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} int x; static {}
	                                                              ^
Syntax error on token "}", delete this token
----------
4 problems (4 errors)
"#,
    );
    ecj_exact(
        r#"class Sub { static class Inner<X> {} }
class T {
    void m() throws java.util.List<Sub.Inner<>> {} final {}
}
"#,
        r#"----------
1. ERROR in T.java (at line 2)
	class T {
	        ^
Syntax error, insert "}" to complete ClassBody
----------
2. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} final {}
	                                        ^
Syntax error on token "<", ? expected after this token
----------
3. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} final {}
	                                             ^^^^^^^
Syntax error on tokens, delete these tokens
----------
3 problems (3 errors)
"#,
    );
}

#[test]
fn foreach_missing_type_arguments_fallback_like_ecj() {
    ecj_exact(
        r#"import java.util.ArrayList;
class Sub { static class Inner<X> {} }
class T {
    void a(Iterable<Sub.Inner<String>> it) { for (Sub.Inner<Missing> x : it) {} }
    void b(Iterable<String> it) { for (java.util.ArrayList<Missing> y : it) {} }
    void c(Iterable<String> it) { for (ArrayList<Missing> z : it) {} }
    void d(Iterable<Sub.Inner<String>> it) { for (Sub.Inner<Missing<String>> w : it) {} }
    void e(Iterable<Sub.Inner<String>> it) { for (Sub.Inner<Sub.Missing> q : it) {} }
}
"#,
        r#"----------
1. ERROR in T.java (at line 4)
	void a(Iterable<Sub.Inner<String>> it) { for (Sub.Inner<Missing> x : it) {} }
	                                                        ^^^^^^^
Missing cannot be resolved to a type
----------
2. ERROR in T.java (at line 4)
	void a(Iterable<Sub.Inner<String>> it) { for (Sub.Inner<Missing> x : it) {} }
	                                                                     ^^
Type mismatch: cannot convert from element type Sub.Inner<String> to Sub.Inner<Missing>
----------
3. ERROR in T.java (at line 5)
	void b(Iterable<String> it) { for (java.util.ArrayList<Missing> y : it) {} }
	                                                       ^^^^^^^
Missing cannot be resolved to a type
----------
4. ERROR in T.java (at line 5)
	void b(Iterable<String> it) { for (java.util.ArrayList<Missing> y : it) {} }
	                                                                    ^^
Type mismatch: cannot convert from element type String to ArrayList<Missing>
----------
5. ERROR in T.java (at line 6)
	void c(Iterable<String> it) { for (ArrayList<Missing> z : it) {} }
	                                             ^^^^^^^
Missing cannot be resolved to a type
----------
6. ERROR in T.java (at line 6)
	void c(Iterable<String> it) { for (ArrayList<Missing> z : it) {} }
	                                                          ^^
Type mismatch: cannot convert from element type String to ArrayList<Missing>
----------
7. ERROR in T.java (at line 7)
	void d(Iterable<Sub.Inner<String>> it) { for (Sub.Inner<Missing<String>> w : it) {} }
	                                                        ^^^^^^^
Missing cannot be resolved to a type
----------
8. ERROR in T.java (at line 7)
	void d(Iterable<Sub.Inner<String>> it) { for (Sub.Inner<Missing<String>> w : it) {} }
	                                                                             ^^
Type mismatch: cannot convert from element type Sub.Inner<String> to Sub.Inner<Missing<String>>
----------
9. ERROR in T.java (at line 8)
	void e(Iterable<Sub.Inner<String>> it) { for (Sub.Inner<Sub.Missing> q : it) {} }
	                                                        ^^^^^^^^^^^
Sub.Missing cannot be resolved to a type
----------
9 problems (9 errors)
"#,
    );
}

#[test]
fn foreach_invalid_argument_arity_like_ecj() {
    ecj_exact(
        r#"class Sub { static class Plain {} static class Inner<X> {} }
class T {
    void a(Iterable<String> it) { for (Sub.Plain<Missing> x : it) {} }
    void b(Iterable<String> it) { for (Missing<String> x : it) {} }
    void c(Iterable<String> it) { for (String<Missing> x : it) {} }
    void d(Iterable<String> it) { for (Object<Missing> x : it) {} }
    void e(Iterable<String> it) { for (Sub.Plain<Missing<String>> x : it) {} }
    void f(Iterable<String> it) { for (Sub.Inner<Missing, Missing> x : it) {} }
}
"#,
        r#"----------
1. ERROR in T.java (at line 3)
	void a(Iterable<String> it) { for (Sub.Plain<Missing> x : it) {} }
	                                   ^^^^^^^^^
The type Sub.Plain is not generic; it cannot be parameterized with arguments <Missing>
----------
2. ERROR in T.java (at line 3)
	void a(Iterable<String> it) { for (Sub.Plain<Missing> x : it) {} }
	                                             ^^^^^^^
Missing cannot be resolved to a type
----------
3. ERROR in T.java (at line 3)
	void a(Iterable<String> it) { for (Sub.Plain<Missing> x : it) {} }
	                                                          ^^
Type mismatch: cannot convert from element type String to Sub.Plain
----------
4. ERROR in T.java (at line 4)
	void b(Iterable<String> it) { for (Missing<String> x : it) {} }
	                                   ^^^^^^^
Missing cannot be resolved to a type
----------
5. ERROR in T.java (at line 4)
	void b(Iterable<String> it) { for (Missing<String> x : it) {} }
	                                                       ^^
Type mismatch: cannot convert from element type String to Missing
----------
6. ERROR in T.java (at line 5)
	void c(Iterable<String> it) { for (String<Missing> x : it) {} }
	                                   ^^^^^^
The type String is not generic; it cannot be parameterized with arguments <Missing>
----------
7. ERROR in T.java (at line 5)
	void c(Iterable<String> it) { for (String<Missing> x : it) {} }
	                                          ^^^^^^^
Missing cannot be resolved to a type
----------
8. ERROR in T.java (at line 6)
	void d(Iterable<String> it) { for (Object<Missing> x : it) {} }
	                                   ^^^^^^
The type Object is not generic; it cannot be parameterized with arguments <Missing>
----------
9. ERROR in T.java (at line 6)
	void d(Iterable<String> it) { for (Object<Missing> x : it) {} }
	                                          ^^^^^^^
Missing cannot be resolved to a type
----------
10. ERROR in T.java (at line 7)
	void e(Iterable<String> it) { for (Sub.Plain<Missing<String>> x : it) {} }
	                                   ^^^^^^^^^
The type Sub.Plain is not generic; it cannot be parameterized with arguments <Missing<String>>
----------
11. ERROR in T.java (at line 7)
	void e(Iterable<String> it) { for (Sub.Plain<Missing<String>> x : it) {} }
	                                             ^^^^^^^
Missing cannot be resolved to a type
----------
12. ERROR in T.java (at line 7)
	void e(Iterable<String> it) { for (Sub.Plain<Missing<String>> x : it) {} }
	                                                                  ^^
Type mismatch: cannot convert from element type String to Sub.Plain
----------
13. ERROR in T.java (at line 8)
	void f(Iterable<String> it) { for (Sub.Inner<Missing, Missing> x : it) {} }
	                                   ^^^^^^^^^
Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <Missing, Missing>
----------
14. ERROR in T.java (at line 8)
	void f(Iterable<String> it) { for (Sub.Inner<Missing, Missing> x : it) {} }
	                                             ^^^^^^^
Missing cannot be resolved to a type
----------
15. ERROR in T.java (at line 8)
	void f(Iterable<String> it) { for (Sub.Inner<Missing, Missing> x : it) {} }
	                                                      ^^^^^^^
Missing cannot be resolved to a type
----------
16. ERROR in T.java (at line 8)
	void f(Iterable<String> it) { for (Sub.Inner<Missing, Missing> x : it) {} }
	                                                                   ^^
Type mismatch: cannot convert from element type String to Sub.Inner<X>
----------
16 problems (16 errors)
"#,
    );
}

#[test]
fn fused_throws_final_and_static_residuals_like_ecj() {
    ecj_exact(
        r#"class Sub { static class Inner<X> {} }
class T {
    void m() throws java.util.List<Sub.Inner<>> {} final {} void n() {}
}
"#,
        r#"----------
1. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} final {} void n() {}
	                                        ^
Syntax error on token "<", ? expected after this token
----------
2. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} final {} void n() {}
	                                            ^
Syntax error, insert "}" to complete MethodBody
----------
2 problems (2 errors)
"#,
    );
    ecj_exact(
        r#"class Sub { static class Inner<X> {} }
class T {
    void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } final {}
}
"#,
        r#"----------
1. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } final {}
	                                        ^
Syntax error on token "<", ? expected after this token
----------
2. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } final {}
	                                             ^^^^^^^^
Syntax error on tokens, delete these tokens
----------
3. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } final {}
	                                                                   ^
Syntax error, insert "}" to complete MethodBody
----------
4. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } final {}
	                                                                   ^
Syntax error on token "}", delete this token
----------
5. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } final {}
	                                                                     ^^^^^
Syntax error, insert "Identifier" to complete CompactConstructorHeader
----------
5 problems (5 errors)
"#,
    );
    ecj_exact(
        r#"class Sub { static class Inner<X> {} }
interface I { default void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } void n(); }
"#,
        r#"----------
1. ERROR in T.java (at line 2)
	interface I { default void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } void n(); }
	                                                              ^
Syntax error on token "<", ? expected after this token
----------
2. ERROR in T.java (at line 2)
	interface I { default void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } void n(); }
	                                                                   ^^^^^^^^
Syntax error on tokens, delete these tokens
----------
3. ERROR in T.java (at line 2)
	interface I { default void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } void n(); }
	                                                                                         ^
Syntax error, insert "}" to complete MethodBody
----------
4. ERROR in T.java (at line 2)
	interface I { default void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } void n(); }
	                                                                                         ^
Syntax error on token "}", delete this token
----------
4 problems (4 errors)
"#,
    );
    ecj_exact(
        r#"class Sub { static class Inner<X> {} }
interface I { default void m() throws java.util.List<Sub.Inner<>> {} static {} void n(); }
"#,
        r#"----------
1. ERROR in T.java (at line 2)
	interface I { default void m() throws java.util.List<Sub.Inner<>> {} static {} void n(); }
	                                                              ^
Syntax error on token "<", ? expected after this token
----------
2. ERROR in T.java (at line 2)
	interface I { default void m() throws java.util.List<Sub.Inner<>> {} static {} void n(); }
	                                                                  ^
Syntax error, insert "}" to complete MethodBody
----------
3. ERROR in T.java (at line 2)
	interface I { default void m() throws java.util.List<Sub.Inner<>> {} static {} void n(); }
	                                                                             ^
Syntax error on token "}", delete this token
----------
3 problems (3 errors)
"#,
    );
    ecj_exact(
        r#"class Sub { static class Inner<X> {} }
interface I { default void m() throws java.util.List<Sub.Inner<>> {} int z; static { int y = 0; } void n(); }
"#,
        r#"----------
1. ERROR in T.java (at line 2)
	interface I { default void m() throws java.util.List<Sub.Inner<>> {} int z; static { int y = 0; } void n(); }
	                                                              ^
Syntax error on token "<", ? expected after this token
----------
2. ERROR in T.java (at line 2)
	interface I { default void m() throws java.util.List<Sub.Inner<>> {} int z; static { int y = 0; } void n(); }
	                                                                   ^
Syntax error on token "}", delete this token
----------
3. ERROR in T.java (at line 2)
	interface I { default void m() throws java.util.List<Sub.Inner<>> {} int z; static { int y = 0; } void n(); }
	                                                                          ^
Syntax error, insert "}" to complete MethodBody
----------
4. ERROR in T.java (at line 2)
	interface I { default void m() throws java.util.List<Sub.Inner<>> {} int z; static { int y = 0; } void n(); }
	                                                                                                ^
Syntax error on token "}", delete this token
----------
4 problems (4 errors)
"#,
    );
}

#[test]
fn final_block_member_recovery_like_ecj() {
    ecj_exact(
        "final {}\n",
        r#"----------
1. ERROR in T.java (at line 1)
	final {}
	^^^^^
Syntax error, insert "enum Identifier" to complete EnumHeader
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "class T { final {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	class T { final {} }
	          ^^^^^
Syntax error, insert "Identifier" to complete CompactConstructorHeader
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "interface I { final {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	interface I { final {} }
	              ^^^^^
Syntax error, insert "enum Identifier" to complete EnumHeader
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "@interface I { final {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	@interface I { final {} }
	               ^^^^^
Syntax error, insert "enum Identifier" to complete EnumHeader
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "enum E { A; final {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	enum E { A; final {} }
	            ^^^^^
Syntax error, insert "Identifier" to complete CompactConstructorHeader
----------
1 problem (1 error)
"#,
    );
    ecj_exact(
        "record R() { final {} }\n",
        r#"----------
1. ERROR in T.java (at line 1)
	record R() { final {} }
	             ^^^^^
Syntax error, insert "Identifier" to complete CompactConstructorHeader
----------
1 problem (1 error)
"#,
    );
}

#[test]
fn fused_throws_modified_type_member_recovery_like_ecj() {
    ecj_exact(
        r#"class Sub { static class Inner<X> {} }
class T {
    void m() throws java.util.List<Sub.Inner<>> {}
    int x; static class N {}
}
"#,
        r#"----------
1. ERROR in T.java (at line 2)
	class T {
	        ^
Syntax error, insert "}" to complete ClassBody
----------
2. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {}
	                                        ^
Syntax error on token "<", ? expected after this token
----------
3. ERROR in T.java (at line 3)
	void m() throws java.util.List<Sub.Inner<>> {}
	                                             ^
Syntax error on token "}", delete this token
----------
3 problems (3 errors)
"#,
    );
    let sub = "class Sub { static class Inner<X> {} }\n";
    for member in [
        "int x; static class N {}",
        "int x; public class N {}",
        "int x; private class N {}",
        "int x; protected class N {}",
        "int x; abstract class N {}",
        "int x; static enum N { A }",
        "int x; static record N() {}",
    ] {
        let source = format!(
            "class T {{\n    void m() throws java.util.List<Sub.Inner<>> {{}}\n    {member}\n}}\n"
        );
        let Some(lines) = ecj_problems(
            &[("Sub.java", sub), ("T.java", &source)],
            &["--release", "21"],
        ) else {
            return;
        };
        assert_eq!(
            lines,
            [
                "Syntax error, insert \"}\" to complete ClassBody",
                "Syntax error on token \"<\", ? expected after this token",
                "Syntax error on token \"}\", delete this token",
            ],
            "{member}: {lines:?}"
        );
    }
}

#[test]
fn fused_throws_field_final_block_keeps_class_body_recovery_like_ecj() {
    let sub = "class Sub { static class Inner<X> {} }\n";
    for member in ["int x; final {}", "@Deprecated int x; final {}"] {
        let source = format!(
            "class T {{\n    void m() throws java.util.List<Sub.Inner<>> {{}}\n    {member}\n}}\n"
        );
        let Some(lines) = ecj_problems(
            &[("Sub.java", sub), ("T.java", &source)],
            &["--release", "21"],
        ) else {
            return;
        };
        assert_eq!(
            lines,
            [
                "Syntax error, insert \"}\" to complete ClassBody",
                "Syntax error on token \"<\", ? expected after this token",
                "Syntax error on token \"}\", delete this token",
                "Syntax error, insert \"enum Identifier\" to complete EnumHeader",
            ],
            "{member}: {lines:?}"
        );
        assert!(
            !lines
                .iter()
                .any(|l| l == "Syntax error, insert \"}\" to complete MethodBody"),
            "{member}: {lines:?}"
        );
    }
}

#[test]
fn fused_throws_interface_static_block_has_single_delete_like_ecj() {
    let sub = "class Sub { static class Inner<X> {} }\n";
    let nonempty = [
        "Syntax error on token \"<\", ? expected after this token",
        "Syntax error on tokens, delete these tokens",
        "Syntax error, insert \"}\" to complete MethodBody",
        "Syntax error on token \"}\", delete this token",
    ];
    let empty = [
        "Syntax error on token \"<\", ? expected after this token",
        "Syntax error, insert \"}\" to complete MethodBody",
        "Syntax error on token \"}\", delete this token",
    ];
    for (source, expected) in [
        (
            "interface I { default void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } void n(); }\n",
            &nonempty[..],
        ),
        (
            "interface I { static void m() throws java.util.List<Sub.Inner<>> {} static { int z = 0; } void n(); }\n",
            &nonempty[..],
        ),
        (
            "interface I { default void m() throws java.util.List<Sub.Inner<>> {} static {} void n(); }\n",
            &empty[..],
        ),
    ] {
        let Some(lines) = ecj_problems(
            &[("Sub.java", sub), ("T.java", source)],
            &["--release", "21"],
        ) else {
            return;
        };
        assert_eq!(lines, expected, "{source}: {lines:?}");
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.ends_with("delete this token"))
                .count(),
            1,
            "{source}: {lines:?}"
        );
    }
    let source = "@interface I { void m() throws java.util.List<Sub.Inner<>> {} static {} }\n";
    let Some(lines) = ecj_problems(
        &[("Sub.java", sub), ("T.java", source)],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.ends_with("delete this token"))
            .count(),
        1,
        "{source}: {lines:?}"
    );
    assert!(
        !lines
            .iter()
            .any(|l| l.contains("cannot define an initializer")),
        "{source}: {lines:?}"
    );
}

#[test]
fn fused_bound_annotation_method_target_skips_empty_decls_and_records() {
    let ann = "import java.lang.annotation.*;\n@Target(ElementType.TYPE_USE) @interface TA {}\n";
    let sub = "class Sub { static class Inner<X> {} }\n";
    let Some(lines) = ecj_problems(
        &[
            ("Ann.java", ann),
            ("Sub.java", sub),
            (
                "T.java",
                "class T<U extends @TA Sub.Inner<>> { ; void m() {} }\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "Type annotation is illegal for a method that returns void",
            "Syntax error on token \"<\", ? expected after this token",
        ]
    );
    let Some(lines) = ecj_problems(
        &[
            ("Ann.java", ann),
            ("Sub.java", sub),
            (
                "T.java",
                "class T<U extends @TA Sub.Inner<>> { ; int x; void m() {} }\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert!(
        !lines
            .iter()
            .any(|l| l == "Type annotation is illegal for a method that returns void"),
        "{lines:?}"
    );
    let Some(lines) = ecj_problems(
        &[
            ("Ann.java", ann),
            ("Sub.java", sub),
            (
                "T.java",
                "record T<U extends @TA Sub.Inner<>>(int x) { void m() {} }\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert!(
        !lines
            .iter()
            .any(|l| l == "Type annotation is illegal for a method that returns void"),
        "{lines:?}"
    );
    let Some(lines) = ecj_problems(
        &[
            ("Ann.java", ann),
            ("Sub.java", sub),
            (
                "T.java",
                "record T(int x) { <U extends @TA Sub.Inner<>> void m() {} }\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "Type annotation is illegal for a method that returns void",
            "Syntax error on token \"<\", ? expected after this token",
        ]
    );
}

#[test]
fn foreach_missing_package_and_invalid_argument_types_read_like_ecj() {
    ecj_exact(
        r#"class Sub { static class Plain {} static class Inner<X> {} }
class T {
    void m(Iterable<String> it) {
        for (java.lang.Missing<> x : it) {}
        for (java.lang.Missing.Inner<> y : it) {}
        for (javax.Missing z : it) {}
    }
    void n(Iterable<Sub.Plain> it) { for (Sub.Plain<String> a : it) {} }
    void o(Iterable<Sub.Inner<String>> it) { for (Sub.Inner<String,String> c : it) {} }
    void p(Iterable<String> it) { for (java.lang.String<String> s : it) {} }
}
"#,
        r#"----------
1. ERROR in T.java (at line 4)
	for (java.lang.Missing<> x : it) {}
	     ^^^^^^^^^^^^^^^^^
java.lang.Missing cannot be resolved to a type
----------
2. ERROR in T.java (at line 4)
	for (java.lang.Missing<> x : it) {}
	                             ^^
Type mismatch: cannot convert from element type String to java.lang.Missing
----------
3. ERROR in T.java (at line 5)
	for (java.lang.Missing.Inner<> y : it) {}
	     ^^^^^^^^^^^^^^^^^
java.lang.Missing cannot be resolved to a type
----------
4. ERROR in T.java (at line 5)
	for (java.lang.Missing.Inner<> y : it) {}
	                                   ^^
Type mismatch: cannot convert from element type String to java.lang.Missing
----------
5. ERROR in T.java (at line 6)
	for (javax.Missing z : it) {}
	     ^^^^^^^^^^^^^
javax.Missing cannot be resolved to a type
----------
6. ERROR in T.java (at line 6)
	for (javax.Missing z : it) {}
	                       ^^
Type mismatch: cannot convert from element type String to javax.Missing
----------
7. ERROR in T.java (at line 8)
	void n(Iterable<Sub.Plain> it) { for (Sub.Plain<String> a : it) {} }
	                                      ^^^^^^^^^
The type Sub.Plain is not generic; it cannot be parameterized with arguments <String>
----------
8. ERROR in T.java (at line 9)
	void o(Iterable<Sub.Inner<String>> it) { for (Sub.Inner<String,String> c : it) {} }
	                                              ^^^^^^^^^
Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <String, String>
----------
9. ERROR in T.java (at line 10)
	void p(Iterable<String> it) { for (java.lang.String<String> s : it) {} }
	                                   ^^^^^^^^^^^^^^^^
The type String is not generic; it cannot be parameterized with arguments <String>
----------
9 problems (9 errors)
"#,
    );
}

#[test]
fn residual_conditional_operands_read_like_ecj() {
    ecj_exact_args(
        "class T {\n  interface I {}\n  final class C {}\n  void test(C c) { if (c instanceof I) {} }\n}\n",
        &["-warn:+unusedPrivate"],
        r#"----------
1. ERROR in T.java (at line 4)
	void test(C c) { if (c instanceof I) {} }
	                     ^^^^^^^^^^^^^^
Incompatible conditional operand types T.C and T.I
----------
1 problem (1 error)
"#,
    );
    ecj_exact_args(
        "interface SuperInt {}\nclass T {\n  abstract class Maybe<N> { final class Maybe1 extends Maybe<Long> implements SuperInt {} }\n  void test(Maybe<?> maybe) {\n    if (maybe == null) return;\n    if (maybe instanceof SuperInt sup) {}\n  }\n}\n",
        &["-warn:+unusedPrivate"],
        r#"----------
1. WARNING in T.java (at line 6)
	if (maybe instanceof SuperInt sup) {}
	                              ^^^
The value of the local variable sup is not used
----------
1 problem (1 warning)
"#,
    );
}

#[test]
fn residual_unsafe_return_overrides_and_incompatible_returns_read_like_ecj() {
    ecj_exact(
        "class T extends DoubleHash<String> {\n  public static T create() { return null; }\n}\nclass DoubleHash<U> { public static <V> DoubleHash<V> create() { return null; } }\n",
        r#"----------
1. WARNING in T.java (at line 2)
	public static T create() { return null; }
	              ^
Type safety: The return type T for create() from the type T needs unchecked conversion to conform to DoubleHash<Object> from the type DoubleHash<String>
----------
1 problem (1 warning)
"#,
    );
    ecj_exact(
        "interface I<U, V> { Z<U> foo(Object o, V v); }\nclass T<U, V> implements I<U, V> {\n  public Z<Object> foo(Object o, Object v) { return null; }\n}\nclass Z<W> {}\n",
        r#"----------
1. ERROR in T.java (at line 3)
	public Z<Object> foo(Object o, Object v) { return null; }
	       ^^^^^^^^^
The return type is incompatible with I<U,V>.foo(Object, V)
----------
1 problem (1 error)
"#,
    );
}

#[test]
fn residual_non_inherited_interface_return_types_read_like_ecj() {
    ecj_exact(
        "interface I { int finalize(); float hashCode(); }\nabstract class T implements I {}\n",
        r#"----------
1. WARNING in T.java (at line 1)
	interface I { int finalize(); float hashCode(); }
	              ^^^
The return type is incompatible with Object.finalize(), thus this interface cannot be implemented
----------
2. ERROR in T.java (at line 1)
	interface I { int finalize(); float hashCode(); }
	                              ^^^^^
The return type is incompatible with Object.hashCode()
----------
3. ERROR in T.java (at line 2)
	abstract class T implements I {}
	               ^
The return types are incompatible for the inherited methods I.hashCode(), Object.hashCode()
----------
4. ERROR in T.java (at line 2)
	abstract class T implements I {}
	               ^
The return types are incompatible for the inherited methods I.finalize(), Object.finalize()
----------
4 problems (3 errors, 1 warning)
"#,
    );
}

#[test]
fn residual_hash_code_and_unused_member_suppression_read_like_ecj() {
    ecj_exact_args(
        "class T {\n  @Override public boolean equals(Object o) { return true; }\n}\n",
        &["-warn:+hashCode"],
        r#"----------
1. WARNING in T.java (at line 1)
	class T {
	      ^
The type T should also implement hashCode() since it overrides Object.equals()
----------
1 problem (1 warning)
"#,
    );
    ecj_exact_args(
        "class T {\n  void m() {\n    class Outer { non-sealed class Local {} }\n  }\n}\n",
        &["-warn:+unusedPrivate"],
        r#"----------
1. ERROR in T.java (at line 3)
	class Outer { non-sealed class Local {} }
	                               ^^^^^
The non-sealed class Local must have a sealed direct supertype
----------
1 problem (1 error)
"#,
    );
    ecj_exact_args(
        "class T {\n  private interface I { Object bar(); }\n  private static class Impl { public final String bar() { return null; } }\n  private static class Child extends Impl implements I {}\n  void m() { new Child(); }\n}\n",
        &["-warn:+unusedPrivate"],
        "",
    );
}

#[test]
fn residual_functional_interface_cannot_be_sealed_like_ecj() {
    ecj_exact(
        "@FunctionalInterface\npublic sealed interface T { void doit(); }\nfinal class Y implements T { public void doit() {} }\n",
        r#"----------
1. ERROR in T.java (at line 2)
	public sealed interface T { void doit(); }
	                        ^
A functional interface may not be declared sealed
----------
1 problem (1 error)
"#,
    );
}

#[test]
fn residual_inherited_method_substitution_and_bounds_read_like_ecj() {
    ecj_exact(
        "public class T implements I { public <U extends Object & Data> void copyData(U data) {} }\ninterface I { <A extends Data> void copyData(A data); }\ninterface Data {}\n",
        "----------\n1. ERROR in T.java (at line 1)\n\tpublic class T implements I { public <U extends Object & Data> void copyData(U data) {} }\n\t             ^\nThe type T must implement the inherited abstract method I.copyData(A)\n----------\n1 problem (1 error)\n",
    );
    ecj_exact(
        "abstract class T implements J {}\ninterface I {\n  <V extends Exception & Cloneable> A<V> foo(Number n);\n}\ninterface J extends I {\n  A<XX> foo(Number n);\n}\nclass A<W> { }\nabstract class XX extends Exception implements Cloneable {\n\tprivate static final long serialVersionUID = 1L;\n}\n",
        "----------\n1. WARNING in T.java (at line 6)\n\tA<XX> foo(Number n);\n\t^\nType safety: The return type A<XX> for foo(Number) from the type J needs unchecked conversion to conform to A<Exception&Cloneable> from the type I\n----------\n1 problem (1 warning)\n",
    );
}

#[test]
fn residual_nested_type_resolution_taint_is_limited_like_ecj() {
    ecj_exact_args(
        "class T {\n    void m() {\n        class Outer { non-sealed class Local {} }\n    }\n    int f() {}\n}\n",
        &["-warn:+unusedPrivate"],
        "----------\n1. ERROR in T.java (at line 3)\n\tclass Outer { non-sealed class Local {} }\n\t                               ^^^^^\nThe non-sealed class Local must have a sealed direct supertype\n----------\n2. ERROR in T.java (at line 5)\n\tint f() {}\n\t    ^^^\nThis method must return a result of type int\n----------\n2 problems (2 errors)\n",
    );
}

#[test]
fn residual_parenthesized_conditional_operands_read_like_ecj() {
    ecj_exact(
        "class T {\n  interface I {}\n  final class C {}\n  void m(C c) {\n    if ((c instanceof I)) {}\n    if (!(c instanceof I)) {}\n  }\n}\n",
        "----------\n1. ERROR in T.java (at line 5)\n\tif ((c instanceof I)) {}\n\t    ^^^^^^^^^^^^^^^^\nIncompatible conditional operand types T.C and T.I\n----------\n2. ERROR in T.java (at line 6)\n\tif (!(c instanceof I)) {}\n\t     ^^^^^^^^^^^^^^^^\nIncompatible conditional operand types T.C and T.I\n----------\n2 problems (2 errors)\n",
    );
    ecj_exact(
        "class T {\n  interface I {}\n  final class C {}\n  void m(C c) {\n    if ((c instanceof I i)) {}\n  }\n}\n",
        "----------\n1. ERROR in T.java (at line 5)\n\tif ((c instanceof I i)) {}\n\t    ^^^^^^^^^^^^^^^^^^\nIncompatible conditional operand types T.C and T.I\n----------\n1 problem (1 error)\n",
    );
}

#[test]
fn raw_anonymous_allocation_duplicates_constructor_warning_like_ecj() {
    ecj_exact(
        r#"class A {
    static class Gen<T> {
        Gen(T t) {}
    }
    private static class Hidden<T> {
        Hidden(T t) {}
    }
}
class B {
    Object a = new A.Gen(1) {};
    Object b = new A.Hidden(1) {};
}
"#,
        r#"----------
1. WARNING in T.java (at line 5)
	private static class Hidden<T> {
	                     ^^^^^^
The type A.Hidden<T> is never used locally
----------
2. WARNING in T.java (at line 10)
	Object a = new A.Gen(1) {};
	           ^^^^^^^^^^^^^^^
Type safety: The constructor A.Gen(Object) belongs to the raw type A.Gen. References to generic type A.Gen<T> should be parameterized
----------
3. WARNING in T.java (at line 10)
	Object a = new A.Gen(1) {};
	               ^^^^^
A.Gen is a raw type. References to generic type A.Gen<T> should be parameterized
----------
4. WARNING in T.java (at line 10)
	Object a = new A.Gen(1) {};
	               ^^^^^^^^
Type safety: The constructor A.Gen(Object) belongs to the raw type A.Gen. References to generic type A.Gen<T> should be parameterized
----------
5. WARNING in T.java (at line 11)
	Object b = new A.Hidden(1) {};
	           ^^^^^^^^^^^^^^^^^^
Type safety: The constructor A.Hidden(Object) belongs to the raw type A.Hidden. References to generic type A.Hidden<T> should be parameterized
----------
6. ERROR in T.java (at line 11)
	Object b = new A.Hidden(1) {};
	               ^^^^^^^^
The type A.Hidden is not visible
----------
7. WARNING in T.java (at line 11)
	Object b = new A.Hidden(1) {};
	               ^^^^^^^^
A.Hidden is a raw type. References to generic type A.Hidden<T> should be parameterized
----------
8. WARNING in T.java (at line 11)
	Object b = new A.Hidden(1) {};
	               ^^^^^^^^^^^
Type safety: The constructor A.Hidden(Object) belongs to the raw type A.Hidden. References to generic type A.Hidden<T> should be parameterized
----------
8 problems (1 error, 7 warnings)
"#,
    );
}

#[test]
fn raw_generic_throws_and_bounds_warn_like_ecj() {
    ecj_exact(
        r#"class A {
    private static class G<T> extends Exception {}
    public static class PG<T> extends Exception {}
}
class B {
    void a() throws A.G {}
    void b() throws A.G<String> {}
    void c() throws A.PG {}
    void d() throws A.PG<String> {}
}
class C<T extends A.G> {
    void e() throws T {}
}
class D<T extends A.PG> {
    void e() throws T {}
}
"#,
        r#"----------
1. WARNING in T.java (at line 2)
	private static class G<T> extends Exception {}
	                     ^
The serializable class G does not declare a static final serialVersionUID field of type long
----------
2. ERROR in T.java (at line 2)
	private static class G<T> extends Exception {}
	                                  ^^^^^^^^^
The generic class A.G<T> may not subclass java.lang.Throwable
----------
3. WARNING in T.java (at line 3)
	public static class PG<T> extends Exception {}
	                    ^^
The serializable class PG does not declare a static final serialVersionUID field of type long
----------
4. ERROR in T.java (at line 3)
	public static class PG<T> extends Exception {}
	                                  ^^^^^^^^^
The generic class A.PG<T> may not subclass java.lang.Throwable
----------
5. ERROR in T.java (at line 6)
	void a() throws A.G {}
	                ^^^
The type A.G is not visible
----------
6. WARNING in T.java (at line 6)
	void a() throws A.G {}
	                ^^^
A.G is a raw type. References to generic type A.G<T> should be parameterized
----------
7. ERROR in T.java (at line 7)
	void b() throws A.G<String> {}
	                ^^^
The type A.G is not visible
----------
8. WARNING in T.java (at line 8)
	void c() throws A.PG {}
	                ^^^^
A.PG is a raw type. References to generic type A.PG<T> should be parameterized
----------
9. ERROR in T.java (at line 9)
	void d() throws A.PG<String> {}
	                ^^^^
Cannot use the parameterized type A.PG<String> either in catch block or throws clause
----------
10. ERROR in T.java (at line 11)
	class C<T extends A.G> {
	                  ^^^
The type A.G is not visible
----------
11. WARNING in T.java (at line 11)
	class C<T extends A.G> {
	                  ^^^
A.G is a raw type. References to generic type A.G<T> should be parameterized
----------
12. WARNING in T.java (at line 14)
	class D<T extends A.PG> {
	                  ^^^^
A.PG is a raw type. References to generic type A.PG<T> should be parameterized
----------
12 problems (6 errors, 6 warnings)
"#,
    );
}

#[test]
fn inaccessible_parameterized_multicatch_stops_alternative_resolution_like_ecj() {
    ecj_exact(
        r#"class A {
    private static class G<T> extends Exception {}
    private static class H extends Exception {}
}
class B {
    void m() throws Exception {
        try {} catch (A.G<String> | A.H e) {}
    }
    void n() throws Exception {
        try {} catch (A.G | A.H e) {}
    }
}
"#,
        r#"----------
1. WARNING in T.java (at line 2)
	private static class G<T> extends Exception {}
	                     ^
The serializable class G does not declare a static final serialVersionUID field of type long
----------
2. ERROR in T.java (at line 2)
	private static class G<T> extends Exception {}
	                                  ^^^^^^^^^
The generic class A.G<T> may not subclass java.lang.Throwable
----------
3. WARNING in T.java (at line 3)
	private static class H extends Exception {}
	                     ^
The serializable class H does not declare a static final serialVersionUID field of type long
----------
4. WARNING in T.java (at line 3)
	private static class H extends Exception {}
	                     ^
The type A.H is never used locally
----------
5. ERROR in T.java (at line 7)
	try {} catch (A.G<String> | A.H e) {}
	              ^^^
The type A.G is not visible
----------
6. ERROR in T.java (at line 10)
	try {} catch (A.G | A.H e) {}
	              ^^^
The type A.G is not visible
----------
7. WARNING in T.java (at line 10)
	try {} catch (A.G | A.H e) {}
	              ^^^
A.G is a raw type. References to generic type A.G<T> should be parameterized
----------
8. ERROR in T.java (at line 10)
	try {} catch (A.G | A.H e) {}
	                    ^^^
The type A.H is not visible
----------
8 problems (4 errors, 4 warnings)
"#,
    );
}

#[test]
fn inaccessible_member_annotations_report_visibility_and_kind_like_ecj() {
    ecj_exact(
        r#"class A {
    private static @interface HiddenAnn {}
    private static class HiddenType {}
    public static class PublicType {}
}
class B {
    @A.HiddenAnn Object a;
    @A.HiddenType Object b;
    @A.PublicType Object c;
}
"#,
        r#"----------
1. WARNING in T.java (at line 2)
	private static @interface HiddenAnn {}
	                          ^^^^^^^^^
The type A.HiddenAnn is never used locally
----------
2. WARNING in T.java (at line 3)
	private static class HiddenType {}
	                     ^^^^^^^^^^
The type A.HiddenType is never used locally
----------
3. ERROR in T.java (at line 7)
	@A.HiddenAnn Object a;
	 ^^^^^^^^^^^
The type A.HiddenAnn is not visible
----------
4. ERROR in T.java (at line 8)
	@A.HiddenType Object b;
	 ^^^^^^^^^^^^
The type A.HiddenType is not visible
----------
5. ERROR in T.java (at line 8)
	@A.HiddenType Object b;
	 ^^^^^^^^^^^^
A.HiddenType is not an annotation type
----------
6. ERROR in T.java (at line 9)
	@A.PublicType Object c;
	 ^^^^^^^^^^^^
A.PublicType is not an annotation type
----------
6 problems (4 errors, 2 warnings)
"#,
    );
}

#[test]
fn ecj_clause_hidden_bound_member_skips_type_argument_checks_like_ecj() {
    ecj_exact(
        r#"class A {
    private static class P<T extends Number> extends Exception {}
}
class B {
    void a() throws A.P<String> {}
    void m() throws Exception {
        try { throw new RuntimeException(); } catch (A.P<String> e) {}
    }
}
"#,
        r#"----------
1. WARNING in T.java (at line 2)
	private static class P<T extends Number> extends Exception {}
	                     ^
The serializable class P does not declare a static final serialVersionUID field of type long
----------
2. ERROR in T.java (at line 2)
	private static class P<T extends Number> extends Exception {}
	                                                 ^^^^^^^^^
The generic class A.P<T> may not subclass java.lang.Throwable
----------
3. ERROR in T.java (at line 5)
	void a() throws A.P<String> {}
	                ^^^
The type A.P is not visible
----------
4. ERROR in T.java (at line 7)
	try { throw new RuntimeException(); } catch (A.P<String> e) {}
	                                             ^^^
The type A.P is not visible
----------
4 problems (3 errors, 1 warning)
"#,
    );
}

#[test]
fn ecj_clause_hidden_raw_inner_of_generic_outer_warns_like_ecj() {
    ecj_exact(
        r#"class A<T> {
    private class Inner extends Exception {}
}
class B {
    void m() throws A.Inner {}
    void n() throws Exception {
        try {} catch (A.Inner e) {}
        try {} catch (A.G | A.Inner e) {}
    }
}
"#,
        r#"----------
1. WARNING in T.java (at line 2)
	private class Inner extends Exception {}
	              ^^^^^
The serializable class Inner does not declare a static final serialVersionUID field of type long
----------
2. ERROR in T.java (at line 2)
	private class Inner extends Exception {}
	                            ^^^^^^^^^
The generic class A<T>.Inner may not subclass java.lang.Throwable
----------
3. ERROR in T.java (at line 5)
	void m() throws A.Inner {}
	                ^^^^^^^
The type A.Inner is not visible
----------
4. ERROR in T.java (at line 7)
	try {} catch (A.Inner e) {}
	              ^^^^^^^
The type A.Inner is not visible
----------
5. ERROR in T.java (at line 8)
	try {} catch (A.G | A.Inner e) {}
	              ^^^
A.G cannot be resolved to a type
----------
5 problems (4 errors, 1 warning)
"#,
    );
}

#[test]
fn ecj_clause_visible_member_raw_and_bounds_keep_warnings_like_ecj() {
    ecj_exact(
        r#"class A<T> {
    class Inner extends Exception {}
    private class Inner2<U> extends Exception {}
}
class B {
    void a() throws A.Inner {}
    void b() throws A.Inner2 {}
}
class C {
    public static class P<T extends Number> extends Exception {}
}
class D {
    void c() throws C.P<String> {}
}
"#,
        r#"----------
1. WARNING in T.java (at line 2)
	class Inner extends Exception {}
	      ^^^^^
The serializable class Inner does not declare a static final serialVersionUID field of type long
----------
2. ERROR in T.java (at line 2)
	class Inner extends Exception {}
	                    ^^^^^^^^^
The generic class A<T>.Inner may not subclass java.lang.Throwable
----------
3. WARNING in T.java (at line 3)
	private class Inner2<U> extends Exception {}
	              ^^^^^^
The serializable class Inner2 does not declare a static final serialVersionUID field of type long
----------
4. ERROR in T.java (at line 3)
	private class Inner2<U> extends Exception {}
	                                ^^^^^^^^^
The generic class A<T>.Inner2<U> may not subclass java.lang.Throwable
----------
5. WARNING in T.java (at line 6)
	void a() throws A.Inner {}
	                ^^^^^^^
A.Inner is a raw type. References to generic type A<T>.Inner should be parameterized
----------
6. ERROR in T.java (at line 7)
	void b() throws A.Inner2 {}
	                ^^^^^^^^
The type A.Inner2 is not visible
----------
7. WARNING in T.java (at line 7)
	void b() throws A.Inner2 {}
	                ^^^^^^^^
A.Inner2 is a raw type. References to generic type A<T>.Inner2<U> should be parameterized
----------
8. WARNING in T.java (at line 10)
	public static class P<T extends Number> extends Exception {}
	                    ^
The serializable class P does not declare a static final serialVersionUID field of type long
----------
9. ERROR in T.java (at line 10)
	public static class P<T extends Number> extends Exception {}
	                                                ^^^^^^^^^
The generic class C.P<T> may not subclass java.lang.Throwable
----------
10. ERROR in T.java (at line 13)
	void c() throws C.P<String> {}
	                ^^^
Cannot use the parameterized type C.P<String> either in catch block or throws clause
----------
11. ERROR in T.java (at line 13)
	void c() throws C.P<String> {}
	                    ^^^^^^
Bound mismatch: The type String is not a valid substitute for the bounded parameter <T extends Number> of the type C.P<T>
----------
11 problems (6 errors, 5 warnings)
"#,
    );
}

#[test]
fn ecj_clause_nested_hidden_member_arguments_keep_clause_filtering_like_ecj() {
    ecj_exact(
        r#"class A<T> {
    private static class P<X> extends Exception {}
    private static class Q<Y extends Number> extends Exception {}
    private class Inner extends Exception {}
}
class B {
    void a() throws A.P<A.Q<String>> {}
    void b() throws A.P<A.Inner> {}
    void c() throws Exception { try {} catch (A.P<A.Q<String>> e) {} }
    void d() throws Exception { try {} catch (A.P<? extends A.Q<String>> e) {} }
}
"#,
        r#"----------
1. WARNING in T.java (at line 2)
	private static class P<X> extends Exception {}
	                     ^
The serializable class P does not declare a static final serialVersionUID field of type long
----------
2. ERROR in T.java (at line 2)
	private static class P<X> extends Exception {}
	                                  ^^^^^^^^^
The generic class A.P<X> may not subclass java.lang.Throwable
----------
3. WARNING in T.java (at line 3)
	private static class Q<Y extends Number> extends Exception {}
	                     ^
The serializable class Q does not declare a static final serialVersionUID field of type long
----------
4. ERROR in T.java (at line 3)
	private static class Q<Y extends Number> extends Exception {}
	                                                 ^^^^^^^^^
The generic class A.Q<Y> may not subclass java.lang.Throwable
----------
5. WARNING in T.java (at line 4)
	private class Inner extends Exception {}
	              ^^^^^
The serializable class Inner does not declare a static final serialVersionUID field of type long
----------
6. ERROR in T.java (at line 4)
	private class Inner extends Exception {}
	                            ^^^^^^^^^
The generic class A<T>.Inner may not subclass java.lang.Throwable
----------
7. ERROR in T.java (at line 7)
	void a() throws A.P<A.Q<String>> {}
	                ^^^
The type A.P is not visible
----------
8. ERROR in T.java (at line 7)
	void a() throws A.P<A.Q<String>> {}
	                    ^^^
The type A.Q is not visible
----------
9. ERROR in T.java (at line 8)
	void b() throws A.P<A.Inner> {}
	                ^^^
The type A.P is not visible
----------
10. ERROR in T.java (at line 8)
	void b() throws A.P<A.Inner> {}
	                    ^^^^^^^
The type A.Inner is not visible
----------
11. ERROR in T.java (at line 9)
	void c() throws Exception { try {} catch (A.P<A.Q<String>> e) {} }
	                                          ^^^
The type A.P is not visible
----------
12. ERROR in T.java (at line 9)
	void c() throws Exception { try {} catch (A.P<A.Q<String>> e) {} }
	                                              ^^^
The type A.Q is not visible
----------
13. ERROR in T.java (at line 10)
	void d() throws Exception { try {} catch (A.P<? extends A.Q<String>> e) {} }
	                                          ^^^
The type A.P is not visible
----------
14. ERROR in T.java (at line 10)
	void d() throws Exception { try {} catch (A.P<? extends A.Q<String>> e) {} }
	                                                        ^^^
The type A.Q is not visible
----------
14 problems (11 errors, 3 warnings)
"#,
    );
}

#[test]
fn ecj_multicatch_keeps_simple_and_package_missing_names_like_ecj() {
    ecj_exact(
        r#"class A {
    static class H extends Exception {}
}
class B {
    void m() throws Exception {
        try {} catch (Missing | AlsoMissing e) {}
        try {} catch (java.lang.Missing | A.AlsoMissing e) {}
        try {} catch (A.Missing | A.AlsoMissing e) {}
    }
}
"#,
        r#"----------
1. WARNING in T.java (at line 2)
	static class H extends Exception {}
	             ^
The serializable class H does not declare a static final serialVersionUID field of type long
----------
2. ERROR in T.java (at line 6)
	try {} catch (Missing | AlsoMissing e) {}
	              ^^^^^^^
Missing cannot be resolved to a type
----------
3. ERROR in T.java (at line 6)
	try {} catch (Missing | AlsoMissing e) {}
	              ^^^^^^^^^^^^^^^^^^^^^
No exception of type Object can be thrown; an exception type must be a subclass of Throwable
----------
4. ERROR in T.java (at line 6)
	try {} catch (Missing | AlsoMissing e) {}
	                        ^^^^^^^^^^^
AlsoMissing cannot be resolved to a type
----------
5. ERROR in T.java (at line 7)
	try {} catch (java.lang.Missing | A.AlsoMissing e) {}
	              ^^^^^^^^^^^^^^^^^
java.lang.Missing cannot be resolved to a type
----------
6. ERROR in T.java (at line 7)
	try {} catch (java.lang.Missing | A.AlsoMissing e) {}
	                                  ^^^^^^^^^^^^^
A.AlsoMissing cannot be resolved to a type
----------
7. ERROR in T.java (at line 8)
	try {} catch (A.Missing | A.AlsoMissing e) {}
	              ^^^^^^^^^
A.Missing cannot be resolved to a type
----------
7 problems (6 errors, 1 warning)
"#,
    );
}

#[test]
fn ecj_multicatch_non_throwable_types_do_not_add_object_union_error() {
    ecj_exact(
        r#"class B {
    void m() throws Exception {
        try {} catch (java.lang.String | java.lang.Integer e) {}
    }
}
"#,
        r#"----------
1. ERROR in T.java (at line 3)
	try {} catch (java.lang.String | java.lang.Integer e) {}
	              ^^^^^^^^^^^^^^^^
No exception of type String can be thrown; an exception type must be a subclass of Throwable
----------
2. ERROR in T.java (at line 3)
	try {} catch (java.lang.String | java.lang.Integer e) {}
	                                 ^^^^^^^^^^^^^^^^^
No exception of type Integer can be thrown; an exception type must be a subclass of Throwable
----------
2 problems (2 errors)
"#,
    );
}

#[test]
fn duplicate_generic_method_bodies_keep_their_type_variables_like_ecj() {
    ecj_exact(
        "class T {\n  <A extends Number> void m(A t) {}\n  <B extends Number> void m(B t) { int x = t.intValue(); }\n}\n",
        "----------\n1. ERROR in T.java (at line 2)\n\t<A extends Number> void m(A t) {}\n\t                        ^^^^^^\nErasure of method m(A) is the same as another method in type T\n----------\n2. ERROR in T.java (at line 3)\n\t<B extends Number> void m(B t) { int x = t.intValue(); }\n\t                        ^^^^^^\nErasure of method m(B) is the same as another method in type T\n----------\n2 problems (2 errors)\n",
    );
    ecj_exact(
        "class T {\n  <A> void m(A t) { String s = t; }\n  <B> void m(B t) { String s = t; }\n}\n",
        "----------\n1. ERROR in T.java (at line 2)\n\t<A> void m(A t) { String s = t; }\n\t         ^^^^^^\nErasure of method m(A) is the same as another method in type T\n----------\n2. ERROR in T.java (at line 2)\n\t<A> void m(A t) { String s = t; }\n\t                             ^\nType mismatch: cannot convert from A to String\n----------\n3. ERROR in T.java (at line 3)\n\t<B> void m(B t) { String s = t; }\n\t         ^^^^^^\nErasure of method m(B) is the same as another method in type T\n----------\n4. ERROR in T.java (at line 3)\n\t<B> void m(B t) { String s = t; }\n\t                             ^\nType mismatch: cannot convert from B to String\n----------\n4 problems (4 errors)\n",
    );
    ecj_exact(
        "interface A {}\ninterface B { void b(); }\nclass T {\n  <X extends A> void m(X x) {}\n  <X extends A & B> void m(X x) { x.b(); }\n}\n",
        "----------\n1. ERROR in T.java (at line 4)\n\t<X extends A> void m(X x) {}\n\t                   ^^^^^^\nErasure of method m(X) is the same as another method in type T\n----------\n2. ERROR in T.java (at line 5)\n\t<X extends A & B> void m(X x) { x.b(); }\n\t                       ^^^^^^\nErasure of method m(X) is the same as another method in type T\n----------\n2 problems (2 errors)\n",
    );
    ecj_exact(
        "interface A2 {}\ninterface B2 { void b(); }\nclass T {\n  <X extends A2 & B2> void m(X x) {}\n  <X extends A2> void m(X x) { x.b(); }\n}\n",
        "----------\n1. ERROR in T.java (at line 4)\n\t<X extends A2 & B2> void m(X x) {}\n\t                         ^^^^^^\nErasure of method m(X) is the same as another method in type T\n----------\n2. ERROR in T.java (at line 5)\n\t<X extends A2> void m(X x) { x.b(); }\n\t                    ^^^^^^\nErasure of method m(X) is the same as another method in type T\n----------\n3. ERROR in T.java (at line 5)\n\t<X extends A2> void m(X x) { x.b(); }\n\t                               ^\nThe method b() is undefined for the type X\n----------\n3 problems (3 errors)\n",
    );
}

#[test]
fn accessible_multicatch_parameterized_and_sequence_diagnostics_read_like_ecj() {
    ecj_exact(
        r#"import java.util.List;
class A {
    static class H extends Exception {}
}
class B {
    void a() throws Exception {
        try {} catch (java.util.List<String> | A.H e) {}
    }
    void b() throws Exception {
        try {} catch (List<A.H> | A.H e) {}
    }
    void c() throws Exception {
        try {} catch (A.H | Exception e) {}
    }
    void d() throws Exception {
        try {} catch (A.H | A.H e) {}
    }
    void e() {
        try {} catch (List<String> e) {}
    }
}
"#,
        r#"----------
1. WARNING in T.java (at line 3)
	static class H extends Exception {}
	             ^
The serializable class H does not declare a static final serialVersionUID field of type long
----------
2. ERROR in T.java (at line 7)
	try {} catch (java.util.List<String> | A.H e) {}
	              ^^^^^^^^^^^^^^
Cannot use the parameterized type List<String> either in catch block or throws clause
----------
3. ERROR in T.java (at line 7)
	try {} catch (java.util.List<String> | A.H e) {}
	              ^^^^^^^^^^^^^^
No exception of type List<String> can be thrown; an exception type must be a subclass of Throwable
----------
4. ERROR in T.java (at line 10)
	try {} catch (List<A.H> | A.H e) {}
	              ^^^^
Cannot use the parameterized type List<A.H> either in catch block or throws clause
----------
5. ERROR in T.java (at line 10)
	try {} catch (List<A.H> | A.H e) {}
	              ^^^^
No exception of type List<A.H> can be thrown; an exception type must be a subclass of Throwable
----------
6. ERROR in T.java (at line 13)
	try {} catch (A.H | Exception e) {}
	              ^^^
The exception A.H is already caught by the alternative Exception
----------
7. ERROR in T.java (at line 16)
	try {} catch (A.H | A.H e) {}
	              ^^^
The exception A.H is already caught by the alternative A.H
----------
8. ERROR in T.java (at line 19)
	try {} catch (List<String> e) {}
	              ^^^^
No exception of type List<String> can be thrown; an exception type must be a subclass of Throwable
----------
9. ERROR in T.java (at line 19)
	try {} catch (List<String> e) {}
	                           ^
Cannot use the parameterized type List<String> either in catch block or throws clause
----------
9 problems (8 errors, 1 warning)
"#,
    );
}

#[test]
fn multicatch_already_caught_on_non_throwable_alternatives_reads_like_ecj() {
    ecj_exact(
        r#"class B {
    void m() throws Exception {
        try {} catch (String | String e) {}
        try {} catch (java.lang.Integer | java.lang.Integer e) {}
    }
}
"#,
        r#"----------
1. ERROR in T.java (at line 3)
	try {} catch (String | String e) {}
	              ^^^^^^
No exception of type String can be thrown; an exception type must be a subclass of Throwable
----------
2. ERROR in T.java (at line 3)
	try {} catch (String | String e) {}
	              ^^^^^^
The exception String is already caught by the alternative String
----------
3. ERROR in T.java (at line 3)
	try {} catch (String | String e) {}
	                       ^^^^^^
No exception of type String can be thrown; an exception type must be a subclass of Throwable
----------
4. ERROR in T.java (at line 4)
	try {} catch (java.lang.Integer | java.lang.Integer e) {}
	              ^^^^^^^^^^^^^^^^^
No exception of type Integer can be thrown; an exception type must be a subclass of Throwable
----------
5. ERROR in T.java (at line 4)
	try {} catch (java.lang.Integer | java.lang.Integer e) {}
	              ^^^^^^^^^^^^^^^^^
The exception Integer is already caught by the alternative Integer
----------
6. ERROR in T.java (at line 4)
	try {} catch (java.lang.Integer | java.lang.Integer e) {}
	                                  ^^^^^^^^^^^^^^^^^
No exception of type Integer can be thrown; an exception type must be a subclass of Throwable
----------
6 problems (6 errors)
"#,
    );
}

#[test]
fn multicatch_mixed_valid_and_missing_reports_object_like_ecj() {
    ecj_exact(
        r#"class A {
    static class H extends Exception {}
}
class B {
    void m() throws Exception {
        try {} catch (Missing | A.H e) {}
        try {} catch (A.H | p.Missing e) {}
    }
}
"#,
        r#"----------
1. WARNING in T.java (at line 2)
	static class H extends Exception {}
	             ^
The serializable class H does not declare a static final serialVersionUID field of type long
----------
2. ERROR in T.java (at line 6)
	try {} catch (Missing | A.H e) {}
	              ^^^^^^^
Missing cannot be resolved to a type
----------
3. ERROR in T.java (at line 6)
	try {} catch (Missing | A.H e) {}
	              ^^^^^^^^^^^^^
No exception of type Object can be thrown; an exception type must be a subclass of Throwable
----------
4. ERROR in T.java (at line 7)
	try {} catch (A.H | p.Missing e) {}
	              ^^^^^^^^^^^^^^^
No exception of type Object can be thrown; an exception type must be a subclass of Throwable
----------
5. ERROR in T.java (at line 7)
	try {} catch (A.H | p.Missing e) {}
	                    ^
p cannot be resolved to a type
----------
5 problems (4 errors, 1 warning)
"#,
    );
}

#[test]
fn catch_type_variables_report_like_ecj() {
    ecj_exact(
        r#"import java.io.IOException;
class B {
    <T extends Exception> void a() {
        try {} catch (T e) { e.toString(); }
    }
    <U> void b() {
        try {} catch (U e) {}
    }
    <V extends Exception> void c() throws Exception {
        try {} catch (V | IOException e) {}
    }
    <W> void d() {
        try {} catch (W e) { e.bar(); }
    }
}
"#,
        r#"----------
1. ERROR in T.java (at line 4)
	try {} catch (T e) { e.toString(); }
	                ^
Cannot use the type parameter T in a catch block
----------
2. ERROR in T.java (at line 7)
	try {} catch (U e) {}
	              ^
No exception of type U can be thrown; an exception type must be a subclass of Throwable
----------
3. ERROR in T.java (at line 7)
	try {} catch (U e) {}
	                ^
Cannot use the type parameter U in a catch block
----------
4. ERROR in T.java (at line 10)
	try {} catch (V | IOException e) {}
	              ^
Cannot use the type parameter V in a catch block
----------
5. ERROR in T.java (at line 13)
	try {} catch (W e) { e.bar(); }
	              ^
No exception of type W can be thrown; an exception type must be a subclass of Throwable
----------
6. ERROR in T.java (at line 13)
	try {} catch (W e) { e.bar(); }
	                ^
Cannot use the type parameter W in a catch block
----------
7. ERROR in T.java (at line 13)
	try {} catch (W e) { e.bar(); }
	                       ^^^
The method bar() is undefined for the type W
----------
7 problems (7 errors)
"#,
    );
}

#[test]
fn multicatch_reverse_sequence_branch_reads_like_ecj() {
    ecj_exact(
        r#"class A {
    static class H extends Exception {}
}
class B {
    void m() throws Exception {
        try {} catch (Exception | A.H e) {}
    }
}
"#,
        r#"----------
1. WARNING in T.java (at line 2)
	static class H extends Exception {}
	             ^
The serializable class H does not declare a static final serialVersionUID field of type long
----------
2. ERROR in T.java (at line 6)
	try {} catch (Exception | A.H e) {}
	                          ^^^
The exception A.H is already caught by the alternative Exception
----------
2 problems (1 error, 1 warning)
"#,
    );
}

#[test]
fn residual_jdt_parser_and_call_diagnostics_read_like_ecj() {
    let Some(lines) = ecj_problems(
        &[(
            "T.java",
            "public sealed class T permits {\n  public static void main(String[] args){}\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "Sealed type T lacks a permits clause and no type from the same compilation unit declares T as its direct supertype",
            "Syntax error on token \"permits\", { expected",
            "Syntax error, insert \"}\" to complete Block",
        ]
    );
    let Some(lines) = ecj_problems(
        &[(
            "T.java",
            "class T {\n  public static sealed void main(String[] args){}\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(lines, ["Syntax error on token \"sealed\", static expected"]);
    let Some(lines) = ecj_problems(
        &[(
            "T.java",
            "class T {\n  public permits void main(String[] args){}\n}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(lines, ["Syntax error on token \"void\", delete this token"]);
    let Some(lines) = ecj_problems(
        &[(
            "T.java",
            "public class T {\n  public static <S extends A> S foo() { return null; }\n  public static <N extends B> N foo() { return null; }\n  public static void main(String[] args) { T.<B>foo(); new T().<B>foo(); }\n}\nclass A {}\nclass B {}\n",
        )],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "Duplicate method foo() in type T",
            "Duplicate method foo() in type T",
            "Bound mismatch: The generic method foo() of type T is not applicable for the arguments (). The inferred type B is not a valid substitute for the bounded parameter <S extends A>",
            "Bound mismatch: The generic method foo() of type T is not applicable for the arguments (). The inferred type B is not a valid substitute for the bounded parameter <S extends A>",
        ]
    );
    let Some(lines) = ecj_problems(
        &[(
            "T.java",
            "import java.util.ArrayList;\nimport java.util.Arrays;\nclass Y<V> {}\npublic class T {\n  private static ArrayList<Y<T>> y = new ArrayList<Y<T>>();\n  void foo(Y[] array) { y.addAll(Arrays.asList(array)); }\n}\n",
        )],
        &["--release", "21", "-warn:none"],
    ) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "The method addAll(Collection<? extends Y<T>>) in the type ArrayList<Y<T>> is not applicable for the arguments (List<Y>)",
        ]
    );
}

#[test]
fn sealed_identifier_is_a_restricted_type_name_on_release_11() {
    ecj_exact_release(
        "class sealed {}\nclass T {\n    sealed x;\n}\n",
        "11",
        &[],
        r#"----------
1. WARNING in T.java (at line 1)
	class sealed {}
	      ^^^^^^
'sealed' is not a valid type name; it is a restricted identifier and not allowed as a type identifier in Java 11
----------
2. WARNING in T.java (at line 3)
	sealed x;
	^^^^^^
'sealed' is not a valid type name; it is a restricted identifier and not allowed as a type identifier in Java 11
----------
2 problems (2 warnings)
"#,
    );
}

#[test]
fn sealed_generic_casts_keep_permitted_subtype_parameterizations() {
    let valid = "interface I<T> {}\nsealed interface S<T> permits P {}\nnon-sealed class P<N extends Number> implements S<N>, I<N> {}\nclass T {\n    void f(S<? extends Integer> s) {\n        I<? extends Integer> i = (I<? extends Integer>) s;\n    }\n}\n";
    let Some(lines) = ecj_problems(&[("T.java", valid)], &["--release", "21", "-warn:none"]) else {
        return;
    };
    assert!(lines.is_empty(), "{lines:?}");
    let invalid = "interface I<T> {}\nsealed interface S<T> permits P {}\nnon-sealed class P<N extends Number> implements S<N>, I<N> {}\nclass T {\n    void f(S<? super Object> s) {\n        I<? super Object> i = (I<? super Object>) s;\n    }\n}\n";
    let Some(lines) = ecj_problems(&[("T.java", invalid)], &["--release", "21", "-warn:none"])
    else {
        return;
    };
    assert_eq!(lines, ["Cannot cast from S<Object> to I<? super Object>"]);
    let instance = "interface I<T> {}\nsealed interface S<T> permits P {}\nnon-sealed class P<N extends Number> implements S<N>, I<N> {}\nclass T {\n    boolean h(Object o) {\n        return o instanceof S<? extends Integer> && o instanceof I<? extends Integer>;\n    }\n}\n";
    let Some(lines) = ecj_problems(&[("T.java", instance)], &["--release", "21", "-warn:none"])
    else {
        return;
    };
    assert_eq!(
        lines,
        [
            "Type Object cannot be safely cast to S<? extends Integer>",
            "Type Object cannot be safely cast to I<? extends Integer>",
        ]
    );
}

#[test]
fn sealed_self_referential_type_var_casts_like_ecj() {
    let source = "interface I<T> {}\nsealed interface S<T> permits P {}\nnon-sealed class P<U extends Comparable<U>> implements S<U>, I<U> {}\nclass T {\n    void a(S<Integer> s) { I<Integer> i = (I<Integer>) s; }\n    void b(S<? extends Integer> s) { I<? extends Integer> i = (I<? extends Integer>) s; }\n    void c(S<? super Integer> s) { I<? super Integer> i = (I<? super Integer>) s; }\n    void d(S<? super Object> s) { I<? super Object> i = (I<? super Object>) s; }\n}\n";
    let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21", "-warn:none"])
    else {
        return;
    };
    assert!(lines.is_empty(), "{lines:?}");
}

#[test]
fn sealed_declared_interface_arguments_reject_super_object_casts() {
    let simple = "interface J {}\ninterface I<T> {}\nsealed interface S<T> permits P {}\nnon-sealed class P implements S<J>, I<J> {}\nclass V {\n    void d(S<? super Object> s) { I<? super Object> i = (I<? super Object>) s; }\n}\n";
    let Some(lines) = ecj_problems(&[("T.java", simple)], &["--release", "21", "-warn:none"])
    else {
        return;
    };
    assert_eq!(lines, ["Cannot cast from S<Object> to I<? super Object>"]);
    let parameterized = "interface I<T> {}\nsealed interface S<T> permits P {}\nnon-sealed class P implements S<Comparable<Integer>>, I<Comparable<Integer>> {}\nclass W {\n    void d(S<? super Object> s) { I<? super Object> i = (I<? super Object>) s; }\n}\n";
    let Some(lines) = ecj_problems(
        &[("T.java", parameterized)],
        &["--release", "21", "-warn:none"],
    ) else {
        return;
    };
    assert_eq!(lines, ["Cannot cast from S<Object> to I<? super Object>"]);
}

#[test]
fn sealed_nested_wildcard_enclosing_types_match_ecj() {
    let permitted_var = "interface R {}\nclass Outer<T> {\n    sealed class Maybe<U> permits Sub {}\n    final class Sub extends Maybe<Long> implements R {}\n}\nclass N3 {\n    void r(Outer<?>.Maybe<?> m) {\n        R r = (R) m;\n    }\n}\n";
    let Some(lines) = ecj_problems(
        &[("T.java", permitted_var)],
        &["--release", "21", "-warn:none"],
    ) else {
        return;
    };
    assert!(lines.is_empty(), "{lines:?}");
    let permitted_fixed = "interface R {}\nclass Outer<T> {\n    sealed class Maybe<U> permits Fixed {}\n}\nfinal class Fixed extends Outer<String>.Maybe<Long> implements R {\n    Fixed(Outer<String> o) { o.super(); }\n}\nclass N4 {\n    void r(Outer<?>.Maybe<?> m) {\n        R r = (R) m;\n    }\n}\n";
    let Some(lines) = ecj_problems(
        &[("T.java", permitted_fixed)],
        &["--release", "21", "-warn:none"],
    ) else {
        return;
    };
    assert!(lines.is_empty(), "{lines:?}");
    let source = "class Outer<T> {\n    sealed class Maybe<U> permits Sub {}\n    final class Sub extends Maybe<Long> {}\n}\nclass N {\n    void f(Outer<?>.Maybe<?> m) {\n        Outer<String>.Maybe<?> x = (Outer<String>.Maybe<?>) m;\n    }\n    void g(Outer<String>.Maybe<?> m) {\n        Outer<?>.Maybe<?> x = (Outer<?>.Maybe<?>) m;\n    }\n    void h(Outer<Integer>.Maybe<?> m) {\n        Outer<String>.Maybe<?> x = (Outer<String>.Maybe<?>) m;\n    }\n}\n";
    let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21", "-warn:none"])
    else {
        return;
    };
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with("Cannot cast from Outer<Integer>.Maybe<")
            && lines[0].contains("capture#")
            && lines[0].ends_with("to Outer<String>.Maybe<?>"),
        "{lines:?}"
    );
}

#[test]
fn sealed_wildcard_argument_containment_matches_ecj() {
    let sources = [
        "interface R {}\nclass Outer<T, U> {\n    sealed class Maybe<V> permits Sub {}\n}\nfinal class Sub extends Outer<? super Object, String>.Maybe<Long> implements R {\n    Sub(Outer<? super Object, String> o) { o.super(); }\n}\nclass T {\n    void r(Outer<Object, ?>.Maybe<?> m) { R r = (R) m; }\n}\n",
        "interface R {}\nclass Outer<T> {\n    sealed class Maybe<U> permits Sub {}\n}\nfinal class Sub extends Outer<?>.Maybe<Long> implements R {\n    Sub(Outer<?> o) { o.super(); }\n}\nclass T {\n    void r(Outer<? extends Object>.Maybe<?> m) { R r = (R) m; }\n}\n",
        "interface R {}\nclass Outer<T> {\n    sealed class Maybe<U> permits Sub {}\n}\nfinal class Sub extends Outer<? super Integer>.Maybe<Long> implements R {\n    Sub(Outer<? super Integer> o) { o.super(); }\n}\nclass T {\n    void r(Outer<? extends Object>.Maybe<?> m) { R r = (R) m; }\n}\n",
        "import java.util.List;\ninterface R {}\nclass Outer<T, U> {\n    sealed class Maybe<V> permits Sub {}\n}\nfinal class Sub extends Outer<List<? extends Object>, String>.Maybe<Long> implements R {\n    Sub(Outer<List<? extends Object>, String> o) { o.super(); }\n}\nclass T {\n    void r(Outer<List<?>, ?>.Maybe<?> m) { R r = (R) m; }\n}\n",
        "interface R {}\nclass Box<T extends Number> {}\nclass Outer<T, U> {\n    sealed class Maybe<V> permits Sub {}\n}\nfinal class Sub extends Outer<Box<?>, String>.Maybe<Long> implements R {\n    Sub(Outer<Box<?>, String> o) { o.super(); }\n}\nclass T {\n    void r(Outer<Box<? extends Number>, ?>.Maybe<?> m) { R r = (R) m; }\n}\n",
        "interface R {}\nclass Box<T extends Number & Comparable<T>> {}\nclass Outer<T, U> {\n    sealed class Maybe<V> permits Sub {}\n}\nfinal class Sub extends Outer<Box<?>, String>.Maybe<Long> implements R {\n    Sub(Outer<Box<?>, String> o) { o.super(); }\n}\nclass T {\n    void r(Outer<Box<? extends Number>, ?>.Maybe<?> m) { R r = (R) m; }\n}\n",
        "import java.io.Serializable;\ninterface R {}\nclass Box<T extends Object & Serializable> {}\nclass Outer<T, U> {\n    sealed class Maybe<V> permits Sub {}\n}\nfinal class Sub extends Outer<Box<?>, String>.Maybe<Long> implements R {\n    Sub(Outer<Box<?>, String> o) { o.super(); }\n}\nclass T {\n    void r(Outer<Box<? extends Object>, ?>.Maybe<?> m) { R r = (R) m; }\n}\n",
        "import java.io.Serializable;\ninterface R {}\nclass Box<T extends Serializable & Comparable<T>> {}\nclass Outer<T, U> {\n    sealed class Maybe<V> permits Sub {}\n}\nfinal class Sub extends Outer<Box<?>, String>.Maybe<Long> implements R {\n    Sub(Outer<Box<?>, String> o) { o.super(); }\n}\nclass T {\n    void r(Outer<Box<? extends Serializable>, ?>.Maybe<?> m) { R r = (R) m; }\n}\n",
    ];
    for source in sources {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21", "-warn:none"])
        else {
            return;
        };
        assert!(lines.is_empty(), "{lines:?}");
    }
    let rejected = "interface R {}\nclass Box<T extends Number> {}\nclass Outer<T, U> {\n    sealed class Maybe<V> permits Sub {}\n}\nfinal class Sub extends Outer<Box<? extends Integer>, String>.Maybe<Long> implements R {\n    Sub(Outer<Box<? extends Integer>, String> o) { o.super(); }\n}\nclass T {\n    void r(Outer<Box<?>, ?>.Maybe<?> m) { R r = (R) m; }\n}\n";
    let Some(lines) = ecj_problems(&[("T.java", rejected)], &["--release", "21", "-warn:none"])
    else {
        return;
    };
    assert_eq!(
        lines,
        ["Cannot cast from Outer<Box<?>,?>.Maybe<capture#1-of ?> to R"]
    );
}

#[test]
fn type_variable_bounds_are_verified_like_ecj() {
    let source = "interface A { int f(); int g(); int h(String s); default int d() { return 0; } }\ninterface B { long f(); long h(String s); long g(); int d(); }\nclass K { int f() { return 0; } }\ninterface M extends A, N { }\ninterface N { int f(); }\nclass X<T extends A & B> {}\nclass Y<T extends K & N, U extends A & M> {}\nclass Z { <T extends A & B> void m() {} <T extends A & B> Z() {} }\ninterface P<T> { T w(); }\ninterface Q<T> { T w(); }\nclass V<T extends P<?> & Q<Object>, U extends P<? extends Number> & Q<Number>, W extends P<?> & Q<String>> {}\n";
    let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21", "-warn:none"])
    else {
        return;
    };
    assert_eq!(
        lines,
        [
            "The return types are incompatible for the inherited methods A.h(String), B.h(String)",
            "The return types are incompatible for the inherited methods A.g(), B.g()",
            "The return types are incompatible for the inherited methods A.f(), B.f()",
            "The inherited method K.f() cannot reduce the visibility of the public abstract method in N",
        ]
    );
}

#[test]
fn method_type_variable_bounds_collide_like_ecj() {
    let source = "interface I<T> {}\ninterface A extends I<String> {}\ninterface B extends I<Integer> {}\nclass X { <T extends A & B> void m() {} <T extends A & B> X() {} <T extends A & I<String>> void ok() {} }\n";
    let Some(lines) = ecj_problems(&[("X.java", source)], &["--release", "21", "-warn:none"])
    else {
        return;
    };
    assert_eq!(
        lines,
        ["The interface I cannot be implemented more than once with different arguments: I<Integer> and I<String>";
            2]
    );
}

#[test]
fn private_methods_of_superclasses_do_not_hide_interface_methods_like_ecj() {
    let sources = [
        (
            "a/C2.java",
            "package a;\npublic class C2 extends b.C1 implements b.J {\n    String u() { return m(); }\n    String v() { return this.m(); }\n}\n",
        ),
        (
            "b/C0.java",
            "package b;\npublic class C0 implements J {\n    private String m(int a) { return \"\"; }\n    Object m(Object a) { return \"\"; }\n    private String m(String a) { return \"\"; }\n}\n",
        ),
        (
            "b/C1.java",
            "package b;\npublic class C1 extends C0 {\n    private String m() { return \"\"; }\n}\n",
        ),
        (
            "b/J.java",
            "package b;\npublic interface J { default String m() { return \"\"; } }\n",
        ),
    ];
    let Some(lines) = ecj_problems(&sources, &["--release", "21", "-warn:none"]) else {
        return;
    };
    assert_eq!(
        lines,
        ["Cannot reduce the visibility of the inherited method from J"]
    );
    let receiver = [
        (
            "p/C.java",
            "package p;\npublic class C implements J {\n    private String m(String a) { return \"\"; }\n}\n",
        ),
        (
            "p/J.java",
            "package p;\npublic interface J { default String m(String a) { return \"\"; } }\n",
        ),
        (
            "p/U.java",
            "package p;\nclass U { String u(C c) { return c.m(\"\"); } }\n",
        ),
    ];
    let Some(lines) = ecj_problems(&receiver, &["--release", "21", "-warn:none"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "Cannot reduce the visibility of the inherited method from J",
            "The method m(String) from the type C is not visible",
        ]
    );
}

#[test]
fn ambiguous_inherited_member_types_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[
            (
                "p/Base.java",
                "package p;\npublic class Base { public static class T { public static int K; } }\n",
            ),
            (
                "p/Named.java",
                "package p;\npublic interface Named { class T { public static int K; } }\n",
            ),
            (
                "p/Both.java",
                "package p;\npublic class Both extends Base implements Named { }\n",
            ),
            (
                "q/Simple.java",
                "package q;\nclass Simple extends p.Both {\n\tT field;\n\tint k = T.K;\n\tObject o = new T();\n\t@T int annotated;\n}\n",
            ),
            (
                "q/Qualified.java",
                "package q;\nimport static p.Both.*;\nclass Qualified<X extends p.Both> {\n\tp.Both.T field;\n\tint k = p.Both.T.K;\n\tX.T variable;\n\tT imported;\n}\n",
            ),
            (
                "q/Hides.java",
                "package q;\nclass Hides extends p.Both {\n\tstatic class T { }\n\tT field;\n}\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. ERROR in q/Simple.java (at line 3)
	T field;
	^
The type T is ambiguous
----------
2. ERROR in q/Simple.java (at line 4)
	int k = T.K;
	        ^
The type T is ambiguous
----------
3. ERROR in q/Simple.java (at line 5)
	Object o = new T();
	               ^
The type T is ambiguous
----------
4. ERROR in q/Simple.java (at line 6)
	@T int annotated;
	 ^
The type T is ambiguous
----------
----------
5. ERROR in q/Qualified.java (at line 4)
	p.Both.T field;
	^^^^^^^^
The type p.Both.T is ambiguous
----------
6. ERROR in q/Qualified.java (at line 5)
	int k = p.Both.T.K;
	        ^^^^^^^^
The type p.Both.T is ambiguous
----------
7. ERROR in q/Qualified.java (at line 6)
	X.T variable;
	^^^
The type X.T is ambiguous
----------
8. ERROR in q/Qualified.java (at line 7)
	T imported;
	^
The type T is ambiguous
----------
8 problems (8 errors)
"#
    );
}

#[test]
fn nested_class_on_demand_imports_read_like_ecj() {
    let Some(text) = ecj_files_text(
        &[
            (
                "p/A.java",
                "package p;\npublic class A extends S {\n\tstatic class H { public static class D { } }\n\tpublic static class O { public static class D { } }\n}\n",
            ),
            (
                "p/S.java",
                "package p;\npublic class S { public static class V { public static class D { } } }\n",
            ),
            (
                "p/N.java",
                "package p;\nclass N { public static class G { public static class D { } } }\n",
            ),
            (
                "q/U0.java",
                "package q;\nimport p.A.O.*;\nclass U0 { D field; }\n",
            ),
            (
                "q/U1.java",
                "package q;\nimport p.A.H.*;\nclass U1 { D field; }\n",
            ),
            (
                "q/U2.java",
                "package q;\nimport p.A.H.D;\nclass U2 { D field; }\n",
            ),
            (
                "q/U3.java",
                "package q;\nimport p.A.V.*;\nclass U3 { D field; }\n",
            ),
            (
                "q/U4.java",
                "package q;\nimport p.A$O.*;\nclass U4 { D field; }\n",
            ),
            (
                "q/U5.java",
                "package q;\nimport p.N.G.*;\nclass U5 { D field; }\n",
            ),
            (
                "q/U6.java",
                "package q;\nimport static p.A.V.*;\nclass U6 { D field; }\n",
            ),
        ],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        text,
        r#"----------
1. ERROR in q/U1.java (at line 2)
	import p.A.H.*;
	       ^^^^^
The type p.A.H is not visible
----------
2. ERROR in q/U1.java (at line 3)
	class U1 { D field; }
	           ^
D cannot be resolved to a type
----------
----------
3. ERROR in q/U2.java (at line 2)
	import p.A.H.D;
	       ^^^^^
The type p.A.H is not visible
----------
4. ERROR in q/U2.java (at line 3)
	class U2 { D field; }
	           ^
D cannot be resolved to a type
----------
----------
5. ERROR in q/U3.java (at line 2)
	import p.A.V.*;
	       ^^^^^
The import p.A.V cannot be resolved
----------
6. ERROR in q/U3.java (at line 3)
	class U3 { D field; }
	           ^
D cannot be resolved to a type
----------
----------
7. ERROR in q/U4.java (at line 2)
	import p.A$O.*;
	       ^^^^^
The import p.A$O cannot be resolved
----------
8. ERROR in q/U4.java (at line 3)
	class U4 { D field; }
	           ^
D cannot be resolved to a type
----------
----------
9. ERROR in q/U5.java (at line 2)
	import p.N.G.*;
	       ^^^
The type p.N is not visible
----------
10. ERROR in q/U5.java (at line 3)
	class U5 { D field; }
	           ^
D cannot be resolved to a type
----------
----------
11. ERROR in q/U6.java (at line 2)
	import static p.A.V.*;
	              ^^^^^
The import p.A.V cannot be resolved
----------
12. ERROR in q/U6.java (at line 3)
	class U6 { D field; }
	           ^
D cannot be resolved to a type
----------
12 problems (12 errors)
"#
    );
}

#[test]
fn switch_enum_labels_read_like_ecj() {
    ecj_exact(
        r#"import static java.util.concurrent.TimeUnit.*;
import java.util.concurrent.TimeUnit;
import java.util.List;
interface C {}
enum A implements C { X, Y; static final A ALIAS = X; }
class T {
  static final A F = A.X;
  int a(C c, A p) { return switch (c) { case F -> 1; case p.Y -> 2; case (A.X) -> 3; default -> 4; }; }
  int b(A c) { switch (c) { case ALIAS: return 1; case nope: return 2; case DAYS: return 3; case (Y): return 4; default: return 5; } }
  int c(Object c) { return switch (c) { case DAYS -> 1; case TimeUnit.DAYS -> 2; case DAYS -> 3; default -> 4; }; }
  int d(int c) { switch (c) { case 1L: return 1; case DAYS: return 2; default: return 3; } }
  int e(String c) { switch (c) { case 1: return 1; case DAYS: return 2; default: return 3; } }
  int f(Runnable c) { return switch (c) { case DAYS -> 1; case 1 -> 2; default -> 3; }; }
  int g(Comparable<?> c) { return switch (c) { case DAYS -> 1; default -> 2; }; }
  <U extends C> int h(U c) { return switch (c) { case A.X -> 1; default -> 2; }; }
  int i(List<? extends A> c) { switch (c.get(0)) { case X: return 1; default: return 2; } }
}
"#,
        r#"----------
1. ERROR in T.java (at line 8)
	int a(C c, A p) { return switch (c) { case F -> 1; case p.Y -> 2; case (A.X) -> 3; default -> 4; }; }
	                                           ^
The field T.F cannot be referenced from an enum case label; only enum constants can be used in enum switch
----------
2. ERROR in T.java (at line 8)
	int a(C c, A p) { return switch (c) { case F -> 1; case p.Y -> 2; case (A.X) -> 3; default -> 4; }; }
	                                                        ^^^
case expressions must be constant expressions
----------
3. WARNING in T.java (at line 8)
	int a(C c, A p) { return switch (c) { case F -> 1; case p.Y -> 2; case (A.X) -> 3; default -> 4; }; }
	                                                          ^
The static field A.Y should be accessed in a static way
----------
4. ERROR in T.java (at line 8)
	int a(C c, A p) { return switch (c) { case F -> 1; case p.Y -> 2; case (A.X) -> 3; default -> 4; }; }
	                                                                       ^^^^^
Enum constants cannot be surrounded by parenthesis
----------
5. ERROR in T.java (at line 9)
	int b(A c) { switch (c) { case ALIAS: return 1; case nope: return 2; case DAYS: return 3; case (Y): return 4; default: return 5; } }
	                               ^^^^^
The field A.ALIAS cannot be referenced from an enum case label; only enum constants can be used in enum switch
----------
6. ERROR in T.java (at line 9)
	int b(A c) { switch (c) { case ALIAS: return 1; case nope: return 2; case DAYS: return 3; case (Y): return 4; default: return 5; } }
	                                                     ^^^^
nope cannot be resolved or is not a field
----------
7. ERROR in T.java (at line 9)
	int b(A c) { switch (c) { case ALIAS: return 1; case nope: return 2; case DAYS: return 3; case (Y): return 4; default: return 5; } }
	                                                                          ^^^^
DAYS cannot be resolved or is not a field
----------
8. ERROR in T.java (at line 9)
	int b(A c) { switch (c) { case ALIAS: return 1; case nope: return 2; case DAYS: return 3; case (Y): return 4; default: return 5; } }
	                                                                                               ^^^
Enum constants cannot be surrounded by parenthesis
----------
9. ERROR in T.java (at line 10)
	int c(Object c) { return switch (c) { case DAYS -> 1; case TimeUnit.DAYS -> 2; case DAYS -> 3; default -> 4; }; }
	                                                                                    ^^^^
Duplicate case
----------
10. ERROR in T.java (at line 11)
	int d(int c) { switch (c) { case 1L: return 1; case DAYS: return 2; default: return 3; } }
	                                 ^^
Case constant of type long is incompatible with switch selector type int
----------
11. ERROR in T.java (at line 11)
	int d(int c) { switch (c) { case 1L: return 1; case DAYS: return 2; default: return 3; } }
	                                                    ^^^^
Case constant of type TimeUnit is incompatible with switch selector type int
----------
12. ERROR in T.java (at line 12)
	int e(String c) { switch (c) { case 1: return 1; case DAYS: return 2; default: return 3; } }
	                                    ^
Case constant of type int is incompatible with switch selector type String
----------
13. ERROR in T.java (at line 12)
	int e(String c) { switch (c) { case 1: return 1; case DAYS: return 2; default: return 3; } }
	                                                      ^^^^
Case constant of type TimeUnit is incompatible with switch selector type String
----------
14. ERROR in T.java (at line 13)
	int f(Runnable c) { return switch (c) { case DAYS -> 1; case 1 -> 2; default -> 3; }; }
	                                             ^^^^
Case constant of type TimeUnit is incompatible with switch selector type Runnable
----------
15. ERROR in T.java (at line 13)
	int f(Runnable c) { return switch (c) { case DAYS -> 1; case 1 -> 2; default -> 3; }; }
	                                                             ^
Case constant of type int is incompatible with switch selector type Runnable
----------
16. ERROR in T.java (at line 14)
	int g(Comparable<?> c) { return switch (c) { case DAYS -> 1; default -> 2; }; }
	                                                  ^^^^
Case constant of type TimeUnit is incompatible with switch selector type Comparable<capture#1-of ?>
----------
17. ERROR in T.java (at line 15)
	<U extends C> int h(U c) { return switch (c) { case A.X -> 1; default -> 2; }; }
	                                                    ^^^
Case constant of type A is incompatible with switch selector type U
----------
18. ERROR in T.java (at line 16)
	int i(List<? extends A> c) { switch (c.get(0)) { case X: return 1; default: return 2; } }
	                                                      ^
X cannot be resolved to a variable
----------
18 problems (17 errors, 1 warning)
"#,
    );
    ecj_exact(
        r#"import static java.util.concurrent.TimeUnit.*;
import java.util.concurrent.TimeUnit;
class T {
    static final TimeUnit F = DAYS;
    int a(TimeUnit c) { switch (c) { case (DAYS): return 1; case DAYS: return 2; default: return 0; } }
    int b(TimeUnit c, TimeUnit p) { switch (c) { case p.DAYS: return 1; case DAYS: return 2; case (TimeUnit.DAYS): return 3; default: return 0; } }
    int d(TimeUnit c, TimeUnit p) { return switch (c) { case p.DAYS -> 1; case null -> 2; case DAYS -> 3; default -> 0; }; }
    int e(TimeUnit c, TimeUnit p) { return switch (c) { case p.DAYS -> 1; case HOURS -> 3; }; }
    int f(TimeUnit c, TimeUnit p) { switch (c) { case p: return 1; case F: return 2; case (F): return 3; case 1: return 4; case "a": return 5; case Thread.State.NEW: return 6; default: return 0; } }
}
"#,
        r#"----------
1. ERROR in T.java (at line 5)
	int a(TimeUnit c) { switch (c) { case (DAYS): return 1; case DAYS: return 2; default: return 0; } }
	                                      ^^^^^^
Enum constants cannot be surrounded by parenthesis
----------
2. ERROR in T.java (at line 5)
	int a(TimeUnit c) { switch (c) { case (DAYS): return 1; case DAYS: return 2; default: return 0; } }
	                                                             ^^^^
Duplicate case
----------
3. ERROR in T.java (at line 6)
	int b(TimeUnit c, TimeUnit p) { switch (c) { case p.DAYS: return 1; case DAYS: return 2; case (TimeUnit.DAYS): return 3; default: return 0; } }
	                                                  ^^^^^^
case expressions must be constant expressions
----------
4. WARNING in T.java (at line 6)
	int b(TimeUnit c, TimeUnit p) { switch (c) { case p.DAYS: return 1; case DAYS: return 2; case (TimeUnit.DAYS): return 3; default: return 0; } }
	                                                    ^^^^
The static field TimeUnit.DAYS should be accessed in a static way
----------
5. ERROR in T.java (at line 6)
	int b(TimeUnit c, TimeUnit p) { switch (c) { case p.DAYS: return 1; case DAYS: return 2; case (TimeUnit.DAYS): return 3; default: return 0; } }
	                                                                                              ^^^^^^^^^^^^^^^
Enum constants cannot be surrounded by parenthesis
----------
6. ERROR in T.java (at line 6)
	int b(TimeUnit c, TimeUnit p) { switch (c) { case p.DAYS: return 1; case DAYS: return 2; case (TimeUnit.DAYS): return 3; default: return 0; } }
	                                                                                              ^^^^^^^^^^^^^^^
Duplicate case
----------
7. ERROR in T.java (at line 7)
	int d(TimeUnit c, TimeUnit p) { return switch (c) { case p.DAYS -> 1; case null -> 2; case DAYS -> 3; default -> 0; }; }
	                                                         ^^^^^^
case expressions must be constant expressions
----------
8. WARNING in T.java (at line 7)
	int d(TimeUnit c, TimeUnit p) { return switch (c) { case p.DAYS -> 1; case null -> 2; case DAYS -> 3; default -> 0; }; }
	                                                           ^^^^
The static field TimeUnit.DAYS should be accessed in a static way
----------
9. ERROR in T.java (at line 8)
	int e(TimeUnit c, TimeUnit p) { return switch (c) { case p.DAYS -> 1; case HOURS -> 3; }; }
	                                                         ^^^^^^
case expressions must be constant expressions
----------
10. WARNING in T.java (at line 8)
	int e(TimeUnit c, TimeUnit p) { return switch (c) { case p.DAYS -> 1; case HOURS -> 3; }; }
	                                                           ^^^^
The static field TimeUnit.DAYS should be accessed in a static way
----------
11. ERROR in T.java (at line 9)
	int f(TimeUnit c, TimeUnit p) { switch (c) { case p: return 1; case F: return 2; case (F): return 3; case 1: return 4; case "a": return 5; case Thread.State.NEW: return 6; default: return 0; } }
	                                                  ^
p cannot be resolved or is not a field
----------
12. ERROR in T.java (at line 9)
	int f(TimeUnit c, TimeUnit p) { switch (c) { case p: return 1; case F: return 2; case (F): return 3; case 1: return 4; case "a": return 5; case Thread.State.NEW: return 6; default: return 0; } }
	                                                                    ^
F cannot be resolved or is not a field
----------
13. ERROR in T.java (at line 9)
	int f(TimeUnit c, TimeUnit p) { switch (c) { case p: return 1; case F: return 2; case (F): return 3; case 1: return 4; case "a": return 5; case Thread.State.NEW: return 6; default: return 0; } }
	                                                                                      ^^^
F cannot be resolved or is not a field
----------
14. ERROR in T.java (at line 9)
	int f(TimeUnit c, TimeUnit p) { switch (c) { case p: return 1; case F: return 2; case (F): return 3; case 1: return 4; case "a": return 5; case Thread.State.NEW: return 6; default: return 0; } }
	                                                                                                          ^
Case constant of type int is incompatible with switch selector type TimeUnit
----------
15. ERROR in T.java (at line 9)
	int f(TimeUnit c, TimeUnit p) { switch (c) { case p: return 1; case F: return 2; case (F): return 3; case 1: return 4; case "a": return 5; case Thread.State.NEW: return 6; default: return 0; } }
	                                                                                                                            ^^^
Case constant of type String is incompatible with switch selector type TimeUnit
----------
16. ERROR in T.java (at line 9)
	int f(TimeUnit c, TimeUnit p) { switch (c) { case p: return 1; case F: return 2; case (F): return 3; case 1: return 4; case "a": return 5; case Thread.State.NEW: return 6; default: return 0; } }
	                                                                                                                                                ^^^^^^^^^^^^^^^^
Case constant of type Thread.State is incompatible with switch selector type TimeUnit
----------
16 problems (13 errors, 3 warnings)
"#,
    );
}

#[test]
fn functional_arguments_of_inapplicable_calls_read_like_ecj() {
    ecj_exact_release(
        r#"import java.util.*; import java.util.function.*; import java.util.stream.*;
class T<A> {
  void two(int a, Runnable r) { } void two(String a, Supplier<String> r) { }
  void va(Runnable... r) { } void mixed(String s, Function<String, Integer> f, Runnable r) { }
  <T> void gen(T t, Function<T, T> f) { } <T> void genr(List<T> t, Runnable f) { } void str(String s) { } void it(Iterable<String> s, IntFunction<int[]> f) { }
  static class In { In(String s, Runnable r) { } In(Runnable r, int k) { } } static int twice(int x) { return x; }
  void t(List<String> l, Map<String, Integer> m) {
    two(1, x -> { });
    two(1, 2, () -> { });
    two("a", () -> 1);
    two(true, () -> { });
    va(() -> { }, x -> { });
    va(() -> 1);
    mixed("a", s -> s.length(), () -> 5);
    mixed("a", s -> s.foo(), x -> { });
    gen("a", (x, y) -> x);
    genr("a", () -> { });
    genr(l, () -> 1);
    str(() -> "a");
    str(String::valueOf);
    str(x -> x);
    it(l, int[]::new);
    it(l, String::length);
    mixed("a", Integer::parseInt, T::twice);
    mixed("a", T::twice, this::t);
    mixed("a", String::nope, () -> { });
    new In(() -> { }, "a");
    new In(x -> { }, 1);
    new In("a", x -> { }) { };
    l.forEach(() -> { });
    l.forEach((String a, String b) -> { });
    l.forEach((Integer a) -> { });
    l.sort(x -> 1);
    l.sort((a, b) -> "x");
    l.sort((a, b) -> { });
    l.removeIf(x -> x);
    l.stream().map((a, b) -> a).toList();
    l.stream().map(a -> { }).toList();
    l.stream().filter(a -> a).toList();
    l.stream().filter((a, b) -> true).toList();
    l.stream().collect(Collectors.toMap(a -> a));
    l.stream().collect(Collectors.groupingBy((a, b) -> a));
    m.forEach(k -> { });
    m.computeIfAbsent("a", () -> 1);
    m.computeIfAbsent("a", k -> "b");
    m.merge("a", 1, x -> x);
    Optional.of("a").orElseGet(x -> x);
    Optional.of("a").orElseThrow(e -> e);
    Optional.of("a").map(String::nope);
    new Thread(x -> { }).start();
    new Thread(() -> { return 1; });
    Collections.sort(l, x -> 1);
    l.forEach((x -> { int y = z; }));
    l.forEach(x -> { int y = "a"; });
    two(1, x -> { int y = "a"; });
    str(((x) -> x));
    va(null, (final String x) -> { });
    va((@Deprecated String x) -> { });
    va((int... x) -> { });
    String s = l.stream().map(x -> x.length()).reduce((a) -> a);
  }
}
"#,
        "21",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 8)
	two(1, x -> { });
	^^^
The method two(int, Runnable) in the type T<A> is not applicable for the arguments (int, (<no type> x) -> {})
----------
2. ERROR in T.java (at line 8)
	two(1, x -> { });
	       ^^^^
Lambda expression's signature does not match the signature of the functional interface method run()
----------
3. ERROR in T.java (at line 9)
	two(1, 2, () -> { });
	^^^
The method two(int, Runnable) in the type T<A> is not applicable for the arguments (int, int, () -> {})
----------
4. ERROR in T.java (at line 10)
	two("a", () -> 1);
	^^^
The method two(String, Supplier<String>) in the type T<A> is not applicable for the arguments (String, () -> {})
----------
5. ERROR in T.java (at line 10)
	two("a", () -> 1);
	               ^
Type mismatch: cannot convert from int to String
----------
6. ERROR in T.java (at line 11)
	two(true, () -> { });
	^^^
The method two(int, Runnable) in the type T<A> is not applicable for the arguments (boolean, Runnable)
----------
7. ERROR in T.java (at line 12)
	va(() -> { }, x -> { });
	^^
The method va(Runnable...) in the type T<A> is not applicable for the arguments (Runnable, (<no type> x) -> {})
----------
8. ERROR in T.java (at line 12)
	va(() -> { }, x -> { });
	              ^^^^
Lambda expression's signature does not match the signature of the functional interface method run()
----------
9. ERROR in T.java (at line 13)
	va(() -> 1);
	^^
The method va(Runnable...) in the type T<A> is not applicable for the arguments (() -> {})
----------
10. ERROR in T.java (at line 13)
	va(() -> 1);
	         ^
Void methods cannot return a value
----------
11. ERROR in T.java (at line 14)
	mixed("a", s -> s.length(), () -> 5);
	^^^^^
The method mixed(String, Function<String,Integer>, Runnable) in the type T<A> is not applicable for the arguments (String, Function<String,Integer>, () -> {})
----------
12. ERROR in T.java (at line 14)
	mixed("a", s -> s.length(), () -> 5);
	                                  ^
Void methods cannot return a value
----------
13. ERROR in T.java (at line 15)
	mixed("a", s -> s.foo(), x -> { });
	^^^^^
The method mixed(String, Function<String,Integer>, Runnable) in the type T<A> is not applicable for the arguments (String, (<no type> s) -> {}, (<no type> x) -> {})
----------
14. ERROR in T.java (at line 15)
	mixed("a", s -> s.foo(), x -> { });
	                  ^^^
The method foo() is undefined for the type String
----------
15. ERROR in T.java (at line 15)
	mixed("a", s -> s.foo(), x -> { });
	                         ^^^^
Lambda expression's signature does not match the signature of the functional interface method run()
----------
16. ERROR in T.java (at line 16)
	gen("a", (x, y) -> x);
	^^^
The method gen(T, Function<T,T>) in the type T<A> is not applicable for the arguments (String, (<no type> x, <no type> y) -> {})
----------
17. ERROR in T.java (at line 16)
	gen("a", (x, y) -> x);
	         ^^^^^^^^^^^
Lambda expression's signature does not match the signature of the functional interface method apply(T)
----------
18. ERROR in T.java (at line 17)
	genr("a", () -> { });
	^^^^
The method genr(List<T>, Runnable) in the type T<A> is not applicable for the arguments (String, Runnable)
----------
19. ERROR in T.java (at line 18)
	genr(l, () -> 1);
	^^^^
The method genr(List<T>, Runnable) in the type T<A> is not applicable for the arguments (List<String>, () -> {})
----------
20. ERROR in T.java (at line 18)
	genr(l, () -> 1);
	              ^
Void methods cannot return a value
----------
21. ERROR in T.java (at line 19)
	str(() -> "a");
	^^^
The method str(String) in the type T<A> is not applicable for the arguments (() -> {})
----------
22. ERROR in T.java (at line 19)
	str(() -> "a");
	    ^^^^^^^^^
The target type of this expression must be a functional interface
----------
23. ERROR in T.java (at line 20)
	str(String::valueOf);
	^^^
The method str(String) in the type T<A> is not applicable for the arguments (String::valueOf)
----------
24. ERROR in T.java (at line 20)
	str(String::valueOf);
	    ^^^^^^^^^^^^^^^
The target type of this expression must be a functional interface
----------
25. ERROR in T.java (at line 21)
	str(x -> x);
	^^^
The method str(String) in the type T<A> is not applicable for the arguments ((<no type> x) -> {})
----------
26. ERROR in T.java (at line 21)
	str(x -> x);
	    ^^^^^^
The target type of this expression must be a functional interface
----------
27. ERROR in T.java (at line 23)
	it(l, String::length);
	^^
The method it(Iterable<String>, IntFunction<int[]>) in the type T<A> is not applicable for the arguments (List<String>, String::length)
----------
28. ERROR in T.java (at line 23)
	it(l, String::length);
	      ^^^^^^^^^^^^^^
The type String does not define length(int) that is applicable here
----------
29. ERROR in T.java (at line 24)
	mixed("a", Integer::parseInt, T::twice);
	^^^^^
The method mixed(String, Function<String,Integer>, Runnable) in the type T<A> is not applicable for the arguments (String, Function<String,Integer>, T::twice)
----------
30. ERROR in T.java (at line 24)
	mixed("a", Integer::parseInt, T::twice);
	                              ^^^^^^^^
The type T does not define twice() that is applicable here
----------
31. ERROR in T.java (at line 25)
	mixed("a", T::twice, this::t);
	^^^^^
The method mixed(String, Function<String,Integer>, Runnable) in the type T<A> is not applicable for the arguments (String, T::twice, this::t)
----------
32. ERROR in T.java (at line 25)
	mixed("a", T::twice, this::t);
	           ^^^^^^^^
The type T does not define twice(String) that is applicable here
----------
33. ERROR in T.java (at line 25)
	mixed("a", T::twice, this::t);
	                     ^^^^^^^
The type T<A> does not define t() that is applicable here
----------
34. ERROR in T.java (at line 26)
	mixed("a", String::nope, () -> { });
	^^^^^
The method mixed(String, Function<String,Integer>, Runnable) in the type T<A> is not applicable for the arguments (String, String::nope, Runnable)
----------
35. ERROR in T.java (at line 26)
	mixed("a", String::nope, () -> { });
	           ^^^^^^^^^^^^
The type String does not define nope(String) that is applicable here
----------
36. ERROR in T.java (at line 27)
	new In(() -> { }, "a");
	^^^^^^^^^^^^^^^^^^^^^^
The constructor T.In(() -> {}, String) is undefined
----------
37. ERROR in T.java (at line 27)
	new In(() -> { }, "a");
	       ^^^^^
The target type of this expression must be a functional interface
----------
38. ERROR in T.java (at line 28)
	new In(x -> { }, 1);
	^^^^^^^^^^^^^^^^^^^
The constructor T.In((<no type> x) -> {}, int) is undefined
----------
39. ERROR in T.java (at line 28)
	new In(x -> { }, 1);
	       ^^^^
The target type of this expression must be a functional interface
----------
40. ERROR in T.java (at line 29)
	new In("a", x -> { }) { };
	^^^^^^^^^^^^^^^^^^^^^^^^^
The constructor T.In(String, (<no type> x) -> {}) is undefined
----------
41. ERROR in T.java (at line 29)
	new In("a", x -> { }) { };
	            ^^^^
Lambda expression's signature does not match the signature of the functional interface method run()
----------
42. ERROR in T.java (at line 30)
	l.forEach(() -> { });
	  ^^^^^^^
The method forEach(Consumer<? super String>) in the type Iterable<String> is not applicable for the arguments (() -> {})
----------
43. ERROR in T.java (at line 30)
	l.forEach(() -> { });
	          ^^^^^
Lambda expression's signature does not match the signature of the functional interface method accept(? super String)
----------
44. ERROR in T.java (at line 31)
	l.forEach((String a, String b) -> { });
	  ^^^^^^^
The method forEach(Consumer<? super String>) in the type Iterable<String> is not applicable for the arguments ((String a, String b) -> {})
----------
45. ERROR in T.java (at line 31)
	l.forEach((String a, String b) -> { });
	          ^^^^^^^^^^^^^^^^^^^^^^^
Lambda expression's signature does not match the signature of the functional interface method accept(? super String)
----------
46. ERROR in T.java (at line 31)
	l.forEach((String a, String b) -> { });
	           ^^^^^^
Lambda expression's parameter a is expected to be of type ? super String
----------
47. ERROR in T.java (at line 32)
	l.forEach((Integer a) -> { });
	          ^^^^^^^^^^^^^^^^^^
Type mismatch: cannot convert from Consumer<Integer> to Consumer<? super String>
----------
48. ERROR in T.java (at line 33)
	l.sort(x -> 1);
	  ^^^^
The method sort(Comparator<? super String>) in the type List<String> is not applicable for the arguments ((<no type> x) -> {})
----------
49. ERROR in T.java (at line 33)
	l.sort(x -> 1);
	       ^^^^^^
Lambda expression's signature does not match the signature of the functional interface method compare(String, String)
----------
50. ERROR in T.java (at line 34)
	l.sort((a, b) -> "x");
	                 ^^^
Type mismatch: cannot convert from String to int
----------
51. ERROR in T.java (at line 35)
	l.sort((a, b) -> { });
	  ^^^^
The method sort(Comparator<? super String>) in the type List<String> is not applicable for the arguments ((<no type> a, <no type> b) -> {})
----------
52. ERROR in T.java (at line 36)
	l.removeIf(x -> x);
	                ^
Type mismatch: cannot convert from String to boolean
----------
53. ERROR in T.java (at line 37)
	l.stream().map((a, b) -> a).toList();
	           ^^^
The method map(Function<? super String,? extends R>) in the type Stream<String> is not applicable for the arguments ((<no type> a, <no type> b) -> {})
----------
54. ERROR in T.java (at line 37)
	l.stream().map((a, b) -> a).toList();
	               ^^^^^^^^^^^
Lambda expression's signature does not match the signature of the functional interface method apply(String)
----------
55. ERROR in T.java (at line 38)
	l.stream().map(a -> { }).toList();
	           ^^^
The method map(Function<? super String,? extends R>) in the type Stream<String> is not applicable for the arguments ((<no type> a) -> {})
----------
56. ERROR in T.java (at line 39)
	l.stream().filter(a -> a).toList();
	                       ^
Type mismatch: cannot convert from String to boolean
----------
57. ERROR in T.java (at line 40)
	l.stream().filter((a, b) -> true).toList();
	           ^^^^^^
The method filter(Predicate<? super String>) in the type Stream<String> is not applicable for the arguments ((<no type> a, <no type> b) -> {})
----------
58. ERROR in T.java (at line 40)
	l.stream().filter((a, b) -> true).toList();
	                  ^^^^^^^^^^^^^^
Lambda expression's signature does not match the signature of the functional interface method test(String)
----------
59. ERROR in T.java (at line 41)
	l.stream().collect(Collectors.toMap(a -> a));
	                              ^^^^^
The method toMap(Function<? super T,? extends K>, Function<? super T,? extends U>) in the type Collectors is not applicable for the arguments ((<no type> a) -> {})
----------
60. ERROR in T.java (at line 41)
	l.stream().collect(Collectors.toMap(a -> a));
	                                         ^
Type mismatch: cannot convert from T to K
----------
61. ERROR in T.java (at line 42)
	l.stream().collect(Collectors.groupingBy((a, b) -> a));
	                              ^^^^^^^^^^
The method groupingBy(Function<? super T,? extends K>) in the type Collectors is not applicable for the arguments ((<no type> a, <no type> b) -> {})
----------
62. ERROR in T.java (at line 42)
	l.stream().collect(Collectors.groupingBy((a, b) -> a));
	                                         ^^^^^^^^^^^
Lambda expression's signature does not match the signature of the functional interface method apply(T)
----------
63. ERROR in T.java (at line 43)
	m.forEach(k -> { });
	  ^^^^^^^
The method forEach(BiConsumer<? super String,? super Integer>) in the type Map<String,Integer> is not applicable for the arguments ((<no type> k) -> {})
----------
64. ERROR in T.java (at line 43)
	m.forEach(k -> { });
	          ^^^^
Lambda expression's signature does not match the signature of the functional interface method accept(String, Integer)
----------
65. ERROR in T.java (at line 44)
	m.computeIfAbsent("a", () -> 1);
	  ^^^^^^^^^^^^^^^
The method computeIfAbsent(String, Function<? super String,? extends Integer>) in the type Map<String,Integer> is not applicable for the arguments (String, () -> {})
----------
66. ERROR in T.java (at line 44)
	m.computeIfAbsent("a", () -> 1);
	                       ^^^^^^^
Lambda expression's signature does not match the signature of the functional interface method apply(? super String)
----------
67. ERROR in T.java (at line 45)
	m.computeIfAbsent("a", k -> "b");
	                            ^^^
Type mismatch: cannot convert from String to Integer
----------
68. ERROR in T.java (at line 46)
	m.merge("a", 1, x -> x);
	  ^^^^^
The method merge(String, Integer, BiFunction<? super Integer,? super Integer,? extends Integer>) in the type Map<String,Integer> is not applicable for the arguments (String, int, (<no type> x) -> {})
----------
69. ERROR in T.java (at line 46)
	m.merge("a", 1, x -> x);
	                ^^^^^^
Lambda expression's signature does not match the signature of the functional interface method apply(Integer, Integer)
----------
70. ERROR in T.java (at line 47)
	Optional.of("a").orElseGet(x -> x);
	                 ^^^^^^^^^
The method orElseGet(Supplier<? extends String>) in the type Optional<String> is not applicable for the arguments ((<no type> x) -> {})
----------
71. ERROR in T.java (at line 47)
	Optional.of("a").orElseGet(x -> x);
	                           ^^^^^^
Lambda expression's signature does not match the signature of the functional interface method get()
----------
72. ERROR in T.java (at line 48)
	Optional.of("a").orElseThrow(e -> e);
	                 ^^^^^^^^^^^
The method orElseThrow(Supplier<? extends X>) in the type Optional<String> is not applicable for the arguments ((<no type> e) -> {})
----------
73. ERROR in T.java (at line 48)
	Optional.of("a").orElseThrow(e -> e);
	                             ^^^^^^
Lambda expression's signature does not match the signature of the functional interface method get()
----------
74. ERROR in T.java (at line 49)
	Optional.of("a").map(String::nope);
	                 ^^^
The method map(Function<? super String,? extends U>) in the type Optional<String> is not applicable for the arguments (String::nope)
----------
75. ERROR in T.java (at line 49)
	Optional.of("a").map(String::nope);
	                     ^^^^^^^^^^^^
The type String does not define nope(String) that is applicable here
----------
76. ERROR in T.java (at line 50)
	new Thread(x -> { }).start();
	^^^^^^^^^^^^^^^^^^^^
The constructor Thread((<no type> x) -> {}) is undefined
----------
77. ERROR in T.java (at line 51)
	new Thread(() -> { return 1; });
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
The constructor Thread(() -> {}) is undefined
----------
78. ERROR in T.java (at line 52)
	Collections.sort(l, x -> 1);
	            ^^^^
The method sort(List<T>, Comparator<? super T>) in the type Collections is not applicable for the arguments (List<String>, (<no type> x) -> {})
----------
79. ERROR in T.java (at line 52)
	Collections.sort(l, x -> 1);
	                    ^^^^^^
Lambda expression's signature does not match the signature of the functional interface method compare(T, T)
----------
80. ERROR in T.java (at line 53)
	l.forEach((x -> { int y = z; }));
	                          ^
z cannot be resolved to a variable
----------
81. ERROR in T.java (at line 54)
	l.forEach(x -> { int y = "a"; });
	                         ^^^
Type mismatch: cannot convert from String to int
----------
82. ERROR in T.java (at line 55)
	two(1, x -> { int y = "a"; });
	^^^
The method two(int, Runnable) in the type T<A> is not applicable for the arguments (int, (<no type> x) -> {})
----------
83. ERROR in T.java (at line 55)
	two(1, x -> { int y = "a"; });
	       ^^^^
Lambda expression's signature does not match the signature of the functional interface method run()
----------
84. ERROR in T.java (at line 56)
	str(((x) -> x));
	^^^
The method str(String) in the type T<A> is not applicable for the arguments (((<no type> x) -> {}))
----------
85. ERROR in T.java (at line 56)
	str(((x) -> x));
	    ^^^^^^^^^^
The target type of this expression must be a functional interface
----------
86. ERROR in T.java (at line 57)
	va(null, (final String x) -> { });
	^^
The method va(Runnable...) in the type T<A> is not applicable for the arguments (null, (final String x) -> {})
----------
87. ERROR in T.java (at line 57)
	va(null, (final String x) -> { });
	         ^^^^^^^^^^^^^^^^^^^
Lambda expression's signature does not match the signature of the functional interface method run()
----------
88. ERROR in T.java (at line 58)
	va((@Deprecated String x) -> { });
	^^
The method va(Runnable...) in the type T<A> is not applicable for the arguments ((@Deprecated String x) -> {})
----------
89. ERROR in T.java (at line 58)
	va((@Deprecated String x) -> { });
	   ^^^^^^^^^^^^^^^^^^^^^^^^^
Lambda expression's signature does not match the signature of the functional interface method run()
----------
90. ERROR in T.java (at line 59)
	va((int... x) -> { });
	^^
The method va(Runnable...) in the type T<A> is not applicable for the arguments ((int... x) -> {})
----------
91. ERROR in T.java (at line 59)
	va((int... x) -> { });
	   ^^^^^^^^^^^^^
Lambda expression's signature does not match the signature of the functional interface method run()
----------
92. ERROR in T.java (at line 60)
	String s = l.stream().map(x -> x.length()).reduce((a) -> a);
	                                           ^^^^^^
The method reduce(BinaryOperator<Integer>) in the type Stream<Integer> is not applicable for the arguments ((<no type> a) -> {})
----------
93. ERROR in T.java (at line 60)
	String s = l.stream().map(x -> x.length()).reduce((a) -> a);
	                                                  ^^^^^^^^
Lambda expression's signature does not match the signature of the functional interface method apply(Integer, Integer)
----------
93 problems (93 errors)
"#,
    );
}

#[test]
fn unexhaustive_switches_read_like_ecj() {
    ecj_exact_release(
        r#"import java.util.*;
class T { enum E { A, B, C, D } sealed interface S permits X, Y { } record X(S a, int b) implements S { } record Y() implements S { } enum F { }
 int a(int i) { return switch (i) { case 1 -> 1; }; }
 int b(E e) { return switch (e) { case A -> 1; }; }
 int c(E e) { return switch (e) { case A, B, C -> 1; }; }
 int d(E e) { return switch (e) { case A, nope -> 1; }; }
 int e(E e) { return switch (e) { case nope -> 1; }; }
 int f(E e) { return switch (e) { case null -> 1; case A -> 2; }; }
 int g(E e) { return switch (e) { case E x when x == E.A -> 1; case B -> 2; }; }
 int h(E e) { return switch (e) { }; }
 int i(int i) { return switch (i) { }; }
 int j(Boolean i) { return switch (i) { case Boolean b when b -> 1; }; }
 int k(S s) { return switch (s) { case X x -> 1; }; }
 int l(S s) { return switch (s) { case X(Y y, var b) -> 1; case Y y -> 2; }; }
 int m(String s) { return switch (s.trim().toLowerCase()) { case "a" -> undefined; case "b" -> 2; }; }
 int n(E e) { return switch (E.valueOf("A")) { case A -> foo(); case B -> 2; }; }
 void p(Object o) { switch (o) { case String s -> { } case Integer i -> { } } switch (o) { case List l: break; } }
 void q(S s) { switch (s) { case X(var a, var b) -> { } } switch (s) { } }
 void s(String o) { switch (o) { case Integer n -> { } } }
 int t(F f) { return switch (f) { }; }
 void u(E e) { int x = switch ((e)) { case A -> { yield 1; } case B -> { yield 2; } }; var y = switch (e) { case A -> 1; case D -> 2; }; }
 int v(E e) { return switch (e) { case A -> throw new RuntimeException(); case B -> 1; }; }
 int w(E e) { return switch (e) { case A -> 1; case A -> 2; }; }
 int x(char c) { return switch (c) { case 'a': yield 1; case 'b': yield 2; }; }
 Runnable y(E e) { return () -> { int q = switch (e) { case A -> 1; }; }; }
 int aa(Object o) { return switch (o) { case String s when s.isEmpty() -> 1; case String s -> "a"; }; }
 int bb(E e) { switch (e) { case A: return 1; case B: return 2; case C: return 3; case D: return 4; } }
}
"#,
        "21",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 3)
	int a(int i) { return switch (i) { case 1 -> 1; }; }
	                              ^
A switch expression should have a default case
----------
2. ERROR in T.java (at line 4)
	int b(E e) { return switch (e) { case A -> 1; }; }
	                            ^
A Switch expression should cover all possible values
----------
3. ERROR in T.java (at line 4)
	int b(E e) { return switch (e) { case A -> 1; }; }
	                            ^
A Switch expression should cover all possible values
----------
4. ERROR in T.java (at line 4)
	int b(E e) { return switch (e) { case A -> 1; }; }
	                            ^
A Switch expression should cover all possible values
----------
5. ERROR in T.java (at line 5)
	int c(E e) { return switch (e) { case A, B, C -> 1; }; }
	                            ^
A Switch expression should cover all possible values
----------
6. ERROR in T.java (at line 6)
	int d(E e) { return switch (e) { case A, nope -> 1; }; }
	                            ^
A Switch expression should cover all possible values
----------
7. ERROR in T.java (at line 6)
	int d(E e) { return switch (e) { case A, nope -> 1; }; }
	                            ^
A Switch expression should cover all possible values
----------
8. ERROR in T.java (at line 6)
	int d(E e) { return switch (e) { case A, nope -> 1; }; }
	                            ^
A Switch expression should cover all possible values
----------
9. ERROR in T.java (at line 6)
	int d(E e) { return switch (e) { case A, nope -> 1; }; }
	                                         ^^^^
nope cannot be resolved or is not a field
----------
10. ERROR in T.java (at line 7)
	int e(E e) { return switch (e) { case nope -> 1; }; }
	                                      ^^^^
nope cannot be resolved or is not a field
----------
11. ERROR in T.java (at line 8)
	int f(E e) { return switch (e) { case null -> 1; case A -> 2; }; }
	                            ^
A Switch expression should cover all possible values
----------
12. ERROR in T.java (at line 8)
	int f(E e) { return switch (e) { case null -> 1; case A -> 2; }; }
	                            ^
A Switch expression should cover all possible values
----------
13. ERROR in T.java (at line 8)
	int f(E e) { return switch (e) { case null -> 1; case A -> 2; }; }
	                            ^
A Switch expression should cover all possible values
----------
14. ERROR in T.java (at line 9)
	int g(E e) { return switch (e) { case E x when x == E.A -> 1; case B -> 2; }; }
	                            ^
A Switch expression should cover all possible values
----------
15. ERROR in T.java (at line 9)
	int g(E e) { return switch (e) { case E x when x == E.A -> 1; case B -> 2; }; }
	                            ^
A Switch expression should cover all possible values
----------
16. ERROR in T.java (at line 9)
	int g(E e) { return switch (e) { case E x when x == E.A -> 1; case B -> 2; }; }
	                            ^
A Switch expression should cover all possible values
----------
17. ERROR in T.java (at line 10)
	int h(E e) { return switch (e) { }; }
	                    ^^^^^^^^^^^^^^
A switch expression should have at least one result expression
----------
18. ERROR in T.java (at line 10)
	int h(E e) { return switch (e) { }; }
	                            ^
A Switch expression should cover all possible values
----------
19. ERROR in T.java (at line 10)
	int h(E e) { return switch (e) { }; }
	                            ^
A Switch expression should cover all possible values
----------
20. ERROR in T.java (at line 10)
	int h(E e) { return switch (e) { }; }
	                            ^
A Switch expression should cover all possible values
----------
21. ERROR in T.java (at line 10)
	int h(E e) { return switch (e) { }; }
	                            ^
A Switch expression should cover all possible values
----------
22. ERROR in T.java (at line 11)
	int i(int i) { return switch (i) { }; }
	                      ^^^^^^^^^^^^^^
A switch expression should have at least one result expression
----------
23. ERROR in T.java (at line 11)
	int i(int i) { return switch (i) { }; }
	                              ^
A switch expression should have a default case
----------
24. ERROR in T.java (at line 12)
	int j(Boolean i) { return switch (i) { case Boolean b when b -> 1; }; }
	                                  ^
A switch expression should have a default case
----------
25. ERROR in T.java (at line 13)
	int k(S s) { return switch (s) { case X x -> 1; }; }
	                            ^
A switch expression should have a default case
----------
26. ERROR in T.java (at line 14)
	int l(S s) { return switch (s) { case X(Y y, var b) -> 1; case Y y -> 2; }; }
	                            ^
A switch expression should have a default case
----------
27. ERROR in T.java (at line 15)
	int m(String s) { return switch (s.trim().toLowerCase()) { case "a" -> undefined; case "b" -> 2; }; }
	                                 ^^^^^^^^^^^^^^^^^^^^^^
A switch expression should have a default case
----------
28. ERROR in T.java (at line 15)
	int m(String s) { return switch (s.trim().toLowerCase()) { case "a" -> undefined; case "b" -> 2; }; }
	                                                                       ^^^^^^^^^
undefined cannot be resolved to a variable
----------
29. ERROR in T.java (at line 16)
	int n(E e) { return switch (E.valueOf("A")) { case A -> foo(); case B -> 2; }; }
	                            ^^^^^^^^^^^^^^
A Switch expression should cover all possible values
----------
30. ERROR in T.java (at line 16)
	int n(E e) { return switch (E.valueOf("A")) { case A -> foo(); case B -> 2; }; }
	                            ^^^^^^^^^^^^^^
A Switch expression should cover all possible values
----------
31. ERROR in T.java (at line 16)
	int n(E e) { return switch (E.valueOf("A")) { case A -> foo(); case B -> 2; }; }
	                                                        ^^^
The method foo() is undefined for the type T
----------
32. ERROR in T.java (at line 17)
	void p(Object o) { switch (o) { case String s -> { } case Integer i -> { } } switch (o) { case List l: break; } }
	                           ^
An enhanced switch statement should be exhaustive; a default label expected
----------
33. ERROR in T.java (at line 17)
	void p(Object o) { switch (o) { case String s -> { } case Integer i -> { } } switch (o) { case List l: break; } }
	                                                                                     ^
An enhanced switch statement should be exhaustive; a default label expected
----------
34. ERROR in T.java (at line 18)
	void q(S s) { switch (s) { case X(var a, var b) -> { } } switch (s) { } }
	                      ^
An enhanced switch statement should be exhaustive; a default label expected
----------
35. ERROR in T.java (at line 18)
	void q(S s) { switch (s) { case X(var a, var b) -> { } } switch (s) { } }
	                                                                 ^
An enhanced switch statement should be exhaustive; a default label expected
----------
36. ERROR in T.java (at line 19)
	void s(String o) { switch (o) { case Integer n -> { } } }
	                                     ^^^^^^^^^
Type mismatch: cannot convert from String to Integer
----------
37. ERROR in T.java (at line 20)
	int t(F f) { return switch (f) { }; }
	                    ^^^^^^^^^^^^^^
A switch expression should have at least one result expression
----------
38. ERROR in T.java (at line 21)
	void u(E e) { int x = switch ((e)) { case A -> { yield 1; } case B -> { yield 2; } }; var y = switch (e) { case A -> 1; case D -> 2; }; }
	                              ^^^
A Switch expression should cover all possible values
----------
39. ERROR in T.java (at line 21)
	void u(E e) { int x = switch ((e)) { case A -> { yield 1; } case B -> { yield 2; } }; var y = switch (e) { case A -> 1; case D -> 2; }; }
	                              ^^^
A Switch expression should cover all possible values
----------
40. ERROR in T.java (at line 21)
	void u(E e) { int x = switch ((e)) { case A -> { yield 1; } case B -> { yield 2; } }; var y = switch (e) { case A -> 1; case D -> 2; }; }
	                                                                                                      ^
A Switch expression should cover all possible values
----------
41. ERROR in T.java (at line 21)
	void u(E e) { int x = switch ((e)) { case A -> { yield 1; } case B -> { yield 2; } }; var y = switch (e) { case A -> 1; case D -> 2; }; }
	                                                                                                      ^
A Switch expression should cover all possible values
----------
42. ERROR in T.java (at line 22)
	int v(E e) { return switch (e) { case A -> throw new RuntimeException(); case B -> 1; }; }
	                            ^
A Switch expression should cover all possible values
----------
43. ERROR in T.java (at line 22)
	int v(E e) { return switch (e) { case A -> throw new RuntimeException(); case B -> 1; }; }
	                            ^
A Switch expression should cover all possible values
----------
44. ERROR in T.java (at line 23)
	int w(E e) { return switch (e) { case A -> 1; case A -> 2; }; }
	                            ^
A Switch expression should cover all possible values
----------
45. ERROR in T.java (at line 23)
	int w(E e) { return switch (e) { case A -> 1; case A -> 2; }; }
	                            ^
A Switch expression should cover all possible values
----------
46. ERROR in T.java (at line 23)
	int w(E e) { return switch (e) { case A -> 1; case A -> 2; }; }
	                            ^
A Switch expression should cover all possible values
----------
47. ERROR in T.java (at line 23)
	int w(E e) { return switch (e) { case A -> 1; case A -> 2; }; }
	                                                   ^
Duplicate case
----------
48. ERROR in T.java (at line 24)
	int x(char c) { return switch (c) { case 'a': yield 1; case 'b': yield 2; }; }
	                               ^
A switch expression should have a default case
----------
49. ERROR in T.java (at line 25)
	Runnable y(E e) { return () -> { int q = switch (e) { case A -> 1; }; }; }
	                                                 ^
A Switch expression should cover all possible values
----------
50. ERROR in T.java (at line 25)
	Runnable y(E e) { return () -> { int q = switch (e) { case A -> 1; }; }; }
	                                                 ^
A Switch expression should cover all possible values
----------
51. ERROR in T.java (at line 25)
	Runnable y(E e) { return () -> { int q = switch (e) { case A -> 1; }; }; }
	                                                 ^
A Switch expression should cover all possible values
----------
52. ERROR in T.java (at line 26)
	int aa(Object o) { return switch (o) { case String s when s.isEmpty() -> 1; case String s -> "a"; }; }
	                                  ^
A switch expression should have a default case
----------
53. ERROR in T.java (at line 26)
	int aa(Object o) { return switch (o) { case String s when s.isEmpty() -> 1; case String s -> "a"; }; }
	                                                                                             ^^^
Type mismatch: cannot convert from String to int
----------
53 problems (53 errors)
"#,
    );
}

#[test]
fn unexhaustive_switches_list_the_missing_patterns_from_27_like_ecj() {
    ecj_exact_release(
        r#"class T { sealed interface S permits X, Y { } record X(S a, int b) implements S { } record Y() implements S { }
 int l(S s) { return switch (s) { case X(Y y, var b) -> 1; case Y y -> 2; }; }
 int m(X s) { return switch (s) { case X(Y y, var b) -> 1; }; }
 void q(S s) { switch (s) { case X(Y a, var b) -> { } } }
 int k(S s) { return switch (s) { case X x -> 1; }; }
 int a(Object s) { return switch (s) { case String x -> 1; }; }
}
"#,
        "27",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 2)
	int l(S s) { return switch (s) { case X(Y y, var b) -> 1; case Y y -> 2; }; }
	                            ^
A switch expression should have a default case, or add the missing case patterns: X(X _, int _)
----------
2. ERROR in T.java (at line 3)
	int m(X s) { return switch (s) { case X(Y y, var b) -> 1; }; }
	                            ^
A switch expression should have a default case, or add the missing case patterns: X(X _, int _)
----------
3. ERROR in T.java (at line 4)
	void q(S s) { switch (s) { case X(Y a, var b) -> { } } }
	                      ^
An enhanced switch statement should be exhaustive; a default label expected, or add the missing case patterns: X(X _, int _), Y _
----------
4. ERROR in T.java (at line 5)
	int k(S s) { return switch (s) { case X x -> 1; }; }
	                            ^
A switch expression should have a default case, or add the missing case patterns: Y _
----------
5. ERROR in T.java (at line 6)
	int a(Object s) { return switch (s) { case String x -> 1; }; }
	                                 ^
A switch expression should have a default case
----------
5 problems (5 errors)
"#,
    );
}

#[test]
fn failed_lambda_returns_in_generic_calls_read_like_ecj() {
    ecj_exact_release(
        r#"import java.util.*; import java.util.function.*; import java.util.stream.*;
class T {
  <T> void g(Function<T, T> f, T t) { } <T, R> R ap(T t, Function<T, R> f) { return null; } <R> void sup(Supplier<R> f) { } <R> R sup2(Supplier<R> f) { return null; } <R> R sup3(Supplier<List<R>> f) { return null; } static <R> List<R> st(Supplier<R> f) { return null; }
  <R> R two(Supplier<R> f, Supplier<R> g) { return null; }
  void t(List<String> l, Map<String, Integer> m) {
    sup2(() -> foo()).toString();
    l.stream().map(x -> x.foo()).map(x -> x.bar()).toList();
    l.stream().map(x -> foo(x)).collect(Collectors.toList());
    l.stream().map((String x) -> x.foo()).toList();
    l.stream().map(x -> x.foo()).forEach(x -> System.out.println(x));
    l.stream().filter(x -> x.foo()).map(x -> x.bar()).toList();
    l.stream().flatMap(x -> x.foo().stream()).toList();
    for (Object o : l.stream().map(x -> x.foo()).toList()) { }
    for (Object o : st(() -> foo())) { }
  }
  Object r1() { return sup2(() -> foo()); }
  List<String> r2(List<String> l) { return l.stream().map(x -> x.foo()).collect(Collectors.toList()); }
  Object fi = sup2(() -> foo());
}
"#,
        "21",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 6)
	sup2(() -> foo()).toString();
	^^^^
The method sup2(Supplier<R>) in the type T is not applicable for the arguments (() -> {})
----------
2. ERROR in T.java (at line 6)
	sup2(() -> foo()).toString();
	           ^^^
The method foo() is undefined for the type T
----------
3. ERROR in T.java (at line 7)
	l.stream().map(x -> x.foo()).map(x -> x.bar()).toList();
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
4. ERROR in T.java (at line 7)
	l.stream().map(x -> x.foo()).map(x -> x.bar()).toList();
	                      ^^^
The method foo() is undefined for the type String
----------
5. ERROR in T.java (at line 8)
	l.stream().map(x -> foo(x)).collect(Collectors.toList());
	^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
6. ERROR in T.java (at line 8)
	l.stream().map(x -> foo(x)).collect(Collectors.toList());
	                    ^^^
The method foo(String) is undefined for the type T
----------
7. ERROR in T.java (at line 9)
	l.stream().map((String x) -> x.foo()).toList();
	           ^^^
The method map(Function<? super String,? extends R>) in the type Stream<String> is not applicable for the arguments ((String x) -> {})
----------
8. ERROR in T.java (at line 9)
	l.stream().map((String x) -> x.foo()).toList();
	                               ^^^
The method foo() is undefined for the type String
----------
9. ERROR in T.java (at line 10)
	l.stream().map(x -> x.foo()).forEach(x -> System.out.println(x));
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
10. ERROR in T.java (at line 10)
	l.stream().map(x -> x.foo()).forEach(x -> System.out.println(x));
	                      ^^^
The method foo() is undefined for the type String
----------
11. ERROR in T.java (at line 11)
	l.stream().filter(x -> x.foo()).map(x -> x.bar()).toList();
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
12. ERROR in T.java (at line 11)
	l.stream().filter(x -> x.foo()).map(x -> x.bar()).toList();
	                         ^^^
The method foo() is undefined for the type String
----------
13. ERROR in T.java (at line 11)
	l.stream().filter(x -> x.foo()).map(x -> x.bar()).toList();
	                                           ^^^
The method bar() is undefined for the type String
----------
14. ERROR in T.java (at line 12)
	l.stream().flatMap(x -> x.foo().stream()).toList();
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> flatMap(Function<? super T,? extends Stream<? extends R>>)
----------
15. ERROR in T.java (at line 12)
	l.stream().flatMap(x -> x.foo().stream()).toList();
	                          ^^^
The method foo() is undefined for the type String
----------
16. ERROR in T.java (at line 13)
	for (Object o : l.stream().map(x -> x.foo()).toList()) { }
	                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
17. ERROR in T.java (at line 13)
	for (Object o : l.stream().map(x -> x.foo()).toList()) { }
	                                      ^^^
The method foo() is undefined for the type String
----------
18. ERROR in T.java (at line 14)
	for (Object o : st(() -> foo())) { }
	                ^^
The method st(Supplier<R>) in the type T is not applicable for the arguments (() -> {})
----------
19. ERROR in T.java (at line 14)
	for (Object o : st(() -> foo())) { }
	                         ^^^
The method foo() is undefined for the type T
----------
20. ERROR in T.java (at line 16)
	Object r1() { return sup2(() -> foo()); }
	                     ^^^^
The method sup2(Supplier<R>) in the type T is not applicable for the arguments (() -> {})
----------
21. ERROR in T.java (at line 16)
	Object r1() { return sup2(() -> foo()); }
	                                ^^^
The method foo() is undefined for the type T
----------
22. ERROR in T.java (at line 17)
	List<String> r2(List<String> l) { return l.stream().map(x -> x.foo()).collect(Collectors.toList()); }
	                                         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
23. ERROR in T.java (at line 17)
	List<String> r2(List<String> l) { return l.stream().map(x -> x.foo()).collect(Collectors.toList()); }
	                                                               ^^^
The method foo() is undefined for the type String
----------
24. ERROR in T.java (at line 18)
	Object fi = sup2(() -> foo());
	            ^^^^
The method sup2(Supplier<R>) in the type T is not applicable for the arguments (() -> {})
----------
25. ERROR in T.java (at line 18)
	Object fi = sup2(() -> foo());
	                       ^^^
The method foo() is undefined for the type T
----------
25 problems (25 errors)
"#,
    );
}

#[test]
fn generic_call_mismatches_read_like_ecj() {
    ecj_exact_release(
        r#"import java.util.*; import java.util.function.*; import java.util.stream.*;
class T {
  <T> void g(Function<T, T> f, T t) { } <T> T id(Supplier<T> s) { return null; } <T, R> R ap(T t, Function<T, R> f) { return null; } <T extends Number> void num(Supplier<T> s) { } <T> void p(T t, Predicate<T> p) { }
  void t(List<String> l, Map<String, Integer> m) {
    g(s -> 1, "a");
    g(s -> { return 1; }, "a");
    g(s -> s.foo(), "a");
    num(() -> "a");
    p("a", s -> 1);
    p("a", s -> s.foo());
    String a = id(() -> 1);
    List<Integer> d = l.stream().map(x -> x).toList();
    List<Integer> e = l.stream().map(x -> x.length() + "").collect(Collectors.toList());
    List<String> f = l.stream().map(x -> x.length()).collect(Collectors.toList());
    l.stream().map(x -> x.foo()).toList();
    l.stream().map(x -> { return x.foo(); }).toList();
    l.stream().map(x -> foo).toList();
    l.stream().map(x -> foo(x)).forEach(x -> { });
    l.stream().map(x -> new Foo(x)).toList();
    l.stream().map(String::foo).toList();
    l.stream().map(x -> { }).toList();
    l.stream().map(x -> { int y = x; return y; }).toList();
    l.stream().filter(x -> x.foo()).toList();
    l.stream().filter(x -> "a").toList();
    l.stream().mapToInt(x -> x).sum();
    l.stream().mapToInt(x -> "a").sum();
    l.stream().flatMap(x -> x.foo()).toList();
    l.stream().sorted((x, y) -> x).toList();
    l.stream().sorted(Comparator.comparing(x -> x.length()).reversed()).toList();
    l.stream().reduce("", (x, y) -> 1);
    l.stream().reduce(0, (x, y) -> x + y, Integer::sum);
    l.stream().anyMatch(x -> x);
    m.computeIfAbsent("a", k -> k.foo());
    m.entrySet().stream().map(x -> x.getKey().foo()).toList();
    m.computeIfPresent("a", (k, v) -> "x");
    Optional.of("a").map(x -> x.foo()).get();
    Optional.of("a").orElseGet(() -> 1);
    Stream.of(1, 2).map(x -> x.foo()).toList();
    Arrays.stream(new String[0]).map(x -> x.foo()).toArray(String[]::new);
    IntStream.range(0, 1).map(x -> "a").sum();
    var q = l.stream().map(x -> x.foo()).findFirst();
    return;
  }
}
"#,
        "21",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 5)
	g(s -> 1, "a");
	       ^
Type mismatch: cannot convert from int to String
----------
2. ERROR in T.java (at line 6)
	g(s -> { return 1; }, "a");
	                ^
Type mismatch: cannot convert from int to String
----------
3. ERROR in T.java (at line 7)
	g(s -> s.foo(), "a");
	         ^^^
The method foo() is undefined for the type String
----------
4. ERROR in T.java (at line 8)
	num(() -> "a");
	^^^
The method num(Supplier<T>) in the type T is not applicable for the arguments (() -> {})
----------
5. ERROR in T.java (at line 8)
	num(() -> "a");
	          ^^^
Type mismatch: cannot convert from String to T
----------
6. ERROR in T.java (at line 9)
	p("a", s -> 1);
	            ^
Type mismatch: cannot convert from int to boolean
----------
7. ERROR in T.java (at line 10)
	p("a", s -> s.foo());
	              ^^^
The method foo() is undefined for the type String
----------
8. ERROR in T.java (at line 11)
	String a = id(() -> 1);
	           ^^^^^^^^^^^
Type mismatch: cannot convert from Integer to String
----------
9. ERROR in T.java (at line 12)
	List<Integer> d = l.stream().map(x -> x).toList();
	                  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Type mismatch: cannot convert from List<String> to List<Integer>
----------
10. ERROR in T.java (at line 13)
	List<Integer> e = l.stream().map(x -> x.length() + "").collect(Collectors.toList());
	                  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Type mismatch: cannot convert from List<String> to List<Integer>
----------
11. ERROR in T.java (at line 14)
	List<String> f = l.stream().map(x -> x.length()).collect(Collectors.toList());
	                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Type mismatch: cannot convert from List<Integer> to List<String>
----------
12. ERROR in T.java (at line 15)
	l.stream().map(x -> x.foo()).toList();
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
13. ERROR in T.java (at line 15)
	l.stream().map(x -> x.foo()).toList();
	                      ^^^
The method foo() is undefined for the type String
----------
14. ERROR in T.java (at line 16)
	l.stream().map(x -> { return x.foo(); }).toList();
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
15. ERROR in T.java (at line 16)
	l.stream().map(x -> { return x.foo(); }).toList();
	                               ^^^
The method foo() is undefined for the type String
----------
16. ERROR in T.java (at line 17)
	l.stream().map(x -> foo).toList();
	^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
17. ERROR in T.java (at line 17)
	l.stream().map(x -> foo).toList();
	                    ^^^
foo cannot be resolved to a variable
----------
18. ERROR in T.java (at line 18)
	l.stream().map(x -> foo(x)).forEach(x -> { });
	^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
19. ERROR in T.java (at line 18)
	l.stream().map(x -> foo(x)).forEach(x -> { });
	                    ^^^
The method foo(String) is undefined for the type T
----------
20. ERROR in T.java (at line 19)
	l.stream().map(x -> new Foo(x)).toList();
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
21. ERROR in T.java (at line 19)
	l.stream().map(x -> new Foo(x)).toList();
	                        ^^^
Foo cannot be resolved to a type
----------
22. ERROR in T.java (at line 20)
	l.stream().map(String::foo).toList();
	           ^^^
The method map(Function<? super String,? extends R>) in the type Stream<String> is not applicable for the arguments (String::foo)
----------
23. ERROR in T.java (at line 20)
	l.stream().map(String::foo).toList();
	               ^^^^^^^^^^^
The type String does not define foo(String) that is applicable here
----------
24. ERROR in T.java (at line 21)
	l.stream().map(x -> { }).toList();
	           ^^^
The method map(Function<? super String,? extends R>) in the type Stream<String> is not applicable for the arguments ((<no type> x) -> {})
----------
25. ERROR in T.java (at line 22)
	l.stream().map(x -> { int y = x; return y; }).toList();
	                              ^
Type mismatch: cannot convert from String to int
----------
26. ERROR in T.java (at line 23)
	l.stream().filter(x -> x.foo()).toList();
	                         ^^^
The method foo() is undefined for the type String
----------
27. ERROR in T.java (at line 24)
	l.stream().filter(x -> "a").toList();
	                       ^^^
Type mismatch: cannot convert from String to boolean
----------
28. ERROR in T.java (at line 25)
	l.stream().mapToInt(x -> x).sum();
	                         ^
Type mismatch: cannot convert from String to int
----------
29. ERROR in T.java (at line 26)
	l.stream().mapToInt(x -> "a").sum();
	                         ^^^
Type mismatch: cannot convert from String to int
----------
30. ERROR in T.java (at line 27)
	l.stream().flatMap(x -> x.foo()).toList();
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> flatMap(Function<? super T,? extends Stream<? extends R>>)
----------
31. ERROR in T.java (at line 27)
	l.stream().flatMap(x -> x.foo()).toList();
	                          ^^^
The method foo() is undefined for the type String
----------
32. ERROR in T.java (at line 28)
	l.stream().sorted((x, y) -> x).toList();
	                            ^
Type mismatch: cannot convert from String to int
----------
33. ERROR in T.java (at line 29)
	l.stream().sorted(Comparator.comparing(x -> x.length()).reversed()).toList();
	                  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <T, U> comparing(Function<? super T,? extends U>)
----------
34. ERROR in T.java (at line 29)
	l.stream().sorted(Comparator.comparing(x -> x.length()).reversed()).toList();
	                                              ^^^^^^
The method length() is undefined for the type Object
----------
35. ERROR in T.java (at line 30)
	l.stream().reduce("", (x, y) -> 1);
	                                ^
Type mismatch: cannot convert from int to String
----------
36. ERROR in T.java (at line 31)
	l.stream().reduce(0, (x, y) -> x + y, Integer::sum);
	                               ^^^^^
Type mismatch: cannot convert from String to Integer
----------
37. ERROR in T.java (at line 32)
	l.stream().anyMatch(x -> x);
	                         ^
Type mismatch: cannot convert from String to boolean
----------
38. ERROR in T.java (at line 33)
	m.computeIfAbsent("a", k -> k.foo());
	                              ^^^
The method foo() is undefined for the type String
----------
39. ERROR in T.java (at line 34)
	m.entrySet().stream().map(x -> x.getKey().foo()).toList();
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
40. ERROR in T.java (at line 34)
	m.entrySet().stream().map(x -> x.getKey().foo()).toList();
	                                          ^^^
The method foo() is undefined for the type String
----------
41. ERROR in T.java (at line 35)
	m.computeIfPresent("a", (k, v) -> "x");
	                                  ^^^
Type mismatch: cannot convert from String to Integer
----------
42. ERROR in T.java (at line 36)
	Optional.of("a").map(x -> x.foo()).get();
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <U> map(Function<? super T,? extends U>)
----------
43. ERROR in T.java (at line 36)
	Optional.of("a").map(x -> x.foo()).get();
	                            ^^^
The method foo() is undefined for the type String
----------
44. ERROR in T.java (at line 37)
	Optional.of("a").orElseGet(() -> 1);
	                 ^^^^^^^^^
The method orElseGet(Supplier<? extends String>) in the type Optional<String> is not applicable for the arguments (() -> {})
----------
45. ERROR in T.java (at line 37)
	Optional.of("a").orElseGet(() -> 1);
	                                 ^
Type mismatch: cannot convert from int to String
----------
46. ERROR in T.java (at line 38)
	Stream.of(1, 2).map(x -> x.foo()).toList();
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
47. ERROR in T.java (at line 38)
	Stream.of(1, 2).map(x -> x.foo()).toList();
	                           ^^^
The method foo() is undefined for the type Integer
----------
48. ERROR in T.java (at line 39)
	Arrays.stream(new String[0]).map(x -> x.foo()).toArray(String[]::new);
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
49. ERROR in T.java (at line 39)
	Arrays.stream(new String[0]).map(x -> x.foo()).toArray(String[]::new);
	                                        ^^^
The method foo() is undefined for the type String
----------
50. ERROR in T.java (at line 40)
	IntStream.range(0, 1).map(x -> "a").sum();
	                               ^^^
Type mismatch: cannot convert from String to int
----------
51. ERROR in T.java (at line 41)
	var q = l.stream().map(x -> x.foo()).findFirst();
	        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
52. ERROR in T.java (at line 41)
	var q = l.stream().map(x -> x.foo()).findFirst();
	                              ^^^
The method foo() is undefined for the type String
----------
52 problems (52 errors)
"#,
    );
}

#[test]
fn calls_on_primitive_receivers_read_like_ecj() {
    ecj_exact_release(
        r#"import java.util.*;
class T { int f; int g() { return 1; }
 void t(int i, String s, int[] a, List<String> l) {
  i.foo();
  s.length().foo();
  s.length().foo(1, s);
  (i).foo();
  a[0].bar();
  f.equals(1);
  this.f.equals(1);
  g().toString();
  this.g().toString().length();
  1.5.foo();
  boolean b = s.isEmpty().equals(true);
  foo(s.length().bar());
  s.length() .foo();
  l.size().compareTo(1);
  l.forEach(x -> x.length().foo());
  s.length().foo(undefined);
  s.length().foo(x -> 1, () -> 2);
  s.length().foo(null, l);
  int j = i.length();
  if (i.equals(null)) { }
 }
}
"#,
        "21",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 4)
	i.foo();
	^^^^^^^
Cannot invoke foo() on the primitive type int
----------
2. ERROR in T.java (at line 5)
	s.length().foo();
	^^^^^^^^^^^^^^^^
Cannot invoke foo() on the primitive type int
----------
3. ERROR in T.java (at line 6)
	s.length().foo(1, s);
	^^^^^^^^^^^^^^^^^^^^
Cannot invoke foo(int, String) on the primitive type int
----------
4. ERROR in T.java (at line 7)
	(i).foo();
	^^^^^^^^^
Cannot invoke foo() on the primitive type int
----------
5. ERROR in T.java (at line 8)
	a[0].bar();
	^^^^^^^^^^
Cannot invoke bar() on the primitive type int
----------
6. ERROR in T.java (at line 9)
	f.equals(1);
	^^^^^^^^^^^
Cannot invoke equals(int) on the primitive type int
----------
7. ERROR in T.java (at line 10)
	this.f.equals(1);
	^^^^^^^^^^^^^^^^
Cannot invoke equals(int) on the primitive type int
----------
8. ERROR in T.java (at line 11)
	g().toString();
	^^^^^^^^^^^^^^
Cannot invoke toString() on the primitive type int
----------
9. ERROR in T.java (at line 12)
	this.g().toString().length();
	^^^^^^^^^^^^^^^^^^^
Cannot invoke toString() on the primitive type int
----------
10. ERROR in T.java (at line 13)
	1.5.foo();
	^^^^^^^^^
Cannot invoke foo() on the primitive type double
----------
11. ERROR in T.java (at line 14)
	boolean b = s.isEmpty().equals(true);
	            ^^^^^^^^^^^^^^^^^^^^^^^^
Cannot invoke equals(boolean) on the primitive type boolean
----------
12. ERROR in T.java (at line 15)
	foo(s.length().bar());
	    ^^^^^^^^^^^^^^^^
Cannot invoke bar() on the primitive type int
----------
13. ERROR in T.java (at line 16)
	s.length() .foo();
	^^^^^^^^^^^^^^^^^
Cannot invoke foo() on the primitive type int
----------
14. ERROR in T.java (at line 17)
	l.size().compareTo(1);
	^^^^^^^^^^^^^^^^^^^^^
Cannot invoke compareTo(int) on the primitive type int
----------
15. ERROR in T.java (at line 18)
	l.forEach(x -> x.length().foo());
	               ^^^^^^^^^^^^^^^^
Cannot invoke foo() on the primitive type int
----------
16. ERROR in T.java (at line 19)
	s.length().foo(undefined);
	               ^^^^^^^^^
undefined cannot be resolved to a variable
----------
17. ERROR in T.java (at line 20)
	s.length().foo(x -> 1, () -> 2);
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot invoke foo((<no type> x) -> {}, () -> {}) on the primitive type int
----------
18. ERROR in T.java (at line 21)
	s.length().foo(null, l);
	^^^^^^^^^^^^^^^^^^^^^^^
Cannot invoke foo(null, List<String>) on the primitive type int
----------
19. ERROR in T.java (at line 22)
	int j = i.length();
	        ^^^^^^^^^^
Cannot invoke length() on the primitive type int
----------
20. ERROR in T.java (at line 23)
	if (i.equals(null)) { }
	    ^^^^^^^^^^^^^^
Cannot invoke equals(null) on the primitive type int
----------
20 problems (20 errors)
"#,
    );
}

#[test]
fn raw_arguments_of_calls_on_primitive_receivers_read_like_ecj() {
    ecj_exact_release(
        r#"import java.util.*;
class T {
    void a(int i) { i.foo(new ArrayList(), p -> p); }
    void b() { null.foo(new ArrayList(), p -> p); }
    void c(int i) { i.foo(new ArrayList(), undefined); }
}
class Other { }
"#,
        "21",
        &[],
        r#"----------
1. ERROR in T.java (at line 3)
	void a(int i) { i.foo(new ArrayList(), p -> p); }
	                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot invoke foo(ArrayList, (<no type> p) -> {}) on the primitive type int
----------
2. WARNING in T.java (at line 3)
	void a(int i) { i.foo(new ArrayList(), p -> p); }
	                          ^^^^^^^^^
ArrayList is a raw type. References to generic type ArrayList<E> should be parameterized
----------
3. ERROR in T.java (at line 4)
	void b() { null.foo(new ArrayList(), p -> p); }
	           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot invoke foo(ArrayList, (<no type> p) -> {}) on the primitive type null
----------
4. WARNING in T.java (at line 4)
	void b() { null.foo(new ArrayList(), p -> p); }
	                        ^^^^^^^^^
ArrayList is a raw type. References to generic type ArrayList<E> should be parameterized
----------
5. WARNING in T.java (at line 5)
	void c(int i) { i.foo(new ArrayList(), undefined); }
	                          ^^^^^^^^^
ArrayList is a raw type. References to generic type ArrayList<E> should be parameterized
----------
6. ERROR in T.java (at line 5)
	void c(int i) { i.foo(new ArrayList(), undefined); }
	                                       ^^^^^^^^^
undefined cannot be resolved to a variable
----------
6 problems (3 errors, 3 warnings)
"#,
    );
}

#[test]
fn failed_nested_inference_reads_like_ecj() {
    ecj_exact_release(
        r#"import java.util.*; import java.util.function.*; import java.util.stream.*;
class T {
  <R> R sup2(Supplier<R> f) { return null; } static <R> List<R> st(Supplier<R> f) { return null; } void take(Object o) { } void takeS(String o) { } void takeL(List<String> o) { } <T> T id(T t) { return t; } <T> void lst(List<T> t) { }
  void t(List<String> l, Map<String, Integer> m) {
    l.sort(Comparator.comparing(x -> x.foo()));
    l.sort(Comparator.comparing(x -> x.length()));
    l.sort(Comparator.comparing(x -> foo(x)));
    l.sort(Comparator.comparing((String x) -> x.foo()));
    l.sort(Comparator.comparing(String::foo));
    l.sort(Comparator.comparing(x -> x.foo()).reversed());
    l.sort(Comparator.comparingInt(x -> x.foo()));
    l.stream().sorted(Comparator.comparing(x -> x.foo())).toList();
    Collections.sort(l, Comparator.comparing(x -> x.foo()));
    l.stream().collect(Collectors.toMap(x -> x.foo(), x -> x));
    l.stream().collect(Collectors.toMap(x -> x, x -> x.foo()));
    l.stream().collect(Collectors.toMap(x -> foo(x), x -> x));
    l.stream().collect(Collectors.groupingBy(x -> x.foo()));
    l.stream().collect(Collectors.groupingBy(x -> x.foo(), Collectors.counting()));
    l.stream().collect(Collectors.groupingBy(x -> x, Collectors.mapping(x -> x.foo(), Collectors.toList())));
    l.stream().collect(Collectors.partitioningBy(x -> x.foo()));
    l.stream().collect(Collectors.groupingBy(String::foo));
    l.stream().collect(Collectors.joining(1));
    Map<String, String> a = l.stream().collect(Collectors.toMap(x -> x.foo(), x -> x));
    Map<String, Integer> b = l.stream().collect(Collectors.toMap(x -> x, x -> x));
    Map<String, List<String>> c = l.stream().collect(Collectors.groupingBy(x -> x.length()));
    Map<String, List<String>> d = l.stream().collect(Collectors.groupingBy(x -> x.foo()));
    List<String> e = l.stream().map(x -> x.foo()).collect(Collectors.toList());
    List<String> f = l.stream().map(x -> x.foo()).toList();
    Stream<String> g = l.stream().map(x -> x.foo());
  }
  void u(List<String> l, Map<String, Integer> m) {
    take(sup2(() -> foo()));
    takeS(sup2(() -> foo()));
    takeL(st(() -> foo()));
    takeS(l.stream().map(x -> x.foo()).findFirst().get());
    take(l.stream().map(x -> x.foo()).toList());
    takeL(l.stream().map(x -> x.foo()).toList());
    take(l.stream().map(x -> x.foo()));
    id(l.stream().map(x -> x.foo()));
    lst(l.stream().map(x -> x.foo()).toList());
    System.out.println(sup2(() -> foo()));
    System.out.println(l.stream().map(x -> x.foo()).toList());
    l.add(sup2(() -> foo()));
    sup2(() -> sup2(() -> foo()));
    l.addAll(l.stream().map(x -> x.foo()).collect(Collectors.toList()));
    new ArrayList<>(l.stream().map(x -> x.foo()).toList());
    new ArrayList<String>(l.stream().map(x -> x.foo()).toList());
    Optional.of(l.stream().map(x -> x.foo()));
    takeS(Optional.of("a").map(x -> x.foo()).orElse("b"));
    takeS(id(foo()));
    id(id(foo()));
    takeL(List.of(1));
    takeL(Arrays.asList(1, 2));
    lst(1);
    lst(List.of(foo()));
  }
  String v(List<String> l) { return l.stream().map(x -> x.foo()).collect(Collectors.joining()); }
  List<Integer> w(List<String> l) { return l.stream().map(x -> x.trim()).collect(Collectors.toList()); }
  Stream<Integer> x(List<String> l) { return l.stream().map(x -> x.trim()); }
}
"#,
        "21",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 5)
	l.sort(Comparator.comparing(x -> x.foo()));
	                                   ^^^
The method foo() is undefined for the type Object
----------
2. ERROR in T.java (at line 7)
	l.sort(Comparator.comparing(x -> foo(x)));
	                                 ^^^
The method foo(Object) is undefined for the type T
----------
3. ERROR in T.java (at line 8)
	l.sort(Comparator.comparing((String x) -> x.foo()));
	                  ^^^^^^^^^
The method comparing(Function<? super T,? extends U>) in the type Comparator is not applicable for the arguments ((String x) -> {})
----------
4. ERROR in T.java (at line 8)
	l.sort(Comparator.comparing((String x) -> x.foo()));
	                            ^^^^^^^^^^^^^^^^^^^^^
Type mismatch: cannot convert from Function<String,U> to Function<? super T,? extends U>
----------
5. ERROR in T.java (at line 9)
	l.sort(Comparator.comparing(String::foo));
	                  ^^^^^^^^^
The method comparing(Function<? super T,? extends U>) in the type Comparator is not applicable for the arguments (String::foo)
----------
6. ERROR in T.java (at line 9)
	l.sort(Comparator.comparing(String::foo));
	                            ^^^^^^^^^^^
The type String does not define foo(T) that is applicable here
----------
7. ERROR in T.java (at line 10)
	l.sort(Comparator.comparing(x -> x.foo()).reversed());
	       ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <T, U> comparing(Function<? super T,? extends U>)
----------
8. ERROR in T.java (at line 10)
	l.sort(Comparator.comparing(x -> x.foo()).reversed());
	                                   ^^^
The method foo() is undefined for the type Object
----------
9. ERROR in T.java (at line 11)
	l.sort(Comparator.comparingInt(x -> x.foo()));
	                                      ^^^
The method foo() is undefined for the type String
----------
10. ERROR in T.java (at line 12)
	l.stream().sorted(Comparator.comparing(x -> x.foo())).toList();
	                                              ^^^
The method foo() is undefined for the type Object
----------
11. ERROR in T.java (at line 13)
	Collections.sort(l, Comparator.comparing(x -> x.foo()));
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <T> sort(List<T>, Comparator<? super T>)
----------
12. ERROR in T.java (at line 13)
	Collections.sort(l, Comparator.comparing(x -> x.foo()));
	                                                ^^^
The method foo() is undefined for the type String
----------
13. ERROR in T.java (at line 14)
	l.stream().collect(Collectors.toMap(x -> x.foo(), x -> x));
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R, A> collect(Collector<? super T,A,R>)
----------
14. ERROR in T.java (at line 14)
	l.stream().collect(Collectors.toMap(x -> x.foo(), x -> x));
	                                           ^^^
The method foo() is undefined for the type String
----------
15. ERROR in T.java (at line 15)
	l.stream().collect(Collectors.toMap(x -> x, x -> x.foo()));
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R, A> collect(Collector<? super T,A,R>)
----------
16. ERROR in T.java (at line 15)
	l.stream().collect(Collectors.toMap(x -> x, x -> x.foo()));
	                                                   ^^^
The method foo() is undefined for the type String
----------
17. ERROR in T.java (at line 16)
	l.stream().collect(Collectors.toMap(x -> foo(x), x -> x));
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R, A> collect(Collector<? super T,A,R>)
----------
18. ERROR in T.java (at line 16)
	l.stream().collect(Collectors.toMap(x -> foo(x), x -> x));
	                                         ^^^
The method foo(String) is undefined for the type T
----------
19. ERROR in T.java (at line 17)
	l.stream().collect(Collectors.groupingBy(x -> x.foo()));
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R, A> collect(Collector<? super T,A,R>)
----------
20. ERROR in T.java (at line 17)
	l.stream().collect(Collectors.groupingBy(x -> x.foo()));
	                                                ^^^
The method foo() is undefined for the type String
----------
21. ERROR in T.java (at line 18)
	l.stream().collect(Collectors.groupingBy(x -> x.foo(), Collectors.counting()));
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R, A> collect(Collector<? super T,A,R>)
----------
22. ERROR in T.java (at line 18)
	l.stream().collect(Collectors.groupingBy(x -> x.foo(), Collectors.counting()));
	                                                ^^^
The method foo() is undefined for the type String
----------
23. ERROR in T.java (at line 19)
	l.stream().collect(Collectors.groupingBy(x -> x, Collectors.mapping(x -> x.foo(), Collectors.toList())));
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R, A> collect(Collector<? super T,A,R>)
----------
24. ERROR in T.java (at line 19)
	l.stream().collect(Collectors.groupingBy(x -> x, Collectors.mapping(x -> x.foo(), Collectors.toList())));
	                                                                           ^^^
The method foo() is undefined for the type String
----------
25. ERROR in T.java (at line 20)
	l.stream().collect(Collectors.partitioningBy(x -> x.foo()));
	                                                    ^^^
The method foo() is undefined for the type String
----------
26. ERROR in T.java (at line 21)
	l.stream().collect(Collectors.groupingBy(String::foo));
	                              ^^^^^^^^^^
The method groupingBy(Function<? super T,? extends K>) in the type Collectors is not applicable for the arguments (String::foo)
----------
27. ERROR in T.java (at line 21)
	l.stream().collect(Collectors.groupingBy(String::foo));
	                                         ^^^^^^^^^^^
The type String does not define foo(T) that is applicable here
----------
28. ERROR in T.java (at line 22)
	l.stream().collect(Collectors.joining(1));
	                              ^^^^^^^
The method joining(CharSequence) in the type Collectors is not applicable for the arguments (int)
----------
29. ERROR in T.java (at line 23)
	Map<String, String> a = l.stream().collect(Collectors.toMap(x -> x.foo(), x -> x));
	                        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Type mismatch: cannot convert from Map<Object,Object> to Map<String,String>
----------
30. ERROR in T.java (at line 23)
	Map<String, String> a = l.stream().collect(Collectors.toMap(x -> x.foo(), x -> x));
	                                                                   ^^^
The method foo() is undefined for the type String
----------
31. ERROR in T.java (at line 24)
	Map<String, Integer> b = l.stream().collect(Collectors.toMap(x -> x, x -> x));
	                         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Type mismatch: cannot convert from Map<Object,Object> to Map<String,Integer>
----------
32. ERROR in T.java (at line 25)
	Map<String, List<String>> c = l.stream().collect(Collectors.groupingBy(x -> x.length()));
	                              ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Type mismatch: cannot convert from Map<Object,List<String>> to Map<String,List<String>>
----------
33. ERROR in T.java (at line 26)
	Map<String, List<String>> d = l.stream().collect(Collectors.groupingBy(x -> x.foo()));
	                              ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Type mismatch: cannot convert from Map<Object,List<String>> to Map<String,List<String>>
----------
34. ERROR in T.java (at line 26)
	Map<String, List<String>> d = l.stream().collect(Collectors.groupingBy(x -> x.foo()));
	                                                                              ^^^
The method foo() is undefined for the type String
----------
35. ERROR in T.java (at line 27)
	List<String> e = l.stream().map(x -> x.foo()).collect(Collectors.toList());
	                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
36. ERROR in T.java (at line 27)
	List<String> e = l.stream().map(x -> x.foo()).collect(Collectors.toList());
	                                       ^^^
The method foo() is undefined for the type String
----------
37. ERROR in T.java (at line 28)
	List<String> f = l.stream().map(x -> x.foo()).toList();
	                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
38. ERROR in T.java (at line 28)
	List<String> f = l.stream().map(x -> x.foo()).toList();
	                                       ^^^
The method foo() is undefined for the type String
----------
39. ERROR in T.java (at line 29)
	Stream<String> g = l.stream().map(x -> x.foo());
	                                         ^^^
The method foo() is undefined for the type String
----------
40. ERROR in T.java (at line 32)
	take(sup2(() -> foo()));
	     ^^^^
The method sup2(Supplier<R>) in the type T is not applicable for the arguments (() -> {})
----------
41. ERROR in T.java (at line 32)
	take(sup2(() -> foo()));
	                ^^^
The method foo() is undefined for the type T
----------
42. ERROR in T.java (at line 33)
	takeS(sup2(() -> foo()));
	      ^^^^
The method sup2(Supplier<R>) in the type T is not applicable for the arguments (() -> {})
----------
43. ERROR in T.java (at line 33)
	takeS(sup2(() -> foo()));
	                 ^^^
The method foo() is undefined for the type T
----------
44. ERROR in T.java (at line 34)
	takeL(st(() -> foo()));
	      ^^
The method st(Supplier<R>) in the type T is not applicable for the arguments (() -> {})
----------
45. ERROR in T.java (at line 34)
	takeL(st(() -> foo()));
	               ^^^
The method foo() is undefined for the type T
----------
46. ERROR in T.java (at line 35)
	takeS(l.stream().map(x -> x.foo()).findFirst().get());
	      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
47. ERROR in T.java (at line 35)
	takeS(l.stream().map(x -> x.foo()).findFirst().get());
	                            ^^^
The method foo() is undefined for the type String
----------
48. ERROR in T.java (at line 36)
	take(l.stream().map(x -> x.foo()).toList());
	     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
49. ERROR in T.java (at line 36)
	take(l.stream().map(x -> x.foo()).toList());
	                           ^^^
The method foo() is undefined for the type String
----------
50. ERROR in T.java (at line 37)
	takeL(l.stream().map(x -> x.foo()).toList());
	      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
51. ERROR in T.java (at line 37)
	takeL(l.stream().map(x -> x.foo()).toList());
	                            ^^^
The method foo() is undefined for the type String
----------
52. ERROR in T.java (at line 38)
	take(l.stream().map(x -> x.foo()));
	                           ^^^
The method foo() is undefined for the type String
----------
53. ERROR in T.java (at line 39)
	id(l.stream().map(x -> x.foo()));
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <T> id(T)
----------
54. ERROR in T.java (at line 39)
	id(l.stream().map(x -> x.foo()));
	                         ^^^
The method foo() is undefined for the type String
----------
55. ERROR in T.java (at line 40)
	lst(l.stream().map(x -> x.foo()).toList());
	    ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
56. ERROR in T.java (at line 40)
	lst(l.stream().map(x -> x.foo()).toList());
	                          ^^^
The method foo() is undefined for the type String
----------
57. ERROR in T.java (at line 41)
	System.out.println(sup2(() -> foo()));
	                   ^^^^
The method sup2(Supplier<R>) in the type T is not applicable for the arguments (() -> {})
----------
58. ERROR in T.java (at line 41)
	System.out.println(sup2(() -> foo()));
	                              ^^^
The method foo() is undefined for the type T
----------
59. ERROR in T.java (at line 42)
	System.out.println(l.stream().map(x -> x.foo()).toList());
	                   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
60. ERROR in T.java (at line 42)
	System.out.println(l.stream().map(x -> x.foo()).toList());
	                                         ^^^
The method foo() is undefined for the type String
----------
61. ERROR in T.java (at line 43)
	l.add(sup2(() -> foo()));
	      ^^^^
The method sup2(Supplier<R>) in the type T is not applicable for the arguments (() -> {})
----------
62. ERROR in T.java (at line 43)
	l.add(sup2(() -> foo()));
	                 ^^^
The method foo() is undefined for the type T
----------
63. ERROR in T.java (at line 44)
	sup2(() -> sup2(() -> foo()));
	^^^^
The method sup2(Supplier<R>) in the type T is not applicable for the arguments (() -> {})
----------
64. ERROR in T.java (at line 44)
	sup2(() -> sup2(() -> foo()));
	           ^^^^
The method sup2(Supplier<R>) in the type T is not applicable for the arguments (() -> {})
----------
65. ERROR in T.java (at line 44)
	sup2(() -> sup2(() -> foo()));
	                      ^^^
The method foo() is undefined for the type T
----------
66. ERROR in T.java (at line 45)
	l.addAll(l.stream().map(x -> x.foo()).collect(Collectors.toList()));
	         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
67. ERROR in T.java (at line 45)
	l.addAll(l.stream().map(x -> x.foo()).collect(Collectors.toList()));
	                               ^^^
The method foo() is undefined for the type String
----------
68. ERROR in T.java (at line 46)
	new ArrayList<>(l.stream().map(x -> x.foo()).toList());
	                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
69. ERROR in T.java (at line 46)
	new ArrayList<>(l.stream().map(x -> x.foo()).toList());
	                                      ^^^
The method foo() is undefined for the type String
----------
70. ERROR in T.java (at line 47)
	new ArrayList<String>(l.stream().map(x -> x.foo()).toList());
	                      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
71. ERROR in T.java (at line 47)
	new ArrayList<String>(l.stream().map(x -> x.foo()).toList());
	                                            ^^^
The method foo() is undefined for the type String
----------
72. ERROR in T.java (at line 48)
	Optional.of(l.stream().map(x -> x.foo()));
	^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <T> of(T)
----------
73. ERROR in T.java (at line 48)
	Optional.of(l.stream().map(x -> x.foo()));
	                                  ^^^
The method foo() is undefined for the type String
----------
74. ERROR in T.java (at line 49)
	takeS(Optional.of("a").map(x -> x.foo()).orElse("b"));
	      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <U> map(Function<? super T,? extends U>)
----------
75. ERROR in T.java (at line 49)
	takeS(Optional.of("a").map(x -> x.foo()).orElse("b"));
	                                  ^^^
The method foo() is undefined for the type String
----------
76. ERROR in T.java (at line 50)
	takeS(id(foo()));
	         ^^^
The method foo() is undefined for the type T
----------
77. ERROR in T.java (at line 51)
	id(id(foo()));
	      ^^^
The method foo() is undefined for the type T
----------
78. ERROR in T.java (at line 52)
	takeL(List.of(1));
	^^^^^
The method takeL(List<String>) in the type T is not applicable for the arguments (List<Integer>)
----------
79. ERROR in T.java (at line 53)
	takeL(Arrays.asList(1, 2));
	^^^^^
The method takeL(List<String>) in the type T is not applicable for the arguments (List<Integer>)
----------
80. ERROR in T.java (at line 54)
	lst(1);
	^^^
The method lst(List<T>) in the type T is not applicable for the arguments (int)
----------
81. ERROR in T.java (at line 55)
	lst(List.of(foo()));
	            ^^^
The method foo() is undefined for the type T
----------
82. ERROR in T.java (at line 57)
	String v(List<String> l) { return l.stream().map(x -> x.foo()).collect(Collectors.joining()); }
	                                  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Cannot infer type argument(s) for <R> map(Function<? super T,? extends R>)
----------
83. ERROR in T.java (at line 57)
	String v(List<String> l) { return l.stream().map(x -> x.foo()).collect(Collectors.joining()); }
	                                                        ^^^
The method foo() is undefined for the type String
----------
84. ERROR in T.java (at line 58)
	List<Integer> w(List<String> l) { return l.stream().map(x -> x.trim()).collect(Collectors.toList()); }
	                                         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Type mismatch: cannot convert from List<String> to List<Integer>
----------
85. ERROR in T.java (at line 59)
	Stream<Integer> x(List<String> l) { return l.stream().map(x -> x.trim()); }
	                                           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
Type mismatch: cannot convert from Stream<Object> to Stream<Integer>
----------
85 problems (85 errors)
"#,
    );
}

#[test]
fn conditional_and_untested_lambda_arguments_read_like_ecj() {
    ecj_exact_release(
        r#"import java.util.*; import java.util.function.*;
class T { void f(Function<String, Integer> f) { } void r(Runnable r) { } void s(String s) { } void c(Comparator<String> c) { } <T> void g(Supplier<T> s) { } void b(boolean b, Function<String, Integer> f) { } void bi(BinaryOperator<String> f, int k) { } void ib(int k, BinaryOperator<String> f) { } void ff(String a, Function<String, Integer> f) { }
 void t(boolean b, String x, int i) {
  s(b ? y -> y : null);
  s(b ? "a" : y -> y);
  f(b ? y -> 1 : null);
  f(b ? y -> "a" : y -> 1);
  f(b ? (y, z) -> 1 : null);
  f(b ? y -> 1 : "a");
  c(b ? null : (p, q) -> "a");
  s(b ? String::length : null);
  s(b ? 1 : 2);
  s(b ? "a" : 2);
  f(b ? null : (y -> 1));
  Function<String, Integer> h = b ? y -> "a" : null;
  ff(1, y -> 1);
  ff(1, y -> y.length());
  ff(1, y -> "a");
  ff(1, y -> { return 1; });
  ff(1, y -> y);
  ff(1, (String y) -> 1);
  ff(1, String::length);
  ff("a", y -> 1, 2);
  ib("a", (p, q) -> p + q);
  ib("a", (p, q) -> p);
  ib("a", (p, q) -> "z");
  bi((p, q) -> p + q, "a");
  bi((p, q) -> p.concat(q), "a");
  r(() -> { }, 1);
  ff(1, y -> Integer.valueOf(1));
  ff(1, y -> i);
  ff(1, y -> 1 + 1);
  ff(1, y -> { int k = 2; return k; });
 }
}
"#,
        "21",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 4)
	s(b ? y -> y : null);
	^
The method s(String) in the type T is not applicable for the arguments ((b ? (<no type> y) -> y : null))
----------
2. ERROR in T.java (at line 4)
	s(b ? y -> y : null);
	      ^^^^^^
The target type of this expression must be a functional interface
----------
3. ERROR in T.java (at line 5)
	s(b ? "a" : y -> y);
	^
The method s(String) in the type T is not applicable for the arguments ((b ? "a" : (<no type> y) -> y))
----------
4. ERROR in T.java (at line 5)
	s(b ? "a" : y -> y);
	            ^^^^^^
The target type of this expression must be a functional interface
----------
5. ERROR in T.java (at line 7)
	f(b ? y -> "a" : y -> 1);
	           ^^^
Type mismatch: cannot convert from String to Integer
----------
6. ERROR in T.java (at line 8)
	f(b ? (y, z) -> 1 : null);
	^
The method f(Function<String,Integer>) in the type T is not applicable for the arguments ((b ? (<no type> y, <no type> z) -> 1 : null))
----------
7. ERROR in T.java (at line 8)
	f(b ? (y, z) -> 1 : null);
	      ^^^^^^^^^^^
Lambda expression's signature does not match the signature of the functional interface method apply(String)
----------
8. ERROR in T.java (at line 9)
	f(b ? y -> 1 : "a");
	               ^^^
Type mismatch: cannot convert from String to Function<String,Integer>
----------
9. ERROR in T.java (at line 10)
	c(b ? null : (p, q) -> "a");
	                       ^^^
Type mismatch: cannot convert from String to int
----------
10. ERROR in T.java (at line 11)
	s(b ? String::length : null);
	^
The method s(String) in the type T is not applicable for the arguments ((b ? String::length : null))
----------
11. ERROR in T.java (at line 11)
	s(b ? String::length : null);
	      ^^^^^^^^^^^^^^
The target type of this expression must be a functional interface
----------
12. ERROR in T.java (at line 12)
	s(b ? 1 : 2);
	^
The method s(String) in the type T is not applicable for the arguments (int)
----------
13. ERROR in T.java (at line 13)
	s(b ? "a" : 2);
	^
The method s(String) in the type T is not applicable for the arguments ((b ? "a" : 2))
----------
14. ERROR in T.java (at line 13)
	s(b ? "a" : 2);
	            ^
Type mismatch: cannot convert from int to String
----------
15. ERROR in T.java (at line 15)
	Function<String, Integer> h = b ? y -> "a" : null;
	                                       ^^^
Type mismatch: cannot convert from String to Integer
----------
16. ERROR in T.java (at line 16)
	ff(1, y -> 1);
	^^
The method ff(String, Function<String,Integer>) in the type T is not applicable for the arguments (int, (<no type> y) -> {})
----------
17. ERROR in T.java (at line 17)
	ff(1, y -> y.length());
	^^
The method ff(String, Function<String,Integer>) in the type T is not applicable for the arguments (int, (<no type> y) -> {})
----------
18. ERROR in T.java (at line 18)
	ff(1, y -> "a");
	^^
The method ff(String, Function<String,Integer>) in the type T is not applicable for the arguments (int, (<no type> y) -> {})
----------
19. ERROR in T.java (at line 18)
	ff(1, y -> "a");
	           ^^^
Type mismatch: cannot convert from String to Integer
----------
20. ERROR in T.java (at line 19)
	ff(1, y -> { return 1; });
	^^
The method ff(String, Function<String,Integer>) in the type T is not applicable for the arguments (int, Function<String,Integer>)
----------
21. ERROR in T.java (at line 20)
	ff(1, y -> y);
	^^
The method ff(String, Function<String,Integer>) in the type T is not applicable for the arguments (int, (<no type> y) -> {})
----------
22. ERROR in T.java (at line 20)
	ff(1, y -> y);
	           ^
Type mismatch: cannot convert from String to Integer
----------
23. ERROR in T.java (at line 21)
	ff(1, (String y) -> 1);
	^^
The method ff(String, Function<String,Integer>) in the type T is not applicable for the arguments (int, (String y) -> {})
----------
24. ERROR in T.java (at line 22)
	ff(1, String::length);
	^^
The method ff(String, Function<String,Integer>) in the type T is not applicable for the arguments (int, Function<String,Integer>)
----------
25. ERROR in T.java (at line 23)
	ff("a", y -> 1, 2);
	^^
The method ff(String, Function<String,Integer>) in the type T is not applicable for the arguments (String, (<no type> y) -> {}, int)
----------
26. ERROR in T.java (at line 24)
	ib("a", (p, q) -> p + q);
	^^
The method ib(int, BinaryOperator<String>) in the type T is not applicable for the arguments (String, (<no type> p, <no type> q) -> {})
----------
27. ERROR in T.java (at line 25)
	ib("a", (p, q) -> p);
	^^
The method ib(int, BinaryOperator<String>) in the type T is not applicable for the arguments (String, (<no type> p, <no type> q) -> {})
----------
28. ERROR in T.java (at line 26)
	ib("a", (p, q) -> "z");
	^^
The method ib(int, BinaryOperator<String>) in the type T is not applicable for the arguments (String, (<no type> p, <no type> q) -> {})
----------
29. ERROR in T.java (at line 27)
	bi((p, q) -> p + q, "a");
	^^
The method bi(BinaryOperator<String>, int) in the type T is not applicable for the arguments (BinaryOperator<String>, String)
----------
30. ERROR in T.java (at line 28)
	bi((p, q) -> p.concat(q), "a");
	^^
The method bi(BinaryOperator<String>, int) in the type T is not applicable for the arguments (BinaryOperator<String>, String)
----------
31. ERROR in T.java (at line 29)
	r(() -> { }, 1);
	^
The method r(Runnable) in the type T is not applicable for the arguments (Runnable, int)
----------
32. ERROR in T.java (at line 30)
	ff(1, y -> Integer.valueOf(1));
	^^
The method ff(String, Function<String,Integer>) in the type T is not applicable for the arguments (int, (<no type> y) -> {})
----------
33. ERROR in T.java (at line 31)
	ff(1, y -> i);
	^^
The method ff(String, Function<String,Integer>) in the type T is not applicable for the arguments (int, (<no type> y) -> {})
----------
34. ERROR in T.java (at line 32)
	ff(1, y -> 1 + 1);
	^^
The method ff(String, Function<String,Integer>) in the type T is not applicable for the arguments (int, (<no type> y) -> {})
----------
35. ERROR in T.java (at line 33)
	ff(1, y -> { int k = 2; return k; });
	^^
The method ff(String, Function<String,Integer>) in the type T is not applicable for the arguments (int, Function<String,Integer>)
----------
35 problems (35 errors)
"#,
    );
}

#[test]
fn switches_over_unknown_patterns_read_like_ecj() {
    ecj_exact_release(
        r#"class T { enum E { A, B, C }
 void r(Object o) { switch (o) { case Nope n -> { } } }
 int s(Object o) { return switch (o) { case Nope n -> 1; }; }
 int t(Object o) { return switch (o) { case Nope n -> 1; default -> 2; }; }
}
"#,
        "21",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 2)
	void r(Object o) { switch (o) { case Nope n -> { } } }
	                           ^
An enhanced switch statement should be exhaustive; a default label expected
----------
2. ERROR in T.java (at line 2)
	void r(Object o) { switch (o) { case Nope n -> { } } }
	                                     ^^^^
Nope cannot be resolved to a type
----------
3. ERROR in T.java (at line 3)
	int s(Object o) { return switch (o) { case Nope n -> 1; }; }
	                                 ^
A switch expression should have a default case
----------
4. ERROR in T.java (at line 3)
	int s(Object o) { return switch (o) { case Nope n -> 1; }; }
	                                           ^^^^
Nope cannot be resolved to a type
----------
5. ERROR in T.java (at line 4)
	int t(Object o) { return switch (o) { case Nope n -> 1; default -> 2; }; }
	                                           ^^^^
Nope cannot be resolved to a type
----------
5 problems (5 errors)
"#,
    );
}

#[test]
fn missing_enum_constants_warn_like_ecj() {
    ecj_exact_release(
        r#"class T { enum E { A, B, C }
 void a(E e) { switch (e) { case A: break; case C: } }
 void b(E e) { switch (e) { case A: break; default: } }
 void d(E e) { switch (e) { case A, B, C -> { } } }
 void f(E e) { switch (e) { case A -> { } case B -> { } } }
 @SuppressWarnings("incomplete-switch") void g(E e) { switch (e) { case A: break; } }
 @SuppressWarnings("all") void h(E e) { switch (e) { case A: break; } }
}
"#,
        "21",
        &[],
        r#"----------
1. WARNING in T.java (at line 2)
	void a(E e) { switch (e) { case A: break; case C: } }
	                      ^
The enum constant B needs a corresponding case label in this enum switch on T.E
----------
2. WARNING in T.java (at line 5)
	void f(E e) { switch (e) { case A -> { } case B -> { } } }
	                      ^
The enum constant C needs a corresponding case label in this enum switch on T.E
----------
2 problems (2 warnings)
"#,
    );
}

#[test]
fn unreachable_declarations_read_like_ecj() {
    ecj_exact_release(
        r#"class T {
 int f(int i) { return i; int zz = 1; }
 int g(int i) { throw new RuntimeException(); final int a = 1, b = 2; }
 int h2() { return 1; int z; }
 void h4() { while (true) { } int[] q = { 1 }; }
 void h6() { for (;;) { } String s = "a", t; }
}
"#,
        "21",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 2)
	int f(int i) { return i; int zz = 1; }
	                         ^^^^^^^^^^^
Unreachable code
----------
2. ERROR in T.java (at line 3)
	int g(int i) { throw new RuntimeException(); final int a = 1, b = 2; }
	                                             ^^^^^^^^^^^^^^^^^^^^^^^
Unreachable code
----------
3. ERROR in T.java (at line 4)
	int h2() { return 1; int z; }
	                     ^^^^^^
Unreachable code
----------
4. ERROR in T.java (at line 5)
	void h4() { while (true) { } int[] q = { 1 }; }
	                             ^^^^^^^^^^^^^^^^
Unreachable code
----------
5. ERROR in T.java (at line 6)
	void h6() { for (;;) { } String s = "a", t; }
	                         ^^^^^^^^^^^^^^^^^^
Unreachable code
----------
5 problems (5 errors)
"#,
    );
}

#[test]
fn null_mismatches_read_like_ecj() {
    ecj_exact_release(
        r#"class T {
 boolean a() { return null; } int b() { int x = null; x = null; b2(null); return null; } void b2(int i) { }
 void n() { if (null) { } while (null) { } } char u() { return null; } double v() { return null; }
}
"#,
        "21",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 2)
	boolean a() { return null; } int b() { int x = null; x = null; b2(null); return null; } void b2(int i) { }
	                     ^^^^
Type mismatch: cannot convert from null to boolean
----------
2. ERROR in T.java (at line 2)
	boolean a() { return null; } int b() { int x = null; x = null; b2(null); return null; } void b2(int i) { }
	                                               ^^^^
Type mismatch: cannot convert from null to int
----------
3. ERROR in T.java (at line 2)
	boolean a() { return null; } int b() { int x = null; x = null; b2(null); return null; } void b2(int i) { }
	                                                         ^^^^
Type mismatch: cannot convert from null to int
----------
4. ERROR in T.java (at line 2)
	boolean a() { return null; } int b() { int x = null; x = null; b2(null); return null; } void b2(int i) { }
	                                                               ^^
The method b2(int) in the type T is not applicable for the arguments (null)
----------
5. ERROR in T.java (at line 2)
	boolean a() { return null; } int b() { int x = null; x = null; b2(null); return null; } void b2(int i) { }
	                                                                                ^^^^
Type mismatch: cannot convert from null to int
----------
6. ERROR in T.java (at line 3)
	void n() { if (null) { } while (null) { } } char u() { return null; } double v() { return null; }
	               ^^^^
Type mismatch: cannot convert from null to boolean
----------
7. ERROR in T.java (at line 3)
	void n() { if (null) { } while (null) { } } char u() { return null; } double v() { return null; }
	                                ^^^^
Type mismatch: cannot convert from null to boolean
----------
8. ERROR in T.java (at line 3)
	void n() { if (null) { } while (null) { } } char u() { return null; } double v() { return null; }
	                                                              ^^^^
Type mismatch: cannot convert from null to char
----------
9. ERROR in T.java (at line 3)
	void n() { if (null) { } while (null) { } } char u() { return null; } double v() { return null; }
	                                                                                          ^^^^
Type mismatch: cannot convert from null to double
----------
9 problems (9 errors)
"#,
    );
}

#[test]
fn calls_with_missing_types_read_like_ecj() {
    ecj_exact_release(
        r#"import java.util.Date; import java.util.Locale;
class T {
 int f(Calendar c, String s) { return 1; }
 int f(Date c, String s) { return 1; }
 int h(Calendar c, String s, Locale l) { return h(c, s, null, l); }
 int h(Date c, String s, Locale l) { return h(c, s, null, l); }
 int h(Calendar c, String s, String t, Locale l) { return 1; }
 int h(Date c, String s, String t, Locale l) { return 1; }
 int g(Foo x) { return 1; }
 int k(Date a) { return 1; } int k(Foo a) { return 1; } int k(Foo a, int b) { return 1; }
 void t(Foo c, Bar b) {
  f(c, "");
  f(b, "");
  f(new Date(), "");
  f(null, "");
  g(c);
  g(b);
  g(null);
  g(1);
  f(1, "");
  k(null);
  k(null, 1);
  k(new Date());
  k("a");
  new Cam(c);
  new Cam(1);
  new Cam(null);
  h(new Date(), "", null);
 }
}
class Cam { Cam(Foo f) { } Cam(Date b) { } }
"#,
        "21",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 3)
	int f(Calendar c, String s) { return 1; }
	      ^^^^^^^^
Calendar cannot be resolved to a type
----------
2. ERROR in T.java (at line 5)
	int h(Calendar c, String s, Locale l) { return h(c, s, null, l); }
	      ^^^^^^^^
Calendar cannot be resolved to a type
----------
3. ERROR in T.java (at line 6)
	int h(Date c, String s, Locale l) { return h(c, s, null, l); }
	                                           ^
The method h(Calendar, String, String, Locale) from the type T refers to the missing type Calendar
----------
4. ERROR in T.java (at line 7)
	int h(Calendar c, String s, String t, Locale l) { return 1; }
	      ^^^^^^^^
Calendar cannot be resolved to a type
----------
5. ERROR in T.java (at line 9)
	int g(Foo x) { return 1; }
	      ^^^
Foo cannot be resolved to a type
----------
6. ERROR in T.java (at line 10)
	int k(Date a) { return 1; } int k(Foo a) { return 1; } int k(Foo a, int b) { return 1; }
	                                  ^^^
Foo cannot be resolved to a type
----------
7. ERROR in T.java (at line 10)
	int k(Date a) { return 1; } int k(Foo a) { return 1; } int k(Foo a, int b) { return 1; }
	                                                             ^^^
Foo cannot be resolved to a type
----------
8. ERROR in T.java (at line 11)
	void t(Foo c, Bar b) {
	       ^^^
Foo cannot be resolved to a type
----------
9. ERROR in T.java (at line 11)
	void t(Foo c, Bar b) {
	              ^^^
Bar cannot be resolved to a type
----------
10. ERROR in T.java (at line 15)
	f(null, "");
	^
The method f(Calendar, String) from the type T refers to the missing type Calendar
----------
11. ERROR in T.java (at line 18)
	g(null);
	^
The method g(Foo) from the type T refers to the missing type Foo
----------
12. ERROR in T.java (at line 19)
	g(1);
	^
The method g(Foo) from the type T refers to the missing type Foo
----------
13. ERROR in T.java (at line 20)
	f(1, "");
	^
The method f(Calendar, String) from the type T refers to the missing type Calendar
----------
14. ERROR in T.java (at line 21)
	k(null);
	^
The method k(Foo) from the type T refers to the missing type Foo
----------
15. ERROR in T.java (at line 22)
	k(null, 1);
	^
The method k(Foo, int) from the type T refers to the missing type Foo
----------
16. ERROR in T.java (at line 24)
	k("a");
	^
The method k(Foo) from the type T refers to the missing type Foo
----------
17. ERROR in T.java (at line 26)
	new Cam(1);
	^^^^^^^^^^
The constructor Cam(Foo) refers to the missing type Foo
----------
18. ERROR in T.java (at line 27)
	new Cam(null);
	^^^^^^^^^^^^^
The constructor Cam(Foo) refers to the missing type Foo
----------
19. ERROR in T.java (at line 28)
	h(new Date(), "", null);
	^
The method h(Calendar, String, Locale) from the type T refers to the missing type Calendar
----------
20. ERROR in T.java (at line 31)
	class Cam { Cam(Foo f) { } Cam(Date b) { } }
	                ^^^
Foo cannot be resolved to a type
----------
20 problems (20 errors)
"#,
    );
}

#[test]
fn implicit_super_constructors_read_like_ecj() {
    ecj_exact_release(
        r#"class T { }
class Sup { Sup(int a) { } }
class Sub extends Sup { int f; }
class Sub2 extends Sup { Sub2() { } Sub2(int a) { super(a); } Sub2(String s) { this(); } }
class Gen<X> { Gen(X x) { } }
class Sub4 extends Gen<String> { }
"#,
        "21",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 3)
	class Sub extends Sup { int f; }
	      ^^^
Implicit super constructor Sup() is undefined for default constructor. Must define an explicit constructor
----------
2. ERROR in T.java (at line 4)
	class Sub2 extends Sup { Sub2() { } Sub2(int a) { super(a); } Sub2(String s) { this(); } }
	                         ^^^^^^
Implicit super constructor Sup() is undefined. Must explicitly invoke another constructor
----------
3. ERROR in T.java (at line 6)
	class Sub4 extends Gen<String> { }
	      ^^^^
Implicit super constructor Gen<String>() is undefined for default constructor. Must define an explicit constructor
----------
3 problems (3 errors)
"#,
    );
}

#[test]
fn functional_arguments_of_missing_types_read_like_ecj() {
    ecj_exact_release(
        r#"class T<T> {
 void j(FooX f, FooX<String> h) { } void j2(FooX f) { }
 void k() { j(x -> x, y -> y); j2(x -> x); j2(String::length); j2(() -> { }); j2((String x) -> { }); j2("a"); }
 void l() { FooX f = x -> x; FooX g = String::length; } FooX m() { return x -> x; }
}
"#,
        "21",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 2)
	void j(FooX f, FooX<String> h) { } void j2(FooX f) { }
	       ^^^^
FooX cannot be resolved to a type
----------
2. ERROR in T.java (at line 2)
	void j(FooX f, FooX<String> h) { } void j2(FooX f) { }
	               ^^^^
FooX cannot be resolved to a type
----------
3. ERROR in T.java (at line 2)
	void j(FooX f, FooX<String> h) { } void j2(FooX f) { }
	                                           ^^^^
FooX cannot be resolved to a type
----------
4. ERROR in T.java (at line 3)
	void k() { j(x -> x, y -> y); j2(x -> x); j2(String::length); j2(() -> { }); j2((String x) -> { }); j2("a"); }
	           ^
The method j(FooX, FooX<String>) from the type T<T> refers to the missing type FooX
----------
5. ERROR in T.java (at line 3)
	void k() { j(x -> x, y -> y); j2(x -> x); j2(String::length); j2(() -> { }); j2((String x) -> { }); j2("a"); }
	             ^^^^^^
The target type of this expression must be a functional interface
----------
6. ERROR in T.java (at line 3)
	void k() { j(x -> x, y -> y); j2(x -> x); j2(String::length); j2(() -> { }); j2((String x) -> { }); j2("a"); }
	                     ^^^^^^
The target type of this expression must be a functional interface
----------
7. ERROR in T.java (at line 3)
	void k() { j(x -> x, y -> y); j2(x -> x); j2(String::length); j2(() -> { }); j2((String x) -> { }); j2("a"); }
	                              ^^
The method j2(FooX) from the type T<T> refers to the missing type FooX
----------
8. ERROR in T.java (at line 3)
	void k() { j(x -> x, y -> y); j2(x -> x); j2(String::length); j2(() -> { }); j2((String x) -> { }); j2("a"); }
	                                 ^^^^^^
The target type of this expression must be a functional interface
----------
9. ERROR in T.java (at line 3)
	void k() { j(x -> x, y -> y); j2(x -> x); j2(String::length); j2(() -> { }); j2((String x) -> { }); j2("a"); }
	                                          ^^
The method j2(FooX) from the type T<T> refers to the missing type FooX
----------
10. ERROR in T.java (at line 3)
	void k() { j(x -> x, y -> y); j2(x -> x); j2(String::length); j2(() -> { }); j2((String x) -> { }); j2("a"); }
	                                             ^^^^^^^^^^^^^^
The target type of this expression must be a functional interface
----------
11. ERROR in T.java (at line 3)
	void k() { j(x -> x, y -> y); j2(x -> x); j2(String::length); j2(() -> { }); j2((String x) -> { }); j2("a"); }
	                                                              ^^
The method j2(FooX) from the type T<T> refers to the missing type FooX
----------
12. ERROR in T.java (at line 3)
	void k() { j(x -> x, y -> y); j2(x -> x); j2(String::length); j2(() -> { }); j2((String x) -> { }); j2("a"); }
	                                                                 ^^^^^
The target type of this expression must be a functional interface
----------
13. ERROR in T.java (at line 3)
	void k() { j(x -> x, y -> y); j2(x -> x); j2(String::length); j2(() -> { }); j2((String x) -> { }); j2("a"); }
	                                                                             ^^
The method j2(FooX) from the type T<T> refers to the missing type FooX
----------
14. ERROR in T.java (at line 3)
	void k() { j(x -> x, y -> y); j2(x -> x); j2(String::length); j2(() -> { }); j2((String x) -> { }); j2("a"); }
	                                                                                ^^^^^^^^^^^^^
The target type of this expression must be a functional interface
----------
15. ERROR in T.java (at line 3)
	void k() { j(x -> x, y -> y); j2(x -> x); j2(String::length); j2(() -> { }); j2((String x) -> { }); j2("a"); }
	                                                                                                    ^^
The method j2(FooX) from the type T<T> refers to the missing type FooX
----------
16. ERROR in T.java (at line 4)
	void l() { FooX f = x -> x; FooX g = String::length; } FooX m() { return x -> x; }
	           ^^^^
FooX cannot be resolved to a type
----------
17. ERROR in T.java (at line 4)
	void l() { FooX f = x -> x; FooX g = String::length; } FooX m() { return x -> x; }
	                    ^^^^^^
The target type of this expression must be a functional interface
----------
18. ERROR in T.java (at line 4)
	void l() { FooX f = x -> x; FooX g = String::length; } FooX m() { return x -> x; }
	                            ^^^^
FooX cannot be resolved to a type
----------
19. ERROR in T.java (at line 4)
	void l() { FooX f = x -> x; FooX g = String::length; } FooX m() { return x -> x; }
	                                     ^^^^^^^^^^^^^^
The target type of this expression must be a functional interface
----------
20. ERROR in T.java (at line 4)
	void l() { FooX f = x -> x; FooX g = String::length; } FooX m() { return x -> x; }
	                                                       ^^^^
FooX cannot be resolved to a type
----------
21. ERROR in T.java (at line 4)
	void l() { FooX f = x -> x; FooX g = String::length; } FooX m() { return x -> x; }
	                                                                         ^^^^^^
The target type of this expression must be a functional interface
----------
21 problems (21 errors)
"#,
    );
}

#[test]
fn captures_of_undefined_methods_read_like_ecj() {
    ecj_exact_release(
        r#"import java.util.List;
import java.util.Map;
class T<T> {
 void r(Map<String, ?> m) { m.putX("a", m.get("b")); m.get("a").foo(); T t = null; t.foo(m.get("a")); }
 void s(List<? extends T> l, List<? super Integer> k) { l.addX(l.get(0), k.get(0)); nope(l, k); this.nope(l.get(0), 1); }
}
"#,
        "21",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 4)
	void r(Map<String, ?> m) { m.putX("a", m.get("b")); m.get("a").foo(); T t = null; t.foo(m.get("a")); }
	                             ^^^^
The method putX(String, capture#2-of ?) is undefined for the type Map<String,capture#1-of ?>
----------
2. ERROR in T.java (at line 4)
	void r(Map<String, ?> m) { m.putX("a", m.get("b")); m.get("a").foo(); T t = null; t.foo(m.get("a")); }
	                                                               ^^^
The method foo() is undefined for the type capture#3-of ?
----------
3. ERROR in T.java (at line 4)
	void r(Map<String, ?> m) { m.putX("a", m.get("b")); m.get("a").foo(); T t = null; t.foo(m.get("a")); }
	                                                                                    ^^^
The method foo(capture#4-of ?) is undefined for the type T
----------
4. ERROR in T.java (at line 5)
	void s(List<? extends T> l, List<? super Integer> k) { l.addX(l.get(0), k.get(0)); nope(l, k); this.nope(l.get(0), 1); }
	                                                         ^^^^
The method addX(capture#6-of ? extends T, capture#7-of ? super Integer) is undefined for the type List<capture#5-of ? extends T>
----------
5. ERROR in T.java (at line 5)
	void s(List<? extends T> l, List<? super Integer> k) { l.addX(l.get(0), k.get(0)); nope(l, k); this.nope(l.get(0), 1); }
	                                                                                   ^^^^
The method nope(List<capture#8-of ? extends T>, List<capture#9-of ? super Integer>) is undefined for the type T<T>
----------
6. ERROR in T.java (at line 5)
	void s(List<? extends T> l, List<? super Integer> k) { l.addX(l.get(0), k.get(0)); nope(l, k); this.nope(l.get(0), 1); }
	                                                                                                    ^^^^
The method nope(capture#10-of ? extends T, int) is undefined for the type T<T>
----------
6 problems (6 errors)
"#,
    );
}

#[test]
fn static_references_name_the_declaring_type_like_ecj() {
    ecj_exact_release(
        r#"class T { static int e(Object o) { return T.f(o); } static int f2(Object o) { return f(o) + hashCode(); } static int f(Object o, int i) { return 1; } int f(Object o) { return 1; }
 static void g() { String.length(); Object.equals("a"); getClass(); toString(); } }
enum En { A; static int h() { return ordinal() + hashCode(); } }
"#,
        "21",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 1)
	class T { static int e(Object o) { return T.f(o); } static int f2(Object o) { return f(o) + hashCode(); } static int f(Object o, int i) { return 1; } int f(Object o) { return 1; }
	                                          ^^^^^^
Cannot make a static reference to the non-static method f(Object) from the type T
----------
2. ERROR in T.java (at line 1)
	class T { static int e(Object o) { return T.f(o); } static int f2(Object o) { return f(o) + hashCode(); } static int f(Object o, int i) { return 1; } int f(Object o) { return 1; }
	                                                                                     ^
Cannot make a static reference to the non-static method f(Object) from the type T
----------
3. ERROR in T.java (at line 1)
	class T { static int e(Object o) { return T.f(o); } static int f2(Object o) { return f(o) + hashCode(); } static int f(Object o, int i) { return 1; } int f(Object o) { return 1; }
	                                                                                            ^^^^^^^^
Cannot make a static reference to the non-static method hashCode() from the type Object
----------
4. ERROR in T.java (at line 2)
	static void g() { String.length(); Object.equals("a"); getClass(); toString(); } }
	                  ^^^^^^^^^^^^^^^
Cannot make a static reference to the non-static method length() from the type String
----------
5. ERROR in T.java (at line 2)
	static void g() { String.length(); Object.equals("a"); getClass(); toString(); } }
	                                   ^^^^^^^^^^^^^^^^^^
Cannot make a static reference to the non-static method equals(Object) from the type Object
----------
6. ERROR in T.java (at line 2)
	static void g() { String.length(); Object.equals("a"); getClass(); toString(); } }
	                                                       ^^^^^^^^
Cannot make a static reference to the non-static method getClass() from the type Object
----------
7. ERROR in T.java (at line 2)
	static void g() { String.length(); Object.equals("a"); getClass(); toString(); } }
	                                                                   ^^^^^^^^
Cannot make a static reference to the non-static method toString() from the type Object
----------
8. ERROR in T.java (at line 3)
	enum En { A; static int h() { return ordinal() + hashCode(); } }
	                                     ^^^^^^^
Cannot make a static reference to the non-static method ordinal() from the type Enum<En>
----------
9. ERROR in T.java (at line 3)
	enum En { A; static int h() { return ordinal() + hashCode(); } }
	                                                 ^^^^^^^^
Cannot make a static reference to the non-static method hashCode() from the type Enum<En>
----------
9 problems (9 errors)
"#,
    );
}

#[test]
fn recursive_constructors_read_like_ecj() {
    ecj_exact_release(
        r#"class T { T() { this(1); } T(int a) { this("a", new int[0]); } T(String s, int... b) { this(); } T(long l) { this(l); } T(char c) { this(1); } T(double d) { } T(float f) { this(1.0); } }
class Rd<T> { Rd(T t) { this(t); } }
"#,
        "21",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 1)
	class T { T() { this(1); } T(int a) { this("a", new int[0]); } T(String s, int... b) { this(); } T(long l) { this(l); } T(char c) { this(1); } T(double d) { } T(float f) { this(1.0); } }
	                ^^^^^^^^
Recursive constructor invocation T(int)
----------
2. ERROR in T.java (at line 1)
	class T { T() { this(1); } T(int a) { this("a", new int[0]); } T(String s, int... b) { this(); } T(long l) { this(l); } T(char c) { this(1); } T(double d) { } T(float f) { this(1.0); } }
	                                      ^^^^^^^^^^^^^^^^^^^^^^
Recursive constructor invocation T(String, int...)
----------
3. ERROR in T.java (at line 1)
	class T { T() { this(1); } T(int a) { this("a", new int[0]); } T(String s, int... b) { this(); } T(long l) { this(l); } T(char c) { this(1); } T(double d) { } T(float f) { this(1.0); } }
	                                                                                       ^^^^^^^
Recursive constructor invocation T()
----------
4. ERROR in T.java (at line 1)
	class T { T() { this(1); } T(int a) { this("a", new int[0]); } T(String s, int... b) { this(); } T(long l) { this(l); } T(char c) { this(1); } T(double d) { } T(float f) { this(1.0); } }
	                                                                                                             ^^^^^^^^
Recursive constructor invocation T(long)
----------
5. ERROR in T.java (at line 2)
	class Rd<T> { Rd(T t) { this(t); } }
	                        ^^^^^^^^
Recursive constructor invocation Rd<T>(T)
----------
5 problems (5 errors)
"#,
    );
}

#[test]
fn public_types_and_duplicate_fields_read_like_ecj() {
    ecj_exact_release(
        r#"public interface Oth<E extends Throwable> { int f(); }
class Pe<T> { int dup = 1; int dup = 2; class In { int q; String q; } }
"#,
        "21",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 1)
	public interface Oth<E extends Throwable> { int f(); }
	                 ^^^
The public type Oth must be defined in its own file
----------
2. ERROR in T.java (at line 2)
	class Pe<T> { int dup = 1; int dup = 2; class In { int q; String q; } }
	                  ^^^
Duplicate field Pe<T>.dup
----------
3. ERROR in T.java (at line 2)
	class Pe<T> { int dup = 1; int dup = 2; class In { int q; String q; } }
	                               ^^^
Duplicate field Pe<T>.dup
----------
4. ERROR in T.java (at line 2)
	class Pe<T> { int dup = 1; int dup = 2; class In { int q; String q; } }
	                                                       ^
Duplicate field Pe<T>.In.q
----------
5. ERROR in T.java (at line 2)
	class Pe<T> { int dup = 1; int dup = 2; class In { int q; String q; } }
	                                                                 ^
Duplicate field Pe<T>.In.q
----------
5 problems (5 errors)
"#,
    );
}

#[test]
fn lower_bounds_against_wildcard_bounds_read_like_ecj() {
    ecj_exact_release(
        r#"class T {
    static class G<X extends Y, Y> {}
    interface S<A extends B, B extends Number> {}
    G<? super Integer, ?> a;
    G<? super Integer, ? extends Number> b;
    G<? super Integer, ? extends String> c;
    G<? super Integer, ? super String> d;
    G<? super Integer, String> e;
    G<? super Integer, Number> f;
    G<? super Integer, ? extends Runnable> g;
    G<? super String, ? extends Integer> h;
    S<? super Integer, ?> i;
    S<? super String, ?> j;
    S<? super String, ? extends Integer> k;
    <Z extends Number> void m(G<? super Z, ? extends String> x, G<? super Z, ?> y) {}
    G<? super Integer, ? super Integer> o;
    G<? super Number, ? super Integer> p;
    <Z> void q(G<? super Z, ? extends String> x) {}
    java.util.Map<Class<?>, G<? super Number, ?>> n;
}
class T2 {
    static class G<X extends Y, Y> {}
    G<? super Integer, ? super Number> a;
    G<? super Integer, ? super Object> b;
    G<? super Number, ? super Object> c;
    G<? super Object, ? super Integer> d;
    G<? super Object, ? super Object> e;
    G<? super String, ? super CharSequence> f;
    G<? super CharSequence, ? super String> g;
    <Z extends Number, W extends Z> void m(G<? super W, ? super Z> x, G<? super Z, ? super W> y) {}
    G<Integer, ? super Number> h;
    G<Number, ? super Integer> i;
}
"#,
        "25",
        &["-nowarn"],
        r#"----------
1. ERROR in T.java (at line 6)
	G<? super Integer, ? extends String> c;
	  ^^^^^^^^^^^^^^^
Bound mismatch: The type ? super Integer is not a valid substitute for the bounded parameter <X extends Y> of the type T.G<X,Y>
----------
2. ERROR in T.java (at line 7)
	G<? super Integer, ? super String> d;
	  ^^^^^^^^^^^^^^^
Bound mismatch: The type ? super Integer is not a valid substitute for the bounded parameter <X extends Y> of the type T.G<X,Y>
----------
3. ERROR in T.java (at line 8)
	G<? super Integer, String> e;
	  ^^^^^^^^^^^^^^^
Bound mismatch: The type ? super Integer is not a valid substitute for the bounded parameter <X extends Y> of the type T.G<X,Y>
----------
4. ERROR in T.java (at line 10)
	G<? super Integer, ? extends Runnable> g;
	  ^^^^^^^^^^^^^^^
Bound mismatch: The type ? super Integer is not a valid substitute for the bounded parameter <X extends Y> of the type T.G<X,Y>
----------
5. ERROR in T.java (at line 11)
	G<? super String, ? extends Integer> h;
	  ^^^^^^^^^^^^^^
Bound mismatch: The type ? super String is not a valid substitute for the bounded parameter <X extends Y> of the type T.G<X,Y>
----------
6. ERROR in T.java (at line 14)
	S<? super String, ? extends Integer> k;
	  ^^^^^^^^^^^^^^
Bound mismatch: The type ? super String is not a valid substitute for the bounded parameter <A extends B> of the type T.S<A,B>
----------
7. ERROR in T.java (at line 15)
	<Z extends Number> void m(G<? super Z, ? extends String> x, G<? super Z, ?> y) {}
	                            ^^^^^^^^^
Bound mismatch: The type ? super Z is not a valid substitute for the bounded parameter <X extends Y> of the type T.G<X,Y>
----------
8. ERROR in T.java (at line 17)
	G<? super Number, ? super Integer> p;
	  ^^^^^^^^^^^^^^
Bound mismatch: The type ? super Number is not a valid substitute for the bounded parameter <X extends Y> of the type T.G<X,Y>
----------
9. ERROR in T.java (at line 26)
	G<? super Object, ? super Integer> d;
	  ^^^^^^^^^^^^^^
Bound mismatch: The type ? super Object is not a valid substitute for the bounded parameter <X extends Y> of the type T2.G<X,Y>
----------
10. ERROR in T.java (at line 29)
	G<? super CharSequence, ? super String> g;
	  ^^^^^^^^^^^^^^^^^^^^
Bound mismatch: The type ? super CharSequence is not a valid substitute for the bounded parameter <X extends Y> of the type T2.G<X,Y>
----------
11. ERROR in T.java (at line 30)
	<Z extends Number, W extends Z> void m(G<? super W, ? super Z> x, G<? super Z, ? super W> y) {}
	                                                                    ^^^^^^^^^
Bound mismatch: The type ? super Z is not a valid substitute for the bounded parameter <X extends Y> of the type T2.G<X,Y>
----------
12. ERROR in T.java (at line 32)
	G<Number, ? super Integer> i;
	  ^^^^^^
Bound mismatch: The type Number is not a valid substitute for the bounded parameter <X extends Y> of the type T2.G<X,Y>
----------
12 problems (12 errors)
"#,
    );
}

#[test]
fn constructor_calls_after_a_broken_loop_do_not_crash() {
    for source in ["A({for; this(", "class T { T() { for (int i = 0; this(1"] {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert!(!lines.is_empty(), "{source}");
        assert!(
            !lines.iter().any(|line| line.contains("panicked")),
            "{source}: {lines:?}"
        );
    }
}

#[test]
fn deep_erroneous_nesting_ends_quickly() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let types = "A<".repeat(40);
    let switches = "switch (a) { case A(".repeat(40);
    for source in [
        format!("class A {{ {types} int x; }}"),
        format!("class A {{ {types}B{} x; }}", ">".repeat(40)),
        format!("class A {{ void m() {{ {switches} }} }}"),
    ] {
        let work = tempfile::tempdir().unwrap();
        std::fs::write(work.path().join("A.java"), source).unwrap();
        for mode in ["--mode=ecj", "--mode=javac"] {
            let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .args([mode, "-d", "none", "A.java"])
                .output()
                .unwrap();
            assert!(matches!(exit_code(&output.status), Some(1 | 255)));
        }
    }
}

#[test]
fn misplaced_types_do_not_show_an_internal_message() {
    let source = "class T {\n  static final String S = \"\" + 1 + { + 2;\n  static void m(String[] a) { }\n}\n";
    for release in ["8", "11", "21"] {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", release]) else {
            return;
        };
        assert!(!lines.is_empty());
        assert!(
            !lines.iter().any(|line| line.contains("not implemented")),
            "{lines:?}"
        );
    }
}

const SERVICES: &[(&str, &str)] = &[
    ("p/S.java", "package p; public interface S { }"),
    ("p/E.java", "package p; public enum E { }"),
    ("p/I.java", "package p; public class I implements S { }"),
    (
        "p/H.java",
        "package p; class H implements S { public H() { } }",
    ),
    (
        "p/N.java",
        "package p; public class N { public class D implements S { } \
         public abstract static class B implements S { } \
         public static class C implements S { private C() { } } }",
    ),
];

fn module_problems(module: &str, args: &[&str]) -> Option<Vec<String>> {
    let mut files = vec![("module-info.java", module)];
    files.extend(SERVICES);
    let mut all = vec!["-21", "-warn:none"];
    all.extend(args);
    ecj_problems(&files, &all)
}

#[test]
fn ecj_checks_the_header_of_a_module() {
    let cases = [
        (
            "/** d */ public module m.n { }",
            "Illegal modifier for module m.n; only open is permitted",
        ),
        (
            "package p; module m { }",
            "Syntax error on token \"module\", class expected",
        ),
        (
            "module m { } class X { }",
            "Syntax error on tokens, delete these tokens",
        ),
        (
            "module m { } ;",
            "Syntax error on token \";\", delete this token",
        ),
    ];
    for (module, expected) in cases {
        let Some(found) = module_problems(module, &[]) else {
            return;
        };
        assert_eq!(found, [expected], "{module}");
    }
}

#[test]
fn ecj_checks_the_required_modules() {
    let cases: [(&str, &[&str], &[&str]); 4] = [
        (
            "module m { requires static java.base; }",
            &[],
            &["Modifiers are not allowed for dependence on module 'java.base'"],
        ),
        (
            "module m { requires transitive java.base; }",
            &[],
            &[
                "Modifiers are not allowed for dependence on module 'java.base' for source level below 25",
            ],
        ),
        (
            "module m { requires java.sql; }",
            &["--limit-modules", "java.base"],
            &["java.sql cannot be resolved to a module"],
        ),
        ("module m { requires static static java.sql; }", &[], &[]),
    ];
    for (module, args, expected) in cases {
        let Some(found) = module_problems(module, args) else {
            return;
        };
        assert_eq!(found, expected, "{module}");
    }
    let base = [(
        "module-info.java",
        "module m { requires transitive java.base; }",
    )];
    let Some(found) = ecj_problems(&base, &["-25"]) else {
        return;
    };
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn ecj_reports_a_cycle_of_modules_once() {
    let files = [
        ("a/module-info.java", "module a { requires b; }"),
        ("b/module-info.java", "module b { requires static a; }"),
    ];
    let Some(found) = ecj_problems(&files, &["-21", "--module-source-path", "."]) else {
        return;
    };
    assert_eq!(
        found,
        ["Cycle exists in module dependencies, Module a requires itself via b"]
    );
}

#[test]
fn ecj_checks_the_services_of_a_module() {
    let Some(found) = module_problems(
        "module m { uses p.E; uses p.H; uses p.S; uses p.S; \
         provides p.S with p.H, p.E, p.N.D, p.N.B, p.N.C, p.I, p.I; \
         provides p.S with p.I; provides Runnable with p.I; }",
        &[],
    ) else {
        return;
    };
    assert_eq!(
        found,
        [
            "Invalid service interface p.E, must be a class, interface or annotation type",
            "The type p.H is not visible",
            "Duplicate uses entry: p.S",
            "The type p.H is not visible",
            "Invalid service implementation p.E, must be a public class or interface type",
            "Invalid service implementation, the type p.N.D is an inner class",
            "Invalid service implementation, the type p.N.B is abstract",
            "The no-arg constructor of service implementation p.N.C is not public",
            "Duplicate service entry: p.I",
            "Duplicate service entry: p.S",
            "Type mismatch: cannot convert from I to Runnable",
        ]
    );
}

#[test]
fn ecj_finds_the_constructor_call_after_a_prologue() {
    let unit = |body: &str| {
        format!(
            "class A {{ static void p(int i) {{ }} A(int i) {{ p(i); {body} }} A(int i, int j) {{ }} }}"
        )
    };
    let args = ["-25", "-warn:none"];
    let Some(found) = ecj_problems(&[("A.java", &unit("this(i, 1);"))], &args) else {
        return;
    };
    assert!(found.is_empty(), "{found:?}");
    let found = ecj_problems(&[("A.java", &unit("this(i);"))], &args).unwrap();
    assert_eq!(found, ["Recursive constructor invocation A(int)"]);
}

fn ecj_errors(unit: &str, args: &[&str]) -> Option<Vec<String>> {
    let args = [args, &["-warn:none"]].concat();
    ecj_problems(&[("Main.java", unit)], &args)
}

fn assert_ecj_errors(args: &[&str], cases: &[(&str, &[&str])]) {
    for (unit, expected) in cases {
        let Some(found) = ecj_errors(unit, args) else {
            return;
        };
        assert_eq!(found, *expected, "{unit}");
    }
}

#[test]
fn ecj_bounds_of_record_components() {
    let mismatch = "Bound mismatch: The type String is not a valid substitute for the bounded parameter <T extends Number> of the type A<T>";
    assert_ecj_errors(
        &["-21"],
        &[
            (
                "interface A<T extends Number> { } record B(A<String> a) { }",
                &[mismatch],
            ),
            (
                "interface A<T extends Number> { } record B() implements A<String> { }",
                &[mismatch],
            ),
            (
                "interface A<T extends Number> { } record B(A<Integer> a) implements A<Long> { }",
                &[],
            ),
        ],
    );
}

#[test]
fn ecj_compact_classes() {
    let no_main = "Implicitly declared class must have a candidate main method";
    assert_ecj_errors(
        &["-25"],
        &[
            ("int main() { return 1; }", &[no_main]),
            ("void main(int i) { }", &[no_main]),
            ("private void main() { }", &[no_main]),
            ("static void main(String... args) { }", &[]),
            (
                "void main() { Object o = Main.class; }",
                &["Main cannot be resolved to a type"],
            ),
            (
                "void main() { } class I { Main m; }",
                &["Main cannot be resolved to a type"],
            ),
        ],
    );
    let files = [
        ("Main.java", "void main() { }"),
        ("Other.java", "class Other { Main main; }"),
    ];
    let found = ecj_problems(&files, &["-25", "-warn:none"]);
    assert!(found.is_none_or(|f| f.is_empty()));
}

#[test]
fn ecj_module_imports() {
    assert_ecj_errors(
        &["-25"],
        &[
            (
                "import module java.base; import module java.se; class Main { Date d; }",
                &[],
            ),
            (
                "import module java.se; class Main { Connection c; }",
                &["The type Connection is ambiguous"],
            ),
            (
                "import module java.sql; class Main { Connection c; Logger l; }",
                &[],
            ),
            (
                "import module java.base; import module java.sql; class Main { Date d; }",
                &["The type Date is ambiguous"],
            ),
            (
                "import module java.base.*; class Main { }",
                &["Syntax error on token \"*\", Identifier expected"],
            ),
        ],
    );
    let files = [
        ("module-info.java", "module m { }"),
        ("p/A.java", "package p; import module java.sql; class A { }"),
    ];
    let found = ecj_problems(&files, &["-25", "-warn:none"]);
    let expected = ["Module m does not read module java.sql"];
    assert!(found.is_none_or(|f| f == expected));
}

#[test]
fn ecj_resources_escapes_and_static_calls() {
    let resource = "class R implements AutoCloseable { public void close() { } } class Main";
    let parentheses = format!("{resource} {{ void m(R r) {{ try ((r)) {{ }} }} }}");
    if let Some(found) = ecj_errors(&parentheses, &["-21"]) {
        assert_eq!(found.len(), 1, "{found:?}");
    }
    assert_ecj_errors(
        &["-21"],
        &[
            (
                "class Main { void m() throws Exception { try (var r = null) { } } }",
                &["Cannot infer type for local variable initialized to 'null'"],
            ),
            (
                "interface I { static void m() { } } class Main implements I { void n() { I.super.m(); } }",
                &["This static method of interface I can only be accessed as I.m"],
            ),
            ("class Main { String s = \"\\s\"; }", &[]),
        ],
    );
    let escape =
        "Invalid escape sequence (valid ones are  \\b  \\t  \\n  \\f  \\r  \\\"  \\'  \\\\ )";
    assert_ecj_errors(
        &["--release", "11"],
        &[
            ("class Main { String s = \"a\\s\"; }", &[escape]),
            ("class Main { String s = \"a\\\\s\"; }", &[]),
        ],
    );
}

#[test]
fn ecj_tolerated_conditions_do_not_initialize() {
    let unit = |statement: &str| {
        format!(
            "class Main {{ static final boolean T = true, F = false; void m() {{ int x; {statement} int y = x; }} }}"
        )
    };
    for (statement, refused) in [
        ("if (T) return;", true),
        ("if (!F) { return; }", true),
        ("if (!(F)) throw new RuntimeException();", true),
        ("if (F) { } else return;", true),
        ("if (true) return;", false),
        ("if (T == true) return;", false),
        ("if (T) x = 1;", false),
        ("if (!T) return; else x = 1;", false),
    ] {
        let Some(found) = ecj_errors(&unit(statement), &["-21"]) else {
            return;
        };
        let expected: &[&str] = match refused {
            true => &["The local variable x may not have been initialized"],
            false => &[],
        };
        assert_eq!(found, expected, "{statement}");
    }
}

#[test]
fn ecj_enum_values_and_container_targets() {
    assert_ecj_errors(
        &["-21"],
        &[
            (
                "enum E { X; static final E Y = X; } @interface A { E value(); } @A(E.Y) class Main { }",
                &[],
            ),
            (
                "enum E { X } class K { static final E Y = E.X; } @interface A { E value(); } @A(K.Y) class Main { }",
                &["The value for annotation attribute A.value must be an enum constant expression"],
            ),
            (
                "import java.lang.annotation.*; @Repeatable(C.class) @Target({}) @interface A { } @interface C { A[] value(); }",
                &[
                    "The container annotation type @C is allowed at targets where the repeatable annotation type @A is not: TYPE, FIELD, METHOD, PARAMETER, CONSTRUCTOR, LOCAL_VARIABLE, ANNOTATION_TYPE, PACKAGE, TYPE_PARAMETER, MODULE, RECORD_COMPONENT",
                ],
            ),
            (
                "import java.lang.annotation.*; @Repeatable(C.class) @Target({}) @interface A { } @Target({}) @interface C { A[] value(); }",
                &[],
            ),
        ],
    );
}

#[test]
fn ecj_constants_after_primitive_patterns() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let level = jdk.feature.min(27).to_string();
    if jdk.feature < 26 {
        return;
    }
    let dominated = "This case label is dominated by one of the preceding case labels";
    for (selector, cases, refused) in [
        ("double", "case double k -> { } case 1.0 -> { }", true),
        ("int", "case long k -> { } case 1 -> { }", true),
        (
            "int",
            "case byte k -> { } case 1 -> { } default -> { }",
            true,
        ),
        (
            "int",
            "case byte k -> { } case 1000 -> { } default -> { }",
            false,
        ),
        ("int", "case 1 -> { } case int k -> { }", false),
    ] {
        let unit = format!("class Main {{ void m({selector} d) {{ switch (d) {{ {cases} }} }} }}");
        let args = ["--release", level.as_str(), "--enable-preview"];
        let found = ecj_errors(&unit, &args).unwrap_or_default();
        assert_eq!(found.contains(&dominated.to_string()), refused, "{unit}");
        assert_eq!(found.is_empty(), !refused, "{unit}");
    }
}

#[test]
fn ecj_only_takes_the_module_of_a_given_source() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(work.path().join(name), text).unwrap();
    write("module-info.java", "module m { }\n");
    write("A.java", "class A { java.sql.Date date; }\n");
    let compile = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args(["--mode=ecj", "-21", "-d", "out"])
            .args(args)
            .output()
            .unwrap()
    };
    assert!(compile(&["module-info.java"]).status.success());
    assert!(work.path().join("out/module-info.class").is_file());
    for args in [&["A.java"][..], &["-sourcepath", ".", "A.java"]] {
        let output = compile(args);
        assert!(
            output.status.success(),
            "{args:?} {}",
            decode(&output.stderr)
        );
    }
}

#[test]
fn ecj_units_of_a_named_module_need_a_package() {
    let module = ("module-info.java", "module m { }");
    let expected = "Must declare a named package because this compilation unit is associated to the named module 'm'";
    for (unit, reported) in [
        ("class A { }", true),
        ("import java.util.List;", true),
        ("package p; class A { }", false),
        ("// nothing", false),
        (";", false),
    ] {
        let Some(found) = ecj_problems(&[module, ("A.java", unit)], &["-21", "-warn:none"]) else {
            return;
        };
        let expected: &[&str] = if reported { &[expected] } else { &[] };
        assert_eq!(found, expected, "{unit}");
    }
}

#[test]
fn ecj_patches_the_sources_named_after_the_patch() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(work.path().join(name), text).unwrap();
    write("A.java", "class A { }\n");
    write("R.java", "record R(int a) { }\n");
    write("S.java", "interface S { }\n");
    write("I.java", "import java.util.List;\n");
    write("M.java", "void main() { }\n");
    let compile = |release: &str, module: &str, source: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args(["--mode=ecj", release, "-warn:none", "-d", "out"])
            .args(["--patch-module", module, source])
            .output()
            .unwrap();
        (output.status.success(), decode(&output.stderr))
    };
    for (release, source) in [
        ("-21", "A.java"),
        ("-21", "R.java"),
        ("-21", "S.java"),
        ("-21", "I.java"),
        ("-25", "M.java"),
    ] {
        for module in ["java.base=.", "java.sql=."] {
            let (success, text) = compile(release, module, source);
            assert!(success, "{module} {source}\n{text}");
        }
        let absolute = work.path().join(source);
        for module in ["java.base=p:", "java.base=:p"] {
            let (success, text) = compile(release, module, absolute.to_str().unwrap());
            assert!(success || cfg!(windows), "{module} {source}\n{text}");
        }
        let (success, text) = compile(release, "java.base=.", &format!("./{source}"));
        assert!(!success, "{source}");
        assert!(text.contains("Must declare a named package"), "{text}");
    }
}

#[test]
fn recovery_stops_when_the_parser_accepts_like_ecj() {
    let source = "class X { void f() { o = new @A int [2]";
    let end = format!("\t{}^", " ".repeat(38));
    let mut expected = vec!["----------".to_string()];
    for (number, position, message) in [
        (1, "\t        ^", "insert \"}\" to complete ClassBody"),
        (
            2,
            end.as_str(),
            "insert \"ArrayInitializer\" to complete Expression",
        ),
        (3, end.as_str(), "insert \";\" to complete BlockStatements"),
        (4, end.as_str(), "insert \"}\" to complete MethodBody"),
    ] {
        expected.extend([
            format!("{number}. ERROR in X.java (at line 1)"),
            format!("\t{source}"),
            position.to_string(),
            format!("Syntax error, {message}"),
            "----------".to_string(),
        ]);
    }
    expected.push("4 problems (4 errors)\n".to_string());
    let expected = expected.join("\n");
    for jdk in jdk::discover().into_iter().filter(|j| j.feature >= 21) {
        for extra in [&[][..], &["-proceedOnError"]] {
            let work = tempfile::tempdir().unwrap();
            std::fs::write(work.path().join("X.java"), source).unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .args(["--mode=ecj", "-cp", ".", "-d", "out", "X.java"])
                .args(extra)
                .output()
                .unwrap();
            let text = normalize_paths(decode(&output.stderr), work.path());
            assert_eq!(exit_code(&output.status), Some(255), "{text}");
            assert_eq!(text, expected);
        }
    }
}

#[test]
fn ecj_dot_non_ascii_digit_keeps_base_diagnostics() {
    let Some(lines) = ecj_problems(
        &[("T.java", "class T { double d = .\u{0661}; }\n")],
        &["--release", "21"],
    ) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "Syntax error on token \".\", delete this token",
            "The literal \u{661} of type int is out of range ",
        ]
    );
}

#[test]
fn ecj_qualified_lambda_parameters_keep_base_diagnostics() {
    for source in [
        "interface F { int m(); }\nclass T { Object f = (a.b) -> 1; }\n",
        "interface F { int m(); }\nclass T { F f = (a.b) -> 1; }\n",
    ] {
        let Some(lines) = ecj_problems(&[("T.java", source)], &["--release", "21"]) else {
            return;
        };
        assert_eq!(
            lines,
            [
                "a cannot be resolved to a variable",
                "Syntax error on token \"->\", invalid AssignmentOperator",
            ],
            "{source}"
        );
    }
}
