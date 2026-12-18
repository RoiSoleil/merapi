mod common;

use std::sync::Arc;

use merapi_model::{CapturedType, InferVar, Type, Wildcard};
use merapi_types::Warner;

use common::env;

#[test]
fn subtyping_matrix_collections() {
    let Some(e) = env() else { return };
    let cases: &[(&str, &str, bool)] = &[
        ("ArrayList<String>", "List<String>", true),
        ("ArrayList<String>", "Collection<String>", true),
        ("ArrayList<String>", "Iterable<String>", true),
        ("ArrayList<String>", "List<Object>", false),
        ("ArrayList<String>", "List<? extends Object>", true),
        ("ArrayList<String>", "List<? extends CharSequence>", true),
        ("ArrayList<String>", "List<? super String>", true),
        ("ArrayList<Object>", "List<? super String>", true),
        ("ArrayList<CharSequence>", "List<? super String>", true),
        ("ArrayList<Integer>", "List<? super String>", false),
        ("List<String>", "ArrayList<String>", false),
        ("List<?>", "Collection<?>", true),
        (
            "List<? extends Number>",
            "Collection<? extends Number>",
            true,
        ),
        (
            "List<? extends Number>",
            "Collection<? extends Integer>",
            false,
        ),
        (
            "List<? extends Integer>",
            "Collection<? extends Number>",
            true,
        ),
        ("List<? super Number>", "Collection<? super Integer>", true),
        ("List<? super Integer>", "Collection<? super Number>", false),
        ("List<? extends Number>", "Iterable<?>", true),
        ("List<? extends Number>", "Iterable<? extends Object>", true),
        ("List<?>", "List<? extends Object>", true),
        ("List<? extends Object>", "List<?>", true),
        ("List", "List<String>", false),
        ("ArrayList", "List", true),
        ("List<String>", "List", true),
        (
            "List<List<String>>",
            "List<? extends List<? extends CharSequence>>",
            true,
        ),
        (
            "List<List<String>>",
            "List<List<? extends CharSequence>>",
            false,
        ),
        (
            "Map<String,Integer>",
            "Map<? extends CharSequence,? extends Number>",
            true,
        ),
        ("HashMap<String,Integer>", "Map<String,Integer>", true),
        ("String[]", "Object[]", true),
        ("String[]", "CharSequence[]", true),
        ("int[]", "Object", true),
        ("int[]", "Cloneable", true),
        ("int[]", "java.io.Serializable", true),
        ("int[]", "long[]", false),
        ("Integer[][]", "Number[][]", true),
        ("Integer[][]", "Object[]", true),
        ("EnumSet<?>[]", "EnumSet<? extends Enum<?>>[]", true),
        ("Enum<?>[]", "Enum<? extends Enum<?>>[]", true),
        ("Class<?>[]", "Class<? extends Object>[]", true),
        ("List<?>[]", "List<? extends Number>[]", false),
        ("null", "String", true),
        ("null", "int[]", true),
        ("int", "long", true),
        ("long", "int", false),
        ("byte", "char", false),
        ("char", "int", true),
        ("short", "char", false),
        ("Integer", "Comparable<Integer>", true),
        ("Integer", "Comparable<? super Integer>", true),
        ("Integer", "Comparable<? extends Number>", true),
        ("Integer", "Comparable<Number>", false),
        ("String", "Comparable<? super String>", true),
        (
            "java.time.LocalDate",
            "Comparable<? super java.time.chrono.ChronoLocalDate>",
            true,
        ),
        (
            "java.time.LocalDate",
            "Comparable<java.time.LocalDate>",
            false,
        ),
        ("Object & Comparable<String>", "Comparable<String>", true),
        ("String", "CharSequence & Comparable<String>", true),
        ("Integer", "CharSequence & Comparable<String>", false),
    ];
    let mut failures = Vec::new();
    for (t, s, expected) in cases {
        let got = e.types.is_subtype(&e.ty(t), &e.ty(s));
        if got != *expected {
            failures.push(format!("{t} <: {s}: expected {expected}, got {got}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn type_variables_and_bounds() {
    let Some(e) = env() else { return };
    let max = e.method(
        "java.util.Collections",
        "max",
        "(Ljava/util/Collection;)Ljava/lang/Object;",
    );
    let t = e.method_tvar(max, "T");
    let tv = Type::TypeVar(t);
    assert!(e.types.is_subtype(&tv, &e.ty("Object")));
    assert!(
        e.types
            .is_subtype(&tv, &e.ty_with("Comparable<? super T>", &[("T", t)]))
    );
    assert!(!e.types.is_subtype(&tv, &e.ty("Comparable<String>")));
    assert_eq!(e.show(&e.types.erasure(&tv)), "java.lang.Object");
    let en = e.tvar("java.lang.Enum", "E");
    assert_eq!(
        e.show(&e.types.erasure(&Type::TypeVar(en))),
        "java.lang.Enum"
    );
    assert_eq!(
        e.show(&e.types.upper_bound(&Type::TypeVar(en))),
        "java.lang.Enum<E>"
    );
    let upper = e.types.upper_bound(&tv);
    assert_eq!(
        e.show(&upper),
        "java.lang.Object&java.lang.Comparable<? super T>"
    );
}

#[test]
fn as_super_and_member_type() {
    let Some(e) = env() else { return };
    let cases: &[(&str, &str, &str)] = &[
        (
            "ArrayList<String>",
            "java.util.Collection",
            "java.util.Collection<java.lang.String>",
        ),
        (
            "ArrayList<String>",
            "java.lang.Iterable",
            "java.lang.Iterable<java.lang.String>",
        ),
        (
            "HashMap<String,Integer>",
            "java.util.Map",
            "java.util.Map<java.lang.String,java.lang.Integer>",
        ),
        ("ArrayList", "java.util.List", "java.util.List"),
        (
            "Integer",
            "java.lang.Comparable",
            "java.lang.Comparable<java.lang.Integer>",
        ),
        (
            "java.time.LocalDate",
            "java.lang.Comparable",
            "java.lang.Comparable<java.time.chrono.ChronoLocalDate>",
        ),
        ("String[]", "java.lang.Cloneable", "java.lang.Cloneable"),
        (
            "java.util.concurrent.ConcurrentHashMap.KeySetView<String,Integer>",
            "java.util.Set",
            "java.util.Set<java.lang.String>",
        ),
        (
            "java.util.stream.IntStream",
            "java.util.stream.BaseStream",
            "java.util.stream.BaseStream<java.lang.Integer,java.util.stream.IntStream>",
        ),
    ];
    for (t, sym, expected) in cases {
        let got = e.types.as_super(&e.ty(t), e.class(sym)).map(|t| e.show(&t));
        assert_eq!(got.as_deref(), Some(*expected), "asSuper({t}, {sym})");
    }
    assert!(
        e.types
            .as_super(&e.ty("String"), e.class("java.util.List"))
            .is_none()
    );

    let get = e.method("java.util.List", "get", "(I)Ljava/lang/Object;");
    let mt = e.types.method_type(&e.ty("ArrayList<String>"), get);
    assert_eq!(e.types.display_method_type(&mt), "(int)java.lang.String");
    let mt = e.types.method_type(&e.ty("ArrayList"), get);
    assert_eq!(e.types.display_method_type(&mt), "(int)java.lang.Object");
    let map = e.method("java.util.stream.Stream", "map", "");
    let mt = e.types.method_type(&e.ty("Stream<String>"), map);
    assert_eq!(
        e.types.display_method_type(&mt),
        "<R>(java.util.function.Function<? super java.lang.String,? extends R>)java.util.stream.Stream<R>"
    );
    let entry_get = e.method("java.util.Map$Entry", "getKey", "");
    let mt = e
        .types
        .method_type(&e.ty("Map.Entry<String,Integer>"), entry_get);
    assert_eq!(e.show(&mt.ret), "java.lang.String");
    let to_array = e.method(
        "java.util.Collection",
        "toArray",
        "([Ljava/lang/Object;)[Ljava/lang/Object;",
    );
    let mt = e.types.method_type(&e.ty("List<String>"), to_array);
    assert_eq!(e.types.display_method_type(&mt), "<T>(T[])T[]");
    let then = e.method(
        "java.util.Comparator",
        "thenComparing",
        "(Ljava/util/function/Function;)Ljava/util/Comparator;",
    );
    let mt = e.types.method_type(&e.ty("Comparator<String>"), then);
    assert_eq!(
        e.types.display_method_type(&mt),
        "<U>(java.util.function.Function<? super java.lang.String,? extends U>)java.util.Comparator<java.lang.String>"
    );
    assert_eq!(
        e.show(&e.types.tvar_upper_in(&mt, 0)),
        "java.lang.Comparable<? super U>"
    );
}

#[test]
fn capture_conversion() {
    let Some(e) = env() else { return };
    let c = e.types.capture(&e.ty("List<? extends Number>"));
    let Type::Class(ct) = &c else { panic!() };
    let Type::Captured(cap) = &ct.args[0] else {
        panic!("not captured: {}", e.show(&c))
    };
    assert_eq!(e.show(cap.upper()), "java.lang.Number");
    assert!(matches!(cap.lower, Type::Null));
    assert!(e.types.is_subtype(&c, &e.ty("List<? extends Number>")));
    assert!(e.types.is_subtype(&ct.args[0], &e.ty("Number")));
    assert!(!e.types.is_subtype(&e.ty("Number"), &ct.args[0]));

    let c = e.types.capture(&e.ty("List<? super Integer>"));
    let Type::Class(ct) = &c else { panic!() };
    let Type::Captured(cap) = &ct.args[0] else {
        panic!()
    };
    assert_eq!(e.show(cap.upper()), "java.lang.Object");
    assert_eq!(e.show(&cap.lower), "java.lang.Integer");
    assert!(e.types.is_subtype(&e.ty("Integer"), &ct.args[0]));

    let c = e.types.capture(&e.ty("Enum<?>"));
    let Type::Class(ct) = &c else { panic!() };
    let Type::Captured(cap) = &ct.args[0] else {
        panic!()
    };
    let Type::Class(up) = cap.upper() else {
        panic!()
    };
    assert_eq!(up.class, e.class("java.lang.Enum"));
    assert_eq!(up.args[0], ct.args[0]);

    let c = e.types.capture(&e.ty("Comparable<? extends Number>"));
    let Type::Class(ct) = &c else { panic!() };
    let Type::Captured(cap) = &ct.args[0] else {
        panic!()
    };
    assert_eq!(e.show(cap.upper()), "java.lang.Number");

    let s = e.ty("List<String>");
    assert_eq!(e.types.capture(&s), s);
    let c1 = e.types.capture(&e.ty("List<?>"));
    let c2 = e.types.capture(&e.ty("List<?>"));
    assert!(!e.types.is_same_type(&c1, &c2));
    assert!(e.types.is_same_type(&c1, &c1));
}

#[test]
fn lub_and_glb() {
    let Some(e) = env() else { return };
    let cases: &[(&[&str], &str)] = &[
        (
            &["Integer", "String"],
            "java.lang.Object&java.io.Serializable&java.lang.Comparable<? extends java.lang.Object&java.io.Serializable&java.lang.Comparable<?>&java.lang.constant.Constable&java.lang.constant.ConstantDesc>&java.lang.constant.Constable&java.lang.constant.ConstantDesc",
        ),
        (
            &["Integer", "Long"],
            "java.lang.Number&java.lang.Comparable<? extends java.lang.Number&java.lang.Comparable<?>&java.lang.constant.Constable&java.lang.constant.ConstantDesc>&java.lang.constant.Constable&java.lang.constant.ConstantDesc",
        ),
        (&["Integer", "Integer"], "java.lang.Integer"),
        (
            &["ArrayList<String>", "LinkedList<String>"],
            "java.util.AbstractList<java.lang.String>&java.io.Serializable&java.lang.Cloneable",
        ),
        (
            &["ArrayList<String>", "HashSet<String>"],
            "java.util.AbstractCollection<java.lang.String>&java.io.Serializable&java.lang.Cloneable",
        ),
        (
            &["List<String>", "Set<String>"],
            "java.util.Collection<java.lang.String>",
        ),
        (
            &["List<String>", "List<Integer>"],
            "java.util.List<? extends java.lang.Object&java.io.Serializable&java.lang.Comparable<? extends java.lang.Object&java.io.Serializable&java.lang.Comparable<?>&java.lang.constant.Constable&java.lang.constant.ConstantDesc>&java.lang.constant.Constable&java.lang.constant.ConstantDesc>",
        ),
        (
            &["String[]", "Integer[]"],
            "java.lang.Object&java.io.Serializable&java.lang.Comparable<? extends java.lang.Object&java.io.Serializable&java.lang.Comparable<?>&java.lang.constant.Constable&java.lang.constant.ConstantDesc>&java.lang.constant.Constable&java.lang.constant.ConstantDesc[]",
        ),
        (
            &["int[]", "long[]"],
            "java.lang.Object&java.io.Serializable&java.lang.Cloneable",
        ),
        (&["int[]", "String"], "java.io.Serializable"),
        (&["null", "String"], "java.lang.String"),
    ];
    let mut failures = Vec::new();
    for (ts, expected) in cases {
        let ts: Vec<Type> = ts.iter().map(|t| e.ty(t)).collect();
        let got = e.show(&e.types.lub(&ts));
        if got != *expected {
            failures.push(format!(
                "lub({}):\n  expected {expected}\n  got      {got}",
                e.types.display_list(&ts)
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(
        e.show(&e.types.glb(&e.ty("Integer"), &e.ty("Number"))),
        "java.lang.Integer"
    );
    assert_eq!(
        e.show(
            &e.types
                .glb(&e.ty("Comparable<String>"), &e.ty("CharSequence"))
        ),
        "java.lang.Object&java.lang.CharSequence&java.lang.Comparable<java.lang.String>"
    );
    assert!(matches!(
        e.types.glb(&e.ty("Integer"), &e.ty("String")),
        Type::Error
    ));
    assert_eq!(
        e.show(&e.types.glb(&e.ty("Number"), &e.ty("java.io.Serializable"))),
        "java.lang.Number"
    );
}

#[test]
fn boxing_and_conversions() {
    let Some(e) = env() else { return };
    let mut w = Warner::new();
    assert!(
        e.types
            .is_convertible(&e.ty("int"), &e.ty("Integer"), &mut w)
    );
    assert!(
        e.types
            .is_convertible(&e.ty("int"), &e.ty("Object"), &mut w)
    );
    assert!(
        e.types
            .is_convertible(&e.ty("int"), &e.ty("Number"), &mut w)
    );
    assert!(!e.types.is_convertible(&e.ty("int"), &e.ty("Long"), &mut w));
    assert!(
        e.types
            .is_convertible(&e.ty("Integer"), &e.ty("long"), &mut w)
    );
    assert!(!e.types.is_convertible(&e.ty("Long"), &e.ty("int"), &mut w));
    assert!(
        e.types
            .is_assignable(&e.ty("int"), &e.ty("byte"), Some(12), &mut w)
    );
    assert!(
        !e.types
            .is_assignable(&e.ty("int"), &e.ty("byte"), Some(1200), &mut w)
    );
    assert!(
        e.types
            .is_assignable(&e.ty("int"), &e.ty("Character"), Some(65), &mut w)
    );
    assert!(
        !e.types
            .is_assignable(&e.ty("int"), &e.ty("Long"), Some(1), &mut w)
    );
    assert_eq!(
        e.types.unboxed_type(&e.ty("Integer")),
        Some(merapi_model::PrimitiveType::Int)
    );
    assert_eq!(e.types.unboxed_type(&e.ty("String")), None);
    assert!(!w.has_unchecked());
}

#[test]
fn unchecked_conversion() {
    let Some(e) = env() else { return };
    let mut w = Warner::new();
    assert!(
        e.types
            .is_subtype_unchecked(&e.ty("ArrayList"), &e.ty("List<String>"), &mut w)
    );
    assert!(w.has_non_silent_unchecked());
    let mut w = Warner::new();
    assert!(
        e.types
            .is_subtype_unchecked(&e.ty("ArrayList"), &e.ty("List<?>"), &mut w)
    );
    assert!(!w.has_non_silent_unchecked());
    assert!(w.has_unchecked());
    let mut w = Warner::new();
    assert!(
        e.types
            .is_subtype_unchecked(&e.ty("List[]"), &e.ty("List<String>[]"), &mut w)
    );
    assert!(w.has_non_silent_unchecked());
    let mut w = Warner::new();
    assert!(e.types.is_subtype_unchecked(
        &e.ty("Comparable"),
        &e.ty("Comparable<? super Comparable>"),
        &mut w
    ));
    assert!(w.has_non_silent_unchecked());
    assert!(e.types.is_checked(&e.ty("java.io.IOException")));
    assert!(e.types.is_checked(&e.ty("Throwable")));
    assert!(!e.types.is_checked(&e.ty("IllegalStateException")));
    assert!(!e.types.is_checked(&e.ty("AssertionError")));
    assert!(e.types.is_raw(&e.ty("List")));
    assert!(!e.types.is_raw(&e.ty("String")));
    assert!(e.types.is_reifiable(&e.ty("List<?>")));
    assert!(!e.types.is_reifiable(&e.ty("List<String>")));
    assert!(e.types.is_reifiable(&e.ty("List[]")));
    assert!(e.types.is_reifiable(&e.ty("List<? extends Object>")));
    assert!(!e.types.is_reifiable(&e.ty("List<? extends Number>")));
    assert!(!e.types.is_reifiable(&e.ty("List<? super Object>")));
}

#[test]
fn castability() {
    let Some(e) = env() else { return };
    let cases: &[(&str, &str, Option<bool>)] = &[
        ("Object", "String", Some(false)),
        ("Object", "List<String>", Some(true)),
        ("Object", "List<?>", Some(false)),
        ("List<String>", "ArrayList<String>", Some(false)),
        ("List<?>", "ArrayList<String>", Some(true)),
        ("List<String>", "ArrayList<Integer>", None),
        ("List<String>", "List<Integer>", None),
        ("Collection<? extends Number>", "List<Integer>", Some(true)),
        ("Collection<? extends Number>", "List<String>", None),
        ("String", "Integer", None),
        ("String", "Runnable", None),
        ("Number", "Runnable", Some(false)),
        ("Runnable", "Comparable<String>", Some(true)),
        ("Integer", "int", Some(false)),
        ("Object", "int", Some(false)),
        ("Number", "int", Some(false)),
        ("int", "long", Some(false)),
        ("int", "boolean", None),
        ("long", "Integer", None),
        ("Object[]", "String[]", Some(false)),
        ("int[]", "long[]", None),
        ("Object", "int[]", Some(false)),
        ("Cloneable", "String[]", Some(false)),
        ("List", "List<String>", Some(true)),
        ("ArrayList<String>", "List<String>", Some(false)),
        ("Comparable<Integer>", "Integer", Some(false)),
        ("Comparable<String>", "Integer", None),
    ];
    let mut failures = Vec::new();
    for (t, s, expected) in cases {
        let got = e.types.is_unchecked_cast(&e.ty(t), &e.ty(s));
        if got != *expected {
            failures.push(format!("({s}) {t}: expected {expected:?}, got {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn same_type_and_containment() {
    let Some(e) = env() else { return };
    assert!(
        e.types
            .is_same_type(&e.ty("List<String>"), &e.ty("List<String>"))
    );
    assert!(
        e.types
            .is_same_type(&e.ty("List<?>"), &e.ty("List<? extends Object>"))
    );
    assert!(
        !e.types
            .is_same_type(&e.ty("List<?>"), &e.ty("List<Object>"))
    );
    assert!(
        e.types
            .contains_type(&e.ty("? extends Number"), &e.ty("Integer"))
    );
    assert!(
        e.types
            .contains_type(&e.ty("? super Integer"), &e.ty("Number"))
    );
    assert!(
        !e.types
            .contains_type(&e.ty("? super Number"), &e.ty("Integer"))
    );
    assert!(
        e.types
            .contains_type(&e.ty("? extends Number"), &e.ty("? extends Integer"))
    );
    assert!(e.types.contains_type(&e.ty("?"), &e.ty("? super Integer")));
    assert!(
        !e.types
            .contains_type(&e.ty("? extends Number"), &e.ty("? super Integer"))
    );
}

#[test]
fn signatures_and_overriding() {
    let Some(e) = env() else { return };
    let list = e.ty("ArrayList<String>");
    let add_coll = e.method("java.util.Collection", "add", "(Ljava/lang/Object;)Z");
    let add_list = e.method("java.util.ArrayList", "add", "(Ljava/lang/Object;)Z");
    let m1 = e.types.method_type(&list, add_list);
    let m2 = e.types.method_type(&list, add_coll);
    assert!(e.types.is_sub_signature(&m1, &m2));
    assert!(e.types.override_equivalent(&m1, &m2));
    assert!(e.types.return_type_substitutable(&m1, &m2));
    assert!(
        e.types
            .overrides(add_list, add_coll, e.class("java.util.ArrayList"), true)
    );
    let raw = e.types.erase_method_type(&m2);
    assert!(e.types.is_sub_signature(&m1, &raw));
    let to_array = e.method(
        "java.util.ArrayList",
        "toArray",
        "([Ljava/lang/Object;)[Ljava/lang/Object;",
    );
    let to_array_c = e.method(
        "java.util.Collection",
        "toArray",
        "([Ljava/lang/Object;)[Ljava/lang/Object;",
    );
    let a = e.types.method_type(&list, to_array);
    let b = e.types.method_type(&list, to_array_c);
    assert!(e.types.has_same_args(&a, &b, true));
    assert!(e.types.is_same_method_type(&a, &b));
}

#[test]
fn functional_interfaces() {
    let Some(e) = env() else { return };
    for (c, name) in [
        ("java.lang.Runnable", "run"),
        ("java.util.function.Function", "apply"),
        ("java.util.Comparator", "compare"),
        ("java.util.function.BinaryOperator", "apply"),
        ("java.util.function.UnaryOperator", "apply"),
        ("java.util.concurrent.Callable", "call"),
        ("java.util.function.Supplier", "get"),
    ] {
        let m = e
            .types
            .find_descriptor_symbol(e.class(c))
            .unwrap_or_else(|err| panic!("{c}: {err:?}"));
        assert_eq!(e.model.method(m).unwrap().name.as_str(), name, "{c}");
    }
    assert!(!e.types.is_functional_interface(e.class("java.util.List")));
    assert!(!e.types.is_functional_interface(e.class("java.lang.Object")));
    assert!(
        !e.types
            .is_functional_interface(e.class("java.lang.Override"))
    );
    let d = e
        .types
        .find_descriptor_type(&e.ty("Function<? super String, ? extends Number>"))
        .unwrap();
    assert_eq!(
        e.types.display_method_type(&d),
        "(java.lang.String)java.lang.Number"
    );
    let d = e
        .types
        .find_descriptor_type(&e.ty("BinaryOperator<Integer>"))
        .unwrap();
    assert_eq!(
        e.types.display_method_type(&d),
        "(java.lang.Integer,java.lang.Integer)java.lang.Integer"
    );
    let d = e
        .types
        .find_descriptor_type(&e.ty("Comparator<String>"))
        .unwrap();
    assert_eq!(
        e.types.display_method_type(&d),
        "(java.lang.String,java.lang.String)int"
    );
}

#[test]
fn type_arguments_within_bounds() {
    let Some(e) = env() else { return };
    let cases: &[(&str, Option<usize>)] = &[
        ("Enum<String>", Some(0)),
        ("Enum<java.time.DayOfWeek>", None),
        ("EnumSet<java.time.DayOfWeek>", None),
        ("EnumSet<String>", Some(0)),
        ("EnumSet<?>", None),
        ("EnumSet<? extends Number>", Some(0)),
        ("EnumSet<? super java.time.DayOfWeek>", None),
        ("Comparable<String>", None),
        ("Map<String,Integer>", None),
    ];
    for (t, expected) in cases {
        assert_eq!(
            e.types.first_incompatible_type_arg(&e.ty(t)),
            *expected,
            "{t}"
        );
    }
}

#[test]
fn simple_type_argument_inference() {
    let Some(e) = env() else { return };
    let max = e.method(
        "java.util.Collections",
        "max",
        "(Ljava/util/Collection;)Ljava/lang/Object;",
    );
    let info = e.model.method(max).unwrap();
    let got = e
        .types
        .infer_type_args(
            &info.type_params,
            &info.params,
            &info.ret,
            &[e.ty("List<Integer>")],
            None,
        )
        .unwrap();
    assert_eq!(e.types.display_list(&got), "java.lang.Integer");
    let empty = e.method("java.util.Collections", "emptyList", "");
    let info = e.model.method(empty).unwrap();
    let target = e.ty("List<String>");
    let got = e
        .types
        .infer_type_args(
            &info.type_params,
            &info.params,
            &info.ret,
            &[],
            Some(&target),
        )
        .unwrap();
    assert_eq!(e.types.display_list(&got), "java.lang.String");
}

struct Nested {
    member: bool,
}

static NESTED: std::sync::OnceLock<(
    &'static merapi_types::Types<'static>,
    merapi_model::ClassId,
    merapi_model::ClassId,
)> = std::sync::OnceLock::new();
static PARTIAL: std::sync::OnceLock<Type> = std::sync::OnceLock::new();

fn nested_site(
    model: &merapi_model::Model,
    outer: merapi_model::ClassId,
    inner: merapi_model::ClassId,
) -> Type {
    let string = Type::class(model.find("java/lang/String").unwrap());
    let integer = Type::class(model.find("java/lang/Integer").unwrap());
    Type::parameterized(
        inner,
        vec![integer],
        Some(Type::parameterized(outer, vec![string], None)),
    )
}

impl merapi_model::SourceCompleter for Nested {
    fn complete(
        &self,
        model: &merapi_model::Model,
        class: merapi_model::ClassId,
    ) -> merapi_model::Result<merapi_model::ClassInfo> {
        let object = Type::class(model.object_class());
        let var = merapi_model::TypeVarId { class, index: 0 };
        let methods: Box<[merapi_model::MethodInfo]> = if self.member {
            let (_, outer, _) = NESTED.get().unwrap();
            let outer_var = merapi_model::TypeVarId {
                class: *outer,
                index: 0,
            };
            Box::new([merapi_model::MethodInfo {
                name: merapi_span::Symbol::intern("get"),
                descriptor: merapi_span::Symbol::intern("()Ljava/lang/Object;"),
                flags: merapi_model::Flags::PUBLIC,
                type_params: Box::new([]),
                params: Box::new([]),
                ret: Type::TypeVar(outer_var),
                throws: Box::new([]),
                parameters: Box::new([]),
                generic_signature: true,
                signature_throws: false,
                identity_params: 0,
                annotation_types: Box::new([]),
                parameter_annotation_types: Box::new([]),
                receiver_annotation_types: Box::new([]),
            }])
        } else {
            let (types, outer, inner) = NESTED.get().unwrap();
            let m = merapi_model::MethodId {
                class: *inner,
                index: 0,
            };
            let site = nested_site(model, *outer, *inner);
            let _ = PARTIAL.set(types.method_type(&site, m).ret.clone());
            Box::new([])
        };
        let nesting = match NESTED.get() {
            Some((_, outer, _)) if self.member => merapi_model::Nesting::Member { outer: *outer },
            _ => merapi_model::Nesting::TopLevel,
        };
        Ok(merapi_model::ClassInfo {
            name: model.class_name(class),
            module: model.class_module(class),
            package: model.class_package(class),
            major_version: 69,
            minor_version: 0,
            flags: merapi_model::Flags::PUBLIC,
            simple_name: merapi_span::Symbol::intern(if self.member { "Inner" } else { "Outer" }),
            nesting,
            superclass: Some(object.clone()),
            interfaces: Box::new([]),
            type_params: Box::new([var]),
            type_vars: Box::new([merapi_model::TypeVarInfo {
                name: merapi_span::Symbol::intern(if self.member { "U" } else { "T" }),
                owner: merapi_model::TypeVarOwner::Class(class),
                class_bound: Some(object),
                interface_bounds: Box::new([]),
                requires_identity: false,
                bound_diagnosed: false,
                no_first_bound: false,
                missing_first_bound: None,
            }]),
            generic_signature: true,
            fields: Box::new([]),
            methods,
            member_classes: Box::new([]),
            member_names: Box::new([]),
            enclosing_method: None,
            nest_host: None,
            nest_members: Box::new([]),
            permitted_subclasses: Box::new([]),
            record_components: Box::new([]),
            source_file: Some(merapi_span::Symbol::intern("Outer.java")),
            annotation_types: Box::new([]),
            annotation_meta: Default::default(),
            type_annos: None,
        })
    }
}

#[test]
fn member_types_computed_while_the_outer_class_completes_are_not_cached() {
    let Some(e) = env() else { return };
    let model: &'static merapi_model::Model = Box::leak(Box::new(
        merapi_model::Model::new(merapi_model::ModelOptions {
            platform: Some(merapi_jimage::Platform::current(&e.jdk.home).unwrap()),
            class_path: Vec::new(),
            ..Default::default()
        })
        .unwrap(),
    ));
    let define = |name: &str, member: bool| {
        model
            .define_class(
                merapi_model::ModuleId::UNNAMED,
                name,
                merapi_model::ClassSource::Source(std::sync::Arc::new(Nested { member })),
            )
            .unwrap()
    };
    let outer = define("q/Outer", false);
    let inner = define("q/Outer$Inner", true);
    let types: &'static merapi_types::Types<'static> =
        Box::leak(Box::new(merapi_types::Types::new(model)));
    NESTED.set((types, outer, inner)).ok().unwrap();
    model.complete(outer).unwrap();
    assert!(PARTIAL.get().is_some());
    let m = merapi_model::MethodId {
        class: inner,
        index: 0,
    };
    let string = model.find("java/lang/String");
    assert_ne!(PARTIAL.get().unwrap().class_id(), string);
    assert_eq!(
        types
            .method_type(&nested_site(model, outer, inner), m)
            .ret
            .class_id(),
        string
    );
}

#[test]
fn closure_handles_deep_and_diamond_types() {
    let Some(e) = env() else { return };
    let entry = e.class("java.util.Map.Entry");
    let string = e.class("java.lang.String");
    let object = e.class("java.lang.Object");
    let shared = |depth: usize, leaf: Type| {
        let mut t = leaf;
        for _ in 0..depth {
            t = Type::parameterized(entry, vec![t.clone(), t.clone()], None);
        }
        t
    };
    let unshared = |depth: usize, leaf: Type| {
        fn build(depth: usize, leaf: &Type, pair: merapi_model::ClassId) -> Type {
            if depth == 0 {
                return leaf.clone();
            }
            let left = build(depth - 1, leaf, pair);
            let right = build(depth - 1, leaf, pair);
            Type::parameterized(pair, vec![left, right], None)
        }
        build(depth, &leaf, entry)
    };
    let shape = |cl: &[Type]| -> Vec<Option<merapi_model::ClassId>> {
        cl.iter().map(Type::class_id).collect()
    };

    let shared_a = shared(12, Type::class(string));
    let shared_b = shared(12, Type::class(string));
    let cl1 = e.types.closure(&shared_a);
    let cl2 = e.types.closure(&shared_a);
    let cl3 = e.types.closure(&shared_b);
    assert_eq!(cl1.len(), 2);
    assert_eq!(shape(&cl1), vec![Some(entry), Some(object)]);
    assert_eq!(shape(&cl1), shape(&cl2));
    assert_eq!(shape(&cl1), shape(&cl3));
    assert!(Arc::ptr_eq(&cl1, &cl2));
    assert!(Arc::ptr_eq(&cl1, &cl3));

    let shallow_unshared_a = unshared(6, Type::array(Type::class(string)));
    let shallow_unshared_b = unshared(6, Type::array(Type::class(string)));
    let un1 = e.types.closure(&shallow_unshared_a);
    let un2 = e.types.closure(&shallow_unshared_a);
    let un3 = e.types.closure(&shallow_unshared_b);
    assert!(Arc::ptr_eq(&un1, &un2));
    assert_eq!(shape(&un1), shape(&un3));

    let deep_unshared = unshared(10, Type::array(Type::class(string)));
    let deep_cl = e.types.closure(&deep_unshared);
    assert_eq!(shape(&deep_cl), vec![Some(entry), Some(object)]);

    let inferred = shared(12, Type::Infer(InferVar(1)));
    let inferred_cl = e.types.closure(&inferred);
    assert_eq!(shape(&inferred_cl), vec![Some(entry), Some(object)]);

    let captured = shared(
        12,
        Type::Captured(CapturedType::new(
            Wildcard::Unbounded,
            None,
            Type::class(object),
            Type::Null,
        )),
    );
    let captured1 = e.types.closure(&captured);
    let captured2 = e.types.closure(&captured);
    assert_eq!(shape(&captured1), vec![Some(entry), Some(object)]);
    assert_eq!(shape(&captured1), shape(&captured2));
    assert!(!Arc::ptr_eq(&captured1, &captured2));

    let diamond = e.ty("ArrayList<String>");
    let diamond1 = e.types.closure(&diamond);
    let diamond2 = e.types.closure(&diamond);
    assert!(Arc::ptr_eq(&diamond1, &diamond2));
    assert!(diamond1.len() > 2);

    let enum_var = e.tvar("java.lang.Enum", "E");
    let enum_type = e.ty_with("Enum<E>", &[("E", enum_var)]);
    assert!(!e.types.closure(&enum_type).is_empty());
}
