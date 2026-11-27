use merapi_check::{CheckOptions, ParsedFile};
use merapi_classfile::ClassFile;
use merapi_codegen::CodegenOptions;
use merapi_jimage::Platform;
use merapi_model::{Model, ModelOptions};
use merapi_span::SourceMap;
use merapi_testkit::jdk;

fn compile(source: &str, major_version: u16) -> Option<Vec<Vec<u8>>> {
    let jdk = jdk::latest()?;
    let model = Model::new(ModelOptions {
        platform: Some(Platform::current(&jdk.home).ok()?),
        class_path: Vec::new(),
    })
    .ok()?;
    let sources = SourceMap::new();
    let file = sources.add("A.java", source);
    let (green, _, _) = merapi_syntax::parse(source).into_parts();
    let entered = merapi_check::enter(
        &model,
        vec![ParsedFile {
            file,
            path: "A.java".into(),
            green,
        }],
        CheckOptions { major_version },
    );
    assert!(entered.diagnostics.is_empty());
    let db = entered.sources.clone();
    assert!(db.complete_all(&model).is_empty());
    let opts = CodegenOptions {
        major_version,
        lines: true,
        vars: true,
        source: true,
    };
    let source_file = sources.get(file);
    let mut out = Vec::new();
    for i in 0..db.classes().len() {
        let a = merapi_check::attribute(&model, &db, i).unwrap();
        assert!(a.diagnostics.is_empty(), "{:?}", a.diagnostics);
        out.push(merapi_codegen::generate(&model, &a.unit, &source_file, &opts).unwrap());
    }
    Some(out)
}

fn method_attrs(bytes: &[u8], method: &str) -> Vec<String> {
    let cf = ClassFile::parse(bytes).unwrap();
    let cp = &cf.constant_pool;
    let m = cf
        .methods
        .iter()
        .find(|m| m.name(cp).unwrap() == method)
        .unwrap();
    let code = m.code(cp).unwrap().unwrap();
    code.attributes
        .iter()
        .map(|a| a.name(cp).unwrap().to_string())
        .collect()
}

#[test]
fn class_shape_and_version() {
    let Some(classes) = compile(
        "public class A { static final int K = 3; int f; static int s = 4; public static void main(String[] a) {} }",
        65,
    ) else {
        return;
    };
    let cf = ClassFile::parse(&classes[0]).unwrap();
    assert_eq!(cf.major_version, 65);
    assert_eq!(cf.access_flags, 0x0021);
    let cp = &cf.constant_pool;
    let methods: Vec<String> = cf
        .methods
        .iter()
        .map(|m| m.name(cp).unwrap().to_string())
        .collect();
    assert_eq!(methods, ["<init>", "main", "<clinit>"]);
    let k = cf.fields.iter().next().unwrap();
    assert!(k.attribute(cp, "ConstantValue").is_some());
    assert!(cf.attribute("SourceFile").is_some());
}

#[test]
fn frames_only_where_jumps_land() {
    let Some(classes) = compile(
        "class A { int straight(int x) { return x + 1; } int loop(int n) { int s = 0; for (int i = 0; i < n; i++) s += i; return s; } }",
        69,
    ) else {
        return;
    };
    let straight = method_attrs(&classes[0], "straight");
    assert!(!straight.contains(&"StackMapTable".to_string()));
    let looped = method_attrs(&classes[0], "loop");
    assert!(looped.contains(&"StackMapTable".to_string()));
    assert!(looped.contains(&"LineNumberTable".to_string()));
    assert!(looped.contains(&"LocalVariableTable".to_string()));
}

#[test]
fn string_concat_strategy_follows_target() {
    let src = "class A { String f(int x) { return \"x=\" + x; } }";
    let Some(modern) = compile(src, 69) else {
        return;
    };
    let cf = ClassFile::parse(&modern[0]).unwrap();
    assert!(cf.attribute("BootstrapMethods").is_some());
    assert!(cf.attribute("InnerClasses").is_some());
    let legacy = compile(src, 52).unwrap();
    let cf = ClassFile::parse(&legacy[0]).unwrap();
    assert!(cf.attribute("BootstrapMethods").is_none());
}
