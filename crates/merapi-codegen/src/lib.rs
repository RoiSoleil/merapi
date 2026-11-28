mod method;
mod state;

use merapi_check::ir::{ClassUnit, Const, Initializer, MethodKind, StmtKind};
use merapi_classfile::InnerClass;
use merapi_classfile::write::{Attr, ClassBuilder, WriteError};
use merapi_model::{Flags, Model, Type};
use merapi_span::SourceFile;

use crate::method::MethodGen;

#[derive(Clone, Copy, Debug)]
pub struct CodegenOptions {
    pub major_version: u16,
    pub lines: bool,
    pub vars: bool,
    pub source: bool,
}

fn access(flags: Flags, mask: u32) -> u16 {
    (flags.0 & mask & 0xFFFF) as u16
}

pub fn generate(
    model: &Model,
    unit: &ClassUnit,
    source: &SourceFile,
    opts: &CodegenOptions,
) -> Result<Vec<u8>, WriteError> {
    let super_name = unit.superclass.map(|s| model.class_name(s));
    let mut class_flags = unit.flags;
    if class_flags.contains(Flags::PROTECTED) {
        class_flags = Flags(class_flags.0 | Flags::PUBLIC.0);
    }
    let mut cb = ClassBuilder::new(
        opts.major_version,
        access(class_flags, 0x7631),
        unit.name.as_str(),
        super_name.map(|s| s.as_str()),
    );
    for &i in &unit.interfaces {
        cb.add_interface(model.class_name(i).as_str());
    }
    for f in &unit.fields {
        let constant = f.constant.as_ref().map(|c| match (c, &f.ty) {
            (Const::Int(v), _) => cb.pool.integer(*v),
            (Const::Long(v), _) => cb.pool.long(*v),
            (Const::Float(v), _) => cb.pool.float(*v),
            (Const::Double(v), _) => cb.pool.double(*v),
            (Const::String(s), _) => cb.pool.string_utf16(s),
        });
        let fb = cb.add_field(
            access(f.flags, 0x50DF),
            f.name.as_str(),
            f.descriptor.as_str(),
        );
        if let Some(c) = constant {
            fb.attributes.push(Attr::ConstantValue(c));
        }
        if let Some(sig) = f.signature {
            let i = cb.pool.utf8(sig.as_str());
            cb.fields
                .last_mut()
                .expect("field just added")
                .attributes
                .push(Attr::Signature(i));
        }
    }
    if unit.uses_assert {
        cb.add_field(0x1018, "$assertionsDisabled", "Z");
    }
    let method_mask = if opts.major_version >= 61 {
        0x1DFF & !Flags::STRICT.0
    } else {
        0x1DFF
    };
    let mut uses_indy = false;
    for m in &unit.methods {
        let is_static = m.flags.contains(Flags::STATIC);
        let code = match &m.body {
            Some(body) => {
                let ctor = matches!(m.kind, MethodKind::Constructor { .. });
                let mut g = MethodGen::new(
                    model,
                    unit,
                    source,
                    opts,
                    &mut cb.pool,
                    is_static,
                    ctor,
                    m.ret.clone(),
                );
                g.enter_table(&m.locals);
                for &p in &m.params {
                    g.param(p);
                }
                let mut stmts = body.stmts.iter();
                if let MethodKind::Constructor { calls_this, .. } = m.kind {
                    if let Some(first) = stmts.next() {
                        g.gen_stmt(first);
                    }
                    if !calls_this {
                        gen_initializers(&mut g, unit, false);
                    }
                }
                for s in stmts {
                    g.gen_stmt(s);
                }
                g.gen_return_if_alive(body.end);
                let (code, indy) = g.finish();
                uses_indy |= indy;
                Some(code)
            }
            None => None,
        };
        let thrown: Vec<u16> = m
            .throws
            .iter()
            .filter_map(|t| t.erasure(model).class_id())
            .map(|c| cb.pool.class(model.class_name(c).as_str()))
            .collect();
        let signature = m.signature.map(|s| cb.pool.utf8(s.as_str()));
        let mb = cb.add_method(
            access(m.flags, method_mask),
            m.name.as_str(),
            m.descriptor.as_str(),
        );
        if let Some(code) = code {
            mb.set_code(code);
        }
        if !thrown.is_empty() {
            mb.attributes.push(Attr::Exceptions(thrown));
        }
        if !m.param_flags.is_empty() {
            mb.attributes.push(Attr::MethodParameters(
                m.param_flags
                    .iter()
                    .map(|&f| merapi_classfile::MethodParameter {
                        name: 0,
                        access_flags: f,
                    })
                    .collect(),
            ));
        }
        if let Some(i) = signature {
            mb.attributes.push(Attr::Signature(i));
        }
    }
    if unit.uses_assert || unit.initializers.iter().any(Initializer::is_static) {
        let mut g = MethodGen::new(
            model,
            unit,
            source,
            opts,
            &mut cb.pool,
            true,
            false,
            Type::Void,
        );
        if unit.uses_assert {
            g.gen_assertions_init(unit.decl_pos);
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
            .unwrap_or(unit.decl_pos);
        g.gen_return_if_alive(end);
        let (code, indy) = g.finish();
        uses_indy |= indy;
        let mb = cb.add_method(0x0008, "<clinit>", "()V");
        mb.set_code(code);
    }
    if let Some(sig) = unit.signature {
        let i = cb.pool.utf8(sig.as_str());
        cb.attributes.push(Attr::Signature(i));
    }
    if opts.source {
        let i = cb.pool.utf8(unit.source_file.as_str());
        cb.attributes.push(Attr::SourceFile(i));
    }
    let _ = uses_indy;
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
    if opts.major_version >= 61 && !unit.nest.permitted.is_empty() {
        let permitted = unit
            .nest
            .permitted
            .iter()
            .map(|&c| cb.pool.class(model.class_name(c).as_str()))
            .collect();
        cb.attributes.push(Attr::PermittedSubclasses(permitted));
    }
    let inner = inner_classes(model, unit, &mut cb);
    if !inner.is_empty() {
        cb.attributes.push(Attr::InnerClasses(inner));
    }
    cb.to_bytes()
}

fn descriptor_classes(d: &[u8], out: &mut Vec<Vec<u8>>) {
    let mut i = 0;
    while i < d.len() {
        if d[i] == b'L' {
            let start = i + 1;
            let mut j = start;
            let mut depth = 0;
            while j < d.len() {
                match d[j] {
                    b'<' => depth += 1,
                    b'>' => depth -= 1,
                    b';' if depth == 0 => break,
                    _ => {}
                }
                j += 1;
            }
            let full = &d[start..j.min(d.len())];
            let mut name = Vec::new();
            let mut k = 0;
            let mut level = 0;
            while k < full.len() {
                match full[k] {
                    b'<' => {
                        if level == 0 {
                            out.push(name.clone());
                        }
                        level += 1;
                    }
                    b'>' => level -= 1,
                    b'.' if level == 0 => {
                        name.push(b'$');
                    }
                    c if level == 0 => name.push(c),
                    _ => {}
                }
                k += 1;
            }
            out.push(name);
            let inner_args = &d[start..j.min(d.len())];
            if inner_args.contains(&b'<') {
                let open = inner_args.iter().position(|&c| c == b'<').unwrap_or(0);
                descriptor_classes(&inner_args[open..], out);
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }
}

fn inner_classes(model: &Model, unit: &ClassUnit, cb: &mut ClassBuilder) -> Vec<InnerClass> {
    let mut names: Vec<Vec<u8>> = Vec::new();
    let count = cb.pool.len() as u16;
    for i in 1..count {
        match cb.pool.get(i) {
            Some(merapi_classfile::write::PoolEntry::Class(_)) => {
                if let Some(n) = cb.pool.class_name_at(i) {
                    if n.first() == Some(&b'[') {
                        descriptor_classes(n, &mut names);
                    } else {
                        names.push(n.to_vec());
                    }
                }
            }
            Some(merapi_classfile::write::PoolEntry::NameAndType(_, d))
            | Some(merapi_classfile::write::PoolEntry::MethodType(d)) => {
                let d = *d;
                if let Some(bytes) = cb.pool.utf8_at(d) {
                    let bytes = bytes.to_vec();
                    descriptor_classes(&bytes, &mut names);
                }
            }
            _ => {}
        }
    }
    for &c in unit
        .nest
        .members
        .iter()
        .rev()
        .chain(unit.nest.local_classes.iter())
    {
        names.push(model.class_name(c).as_str().as_bytes().to_vec());
    }
    for f in &unit.fields {
        descriptor_classes(f.descriptor.as_str().as_bytes(), &mut names);
        if let Some(s) = f.signature {
            descriptor_classes(s.as_str().as_bytes(), &mut names);
        }
    }
    for m in &unit.methods {
        descriptor_classes(m.descriptor.as_str().as_bytes(), &mut names);
        if let Some(s) = m.signature {
            descriptor_classes(s.as_str().as_bytes(), &mut names);
        }
    }
    if let Some(s) = unit.signature {
        descriptor_classes(s.as_str().as_bytes(), &mut names);
    }
    let mut entered: Vec<merapi_model::ClassId> = Vec::new();
    for n in names {
        if !n.contains(&b'$') {
            continue;
        }
        let Ok(name) = std::str::from_utf8(&n) else {
            continue;
        };
        if let Some(c) = model.find(name) {
            enter_inner(model, c, &mut entered);
        }
    }
    let mut out = Vec::new();
    for c in entered {
        let Ok(info) = model.complete(c) else {
            continue;
        };
        let inner_class = cb.pool.class(model.class_name(c).as_str());
        let (outer_class, anonymous) = match info.nesting {
            merapi_model::Nesting::Member { outer } => {
                (cb.pool.class(model.class_name(outer).as_str()), false)
            }
            merapi_model::Nesting::Anonymous { .. } => (0, true),
            _ => (0, false),
        };
        let inner_name = if anonymous || info.simple_name.as_str().is_empty() {
            0
        } else {
            cb.pool.utf8(info.simple_name.as_str())
        };
        let mut flags = info.flags.0 & 0x761F;
        if flags & Flags::INTERFACE.0 != 0 {
            flags |= Flags::ABSTRACT.0;
        }
        out.push(InnerClass {
            inner_class,
            outer_class,
            inner_name,
            access_flags: flags as u16,
        });
    }
    out
}

fn enter_inner(model: &Model, c: merapi_model::ClassId, entered: &mut Vec<merapi_model::ClassId>) {
    if entered.contains(&c) {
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
                locals,
            } => {
                g.enter_table(locals);
                g.gen_field_init(field, value, *is_static, *pos);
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
