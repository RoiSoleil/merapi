use std::hash::{Hash, Hasher};
use std::sync::Arc;

use merapi_check::ir::MemberRef;
use merapi_classfile::method_handle_kind;
use merapi_classfile::write::ConstantPoolBuilder;
use merapi_model::Model;
use merapi_span::Symbol;
use rustc_hash::{FxHashMap, FxHasher};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Member {
    Ref(MemberRef, bool),
    Fixed {
        owner: &'static str,
        name: &'static str,
        descriptor: &'static str,
        interface: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Loadable {
    Int(i32),
    Long(i64),
    Float(u32),
    Double(u64),
    String(Arc<[u16]>),
    Class(Symbol),
    MethodType(Symbol),
    Handle(u8, Member),
    Dynamic(Box<Bsm>, Symbol, &'static str),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Bsm {
    pub handle: Member,
    pub args: Vec<Loadable>,
}

#[derive(Default)]
pub struct Bsms {
    list: Vec<Bsm>,
    heads: FxHashMap<u64, u32>,
    next: Vec<u32>,
}

impl Bsms {
    pub(crate) fn index(&mut self, bsm: Bsm) -> u16 {
        let mut hasher = FxHasher::default();
        bsm.hash(&mut hasher);
        let hash = hasher.finish();
        let mut current = self.heads.get(&hash).copied();
        while let Some(i) = current {
            if self.list[i as usize] == bsm {
                return i.min(0xFFFF) as u16;
            }
            let n = self.next[i as usize];
            current = (n != u32::MAX).then_some(n);
        }
        let i = self.list.len().min(0xFFFF) as u16;
        let head = self.heads.get(&hash).copied().unwrap_or(u32::MAX);
        let index = self.list.len() as u32;
        self.list.push(bsm);
        self.next.push(head);
        self.heads.insert(hash, index);
        i
    }

    pub fn resolve(&mut self, pool: &mut ConstantPoolBuilder, model: &Model) {
        let mut i = 0;
        while i < self.list.len() {
            let statics = std::mem::take(&mut self.list[i].args);
            let handle = self.list[i].handle.clone();
            let args: Vec<u16> = statics
                .iter()
                .map(|a| self.loadable(a, pool, model))
                .collect();
            let handle = member(&handle, pool, model);
            let handle = pool.method_handle(method_handle_kind::INVOKE_STATIC, handle);
            pool.push_bootstrap(handle, args);
            i += 1;
        }
    }

    fn loadable(&mut self, c: &Loadable, pool: &mut ConstantPoolBuilder, model: &Model) -> u16 {
        match c {
            Loadable::Int(v) => pool.integer(*v),
            Loadable::Long(v) => pool.long(*v),
            Loadable::Float(v) => pool.float(f32::from_bits(*v)),
            Loadable::Double(v) => pool.double(f64::from_bits(*v)),
            Loadable::String(units) => pool.string_utf16(units),
            Loadable::Class(n) => pool.class(n.as_str()),
            Loadable::MethodType(d) => pool.method_type(d.as_str()),
            Loadable::Handle(kind, m) => {
                let r = member(m, pool, model);
                pool.method_handle(*kind, r)
            }
            Loadable::Dynamic(bsm, name, descriptor) => {
                let i = self.index((**bsm).clone());
                pool.dynamic(i, name.as_str(), descriptor)
            }
        }
    }
}

fn member(m: &Member, pool: &mut ConstantPoolBuilder, model: &Model) -> u16 {
    match m {
        Member::Ref(m, field) => {
            let owner = model.class_name(m.owner);
            if *field {
                pool.field_ref(owner.as_str(), m.name.as_str(), m.descriptor.as_str())
            } else if m.owner_is_interface {
                pool.interface_method_ref(owner.as_str(), m.name.as_str(), m.descriptor.as_str())
            } else {
                pool.method_ref(owner.as_str(), m.name.as_str(), m.descriptor.as_str())
            }
        }
        Member::Fixed {
            owner,
            name,
            descriptor,
            interface,
        } => {
            if *interface {
                pool.interface_method_ref(owner, name, descriptor)
            } else {
                pool.method_ref(owner, name, descriptor)
            }
        }
    }
}

fn condy_invoke(handle: Member, args: Vec<Loadable>, descriptor: &'static str) -> Loadable {
    let mut all = vec![Loadable::Handle(method_handle_kind::INVOKE_STATIC, handle)];
    all.extend(args);
    Loadable::Dynamic(
        Box::new(Bsm {
            handle: Member::Fixed {
                owner: "java/lang/invoke/ConstantBootstraps",
                name: "invoke",
                descriptor: "(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/Class;Ljava/lang/invoke/MethodHandle;[Ljava/lang/Object;)Ljava/lang/Object;",
                interface: false,
            },
            args: all,
        }),
        Symbol::intern("invoke"),
        descriptor,
    )
}

pub(crate) fn primitive_class(c: char) -> Loadable {
    Loadable::Dynamic(
        Box::new(Bsm {
            handle: Member::Fixed {
                owner: "java/lang/invoke/ConstantBootstraps",
                name: "primitiveClass",
                descriptor: "(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/Class;)Ljava/lang/Class;",
                interface: false,
            },
            args: Vec::new(),
        }),
        Symbol::intern(&c.to_string()),
        "Ljava/lang/Class;",
    )
}

pub(crate) fn boolean_constant(value: bool) -> Loadable {
    Loadable::Dynamic(
        Box::new(Bsm {
            handle: Member::Fixed {
                owner: "java/lang/invoke/ConstantBootstraps",
                name: "getStaticFinal",
                descriptor: "(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/Class;)Ljava/lang/Object;",
                interface: false,
            },
            args: Vec::new(),
        }),
        Symbol::intern(if value { "TRUE" } else { "FALSE" }),
        "Ljava/lang/Boolean;",
    )
}

pub(crate) fn enum_desc(class: Symbol, name: Symbol) -> Loadable {
    let class_desc = condy_invoke(
        Member::Fixed {
            owner: "java/lang/constant/ClassDesc",
            name: "of",
            descriptor: "(Ljava/lang/String;)Ljava/lang/constant/ClassDesc;",
            interface: true,
        },
        vec![Loadable::String(class.as_str().encode_utf16().collect())],
        "Ljava/lang/constant/ClassDesc;",
    );
    condy_invoke(
        Member::Fixed {
            owner: "java/lang/Enum$EnumDesc",
            name: "of",
            descriptor: "(Ljava/lang/constant/ClassDesc;Ljava/lang/String;)Ljava/lang/Enum$EnumDesc;",
            interface: false,
        },
        vec![
            class_desc,
            Loadable::String(name.as_str().encode_utf16().collect()),
        ],
        "Ljava/lang/Enum$EnumDesc;",
    )
}
