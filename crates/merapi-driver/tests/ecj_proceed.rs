use std::collections::BTreeMap;
use std::process::Command;

use merapi_classfile::{Attribute, ClassFile, Constant, Instruction};
use merapi_testkit::jdk;

struct Run {
    success: bool,
    classes: BTreeMap<String, Vec<u8>>,
    text: String,
}

fn compile_case(files: &[(&str, &str)], proceed: bool) -> Option<Run> {
    compile_case_args(files, if proceed { &["-proceedOnError"] } else { &[] })
}

fn compile_case_args(files: &[(&str, &str)], extra: &[&str]) -> Option<Run> {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return None;
    };
    let work = tempfile::tempdir().unwrap();
    for (name, source) in files {
        std::fs::write(work.path().join(name), source).unwrap();
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
    command
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--mode=ecj", "--release", "21"]);
    command.args(extra);
    command.arg("-d").arg("out");
    for (name, _) in files {
        command.arg(name);
    }
    let output = command.output().unwrap();
    let mut classes = BTreeMap::new();
    let out_dir = work.path().join("out");
    if out_dir.is_dir() {
        collect(&out_dir, &out_dir, &mut classes);
    }
    let mut text = String::from_utf8_lossy(&output.stderr).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stdout));
    Some(Run {
        success: output.status.success(),
        classes,
        text,
    })
}

fn collect(dir: &std::path::Path, root: &std::path::Path, out: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_dir() {
            collect(&path, root, out);
        } else if path.extension().is_some_and(|e| e == "class") {
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            out.insert(rel, std::fs::read(&path).unwrap());
        }
    }
}

type MethodInfo = (String, String, u16, Option<String>);

fn members(bytes: &[u8]) -> (Vec<(String, String)>, Vec<MethodInfo>) {
    let cf = ClassFile::parse(bytes).unwrap();
    let cp = &cf.constant_pool;
    let fields = cf
        .fields
        .iter()
        .map(|f| {
            (
                f.name(cp).unwrap().to_string(),
                f.descriptor(cp).unwrap().to_string(),
            )
        })
        .collect();
    let methods = cf
        .methods
        .iter()
        .map(|m| {
            let problem = m
                .code(cp)
                .unwrap()
                .and_then(|code| problem_string(cp, &code));
            (
                m.name(cp).unwrap().to_string(),
                m.descriptor(cp).unwrap().to_string(),
                m.access_flags,
                problem,
            )
        })
        .collect();
    (fields, methods)
}

fn problem_string(
    cp: &merapi_classfile::ConstantPool,
    code: &merapi_classfile::Code,
) -> Option<String> {
    for insn in code.instructions() {
        let Ok((_, Instruction::Constant { index, .. })) = insn else {
            continue;
        };
        let Ok(Constant::String { string }) = cp.get(index) else {
            continue;
        };
        if let Ok(text) = cp.str(string)
            && text.starts_with("Unresolved compilation")
        {
            return Some(text.into_owned());
        }
    }
    None
}

fn method<'a>(methods: &'a [MethodInfo], name: &str) -> &'a MethodInfo {
    methods.iter().find(|m| m.0 == name).unwrap()
}

const EMPTY_PROBLEM: &str = "Unresolved compilation problem: \n";

#[test]
fn multicatch_unreachable_alternative_writes_problem_methods() {
    let source = "import java.io.IOException;\nimport java.text.ParseException;\nclass MC1 {\n  void m() {\n    try { throw new IOException(); } catch (IOException | ParseException e) { System.out.println(e); }\n  }\n}\n";
    let Some(run) = compile_case(&[("MC1.java", source)], true) else {
        return;
    };
    assert!(!run.success);
    assert_eq!(run.classes.keys().collect::<Vec<_>>(), ["MC1.class"]);
    let (_, methods) = members(&run.classes["MC1.class"]);
    let expected = "Unresolved compilation problem: \n\tUnreachable catch block for ParseException. This exception is never thrown from the try statement body\n";
    assert_eq!(method(&methods, "<init>").3, None);
    assert_eq!(method(&methods, "m").3.as_deref(), Some(expected));
    let Some(run) = compile_case(&[("MC1.java", source)], false) else {
        return;
    };
    assert!(!run.success);
    assert!(run.classes.is_empty(), "{}", run.text);
}

#[test]
fn semantic_body_error_marks_only_that_method() {
    let source = "class T { int x; void ok(){} int m(){ return \"s\"; } }\n";
    let Some(run) = compile_case(&[("T.java", source)], true) else {
        return;
    };
    assert!(!run.success);
    let (fields, methods) = members(&run.classes["T.class"]);
    assert_eq!(fields, [("x".to_string(), "I".to_string())]);
    assert_eq!(method(&methods, "<init>").3, None);
    assert_eq!(method(&methods, "ok").3, None);
    assert_eq!(
        method(&methods, "m").3.as_deref(),
        Some(
            "Unresolved compilation problem: \n\tType mismatch: cannot convert from String to int\n"
        )
    );
    let Some(run) = compile_case(&[("T.java", source)], false) else {
        return;
    };
    assert!(run.classes.is_empty());
}

#[test]
fn unresolved_field_type_taints_the_whole_type() {
    let source = "class T { Unknown x; int y; void m(int a){} String f(){return null;} }\n";
    let Some(run) = compile_case(&[("T.java", source)], true) else {
        return;
    };
    let (fields, methods) = members(&run.classes["T.class"]);
    assert_eq!(
        fields,
        [
            ("x".to_string(), "LUnknown;".to_string()),
            ("y".to_string(), "I".to_string()),
        ]
    );
    assert_eq!(
        method(&methods, "<init>").3.as_deref(),
        Some("Unresolved compilation problem: \n\tUnknown cannot be resolved to a type\n")
    );
    assert_eq!(method(&methods, "m").1, "(I)V");
    assert_eq!(method(&methods, "m").3.as_deref(), Some(EMPTY_PROBLEM));
    assert_eq!(method(&methods, "f").1, "()Ljava/lang/String;");
    assert_eq!(method(&methods, "f").3.as_deref(), Some(EMPTY_PROBLEM));
}

#[test]
fn unresolved_signature_types_keep_their_names() {
    let source = "class T { int y; Unknown m(Unknown2 u){return null;} void ok(){} }\n";
    let Some(run) = compile_case(&[("T.java", source)], true) else {
        return;
    };
    let (_, methods) = members(&run.classes["T.class"]);
    assert_eq!(method(&methods, "<init>").3, None);
    assert_eq!(method(&methods, "ok").3, None);
    let m = method(&methods, "m");
    assert_eq!(m.1, "(LUnknown2;)LUnknown;");
    assert_eq!(
        m.3.as_deref(),
        Some(
            "Unresolved compilation problems: \n\tUnknown cannot be resolved to a type\n\tUnknown2 cannot be resolved to a type\n"
        )
    );
}

#[test]
fn syntax_error_in_method_body_marks_only_that_method() {
    let source = "class T { int x; void bad(){ int y = ; } int z; void ok(){} }\n";
    let Some(run) = compile_case(&[("T.java", source)], true) else {
        return;
    };
    let (fields, methods) = members(&run.classes["T.class"]);
    assert_eq!(
        fields,
        [
            ("x".to_string(), "I".to_string()),
            ("z".to_string(), "I".to_string()),
        ]
    );
    assert_eq!(method(&methods, "<init>").3, None);
    assert_eq!(method(&methods, "ok").3, None);
    assert_eq!(
        method(&methods, "bad").3.as_deref(),
        Some(
            "Unresolved compilation problem: \n\tSyntax error on token \"=\", VariableInitializer expected after this token\n"
        )
    );
}

#[test]
fn syntax_error_at_class_level_taints_the_type() {
    let source = "class T { int x; void m(){} \n";
    let Some(run) = compile_case(&[("T.java", source)], true) else {
        return;
    };
    let (_, methods) = members(&run.classes["T.class"]);
    assert_eq!(
        method(&methods, "<init>").3.as_deref(),
        Some(
            "Unresolved compilation problem: \n\tSyntax error, insert \"}\" to complete ClassBody\n"
        )
    );
    assert_eq!(
        method(&methods, "m").3.as_deref(),
        Some(
            "Unresolved compilation problem: \n\tSyntax error, insert \"}\" to complete ClassBody\n"
        )
    );
}

#[test]
fn clean_units_are_written_next_to_problem_units() {
    let good = "class Good { int g; void gm(){} }\n";
    let bad = "class Bad { int b; void bm(){ int y = \"s\"; } }\n";
    let Some(run) = compile_case(&[("Good.java", good), ("Bad.java", bad)], true) else {
        return;
    };
    assert_eq!(
        run.classes.keys().collect::<Vec<_>>(),
        ["Bad.class", "Good.class"]
    );
    let (_, good_methods) = members(&run.classes["Good.class"]);
    assert!(good_methods.iter().all(|m| m.3.is_none()));
    let (_, bad_methods) = members(&run.classes["Bad.class"]);
    assert_eq!(method(&bad_methods, "<init>").3, None);
    assert_eq!(
        method(&bad_methods, "bm").3.as_deref(),
        Some(
            "Unresolved compilation problem: \n\tType mismatch: cannot convert from String to int\n"
        )
    );
    let Some(run) = compile_case(&[("Good.java", good), ("Bad.java", bad)], false) else {
        return;
    };
    assert_eq!(run.classes.keys().collect::<Vec<_>>(), ["Good.class"]);
}

#[test]
fn interface_type_problems_go_to_a_problem_clinit() {
    let source = "interface T { int x() ; Unknown m(); default void d(){ int y=\"s\"; } }\n";
    let Some(run) = compile_case(&[("T.java", source)], true) else {
        return;
    };
    let (_, methods) = members(&run.classes["T.class"]);
    assert_eq!(methods[0].0, "<clinit>");
    assert_eq!(
        methods[0].3.as_deref(),
        Some(
            "Unresolved compilation problems: \n\tUnknown cannot be resolved to a type\n\tType mismatch: cannot convert from String to int\n"
        )
    );
    let m = method(&methods, "m");
    assert_eq!(m.1, "()LUnknown;");
    assert!(m.3.is_none());
    assert_eq!(method(&methods, "d").3.as_deref(), Some(EMPTY_PROBLEM));
}

#[test]
fn constructor_problem_carries_every_unit_problem() {
    let source = "class T { T(){ Unknown u; } void m(){ int y = \"s\"; } void ok(){} }\n";
    let Some(run) = compile_case(&[("T.java", source)], true) else {
        return;
    };
    let (_, methods) = members(&run.classes["T.class"]);
    assert_eq!(
        method(&methods, "<init>").3.as_deref(),
        Some(
            "Unresolved compilation problems: \n\tUnknown cannot be resolved to a type\n\tType mismatch: cannot convert from String to int\n"
        )
    );
    assert_eq!(
        method(&methods, "m").3.as_deref(),
        Some(
            "Unresolved compilation problem: \n\tType mismatch: cannot convert from String to int\n"
        )
    );
    assert_eq!(method(&methods, "ok").3, None);
}

#[test]
fn promoted_optional_error_tags_only_when_fatal() {
    let source = "class T { void ok(){ int x = 1; } void m(){ int y = \"s\"; } }\n";
    let Some(run) = compile_case_args(
        &[("T.java", source)],
        &["-err:unusedLocal", "-proceedOnError"],
    ) else {
        return;
    };
    assert!(!run.success);
    assert_eq!(run.classes.keys().collect::<Vec<_>>(), ["T.class"]);
    let (_, methods) = members(&run.classes["T.class"]);
    assert_eq!(method(&methods, "<init>").3, None);
    assert_eq!(method(&methods, "ok").3, None);
    assert_eq!(
        method(&methods, "m").3.as_deref(),
        Some(
            "Unresolved compilation problem: \n\tType mismatch: cannot convert from String to int\n"
        )
    );
    let Some(run) = compile_case_args(
        &[("T.java", source)],
        &["-err:unusedLocal", "-proceedOnError:Fatal"],
    ) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["T.class"]);
    assert_eq!(method(&methods, "<init>").3, None);
    assert_eq!(
        method(&methods, "ok").3.as_deref(),
        Some("Unresolved compilation problem: \n\tThe value of the local variable x is not used\n")
    );
    assert_eq!(
        method(&methods, "m").3.as_deref(),
        Some(
            "Unresolved compilation problem: \n\tType mismatch: cannot convert from String to int\n"
        )
    );
}

#[test]
fn f_bounded_type_variables_do_not_overflow_in_problem_stubs() {
    let bounded = "interface I<E extends Comparable<E>> { void test(E element); }\nclass A implements I<Integer> { public void test(Integer i) {} }\npublic class B extends A { public void test(Comparable i) {} }\n";
    let Some(run) = compile_case(&[("B.java", bounded)], true) else {
        return;
    };
    assert!(!run.success);
    assert_eq!(
        run.classes.keys().collect::<Vec<_>>(),
        ["A.class", "B.class", "I.class"]
    );
    let (_, methods) = members(&run.classes["I.class"]);
    assert_eq!(method(&methods, "test").1, "(Ljava/lang/Comparable;)V");
    let self_bounded = "interface I<U>{ int compareTo(U o); }\nabstract class F<T extends F<T>> implements I<T>{ public final int compareTo(T o) { return 0; } }\npublic class E extends F<E> { public int compareTo(Object o) { return 0; } }\n";
    let Some(run) = compile_case(&[("E.java", self_bounded)], true) else {
        return;
    };
    assert!(!run.success);
    assert_eq!(
        run.classes.keys().collect::<Vec<_>>(),
        ["E.class", "F.class", "I.class"]
    );
    let (_, methods) = members(&run.classes["F.class"]);
    let descriptors: Vec<&str> = methods
        .iter()
        .filter(|m| m.0 == "compareTo")
        .map(|m| m.1.as_str())
        .collect();
    assert!(descriptors.contains(&"(LF;)I"), "{descriptors:?}");
    assert!(
        descriptors.contains(&"(Ljava/lang/Object;)I"),
        "{descriptors:?}"
    );
    let (_, methods) = members(&run.classes["I.class"]);
    assert_eq!(method(&methods, "compareTo").1, "(Ljava/lang/Object;)I");
}

#[test]
fn qualified_missing_bound_erasure_is_object_in_problem_stubs() {
    let source = "class R18<T extends other.pkg.Missing<T>> { void m(T t) {} }\n";
    let Some(run) = compile_case(&[("R18.java", source)], true) else {
        return;
    };
    assert!(!run.success);
    assert_eq!(run.classes.keys().collect::<Vec<_>>(), ["R18.class"]);
    let (_, methods) = members(&run.classes["R18.class"]);
    assert_eq!(method(&methods, "m").1, "(Ljava/lang/Object;)V");
    let sibling = "interface R12<A extends R12.B<A>, B extends R12.C<B>, C extends Comparable<C>> { void m(A a); void n(B b); void p(C c); }\n";
    let Some(run) = compile_case(&[("R12.java", sibling)], true) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["R12.class"]);
    assert_eq!(method(&methods, "m").1, "(Ljava/lang/Object;)V");
    assert_eq!(method(&methods, "n").1, "(Ljava/lang/Object;)V");
    assert_eq!(method(&methods, "p").1, "(Ljava/lang/Comparable;)V");
    let simple = "class K3<E extends Unknown<E>> { void m(E e) {} }\n";
    let Some(run) = compile_case(&[("K3.java", simple)], true) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["K3.class"]);
    assert_eq!(method(&methods, "m").1, "(LUnknown;)V");
}

#[test]
fn resolved_qualified_member_and_broken_import_bound_erasures_in_problem_stubs() {
    let sub = "package q; class Sub { static class Inner<X> {} }\n";
    let qm = "package q; class QM<T extends Sub.Inner<T>> { T fld; T[] arr; void m(T t) {} T ret() { return null; } void bad() { int x = \"s\"; } }\n";
    let Some(run) = compile_case(&[("Sub.java", sub), ("QM.java", qm)], true) else {
        return;
    };
    assert!(!run.success);
    assert!(run.classes.contains_key("q/QM.class"));
    let (fields, methods) = members(&run.classes["q/QM.class"]);
    assert_eq!(method(&methods, "m").1, "(Lq/Sub$Inner;)V");
    assert_eq!(method(&methods, "ret").1, "()Lq/Sub$Inner;");
    assert_eq!(
        fields
            .iter()
            .find(|(name, _)| name == "fld")
            .map(|(_, descriptor)| descriptor.as_str()),
        Some("Lq/Sub$Inner;")
    );
    assert_eq!(
        fields
            .iter()
            .find(|(name, _)| name == "arr")
            .map(|(_, descriptor)| descriptor.as_str()),
        Some("[Lq/Sub$Inner;")
    );
    let imp = "import a.b.Missing; class Imp<T extends Missing<T>> { void m(T t) {} }\n";
    let Some(run) = compile_case(&[("Imp.java", imp)], true) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["Imp.class"]);
    assert_eq!(method(&methods, "m").1, "(LMissing;)V");
    let imp_pkg =
        "package p; import a.b.Missing; class Imp<T extends Missing<T>> { void m(T t) {} }\n";
    let Some(run) = compile_case(&[("Imp.java", imp_pkg)], true) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["p/Imp.class"]);
    assert_eq!(method(&methods, "m").1, "(LMissing;)V");
}

#[test]
fn parameterized_outer_and_inaccessible_bound_erasures_in_problem_stubs() {
    let outer = "class Outer<X> { class Inner {} }\nclass C<T extends Outer<String>.Inner> { T fld; void m(T t) {} T ret() { return null; } void bad() { int x = \"s\"; } }\n";
    let Some(run) = compile_case(&[("C.java", outer)], true) else {
        return;
    };
    assert!(!run.success);
    assert_eq!(
        class_signature(&run.classes["C.class"]).as_deref(),
        Some("<T:LOuter<Ljava/lang/String;>.Inner;>Ljava/lang/Object;")
    );
    let (fields, methods) = members(&run.classes["C.class"]);
    assert_eq!(method(&methods, "m").1, "(LOuter$Inner;)V");
    assert_eq!(method(&methods, "ret").1, "()LOuter$Inner;");
    assert_eq!(
        fields
            .iter()
            .find(|(name, _)| name == "fld")
            .map(|(_, descriptor)| descriptor.as_str()),
        Some("LOuter$Inner;")
    );
    let a = "package p; public class A { private static class Hidden {} }\n";
    let b = "package q; class B<T extends p.A.Hidden> { T fld; void m(T t) {} T ret() { return null; } void bad() { int x = \"s\"; } }\n";
    let Some(run) = compile_case(&[("A.java", a), ("B.java", b)], true) else {
        return;
    };
    assert!(!run.success);
    assert_eq!(
        class_signature(&run.classes["q/B.class"]).as_deref(),
        Some("<T:Lp/A$Hidden;>Ljava/lang/Object;")
    );
    let (fields, methods) = members(&run.classes["q/B.class"]);
    assert_eq!(method(&methods, "m").1, "(Lp/A$Hidden;)V");
    assert_eq!(method(&methods, "ret").1, "()Lp/A$Hidden;");
    assert_eq!(
        fields
            .iter()
            .find(|(name, _)| name == "fld")
            .map(|(_, descriptor)| descriptor.as_str()),
        Some("Lp/A$Hidden;")
    );
}

#[test]
fn inaccessible_member_type_erasures_in_problem_stubs() {
    let a = "package p; public class A { private static class Hidden {} public static Hidden get() { return null; } }\n";
    let b = "package q; class B { p.A.Hidden m() { return null; } }\n";
    let Some(run) = compile_case(&[("A.java", a), ("B.java", b)], true) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["q/B.class"]);
    let m = method(&methods, "m");
    assert_eq!(m.1, "()Lp/A$Hidden;");
    assert_eq!(
        m.3.as_deref(),
        Some("Unresolved compilation problem: \n\tThe type p.A.Hidden is not visible\n")
    );
}

#[test]
fn raw_bound_erasures_in_problem_stubs() {
    let sub = "package q; class Sub { static class Inner<X> {} }\n";
    let qm = "package q; class QM<T extends Sub.Inner> { T fld; T[] arr; void m(T t) {} T ret() { return null; } void bad() { int x = \"s\"; } }\n";
    let Some(run) = compile_case(&[("Sub.java", sub), ("QM.java", qm)], true) else {
        return;
    };
    assert!(!run.success);
    assert!(run.classes.contains_key("q/QM.class"));
    let (fields, methods) = members(&run.classes["q/QM.class"]);
    assert_eq!(method(&methods, "m").1, "(Lq/Sub$Inner;)V");
    assert_eq!(method(&methods, "ret").1, "()Lq/Sub$Inner;");
    assert_eq!(
        fields
            .iter()
            .find(|(name, _)| name == "fld")
            .map(|(_, descriptor)| descriptor.as_str()),
        Some("Lq/Sub$Inner;")
    );
    assert_eq!(
        fields
            .iter()
            .find(|(name, _)| name == "arr")
            .map(|(_, descriptor)| descriptor.as_str()),
        Some("[Lq/Sub$Inner;")
    );
    let missing_member = "package q; class QM<T extends Sub.Missing> { void m(T t) {} void bad() { int x = \"s\"; } }\n";
    let Some(run) = compile_case(&[("Sub.java", sub), ("QM.java", missing_member)], true) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["q/QM.class"]);
    assert_eq!(method(&methods, "m").1, "(Ljava/lang/Object;)V");
    let imp = "import a.b.Missing; class Imp<T extends Missing> { void m(T t) {} }\n";
    let Some(run) = compile_case(&[("Imp.java", imp)], true) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["Imp.class"]);
    assert_eq!(method(&methods, "m").1, "(LMissing;)V");
    let imp_pkg =
        "package p; import a.b.Missing; class Imp<T extends Missing> { void m(T t) {} }\n";
    let Some(run) = compile_case(&[("Imp.java", imp_pkg)], true) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["p/Imp.class"]);
    assert_eq!(method(&methods, "m").1, "(LMissing;)V");
    let qualified = "class Raw<T extends other.pkg.Missing> { void m(T t) {} }\n";
    let Some(run) = compile_case(&[("Raw.java", qualified)], true) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["Raw.class"]);
    assert_eq!(method(&methods, "m").1, "(Lother/pkg/Missing;)V");
    let simple = "class K3<E extends Unknown> { void m(E e) {} }\n";
    let Some(run) = compile_case(&[("K3.java", simple)], true) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["K3.class"]);
    assert_eq!(method(&methods, "m").1, "(LUnknown;)V");
}

#[test]
fn valid_class_is_unchanged_by_the_flag() {
    let source = "class T { int x; String s; void m(int a){} int f(){return 1;} }\n";
    let Some(with_flag) = compile_case(&[("T.java", source)], true) else {
        return;
    };
    let Some(without_flag) = compile_case(&[("T.java", source)], false) else {
        return;
    };
    assert!(with_flag.success && without_flag.success);
    assert_eq!(with_flag.classes, without_flag.classes);
    let (_, methods) = members(&with_flag.classes["T.class"]);
    assert!(methods.iter().all(|m| m.3.is_none()));
}

#[test]
fn missing_enclosing_instance_writes_a_problem_method() {
    let source = "class A {\n  class B {}\n  static void m() {\n    new B();\n  }\n  void ok() {\n    new B();\n  }\n}\n";
    let Some(run) = compile_case(&[("A.java", source)], true) else {
        return;
    };
    assert!(!run.success);
    assert_eq!(
        run.classes.keys().collect::<Vec<_>>(),
        ["A$B.class", "A.class"]
    );
    let (_, methods) = members(&run.classes["A.class"]);
    assert_eq!(method(&methods, "ok").3, None);
    assert_eq!(
        method(&methods, "m").3.as_deref(),
        Some(
            "Unresolved compilation problem: \n\tNo enclosing instance of type A is accessible. Must qualify the allocation with an enclosing instance of type A (e.g. x.new A() where x is an instance of A).\n"
        )
    );
}

#[test]
fn diamond_signature_members_are_dropped_from_problem_stubs() {
    let sub = "class Sub { static class Inner<X> {} }\n";
    let incorrect = "Incorrect number of arguments for type Sub.Inner<X>; it cannot be parameterized with arguments <>";
    let field_case = "class C { Sub.Inner<> f; int y; void ok() {} }\n";
    let Some(run) = compile_case(&[("Sub.java", sub), ("C.java", field_case)], true) else {
        return;
    };
    assert!(!run.success);
    assert_eq!(
        run.classes.keys().collect::<Vec<_>>(),
        ["C.class", "Sub$Inner.class", "Sub.class"]
    );
    let (fields, methods) = members(&run.classes["C.class"]);
    assert_eq!(fields, [("y".to_string(), "I".to_string())]);
    assert_eq!(
        method(&methods, "<init>").3.as_deref(),
        Some(format!("Unresolved compilation problem: \n\t{incorrect}\n").as_str())
    );
    assert_eq!(method(&methods, "ok").1, "()V");
    assert_eq!(method(&methods, "ok").3.as_deref(), Some(EMPTY_PROBLEM));

    let method_case = "class C { Sub.Inner<> m(Sub.Inner<> p) { return p; } void ok() {} }\n";
    let Some(run) = compile_case(&[("Sub.java", sub), ("C.java", method_case)], true) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["C.class"]);
    assert!(methods.iter().all(|m| m.0 != "m"), "{methods:?}");
    assert_eq!(method(&methods, "ok").1, "()V");

    let ctor_case = "class C { C(Sub.Inner<> p) {} }\n";
    let Some(run) = compile_case(&[("Sub.java", sub), ("C.java", ctor_case)], true) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["C.class"]);
    assert!(methods.is_empty(), "{methods:?}");

    let fused_case = "class C { java.util.List<Sub.Inner<>> f; int y; }\n";
    let Some(run) = compile_case(&[("Sub.java", sub), ("C.java", fused_case)], true) else {
        return;
    };
    assert!(!run.success);
    let (fields, _) = members(&run.classes["C.class"]);
    assert_eq!(fields, [("y".to_string(), "I".to_string())]);

    let iface_case = "interface C { Sub.Inner<> m(Sub.Inner<> p); }\n";
    let Some(run) = compile_case(&[("Sub.java", sub), ("C.java", iface_case)], true) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["C.class"]);
    assert!(methods.is_empty(), "{methods:?}");
}

fn exception_count(bytes: &[u8], name: &str) -> Option<usize> {
    let cf = ClassFile::parse(bytes).unwrap();
    let cp = &cf.constant_pool;
    let m = cf
        .methods
        .iter()
        .find(|m| m.name(cp).unwrap() == name)
        .unwrap();
    let raw = m.attribute(cp, "Exceptions")?;
    match raw.decode(cp).unwrap() {
        merapi_classfile::Attribute::Exceptions(table) => Some(table.len()),
        _ => None,
    }
}

#[test]
fn arity_signature_members_are_dropped_from_problem_stubs() {
    let Some(run) = compile_case(
        &[
            (
                "Sub.java",
                "class Sub { static class Inner<X> {} static class Plain {} }\nclass E1 extends Exception {}\nclass G<T> {}\n",
            ),
            (
                "C.java",
                "class C {\n  Sub.Inner<String,String> r() { return null; }\n  void p(int a, Sub.Inner<String,String> b, int c) {}\n  void t() throws E1, G<String,String> {}\n  void t2() throws G<String,String> {}\n  void t3() throws G<> {}\n  C(Sub.Plain<String> x) {}\n  C() {}\n  void ok() {}\n}\ninterface I { Sub.Inner<String,String> m(); }\n",
            ),
        ],
        true,
    ) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["C.class"]);
    let names: Vec<(&str, &str)> = methods
        .iter()
        .map(|m| (m.0.as_str(), m.1.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("t", "()V"),
            ("t2", "()V"),
            ("t3", "()V"),
            ("<init>", "()V"),
            ("ok", "()V")
        ]
    );
    let class = &run.classes["C.class"];
    assert_eq!(exception_count(class, "t"), Some(1));
    assert_eq!(exception_count(class, "t2"), Some(0));
    assert_eq!(exception_count(class, "t3"), Some(0));
    assert_eq!(exception_count(class, "ok"), None);
    let (_, methods) = members(&run.classes["I.class"]);
    assert!(methods.is_empty(), "{methods:?}");
}

#[test]
fn sealed_interface_without_members_gets_no_problem_clinit() {
    let Some(run) = compile_case(
        &[(
            "C.java",
            "sealed interface C permits D<> {}\nfinal class D<T> implements C {}\ninterface K extends Missing { int X = 1; }\n",
        )],
        true,
    ) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["C.class"]);
    assert!(methods.is_empty(), "{methods:?}");
    let (_, methods) = members(&run.classes["K.class"]);
    assert_eq!(method(&methods, "<clinit>").1, "()V");
}

fn raw_signature(
    attrs: merapi_classfile::Attributes<'_>,
    cp: &merapi_classfile::ConstantPool<'_>,
) -> Option<String> {
    attrs.iter().find_map(|a| match a.decode(cp).unwrap() {
        Attribute::Signature(i) => Some(cp.utf8(i).unwrap().to_str_lossy().into_owned()),
        _ => None,
    })
}

fn class_signature(bytes: &[u8]) -> Option<String> {
    let cf = ClassFile::parse(bytes).unwrap();
    raw_signature(cf.attributes, &cf.constant_pool)
}

fn method_signature(bytes: &[u8], name: &str) -> Option<String> {
    let cf = ClassFile::parse(bytes).unwrap();
    let cp = &cf.constant_pool;
    cf.methods
        .iter()
        .find(|m| m.name(cp).unwrap() == name)
        .and_then(|m| raw_signature(m.attributes, cp))
}

#[test]
fn diamond_intersection_bound_problem_stub_signature_like_ecj() {
    let sub = "class Sub { static class Inner<X> {} }\n";
    let class_case = "class C<T extends Sub.Inner<> & java.io.Serializable> { void m(T t) {} }\n";
    let Some(run) = compile_case(&[("Sub.java", sub), ("C.java", class_case)], true) else {
        return;
    };
    assert!(!run.success);
    let c = &run.classes["C.class"];
    assert_eq!(
        class_signature(c).as_deref(),
        Some("<T::Ljava/io/Serializable;>Ljava/lang/Object;")
    );
    let (_, methods) = members(c);
    assert_eq!(method(&methods, "m").1, "(Ljava/lang/Object;)V");
    let method_case = "class D { <T extends Sub.Inner<> & java.io.Serializable> void m(T t) {} }\n";
    let Some(run) = compile_case(&[("Sub.java", sub), ("D.java", method_case)], true) else {
        return;
    };
    assert!(!run.success);
    let d = &run.classes["D.class"];
    assert_eq!(
        method_signature(d, "m").as_deref(),
        Some("<T::Ljava/io/Serializable;>(TT;)V")
    );
    let (_, methods) = members(d);
    assert_eq!(method(&methods, "m").1, "(Ljava/lang/Object;)V");
}

#[test]
fn missing_intersection_bounds_keep_their_names_in_problem_stubs() {
    let Some(run) = compile_case(
        &[(
            "C.java",
            "class Sub { static class Inner<X> {} }\nclass C<T extends Sub.Inner<> & java.io.Serializable> { void m(T t) {} }\nclass D<T extends Missing & java.io.Serializable> { void m(T t) {} }\nclass E<T extends Missing & java.lang.Runnable & java.io.Serializable> { void m(T t) {} }\nclass F<T extends Sub.Missing & java.io.Serializable> { void m(T t) {} }\nclass H<T extends Missing.Inner & java.io.Serializable> { void m(T t) {} }\nclass I<T extends Missing<> & java.io.Serializable> { void m(T t) {} }\nclass G<T extends java.lang.Missing & java.io.Serializable> { void m(T t) {} }\nclass J<T extends java.lang.Missing.Inner & java.io.Serializable> { void m(T t) {} }\nclass K<T extends java.Missing & java.io.Serializable> { void m(T t) {} }\nclass L<T extends Sub.Missing> { void m(T t) {} }\nclass M<T extends java.lang.Missing> { void m(T t) {} }\nclass N<T extends Missing.Inner> { void m(T t) {} }\nclass O<T extends Missing<> > { void m(T t) {} }\nclass P { <T extends Missing<> & java.io.Serializable> void m(T t) {} }\n",
        )],
        true,
    ) else {
        return;
    };
    assert!(!run.success);
    assert_eq!(
        class_signature(&run.classes["C.class"]).as_deref(),
        Some("<T::Ljava/io/Serializable;>Ljava/lang/Object;")
    );
    assert_eq!(
        class_signature(&run.classes["D.class"]).as_deref(),
        Some("<T:LMissing;:Ljava/io/Serializable;>Ljava/lang/Object;")
    );
    assert_eq!(
        class_signature(&run.classes["E.class"]).as_deref(),
        Some("<T:LMissing;:Ljava/lang/Runnable;:Ljava/io/Serializable;>Ljava/lang/Object;")
    );
    assert_eq!(
        class_signature(&run.classes["F.class"]).as_deref(),
        Some("<T::Ljava/io/Serializable;>Ljava/lang/Object;")
    );
    assert_eq!(
        class_signature(&run.classes["G.class"]).as_deref(),
        Some("<T:Ljava/lang/Missing;:Ljava/io/Serializable;>Ljava/lang/Object;")
    );
    assert_eq!(
        class_signature(&run.classes["H.class"]).as_deref(),
        Some("<T:LMissing/Inner;:Ljava/io/Serializable;>Ljava/lang/Object;")
    );
    assert_eq!(
        class_signature(&run.classes["I.class"]).as_deref(),
        Some("<T:LMissing<>;:Ljava/io/Serializable;>Ljava/lang/Object;")
    );
    assert_eq!(
        class_signature(&run.classes["J.class"]).as_deref(),
        Some("<T:Ljava/lang/Missing/Inner;:Ljava/io/Serializable;>Ljava/lang/Object;")
    );
    assert_eq!(
        class_signature(&run.classes["K.class"]).as_deref(),
        Some("<T:Ljava/Missing;:Ljava/io/Serializable;>Ljava/lang/Object;")
    );
    assert_eq!(
        class_signature(&run.classes["L.class"]).as_deref(),
        Some("<T:Ljava/lang/Object;>Ljava/lang/Object;")
    );
    assert_eq!(
        class_signature(&run.classes["M.class"]).as_deref(),
        Some("<T:Ljava/lang/Missing;>Ljava/lang/Object;")
    );
    assert_eq!(
        class_signature(&run.classes["N.class"]).as_deref(),
        Some("<T:LMissing/Inner;>Ljava/lang/Object;")
    );
    assert_eq!(
        class_signature(&run.classes["O.class"]).as_deref(),
        Some("<T:LMissing<>;>Ljava/lang/Object;")
    );
    for (class, descriptor) in [
        ("F.class", "(Ljava/lang/Object;)V"),
        ("G.class", "(Ljava/lang/Missing;)V"),
        ("H.class", "(LMissing/Inner;)V"),
        ("I.class", "(LMissing;)V"),
        ("J.class", "(Ljava/lang/Missing/Inner;)V"),
        ("K.class", "(Ljava/Missing;)V"),
        ("L.class", "(Ljava/lang/Object;)V"),
        ("M.class", "(Ljava/lang/Missing;)V"),
        ("N.class", "(LMissing/Inner;)V"),
        ("O.class", "(LMissing;)V"),
    ] {
        let (_, methods) = members(&run.classes[class]);
        assert_eq!(method(&methods, "m").1, descriptor, "{class}");
    }
    assert_eq!(
        method_signature(&run.classes["P.class"], "m").as_deref(),
        Some("<T:LMissing<>;:Ljava/io/Serializable;>(TT;)V")
    );
    let (_, methods) = members(&run.classes["P.class"]);
    assert_eq!(method(&methods, "m").1, "(LMissing;)V");
}

#[test]
fn explicit_argument_missing_bounds_keep_ecj_signatures_in_problem_stubs() {
    let Some(run) = compile_case(
        &[(
            "C.java",
            "class Sub { static class Inner<X> {} }\nclass A<T extends Sub.Inner<Missing> & java.io.Serializable> { void m(T t) {} }\nclass B<T extends Missing<String> & java.io.Serializable> { void m(T t) {} }\nclass C<T extends java.util.List<Missing> & java.io.Serializable> { void m(T t) {} }\nclass D<T extends Missing<String>> { void m(T t) {} }\nclass E<T extends Missing<String,String>> { void m(T t) {} }\nclass F<T extends java.util.List<Missing>> { void m(T t) {} }\nclass G<T extends Sub.Inner<Sub.Missing>> { void m(T t) {} }\nclass H<T extends Missing<Sub.Missing>> { void m(T t) {} }\nclass I<T extends Missing<int[]>> { void m(T t) {} }\nclass J { <T extends Sub.Inner<Missing> & java.io.Serializable> void m(T t) {} }\nclass K<T extends Sub.Inner<Unknown>> { void m(T t) {} }\nclass L<T extends Missing<?>> { void m(T t) {} }\n",
        )],
        true,
    ) else {
        return;
    };
    assert!(!run.success);
    for (class, signature, descriptor) in [
        (
            "A.class",
            "<T:LSub$Inner<LMissing;>;:Ljava/io/Serializable;>Ljava/lang/Object;",
            "(LSub$Inner;)V",
        ),
        (
            "B.class",
            "<T:LMissing<Ljava/lang/String;>;:Ljava/io/Serializable;>Ljava/lang/Object;",
            "(LMissing;)V",
        ),
        (
            "C.class",
            "<T::Ljava/util/List<LMissing;>;:Ljava/io/Serializable;>Ljava/lang/Object;",
            "(Ljava/util/List;)V",
        ),
        (
            "D.class",
            "<T:LMissing<Ljava/lang/String;>;>Ljava/lang/Object;",
            "(LMissing;)V",
        ),
        (
            "E.class",
            "<T:LMissing<Ljava/lang/String;Ljava/lang/String;>;>Ljava/lang/Object;",
            "(LMissing;)V",
        ),
        (
            "F.class",
            "<T::Ljava/util/List<LMissing;>;>Ljava/lang/Object;",
            "(Ljava/util/List;)V",
        ),
        (
            "G.class",
            "<T:Ljava/lang/Object;>Ljava/lang/Object;",
            "(Ljava/lang/Object;)V",
        ),
        (
            "H.class",
            "<T:Ljava/lang/Object;>Ljava/lang/Object;",
            "(Ljava/lang/Object;)V",
        ),
        (
            "I.class",
            "<T:LMissing<[I>;>Ljava/lang/Object;",
            "(LMissing;)V",
        ),
        (
            "K.class",
            "<T:LSub$Inner<LUnknown;>;>Ljava/lang/Object;",
            "(LSub$Inner;)V",
        ),
        (
            "L.class",
            "<T:LMissing<*>;>Ljava/lang/Object;",
            "(LMissing;)V",
        ),
    ] {
        assert_eq!(
            class_signature(&run.classes[class]).as_deref(),
            Some(signature),
            "{class}"
        );
        let (_, methods) = members(&run.classes[class]);
        assert_eq!(method(&methods, "m").1, descriptor, "{class}");
    }
    assert_eq!(
        method_signature(&run.classes["J.class"], "m").as_deref(),
        Some("<T:LSub$Inner<LMissing;>;:Ljava/io/Serializable;>(TT;)V")
    );
    let (_, methods) = members(&run.classes["J.class"]);
    assert_eq!(method(&methods, "m").1, "(LSub$Inner;)V");
    let Some(run) = compile_case(
        &[(
            "C.java",
            "class G<T extends Missing<Sub.Missing>> { void m(T t) {} }\n",
        )],
        true,
    ) else {
        return;
    };
    assert_eq!(
        class_signature(&run.classes["G.class"]).as_deref(),
        Some("<T:LMissing<LSub/Missing;>;>Ljava/lang/Object;")
    );
    let (_, methods) = members(&run.classes["G.class"]);
    assert_eq!(method(&methods, "m").1, "(LMissing;)V");
}

#[test]
fn bound_stub_arrays_visibility_and_arity_match_ecj() {
    let array =
        "class K<T extends Unknown[]> { void m(T t) {} T[] a; T fld; T ret() { return null; } }\n";
    let Some(run) = compile_case(&[("K.java", array)], true) else {
        return;
    };
    assert!(!run.success);
    let (fields, methods) = members(&run.classes["K.class"]);
    assert_eq!(method(&methods, "m").1, "(Ljava/lang/Object;)V");
    assert_eq!(method(&methods, "ret").1, "()Ljava/lang/Object;");
    assert_eq!(
        fields
            .iter()
            .find(|(name, _)| name == "a")
            .map(|(_, descriptor)| descriptor.as_str()),
        Some("[Ljava/lang/Object;")
    );
    assert_eq!(
        fields
            .iter()
            .find(|(name, _)| name == "fld")
            .map(|(_, descriptor)| descriptor.as_str()),
        Some("Ljava/lang/Object;")
    );
    let sub = "package q; class Sub { static class Inner<X> {} }\n";
    let member_array = "package q; class QM<T extends Sub.Inner[]> { void m(T t) {} T[] a; T[] ret() { return null; } void bad() { int x = \"s\"; } }\n";
    let Some(run) = compile_case(&[("Sub.java", sub), ("QM.java", member_array)], true) else {
        return;
    };
    assert!(!run.success);
    let (fields, methods) = members(&run.classes["q/QM.class"]);
    assert_eq!(method(&methods, "m").1, "(Ljava/lang/Object;)V");
    assert_eq!(method(&methods, "ret").1, "()[Ljava/lang/Object;");
    assert_eq!(
        fields
            .iter()
            .find(|(name, _)| name == "a")
            .map(|(_, descriptor)| descriptor.as_str()),
        Some("[Ljava/lang/Object;")
    );
    let missing = "package p; interface Missing<X> {}\n";
    let explicit = "import p.Missing; class Imp<T extends Missing> { void m(T t) {} void bad() { int x = \"s\"; } }\n";
    let Some(run) = compile_case(&[("Missing.java", missing), ("Imp.java", explicit)], true) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["Imp.class"]);
    assert_eq!(method(&methods, "m").1, "(LMissing;)V");
    let explicit_param = "import p.Missing; class Imp<T extends Missing<T>> { void m(T t) {} void bad() { int x = \"s\"; } }\n";
    let Some(run) = compile_case(
        &[("Missing.java", missing), ("Imp.java", explicit_param)],
        true,
    ) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["Imp.class"]);
    assert_eq!(method(&methods, "m").1, "(LMissing;)V");
    let ondemand_raw = "import p.*; class Imp<T extends Missing> { void m(T t) {} void bad() { int x = \"s\"; } }\n";
    let Some(run) = compile_case(
        &[("Missing.java", missing), ("Imp.java", ondemand_raw)],
        true,
    ) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["Imp.class"]);
    assert_eq!(method(&methods, "m").1, "(Lp/Missing;)V");
    let ondemand_param = "import p.*; class Imp<T extends Missing<T>> { void m(T t) {} void bad() { int x = \"s\"; } }\n";
    let Some(run) = compile_case(
        &[("Missing.java", missing), ("Imp.java", ondemand_param)],
        true,
    ) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["Imp.class"]);
    assert_eq!(method(&methods, "m").1, "(Lp/Missing;)V");
    let nongeneric = "package p; public interface Missing {}\n";
    let ondemand_bad_arity = "import p.*; class Imp<T extends Missing<String>> { void m(T t) {} void bad() { int x = \"s\"; } }\n";
    let Some(run) = compile_case(
        &[
            ("Missing.java", nongeneric),
            ("Imp.java", ondemand_bad_arity),
        ],
        true,
    ) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["Imp.class"]);
    assert_eq!(method(&methods, "m").1, "(Ljava/lang/Object;)V");
    let same_pkg = "package p; interface Missing<X> {}\n";
    let broken_import =
        "package p; import a.b.Missing; class Imp<T extends Missing<T>> { void m(T t) {} }\n";
    let Some(run) = compile_case(
        &[("Missing.java", same_pkg), ("Imp.java", broken_import)],
        true,
    ) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["p/Imp.class"]);
    assert_eq!(method(&methods, "m").1, "(Lp/Missing;)V");
    let qualified_invisible =
        "class Imp<T extends p.Missing> { void m(T t) {} void bad() { int x = \"s\"; } }\n";
    let Some(run) = compile_case(
        &[("Missing.java", missing), ("Imp.java", qualified_invisible)],
        true,
    ) else {
        return;
    };
    assert!(!run.success);
    let (_, methods) = members(&run.classes["Imp.class"]);
    assert_eq!(method(&methods, "m").1, "(Lp/Missing;)V");
}

#[test]
fn inaccessible_member_type_fields_stay_in_problem_stubs() {
    let a = "package p; public class A { private static class Hidden {} }\n";
    let b = "package q; class B { p.A.Hidden f; int y; p.A.Hidden[] arr; void ok() {} }\n";
    let Some(run) = compile_case(&[("A.java", a), ("B.java", b)], true) else {
        return;
    };
    assert!(!run.success);
    let (fields, methods) = members(&run.classes["q/B.class"]);
    assert_eq!(
        fields,
        [
            ("f".to_string(), "Lp/A$Hidden;".to_string()),
            ("y".to_string(), "I".to_string()),
            ("arr".to_string(), "[Lp/A$Hidden;".to_string()),
        ]
    );
    assert_eq!(
        method(&methods, "<init>").3.as_deref(),
        Some(
            "Unresolved compilation problems: \n\tThe type p.A.Hidden is not visible\n\tThe type p.A.Hidden is not visible\n"
        )
    );
    assert_eq!(method(&methods, "ok").3.as_deref(), Some(EMPTY_PROBLEM));
}

#[test]
fn catch_parameterized_and_type_variable_errors_write_problem_methods() {
    let source = "import java.util.List;\nclass T {\n    <T extends Exception> void a(List<String> l) {\n        try {} catch (T e) { l.size(); }\n    }\n    void b() {\n        try {} catch (List<String> e) { e.size(); }\n    }\n    void bad() { int x = \"s\"; }\n}\n";
    let Some(run) = compile_case(&[("T.java", source)], true) else {
        return;
    };
    assert!(!run.success);
    assert_eq!(run.classes.keys().collect::<Vec<_>>(), ["T.class"]);
    let (_, methods) = members(&run.classes["T.class"]);
    assert_eq!(
        method(&methods, "a").3.as_deref(),
        Some(
            "Unresolved compilation problem: \n\tCannot use the type parameter T in a catch block\n"
        )
    );
    assert_eq!(
        method(&methods, "b").3.as_deref(),
        Some(
            "Unresolved compilation problems: \n\tNo exception of type List<String> can be thrown; an exception type must be a subclass of Throwable\n\tCannot use the parameterized type List<String> either in catch block or throws clause\n"
        )
    );
    assert_eq!(
        method(&methods, "bad").3.as_deref(),
        Some(
            "Unresolved compilation problem: \n\tType mismatch: cannot convert from String to int\n"
        )
    );
}

#[test]
fn stuck_arguments_delay_ready_lambdas_like_ecj() {
    let Some(run) = compile_case(
        &[(
            "Test.java",
            r#"import java.util.List;
import java.util.function.Function;
import java.util.function.Supplier;

class Test {
    static native <A> A two(A a, A b);

    static native <A> A get(Supplier<? extends A> a, A b);

    static native <A> A same(Supplier<A> a, Supplier<A> b);

    static native <A, B> B apply(A a, Function<A, B> f, Supplier<? extends B> d);

    static void test(int n, Integer x, List<? extends Number> numbers, List<String> a, List<Integer> b) {
        Object first = two(apply(2L, v -> numbers, () -> x), "s");
        Object second = get(() -> { if (n > 1) return a; return same(() -> b, () -> b); }, two(apply(2L, v -> numbers, () -> x), new Object()));
        Object third = two("s", get(() -> apply(1, v -> "s", () -> 2), null));
    }
}
"#,
        )],
        false,
    ) else {
        return;
    };
    assert!(run.success, "{}", run.text);
}

#[test]
fn errors_in_dead_code_keep_the_classes_like_ecj() {
    let source = r#"class A {
  static final boolean D = false;
  class In { }
  static Object a() { if (D) { new In(); } return "a"; }
  static Object b() { if (true) return "b"; return new In(); }
  static Object c() { if (D) { Runnable r = () -> new In(); r.run(); } return "c"; }
  static Object d() { if (D) { class Lo extends In { } new Lo(); } return "d"; }
  static Object e() { if (D) { new In() { }; } return "e"; }
  static Object f() { if (D) { java.util.function.Supplier<Object> s = In::new; } return "f"; }
  static Object g() { return D ? new In() : "g"; }
  static Object h() { Runnable r = () -> { if (D) { new Object() { Object z = new In(); }; } }; r.run(); return "h"; }
  static Object i() { return D && new In() != null ? "x" : "i"; }
  public static void main(String[] s) {
    System.out.print("" + a() + b() + c() + d() + e() + f() + g() + h() + i());
  }
}
"#;
    for extra in [&[][..], &["-nowarn"], &["-proceedOnError"]] {
        let Some(run) = compile_case_args(&[("A.java", source)], extra) else {
            return;
        };
        assert!(run.success, "{extra:?} {}", run.text);
        let names: Vec<&String> = run.classes.keys().collect();
        assert_eq!(names, ["A$In.class", "A.class"], "{extra:?} {}", run.text);
        assert_eq!(output_of(&run, "A"), "abcdefghi");
    }
}

#[test]
fn final_variables_stay_checked_in_dead_code_like_ecj() {
    let source = r#"class A {
  static final boolean D = false;
  static final int F = 1;
  static void a() { final int x = 1; if (D) { x = 2; } }
  static void b() { if (true) return; F = 2; }
}
"#;
    let Some(run) = compile_case_args(&[("A.java", source)], &[]) else {
        return;
    };
    assert!(!run.success, "{}", run.text);
    assert!(run.classes.is_empty());
    for message in [
        "The final local variable x cannot be assigned",
        "The final field A.F cannot be assigned",
    ] {
        assert!(run.text.contains(message), "{}", run.text);
    }
}

fn output_of(run: &Run, class: &str) -> String {
    let work = tempfile::tempdir().unwrap();
    for (name, bytes) in &run.classes {
        std::fs::write(work.path().join(name), bytes).unwrap();
    }
    let jdk = jdk::latest().unwrap();
    let output = Command::new(jdk.home.join("bin").join("java"))
        .arg("-cp")
        .arg(work.path())
        .arg(class)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn long_string_constants_are_split_like_ecj() {
    let source = r##"class A {
  static final String A = "@";
  static final String E = "#";
  static String a() { return A + A; }
  public static void main(String[] s) {
    String e = E + E + "z";
    System.out.print(a().length() + " " + a().hashCode() + " " + (a() == a()) + " " + e.length() + " " + e.hashCode());
  }
}
"##
    .replace('@', &"a".repeat(40_000))
    .replace('#', &"\\u20ac\\ud83d\\ude00".repeat(7_000));
    let Some(run) = compile_case_args(&[("A.java", &source)], &["-nowarn"]) else {
        return;
    };
    assert!(run.success, "{}", run.text);
    assert_eq!(output_of(&run, "A"), "80000 812091392 true 42001 390222202");
    let source = source.replace(
        "static String a()",
        "static final String F = A + A; static String a()",
    );
    let Some(run) = compile_case_args(&[("A.java", &source)], &["-nowarn"]) else {
        return;
    };
    assert!(!run.success);
    assert!(run.classes.is_empty());
}
