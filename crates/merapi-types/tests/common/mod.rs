#![allow(dead_code)]

use std::sync::{Arc, OnceLock};

use merapi_jimage::Platform;
use merapi_model::{
    ClassId, Flags, MethodId, Model, ModelOptions, PrimitiveType, Type, TypeVarId, Wildcard,
};
use merapi_testkit::jdk::{self, Jdk};
use merapi_types::{ArgType, Types};

pub struct Env {
    pub jdk: Jdk,
    pub model: &'static Model,
    pub types: Types<'static>,
}

pub fn jdk_or_skip() -> Option<Jdk> {
    let found = jdk::latest().filter(|j| j.home.join("lib").join("modules").is_file());
    if found.is_none() {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        eprintln!("skipping: no JDK found");
    }
    found
}

pub fn env() -> Option<&'static Env> {
    static ENV: OnceLock<Option<Env>> = OnceLock::new();
    ENV.get_or_init(|| {
        let jdk = jdk_or_skip()?;
        let model = Model::new(ModelOptions {
            platform: Some(Platform::current(&jdk.home).unwrap()),
            class_path: Vec::new(),
            ..Default::default()
        })
        .unwrap();
        let model: &'static Model = Box::leak(Box::new(model));
        Some(Env {
            jdk,
            model,
            types: Types::new(model),
        })
    })
    .as_ref()
}

const IMPORTS: [&str; 7] = [
    "java/lang/",
    "java/util/",
    "java/util/function/",
    "java/util/stream/",
    "java/io/",
    "java/lang/constant/",
    "java/util/concurrent/",
];

struct Parser<'a> {
    env: &'a Env,
    s: Vec<char>,
    i: usize,
    vars: &'a [(&'a str, TypeVarId)],
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i] == ' ' {
            self.i += 1;
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.ws();
        self.s.get(self.i).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn ident(&mut self) -> String {
        self.ws();
        let start = self.i;
        while self.i < self.s.len()
            && (self.s[self.i].is_alphanumeric() || self.s[self.i] == '_' || self.s[self.i] == '$')
        {
            self.i += 1;
        }
        self.s[start..self.i].iter().collect()
    }

    fn qualified(&mut self) -> Vec<String> {
        let mut parts = vec![self.ident()];
        while self.peek() == Some('.') && self.s.get(self.i + 1).is_some_and(|c| c.is_alphabetic())
        {
            let save = self.i;
            self.i += 1;
            let id = self.ident();
            if id.is_empty() {
                self.i = save;
                break;
            }
            parts.push(id);
        }
        parts
    }

    fn ty(&mut self) -> Type {
        let first = self.single();
        if self.peek() == Some('&') {
            let mut comps = vec![first];
            while self.eat('&') {
                comps.push(self.single());
            }
            return self.env.types.make_intersection(comps);
        }
        first
    }

    fn single(&mut self) -> Type {
        if self.eat('?') {
            let save = self.i;
            let kw = self.ident();
            let w = match kw.as_str() {
                "extends" => Wildcard::Extends(self.single()),
                "super" => Wildcard::Super(self.single()),
                _ => {
                    self.i = save;
                    Wildcard::Unbounded
                }
            };
            return Type::Wildcard(Arc::new(w));
        }
        let parts = self.qualified();
        let mut t = self.base(&parts);
        loop {
            if self.peek() == Some('[') {
                self.i += 1;
                assert!(self.eat(']'));
                t = Type::array(t);
            } else {
                break;
            }
        }
        t
    }

    fn args(&mut self) -> Vec<Type> {
        let mut args = Vec::new();
        if self.eat('<') {
            loop {
                args.push(self.ty());
                if self.eat(',') {
                    continue;
                }
                assert!(
                    self.eat('>'),
                    "expected > in {:?}",
                    self.s.iter().collect::<String>()
                );
                break;
            }
        }
        args
    }

    fn base(&mut self, parts: &[String]) -> Type {
        if parts.len() == 1 {
            let p = match parts[0].as_str() {
                "boolean" => Some(PrimitiveType::Boolean),
                "byte" => Some(PrimitiveType::Byte),
                "char" => Some(PrimitiveType::Char),
                "short" => Some(PrimitiveType::Short),
                "int" => Some(PrimitiveType::Int),
                "long" => Some(PrimitiveType::Long),
                "float" => Some(PrimitiveType::Float),
                "double" => Some(PrimitiveType::Double),
                _ => None,
            };
            if let Some(p) = p {
                return Type::Primitive(p);
            }
            if parts[0] == "void" {
                return Type::Void;
            }
            if parts[0] == "null" {
                return Type::Null;
            }
            if let Some((_, v)) = self.vars.iter().find(|(n, _)| *n == parts[0]) {
                return Type::TypeVar(*v);
            }
        }
        let class = self.env.resolve_class(parts);
        let args = self.args();
        let mut t = if args.is_empty() {
            Type::class(class)
        } else {
            Type::parameterized(class, args, None)
        };
        while self.peek() == Some('.') {
            self.i += 1;
            let name = self.ident();
            let inner_name = format!("{}${}", self.env.model.class_name(class).as_str(), name);
            let inner = self.env.model.find(&inner_name).expect("inner class");
            let args = self.args();
            t = Type::parameterized(inner, args, Some(t));
        }
        t
    }
}

impl Env {
    pub fn resolve_class(&self, parts: &[String]) -> ClassId {
        for i in (1..=parts.len()).rev() {
            let pkg = parts[..i - 1].join("/");
            let outer = parts[i - 1..].join("$");
            let candidates: Vec<String> = if i == 1 {
                let mut v: Vec<String> = IMPORTS.iter().map(|p| format!("{p}{outer}")).collect();
                v.push(outer.clone());
                v
            } else {
                vec![format!("{pkg}/{outer}")]
            };
            for c in candidates {
                if let Some(id) = self.model.find(&c)
                    && self.model.complete(id).is_ok()
                {
                    return id;
                }
            }
        }
        panic!("class not found: {}", parts.join("."));
    }

    pub fn class(&self, name: &str) -> ClassId {
        let parts: Vec<String> = name.split('.').map(str::to_string).collect();
        self.resolve_class(&parts)
    }

    pub fn ty(&self, s: &str) -> Type {
        self.ty_with(s, &[])
    }

    pub fn ty_with(&self, s: &str, vars: &[(&str, TypeVarId)]) -> Type {
        let mut p = Parser {
            env: self,
            s: s.chars().collect(),
            i: 0,
            vars,
        };
        let t = p.ty();
        p.ws();
        assert_eq!(p.i, p.s.len(), "trailing input in {s:?}");
        t
    }

    pub fn tvar(&self, class: &str, name: &str) -> TypeVarId {
        let c = self.class(class);
        let info = self.model.complete(c).unwrap();
        *info
            .type_params
            .iter()
            .find(|&&v| self.model.type_var_info(v).unwrap().name.as_str() == name)
            .expect("type var")
    }

    pub fn method_tvar(&self, m: MethodId, name: &str) -> TypeVarId {
        let info = self.model.method(m).unwrap();
        *info
            .type_params
            .iter()
            .find(|&&v| self.model.type_var_info(v).unwrap().name.as_str() == name)
            .expect("method type var")
    }

    pub fn show(&self, t: &Type) -> String {
        self.types.display(t)
    }

    pub fn method(&self, class: &str, name: &str, sig: &str) -> MethodId {
        let c = self.class(class);
        let ms = self.model.declared_methods(c, name).unwrap();
        *ms.iter()
            .find(|&&m| {
                let info = self.model.method(m).unwrap();
                sig.is_empty() || info.descriptor.as_str() == sig
            })
            .unwrap_or_else(|| panic!("method {class}.{name}{sig}"))
    }

    pub fn candidates(&self, class: &str, name: &str) -> Vec<MethodId> {
        let c = self.class(class);
        self.candidates_of(c, name)
    }

    pub fn candidates_of(&self, c: ClassId, name: &str) -> Vec<MethodId> {
        let mut all = Vec::new();
        for k in self.model.self_and_supertypes(c).unwrap() {
            let mut own = self.model.declared_methods(k, name).unwrap();
            own.reverse();
            all.extend(own);
        }
        let usable: Vec<MethodId> = all
            .into_iter()
            .filter(|&m| {
                let f = self.model.method(m).unwrap().flags;
                let inherited_static_iface =
                    m.class != c && f.contains(Flags::STATIC) && self.types.is_interface(m.class);
                !f.contains(Flags::SYNTHETIC)
                    && !f.contains(Flags::BRIDGE)
                    && !f.contains(Flags::PRIVATE)
                    && !inherited_static_iface
            })
            .collect();
        usable
            .iter()
            .copied()
            .filter(|&m| {
                !usable.iter().any(|&o| {
                    o != m
                        && o.class != m.class
                        && self.types.is_subclass(o.class, m.class)
                        && self.types.overrides(o, m, o.class, false)
                })
            })
            .collect()
    }

    pub fn args(&self, ts: &[&str]) -> Vec<ArgType<'static>> {
        ts.iter().map(|t| ArgType::Standalone(self.ty(t))).collect()
    }
}
