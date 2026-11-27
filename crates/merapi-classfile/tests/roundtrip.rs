mod common;

use std::fs;

use merapi_classfile::write::{Mode, from_class};
use merapi_classfile::{Attribute, ClassFile, StackMapFrame};

fn first_diff(a: &[u8], b: &[u8]) -> usize {
    a.iter()
        .zip(b)
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()))
}

fn frame_shapes(cf: &ClassFile<'_>, m: usize) -> Vec<u8> {
    let cp = &cf.constant_pool;
    let Some(method) = cf.methods.get(m) else {
        return Vec::new();
    };
    let Some(code) = method.code(cp).unwrap() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for a in code.attributes.iter() {
        if let Attribute::StackMapTable(frames) = a.decode(cp).unwrap() {
            for f in frames.iter() {
                let f = f.unwrap();
                let kind = match f {
                    StackMapFrame::Same { .. } => 0,
                    StackMapFrame::SameExtended { .. } => 1,
                    StackMapFrame::SameLocals1StackItem { .. } => 2,
                    StackMapFrame::SameLocals1StackItemExtended { .. } => 3,
                    StackMapFrame::Chop { k, .. } => 10 + k,
                    StackMapFrame::Append { locals, .. } => 20 + locals.len() as u8,
                    StackMapFrame::Full { .. } => 30,
                };
                out.push(kind);
            }
        }
    }
    out
}

fn maxs(cf: &ClassFile<'_>, m: usize) -> Option<(u16, u16)> {
    let method = cf.methods.get(m)?;
    let code = method.code(&cf.constant_pool).unwrap()?;
    Some((code.max_stack, code.max_locals))
}

#[test]
fn javac_corpus_round_trips() {
    let Some(corpus) = common::compile_corpus() else {
        eprintln!("no JDK found, skipping");
        return;
    };
    assert!(!corpus.outputs.is_empty());
    let mut classes = 0;
    let mut locals_differ = 0;
    let mut methods = 0;
    for (dir, main) in &corpus.outputs {
        let files = common::class_files(dir);
        assert!(!files.is_empty(), "{}", dir.display());
        let rebuilt_dir = dir.with_extension("rebuilt");
        let mut rebuilt_files = Vec::new();
        for f in &files {
            classes += 1;
            let bytes = fs::read(f).unwrap();
            common::walk(&bytes).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            let cf = ClassFile::parse(&bytes).unwrap();
            let preserved = from_class(&cf, Mode::Preserve).unwrap().to_bytes().unwrap();
            assert!(
                preserved == bytes,
                "{}: preserve mode differs at byte {}",
                f.display(),
                first_diff(&preserved, &bytes)
            );
            let mode = Mode::Rebuild { compute_maxs: true };
            let rebuilt = from_class(&cf, mode)
                .unwrap_or_else(|e| panic!("{}: {e}", f.display()))
                .to_bytes()
                .unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            common::walk(&rebuilt).unwrap_or_else(|e| panic!("rebuilt {}: {e}", f.display()));
            let cf2 = ClassFile::parse(&rebuilt).unwrap();
            let again = from_class(&cf2, mode).unwrap().to_bytes().unwrap();
            assert!(
                again == rebuilt,
                "{}: rebuild is not idempotent",
                f.display()
            );
            assert_eq!(cf.methods.len(), cf2.methods.len());
            for m in 0..cf.methods.len() {
                methods += 1;
                assert_eq!(
                    frame_shapes(&cf, m),
                    frame_shapes(&cf2, m),
                    "{}: method {m} frames",
                    f.display()
                );
                let (a, b) = (maxs(&cf, m), maxs(&cf2, m));
                if let (Some(a), Some(b)) = (a, b) {
                    assert_eq!(a.0, b.0, "{}: method {m} max_stack", f.display());
                    assert!(
                        b.1 <= a.1,
                        "{}: method {m} max_locals {b:?} {a:?}",
                        f.display()
                    );
                    if a.1 != b.1 {
                        locals_differ += 1;
                    }
                }
            }
            let target = rebuilt_dir.join(f.strip_prefix(dir).unwrap());
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(&target, &rebuilt).unwrap();
            rebuilt_files.push(target);
        }
        let errors = common::javap_errors(&rebuilt_files).unwrap();
        assert!(
            errors.is_empty(),
            "javap on {}: {errors}",
            rebuilt_dir.display()
        );
        if let Some(main) = main {
            let expected = common::run_main(dir, main).unwrap();
            let actual = common::run_main(&rebuilt_dir, main).unwrap();
            assert_eq!(expected, actual, "{}", rebuilt_dir.display());
        }
    }
    eprintln!(
        "{classes} classes, {methods} methods round-tripped; computed max_locals smaller than javac's in {locals_differ} methods"
    );
}
