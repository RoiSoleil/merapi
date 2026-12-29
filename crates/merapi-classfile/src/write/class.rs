use crate::write::WriteError;
use crate::write::code::{CodeBuilder, CodeScratch, MethodContext};
use crate::write::model::{
    Attr, Put, put_annotations, put_element_value, put_module, put_type_annotations, put_u2_list,
};
use crate::write::order::{ClassReference, JavacOrder, Rec, RefKind};
use crate::write::pool::ConstantPoolBuilder;

pub struct JavacOrderWriter {
    body: Rec,
    count_at: usize,
    count: usize,
}

impl JavacOrderWriter {
    pub fn class_references(&self) -> &[ClassReference] {
        self.body.order().map_or(&[], |o| &o.references)
    }
}

#[derive(Clone, Debug)]
pub struct FieldBuilder {
    pub access_flags: u16,
    pub name: u16,
    pub descriptor: u16,
    pub attributes: Vec<Attr>,
}

#[derive(Clone, Debug)]
pub struct MethodBuilder {
    pub access_flags: u16,
    pub name: u16,
    pub descriptor: u16,
    pub attributes: Vec<Attr>,
}

impl MethodBuilder {
    #[inline]
    pub fn set_code(&mut self, code: CodeBuilder) {
        for a in &mut self.attributes {
            if let Attr::Code(c) = a {
                **c = code;
                return;
            }
        }
        self.attributes.insert(0, Attr::Code(Box::new(code)));
    }

    #[inline]
    pub fn code_mut(&mut self) -> Option<&mut CodeBuilder> {
        self.attributes.iter_mut().find_map(|a| match a {
            Attr::Code(c) => Some(&mut **c),
            _ => None,
        })
    }
}

#[derive(Clone, Debug)]
pub struct ClassBuilder {
    pub pool: ConstantPoolBuilder,
    pub minor_version: u16,
    pub major_version: u16,
    pub access_flags: u16,
    pub this_class: u16,
    pub super_class: u16,
    pub interfaces: Vec<u16>,
    pub fields: Vec<FieldBuilder>,
    pub methods: Vec<MethodBuilder>,
    pub attributes: Vec<Attr>,
    pub limits: Vec<(usize, WriteError)>,
}

impl ClassBuilder {
    pub fn new(
        major_version: u16,
        access_flags: u16,
        name: &str,
        super_name: Option<&str>,
    ) -> ClassBuilder {
        let mut pool = ConstantPoolBuilder::new();
        let this_class = pool.class(name);
        let super_class = super_name.map_or(0, |s| pool.class(s));
        ClassBuilder {
            pool,
            minor_version: 0,
            major_version,
            access_flags,
            this_class,
            super_class,
            interfaces: Vec::new(),
            fields: Vec::new(),
            methods: Vec::new(),
            attributes: Vec::new(),
            limits: Vec::new(),
        }
    }

    pub fn with_pool(pool: ConstantPoolBuilder) -> ClassBuilder {
        ClassBuilder {
            pool,
            minor_version: 0,
            major_version: 0,
            access_flags: 0,
            this_class: 0,
            super_class: 0,
            interfaces: Vec::new(),
            fields: Vec::new(),
            methods: Vec::new(),
            attributes: Vec::new(),
            limits: Vec::new(),
        }
    }

    #[inline]
    pub fn add_interface(&mut self, name: &str) {
        let i = self.pool.class(name);
        self.interfaces.push(i);
    }

    #[inline]
    pub fn add_field(
        &mut self,
        access_flags: u16,
        name: &str,
        descriptor: &str,
    ) -> &mut FieldBuilder {
        let name = self.pool.utf8(name);
        let descriptor = self.pool.descriptor(descriptor);
        self.fields.push(FieldBuilder {
            access_flags,
            name,
            descriptor,
            attributes: Vec::new(),
        });
        self.fields.last_mut().unwrap_or_else(|| unreachable!())
    }

    #[inline]
    pub fn add_method(
        &mut self,
        access_flags: u16,
        name: &str,
        descriptor: &str,
    ) -> &mut MethodBuilder {
        let name = self.pool.utf8(name);
        let descriptor = self.pool.descriptor(descriptor);
        self.methods.push(MethodBuilder {
            access_flags,
            name,
            descriptor,
            attributes: Vec::new(),
        });
        self.methods.last_mut().unwrap_or_else(|| unreachable!())
    }

    pub fn to_bytes(&mut self) -> Result<Vec<u8>, WriteError> {
        let mut body = Rec::new(4096, None);
        let mut scratch = CodeScratch::default();
        let bootstrap_at = self.bootstrap_insert();
        self.put_members(&mut body, &mut scratch)?;
        put_class_attributes(
            &mut body,
            &self.attributes,
            bootstrap_at,
            &mut self.pool,
            &mut scratch,
        )?;
        self.check_pool()?;
        let mut out = Vec::with_capacity(10 + self.pool.encoded_len() + body.len());
        self.put_header(&mut out);
        self.pool.write_to(&mut out);
        out.extend_from_slice(&body);
        Ok(out)
    }

    pub fn begin_javac_order(&mut self, generated: u16) -> Result<JavacOrderWriter, WriteError> {
        let order = JavacOrder::new(&self.pool, generated);
        let mut body = Rec::new(4096, Some(order));
        let mut scratch = CodeScratch::default();
        let bootstrap_at = self.bootstrap_insert();
        self.put_members(&mut body, &mut scratch)?;
        let count = self.attributes.len() + usize::from(bootstrap_at.is_some());
        let count_at = body.len();
        put_class_attributes(
            &mut body,
            &self.attributes,
            bootstrap_at,
            &mut self.pool,
            &mut scratch,
        )?;
        Ok(JavacOrderWriter {
            body,
            count_at,
            count,
        })
    }

    pub fn finish_javac_order(
        &mut self,
        mut w: JavacOrderWriter,
        extra: &[Attr],
    ) -> Result<Vec<u8>, WriteError> {
        let mut scratch = CodeScratch::default();
        for a in extra {
            put_attribute(&mut w.body, a, &mut self.pool, None, &mut scratch)?;
        }
        let count = w.count + extra.len();
        let count = u16::try_from(count).map_err(|_| WriteError::TooMany("attributes"))?;
        w.body[w.count_at..w.count_at + 2].copy_from_slice(&count.to_be_bytes());
        self.check_pool()?;
        let (body, order) = w.body.into_parts();
        let Some(order) = order else {
            return Err(WriteError::Internal("javac pool order"));
        };
        if order.overflowed() {
            return Err(WriteError::PoolOverflow);
        }
        let mut out = Vec::with_capacity(10 + order.encoded_pool_len() + body.len());
        self.put_header(&mut out);
        order.write_pool(&self.pool, &mut out);
        out.extend_from_slice(&body);
        Ok(out)
    }

    #[inline]
    fn bootstrap_insert(&self) -> Option<usize> {
        let needs_bootstrap = !self.pool.bootstrap_methods().is_empty()
            && !self
                .attributes
                .iter()
                .any(|a| matches!(a, Attr::BootstrapMethods));
        needs_bootstrap.then(|| {
            self.attributes
                .iter()
                .position(|a| matches!(a, Attr::InnerClasses(_)))
                .unwrap_or(self.attributes.len())
        })
    }

    #[inline]
    fn check_pool(&self) -> Result<(), WriteError> {
        if self.pool.has_too_long_utf8() {
            return Err(WriteError::ConstantTooLong);
        }
        if self.pool.overflowed() {
            return Err(WriteError::PoolOverflow);
        }
        Ok(())
    }

    #[inline]
    fn put_header(&self, out: &mut Vec<u8>) {
        out.u4(0xCAFE_BABE);
        out.u2(self.minor_version);
        out.u2(self.major_version);
    }

    fn put_members(&mut self, body: &mut Rec, scratch: &mut CodeScratch) -> Result<(), WriteError> {
        let pool = &mut self.pool;
        body.u2(self.access_flags);
        body.cp(pool, self.this_class, RefKind::Plain);
        body.cp(pool, self.super_class, RefKind::Plain);
        put_u2_list(body, pool, &self.interfaces, "interfaces", RefKind::Plain)?;
        body.touch(pool, 0, RefKind::Marker);
        body.u2(self.fields.len() as u16);
        for f in &self.fields {
            body.u2(f.access_flags);
            body.cp(pool, f.name, RefKind::Plain);
            body.cp(pool, f.descriptor, RefKind::Descriptor);
            put_attributes(body, &f.attributes, pool, None, scratch)?;
        }
        body.u2(self.methods.len() as u16);
        let mut desc_buf = Vec::new();
        for (index, m) in self.methods.iter().enumerate() {
            body.u2(m.access_flags);
            body.cp(pool, m.name, RefKind::Plain);
            body.cp(pool, m.descriptor, RefKind::Descriptor);
            let is_init = pool.utf8_at(m.name) == Some(b"<init>");
            desc_buf.clear();
            if let Some(d) = pool.utf8_at(m.descriptor) {
                desc_buf.extend_from_slice(d);
            }
            let ctx = MethodContext {
                this_class: self.this_class,
                access_flags: m.access_flags,
                is_init,
                descriptor: std::borrow::Cow::Borrowed(&desc_buf),
            };
            match put_attributes(body, &m.attributes, pool, Some(&ctx), scratch) {
                Err(
                    error @ (WriteError::CodeTooLarge
                    | WriteError::TooMany("local slots" | "stack slots")),
                ) => self.limits.push((index, error)),
                Err(WriteError::BadConstant(_)) if pool.overflowed() => {
                    return Err(WriteError::PoolOverflow);
                }
                other => other?,
            }
        }
        match self.limits.first() {
            Some((_, error)) => Err(*error),
            None if self.fields.len() > 0xFFFF => Err(WriteError::TooMany("fields")),
            None if self.methods.len() > 0xFFFF => Err(WriteError::TooMany("methods")),
            None => Ok(()),
        }
    }
}

#[inline]
pub(crate) fn put_attributes(
    out: &mut Rec,
    attrs: &[Attr],
    pool: &mut ConstantPoolBuilder,
    ctx: Option<&MethodContext>,
    scratch: &mut CodeScratch,
) -> Result<(), WriteError> {
    out.len_u2(attrs.len(), "attributes")?;
    for a in attrs {
        put_attribute(out, a, pool, ctx, scratch)?;
    }
    Ok(())
}

fn put_class_attributes(
    out: &mut Rec,
    attrs: &[Attr],
    bootstrap_at: Option<usize>,
    pool: &mut ConstantPoolBuilder,
    scratch: &mut CodeScratch,
) -> Result<(), WriteError> {
    out.len_u2(
        attrs.len() + usize::from(bootstrap_at.is_some()),
        "attributes",
    )?;
    for (i, a) in attrs.iter().enumerate() {
        if bootstrap_at == Some(i) {
            put_attribute(out, &Attr::BootstrapMethods, pool, None, scratch)?;
        }
        put_attribute(out, a, pool, None, scratch)?;
    }
    if bootstrap_at == Some(attrs.len()) {
        put_attribute(out, &Attr::BootstrapMethods, pool, None, scratch)?;
    }
    Ok(())
}

fn put_attribute(
    out: &mut Rec,
    attr: &Attr,
    pool: &mut ConstantPoolBuilder,
    ctx: Option<&MethodContext>,
    scratch: &mut CodeScratch,
) -> Result<(), WriteError> {
    let name = match attr {
        Attr::Raw { name, .. } => *name,
        _ => pool.utf8_static(attr.name()),
    };
    out.cp(pool, name, RefKind::Plain);
    let at = out.len();
    out.u4(0);
    let raw = |p: &u32| Ok(*p);
    match attr {
        Attr::Signature(i) => out.cp(pool, *i, RefKind::Descriptor),
        Attr::ConstantValue(i)
        | Attr::SourceFile(i)
        | Attr::ModuleMainClass(i)
        | Attr::NestHost(i) => out.cp(pool, *i, RefKind::Plain),
        Attr::Code(code) => {
            let ctx = ctx.ok_or(WriteError::MisplacedAttribute("Code"))?;
            code.encode(pool, ctx, out, scratch)?;
        }
        Attr::Exceptions(v)
        | Attr::ModulePackages(v)
        | Attr::NestMembers(v)
        | Attr::PermittedSubclasses(v) => put_u2_list(out, pool, v, attr.name(), RefKind::Plain)?,
        Attr::LoadableDescriptors(v) => {
            put_u2_list(out, pool, v, attr.name(), RefKind::Descriptor)?
        }
        Attr::InnerClasses(v) => {
            out.len_u2(v.len(), "inner classes")?;
            for c in v {
                out.cp(pool, c.inner_class, RefKind::Plain);
                out.cp(pool, c.outer_class, RefKind::Plain);
                out.cp(pool, c.inner_name, RefKind::Plain);
                out.u2(c.access_flags);
            }
        }
        Attr::EnclosingMethod { class, method } => {
            out.cp(pool, *class, RefKind::Plain);
            out.cp(pool, *method, RefKind::Plain);
        }
        Attr::Synthetic | Attr::Deprecated => {}
        Attr::SourceDebugExtension(d) => out.extend_from_slice(d),
        Attr::RuntimeVisibleAnnotations(v) | Attr::RuntimeInvisibleAnnotations(v) => {
            put_annotations(out, pool, v)?
        }
        Attr::RuntimeVisibleParameterAnnotations(v)
        | Attr::RuntimeInvisibleParameterAnnotations(v) => {
            out.len_u1(v.len(), "parameter annotations")?;
            for p in v {
                put_annotations(out, pool, p)?;
            }
        }
        Attr::RuntimeVisibleTypeAnnotations(v) | Attr::RuntimeInvisibleTypeAnnotations(v) => {
            put_type_annotations(out, pool, v, &raw, &|_, _| Ok(None))?
        }
        Attr::AnnotationDefault(v) => put_element_value(out, pool, v)?,
        Attr::BootstrapMethods => {
            let bsm = pool.bootstrap_methods();
            for (_, args) in bsm.iter().filter(|_| pool.bootstrap_arguments_first) {
                for &a in args {
                    out.touch(pool, a, RefKind::Plain);
                }
            }
            out.len_u2(bsm.len(), "bootstrap methods")?;
            for (mh, args) in bsm {
                out.cp(pool, *mh, RefKind::Plain);
                put_u2_list(out, pool, args, "bootstrap arguments", RefKind::Plain)?;
            }
        }
        Attr::MethodParameters(v) => {
            out.len_u1(v.len(), "method parameters")?;
            for p in v {
                out.cp(pool, p.name, RefKind::Plain);
                out.u2(p.access_flags);
            }
        }
        Attr::Module(m) => put_module(out, pool, m)?,
        Attr::Record(components) => {
            out.len_u2(components.len(), "record components")?;
            for c in components {
                out.cp(pool, c.name, RefKind::Plain);
                out.cp(pool, c.descriptor, RefKind::Descriptor);
                put_attributes(out, &c.attributes, pool, None, scratch)?;
            }
        }
        Attr::Raw { data, .. } => out.extend_from_slice(data),
    }
    let len = out.len() - at - 4;
    let len = u32::try_from(len).map_err(|_| WriteError::TooMany("attribute bytes"))?;
    out[at..at + 4].copy_from_slice(&len.to_be_bytes());
    Ok(())
}
