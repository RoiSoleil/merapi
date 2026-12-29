use std::fmt::Write;

use merapi_check::ir::{ClassUnit, Const};
use merapi_check::jstring::{double_to_string, float_to_string};
use merapi_model::{ClassId, ConstValue, Flags, Model, Nesting};

fn encode_char(unit: u16) -> String {
    format!("_{unit:05x}")
}

#[derive(Clone, Copy)]
enum Encoder {
    Class,
    FieldStub,
    Jni,
}

fn encode(name: &str, kind: Encoder) -> String {
    let mut out = String::with_capacity(name.len());
    for unit in name.encode_utf16() {
        let ch = if unit < 0x80 {
            unit as u8 as char
        } else {
            '\u{0}'
        };
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            continue;
        }
        match (kind, ch) {
            (Encoder::Class, '.' | '_') => out.push('_'),
            (Encoder::Class, '$') => out.push_str("__"),
            (Encoder::Jni, '/' | '.') => out.push('_'),
            (Encoder::Jni, '_') => out.push_str("_1"),
            (Encoder::Jni, ';') => out.push_str("_2"),
            (Encoder::Jni, '[') => out.push_str("_3"),
            (Encoder::FieldStub, '_') => out.push('_'),
            _ => out.push_str(&encode_char(unit)),
        }
    }
    out
}

fn local(model: &Model, class: ClassId) -> bool {
    let mut c = class;
    for _ in 0..64 {
        match model.complete(c).map(|i| i.nesting) {
            Ok(Nesting::Member { outer }) => c = outer,
            Ok(Nesting::Local { .. } | Nesting::Anonymous { .. }) => return true,
            _ => return false,
        }
    }
    false
}

fn qualified(model: &Model, class: ClassId) -> String {
    let flat = model.class_name(class).as_str().replace('/', ".");
    if let Ok(Nesting::Member { outer }) = model.complete(class).map(|i| i.nesting) {
        let outer_flat = model.class_name(outer).as_str().replace('/', ".");
        if let Some(simple) = flat.strip_prefix(&format!("{outer_flat}$")) {
            return format!("{}.{simple}", qualified(model, outer));
        }
    }
    flat
}

fn split_descriptor(descriptor: &str) -> (Vec<&str>, &str) {
    let inner = descriptor.strip_prefix('(').unwrap_or(descriptor);
    let (params, ret) = inner.split_once(')').unwrap_or((inner, "V"));
    let bytes = params.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let begin = i;
        while bytes[i] == b'[' {
            i += 1;
        }
        if bytes[i] == b'L' {
            while i < bytes.len() && bytes[i] != b';' {
                i += 1;
            }
        }
        i += 1;
        out.push(&params[begin..i.min(params.len())]);
    }
    (out, ret)
}

fn qualified_descriptor(model: &Model, part: &str) -> String {
    let dims = part.len() - part.trim_start_matches('[').len();
    let element = &part[dims..];
    match element.strip_prefix('L').and_then(|e| e.strip_suffix(';')) {
        Some(name) => {
            let shown = match model.find(name) {
                Some(c) => qualified(model, c).replace('.', "/"),
                None => name.to_string(),
            };
            format!("{}L{shown};", "[".repeat(dims))
        }
        None => part.to_string(),
    }
}

fn subclass_of(model: &Model, class: ClassId, name: &str) -> bool {
    let mut current = Some(class);
    for _ in 0..256 {
        let Some(c) = current else {
            return false;
        };
        if model.class_name(c).as_str() == name {
            return true;
        }
        current = model.complete(c).ok().and_then(|i| i.superclass_id());
    }
    false
}

fn jni_type(model: &Model, part: &str) -> &'static str {
    let bytes = part.as_bytes();
    if bytes[0] == b'[' {
        return match bytes[1] {
            b'Z' => "jbooleanArray",
            b'B' => "jbyteArray",
            b'C' => "jcharArray",
            b'S' => "jshortArray",
            b'I' => "jintArray",
            b'J' => "jlongArray",
            b'F' => "jfloatArray",
            b'D' => "jdoubleArray",
            _ => "jobjectArray",
        };
    }
    match bytes[0] {
        b'V' => "void",
        b'Z' => "jboolean",
        b'B' => "jbyte",
        b'C' => "jchar",
        b'S' => "jshort",
        b'I' => "jint",
        b'J' => "jlong",
        b'F' => "jfloat",
        b'D' => "jdouble",
        _ => {
            let name = &part[1..part.len() - 1];
            if name == "java/lang/String" {
                return "jstring";
            }
            match model.find(name) {
                Some(c) if subclass_of(model, c, "java/lang/Throwable") => "jthrowable",
                Some(c) if subclass_of(model, c, "java/lang/Class") => "jclass",
                _ => "jobject",
            }
        }
    }
}

enum Value {
    Int(i64),
    Float(f32),
    Double(f64),
}

fn define(kind: u8, value: Value) -> Option<String> {
    Some(match (kind, value) {
        (b'Z', Value::Int(v)) => if v != 0 { "1L" } else { "0L" }.to_string(),
        (b'B' | b'S' | b'I', Value::Int(v)) => format!("{v}L"),
        (b'J', Value::Int(v)) => {
            if cfg!(windows) {
                format!("{v}i64")
            } else {
                format!("{v}LL")
            }
        }
        (b'C', Value::Int(v)) => format!("{}L", v & 0xffff),
        (b'F', Value::Float(f)) if f.is_infinite() => {
            format!("{}Inff", if f < 0.0 { "-" } else { "" })
        }
        (b'F', Value::Float(f)) => format!("{}f", float_to_string(f)),
        (b'D', Value::Double(d)) if d.is_infinite() => {
            format!("{}InfD", if d < 0.0 { "-" } else { "" })
        }
        (b'D', Value::Double(d)) => double_to_string(d),
        _ => return None,
    })
}

fn unit_value(c: &Const) -> Option<Value> {
    Some(match c {
        Const::Int(v) => Value::Int(i64::from(*v)),
        Const::Long(v) => Value::Int(*v),
        Const::Float(v) => Value::Float(*v),
        Const::Double(v) => Value::Double(*v),
        Const::String(_) => return None,
    })
}

fn model_value(c: &ConstValue) -> Option<Value> {
    Some(match c {
        ConstValue::Int(v) => Value::Int(i64::from(*v)),
        ConstValue::Long(v) => Value::Int(*v),
        ConstValue::Float(v) => Value::Float(*v),
        ConstValue::Double(v) => Value::Double(*v),
        _ => return None,
    })
}

pub fn needs_header(
    model: &Model,
    unit: &ClassUnit,
    units: &[&ClassUnit],
    native: Option<ClassId>,
    check_all: bool,
) -> bool {
    if !check_all {
        return has_native(model, unit, native);
    }
    if unit.flags.contains(Flags::SYNTHETIC) || local(model, unit.class) {
        return false;
    }
    let outermost = |class| merapi_check::outermost_class(model, class);
    units
        .iter()
        .any(|u| outermost(u.class) == outermost(unit.class) && has_native(model, u, native))
}

fn has_native(model: &Model, unit: &ClassUnit, native: Option<ClassId>) -> bool {
    if unit.flags.contains(Flags::SYNTHETIC) || local(model, unit.class) {
        return false;
    }
    unit.methods.iter().any(|m| m.flags.contains(Flags::NATIVE))
        || native.is_some_and(|n| {
            unit.annotations
                .members
                .iter()
                .any(|m| m.decl.iter().any(|a| a.ty == n))
        })
}

pub fn file_name(model: &Model, unit: &ClassUnit) -> String {
    format!(
        "{}.h",
        model
            .class_name(unit.class)
            .as_str()
            .replace(['/', '.', '$'], "_")
    )
}

pub fn header(model: &Model, unit: &ClassUnit, units: &[&ClassUnit]) -> String {
    let cname = encode(&qualified(model, unit.class), Encoder::Class);
    let mut out = String::new();
    out.push_str("/* DO NOT EDIT THIS FILE - it is machine generated */\n");
    out.push_str("#include <jni.h>\n");
    let _ = writeln!(out, "/* Header for class {cname} */\n");
    let _ = writeln!(out, "#ifndef _Included_{cname}");
    let _ = writeln!(out, "#define _Included_{cname}");
    out.push_str("#ifdef __cplusplus\nextern \"C\" {\n#endif\n");
    let mut chain = Vec::new();
    let mut current = Some(unit.class);
    while let Some(c) = current {
        if chain.contains(&c) || chain.len() > 256 {
            break;
        }
        chain.push(c);
        current = model.complete(c).ok().and_then(|i| i.superclass_id());
    }
    chain.reverse();
    for c in chain {
        let mut defines = Vec::new();
        if let Some(u) = units.iter().find(|u| u.class == c) {
            for f in &u.fields {
                if f.flags.contains(Flags::STATIC)
                    && f.flags.contains(Flags::FINAL)
                    && let Some(v) = f.constant.as_ref().and_then(unit_value)
                {
                    defines.push((f.name.to_string(), f.descriptor.as_str().as_bytes()[0], v));
                }
            }
        } else if let Ok(info) = model.complete(c) {
            for f in info.fields.iter() {
                if f.flags.contains(Flags::STATIC)
                    && f.flags.contains(Flags::FINAL)
                    && let Some(v) = f.constant.as_ref().and_then(model_value)
                {
                    defines.push((f.name.to_string(), f.descriptor.as_str().as_bytes()[0], v));
                }
            }
        }
        for (name, kind, value) in defines {
            if let Some(text) = define(kind, value) {
                let fname = encode(&name, Encoder::FieldStub);
                let _ = writeln!(out, "#undef {cname}_{fname}");
                let _ = writeln!(out, "#define {cname}_{fname} {text}");
            }
        }
    }
    let natives: Vec<_> = unit
        .methods
        .iter()
        .filter(|m| m.flags.contains(Flags::NATIVE))
        .collect();
    for m in &natives {
        let name = m.name.as_str();
        let overloaded = natives.iter().filter(|o| o.name.as_str() == name).count() > 1;
        let (params, ret) = split_descriptor(m.descriptor.as_str());
        let signature: String = params
            .iter()
            .map(|p| qualified_descriptor(model, p))
            .collect();
        out.push_str("/*\n");
        let _ = writeln!(out, " * Class:     {cname}");
        let _ = writeln!(out, " * Method:    {}", encode(name, Encoder::FieldStub));
        let _ = writeln!(
            out,
            " * Signature: ({signature}){}",
            qualified_descriptor(model, ret)
        );
        out.push_str(" */\n");
        let mut jni = format!(
            "Java_{}_{}",
            encode(model.class_name(unit.class).as_str(), Encoder::Jni),
            encode(name, Encoder::Jni)
        );
        if overloaded {
            let flat: String = params.concat();
            let _ = write!(jni, "__{}", encode(&flat, Encoder::Jni));
        }
        let _ = writeln!(out, "JNIEXPORT {} JNICALL {jni}", jni_type(model, ret));
        let receiver = if m.flags.contains(Flags::STATIC) {
            "jclass"
        } else {
            "jobject"
        };
        out.push_str("  (JNIEnv *, ");
        out.push_str(receiver);
        for p in &params {
            out.push_str(", ");
            out.push_str(jni_type(model, p));
        }
        out.push_str(");\n\n");
    }
    out.push_str("#ifdef __cplusplus\n}\n#endif\n#endif\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoders() {
        assert_eq!(encode("p.Outer$In_ner", Encoder::Class), "p_Outer__In_ner");
        assert_eq!(
            encode("p/Outer$In_ner", Encoder::Jni),
            "p_Outer_00024In_1ner"
        );
        assert_eq!(
            encode("[Ljava/lang/String;I", Encoder::Jni),
            "_3Ljava_lang_String_2I"
        );
        assert_eq!(encode("a$b_c", Encoder::FieldStub), "a_00024b_c");
        assert_eq!(
            split_descriptor("([I[[Ljava/lang/String;JZ)V").0,
            vec!["[I", "[[Ljava/lang/String;", "J", "Z"]
        );
    }
}
