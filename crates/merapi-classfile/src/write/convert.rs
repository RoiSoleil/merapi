use std::collections::HashMap;

use crate::annotation::{self as ra, TargetInfo as RTarget};
use crate::attribute::{Attribute, BootstrapMethod, Code};
use crate::class::{Attributes, ClassFile};
use crate::constant::{Constant, ConstantPool};
use crate::error::{Error, ErrorKind, Result};
use crate::insn::Instruction;
use crate::stackmap::{StackMapFrame, VerificationType};
use crate::write::class::{ClassBuilder, FieldBuilder, MethodBuilder};
use crate::write::code::{
    CodeAttr, CodeBuilder, Frame, FrameSpec, Handler, Insn, Label, LocalVar, MethodContext, VType,
    initial_locals,
};
use crate::write::model::{
    Annotation, Attr, ElementValue, LocalVarTarget, ModuleAttr, ModuleExport, RecordComponent,
    TargetInfo, TypeAnnotation,
};
use crate::write::pool::{ConstantPoolBuilder, PoolEntry};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Preserve,
    Rebuild { compute_maxs: bool },
}

fn unrepresentable(at: usize) -> Error {
    Error::new(ErrorKind::BadInstruction, at)
}

struct Converter<'a, 'b> {
    cp: &'b ConstantPool<'a>,
    pool: ConstantPoolBuilder,
    mode: Mode,
    memo: Vec<u16>,
    busy: Vec<bool>,
    bootstrap: Vec<BootstrapMethod<'a>>,
    bootstrap_memo: HashMap<u16, u16>,
}

pub fn from_class(cf: &ClassFile<'_>, mode: Mode) -> Result<ClassBuilder> {
    let cp = &cf.constant_pool;
    let mut bootstrap = Vec::new();
    if let Some(raw) = cf.attribute("BootstrapMethods")
        && let Ok(Attribute::BootstrapMethods(seq)) = raw.decode(cp)
        && let Ok(v) = seq.to_vec()
    {
        bootstrap = v;
    }
    let mut pool = ConstantPoolBuilder::with_capacity(cp.len());
    if mode == Mode::Preserve {
        let mut i = 1usize;
        while i < cp.len() {
            match cp.get(i as u16) {
                Ok(c) => {
                    let e = entry_of(&c);
                    i += if e.is_wide() { 2 } else { 1 };
                    pool.push_unshared(e);
                }
                Err(_) => {
                    pool.push_unusable();
                    i += 1;
                }
            }
        }
        for b in &bootstrap {
            pool.push_bootstrap(b.method_ref, b.arguments.iter().collect());
        }
    }
    let mut cv = Converter {
        cp,
        pool,
        mode,
        memo: vec![0; cp.len()],
        busy: vec![false; cp.len()],
        bootstrap,
        bootstrap_memo: HashMap::new(),
    };
    let this_class = cv.idx(cf.this_class)?;
    let super_class = cv.idx(cf.super_class)?;
    let interfaces = cf
        .interfaces
        .iter()
        .map(|i| cv.idx(i))
        .collect::<Result<Vec<_>>>()?;
    let mut fields = Vec::with_capacity(cf.fields.len());
    for f in cf.fields.iter() {
        fields.push(FieldBuilder {
            access_flags: f.access_flags,
            name: cv.idx(f.name_index)?,
            descriptor: cv.idx(f.descriptor_index)?,
            attributes: cv.attributes(f.attributes, None)?,
        });
    }
    let mut methods = Vec::with_capacity(cf.methods.len());
    for m in cf.methods.iter() {
        let name = cv.idx(m.name_index)?;
        let descriptor = cv.idx(m.descriptor_index)?;
        let is_init = cp.utf8(m.name_index)?.as_bytes() == b"<init>";
        let ctx = MethodContext {
            this_class,
            access_flags: m.access_flags,
            is_init,
            descriptor: cp.utf8(m.descriptor_index)?.as_bytes().to_vec().into(),
        };
        methods.push(MethodBuilder {
            access_flags: m.access_flags,
            name,
            descriptor,
            attributes: cv.attributes(m.attributes, Some(&ctx))?,
        });
    }
    let attributes = cv.attributes(cf.attributes, None)?;
    let mut b = ClassBuilder::with_pool(cv.pool);
    b.minor_version = cf.minor_version;
    b.major_version = cf.major_version;
    b.access_flags = cf.access_flags;
    b.this_class = this_class;
    b.super_class = super_class;
    b.interfaces = interfaces;
    b.fields = fields;
    b.methods = methods;
    b.attributes = attributes;
    Ok(b)
}

fn entry_of(c: &Constant<'_>) -> PoolEntry {
    match *c {
        Constant::Utf8(s) => PoolEntry::Utf8(s.as_bytes().into()),
        Constant::Integer(v) => PoolEntry::Integer(v),
        Constant::Float(v) => PoolEntry::Float(v.to_bits()),
        Constant::Long(v) => PoolEntry::Long(v),
        Constant::Double(v) => PoolEntry::Double(v.to_bits()),
        Constant::Class { name } => PoolEntry::Class(name),
        Constant::String { string } => PoolEntry::String(string),
        Constant::Fieldref {
            class,
            name_and_type,
        } => PoolEntry::Fieldref(class, name_and_type),
        Constant::Methodref {
            class,
            name_and_type,
        } => PoolEntry::Methodref(class, name_and_type),
        Constant::InterfaceMethodref {
            class,
            name_and_type,
        } => PoolEntry::InterfaceMethodref(class, name_and_type),
        Constant::NameAndType { name, descriptor } => PoolEntry::NameAndType(name, descriptor),
        Constant::MethodHandle { kind, reference } => PoolEntry::MethodHandle(kind, reference),
        Constant::MethodType { descriptor } => PoolEntry::MethodType(descriptor),
        Constant::Dynamic {
            bootstrap_method,
            name_and_type,
        } => PoolEntry::Dynamic(bootstrap_method, name_and_type),
        Constant::InvokeDynamic {
            bootstrap_method,
            name_and_type,
        } => PoolEntry::InvokeDynamic(bootstrap_method, name_and_type),
        Constant::Module { name } => PoolEntry::Module(name),
        Constant::Package { name } => PoolEntry::Package(name),
    }
}

struct Positions {
    boundary: Vec<bool>,
    labels: Vec<Option<Label>>,
}

impl Positions {
    fn label(&mut self, b: &mut CodeBuilder, off: i64) -> Result<Label> {
        let ok = off >= 0 && (off as usize) < self.boundary.len() && self.boundary[off as usize];
        if !ok {
            return Err(unrepresentable(off.max(0) as usize));
        }
        let slot = &mut self.labels[off as usize];
        Ok(*slot.get_or_insert_with(|| b.new_label()))
    }
}

impl<'a> Converter<'a, '_> {
    fn idx(&mut self, i: u16) -> Result<u16> {
        if self.mode == Mode::Preserve || i == 0 {
            return Ok(i);
        }
        let slot = i as usize;
        if slot >= self.memo.len() {
            return Err(Error::new(ErrorKind::BadConstantIndex(i), 0));
        }
        if self.memo[slot] != 0 {
            return Ok(self.memo[slot]);
        }
        if self.busy[slot] {
            return Err(Error::new(ErrorKind::BadConstantIndex(i), 0));
        }
        self.busy[slot] = true;
        let c = self.cp.get(i)?;
        let e = match c {
            Constant::Class { name } => PoolEntry::Class(self.idx(name)?),
            Constant::String { string } => PoolEntry::String(self.idx(string)?),
            Constant::Fieldref {
                class,
                name_and_type,
            } => PoolEntry::Fieldref(self.idx(class)?, self.idx(name_and_type)?),
            Constant::Methodref {
                class,
                name_and_type,
            } => PoolEntry::Methodref(self.idx(class)?, self.idx(name_and_type)?),
            Constant::InterfaceMethodref {
                class,
                name_and_type,
            } => PoolEntry::InterfaceMethodref(self.idx(class)?, self.idx(name_and_type)?),
            Constant::NameAndType { name, descriptor } => {
                PoolEntry::NameAndType(self.idx(name)?, self.idx(descriptor)?)
            }
            Constant::MethodHandle { kind, reference } => {
                PoolEntry::MethodHandle(kind, self.idx(reference)?)
            }
            Constant::MethodType { descriptor } => PoolEntry::MethodType(self.idx(descriptor)?),
            Constant::Dynamic {
                bootstrap_method,
                name_and_type,
            } => PoolEntry::Dynamic(self.bootstrap(bootstrap_method)?, self.idx(name_and_type)?),
            Constant::InvokeDynamic {
                bootstrap_method,
                name_and_type,
            } => PoolEntry::InvokeDynamic(
                self.bootstrap(bootstrap_method)?,
                self.idx(name_and_type)?,
            ),
            Constant::Module { name } => PoolEntry::Module(self.idx(name)?),
            Constant::Package { name } => PoolEntry::Package(self.idx(name)?),
            other => entry_of(&other),
        };
        let n = self.pool.add(e);
        self.memo[slot] = n;
        self.busy[slot] = false;
        Ok(n)
    }

    fn bootstrap(&mut self, b: u16) -> Result<u16> {
        if let Some(&n) = self.bootstrap_memo.get(&b) {
            return Ok(n);
        }
        let m = *self
            .bootstrap
            .get(b as usize)
            .ok_or(Error::new(ErrorKind::BadConstantIndex(b), 0))?;
        let mh = self.idx(m.method_ref)?;
        let args = m
            .arguments
            .iter()
            .map(|a| self.idx(a))
            .collect::<Result<Vec<_>>>()?;
        let n = self.pool.bootstrap_method(mh, &args);
        self.bootstrap_memo.insert(b, n);
        Ok(n)
    }

    fn idx_list(&mut self, t: crate::cursor::Table<'_, u16>) -> Result<Vec<u16>> {
        t.iter().map(|i| self.idx(i)).collect()
    }

    fn attributes(
        &mut self,
        attrs: Attributes<'a>,
        ctx: Option<&MethodContext>,
    ) -> Result<Vec<Attr>> {
        let mut out = Vec::with_capacity(attrs.len());
        for raw in attrs.iter() {
            let converted = raw.decode(self.cp).and_then(|a| self.attribute(a, ctx));
            match converted {
                Ok(Some(a)) => out.push(a),
                Ok(None) => {}
                Err(e) => {
                    if self.mode == Mode::Preserve {
                        out.push(Attr::Raw {
                            name: raw.name_index,
                            data: raw.data.to_vec(),
                        });
                    } else {
                        return Err(e);
                    }
                }
            }
        }
        Ok(out)
    }

    fn attribute(&mut self, a: Attribute<'a>, ctx: Option<&MethodContext>) -> Result<Option<Attr>> {
        Ok(Some(match a {
            Attribute::ConstantValue(i) => Attr::ConstantValue(self.idx(i)?),
            Attribute::Code(code) => {
                let ctx = ctx.ok_or(unrepresentable(0))?;
                Attr::Code(Box::new(self.code(&code, ctx)?))
            }
            Attribute::Exceptions(t) => Attr::Exceptions(self.idx_list(t)?),
            Attribute::InnerClasses(t) => {
                let mut v = Vec::with_capacity(t.len());
                for mut c in t.iter() {
                    c.inner_class = self.idx(c.inner_class)?;
                    c.outer_class = self.idx(c.outer_class)?;
                    c.inner_name = self.idx(c.inner_name)?;
                    v.push(c);
                }
                Attr::InnerClasses(v)
            }
            Attribute::EnclosingMethod(e) => Attr::EnclosingMethod {
                class: self.idx(e.class)?,
                method: self.idx(e.method)?,
            },
            Attribute::Synthetic => Attr::Synthetic,
            Attribute::Deprecated => Attr::Deprecated,
            Attribute::Signature(i) => Attr::Signature(self.idx(i)?),
            Attribute::SourceFile(i) => Attr::SourceFile(self.idx(i)?),
            Attribute::SourceDebugExtension(d) => Attr::SourceDebugExtension(d.to_vec()),
            Attribute::RuntimeVisibleAnnotations(s) => {
                Attr::RuntimeVisibleAnnotations(self.annotations(s)?)
            }
            Attribute::RuntimeInvisibleAnnotations(s) => {
                Attr::RuntimeInvisibleAnnotations(self.annotations(s)?)
            }
            Attribute::RuntimeVisibleParameterAnnotations(s) => {
                Attr::RuntimeVisibleParameterAnnotations(self.parameter_annotations(s)?)
            }
            Attribute::RuntimeInvisibleParameterAnnotations(s) => {
                Attr::RuntimeInvisibleParameterAnnotations(self.parameter_annotations(s)?)
            }
            Attribute::RuntimeVisibleTypeAnnotations(s) => {
                Attr::RuntimeVisibleTypeAnnotations(self.type_annotations(s, &mut |p| Ok(p))?)
            }
            Attribute::RuntimeInvisibleTypeAnnotations(s) => {
                Attr::RuntimeInvisibleTypeAnnotations(self.type_annotations(s, &mut |p| Ok(p))?)
            }
            Attribute::AnnotationDefault(v) => Attr::AnnotationDefault(self.element_value(&v)?),
            Attribute::BootstrapMethods(_) => Attr::BootstrapMethods,
            Attribute::MethodParameters(t) => {
                let mut v = Vec::with_capacity(t.len());
                for mut p in t.iter() {
                    p.name = self.idx(p.name)?;
                    v.push(p);
                }
                Attr::MethodParameters(v)
            }
            Attribute::Module(m) => {
                let mut requires = Vec::with_capacity(m.requires.len());
                for mut r in m.requires.iter() {
                    r.module = self.idx(r.module)?;
                    r.version = self.idx(r.version)?;
                    requires.push(r);
                }
                let mut exports = Vec::new();
                for e in m.exports.iter() {
                    let e = e?;
                    exports.push(ModuleExport {
                        package: self.idx(e.package)?,
                        flags: e.flags,
                        to: self.idx_list(e.to)?,
                    });
                }
                let mut opens = Vec::new();
                for e in m.opens.iter() {
                    let e = e?;
                    opens.push(ModuleExport {
                        package: self.idx(e.package)?,
                        flags: e.flags,
                        to: self.idx_list(e.to)?,
                    });
                }
                let uses = self.idx_list(m.uses)?;
                let mut provides = Vec::new();
                for p in m.provides.iter() {
                    let p = p?;
                    provides.push((self.idx(p.service)?, self.idx_list(p.with)?));
                }
                Attr::Module(Box::new(ModuleAttr {
                    name: self.idx(m.name)?,
                    flags: m.flags,
                    version: self.idx(m.version)?,
                    requires,
                    exports,
                    opens,
                    uses,
                    provides,
                }))
            }
            Attribute::ModulePackages(t) => Attr::ModulePackages(self.idx_list(t)?),
            Attribute::ModuleMainClass(i) => Attr::ModuleMainClass(self.idx(i)?),
            Attribute::NestHost(i) => Attr::NestHost(self.idx(i)?),
            Attribute::NestMembers(t) => Attr::NestMembers(self.idx_list(t)?),
            Attribute::Record(s) => {
                let mut v = Vec::new();
                for c in s.iter() {
                    let c = c?;
                    v.push(RecordComponent {
                        name: self.idx(c.name)?,
                        descriptor: self.idx(c.descriptor)?,
                        attributes: self.attributes(c.attributes, None)?,
                    });
                }
                Attr::Record(v)
            }
            Attribute::PermittedSubclasses(t) => Attr::PermittedSubclasses(self.idx_list(t)?),
            Attribute::LoadableDescriptors(t) => Attr::LoadableDescriptors(self.idx_list(t)?),
            Attribute::LineNumberTable(_)
            | Attribute::LocalVariableTable(_)
            | Attribute::LocalVariableTypeTable(_)
            | Attribute::StackMapTable(_) => return Err(unrepresentable(0)),
            Attribute::Unknown { name_index, data } => {
                if self.mode == Mode::Preserve {
                    Attr::Raw {
                        name: name_index,
                        data: data.to_vec(),
                    }
                } else {
                    return Ok(None);
                }
            }
        }))
    }

    fn annotation(&mut self, a: &ra::Annotation<'a>) -> Result<Annotation> {
        let type_index = self.idx(a.type_index)?;
        let mut elements = Vec::with_capacity(a.elements.len());
        for p in a.elements.iter() {
            let p = p?;
            elements.push((self.idx(p.name_index)?, self.element_value(&p.value)?));
        }
        Ok(Annotation {
            type_index,
            elements,
        })
    }

    fn element_value(&mut self, v: &ra::ElementValue<'a>) -> Result<ElementValue> {
        Ok(match v {
            ra::ElementValue::Const { tag, index } => ElementValue::Const {
                tag: *tag,
                index: self.idx(*index)?,
            },
            ra::ElementValue::Enum {
                type_name,
                const_name,
            } => ElementValue::Enum {
                type_name: self.idx(*type_name)?,
                const_name: self.idx(*const_name)?,
            },
            ra::ElementValue::Class(i) => ElementValue::Class(self.idx(*i)?),
            ra::ElementValue::Annotation(a) => ElementValue::Annotation(self.annotation(a)?),
            ra::ElementValue::Array(s) => {
                let mut values = Vec::with_capacity(s.len());
                for v in s.iter() {
                    values.push(self.element_value(&v?)?);
                }
                ElementValue::Array(values)
            }
        })
    }

    fn annotations(&mut self, s: ra::Annotations<'a>) -> Result<Vec<Annotation>> {
        let mut v = Vec::with_capacity(s.len());
        for a in s.iter() {
            v.push(self.annotation(&a?)?);
        }
        Ok(v)
    }

    fn parameter_annotations(
        &mut self,
        s: ra::ParameterAnnotations<'a>,
    ) -> Result<Vec<Vec<Annotation>>> {
        let mut v = Vec::with_capacity(s.len());
        for p in s.iter() {
            v.push(self.annotations(p?)?);
        }
        Ok(v)
    }

    fn type_annotations<P>(
        &mut self,
        s: ra::TypeAnnotations<'a>,
        pos: &mut dyn FnMut(u32) -> Result<P>,
    ) -> Result<Vec<TypeAnnotation<P>>> {
        let mut v = Vec::with_capacity(s.len());
        for a in s.iter() {
            let a = a?;
            let target_info = match a.target_info {
                RTarget::TypeParameter { index } => TargetInfo::TypeParameter { index },
                RTarget::Supertype { index } => TargetInfo::Supertype { index },
                RTarget::TypeParameterBound {
                    type_parameter,
                    bound,
                } => TargetInfo::TypeParameterBound {
                    type_parameter,
                    bound,
                },
                RTarget::Empty => TargetInfo::Empty,
                RTarget::FormalParameter { index } => TargetInfo::FormalParameter { index },
                RTarget::Throws { type_index } => TargetInfo::Throws { type_index },
                RTarget::LocalVar(t) => {
                    let mut entries = Vec::with_capacity(t.len());
                    for e in t.iter() {
                        entries.push(LocalVarTarget {
                            start: pos(e.start_pc as u32)?,
                            end: pos(e.start_pc as u32 + e.length as u32)?,
                            index: e.index,
                        });
                    }
                    TargetInfo::LocalVar(entries)
                }
                RTarget::Catch {
                    exception_table_index,
                } => TargetInfo::CatchIndex {
                    index: exception_table_index,
                },
                RTarget::Offset(o) => TargetInfo::Offset(pos(o as u32)?),
                RTarget::TypeArgument { offset, index } => TargetInfo::TypeArgument {
                    offset: pos(offset as u32)?,
                    index,
                },
            };
            v.push(TypeAnnotation {
                target_type: a.target_type,
                target_info,
                target_path: a
                    .target_path
                    .iter()
                    .map(|p| (p.kind, p.argument_index))
                    .collect(),
                annotation: self.annotation(&a.annotation)?,
            });
        }
        Ok(v)
    }

    fn vtype(
        &mut self,
        t: VerificationType,
        b: &mut CodeBuilder,
        ps: &mut Positions,
    ) -> Result<VType> {
        Ok(match t {
            VerificationType::Top => VType::Top,
            VerificationType::Integer => VType::Integer,
            VerificationType::Float => VType::Float,
            VerificationType::Double => VType::Double,
            VerificationType::Long => VType::Long,
            VerificationType::Null => VType::Null,
            VerificationType::UninitializedThis => VType::UninitializedThis,
            VerificationType::Object(i) => VType::Object(self.idx(i)?),
            VerificationType::Uninitialized(o) => VType::Uninitialized(ps.label(b, o as i64)?),
        })
    }

    fn vtypes(
        &mut self,
        s: crate::cursor::Seq<'a, VerificationType>,
        b: &mut CodeBuilder,
        ps: &mut Positions,
    ) -> Result<Vec<VType>> {
        let mut v = Vec::with_capacity(s.len());
        for t in s.iter() {
            v.push(self.vtype(t?, b, ps)?);
        }
        Ok(v)
    }

    fn code(&mut self, code: &Code<'a>, ctx: &MethodContext) -> Result<CodeBuilder> {
        let len = code.code.len();
        let mut insns = Vec::new();
        let mut ps = Positions {
            boundary: vec![false; len + 1],
            labels: vec![None; len + 1],
        };
        for r in code.instructions() {
            let (at, insn) = r?;
            if self.mode == Mode::Preserve
                && matches!(
                    insn,
                    Instruction::TableSwitch(_) | Instruction::LookupSwitch(_)
                )
            {
                let start = at as usize + 1;
                let pad = (4 - start % 4) % 4;
                if code.code[start..start + pad].iter().any(|&b| b != 0) {
                    return Err(unrepresentable(code.code_offset + start));
                }
            }
            ps.boundary[at as usize] = true;
            insns.push((at, insn));
        }
        ps.boundary[len] = true;
        let mut b = CodeBuilder::new();
        let mut converted = Vec::with_capacity(insns.len());
        for (at, insn) in &insns {
            let base = *at as i64;
            let i = match *insn {
                Instruction::Simple(op) => Insn::Op(op),
                Instruction::Local {
                    opcode,
                    index,
                    wide,
                } => Insn::Local {
                    opcode,
                    index,
                    wide,
                },
                Instruction::Iinc { index, delta, wide } => Insn::Iinc { index, delta, wide },
                Instruction::Bipush(v) => Insn::Bipush(v),
                Instruction::Sipush(v) => Insn::Sipush(v),
                Instruction::Constant { opcode, index } => match opcode {
                    crate::Opcode::Ldc => Insn::Ldc {
                        index: self.idx(index)?,
                        wide: false,
                    },
                    crate::Opcode::LdcW => Insn::Ldc {
                        index: self.idx(index)?,
                        wide: true,
                    },
                    _ => Insn::Constant {
                        opcode,
                        index: self.idx(index)?,
                    },
                },
                Instruction::InvokeInterface { index, count } => Insn::InvokeInterface {
                    index: self.idx(index)?,
                    count,
                },
                Instruction::InvokeDynamic { index } => Insn::InvokeDynamic(self.idx(index)?),
                Instruction::MultiANewArray { index, dimensions } => Insn::MultiANewArray {
                    index: self.idx(index)?,
                    dimensions,
                },
                Instruction::NewArray(t) => Insn::NewArray(t),
                Instruction::Branch { opcode, offset } => Insn::Branch {
                    opcode,
                    target: ps.label(&mut b, base + offset as i64)?,
                },
                Instruction::TableSwitch(t) => {
                    let mut targets = Vec::with_capacity(t.offsets.len());
                    for o in t.offsets.iter() {
                        targets.push(ps.label(&mut b, base + o as i64)?);
                    }
                    Insn::TableSwitch {
                        default: ps.label(&mut b, base + t.default as i64)?,
                        low: t.low,
                        targets,
                    }
                }
                Instruction::LookupSwitch(l) => {
                    let mut pairs = Vec::with_capacity(l.pairs.len());
                    for (k, o) in l.pairs.iter() {
                        pairs.push((k, ps.label(&mut b, base + o as i64)?));
                    }
                    Insn::LookupSwitch {
                        default: ps.label(&mut b, base + l.default as i64)?,
                        pairs,
                    }
                }
            };
            converted.push(i);
        }
        for h in code.exception_table.iter() {
            let handler = Handler {
                start: ps.label(&mut b, h.start_pc as i64)?,
                end: ps.label(&mut b, h.end_pc as i64)?,
                handler: ps.label(&mut b, h.handler_pc as i64)?,
                catch_type: self.idx(h.catch_type)?,
            };
            b.handlers.push(handler);
        }
        let mut attrs = Vec::with_capacity(code.attributes.len());
        for raw in code.attributes.iter() {
            let a = raw.decode(self.cp)?;
            let ca = match a {
                Attribute::LineNumberTable(t) => {
                    let mut v = Vec::with_capacity(t.len());
                    for l in t.iter() {
                        v.push((ps.label(&mut b, l.start_pc as i64)?, l.line_number));
                    }
                    CodeAttr::LineNumberTable(v)
                }
                Attribute::LocalVariableTable(t) | Attribute::LocalVariableTypeTable(t) => {
                    let mut v = Vec::with_capacity(t.len());
                    for l in t.iter() {
                        v.push(LocalVar {
                            start: ps.label(&mut b, l.start_pc as i64)?,
                            end: ps.label(&mut b, l.start_pc as i64 + l.length as i64)?,
                            name: self.idx(l.name)?,
                            descriptor: self.idx(l.descriptor)?,
                            index: l.index,
                        });
                    }
                    if matches!(a, Attribute::LocalVariableTable(_)) {
                        CodeAttr::LocalVariableTable(v)
                    } else {
                        CodeAttr::LocalVariableTypeTable(v)
                    }
                }
                Attribute::StackMapTable(frames) => {
                    CodeAttr::StackMapTable(self.frames(frames, &mut b, &mut ps, ctx)?)
                }
                Attribute::RuntimeVisibleTypeAnnotations(s)
                | Attribute::RuntimeInvisibleTypeAnnotations(s) => {
                    let mut f = |p: u32| ps.label(&mut b, p as i64);
                    let v = self.type_annotations(s, &mut f)?;
                    if matches!(a, Attribute::RuntimeVisibleTypeAnnotations(_)) {
                        CodeAttr::RuntimeVisibleTypeAnnotations(v)
                    } else {
                        CodeAttr::RuntimeInvisibleTypeAnnotations(v)
                    }
                }
                _ => {
                    if self.mode == Mode::Preserve {
                        CodeAttr::Raw {
                            name: raw.name_index,
                            data: raw.data.to_vec(),
                        }
                    } else {
                        continue;
                    }
                }
            };
            attrs.push(ca);
        }
        for ((at, _), insn) in insns.iter().zip(converted) {
            if let Some(l) = ps.labels[*at as usize] {
                b.bind(l);
            }
            b.emit(insn);
        }
        if let Some(l) = ps.labels[len] {
            b.bind(l);
        }
        b.attributes = attrs;
        match self.mode {
            Mode::Rebuild { compute_maxs: true } => {}
            _ => {
                b.max_stack = Some(code.max_stack);
                b.max_locals = Some(code.max_locals);
            }
        }
        Ok(b)
    }

    fn frames(
        &mut self,
        frames: crate::cursor::Seq<'a, StackMapFrame<'a>>,
        b: &mut CodeBuilder,
        ps: &mut Positions,
        ctx: &MethodContext,
    ) -> Result<Vec<Frame>> {
        let preserve = self.mode == Mode::Preserve;
        let mut prev_locals: Vec<VType> = if preserve {
            Vec::new()
        } else {
            initial_locals(&mut self.pool, ctx)
                .map_err(|_| Error::new(ErrorKind::BadDescriptor, 0))?
                .into_iter()
                .map(|t| match t {
                    VerificationType::Object(i) => VType::Object(i),
                    VerificationType::UninitializedThis => VType::UninitializedThis,
                    VerificationType::Integer => VType::Integer,
                    VerificationType::Float => VType::Float,
                    VerificationType::Long => VType::Long,
                    VerificationType::Double => VType::Double,
                    _ => VType::Top,
                })
                .collect()
        };
        let mut out = Vec::with_capacity(frames.len());
        let mut pos: i64 = -1;
        for f in frames.iter() {
            let f = f?;
            pos += f.offset_delta() as i64 + 1;
            let label = ps.label(b, pos)?;
            let spec = match f {
                StackMapFrame::Same { .. } => FrameSpec::Same { extended: false },
                StackMapFrame::SameExtended { .. } => FrameSpec::Same { extended: true },
                StackMapFrame::SameLocals1StackItem { stack, .. } => FrameSpec::SameLocals1 {
                    stack: self.vtype(stack, b, ps)?,
                    extended: false,
                },
                StackMapFrame::SameLocals1StackItemExtended { stack, .. } => {
                    FrameSpec::SameLocals1 {
                        stack: self.vtype(stack, b, ps)?,
                        extended: true,
                    }
                }
                StackMapFrame::Chop { k, .. } => FrameSpec::Chop(k),
                StackMapFrame::Append { locals, .. } => {
                    FrameSpec::Append(self.vtypes(locals, b, ps)?)
                }
                StackMapFrame::Full { locals, stack, .. } => FrameSpec::Full {
                    locals: self.vtypes(locals, b, ps)?,
                    stack: self.vtypes(stack, b, ps)?,
                },
            };
            let spec = if preserve {
                spec
            } else {
                let (locals, stack) = match spec {
                    FrameSpec::Same { .. } => (prev_locals.clone(), Vec::new()),
                    FrameSpec::SameLocals1 { stack, .. } => (prev_locals.clone(), vec![stack]),
                    FrameSpec::Chop(k) => {
                        let k = k as usize;
                        if k > prev_locals.len() {
                            return Err(unrepresentable(0));
                        }
                        (prev_locals[..prev_locals.len() - k].to_vec(), Vec::new())
                    }
                    FrameSpec::Append(extra) => {
                        let mut l = prev_locals.clone();
                        l.extend(extra);
                        (l, Vec::new())
                    }
                    FrameSpec::Full { locals, stack } | FrameSpec::Auto { locals, stack } => {
                        (locals, stack)
                    }
                };
                prev_locals = locals.clone();
                FrameSpec::Auto { locals, stack }
            };
            out.push(Frame {
                label,
                spec,
                unset: None,
            });
        }
        Ok(out)
    }
}
