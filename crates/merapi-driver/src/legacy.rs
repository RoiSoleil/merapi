use merapi_check::messages as cm;
use merapi_diag::Diagnostic;
use merapi_syntax::messages as sm;

const JDK_17: &[(&str, &str)] = &[
    (
        "annotation.type.not.applicable",
        "annotation type not applicable to this kind of declaration",
    ),
    (
        "annotation.decl.not.allowed.here",
        "annotation type declaration not allowed here",
    ),
    (
        "default.allowed.in.intf.annotation.member",
        "default value only allowed in an annotation type declaration",
    ),
    (
        "duplicate.annotation.missing.container",
        "{0} is not a repeatable annotation type",
    ),
    (
        "invalid.repeatable.annotation.value.return",
        "containing annotation type ({0}) must declare an element named 'value' of type {2}",
    ),
    (
        "invalid.repeatable.annotation.elem.nondefault",
        "containing annotation type ({0}) does not have a default value for element {1}",
    ),
    (
        "invalid.repeatable.annotation.retention",
        "retention of containing annotation type ({0}) is shorter than the retention of repeatable annotation type ({2})",
    ),
    (
        "invalid.repeatable.annotation.not.documented",
        "repeatable annotation type ({1}) is @Documented while containing annotation type ({0}) is not",
    ),
    (
        "invalid.repeatable.annotation.not.inherited",
        "repeatable annotation type ({1}) is @Inherited while containing annotation type ({0}) is not",
    ),
    (
        "invalid.repeatable.annotation.incompatible.target",
        "containing annotation type ({0}) is applicable to more targets than repeatable annotation type ({1})",
    ),
    (
        "enum.cant.be.instantiated",
        "enum types may not be instantiated",
    ),
    ("enum.types.not.extensible", "enum types are not extensible"),
    (
        "intf.annotation.members.cant.have.params",
        "elements in annotation type declarations cannot declare formal parameters",
    ),
    (
        "intf.annotation.cant.have.type.params",
        "annotation type {0} cannot be generic",
    ),
    (
        "intf.annotation.members.cant.have.type.params",
        "elements in annotation type declarations cannot be generic methods",
    ),
    (
        "intf.annotation.member.clash",
        "annotation type {1} declares an element with the same name as method {0}",
    ),
    (
        "invalid.annotation.member.type",
        "invalid type for annotation type element",
    ),
    ("local.enum", "enum types must not be local"),
    ("not.annotation.type", "{0} is not an annotation type"),
    (
        "cant.inherit.from.sealed",
        "class is not allowed to extend sealed class: {0} (as it is not listed in its permits clause)",
    ),
];

pub(crate) fn jdk_17(d: &Diagnostic) -> Option<Diagnostic> {
    let mut out = d.clone();
    if d.key == sm::EXPECTED2
        && d.args.len() >= 2
        && d.args[0].contains(')')
        && d.args[1].contains(',')
    {
        out.key = sm::EXPECTED;
        return Some(out);
    }
    if d.key == cm::FEATURE_NOT_SUPPORTED_IN_SOURCE_PLURAL && d.args.iter().skip(1).eq(["17", "21"])
    {
        out.key = cm::PREVIEW_FEATURE_DISABLED_PLURAL;
        return Some(out);
    }
    if d.key == cm::CANT_ASSIGN_FINAL_FIELD && d.args.first().is_some_and(|k| k == "static final") {
        out.args[0] = "final".to_string();
        return Some(out);
    }
    let name = d.key.raw.strip_prefix("compiler.err.").unwrap_or_default();
    let name = name.split(':').next().unwrap_or_default();
    if let Some((_, text)) = JDK_17.iter().find(|(key, _)| *key == name) {
        out.key.javac = text;
        return Some(out);
    }
    let mut renamed = false;
    for arg in &mut out.args {
        if arg.contains("upper bounds: ") {
            *arg = arg.replace("upper bounds: ", "lower bounds: ");
            renamed = true;
        }
    }
    renamed.then_some(out)
}
