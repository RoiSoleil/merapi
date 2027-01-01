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
        ..Default::default()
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
            module: merapi_model::ModuleId::UNNAMED,
        }],
        CheckOptions {
            major_version,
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
            string_concat_inline: false,
            save_parameter_names: false,
            module_version: None,
            explicit_files: usize::MAX,
            use_before_decl_warning: false,
        },
    );
    assert!(entered.diagnostics.is_empty());
    let db = entered.sources.clone();
    assert!(db.complete_all(&model).is_empty());
    let opts = CodegenOptions {
        major_version,
        parameters: false,
        lines: true,
        vars: true,
        source: true,
        value_classes: false,
        string_concat_inline: false,
        ecj: false,
        javac: 27,
        separate_names: false,
    };
    let source_file = sources.get(file);
    let types = merapi_check::types::Types::new(&model, &db.syms);
    let mut out = Vec::new();
    for i in 0..db.classes().len() {
        let Some(a) = merapi_check::attribute(&model, None, &db, i) else {
            continue;
        };
        assert!(a.diagnostics.is_empty(), "{:?}", a.diagnostics);
        for unit in &a.units {
            out.push(merapi_codegen::generate(&types, unit, &source_file, &opts).unwrap());
        }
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

fn method_code(bytes: &[u8], method: &str) -> Vec<u8> {
    let cf = ClassFile::parse(bytes).unwrap();
    let cp = &cf.constant_pool;
    let m = cf
        .methods
        .iter()
        .find(|m| m.name(cp).unwrap() == method)
        .unwrap();
    m.code(cp).unwrap().unwrap().code.to_vec()
}

#[test]
fn if_without_else_has_no_goto() {
    let Some(classes) = compile(
        "class A { int f(int x) { int r = 0; if (x > 0) r = 1; if (x > 1) { r += 2; } return r; } }",
        69,
    ) else {
        return;
    };
    let code = method_code(&classes[0], "f");
    assert!(!code.contains(&0xa7), "{code:x?}");
}

#[test]
fn indy_concat_splits_at_200_slots() {
    let terms: Vec<String> = (0..150).map(|i| format!("l{}", i % 3)).collect();
    let src = format!(
        "class A {{ String f(long l0, long l1, long l2) {{ return \"\" + {}; }} }}",
        terms.join(" + ")
    );
    let Some(classes) = compile(&src, 69) else {
        return;
    };
    let code = method_code(&classes[0], "f");
    let indy = code
        .windows(5)
        .filter(|w| w[0] == 0xba && w[3] == 0 && w[4] == 0)
        .count();
    assert_eq!(indy, 3, "{code:x?}");
}

fn code_attr(bytes: &[u8], method: &str, attr: &str) -> Vec<u8> {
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
        .find(|a| a.name(cp).unwrap() == attr)
        .map(|a| a.data.to_vec())
        .unwrap_or_default()
}

#[test]
fn block_end_lines_and_frames_follow_javac() {
    let src = "class A {\n    static int m(java.util.List<String> l, int n) {\n        int total = 0;\n        for (String s : l) {\n            int len = s.length();\n            total += len;\n        }\n        if (n > 2) {\n            int a = n * 2;\n            total += a;\n        } else {\n            total--;\n        }\n        return total;\n    }\n}\n";
    let Some(classes) = compile(src, 65) else {
        return;
    };
    let table: Vec<u16> = code_attr(&classes[0], "m", "LineNumberTable")
        .chunks(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    let lines: Vec<u16> = table[1..].chunks(2).map(|e| e[1]).collect();
    assert_eq!(lines, [3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14]);
    let frames = code_attr(&classes[0], "m", "StackMapTable");
    assert_eq!(&frames[..3], [0, 4, 253]);
    assert_eq!(frames[9], 250);
}
