use crate::write::WriteError;
use crate::write::code::{CodeBuilder, MethodContext};
use crate::write::model::{
    Attr, Put, put_annotations, put_element_value, put_module, put_type_annotations, put_u2_list,
};
use crate::write::pool::ConstantPoolBuilder;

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
    pub fn set_code(&mut self, code: CodeBuilder) {
        for a in &mut self.attributes {
            if let Attr::Code(c) = a {
                **c = code;
                return;
            }
        }
        self.attributes.insert(0, Attr::Code(Box::new(code)));
    }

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
        }
    }

    pub fn add_interface(&mut self, name: &str) {
        let i = self.pool.class(name);
        self.interfaces.push(i);
    }

    pub fn add_field(
        &mut self,
        access_flags: u16,
        name: &str,
        descriptor: &str,
    ) -> &mut FieldBuilder {
        let name = self.pool.utf8(name);
        let descriptor = self.pool.utf8(descriptor);
        self.fields.push(FieldBuilder {
            access_flags,
            name,
            descriptor,
            attributes: Vec::new(),
        });
        self.fields.last_mut().unwrap_or_else(|| unreachable!())
    }

    pub fn add_method(
        &mut self,
        access_flags: u16,
        name: &str,
        descriptor: &str,
    ) -> &mut MethodBuilder {
        let name = self.pool.utf8(name);
        let descriptor = self.pool.utf8(descriptor);
        self.methods.push(MethodBuilder {
            access_flags,
            name,
            descriptor,
            attributes: Vec::new(),
        });
        self.methods.last_mut().unwrap_or_else(|| unreachable!())
    }

    pub fn to_bytes(&mut self) -> Result<Vec<u8>, WriteError> {
        let mut body = Vec::with_capacity(4096);
        let pool = &mut self.pool;
        body.u2(self.access_flags);
        body.u2(self.this_class);
        body.u2(self.super_class);
        put_u2_list(&mut body, &self.interfaces, "interfaces")?;
        body.len_u2(self.fields.len(), "fields")?;
        for f in &self.fields {
            body.u2(f.access_flags);
            body.u2(f.name);
            body.u2(f.descriptor);
            put_attributes(&mut body, &f.attributes, pool, None)?;
        }
        body.len_u2(self.methods.len(), "methods")?;
        let mut desc_buf = Vec::new();
        for m in &self.methods {
            body.u2(m.access_flags);
            body.u2(m.name);
            body.u2(m.descriptor);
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
            put_attributes(&mut body, &m.attributes, pool, Some(&ctx))?;
        }
        let needs_bootstrap = !pool.bootstrap_methods().is_empty()
            && !self
                .attributes
                .iter()
                .any(|a| matches!(a, Attr::BootstrapMethods));
        if needs_bootstrap {
            let mut attrs = self.attributes.clone();
            let at = attrs
                .iter()
                .position(|a| matches!(a, Attr::InnerClasses(_)))
                .unwrap_or(attrs.len());
            attrs.insert(at, Attr::BootstrapMethods);
            put_attributes(&mut body, &attrs, pool, None)?;
        } else {
            put_attributes(&mut body, &self.attributes, pool, None)?;
        }
        if pool.has_too_long_utf8() {
            return Err(WriteError::ConstantTooLong);
        }
        if pool.overflowed() {
            return Err(WriteError::PoolOverflow);
        }
        let mut out = Vec::with_capacity(body.len() + 64 * pool.len() + 10);
        out.u4(0xCAFE_BABE);
        out.u2(self.minor_version);
        out.u2(self.major_version);
        pool.write_to(&mut out);
        out.extend_from_slice(&body);
        Ok(out)
    }
}

pub(crate) fn put_attributes(
    out: &mut Vec<u8>,
    attrs: &[Attr],
    pool: &mut ConstantPoolBuilder,
    ctx: Option<&MethodContext>,
) -> Result<(), WriteError> {
    out.len_u2(attrs.len(), "attributes")?;
    for a in attrs {
        put_attribute(out, a, pool, ctx)?;
    }
    Ok(())
}

fn put_attribute(
    out: &mut Vec<u8>,
    attr: &Attr,
    pool: &mut ConstantPoolBuilder,
    ctx: Option<&MethodContext>,
) -> Result<(), WriteError> {
    let name = match attr {
        Attr::Raw { name, .. } => *name,
        _ => pool.utf8_static(attr.name()),
    };
    out.u2(name);
    let at = out.len();
    out.u4(0);
    let raw = |p: &u32| Ok(*p);
    match attr {
        Attr::ConstantValue(i)
        | Attr::Signature(i)
        | Attr::SourceFile(i)
        | Attr::ModuleMainClass(i)
        | Attr::NestHost(i) => out.u2(*i),
        Attr::Code(code) => {
            let ctx = ctx.ok_or(WriteError::MisplacedAttribute("Code"))?;
            code.encode(pool, ctx, out)?;
        }
        Attr::Exceptions(v)
        | Attr::ModulePackages(v)
        | Attr::NestMembers(v)
        | Attr::PermittedSubclasses(v)
        | Attr::LoadableDescriptors(v) => put_u2_list(out, v, attr.name())?,
        Attr::InnerClasses(v) => {
            out.len_u2(v.len(), "inner classes")?;
            for c in v {
                out.u2(c.inner_class);
                out.u2(c.outer_class);
                out.u2(c.inner_name);
                out.u2(c.access_flags);
            }
        }
        Attr::EnclosingMethod { class, method } => {
            out.u2(*class);
            out.u2(*method);
        }
        Attr::Synthetic | Attr::Deprecated => {}
        Attr::SourceDebugExtension(d) => out.extend_from_slice(d),
        Attr::RuntimeVisibleAnnotations(v) | Attr::RuntimeInvisibleAnnotations(v) => {
            put_annotations(out, v)?
        }
        Attr::RuntimeVisibleParameterAnnotations(v)
        | Attr::RuntimeInvisibleParameterAnnotations(v) => {
            out.len_u1(v.len(), "parameter annotations")?;
            for p in v {
                put_annotations(out, p)?;
            }
        }
        Attr::RuntimeVisibleTypeAnnotations(v) | Attr::RuntimeInvisibleTypeAnnotations(v) => {
            put_type_annotations(out, v, &raw, &|_, _| Ok(None))?
        }
        Attr::AnnotationDefault(v) => put_element_value(out, v)?,
        Attr::BootstrapMethods => {
            let bsm = pool.bootstrap_methods();
            out.len_u2(bsm.len(), "bootstrap methods")?;
            for (mh, args) in bsm {
                out.u2(*mh);
                put_u2_list(out, args, "bootstrap arguments")?;
            }
        }
        Attr::MethodParameters(v) => {
            out.len_u1(v.len(), "method parameters")?;
            for p in v {
                out.u2(p.name);
                out.u2(p.access_flags);
            }
        }
        Attr::Module(m) => put_module(out, m)?,
        Attr::Record(components) => {
            out.len_u2(components.len(), "record components")?;
            for c in components {
                out.u2(c.name);
                out.u2(c.descriptor);
                put_attributes(out, &c.attributes, pool, None)?;
            }
        }
        Attr::Raw { data, .. } => out.extend_from_slice(data),
    }
    let len = out.len() - at - 4;
    let len = u32::try_from(len).map_err(|_| WriteError::TooMany("attribute bytes"))?;
    out[at..at + 4].copy_from_slice(&len.to_be_bytes());
    Ok(())
}
