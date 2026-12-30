use merapi_model::{ClassId, Flags, Model, ModuleId, PrimitiveType, Type};

pub const PRIMITIVES: [PrimitiveType; 8] = [
    PrimitiveType::Boolean,
    PrimitiveType::Byte,
    PrimitiveType::Char,
    PrimitiveType::Short,
    PrimitiveType::Int,
    PrimitiveType::Long,
    PrimitiveType::Float,
    PrimitiveType::Double,
];

fn prim_index(p: PrimitiveType) -> usize {
    match p {
        PrimitiveType::Boolean => 0,
        PrimitiveType::Byte => 1,
        PrimitiveType::Char => 2,
        PrimitiveType::Short => 3,
        PrimitiveType::Int => 4,
        PrimitiveType::Long => 5,
        PrimitiveType::Float => 6,
        PrimitiveType::Double => 7,
    }
}

const BOX_NAMES: [&str; 8] = [
    "java/lang/Boolean",
    "java/lang/Byte",
    "java/lang/Character",
    "java/lang/Short",
    "java/lang/Integer",
    "java/lang/Long",
    "java/lang/Float",
    "java/lang/Double",
];

pub fn box_name(p: PrimitiveType) -> &'static str {
    BOX_NAMES[prim_index(p)]
}

#[derive(Clone, Debug)]
pub struct Symtab {
    pub object: ClassId,
    pub string: ClassId,
    pub cloneable: ClassId,
    pub serializable: ClassId,
    pub boxes: [ClassId; 8],
    pub throwable: ClassId,
    pub exception: ClassId,
    pub runtime_exception: ClassId,
    pub error: ClassId,
    pub auto_closeable: ClassId,
    pub assertion_error: ClassId,
    pub class: ClassId,
    pub raw: bool,
    pub javac: u32,
    pub ecj: bool,
    pub names: bool,
    pub where_clauses: bool,
}

impl Symtab {
    pub fn new(model: &Model, raw: bool, javac: u32) -> Symtab {
        let class = |name: &str| model.enter_class(ModuleId::UNNAMED, name);
        Symtab {
            object: model.object_class(),
            string: class("java/lang/String"),
            cloneable: class("java/lang/Cloneable"),
            serializable: class("java/io/Serializable"),
            boxes: BOX_NAMES.map(class),
            throwable: class("java/lang/Throwable"),
            exception: class("java/lang/Exception"),
            runtime_exception: class("java/lang/RuntimeException"),
            error: class("java/lang/Error"),
            auto_closeable: class("java/lang/AutoCloseable"),
            assertion_error: class("java/lang/AssertionError"),
            class: class("java/lang/Class"),
            raw,
            javac,
            ecj: false,
            names: false,
            where_clauses: false,
        }
    }

    pub fn throwable_type(&self) -> Type {
        Type::class(self.throwable)
    }

    pub fn object_type(&self) -> Type {
        Type::class(self.object)
    }

    pub fn string_type(&self) -> Type {
        Type::class(self.string)
    }

    pub fn box_class(&self, p: PrimitiveType) -> ClassId {
        self.boxes[prim_index(p)]
    }

    pub fn boxed(&self, p: PrimitiveType) -> Type {
        Type::class(self.box_class(p))
    }

    pub fn unboxed(&self, ty: &Type) -> Option<PrimitiveType> {
        let id = ty.class_id()?;
        self.boxes
            .iter()
            .position(|b| *b == id)
            .map(|i| PRIMITIVES[i])
    }

    pub fn is_string(&self, ty: &Type) -> bool {
        ty.class_id() == Some(self.string)
    }
}

pub fn is_numeric(p: PrimitiveType) -> bool {
    p != PrimitiveType::Boolean
}

pub fn is_integral(p: PrimitiveType) -> bool {
    matches!(
        p,
        PrimitiveType::Byte
            | PrimitiveType::Char
            | PrimitiveType::Short
            | PrimitiveType::Int
            | PrimitiveType::Long
    )
}

pub fn prim_widens(from: PrimitiveType, to: PrimitiveType) -> bool {
    use PrimitiveType::*;
    if from == to {
        return true;
    }
    match from {
        Byte => matches!(to, Short | Int | Long | Float | Double),
        Short => matches!(to, Int | Long | Float | Double),
        Char => matches!(to, Int | Long | Float | Double),
        Int => matches!(to, Long | Float | Double),
        Long => matches!(to, Float | Double),
        Float => matches!(to, Double),
        Double | Boolean => false,
    }
}

pub fn unary_promote(p: PrimitiveType) -> PrimitiveType {
    match p {
        PrimitiveType::Byte | PrimitiveType::Short | PrimitiveType::Char => PrimitiveType::Int,
        other => other,
    }
}

pub fn binary_promote(a: PrimitiveType, b: PrimitiveType) -> PrimitiveType {
    use PrimitiveType::*;
    if a == Double || b == Double {
        Double
    } else if a == Float || b == Float {
        Float
    } else if a == Long || b == Long {
        Long
    } else {
        Int
    }
}

pub fn fits(p: PrimitiveType, value: i32) -> bool {
    match p {
        PrimitiveType::Byte => i8::try_from(value).is_ok(),
        PrimitiveType::Short => i16::try_from(value).is_ok(),
        PrimitiveType::Char => u16::try_from(value).is_ok(),
        PrimitiveType::Int => true,
        _ => false,
    }
}

thread_local! {
    static CAPTURES: std::cell::RefCell<Vec<std::sync::Arc<merapi_model::types::CapturedType>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

thread_local! {
    static TVAR_NAMES: std::cell::RefCell<Vec<(merapi_model::TypeVarId, String)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

struct RestoreNames(Vec<(merapi_model::TypeVarId, String)>);

impl Drop for RestoreNames {
    fn drop(&mut self) {
        let saved = std::mem::take(&mut self.0);
        TVAR_NAMES.with(|t| *t.borrow_mut() = saved);
    }
}

impl Types<'_> {
    pub fn collect_type_vars(&self, t: &Type, out: &mut Vec<merapi_model::TypeVarId>) {
        self.collect_vars(t, out, &mut Vec::new());
    }

    fn collect_vars(&self, t: &Type, out: &mut Vec<merapi_model::TypeVarId>, caps: &mut Vec<u64>) {
        match t {
            Type::TypeVar(v) => {
                if out.contains(v) {
                    return;
                }
                out.push(*v);
                let Some(info) = self.model.type_var_info(*v) else {
                    return;
                };
                if let merapi_model::TypeVarOwner::Method(m) = info.owner
                    && let Some(method) = self.model.method(m)
                {
                    for p in method.type_params.iter() {
                        self.collect_vars(&Type::TypeVar(*p), out, caps);
                    }
                    for p in method.params.iter() {
                        self.collect_vars(p, out, caps);
                    }
                    self.collect_vars(&method.ret, out, caps);
                }
                let bounds: Vec<Type> = info.bounds().cloned().collect();
                for b in &bounds {
                    self.collect_vars(b, out, caps);
                }
            }
            Type::Class(c) => {
                if let Ok(info) = self.model.complete(c.class)
                    && matches!(info.nesting, merapi_model::Nesting::Anonymous { .. })
                    && let Some(sup) = info.interfaces.first().or(info.superclass.as_ref())
                {
                    self.collect_vars(sup, out, caps);
                }
                for a in c.args.iter() {
                    self.collect_vars(a, out, caps);
                }
                if let Some(o) = &c.outer {
                    self.collect_vars(o, out, caps);
                }
            }
            Type::Captured(c) => {
                if caps.contains(&c.id()) {
                    return;
                }
                caps.push(c.id());
                self.collect_vars(
                    &Type::Wildcard(std::sync::Arc::new(c.wildcard.clone())),
                    out,
                    caps,
                );
                self.collect_vars(&c.lower, out, caps);
                self.collect_vars(c.upper(), out, caps);
            }
            Type::Array(c) => self.collect_vars(c, out, caps),
            Type::Wildcard(w) => match &**w {
                merapi_model::Wildcard::Extends(b) | merapi_model::Wildcard::Super(b) => {
                    self.collect_vars(b, out, caps)
                }
                merapi_model::Wildcard::Unbounded => {}
            },
            Type::Intersection(i) => {
                for c in i.components.iter() {
                    self.collect_vars(c, out, caps);
                }
            }
            _ => {}
        }
    }

    pub fn with_distinct_type_vars<R>(&self, tys: &[Type], f: impl FnOnce() -> R) -> R {
        if self.syms.ecj {
            return f();
        }
        let mut vars = Vec::new();
        for t in tys {
            self.collect_type_vars(t, &mut vars);
        }
        let base: Vec<String> = vars
            .iter()
            .map(|v| Type::TypeVar(*v).display(self.model))
            .collect();
        let mut names = Vec::new();
        for (i, v) in vars.iter().enumerate() {
            if base.iter().filter(|b| **b == base[i]).count() > 1 {
                let n = base[..=i].iter().filter(|b| **b == base[i]).count();
                names.push((*v, format!("{}#{n}", base[i])));
            }
        }
        let saved = TVAR_NAMES.with(|t| std::mem::replace(&mut *t.borrow_mut(), names));
        let _restore = RestoreNames(saved);
        f()
    }
}

fn renamed(v: merapi_model::TypeVarId) -> Option<String> {
    TVAR_NAMES.with(|t| {
        t.borrow()
            .iter()
            .find(|(id, _)| *id == v)
            .map(|(_, n)| n.clone())
    })
}

pub fn clear_captures() {
    CAPTURES.with(|c| c.borrow_mut().clear());
}

impl Types<'_> {
    pub fn take_capture_where(&self) -> String {
        let count = || CAPTURES.with(|c| c.borrow().len());
        if !self.syms.where_clauses || count() == 0 {
            CAPTURES.with(|c| c.borrow_mut().clear());
            return String::new();
        }
        let mut lines = Vec::new();
        let mut i = 0;
        while i < count() {
            let c = CAPTURES.with(|caps| caps.borrow()[i].clone());
            let upper = self.display(c.upper());
            let wild = self.display(&Type::Wildcard(std::sync::Arc::new(c.wildcard.clone())));
            let lower = if matches!(c.lower, Type::Null | Type::Error) {
                String::new()
            } else {
                format!(" super: {}", self.display(&c.lower))
            };
            lines.push(format!(
                "\n    CAP#{} extends {upper}{lower} from capture of {wild}",
                i + 1
            ));
            i += 1;
        }
        let names: Vec<String> = (1..=lines.len()).map(|i| format!("CAP#{i}")).collect();
        let mut out = if names.len() == 1 {
            format!("\n  where {} is a fresh type-variable:", names[0])
        } else {
            format!("\n  where {} are fresh type-variables:", names.join(","))
        };
        for l in lines {
            out.push_str(&l);
        }
        CAPTURES.with(|c| c.borrow_mut().clear());
        out
    }
}

pub struct Types<'a> {
    pub model: &'a Model,
    pub syms: &'a Symtab,
    pub mt: Option<&'a merapi_types::Types<'a>>,
}

impl<'a> Types<'a> {
    pub(crate) fn upper_intersection(&self, site: &Type) -> Option<Type> {
        let mut current = site.clone();
        for _ in 0..64 {
            current = match &current {
                Type::Intersection(_) => return Some(current),
                Type::Captured(c) => c.upper().clone(),
                Type::TypeVar(v) => {
                    let bounds = crate::generics::TypeOps::type_var_bounds(self, *v);
                    match bounds.as_slice() {
                        [single] => single.clone(),
                        [] => return None,
                        _ => {
                            let all_interfaces = bounds
                                .iter()
                                .all(|b| b.class_id().is_some_and(|c| self.is_interface(c)));
                            return Some(Type::intersection(bounds, all_interfaces));
                        }
                    }
                }
                _ => return None,
            };
        }
        None
    }

    pub fn common_super_class(&self, a: &Type, b: &Type) -> Type {
        match self.mt {
            Some(mt) => mt.common_super_class(a, b),
            None => self.syms.object_type(),
        }
    }

    pub fn new(model: &'a Model, syms: &'a Symtab) -> Types<'a> {
        Types {
            model,
            syms,
            mt: None,
        }
    }

    pub fn with(
        model: &'a Model,
        syms: &'a Symtab,
        mt: Option<&'a merapi_types::Types<'a>>,
    ) -> Types<'a> {
        Types { model, syms, mt }
    }

    pub fn is_interface(&self, class: ClassId) -> bool {
        self.model
            .complete(class)
            .is_ok_and(|info| info.flags.contains(Flags::INTERFACE))
    }

    pub fn is_final(&self, class: ClassId) -> bool {
        self.model
            .complete(class)
            .is_ok_and(|info| info.flags.contains(Flags::FINAL))
    }

    pub fn erasure(&self, ty: &Type) -> Type {
        ty.erasure(self.model)
    }

    pub fn is_subclass(&self, class: ClassId, base: ClassId) -> bool {
        class == base
            || base == self.syms.object
            || self.model.is_subclass(class, base).unwrap_or(false)
    }

    pub fn is_subtype(&self, s: &Type, t: &Type) -> bool {
        crate::generics::TypeOps::is_subtype(self, s, t)
    }

    pub fn is_castable_conv(&self, s: &Type, t: &Type) -> crate::generics::Conversion {
        crate::generics::TypeOps::is_castable(self, s, t)
    }

    pub fn is_castable(&self, s: &Type, t: &Type) -> bool {
        crate::generics::TypeOps::is_castable(self, s, t) != crate::generics::Conversion::No
    }

    pub fn is_castable_erased(&self, s: &Type, t: &Type) -> bool {
        match (s, t) {
            (Type::Error, _) | (_, Type::Error) => true,
            (Type::Primitive(a), Type::Primitive(b)) => {
                (*a == PrimitiveType::Boolean) == (*b == PrimitiveType::Boolean)
            }
            (Type::Null, t) => t.is_reference(),
            _ if self.is_subtype(s, t) || self.is_subtype(t, s) => true,
            (Type::Class(a), Type::Class(b)) => {
                let ai = self.is_interface(a.class);
                let bi = self.is_interface(b.class);
                match (ai, bi) {
                    (false, false) => false,
                    (true, true) => true,
                    (true, false) => !self.is_final(b.class),
                    (false, true) => !self.is_final(a.class),
                }
            }
            (Type::Array(a), Type::Array(b)) => match (&**a, &**b) {
                (Type::Primitive(x), Type::Primitive(y)) => x == y,
                (x, y) if x.is_reference() && y.is_reference() => self.is_castable_erased(x, y),
                _ => false,
            },
            _ => false,
        }
    }

    pub fn unboxed_type(&self, t: &Type) -> Option<PrimitiveType> {
        match t {
            Type::Class(c) => self
                .syms
                .boxes
                .iter()
                .position(|&b| b == c.class)
                .map(|i| PRIMITIVES[i]),
            _ => None,
        }
    }

    pub fn is_unconditionally_exact(&self, source: &Type, target: &Type) -> bool {
        fn widening(from: PrimitiveType, to: PrimitiveType) -> bool {
            use PrimitiveType::*;
            from == to
                || matches!(
                    (from, to),
                    (Byte, Short | Int | Long | Float | Double)
                        | (Short | Char, Int | Long | Float | Double)
                        | (Int, Long | Float | Double)
                        | (Long, Float | Double)
                        | (Float, Double)
                )
        }
        if source == target {
            return true;
        }
        if let Type::Primitive(tp) = target {
            if let Type::Primitive(sp) = source {
                return widening(*sp, *tp)
                    && !matches!(
                        (sp, tp),
                        (PrimitiveType::Byte, PrimitiveType::Char)
                            | (PrimitiveType::Int, PrimitiveType::Float)
                            | (PrimitiveType::Long, PrimitiveType::Float)
                            | (PrimitiveType::Long, PrimitiveType::Double)
                    );
            }
            return false;
        }
        let boxed_or_erasure = match source {
            Type::Primitive(p) => self.syms.boxed(*p),
            _ => self.erasure(source),
        };
        self.is_subtype(&boxed_or_erasure, target)
    }

    pub fn primitive_castable(&self, expr: &Type, patt: &Type) -> bool {
        match (expr, patt) {
            (Type::Primitive(from), Type::Primitive(to)) => {
                (*from == PrimitiveType::Boolean) == (*to == PrimitiveType::Boolean)
            }
            (Type::Primitive(from), _) => self.is_subtype(&self.syms.boxed(*from), patt),
            (_, Type::Primitive(to)) => {
                let expr = match expr {
                    Type::TypeVar(_) | Type::Captured(_) => self.erasure(expr),
                    _ => expr.clone(),
                };
                self.unboxed_type(&expr).is_some_and(|from| {
                    self.primitive_pattern_castable(&self.syms.boxed(from), patt)
                }) || self.is_subtype(&self.syms.boxed(*to), &expr)
            }
            _ => false,
        }
    }

    pub fn primitive_pattern_castable(&self, expr: &Type, patt: &Type) -> bool {
        fn widening(from: PrimitiveType, to: PrimitiveType) -> bool {
            use PrimitiveType::*;
            from == to
                || matches!(
                    (from, to),
                    (Byte, Short | Int | Long | Float | Double)
                        | (Short | Char, Int | Long | Float | Double)
                        | (Int, Long | Float | Double)
                        | (Long, Float | Double)
                        | (Float, Double)
                )
        }
        match (expr, patt) {
            (Type::Primitive(sp), Type::Primitive(tp)) => {
                (*sp == PrimitiveType::Boolean) == (*tp == PrimitiveType::Boolean)
            }
            (Type::Primitive(sp), _) => self.is_castable(&self.syms.boxed(*sp), patt),
            (_, Type::Primitive(tp)) => match self.unboxed_type(expr) {
                Some(u) => widening(u, *tp),
                None => self.is_castable(expr, &self.syms.boxed(*tp)),
            },
            _ => true,
        }
    }

    pub fn simple_name(&self, class: ClassId) -> String {
        if let merapi_model::ClassSource::Source(c) = self.model.source(class)
            && let Some(name) = c.simple_name()
        {
            return name.to_string();
        }
        let name = self.model.class_name(class).as_str();
        let simple = name.rsplit('/').next().unwrap_or(name);
        let last = simple.rsplit('$').next().unwrap_or(simple);
        let local = last.trim_start_matches(|c: char| c.is_ascii_digit());
        if local.is_empty() {
            last.to_string()
        } else {
            local.to_string()
        }
    }

    pub fn display(&self, ty: &Type) -> String {
        let mut out = String::new();
        self.write_display(ty, &mut out);
        out
    }

    fn write_display(&self, ty: &Type, out: &mut String) {
        match ty {
            Type::Primitive(p) => out.push_str(p.keyword()),
            Type::Void => out.push_str("void"),
            Type::Null if self.syms.raw => out.push_str("compiler.misc.type.null"),
            Type::Null if self.syms.ecj => out.push_str("null"),
            Type::Null => out.push_str("<null>"),
            Type::Error => out.push_str("<any>"),
            Type::Class(c) => {
                match &c.outer {
                    Some(o) => {
                        if self.syms.names && !c.args.is_empty() {
                            merapi_diag::names::open_hidden(out);
                            for a in c.args.iter() {
                                merapi_diag::names::mark_part(out);
                                self.write_display(a, out);
                            }
                            merapi_diag::names::close_group(out);
                        }
                        self.write_display(o, out);
                        out.push('.');
                        let simple = self.simple_name(c.class);
                        if self.syms.names {
                            merapi_diag::names::mark_class(
                                out,
                                c.class.index(),
                                merapi_diag::names::Form::Usage,
                            );
                        }
                        out.push_str(&simple);
                    }
                    None if self.syms.raw
                        && (!self.syms.names
                            || self.model.complete(c.class).is_ok_and(|i| {
                                matches!(i.nesting, merapi_model::Nesting::Anonymous { .. })
                            })) =>
                    {
                        out.push_str(&self.raw_type_class_name(c.class))
                    }
                    None => out.push_str(&self.type_class_display(c.class)),
                }
                if !c.args.is_empty() {
                    out.push('<');
                    for (i, a) in c.args.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        self.write_display(a, out);
                    }
                    out.push('>');
                }
            }
            Type::Array(component) => {
                self.write_display(component, out);
                out.push_str("[]");
            }
            Type::Wildcard(w) => match &**w {
                merapi_model::Wildcard::Unbounded => out.push('?'),
                merapi_model::Wildcard::Extends(b)
                    if self.syms.ecj && b.class_id() == Some(self.syms.object) =>
                {
                    out.push('?')
                }
                merapi_model::Wildcard::Extends(b) => {
                    out.push_str("? extends ");
                    self.write_display(b, out);
                }
                merapi_model::Wildcard::Super(b) => {
                    out.push_str("? super ");
                    self.write_display(b, out);
                }
            },
            Type::Captured(c) if c.is_fresh() => out.push_str(&ty.display(self.model)),
            Type::Captured(c) => {
                let (n, seen) = CAPTURES.with(|caps| {
                    let mut caps = caps.borrow_mut();
                    match caps.iter().position(|x| x.id() == c.id()) {
                        Some(i) => (i + 1, true),
                        None => {
                            caps.push(c.clone());
                            (caps.len(), false)
                        }
                    }
                });
                if self.syms.raw && !(self.syms.names && self.syms.where_clauses) {
                    out.push_str(&format!("compiler.misc.type.captureof: {n}, "));
                    self.write_display(
                        &Type::Wildcard(std::sync::Arc::new(c.wildcard.clone())),
                        out,
                    );
                } else if self.syms.raw {
                    merapi_diag::names::open_capture(out, n);
                    if !seen {
                        let wildcard = Type::Wildcard(std::sync::Arc::new(c.wildcard.clone()));
                        let parts = [wildcard, c.lower.clone(), c.upper().clone()];
                        for part in &parts {
                            merapi_diag::names::mark_part(out);
                            self.write_display(part, out);
                        }
                    }
                    merapi_diag::names::close_group(out);
                } else if self.syms.where_clauses {
                    out.push_str(&format!("CAP#{n}"));
                    if !seen {
                        let wildcard = Type::Wildcard(std::sync::Arc::new(c.wildcard.clone()));
                        let parts = [wildcard, c.lower.clone(), c.upper().clone()];
                        out.push_str(&self.hidden(&parts));
                    }
                } else {
                    let wildcard = Type::Wildcard(std::sync::Arc::new(c.wildcard.clone()));
                    out.push_str(&format!("capture#{n} of "));
                    self.write_display(&wildcard, out);
                }
            }
            Type::Intersection(i) if self.syms.names => {
                merapi_diag::names::open_intersection(out);
                for c in i.components.iter() {
                    merapi_diag::names::mark_part(out);
                    self.write_display(c, out);
                }
                merapi_diag::names::close_group(out);
            }
            Type::TypeVar(v) if self.syms.names => {
                merapi_diag::names::mark_type_var(out, v.class.index(), v.index)
            }
            Type::Intersection(i) => {
                for (n, c) in i.components.iter().enumerate() {
                    if n > 0 {
                        out.push_str(if self.syms.ecj { " & " } else { "&" });
                    }
                    self.write_display(c, out);
                }
            }
            Type::TypeVar(v) => match renamed(*v).filter(|_| !self.syms.raw) {
                Some(name) => out.push_str(&name),
                None => out.push_str(&ty.display(self.model)),
            },
            _ => out.push_str(&ty.display(self.model)),
        }
    }

    pub(crate) fn display_full(&self, ty: &Type) -> String {
        let mut out = String::new();
        self.write_display_full(ty, &mut out);
        out
    }

    fn write_display_full(&self, ty: &Type, out: &mut String) {
        match ty {
            Type::Class(c) => {
                match &c.outer {
                    Some(o) => {
                        self.write_display_full(o, out);
                        out.push('.');
                        out.push_str(&self.simple_name(c.class));
                    }
                    None => out.push_str(&self.raw_class_name(c.class)),
                }
                if !c.args.is_empty() {
                    out.push('<');
                    for (i, a) in c.args.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        self.write_display_full(a, out);
                    }
                    out.push('>');
                }
            }
            Type::Array(e) => {
                self.write_display_full(e, out);
                out.push_str("[]");
            }
            Type::Wildcard(w) => match &**w {
                merapi_model::Wildcard::Unbounded => out.push('?'),
                merapi_model::Wildcard::Extends(b)
                    if self.syms.ecj && b.class_id() == Some(self.syms.object) =>
                {
                    out.push('?')
                }
                merapi_model::Wildcard::Extends(b) => {
                    out.push_str("? extends ");
                    self.write_display_full(b, out);
                }
                merapi_model::Wildcard::Super(b) => {
                    out.push_str("? super ");
                    self.write_display_full(b, out);
                }
            },
            Type::Intersection(i) => {
                for (n, c) in i.components.iter().enumerate() {
                    if n > 0 {
                        out.push_str(if self.syms.ecj { " & " } else { "&" });
                    }
                    self.write_display_full(c, out);
                }
            }
            _ => self.write_display(ty, out),
        }
    }

    fn declared_type_var(&self, v: merapi_model::TypeVarId) -> Option<(usize, u32)> {
        let info = self.model.type_var_info(v)?;
        let declared: &[merapi_model::TypeVarId] = match info.owner {
            merapi_model::TypeVarOwner::Class(c) => {
                self.model.complete(c).map_or(&[], |i| &i.type_params)
            }
            merapi_model::TypeVarOwner::Method(m) => {
                self.model.method(m).map_or(&[], |i| &i.type_params)
            }
        };
        if declared.contains(&v) {
            return None;
        }
        let same = |d: &&merapi_model::TypeVarId| {
            self.model
                .type_var_info(**d)
                .is_some_and(|i| i.name == info.name)
        };
        let origin = declared.iter().find(same)?;
        Some((origin.class.index(), origin.index))
    }

    pub fn unattributed_type_var(&self, v: merapi_model::TypeVarId) -> String {
        let mut out = String::new();
        if self.syms.names {
            merapi_diag::names::mark_unattributed_type_var(&mut out, v.class.index(), v.index);
        } else {
            out.push_str(&self.display(&Type::TypeVar(v)));
        }
        out
    }

    pub fn hidden(&self, tys: &[Type]) -> String {
        let mut out = String::new();
        if self.syms.names {
            merapi_diag::names::open_hidden(&mut out);
            for t in tys {
                merapi_diag::names::mark_part(&mut out);
                self.write_display(t, &mut out);
            }
            merapi_diag::names::close_group(&mut out);
        }
        out
    }

    pub fn where_clause(&self, tys: &[Type]) -> String {
        if self.syms.ecj || self.syms.raw || !self.syms.where_clauses {
            return String::new();
        }
        if self.syms.names {
            return self.hidden(tys);
        }
        let mut vars = Vec::new();
        for t in tys {
            self.collect_type_vars(t, &mut vars);
        }
        if vars.is_empty() {
            return String::new();
        }
        let model = self.model;
        let names: Vec<String> = vars
            .iter()
            .map(|v| self.display(&Type::TypeVar(*v)))
            .collect();
        let mut out = if vars.len() == 1 {
            format!("\n  where {} is a type-variable:", names[0])
        } else {
            format!("\n  where {} are type-variables:", names.join(","))
        };
        for (v, name) in vars.iter().zip(&names) {
            let Some(info) = model.type_var_info(*v) else {
                continue;
            };
            let bounds: Vec<Type> = info.bounds().cloned().collect();
            let bounds = if bounds.is_empty() {
                "Object".to_string()
            } else {
                self.display_list(&bounds)
            };
            let owner = match info.owner {
                merapi_model::TypeVarOwner::Class(c) => {
                    let shown = self
                        .anonymous_member_symbol(c)
                        .unwrap_or_else(|| self.class_display(c));
                    format!("{} {}", self.symbol_kind_name(c), shown)
                }
                merapi_model::TypeVarOwner::Method(m) => match model.method(m) {
                    Some(mi) => {
                        let tvars: Vec<Type> =
                            mi.type_params.iter().map(|v| Type::TypeVar(*v)).collect();
                        let name = if mi.is_constructor() {
                            self.simple_name(m.class)
                        } else {
                            mi.name.to_string()
                        };
                        let params = method_args(self.display_list(&mi.params), mi.is_varargs());
                        format!(
                            "{} <{}>{}({})",
                            if mi.is_constructor() {
                                "constructor"
                            } else {
                                "method"
                            },
                            self.display_list(&tvars),
                            name,
                            params
                        )
                    }
                    None => String::new(),
                },
            };
            out.push_str(&format!(
                "\n    {name} extends {bounds} declared in {owner}"
            ));
        }
        out
    }

    pub fn display_list(&self, types: &[Type]) -> String {
        types
            .iter()
            .map(|t| self.display(t))
            .collect::<Vec<_>>()
            .join(",")
    }

    pub(crate) fn method_params(
        &self,
        method: Option<merapi_model::MethodId>,
        params: &[Type],
        varargs: bool,
    ) -> String {
        let shown = method_args(self.display_list(params), varargs);
        match method {
            Some(m) if (21..27).contains(&self.syms.javac) => {
                self.annotated_params(m, params, varargs)
            }
            _ => shown,
        }
    }

    fn annotated_params(
        &self,
        m: merapi_model::MethodId,
        params: &[Type],
        varargs: bool,
    ) -> String {
        let shown = method_args(self.display_list(params), varargs);
        if !self.syms.names || self.syms.javac < 21 {
            return shown;
        }
        let mut out = String::new();
        merapi_diag::names::mark_parameters(&mut out, m.class.index(), m.index, &shown);
        out
    }

    pub fn display_list_source(&self, types: &[Type]) -> String {
        types
            .iter()
            .map(|t| self.display_source(t))
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn display_source(&self, ty: &Type) -> String {
        if !self.syms.raw {
            return self.display(ty);
        }
        let mut out = String::new();
        self.write_display_source(ty, &mut out);
        out
    }

    fn write_display_source(&self, ty: &Type, out: &mut String) {
        match ty {
            Type::Class(c) if crate::enter::is_erroneous_class(self.model, c.class) => {
                out.push_str(&self.simple_name(c.class));
                if !c.args.is_empty() {
                    out.push('<');
                    for (i, a) in c.args.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        self.write_display_source(a, out);
                    }
                    out.push('>');
                }
            }
            Type::Class(c) => {
                match &c.outer {
                    Some(o) => {
                        self.write_display_source(o, out);
                        out.push('.');
                        out.push_str(&self.simple_name(c.class));
                    }
                    None => out.push_str(&self.raw_type_class_name(c.class)),
                }
                if !c.args.is_empty() {
                    out.push('<');
                    for (i, a) in c.args.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        self.write_display_source(a, out);
                    }
                    out.push('>');
                }
            }
            Type::Array(e) => {
                self.write_display_source(e, out);
                out.push_str("[]");
            }
            Type::Wildcard(w) => match &**w {
                merapi_model::Wildcard::Unbounded => out.push('?'),
                merapi_model::Wildcard::Extends(b)
                    if self.syms.ecj && b.class_id() == Some(self.syms.object) =>
                {
                    out.push('?')
                }
                merapi_model::Wildcard::Extends(b) => {
                    out.push_str("? extends ");
                    self.write_display_source(b, out);
                }
                merapi_model::Wildcard::Super(b) => {
                    out.push_str("? super ");
                    self.write_display_source(b, out);
                }
            },
            Type::Intersection(i) => {
                for (n, c) in i.components.iter().enumerate() {
                    if n > 0 {
                        out.push_str(if self.syms.ecj { " & " } else { "&" });
                    }
                    self.write_display_source(c, out);
                }
            }
            _ => self.write_display(ty, out),
        }
    }

    pub fn kind_name(&self, class: ClassId) -> &'static str {
        if self
            .model
            .complete(class)
            .is_ok_and(|i| i.flags.contains(Flags::ANNOTATION))
        {
            "@interface"
        } else if self.is_interface(class) {
            "interface"
        } else {
            "class"
        }
    }

    pub fn javac_kind_name(&self, class: ClassId) -> &'static str {
        match self.syms.ecj {
            true => self.kind_name(class),
            false => self.symbol_kind_name(class),
        }
    }

    pub fn symbol_kind_name(&self, class: ClassId) -> &'static str {
        match self.model.complete(class).map(|i| i.flags) {
            Ok(f) if f.contains(Flags::ENUM) => "enum",
            Ok(f) if f.contains(Flags::RECORD) => "record",
            Ok(f) if f.contains(Flags::ANNOTATION) => "class",
            Ok(f) if f.contains(Flags::INTERFACE) => "interface",
            _ => "class",
        }
    }

    pub fn location(&self, class: ClassId) -> String {
        if !self.syms.ecj {
            let Ok(info) = self.model.complete(class) else {
                return format!("{} {}", self.kind_name(class), self.class_display(class));
            };
            match info.nesting {
                merapi_model::Nesting::Anonymous { .. } => return String::new(),
                merapi_model::Nesting::Member { outer } => {
                    if let Some(prefix) = self.anonymous_outer_display(outer) {
                        return format!("{} {prefix}.{}", self.kind_name(class), info.simple_name);
                    }
                }
                _ => {}
            }
        }
        format!("{} {}", self.kind_name(class), self.class_display(class))
    }

    pub fn anonymous_outer_display(&self, outer: ClassId) -> Option<String> {
        let info = self.model.complete(outer).ok()?;
        match info.nesting {
            merapi_model::Nesting::Anonymous { .. } => Some(if self.syms.raw {
                self.raw_type_class_name(outer)
            } else {
                self.type_class_display(outer)
            }),
            merapi_model::Nesting::Member { outer: next } => self
                .anonymous_outer_display(next)
                .map(|p| format!("{p}.{}", info.simple_name)),
            _ => None,
        }
    }

    pub fn type_class_display(&self, class: ClassId) -> String {
        match self.model.complete(class) {
            Ok(info) if matches!(info.nesting, merapi_model::Nesting::Anonymous { .. }) => {
                let sup = info.interfaces.first().or(info.superclass.as_ref());
                format!(
                    "<anonymous {}>",
                    sup.map(|t| self.display(t)).unwrap_or_default()
                )
            }
            _ => self.class_display(class),
        }
    }

    pub fn class_symbol(&self, class: ClassId) -> String {
        if self.syms.raw && !self.syms.names {
            self.raw_class_name(class)
        } else if self.syms.names {
            let mut out = String::new();
            merapi_diag::names::mark_class(
                &mut out,
                class.index(),
                merapi_diag::names::Form::Display,
            );
            out
        } else {
            self.simple_name(class)
        }
    }

    pub fn member_class_name(&self, class: ClassId) -> String {
        if self.syms.raw {
            return self.raw_class_name(class);
        }
        if self.syms.names {
            return self.class_symbol(class);
        }
        let Ok(info) = self.model.complete(class) else {
            return self.simple_name(class);
        };
        if let merapi_model::Nesting::Member { outer } = info.nesting {
            format!("{}.{}", self.member_class_name(outer), info.simple_name)
        } else {
            self.simple_name(class)
        }
    }

    pub fn raw_type_class_name(&self, class: ClassId) -> String {
        match self.model.complete(class) {
            Ok(info) if matches!(info.nesting, merapi_model::Nesting::Anonymous { .. }) => {
                let sup = info.interfaces.first().or(info.superclass.as_ref());
                format!(
                    "compiler.misc.anonymous.class: {}",
                    sup.map(|t| self.display(t)).unwrap_or_default()
                )
            }
            _ => self.raw_class_name(class),
        }
    }

    pub fn raw_class_name(&self, class: ClassId) -> String {
        let Ok(info) = self.model.complete(class) else {
            return self
                .model
                .class_name(class)
                .as_str()
                .replace(['/', '$'], ".");
        };
        match info.nesting {
            merapi_model::Nesting::Anonymous { .. } => format!(
                "compiler.misc.anonymous.class: {}",
                info.name.as_str().replace('/', ".")
            ),
            merapi_model::Nesting::Member { outer } => {
                format!("{}.{}", self.raw_class_name(outer), info.simple_name)
            }
            merapi_model::Nesting::Local { .. } => info.simple_name.to_string(),
            merapi_model::Nesting::TopLevel => info.name.as_str().replace('/', "."),
        }
    }

    pub fn class_display(&self, class: ClassId) -> String {
        if self.syms.raw && !self.syms.names {
            return self.raw_class_name(class);
        }
        if !self.syms.names {
            return self.plain_class_display(class);
        }
        let mut out = String::new();
        merapi_diag::names::mark_class(&mut out, class.index(), merapi_diag::names::Form::Display);
        out
    }

    fn anonymous_member_symbol(&self, class: ClassId) -> Option<String> {
        if self.syms.ecj {
            return None;
        }
        self.anonymous_symbol_chain(class).filter(|s| !s.is_empty())
    }

    fn anonymous_symbol_chain(&self, class: ClassId) -> Option<String> {
        let info = self.model.complete(class).ok()?;
        match info.nesting {
            merapi_model::Nesting::Anonymous { .. } => Some(String::new()),
            merapi_model::Nesting::Member { outer } => self
                .anonymous_symbol_chain(outer)
                .map(|o| format!("{o}.{}", info.simple_name)),
            _ => None,
        }
    }

    fn plain_outer_display(&self, outer: ClassId) -> String {
        if self.syms.ecj
            && let Ok(info) = self.model.complete(outer)
            && matches!(info.nesting, merapi_model::Nesting::Anonymous { .. })
        {
            let base = info
                .interfaces
                .first()
                .or(info.superclass.as_ref())
                .map(|t| self.display(t))
                .unwrap_or_default();
            return format!("new {base}(){{}}");
        }
        self.plain_class_display(outer)
    }

    fn plain_class_display(&self, class: ClassId) -> String {
        let Ok(info) = self.model.complete(class) else {
            let simple = self.simple_name(class);
            return match self.model.source(class) {
                merapi_model::ClassSource::Source(c) if self.syms.ecj => match c.member_of() {
                    Some(outer) => format!("{}.{simple}", self.plain_outer_display(outer)),
                    None => simple,
                },
                _ => simple,
            };
        };
        match info.nesting {
            merapi_model::Nesting::Anonymous { .. } => {
                format!("<anonymous {}>", info.name.as_str().replace('/', "."))
            }
            merapi_model::Nesting::Member { outer }
                if self.syms.ecj || !info.flags.intersects(Flags::STATIC | Flags::INTERFACE) =>
            {
                format!("{}.{}", self.plain_outer_display(outer), info.simple_name)
            }
            _ => info.simple_name.to_string(),
        }
    }
}

pub(crate) fn method_args(mut params: String, varargs: bool) -> String {
    if varargs && params.ends_with("[]") {
        params.truncate(params.len() - 2);
        params.push_str("...");
    }
    params
}

pub(crate) fn mentions_type(t: &Type, target: &Type) -> bool {
    if t == target {
        return true;
    }
    match t {
        Type::Class(c) => {
            c.args.iter().any(|a| mentions_type(a, target))
                || c.outer.as_ref().is_some_and(|o| mentions_type(o, target))
        }
        Type::Array(e) => mentions_type(e, target),
        Type::Wildcard(w) => match &**w {
            merapi_model::Wildcard::Unbounded => false,
            merapi_model::Wildcard::Extends(b) | merapi_model::Wildcard::Super(b) => {
                mentions_type(b, target)
            }
        },
        Type::Intersection(i) => i.components.iter().any(|c| mentions_type(c, target)),
        _ => false,
    }
}

impl merapi_diag::names::Resolve for Types<'_> {
    fn class(&self, id: usize, form: merapi_diag::names::Form) -> (String, String) {
        if id >= self.model.class_count() {
            return (String::new(), String::new());
        }
        let class = ClassId::from_index(id);
        let info = self.model.complete(class).ok();
        if form == merapi_diag::names::Form::Display
            && let Some(info) = &info
            && let merapi_model::Nesting::Member { outer } = info.nesting
            && !info.flags.intersects(Flags::STATIC | Flags::INTERFACE)
        {
            let mut shown = self.class_display(outer);
            shown.push('.');
            merapi_diag::names::mark_class(&mut shown, id, merapi_diag::names::Form::Usage);
            shown.push_str(info.simple_name.as_str());
            return (String::new(), shown);
        }
        let anonymous = info
            .as_ref()
            .is_some_and(|i| matches!(i.nesting, merapi_model::Nesting::Anonymous { .. }));
        let shown = match form {
            merapi_diag::names::Form::Display => self.plain_class_display(class),
            _ => self.simple_name(class),
        };
        let qualified = if anonymous {
            shown.clone()
        } else {
            self.raw_class_name(class)
        };
        (qualified, shown)
    }

    fn type_var(&self, class: usize, index: u32, clause: bool) -> merapi_diag::names::TypeVar {
        if class >= self.model.class_count() {
            return merapi_diag::names::TypeVar {
                name: String::new(),
                clause: None,
                origin: None,
            };
        }
        let v = merapi_model::TypeVarId {
            class: ClassId::from_index(class),
            index,
        };
        let name = Type::TypeVar(v).display(self.model);
        let clause = clause
            .then(|| self.model.type_var_info(v))
            .flatten()
            .map(|info| {
                let mut owner = String::new();
                let mut hidden = String::new();
                match info.owner {
                    merapi_model::TypeVarOwner::Class(c) => {
                        owner.push_str(self.symbol_kind_name(c));
                        owner.push(' ');
                        match self.anonymous_member_symbol(c) {
                            Some(shown) => owner.push_str(&shown),
                            None => owner.push_str(&self.class_display(c)),
                        }
                    }
                    merapi_model::TypeVarOwner::Method(m) => {
                        if let Some(mi) = self.model.method(m) {
                            let tvars: Vec<Type> =
                                mi.type_params.iter().map(|v| Type::TypeVar(*v)).collect();
                            let params = self.annotated_params(m, &mi.params, mi.is_varargs());
                            let (kind, name) = if mi.is_constructor() {
                                ("constructor", self.class_symbol(m.class))
                            } else {
                                ("method", mi.name.to_string())
                            };
                            owner =
                                format!("{kind} <{}>{name}({params})", self.display_list(&tvars));
                            hidden = self.display(&mi.ret);
                        }
                    }
                }
                let bounds: Vec<Type> = info.bounds().cloned().collect();
                let erroneous = bounds.first().is_some_and(|b| match b {
                    Type::Error => true,
                    Type::Class(c) => crate::enter::is_unresolved_class(self.model, c.class),
                    _ => false,
                });
                let bounds = if erroneous {
                    String::new()
                } else if bounds.is_empty() {
                    self.display(&self.syms.object_type())
                } else {
                    self.display_list(&bounds)
                };
                [owner, hidden, bounds]
            });
        merapi_diag::names::TypeVar {
            name,
            clause,
            origin: self.declared_type_var(v),
        }
    }
}

pub struct NameTable {
    model: std::sync::Arc<Model>,
    sources: std::sync::Arc<crate::enter::Sources>,
    headers_done: std::sync::atomic::AtomicBool,
}

impl NameTable {
    pub fn new(
        model: std::sync::Arc<Model>,
        sources: std::sync::Arc<crate::enter::Sources>,
    ) -> NameTable {
        NameTable {
            model,
            sources,
            headers_done: std::sync::atomic::AtomicBool::new(false),
        }
    }
}

impl merapi_diag::names::Resolve for NameTable {
    fn finish_headers(&self) {
        let done = &self.headers_done;
        done.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    fn class(&self, id: usize, form: merapi_diag::names::Form) -> (String, String) {
        Types::new(&self.model, &self.sources.syms).class(id, form)
    }

    fn type_var(&self, class: usize, index: u32, clause: bool) -> merapi_diag::names::TypeVar {
        let types = Types::new(&self.model, &self.sources.syms);
        let mut var = types.type_var(class, index, clause);
        let done = &self.headers_done;
        if done.load(std::sync::atomic::Ordering::Relaxed)
            && let Some([_, _, bounds]) = &mut var.clause
            && let Some(shown) = crate::annotated::bounds(&types, &self.sources, class, index)
        {
            *bounds = shown;
        }
        var
    }

    fn parameters(&self, class: usize, method: u32) -> Option<String> {
        let types = Types::new(&self.model, &self.sources.syms);
        crate::annotated::parameters(&types, &self.sources, class, method)
    }
}

pub(crate) fn has_wildcard(t: &Type) -> bool {
    matches!(t, Type::Class(c) if c.args.iter().any(|a| matches!(a, Type::Wildcard(_))))
}
