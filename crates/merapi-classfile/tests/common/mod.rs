#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

use merapi_classfile::{
    Annotation, Attribute, Attributes, ClassFile, ClassSignature, ConstantPool, ElementValue,
    FieldType, MethodDescriptor, MethodSignature, ReferenceTypeSignature, Result, StackMapFrame,
    TargetInfo,
};

#[derive(Default, Debug)]
pub struct Counts {
    pub classes: usize,
    pub members: usize,
    pub attributes: usize,
    pub instructions: usize,
    pub frames: usize,
    pub annotations: usize,
}

fn element(cp: &ConstantPool<'_>, v: &ElementValue<'_>, c: &mut Counts) -> Result<()> {
    match v {
        ElementValue::Const { index, .. } => {
            cp.get(*index)?;
        }
        ElementValue::Enum {
            type_name,
            const_name,
        } => {
            cp.utf8(*type_name)?;
            cp.utf8(*const_name)?;
        }
        ElementValue::Class(i) => {
            cp.utf8(*i)?;
        }
        ElementValue::Annotation(a) => annotation(cp, a, c)?,
        ElementValue::Array(values) => {
            for v in values.iter() {
                element(cp, &v?, c)?;
            }
        }
    }
    Ok(())
}

fn annotation(cp: &ConstantPool<'_>, a: &Annotation<'_>, c: &mut Counts) -> Result<()> {
    c.annotations += 1;
    cp.utf8(a.type_index)?;
    for p in a.elements.iter() {
        let p = p?;
        cp.utf8(p.name_index)?;
        element(cp, &p.value, c)?;
    }
    Ok(())
}

fn signature(text: &str, kind: u8) {
    match kind {
        0 => {
            let _ = ClassSignature::parse(text);
        }
        1 => {
            let _ = MethodSignature::parse(text);
        }
        _ => {
            let _ = ReferenceTypeSignature::parse_field(text);
        }
    }
}

pub fn attributes(
    cp: &ConstantPool<'_>,
    attrs: Attributes<'_>,
    kind: u8,
    c: &mut Counts,
) -> Result<()> {
    for raw in attrs.iter() {
        c.attributes += 1;
        match raw.decode(cp)? {
            Attribute::Code(code) => {
                for i in code.instructions() {
                    i?;
                    c.instructions += 1;
                }
                for h in code.exception_table.iter() {
                    if h.catch_type != 0 {
                        cp.class_name(h.catch_type)?;
                    }
                }
                attributes(cp, code.attributes, 3, c)?;
            }
            Attribute::StackMapTable(frames) => {
                for f in frames.iter() {
                    match f? {
                        StackMapFrame::Append { locals, .. } => {
                            locals.to_vec()?;
                        }
                        StackMapFrame::Full { locals, stack, .. } => {
                            locals.to_vec()?;
                            stack.to_vec()?;
                        }
                        _ => {}
                    }
                    c.frames += 1;
                }
            }
            Attribute::Signature(i) => {
                if let Some(s) = cp.utf8(i)?.to_str() {
                    signature(&s, kind);
                }
            }
            Attribute::RuntimeVisibleAnnotations(s) | Attribute::RuntimeInvisibleAnnotations(s) => {
                for a in s.iter() {
                    annotation(cp, &a?, c)?;
                }
            }
            Attribute::RuntimeVisibleParameterAnnotations(s)
            | Attribute::RuntimeInvisibleParameterAnnotations(s) => {
                for p in s.iter() {
                    for a in p?.iter() {
                        annotation(cp, &a?, c)?;
                    }
                }
            }
            Attribute::RuntimeVisibleTypeAnnotations(s)
            | Attribute::RuntimeInvisibleTypeAnnotations(s) => {
                for a in s.iter() {
                    let a = a?;
                    if let TargetInfo::LocalVar(t) = a.target_info {
                        let _ = t.iter().count();
                    }
                    annotation(cp, &a.annotation, c)?;
                }
            }
            Attribute::AnnotationDefault(v) => element(cp, &v, c)?,
            Attribute::BootstrapMethods(s) => {
                for b in s.iter() {
                    let b = b?;
                    cp.get(b.method_ref)?;
                    for a in b.arguments.iter() {
                        cp.get(a)?;
                    }
                }
            }
            Attribute::Module(m) => {
                cp.module_name(m.name)?;
                for e in m.exports.iter().chain(m.opens.iter()) {
                    cp.package_name(e?.package)?;
                }
                for p in m.provides.iter() {
                    cp.class_name(p?.service)?;
                }
            }
            Attribute::Record(s) => {
                for r in s.iter() {
                    let r = r?;
                    cp.utf8(r.name)?;
                    attributes(cp, r.attributes, 2, c)?;
                }
            }
            Attribute::InnerClasses(t) => {
                for e in t.iter() {
                    cp.class_name(e.inner_class)?;
                }
            }
            Attribute::LocalVariableTable(t) | Attribute::LocalVariableTypeTable(t) => {
                for v in t.iter() {
                    cp.utf8(v.name)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

pub fn walk(bytes: &[u8]) -> Result<Counts> {
    let cf = ClassFile::parse(bytes)?;
    let cp = &cf.constant_pool;
    let mut c = Counts {
        classes: 1,
        ..Counts::default()
    };
    for _ in cp.iter() {}
    cf.name()?;
    cf.super_name()?;
    for i in cf.interface_names() {
        i?;
    }
    for (members, method) in [(&cf.fields, false), (&cf.methods, true)] {
        for m in members.iter() {
            c.members += 1;
            m.name(cp)?;
            if let Some(d) = m.descriptor(cp)?.to_str() {
                if method {
                    let _ = MethodDescriptor::parse(&d);
                } else {
                    let _ = FieldType::parse(&d);
                }
            }
            attributes(cp, m.attributes, if method { 1 } else { 2 }, &mut c)?;
        }
    }
    attributes(cp, cf.attributes, 0, &mut c)?;
    Ok(c)
}

pub fn class_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "class") {
                    out.push(p);
                }
            }
        }
    }
    out.sort();
    out
}

pub struct Corpus {
    pub dir: tempfile::TempDir,
    pub outputs: Vec<(PathBuf, Option<String>)>,
}

fn java_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/java")
}

fn compile(javac: &Path, out: &Path, args: &[&str], sources: &[PathBuf]) -> bool {
    let status = Command::new(javac)
        .arg("-g")
        .arg("-parameters")
        .arg("-nowarn")
        .arg("-XDsuppressNotes")
        .args(args)
        .arg("-d")
        .arg(out)
        .args(sources)
        .output();
    matches!(status, Ok(o) if o.status.success())
}

type Variant<'a> = (
    String,
    PathBuf,
    Vec<&'static str>,
    &'a [PathBuf],
    Option<&'static str>,
);

pub fn compile_corpus() -> Option<Corpus> {
    let jdks = merapi_testkit::jdk::discover();
    let latest = merapi_testkit::jdk::latest()?;
    let dir = tempfile::tempdir().ok()?;
    let base = vec![java_dir().join("base/corpus/Main.java")];
    let modern: Vec<PathBuf> = ["module-info.java", "modern/Modern.java", "modern/Task.java"]
        .iter()
        .map(|p| java_dir().join("modern").join(p))
        .collect();
    let mut outputs = Vec::new();
    let mut variants: Vec<Variant<'_>> = Vec::new();
    for jdk in &jdks {
        variants.push((
            format!("base-{}", jdk.feature),
            jdk.javac(),
            vec![],
            &base,
            Some("corpus.Main"),
        ));
        if jdk.feature >= 21 {
            variants.push((
                format!("modern-{}", jdk.feature),
                jdk.javac(),
                vec![],
                &modern,
                Some("modern.Modern"),
            ));
        }
    }
    variants.push((
        "base-release8".into(),
        latest.javac(),
        vec!["--release", "8"],
        &base,
        Some("corpus.Main"),
    ));
    let compiled: Vec<(PathBuf, Option<&'static str>, bool, String)> =
        std::thread::scope(|scope| {
            let handles: Vec<_> = variants
                .into_iter()
                .map(|(name, javac, args, sources, main)| {
                    let out = dir.path().join(&name);
                    scope.spawn(move || {
                        let ok = compile(&javac, &out, &args, sources);
                        (out, main, ok, name)
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
    for (out, main, ok, name) in compiled {
        if ok {
            outputs.push((out, main.map(String::from)));
        } else {
            eprintln!("variant {name} did not compile");
        }
    }
    Some(Corpus { dir, outputs })
}

fn corpus_jdk() -> Option<merapi_testkit::Jdk> {
    let mut jdks = merapi_testkit::jdk::discover();
    if let Some(jdk) = merapi_testkit::jdk::latest() {
        jdks.push(jdk);
    }
    jdks.into_iter().max_by_key(|jdk| jdk.feature)
}

pub fn run_main(classes: &Path, main: &str) -> Option<String> {
    let jdk = corpus_jdk()?;
    let o = Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .arg("-Xverify:all")
        .arg("-cp")
        .arg(classes)
        .arg(main)
        .output()
        .ok()?;
    Some(
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        )
        .replace("\r\n", "\n"),
    )
}

pub fn javap_errors(paths: &[PathBuf]) -> Option<String> {
    let jdk = corpus_jdk()?;
    let o = Command::new(jdk.javap())
        .arg("-v")
        .arg("-p")
        .arg("-c")
        .args(paths)
        .output()
        .ok()?;
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    let mut errors = String::new();
    if !o.status.success() {
        errors.push_str(&format!("javap exited with {}\n", o.status));
    }
    for line in stdout.lines().chain(stderr.lines()) {
        let t = line.trim_start();
        if t.starts_with("Error") || t.contains("Exception in thread") || t.starts_with("Warning") {
            errors.push_str(line);
            errors.push('\n');
        }
    }
    Some(errors)
}
