use merapi_classfile::write::{ConstantPoolBuilder, Label, VType};
use merapi_model::{Model, PrimitiveType, Type};
use merapi_span::Symbol;
use rustc_hash::FxHashMap;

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
    #[inline]
    pub fn is_wide(&self) -> bool {
        matches!(self, VT::Long | VT::Double)
    }

    #[inline]
    pub fn of(ty: &Type, model: &Model) -> VT {
        match ty {
            Type::Primitive(p) => match p {
                PrimitiveType::Long => VT::Long,
                PrimitiveType::Float => VT::Float,
                PrimitiveType::Double => VT::Double,
                _ => VT::Int,
            },
            Type::Null => VT::Null,
            Type::Array(_) => VT::Ref(Symbol::intern(&ty.descriptor(model))),
            Type::Class(c) => VT::Ref(model.class_name(c.class)),
            Type::Void => VT::Int,
            _ => match ty.erasure(model) {
                Type::Class(c) => VT::Ref(model.class_name(c.class)),
                _ => VT::Ref(Symbol::intern("java/lang/Object")),
            },
        }
    }

    #[inline]
    pub fn to_vtype(
        &self,
        pool: &mut ConstantPoolBuilder,
        cache: &mut FxHashMap<Symbol, u16>,
    ) -> VType {
        match self {
            VT::Top => VType::Top,
            VT::Int => VType::Integer,
            VT::Float => VType::Float,
            VT::Long => VType::Long,
            VT::Double => VType::Double,
            VT::Null => VType::Null,
            VT::Ref(name) => {
                if let Some(&i) = cache.get(name) {
                    return VType::Object(i);
                }
                let i = pool.class(name.as_str());
                cache.insert(*name, i);
                VType::Object(i)
            }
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
    #[inline]
    pub fn define(&mut self, slot: usize, value: bool) {
        if self.defined.len() <= slot {
            self.defined.resize(slot + 1, false);
        }
        self.defined[slot] = value;
    }

    #[inline]
    pub fn is_defined(&self, slot: usize) -> bool {
        self.defined.get(slot).copied().unwrap_or(false)
    }

    pub fn undefine_from(&mut self, slot: usize) {
        for defined in self.defined.iter_mut().skip(slot) {
            *defined = false;
        }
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

    #[inline]
    pub fn pop(&mut self, n: usize) {
        let len = self.stack.len().saturating_sub(n);
        self.stack.truncate(len);
    }

    #[inline]
    pub fn push(&mut self, vt: VT) {
        self.stack.push(vt);
    }

    #[inline]
    pub fn top(&self) -> Option<&VT> {
        self.stack.last()
    }
}
