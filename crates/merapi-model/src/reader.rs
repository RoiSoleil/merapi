use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use merapi_classfile::{
    Annotations, Attribute, ClassFile, ClassSignature, ClassTypeSignature, Constant, ConstantPool,
    ElementValue, JavaStr, JavaTypeSignature, MethodSignature, ReferenceTypeSignature, TargetInfo,
    ThrowsSignature, TypeAnnotations, TypeArgument, TypeParameter, Validation,
};
use merapi_span::Symbol;

use crate::classfile_lint::{ClassfileNotes, Collector, Place};
use crate::error::BadClassDetail;
use crate::error::{Error, ErrorKind, Result};
use crate::flags::Flags;
use crate::ids::{ClassId, MethodId, ModuleId, TypeVarId};
use crate::model::Model;
use crate::symbols::{
    AnnotationMeta, ClassInfo, ConstValue, EnclosingMethodInfo, ExportsInfo, FieldInfo, MethodInfo,
    ModuleInfo, Nesting, ParameterInfo, ProvidesInfo, RecordComponentInfo, RequiresInfo, Retention,
};
use crate::types::{PrimitiveType, Type, TypeVarInfo, TypeVarOwner, Wildcard};

const DEPRECATED: &[u8] = b"Ljava/lang/Deprecated;";
const PREVIEW_JEP: &[u8] = b"Ljdk/internal/javac/PreviewFeature$JEP;";
const PREVIEW_FEATURE: &[u8] = b"Ljdk/internal/javac/PreviewFeature;";
const PREVIEW_FEATURE_INTERNAL: &[u8] = b"Ljdk/internal/PreviewFeature+Annotation;";
const VALUE_BASED: &[u8] = b"Ljdk/internal/ValueBased;";
const VALUE_BASED_INTERNAL: &[u8] = b"Ljdk/internal/ValueBased+Annotation;";
const RESTRICTED: &[u8] = b"Ljdk/internal/javac/Restricted;";
const SAFE_VARARGS: &[u8] = b"Ljava/lang/SafeVarargs;";
const REQUIRES_IDENTITY: &[u8] = b"Ljdk/internal/RequiresIdentity;";
const REQUIRES_IDENTITY_INTERNAL: &[u8] = b"Ljdk/internal/RequiresIdentity+Annotation;";

fn annotation_type_list(
    cp: &ConstantPool<'_>,
    annotations: &Annotations<'_>,
    symbols: &mut SymbolCache,
) -> std::result::Result<Vec<Symbol>, String> {
    let mut out = Vec::new();
    for a in annotations.iter() {
        let a = a.map_err(fmt_err)?;
        out.push(symbols.symbol(cp, a.type_index)?);
    }
    Ok(out)
}

fn type_anno_entries(
    cp: &ConstantPool<'_>,
    annotations: &TypeAnnotations<'_>,
    out: &mut Vec<crate::symbols::TypeAnnoEntry>,
    symbols: &mut SymbolCache,
) -> std::result::Result<(), String> {
    for ta in annotations.iter() {
        let ta = ta.map_err(fmt_err)?;
        let (index, sub) = match ta.target_info {
            TargetInfo::TypeParameter { index } => (index, 0),
            TargetInfo::Supertype { index } => (index as u8, (index >> 8) as u8),
            TargetInfo::TypeParameterBound {
                type_parameter,
                bound,
            } => (type_parameter, bound),
            TargetInfo::FormalParameter { index } => (index, 0),
            TargetInfo::Throws { type_index } => (type_index as u8, 0),
            TargetInfo::Empty => (0, 0),
            _ => continue,
        };
        let path: Vec<(u8, u8)> = ta
            .target_path
            .iter()
            .map(|e| (e.kind, e.argument_index))
            .collect();
        out.push(crate::symbols::TypeAnnoEntry {
            target: ta.target_type,
            index,
            sub,
            path: path.into_boxed_slice(),
            ty: symbols.symbol(cp, ta.annotation.type_index)?,
        });
    }
    Ok(())
}

fn element_names(
    cp: &ConstantPool<'_>,
    value: merapi_classfile::ElementValue<'_>,
    symbols: &mut SymbolCache,
) -> std::result::Result<Vec<Symbol>, String> {
    let mut names = Vec::new();
    let mut push = |v: &merapi_classfile::ElementValue<'_>| -> std::result::Result<(), String> {
        match v {
            merapi_classfile::ElementValue::Enum { const_name, .. } => {
                names.push(symbols.symbol(cp, *const_name)?);
            }
            merapi_classfile::ElementValue::Const { tag: b'Z', index } => {
                let on = matches!(
                    cp.get(*index),
                    Ok(merapi_classfile::Constant::Integer(i)) if i != 0
                );
                names.push(Symbol::intern(if on { "true" } else { "false" }));
            }
            _ => {}
        }
        Ok(())
    };
    match value {
        merapi_classfile::ElementValue::Array(values) => {
            for v in values.iter() {
                push(&v.map_err(fmt_err)?)?;
            }
        }
        v => push(&v)?,
    }
    Ok(names)
}

fn anno_summaries(
    cp: &ConstantPool<'_>,
    annotations: &Annotations<'_>,
    out: &mut Vec<crate::symbols::AnnoSummary>,
    symbols: &mut SymbolCache,
) -> std::result::Result<(), String> {
    for a in annotations.iter() {
        let a = a.map_err(fmt_err)?;
        let mut value = None;
        for pair in a.elements.iter() {
            let pair = pair.map_err(fmt_err)?;
            if symbols.symbol(cp, pair.name_index)?.as_str() != "value" {
                continue;
            }
            let names = element_names(cp, pair.value, symbols)?;
            value = Some(names.into_boxed_slice());
        }
        out.push(crate::symbols::AnnoSummary {
            ty: symbols.symbol(cp, a.type_index)?,
            value,
        });
    }
    Ok(())
}

fn requires_identity(
    cp: &ConstantPool<'_>,
    annotations: &Annotations<'_>,
) -> std::result::Result<bool, String> {
    for a in annotations.iter() {
        let a = a.map_err(fmt_err)?;
        let ty = cp.utf8(a.type_index).map_err(fmt_err)?;
        if matches!(
            ty.as_bytes(),
            REQUIRES_IDENTITY | REQUIRES_IDENTITY_INTERNAL
        ) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn identity_type_params(
    cp: &ConstantPool<'_>,
    annotations: &TypeAnnotations<'_>,
    target_type: u8,
    mask: &mut u64,
) -> std::result::Result<(), String> {
    for ta in annotations.iter() {
        let ta = ta.map_err(fmt_err)?;
        if ta.target_type != target_type {
            continue;
        }
        let ty = cp.utf8(ta.annotation.type_index).map_err(fmt_err)?;
        if let TargetInfo::TypeParameter { index } = ta.target_info
            && index < 64
            && matches!(
                ty.as_bytes(),
                REQUIRES_IDENTITY | REQUIRES_IDENTITY_INTERNAL
            )
        {
            *mask |= 1 << index;
        }
    }
    Ok(())
}

fn mark_identity_vars(reader: &mut Reader<'_>, start: usize, end: usize, mask: u64) {
    for (i, var) in reader.type_vars[start..end].iter_mut().enumerate() {
        if i < 64 && mask & (1 << i) != 0 {
            var.requires_identity = true;
        }
    }
}

#[inline]
fn plain_ascii(bytes: &[u8]) -> bool {
    let (chunks, remainder) = bytes.as_chunks::<8>();
    for chunk in chunks {
        let word = u64::from_ne_bytes(*chunk);
        if (word | word.wrapping_sub(0x0101_0101_0101_0101)) & 0x8080_8080_8080_8080 != 0 {
            return false;
        }
    }
    remainder.iter().all(|&b| b != 0 && b < 0x80)
}

#[inline]
fn text<'a>(s: JavaStr<'a>) -> std::result::Result<Cow<'a, str>, String> {
    let bytes = s.as_bytes();
    if plain_ascii(bytes) {
        return Ok(Cow::Borrowed(unsafe {
            std::str::from_utf8_unchecked(bytes)
        }));
    }
    text_slow(s)
}

#[cold]
#[inline(never)]
fn text_slow<'a>(s: JavaStr<'a>) -> std::result::Result<Cow<'a, str>, String> {
    s.to_str()
        .ok_or_else(|| format!("invalid modified UTF-8: {s:?}"))
}

fn utf8_failure(offset: usize) -> String {
    format!("bad UTF-8 byte sequence at {offset}")
}

fn utf8_failure_offset(message: &str) -> Option<usize> {
    message
        .strip_prefix("bad UTF-8 byte sequence at ")?
        .parse()
        .ok()
}

#[derive(Clone)]
struct Utf8 {
    ecj: bool,
    warn: bool,
    raw_names: bool,
    validation: Validation,
    warnings: Rc<RefCell<Vec<usize>>>,
}

impl Utf8 {
    fn new(
        ecj: bool,
        major: u16,
        warn: bool,
        raw_names: bool,
        warnings: Rc<RefCell<Vec<usize>>>,
    ) -> Self {
        Self {
            ecj,
            warn,
            raw_names,
            validation: match major {
                0..48 => Validation::PreJdk14,
                _ => Validation::Strict,
            },
            warnings,
        }
    }

    fn check<'a>(
        &self,
        cp: &'a ConstantPool<'_>,
        index: u16,
    ) -> std::result::Result<JavaStr<'a>, String> {
        let s = cp.utf8(index).map_err(fmt_err)?;
        self.check_str(cp, index, s)
    }

    fn check_str<'a>(
        &self,
        cp: &ConstantPool<'_>,
        index: u16,
        s: JavaStr<'a>,
    ) -> std::result::Result<JavaStr<'a>, String> {
        if self.ecj || plain_ascii(s.as_bytes()) {
            return Ok(s);
        }
        if let Err(relative) = s.decode_utf16_with(self.validation) {
            let base = cp.utf8_offset(index).unwrap_or(0);
            if self.warn {
                self.warnings.borrow_mut().push(base + relative);
            } else {
                return Err(utf8_failure(base + relative));
            }
        }
        Ok(s)
    }

    fn checked<'a>(
        &self,
        cp: &ConstantPool<'a>,
        file: &str,
        index: u16,
        detail: &mut Option<BadClassDetail>,
    ) -> std::result::Result<JavaStr<'a>, String> {
        match cp.get(index) {
            Ok(Constant::Utf8(s)) => self.check_str(cp, index, s),
            Ok(_) | Err(_) => Err(unexpected_tag_detail(cp, file, index, detail)
                .unwrap_or_else(|| bad_pool_index_detail(cp, file, index, detail))),
        }
    }

    fn text<'a>(
        &self,
        cp: &'a ConstantPool<'_>,
        index: u16,
    ) -> std::result::Result<Cow<'a, str>, String> {
        let s = cp.utf8(index).map_err(fmt_err)?;
        if plain_ascii(s.as_bytes()) {
            return Ok(Cow::Borrowed(unsafe {
                std::str::from_utf8_unchecked(s.as_bytes())
            }));
        }
        if self.ecj {
            return text(s);
        }
        let units = match s.decode_utf16_with(self.validation) {
            Ok(units) => units,
            Err(relative) => {
                let base = cp.utf8_offset(index).unwrap_or(0);
                if self.warn {
                    self.warnings.borrow_mut().push(base + relative);
                    s.decode_utf16_with(Validation::None).unwrap()
                } else {
                    return Err(utf8_failure(base + relative));
                }
            }
        };
        String::from_utf16(&units)
            .map(Cow::Owned)
            .map_err(|_| format!("invalid modified UTF-8: {}", s.to_str_lossy()))
    }

    fn symbol(&self, cp: &ConstantPool<'_>, index: u16) -> std::result::Result<Symbol, String> {
        let s = cp.utf8(index).map_err(fmt_err)?;
        self.symbol_str(cp, index, s)
    }

    fn symbol_str(
        &self,
        cp: &ConstantPool<'_>,
        index: u16,
        s: JavaStr<'_>,
    ) -> std::result::Result<Symbol, String> {
        let bytes = s.as_bytes();
        if plain_ascii(bytes) {
            return Ok(Symbol::intern(unsafe {
                std::str::from_utf8_unchecked(bytes)
            }));
        }
        if self.ecj {
            return sym(s);
        }
        let units = match s.decode_utf16_with(self.validation) {
            Ok(units) => units,
            Err(relative) => {
                let base = cp.utf8_offset(index).unwrap_or(0);
                if self.warn {
                    self.warnings.borrow_mut().push(base + relative);
                    s.decode_utf16_with(Validation::None).unwrap()
                } else {
                    return Err(utf8_failure(base + relative));
                }
            }
        };
        let text = String::from_utf16(&units)
            .map_err(|_| format!("invalid modified UTF-8: {}", s.to_str_lossy()))?;
        if self.raw_names && s != text.as_str() {
            return Ok(Symbol::intern_unique(&text));
        }
        Ok(Symbol::intern(&text))
    }

    fn units(
        &self,
        cp: &ConstantPool<'_>,
        index: u16,
        s: JavaStr<'_>,
    ) -> std::result::Result<Vec<u16>, String> {
        if self.ecj {
            return s
                .to_utf16()
                .ok_or_else(|| "invalid string constant".to_string());
        }
        match s.decode_utf16_with(self.validation) {
            Ok(units) => Ok(units),
            Err(relative) => {
                let base = cp.utf8_offset(index).unwrap_or(0);
                if self.warn {
                    self.warnings.borrow_mut().push(base + relative);
                    Ok(s.decode_utf16_with(Validation::None).unwrap())
                } else {
                    Err(utf8_failure(base + relative))
                }
            }
        }
    }
}

#[inline]
fn sym(s: JavaStr<'_>) -> std::result::Result<Symbol, String> {
    let bytes = s.as_bytes();
    if plain_ascii(bytes) {
        return Ok(Symbol::intern(unsafe {
            std::str::from_utf8_unchecked(bytes)
        }));
    }
    sym_slow(s)
}

#[cold]
#[inline(never)]
fn sym_slow(s: JavaStr<'_>) -> std::result::Result<Symbol, String> {
    match s.as_ascii_str() {
        Some(a) => Ok(Symbol::intern(a)),
        None => text(s).map(|t| Symbol::intern(&t)),
    }
}

fn fmt_err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn raw_flags_string(flags: u16) -> String {
    const NAMES: [&str; 16] = [
        "public",
        "private",
        "protected",
        "static",
        "final",
        "synchronized",
        "volatile",
        "transient",
        "native",
        "interface",
        "abstract",
        "strictfp",
        "synthetic",
        "annotation",
        "enum",
        "mandated",
    ];
    let mut out = String::new();
    for (bit, name) in NAMES.iter().enumerate() {
        if flags & (1 << bit) != 0 {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(name);
        }
    }
    out
}

fn method_symbol_text(
    name: &str,
    owner: &str,
    params: &[Type],
    varargs: bool,
    model: &Model,
) -> String {
    let mut out = if name == "<init>" {
        let simple = owner.rsplit('/').next().unwrap_or(owner);
        simple.rsplit('$').next().unwrap_or(simple).to_string()
    } else {
        name.to_string()
    };
    out.push('(');
    for (i, ty) in params.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        match ty {
            Type::Array(component) if varargs && i + 1 == params.len() => {
                out.push_str(&component.display(model));
                out.push_str("...");
            }
            _ => out.push_str(&ty.display(model)),
        }
    }
    out.push(')');
    out
}

fn descriptor_error(at: usize) -> String {
    fmt_err(merapi_classfile::Error::new(
        merapi_classfile::ErrorKind::BadDescriptor,
        at,
    ))
}

fn truncated_detail(len: usize) -> BadClassDetail {
    BadClassDetail {
        text: format!("class file truncated at offset {len}"),
        raw: format!("(compiler.misc.bad.class.truncated.at.offset: {len})"),
        where_clause: String::new(),
    }
}

struct SymbolCache {
    slots: Vec<Option<Symbol>>,
    utf8: Utf8,
}

impl SymbolCache {
    fn new(len: usize, utf8: Utf8) -> Self {
        Self {
            slots: vec![None; len],
            utf8,
        }
    }

    fn store(&mut self, index: u16, symbol: Symbol) {
        if let Some(slot) = self.slots.get_mut(index as usize) {
            *slot = Some(symbol);
        }
    }

    fn cached(&self, index: u16) -> Option<Symbol> {
        self.slots.get(index as usize).copied().flatten()
    }

    #[inline]
    fn symbol(&mut self, cp: &ConstantPool<'_>, index: u16) -> std::result::Result<Symbol, String> {
        if let Some(Some(symbol)) = self.slots.get(index as usize).copied() {
            return Ok(symbol);
        }
        self.symbol_slow(cp, index)
    }

    fn symbol_slow(
        &mut self,
        cp: &ConstantPool<'_>,
        index: u16,
    ) -> std::result::Result<Symbol, String> {
        let symbol = self.utf8.symbol(cp, index)?;
        self.store(index, symbol);
        Ok(symbol)
    }

    fn symbol_from(
        &mut self,
        cp: &ConstantPool<'_>,
        index: u16,
        s: JavaStr<'_>,
    ) -> std::result::Result<Symbol, String> {
        if let Some(Some(symbol)) = self.slots.get(index as usize).copied() {
            return Ok(symbol);
        }
        let symbol = self.utf8.symbol_str(cp, index, s)?;
        self.store(index, symbol);
        Ok(symbol)
    }

    fn class_symbol(
        &mut self,
        cp: &ConstantPool<'_>,
        index: u16,
    ) -> std::result::Result<Symbol, String> {
        match cp.get(index) {
            Ok(Constant::Class { name }) => self.symbol(cp, name),
            _ => sym(cp.class_name(index).map_err(fmt_err)?),
        }
    }

    fn optional_class_symbol(
        &mut self,
        cp: &ConstantPool<'_>,
        index: u16,
    ) -> std::result::Result<Option<Symbol>, String> {
        if index == 0 {
            return Ok(None);
        }
        self.class_symbol(cp, index).map(Some)
    }

    fn module_symbol(
        &mut self,
        cp: &ConstantPool<'_>,
        index: u16,
    ) -> std::result::Result<Symbol, String> {
        match cp.get(index) {
            Ok(Constant::Module { name }) => self.symbol(cp, name),
            _ => sym(cp.module_name(index).map_err(fmt_err)?),
        }
    }

    fn package_symbol(
        &mut self,
        cp: &ConstantPool<'_>,
        index: u16,
    ) -> std::result::Result<Symbol, String> {
        match cp.get(index) {
            Ok(Constant::Package { name }) => self.symbol(cp, name),
            _ => sym(cp.package_name(index).map_err(fmt_err)?),
        }
    }

    fn name_and_type_symbols(
        &mut self,
        cp: &ConstantPool<'_>,
        index: u16,
    ) -> std::result::Result<(Symbol, Symbol), String> {
        let (name, descriptor) = cp.name_and_type(index).map_err(fmt_err)?;
        if let Ok(Constant::NameAndType {
            name: name_index,
            descriptor: descriptor_index,
        }) = cp.get(index)
        {
            return Ok((
                self.symbol(cp, name_index)?,
                self.symbol(cp, descriptor_index)?,
            ));
        }
        Ok((sym(name)?, sym(descriptor)?))
    }
}

struct Reader<'m> {
    model: &'m Model,
    class: ClassId,
    module: ModuleId,
    type_vars: Vec<TypeVarInfo>,
    class_vars: usize,
    method_vars: Option<(usize, usize)>,
    enclosing_method: Option<EnclosingMethodInfo>,
    enclosing_class: Option<ClassId>,
    symbols: SymbolCache,
    utf8: Utf8,
}

impl<'m> Reader<'m> {
    fn class_ref(&self, name: &str) -> ClassId {
        self.model.enter_class(self.module, name)
    }

    fn class_ref_sym(&self, name: Symbol) -> ClassId {
        self.model.enter_class_sym(self.module, name)
    }

    fn symbol(&mut self, cp: &ConstantPool<'_>, index: u16) -> std::result::Result<Symbol, String> {
        self.symbols.symbol(cp, index)
    }

    fn utf8_constant<'a>(
        cp: &ConstantPool<'a>,
        file: &str,
        index: u16,
        detail: &mut Option<BadClassDetail>,
    ) -> std::result::Result<JavaStr<'a>, String> {
        match cp.get(index) {
            Ok(Constant::Utf8(s)) => Ok(s),
            Ok(_) | Err(_) => Err(unexpected_tag_detail(cp, file, index, detail)
                .unwrap_or_else(|| bad_pool_index_detail(cp, file, index, detail))),
        }
    }

    fn symbol_constant(
        &mut self,
        cp: &ConstantPool<'_>,
        file: &str,
        index: u16,
        detail: &mut Option<BadClassDetail>,
    ) -> std::result::Result<Symbol, String> {
        if let Some(symbol) = self.symbols.cached(index) {
            return Ok(symbol);
        }
        let s = Reader::utf8_constant(cp, file, index, detail)?;
        self.symbols.symbol_from(cp, index, s)
    }

    fn class_symbol(
        &mut self,
        cp: &ConstantPool<'_>,
        index: u16,
    ) -> std::result::Result<Symbol, String> {
        self.symbols.class_symbol(cp, index)
    }

    fn optional_class_symbol(
        &mut self,
        cp: &ConstantPool<'_>,
        index: u16,
    ) -> std::result::Result<Option<Symbol>, String> {
        self.symbols.optional_class_symbol(cp, index)
    }

    fn class_ref_index(
        &mut self,
        cp: &ConstantPool<'_>,
        index: u16,
    ) -> std::result::Result<ClassId, String> {
        let symbol = self.symbols.class_symbol(cp, index)?;
        Ok(self.model.enter_class_sym(self.module, symbol))
    }

    fn name_and_type_symbols(
        &mut self,
        cp: &ConstantPool<'_>,
        index: u16,
    ) -> std::result::Result<(Symbol, Symbol), String> {
        self.symbols.name_and_type_symbols(cp, index)
    }

    fn find_local_var(&self, name: &str) -> Option<TypeVarId> {
        if let Some((start, end)) = self.method_vars
            && let Some(i) = (start..end).find(|&i| self.type_vars[i].name.as_str() == name)
        {
            return Some(self.var_id(i));
        }
        (0..self.class_vars)
            .find(|&i| self.type_vars[i].name.as_str() == name)
            .map(|i| self.var_id(i))
    }

    fn var_id(&self, index: usize) -> TypeVarId {
        TypeVarId {
            class: self.class,
            index: index as u32,
        }
    }

    fn find_enclosing_var(&self, name: &str) -> Option<TypeVarId> {
        let mut method = self
            .enclosing_method
            .and_then(|em| em.method.map(|m| (em.class, m)));
        let mut class = self.enclosing_class;
        let mut steps = 0;
        while let Some(c) = class {
            steps += 1;
            if steps > 64 {
                return None;
            }
            let info = self.model.complete(c).ok()?;
            if let Some((owner, (mname, mdesc))) = method
                && owner == c
                && let Some(m) = info
                    .methods
                    .iter()
                    .find(|m| m.name == mname && m.descriptor == mdesc)
                && let Some(&v) = m
                    .type_params
                    .iter()
                    .find(|v| info.type_vars[v.index as usize].name.as_str() == name)
            {
                return Some(v);
            }
            if let Some(&v) = info
                .type_params
                .iter()
                .find(|v| info.type_vars[v.index as usize].name.as_str() == name)
            {
                return Some(v);
            }
            method = info
                .enclosing_method
                .and_then(|em| em.method.map(|m| (em.class, m)));
            class = enclosing_of(info);
        }
        None
    }

    fn type_var(&self, name: &str) -> Type {
        match self
            .find_local_var(name)
            .or_else(|| self.find_enclosing_var(name))
        {
            Some(v) => Type::TypeVar(v),
            None => Type::Error,
        }
    }

    fn java_type(&self, t: &JavaTypeSignature<'_>) -> Type {
        match t {
            JavaTypeSignature::Base(b) => primitive(b.char() as u8),
            JavaTypeSignature::Reference(r) => self.reference(r),
        }
    }

    fn reference(&self, r: &ReferenceTypeSignature<'_>) -> Type {
        match r {
            ReferenceTypeSignature::Class(c) => self.class_type(c),
            ReferenceTypeSignature::TypeVariable(name) => self.type_var(name),
            ReferenceTypeSignature::Array(component) => Type::array(self.java_type(component)),
        }
    }

    fn class_type(&self, c: &ClassTypeSignature<'_>) -> Type {
        let mut name = String::with_capacity(64);
        if !c.package.is_empty() {
            name.push_str(c.package);
            name.push('/');
        }
        let mut outer: Option<Type> = None;
        for (i, simple) in c.classes.iter().enumerate() {
            if i > 0 {
                name.push('$');
            }
            name.push_str(simple.name);
            let args: Vec<Type> = simple
                .type_arguments
                .iter()
                .map(|a| self.type_argument(a))
                .collect();
            let class = self.class_ref(&name);
            outer = Some(Type::parameterized(class, args, outer.take()));
        }
        outer.unwrap_or(Type::Error)
    }

    fn type_argument(&self, a: &TypeArgument<'_>) -> Type {
        Type::Wildcard(Arc::new(match a {
            TypeArgument::Exact(r) => return self.reference(r),
            TypeArgument::Any => Wildcard::Unbounded,
            TypeArgument::Extends(r) => Wildcard::Extends(self.reference(r)),
            TypeArgument::Super(r) => Wildcard::Super(self.reference(r)),
        }))
    }

    #[inline]
    fn descriptor_field_type(
        &self,
        s: &str,
        at: usize,
    ) -> std::result::Result<(Type, usize), String> {
        let b = s.as_bytes();
        let mut i = at;
        let mut dims = 0usize;
        while b.get(i) == Some(&b'[') {
            dims += 1;
            i += 1;
        }
        if dims > 255 {
            return Err(descriptor_error(at));
        }
        let c = *b.get(i).ok_or_else(|| descriptor_error(i))?;
        let (mut ty, end) = if c == b'L' {
            let start = i + 1;
            let mut end = start;
            let mut empty = true;
            let mut invalid = false;
            while end < b.len() && b[end] != b';' {
                let ch = b[end];
                if ch == b'/' {
                    if empty {
                        invalid = true;
                    }
                    empty = true;
                } else {
                    if ch == b'.' || ch == b'[' {
                        invalid = true;
                    }
                    empty = false;
                }
                end += 1;
            }
            if end >= b.len() {
                return Err(descriptor_error(i));
            }
            if invalid || empty {
                return Err(descriptor_error(start));
            }
            let name = &s[start..end];
            (Type::class(self.class_ref(name)), end + 1)
        } else {
            let p = PrimitiveType::from_descriptor(c).ok_or_else(|| descriptor_error(i))?;
            (Type::Primitive(p), i + 1)
        };
        for _ in 0..dims {
            ty = Type::array(ty);
        }
        Ok((ty, end))
    }

    fn descriptor_field(&self, s: &str) -> std::result::Result<Type, String> {
        let (ty, end) = self.descriptor_field_type(s, 0)?;
        if end != s.len() {
            return Err(descriptor_error(end));
        }
        Ok(ty)
    }

    fn descriptor_method(&self, s: &str) -> std::result::Result<(Vec<Type>, Type), String> {
        let b = s.as_bytes();
        if b.first() != Some(&b'(') {
            return Err(descriptor_error(0));
        }
        let mut i = 1;
        let mut hint = 0usize;
        let mut at = 1;
        while at < b.len() && b[at] != b')' {
            match b[at] {
                b'[' => at += 1,
                b'L' => {
                    hint += 1;
                    at += 1;
                    while at < b.len() && b[at] != b';' {
                        at += 1;
                    }
                    if at < b.len() {
                        at += 1;
                    }
                }
                _ => {
                    hint += 1;
                    at += 1;
                }
            }
        }
        let mut slots = 0usize;
        let mut params = Vec::with_capacity(hint);
        loop {
            match b.get(i) {
                Some(b')') => break,
                Some(_) => {
                    let (ty, end) = self.descriptor_field_type(s, i)?;
                    slots += if matches!(
                        &ty,
                        Type::Primitive(PrimitiveType::Long | PrimitiveType::Double)
                    ) {
                        2
                    } else {
                        1
                    };
                    params.push(ty);
                    i = end;
                }
                None => return Err(descriptor_error(i)),
            }
        }
        if slots > 255 {
            return Err(descriptor_error(i));
        }
        i += 1;
        let ret = if b.get(i) == Some(&b'V') {
            i += 1;
            Type::Void
        } else {
            let (ty, end) = self.descriptor_field_type(s, i)?;
            i = end;
            ty
        };
        if i != b.len() {
            return Err(descriptor_error(i));
        }
        Ok((params, ret))
    }

    fn declare_type_params(
        &mut self,
        params: &[TypeParameter<'_>],
        owner: TypeVarOwner,
    ) -> (usize, usize) {
        let start = self.type_vars.len();
        for p in params {
            self.type_vars.push(TypeVarInfo {
                name: Symbol::intern(p.name),
                owner,
                class_bound: None,
                interface_bounds: Box::new([]),
                requires_identity: false,
                bound_diagnosed: false,
                no_first_bound: false,
                missing_first_bound: None,
            });
        }
        (start, self.type_vars.len())
    }

    fn bound_type_params(&mut self, params: &[TypeParameter<'_>], start: usize) {
        for (i, p) in params.iter().enumerate() {
            let class_bound = p.class_bound.as_ref().map(|b| self.reference(b));
            let interface_bounds: Box<[Type]> = p
                .interface_bounds
                .iter()
                .map(|b| self.reference(b))
                .collect();
            let var = &mut self.type_vars[start + i];
            var.class_bound = class_bound;
            var.interface_bounds = interface_bounds;
        }
    }
}

fn align_parameters(all: Vec<ParameterInfo>, count: usize) -> Box<[ParameterInfo]> {
    if all.len() == count {
        return all.into_boxed_slice();
    }
    let real: Vec<ParameterInfo> = all
        .iter()
        .filter(|p| !p.flags.intersects(Flags::MANDATED | Flags::SYNTHETIC))
        .copied()
        .collect();
    if real.len() == count {
        return real.into_boxed_slice();
    }
    let mut out: Vec<ParameterInfo> = all[all.len().saturating_sub(count)..].to_vec();
    out.resize(
        count,
        ParameterInfo {
            name: None,
            flags: Flags::default(),
        },
    );
    out.into_boxed_slice()
}

fn enclosing_of(info: &ClassInfo) -> Option<ClassId> {
    match info.nesting {
        Nesting::TopLevel => None,
        Nesting::Member { outer } => Some(outer),
        Nesting::Local { enclosing } | Nesting::Anonymous { enclosing } => Some(enclosing),
    }
}

fn primitive(c: u8) -> Type {
    match PrimitiveType::from_descriptor(c) {
        Some(p) => Type::Primitive(p),
        None if c == b'V' => Type::Void,
        None => Type::Error,
    }
}

#[derive(Default)]
struct AnnotationFlags(Flags);

fn scan_annotations(
    cp: &ConstantPool<'_>,
    annotations: &Annotations<'_>,
    out: &mut AnnotationFlags,
    utf8: &Utf8,
) -> std::result::Result<(), String> {
    for a in annotations.iter() {
        let a = a.map_err(fmt_err)?;
        let ty = utf8.check(cp, a.type_index)?;
        match ty.as_bytes() {
            DEPRECATED => {
                out.0 |= Flags::DEPRECATED;
                for pair in a.elements.iter() {
                    let pair = pair.map_err(fmt_err)?;
                    let name = utf8.check(cp, pair.name_index)?;
                    if name.as_bytes() == b"forRemoval"
                        && let ElementValue::Const { tag: b'Z', index } = pair.value
                        && let Ok(Constant::Integer(v)) = cp.get(index)
                        && v != 0
                    {
                        out.0 |= Flags::DEPRECATED_REMOVAL;
                    }
                }
            }
            PREVIEW_FEATURE | PREVIEW_FEATURE_INTERNAL => {
                let mut reflective = false;
                for pair in a.elements.iter() {
                    let pair = pair.map_err(fmt_err)?;
                    let name = utf8.check(cp, pair.name_index)?;
                    if name.as_bytes() == b"reflective"
                        && let ElementValue::Const { tag: b'Z', index } = pair.value
                        && let Ok(Constant::Integer(v)) = cp.get(index)
                        && v != 0
                    {
                        reflective = true;
                    }
                }
                out.0 |= Flags::PREVIEW_API;
                if reflective {
                    out.0 |= Flags::PREVIEW_REFLECTIVE;
                }
            }
            VALUE_BASED | VALUE_BASED_INTERNAL => out.0 |= Flags::VALUE_BASED,
            RESTRICTED => out.0 |= Flags::RESTRICTED,
            SAFE_VARARGS => out.0 |= Flags::SAFE_VARARGS,
            _ => {}
        }
    }
    Ok(())
}

fn scan_meta(
    cp: &ConstantPool<'_>,
    annotations: &Annotations<'_>,
    reader: &Reader<'_>,
    meta: &mut AnnotationMeta,
) -> std::result::Result<(), String> {
    let enum_name = |v: &ElementValue<'_>| -> Option<Symbol> {
        match v {
            ElementValue::Enum { const_name, .. } => reader.utf8.symbol(cp, *const_name).ok(),
            _ => None,
        }
    };
    for a in annotations.iter() {
        let a = a.map_err(fmt_err)?;
        let ty = reader.utf8.check(cp, a.type_index)?;
        let value = || -> std::result::Result<Option<ElementValue<'_>>, String> {
            for pair in a.elements.iter() {
                let pair = pair.map_err(fmt_err)?;
                if reader.utf8.check(cp, pair.name_index)?.as_bytes() == b"value" {
                    return Ok(Some(pair.value));
                }
            }
            Ok(None)
        };
        match ty.as_bytes() {
            b"Ljava/lang/annotation/Retention;" => {
                meta.retention = value()?
                    .as_ref()
                    .and_then(enum_name)
                    .and_then(|n| Retention::from_name(n.as_str()));
            }
            b"Ljava/lang/annotation/Target;" => {
                let mut targets = Vec::new();
                match value()? {
                    Some(ElementValue::Array(values)) => {
                        for v in values.iter() {
                            if let Some(n) = enum_name(&v.map_err(fmt_err)?) {
                                targets.push(n);
                            }
                        }
                    }
                    Some(v) => targets.extend(enum_name(&v)),
                    None => {}
                }
                meta.targets = Some(targets.into_boxed_slice());
            }
            b"Ljava/lang/annotation/Repeatable;" => {
                meta.repeatable_present = true;
                if let Some(ElementValue::Class(index)) = value()? {
                    let desc = reader.utf8.text(cp, index)?;
                    if let Some(name) = desc.strip_prefix('L').and_then(|d| d.strip_suffix(';')) {
                        meta.repeatable = Some(reader.class_ref(name));
                    }
                }
            }
            b"Ljava/lang/annotation/Inherited;" => meta.inherited = true,
            b"Ljava/lang/annotation/Documented;" => meta.documented = true,
            _ => {}
        }
    }
    Ok(())
}

pub(crate) fn preview_feature(
    cp: &ConstantPool<'_>,
    attributes: &merapi_classfile::Attributes<'_>,
) -> Option<String> {
    let value = annotation_element(cp, attributes, PREVIEW_FEATURE, b"feature")?;
    match value {
        ElementValue::Enum { const_name, .. } => {
            Some(cp.utf8(const_name).ok()?.to_str_lossy().to_string())
        }
        _ => None,
    }
}

pub(crate) fn preview_title(
    cp: &ConstantPool<'_>,
    attributes: &merapi_classfile::Attributes<'_>,
) -> Option<String> {
    let value = annotation_element(cp, attributes, PREVIEW_JEP, b"title")?;
    match value {
        ElementValue::Const { tag: b's', index } => {
            Some(cp.utf8(index).ok()?.to_str_lossy().to_string())
        }
        _ => None,
    }
}

fn annotation_element<'a>(
    cp: &ConstantPool<'a>,
    attributes: &merapi_classfile::Attributes<'a>,
    annotation: &[u8],
    element: &[u8],
) -> Option<ElementValue<'a>> {
    for raw in attributes.iter() {
        let (Attribute::RuntimeVisibleAnnotations(all)
        | Attribute::RuntimeInvisibleAnnotations(all)) = raw.decode(cp).ok()?
        else {
            continue;
        };
        for a in all.iter().flatten() {
            if cp.utf8(a.type_index).ok()?.as_bytes() != annotation {
                continue;
            }
            for pair in a.elements.iter().flatten() {
                if cp.utf8(pair.name_index).ok()?.as_bytes() == element {
                    return Some(pair.value);
                }
            }
        }
    }
    None
}

pub(crate) fn deprecated_since(
    cp: &ConstantPool<'_>,
    attributes: &merapi_classfile::Attributes<'_>,
) -> Option<String> {
    for raw in attributes.iter() {
        let Attribute::RuntimeVisibleAnnotations(all) = raw.decode(cp).ok()? else {
            continue;
        };
        for a in all.iter().flatten() {
            if cp.utf8(a.type_index).ok()?.as_bytes() != DEPRECATED {
                continue;
            }
            for pair in a.elements.iter().flatten() {
                if cp.utf8(pair.name_index).ok()?.as_bytes() == b"since"
                    && let ElementValue::Const { tag: b's', index } = pair.value
                {
                    let since = cp.utf8(index).ok()?.to_str_lossy().to_string();
                    return Some(since);
                }
            }
        }
    }
    None
}

fn member_flags(
    cp: &ConstantPool<'_>,
    attribute: &Attribute<'_>,
    flags: &mut AnnotationFlags,
    utf8: &Utf8,
) -> std::result::Result<(), String> {
    match attribute {
        Attribute::Deprecated => flags.0 |= Flags::DEPRECATED,
        Attribute::RuntimeVisibleAnnotations(a) | Attribute::RuntimeInvisibleAnnotations(a) => {
            scan_annotations(cp, a, flags, utf8)?
        }
        _ => {}
    }
    Ok(())
}

fn constant(
    cp: &ConstantPool<'_>,
    index: u16,
    utf8: &Utf8,
) -> std::result::Result<ConstValue, String> {
    Ok(match cp.get(index).map_err(fmt_err)? {
        Constant::Integer(v) => ConstValue::Int(v),
        Constant::Long(v) => ConstValue::Long(v),
        Constant::Float(v) => ConstValue::Float(v),
        Constant::Double(v) => ConstValue::Double(v),
        Constant::String { string } => {
            let s = cp.utf8(string).map_err(fmt_err)?;
            if plain_ascii(s.as_bytes()) {
                ConstValue::String(Arc::from(unsafe {
                    std::str::from_utf8_unchecked(s.as_bytes())
                }))
            } else {
                let units = utf8.units(cp, string, s)?;
                match String::from_utf16(&units) {
                    Ok(t) => ConstValue::String(Arc::from(t)),
                    Err(_) => ConstValue::StringUtf16(Arc::from(units)),
                }
            }
        }
        other => return Err(format!("bad constant value {other:?}")),
    })
}

fn const_value_display(value: &ConstValue) -> String {
    match value {
        ConstValue::Int(v) => v.to_string(),
        ConstValue::Long(v) => v.to_string(),
        ConstValue::Float(v) => crate::jstring::float_to_string(*v),
        ConstValue::Double(v) => crate::jstring::double_to_string(*v),
        ConstValue::String(s) => s.to_string(),
        ConstValue::StringUtf16(s) => String::from_utf16_lossy(s),
    }
}

fn constant_fits(ty: &Type, value: &ConstValue) -> bool {
    match (ty, value) {
        (Type::Primitive(p), ConstValue::Int(v)) => match p {
            PrimitiveType::Boolean => (0..=1).contains(v),
            PrimitiveType::Byte => i8::try_from(*v).is_ok(),
            PrimitiveType::Char => u16::try_from(*v).is_ok(),
            PrimitiveType::Short => i16::try_from(*v).is_ok(),
            PrimitiveType::Int => true,
            _ => false,
        },
        (Type::Primitive(PrimitiveType::Long), ConstValue::Long(_))
        | (Type::Primitive(PrimitiveType::Float), ConstValue::Float(_))
        | (Type::Primitive(PrimitiveType::Double), ConstValue::Double(_)) => true,
        (Type::Class(_), ConstValue::String(_) | ConstValue::StringUtf16(_)) => true,
        _ => false,
    }
}

fn descriptor_field_shape(reader: &Reader<'_>, s: &str, at: &mut usize) -> Option<u8> {
    let b = s.as_bytes();
    let mut dims = 0usize;
    while b.get(*at) == Some(&b'[') {
        dims += 1;
        *at += 1;
    }
    if dims > 255 {
        return None;
    }
    let c = *b.get(*at)?;
    let slot = if c == b'L' {
        let start = *at + 1;
        let mut end = start;
        let mut empty = true;
        let mut invalid = false;
        while end < b.len() && b[end] != b';' {
            let ch = b[end];
            if ch == b'/' {
                if empty {
                    invalid = true;
                }
                empty = true;
            } else {
                if ch == b'.' || ch == b'[' {
                    invalid = true;
                }
                empty = false;
            }
            end += 1;
        }
        if end >= b.len() || invalid || empty {
            return None;
        }
        reader.class_ref(&s[start..end]);
        *at = end + 1;
        1
    } else {
        PrimitiveType::from_descriptor(c)?;
        *at += 1;
        1
    };
    if dims == 0 && matches!(c, b'J' | b'D') {
        Some(2)
    } else {
        Some(slot)
    }
}

fn ascii_utf8<'a>(cp: &ConstantPool<'a>, index: u16) -> Option<&'a [u8]> {
    match cp.get(index) {
        Ok(Constant::Utf8(s)) if plain_ascii(s.as_bytes()) => Some(s.as_bytes()),
        _ => None,
    }
}

fn method_descriptor_shape(reader: &Reader<'_>, s: &str) -> Option<bool> {
    let b = s.as_bytes();
    if b.first() != Some(&b'(') {
        return None;
    }
    let mut i = 1;
    let mut slots = 0usize;
    while i < b.len() && b[i] != b')' {
        slots += descriptor_field_shape(reader, s, &mut i)? as usize;
    }
    if b.get(i) != Some(&b')') || slots > 255 {
        return None;
    }
    i += 1;
    let ret_void = if b.get(i) == Some(&b'V') {
        i += 1;
        true
    } else {
        descriptor_field_shape(reader, s, &mut i)?;
        false
    };
    (i == b.len()).then_some(ret_void)
}

fn class_file_basename(name: &str) -> String {
    format!("{}.class", name.rsplit('/').next().unwrap_or(name))
}

fn bad_class_detail(detail: &mut Option<BadClassDetail>, text: String, raw: String) -> String {
    *detail = Some(BadClassDetail {
        text: text.clone(),
        raw,
        where_clause: String::new(),
    });
    text
}

fn bad_pool_index_detail(
    cp: &ConstantPool<'_>,
    name: &str,
    index: u16,
    detail: &mut Option<BadClassDetail>,
) -> String {
    let len = cp.len();
    let file = class_file_basename(name);
    bad_class_detail(
        detail,
        format!("bad constant pool index in {file}\nindex {index} is not within pool size {len}."),
        format!("(compiler.misc.bad.const.pool.index: {file}, {index}, {len})"),
    )
}

fn unexpected_tag_detail(
    cp: &ConstantPool<'_>,
    name: &str,
    index: u16,
    detail: &mut Option<BadClassDetail>,
) -> Option<String> {
    let Some(tag) = cp.tag(index) else {
        return Some(bad_pool_index_detail(cp, name, index, detail));
    };
    let offset = cp.entry_tag_offset(index).unwrap_or(0) + 1;
    Some(bad_class_detail(
        detail,
        format!("unexpected constant pool tag: {tag} at {offset}"),
        format!("(compiler.misc.unexpected.const.pool.tag.at: {tag}, {offset})"),
    ))
}

fn check_utf8_tag(
    cp: &ConstantPool<'_>,
    name: &str,
    index: u16,
    detail: &mut Option<BadClassDetail>,
) -> Option<String> {
    match cp.get(index) {
        Ok(Constant::Utf8(_)) => None,
        _ => unexpected_tag_detail(cp, name, index, detail),
    }
}

fn check_class_ref(
    cp: &ConstantPool<'_>,
    name: &str,
    index: u16,
    detail: &mut Option<BadClassDetail>,
) -> Option<String> {
    match cp.get(index) {
        Ok(Constant::Class { name: reference }) => check_utf8_tag(cp, name, reference, detail),
        _ => unexpected_tag_detail(cp, name, index, detail),
    }
}

pub(crate) fn read_class(model: &Model, class: ClassId, bytes: &[u8]) -> Result<ClassInfo> {
    read_class_noting(model, class, bytes, None, false).map(|(info, _)| info)
}

pub(crate) fn read_class_noting(
    model: &Model,
    class: ClassId,
    bytes: &[u8],
    lint: Option<bool>,
    strict: bool,
) -> Result<(ClassInfo, Option<ClassfileNotes>)> {
    let name = model.class_name(class);
    let mut detail = None;
    let warnings = Rc::new(RefCell::new(Vec::new()));
    let result = read_class_inner(model, class, bytes, lint, strict, &mut detail, &warnings);
    for &at in warnings.borrow().iter() {
        model.note_utf8_warning(class, at);
    }
    result.map_err(|m| {
        if let Some(at) = utf8_failure_offset(&m) {
            detail = Some(BadClassDetail {
                text: m.clone(),
                raw: format!("(compiler.misc.bad.utf8.byte.sequence.at: {at})"),
                where_clause: String::new(),
            });
        }
        let mut error = Error::bad_class(name.as_str(), m);
        error.detail = detail.map(Box::new);
        error
    })
}

fn read_class_inner(
    model: &Model,
    class: ClassId,
    bytes: &[u8],
    lint: Option<bool>,
    strict: bool,
    detail: &mut Option<BadClassDetail>,
    warnings: &Rc<RefCell<Vec<usize>>>,
) -> std::result::Result<(ClassInfo, Option<ClassfileNotes>), String> {
    let name = model.class_name(class);
    let collect_annotations = model.collect_member_annotations();
    let ecj = model.ecj_class_reader();
    let cf = match ClassFile::parse(bytes) {
        Ok(cf) => cf,
        Err(e) => {
            if !ecj {
                match e.kind {
                    merapi_classfile::ErrorKind::BadMagic => {
                        let text = "illegal start of class file".to_string();
                        return Err(bad_class_detail(
                            detail,
                            text,
                            "(compiler.misc.illegal.start.of.class.file)".to_string(),
                        ));
                    }
                    merapi_classfile::ErrorKind::BadConstantTag(tag) => {
                        let shown = tag as i8;
                        let text = format!("bad constant pool tag: {shown} at {}", e.offset);
                        return Err(bad_class_detail(
                            detail,
                            text,
                            format!(
                                "(compiler.misc.bad.const.pool.tag.at: {shown}, {})",
                                e.offset
                            ),
                        ));
                    }
                    _ => {}
                }
            }
            if e.kind == merapi_classfile::ErrorKind::UnexpectedEof && !collect_annotations {
                *detail = Some(truncated_detail(bytes.len()));
            }
            return Err(fmt_err(e));
        }
    };
    let cp = &cf.constant_pool;
    let utf8 = Utf8::new(
        ecj,
        cf.major_version,
        model.warn_on_illegal_utf8(),
        model.raw_utf8_names(),
        warnings.clone(),
    );
    if !ecj {
        if cf.access_flags & 0x8000 != 0 {
            if cf.major_version < 53 {
                let text = format!(
                    "module declaration found in version {}.{} classfile",
                    cf.major_version, cf.minor_version
                );
                return Err(bad_class_detail(
                    detail,
                    text,
                    format!(
                        "(compiler.misc.anachronistic.module.info: {}, {})",
                        cf.major_version, cf.minor_version
                    ),
                ));
            }
            let text = "module-info definition expected".to_string();
            return Err(bad_class_detail(
                detail,
                text,
                "(compiler.misc.module.info.definition.expected)".to_string(),
            ));
        }
        if let Some(msg) = check_class_ref(cp, name.as_str(), cf.this_class, detail) {
            return Err(msg);
        }
        if cf.super_class != 0
            && let Some(msg) = check_class_ref(cp, name.as_str(), cf.super_class, detail)
        {
            return Err(msg);
        }
        for i in cf.interfaces.iter() {
            if let Some(msg) = check_class_ref(cp, name.as_str(), i, detail) {
                return Err(msg);
            }
        }
    }
    let mut collector =
        lint.map(|full| Collector::new(cf.major_version, cf.minor_version, cf.access_flags, full));
    let wrong_name = if ecj {
        let this_name = cf.name().map_err(fmt_err)?;
        (this_name != name.as_str()).then(|| this_name.to_str_lossy().into_owned())
    } else {
        let index = match cp.get(cf.this_class).map_err(fmt_err)? {
            Constant::Class { name } => name,
            _ => {
                return Err(fmt_err(merapi_classfile::Error::new(
                    merapi_classfile::ErrorKind::WrongConstantType {
                        index: cf.this_class,
                        expected: "Class",
                    },
                    0,
                )));
            }
        };
        let this_name = utf8.text(cp, index)?;
        (this_name != name.as_str()).then(|| this_name.into_owned())
    };
    if let Some(this_name) = wrong_name {
        let wrong = this_name.replace('/', ".");
        *detail = Some(BadClassDetail {
            text: format!("class file contains wrong class: {wrong}"),
            raw: format!("(compiler.misc.class.file.wrong.class: {wrong})"),
            where_clause: String::new(),
        });
        return Err(format!("class file contains wrong class: {this_name}"));
    }
    if strict && let Some(c) = collector.as_mut() {
        c.reject_param_annotations(name.as_str());
    }
    let rejected = |collector: &mut Option<Collector>, detail: &mut Option<BadClassDetail>| {
        if let Some(c) = collector.as_mut()
            && c.error.is_some()
        {
            let outers = c.enclosing_classes();
            if !outers.is_empty() {
                let module = model.class_module(class);
                let signatures = outers
                    .into_iter()
                    .map(|outer| {
                        let sig = model
                            .find_class(module, &outer)
                            .and_then(|id| model.class_file_signature(id))
                            .unwrap_or_default();
                        (outer, sig)
                    })
                    .collect();
                c.rerender(cp, signatures);
            }
        }
        match collector.as_mut().and_then(|c| c.error.take()) {
            Some(d) => {
                let text = d.text.clone();
                *detail = Some(d);
                Err(text)
            }
            None => Ok(()),
        }
    };
    if ecj && cf.access_flags & 0x8000 != 0 {
        return Err("module-info is not a class".to_string());
    }
    let module = model.class_module(class);
    let mut flags = Flags::from_access(cf.access_flags);
    let mut extra = AnnotationFlags::default();
    let mut signature: Option<u16> = None;
    let mut nesting = Nesting::TopLevel;
    let mut simple_name = None;
    let mut member_classes = Vec::new();
    let mut member_names = Vec::new();
    let mut enclosing_method = None;
    let mut nest_host = None;
    let mut nest_members = Vec::new();
    let mut permitted = Vec::new();
    let mut record = None;
    let mut source_file = None;
    let mut inner_self = None;
    let mut reader = Reader {
        model,
        class,
        module,
        type_vars: Vec::new(),
        class_vars: 0,
        method_vars: None,
        enclosing_method: None,
        enclosing_class: None,
        symbols: SymbolCache::new(cp.len(), utf8.clone()),
        utf8: utf8.clone(),
    };
    let mut annotation_meta = AnnotationMeta::default();
    let mut class_annotation_types: Vec<Symbol> = Vec::new();
    let collect_types = model.collect_type_annotations();
    let mut class_type_annos: Vec<crate::symbols::TypeAnnoEntry> = Vec::new();
    let mut class_anno_summaries: Vec<crate::symbols::AnnoSummary> = Vec::new();
    let mut field_type_annos: Vec<Box<[crate::symbols::TypeAnnoEntry]>> = Vec::new();
    let mut field_anno_summaries: Vec<Box<[crate::symbols::AnnoSummary]>> = Vec::new();
    let mut method_type_annos: Vec<Box<[crate::symbols::TypeAnnoEntry]>> = Vec::new();
    let mut method_anno_summaries: Vec<Box<[crate::symbols::AnnoSummary]>> = Vec::new();
    let mut method_param_summaries: Vec<crate::symbols::ParamAnnoSummaries> = Vec::new();
    let mut method_defaults: Vec<Option<Box<[Symbol]>>> = Vec::new();
    let mut class_identity = 0u64;
    let mut attr_names: Vec<(u16, &[u8])> = Vec::new();
    for raw in cf.attributes.iter() {
        let attr_name = if ecj {
            None
        } else if let Some(&(_, bytes)) = attr_names.iter().find(|(i, _)| *i == raw.name_index) {
            Some(bytes)
        } else if let Some(bytes) = ascii_utf8(cp, raw.name_index) {
            attr_names.push((raw.name_index, bytes));
            Some(bytes)
        } else {
            Some(
                utf8.checked(cp, name.as_str(), raw.name_index, detail)?
                    .as_bytes(),
            )
        };
        let attribute = match match attr_name {
            Some(name) => raw.decode_named(cp, name),
            None => raw.decode(cp),
        } {
            Ok(a) => a,
            Err(e) => {
                if e.kind == merapi_classfile::ErrorKind::UnexpectedEof
                    && !collect_annotations
                    && detail.is_none()
                {
                    *detail = Some(truncated_detail(bytes.len()));
                }
                return Err(fmt_err(e));
            }
        };
        if let Some(c) = collector.as_mut() {
            c.attribute(cp, &attribute, Place::Class);
        }
        if collector.is_some() {
            rejected(&mut collector, detail)?;
        }
        member_flags(cp, &attribute, &mut extra, &utf8)?;
        if let Attribute::RuntimeVisibleAnnotations(a) = &attribute
            && cf.access_flags & 0x2000 != 0
        {
            scan_meta(cp, a, &reader, &mut annotation_meta)?;
        }
        match attribute {
            Attribute::Signature(index) => signature = Some(index),
            Attribute::SourceFile(index) => source_file = Some(reader.symbol(cp, index)?),
            Attribute::InnerClasses(table) => {
                for entry in table.iter() {
                    let inner = reader.class_symbol(cp, entry.inner_class)?;
                    let outer = reader.optional_class_symbol(cp, entry.outer_class)?;
                    if inner == name {
                        let inner_name = if entry.inner_name == 0 {
                            None
                        } else {
                            Some(reader.symbol(cp, entry.inner_name)?)
                        };
                        inner_self = Some((outer, inner_name, entry.access_flags));
                    } else if let Some(outer) = outer
                        && outer == name
                        && (!ecj
                            || (entry.outer_class == cf.this_class
                                && entry.inner_name != 0
                                && !cp.utf8(entry.inner_name).map_err(fmt_err)?.is_empty()))
                    {
                        member_classes.push(reader.class_ref_sym(inner));
                        member_names.push(if entry.inner_name == 0 {
                            None
                        } else {
                            Some(reader.symbol(cp, entry.inner_name)?)
                        });
                    }
                }
            }
            Attribute::EnclosingMethod(em) => {
                let owner = reader.class_ref_index(cp, em.class)?;
                let method = if em.method == 0 {
                    None
                } else {
                    Some(reader.name_and_type_symbols(cp, em.method)?)
                };
                enclosing_method = Some(EnclosingMethodInfo {
                    class: owner,
                    method,
                });
            }
            Attribute::NestHost(index) => nest_host = Some(reader.class_ref_index(cp, index)?),
            Attribute::NestMembers(table) => {
                for index in table.iter() {
                    nest_members.push(reader.class_ref_index(cp, index)?);
                }
            }
            Attribute::PermittedSubclasses(table) => {
                for index in table.iter() {
                    permitted.push(reader.class_ref_index(cp, index)?);
                }
            }
            Attribute::Record(components) => record = Some(components),
            Attribute::RuntimeVisibleTypeAnnotations(a)
            | Attribute::RuntimeInvisibleTypeAnnotations(a) => {
                identity_type_params(cp, &a, 0x00, &mut class_identity)?;
                if collect_types {
                    type_anno_entries(cp, &a, &mut class_type_annos, &mut reader.symbols)?;
                }
            }
            Attribute::RuntimeVisibleAnnotations(a) | Attribute::RuntimeInvisibleAnnotations(a)
                if collect_annotations =>
            {
                class_annotation_types.extend(annotation_type_list(cp, &a, &mut reader.symbols)?);
                if collect_types {
                    anno_summaries(cp, &a, &mut class_anno_summaries, &mut reader.symbols)?;
                }
            }
            _ => {}
        }
    }
    if let Some((outer, inner_name, access)) = inner_self {
        flags = Flags::from_access(access);
        match (outer, inner_name) {
            (Some(outer), _) => {
                nesting = Nesting::Member {
                    outer: reader.class_ref_sym(outer),
                };
                simple_name = inner_name;
            }
            (None, None) => {
                if let Some(em) = enclosing_method {
                    nesting = Nesting::Anonymous {
                        enclosing: em.class,
                    };
                }
                simple_name = Some(Symbol::intern(""));
            }
            (None, Some(inner_name)) => {
                if let Some(em) = enclosing_method {
                    nesting = Nesting::Local {
                        enclosing: em.class,
                    };
                }
                simple_name = Some(inner_name);
            }
        }
    }
    let simple_name = simple_name.unwrap_or_else(|| {
        let full = name.as_str();
        Symbol::intern(full.rfind('/').map_or(full, |slash| &full[slash + 1..]))
    });
    flags |= extra.0;
    if record.is_some() {
        flags |= Flags::RECORD;
    }
    if cf.minor_version == 0xFFFF
        && cf.major_version >= 72
        && !flags.intersects(Flags(Flags::INTERFACE.0 | Flags::SUPER.0 | Flags::MODULE.0))
    {
        flags |= Flags::VALUE_CLASS;
    }
    if !permitted.is_empty() {
        flags |= Flags::SEALED;
    }
    reader.enclosing_method = enclosing_method;
    reader.enclosing_class = match nesting {
        Nesting::TopLevel => None,
        Nesting::Member { outer } => Some(outer),
        Nesting::Local { enclosing } | Nesting::Anonymous { enclosing } => Some(enclosing),
    };
    if let Some(em) = enclosing_method
        && !ecj
    {
        let outer_name = model.class_name(em.class);
        let enclosing_prefix = name
            .as_str()
            .strip_prefix(outer_name.as_str())
            .is_some_and(|rest| rest.starts_with('$'));
        let completed = model.complete(em.class);
        let transient = completed
            .as_ref()
            .is_err_and(|e| matches!(e.kind, ErrorKind::Busy | ErrorKind::Cycle));
        let missing = completed
            .as_ref()
            .is_err_and(|e| e.kind == ErrorKind::NotFound && e.detail.is_none());
        let source_class = matches!(model.source(em.class), crate::model::ClassSource::Source(_));
        let simple = |n: &str| n.rsplit('/').next().unwrap_or(n).to_string();
        if !transient && ((!enclosing_prefix && !source_class) || missing) {
            let text = format!(
                "bad enclosing class for {}: {}",
                simple(name.as_str()),
                simple(outer_name.as_str())
            );
            *detail = Some(BadClassDetail {
                text: text.clone(),
                raw: format!(
                    "(compiler.misc.bad.enclosing.class: {}, {})",
                    name.as_str().replace('/', "."),
                    outer_name.as_str().replace('/', ".")
                ),
                where_clause: String::new(),
            });
            return Err(text);
        }
        let method_found = em.method.is_none_or(|(mname, mdesc)| {
            completed.as_ref().is_ok_and(|info| {
                info.methods
                    .iter()
                    .any(|m| m.name == mname && m.descriptor == mdesc)
            })
        });
        if !transient && (!method_found || !enclosing_prefix) {
            let shown = if method_found {
                name.as_str().replace('/', ".")
            } else {
                simple(name.as_str())
            };
            let text = format!("bad enclosing method attribute for class {shown}");
            *detail = Some(BadClassDetail {
                text: text.clone(),
                raw: format!(
                    "(compiler.misc.bad.enclosing.method: {})",
                    name.as_str().replace('/', ".")
                ),
                where_clause: String::new(),
            });
            return Err(text);
        }
    }

    let mut type_params = Vec::new();
    let generic_signature = signature.is_some();
    let (superclass, interfaces) = match signature {
        Some(sig_index) => {
            let sig = reader.utf8.text(cp, sig_index)?;
            let parsed = ClassSignature::parse(&sig).map_err(fmt_err)?;
            let (start, end) =
                reader.declare_type_params(&parsed.type_parameters, TypeVarOwner::Class(class));
            reader.class_vars = end;
            reader.bound_type_params(&parsed.type_parameters, start);
            if class_identity != 0 {
                mark_identity_vars(&mut reader, start, end, class_identity);
                flags |= Flags::REQUIRES_IDENTITY;
            }
            type_params.extend((start..end).map(|i| reader.var_id(i)));
            let superclass = (cf.super_class != 0).then(|| reader.class_type(&parsed.superclass));
            let interfaces: Box<[Type]> = parsed
                .interfaces
                .iter()
                .map(|i| reader.class_type(i))
                .collect();
            (superclass, interfaces)
        }
        None => {
            let superclass = if cf.super_class == 0 {
                None
            } else {
                Some(Type::class(reader.class_ref_index(cp, cf.super_class)?))
            };
            let mut interfaces = Vec::with_capacity(cf.interfaces.len());
            for i in cf.interfaces.iter() {
                interfaces.push(Type::class(reader.class_ref_index(cp, i)?));
            }
            (superclass, interfaces.into_boxed_slice())
        }
    };

    let mut fields = Vec::with_capacity(cf.fields.len());
    for f in cf.fields.iter() {
        let (fname, fdesc) = if ecj {
            let fname = reader.symbol(cp, f.name_index)?;
            if let Some(c) = collector.as_mut() {
                c.begin_field(fname);
            }
            (fname, reader.symbol(cp, f.descriptor_index)?)
        } else {
            let fname = reader.symbol_constant(cp, name.as_str(), f.name_index, detail)?;
            if let Some(c) = collector.as_mut() {
                c.begin_field(fname);
            }
            (
                fname,
                reader.symbol_constant(cp, name.as_str(), f.descriptor_index, detail)?,
            )
        };
        let mut fflags = Flags::from_access(f.access_flags);
        let mut extra = AnnotationFlags::default();
        let mut fsig: Option<u16> = None;
        let mut const_index = None;
        let mut field_annotation_types: Vec<Symbol> = Vec::new();
        let mut field_annos: Vec<crate::symbols::TypeAnnoEntry> = Vec::new();
        let mut field_summaries: Vec<crate::symbols::AnnoSummary> = Vec::new();
        for raw in f.attributes.iter() {
            let attr_name = if ecj {
                None
            } else if let Some(&(_, bytes)) = attr_names.iter().find(|(i, _)| *i == raw.name_index)
            {
                Some(bytes)
            } else if let Some(bytes) = ascii_utf8(cp, raw.name_index) {
                attr_names.push((raw.name_index, bytes));
                Some(bytes)
            } else {
                Some(
                    utf8.checked(cp, name.as_str(), raw.name_index, detail)?
                        .as_bytes(),
                )
            };
            let attribute = match match attr_name {
                Some(name) => raw.decode_named(cp, name),
                None => raw.decode(cp),
            } {
                Ok(a) => a,
                Err(e) => {
                    if e.kind == merapi_classfile::ErrorKind::UnexpectedEof
                        && !collect_annotations
                        && detail.is_none()
                    {
                        *detail = Some(truncated_detail(bytes.len()));
                    }
                    return Err(fmt_err(e));
                }
            };
            if let Some(c) = collector.as_mut() {
                c.attribute(cp, &attribute, Place::Field);
            }
            if collector.is_some() {
                rejected(&mut collector, detail)?;
            }
            member_flags(cp, &attribute, &mut extra, &utf8)?;
            match attribute {
                Attribute::Signature(index) => fsig = Some(index),
                Attribute::ConstantValue(index) => const_index = Some(index),
                Attribute::RuntimeVisibleAnnotations(a)
                | Attribute::RuntimeInvisibleAnnotations(a)
                    if collect_annotations =>
                {
                    field_annotation_types.extend(annotation_type_list(
                        cp,
                        &a,
                        &mut reader.symbols,
                    )?);
                    if collect_types {
                        anno_summaries(cp, &a, &mut field_summaries, &mut reader.symbols)?;
                    }
                }
                Attribute::RuntimeVisibleTypeAnnotations(a)
                | Attribute::RuntimeInvisibleTypeAnnotations(a)
                    if collect_types =>
                {
                    type_anno_entries(cp, &a, &mut field_annos, &mut reader.symbols)?;
                }
                _ => {}
            }
        }
        if collect_types {
            field_type_annos.push(field_annos.into_boxed_slice());
            field_anno_summaries.push(field_summaries.into_boxed_slice());
        }
        fflags |= extra.0;
        let ty = match fsig {
            Some(sig_index) => {
                let s = reader.utf8.text(cp, sig_index)?;
                reader.reference(&ReferenceTypeSignature::parse_field(&s).map_err(fmt_err)?)
            }
            None => reader.descriptor_field(fdesc.as_str())?,
        };
        let mut constant_value = None;
        if let Some(index) = const_index
            && (!ecj || fflags.contains(Flags::FINAL))
        {
            let value = constant(cp, index, &utf8)?;
            if ecj {
                let erased = if fsig.is_some() {
                    reader.descriptor_field(fdesc.as_str())?
                } else {
                    ty.clone()
                };
                let string_like = match &erased {
                    Type::Class(c) => model.class_name(c.class).as_str() == "java/lang/String",
                    _ => true,
                };
                if string_like {
                    if !constant_fits(&erased, &value) {
                        return Err(format!("bad constant value for field {fname}"));
                    }
                    constant_value = Some(value);
                }
            } else if fflags.contains(Flags::FINAL) {
                let (expected, display) = match &ty {
                    Type::Primitive(
                        PrimitiveType::Boolean
                        | PrimitiveType::Byte
                        | PrimitiveType::Char
                        | PrimitiveType::Short
                        | PrimitiveType::Int,
                    ) => ("Integer", None),
                    Type::Primitive(PrimitiveType::Long) => ("Long", None),
                    Type::Primitive(PrimitiveType::Float) => ("Float", None),
                    Type::Primitive(PrimitiveType::Double) => ("Double", None),
                    Type::Class(c) if model.class_name(c.class).as_str() == "java/lang/String" => {
                        ("String", None)
                    }
                    Type::Class(_) => ("", Some(ty.display(model))),
                    _ => ("", None),
                };
                if let Some(display) = display {
                    let text = format!(
                        "variable of type '{display}' cannot have a constant value, but has one specified"
                    );
                    *detail = Some(BadClassDetail {
                        text: text.clone(),
                        raw: format!("(compiler.misc.bad.constant.value.type: {display})"),
                        where_clause: String::new(),
                    });
                    return Err(text);
                }
                if !expected.is_empty() {
                    let matches = matches!(
                        (&value, expected),
                        (ConstValue::Int(_), "Integer")
                            | (ConstValue::Long(_), "Long")
                            | (ConstValue::Float(_), "Float")
                            | (ConstValue::Double(_), "Double")
                            | (ConstValue::String(_) | ConstValue::StringUtf16(_), "String")
                    );
                    if !matches {
                        let shown = const_value_display(&value);
                        let text = format!(
                            "bad constant value '{shown}' for {}, expected {expected}",
                            fname.as_str()
                        );
                        *detail = Some(BadClassDetail {
                            text: text.clone(),
                            raw: format!(
                                "(compiler.misc.bad.constant.value: {shown}, {}, {expected})",
                                fname.as_str()
                            ),
                            where_clause: String::new(),
                        });
                        return Err(text);
                    }
                    if matches!(&value, ConstValue::Int(_)) && !constant_fits(&ty, &value) {
                        let shown = const_value_display(&value);
                        let ty_shown = ty.display(model);
                        let text = format!(
                            "constant value '{shown}' for {} is outside the expected range for {ty_shown}",
                            fname.as_str()
                        );
                        *detail = Some(BadClassDetail {
                            text: text.clone(),
                            raw: format!(
                                "(compiler.misc.bad.constant.range: {shown}, {}, {ty_shown})",
                                fname.as_str()
                            ),
                            where_clause: String::new(),
                        });
                        return Err(text);
                    }
                    constant_value = Some(value);
                }
            }
        }
        let field_bits = f.access_flags;
        if !ecj
            && ((field_bits & 0x0007).count_ones() > 1 || (field_bits & 0x0050).count_ones() > 1)
        {
            let flags = raw_flags_string(field_bits);
            let text = format!(
                "class file contains illegal flag combination {flags} for field {}",
                fname.as_str()
            );
            *detail = Some(BadClassDetail {
                text: text.clone(),
                raw: format!(
                    "(compiler.misc.illegal.flag.combo: {flags}, field, {})",
                    fname.as_str()
                ),
                where_clause: String::new(),
            });
            return Err(text);
        }
        fields.push(FieldInfo {
            name: fname,
            descriptor: fdesc,
            flags: fflags,
            ty,
            generic_signature: fsig.is_some(),
            constant: constant_value,
            annotation_types: field_annotation_types.into_boxed_slice(),
            missing_type_names: Box::new([]),
            missing_type_problem: false,
            unresolved: false,
        });
    }

    let is_interface = flags.contains(Flags::INTERFACE);
    let has_outer_instance = matches!(nesting, Nesting::Member { .. })
        && !flags.intersects(Flags::STATIC | Flags::INTERFACE);
    let object_array_desc = |d: &str| d.starts_with("([Ljava/lang/Object;)");
    let polymorphic_owner = matches!(
        name.as_str(),
        "java/lang/invoke/MethodHandle" | "java/lang/invoke/VarHandle"
    );
    if let Some(c) = collector.as_mut() {
        let module = model.class_module(class);
        c.mark_failed(|name| {
            model
                .find_class(module, name)
                .is_some_and(|id| model.completion_failed(id))
        });
    }
    let mut methods = Vec::with_capacity(cf.methods.len());
    for (index, m) in cf.methods.iter().enumerate() {
        let (mname, mdesc) = if ecj {
            (
                reader.symbol(cp, m.name_index)?,
                reader.symbol(cp, m.descriptor_index)?,
            )
        } else {
            (
                reader.symbol_constant(cp, name.as_str(), m.name_index, detail)?,
                reader.symbol_constant(cp, name.as_str(), m.descriptor_index, detail)?,
            )
        };
        let mut mflags = Flags::from_access(m.access_flags);
        let mut extra = AnnotationFlags::default();
        let mut msig: Option<u16> = None;
        let mut exceptions = Vec::new();
        let mut parameters = Vec::new();
        let mut has_method_parameters = false;
        let mut identity_params = Vec::new();
        let mut identity_vars = 0u64;
        let mut method_annotation_types: Vec<Symbol> = Vec::new();
        let mut merged_parameter_annotation_types: Vec<Vec<Symbol>> = Vec::new();
        let mut receiver_annotation_types: Vec<Symbol> = Vec::new();
        let mut method_annos: Vec<crate::symbols::TypeAnnoEntry> = Vec::new();
        let mut method_summaries: Vec<crate::symbols::AnnoSummary> = Vec::new();
        let mut param_summaries: Vec<(usize, usize, Vec<crate::symbols::AnnoSummary>)> = Vec::new();
        let mut method_default = None;
        if let Some(c) = collector.as_mut() {
            c.begin_method(mname, mdesc, m.access_flags);
        }
        for raw in m.attributes.iter() {
            let attr_name = if ecj {
                None
            } else if let Some(&(_, bytes)) = attr_names.iter().find(|(i, _)| *i == raw.name_index)
            {
                Some(bytes)
            } else if let Some(bytes) = ascii_utf8(cp, raw.name_index) {
                attr_names.push((raw.name_index, bytes));
                Some(bytes)
            } else {
                Some(
                    utf8.checked(cp, name.as_str(), raw.name_index, detail)?
                        .as_bytes(),
                )
            };
            let attribute = match match attr_name {
                Some(name) => raw.decode_named(cp, name),
                None => raw.decode(cp),
            } {
                Ok(a) => a,
                Err(e) => {
                    if e.kind == merapi_classfile::ErrorKind::UnexpectedEof
                        && !collect_annotations
                        && detail.is_none()
                    {
                        *detail = Some(truncated_detail(bytes.len()));
                    }
                    return Err(fmt_err(e));
                }
            };
            if let Some(c) = collector.as_mut() {
                c.attribute(cp, &attribute, Place::Method);
            }
            if collector.is_some() {
                rejected(&mut collector, detail)?;
            }
            member_flags(cp, &attribute, &mut extra, &utf8)?;
            match attribute {
                Attribute::Signature(i) => msig = Some(i),
                Attribute::Exceptions(table) => {
                    for i in table.iter() {
                        exceptions.push(Type::class(reader.class_ref_index(cp, i)?));
                    }
                }
                Attribute::AnnotationDefault(v) => {
                    mflags |= Flags::ANNOTATION_DEFAULT;
                    if collect_types {
                        method_default =
                            Some(element_names(cp, v, &mut reader.symbols)?.into_boxed_slice());
                    }
                }
                Attribute::RuntimeVisibleAnnotations(a)
                | Attribute::RuntimeInvisibleAnnotations(a)
                    if collect_annotations =>
                {
                    method_annotation_types.extend(annotation_type_list(
                        cp,
                        &a,
                        &mut reader.symbols,
                    )?);
                    if collect_types {
                        anno_summaries(cp, &a, &mut method_summaries, &mut reader.symbols)?;
                    }
                }
                Attribute::RuntimeVisibleParameterAnnotations(table)
                | Attribute::RuntimeInvisibleParameterAnnotations(table) => {
                    for (i, a) in table.iter().enumerate() {
                        let a = a.map_err(fmt_err)?;
                        if requires_identity(cp, &a)? {
                            identity_params.push((i, table.len()));
                        }
                        if collect_types {
                            let mut found = Vec::new();
                            anno_summaries(cp, &a, &mut found, &mut reader.symbols)?;
                            if !found.is_empty() {
                                param_summaries.push((i, table.len(), found));
                            }
                        }
                        if collect_annotations {
                            if merged_parameter_annotation_types.len() <= i {
                                merged_parameter_annotation_types.resize_with(i + 1, Vec::new);
                            }
                            for ty in annotation_type_list(cp, &a, &mut reader.symbols)? {
                                if !merged_parameter_annotation_types[i].contains(&ty) {
                                    merged_parameter_annotation_types[i].push(ty);
                                }
                            }
                        }
                    }
                }
                Attribute::RuntimeVisibleTypeAnnotations(a)
                | Attribute::RuntimeInvisibleTypeAnnotations(a) => {
                    identity_type_params(cp, &a, 0x01, &mut identity_vars)?;
                    if collect_types {
                        type_anno_entries(cp, &a, &mut method_annos, &mut reader.symbols)?;
                    }
                    if collect_annotations {
                        for ta in a.iter() {
                            let ta = ta.map_err(fmt_err)?;
                            if ta.target_type == 0x15 {
                                receiver_annotation_types
                                    .push(reader.symbol(cp, ta.annotation.type_index)?);
                            }
                        }
                    }
                }
                Attribute::MethodParameters(table) => {
                    has_method_parameters = true;
                    for p in table.iter() {
                        let pname = if p.name == 0 {
                            None
                        } else {
                            Some(reader.symbol(cp, p.name)?)
                        };
                        parameters.push(ParameterInfo {
                            name: pname,
                            flags: Flags::from_access(p.access_flags),
                        });
                    }
                }
                _ => {}
            }
        }
        mflags |= extra.0;
        if let Some(c) = collector.as_mut() {
            c.end_method(cp, mname.as_str().as_bytes(), mdesc.as_str());
        }
        if collector.is_some() {
            rejected(&mut collector, detail)?;
        }
        if is_interface
            && !mflags.intersects(Flags::ABSTRACT)
            && mname.as_str() != "<clinit>"
            && !mflags.intersects(Flags::STATIC | Flags::PRIVATE)
        {
            mflags |= Flags::DEFAULT;
        }
        if polymorphic_owner && mflags.contains(Flags::NATIVE) && object_array_desc(mdesc.as_str())
        {
            mflags |= Flags::SIGNATURE_POLYMORPHIC;
        }
        let owner = TypeVarOwner::Method(MethodId {
            class,
            index: index as u32,
        });
        let mut mtype_params = Vec::new();
        let mut signature_throws = false;
        let descriptor = if ecj {
            None
        } else if msig.is_some() {
            let invalid = match method_descriptor_shape(&reader, mdesc.as_str()) {
                Some(ret_void) => mname.as_str() == "<init>" && !ret_void,
                None => true,
            };
            if invalid {
                let text = format!("method descriptor invalid for {}", mname.as_str());
                return Err(bad_class_detail(
                    detail,
                    text,
                    format!(
                        "(compiler.misc.method.descriptor.invalid: {})",
                        mname.as_str()
                    ),
                ));
            }
            None
        } else {
            match reader.descriptor_method(mdesc.as_str()) {
                Ok((params, ret)) if mname.as_str() != "<init>" || matches!(ret, Type::Void) => {
                    Some((params, ret))
                }
                _ => {
                    let text = format!("method descriptor invalid for {}", mname.as_str());
                    return Err(bad_class_detail(
                        detail,
                        text,
                        format!(
                            "(compiler.misc.method.descriptor.invalid: {})",
                            mname.as_str()
                        ),
                    ));
                }
            }
        };
        let (params, ret, throws) = match msig {
            Some(sig_index) => {
                let s = reader.utf8.text(cp, sig_index)?;
                let parsed = MethodSignature::parse(&s).map_err(fmt_err)?;
                let (start, end) = reader.declare_type_params(&parsed.type_parameters, owner);
                reader.method_vars = Some((start, end));
                reader.bound_type_params(&parsed.type_parameters, start);
                if identity_vars != 0 {
                    mark_identity_vars(&mut reader, start, end, identity_vars);
                    mflags |= Flags::REQUIRES_IDENTITY;
                }
                mtype_params.extend((start..end).map(|i| reader.var_id(i)));
                let params: Box<[Type]> = parsed
                    .parameters
                    .iter()
                    .map(|p| reader.java_type(p))
                    .collect();
                let ret = match &parsed.result {
                    Some(r) => reader.java_type(r),
                    None => Type::Void,
                };
                let throws: Box<[Type]> = if parsed.throws.is_empty() {
                    exceptions.into_boxed_slice()
                } else {
                    signature_throws = true;
                    parsed
                        .throws
                        .iter()
                        .map(|t| match t {
                            ThrowsSignature::Class(c) => reader.class_type(c),
                            ThrowsSignature::TypeVariable(v) => reader.type_var(v),
                        })
                        .collect()
                };
                reader.method_vars = None;
                (params, ret, throws)
            }
            None => {
                let (mut params, ret) = match descriptor {
                    Some(descriptor) => descriptor,
                    None => reader.descriptor_method(mdesc.as_str())?,
                };
                if has_outer_instance && mname.as_str() == "<init>" && !params.is_empty() {
                    params.remove(0);
                }
                (
                    params.into_boxed_slice(),
                    ret,
                    exceptions.into_boxed_slice(),
                )
            }
        };
        let param_count = params.len();
        let parameter_annotation_types: Box<[Box<[Symbol]>]> = if !collect_annotations {
            Box::new([])
        } else {
            let total = merged_parameter_annotation_types.len();
            if receiver_annotation_types.is_empty()
                && total == param_count + 1
                && !(has_outer_instance && mname.as_str() == "<init>")
            {
                receiver_annotation_types = merged_parameter_annotation_types
                    .first()
                    .cloned()
                    .unwrap_or_default();
            }
            let mut aligned: Vec<Box<[Symbol]>> = (0..param_count)
                .map(|_| Box::new([]) as Box<[Symbol]>)
                .collect();
            for (i, types) in merged_parameter_annotation_types.into_iter().enumerate() {
                if let Some(k) = (i + param_count).checked_sub(total)
                    && k < param_count
                {
                    aligned[k] = types.into_boxed_slice();
                }
            }
            aligned.into_boxed_slice()
        };
        let parameters = if has_method_parameters {
            align_parameters(parameters, param_count)
        } else {
            Box::new([])
        };
        let mut identity_mask = 0u64;
        for (i, total) in identity_params {
            if let Some(k) = (i + param_count).checked_sub(total)
                && k < param_count.min(64)
            {
                identity_mask |= 1 << k;
                mflags |= Flags::REQUIRES_IDENTITY;
            }
        }
        let method_bits = m.access_flags;
        if !ecj && (method_bits & 0x0007).count_ones() > 1 {
            let flags = raw_flags_string(method_bits);
            let shown = method_symbol_text(
                mname.as_str(),
                name.as_str(),
                &params,
                mflags.contains(Flags::VARARGS),
                model,
            );
            let text =
                format!("class file contains illegal flag combination {flags} for method {shown}");
            *detail = Some(BadClassDetail {
                text: text.clone(),
                raw: format!("(compiler.misc.illegal.flag.combo: {flags}, method, {shown})"),
                where_clause: String::new(),
            });
            return Err(text);
        }
        if !ecj && mflags.contains(Flags::VARARGS) && !matches!(params.last(), Some(Type::Array(_)))
        {
            let shown = method_symbol_text(mname.as_str(), name.as_str(), &params, false, model);
            let text = format!("class file contains malformed variable arity method: {shown}");
            *detail = Some(BadClassDetail {
                text: text.clone(),
                raw: format!("(compiler.misc.malformed.vararg.method: {shown})"),
                where_clause: String::new(),
            });
            return Err(text);
        }
        if collect_types {
            method_type_annos.push(method_annos.into_boxed_slice());
            method_anno_summaries.push(method_summaries.into_boxed_slice());
            method_defaults.push(method_default);
            let aligned: crate::symbols::ParamAnnoSummaries = if param_summaries.is_empty() {
                Box::new([])
            } else {
                let mut aligned: Vec<Vec<crate::symbols::AnnoSummary>> =
                    (0..param_count).map(|_| Vec::new()).collect();
                for (i, total, v) in param_summaries {
                    if let Some(k) = (i + param_count).checked_sub(total)
                        && k < param_count
                    {
                        aligned[k].extend(v);
                    }
                }
                aligned.into_iter().map(Vec::into_boxed_slice).collect()
            };
            method_param_summaries.push(aligned);
        }
        methods.push(MethodInfo {
            name: mname,
            descriptor: mdesc,
            flags: mflags,
            type_params: mtype_params.into_boxed_slice(),
            params,
            ret,
            throws,
            parameters,
            generic_signature: msig.is_some(),
            signature_throws,
            identity_params: identity_mask,
            annotation_types: method_annotation_types.into_boxed_slice(),
            parameter_annotation_types,
            receiver_annotation_types: receiver_annotation_types.into_boxed_slice(),
        });
    }

    let mut record_components = Vec::new();
    if let Some(components) = record {
        for c in components.iter() {
            let c = c.map_err(fmt_err)?;
            let cname = reader.symbol(cp, c.name)?;
            let cdesc = reader.symbol(cp, c.descriptor)?;
            let mut csig: Option<u16> = None;
            for raw in c.attributes.iter() {
                if let Attribute::Signature(i) = raw.decode(cp).map_err(fmt_err)? {
                    csig = Some(i);
                }
            }
            let ty = match csig {
                Some(sig_index) => {
                    let s = reader.utf8.text(cp, sig_index)?;
                    reader.reference(&ReferenceTypeSignature::parse_field(&s).map_err(fmt_err)?)
                }
                None => reader.descriptor_field(cdesc.as_str())?,
            };
            record_components.push(RecordComponentInfo {
                name: cname,
                descriptor: cdesc,
                ty,
                generic_signature: csig.is_some(),
            });
        }
    }

    let info = ClassInfo {
        name,
        module,
        package: model.class_package(class),
        major_version: cf.major_version,
        minor_version: cf.minor_version,
        flags,
        simple_name,
        nesting,
        superclass,
        interfaces,
        type_params: type_params.into_boxed_slice(),
        type_vars: reader.type_vars.into_boxed_slice(),
        generic_signature,
        fields: fields.into_boxed_slice(),
        methods: methods.into_boxed_slice(),
        member_classes: member_classes.into_boxed_slice(),
        member_names: member_names.into_boxed_slice(),
        enclosing_method,
        nest_host,
        nest_members: nest_members.into_boxed_slice(),
        permitted_subclasses: permitted.into_boxed_slice(),
        record_components: record_components.into_boxed_slice(),
        source_file,
        annotation_meta,
        annotation_types: class_annotation_types.into_boxed_slice(),
        type_annos: collect_types.then(|| {
            Box::new(crate::symbols::TypeAnnos {
                class: class_type_annos.into_boxed_slice(),
                class_annos: class_anno_summaries.into_boxed_slice(),
                fields: field_type_annos.into_boxed_slice(),
                field_annos: field_anno_summaries.into_boxed_slice(),
                methods: method_type_annos.into_boxed_slice(),
                method_annos: method_anno_summaries.into_boxed_slice(),
                param_annos: method_param_summaries.into_boxed_slice(),
                method_defaults: method_defaults.into_boxed_slice(),
            })
        }),
    };
    Ok((info, collector.and_then(|c| c.finish(cp))))
}

pub(crate) fn read_module_info(bytes: &[u8]) -> Result<ModuleInfo> {
    read_module_info_with(bytes, false, false, false).0
}

pub(crate) fn read_module_info_with(
    bytes: &[u8],
    ecj: bool,
    warn_on_illegal_utf8: bool,
    raw_utf8_names: bool,
) -> (Result<ModuleInfo>, Vec<usize>) {
    let mut detail = None;
    let warnings = Rc::new(RefCell::new(Vec::new()));
    let result = read_module_inner(
        bytes,
        &mut detail,
        ecj,
        warn_on_illegal_utf8,
        raw_utf8_names,
        &warnings,
    )
    .map_err(|m| {
        if let Some(at) = utf8_failure_offset(&m) {
            detail = Some(BadClassDetail {
                text: m.clone(),
                raw: format!("(compiler.misc.bad.utf8.byte.sequence.at: {at})"),
                where_clause: String::new(),
            });
        }
        let mut error = Error::bad_class("module-info", m);
        error.detail = detail.map(Box::new);
        error
    });
    let collected = warnings.borrow().clone();
    (result, collected)
}

fn opt_sym(
    symbols: &mut SymbolCache,
    cp: &ConstantPool<'_>,
    index: u16,
) -> std::result::Result<Option<Symbol>, String> {
    if index == 0 {
        return Ok(None);
    }
    symbols.symbol(cp, index).map(Some)
}

fn read_module_inner(
    bytes: &[u8],
    detail: &mut Option<BadClassDetail>,
    ecj: bool,
    warn_on_illegal_utf8: bool,
    raw_utf8_names: bool,
    warnings: &Rc<RefCell<Vec<usize>>>,
) -> std::result::Result<ModuleInfo, String> {
    let cf = ClassFile::parse(bytes).map_err(fmt_err)?;
    let cp = &cf.constant_pool;
    let utf8 = Utf8::new(
        ecj,
        cf.major_version,
        warn_on_illegal_utf8,
        raw_utf8_names,
        warnings.clone(),
    );
    let bad_pool_index = |detail: &mut Option<BadClassDetail>, index: u16| -> String {
        let len = cp.len();
        let text = format!(
            "bad constant pool index in module-info.class\nindex {index} is not within pool size {len}."
        );
        *detail = Some(BadClassDetail {
            text: text.clone(),
            raw: format!("(compiler.misc.bad.const.pool.index: module-info.class, {index}, {len})"),
            where_clause: String::new(),
        });
        text
    };
    let mut symbols = SymbolCache::new(cp.len(), utf8.clone());
    let mut module = None;
    let mut packages = Vec::new();
    let mut main_class = None;
    let mut resolution = 0;
    let mut marks = AnnotationFlags::default();
    for raw in cf.attributes.iter() {
        let attr_name = if ecj {
            None
        } else {
            Some(utf8.check(cp, raw.name_index)?)
        };
        if let Some(name) = &attr_name
            && name.as_bytes() != b"Module"
        {
            let attribute = raw.decode_named(cp, name.as_bytes()).map_err(fmt_err)?;
            match attribute {
                Attribute::Unknown { name_index, data }
                    if cp.utf8(name_index).is_ok_and(|n| n == "ModuleResolution")
                        && data.len() == 2 =>
                {
                    resolution = u16::from_be_bytes([data[0], data[1]]);
                }
                Attribute::Module(m) => module = Some(m),
                Attribute::ModulePackages(table) => {
                    for i in table.iter() {
                        packages.push(symbols.package_symbol(cp, i)?);
                    }
                }
                Attribute::ModuleMainClass(i) => {
                    main_class = Some(symbols.class_symbol(cp, i)?);
                }
                Attribute::RuntimeVisibleAnnotations(all) => {
                    scan_annotations(cp, &all, &mut marks, &utf8)?;
                }
                _ => {}
            }
            continue;
        }
        if attr_name
            .as_ref()
            .is_some_and(|name| name.as_bytes() == b"Module")
        {
            if raw.data.len() < 2 {
                return Err("unexpected end of data".to_string());
            }
            let name_index = u16::from_be_bytes([raw.data[0], raw.data[1]]);
            let Some(entry) = cp.entry_data(name_index) else {
                return Err(bad_pool_index(detail, name_index));
            };
            if entry.len() < 2 {
                return Err("unexpected end of data".to_string());
            }
            let next = u16::from_be_bytes([entry[0], entry[1]]);
            let Some(tag) = cp.tag(next) else {
                return Err(bad_pool_index(detail, next));
            };
            if tag != merapi_classfile::tag::UTF8 {
                let offset = cp.entry_tag_offset(next).unwrap_or(0);
                let text = format!("unexpected constant pool tag: {tag} at {offset}");
                *detail = Some(BadClassDetail {
                    text: text.clone(),
                    raw: format!("(compiler.misc.unexpected.const.pool.tag.at: {tag}, {offset})"),
                    where_clause: String::new(),
                });
                return Err(text);
            }
            utf8.check(cp, next)?;
        }
        let attribute = match &attr_name {
            Some(name) => raw.decode_named(cp, name.as_bytes()).map_err(fmt_err)?,
            None => raw.decode(cp).map_err(fmt_err)?,
        };
        match attribute {
            Attribute::Unknown { name_index, data }
                if cp.utf8(name_index).is_ok_and(|n| n == "ModuleResolution")
                    && data.len() == 2 =>
            {
                resolution = u16::from_be_bytes([data[0], data[1]]);
            }
            Attribute::Module(m) => module = Some(m),
            Attribute::ModulePackages(table) => {
                for i in table.iter() {
                    packages.push(symbols.package_symbol(cp, i)?);
                }
            }
            Attribute::ModuleMainClass(i) => main_class = Some(symbols.class_symbol(cp, i)?),
            Attribute::RuntimeVisibleAnnotations(all) => {
                scan_annotations(cp, &all, &mut marks, &utf8)?;
            }
            _ => {}
        }
    }
    let deprecated = marks.0.0 & (Flags::DEPRECATED.0 | Flags::DEPRECATED_REMOVAL.0);
    let m = module.ok_or_else(|| "missing Module attribute".to_string())?;
    let requires = m
        .requires
        .iter()
        .map(|r| {
            Ok(RequiresInfo {
                module: symbols.module_symbol(cp, r.module)?,
                flags: Flags::from_access(r.flags),
                version: opt_sym(&mut symbols, cp, r.version)?,
            })
        })
        .collect::<std::result::Result<Box<[_]>, String>>()?;
    let exports_of = |seq: merapi_classfile::Seq<'_, merapi_classfile::ModuleExport<'_>>,
                      symbols: &mut SymbolCache| {
        seq.iter()
            .map(|e| {
                let e = e.map_err(fmt_err)?;
                Ok(ExportsInfo {
                    package: symbols.package_symbol(cp, e.package)?,
                    flags: Flags::from_access(e.flags),
                    to: e
                        .to
                        .iter()
                        .map(|t| symbols.module_symbol(cp, t))
                        .collect::<std::result::Result<Box<[_]>, String>>()?,
                })
            })
            .collect::<std::result::Result<Box<[_]>, String>>()
    };
    let exports = exports_of(m.exports, &mut symbols)?;
    let opens = exports_of(m.opens, &mut symbols)?;
    let uses = m
        .uses
        .iter()
        .map(|u| symbols.class_symbol(cp, u))
        .collect::<std::result::Result<Box<[_]>, String>>()?;
    let provides = m
        .provides
        .iter()
        .map(|p| {
            let p = p.map_err(fmt_err)?;
            Ok(ProvidesInfo {
                service: symbols.class_symbol(cp, p.service)?,
                with: p
                    .with
                    .iter()
                    .map(|w| symbols.class_symbol(cp, w))
                    .collect::<std::result::Result<Box<[_]>, String>>()?,
            })
        })
        .collect::<std::result::Result<Box<[_]>, String>>()?;
    Ok(ModuleInfo {
        name: symbols.module_symbol(cp, m.name)?,
        flags: Flags(Flags::from_access(m.flags).0 | deprecated),
        version: opt_sym(&mut symbols, cp, m.version)?,
        requires,
        exports,
        opens,
        uses,
        provides,
        packages: packages.into_boxed_slice(),
        main_class,
        resolution,
        since: (deprecated != 0)
            .then(|| deprecated_since(cp, &cf.attributes))
            .flatten()
            .map(|s| Symbol::intern(&s)),
    })
}

pub(crate) fn inner_class_outers(bytes: &[u8]) -> Vec<(String, Option<String>, String)> {
    let Ok(cf) = ClassFile::parse(bytes) else {
        return Vec::new();
    };
    let cp = &cf.constant_pool;
    let mut out = Vec::new();
    for raw in cf.attributes.iter() {
        let Ok(Attribute::InnerClasses(table)) = raw.decode(cp) else {
            continue;
        };
        for entry in table.iter() {
            let Ok(inner) = cp.class_name(entry.inner_class) else {
                continue;
            };
            let outer = cp.optional_class_name(entry.outer_class).ok().flatten();
            let name = if entry.inner_name == 0 {
                String::new()
            } else {
                cp.utf8(entry.inner_name)
                    .map(|n| n.to_string())
                    .unwrap_or_default()
            };
            out.push((inner.to_string(), outer.map(|o| o.to_string()), name));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use merapi_span::Symbol;

    use super::{align_parameters, plain_ascii};
    use crate::flags::Flags;
    use crate::symbols::ParameterInfo;

    fn param(name: &str, flags: Flags) -> ParameterInfo {
        ParameterInfo {
            name: Some(Symbol::intern(name)),
            flags,
        }
    }

    fn names(p: &[ParameterInfo]) -> Vec<&'static str> {
        p.iter()
            .map(|p| p.name.map_or("", |n| n.as_str()))
            .collect()
    }

    #[test]
    fn descriptor_parameters_keep_synthetic_entries() {
        let all = vec![
            param("this$0", Flags::FINAL | Flags::MANDATED),
            param("x", Flags::default()),
            param("val$s", Flags::FINAL | Flags::SYNTHETIC),
        ];
        assert_eq!(names(&align_parameters(all, 3)), ["this$0", "x", "val$s"]);
    }

    #[test]
    fn signature_parameters_skip_synthetic_entries() {
        let all = vec![
            param("$enum$name", Flags::SYNTHETIC),
            param("$enum$ordinal", Flags::SYNTHETIC),
            param("weight", Flags::default()),
        ];
        assert_eq!(names(&align_parameters(all, 1)), ["weight"]);
    }

    #[test]
    fn mismatched_counts_drop_leading_or_pad() {
        let all = vec![param("a", Flags::default()), param("b", Flags::default())];
        assert_eq!(names(&align_parameters(all.clone(), 1)), ["b"]);
        assert_eq!(names(&align_parameters(all, 3)), ["a", "b", ""]);
    }

    #[test]
    fn plain_ascii_checks_every_byte() {
        assert!(plain_ascii(&[]));
        for len in [7, 8, 9, 16] {
            for pos in 0..len {
                let mut bytes = vec![b'x'; len];
                bytes[pos] = 0x7F;
                assert!(plain_ascii(&bytes));
                bytes[pos] = 0;
                assert!(!plain_ascii(&bytes));
                bytes[pos] = 0x80;
                assert!(!plain_ascii(&bytes));
                bytes[pos] = 0xFF;
                assert!(!plain_ascii(&bytes));
            }
        }
    }
}
