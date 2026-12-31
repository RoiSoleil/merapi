mod annotations;
mod bsm;
mod classrefs;
mod method;
mod state;

use merapi_check::ir::{
    ClassUnit, Const, Initializer, MemberRef, MethodKind, MethodUnit, ModuleDirectives, StmtKind,
};
use merapi_check::types::Types;
use merapi_classfile::write::{
    Attr, ClassBuilder, ClassReference, ConstantPoolBuilder, ModuleAttr, ModuleExport, WriteError,
};
use merapi_classfile::{InnerClass, ModuleRequire};
use merapi_model::{Flags, Model, Type};
use merapi_span::{SourceFile, Symbol, TextSize};

pub use merapi_classfile::write::{PLAIN_TEXT, WriteError as ClassError};

pub fn dump_modifiers(bytes: &[u8], flags: &str, jdk: u32) -> String {
    use merapi_classfile::{Attribute, ClassFile};
    use std::fmt::Write;
    let Ok(cf) = ClassFile::parse(bytes) else {
        return String::new();
    };
    let show_class = flags.contains('c');
    let show_field = flags.contains('f');
    let show_inner = flags.contains('i');
    let show_method = flags.contains('m');
    let mut out = String::new();
    if show_class {
        let name = cf
            .name()
            .ok()
            .and_then(|n| n.to_str().map(|s| s.replace('$', ".")))
            .unwrap_or_default();
        out.push('\n');
        let _ = writeln!(out, "CLASSFILE  {name}");
        let _ = writeln!(
            out,
            "---{}",
            flag_names(cf.access_flags, ModifierKind::Class, jdk)
        );
    }
    if show_field {
        for field in cf.fields.iter() {
            let name = cf
                .constant_pool
                .str(field.name_index)
                .map(|n| n.into_owned())
                .unwrap_or_default();
            let _ = writeln!(out, "FIELD  {name}");
            let _ = writeln!(
                out,
                "---{}",
                flag_names(field.access_flags, ModifierKind::Field, jdk)
            );
        }
    }
    if show_method {
        for method in cf.methods.iter() {
            let name = cf
                .constant_pool
                .str(method.name_index)
                .map(|n| n.into_owned())
                .unwrap_or_default();
            let _ = writeln!(out, "METHOD  {name}");
            let _ = writeln!(
                out,
                "---{}",
                flag_names(method.access_flags, ModifierKind::Method, jdk)
            );
        }
    }
    if show_inner
        && let Some(raw) = cf.attribute("InnerClasses")
        && let Ok(Attribute::InnerClasses(entries)) = raw.decode(&cf.constant_pool)
    {
        for entry in entries.iter() {
            let name = if entry.inner_name == 0 {
                String::new()
            } else {
                cf.constant_pool
                    .str(entry.inner_name)
                    .map(|n| n.into_owned())
                    .unwrap_or_default()
            };
            let _ = writeln!(out, "INNERCLASS  {name}");
            let _ = writeln!(
                out,
                "---{}",
                flag_names(entry.access_flags, ModifierKind::Inner, jdk)
            );
        }
    }
    out
}

#[derive(Clone, Copy)]
enum ModifierKind {
    Class,
    Field,
    Method,
    Inner,
}

fn flag_names(flags: u16, kind: ModifierKind, jdk: u32) -> String {
    const NAMES: [&str; 12] = [
        "PUBLIC",
        "PRIVATE",
        "PROTECTED",
        "STATIC",
        "FINAL",
        "SUPER",
        "VOLATILE",
        "TRANSIENT",
        "NATIVE",
        "INTERFACE",
        "ABSTRACT",
        "STRICTFP",
    ];
    let mut bits = flags & 0x0FFF;
    if jdk >= 28 {
        bits &= !0x0020;
    }
    if matches!(kind, ModifierKind::Method) {
        bits &= !0x00C0;
    }
    let mut out = String::new();
    let mut i = 0;
    while bits != 0 {
        if bits & 1 != 0 {
            out.push(' ');
            out.push_str(NAMES[i]);
        }
        bits >>= 1;
        i += 1;
    }
    out
}

use crate::method::{MethodGen, PendingCode, ResolveCache, SynthRefs};

#[derive(Clone, Copy, Debug)]
pub struct CodegenOptions {
    pub major_version: u16,
    pub parameters: bool,
    pub lines: bool,
    pub vars: bool,
    pub source: bool,
    pub value_classes: bool,
    pub string_concat_inline: bool,
    pub ecj: bool,
    pub javac: u32,
    pub separate_names: bool,
}

const PARAMETER_FLAGS_SINCE: u32 = 21;
const BOOTSTRAP_ARGUMENTS_FIRST_SINCE: u32 = 21;
const NESTED_INIT_CODE_SINCE: u32 = 22;

thread_local! {
    static RESOLVE_CACHE: std::cell::RefCell<ResolveCache> =
        std::cell::RefCell::new(ResolveCache::default());
}

#[inline]
fn has_byte(bytes: &[u8], needle: u8) -> bool {
    let mut found = false;
    for &b in bytes {
        found |= b == needle;
    }
    found
}

#[inline]
fn has_dollar_or_dot(bytes: &[u8]) -> bool {
    let mut found = false;
    for &b in bytes {
        found |= b == b'$' || b == b'.';
    }
    found
}

fn generated_end(
    unit: &ClassUnit,
    m: &MethodUnit,
    body: &merapi_check::ir::Block,
    opts: &CodegenOptions,
) -> Option<TextSize> {
    if !matches!(
        m.kind,
        MethodKind::Constructor {
            generated: true,
            calls_this: false,
            ..
        }
    ) {
        return None;
    }
    let end = init_code_end(unit, opts)?;
    let wrapped = opts.javac >= NESTED_INIT_CODE_SINCE
        && matches!(
            body.stmts.last(),
            Some(merapi_check::ir::Stmt {
                kind: StmtKind::Block(_),
                ..
            })
        );
    Some(if wrapped { body.end } else { end })
}

fn init_code_end(unit: &ClassUnit, opts: &CodegenOptions) -> Option<TextSize> {
    let end = last_init_end(unit)?;
    if opts.javac < NESTED_INIT_CODE_SINCE {
        return Some(end);
    }
    unit.initializers
        .iter()
        .rev()
        .find_map(|i| match i {
            Initializer::Field {
                is_static,
                pos,
                start,
                ..
            } => Some(if *is_static { *pos } else { *start }),
            Initializer::Block { .. } => None,
        })
        .or(unit.uses_assert.then_some(unit.start_pos))
        .or(unit.init_return)
}

fn last_init_end(unit: &ClassUnit) -> Option<TextSize> {
    unit.initializers
        .iter()
        .rev()
        .find(|i| !i.is_static())
        .map(|i| match i {
            Initializer::Field { start, .. } => *start,
            Initializer::Block { body, .. } => body.end,
        })
}

fn unplaced_end(
    unit: &ClassUnit,
    m: &MethodUnit,
    body: &merapi_check::ir::Block,
    source: &SourceFile,
    opts: &CodegenOptions,
) -> Option<TextSize> {
    if !source.is_rewritten()
        || !matches!(
            m.kind,
            MethodKind::Constructor {
                calls_this: false,
                ..
            }
        )
        || !body
            .stmts
            .last()
            .is_none_or(merapi_check::lower::is_super_call)
        || !source.origin(body.end).is_some_and(|o| o.unplaced)
    {
        return None;
    }
    init_code_end(unit, opts)
}

fn generate_module(
    model: &Model,
    unit: &ClassUnit,
    module: &ModuleDirectives,
    opts: &CodegenOptions,
) -> Result<Vec<u8>, WriteError> {
    let mut cb = ClassBuilder::new(opts.major_version, 0x8000, "module-info", None);
    if opts.source {
        let i = cb.pool.utf8(unit.source_file.as_str());
        cb.attributes.push(Attr::SourceFile(i));
    }
    let mut annos = annotations::Emitter::new(model);
    let class_annos = annos.declaration(&mut cb.pool, &unit.annotations.class);
    cb.attributes.extend(class_annos);
    let pool = &mut cb.pool;
    let name = pool.module(module.name.as_str());
    let version = module.version.map_or(0, |v| pool.utf8(v.as_str()));
    let requires = module
        .requires
        .iter()
        .map(|(m, flags, v)| ModuleRequire {
            module: pool.module(m.as_str()),
            flags: *flags,
            version: v.map_or(0, |v| pool.utf8(v.as_str())),
        })
        .collect();
    let mut packages = |list: &[(merapi_span::Symbol, u16, Vec<merapi_span::Symbol>)]| {
        list.iter()
            .map(|(p, flags, to)| ModuleExport {
                package: pool.package(p.as_str()),
                flags: *flags,
                to: to.iter().map(|t| pool.module(t.as_str())).collect(),
            })
            .collect::<Vec<_>>()
    };
    let exports = packages(&module.exports);
    let opens = packages(&module.opens);
    let uses = module
        .uses
        .iter()
        .map(|c| pool.class(model.class_name(*c).as_str()))
        .collect();
    let provides = module
        .provides
        .iter()
        .map(|(s, impls)| {
            (
                pool.class(model.class_name(*s).as_str()),
                impls
                    .iter()
                    .map(|c| pool.class(model.class_name(*c).as_str()))
                    .collect(),
            )
        })
        .collect();
    cb.attributes.push(Attr::Module(Box::new(ModuleAttr {
        name,
        flags: module.flags,
        version,
        requires,
        exports,
        opens,
        uses,
        provides,
    })));
    let w = cb.begin_javac_order(1)?;
    let (inner, _) = inner_classes(model, unit, &mut cb.pool, w.class_references(), false);
    let extra: Vec<Attr> = if inner.is_empty() {
        Vec::new()
    } else {
        vec![Attr::InnerClasses(inner)]
    };
    cb.finish_javac_order(w, &extra)
}

fn descriptor_param_count(descriptor: &str) -> usize {
    let Some(inner) = descriptor
        .strip_prefix('(')
        .and_then(|d| d.split_once(')'))
        .map(|(params, _)| params)
    else {
        return 0;
    };
    let bytes = inner.as_bytes();
    let mut count = 0;
    let mut i = 0;
    while i < bytes.len() {
        while bytes[i] == b'[' {
            i += 1;
        }
        if bytes[i] == b'L' {
            while i < bytes.len() && bytes[i] != b';' {
                i += 1;
            }
        }
        i += 1;
        count += 1;
    }
    count
}

fn access(flags: Flags, mask: u32) -> u16 {
    (flags.0 & mask & 0xFFFF) as u16
}

pub type MissingEnclosing = (Vec<merapi_model::MissingOwner>, merapi_span::Symbol);

pub struct Probe {
    module: merapi_model::ModuleId,
    failed: std::collections::HashSet<String>,
    code_only: bool,
    found: Option<(MissingEnclosing, Option<merapi_span::TextSize>)>,
}

pub fn missing_enclosing_class(
    types: &Types<'_>,
    unit: &ClassUnit,
    source: &SourceFile,
    opts: &CodegenOptions,
    failed: &std::collections::HashSet<String>,
    code_only: bool,
) -> Option<(MissingEnclosing, Option<merapi_span::TextSize>)> {
    let model = types.model;
    if unit.module.is_some() {
        return None;
    }
    let mut probe = Some(Probe {
        module: model.class_module(unit.class),
        failed: failed.clone(),
        code_only,
        found: None,
    });
    let _ = generate_class(types, unit, source, opts, &mut probe);
    probe.and_then(|p| p.found)
}

fn missing_enclosing(
    model: &Model,
    c: merapi_model::ClassId,
    failed: &std::collections::HashSet<String>,
) -> Option<MissingEnclosing> {
    let outer = match model.complete(c).ok()?.nesting {
        merapi_model::Nesting::TopLevel => return None,
        merapi_model::Nesting::Member { outer } => outer,
        merapi_model::Nesting::Local { enclosing }
        | merapi_model::Nesting::Anonymous { enclosing } => enclosing,
    };
    match model.complete(outer) {
        Ok(_) => missing_enclosing(model, outer, failed),
        Err(e) if e.kind == merapi_model::ErrorKind::NotFound && e.detail.is_none() => {
            let completed = model.class_name(outer);
            let member = matches!(
                model.complete(c).map(|i| &i.nesting),
                Ok(merapi_model::Nesting::Member { .. })
            );
            let mut owners = model.missing_owners(c);
            if owners.is_empty()
                && member
                && model.class_available(model.class_module(c), completed.as_str())
            {
                return None;
            }
            if owners.is_empty() {
                let dotted = completed.as_str().replace('/', ".");
                owners.push(merapi_model::MissingOwner {
                    bad_source: None,
                    flat: completed,
                    simple: dotted.rsplit('.').next().unwrap_or_default().to_string(),
                    full: dotted,
                });
            }
            owners
                .iter()
                .any(|o| !failed.contains(o.flat.as_str()))
                .then_some((owners, completed))
        }
        Err(_) => None,
    }
}

pub(crate) fn missing_enclosing_in(
    model: &Model,
    pool: &ConstantPoolBuilder,
    start: usize,
    end: usize,
    probe: &Probe,
) -> Option<MissingEnclosing> {
    let mut bootstrap = Vec::new();
    let mut names = scan_pool(pool, start as u16, end as u16, &[], &[], &mut bootstrap);
    names.extend(bootstrap);
    names.iter().find_map(|n| {
        if !has_byte(n, b'$') {
            return None;
        }
        let c = model.find_class(probe.module, std::str::from_utf8(n).ok()?)?;
        missing_enclosing(model, c, &probe.failed)
    })
}

pub fn generate(
    types: &Types<'_>,
    unit: &ClassUnit,
    source: &SourceFile,
    opts: &CodegenOptions,
) -> Result<Vec<u8>, Failure> {
    generate_class(types, unit, source, opts, &mut None)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    Code,
    Locals,
    Stack,
    Parameters(Symbol),
    Dimensions,
    String,
    Pool,
}

#[derive(Debug)]
pub enum Failure {
    Write(WriteError),
    Limits(Vec<(TextSize, Limit)>),
    LongString(String),
}

impl From<WriteError> for Failure {
    fn from(error: WriteError) -> Failure {
        Failure::Write(error)
    }
}

fn exceeding_parameter(m: &MethodUnit) -> Option<Symbol> {
    let mut words = usize::from(!m.flags.contains(Flags::STATIC));
    let exceeding = m.params.iter().map(|p| &m.locals[p.index()]).find(|p| {
        words += usize::from(method::width(&p.ty));
        words > 255
    })?;
    Some(exceeding.name)
}

fn generate_class(
    types: &Types<'_>,
    unit: &ClassUnit,
    source: &SourceFile,
    opts: &CodegenOptions,
    enclosing: &mut Option<Probe>,
) -> Result<Vec<u8>, Failure> {
    let model = types.model;
    if let Some(module) = &unit.module {
        return Ok(generate_module(model, unit, module, opts)?);
    }
    let super_name = unit.superclass.map(|s| model.class_name(s));
    let mut class_flags = unit.flags;
    if class_flags.contains(Flags::PROTECTED) {
        class_flags = Flags(class_flags.0 | Flags::PUBLIC.0);
    }
    let mut cb = ClassBuilder::with_pool(ConstantPoolBuilder::new());
    cb.major_version = opts.major_version;
    if opts.separate_names {
        cb.pool.separate_names();
    }
    cb.pool.bootstrap_arguments_first = opts.javac >= BOOTSTRAP_ARGUMENTS_FIRST_SINCE;
    cb.access_flags = access(class_flags, 0x7631);
    if unit.preview {
        cb.minor_version = 0xFFFF;
    }
    let mut annos = annotations::Emitter::new(model);
    let method_mask = if opts.major_version >= 61 {
        0x1DFF & !Flags::STRICT.0
    } else {
        0x1DFF
    };
    let mut member_refs = rustc_hash::FxHashMap::default();
    let mut bsms = crate::bsm::Bsms::default();
    let class_reads: Option<Vec<(MemberRef, Type)>> = {
        let reads: Vec<(MemberRef, Type)> = unit
            .nest
            .early_reads
            .iter()
            .filter(|(owner, _, _)| owner.is_none())
            .map(|(_, f, t)| (*f, t.clone()))
            .collect();
        (!reads.is_empty()).then_some(reads)
    };
    let refs = classrefs::ClassRefs::new(model, unit, opts);
    let mut const_refs = classrefs::ConstRefs::default();
    for (_, value) in &unit.constant_inits {
        refs.visit(&mut cb.pool, value, &mut const_refs);
    }
    let prunes = unit.pruned_refs
        || unit
            .constant_inits
            .iter()
            .any(|(_, v)| merapi_check::lower::may_prune_in(v, unit.class, None, refs.nestmates));
    if prunes || !unit.label_refs.is_empty() {
        for e in classrefs::Pruned::collect(refs, unit, prunes) {
            if refs.replaced(e) {
                refs.reference(&mut cb.pool, e);
            } else {
                refs.visit(&mut cb.pool, e, &mut const_refs);
            }
        }
    }
    let mut codes: Vec<Option<PendingCode>> = unit.methods.iter().map(|_| None).collect();
    let mut synth_refs = SynthRefs::default();
    let mut resolve_cache = RESOLVE_CACHE.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
    resolve_cache.clear();
    let mut limits: Vec<(usize, TextSize, Limit)> = Vec::new();
    if !opts.ecj {
        let mut values = unit.constant_inits.iter().map(|(_, value)| value);
        let long = |value: &&merapi_check::ir::Expr| {
            value.constant.as_ref().is_some_and(Const::is_too_long)
        };
        if let Some(value) = values.find(long) {
            limits.push((0, value.pos, Limit::String));
        }
    }
    for mi in gen_order(unit, opts.javac) {
        let m = &unit.methods[mi];
        let lambda = m.flags.contains(Flags::SYNTHETIC) && m.name.as_str().starts_with("lambda$");
        if lambda {
            let mut types = m.params.iter().map(|p| &m.locals[p.index()].ty);
            let deep = |t: &Type| merapi_check::array_dims(t) > 255;
            if deep(&m.ret) || types.any(deep) {
                limits.push((mi, unit.decl_pos, Limit::Dimensions));
            }
        }
        if (lambda || matches!(m.kind, MethodKind::Constructor { .. }))
            && m.params.len() > 126
            && let Some(name) = exceeding_parameter(m)
        {
            limits.push((mi, method_pos(unit, mi), Limit::Parameters(name)));
            continue;
        }
        let is_static = m.flags.contains(Flags::STATIC);
        let code = match &m.body {
            Some(body) => {
                let ctor = matches!(m.kind, MethodKind::Constructor { .. });
                let serial = m.name.as_str().starts_with("$deserializeLambda$");
                cb.pool.class_strings(serial);
                let mut g = MethodGen::new(
                    types,
                    unit,
                    source,
                    opts,
                    &mut cb.pool,
                    &mut resolve_cache,
                    is_static,
                    ctor,
                    m.ret.clone(),
                    enclosing.take(),
                    std::mem::take(&mut member_refs),
                    std::mem::take(&mut const_refs),
                    std::mem::take(&mut bsms),
                    &mut synth_refs,
                );
                g.erased_params = m.flags.contains(Flags::SYNTHETIC);
                g.enter_table(&m.locals);
                for &p in &m.params {
                    g.param(p);
                }
                let mut stmts = body.stmts.iter();
                if ctor {
                    let reads = proxy_reads(unit, m.pos, &class_reads);
                    g.declare_proxies(m.pos, reads);
                    if matches!(
                        m.kind,
                        MethodKind::Constructor {
                            calls_this: true,
                            ..
                        }
                    ) {
                        g.proxies_active = false;
                    }
                }
                match m.kind {
                    MethodKind::Constructor { calls_this, .. }
                        if unit.flags.contains(Flags::VALUE_CLASS) =>
                    {
                        if !calls_this {
                            g.init_redirects = init_redirects(unit, m, &g);
                            gen_instance_inits(&mut g, unit, true);
                            g.init_redirects.clear();
                        }
                        for s in stmts.by_ref() {
                            g.gen_stmt(s);
                            if !calls_this && merapi_check::lower::is_super_call(s) {
                                gen_instance_inits(&mut g, unit, false);
                            }
                        }
                    }
                    MethodKind::Constructor { calls_this, .. } => {
                        let split = body
                            .stmts
                            .iter()
                            .position(merapi_check::lower::is_super_call)
                            .map_or(1, |i| i + 1);
                        for s in stmts.by_ref().take(split) {
                            g.gen_stmt(s);
                        }
                        if !calls_this {
                            gen_initializers(&mut g, unit, false);
                        }
                    }
                    _ => {}
                }
                for s in stmts {
                    g.gen_stmt(s);
                }
                if let Some(end) = generated_end(unit, m, body, opts) {
                    g.gen_return_if_alive(end);
                } else if let Some(end) = unplaced_end(unit, m, body, source, opts) {
                    g.gen_return_if_alive(end);
                } else if matches!(m.kind, MethodKind::Constructor { implicit: true, .. }) {
                    g.gen_return_plain();
                } else {
                    g.gen_return_if_alive(body.end);
                }
                if let Some(what) = g.internal_error {
                    return Err(WriteError::Internal(what).into());
                }
                limits.extend(g.limits.drain(..).map(|(pos, limit)| (mi, pos, limit)));
                member_refs = std::mem::take(&mut g.member_refs);
                *enclosing = g.probe.take();
                const_refs = std::mem::take(&mut g.const_refs);
                bsms = std::mem::take(&mut g.bsms);
                Some(g.finish().0)
            }
            None => None,
        };
        codes[mi] = code;
    }
    let probe = unit.assertions.as_ref().is_some_and(|a| a.probe);
    let mut clinit_code: Option<PendingCode> = None;
    if unit.uses_assert || probe || unit.initializers.iter().any(Initializer::is_static) {
        cb.pool.class_strings(false);
        let mut g = MethodGen::new(
            types,
            unit,
            source,
            opts,
            &mut cb.pool,
            &mut resolve_cache,
            true,
            false,
            Type::Void,
            enclosing.take(),
            std::mem::take(&mut member_refs),
            std::mem::take(&mut const_refs),
            std::mem::take(&mut bsms),
            &mut synth_refs,
        );
        if unit.uses_assert {
            let top = merapi_check::outermost_class(model, unit.class);
            g.gen_assertions_init(unit.start_pos, model.class_name(top));
        }
        if probe {
            g.gen_assertions_probe(unit.decl_pos);
        }
        gen_initializers(&mut g, unit, true);
        let end = unit
            .initializers
            .iter()
            .rev()
            .find(|i| i.is_static())
            .map(|i| match i {
                Initializer::Field { pos, .. } => *pos,
                Initializer::Block { body, .. } => body.end,
            })
            .unwrap_or(unit.start_pos);
        g.gen_return_if_alive(end);
        if let Some(what) = g.internal_error {
            return Err(WriteError::Internal(what).into());
        }
        let last = unit.methods.len();
        limits.extend(g.limits.drain(..).map(|(pos, limit)| (last, pos, limit)));
        *enclosing = g.probe.take();
        bsms = std::mem::take(&mut g.bsms);
        clinit_code = Some(g.finish().0);
    }
    let generated = u16::try_from(cb.pool.len()).unwrap_or(u16::MAX);
    bsms.resolve(&mut cb.pool, model);
    let mut codes: Vec<_> = codes
        .into_iter()
        .map(|c| c.map(|c| c.resolve(&mut cb.pool, model, &mut resolve_cache)))
        .collect();
    let clinit_code = clinit_code.map(|c| c.resolve(&mut cb.pool, model, &mut resolve_cache));
    let full = cb.pool.overflowed();
    cb.this_class = cb.pool.class(unit.name.as_str());
    cb.super_class = super_name.map_or(0, |s| cb.pool.class(s.as_str()));
    for &i in &unit.interfaces {
        cb.add_interface(model.class_name(i).as_str());
    }
    let assert_at = unit.uses_assert.then(|| {
        unit.fields
            .iter()
            .position(|f| {
                let name = f.name.as_str();
                f.flags.contains(Flags::SYNTHETIC)
                    && (name.starts_with("val$") || name.starts_with("this$"))
            })
            .unwrap_or(unit.fields.len())
    });
    for (fi, f) in unit.fields.iter().enumerate() {
        if assert_at == Some(fi) {
            cb.add_field(0x1018, "$assertionsDisabled", "Z");
        }
        let constant = f.constant.as_ref().map(|c| match (c, &f.ty) {
            (Const::Int(v), _) => cb.pool.integer(*v),
            (Const::Long(v), _) => cb.pool.long(*v),
            (Const::Float(v), _) => cb.pool.float(*v),
            (Const::Double(v), _) => cb.pool.double(*v),
            (Const::String(s), _) => cb.pool.string_utf16(s),
        });
        let fb = cb.add_field(
            access(f.flags, 0x58DF),
            f.name.as_str(),
            f.descriptor.as_str(),
        );
        if let Some(c) = constant {
            fb.attributes.push(Attr::ConstantValue(c));
        }
        if f.flags.contains(Flags::DEPRECATED) {
            fb.attributes.push(Attr::Deprecated);
        }
        if let Some(sig) = f.signature {
            let i = cb.pool.descriptor(sig.as_str());
            cb.fields
                .last_mut()
                .expect("field just added")
                .attributes
                .push(Attr::Signature(i));
        }
        if let Some(a) = unit.annotations.field(f.name, f.descriptor) {
            let attrs = annos.member(&mut cb.pool, a);
            cb.fields
                .last_mut()
                .expect("field just added")
                .attributes
                .extend(attrs);
        }
    }
    if assert_at == Some(unit.fields.len()) {
        cb.add_field(0x1018, "$assertionsDisabled", "Z");
    }
    for (mi, m) in unit.methods.iter().enumerate() {
        let signature = m.signature.map(|s| cb.pool.descriptor(s.as_str()));
        let generated = m.flags.contains(Flags::SYNTHETIC)
            && (m.name.as_str().starts_with("access$")
                || m.name.as_str() == "<init>"
                || m.name.as_str().starts_with("$deserializeLambda$"));
        let all_names = opts.parameters
            && !m.params.is_empty()
            && !generated
            && !m.name.as_str().starts_with("lambda$")
            && m.params.len() == descriptor_param_count(m.descriptor.as_str());
        let kept_flags =
            match opts.javac < PARAMETER_FLAGS_SINCE && unit.flags.contains(Flags::RECORD) {
                true => !(Flags::MANDATED.0 as u16),
                false => u16::MAX,
            };
        let method_parameters = if all_names {
            let synthetic = if m.flags.contains(Flags::SYNTHETIC) {
                Flags::SYNTHETIC.0 as u16
            } else {
                0
            };
            Some(
                m.params
                    .iter()
                    .enumerate()
                    .map(|(i, id)| {
                        let local = &m.locals[id.index()];
                        let declared = if local.is_final {
                            Flags::FINAL.0 as u16
                        } else {
                            0
                        };
                        merapi_classfile::MethodParameter {
                            name: cb.pool.utf8(local.name.as_str()),
                            access_flags: m.param_flags.get(i).map(|f| f & kept_flags).unwrap_or(
                                if local.synthetic {
                                    Flags::SYNTHETIC.0 as u16
                                } else {
                                    0
                                },
                            ) | declared
                                | synthetic,
                        }
                    })
                    .collect::<Vec<_>>(),
            )
        } else {
            let flags = !m.param_flags.is_empty() && opts.javac >= PARAMETER_FLAGS_SINCE;
            (flags || !m.param_names.is_empty()).then(|| {
                let count = m.param_flags.len().max(m.param_names.len());
                (0..count)
                    .map(|i| merapi_classfile::MethodParameter {
                        name: m
                            .param_names
                            .get(i)
                            .map(|n| cb.pool.utf8(n.as_str()))
                            .unwrap_or(0),
                        access_flags: m.param_flags.get(i).map_or(0, |f| f & kept_flags),
                    })
                    .collect::<Vec<_>>()
            })
        };
        let mut method_annos = method_annotations(unit, m)
            .map(|a| annos.member(&mut cb.pool, a))
            .unwrap_or_default();
        let mut method_default = Vec::new();
        if matches!(method_annos.first(), Some(Attr::AnnotationDefault(_))) {
            let default = method_annos.remove(0);
            if opts.ecj {
                method_annos.push(default);
            } else {
                method_default.push(default);
            }
        }
        if m.flags.contains(Flags::SYNTHETIC) && m.name.as_str().starts_with("lambda$") {
            let compounds: Vec<merapi_check::annotate::TypeCompound> = if m.param_annos.is_empty() {
                m.params
                    .iter()
                    .enumerate()
                    .flat_map(|(i, pid)| {
                        m.locals
                            .get(pid.index())
                            .map(|v| {
                                v.annos
                                    .iter()
                                    .map(|(c, path, _)| merapi_check::annotate::TypeCompound {
                                        anno: c.clone(),
                                        target: merapi_check::annotate::TypeTarget::Parameter(
                                            i as u8,
                                        ),
                                        path: path.clone(),
                                    })
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default()
                    })
                    .collect()
            } else {
                m.param_annos
                    .iter()
                    .map(|(i, (c, path, _))| merapi_check::annotate::TypeCompound {
                        anno: c.clone(),
                        target: merapi_check::annotate::TypeTarget::Parameter(*i),
                        path: path.clone(),
                    })
                    .collect()
            };
            method_annos.extend(annos.types(&mut cb.pool, &compounds));
        }
        let mb = cb.add_method(
            access(m.flags, method_mask),
            m.name.as_str(),
            m.descriptor.as_str(),
        );
        if let Some(code) = codes[mi].take() {
            mb.set_code(code);
        }
        mb.attributes.extend(method_default);
        let deprecated = m.flags.contains(Flags::DEPRECATED);
        if deprecated && opts.ecj {
            mb.attributes.push(Attr::Deprecated);
        }
        if let Some(params) = method_parameters {
            mb.attributes.push(Attr::MethodParameters(params));
        }
        if deprecated && !opts.ecj {
            mb.attributes.push(Attr::Deprecated);
        }
        if let Some(i) = signature {
            mb.attributes.push(Attr::Signature(i));
        }
        mb.attributes.extend(method_annos);
    }
    if let Some(code) = clinit_code {
        let mb = cb.add_method(0x0008, "<clinit>", "()V");
        mb.set_code(code);
    }
    for (mi, m) in unit.methods.iter().enumerate() {
        let mut thrown: Vec<u16> = Vec::new();
        for t in &m.throws {
            let Some(c) = t.erasure(model).class_id() else {
                continue;
            };
            thrown.push(cb.pool.class(model.class_name(c).as_str()));
        }
        if !thrown.is_empty() || m.throws.iter().any(|t| matches!(t, Type::Error)) {
            let mb = &mut cb.methods[mi];
            let at = usize::from(matches!(mb.attributes.first(), Some(Attr::Code(_))));
            mb.attributes.insert(at, Attr::Exceptions(thrown));
        }
    }
    if let Some(sig) = unit.signature {
        let i = cb.pool.descriptor(sig.as_str());
        cb.attributes.push(Attr::Signature(i));
    }
    if opts.source {
        let i = cb.pool.utf8(unit.source_file.as_str());
        cb.attributes.push(Attr::SourceFile(i));
    }
    if unit.flags.contains(Flags::DEPRECATED) {
        cb.attributes.push(Attr::Deprecated);
    }
    let class_annos = annos.declaration(&mut cb.pool, &unit.annotations.class);
    cb.attributes.extend(class_annos);
    let class_types = annos.types(&mut cb.pool, &unit.annotations.class_types);
    cb.attributes.extend(class_types);
    if let Some((class, method)) = unit.nest.enclosing_method {
        let c = cb.pool.class(model.class_name(class).as_str());
        let m = method
            .map(|(n, d)| cb.pool.name_and_type(n.as_str(), d.as_str()))
            .unwrap_or(0);
        cb.attributes.push(Attr::EnclosingMethod {
            class: c,
            method: m,
        });
    }
    if opts.major_version >= 55 {
        if !unit.nest.nest_members.is_empty() {
            let members = unit
                .nest
                .nest_members
                .iter()
                .map(|&c| cb.pool.class(model.class_name(c).as_str()))
                .collect();
            cb.attributes.push(Attr::NestMembers(members));
        }
        if let Some(host) = unit.nest.host {
            let h = cb.pool.class(model.class_name(host).as_str());
            cb.attributes.push(Attr::NestHost(h));
        }
    }
    if let Ok(info) = model.complete(unit.class)
        && info.flags.contains(Flags::RECORD)
    {
        let components = info
            .record_components
            .iter()
            .map(|c| {
                let name = cb.pool.utf8(c.name.as_str());
                let descriptor = cb.pool.descriptor(c.descriptor.as_str());
                let mut attributes = Vec::new();
                if c.generic_signature {
                    let sig = cb.pool.descriptor(&c.ty.signature(model));
                    attributes.push(Attr::Signature(sig));
                }
                if let Some(a) = unit.annotations.component(c.name) {
                    attributes.extend(annos.member(&mut cb.pool, a));
                }
                merapi_classfile::write::RecordComponent {
                    name,
                    descriptor,
                    attributes,
                }
            })
            .collect();
        cb.attributes.push(Attr::Record(components));
    }
    if opts.major_version >= 61 && !unit.nest.permitted.is_empty() {
        let permitted = unit
            .nest
            .permitted
            .iter()
            .map(|&c| cb.pool.class(model.class_name(c).as_str()))
            .collect();
        cb.attributes.push(Attr::PermittedSubclasses(permitted));
    }
    let identity = unit.preview && opts.value_classes;
    let loadable = if opts.value_classes {
        loadable_descriptors(model, unit)
    } else {
        Vec::new()
    };
    let begun = cb.begin_javac_order(generated);
    for (mi, error) in cb.limits.drain(..) {
        let limit = match error {
            WriteError::CodeTooLarge => Limit::Code,
            WriteError::TooMany("local slots") => Limit::Locals,
            _ => Limit::Stack,
        };
        limits.push((mi, method_pos(unit, mi), limit));
    }
    if !limits.is_empty() {
        return Err(Failure::Limits(reported(unit, limits, full)));
    }
    let w = match begun {
        Err(WriteError::BadConstant(index)) if cb.pool.is_method(index) => {
            return Err(Failure::Limits(Vec::new()));
        }
        Err(error) => return Err(write_failure(&cb, error)),
        Ok(w) => w,
    };
    let (inner, entered) = inner_classes(model, unit, &mut cb.pool, w.class_references(), identity);
    if let Some(probe) = enclosing.as_mut()
        && probe.found.is_none()
        && !probe.code_only
    {
        probe.found = entered
            .iter()
            .find_map(|&c| missing_enclosing(model, c, &probe.failed))
            .map(|outer| (outer, None));
    }
    let mut extra = Vec::new();
    if !inner.is_empty() {
        extra.push(Attr::InnerClasses(inner));
    }
    if !loadable.is_empty() {
        let descriptors = loadable.iter().map(|d| cb.pool.descriptor(d)).collect();
        extra.push(Attr::LoadableDescriptors(descriptors));
    }
    let result = cb.finish_javac_order(w, &extra);
    RESOLVE_CACHE.with(|cell| *cell.borrow_mut() = resolve_cache);
    result.map_err(|error| write_failure(&cb, error))
}

fn write_failure(cb: &ClassBuilder, error: WriteError) -> Failure {
    match cb.pool.too_long_utf8() {
        Some(bytes) if error == WriteError::ConstantTooLong => {
            Failure::LongString(string_start(bytes))
        }
        _ => Failure::Write(error),
    }
}

fn string_start(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(20);
    let mut rest = bytes;
    while units.len() < 20
        && let Some((&first, tail)) = rest.split_first()
    {
        let extra = match first {
            0xE0.. => 2,
            0xC0.. => 1,
            _ => 0,
        };
        let mask = [0x7F, 0x1F, 0x0F][extra];
        let continued = tail.iter().take(extra);
        let unit = continued.fold(u16::from(first & mask), |unit, b| {
            unit << 6 | u16::from(b & 0x3F)
        });
        match unit {
            0 => units.extend([0xFFFD; 2]),
            0xD800..=0xDFFF => units.push(0xFFFD),
            _ => units.push(unit),
        }
        rest = tail.get(extra..).unwrap_or_default();
    }
    units.truncate(20);
    String::from_utf16_lossy(&units)
}

fn reported(
    unit: &ClassUnit,
    mut limits: Vec<(usize, TextSize, Limit)>,
    full: bool,
) -> Vec<(TextSize, Limit)> {
    limits.sort_by_key(|(mi, ..)| *mi);
    if full {
        limits.push((usize::MAX, unit.decl_pos, Limit::Pool));
    }
    let mut found: Vec<(TextSize, Limit)> = Vec::with_capacity(limits.len());
    for (_, pos, limit) in limits {
        let known = found.iter().any(|(at, _)| *at == pos);
        if !known && (limit != Limit::String || found.is_empty()) {
            found.push((pos, limit));
        }
    }
    found
}

fn method_pos(unit: &ClassUnit, index: usize) -> TextSize {
    let Some(m) = unit.methods.get(index) else {
        let first = unit.initializers.iter().find(|i| i.is_static());
        return match first {
            Some(Initializer::Field { pos, .. } | Initializer::Block { pos, .. }) => *pos,
            None => unit.decl_pos,
        };
    };
    let implicit = matches!(m.kind, MethodKind::Constructor { implicit: true, .. });
    if implicit || m.flags.contains(Flags::SYNTHETIC) {
        unit.decl_pos
    } else {
        m.pos
    }
}

fn loadable_descriptors(model: &Model, unit: &ClassUnit) -> Vec<String> {
    let module = model.class_module(unit.class);
    let own = model.class_name(unit.class);
    let mut out: Vec<String> = Vec::new();
    let mut consider = |name: &str| {
        if name == own.as_str() {
            return;
        }
        let descriptor = format!("L{name};");
        if out.contains(&descriptor) {
            return;
        }
        let loadable = model
            .find_class(module, name)
            .and_then(|c| model.complete(c).ok())
            .is_some_and(|i| {
                i.flags.contains(Flags::VALUE_CLASS) && i.flags.contains(Flags::FINAL)
            });
        if loadable {
            out.push(descriptor);
        }
    };
    let descriptors = unit
        .fields
        .iter()
        .map(|f| f.descriptor)
        .chain(unit.methods.iter().map(|m| m.descriptor));
    for d in descriptors {
        let d = d.as_str();
        let mut i = 0;
        let bytes = d.as_bytes();
        while i < bytes.len() {
            match bytes[i] {
                b'L' => {
                    let end = d[i..].find(';').map_or(bytes.len(), |e| i + e);
                    consider(&d[i + 1..end]);
                    i = end + 1;
                }
                b'[' => {
                    while i < bytes.len() && bytes[i] == b'[' {
                        i += 1;
                    }
                    if i < bytes.len() && bytes[i] == b'L' {
                        i = d[i..].find(';').map_or(bytes.len(), |e| i + e) + 1;
                    } else {
                        i += 1;
                    }
                }
                _ => i += 1,
            }
        }
    }
    out
}

fn scan_pool(
    pool: &ConstantPoolBuilder,
    from: u16,
    to: u16,
    header: &[Vec<u8>],
    throws_only: &[u16],
    bootstrap: &mut Vec<Vec<u8>>,
) -> Vec<Vec<u8>> {
    let mut names: Vec<Vec<u8>> = Vec::new();
    for i in from..to {
        match pool.get(i) {
            Some(merapi_classfile::write::PoolEntry::Class(_)) => {
                if throws_only.contains(&i) {
                    continue;
                }
                if let Some(n) = pool.class_name_at(i) {
                    if n.first() == Some(&b'[') {
                        descriptor_classes(n, &mut names);
                    } else if has_byte(n, b'$') && !header.iter().any(|h| h.as_slice() == n) {
                        names.push(n.to_vec());
                    }
                }
            }
            Some(merapi_classfile::write::PoolEntry::Fieldref(c, _))
            | Some(merapi_classfile::write::PoolEntry::Methodref(c, _))
            | Some(merapi_classfile::write::PoolEntry::InterfaceMethodref(c, _)) => {
                let c = *c;
                if let Some(n) = pool.class_name_at(c) {
                    if n.first() == Some(&b'[') {
                        descriptor_classes(n, &mut names);
                    } else if has_byte(n, b'$') {
                        names.push(n.to_vec());
                    }
                }
            }
            Some(merapi_classfile::write::PoolEntry::NameAndType(_, d))
            | Some(merapi_classfile::write::PoolEntry::MethodType(d)) => {
                let d = *d;
                if let Some(bytes) = pool.utf8_at(d) {
                    if bytes.starts_with(b"(Ljava/lang/invoke/MethodHandles$Lookup;") {
                        descriptor_classes(bytes, bootstrap);
                    } else {
                        descriptor_classes(bytes, &mut names);
                    }
                }
            }
            _ => {}
        }
    }
    names
}

fn descriptor_classes(d: &[u8], out: &mut Vec<Vec<u8>>) {
    if !has_dollar_or_dot(d) {
        return;
    }
    let mut p = SigScan { d, i: 0, out };
    if p.peek() == Some(b'<') {
        p.formals();
    }
    while p.i < d.len() {
        match p.peek() {
            Some(b'(' | b')' | b'^') => p.i += 1,
            Some(_) => {
                let before = p.i;
                p.ty();
                if p.i == before {
                    p.i += 1;
                }
            }
            None => break,
        }
    }
}

struct SigScan<'a, 'o> {
    d: &'a [u8],
    i: usize,
    out: &'o mut Vec<Vec<u8>>,
}

impl SigScan<'_, '_> {
    fn peek(&self) -> Option<u8> {
        self.d.get(self.i).copied()
    }

    fn keep(&mut self, prefix: &[u8], start: usize) {
        let tail = &self.d[start..self.i];
        if has_byte(prefix, b'$') || has_byte(tail, b'$') {
            let mut name = Vec::with_capacity(prefix.len() + tail.len());
            name.extend_from_slice(prefix);
            name.extend_from_slice(tail);
            self.out.push(name);
        }
    }

    fn formals(&mut self) {
        self.i += 1;
        while let Some(c) = self.peek() {
            if c == b'>' {
                self.i += 1;
                return;
            }
            while let Some(c) = self.peek() {
                if c == b':' {
                    break;
                }
                self.i += 1;
            }
            while self.peek() == Some(b':') {
                self.i += 1;
                if matches!(self.peek(), Some(b'L' | b'T' | b'[')) {
                    self.ty();
                }
            }
        }
    }

    fn ty(&mut self) {
        match self.peek() {
            Some(b'[') => {
                self.i += 1;
                self.ty();
            }
            Some(b'T') => {
                while let Some(c) = self.peek() {
                    self.i += 1;
                    if c == b';' {
                        break;
                    }
                }
            }
            Some(b'L') => {
                self.i += 1;
                let mut name = Vec::new();
                let mut start = self.i;
                while let Some(c) = self.peek() {
                    match c {
                        b';' => {
                            break;
                        }
                        b'<' => {
                            self.keep(&name, start);
                            name.extend_from_slice(&self.d[start..self.i]);
                            self.i += 1;
                            while let Some(c) = self.peek() {
                                if c == b'>' {
                                    self.i += 1;
                                    break;
                                }
                                if matches!(c, b'*' | b'+' | b'-') {
                                    self.i += 1;
                                    continue;
                                }
                                let before = self.i;
                                self.ty();
                                if self.i == before {
                                    self.i += 1;
                                }
                            }
                            start = self.i;
                        }
                        b'.' => {
                            name.extend_from_slice(&self.d[start..self.i]);
                            name.push(b'$');
                            self.i += 1;
                            start = self.i;
                        }
                        _ => self.i += 1,
                    }
                }
                self.keep(&name, start);
                if self.peek() == Some(b';') {
                    self.i += 1;
                }
            }
            Some(_) => self.i += 1,
            None => {}
        }
    }
}

fn method_annotations<'u>(
    unit: &'u ClassUnit,
    m: &merapi_check::ir::MethodUnit,
) -> Option<&'u merapi_check::annotate::MemberAnnotations> {
    let record = unit.flags.contains(Flags::RECORD);
    if m.flags.contains(Flags::BRIDGE) {
        let (_, _, target) = unit
            .annotations
            .bridges
            .iter()
            .find(|(n, d, _)| *n == m.name && *d == m.descriptor)?;
        if target.owner != unit.class {
            return unit.annotations.inherited(m.name, m.descriptor);
        }
        return unit
            .annotations
            .method(target.name, target.descriptor, m.pos, record);
    }
    if m.flags.contains(Flags::SYNTHETIC) {
        return None;
    }
    unit.annotations.method(m.name, m.descriptor, m.pos, record)
}

fn enter_class_name(
    model: &Model,
    module: merapi_model::ModuleId,
    n: &[u8],
    entered: &mut Vec<merapi_model::ClassId>,
) {
    if let Ok(name) = std::str::from_utf8(n)
        && let Some(c) = model.find_class(module, name)
    {
        enter_inner(model, c, entered);
    }
}

fn inner_classes(
    model: &Model,
    unit: &ClassUnit,
    pool: &mut ConstantPoolBuilder,
    references: &[ClassReference],
    identity: bool,
) -> (Vec<InnerClass>, Vec<merapi_model::ClassId>) {
    let module = model.class_module(unit.class);
    let mut entered: Vec<merapi_model::ClassId> = Vec::new();
    let mut seen = vec![false; pool.len() + 1];
    let mut names: Vec<Vec<u8>> = Vec::new();
    for r in references {
        match *r {
            ClassReference::Name(n) => {
                match seen.get_mut(n as usize) {
                    Some(s) if !*s => *s = true,
                    _ => continue,
                }
                if let Some(b) = pool.utf8_at(n) {
                    if b.first() == Some(&b'[') {
                        descriptor_classes(b, &mut names);
                    } else if has_byte(b, b'$') {
                        enter_class_name(model, module, b, &mut entered);
                    }
                }
            }
            ClassReference::Descriptor(d) => {
                match seen.get_mut(d as usize) {
                    Some(s) if !*s => *s = true,
                    _ => continue,
                }
                if let Some(b) = pool.utf8_at(d) {
                    descriptor_classes(b, &mut names);
                }
            }
            ClassReference::MemberTypes => {
                for &c in unit
                    .nest
                    .members
                    .iter()
                    .rev()
                    .chain(unit.nest.local_classes.iter())
                {
                    enter_inner(model, c, &mut entered);
                }
            }
        }
        for n in names.drain(..) {
            enter_class_name(model, module, &n, &mut entered);
        }
    }
    let mut out = Vec::new();
    for &c in &entered {
        if model.class_name(c).as_str() == LOOKUP {
            let inner_class = pool.class(LOOKUP);
            let outer_class = pool.class("java/lang/invoke/MethodHandles");
            let inner_name = pool.utf8("Lookup");
            out.push(InnerClass {
                inner_class,
                outer_class,
                inner_name,
                access_flags: if identity { 0x0039 } else { 0x0019 },
            });
            continue;
        }
        let Ok(info) = model.complete(c) else {
            continue;
        };
        let inner_class = pool.class(model.class_name(c).as_str());
        let (outer_class, anonymous) = match info.nesting {
            merapi_model::Nesting::Member { outer } => {
                (pool.class(model.class_name(outer).as_str()), false)
            }
            merapi_model::Nesting::Anonymous { .. } => (0, true),
            _ => (0, false),
        };
        let inner_name = if anonymous || info.simple_name.as_str().is_empty() {
            0
        } else {
            pool.utf8(info.simple_name.as_str())
        };
        let mut flags = info.flags.0 & 0x761F;
        if info.flags.contains(Flags::ENUM)
            && !info
                .flags
                .intersects(Flags(Flags::FINAL.0 | Flags::ABSTRACT.0))
            && model.is_abstract_enum(c)
        {
            flags |= Flags::ABSTRACT.0;
        }
        if flags & Flags::INTERFACE.0 != 0 {
            flags |= Flags::ABSTRACT.0;
        } else if identity && !info.flags.contains(Flags::VALUE_CLASS) {
            flags |= Flags::SUPER.0;
        }
        out.push(InnerClass {
            inner_class,
            outer_class,
            inner_name,
            access_flags: flags as u16,
        });
    }
    (out, entered)
}

const LAMBDAS_AFTER_LOWER_SINCE: u32 = 23;

fn gen_order(unit: &ClassUnit, javac: u32) -> Vec<usize> {
    let mut access: Vec<(u32, u32, usize)> = Vec::new();
    let mut next = 0;
    for (i, m) in unit.methods.iter().enumerate() {
        if !m.flags.contains(Flags::SYNTHETIC) {
            continue;
        }
        if matches!(m.kind, MethodKind::Constructor { .. }) {
            access.push((next, 0, i));
            next += 1;
        } else if let Some(n) = m
            .name
            .as_str()
            .strip_prefix("access$")
            .and_then(|n| n.parse::<u32>().ok())
            .filter(|_| m.flags.contains(Flags::STATIC))
        {
            next = next.max(n / 100 + 1);
            access.push((n / 100, n % 100, i));
        }
    }
    access.sort_by_key(|a| std::cmp::Reverse((a.0, a.1)));
    let mut order: Vec<usize> = access.iter().map(|a| a.2).collect();
    if unit.flags.contains(Flags::ENUM) {
        for name in ["$values", "values", "valueOf"] {
            if let Some(i) = unit.methods.iter().position(|m| {
                m.name.as_str() == name
                    && m.flags.contains(Flags::STATIC)
                    && (name != "valueOf"
                        || m.descriptor.as_str().starts_with("(Ljava/lang/String;)"))
            }) {
                order.push(i);
            }
        }
    }
    let mut last: Vec<usize> = Vec::new();
    if unit.flags.contains(Flags::RECORD) {
        for wanted in [true, false] {
            last.extend((0..unit.methods.len()).filter(|&i| {
                matches!(unit.methods[i].kind, MethodKind::RecordMember { accessor } if accessor == wanted)
            }));
        }
        if !last.is_empty() && javac >= LAMBDAS_AFTER_LOWER_SINCE {
            last.extend((0..unit.methods.len()).filter(|&i| {
                let m = &unit.methods[i];
                m.flags.contains(Flags::SYNTHETIC)
                    && (m.name.as_str().starts_with("lambda$")
                        || m.name.as_str().starts_with("$deserializeLambda$"))
            }));
        }
    }
    if order.is_empty() && last.is_empty() {
        return (0..unit.methods.len()).collect();
    }
    let mut taken = vec![false; unit.methods.len()];
    for &i in order.iter().chain(&last) {
        taken[i] = true;
    }
    let from = order.len();
    order.extend((0..unit.methods.len()).filter(|&i| !taken[i]));
    if unit.flags.contains(Flags::RECORD) {
        order[from..].sort_by_key(|&i| {
            !matches!(
                unit.methods[i].kind,
                MethodKind::Constructor {
                    generated: true,
                    ..
                }
            )
        });
        let declared: Vec<usize> = (from..order.len())
            .filter(|&at| {
                let m = &unit.methods[order[at]];
                !m.flags.contains(Flags::SYNTHETIC)
                    && m.name.as_str() != "<clinit>"
                    && !matches!(
                        m.kind,
                        MethodKind::Constructor {
                            generated: true,
                            ..
                        }
                    )
            })
            .collect();
        let mut sorted: Vec<usize> = declared.iter().map(|&at| order[at]).collect();
        sorted.sort_by_key(|&i| unit.methods[i].pos);
        for (at, i) in declared.into_iter().zip(sorted) {
            order[at] = i;
        }
    }
    order.extend(last);
    order
}

const LOOKUP: &str = "java/lang/invoke/MethodHandles$Lookup";

fn enter_inner(model: &Model, c: merapi_model::ClassId, entered: &mut Vec<merapi_model::ClassId>) {
    if entered.contains(&c) {
        return;
    }
    if !has_byte(model.class_name(c).as_str().as_bytes(), b'$') {
        return;
    }
    if model.class_name(c).as_str() == LOOKUP {
        entered.push(c);
        return;
    }
    let Ok(info) = model.complete(c) else {
        return;
    };
    let outer = match info.nesting {
        merapi_model::Nesting::TopLevel => return,
        merapi_model::Nesting::Member { outer } => outer,
        merapi_model::Nesting::Local { enclosing }
        | merapi_model::Nesting::Anonymous { enclosing } => enclosing,
    };
    enter_inner(model, outer, entered);
    if !entered.contains(&c) {
        entered.push(c);
    }
}

fn proxy_reads(
    unit: &ClassUnit,
    pos: merapi_span::TextSize,
    class_reads: &Option<Vec<(MemberRef, Type)>>,
) -> Vec<(MemberRef, Type, bool)> {
    let own = unit
        .nest
        .early_reads
        .iter()
        .filter(|(owner, _, _)| *owner == Some(pos))
        .map(|(_, f, t)| (*f, t.clone()));
    let reads = match class_reads {
        Some(all) => {
            let mut reads = all.clone();
            for (f, t) in own {
                if !reads.iter().any(|(g, _)| *g == f) {
                    reads.push((f, t));
                }
            }
            reads
        }
        None => own.collect(),
    };
    reads
        .into_iter()
        .map(|(f, t)| {
            let zero = unit
                .fields
                .iter()
                .find(|u| u.name == f.name && u.descriptor == f.descriptor)
                .is_some_and(|u| {
                    !u.has_init && !u.flags.intersects(Flags(Flags::FINAL.0 | Flags::STRICT.0))
                });
            (f, t, zero)
        })
        .collect()
}

fn init_redirects(
    unit: &ClassUnit,
    m: &MethodUnit,
    g: &MethodGen<'_, '_>,
) -> Vec<(MemberRef, u16, Type)> {
    let mut out = Vec::new();
    if let (Some(f), Some(&p)) = (unit.nest.outer_this, m.params.first()) {
        out.push((f, g.param_slot(p), m.locals[p.index()].ty.clone()));
    }
    let caps = &unit.nest.captured;
    if caps.len() <= m.params.len() {
        let start = m.params.len() - caps.len();
        for (v, &p) in caps.iter().zip(&m.params[start..]) {
            out.push((v.field, g.param_slot(p), v.ty.clone()));
        }
    }
    out
}

fn gen_instance_inits<'u>(g: &mut MethodGen<'_, 'u>, unit: &'u ClassUnit, fields: bool) {
    for init in unit.initializers.iter().filter(|i| !i.is_static()) {
        match init {
            Initializer::Field {
                field,
                value,
                pos,
                start,
                locals,
                ..
            } if fields => {
                g.enter_table(locals);
                g.gen_field_init(field, value, false, *pos, *start);
                g.leave_table();
            }
            Initializer::Block { locals, body, .. } if !fields => {
                g.enter_table(locals);
                g.gen_block(body);
                g.leave_table();
            }
            _ => {}
        }
    }
}

fn gen_initializers<'u>(g: &mut MethodGen<'_, 'u>, unit: &'u ClassUnit, statics: bool) {
    for init in unit
        .initializers
        .iter()
        .filter(|i| i.is_static() == statics)
    {
        match init {
            Initializer::Field {
                is_static,
                field,
                value,
                pos,
                start,
                locals,
                ..
            } => {
                g.enter_table(locals);
                let decl = if *is_static { *pos } else { *start };
                g.gen_field_init(field, value, *is_static, *pos, decl);
                g.leave_table();
            }
            Initializer::Block { locals, body, .. } => {
                g.enter_table(locals);
                g.gen_block(body);
                g.leave_table();
            }
        }
    }
    let _ = StmtKind::Empty;
}
