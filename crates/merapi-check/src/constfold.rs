use merapi_model::PrimitiveType;

use crate::ir::{BinaryOp, Const, UnaryOp};
use merapi_model::jstring;

fn int(b: bool) -> Const {
    Const::Int(b as i32)
}

pub fn binary(op: BinaryOp, operand: PrimitiveType, a: &Const, b: &Const) -> Option<Const> {
    use BinaryOp::*;
    Some(match (operand, a, b) {
        (PrimitiveType::Long, Const::Long(x), Const::Long(y)) => {
            let (x, y) = (*x, *y);
            match op {
                Add => Const::Long(x.wrapping_add(y)),
                Sub => Const::Long(x.wrapping_sub(y)),
                Mul => Const::Long(x.wrapping_mul(y)),
                Div if y == 0 => return None,
                Div => Const::Long(x.wrapping_div(y)),
                Rem if y == 0 => return None,
                Rem => Const::Long(x.wrapping_rem(y)),
                And => Const::Long(x & y),
                Or => Const::Long(x | y),
                Xor => Const::Long(x ^ y),
                Eq => int(x == y),
                Ne => int(x != y),
                Lt => int(x < y),
                Le => int(x <= y),
                Gt => int(x > y),
                Ge => int(x >= y),
                Shl | Shr | Ushr => return None,
            }
        }
        (PrimitiveType::Long, Const::Long(x), Const::Int(y)) => {
            let (x, s) = (*x, (*y & 63) as u32);
            match op {
                Shl => Const::Long(x.wrapping_shl(s)),
                Shr => Const::Long(x.wrapping_shr(s)),
                Ushr => Const::Long(((x as u64) >> s) as i64),
                _ => return None,
            }
        }
        (PrimitiveType::Float, Const::Float(x), Const::Float(y)) => {
            let (x, y) = (*x, *y);
            match op {
                Add => Const::Float(x + y),
                Sub => Const::Float(x - y),
                Mul => Const::Float(x * y),
                Div => Const::Float(x / y),
                Rem => Const::Float(x % y),
                Eq => int(x == y),
                Ne => int(x != y),
                Lt => int(x < y),
                Le => int(x <= y),
                Gt => int(x > y),
                Ge => int(x >= y),
                _ => return None,
            }
        }
        (PrimitiveType::Double, Const::Double(x), Const::Double(y)) => {
            let (x, y) = (*x, *y);
            match op {
                Add => Const::Double(x + y),
                Sub => Const::Double(x - y),
                Mul => Const::Double(x * y),
                Div => Const::Double(x / y),
                Rem => Const::Double(x % y),
                Eq => int(x == y),
                Ne => int(x != y),
                Lt => int(x < y),
                Le => int(x <= y),
                Gt => int(x > y),
                Ge => int(x >= y),
                _ => return None,
            }
        }
        (_, Const::Int(x), Const::Int(y)) => {
            let (x, y) = (*x, *y);
            match op {
                Add => Const::Int(x.wrapping_add(y)),
                Sub => Const::Int(x.wrapping_sub(y)),
                Mul => Const::Int(x.wrapping_mul(y)),
                Div if y == 0 => return None,
                Div => Const::Int(x.wrapping_div(y)),
                Rem if y == 0 => return None,
                Rem => Const::Int(x.wrapping_rem(y)),
                Shl => Const::Int(x.wrapping_shl((y & 31) as u32)),
                Shr => Const::Int(x.wrapping_shr((y & 31) as u32)),
                Ushr => Const::Int(((x as u32) >> (y & 31) as u32) as i32),
                And => Const::Int(x & y),
                Or => Const::Int(x | y),
                Xor => Const::Int(x ^ y),
                Eq => int(x == y),
                Ne => int(x != y),
                Lt => int(x < y),
                Le => int(x <= y),
                Gt => int(x > y),
                Ge => int(x >= y),
            }
        }
        _ => return None,
    })
}

pub fn unary(op: UnaryOp, value: &Const) -> Option<Const> {
    Some(match (op, value) {
        (UnaryOp::Plus, c) => c.clone(),
        (UnaryOp::Neg, Const::Int(v)) => Const::Int(v.wrapping_neg()),
        (UnaryOp::Neg, Const::Long(v)) => Const::Long(v.wrapping_neg()),
        (UnaryOp::Neg, Const::Float(v)) => Const::Float(-v),
        (UnaryOp::Neg, Const::Double(v)) => Const::Double(-v),
        (UnaryOp::BitNot, Const::Int(v)) => Const::Int(!v),
        (UnaryOp::BitNot, Const::Long(v)) => Const::Long(!v),
        _ => return None,
    })
}

pub fn convert(value: &Const, to: PrimitiveType) -> Option<Const> {
    let (i, l, f, d) = match value {
        Const::Int(v) => (*v, *v as i64, *v as f32, *v as f64),
        Const::Long(v) => (*v as i32, *v, *v as f32, *v as f64),
        Const::Float(v) => (*v as i32, *v as i64, *v, *v as f64),
        Const::Double(v) => (*v as i32, *v as i64, *v as f32, *v),
        Const::String(_) => return None,
    };
    Some(match to {
        PrimitiveType::Boolean => value.clone(),
        PrimitiveType::Byte => Const::Int(i as i8 as i32),
        PrimitiveType::Short => Const::Int(i as i16 as i32),
        PrimitiveType::Char => Const::Int(i as u16 as i32),
        PrimitiveType::Int => Const::Int(i),
        PrimitiveType::Long => Const::Long(l),
        PrimitiveType::Float => Const::Float(f),
        PrimitiveType::Double => Const::Double(d),
    })
}

pub fn to_java_string(value: &Const, prim: Option<PrimitiveType>) -> Vec<u16> {
    let text = match (value, prim) {
        (Const::String(s), _) => return s.to_vec(),
        (Const::Int(v), Some(PrimitiveType::Boolean)) => {
            if *v != 0 { "true" } else { "false" }.to_string()
        }
        (Const::Int(v), Some(PrimitiveType::Char)) => return vec![*v as u16],
        (Const::Int(v), _) => v.to_string(),
        (Const::Long(v), _) => v.to_string(),
        (Const::Float(v), _) => jstring::float_to_string(*v),
        (Const::Double(v), _) => jstring::double_to_string(*v),
    };
    text.encode_utf16().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_semantics() {
        let int = PrimitiveType::Int;
        assert_eq!(
            binary(BinaryOp::Add, int, &Const::Int(i32::MAX), &Const::Int(1)),
            Some(Const::Int(i32::MIN))
        );
        assert_eq!(
            binary(BinaryOp::Div, int, &Const::Int(1), &Const::Int(0)),
            None
        );
        assert_eq!(
            binary(BinaryOp::Div, int, &Const::Int(i32::MIN), &Const::Int(-1)),
            Some(Const::Int(i32::MIN))
        );
        assert_eq!(
            binary(BinaryOp::Shl, int, &Const::Int(1), &Const::Int(33)),
            Some(Const::Int(2))
        );
        assert_eq!(
            binary(BinaryOp::Ushr, int, &Const::Int(-1), &Const::Int(28)),
            Some(Const::Int(15))
        );
        assert_eq!(
            binary(
                BinaryOp::Shr,
                PrimitiveType::Long,
                &Const::Long(-16),
                &Const::Int(2)
            ),
            Some(Const::Long(-4))
        );
    }

    #[test]
    fn conversions() {
        assert_eq!(
            convert(&Const::Int(300), PrimitiveType::Byte),
            Some(Const::Int(44))
        );
        assert_eq!(
            convert(&Const::Double(f64::NAN), PrimitiveType::Int),
            Some(Const::Int(0))
        );
        assert_eq!(
            convert(&Const::Double(1e20), PrimitiveType::Long),
            Some(Const::Long(i64::MAX))
        );
        assert_eq!(
            convert(&Const::Int(-1), PrimitiveType::Char),
            Some(Const::Int(65535))
        );
    }

    #[test]
    fn strings() {
        assert_eq!(
            String::from_utf16_lossy(&to_java_string(
                &Const::Int(1),
                Some(PrimitiveType::Boolean)
            )),
            "true"
        );
        assert_eq!(
            String::from_utf16_lossy(&to_java_string(&Const::Int(65), Some(PrimitiveType::Char))),
            "A"
        );
        assert_eq!(
            String::from_utf16_lossy(&to_java_string(&Const::Double(1.5), None)),
            "1.5"
        );
    }
}
