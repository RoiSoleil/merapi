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
    let mut cb = ClassBuilder::new(
        opts.major_version,
        access(unit.flags, 0x7631),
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
    if uses_indy {
        let inner = cb.pool.class("java/lang/invoke/MethodHandles$Lookup");
        let outer = cb.pool.class("java/lang/invoke/MethodHandles");
        let name = cb.pool.utf8("Lookup");
        cb.attributes.push(Attr::InnerClasses(vec![InnerClass {
            inner_class: inner,
            outer_class: outer,
            inner_name: name,
            access_flags: 0x0019,
        }]));
    }
    cb.to_bytes()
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
