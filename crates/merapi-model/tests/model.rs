use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use merapi_classfile::{Attribute, ClassFile};
use merapi_jimage::Platform;
use merapi_model::{
    ClassId, ClassSource, ConstValue, FieldLookup, Flags, Model, ModelOptions, ModuleId,
    ModuleInfo, ModuleKind, ModuleOptions, Nesting, ReadUnit, RequiresInfo, SourceModule, Type,
    TypeContext, TypeVarOwner,
};
use merapi_span::Symbol;
use merapi_testkit::jdk::{self, Jdk};

fn jdk_or_skip() -> Option<Jdk> {
    let found = jdk::latest().filter(|j| j.home.join("lib").join("modules").is_file());
    if found.is_none() {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        eprintln!("skipping: no JDK found");
    }
    found
}

fn model(jdk: &Jdk, class_path: Vec<PathBuf>) -> Model {
    Model::new(ModelOptions {
        platform: Some(Platform::current(&jdk.home).unwrap()),
        class_path,
        ..Default::default()
    })
    .unwrap()
}

fn release_model(jdk: &Jdk, release: u32, class_path: Vec<PathBuf>) -> Option<Model> {
    let platform = Platform::release(&jdk.home, release).ok()?;
    Some(
        Model::new(ModelOptions {
            platform: Some(platform),
            class_path,
            ..Default::default()
        })
        .unwrap(),
    )
}

fn run(command: &mut Command) -> String {
    let output = command.output().expect("failed to run JDK tool");
    assert!(
        output.status.success(),
        "{:?} failed: {}",
        command,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("tool output is UTF-8")
}

#[test]
fn model_is_send_and_sync() {
    fn check<T: Send + Sync>() {}
    check::<Model>();
    check::<Type>();
}

#[test]
fn hello_world_lookups() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let start = Instant::now();
    let model = model(&jdk, Vec::new());
    let system = model.find("java/lang/System").expect("java.lang.System");
    assert_eq!(
        model.module_name(model.class_module(system)).as_str(),
        "java.base"
    );
    let out = model
        .find_field(system, "out")
        .unwrap()
        .found()
        .expect("System.out");
    let field = model.field(out).unwrap();
    assert!(
        field
            .flags
            .contains(Flags::PUBLIC | Flags::STATIC | Flags::FINAL)
    );
    assert_eq!(field.descriptor.as_str(), "Ljava/io/PrintStream;");
    let print_stream = field.ty.class_id().unwrap();
    assert_eq!(
        model.class_name(print_stream).as_str(),
        "java/io/PrintStream"
    );
    let println = model.methods_named(print_stream, "println").unwrap();
    let elapsed = start.elapsed();
    let descriptors: BTreeSet<&str> = println
        .iter()
        .map(|&m| model.method(m).unwrap().descriptor.as_str())
        .collect();
    let expected: BTreeSet<&str> = [
        "()V",
        "(Z)V",
        "(C)V",
        "(I)V",
        "(J)V",
        "(F)V",
        "(D)V",
        "([C)V",
        "(Ljava/lang/String;)V",
        "(Ljava/lang/Object;)V",
    ]
    .into_iter()
    .collect();
    assert_eq!(descriptors, expected);
    assert!(println.iter().all(|m| m.class == print_stream));
    eprintln!("hello world lookups: {elapsed:?}");
}

#[test]
fn string_supertypes() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let model = model(&jdk, Vec::new());
    let start = Instant::now();
    let string = model.find("java/lang/String").unwrap();
    let info = model.complete(string).unwrap();
    let supertypes = model.self_and_supertypes(string).unwrap();
    let elapsed = start.elapsed();
    eprintln!("complete String + supertypes: {elapsed:?}");
    assert!(info.flags.contains(Flags::FINAL | Flags::PUBLIC));
    let names: BTreeSet<&str> = supertypes
        .iter()
        .map(|&c| model.class_name(c).as_str())
        .collect();
    for expected in [
        "java/lang/String",
        "java/lang/Object",
        "java/io/Serializable",
        "java/lang/Comparable",
        "java/lang/CharSequence",
    ] {
        assert!(
            names.contains(expected),
            "{expected} missing from {names:?}"
        );
    }
    let object = model.object_class();
    assert_eq!(model.superclass_chain(string).unwrap(), vec![object]);
    let comparable = model.find("java/lang/Comparable").unwrap();
    let char_sequence = model.find("java/lang/CharSequence").unwrap();
    assert!(model.is_subclass(string, comparable).unwrap());
    assert!(model.is_subclass(string, object).unwrap());
    assert!(!model.is_subclass(object, string).unwrap());
    assert!(!model.is_subclass(char_sequence, string).unwrap());
    let comparable_type = info
        .interfaces
        .iter()
        .find(|t| t.class_id() == Some(comparable))
        .unwrap();
    assert_eq!(
        comparable_type.signature(&model),
        "Ljava/lang/Comparable<Ljava/lang/String;>;"
    );
    assert_eq!(
        comparable_type.display(&model),
        "java.lang.Comparable<java.lang.String>"
    );
    assert_eq!(
        comparable_type.erasure(&model).descriptor(&model),
        "Ljava/lang/Comparable;"
    );
}

#[test]
fn field_lookup_through_supertypes() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let model = model(&jdk, Vec::new());
    let integer = model.find("java/lang/Integer").unwrap();
    let max = model
        .find_field(integer, "MAX_VALUE")
        .unwrap()
        .found()
        .unwrap();
    assert_eq!(
        model.field(max).unwrap().constant,
        Some(ConstValue::Int(i32::MAX))
    );
    let hash_map = model.find("java/util/HashMap").unwrap();
    assert_eq!(
        model.find_field(hash_map, "noSuchField").unwrap(),
        FieldLookup::NotFound
    );
    let abstract_map = model.find("java/util/AbstractMap").unwrap();
    let key_set = model
        .find_field(hash_map, "keySet")
        .unwrap()
        .found()
        .unwrap();
    assert_eq!(key_set.class, abstract_map);
    let size = model.methods_named(hash_map, "size").unwrap();
    assert!(size.iter().any(|m| m.class == hash_map));
    assert!(size.iter().any(|m| m.class == abstract_map));
    let map = model.find("java/util/Map").unwrap();
    assert!(size.iter().any(|m| m.class == map));
}

fn raw_signatures(bytes: &[u8]) -> Vec<(String, String)> {
    let cf = ClassFile::parse(bytes).unwrap();
    let cp = &cf.constant_pool;
    let sig = |attrs: merapi_classfile::Attributes<'_>| {
        attrs.iter().find_map(|a| match a.decode(cp).unwrap() {
            Attribute::Signature(i) => Some(cp.utf8(i).unwrap().to_str_lossy().into_owned()),
            _ => None,
        })
    };
    let mut out = Vec::new();
    if let Some(s) = sig(cf.attributes) {
        out.push(("class".to_string(), s));
    }
    for f in cf.fields.iter() {
        if let Some(s) = sig(f.attributes) {
            out.push((format!("field {}", f.name(cp).unwrap()), s));
        }
    }
    for m in cf.methods.iter() {
        if let Some(s) = sig(m.attributes) {
            out.push((
                format!(
                    "method {}{}",
                    m.name(cp).unwrap(),
                    m.descriptor(cp).unwrap()
                ),
                s,
            ));
        }
    }
    out
}

fn model_signatures(model: &Model, class: ClassId) -> Vec<(String, String)> {
    let info = model.complete(class).unwrap();
    let mut out = Vec::new();
    if info.generic_signature {
        out.push(("class".to_string(), model.class_signature(info)));
    }
    for f in info.fields.iter() {
        if f.generic_signature {
            out.push((format!("field {}", f.name), f.ty.signature(model)));
        }
    }
    for m in info.methods.iter() {
        if m.generic_signature {
            out.push((
                format!("method {}{}", m.name, m.descriptor),
                model.method_signature(m),
            ));
        }
    }
    out
}

#[test]
fn generic_signatures_round_trip() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let model = model(&jdk, Vec::new());
    let platform = model.platform().unwrap();
    for name in [
        "java/util/Map",
        "java/util/Map$Entry",
        "java/lang/Comparable",
        "java/lang/Iterable",
        "java/util/function/Function",
        "java/util/HashMap",
        "java/util/Collections",
        "java/util/stream/Collectors",
        "java/lang/Enum",
        "java/lang/Class",
    ] {
        let class = model.find(name).unwrap();
        let bytes = platform.class("java.base", name).unwrap().unwrap();
        let expected = raw_signatures(&bytes);
        assert!(!expected.is_empty(), "{name} has no signatures");
        assert_eq!(model_signatures(&model, class), expected, "{name}");
    }
    let collections = model.find("java/util/Collections").unwrap();
    let max_id = model
        .declared_methods(collections, "max")
        .unwrap()
        .into_iter()
        .find(|&m| model.method(m).unwrap().params.len() == 1)
        .unwrap();
    let max = model.method(max_id).unwrap();
    assert_eq!(
        model.method_signature(max),
        "<T:Ljava/lang/Object;:Ljava/lang/Comparable<-TT;>;>(Ljava/util/Collection<+TT;>;)TT;"
    );
    let Type::TypeVar(t) = max.ret else {
        panic!("max returns {:?}", max.ret);
    };
    assert_eq!(
        model.type_var(t).unwrap().owner,
        TypeVarOwner::Method(max_id)
    );
    assert_eq!(
        max.ret.erasure(&model).descriptor(&model),
        "Ljava/lang/Object;"
    );
}

fn erased_descriptor(model: &Model, params: &[Type], ret: &Type) -> String {
    let erased: Vec<Type> = params.iter().map(|p| p.erasure(model)).collect();
    merapi_model::types::method_descriptor(&erased, &ret.erasure(model), model)
}

fn model_lines(model: &Model, package: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let package = model.lookup_package(ModuleId::UNNAMED, package);
    assert_eq!(
        model.module_name(model.package_module(package)).as_str(),
        "java.base"
    );
    for &name in model.package_classes(package) {
        let class = model.find(name.as_str()).unwrap();
        let info = model
            .complete(class)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let sig = if info.generic_signature {
            model.class_signature(info)
        } else {
            "-".to_string()
        };
        lines.push(format!("class {name} {:x} {sig}", info.flags.access()));
        for f in info.fields.iter() {
            let sig = if f.generic_signature {
                f.ty.signature(model)
            } else {
                "-".to_string()
            };
            lines.push(format!(
                "field {name} {} {} {:x} {sig}",
                f.name,
                f.descriptor,
                f.flags.access()
            ));
            if !f.generic_signature {
                assert_eq!(f.ty.descriptor(model), f.descriptor.as_str());
            }
        }
        for m in info.methods.iter() {
            let sig = if m.generic_signature {
                model.method_signature(m)
            } else {
                "-".to_string()
            };
            lines.push(format!(
                "method {name} {} {} {:x} {sig}",
                m.name,
                m.descriptor,
                m.flags.access()
            ));
            let descriptor_params =
                merapi_classfile::MethodDescriptor::parse(m.descriptor.as_str())
                    .unwrap()
                    .parameters
                    .len();
            if descriptor_params == m.params.len() {
                assert_eq!(
                    erased_descriptor(model, &m.params, &m.ret),
                    m.descriptor.as_str(),
                    "{name}.{}",
                    m.name
                );
            }
        }
    }
    lines
}

#[test]
fn members_match_class_file_api() {
    let Some(jdk) = jdk::discover()
        .into_iter()
        .filter(|j| j.feature >= 24 && j.home.join("lib").join("modules").is_file())
        .max_by_key(|j| j.feature)
    else {
        assert!(std::env::var_os("CI").is_none(), "no JDK 24+ found on CI");
        eprintln!("skipping: no JDK 24+ found");
        return;
    };
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("java")
        .join("Members.java");
    let packages = ["java/lang", "java/util"];
    let expected = run(Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .arg(source)
        .args(packages));
    let model = model(&jdk, Vec::new());
    let start = Instant::now();
    let mut actual = Vec::new();
    for package in packages {
        actual.extend(model_lines(&model, package));
    }
    eprintln!(
        "completed {} classes in {:?}",
        actual.iter().filter(|l| l.starts_with("class ")).count(),
        start.elapsed()
    );
    let expected: Vec<&str> = expected.lines().collect();
    let actual_set: BTreeSet<&str> = actual.iter().map(String::as_str).collect();
    let expected_set: BTreeSet<&str> = expected.iter().copied().collect();
    let missing: Vec<&&str> = expected_set.difference(&actual_set).take(20).collect();
    let extra: Vec<&&str> = actual_set.difference(&expected_set).take(20).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "missing: {missing:#?}\nextra: {extra:#?}"
    );
    assert_eq!(actual.len(), expected.len());
}

#[test]
fn parallel_completion() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let model = model(&jdk, Vec::new());
    let package = model.lookup_package(ModuleId::UNNAMED, "java/util");
    let names: Vec<_> = model.package_classes(package).to_vec();
    assert!(names.len() > 100);
    std::thread::scope(|s| {
        for t in 0..8 {
            let model = &model;
            let names = &names;
            s.spawn(move || {
                for name in names.iter().skip(t).step_by(3) {
                    let class = model.find(name.as_str()).unwrap();
                    model.complete(class).unwrap();
                    model.self_and_supertypes(class).unwrap();
                }
            });
        }
    });
    for name in &names {
        let class = model.find(name.as_str()).unwrap();
        assert!(model.is_completed(class));
    }
}

#[test]
fn modules_and_packages() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let model = model(&jdk, Vec::new());
    assert!(model.is_modular());
    let base = model.module("java.base").unwrap();
    let info = model.module_info(base).unwrap().unwrap();
    assert_eq!(info.name.as_str(), "java.base");
    assert!(
        info.exports
            .iter()
            .any(|e| e.package.as_str() == "java/lang" && e.to.is_empty())
    );
    assert!(
        info.packages
            .iter()
            .any(|p| p.as_str() == "jdk/internal/misc")
    );
    assert!(
        info.uses
            .iter()
            .any(|u| u.as_str() == "java/nio/file/spi/FileSystemProvider")
    );
    let sql = model.module("java.sql").unwrap();
    let sql_info = model.module_info(sql).unwrap().unwrap();
    assert!(
        sql_info
            .requires
            .iter()
            .any(|r| r.module.as_str() == "java.logging" && r.flags.contains(Flags(0x0020)))
    );
    let reads: BTreeSet<&str> = model
        .reads(sql)
        .iter()
        .map(|&m| model.module_name(m).as_str())
        .collect();
    for m in ["java.base", "java.logging", "java.xml"] {
        assert!(reads.contains(m), "java.sql should read {m}: {reads:?}");
    }
    assert_eq!(model.module_kind(ModuleId::UNNAMED), ModuleKind::Unnamed);
    let internal = model.lookup_package(ModuleId::UNNAMED, "jdk/internal/misc");
    assert_eq!(model.package_module(internal), ModuleId::UNNAMED);
    assert!(model.find("jdk/internal/misc/Unsafe").is_none());
    let from_base = model.lookup_package(base, "jdk/internal/misc");
    assert_eq!(model.package_module(from_base), base);
    assert!(model.find_class(base, "jdk/internal/misc/Unsafe").is_some());
    let logging = model.lookup_package(sql, "java/util/logging");
    assert_eq!(
        model.module_name(model.package_module(logging)).as_str(),
        "java.logging"
    );
    assert!(
        model
            .platform_packages()
            .iter()
            .any(|p| p.as_str() == "java/util/concurrent")
    );
}

#[test]
fn release_lookups() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let supported = Platform::supported_releases(&jdk.home).unwrap_or_default();
    if supported.contains(&8) {
        let model = release_model(&jdk, 8, Vec::new()).unwrap();
        assert!(!model.is_modular());
        assert!(model.find("java/lang/Record").is_none());
        let object = model.find("java/lang/Object").unwrap();
        let info = model.complete(object).unwrap();
        assert!(info.superclass.is_none());
        let list = model.find("java/util/List").unwrap();
        assert!(model.methods_named(list, "of").unwrap().is_empty());
        let system = model.find("java/lang/System").unwrap();
        let out = model.find_field(system, "out").unwrap().found().unwrap();
        assert_eq!(
            model.field(out).unwrap().ty.descriptor(&model),
            "Ljava/io/PrintStream;"
        );
    } else {
        eprintln!("skipping --release 8: not supported by {}", jdk.version);
    }
    if supported.contains(&17) {
        let model = release_model(&jdk, 17, Vec::new()).unwrap();
        assert!(model.is_modular());
        let record = model.find("java/lang/Record").unwrap();
        let info = model.complete(record).unwrap();
        assert!(info.flags.contains(Flags::ABSTRACT));
        assert_eq!(
            model.module_name(model.class_module(record)).as_str(),
            "java.base"
        );
        let list = model.find("java/util/List").unwrap();
        assert!(!model.methods_named(list, "of").unwrap().is_empty());
        let list_info = model.complete(list).unwrap();
        assert!(
            !list_info
                .methods
                .iter()
                .any(|m| m.name.as_str() == "reversed")
        );
    }
}

const SOURCES_DIR: &[(&str, &str)] = &[
    (
        "p/A.java",
        "package p; public class A { public int fromDir; }",
    ),
    (
        "p/G.java",
        "package p; public class G<T extends Comparable<T>> { \
           public class I { public T get() { return null; } } \
           public static class N<V> { public V v; } \
           public class J { public J(int count) {} } \
           public class H<Q> { public H(Q q, int n) {} } \
           public Object capture(int base) { String s = \"\"; \
             class C { C(int x) { System.out.println(base + x + s); } } return new C(1); } \
           public enum GE { ONE(java.util.List.of()); GE(java.util.List<String> names) {} } \
           public <U> Object local() { class L { public U u; } return new L(); } \
           public Object anon() { return new Object() {}; } \
           public static final int K = 42; \
           public static final String S = \"hi\"; \
           public static final long BIG = 1L << 40; \
           public void named(int alpha, String beta) {} \
           public void va(String... xs) {} \
           @Deprecated(forRemoval = true) public void old() {} \
           public <X extends Exception> void thrower() throws X {} \
           public void io() throws java.io.IOException {} \
         }",
    ),
    (
        "p/R.java",
        "package p; public record R(int x, java.util.List<String> names) {}",
    ),
    (
        "p/S.java",
        "package p; public sealed interface S permits S1, S2 { default int d() { return 0; } }",
    ),
    (
        "p/S1.java",
        "package p; public final class S1 implements S {}",
    ),
    (
        "p/S2.java",
        "package p; public non-sealed class S2 implements S {}",
    ),
    (
        "p/E.java",
        "package p; public enum E { ONE(1), TWO(2); E(int weight) {} }",
    ),
    (
        "p/F.java",
        "package p; interface FI { int X = 1; } interface FJ { int X = 2; } \
         interface FK extends FI, FJ {} class FBase { public int X; } \
         class FC extends FBase implements FK {} class FD implements FI, FK {}",
    ),
    ("p/package-info.java", "@Deprecated package p;"),
];

const SOURCES_JAR: &[(&str, &str)] = &[
    (
        "p/A.java",
        "package p; public class A { public int fromJar; }",
    ),
    ("p/B.java", "package p; public class B extends A {}"),
    ("p/package-info.java", "@Deprecated package p;"),
];

fn compile(jdk: &Jdk, root: &Path, sources: &[(&str, &str)], out: &Path, extra: &[&str]) {
    let mut files = Vec::new();
    for (path, text) in sources {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        files.push(file);
    }
    std::fs::create_dir_all(out).unwrap();
    run(Command::new(jdk.javac())
        .arg("-d")
        .arg(out)
        .args(extra)
        .args(&files));
}

struct Fixture {
    _temp: tempfile::TempDir,
    dir: PathBuf,
    jar: PathBuf,
}

fn fixture(jdk: &Jdk) -> Fixture {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("classes");
    compile(
        jdk,
        &temp.path().join("src-dir"),
        SOURCES_DIR,
        &dir,
        &["-parameters"],
    );
    let jar_classes = temp.path().join("jar-classes");
    compile(
        jdk,
        &temp.path().join("src-jar"),
        SOURCES_JAR,
        &jar_classes,
        &[],
    );
    let lang = temp.path().join("lang-classes");
    compile(
        jdk,
        &temp.path().join("src-lang"),
        &[(
            "java/lang/Thing.java",
            "package java.lang; public class Thing {}",
        )],
        &lang,
        &["--release", "8"],
    );
    std::fs::create_dir_all(jar_classes.join("java/lang")).unwrap();
    std::fs::copy(
        lang.join("java/lang/Thing.class"),
        jar_classes.join("java/lang/Thing.class"),
    )
    .unwrap();
    let jar = temp.path().join("lib.jar");
    run(Command::new(jdk.tool("jar"))
        .arg("cf")
        .arg(&jar)
        .arg("-C")
        .arg(&jar_classes)
        .arg("."));
    Fixture {
        _temp: temp,
        dir,
        jar,
    }
}

fn has_field(model: &Model, class: ClassId, name: &str) -> bool {
    model.declared_field(class, name).unwrap().is_some()
}

#[test]
fn class_path_precedence() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let f = fixture(&jdk);
    let model = model(&jdk, vec![f.dir.clone(), f.jar.clone()]);
    let a = model.find("p/A").unwrap();
    assert!(matches!(model.source(a), ClassSource::ClassPath(0)));
    assert!(has_field(&model, a, "fromDir"));
    assert!(!has_field(&model, a, "fromJar"));
    let b = model.find("p/B").unwrap();
    assert!(matches!(model.source(b), ClassSource::ClassPath(1)));
    assert_eq!(model.superclass(b).unwrap(), Some(a));
    assert!(model.find("p/Missing").is_none());
    assert!(model.find("java/lang/Thing").is_none());
    let string = model.find("java/lang/String").unwrap();
    assert_eq!(
        model.module_kind(model.class_module(string)),
        ModuleKind::Platform
    );
    let package = model.lookup_package(ModuleId::UNNAMED, "p");
    let classes: Vec<&str> = model
        .package_classes(package)
        .iter()
        .map(|s| s.as_str())
        .collect();
    for expected in ["p/A", "p/B", "p/G", "p/G$I", "p/R", "p/S"] {
        assert!(classes.contains(&expected), "{expected} in {classes:?}");
    }
    assert_eq!(classes.iter().filter(|c| **c == "p/A").count(), 1);

    let reversed = model_with(&jdk, vec![f.jar.clone(), f.dir.clone()]);
    let a = reversed.find("p/A").unwrap();
    assert!(has_field(&reversed, a, "fromJar"));

    if let Some(old) = release_model(&jdk, 8, vec![f.jar.clone()]) {
        let thing = old.find("java/lang/Thing").unwrap();
        assert!(matches!(old.source(thing), ClassSource::ClassPath(0)));
        let string = old.find("java/lang/String").unwrap();
        assert!(matches!(old.source(string), ClassSource::Bytes(_)));
    }
}

fn model_with(jdk: &Jdk, class_path: Vec<PathBuf>) -> Model {
    model(jdk, class_path)
}

#[test]
fn class_file_details() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let f = fixture(&jdk);
    let model = model(&jdk, vec![f.dir.clone()]);
    let g = model.find("p/G").unwrap();
    let g_info = model.complete(g).unwrap();
    assert_eq!(
        model.class_signature(g_info),
        "<T::Ljava/lang/Comparable<TT;>;>Ljava/lang/Object;"
    );
    let t = g_info.type_params[0];
    assert_eq!(model.type_var(t).unwrap().owner, TypeVarOwner::Class(g));
    assert_eq!(
        Type::TypeVar(t).erasure(&model).descriptor(&model),
        "Ljava/lang/Comparable;"
    );

    let i = model.find("p/G$I").unwrap();
    let i_info = model.complete(i).unwrap();
    assert_eq!(i_info.nesting, Nesting::Member { outer: g });
    assert_eq!(i_info.simple_name.as_str(), "I");
    assert!(g_info.member_classes.contains(&i));
    let get = model.declared_methods(i, "get").unwrap()[0];
    assert_eq!(model.method(get).unwrap().ret, Type::TypeVar(t));
    let ctor = model.declared_methods(i, "<init>").unwrap()[0];
    let ctor = model.method(ctor).unwrap();
    assert_eq!(ctor.descriptor.as_str(), "(Lp/G;)V");
    assert!(ctor.params.is_empty());

    let n = model.find("p/G$N").unwrap();
    let n_info = model.complete(n).unwrap();
    assert!(n_info.flags.contains(Flags::STATIC | Flags::PUBLIC));
    let n_ctor = model.declared_methods(n, "<init>").unwrap()[0];
    assert!(model.method(n_ctor).unwrap().params.is_empty());

    let local = model.find("p/G$1L").unwrap();
    let local_info = model.complete(local).unwrap();
    assert_eq!(local_info.nesting, Nesting::Local { enclosing: g });
    let em = local_info.enclosing_method.unwrap();
    assert_eq!(em.class, g);
    assert_eq!(em.method.unwrap().0.as_str(), "local");
    let u = model.declared_field(local, "u").unwrap().unwrap();
    let Type::TypeVar(u) = model.field(u).unwrap().ty else {
        panic!("u is not a type variable");
    };
    let local_method = model.declared_methods(g, "local").unwrap()[0];
    assert_eq!(
        model.type_var(u).unwrap().owner,
        TypeVarOwner::Method(local_method)
    );

    let anon = model.find("p/G$1").unwrap();
    assert_eq!(
        model.complete(anon).unwrap().nesting,
        Nesting::Anonymous { enclosing: g }
    );
    assert_eq!(model.complete(anon).unwrap().nest_host, Some(g));
    assert!(g_info.nest_members.contains(&anon));

    let field = |name: &str| {
        let id = model.declared_field(g, name).unwrap().unwrap();
        model.field(id).unwrap()
    };
    assert_eq!(field("K").constant, Some(ConstValue::Int(42)));
    assert_eq!(field("S").constant, Some(ConstValue::String("hi".into())));
    assert_eq!(field("BIG").constant, Some(ConstValue::Long(1 << 40)));

    let method = |name: &str| {
        let id = model.declared_methods(g, name).unwrap()[0];
        model.method(id).unwrap()
    };
    let names: Vec<&str> = method("named")
        .parameters
        .iter()
        .map(|p| p.name.unwrap().as_str())
        .collect();
    assert_eq!(names, ["alpha", "beta"]);
    assert!(method("va").is_varargs());
    assert!(
        method("old")
            .flags
            .contains(Flags::DEPRECATED | Flags::DEPRECATED_REMOVAL)
    );
    assert!(!method("va").flags.contains(Flags::DEPRECATED));
    let thrower = method("thrower");
    assert!(thrower.signature_throws);
    assert_eq!(
        model.method_signature(thrower),
        "<X:Ljava/lang/Exception;>()V^TX;"
    );
    let io = method("io");
    assert!(!io.generic_signature);
    assert_eq!(io.throws[0].descriptor(&model), "Ljava/io/IOException;");

    let r = model.find("p/R").unwrap();
    let r_info = model.complete(r).unwrap();
    assert!(r_info.flags.contains(Flags::RECORD | Flags::FINAL));
    let components: Vec<(String, String)> = r_info
        .record_components
        .iter()
        .map(|c| (c.name.to_string(), c.ty.signature(&model)))
        .collect();
    assert_eq!(
        components,
        [
            ("x".to_string(), "I".to_string()),
            (
                "names".to_string(),
                "Ljava/util/List<Ljava/lang/String;>;".to_string()
            )
        ]
    );
    assert_eq!(
        model.class_name(r_info.superclass_id().unwrap()).as_str(),
        "java/lang/Record"
    );

    let s = model.find("p/S").unwrap();
    let s_info = model.complete(s).unwrap();
    assert!(s_info.flags.contains(Flags::SEALED | Flags::INTERFACE));
    let permitted: Vec<&str> = s_info
        .permitted_subclasses
        .iter()
        .map(|&c| model.class_name(c).as_str())
        .collect();
    assert_eq!(permitted, ["p/S1", "p/S2"]);
    let d = model.declared_methods(s, "d").unwrap()[0];
    assert!(model.method(d).unwrap().flags.contains(Flags::DEFAULT));
    let s1 = model.find("p/S1").unwrap();
    assert!(model.is_subclass(s1, s).unwrap());

    let e = model.find("p/E").unwrap();
    let e_info = model.complete(e).unwrap();
    assert!(e_info.flags.contains(Flags::ENUM));
    assert_eq!(model.class_signature(e_info), "Ljava/lang/Enum<Lp/E;>;");
    let one = model.declared_field(e, "ONE").unwrap().unwrap();
    assert!(model.field(one).unwrap().flags.contains(Flags::ENUM));
}

struct Fixed;

impl merapi_model::SourceCompleter for Fixed {
    fn complete(
        &self,
        model: &Model,
        class: ClassId,
    ) -> merapi_model::Result<merapi_model::ClassInfo> {
        let object = model.object_class();
        Ok(merapi_model::ClassInfo {
            name: model.class_name(class),
            module: model.class_module(class),
            package: model.class_package(class),
            major_version: 69,
            minor_version: 0,
            flags: Flags::PUBLIC,
            simple_name: "Src".into(),
            nesting: Nesting::TopLevel,
            superclass: Some(Type::class(object)),
            interfaces: Box::new([]),
            type_params: Box::new([]),
            type_vars: Box::new([]),
            generic_signature: false,
            fields: Box::new([]),
            methods: Box::new([]),
            member_classes: Box::new([]),
            member_names: Box::new([]),
            enclosing_method: None,
            nest_host: None,
            nest_members: Box::new([]),
            permitted_subclasses: Box::new([]),
            record_components: Box::new([]),
            source_file: Some("Src.java".into()),
            annotation_types: Box::new([]),
            type_annos: None,
            annotation_meta: Default::default(),
        })
    }
}

#[test]
fn source_definition_shadows_a_located_class_path_class() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let f = fixture(&jdk);
    let model = model(&jdk, vec![f.dir.clone()]);
    let located = model.find("p/A").unwrap();
    assert!(!model.is_defined(ModuleId::UNNAMED, "p/A"));
    let a = model
        .define_class(
            ModuleId::UNNAMED,
            "p/A",
            ClassSource::Source(std::sync::Arc::new(Fixed)),
        )
        .unwrap();
    assert_eq!(a, located);
    assert!(model.is_defined(ModuleId::UNNAMED, "p/A"));
    assert_eq!(
        model.complete(a).unwrap().source_file.unwrap().as_str(),
        "Src.java"
    );
}

#[test]
fn source_definition_after_class_path_completion_gets_a_fresh_entry() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let f = fixture(&jdk);
    let model = model(&jdk, vec![f.dir.clone()]);
    let located = model.find("p/A").unwrap();
    assert!(model.declared_field(located, "fromDir").unwrap().is_some());
    let chain = model.superclass_chain(located).unwrap();
    let formals = model.formals(located);
    let a = model
        .define_class(
            ModuleId::UNNAMED,
            "p/A",
            ClassSource::Source(std::sync::Arc::new(Fixed)),
        )
        .unwrap();
    assert_ne!(a, located);
    assert_eq!(model.find("p/A"), Some(a));
    assert!(model.is_defined(ModuleId::UNNAMED, "p/A"));
    assert!(model.declared_field(a, "fromDir").unwrap().is_none());
    assert!(model.declared_field(located, "fromDir").unwrap().is_some());
    assert_eq!(
        model.complete(a).unwrap().source_file.unwrap().as_str(),
        "Src.java"
    );
    assert_eq!(model.superclass_chain(located).unwrap(), chain);
    assert_eq!(model.formals(located), formals);
    assert_eq!(
        model.superclass_chain(a).unwrap(),
        vec![model.object_class()]
    );
    assert!(
        model
            .define_class(ModuleId::UNNAMED, "p/A", ClassSource::Missing)
            .is_err()
    );
}

#[test]
fn source_classes_take_precedence() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let f = fixture(&jdk);
    let model = model(&jdk, vec![f.dir.clone()]);
    let a = model
        .define_class(
            ModuleId::UNNAMED,
            "p/A",
            ClassSource::Source(std::sync::Arc::new(Fixed)),
        )
        .unwrap();
    assert_eq!(model.find("p/A"), Some(a));
    assert!(model.declared_field(a, "fromDir").unwrap().is_none());
    assert_eq!(
        model.complete(a).unwrap().source_file.unwrap().as_str(),
        "Src.java"
    );
    assert!(
        model
            .define_class(ModuleId::UNNAMED, "p/A", ClassSource::Missing)
            .is_err()
    );
    let bytes: std::sync::Arc<[u8]> = std::fs::read(f.dir.join("p/S1.class")).unwrap().into();
    let s1 = model
        .define_class(ModuleId::UNNAMED, "p/S1", ClassSource::Bytes(bytes))
        .unwrap();
    assert!(model.complete(s1).unwrap().flags.contains(Flags::FINAL));
    let wrong: std::sync::Arc<[u8]> = std::fs::read(f.dir.join("p/S2.class")).unwrap().into();
    let bad = model
        .define_class(ModuleId::UNNAMED, "p/Bad", ClassSource::Bytes(wrong))
        .unwrap();
    assert!(model.complete(bad).is_err());
    for garbage in [&b""[..], b"\xCA\xFE\xBA\xBE\0\0\0\x45\0\x05", &[0xFF; 64]] {
        let id = model
            .define_class(
                ModuleId::UNNAMED,
                &format!("q/Garbage{}", garbage.len()),
                ClassSource::Bytes(garbage.into()),
            )
            .unwrap();
        assert_eq!(
            model.complete(id).unwrap_err().kind,
            merapi_model::ErrorKind::BadClassFile
        );
    }
    let missing = model.enter_class(ModuleId::UNNAMED, "q/Nope");
    assert_eq!(
        model.complete(missing).unwrap_err().kind,
        merapi_model::ErrorKind::NotFound
    );
}

#[test]
fn source_defined_after_failed_lookup() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let model = model(&jdk, Vec::new());
    assert!(model.find("q/Late").is_none());
    let late = model.enter_class(ModuleId::UNNAMED, "q/Late");
    assert_eq!(
        model.complete(late).unwrap_err().kind,
        merapi_model::ErrorKind::NotFound
    );
    let defined = model
        .define_class(
            ModuleId::UNNAMED,
            "q/Late",
            ClassSource::Source(std::sync::Arc::new(Fixed)),
        )
        .unwrap();
    assert_eq!(defined, late);
    assert_eq!(model.find("q/Late"), Some(late));
    assert!(model.is_completed(late) || model.complete(late).is_ok());
    assert!(model.complete(late).is_ok());
    let string = model.find("java/lang/String").unwrap();
    assert!(
        model
            .define_class(
                model.class_module(string),
                "java/lang/String",
                ClassSource::Missing
            )
            .is_err()
    );
}

#[test]
fn descriptor_owner_precedes_source_definition_in_unexported_module() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let src = temp.path().join("src");
    std::fs::create_dir_all(src.join("p")).unwrap();
    std::fs::write(src.join("p/Foo.java"), "package p; public class Foo {}\n").unwrap();
    let info = ModuleInfo {
        name: Symbol::intern("m"),
        flags: Flags::default(),
        version: None,
        requires: Box::new([]),
        exports: Box::new([]),
        opens: Box::new([]),
        uses: Box::new([]),
        provides: Box::new([]),
        packages: Box::new([Symbol::intern("p")]),
        main_class: None,
        resolution: 0,
        since: None,
    };
    let model = Model::new(ModelOptions {
        platform: Some(Platform::current(&jdk.home).unwrap()),
        modules: ModuleOptions {
            source_modules: vec![SourceModule {
                name: "m".to_string(),
                info,
                source_dirs: vec![src],
                packages: vec!["p".to_string()],
                root: true,
                output: None,
                info_from_class: false,
            }],
            ..Default::default()
        },
        ..Default::default()
    })
    .unwrap();
    let m = model.module("m").unwrap();
    let owner = model
        .define_class(
            m,
            "p/Owner",
            ClassSource::Source(std::sync::Arc::new(Fixed)),
        )
        .unwrap();
    let entered = model.enter_class_in(Some(owner), "p/Foo");
    assert_eq!(model.class_module(entered), m);
    let defined = model
        .define_class(m, "p/Foo", ClassSource::Source(std::sync::Arc::new(Fixed)))
        .unwrap();
    assert_eq!(defined, entered);
    assert_eq!(model.enter_class(m, "p/Foo"), defined);
    assert_ne!(model.enter_class(ModuleId::UNNAMED, "p/Foo"), defined);
}

#[test]
fn descriptor_owner_in_unnamed_prefers_visible_package() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    compile(
        &jdk,
        &temp.path().join("src-named"),
        &[
            ("module-info.java", "module modn { exports p; }\n"),
            ("p/A.java", "package p; public class A {}\n"),
        ],
        &temp.path().join("mp/modn"),
        &[],
    );
    compile(
        &jdk,
        &temp.path().join("src-cp"),
        &[("p/A.java", "package p; public class A {}\n")],
        &temp.path().join("cp"),
        &[],
    );
    let model = Model::new(ModelOptions {
        platform: Some(Platform::current(&jdk.home).unwrap()),
        class_path: vec![temp.path().join("cp")],
        modules: ModuleOptions {
            module_path: vec![temp.path().join("mp")],
            add_modules: vec!["modn".to_string()],
            ..Default::default()
        },
        ..Default::default()
    })
    .unwrap();
    let modn = model.module("modn").unwrap();
    let owner = model
        .define_class(
            ModuleId::UNNAMED,
            "o/Owner",
            ClassSource::Source(std::sync::Arc::new(Fixed)),
        )
        .unwrap();
    let entered = model.enter_class_in(Some(owner), "p/A");
    assert_eq!(model.class_module(entered), modn);
    assert!(model.exists(entered));
}

#[test]
fn package_clash_resolution_uses_second_readable_module() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    compile(
        &jdk,
        &temp.path().join("src-a"),
        &[
            ("module-info.java", "module a { exports p; }\n"),
            ("p/A.java", "package p; public class A {}\n"),
        ],
        &temp.path().join("mp/a"),
        &[],
    );
    compile(
        &jdk,
        &temp.path().join("src-b"),
        &[
            ("module-info.java", "module b { exports p; }\n"),
            ("p/B.java", "package p; public class B {}\n"),
        ],
        &temp.path().join("mp/b"),
        &[],
    );
    let src_c = temp.path().join("src-c");
    std::fs::create_dir_all(src_c.join("q")).unwrap();
    std::fs::write(src_c.join("q/C.java"), "package q; public class C {}\n").unwrap();
    let info = ModuleInfo {
        name: Symbol::intern("c"),
        flags: Flags::default(),
        version: None,
        requires: Box::new([
            RequiresInfo {
                module: Symbol::intern("a"),
                flags: Flags::default(),
                version: None,
            },
            RequiresInfo {
                module: Symbol::intern("b"),
                flags: Flags::default(),
                version: None,
            },
        ]),
        exports: Box::new([]),
        opens: Box::new([]),
        uses: Box::new([]),
        provides: Box::new([]),
        packages: Box::new([Symbol::intern("q")]),
        main_class: None,
        resolution: 0,
        since: None,
    };
    let model = Model::new(ModelOptions {
        platform: Some(Platform::current(&jdk.home).unwrap()),
        modules: ModuleOptions {
            module_path: vec![temp.path().join("mp")],
            source_modules: vec![SourceModule {
                name: "c".to_string(),
                info,
                source_dirs: vec![src_c],
                packages: vec!["q".to_string()],
                root: true,
                output: None,
                info_from_class: false,
            }],
            ..Default::default()
        },
        ..Default::default()
    })
    .unwrap();
    let a = model.module("a").unwrap();
    let b = model.module("b").unwrap();
    let c = model.module("c").unwrap();
    let clash = vec![(Symbol::intern("p"), a, b)];
    assert_eq!(model.visible_package_clashes(c, false), clash);
    assert_eq!(
        model.visible_package_clashes(ModuleId::UNNAMED, false),
        clash
    );
    let a_class = model.enter_class(c, "p/A");
    assert_eq!(model.class_module(a_class), a);
    assert!(model.exists(a_class));
    let b_class = model.enter_class(c, "p/B");
    assert_eq!(model.class_module(b_class), b);
    assert!(model.exists(b_class));
    let unnamed_b = model.enter_class(ModuleId::UNNAMED, "p/B");
    assert_eq!(model.class_module(unnamed_b), b);
    assert!(model.exists(unnamed_b));
}

#[test]
fn define_class_ignores_requester_aliases() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let model = model(&jdk, Vec::new());
    let string = model.find("java/lang/String").unwrap();
    let base = model.module("java.base").unwrap();
    assert_eq!(model.class_module(string), base);
    let shadow = model
        .define_class(
            ModuleId::UNNAMED,
            "java/lang/String",
            ClassSource::Source(std::sync::Arc::new(Fixed)),
        )
        .unwrap();
    assert_ne!(shadow, string);
    assert_eq!(model.class_module(shadow), ModuleId::UNNAMED);
    assert_eq!(model.find("java/lang/String"), Some(string));
    assert!(matches!(model.source(string), ClassSource::Platform));
}

#[test]
fn method_parameters_align_with_parameter_types() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let f = fixture(&jdk);
    let model = model(&jdk, vec![f.dir.clone()]);
    let names = |class: &str| {
        let class = model.find(class).unwrap();
        let ctor = model.declared_methods(class, "<init>").unwrap()[0];
        let ctor = model.method(ctor).unwrap();
        assert_eq!(ctor.params.len(), ctor.parameters.len());
        ctor.parameters
            .iter()
            .map(|p| p.name.map(|n| n.to_string()))
            .collect::<Vec<_>>()
    };
    let some = |n: &[&str]| n.iter().map(|n| Some(n.to_string())).collect::<Vec<_>>();
    assert_eq!(names("p/G$J"), some(&["count"]));
    assert!(names("p/G$I").is_empty());
    assert_eq!(names("p/E"), some(&["weight"]));
    assert_eq!(names("p/G$GE"), some(&["names"]));
    assert_eq!(names("p/G$H"), some(&["q", "n"]));
    assert_eq!(names("p/G$1C"), some(&["x"]));
    let g = model.find("p/G").unwrap();
    let va = model.declared_methods(g, "va").unwrap()[0];
    assert!(model.method(va).unwrap().parameters.len() == 1);
    let string = model.find("java/lang/String").unwrap();
    let length = model.declared_methods(string, "length").unwrap()[0];
    assert!(model.method(length).unwrap().parameters.is_empty());
}

#[test]
fn ambiguous_fields_from_superinterfaces() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let f = fixture(&jdk);
    let model = model(&jdk, vec![f.dir.clone()]);
    let fc = model.find("p/FC").unwrap();
    let fbase = model.find("p/FBase").unwrap();
    match model.find_field(fc, "X").unwrap() {
        FieldLookup::Ambiguous(a, b) => {
            assert_eq!(a.class, fbase);
            assert_ne!(b.class, fbase);
        }
        other => panic!("expected ambiguity, got {other:?}"),
    }
    let fd = model.find("p/FD").unwrap();
    assert!(matches!(
        model.find_field(fd, "X").unwrap(),
        FieldLookup::Ambiguous(..)
    ));
    let fbase_x = model.find_field(fbase, "X").unwrap();
    assert!(matches!(fbase_x, FieldLookup::Found(_)));
}

#[test]
fn package_info_lookup_is_consistent() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let f = fixture(&jdk);
    for entry in [&f.dir, &f.jar] {
        let model = model(&jdk, vec![entry.clone()]);
        let info = model
            .find("p/package-info")
            .unwrap_or_else(|| panic!("package-info in {}", entry.display()));
        assert!(
            model
                .complete(info)
                .unwrap()
                .flags
                .contains(Flags::INTERFACE)
        );
        let package = model.lookup_package(ModuleId::UNNAMED, "p");
        assert!(
            !model
                .package_classes(package)
                .iter()
                .any(|c| c.as_str() == "p/package-info")
        );
    }
}

#[test]
fn unreadable_class_path_entries_are_skipped() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let f = fixture(&jdk);
    let bad = f.dir.parent().unwrap().join("bad.jar");
    std::fs::write(&bad, b"not a zip file").unwrap();
    let model = model(
        &jdk,
        vec![bad.clone(), f.dir.clone(), f.dir.join("missing")],
    );
    assert_eq!(model.bad_class_path().len(), 1);
    assert_eq!(model.bad_class_path()[0].0, bad);
    let a = model.find("p/A").unwrap();
    assert!(matches!(model.source(a), ClassSource::ClassPath(0)));
}

#[test]
fn jar_entry_with_lying_size_is_rejected() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    use std::io::Write;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("lying.jar");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    writer
        .start_file(
            "q/Big.class",
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .unwrap();
    writer.write_all(b"\xCA\xFE\xBA\xBE").unwrap();
    writer.finish().unwrap();
    let mut bytes = std::fs::read(&path).unwrap();
    let central = bytes
        .windows(4)
        .position(|w| w == [0x50, 0x4b, 0x01, 0x02])
        .unwrap();
    bytes[central + 24..central + 28].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
    bytes[22..26].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
    std::fs::write(&path, &bytes).unwrap();
    let model = model(&jdk, vec![path]);
    let big = model.find("q/Big").unwrap();
    assert!(model.complete(big).is_err());
}

struct PanicsOnce(std::sync::atomic::AtomicBool);

impl merapi_model::SourceCompleter for PanicsOnce {
    fn complete(
        &self,
        model: &Model,
        class: ClassId,
    ) -> merapi_model::Result<merapi_model::ClassInfo> {
        if !self.0.swap(true, std::sync::atomic::Ordering::SeqCst) {
            panic!("completer failure");
        }
        merapi_model::SourceCompleter::complete(&Fixed, model, class)
    }
}

#[test]
fn completion_guard_unwinds_on_panic() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let model = model(&jdk, Vec::new());
    let class = model
        .define_class(
            ModuleId::UNNAMED,
            "q/Flaky",
            ClassSource::Source(std::sync::Arc::new(PanicsOnce(
                std::sync::atomic::AtomicBool::new(false),
            ))),
        )
        .unwrap();
    let first = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        model.complete(class).is_ok()
    }));
    assert!(first.is_err());
    assert!(model.complete(class).is_ok());
}

#[test]
fn object_class_signature_has_no_superclass() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let model = model(&jdk, Vec::new());
    let object = model.complete(model.object_class()).unwrap();
    assert_eq!(model.class_signature(object), "");
    let comparable = model.find("java/lang/Comparable").unwrap();
    let info = model.complete(comparable).unwrap();
    assert!(info.is_interface());
    assert_eq!(
        model.class_signature(info),
        "<T:Ljava/lang/Object;>Ljava/lang/Object;"
    );
    let mut stripped = info.clone();
    stripped.superclass = None;
    assert_eq!(
        model.class_signature(&stripped),
        "<T:Ljava/lang/Object;>Ljava/lang/Object;"
    );
}

fn newer_lib(jdk: &Jdk, root: &Path, sources: &[(&str, &str)], newer: &[&str]) -> PathBuf {
    let out = root.join("lib");
    compile(jdk, &root.join("src"), sources, &out, &[]);
    for name in newer {
        let path = out.join(format!("{name}.class"));
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[6..8].copy_from_slice(&(jdk.feature as u16 + 45).to_be_bytes());
        std::fs::write(&path, bytes).unwrap();
    }
    out
}

type CacheOp<'a> = &'a dyn Fn(&Model, ClassId);

fn newer_key_after_cache_hit(
    jdk: &Jdk,
    lib: &Path,
    class: &str,
    newer: &str,
    op: CacheOp<'_>,
) -> u64 {
    let model = model(jdk, vec![lib.to_path_buf()]);
    model.set_max_class_major(jdk.feature as u16 + 44);
    model.enable_read_tracking();
    let id = model.find(class).unwrap();
    for index in [5, 1] {
        let _read = ReadUnit::enter_phase(&model, 2, index);
        op(&model, id);
    }
    model
        .take_newer_classfiles()
        .into_iter()
        .find(|(_, path, _)| path.ends_with(format!("{newer}.class")))
        .map(|(key, _, _)| key)
        .unwrap()
}

#[test]
fn model_cache_hits_record_newer_class_file_reads() {
    let Some(jdk) = jdk_or_skip() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let lib = newer_lib(
        &jdk,
        temp.path(),
        &[
            (
                "q/Outer.java",
                "package q; public class Outer<T> { public class In<U> {} }",
            ),
            (
                "q/N.java",
                "package q; public class N { public void nm() {} }",
            ),
            ("q/Y.java", "package q; public class Y extends N {}"),
        ],
        &["q/Outer", "q/N"],
    );
    let first = 1 << 4 | 2;
    let ops: [(&str, &str, &str, CacheOp); 6] = [
        ("formals", "q/Outer$In", "Outer", &|m, c| drop(m.formals(c))),
        ("declared_type", "q/Outer$In", "Outer", &|m, c| {
            drop(m.declared_type(c))
        }),
        ("methods_named", "q/Y", "N", &|m, c| {
            drop(m.methods_named(c, "nm"))
        }),
        ("superclass_chain", "q/Y", "N", &|m, c| {
            drop(m.superclass_chain(c))
        }),
        ("self_and_supertypes", "q/Y", "N", &|m, c| {
            drop(m.self_and_supertypes(c))
        }),
        ("is_subclass", "q/Y", "N", &|m, c| {
            drop(m.is_subclass(c, m.object_class()))
        }),
    ];
    for (name, class, newer, op) in ops {
        assert_eq!(
            newer_key_after_cache_hit(&jdk, &lib, class, newer, op),
            first,
            "{name}"
        );
    }
}

#[test]
fn only_constants_missing_from_the_release_track_the_class_file_reads() {
    let Some(jdk) = jdk_or_skip() else { return };
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("Kept.java");
    let text = "import java.lang.annotation.*;
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE) @interface Kept { }
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.MODULE) @interface Lost { }";
    std::fs::write(&source, text).unwrap();
    let mut javac = Command::new(jdk.javac());
    run(javac
        .args(["--release", "9", "-d"])
        .arg(work.path())
        .arg(&source));
    for (name, tracked) in [("Kept", false), ("Lost", true)] {
        let Some(model) = release_model(&jdk, 8, vec![work.path().to_path_buf()]) else {
            return;
        };
        model.enable_classfile_lint(false, 21, true);
        let class = model.find_class(ModuleId::UNNAMED, name).unwrap();
        model.complete(class).unwrap();
        assert_eq!(model.completion_reads_tracked(), tracked, "{name}");
    }
}
