use merapi_check::ir::{ClassUnit, Const, ExprKind, Initializer, MethodKind, StmtKind};
use merapi_check::{CheckOptions, ParsedFile, Types, messages};
use merapi_diag::Diagnostic;
use merapi_jimage::Platform;
use merapi_model::{Model, ModelOptions};
use merapi_span::SourceMap;
use merapi_testkit::jdk;

fn model() -> Option<Model> {
    let jdk = jdk::latest()?;
    let platform = Platform::current(&jdk.home).ok()?;
    Model::new(ModelOptions {
        platform: Some(platform),
        class_path: Vec::new(),
        ..Default::default()
    })
    .ok()
}

fn check(source: &str) -> Option<(Vec<ClassUnit>, Vec<Diagnostic>)> {
    check_options(source, false, false)
}

fn check_options(
    source: &str,
    preview: bool,
    force_preview: bool,
) -> Option<(Vec<ClassUnit>, Vec<Diagnostic>)> {
    let model = model()?;
    let sources = SourceMap::new();
    let file = sources.add("A.java", source);
    let parse = merapi_syntax::parse(source);
    assert!(parse.errors().is_empty(), "{:?}", parse.errors());
    let (green, _, _) = parse.into_parts();
    let entered = merapi_check::enter(
        &model,
        vec![ParsedFile {
            file,
            path: "A.java".into(),
            green,
            module: merapi_model::ModuleId::UNNAMED,
        }],
        CheckOptions {
            major_version: 69,
            preview,
            force_preview,
            source: 27,
            compact_diags: true,
            raw_diags: false,
            formatter_simple: true,
            formatter_where: true,
            formatter_unique: true,
            javac: 27,
            lints: 0,
            record_uses: false,
            ecj: Default::default(),
            exhaustive_details: true,
            find: 0,
            warn_on_access: false,
            use_before_decl_warning: false,
            string_concat_inline: false,
            save_parameter_names: false,
            module_version: None,
            explicit_files: usize::MAX,
        },
    );
    let mut diagnostics = entered.diagnostics.clone();
    let db = entered.sources.clone();
    diagnostics.extend(db.complete_all(&model));
    let types = Types::new(&model, &db.syms);
    let mut units = Vec::new();
    for i in 0..db.classes().len() {
        if let Some(a) = merapi_check::attribute(&model, None, &db, i) {
            diagnostics.extend(a.diagnostics);
            if diagnostics.is_empty() {
                diagnostics.extend(merapi_check::flow_nest(
                    &a.units,
                    &types,
                    None,
                    |_| None,
                    db.options.javac,
                    false,
                ));
            }
            units.extend(a.units);
        }
    }
    for d in &mut diagnostics {
        for a in &mut d.args {
            *a = merapi_diag::names::strip(a, &types).into_owned();
        }
    }
    Some((units, diagnostics))
}

fn check_inferred(source: &str) -> Option<Vec<Diagnostic>> {
    let model = model()?;
    let mt = merapi_types::Types::new(&model);
    let sources = SourceMap::new();
    let file = sources.add("A.java", source);
    let parse = merapi_syntax::parse(source);
    assert!(parse.errors().is_empty(), "{:?}", parse.errors());
    let (green, _, _) = parse.into_parts();
    let entered = merapi_check::enter(
        &model,
        vec![ParsedFile {
            file,
            path: "A.java".into(),
            green,
            module: merapi_model::ModuleId::UNNAMED,
        }],
        CheckOptions {
            major_version: 69,
            preview: false,
            force_preview: false,
            source: 27,
            compact_diags: true,
            raw_diags: false,
            formatter_simple: true,
            formatter_where: true,
            formatter_unique: true,
            javac: 27,
            lints: 0,
            record_uses: false,
            ecj: Default::default(),
            exhaustive_details: true,
            find: 0,
            warn_on_access: false,
            use_before_decl_warning: false,
            string_concat_inline: false,
            save_parameter_names: false,
            module_version: None,
            explicit_files: usize::MAX,
        },
    );
    let mut diagnostics = entered.diagnostics.clone();
    let db = entered.sources.clone();
    diagnostics.extend(db.complete_all(&model));
    for i in 0..db.classes().len() {
        if let Some(a) = merapi_check::attribute(&model, Some(&mt), &db, i) {
            diagnostics.extend(a.diagnostics);
        }
    }
    Some(diagnostics)
}

#[test]
fn forced_preview_checks_switch_selector_and_null_case() {
    let source = "class A {\n\
        void m(Object o) {\n\
            switch (o) {\n\
                case null: break;\n\
                default: break;\n\
            }\n\
        }\n\
    }\n";
    let Some((_, forced)) = check_options(source, true, true) else {
        return;
    };
    let preview = |name: &str| {
        forced
            .iter()
            .filter(|d| {
                (d.key == messages::PREVIEW_FEATURE_USE
                    || d.key == messages::PREVIEW_FEATURE_USE_PLURAL)
                    && d.args.first().map(String::as_str) == Some(name)
            })
            .count()
    };
    assert_eq!(preview("patterns in switch statements"), 1);
    assert_eq!(preview("null in switch cases"), 1);
    let Some((_, plain)) = check_options(source, false, false) else {
        return;
    };
    assert!(!plain.iter().any(|d| {
        d.key == messages::PREVIEW_FEATURE_USE || d.key == messages::PREVIEW_FEATURE_USE_PLURAL
    }));
}

#[test]
fn nested_generic_overloaded_arguments_are_attributed_once() {
    let depth = 40;
    let mut call = String::from("l.g().addGap(1)");
    for _ in 0..depth {
        call = format!("l.g().addGroup({call}).addGap(1).addComponent(new Object())");
    }
    let source = format!(
        "class A {{ void t(L l) {{ l.set({call}); }} \
         static class L {{ <T extends P> T g() {{ return null; }} <T extends P> T g(int i) {{ return null; }} void set(P p) {{ }} }} \
         static class P {{ <T extends P> T addGroup(P g) {{ return null; }} <T extends P> T addGroup(int i, P g) {{ return null; }} \
         <T extends P> T addGap(int i) {{ return null; }} <T extends P> T addGap(int i, int j) {{ return null; }} \
         <T extends P> T addComponent(Object c) {{ return null; }} <T extends P> T addComponent(int i, Object c) {{ return null; }} }} }}"
    );
    let started = std::time::Instant::now();
    let diags = std::thread::Builder::new()
        .stack_size(512 * 1024 * 1024)
        .spawn(move || check_inferred(&source).map(|d| d.len()))
        .unwrap()
        .join()
        .unwrap();
    let Some(diags) = diags else {
        return;
    };
    assert_eq!(diags, 0);
    let elapsed = started.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(20),
        "depth {depth} took {elapsed:?}"
    );
}

fn codes(diagnostics: &[Diagnostic]) -> Vec<&'static str> {
    diagnostics.iter().map(|d| d.key.code).collect()
}

#[test]
fn default_constructor_comes_first() {
    let Some((units, diags)) = check("class A { void m() {} }") else {
        return;
    };
    assert!(diags.is_empty(), "{diags:?}");
    let names: Vec<&str> = units[0].methods.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["<init>", "m"]);
    assert_eq!(
        units[0].methods[0].kind,
        MethodKind::Constructor {
            calls_this: false,
            generated: true,
            implicit: true
        }
    );
}

#[test]
fn constant_fields_are_folded() {
    let Some((units, diags)) = check(
        "class A { static final int X = 2 + 3 * 4; static final String S = \"v\" + X + 'c'; static int y = X; }",
    ) else {
        return;
    };
    assert!(diags.is_empty(), "{diags:?}");
    let unit = &units[0];
    assert_eq!(unit.fields[0].constant, Some(Const::Int(14)));
    assert_eq!(unit.fields[1].constant, Some(Const::string("v14c")));
    assert_eq!(unit.fields[2].constant, None);
    assert_eq!(unit.initializers.len(), 1);
    match &unit.initializers[0] {
        Initializer::Field { value, .. } => assert_eq!(value.constant, Some(Const::Int(14))),
        other => panic!("{other:?}"),
    }
}

#[test]
fn overload_resolution_prefers_most_specific() {
    let Some((units, diags)) = check(
        "class A { void m(char c, byte b) { System.out.println(c); System.out.println(b); } }",
    ) else {
        return;
    };
    assert!(diags.is_empty(), "{diags:?}");
    let body = units[0].methods[1].body.as_ref().unwrap();
    let descriptors: Vec<&str> = body
        .stmts
        .iter()
        .filter_map(|s| match &s.kind {
            StmtKind::Expr(e) => match &e.kind {
                ExprKind::Invoke { method, .. } => Some(method.descriptor.as_str()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(descriptors, ["(C)V", "(I)V"]);
}

#[test]
fn boxing_and_varargs() {
    let Some((units, diags)) = check(
        "class A { static void v(String f, Object... a) {} void m() { v(\"x\", 1, 2.0); Integer i = 3; int j = i + 1; } }",
    ) else {
        return;
    };
    assert!(diags.is_empty(), "{diags:?}");
    let body = units[0].methods[2].body.as_ref().unwrap();
    let StmtKind::Expr(call) = &body.stmts[0].kind else {
        panic!()
    };
    let ExprKind::Invoke { args, .. } = &call.kind else {
        panic!()
    };
    assert_eq!(args.len(), 2);
    assert!(matches!(args[1].kind, ExprKind::ArrayLiteral { ref elements } if elements.len() == 2));
}

#[test]
fn semantic_errors() {
    let Some((_, diags)) = check(
        "class A { int f() { return y; } void g() { int x = \"s\"; foo(); } int h(double d) { int i = d; return i; } }",
    ) else {
        return;
    };
    assert_eq!(
        codes(&diags),
        [
            messages::CANT_RESOLVE_VAR.code,
            messages::INCOMPATIBLE_TYPES.code,
            messages::CANT_RESOLVE_METHOD.code,
            messages::POSSIBLE_LOSS.code,
        ]
    );
}

#[test]
fn flow_errors() {
    let Some((_, diags)) =
        check("class A { int f(int x) { if (x > 0) return 1; } void g() { return; int y = 0; } }")
    else {
        return;
    };
    assert_eq!(
        codes(&diags),
        [messages::MISSING_RETURN.code, messages::UNREACHABLE.code]
    );
}

#[test]
fn not_applicable_and_ambiguous() {
    let Some((_, diags)) = check(
        "class A { static void f(int a, long b) {} static void f(long a, int b) {} static void g(int x) {} void m() { f(1, 2); g(\"s\"); } }",
    ) else {
        return;
    };
    assert_eq!(
        codes(&diags),
        [messages::REF_AMBIGUOUS.code, messages::COMPRESSED_PROB.code]
    );
    assert_eq!(diags[1].args[0], "String cannot be converted to int");
}

#[test]
fn cyclic_supertype_kind_and_final_diagnostics_skip_erroneous_targets() {
    fn count(diags: &[Diagnostic], key: &str) -> usize {
        diags.iter().filter(|d| d.key.code == key).count()
    }
    let Some((_, diags)) =
        check("class C extends C implements A {}\nclass A extends C implements A {}\n")
    else {
        return;
    };
    assert_eq!(
        codes(&diags),
        [
            messages::CYCLIC_INHERITANCE.code,
            messages::INTERFACE_EXPECTED.code,
            messages::CYCLIC_INHERITANCE.code,
        ]
    );
    let Some((_, diags)) = check("class A implements A {}\n") else {
        return;
    };
    assert_eq!(
        count(&diags, messages::INTERFACE_EXPECTED.code),
        1,
        "{diags:?}"
    );
    let Some((_, diags)) = check("class T extends T {} class D implements T {}\n") else {
        return;
    };
    assert_eq!(
        count(&diags, messages::INTERFACE_EXPECTED.code),
        0,
        "{diags:?}"
    );
    let Some((_, diags)) = check("class D implements T {} class T extends T {}\n") else {
        return;
    };
    assert_eq!(
        count(&diags, messages::INTERFACE_EXPECTED.code),
        0,
        "{diags:?}"
    );
    let Some((_, diags)) = check("class T extends Missing {} class D implements T {}\n") else {
        return;
    };
    assert_eq!(
        count(&diags, messages::INTERFACE_EXPECTED.code),
        1,
        "{diags:?}"
    );
    let Some((_, diags)) = check("interface I {} class A extends I {}\n") else {
        return;
    };
    assert_eq!(
        count(&diags, messages::NO_INTERFACE_EXPECTED.code),
        1,
        "{diags:?}"
    );
    let Some((_, diags)) = check("final class T extends T {} class D extends T {}\n") else {
        return;
    };
    assert_eq!(
        count(&diags, messages::CANT_INHERIT_FINAL.code),
        1,
        "{diags:?}"
    );
}

#[test]
fn cyclic_supertype_annotation_applicability_skips_erroneous_targets() {
    fn count(diags: &[Diagnostic], key: &str) -> usize {
        diags.iter().filter(|d| d.key.code == key).count()
    }
    fn check_full(source: &str) -> Option<Vec<Diagnostic>> {
        let model = model()?;
        let sources = SourceMap::new();
        let file = sources.add("A.java", source);
        let parse = merapi_syntax::parse(source);
        assert!(parse.errors().is_empty(), "{:?}", parse.errors());
        let (green, _, _) = parse.into_parts();
        let entered = merapi_check::enter(
            &model,
            vec![ParsedFile {
                file,
                path: "A.java".into(),
                green,
                module: merapi_model::ModuleId::UNNAMED,
            }],
            CheckOptions {
                major_version: 69,
                preview: false,
                force_preview: false,
                source: 27,
                compact_diags: true,
                raw_diags: false,
                formatter_simple: true,
                formatter_where: true,
                formatter_unique: true,
                javac: 27,
                lints: 0,
                record_uses: false,
                ecj: Default::default(),
                exhaustive_details: true,
                find: 0,
                warn_on_access: false,
                use_before_decl_warning: false,
                string_concat_inline: false,
                save_parameter_names: false,
                module_version: None,
                explicit_files: usize::MAX,
            },
        );
        let mut diagnostics = entered.diagnostics.clone();
        let db = entered.sources.clone();
        diagnostics.extend(db.complete_all(&model));
        for i in 0..db.classes().len() {
            if let Some(a) = merapi_check::attribute(&model, None, &db, i) {
                diagnostics.extend(a.validate_diagnostics.clone());
                diagnostics.extend(a.diagnostics);
            }
        }
        Some(diagnostics)
    }
    let anno = messages::ANNOTATION_TYPE_NOT_APPLICABLE_TO_TYPE.code;
    let Some(diags) = check_full("class T extends T {} class D implements @Deprecated T {}\n")
    else {
        return;
    };
    assert_eq!(count(&diags, anno), 0, "{diags:?}");
    assert_eq!(
        count(&diags, messages::CYCLIC_INHERITANCE.code),
        1,
        "{diags:?}"
    );
    let Some(diags) = check_full("class T extends T {} class D extends @Deprecated T {}\n") else {
        return;
    };
    assert_eq!(count(&diags, anno), 0, "{diags:?}");
    let Some(diags) = check_full("interface I {} class D implements @Deprecated I {}\n") else {
        return;
    };
    assert_eq!(count(&diags, anno), 1, "{diags:?}");
    let Some(diags) = check_full(
        "class T<S> extends T<S> {} class D implements @Deprecated T<@Deprecated String> {}\n",
    ) else {
        return;
    };
    assert_eq!(count(&diags, anno), 1, "{diags:?}");
    let Some(diags) = check_full("class D implements @Deprecated Missing {}\n") else {
        return;
    };
    assert_eq!(count(&diags, anno), 1, "{diags:?}");
    let Some(diags) = check_full("final class T extends T {} class D extends @Deprecated T {}\n")
    else {
        return;
    };
    assert_eq!(count(&diags, anno), 0, "{diags:?}");
}

#[test]
fn cyclic_type_variables_on_annotation_and_enum() {
    fn count(diags: &[Diagnostic], key: &str) -> usize {
        diags.iter().filter(|d| d.key.code == key).count()
    }
    fn check_full(source: &str) -> Option<Vec<Diagnostic>> {
        let model = model()?;
        let sources = SourceMap::new();
        let file = sources.add("A.java", source);
        let parse = merapi_syntax::parse(source);
        let syntax_diags = parse.diagnostics(file);
        let (green, _, _) = parse.into_parts();
        let entered = merapi_check::enter(
            &model,
            vec![ParsedFile {
                file,
                path: "A.java".into(),
                green,
                module: merapi_model::ModuleId::UNNAMED,
            }],
            CheckOptions {
                major_version: 69,
                preview: false,
                force_preview: false,
                source: 27,
                compact_diags: true,
                raw_diags: false,
                formatter_simple: true,
                formatter_where: true,
                formatter_unique: true,
                javac: 27,
                lints: 0,
                record_uses: false,
                ecj: Default::default(),
                exhaustive_details: true,
                find: 0,
                warn_on_access: false,
                use_before_decl_warning: false,
                string_concat_inline: false,
                save_parameter_names: false,
                module_version: None,
                explicit_files: usize::MAX,
            },
        );
        let mut diagnostics = syntax_diags;
        diagnostics.extend(entered.diagnostics.clone());
        let db = entered.sources.clone();
        diagnostics.extend(db.complete_all(&model));
        for i in 0..db.classes().len() {
            if let Some(a) = merapi_check::attribute(&model, None, &db, i) {
                diagnostics.extend(a.validate_diagnostics.clone());
                diagnostics.extend(a.diagnostics);
            }
        }
        Some(diagnostics)
    }
    let cyclic = messages::CYCLIC_INHERITANCE.code;
    let generic_anno = messages::INTF_ANNOTATION_CANT_HAVE_TYPE_PARAMS.code;
    let generic_enum = merapi_syntax::messages::ENUM_CANT_BE_GENERIC.code;
    let Some(diags) = check_full("@interface A<T extends T> {}\n") else {
        return;
    };
    assert_eq!(count(&diags, cyclic), 1, "{diags:?}");
    assert_eq!(count(&diags, generic_anno), 0, "{diags:?}");
    let diag = diags.iter().find(|d| d.key.code == cyclic).unwrap();
    assert_eq!(diag.args, ["T"], "{diags:?}");
    assert!(
        diag.where_clause
            .contains("\n  where T is a type-variable:\n    T extends T declared in class "),
        "{:?}",
        diag.where_clause
    );
    let Some(diags) = check_full("@interface X<A extends B, B extends A> {}\n") else {
        return;
    };
    assert_eq!(count(&diags, cyclic), 1, "{diags:?}");
    assert_eq!(count(&diags, generic_anno), 0, "{diags:?}");
    let Some(diags) = check_full("@interface A<T extends Comparable<T>> {}\n") else {
        return;
    };
    assert_eq!(count(&diags, cyclic), 0, "{diags:?}");
    assert_eq!(count(&diags, generic_anno), 1, "{diags:?}");
    let Some(diags) = check_full("@interface A<T extends Comparable<T>> { T value(); }\n") else {
        return;
    };
    assert_eq!(count(&diags, cyclic), 0, "{diags:?}");
    assert_eq!(count(&diags, generic_anno), 1, "{diags:?}");
    assert_eq!(
        count(&diags, messages::INVALID_ANNOTATION_MEMBER_TYPE.code),
        1,
        "{diags:?}"
    );
    for source in [
        "enum E<T extends T> { X }\n",
        "enum E<A extends B, B extends A> { X }\n",
        "enum E<T extends Comparable<T>> { X }\n",
        "enum E<T extends Comparable<T>> { X; T v; }\n",
    ] {
        let Some(diags) = check_full(source) else {
            return;
        };
        assert_eq!(count(&diags, cyclic), 0, "{source} {diags:?}");
        assert_eq!(count(&diags, generic_enum), 1, "{source} {diags:?}");
    }
    let Some(diags) = check_full("record R<T extends T>(T x) {}\n") else {
        return;
    };
    assert_eq!(count(&diags, cyclic), 1, "{diags:?}");
    let Some(diags) = check_full("class C<T extends T> {}\n") else {
        return;
    };
    assert_eq!(count(&diags, cyclic), 1, "{diags:?}");
}

#[test]
fn case_null_is_accepted() {
    let Some((_, diags)) =
        check("class A { void m(String s) { switch (s) { case null: break; default: } } }")
    else {
        return;
    };
    assert!(diags.is_empty(), "{diags:?}");
}

#[test]
fn deeply_nested_code_is_discovered_on_small_worker_stacks() {
    let Some(model) = model() else {
        return;
    };
    let depth = 6_000;
    let nested = 500;
    let members: String = (0..nested).map(|i| format!("class B{i} {{ ")).collect();
    let source = format!(
        "class A {{ Object o = {}new Object() {{}}{}; {members}{} }}\n",
        "(".repeat(depth),
        ")".repeat(depth),
        "}".repeat(nested)
    );
    let sources = SourceMap::new();
    let file = sources.add("A.java", source.as_str());
    let parse = merapi_syntax::parse(&source);
    assert!(parse.errors().is_empty(), "{:?}", parse.errors());
    let (green, _, _) = parse.into_parts();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .stack_size(2 << 20)
        .build()
        .unwrap();
    let entered = pool.install(|| {
        merapi_check::enter(
            &model,
            vec![ParsedFile {
                file,
                path: "A.java".into(),
                green,
                module: merapi_model::ModuleId::UNNAMED,
            }],
            CheckOptions {
                major_version: 69,
                preview: false,
                force_preview: false,
                source: 27,
                compact_diags: true,
                raw_diags: false,
                formatter_simple: true,
                formatter_where: true,
                formatter_unique: true,
                javac: 27,
                lints: 0,
                record_uses: false,
                ecj: Default::default(),
                exhaustive_details: true,
                find: 0,
                warn_on_access: false,
                use_before_decl_warning: false,
                string_concat_inline: false,
                save_parameter_names: false,
                module_version: None,
                explicit_files: usize::MAX,
            },
        )
    });
    assert!(entered.diagnostics.is_empty(), "{:?}", entered.diagnostics);
    assert_eq!(entered.sources.classes().len(), 2 + nested);
    std::mem::forget(entered);
}
