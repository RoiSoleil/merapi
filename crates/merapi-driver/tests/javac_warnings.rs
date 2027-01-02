use std::path::Path;
use std::process::{Command, Output};

use merapi_classfile::{ClassFile, Constant};
use merapi_testkit::{Jdk, jdk};

fn shown(output: &Output) -> (bool, String) {
    let text = String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n");
    (output.status.success(), text)
}

fn compare_on(jdk: &Jdk, work: &Path, args: &[&str]) {
    let javac = Command::new(jdk.javac())
        .current_dir(work)
        .args([
            "-J-Dstdout.encoding=UTF-8",
            "-J-Dstderr.encoding=UTF-8",
            "-J-Dfile.encoding=UTF-8",
            "-d",
            "expected",
        ])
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
fn class_names_do_not_clash_with_platform_packages() {
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 21) {
        let work = tempfile::tempdir().unwrap();
        std::fs::write(
            work.path().join("util.java"),
            "package java; import java.util.Set; class util { Set x; }",
        )
        .unwrap();
        compare_on(jdk, work.path(), &["-XDrawDiagnostics", "util.java"]);
    }
}

#[test]
fn failed_named_imports_leave_their_symbol_erroneous() {
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 21) {
        let work = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(work.path().join("p")).unwrap();
        std::fs::write(work.path().join("p/A.java"), "package p; public class A {}").unwrap();
        std::fs::write(
            work.path().join("Main.java"),
            "import p.A.Missing; class Main { Missing x; }",
        )
        .unwrap();
        compare_on(
            jdk,
            work.path(),
            &["-sourcepath", ".", "-XDrawDiagnostics", "Main.java"],
        );
    }
}

#[test]
fn failed_var_inference_does_not_duplicate_lambda_parameters() {
    compare_since(
        21,
        "class Main {
    void test() {
        var x;
        java.util.function.Consumer<Integer> c = x -> { x.toString(); };
    }
}",
        &["-XDrawDiagnostics"],
    );
}

#[test]
fn qualified_super_calls_keep_attribution_order_after_errors() {
    for source in [
        "class Main extends Missing {
    Main(int i) {
        new Other() { Missing field; }.super();
    }
}",
        "class Main {
    Main(int i) {
        new Other() { Missing field; }.super();
    }
}",
    ] {
        compare_since(
            21,
            source,
            &["-XDshould-stop.at=FLOW", "-XDdev", "-XDrawDiagnostics"],
        );
    }
}

#[test]
fn private_fields_in_captured_intersections_report_private_access() {
    compare_since(
        21,
        "class Base { private int field; }
interface Marker {}
class Sub extends Base implements Marker {}
class Main<W extends Sub & Marker, T extends W> {
    W w;
    T t;
    static void test(Main<? extends Base, ? extends Marker> arg) {
        Base b = arg.t.field;
        b = arg.w.field;
    }
}",
        &["-XDrawDiagnostics"],
    );
}

#[test]
fn private_fields_on_captured_sites_follow_site_accessibility() {
    compare_since(
        21,
        "import java.util.List;
class Main7 {
    static class Base7 { private int field; }
    interface Marker7 {}
    static class Holder7<W extends Base7 & Marker7, T extends W> { T t; }
    static void test(Holder7<? extends Base7, ? extends Marker7> arg) {
        Base7 b = arg.t.field;
    }
    static void plain(List<? extends Base7> l) {
        int x = l.get(0).field;
    }
}",
        &["-XDrawDiagnostics"],
    );
}

#[test]
fn invalid_void_types_report_the_same_positions_as_javac() {
    let Some(jdk) = jdk::latest() else { return };
    for body in [
        "void param(@Ann void p) {}",
        "void local() { @Ann void l; }",
        "void catches() { try {} catch (@Ann void e) {} }",
        "void union() { try {} catch (Exception | @Ann void e) {} }",
        "void typearg() { List<@Ann void> field; }",
        "void wildcard() { List<? extends @Ann void> field; }",
        "<T extends @Ann void> void bound() {}",
        "record R(@Ann void v) {}",
    ] {
        let work = tempfile::tempdir().unwrap();
        std::fs::write(
            work.path().join("Main.java"),
            format!(
                "import java.lang.annotation.*;
import java.util.List;
class Main {{ {body} }}
@Target(ElementType.TYPE_USE) @interface Ann {{}}"
            ),
        )
        .unwrap();
        compare_on(&jdk, work.path(), &["-XDrawDiagnostics", "Main.java"]);
    }
}
#[test]
fn source17_reports_pattern_switch_for_parenthesized_patterns_and_null_default() {
    compare_since(
        21,
        "class Main {
    void test(Object o, Integer i) {
        if (o instanceof (Integer d)) {}
        switch (i) {
            case (Integer d) -> {}
        }
        switch (i) {
            case null, default -> {}
        }
    }
}",
        &["-source", "17", "-XDrawDiagnostics"],
    );
}

#[test]
fn nested_record_patterns_allow_var_components() {
    let Some(jdk) = jdk::latest() else { return };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(
        work.path().join("Main.java"),
        "class Main {
    record P(int a) {}
    record Q(Object b, P p) {}
    int f(Object o) {
        return switch (o) {
            case Q(var b, P(int a)) -> a;
            default -> 0;
        };
    }
}",
    )
    .unwrap();
    compare_on(&jdk, work.path(), &["-XDrawDiagnostics", "Main.java"]);
}

#[test]
fn var_is_not_allowed_in_explicit_type_positions() {
    compare_since(
        21,
        "import java.util.List;
class Main {
    void test(Object o, List<? extends Object> l) {
        boolean b = o instanceof var;
        Object c = (var) o;
        try {
        } catch (var e) {
        }
    }
}",
        &["-XDrawDiagnostics"],
    );
}

#[test]
fn module_imports_expose_exported_packages_without_reading_module() {
    let Some(jdk) = jdk::latest() else { return };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    for (path, text) in [
        (
            "lib/src/module-info.java",
            "module lib { exports api; exports impl to use; }\n",
        ),
        ("lib/src/api/Api.java", "package api; public class Api {}\n"),
        (
            "lib/src/impl/Impl.java",
            "package impl; public class Impl {}\n",
        ),
        (
            "src/Test.java",
            "package test; import module lib; class Test { Api a; Impl i; }\n",
        ),
    ] {
        let target = root.join(path);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(target, text).unwrap();
    }
    let built = Command::new(jdk.javac())
        .current_dir(root)
        .args([
            "-d",
            "libClasses",
            "lib/src/module-info.java",
            "lib/src/api/Api.java",
            "lib/src/impl/Impl.java",
        ])
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", shown(&built).1);
    compare_on(
        &jdk,
        root,
        &["-p", "libClasses", "-XDrawDiagnostics", "src/Test.java"],
    );
}

#[test]
fn exhaustiveness_reports_missing_permitted_subtypes_at_the_selector() {
    let Some(jdk) = jdk::latest() else { return };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    for (path, text) in [
        (
            "lib-src/S.java",
            "package lib; public sealed interface S permits A, B1, B2 {}",
        ),
        (
            "lib-src/A.java",
            "package lib; public final class A implements S {}",
        ),
        (
            "lib-src/B1.java",
            "package lib; final class B1 implements S {}",
        ),
        (
            "lib-src/B2.java",
            "package lib; final class B2 implements S, Runnable { public void run() {} }",
        ),
        (
            "Test1.java",
            "package test; import lib.*; class Test1 { void test(S obj) { int i = switch (obj) { case A a -> 0; }; Runnable r = () -> { obj = null; }; } }",
        ),
    ] {
        let target = root.join(path);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(target, text).unwrap();
    }
    let built = Command::new(jdk.javac())
        .current_dir(root)
        .args([
            "-d",
            "libClasses",
            "lib-src/S.java",
            "lib-src/A.java",
            "lib-src/B1.java",
            "lib-src/B2.java",
        ])
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", shown(&built).1);
    std::fs::remove_file(root.join("libClasses/lib/B1.class")).unwrap();
    std::fs::remove_file(root.join("libClasses/lib/B2.class")).unwrap();
    compare_on(
        &jdk,
        root,
        &[
            "--class-path",
            "libClasses",
            "-XDrawDiagnostics",
            "Test1.java",
        ],
    );
}

#[test]
fn malformed_binary_annotation_targets_are_rejected_at_each_use() {
    let Some(jdk) = jdk::latest() else { return };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::write(
        root.join("A.java"),
        "import java.lang.annotation.*;
@Target({ElementType.FIELD, ElementType.TYPE_PARAMETER}) @interface A {}",
    )
    .unwrap();
    let built = Command::new(jdk.javac())
        .current_dir(root)
        .args(["-d", "lib", "A.java"])
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", shown(&built).1);
    let annotation = root.join("lib/A.class");
    let mut bytes = std::fs::read(&annotation).unwrap();
    let offset = bytes.windows(5).position(|name| name == b"FIELD").unwrap();
    bytes[offset..offset + 5].copy_from_slice(b"WRONG");
    std::fs::write(annotation, bytes).unwrap();
    std::fs::write(
        root.join("Main.java"),
        "class Main { @A int value; class Inner<@A T> {} }",
    )
    .unwrap();
    compare_on(
        &jdk,
        root,
        &["-cp", "lib", "-nowarn", "-XDrawDiagnostics", "Main.java"],
    );
}

#[test]
fn inaccessible_nested_base_types_report_the_declaring_class() {
    compare_since(
        21,
        "class Base { private static class Hidden {} }
class Main extends Base {
    class Nested extends Hidden {}
    class Unknown extends Missing {}
}",
        &["-XDrawDiagnostics"],
    );
}

#[test]
fn flow_reports_missing_close_on_an_invalid_resource_class() {
    let source = "class Main implements AutoCloseable {
    void f() { try (Main resource = null) {} }
}";
    compare_since(21, source, &["-XDrawDiagnostics"]);
    compare_since(21, source, &["-XDrawDiagnostics", "--should-stop=at=FLOW"]);
}

#[test]
fn object_has_no_super_constructor() {
    let Some(jdk) = jdk::latest() else { return };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(
        work.path().join("Object.java"),
        "package java.lang; class Object { Object() { super(); } }",
    )
    .unwrap();
    compare_on(
        &jdk,
        work.path(),
        &[
            "--patch-module",
            "java.base=.",
            "-XDrawDiagnostics",
            "Object.java",
        ],
    );
}

#[test]
fn interfaces_inherit_only_public_object_methods() {
    compare_since(
        21,
        "interface Main {
    class Nested {
        int f(Main m) throws Throwable {
            m.finalize();
            return m.hashCode();
        }
    }
}",
        &["-XDrawDiagnostics"],
    );
}

#[test]
fn outer_var_record_pattern_is_rejected_before_nested_patterns() {
    compare_since(
        21,
        "class Main {
    record R(Object value) {}
    boolean f(Object o) { return o instanceof R(var(int x)); }
    boolean g(Object o) { return o instanceof var(int x); }
}",
        &["-XDrawDiagnostics", "-XDshould-stop.at=FLOW"],
    );
}

#[test]
fn repeated_canonical_type_arguments_share_the_first_bound_error() {
    compare_since(
        21,
        "class Main<T> {
    static class G<X extends Number, Y> {}
    G<Object, java.lang.Object> same;
    G<T, T> variable;
    G<Object[], Object[]> arrays;
    G<java.util.List<String>, java.util.List<String>> parameterized;
}",
        &["-XDrawDiagnostics"],
    );
}

#[test]
fn nested_cycle_checks_stop_at_an_erroneous_owner() {
    compare_since(
        21,
        "class Main<T extends Main.Inner> extends Main {
    class Inner extends Main.Inner {}
}
class Independent extends Independent {}",
        &["-XDrawDiagnostics"],
    );
}

#[test]
fn misplaced_statements_are_attributed_in_a_block_scope() {
    compare_since(
        25,
        "class Main {
    switch (0) { default: Missing m; }
    if (true) { Missing m; }
}",
        &["-XDrawDiagnostics", "-XDshould-stop.at=FLOW"],
    );
}

#[test]
fn static_nested_subclasses_need_an_enclosing_super_instance() {
    for sub in [
        "static class C extends B {}",
        "static class C extends B { C() { super(); } }",
        "static class C extends B { C(Main m) { m.super(); } }",
    ] {
        compare_since(
            21,
            &format!("class Main {{ class B {{ {sub} }} }}"),
            &["-XDrawDiagnostics"],
        );
    }
}

#[test]
fn erroneous_switch_selectors_only_hide_enum_like_name_errors() {
    compare_since(
        21,
        "class Main {
    static Object D;
    void f() {
        switch (u) { case X, Y -> {} }
        switch (u) { case Main.D -> {} case Main.X -> {} }
        switch (u) { case X -> {} case 1 -> {} }
    }
}",
        &["-XDrawDiagnostics"],
    );
}

#[test]
fn object_cycles_are_checked_at_the_explicit_base_type() {
    let Some(jdk) = jdk::latest() else { return };
    for base in [
        "extends Throwable",
        "implements Cloneable",
        "extends java.lang.Exception",
    ] {
        let work = tempfile::tempdir().unwrap();
        std::fs::write(
            work.path().join("Object.java"),
            format!("package java.lang; public class Object {base} {{}}"),
        )
        .unwrap();
        compare_on(
            &jdk,
            work.path(),
            &[
                "--patch-module",
                "java.base=.",
                "-XDrawDiagnostics",
                "Object.java",
            ],
        );
    }
}

#[test]
fn conflicting_named_imports_remain_ambiguous_at_use_sites() {
    compare_since(
        21,
        "import java.util.List;
import java.awt.List;
class Main {
    List field;
    void f() { new List(); }
}",
        &["-XDrawDiagnostics"],
    );
}

#[test]
fn erroneous_enclosing_types_suppress_unqualified_base_lookup_errors() {
    compare_since(
        21,
        "class Main extends Main {
    class Nested extends Missing {}
    class Qualified extends p.Missing {}
}",
        &["-XDrawDiagnostics"],
    );
}

#[test]
fn duplicate_fields_still_check_their_own_initializers() {
    compare_since(
        21,
        "class Main {
    String s = \"x\";
    String s = missing;
    static int i;
    static String i = 1;
}",
        &["-XDrawDiagnostics"],
    );
}

#[test]
fn compound_assignment_checks_void_as_an_operator_operand() {
    compare_since(
        21,
        "class Main {
    void v() {}
    void f(String s, int i) {
        s += v();
        i -= v();
        String t = s + v();
    }
}",
        &["-XDrawDiagnostics"],
    );
}

#[test]
fn cycles_through_inherited_interfaces_use_completed_supertypes() {
    compare_since(
        21,
        "class Main {
    static class A { interface B { interface D {} } }
    static class C extends A implements Z.Y, Z.D {}
    static class X { interface Y { interface W {} } }
    static class Z extends X implements C.B, C.W {}
}",
        &["-XDrawDiagnostics"],
    );
}

#[test]
fn inner_enum_errors_in_local_classes_follow_member_errors() {
    compare_since(
        21,
        "class Main {
    void f() { class Local { enum E {} } }
    Object o = new Object() { enum F {} };
    class Inner { enum G {} }
}",
        &["--release", "15", "-XDrawDiagnostics"],
    );
}

#[test]
fn rejected_enum_subclasses_resolve_hidden_constructor_parameters() {
    compare_since(
        21,
        "class Main extends Enum { Main() {} }
class Explicit extends Enum<Explicit> { Explicit() { super(); } }
class Extra extends Enum<Extra> { Extra() { super(\"x\", 0); } }
class Default extends Enum<Default> {}",
        &["-XDrawDiagnostics"],
    );
}

#[test]
fn nested_types_cannot_be_selected_from_values() {
    compare_since(
        21,
        "class Main {
    static class N { static int x; }
    Main self() { return this; }
    void test(Main a) {
        new Main().N.x = 1;
        a.N.x = 2;
        self().N.x = 3;
    }
}",
        &["-XDrawDiagnostics"],
    );
}

#[test]
fn conditional_void_arguments_use_the_invocation_check() {
    compare_since(
        21,
        "class Main {
    void v() {}
    void take(int i) {}
    void test(boolean b) {
        take(b ? 1 : v());
        System.out.println(b ? 1 : v());
        int i = b ? 1 : v();
    }
}",
        &["-XDrawDiagnostics"],
    );
}

#[test]
fn compile_policy_orders_phases_and_limits_output_after_errors() {
    let Some(jdk) = jdk::latest() else { return };
    for policy in ["simple", "byfile", "bytodo"] {
        for body in [
            "class A { class Inner {} } class C {}",
            "class A extends C {} class C extends B {}",
            "class A {} class C { void f() { missing(); } }",
        ] {
            let work = tempfile::tempdir().unwrap();
            let root = work.path();
            std::fs::write(root.join("A.java"), body).unwrap();
            std::fs::write(root.join("B.java"), "class B {}").unwrap();
            compare_on(
                &jdk,
                root,
                &[
                    "-XDrawDiagnostics",
                    "-XDverboseCompilePolicy",
                    &format!("-XDcompilePolicy={policy}"),
                    "A.java",
                    "B.java",
                ],
            );
            for file in ["A.class", "A$Inner.class", "C.class", "B.class"] {
                assert_eq!(
                    root.join("found").join(file).exists(),
                    root.join("expected").join(file).exists(),
                    "{policy} {body} {file}"
                );
            }
        }
    }
}

#[test]
fn show_class_uses_the_host_compiler_image() {
    let work = tempfile::tempdir().unwrap();
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 21) {
        compare_on(jdk, work.path(), &["-XDshowClass"]);
        compare_on(
            jdk,
            work.path(),
            &["-XDshowClass=com.sun.tools.javac.util.Log"],
        );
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
fn implicit_close_exceptions_of_resource_variables_match_javac() {
    let source = "class Main {
    static class Y implements AutoCloseable { public void close() throws Exception {} }
    void m() { Y y1 = new Y(); try (y1) {} }
}
";
    compare_since(21, source, &[]);
}

#[test]
fn non_autocloseable_resource_types_span_the_declarator_like_javac() {
    let source = "class Main { void m() { try (int i = 0) {} } }
";
    compare_since(21, source, &[]);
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

#[test]
fn deprecated_annotations_are_reported_at_each_use() {
    let source = "import java.lang.annotation.*;
import java.util.*;

@Deprecated @interface D { int v() default 0; }

@Deprecated(forRemoval = true) @interface R { }

@Deprecated @Target(ElementType.TYPE_USE) @interface T { }

@D class OnClass { @R class Member { } }

enum OnConstant { @D A, B }

@interface OnElement { @D int x() default 1; D d() default @D; }

class Main {
    @D int field;

    @D @R int first, second;

    @D(v = 1) void method(@R int parameter) { @D int local = 0; for (@D int i = 0; i < 1; i++) { } }

    @D Main() { }

    List<@T String> list;

    Object created = new @T Object();

    Object cast = (@T Object) null;

    @SuppressWarnings(\"deprecation\") @D int quiet;

    @SuppressWarnings({ \"deprecation\", \"removal\" }) void silent(@D @R int p) { @D int l; }

    @Deprecated @D void old(@D int p) { }

    @interface Own { }

    @Own int own;
}

record Implicit(@D int a, @R int b) { }

record Compact(@D int a) { Compact { } }

record Accessor(@D int a) { public int a() { return a; } }

record Canonical(@D int a) { Canonical(int a) { this.a = a; } }
";
    for options in [
        &["-Xlint:deprecation,removal"][..],
        &["-nowarn"],
        &["-Xlint:deprecation", "-Werror"],
    ] {
        let work = tempfile::tempdir().unwrap();
        std::fs::write(work.path().join("Main.java"), source).unwrap();
        for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 17) {
            let run = |program: &Path, mode: Option<&str>| {
                let output = Command::new(program)
                    .current_dir(work.path())
                    .env("JAVA_HOME", &jdk.home)
                    .args(mode)
                    .args(["-XDrawDiagnostics", "-d", "out"])
                    .args(options)
                    .arg("Main.java")
                    .output()
                    .unwrap();
                let (success, text) = shown(&output);
                let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
                lines.sort();
                (success, lines)
            };
            let found = run(
                Path::new(env!("CARGO_BIN_EXE_merapi")),
                Some("--mode=javac"),
            );
            let expected = run(&jdk.javac(), None);
            assert_eq!(found, expected, "{} {options:?}", jdk.feature);
        }
    }
}

#[test]
fn javadoc_decoration_only_deprecates_in_ecj_mode() {
    let source = "class A {
    /**
     * ** ** ** @deprecated */
    void old() { }
}

class B {
    void use() {
        new A().old();
    }
}
";
    compare_since(21, source, &["-Xlint:deprecation"]);
}

#[test]
fn javadoc_unicode_escape_only_deprecates_in_ecj_mode() {
    let source = "class A {
    /** \\u0040deprecated */
    void old() { }
}

class B {
    void use() {
        new A().old();
    }
}
";
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 21) {
        let work = tempfile::tempdir().unwrap();
        let file = work.path().join("Main.java");
        std::fs::write(&file, source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args([
                "--mode=javac",
                "-Xlint:deprecation",
                "-d",
                "out",
                "Main.java",
            ])
            .output()
            .unwrap();
        let (success, text) = shown(&output);
        assert!(success, "{} {text}", jdk.feature);
        assert!(!text.contains("deprecat"), "{} {:?}", jdk.feature, text);
    }
}

#[test]
fn deprecated_packages_only_report_the_annotations_before() {
    let annotations = [
        "@Deprecated @p.D",
        "@p.D @Deprecated",
        "@p.D",
        "@Deprecated @p.R",
    ];
    for modifiers in annotations {
        let work = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| std::fs::write(work.path().join(name), text).unwrap();
        std::fs::create_dir(work.path().join("p")).unwrap();
        write("p/package-info.java", &format!("{modifiers} package p;"));
        write("p/D.java", "package p; @Deprecated public @interface D { }");
        write(
            "p/R.java",
            "package p; @Deprecated(forRemoval = true) public @interface R { }",
        );
        for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 17) {
            let files = ["p/package-info.java", "p/D.java", "p/R.java"];
            let args: Vec<&str> = ["-Xlint:deprecation,removal"]
                .into_iter()
                .chain(files)
                .collect();
            compare_on(jdk, work.path(), &args);
        }
    }
}

#[test]
fn deprecated_annotations_of_bindings_follow_each_jdk() {
    let source = "@Deprecated @interface D { }

class Main {
    void m(Object o) { if (o instanceof @D String s) { } }

    void n(Object o) { switch (o) { case @D String s -> { } default -> { } } }
}
";
    compare_since(21, source, &["-Xlint:deprecation"]);
}

#[test]
fn deprecated_constructors_of_anonymous_classes_are_reported_twice() {
    let source = "import java.util.function.*;

class C { @Deprecated C() { } @Deprecated(forRemoval = true) C(int i) { } }

@Deprecated class K { }

abstract class G<T> { @Deprecated G() { } }

class Main {
    Object a = new C() { }, b = new C(1) { }, c = new G<String>() { }, d = new G<>() { };

    @SuppressWarnings(\"deprecation\") Object e = new C() { };

    @Deprecated Object f = new C() { };

    Supplier<Object> g = K::new, h = C::new;

    Function<Integer, Object> i = C::new;

    IntFunction<Object> j = K[]::new, k = N.I[]::new;

    Supplier<Object> l = N.I::new;

    @SuppressWarnings(\"deprecation\") IntFunction<Object> m = K[]::new;
}

@Deprecated class N { static class I { } }
";
    compare(source, &["-Xlint:deprecation,removal"]);
}

fn parameters(ty: &str, count: usize) -> String {
    let list: Vec<String> = (0..count).map(|i| format!("{ty} p{i}")).collect();
    list.join(", ")
}

#[test]
fn methods_take_at_most_255_words_of_parameters() {
    let sources = [
        ("class Main { void m(#) { } }", "int", 254),
        ("class Main { static void m(#) { } }", "int", 255),
        ("abstract class Main { abstract void m(#); }", "int", 254),
        ("class Main { Main(#) { } }", "int", 254),
        ("class Main { class I { I(#) { } } }", "int", 253),
        ("class Main { static class I { I(#) { } } }", "int", 254),
        ("record Main(#) { }", "int", 254),
        ("record Main(#) { Main { } }", "int", 254),
        ("class Main { static void m(#) { } }", "long", 127),
        ("class Main { Main(#) { } }", "double", 127),
        ("class Main { class I { I(#) { } } }", "long", 126),
    ];
    for (source, ty, count) in sources {
        for count in [count, count + 1] {
            let source = source.replace('#', &parameters(ty, count));
            compare(&source, &["-proc:none"]);
        }
    }
}

#[test]
fn a_file_may_end_with_a_control_z_and_a_new_line() {
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 17) {
        for (end, accepted) in [("\u{1a}", true), ("\n\u{1a}\n", jdk.feature < 26)] {
            let work = tempfile::tempdir().unwrap();
            let source = format!("class Main {{ }}{end}");
            std::fs::write(work.path().join("Main.java"), source).unwrap();
            let program = env!("CARGO_BIN_EXE_merapi");
            for (program, mode) in [(jdk.javac(), None), (program.into(), Some("--mode=javac"))] {
                let output = Command::new(program)
                    .current_dir(work.path())
                    .env("JAVA_HOME", &jdk.home)
                    .args(mode)
                    .args(["-d", ".", "Main.java"])
                    .output()
                    .unwrap();
                assert_eq!(
                    output.status.success(),
                    accepted,
                    "{} {output:?}",
                    jdk.feature
                );
            }
        }
    }
}

#[test]
fn constants_are_shorter_than_65535_characters() {
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 17) {
        for body in ["static final String S = #;", "String m() { return #; }"] {
            for (length, accepted) in [(65534, true), (65535, false)] {
                let work = tempfile::tempdir().unwrap();
                let constant = format!("\"{}\"", "a".repeat(length));
                let source = format!("class Main {{ {} }}", body.replace('#', &constant));
                std::fs::write(work.path().join("Main.java"), source).unwrap();
                let program = env!("CARGO_BIN_EXE_merapi");
                for (program, mode) in [(jdk.javac(), None), (program.into(), Some("--mode=javac"))]
                {
                    let output = Command::new(program)
                        .current_dir(work.path())
                        .env("JAVA_HOME", &jdk.home)
                        .args(mode)
                        .args(["-d", ".", "Main.java"])
                        .output()
                        .unwrap();
                    assert_eq!(output.status.success(), accepted, "{body} {length}");
                }
            }
        }
    }
}

#[test]
fn repeated_annotations_without_target_apply_to_type_parameters() {
    let source = "import java.lang.annotation.*;

@Repeatable(Rs.class) @interface R { }

@interface Rs { R[] value(); }

class Main<@R @R T> { <@R @R U> void m() { } }
";
    compare_since(21, source, &["-proc:none"]);
}

#[test]
fn repeated_type_annotations_do_not_add_javac_diagnostics() {
    let source = r#"import java.lang.annotation.*;
@Target(ElementType.FIELD) @interface A {}
class Main {
    <@A T> void one() {}
    <@A @A T> void two() {}
}
"#;
    let work = tempfile::tempdir().unwrap();
    let path = work.path().join("Main.java");
    std::fs::write(&path, source).unwrap();
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 21) {
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args(["--mode=javac", "--release", "21", "-proc:none", "-d", "out"])
            .arg(&path)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{text}");
        assert_eq!(
            text.matches("not applicable in this type context").count(),
            3,
            "{text}"
        );
        assert!(
            !text.contains("not a repeatable annotation interface"),
            "{text}"
        );
    }
}

#[test]
fn nested_annotation_values_match_javac() {
    compare_since(
        21,
        r#"import java.lang.annotation.*;
class Main {
    @Out(inner = @In(i2 = 1)) int x;
    @IA({null}) int y;
    @interface In { In2 i2(); }
    @interface In2 { int x() default 1; }
    @interface Out { In inner(); }
    @interface IA { In2[] value(); }
}
"#,
        &["-proc:none"],
    );
}

#[test]
fn annotation_forward_references_match_javac() {
    compare_since(
        21,
        r#"import java.lang.annotation.*;
@interface Ann { int value(); }
@Target(ElementType.TYPE_USE) @interface TU { int value(); }
class Main {
    @Ann(K) int f;
    static final int K = 1;
    Runnable r = () -> { @Ann(K) int x = 0; System.out.println(x); };
    { @Ann(K) int y = 0; System.out.println(y); }
    java.util.List<@TU(K) String> g;
}
"#,
        &["-proc:none"],
    );
}

#[test]
fn invalid_utf8_in_class_file_constants_follows_source_level() {
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 21) {
        let work = tempfile::tempdir().unwrap();
        let classes = work.path().join("classes");
        std::fs::create_dir_all(&classes).unwrap();
        std::fs::write(
            work.path().join("C.java"),
            "public class C { public static final String S = \"ABè\"; }\n",
        )
        .unwrap();
        let compiled = Command::new(jdk.javac())
            .current_dir(work.path())
            .args(["-d", "classes", "C.java"])
            .output()
            .unwrap();
        assert!(compiled.status.success(), "{} {compiled:?}", jdk.feature);
        let path = classes.join("C.class");
        let bytes = std::fs::read(&path).unwrap();
        let at = bytes
            .windows(4)
            .position(|w| w == [b'A', b'B', 0xC3, 0xA8])
            .unwrap();
        let mut bytes = bytes;
        bytes[at..at + 4].copy_from_slice(&[b'A', b'B', 0xC3, 0xE8]);
        std::fs::write(&path, bytes).unwrap();
        std::fs::write(
            work.path().join("Use.java"),
            "class Use { static final String V = C.S; }\n",
        )
        .unwrap();
        let check = |args: &[&str], success: bool| {
            let javac = Command::new(jdk.javac())
                .current_dir(work.path())
                .args(["-d", "expected", "-XDrawDiagnostics", "-cp", "classes"])
                .args(args)
                .arg("Use.java")
                .output()
                .unwrap();
            let merapi = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .args([
                    "--mode=javac",
                    "-d",
                    "found",
                    "-XDrawDiagnostics",
                    "-cp",
                    "classes",
                ])
                .args(args)
                .arg("Use.java")
                .output()
                .unwrap();
            assert_eq!(shown(&merapi), shown(&javac), "{} {args:?}", jdk.feature);
            assert_eq!(merapi.status.success(), success, "{} {args:?}", jdk.feature);
            if success {
                let found = std::fs::read(work.path().join("found/Use.class")).unwrap();
                let parsed = ClassFile::parse(&found).unwrap();
                let has = parsed.constant_pool.iter().any(
                    |(_, c)| matches!(c, Constant::Utf8(s) if s.to_str().as_deref() == Some("ABè")),
                );
                assert!(has, "{} {args:?}", jdk.feature);
            }
        };
        check(&["-source", "21"], true);
        check(&["--release", "21"], true);
        if jdk.feature >= 22 {
            check(&["-source", "22"], false);
        }
        check(&[], jdk.feature < 22);
    }
}

#[test]
fn unread_bytecode_utf8_is_not_validated() {
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 21) {
        let work = tempfile::tempdir().unwrap();
        let classes = work.path().join("classes");
        std::fs::create_dir_all(&classes).unwrap();
        std::fs::write(
            work.path().join("C.java"),
            "public class C { public static String f = \"ABè\"; }\n",
        )
        .unwrap();
        let compiled = Command::new(jdk.javac())
            .current_dir(work.path())
            .args(["-d", "classes", "C.java"])
            .output()
            .unwrap();
        assert!(compiled.status.success(), "{} {compiled:?}", jdk.feature);
        let path = classes.join("C.class");
        let bytes = std::fs::read(&path).unwrap();
        let at = bytes
            .windows(4)
            .position(|w| w == [b'A', b'B', 0xC3, 0xA8])
            .unwrap();
        let mut bytes = bytes;
        bytes[at..at + 4].copy_from_slice(&[b'A', b'B', 0xC3, 0xE8]);
        std::fs::write(&path, bytes).unwrap();
        std::fs::write(work.path().join("Use.java"), "class Use { C c; }\n").unwrap();
        for args in [vec!["-source", "21"], vec!["--release", "21"], Vec::new()] {
            let javac = Command::new(jdk.javac())
                .current_dir(work.path())
                .args(["-d", "expected", "-XDrawDiagnostics", "-cp", "classes"])
                .args(&args)
                .arg("Use.java")
                .output()
                .unwrap();
            let merapi = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .args([
                    "--mode=javac",
                    "-d",
                    "found",
                    "-XDrawDiagnostics",
                    "-cp",
                    "classes",
                ])
                .args(&args)
                .arg("Use.java")
                .output()
                .unwrap();
            assert_eq!(shown(&merapi), shown(&javac), "{} {args:?}", jdk.feature);
            assert!(merapi.status.success(), "{} {args:?}", jdk.feature);
            assert!(
                !String::from_utf8_lossy(&merapi.stderr).contains("invalid.utf8"),
                "{} {args:?}",
                jdk.feature
            );
        }
    }
}

#[test]
fn invalid_utf8_class_name_matches_javac() {
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 21) {
        let work = tempfile::tempdir().unwrap();
        let classes = work.path().join("classes");
        std::fs::create_dir_all(&classes).unwrap();
        let name = "AB\u{e8}";
        std::fs::write(
            work.path().join(format!("{name}.java")),
            format!("public class {name} {{ }}\n"),
        )
        .unwrap();
        let compiled = Command::new(jdk.javac())
            .current_dir(work.path())
            .args(["-d", "classes", &format!("{name}.java")])
            .output()
            .unwrap();
        assert!(compiled.status.success(), "{} {compiled:?}", jdk.feature);
        let mut bytes = std::fs::read(classes.join(format!("{name}.class"))).unwrap();
        let pattern = [b'A', b'B', 0xC3, 0xA8];
        let mut changed = false;
        for at in 0..bytes.len().saturating_sub(pattern.len() - 1) {
            if bytes[at..at + pattern.len()] == pattern {
                bytes[at + pattern.len() - 1] = 0xE8;
                changed = true;
            }
        }
        assert!(changed, "{}", jdk.feature);
        std::fs::write(classes.join("AB.class"), bytes).unwrap();
        std::fs::write(work.path().join("Use.java"), "class Use { AB a; }\n").unwrap();
        for options in [&["-source", "21"][..], &["--release", "21"], &[] as &[&str]] {
            let args: Vec<&str> = options
                .iter()
                .copied()
                .chain(["-cp", "classes", "Use.java"])
                .collect();
            compare_on(jdk, work.path(), &args);
        }
    }
}

#[test]
fn invalid_utf8_member_name_resolution_matches_javac() {
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 21) {
        let work = tempfile::tempdir().unwrap();
        let classes = work.path().join("classes");
        std::fs::create_dir_all(&classes).unwrap();
        let name = "ABC\u{e8}";
        std::fs::write(
            work.path().join("Class0.java"),
            format!("public class Class0 {{ public void {name}() {{ }} }}\n"),
        )
        .unwrap();
        let compiled = Command::new(jdk.javac())
            .current_dir(work.path())
            .args(["-d", "classes", "Class0.java"])
            .output()
            .unwrap();
        assert!(compiled.status.success(), "{} {compiled:?}", jdk.feature);
        let mut bytes = std::fs::read(classes.join("Class0.class")).unwrap();
        let pattern = [b'A', b'B', b'C', 0xC3, 0xA8];
        let mut changed = false;
        for at in 0..bytes.len().saturating_sub(pattern.len() - 1) {
            if bytes[at..at + pattern.len()] == pattern {
                bytes[at + pattern.len() - 1] = 0xE8;
                changed = true;
            }
        }
        assert!(changed, "{}", jdk.feature);
        std::fs::write(classes.join("Class0.class"), bytes).unwrap();
        std::fs::write(
            work.path().join("Use.java"),
            format!("class Use {{ void f(Class0 c) {{ c.{name}(); }} }}\n"),
        )
        .unwrap();
        let mut options = vec![&["-source", "21"][..], &["--release", "21"], &[] as &[&str]];
        if jdk.feature >= 22 {
            options.push(&["-source", "22"]);
        }
        for option in options {
            let args: Vec<&str> = option
                .iter()
                .copied()
                .chain(["-cp", "classes", "Use.java"])
                .collect();
            compare_on(jdk, work.path(), &args);
        }
    }
}

#[test]
fn invalid_repeatable_container_on_void_return_like_javac() {
    compare_since(
        21,
        r#"import java.lang.annotation.*;
@Repeatable(Cont.class) @Target(ElementType.TYPE_USE) @interface Foo { int a(); }
@interface Cont { Foo value(); }
class Main { @Foo @Foo void m() {} }
"#,
        &["-proc:none"],
    );
}

#[test]
fn enclosing_generic_local_classes_add_where_clauses_like_javac() {
    compare_since(
        21,
        r#"class Main<T> {
    void m() {
        class Local { Missing x; }
        class LocalGeneric<U> { Missing y; }
    }
    static void s() {
        class StaticLocal { Missing z; }
    }
    static class Nested<U> {
        void n() { class InnerLocal<V> { Missing q; } }
    }
    class Inner<U> {
        void n() { class MemberLocal<V> { Missing r; } }
    }
}
"#,
        &["-proc:none"],
    );
}

#[test]
fn annotation_targets_on_type_parameters_follow_javac_order() {
    compare_since(
        21,
        r#"import java.lang.annotation.*;
@Target(ElementType.FIELD) @interface DA {}
@Target(ElementType.FIELD) @interface DB {}
class Order<@DA T extends @DB Object> {
    <@DA U extends @DB Object> void m() {}
}
"#,
        &["-proc:none"],
    );
}
