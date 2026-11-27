use std::fmt;

use crate::cursor::MAX_DEPTH;
use crate::descriptor::BaseType;
use crate::error::{Error, ErrorKind, Result};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum JavaTypeSignature<'a> {
    Base(BaseType),
    Reference(ReferenceTypeSignature<'a>),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ReferenceTypeSignature<'a> {
    Class(ClassTypeSignature<'a>),
    TypeVariable(&'a str),
    Array(Box<JavaTypeSignature<'a>>),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ClassTypeSignature<'a> {
    pub package: &'a str,
    pub classes: Vec<SimpleClassTypeSignature<'a>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SimpleClassTypeSignature<'a> {
    pub name: &'a str,
    pub type_arguments: Vec<TypeArgument<'a>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TypeArgument<'a> {
    Any,
    Exact(ReferenceTypeSignature<'a>),
    Extends(ReferenceTypeSignature<'a>),
    Super(ReferenceTypeSignature<'a>),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TypeParameter<'a> {
    pub name: &'a str,
    pub class_bound: Option<ReferenceTypeSignature<'a>>,
    pub interface_bounds: Vec<ReferenceTypeSignature<'a>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ClassSignature<'a> {
    pub type_parameters: Vec<TypeParameter<'a>>,
    pub superclass: ClassTypeSignature<'a>,
    pub interfaces: Vec<ClassTypeSignature<'a>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ThrowsSignature<'a> {
    Class(ClassTypeSignature<'a>),
    TypeVariable(&'a str),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MethodSignature<'a> {
    pub type_parameters: Vec<TypeParameter<'a>>,
    pub parameters: Vec<JavaTypeSignature<'a>>,
    pub result: Option<JavaTypeSignature<'a>>,
    pub throws: Vec<ThrowsSignature<'a>>,
}

struct Parser<'a> {
    s: &'a str,
    i: usize,
    depth: u16,
}

impl<'a> Parser<'a> {
    fn err(&self) -> Error {
        Error::new(ErrorKind::BadSignature, self.i)
    }

    fn peek(&self) -> Option<u8> {
        self.s.as_bytes().get(self.i).copied()
    }

    fn expect(&mut self, c: u8) -> Result<()> {
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(self.err())
        }
    }

    fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn identifier(&mut self) -> Result<&'a str> {
        let start = self.i;
        let b = self.s.as_bytes();
        while let Some(&c) = b.get(self.i) {
            if matches!(c, b'.' | b';' | b'[' | b'/' | b'<' | b'>' | b':') {
                break;
            }
            self.i += 1;
        }
        if self.i == start {
            return Err(self.err());
        }
        Ok(&self.s[start..self.i])
    }

    fn enter(&mut self) -> Result<()> {
        if self.depth >= MAX_DEPTH {
            return Err(Error::new(ErrorKind::TooDeep, self.i));
        }
        self.depth += 1;
        Ok(())
    }

    fn java_type(&mut self) -> Result<JavaTypeSignature<'a>> {
        match self.peek().and_then(BaseType::from_char) {
            Some(b) => {
                self.i += 1;
                Ok(JavaTypeSignature::Base(b))
            }
            None => Ok(JavaTypeSignature::Reference(self.reference()?)),
        }
    }

    fn reference(&mut self) -> Result<ReferenceTypeSignature<'a>> {
        self.enter()?;
        let r = match self.peek() {
            Some(b'L') => ReferenceTypeSignature::Class(self.class_type()?),
            Some(b'T') => ReferenceTypeSignature::TypeVariable(self.type_variable()?),
            Some(b'[') => {
                self.i += 1;
                ReferenceTypeSignature::Array(Box::new(self.java_type()?))
            }
            _ => return Err(self.err()),
        };
        self.depth -= 1;
        Ok(r)
    }

    fn type_variable(&mut self) -> Result<&'a str> {
        self.expect(b'T')?;
        let name = self.identifier()?;
        self.expect(b';')?;
        Ok(name)
    }

    fn class_type(&mut self) -> Result<ClassTypeSignature<'a>> {
        self.expect(b'L')?;
        let start = self.i;
        let mut last_slash = None;
        loop {
            self.identifier()?;
            if self.peek() == Some(b'/') {
                last_slash = Some(self.i);
                self.i += 1;
            } else {
                break;
            }
        }
        let (package, name_start) = match last_slash {
            Some(p) => (&self.s[start..p], p + 1),
            None => ("", start),
        };
        let mut classes = vec![SimpleClassTypeSignature {
            name: &self.s[name_start..self.i],
            type_arguments: self.type_arguments()?,
        }];
        while self.eat(b'.') {
            let name = self.identifier()?;
            classes.push(SimpleClassTypeSignature {
                name,
                type_arguments: self.type_arguments()?,
            });
        }
        self.expect(b';')?;
        Ok(ClassTypeSignature { package, classes })
    }

    fn type_arguments(&mut self) -> Result<Vec<TypeArgument<'a>>> {
        let mut args = Vec::new();
        if !self.eat(b'<') {
            return Ok(args);
        }
        loop {
            let arg = match self.peek() {
                Some(b'*') => {
                    self.i += 1;
                    TypeArgument::Any
                }
                Some(b'+') => {
                    self.i += 1;
                    TypeArgument::Extends(self.reference()?)
                }
                Some(b'-') => {
                    self.i += 1;
                    TypeArgument::Super(self.reference()?)
                }
                _ => TypeArgument::Exact(self.reference()?),
            };
            args.push(arg);
            if self.eat(b'>') {
                return Ok(args);
            }
        }
    }

    fn type_parameters(&mut self) -> Result<Vec<TypeParameter<'a>>> {
        let mut params = Vec::new();
        if !self.eat(b'<') {
            return Ok(params);
        }
        loop {
            let name = self.identifier()?;
            self.expect(b':')?;
            let class_bound = match self.peek() {
                Some(b':') | Some(b'>') => None,
                _ => Some(self.reference()?),
            };
            let mut interface_bounds = Vec::new();
            while self.eat(b':') {
                interface_bounds.push(self.reference()?);
            }
            params.push(TypeParameter {
                name,
                class_bound,
                interface_bounds,
            });
            if self.eat(b'>') {
                return Ok(params);
            }
        }
    }

    fn end(&self) -> Result<()> {
        if self.i == self.s.len() {
            Ok(())
        } else {
            Err(self.err())
        }
    }
}

fn parser(s: &str) -> Parser<'_> {
    Parser { s, i: 0, depth: 0 }
}

impl<'a> ClassSignature<'a> {
    pub fn parse(s: &'a str) -> Result<ClassSignature<'a>> {
        let mut p = parser(s);
        let type_parameters = p.type_parameters()?;
        let superclass = p.class_type()?;
        let mut interfaces = Vec::new();
        while p.peek().is_some() {
            interfaces.push(p.class_type()?);
        }
        p.end()?;
        Ok(ClassSignature {
            type_parameters,
            superclass,
            interfaces,
        })
    }
}

impl<'a> MethodSignature<'a> {
    pub fn parse(s: &'a str) -> Result<MethodSignature<'a>> {
        let mut p = parser(s);
        let type_parameters = p.type_parameters()?;
        p.expect(b'(')?;
        let mut parameters = Vec::new();
        while !p.eat(b')') {
            parameters.push(p.java_type()?);
        }
        let result = if p.eat(b'V') {
            None
        } else {
            Some(p.java_type()?)
        };
        let mut throws = Vec::new();
        while p.eat(b'^') {
            throws.push(match p.peek() {
                Some(b'T') => ThrowsSignature::TypeVariable(p.type_variable()?),
                _ => ThrowsSignature::Class(p.class_type()?),
            });
        }
        p.end()?;
        Ok(MethodSignature {
            type_parameters,
            parameters,
            result,
            throws,
        })
    }
}

impl<'a> ReferenceTypeSignature<'a> {
    pub fn parse_field(s: &'a str) -> Result<ReferenceTypeSignature<'a>> {
        let mut p = parser(s);
        let r = p.reference()?;
        p.end()?;
        Ok(r)
    }
}

impl ClassTypeSignature<'_> {
    pub fn binary_name(&self) -> String {
        let mut s = String::new();
        if !self.package.is_empty() {
            s.push_str(self.package);
            s.push('/');
        }
        for (i, c) in self.classes.iter().enumerate() {
            if i > 0 {
                s.push('$');
            }
            s.push_str(c.name);
        }
        s
    }
}

impl fmt::Display for JavaTypeSignature<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JavaTypeSignature::Base(b) => write!(f, "{}", b.char()),
            JavaTypeSignature::Reference(r) => write!(f, "{r}"),
        }
    }
}

impl fmt::Display for ReferenceTypeSignature<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReferenceTypeSignature::Class(c) => write!(f, "{c}"),
            ReferenceTypeSignature::TypeVariable(t) => write!(f, "T{t};"),
            ReferenceTypeSignature::Array(t) => write!(f, "[{t}"),
        }
    }
}

impl fmt::Display for ClassTypeSignature<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("L")?;
        if !self.package.is_empty() {
            write!(f, "{}/", self.package)?;
        }
        for (i, c) in self.classes.iter().enumerate() {
            if i > 0 {
                f.write_str(".")?;
            }
            f.write_str(c.name)?;
            if !c.type_arguments.is_empty() {
                f.write_str("<")?;
                for a in &c.type_arguments {
                    match a {
                        TypeArgument::Any => f.write_str("*")?,
                        TypeArgument::Exact(r) => write!(f, "{r}")?,
                        TypeArgument::Extends(r) => write!(f, "+{r}")?,
                        TypeArgument::Super(r) => write!(f, "-{r}")?,
                    }
                }
                f.write_str(">")?;
            }
        }
        f.write_str(";")
    }
}

fn write_type_parameters(f: &mut fmt::Formatter<'_>, params: &[TypeParameter<'_>]) -> fmt::Result {
    if params.is_empty() {
        return Ok(());
    }
    f.write_str("<")?;
    for p in params {
        write!(f, "{}:", p.name)?;
        if let Some(b) = &p.class_bound {
            write!(f, "{b}")?;
        }
        for b in &p.interface_bounds {
            write!(f, ":{b}")?;
        }
    }
    f.write_str(">")
}

impl fmt::Display for ClassSignature<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_type_parameters(f, &self.type_parameters)?;
        write!(f, "{}", self.superclass)?;
        for i in &self.interfaces {
            write!(f, "{i}")?;
        }
        Ok(())
    }
}

impl fmt::Display for MethodSignature<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_type_parameters(f, &self.type_parameters)?;
        f.write_str("(")?;
        for p in &self.parameters {
            write!(f, "{p}")?;
        }
        f.write_str(")")?;
        match &self.result {
            Some(r) => write!(f, "{r}")?,
            None => f.write_str("V")?,
        }
        for t in &self.throws {
            match t {
                ThrowsSignature::Class(c) => write!(f, "^{c}")?,
                ThrowsSignature::TypeVariable(v) => write!(f, "^T{v};")?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_prints_signatures() {
        let cases = [
            "<K:Ljava/lang/Object;V:Ljava/lang/Object;>Ljava/util/AbstractMap<TK;TV;>;Ljava/util/Map<TK;TV;>;Ljava/io/Serializable;",
            "<T::Ljava/lang/Comparable<-TT;>;>Ljava/lang/Object;",
            "Ljava/lang/Enum<Lp/E;>;",
        ];
        for c in cases {
            assert_eq!(ClassSignature::parse(c).unwrap().to_string(), c);
        }
        let methods = [
            "<T:Ljava/lang/Object;>(Ljava/util/List<+TT;>;[[I)TT;^Ljava/io/IOException;^TX;",
            "()V",
            "(Lp/Outer<Ljava/lang/String;>.Inner<*>;J)[Ljava/util/Map$Entry<**>;",
        ];
        for m in methods {
            assert_eq!(MethodSignature::parse(m).unwrap().to_string(), m);
        }
        let s = MethodSignature::parse(methods[2]).unwrap();
        match &s.parameters[0] {
            JavaTypeSignature::Reference(ReferenceTypeSignature::Class(c)) => {
                assert_eq!(c.package, "p");
                assert_eq!(c.binary_name(), "p/Outer$Inner");
            }
            other => panic!("{other:?}"),
        }
        let f = "Ljava/util/List<[Ljava/lang/String;>;";
        assert_eq!(
            ReferenceTypeSignature::parse_field(f).unwrap().to_string(),
            f
        );
    }

    #[test]
    fn rejects_malformed_signatures() {
        for bad in [
            "",
            "L;",
            "Ljava/util/List<>;",
            "<>Ljava/lang/Object;",
            "Ljava/lang/Object",
            "<T>Ljava/lang/Object;",
        ] {
            assert!(ClassSignature::parse(bad).is_err(), "{bad}");
        }
        for bad in ["(", "()", "()VV", "(V)V", "()V^I", "(TT)V"] {
            assert!(MethodSignature::parse(bad).is_err(), "{bad}");
        }
        let deep = "[".repeat(100_000) + "I";
        assert!(ReferenceTypeSignature::parse_field(&deep).is_err());
        let nested = "La<".repeat(10_000);
        assert!(ReferenceTypeSignature::parse_field(&nested).is_err());
    }
}
