use merapi_classfile::write::{ConstantPoolBuilder, Label, VType};
use merapi_model::{Model, PrimitiveType, Type};
use merapi_span::Symbol;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VT {
    Top,
    Int,
    Float,
    Long,
    Double,
    Null,
    Ref(Symbol),
    UninitThis,
    Uninit(Label),
}

impl VT {
    pub fn is_wide(&self) -> bool {
        matches!(self, VT::Long | VT::Double)
    }

    pub fn of(ty: &Type, model: &Model) -> VT {
        match ty {
            Type::Primitive(p) => match p {
                PrimitiveType::Long => VT::Long,
                PrimitiveType::Float => VT::Float,
                PrimitiveType::Double => VT::Double,
                _ => VT::Int,
            },
            Type::Null => VT::Null,
            Type::Array(_) => VT::Ref(Symbol::intern(&ty.erasure(model).descriptor(model))),
            Type::Class(c) => VT::Ref(model.class_name(c.class)),
            Type::Void => VT::Int,
            _ => match ty.erasure(model) {
                Type::Class(c) => VT::Ref(model.class_name(c.class)),
                _ => VT::Ref(Symbol::intern("java/lang/Object")),
            },
        }
    }

    pub fn to_vtype(&self, pool: &mut ConstantPoolBuilder) -> VType {
        match self {
            VT::Top => VType::Top,
            VT::Int => VType::Integer,
            VT::Float => VType::Float,
            VT::Long => VType::Long,
            VT::Double => VType::Double,
            VT::Null => VType::Null,
            VT::Ref(name) => VType::Object(pool.class(name.as_str())),
            VT::UninitThis => VType::UninitializedThis,
            VT::Uninit(l) => VType::Uninitialized(*l),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub defined: Vec<bool>,
    pub stack: Vec<VT>,
    pub unset: Vec<bool>,
}

impl State {
    pub fn define(&mut self, slot: usize, value: bool) {
        if self.defined.len() <= slot {
            self.defined.resize(slot + 1, false);
        }
        self.defined[slot] = value;
    }

    pub fn is_defined(&self, slot: usize) -> bool {
        self.defined.get(slot).copied().unwrap_or(false)
    }

    pub fn join(&mut self, other: &State) {
        let n = self.defined.len().max(other.defined.len());
        for i in 0..n {
            let v = self.is_defined(i) && other.is_defined(i);
            self.define(i, v);
        }
        for (mine, theirs) in self.unset.iter_mut().zip(&other.unset) {
            *mine |= *theirs;
        }
        for (mine, theirs) in self.stack.iter_mut().zip(&other.stack) {
            if *mine == VT::Null {
                *mine = theirs.clone();
            }
        }
    }

    pub fn pop(&mut self, n: usize) {
        let len = self.stack.len().saturating_sub(n);
        self.stack.truncate(len);
    }

    pub fn push(&mut self, vt: VT) {
        self.stack.push(vt);
    }

    pub fn top(&self) -> Option<&VT> {
        self.stack.last()
    }
}
