#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OperandFormat {
    None,
    Local,
    Iinc,
    Byte,
    Short,
    ConstantU1,
    ConstantU2,
    Branch2,
    Branch4,
    InvokeInterface,
    InvokeDynamic,
    MultiANewArray,
    NewArray,
    TableSwitch,
    LookupSwitch,
    Wide,
}

const V: i8 = -1;

macro_rules! opcodes {
    ($($variant:ident = $code:literal, $name:literal, $fmt:ident, $pop:expr, $push:expr;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[repr(u8)]
        pub enum Opcode {
            $($variant = $code,)*
        }

        impl Opcode {
            pub const ALL: &'static [Opcode] = &[$(Opcode::$variant,)*];

            #[inline]
            pub fn from_u8(b: u8) -> Option<Opcode> {
                TABLE[b as usize]
            }

            pub fn name(self) -> &'static str {
                match self {
                    $(Opcode::$variant => $name,)*
                }
            }

            pub fn format(self) -> OperandFormat {
                match self {
                    $(Opcode::$variant => OperandFormat::$fmt,)*
                }
            }

            pub fn fixed_stack_effect(self) -> Option<(u8, u8)> {
                let (pop, push): (i8, i8) = match self {
                    $(Opcode::$variant => ($pop, $push),)*
                };
                if pop < 0 || push < 0 {
                    None
                } else {
                    Some((pop as u8, push as u8))
                }
            }
        }

        const TABLE: [Option<Opcode>; 256] = {
            let mut t = [None; 256];
            $(t[$code] = Some(Opcode::$variant);)*
            t
        };
    };
}

opcodes! {
    Nop = 0x00, "nop", None, 0, 0;
    AconstNull = 0x01, "aconst_null", None, 0, 1;
    IconstM1 = 0x02, "iconst_m1", None, 0, 1;
    Iconst0 = 0x03, "iconst_0", None, 0, 1;
    Iconst1 = 0x04, "iconst_1", None, 0, 1;
    Iconst2 = 0x05, "iconst_2", None, 0, 1;
    Iconst3 = 0x06, "iconst_3", None, 0, 1;
    Iconst4 = 0x07, "iconst_4", None, 0, 1;
    Iconst5 = 0x08, "iconst_5", None, 0, 1;
    Lconst0 = 0x09, "lconst_0", None, 0, 2;
    Lconst1 = 0x0a, "lconst_1", None, 0, 2;
    Fconst0 = 0x0b, "fconst_0", None, 0, 1;
    Fconst1 = 0x0c, "fconst_1", None, 0, 1;
    Fconst2 = 0x0d, "fconst_2", None, 0, 1;
    Dconst0 = 0x0e, "dconst_0", None, 0, 2;
    Dconst1 = 0x0f, "dconst_1", None, 0, 2;
    Bipush = 0x10, "bipush", Byte, 0, 1;
    Sipush = 0x11, "sipush", Short, 0, 1;
    Ldc = 0x12, "ldc", ConstantU1, 0, 1;
    LdcW = 0x13, "ldc_w", ConstantU2, 0, 1;
    Ldc2W = 0x14, "ldc2_w", ConstantU2, 0, 2;
    Iload = 0x15, "iload", Local, 0, 1;
    Lload = 0x16, "lload", Local, 0, 2;
    Fload = 0x17, "fload", Local, 0, 1;
    Dload = 0x18, "dload", Local, 0, 2;
    Aload = 0x19, "aload", Local, 0, 1;
    Iload0 = 0x1a, "iload_0", None, 0, 1;
    Iload1 = 0x1b, "iload_1", None, 0, 1;
    Iload2 = 0x1c, "iload_2", None, 0, 1;
    Iload3 = 0x1d, "iload_3", None, 0, 1;
    Lload0 = 0x1e, "lload_0", None, 0, 2;
    Lload1 = 0x1f, "lload_1", None, 0, 2;
    Lload2 = 0x20, "lload_2", None, 0, 2;
    Lload3 = 0x21, "lload_3", None, 0, 2;
    Fload0 = 0x22, "fload_0", None, 0, 1;
    Fload1 = 0x23, "fload_1", None, 0, 1;
    Fload2 = 0x24, "fload_2", None, 0, 1;
    Fload3 = 0x25, "fload_3", None, 0, 1;
    Dload0 = 0x26, "dload_0", None, 0, 2;
    Dload1 = 0x27, "dload_1", None, 0, 2;
    Dload2 = 0x28, "dload_2", None, 0, 2;
    Dload3 = 0x29, "dload_3", None, 0, 2;
    Aload0 = 0x2a, "aload_0", None, 0, 1;
    Aload1 = 0x2b, "aload_1", None, 0, 1;
    Aload2 = 0x2c, "aload_2", None, 0, 1;
    Aload3 = 0x2d, "aload_3", None, 0, 1;
    Iaload = 0x2e, "iaload", None, 2, 1;
    Laload = 0x2f, "laload", None, 2, 2;
    Faload = 0x30, "faload", None, 2, 1;
    Daload = 0x31, "daload", None, 2, 2;
    Aaload = 0x32, "aaload", None, 2, 1;
    Baload = 0x33, "baload", None, 2, 1;
    Caload = 0x34, "caload", None, 2, 1;
    Saload = 0x35, "saload", None, 2, 1;
    Istore = 0x36, "istore", Local, 1, 0;
    Lstore = 0x37, "lstore", Local, 2, 0;
    Fstore = 0x38, "fstore", Local, 1, 0;
    Dstore = 0x39, "dstore", Local, 2, 0;
    Astore = 0x3a, "astore", Local, 1, 0;
    Istore0 = 0x3b, "istore_0", None, 1, 0;
    Istore1 = 0x3c, "istore_1", None, 1, 0;
    Istore2 = 0x3d, "istore_2", None, 1, 0;
    Istore3 = 0x3e, "istore_3", None, 1, 0;
    Lstore0 = 0x3f, "lstore_0", None, 2, 0;
    Lstore1 = 0x40, "lstore_1", None, 2, 0;
    Lstore2 = 0x41, "lstore_2", None, 2, 0;
    Lstore3 = 0x42, "lstore_3", None, 2, 0;
    Fstore0 = 0x43, "fstore_0", None, 1, 0;
    Fstore1 = 0x44, "fstore_1", None, 1, 0;
    Fstore2 = 0x45, "fstore_2", None, 1, 0;
    Fstore3 = 0x46, "fstore_3", None, 1, 0;
    Dstore0 = 0x47, "dstore_0", None, 2, 0;
    Dstore1 = 0x48, "dstore_1", None, 2, 0;
    Dstore2 = 0x49, "dstore_2", None, 2, 0;
    Dstore3 = 0x4a, "dstore_3", None, 2, 0;
    Astore0 = 0x4b, "astore_0", None, 1, 0;
    Astore1 = 0x4c, "astore_1", None, 1, 0;
    Astore2 = 0x4d, "astore_2", None, 1, 0;
    Astore3 = 0x4e, "astore_3", None, 1, 0;
    Iastore = 0x4f, "iastore", None, 3, 0;
    Lastore = 0x50, "lastore", None, 4, 0;
    Fastore = 0x51, "fastore", None, 3, 0;
    Dastore = 0x52, "dastore", None, 4, 0;
    Aastore = 0x53, "aastore", None, 3, 0;
    Bastore = 0x54, "bastore", None, 3, 0;
    Castore = 0x55, "castore", None, 3, 0;
    Sastore = 0x56, "sastore", None, 3, 0;
    Pop = 0x57, "pop", None, 1, 0;
    Pop2 = 0x58, "pop2", None, 2, 0;
    Dup = 0x59, "dup", None, 1, 2;
    DupX1 = 0x5a, "dup_x1", None, 2, 3;
    DupX2 = 0x5b, "dup_x2", None, 3, 4;
    Dup2 = 0x5c, "dup2", None, 2, 4;
    Dup2X1 = 0x5d, "dup2_x1", None, 3, 5;
    Dup2X2 = 0x5e, "dup2_x2", None, 4, 6;
    Swap = 0x5f, "swap", None, 2, 2;
    Iadd = 0x60, "iadd", None, 2, 1;
    Ladd = 0x61, "ladd", None, 4, 2;
    Fadd = 0x62, "fadd", None, 2, 1;
    Dadd = 0x63, "dadd", None, 4, 2;
    Isub = 0x64, "isub", None, 2, 1;
    Lsub = 0x65, "lsub", None, 4, 2;
    Fsub = 0x66, "fsub", None, 2, 1;
    Dsub = 0x67, "dsub", None, 4, 2;
    Imul = 0x68, "imul", None, 2, 1;
    Lmul = 0x69, "lmul", None, 4, 2;
    Fmul = 0x6a, "fmul", None, 2, 1;
    Dmul = 0x6b, "dmul", None, 4, 2;
    Idiv = 0x6c, "idiv", None, 2, 1;
    Ldiv = 0x6d, "ldiv", None, 4, 2;
    Fdiv = 0x6e, "fdiv", None, 2, 1;
    Ddiv = 0x6f, "ddiv", None, 4, 2;
    Irem = 0x70, "irem", None, 2, 1;
    Lrem = 0x71, "lrem", None, 4, 2;
    Frem = 0x72, "frem", None, 2, 1;
    Drem = 0x73, "drem", None, 4, 2;
    Ineg = 0x74, "ineg", None, 1, 1;
    Lneg = 0x75, "lneg", None, 2, 2;
    Fneg = 0x76, "fneg", None, 1, 1;
    Dneg = 0x77, "dneg", None, 2, 2;
    Ishl = 0x78, "ishl", None, 2, 1;
    Lshl = 0x79, "lshl", None, 3, 2;
    Ishr = 0x7a, "ishr", None, 2, 1;
    Lshr = 0x7b, "lshr", None, 3, 2;
    Iushr = 0x7c, "iushr", None, 2, 1;
    Lushr = 0x7d, "lushr", None, 3, 2;
    Iand = 0x7e, "iand", None, 2, 1;
    Land = 0x7f, "land", None, 4, 2;
    Ior = 0x80, "ior", None, 2, 1;
    Lor = 0x81, "lor", None, 4, 2;
    Ixor = 0x82, "ixor", None, 2, 1;
    Lxor = 0x83, "lxor", None, 4, 2;
    Iinc = 0x84, "iinc", Iinc, 0, 0;
    I2l = 0x85, "i2l", None, 1, 2;
    I2f = 0x86, "i2f", None, 1, 1;
    I2d = 0x87, "i2d", None, 1, 2;
    L2i = 0x88, "l2i", None, 2, 1;
    L2f = 0x89, "l2f", None, 2, 1;
    L2d = 0x8a, "l2d", None, 2, 2;
    F2i = 0x8b, "f2i", None, 1, 1;
    F2l = 0x8c, "f2l", None, 1, 2;
    F2d = 0x8d, "f2d", None, 1, 2;
    D2i = 0x8e, "d2i", None, 2, 1;
    D2l = 0x8f, "d2l", None, 2, 2;
    D2f = 0x90, "d2f", None, 2, 1;
    I2b = 0x91, "i2b", None, 1, 1;
    I2c = 0x92, "i2c", None, 1, 1;
    I2s = 0x93, "i2s", None, 1, 1;
    Lcmp = 0x94, "lcmp", None, 4, 1;
    Fcmpl = 0x95, "fcmpl", None, 2, 1;
    Fcmpg = 0x96, "fcmpg", None, 2, 1;
    Dcmpl = 0x97, "dcmpl", None, 4, 1;
    Dcmpg = 0x98, "dcmpg", None, 4, 1;
    Ifeq = 0x99, "ifeq", Branch2, 1, 0;
    Ifne = 0x9a, "ifne", Branch2, 1, 0;
    Iflt = 0x9b, "iflt", Branch2, 1, 0;
    Ifge = 0x9c, "ifge", Branch2, 1, 0;
    Ifgt = 0x9d, "ifgt", Branch2, 1, 0;
    Ifle = 0x9e, "ifle", Branch2, 1, 0;
    IfIcmpeq = 0x9f, "if_icmpeq", Branch2, 2, 0;
    IfIcmpne = 0xa0, "if_icmpne", Branch2, 2, 0;
    IfIcmplt = 0xa1, "if_icmplt", Branch2, 2, 0;
    IfIcmpge = 0xa2, "if_icmpge", Branch2, 2, 0;
    IfIcmpgt = 0xa3, "if_icmpgt", Branch2, 2, 0;
    IfIcmple = 0xa4, "if_icmple", Branch2, 2, 0;
    IfAcmpeq = 0xa5, "if_acmpeq", Branch2, 2, 0;
    IfAcmpne = 0xa6, "if_acmpne", Branch2, 2, 0;
    Goto = 0xa7, "goto", Branch2, 0, 0;
    Jsr = 0xa8, "jsr", Branch2, 0, 1;
    Ret = 0xa9, "ret", Local, 0, 0;
    Tableswitch = 0xaa, "tableswitch", TableSwitch, 1, 0;
    Lookupswitch = 0xab, "lookupswitch", LookupSwitch, 1, 0;
    Ireturn = 0xac, "ireturn", None, 1, 0;
    Lreturn = 0xad, "lreturn", None, 2, 0;
    Freturn = 0xae, "freturn", None, 1, 0;
    Dreturn = 0xaf, "dreturn", None, 2, 0;
    Areturn = 0xb0, "areturn", None, 1, 0;
    Return = 0xb1, "return", None, 0, 0;
    Getstatic = 0xb2, "getstatic", ConstantU2, V, V;
    Putstatic = 0xb3, "putstatic", ConstantU2, V, V;
    Getfield = 0xb4, "getfield", ConstantU2, V, V;
    Putfield = 0xb5, "putfield", ConstantU2, V, V;
    Invokevirtual = 0xb6, "invokevirtual", ConstantU2, V, V;
    Invokespecial = 0xb7, "invokespecial", ConstantU2, V, V;
    Invokestatic = 0xb8, "invokestatic", ConstantU2, V, V;
    Invokeinterface = 0xb9, "invokeinterface", InvokeInterface, V, V;
    Invokedynamic = 0xba, "invokedynamic", InvokeDynamic, V, V;
    New = 0xbb, "new", ConstantU2, 0, 1;
    Newarray = 0xbc, "newarray", NewArray, 1, 1;
    Anewarray = 0xbd, "anewarray", ConstantU2, 1, 1;
    Arraylength = 0xbe, "arraylength", None, 1, 1;
    Athrow = 0xbf, "athrow", None, 1, 0;
    Checkcast = 0xc0, "checkcast", ConstantU2, 1, 1;
    Instanceof = 0xc1, "instanceof", ConstantU2, 1, 1;
    Monitorenter = 0xc2, "monitorenter", None, 1, 0;
    Monitorexit = 0xc3, "monitorexit", None, 1, 0;
    Wide = 0xc4, "wide", Wide, 0, 0;
    Multianewarray = 0xc5, "multianewarray", MultiANewArray, V, 1;
    Ifnull = 0xc6, "ifnull", Branch2, 1, 0;
    Ifnonnull = 0xc7, "ifnonnull", Branch2, 1, 0;
    GotoW = 0xc8, "goto_w", Branch4, 0, 0;
    JsrW = 0xc9, "jsr_w", Branch4, 0, 1;
    Breakpoint = 0xca, "breakpoint", None, 0, 0;
    Impdep1 = 0xfe, "impdep1", None, 0, 0;
    Impdep2 = 0xff, "impdep2", None, 0, 0;
}

impl Opcode {
    #[inline]
    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn is_unconditional(self) -> bool {
        matches!(
            self,
            Opcode::Goto
                | Opcode::GotoW
                | Opcode::Ret
                | Opcode::Tableswitch
                | Opcode::Lookupswitch
                | Opcode::Ireturn
                | Opcode::Lreturn
                | Opcode::Freturn
                | Opcode::Dreturn
                | Opcode::Areturn
                | Opcode::Return
                | Opcode::Athrow
        )
    }

    pub fn is_conditional_branch(self) -> bool {
        matches!(self.code(), 0x99..=0xa6 | 0xc6 | 0xc7)
    }

    pub fn is_branch(self) -> bool {
        matches!(
            self.format(),
            OperandFormat::Branch2 | OperandFormat::Branch4
        )
    }

    pub fn negate(self) -> Option<Opcode> {
        Some(match self {
            Opcode::Ifeq => Opcode::Ifne,
            Opcode::Ifne => Opcode::Ifeq,
            Opcode::Iflt => Opcode::Ifge,
            Opcode::Ifge => Opcode::Iflt,
            Opcode::Ifgt => Opcode::Ifle,
            Opcode::Ifle => Opcode::Ifgt,
            Opcode::IfIcmpeq => Opcode::IfIcmpne,
            Opcode::IfIcmpne => Opcode::IfIcmpeq,
            Opcode::IfIcmplt => Opcode::IfIcmpge,
            Opcode::IfIcmpge => Opcode::IfIcmplt,
            Opcode::IfIcmpgt => Opcode::IfIcmple,
            Opcode::IfIcmple => Opcode::IfIcmpgt,
            Opcode::IfAcmpeq => Opcode::IfAcmpne,
            Opcode::IfAcmpne => Opcode::IfAcmpeq,
            Opcode::Ifnull => Opcode::Ifnonnull,
            Opcode::Ifnonnull => Opcode::Ifnull,
            _ => return None,
        })
    }

    pub fn is_wideable(self) -> bool {
        matches!(self.format(), OperandFormat::Local | OperandFormat::Iinc)
    }

    pub fn local_slot_size(self) -> u8 {
        match self {
            Opcode::Lload
            | Opcode::Dload
            | Opcode::Lstore
            | Opcode::Dstore
            | Opcode::Lload0
            | Opcode::Lload1
            | Opcode::Lload2
            | Opcode::Lload3
            | Opcode::Dload0
            | Opcode::Dload1
            | Opcode::Dload2
            | Opcode::Dload3
            | Opcode::Lstore0
            | Opcode::Lstore1
            | Opcode::Lstore2
            | Opcode::Lstore3
            | Opcode::Dstore0
            | Opcode::Dstore1
            | Opcode::Dstore2
            | Opcode::Dstore3 => 2,
            _ => 1,
        }
    }

    pub fn implicit_local(self) -> Option<u16> {
        match self.code() {
            c @ 0x1a..=0x2d => Some(((c - 0x1a) % 4) as u16),
            c @ 0x3b..=0x4e => Some(((c - 0x3b) % 4) as u16),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_complete() {
        assert_eq!(Opcode::ALL.len(), 205);
        for (i, op) in Opcode::ALL.iter().enumerate() {
            assert_eq!(Opcode::from_u8(op.code()), Some(*op));
            if i <= 0xca {
                assert_eq!(op.code() as usize, i);
            }
        }
        assert_eq!(Opcode::from_u8(0xcb), None);
        assert_eq!(Opcode::Aload3.implicit_local(), Some(3));
        assert_eq!(Opcode::Istore0.implicit_local(), Some(0));
        assert_eq!(Opcode::Astore3.implicit_local(), Some(3));
    }
}
