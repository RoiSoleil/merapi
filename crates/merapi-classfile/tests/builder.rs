mod common;

use std::fs;

use merapi_classfile::write::{
    Annotation, Attr, ClassBuilder, CodeBuilder, ElementValue, FrameSpec, Insn, LocalKind,
    LocalVar, ModuleAttr, ModuleExport, RecordComponent, VType,
};
use merapi_classfile::{
    Attribute, ClassFile, InnerClass, MethodParameter, ModuleRequire, Opcode, StackMapFrame,
    access, method_handle_kind, version,
};

fn println(c: &mut CodeBuilder, b: &mut ClassBuilder, desc: &str) {
    let m = b.pool.method_ref("java/io/PrintStream", "println", desc);
    c.constant(Opcode::Invokevirtual, m);
}

fn out(c: &mut CodeBuilder, b: &mut ClassBuilder) {
    let f = b
        .pool
        .field_ref("java/lang/System", "out", "Ljava/io/PrintStream;");
    c.constant(Opcode::Getstatic, f);
}

fn hello_class() -> Vec<u8> {
    let mut b = ClassBuilder::new(
        version::JAVA_21,
        access::PUBLIC | access::SUPER,
        "gen/Hello",
        Some("java/lang/Object"),
    );
    let src = b.pool.utf8("Hello.gen");
    b.attributes.push(Attr::SourceFile(src));

    let mut init = CodeBuilder::new();
    init.load(LocalKind::Reference, 0);
    let object_init = b.pool.method_ref("java/lang/Object", "<init>", "()V");
    init.constant(Opcode::Invokespecial, object_init);
    init.op(Opcode::Return);
    b.add_method(access::PUBLIC, "<init>", "()V").set_code(init);

    let args = VType::Object(b.pool.class("[Ljava/lang/String;"));
    let string = VType::Object(b.pool.class("java/lang/String"));
    let builder = VType::Object(b.pool.class("java/lang/StringBuilder"));
    let npe = b.pool.class("java/lang/NullPointerException");
    let mut c = CodeBuilder::new();
    c.line_number(1);
    c.op(Opcode::Iconst0);
    c.store(LocalKind::Int, 1);
    c.op(Opcode::Iconst0);
    c.store(LocalKind::Int, 2);
    let loop_start = c.frame_here(vec![args, VType::Integer, VType::Integer], vec![]);
    let loop_end = c.new_label();
    c.load(LocalKind::Int, 1);
    c.push_int(&mut b.pool, 10);
    c.branch(Opcode::IfIcmpge, loop_end);
    c.load(LocalKind::Int, 2);
    c.load(LocalKind::Int, 1);
    c.op(Opcode::Iadd);
    c.store(LocalKind::Int, 2);
    c.iinc(1, 1);
    c.branch(Opcode::Goto, loop_start);
    c.bind(loop_end);
    let base = vec![args, VType::Integer, VType::Integer];
    c.frame(
        loop_end,
        FrameSpec::Auto {
            locals: base.clone(),
            stack: vec![],
        },
    );
    c.line_number(2);
    out(&mut c, &mut b);
    c.load(LocalKind::Int, 2);
    println(&mut c, &mut b, "(I)V");

    let cases: Vec<_> = (0..3).map(|_| c.new_label()).collect();
    let default = c.new_label();
    let print = c.new_label();
    c.op(Opcode::Iconst2);
    c.emit(Insn::TableSwitch {
        default,
        low: 0,
        targets: cases.clone(),
    });
    for (l, text) in cases
        .iter()
        .zip(["zero", "one", "two"])
        .chain([(&default, "other")])
    {
        c.bind(*l);
        c.frame(
            *l,
            FrameSpec::Auto {
                locals: base.clone(),
                stack: vec![],
            },
        );
        let s = b.pool.string(text);
        c.ldc(s);
        c.branch(Opcode::Goto, print);
    }
    c.bind(print);
    c.frame(
        print,
        FrameSpec::Auto {
            locals: base.clone(),
            stack: vec![string],
        },
    );
    c.store(LocalKind::Reference, 3);
    out(&mut c, &mut b);
    c.load(LocalKind::Reference, 3);
    println(&mut c, &mut b, "(Ljava/lang/String;)V");
    let with_s = vec![args, VType::Integer, VType::Integer, string];

    let keys = [(-5, "neg"), (1000, "big"), (70000, "huge")];
    let labels: Vec<_> = keys.iter().map(|_| c.new_label()).collect();
    let ldefault = c.new_label();
    let lprint = c.new_label();
    c.push_int(&mut b.pool, 1000);
    c.emit(Insn::LookupSwitch {
        default: ldefault,
        pairs: keys
            .iter()
            .zip(&labels)
            .rev()
            .map(|((k, _), l)| (*k, *l))
            .collect(),
    });
    for (l, text) in labels
        .iter()
        .zip(keys.iter().map(|k| k.1))
        .chain([(&ldefault, "none")])
    {
        c.bind(*l);
        c.frame(
            *l,
            FrameSpec::Auto {
                locals: with_s.clone(),
                stack: vec![],
            },
        );
        let s = b.pool.string(text);
        c.ldc(s);
        c.branch(Opcode::Goto, lprint);
    }
    c.bind(lprint);
    c.frame(
        lprint,
        FrameSpec::Auto {
            locals: with_s.clone(),
            stack: vec![string],
        },
    );
    c.store(LocalKind::Reference, 3);
    out(&mut c, &mut b);
    c.load(LocalKind::Reference, 3);
    println(&mut c, &mut b, "(Ljava/lang/String;)V");

    let try_start = c.here();
    c.op(Opcode::AconstNull);
    let int_array = b.pool.class("[I");
    c.constant(Opcode::Checkcast, int_array);
    c.op(Opcode::Arraylength);
    c.op(Opcode::Pop);
    let try_end = c.here();
    let after = c.new_label();
    c.branch(Opcode::Goto, after);
    let handler = c.here();
    c.frame(
        handler,
        FrameSpec::Auto {
            locals: with_s.clone(),
            stack: vec![VType::Object(npe)],
        },
    );
    c.exception_handler(try_start, try_end, handler, npe);
    c.op(Opcode::Pop);
    out(&mut c, &mut b);
    let caught = b.pool.string("caught");
    c.ldc(caught);
    println(&mut c, &mut b, "(Ljava/lang/String;)V");
    c.bind(after);
    c.frame(
        after,
        FrameSpec::Auto {
            locals: with_s.clone(),
            stack: vec![],
        },
    );

    c.constant(Opcode::New, b.pool.class("java/lang/StringBuilder"));
    c.op(Opcode::Dup);
    let sb_init = b
        .pool
        .method_ref("java/lang/StringBuilder", "<init>", "()V");
    c.constant(Opcode::Invokespecial, sb_init);
    c.store(LocalKind::Reference, 4);
    c.op(Opcode::Lconst1);
    c.store(LocalKind::Long, 5);
    let full = vec![
        args,
        VType::Integer,
        VType::Integer,
        string,
        builder,
        VType::Long,
    ];
    let far = c.new_label();
    let done = c.new_label();
    let back = c.frame_here(full.clone(), vec![]);
    c.load(LocalKind::Int, 2);
    c.branch(Opcode::Ifeq, far);
    for _ in 0..33_000 {
        c.op(Opcode::Nop);
    }
    c.bind(far);
    c.frame(
        far,
        FrameSpec::Auto {
            locals: full.clone(),
            stack: vec![],
        },
    );
    c.iinc(1, 1);
    c.load(LocalKind::Int, 1);
    c.push_int(&mut b.pool, 12);
    c.branch(Opcode::IfIcmpge, done);
    c.branch(Opcode::Goto, back);
    c.bind(done);
    c.frame(
        done,
        FrameSpec::Auto {
            locals: full.clone(),
            stack: vec![],
        },
    );

    let handle = {
        let concat = b.pool.method_ref(
            "java/lang/invoke/StringConcatFactory",
            "makeConcatWithConstants",
            "(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/invoke/MethodType;Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/invoke/CallSite;",
        );
        b.pool
            .method_handle(method_handle_kind::INVOKE_STATIC, concat)
    };
    let recipe = b.pool.string("sum=\u{1} long=\u{1}");
    let bsm = b.pool.bootstrap_method(handle, &[recipe]);
    let indy = b
        .pool
        .invoke_dynamic(bsm, "makeConcatWithConstants", "(IJ)Ljava/lang/String;");
    out(&mut c, &mut b);
    c.load(LocalKind::Int, 2);
    c.load(LocalKind::Long, 5);
    c.emit(Insn::InvokeDynamic(indy));
    println(&mut c, &mut b, "(Ljava/lang/String;)V");
    c.op(Opcode::Return);
    let end = c.here();
    let name = b.pool.utf8("args");
    let desc = b.pool.utf8("[Ljava/lang/String;");
    c.local_variable(LocalVar {
        start: try_start,
        end,
        name,
        descriptor: desc,
        index: 0,
    });
    b.add_method(
        access::PUBLIC | access::STATIC,
        "main",
        "([Ljava/lang/String;)V",
    )
    .set_code(c);
    b.to_bytes().unwrap()
}

#[test]
fn generated_class_runs_and_verifies() {
    let bytes = hello_class();
    assert_eq!(bytes, hello_class(), "output must be deterministic");
    common::walk(&bytes).unwrap();
    let cf = ClassFile::parse(&bytes).unwrap();
    let cp = &cf.constant_pool;
    let main = cf.methods.get(1).unwrap();
    let code = main.code(cp).unwrap().unwrap();
    assert_eq!(code.max_stack, 4);
    assert_eq!(code.max_locals, 7);
    let ops: Vec<Opcode> = code.instructions().map(|i| i.unwrap().1.opcode()).collect();
    assert!(ops.contains(&Opcode::GotoW));
    assert!(ops.contains(&Opcode::Ifne));
    let mut kinds = Vec::new();
    for a in code.attributes.iter() {
        if let Attribute::StackMapTable(frames) = a.decode(cp).unwrap() {
            for f in frames.iter() {
                kinds.push(match f.unwrap() {
                    StackMapFrame::Same { .. } => "same",
                    StackMapFrame::SameExtended { .. } => "same_extended",
                    StackMapFrame::SameLocals1StackItem { .. } => "same_locals_1",
                    StackMapFrame::SameLocals1StackItemExtended { .. } => "same_locals_1_extended",
                    StackMapFrame::Chop { .. } => "chop",
                    StackMapFrame::Append { .. } => "append",
                    StackMapFrame::Full { .. } => "full",
                });
            }
        }
    }
    assert_eq!(kinds[0], "append");
    assert_eq!(kinds[1], "same");
    assert!(kinds.contains(&"same_locals_1"));
    assert!(kinds.contains(&"same_extended"));
    assert_eq!(kinds.len(), 18, "{kinds:?}");

    let Some(_) = merapi_testkit::jdk::latest() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gen/Hello.class");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, &bytes).unwrap();
    let errors = common::javap_errors(std::slice::from_ref(&path)).unwrap();
    assert!(errors.is_empty(), "{errors}");
    let output = common::run_main(dir.path(), "gen.Hello").unwrap();
    assert_eq!(output, "45\ntwo\nbig\ncaught\nsum=45 long=1\n");
}

fn attribute_classes() -> Vec<(String, Vec<u8>)> {
    let mut classes = Vec::new();

    let mut b = ClassBuilder::new(
        version::JAVA_21,
        access::PUBLIC | access::FINAL | access::SUPER,
        "gen/Point",
        Some("java/lang/Record"),
    );
    let sig = b
        .pool
        .utf8("<T:Ljava/lang/Object;>Ljava/lang/Record;Lgen/Shape;");
    b.attributes.push(Attr::Signature(sig));
    b.add_interface("gen/Shape");
    let src = b.pool.utf8("Point.java");
    b.attributes.push(Attr::SourceFile(src));
    let x_name = b.pool.utf8("x");
    let i_desc = b.pool.utf8("I");
    let deprecated = b.pool.utf8("Ljava/lang/Deprecated;");
    let since = b.pool.utf8("since");
    let since_value = b.pool.utf8("1.0");
    let annotation = Annotation {
        type_index: deprecated,
        elements: vec![(
            since,
            ElementValue::Const {
                tag: b's',
                index: since_value,
            },
        )],
    };
    b.attributes.push(Attr::Record(vec![RecordComponent {
        name: x_name,
        descriptor: i_desc,
        attributes: vec![Attr::RuntimeVisibleAnnotations(vec![annotation.clone()])],
    }]));
    let shape = b.pool.class("gen/Shape");
    let point = b.this_class;
    let inner = b.pool.class("gen/Point$Inner");
    let inner_name = b.pool.utf8("Inner");
    b.attributes.push(Attr::InnerClasses(vec![InnerClass {
        inner_class: inner,
        outer_class: point,
        inner_name,
        access_flags: access::STATIC,
    }]));
    b.attributes.push(Attr::NestMembers(vec![inner]));
    b.attributes
        .push(Attr::RuntimeVisibleAnnotations(vec![annotation]));
    let field = b.add_field(access::PRIVATE | access::FINAL, "x", "I");
    field.attributes.push(Attr::Deprecated);
    let max = b.pool.integer(7);
    let constant = b.add_field(access::PUBLIC | access::STATIC | access::FINAL, "MAX", "I");
    constant.attributes.push(Attr::ConstantValue(max));
    constant.attributes.push(Attr::Synthetic);
    let mut code = CodeBuilder::new();
    code.load(LocalKind::Reference, 0);
    let f = b.pool.field_ref("gen/Point", "x", "I");
    code.constant(Opcode::Getfield, f);
    code.op(Opcode::Ireturn);
    let exc = b.pool.class("java/io/IOException");
    let p_name = b.pool.utf8("unused");
    let m = b.add_method(access::PUBLIC, "x", "()I");
    m.set_code(code);
    m.attributes.push(Attr::Exceptions(vec![exc]));
    m.attributes
        .push(Attr::MethodParameters(vec![MethodParameter {
            name: p_name,
            access_flags: access::FINAL,
        }]));
    m.attributes
        .push(Attr::RuntimeInvisibleParameterAnnotations(vec![vec![]]));
    classes.push(("gen/Point".to_string(), b.to_bytes().unwrap()));

    let mut b = ClassBuilder::new(
        version::JAVA_21,
        access::PUBLIC | access::INTERFACE | access::ABSTRACT | access::ANNOTATION,
        "gen/Shape",
        Some("java/lang/Object"),
    );
    b.add_interface("java/lang/annotation/Annotation");
    let point = b.pool.class("gen/Point");
    b.attributes.push(Attr::PermittedSubclasses(vec![point]));
    let one = b.pool.integer(1);
    let m = b.add_method(access::PUBLIC | access::ABSTRACT, "value", "()[I");
    m.attributes
        .push(Attr::AnnotationDefault(ElementValue::Array(vec![
            ElementValue::Const {
                tag: b'I',
                index: one,
            },
        ])));
    let host = b.pool.class("gen/Point");
    let enclosing = b.pool.class("gen/Point");
    b.attributes.push(Attr::NestHost(host));
    b.attributes.push(Attr::EnclosingMethod {
        class: enclosing,
        method: 0,
    });
    b.attributes
        .push(Attr::SourceDebugExtension(b"SMAP\nPoint.java\n".to_vec()));
    let ld = b.pool.utf8("Lgen/Point;");
    b.attributes.push(Attr::LoadableDescriptors(vec![ld]));
    let _ = shape;
    classes.push(("gen/Shape".to_string(), b.to_bytes().unwrap()));

    let mut b = ClassBuilder::new(version::JAVA_21, access::MODULE, "module-info", None);
    let name = b.pool.module("gen.module");
    let base = b.pool.module("java.base");
    let logging = b.pool.module("java.logging");
    let pkg = b.pool.package("gen");
    let runnable = b.pool.class("java/lang/Runnable");
    let point = b.pool.class("gen/Point");
    b.attributes.push(Attr::Module(Box::new(ModuleAttr {
        name,
        flags: access::OPEN,
        version: 0,
        requires: vec![
            ModuleRequire {
                module: base,
                flags: access::MANDATED,
                version: 0,
            },
            ModuleRequire {
                module: logging,
                flags: access::TRANSITIVE,
                version: 0,
            },
        ],
        exports: vec![ModuleExport {
            package: pkg,
            flags: 0,
            to: vec![logging],
        }],
        opens: vec![],
        uses: vec![runnable],
        provides: vec![(runnable, vec![point])],
    })));
    b.attributes.push(Attr::ModulePackages(vec![pkg]));
    b.attributes.push(Attr::ModuleMainClass(point));
    classes.push(("module-info".to_string(), b.to_bytes().unwrap()));
    classes
}

#[test]
fn every_attribute_is_written_and_read_back() {
    let classes = attribute_classes();
    let mut seen = std::collections::BTreeSet::new();
    for (_, bytes) in &classes {
        common::walk(bytes).unwrap();
        let cf = ClassFile::parse(bytes).unwrap();
        let cp = &cf.constant_pool;
        let mut all = vec![cf.attributes];
        all.extend(cf.fields.iter().map(|f| f.attributes));
        all.extend(cf.methods.iter().map(|m| m.attributes));
        for attrs in all {
            for a in attrs.iter() {
                seen.insert(a.name(cp).unwrap().to_string());
                match a.decode(cp).unwrap() {
                    Attribute::Module(m) => {
                        assert_eq!(cp.module_name(m.name).unwrap(), "gen.module");
                        assert_eq!(m.requires.len(), 2);
                        let e = m.exports.iter().next().unwrap().unwrap();
                        assert_eq!(cp.package_name(e.package).unwrap(), "gen");
                    }
                    Attribute::Record(r) => {
                        let c = r.iter().next().unwrap().unwrap();
                        assert_eq!(cp.utf8(c.name).unwrap(), "x");
                        assert_eq!(c.attributes.len(), 1);
                    }
                    Attribute::ConstantValue(i) => {
                        assert_eq!(cp.get(i).unwrap(), merapi_classfile::Constant::Integer(7))
                    }
                    Attribute::Unknown { .. } => panic!("unexpected unknown attribute"),
                    _ => {}
                }
            }
        }
    }
    for name in [
        "Signature",
        "SourceFile",
        "Record",
        "InnerClasses",
        "NestMembers",
        "NestHost",
        "RuntimeVisibleAnnotations",
        "RuntimeInvisibleParameterAnnotations",
        "Deprecated",
        "ConstantValue",
        "Synthetic",
        "Code",
        "Exceptions",
        "MethodParameters",
        "PermittedSubclasses",
        "AnnotationDefault",
        "EnclosingMethod",
        "SourceDebugExtension",
        "LoadableDescriptors",
        "Module",
        "ModulePackages",
        "ModuleMainClass",
    ] {
        assert!(seen.contains(name), "{name} not written");
    }
    let Some(_) = merapi_testkit::jdk::latest() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let mut paths = Vec::new();
    for (name, bytes) in &classes {
        let p = dir.path().join(format!("{name}.class"));
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, bytes).unwrap();
        paths.push(p);
    }
    let errors = common::javap_errors(&paths).unwrap();
    assert!(errors.is_empty(), "{errors}");
}

fn frame_kinds(frames: Vec<(Vec<VType>, Vec<VType>, usize)>) -> Vec<u8> {
    let mut b = ClassBuilder::new(
        version::JAVA_21,
        access::SUPER,
        "gen/F",
        Some("java/lang/Object"),
    );
    let mut c = CodeBuilder::new();
    c.max_stack = Some(4);
    c.max_locals = Some(8);
    for (locals, stack, gap) in frames {
        for _ in 0..gap {
            c.op(Opcode::Nop);
        }
        c.frame_here(locals, stack);
        c.op(Opcode::Nop);
    }
    c.op(Opcode::Return);
    b.add_method(access::STATIC, "m", "(I)V").set_code(c);
    let bytes = b.to_bytes().unwrap();
    let cf = ClassFile::parse(&bytes).unwrap();
    let code = cf
        .methods
        .get(0)
        .unwrap()
        .code(&cf.constant_pool)
        .unwrap()
        .unwrap();
    let raw = code
        .attributes
        .find(&cf.constant_pool, "StackMapTable")
        .unwrap();
    let mut kinds = Vec::new();
    let mut c = merapi_classfile::Cursor::new(raw.data, 0);
    let n = c.u2().unwrap();
    let Attribute::StackMapTable(frames) = raw.decode(&cf.constant_pool).unwrap() else {
        panic!()
    };
    assert_eq!(frames.len(), n as usize);
    let data = frames.raw();
    let mut cur = merapi_classfile::Cursor::new(data, 0);
    for _ in 0..n {
        let t = data[cur.pos()];
        kinds.push(t);
        <StackMapFrame as merapi_classfile::Decode>::skip(&mut cur).unwrap();
    }
    kinds
}

#[test]
fn frames_use_the_most_compact_encoding() {
    let i = VType::Integer;
    let f = VType::Float;
    let l = VType::Long;
    let kinds = frame_kinds(vec![
        (vec![i], vec![], 0),
        (vec![i], vec![f], 0),
        (vec![i, f, l], vec![], 70),
        (vec![i], vec![], 0),
        (vec![i, f, f, f, f], vec![], 0),
        (vec![], vec![], 0),
        (vec![], vec![i], 100),
        (vec![f], vec![], 0),
        (vec![f], vec![i, i], 0),
    ]);
    assert_eq!(kinds, vec![0, 64, 253, 249, 255, 255, 247, 252, 255]);
}

#[test]
fn too_long_constant_fails_to_write() {
    let mut b = ClassBuilder::new(
        version::JAVA_21,
        access::SUPER,
        "gen/L",
        Some("java/lang/Object"),
    );
    let s = b.pool.string(&"y".repeat(70_000));
    let mut c = CodeBuilder::new();
    c.emit(Insn::Ldc {
        index: s,
        wide: true,
    });
    c.op(Opcode::Pop);
    c.op(Opcode::Return);
    b.add_method(access::STATIC, "m", "()V").set_code(c);
    assert_eq!(
        b.to_bytes(),
        Err(merapi_classfile::write::WriteError::ConstantTooLong)
    );
}

#[test]
fn old_class_with_nonzero_switch_padding_round_trips() {
    let mut b = ClassBuilder::new(
        version::JAVA_6,
        access::SUPER,
        "gen/P",
        Some("java/lang/Object"),
    );
    let mut c = CodeBuilder::new();
    let end = c.new_label();
    c.op(Opcode::Iconst0);
    c.emit(Insn::TableSwitch {
        default: end,
        low: 0,
        targets: vec![end],
    });
    c.bind(end);
    c.op(Opcode::Return);
    b.add_method(access::STATIC, "m", "()V").set_code(c);
    let mut bytes = b.to_bytes().unwrap();
    let code_offset = {
        let cf = ClassFile::parse(&bytes).unwrap();
        let m = cf.methods.get(0).unwrap();
        m.code(&cf.constant_pool).unwrap().unwrap().code_offset
    };
    bytes[code_offset + 2] = 0x11;
    bytes[code_offset + 3] = 0x22;
    common::walk(&bytes).unwrap();
    let cf = ClassFile::parse(&bytes).unwrap();
    let preserved =
        merapi_classfile::write::from_class(&cf, merapi_classfile::write::Mode::Preserve)
            .unwrap()
            .to_bytes()
            .unwrap();
    assert_eq!(preserved, bytes);
    let rebuilt = merapi_classfile::write::from_class(
        &cf,
        merapi_classfile::write::Mode::Rebuild { compute_maxs: true },
    )
    .unwrap()
    .to_bytes()
    .unwrap();
    common::walk(&rebuilt).unwrap();
    bytes[6..8].copy_from_slice(&version::JAVA_7.to_be_bytes());
    assert!(common::walk(&bytes).is_err());
}
