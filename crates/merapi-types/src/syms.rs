use merapi_model::{ClassId, Model, ModuleId, PrimitiveType};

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

pub fn prim_index(p: PrimitiveType) -> usize {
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

#[derive(Clone, Debug)]
pub struct Syms {
    pub object: ClassId,
    pub string: ClassId,
    pub cloneable: ClassId,
    pub serializable: ClassId,
    pub boxes: [ClassId; 8],
    pub void_box: ClassId,
    pub throwable: ClassId,
    pub runtime_exception: ClassId,
    pub error: ClassId,
    pub method_handle: ClassId,
    pub var_handle: ClassId,
}

impl Syms {
    pub fn new(model: &Model) -> Syms {
        let class = |name: &str| model.enter_class(ModuleId::UNNAMED, name);
        Syms {
            object: model.object_class(),
            string: class("java/lang/String"),
            cloneable: class("java/lang/Cloneable"),
            serializable: class("java/io/Serializable"),
            boxes: BOX_NAMES.map(class),
            void_box: class("java/lang/Void"),
            throwable: class("java/lang/Throwable"),
            runtime_exception: class("java/lang/RuntimeException"),
            error: class("java/lang/Error"),
            method_handle: class("java/lang/invoke/MethodHandle"),
            var_handle: class("java/lang/invoke/VarHandle"),
        }
    }

    pub fn box_class(&self, p: PrimitiveType) -> ClassId {
        self.boxes[prim_index(p)]
    }

    pub fn unbox_class(&self, class: ClassId) -> Option<PrimitiveType> {
        self.boxes
            .iter()
            .position(|&b| b == class)
            .map(|i| PRIMITIVES[i])
    }
}
