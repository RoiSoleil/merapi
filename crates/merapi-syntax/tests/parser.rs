use merapi_syntax::SyntaxKind::{self, *};
use merapi_syntax::ast::{self, AstNode, Expr, LiteralValue, Member, Stmt, TypeDecl};
use merapi_syntax::{Parse, ParseOptions, SyntaxNode, messages, parse, parse_with};

fn parse_ok(text: &str) -> Parse {
    let parse = parse(text);
    assert_eq!(parse.syntax_node().text().to_string(), text);
    if parse.has_errors() {
        panic!(
            "unexpected errors in {text:?}: {:?}\n{}",
            parse.errors(),
            merapi_syntax::debug_tree(&parse.syntax_node())
        );
    }
    parse
}

fn kinds_of(node: &SyntaxNode) -> Vec<SyntaxKind> {
    node.descendants().map(|n| n.kind()).collect()
}

fn has_kind(text: &str, kind: SyntaxKind) -> bool {
    kinds_of(&parse_ok(text).syntax_node()).contains(&kind)
}

fn in_method(body: &str) -> String {
    format!("class T {{ void m() {{ {body} }} }}")
}

fn first_stmt(body: &str) -> Stmt {
    let text = in_method(body);
    let parse = parse_ok(&text);
    let node = parse.syntax_node();
    node.descendants()
        .find(|n| n.kind() == BLOCK)
        .and_then(|b| ast::Block::cast(b)?.statements().next())
        .expect("statement")
}

fn first_expr(expr: &str) -> Expr {
    match first_stmt(&format!("Object o = {expr};")) {
        Stmt::LocalVarDecl(decl) => decl
            .declarators()
            .next()
            .and_then(|d| d.initializer())
            .expect("initializer"),
        other => panic!("not a declaration: {other:?}"),
    }
}

fn errors(text: &str) -> Vec<(usize, &'static str)> {
    let parse = parse(text);
    assert_eq!(parse.syntax_node().text().to_string(), text);
    parse
        .errors()
        .iter()
        .map(|e| (usize::from(e.range.start()), e.key.code))
        .collect()
}

#[test]
fn parse_is_send_and_parallel() {
    fn assert_send<T: Send + Sync>() {}
    assert_send::<Parse>();
    let handles: Vec<_> = (0..4)
        .map(|i| std::thread::spawn(move || parse(&format!("class C{i} {{ int x = {i}; }}"))))
        .collect();
    for h in handles {
        assert!(!h.join().unwrap().has_errors());
    }
}

#[test]
fn compilation_unit_parts() {
    let parse = parse_ok(
        "@Deprecated package a.b;\nimport java.util.*;\nimport static java.lang.Math.max;\nimport module java.base;\nclass A {}\ninterface I {}\nenum E { X }\nrecord R(int x) {}\n@interface N {}\n",
    );
    let cu = parse.tree();
    assert_eq!(cu.package().and_then(|p| p.name()).unwrap().text(), "a.b");
    let imports: Vec<_> = cu.imports().collect();
    assert_eq!(imports.len(), 3);
    assert!(imports[0].is_on_demand());
    assert!(imports[1].is_static());
    assert!(imports[2].is_module());
    assert_eq!(imports[2].name().unwrap().text(), "java.base");
    let decls: Vec<_> = cu.type_decls().collect();
    assert_eq!(decls.len(), 5);
    assert!(matches!(decls[3], TypeDecl::RecordDecl(_)));
    assert!(matches!(decls[4], TypeDecl::AnnotationTypeDecl(_)));
}

#[test]
fn module_declarations() {
    let parse = parse_ok(
        "@Foo open module com.example.m {\n requires transitive java.sql;\n requires static a.b;\n requires transitive;\n exports a.b to c, d;\n opens x;\n uses s.S;\n provides s.S with i.I, j.J;\n}\n",
    );
    let module = parse.tree().module().unwrap();
    assert!(module.is_open());
    assert_eq!(module.name().unwrap().text(), "com.example.m");
    let directives = module.directives();
    assert_eq!(directives.len(), 7);
    match &directives[0] {
        ast::ModuleDirective::RequiresDirective(r) => {
            assert!(r.is_transitive());
            assert_eq!(r.name().unwrap().text(), "java.sql");
        }
        other => panic!("{other:?}"),
    }
    match &directives[2] {
        ast::ModuleDirective::RequiresDirective(r) => {
            assert!(!r.is_transitive());
            assert_eq!(r.name().unwrap().text(), "transitive");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn implicit_class_and_instance_main() {
    let parse = parse_ok(
        "import module java.base;\n\nString greeting = \"hi\";\n\nvoid main() {\n    IO.println(greeting);\n}\n\nclass Helper {}\n",
    );
    let cu = parse.tree();
    assert!(cu.is_implicitly_declared_class());
    let members: Vec<_> = cu.members().collect();
    assert!(matches!(members[0], Member::FieldDecl(_)));
    assert!(matches!(members[1], Member::MethodDecl(_)));
    assert!(matches!(members[2], Member::ClassDecl(_)));
    parse_ok("<T> void f(T t) {}\nint[] a, b;\nstatic final int X = 1;\n");
}

#[test]
fn class_members() {
    let parse = parse_ok(
        "/** Doc */\npublic abstract class A<T extends Comparable<? super T> & Cloneable> extends B implements C, D<E> {\n  /** f */ private static final int x = 1, y[] = {}, z;\n  static { }\n  { }\n  A() { this(1); }\n  A(int a) { super(); }\n  <U> A(U u, String... rest) throws E { }\n  public <R> R m(final @Ann int a, int b[]) [] throws X, Y { return null; }\n  abstract void n();\n  class Inner {}\n  enum E2 { A }\n  ;\n}\n",
    );
    let class = parse.tree().type_decls().next().unwrap();
    let TypeDecl::ClassDecl(class) = class else {
        panic!()
    };
    assert!(class.doc_comment().is_some());
    assert_eq!(class.name().unwrap().text(), "A");
    let tp = class.type_parameters().unwrap().params().next().unwrap();
    assert_eq!(tp.bounds().len(), 2);
    let members: Vec<_> = class.body().unwrap().members().collect();
    assert_eq!(members.len(), 11);
    let Member::FieldDecl(field) = &members[0] else {
        panic!()
    };
    assert!(field.doc_comment().is_some());
    let decls: Vec<_> = field.declarators().collect();
    assert_eq!(decls.len(), 3);
    assert_eq!(decls[1].dims(), 1);
    let Member::Initializer(init) = &members[1] else {
        panic!()
    };
    assert!(init.is_static());
    assert!(matches!(members[3], Member::ConstructorDecl(_)));
    let Member::MethodDecl(m) = &members[6] else {
        panic!()
    };
    assert_eq!(m.extra_dims(), 1);
    assert_eq!(m.parameters().unwrap().params().count(), 2);
    assert!(matches!(members[10], Member::EmptyDecl(_)));
}

#[test]
fn records_and_compact_constructors() {
    let parse = parse_ok(
        "record P<T>(@A int x, T... rest) implements I {\n  P { if (x < 0) throw new IllegalArgumentException(); }\n  P(int x) { this(x, null); }\n  static int y;\n  public int x() { return x; }\n}\n",
    );
    let TypeDecl::RecordDecl(record) = parse.tree().type_decls().next().unwrap() else {
        panic!()
    };
    let comps: Vec<_> = record.header().unwrap().components().collect();
    assert_eq!(comps.len(), 2);
    assert!(comps[1].is_varargs());
    let members: Vec<_> = record.body().unwrap().members().collect();
    assert!(matches!(members[0], Member::CompactConstructorDecl(_)));
    assert!(matches!(members[1], Member::ConstructorDecl(_)));
}

#[test]
fn enums() {
    let parse = parse_ok(
        "enum E implements I {\n  @Deprecated A(1) { void m() {} },\n  B,\n  C();\n  E(int x) {}\n  E() {}\n  abstract void m();\n}\nenum F { ; }\nenum G { X, }\nenum H { X, Y; }\n",
    );
    let TypeDecl::EnumDecl(e) = parse.tree().type_decls().next().unwrap() else {
        panic!()
    };
    let body = e.body().unwrap();
    let constants: Vec<_> = body.constants().collect();
    assert_eq!(constants.len(), 3);
    assert!(constants[0].body().is_some());
    assert!(constants[0].args().is_some());
    assert_eq!(body.members().count(), 3);
    let parse = parse_ok("enum E { A; int x; ; }\n");
    let TypeDecl::EnumDecl(e) = parse.tree().type_decls().next().unwrap() else {
        panic!()
    };
    let body = e.body().unwrap();
    assert_eq!(body.constants().count(), 1);
    let members: Vec<_> = body.members().collect();
    assert_eq!(members.len(), 2);
    assert!(matches!(members[1], Member::EmptyDecl(_)));
}

#[test]
fn sealed_hierarchies() {
    let parse = parse_ok(
        "sealed interface S permits A, B {}\nfinal class A implements S {}\nnon-sealed class B implements S {}\nsealed abstract class C permits C.D {}\n",
    );
    let decls: Vec<_> = parse.tree().type_decls().collect();
    let TypeDecl::ClassDecl(b) = &decls[2] else {
        panic!()
    };
    assert!(b.modifiers().unwrap().has(NON_SEALED_KW));
    let TypeDecl::InterfaceDecl(s) = &decls[0] else {
        panic!()
    };
    assert_eq!(s.permits_clause().unwrap().types().count(), 2);
    let parse = parse_ok("class X { void m() { int non = 1, sealed = 2; int x = non - sealed; } }");
    assert!(
        !kinds_of(&parse.syntax_node()).contains(&MODIFIERS),
        "non - sealed with spaces is a subtraction"
    );
    parse_ok(
        "class X { int sealed; int permits; int record; int var; int yield; int when; int value; }",
    );
}

#[test]
fn value_classes_preview() {
    let parse = parse_ok(
        "value class V {}\nvalue record R(int x) {}\nclass U { value class W {} int value = 1; }\n",
    );
    let decls: Vec<_> = parse.tree().type_decls().collect();
    let TypeDecl::ClassDecl(v) = &decls[0] else {
        panic!()
    };
    assert!(v.modifiers().unwrap().has(VALUE_KW));
}

#[test]
fn value_modifier_needs_value_classes() {
    let options = ParseOptions {
        no_value_classes: true,
        ..ParseOptions::default()
    };
    assert!(parse_with("value class V {}", options).has_errors());
    assert!(!parse_with("class U { int value = 1; }", options).has_errors());
}

#[test]
fn local_declarations_vs_expressions() {
    assert!(matches!(first_stmt("int x = 1;"), Stmt::LocalVarDecl(_)));
    assert!(matches!(first_stmt("var x = 1;"), Stmt::LocalVarDecl(_)));
    assert!(matches!(
        first_stmt("List<String> x;"),
        Stmt::LocalVarDecl(_)
    ));
    assert!(matches!(
        first_stmt("Map.Entry<K, V>[] x;"),
        Stmt::LocalVarDecl(_)
    ));
    assert!(matches!(first_stmt("a.b.C x;"), Stmt::LocalVarDecl(_)));
    assert!(matches!(
        first_stmt("int[] a[] = {};"),
        Stmt::LocalVarDecl(_)
    ));
    assert!(matches!(
        first_stmt("final var x = 1;"),
        Stmt::LocalVarDecl(_)
    ));
    assert!(matches!(first_stmt("@A String s;"), Stmt::LocalVarDecl(_)));
    assert!(matches!(first_stmt("x = 1;"), Stmt::ExprStmt(_)));
    assert!(matches!(first_stmt("a[0] = 1;"), Stmt::ExprStmt(_)));
    assert!(matches!(first_stmt("a.b.c = 1;"), Stmt::ExprStmt(_)));
    assert!(matches!(first_stmt("foo(x);"), Stmt::ExprStmt(_)));
    assert!(matches!(first_stmt("Foo.<T>bar();"), Stmt::ExprStmt(_)));
    assert!(matches!(first_stmt("i++;"), Stmt::ExprStmt(_)));
    assert!(matches!(first_stmt("--i;"), Stmt::ExprStmt(_)));
    assert!(matches!(
        first_stmt("int.class.getName();"),
        Stmt::ExprStmt(_)
    ));
    assert!(matches!(first_stmt("label: x++;"), Stmt::LabeledStmt(_)));
    assert!(matches!(
        first_stmt("record R(int x) {}"),
        Stmt::RecordDecl(_)
    ));
    assert!(matches!(first_stmt("final class L {}"), Stmt::ClassDecl(_)));
    assert!(matches!(
        first_stmt("interface L {}"),
        Stmt::InterfaceDecl(_)
    ));
    assert!(matches!(first_stmt("enum L { A }"), Stmt::EnumDecl(_)));
    assert!(matches!(first_stmt("record++;"), Stmt::ExprStmt(_)));
    assert!(matches!(first_stmt("yield++;"), Stmt::ExprStmt(_)));
    assert!(matches!(first_stmt("yield = 1;"), Stmt::ExprStmt(_)));
}

#[test]
fn yield_statements() {
    let text = in_method(
        "int r = switch (x) { case 1 -> { yield 1; } case 2 -> { yield -1; } case 3 -> { yield (1); } default -> { yield switch (y) { default -> 0; }; } };",
    );
    let parse = parse_ok(&text);
    assert_eq!(
        kinds_of(&parse.syntax_node())
            .iter()
            .filter(|k| **k == YIELD_STMT)
            .count(),
        4
    );
    let parse = parse_ok(&in_method("this.yield(1, 2); T.yield();"));
    assert_eq!(
        kinds_of(&parse.syntax_node())
            .iter()
            .filter(|k| **k == YIELD_STMT)
            .count(),
        0
    );
    assert_eq!(errors(&in_method("yield(1, 2);")), vec![]);
}

#[test]
fn restricted_identifiers() {
    assert_eq!(
        errors("class var {}"),
        vec![(6, messages::RESTRICTED_TYPE_NOT_ALLOWED.code)]
    );
    assert_eq!(
        errors("record record() {}"),
        vec![(7, messages::RESTRICTED_TYPE_NOT_ALLOWED.code)]
    );
    assert_eq!(
        errors(&in_method("var x[] = {1};")),
        vec![(21, messages::RESTRICTED_TYPE_NOT_ALLOWED_ARRAY.code)]
    );
    assert_eq!(
        errors(&in_method("var a = 1, b = 2;")),
        vec![(21, messages::RESTRICTED_TYPE_NOT_ALLOWED_COMPOUND.code)]
    );
    assert_eq!(
        errors(&in_method("permits p = null;")),
        vec![(21, messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE.code)]
    );
    assert_eq!(
        errors(&in_method("int _;")),
        vec![(26, messages::EXPECTED.code)]
    );
    assert_eq!(
        errors("record R(final int x) {}"),
        vec![(9, messages::RECORD_CANT_DECLARE_FIELD_MODIFIERS.code)]
    );
    assert_eq!(
        errors("class C permits D {}"),
        vec![(8, messages::INVALID_PERMITS_CLAUSE.code)]
    );
    let parse = parse_with(
        "class LongName permits D {}",
        ParseOptions {
            ecj: true,
            ..ParseOptions::default()
        },
    );
    assert!(parse.errors().is_empty(), "{:?}", parse.errors());
    let parse = parse_with(
        "interface LongName permits D {}",
        ParseOptions {
            ecj: true,
            ..ParseOptions::default()
        },
    );
    assert!(parse.errors().is_empty(), "{:?}", parse.errors());
    let parse = parse_with(
        "@interface LongName permits D {}",
        ParseOptions {
            ecj: true,
            ..ParseOptions::default()
        },
    );
    assert_eq!(parse.errors().len(), 1);
    assert_eq!(parse.errors()[0].key, messages::INVALID_PERMITS_CLAUSE);
    assert_eq!(usize::from(parse.errors()[0].range.start()), 20);
    assert_eq!(usize::from(parse.errors()[0].range.end()), 27);
    assert!(errors("sealed class C permits D {} final class D extends C {}").is_empty());
    assert!(errors(&in_method("var x = 1; for (var _ : xs) {} int var = 2;")).is_empty());
}

#[test]
fn casts_lambdas_and_parens() {
    assert!(matches!(first_expr("(int) x"), Expr::CastExpr(_)));
    assert!(matches!(first_expr("(String) x"), Expr::CastExpr(_)));
    assert!(matches!(first_expr("(a) + b"), Expr::BinaryExpr(_)));
    assert!(matches!(first_expr("(a) - b"), Expr::BinaryExpr(_)));
    assert!(matches!(first_expr("(int) -b"), Expr::CastExpr(_)));
    assert!(matches!(first_expr("(String) -b"), Expr::BinaryExpr(_)));
    assert!(matches!(first_expr("(T) !b"), Expr::CastExpr(_)));
    assert!(matches!(first_expr("(List<String>) x"), Expr::CastExpr(_)));
    assert!(matches!(first_expr("(int[]) x"), Expr::CastExpr(_)));
    assert!(matches!(first_expr("(A & B) x"), Expr::CastExpr(_)));
    assert!(matches!(first_expr("(a.b.C<D>[]) x"), Expr::CastExpr(_)));
    assert!(matches!(
        first_expr("(Runnable) () -> {}"),
        Expr::CastExpr(_)
    ));
    assert!(matches!(first_expr("(a)"), Expr::ParenExpr(_)));
    assert!(matches!(first_expr("(a < b)"), Expr::ParenExpr(_)));
    assert!(matches!(first_expr("(a < b && c > d)"), Expr::ParenExpr(_)));
    assert!(matches!(first_expr("(x) -> x"), Expr::LambdaExpr(_)));
    assert!(matches!(first_expr("x -> x"), Expr::LambdaExpr(_)));
    assert!(matches!(first_expr("_ -> 1"), Expr::LambdaExpr(_)));
    assert!(matches!(first_expr("(x, y) -> x"), Expr::LambdaExpr(_)));
    assert!(matches!(
        first_expr("(int x, int y) -> x"),
        Expr::LambdaExpr(_)
    ));
    assert!(matches!(
        first_expr("(var x, var y) -> x"),
        Expr::LambdaExpr(_)
    ));
    assert!(matches!(
        first_expr("(final String... x) -> x"),
        Expr::LambdaExpr(_)
    ));
    assert!(matches!(
        first_expr("(List<String> l) -> l"),
        Expr::LambdaExpr(_)
    ));
    assert!(matches!(first_expr("(int[] a) -> a"), Expr::LambdaExpr(_)));
    assert!(matches!(first_expr("() -> {}"), Expr::LambdaExpr(_)));
    assert!(matches!(first_expr("(@A var x) -> x"), Expr::LambdaExpr(_)));
    let Expr::LambdaExpr(l) = first_expr("(a, b) -> { return a; }") else {
        panic!()
    };
    assert_eq!(l.parameters().len(), 2);
    assert!(!l.has_explicit_types());
    assert!(l.body_block().is_some());
    let Expr::LambdaExpr(l) = first_expr("(int a) -> a + 1") else {
        panic!()
    };
    assert!(l.has_explicit_types());
    assert!(l.body_expr().is_some());
}

#[test]
fn generics_in_expressions() {
    assert!(matches!(first_expr("a < b"), Expr::BinaryExpr(_)));
    assert!(matches!(first_expr("a < b > c"), Expr::BinaryExpr(_)));
    assert!(matches!(
        first_expr("List<String>::size"),
        Expr::MethodRef(_)
    ));
    assert!(matches!(
        first_expr("Map.Entry<K, V>::getKey"),
        Expr::MethodRef(_)
    ));
    assert!(matches!(
        first_expr("List<String>[]::new"),
        Expr::MethodRef(_)
    ));
    assert!(matches!(
        first_expr("java.util.List::of"),
        Expr::MethodRef(_)
    ));
    assert!(matches!(first_expr("int[]::clone"), Expr::MethodRef(_)));
    assert!(matches!(
        first_expr("String::<T>valueOf"),
        Expr::MethodRef(_)
    ));
    assert!(matches!(first_expr("super::toString"), Expr::MethodRef(_)));
    assert!(matches!(
        first_expr("T.super::toString"),
        Expr::MethodRef(_)
    ));
    assert!(matches!(first_expr("this::m"), Expr::MethodRef(_)));
    assert!(matches!(
        first_expr("Collections.<String>emptyList()"),
        Expr::MethodCall(_)
    ));
    assert!(matches!(first_expr("this.<T>m()"), Expr::MethodCall(_)));
    assert!(matches!(first_expr("super.<T>m()"), Expr::MethodCall(_)));
    assert!(matches!(first_expr("a.b().<T>c()"), Expr::MethodCall(_)));
    assert!(matches!(first_expr("x >> 2"), Expr::BinaryExpr(_)));
    assert!(matches!(first_expr("x >>> 2"), Expr::BinaryExpr(_)));
    assert!(matches!(first_expr("x >= 2"), Expr::BinaryExpr(_)));
    let Expr::BinaryExpr(b) = first_expr("x >>> 2") else {
        panic!()
    };
    assert_eq!(b.op(), Some(USHR));
    let Expr::BinaryExpr(b) = first_expr("i < n >> 1") else {
        panic!()
    };
    assert_eq!(b.op(), Some(LT));
    let parse = parse_ok(&in_method(
        "List<List<List<String>>> x = null; x >>>= 1; x >>= 1; Map<String, List<int[]>> m;",
    ));
    let k = kinds_of(&parse.syntax_node());
    assert!(k.contains(&ASSIGN_EXPR));
    let text = parse.syntax_node().to_string();
    assert!(text.contains(">>>="));
}

#[test]
fn creators_and_literals() {
    assert!(matches!(
        first_expr("new int[3][]"),
        Expr::ArrayCreationExpr(_)
    ));
    assert!(matches!(
        first_expr("new int[] {1, 2}"),
        Expr::ArrayCreationExpr(_)
    ));
    assert!(matches!(
        first_expr("new String[0][0]"),
        Expr::ArrayCreationExpr(_)
    ));
    assert!(matches!(
        first_expr("new java.util.ArrayList<>()"),
        Expr::NewExpr(_)
    ));
    assert!(matches!(first_expr("new <T>Foo<T>(1)"), Expr::NewExpr(_)));
    assert!(matches!(first_expr("outer.new Inner()"), Expr::NewExpr(_)));
    assert!(matches!(
        first_expr("new Outer().new Inner<>() {}"),
        Expr::NewExpr(_)
    ));
    assert!(matches!(
        first_expr("new @A int @B [2] @C []"),
        Expr::ArrayCreationExpr(_)
    ));
    assert!(matches!(first_expr("int[].class"), Expr::ClassLiteral(_)));
    assert!(matches!(first_expr("void.class"), Expr::ClassLiteral(_)));
    assert!(matches!(
        first_expr("java.lang.String.class"),
        Expr::ClassLiteral(_)
    ));
    assert!(matches!(first_expr("Outer.this"), Expr::ThisExpr(_)));
    let Expr::ArrayCreationExpr(a) = first_expr("new int[3][4][]") else {
        panic!()
    };
    assert_eq!(a.dim_exprs().count(), 2);
    assert_eq!(a.extra_dims(), 1);
    let Expr::NewExpr(n) = first_expr("a.new B(1, 2) { }") else {
        panic!()
    };
    assert!(n.outer().is_some());
    assert!(n.body().is_some());
    assert_eq!(n.args().unwrap().args().count(), 2);
    let Expr::PrefixExpr(p) = first_expr("-2147483648") else {
        panic!()
    };
    let Some(Expr::Literal(lit)) = p.operand() else {
        panic!()
    };
    assert_eq!(lit.value(), LiteralValue::Int(i32::MIN));
    let Expr::Literal(lit) = first_expr("\"\"\"\n    a\n    \"\"\"") else {
        panic!()
    };
    assert_eq!(
        lit.value(),
        LiteralValue::String("a\n".encode_utf16().collect())
    );
    let Expr::Literal(lit) = first_expr("0x1.8p1") else {
        panic!()
    };
    assert_eq!(lit.value(), LiteralValue::Double(3.0));
}

#[test]
fn statements() {
    let body = "if (a) b(); else if (c) { } else d();\nwhile (x) ;\ndo x++; while (y);\nfor (;;) {}\nfor (int i = 0, j = 1; i < j; i++, j--) {}\nfor (i = 0; ; ) break;\nfor (var e : list) continue;\nfor (final @A String s : arr) {}\nouter: for (;;) { break outer; }\nsynchronized (this) {}\nreturn;\nthrow new E();\nassert x : \"m\";\nassert y;\ntry { } catch (A | B e) { } catch (final C e) { } finally { }\ntry (var r = open(); R2 r2 = x; field; this.f) { }\n;";
    let parse = parse_ok(&in_method(body));
    let k = kinds_of(&parse.syntax_node());
    for kind in [
        IF_STMT,
        WHILE_STMT,
        DO_STMT,
        FOR_STMT,
        FOREACH_STMT,
        LABELED_STMT,
        BREAK_STMT,
        CONTINUE_STMT,
        SYNCHRONIZED_STMT,
        RETURN_STMT,
        THROW_STMT,
        ASSERT_STMT,
        TRY_STMT,
        CATCH_CLAUSE,
        UNION_TYPE,
        FINALLY_CLAUSE,
        RESOURCE_SPEC,
        RESOURCE,
        EMPTY_STMT,
        FOR_INIT,
        FOR_UPDATE,
    ] {
        assert!(k.contains(&kind), "missing {kind:?}");
    }
    let Stmt::IfStmt(s) = first_stmt("if (a) b(); else c();") else {
        panic!()
    };
    assert!(s.condition().is_some());
    assert!(s.then_branch().is_some());
    assert!(s.else_branch().is_some());
    let Stmt::TryStmt(t) = first_stmt("try (var a = b; c) {} catch (X | Y e) {}") else {
        panic!()
    };
    assert_eq!(t.resources().unwrap().resources().count(), 2);
    let catch = t.catches().next().unwrap();
    assert_eq!(catch.parameter().unwrap().types().len(), 2);
}

#[test]
fn switches_and_patterns() {
    let body = "switch (o) {\n case Integer i when i > 0 -> a();\n case String s -> { }\n case Point(int x, var y) when x == y -> throw new E();\n case Box(Point(var a, _), _) -> {}\n case int[] arr -> {}\n case final Integer j -> {}\n case A _, B _ -> {}\n case null, default -> {}\n}\nswitch (e) { case A, B: f(); case C: default: break; }\nswitch (n) { case 1 + 2 -> {} case FOO -> {} case \"x\" -> {} case 'c' -> {} case (1) -> {} }\nint r = switch (k) { case 1 -> 1; case 2 -> { yield 2; } default -> throw new X(); };\nif (o instanceof Point(int x, int y) && x > 0) {}\nif (o instanceof final String s) {}\nif (o instanceof String) {}\nif (!(o instanceof Box(var v))) {}\nif (o instanceof List<?> l) {}\nboolean b = o instanceof Integer i ? i > 0 : false;\nif (x instanceof int i) {}";
    let parse = parse_ok(&in_method(body));
    let k = kinds_of(&parse.syntax_node());
    for kind in [
        SWITCH_STMT,
        SWITCH_EXPR,
        SWITCH_RULE,
        SWITCH_GROUP,
        GUARD,
        RECORD_PATTERN,
        TYPE_PATTERN,
        MATCH_ALL_PATTERN,
        CASE_PATTERN,
        CASE_CONSTANT,
        DEFAULT_LABEL,
        INSTANCEOF_EXPR,
    ] {
        assert!(k.contains(&kind), "missing {kind:?}");
    }
    let Stmt::SwitchStmt(s) =
        first_stmt("switch (o) { case Point(int x, _) when x > 0 -> {} default -> {} }")
    else {
        panic!()
    };
    let cases: Vec<_> = s.block().unwrap().cases().collect();
    assert_eq!(cases.len(), 2);
    let ast::SwitchCase::SwitchRule(rule) = &cases[0] else {
        panic!()
    };
    let label = rule.label().unwrap();
    assert!(label.guard().is_some());
    let ast::CaseLabel::CasePattern(cp) = label.labels().next().unwrap() else {
        panic!()
    };
    let Some(ast::Pattern::RecordPattern(rp)) = cp.pattern() else {
        panic!()
    };
    assert_eq!(rp.components().len(), 2);
    assert!(matches!(
        rp.components()[1],
        ast::Pattern::MatchAllPattern(_)
    ));
    let parse = parse_ok(&in_method("switch (x) { case A -> {} case B -> f(); }"));
    assert!(!kinds_of(&parse.syntax_node()).contains(&LAMBDA_EXPR));
}

#[test]
fn unnamed_variables() {
    parse_ok(&in_method(
        "int _ = f(); for (var _ : list) {} try (var _ = r()) {} catch (Exception _) {} BiFunction<A, B, C> g = (_, _) -> 1; if (o instanceof R(_)) {}",
    ));
}

#[test]
fn flexible_constructor_bodies() {
    let text = "class A extends B { A(int x) { if (x < 0) throw new E(); var y = x * 2; super(y); this.f = y; } A() { <String>this(1); } A(Outer o) { o.super(); } }";
    assert!(has_kind(text, CONSTRUCTOR_DECL));
    let parse = parse_ok(text);
    let calls: Vec<_> = parse
        .syntax_node()
        .descendants()
        .filter_map(ast::MethodCall::cast)
        .filter(|c| c.is_constructor_invocation())
        .collect();
    assert_eq!(calls.len(), 3);
    assert!(calls[2].receiver().is_some());
}

#[test]
fn annotations_everywhere() {
    parse_ok(
        "@A @B(1) @C(x = 1, y = {2, 3}) @D({}) @E(@F) @a.b.G(value = \"x\")\nclass T<@P U> {\n  @Override public String toString() { return \"\"; }\n  java.lang.@Q String f;\n  String @R [] @S [] g;\n  void m(@N T this, String @V ... args) throws @W E {}\n  void n(T.@I Inner T.this) {}\n  List<@X ? extends @Y Number> l;\n  Object o = (@Z String) x;\n  Object p = new @M ArrayList<@N String>();\n  @interface Ann { int v() default 1; String[] s() default {}; Class<?> c() default Object.class; }\n  Runnable r = @A Foo::bar;\n}\n",
    );
}

#[test]
fn unicode_escapes_in_source() {
    let text =
        "\\u0063lass A { int \\u0078 = 1; String s = \"\\u0041\"; char c = '\\u005c\\u005c'; }";
    let parse = parse_ok(text);
    let TypeDecl::ClassDecl(class) = parse.tree().type_decls().next().unwrap() else {
        panic!()
    };
    assert_eq!(ast::token_name(&class.name().unwrap()), "A");
    let text = "class B { // \\u000a int x;\n}";
    let parse = parse_ok(text);
    assert!(kinds_of(&parse.syntax_node()).contains(&FIELD_DECL));
}

#[test]
fn cached_whitespace_preserves_distinct_spellings() {
    for gap in [" ", "\t", "\n  ", "\n \t", "\n\n ", "   ", "\r\n ", "\u{c}"] {
        parse_ok(&format!("class T {{{gap}int x;{gap}int y; }}"));
    }
}

#[test]
fn trivia_attachment() {
    let parse = parse_ok(
        "class A {\n  // line\n  /** doc */\n  @Deprecated\n  void m() {}\n\n  // detached\n\n  int x;\n}\n",
    );
    let TypeDecl::ClassDecl(class) = parse.tree().type_decls().next().unwrap() else {
        panic!()
    };
    let members: Vec<_> = class.body().unwrap().members().collect();
    let Member::MethodDecl(m) = &members[0] else {
        panic!()
    };
    assert!(m.doc_comment().is_some());
    assert!(m.syntax().text().to_string().starts_with("// line"));
    let Member::FieldDecl(f) = &members[1] else {
        panic!()
    };
    assert!(f.syntax().text().to_string().starts_with("int"));
}

#[test]
fn syntax_errors_mirror_javac() {
    assert_eq!(
        errors("class T { int x = 1 }"),
        vec![(19, messages::EXPECTED.code)]
    );
    let parse = parse("class T { int x = 1 }");
    assert_eq!(parse.errors()[0].args[0], "';'");
    assert_eq!(
        errors(&in_method("x + 1;")),
        vec![(23, messages::NOT_STMT.code)]
    );
    assert_eq!(
        errors(&in_method("else {}")),
        vec![(21, messages::ELSE_WITHOUT_IF.code)]
    );
    assert_eq!(
        errors(&in_method("try {}")),
        vec![(21, messages::TRY_WITHOUT_CATCH_FINALLY_OR_RESOURCES.code)]
    );
    assert_eq!(
        errors(&in_method("case 1:")),
        vec![(21, messages::ORPHANED.code)]
    );
    assert_eq!(
        errors(&in_method("int[] a = new int[];")),
        vec![(40, messages::ARRAY_DIMENSION_MISSING.code)]
    );
    assert_eq!(
        errors(&in_method("int x = 2147483648;")),
        vec![(29, messages::INT_NUMBER_TOO_LARGE.code)]
    );
    assert!(
        errors(&in_method(
            "int x = -2147483648; long y = -9223372036854775808L;"
        ))
        .is_empty()
    );
    assert_eq!(
        errors(&in_method("for (a : b) {}")),
        vec![(26, messages::BAD_INITIALIZER.code)]
    );
    assert_eq!(
        errors(&in_method("f((var a, b) -> a);")),
        vec![(23, messages::INVALID_LAMBDA_PARAMETER_DECLARATION.code)]
    );
    assert_eq!(
        errors("class T { void m() { }"),
        vec![(22, messages::PREMATURE_EOF.code)]
    );
    assert_eq!(errors("int x = 1"), vec![(9, messages::PREMATURE_EOF.code)]);
    assert_eq!(
        errors("package a; foo"),
        vec![(11, messages::PREMATURE_EOF.code)]
    );
    assert_eq!(
        errors("package a; foo bar baz"),
        vec![(11, messages::CLASS_OR_INTERFACE_EXPECTED.code)]
    );
    assert_eq!(errors("class { }"), vec![(5, messages::EXPECTED.code)]);
    assert_eq!(
        errors("enum E { A B }"),
        vec![(10, messages::EXPECTED3.code)]
    );
    assert_eq!(
        errors("record R(int x) { int y; }"),
        vec![(22, messages::RECORD_CANNOT_DECLARE_INSTANCE_FIELDS.code)]
    );
    assert_eq!(
        errors("class T { void m(int... a, int b) {} }"),
        vec![(24, messages::VARARGS_MUST_BE_LAST.code)]
    );
    assert_eq!(
        errors("module m { foo a; }"),
        vec![(11, messages::INVALID_MODULE_DIRECTIVE.code)]
    );
    let parse = parse_with(
        "class A {}",
        ParseOptions {
            module_info: true,
            reject_module_decl: false,
            no_yield_statements: false,
            no_var_type: false,
            no_records: false,
            string_templates: false,
            no_value_classes: false,
            value_restricted: false,
            source_level: 0,
            ecj: false,
            restricted_array_bracket: false,
            javac: 0,
            modified_locals: false,
            no_line_doc_comments: false,
        },
    );
    assert!(!parse.has_errors());
    let parse = parse_with(
        "foo;",
        ParseOptions {
            module_info: true,
            reject_module_decl: false,
            no_yield_statements: false,
            no_var_type: false,
            no_records: false,
            string_templates: false,
            no_value_classes: false,
            value_restricted: false,
            source_level: 0,
            ecj: false,
            restricted_array_bracket: false,
            javac: 0,
            modified_locals: false,
            no_line_doc_comments: false,
        },
    );
    assert_eq!(parse.errors()[0].key, messages::EXPECTED_MODULE_OR_OPEN);
    assert_eq!(
        errors("class T { String s = \"abc; }"),
        vec![
            (21, messages::UNCLOSED_STR_LIT.code),
            (28, messages::PREMATURE_EOF.code)
        ]
    );
}

#[test]
fn diagnostics_render_in_all_modes() {
    use merapi_diag::{Emitter, Format, Mode};
    let sources = merapi_span::SourceMap::new();
    let text = "class T { int x = 1 }\n";
    let file = sources.add("T.java", text);
    let parse = parse(text);
    let diagnostics = parse.diagnostics(file);
    let mut javac = Emitter::new(Mode::Javac, Format::for_mode(Mode::Javac, false));
    let out = javac.emit(&diagnostics[0], &sources);
    assert!(out.starts_with("T.java:1: error: ';' expected"), "{out}");
    let mut ecj = Emitter::new(Mode::Ecj, Format::for_mode(Mode::Ecj, false));
    let out = ecj.emit(&diagnostics[0], &sources);
    assert!(
        out.contains("Syntax error on token \"}\", ; expected"),
        "{out}"
    );
    let mut merapi = Emitter::new(Mode::Merapi, Format::for_mode(Mode::Merapi, false));
    let out = merapi.emit(&diagnostics[0], &sources);
    assert!(out.contains("expected ';', found `}`"), "{out}");
}

#[test]
fn message_keys_are_unique() {
    let mut codes: Vec<&str> = messages::ALL.iter().map(|k| k.code).collect();
    let n = codes.len();
    codes.sort();
    codes.dedup();
    assert_eq!(codes.len(), n);
}

fn lcg(seed: &mut u64) -> u64 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *seed >> 33
}

const STRESS: &str = "package p;\nimport java.util.*;\n@A(x = {1, 2})\npublic sealed class C<T extends Comparable<? super T>> permits D {\n  int[] a = {1, 2}, b;\n  C() { super(); }\n  <U> U m(U u, int... r) throws E {\n    var x = (Function<String, Integer> & Serializable) s -> s.length();\n    int y = a.length > 1 ? (int) 1L : -2147483648;\n    y >>>= 2;\n    if (u instanceof Point(int px, var py) && px > py) { return null; }\n    String t = switch (u) { case Integer i when i > 0 -> \"p\"; case null, default -> { yield \"o\"; } };\n    for (int i = 0; i < 10; i++) { continue; }\n    try (var in = open()) {} catch (IOException | RuntimeException e) {} finally {}\n    Object o = new Object() { int z; };\n    String tb = \"\"\"\n        text\n        \"\"\";\n    List<String>::size;\n    return Collections.<U>emptyList().get(0);\n  }\n}\nrecord R(int x) { R { } }\nenum E { A, B; void m() {} }\n";

#[test]
fn error_recovery_never_breaks_losslessness() {
    for len in 0..=STRESS.len() {
        if !STRESS.is_char_boundary(len) {
            continue;
        }
        let text = &STRESS[..len];
        let parse = parse(text);
        assert_eq!(parse.syntax_node().text().to_string(), text);
    }
    let lexed = merapi_syntax::tokenize(STRESS);
    let mut seed = 7u64;
    for _ in 0..2000 {
        let mut out = String::new();
        let drop_at = (lcg(&mut seed) as usize) % lexed.len();
        let dup_at = (lcg(&mut seed) as usize) % lexed.len();
        for i in 0..lexed.len() {
            if i == drop_at {
                continue;
            }
            out.push_str(lexed.text(i));
            if i == dup_at {
                out.push_str(lexed.text(i));
            }
        }
        let parse = parse(&out);
        assert_eq!(parse.syntax_node().text().to_string(), out);
    }
}

#[test]
fn deep_nesting_does_not_overflow() {
    let depth = 20_000;
    let text = format!(
        "class T {{ int x = {}1{}; String s = {}; }}",
        "(".repeat(depth),
        ")".repeat(depth),
        vec!["\"a\""; depth].join(" + ")
    );
    let handle = std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(move || {
            let parse = parse(&text);
            assert!(!parse.has_errors());
            assert!(parse.depth() > depth);
        })
        .unwrap();
    handle.join().unwrap();
}

#[test]
fn an_annotation_type_in_an_expression_ends_the_parsing() {
    for value in [
        "@interface",
        "@A @interface",
        "1 + @interface",
        "@A T.@interface",
    ] {
        assert!(parse(&format!("class K {{ int a = {value}; }}")).has_errors());
    }
}

#[test]
fn indented_blank_lines_detach_comments() {
    for sep in ["\n  \n  ", "\r\n  \r\n  ", "\r  \r  "] {
        let text = format!(
            "class A {{\n  // detached{sep}/** doc */\n  int x;\n  /** kept */{sep}int y;\n}}\n"
        );
        let parse = parse_ok(&text);
        let TypeDecl::ClassDecl(class) = parse.tree().type_decls().next().unwrap() else {
            panic!()
        };
        let members: Vec<_> = class.body().unwrap().members().collect();
        let Member::FieldDecl(x) = &members[0] else {
            panic!()
        };
        assert!(x.syntax().text().to_string().starts_with("/** doc */"));
        assert!(x.doc_comment().is_some());
        let Member::FieldDecl(y) = &members[1] else {
            panic!()
        };
        assert!(y.syntax().text().to_string().starts_with("/** kept */"));
        assert!(y.doc_comment().is_some());
    }
}

#[test]
fn character_literal_recovery_follows_javac_version() {
    let errors = |javac: u32| {
        let parse = parse_with(
            "class T { int x = #'ab'; }",
            ParseOptions {
                javac,
                ..ParseOptions::default()
            },
        );
        parse
            .errors()
            .iter()
            .map(|e| (usize::from(e.range.start()), e.key.code))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        errors(21),
        vec![
            (18, messages::ILLEGAL_CHAR.code),
            (19, messages::UNCLOSED_CHAR_LIT.code),
            (22, messages::UNCLOSED_CHAR_LIT.code)
        ]
    );
    assert_eq!(errors(25), vec![(18, messages::ILLEGAL_CHAR.code)]);
}

#[test]
fn review_cases_match_javac_positions() {
    assert_eq!(
        errors("class T { char c = '\\u00'; }"),
        vec![
            (24, messages::ILLEGAL_UNICODE_ESC.code),
            (19, messages::EMPTY_CHAR_LIT.code)
        ]
    );
    assert_eq!(
        errors("class T { void m() throws { } }"),
        vec![(25, messages::EXPECTED.code)]
    );
    assert_eq!(
        errors("class T { void m() throws A, { } }"),
        vec![(28, messages::EXPECTED.code)]
    );
    assert!(errors("class T { void m() throws java.io.IOException, @A B, C.D { } }").is_empty());
    assert_eq!(
        errors("class T { double d = 0x.p1; }"),
        vec![
            (21, messages::INVALID_HEX_NUMBER.code),
            (26, messages::EXPECTED.code)
        ]
    );
    assert_eq!(
        errors("class T { void m() { int \u{663} = 1; } }"),
        vec![
            (25, messages::ILLEGAL_NONASCII_DIGIT.code),
            (21, messages::NOT_STMT.code),
            (24, messages::EXPECTED.code)
        ]
    );
    assert_eq!(
        errors("class T { String s = \"a\\qb\" int y; }"),
        vec![(24, messages::ILLEGAL_ESC_CHAR.code)]
    );
    assert_eq!(
        errors("sealed class T permits A<B> { }"),
        vec![(24, messages::EXPECTED.code)]
    );
    assert_eq!(
        errors("sealed class T permits { }"),
        vec![(22, messages::EXPECTED.code)]
    );
    assert_eq!(
        errors("class T { Object x = @Ann m(); }"),
        vec![
            (21, messages::ILLEGAL_START_OF_EXPR.code),
            (27, messages::EXPECTED.code)
        ]
    );
}

fn find<N: AstNode>(text: &str) -> N {
    parse(text)
        .syntax_node()
        .descendants()
        .find_map(N::cast)
        .expect("node")
}

#[test]
fn accessors_on_error_trees_use_token_positions() {
    let s: ast::IfStmt = find(&in_method("if (x) finally ; else y();"));
    assert!(s.then_branch().is_none());
    assert!(matches!(s.else_branch(), Some(Stmt::ExprStmt(_))));
    let s: ast::IfStmt = find(&in_method("if (x) a(); else b();"));
    assert!(s.then_branch().is_some() && s.else_branch().is_some());
    let c: ast::ConditionalExpr = find(&in_method("x = a ? : b;"));
    assert!(c.condition().is_some());
    assert!(c.then_expr().is_none());
    assert!(matches!(c.else_expr(), Some(Expr::NameExpr(_))));
    let c: ast::ConditionalExpr = find(&in_method("x = a ? b : c;"));
    assert_eq!(c.else_expr().unwrap().syntax().text().to_string(), "c");
    let c: ast::CastExpr = find(&in_method("Object o = (int) ;"));
    assert!(c.ty().is_some());
    assert!(c.expr().is_none());
    let b: ast::BinaryExpr = find(&in_method("x = a + ;"));
    assert!(b.lhs().is_some());
    assert!(b.rhs().is_none());
    let a: ast::ArrayAccess = find(&in_method("x = a[;"));
    assert!(a.array().is_some());
    assert!(a.index().is_none());
    let a: ast::AssertStmt = find(&in_method("assert : m;"));
    assert!(a.condition().is_none());
    assert!(a.detail().is_some());
    let f: ast::ForStmt = find(&in_method("for (int i = 0; ; i++) x();"));
    assert!(f.condition().is_none());
    assert!(f.body().is_some());
    let f: ast::ForeachStmt = find(&in_method("for (var e : list) x();"));
    assert!(f.variable().is_some());
    assert_eq!(f.iterable().unwrap().syntax().text().to_string(), "list");
    assert!(f.body().is_some());
    let i: ast::InstanceofExpr = find(&in_method("b = o instanceof String;"));
    assert_eq!(i.expr().unwrap().syntax().text().to_string(), "o");
    assert!(i.ty().is_some());
}

fn parse_templates(text: &str) -> Parse {
    let parse = parse_with(
        text,
        ParseOptions {
            string_templates: true,
            ..ParseOptions::default()
        },
    );
    assert_eq!(parse.syntax_node().text().to_string(), text);
    parse
}

fn template_of(parse: &Parse) -> ast::StringTemplate {
    parse
        .syntax_node()
        .descendants()
        .find_map(ast::StringTemplate::cast)
        .expect("string template")
}

fn fragments_of(t: &ast::StringTemplate) -> Vec<String> {
    t.fragments()
        .iter()
        .map(|f| String::from_utf16_lossy(f))
        .collect()
}

#[test]
fn string_templates() {
    let parse = parse_templates(&in_method(
        "String s = STR.\"a\\{x + \"}\"}b\\{}c\\{m(() -> { return 1; })}\";",
    ));
    assert!(!parse.has_errors(), "{:?}", parse.errors());
    let t = template_of(&parse);
    assert!(matches!(t.processor(), Some(Expr::NameExpr(_))));
    let embedded = t.embedded();
    assert_eq!(embedded.len(), 3);
    assert!(matches!(embedded[0], Some(Expr::BinaryExpr(_))));
    assert!(embedded[1].is_none());
    assert!(matches!(embedded[2], Some(Expr::MethodCall(_))));
    assert_eq!(fragments_of(&t), ["a", "b", "c", ""]);

    let parse = parse_templates(&in_method(
        "String s = STR.\"\"\"\n      x \\{1}\n        y\\t\\{2}\n      \"\"\";",
    ));
    assert!(!parse.has_errors(), "{:?}", parse.errors());
    assert_eq!(fragments_of(&template_of(&parse)), ["x ", "\n  y\t", "\n"]);

    let parse = parse_templates(&in_method("String s = p.q.\"plain\".length();"));
    assert!(!parse.has_errors(), "{:?}", parse.errors());
    let t = template_of(&parse);
    assert!(matches!(t.processor(), Some(Expr::FieldAccess(_))));
    assert_eq!(fragments_of(&t), ["plain"]);

    let parse = parse_templates(&in_method("Object o = \"a\\{1}\";"));
    assert_eq!(
        parse.errors()[0].key,
        messages::PROCESSOR_MISSING_FROM_STRING_TEMPLATE
    );
    assert!(template_of(&parse).processor().is_none());
    let parse = parse_templates(&in_method("String s = STR.\"a\\{1\";"));
    assert_eq!(
        parse.errors()[0].key,
        messages::STRING_TEMPLATE_NOT_WELL_FORMED
    );
    assert_eq!(
        merapi_syntax::parse(&in_method("String s = STR.\"a\\{1}\";")).errors()[0].key,
        messages::ILLEGAL_ESC_CHAR
    );
}

#[test]
fn javac_only_restricted_checks_stay_out_of_ecj_mode() {
    let text = "class T {\n    record[] f;\n    void m(Object o) {\n        F a = (record[] x) -> {};\n        F b = (record... y) -> {};\n        switch (1) { case 1 -> int z = 0; default -> {} }\n        for (record r : new record[0]) {}\n    }\n}\n";
    let keys = |ecj: bool| -> Vec<&'static str> {
        let parse = parse_with(
            text,
            ParseOptions {
                source_level: if ecj { 0 } else { 21 },
                ecj,
                restricted_array_bracket: !ecj,
                javac: 0,
                ..ParseOptions::default()
            },
        );
        parse.errors().iter().map(|e| e.key.code).collect()
    };
    let javac = keys(false);
    for key in [
        messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE.code,
        messages::RESTRICTED_TYPE_NOT_ALLOWED_ARRAY.code,
        messages::VARIABLE_NOT_ALLOWED.code,
    ] {
        assert!(javac.contains(&key), "{key} missing from {javac:?}");
    }
    assert_eq!(
        keys(true),
        [
            messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE.code,
            messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE.code,
            messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE.code,
            messages::SWITCH_CASE_UNEXPECTED_STATEMENT.code,
            messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE.code,
            messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE.code,
        ]
    );
}

#[test]
fn ecj_restricted_supertype_creation_and_permits_entry() {
    let keys = |text: &str| -> Vec<&'static str> {
        parse_with(
            text,
            ParseOptions {
                source_level: 0,
                ecj: true,
                restricted_array_bracket: false,
                javac: 0,
                modified_locals: false,
                ..ParseOptions::default()
            },
        )
        .errors()
        .iter()
        .map(|e| e.key.code)
        .collect()
    };
    let here = messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE.code;
    assert_eq!(keys("class X extends permits {}"), [here]);
    assert_eq!(keys("sealed class S permits permits {}"), [here]);
    assert_eq!(
        keys("class X { void m() { Object o = new permits(); } }"),
        [here]
    );
    assert_eq!(keys("class X { A.permits f; }"), [here]);
    assert_eq!(keys("class X { a.permits f; }"), [here]);
    assert_eq!(
        keys("class X { Object m(Object x) { return (A.permits) x; } }"),
        [here]
    );
    assert_eq!(
        keys("class X { Object m() { return new A.permits(); } }"),
        [here]
    );
    assert_eq!(keys("class X { A.permits[] f; }"), [here]);
    assert_eq!(keys("class X { @Deprecated A.permits f; }"), [here]);
    assert_eq!(keys("class X { A.@Deprecated permits f; }"), [here]);
    assert_eq!(keys("class X { A.permits @Deprecated [] f; }"), [here]);
    assert_eq!(
        keys("class X { Object m(Object x) { return (@Deprecated permits) x; } }"),
        [here]
    );
    assert_eq!(
        keys("class X { Object m() { return new @Deprecated permits(); } }"),
        [here]
    );
    assert!(keys("class X { A.permits<String> f; }").is_empty());
    assert!(keys("class X { A<String>.permits f; }").is_empty());
    assert!(keys("class X { A.permits.Foo f; }").is_empty());
    assert!(keys("class X { permits<String>.Foo f; }").is_empty());
    assert!(keys("class X { Object m(Object o) { return o.new permits(); } }").is_empty());
    assert!(keys("class X { Object m(Object o) { return o.new permits<>(); } }").is_empty());
    let javac_keys = |text: &str| -> Vec<&'static str> {
        parse_with(
            text,
            ParseOptions {
                source_level: 21,
                restricted_array_bracket: true,
                javac: 0,
                modified_locals: false,
                ..ParseOptions::default()
            },
        )
        .errors()
        .iter()
        .map(|e| e.key.code)
        .collect()
    };
    assert!(javac_keys("class X { A.permits f; }").is_empty());
    assert!(javac_keys("class X { permits f; }").contains(&here));
    let ranges = |text: &str| -> Vec<(usize, usize)> {
        parse_with(
            text,
            ParseOptions {
                source_level: 0,
                ecj: true,
                restricted_array_bracket: false,
                javac: 0,
                modified_locals: false,
                ..ParseOptions::default()
            },
        )
        .errors()
        .iter()
        .map(|e| (usize::from(e.range.start()), usize::from(e.range.end())))
        .collect()
    };
    let cast = "class X { Object m(Object x) { return (@Deprecated A.permits) x; } }";
    let start = cast.find("@Deprecated A.permits").unwrap();
    assert_eq!(
        ranges(cast),
        [(start, start + "@Deprecated A.permits".len())]
    );
    let field = "class X { A.permits[] f; }";
    let start = field.find("A.permits[]").unwrap();
    assert_eq!(ranges(field), [(start, start + "A.permits[]".len())]);
}

#[test]
fn token_reuse_preserves_exact_text_across_successive_parses() {
    let inputs = [
        "class A { public static int x = 1; }\n",
        "class B { private static final int y = 2; }\n",
        "\\u0063lass C { int \\u0078 = 1; }\n",
        "class D { String s = \"\\u0061\"; }\n",
        "class E { int \\u00ZZ; }\n",
        "class F { \u{0000} }\n",
        "class G { int x = \"unterminated; }\n",
        "class H { int x = 1 @ 2; }\n",
    ];
    for _ in 0..3 {
        for input in inputs {
            let parse = parse(input);
            assert_eq!(parse.syntax_node().text().to_string(), input);
        }
    }
    assert!(parse("class E { int \\u00ZZ; }").has_errors());
    assert!(parse("class G { int x = \"unterminated; }").has_errors());
}

#[test]
fn array_types_keep_their_whole_range_in_ecj_mode() {
    let start = |ecj: bool| {
        let parse = parse_with(
            &in_method("int[] case = null;"),
            ParseOptions {
                ecj,
                ..ParseOptions::default()
            },
        );
        parse.errors()[0].range
    };
    let ecj = start(true);
    assert_eq!((usize::from(ecj.start()), usize::from(ecj.end())), (21, 26));
}

#[test]
fn annotated_class_literals_are_reported_once() {
    for literal in ["Object", "java.lang.String", "int", "Object[]"] {
        let text = format!("class T {{ Object o = @A {literal}.class; }}");
        assert_eq!(
            errors(&text),
            vec![(
                text.find("; }").unwrap(),
                messages::NO_ANNOTATIONS_ON_DOT_CLASS.code
            )],
            "{literal}"
        );
    }
}

#[test]
fn text_blocks_without_a_line_break_are_reported_once() {
    let code = messages::ILLEGAL_TEXT_BLOCK_OPEN.code;
    let found = errors("class T { Object a = \"\"\"; int b = 1; Object c = \"\"\"text\n; }");
    assert_eq!(
        found,
        vec![(24, code), (51, code), (55, messages::EXPECTED.code)]
    );
}

#[test]
fn trees_that_are_too_deep_are_not_built() {
    use merapi_syntax::stack::MAX_DEPTH;
    let blocks = |n: usize| in_method(&format!("{}{}", "{".repeat(n), "}".repeat(n)));
    let deepest = parse(&blocks(MAX_DEPTH - 10));
    assert!(!deepest.is_too_deep() && deepest.errors().is_empty());
    for text in [
        blocks(MAX_DEPTH),
        blocks(10 * MAX_DEPTH),
        in_method(&format!("int x = 1{};", " + 1".repeat(MAX_DEPTH))),
        format!("{}{}", "class A { ".repeat(1001), "}".repeat(1001)),
        format!("{}{}", "enum A { ; ".repeat(1001), "}".repeat(1001)),
    ] {
        let parse = parse(&text);
        assert!(parse.is_too_deep());
        assert!(parse.syntax_node().first_child().is_none());
    }
    assert!(
        !parse(&format!(
            "{}{}",
            "class A { ".repeat(1000),
            "}".repeat(1000)
        ))
        .is_too_deep()
    );
}

#[test]
fn only_the_depth_of_the_tree_limits_the_parser() {
    use merapi_syntax::stack::MAX_DEPTH;
    let levels = MAX_DEPTH - 10;
    for (open, middle, close) in [("a[", "0", "]"), ("() -> ", "null", ""), ("(", "1", ")")] {
        let nested = |n: usize| {
            let text = format!("{}{middle}{}", open.repeat(n), close.repeat(n));
            parse(&format!("class T {{ Object x = {text}; }}"))
        };
        let deepest = nested(levels);
        assert!(!deepest.is_too_deep(), "{open}");
        assert!(deepest.errors().is_empty(), "{open}");
        assert!(nested(MAX_DEPTH).is_too_deep(), "{open}");
    }
}

#[test]
fn disable_line_doc_comments_demotes_them() {
    let kinds = |options: ParseOptions| -> Vec<SyntaxKind> {
        parse_with("/// doc\nclass A {}", options)
            .syntax_node()
            .descendants_with_tokens()
            .filter_map(|element| element.into_token())
            .map(|token| token.kind())
            .collect()
    };
    assert!(kinds(ParseOptions::default()).contains(&DOC_LINE_COMMENT));
    let disabled = kinds(ParseOptions {
        no_line_doc_comments: true,
        ..ParseOptions::default()
    });
    assert!(!disabled.contains(&DOC_LINE_COMMENT));
    assert!(disabled.contains(&LINE_COMMENT));
}
