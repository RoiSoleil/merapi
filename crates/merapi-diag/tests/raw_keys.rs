use std::path::Path;

const PLAIN_TEXT: &[&str] = &[
    "INVALID_FLAG",
    "FILE_NOT_FOUND",
    "REQUIRES_ARGUMENT",
    "UNMATCHED_QUOTE",
    "INVALID_MODE",
    "NOT_IMPLEMENTED",
    "NO_JDK",
    "RELEASE_NOT_SUPPORTED",
    "CODEGEN_FAILED",
    "RELEASE_OPTION_CONFLICT",
    "INVALID_SOURCE",
    "INVALID_TARGET",
    "JVM_UNAVAILABLE",
    "JAVAC_FALLBACK",
    "NATIVE_HEADER_COLLISION",
    "COUNT_ERROR_RECOMPILE",
    "COUNT_WARN_RECOMPILE",
    "HIERARCHY_CIRCULARITY_SELF_REFERENCE",
    "HIERARCHY_CIRCULARITY",
    "HIERARCHY_HAS_PROBLEMS",
    "INSERT_SEMI_TO_COMPLETE_COMPILATION_UNIT",
    "INSERT_IDENT_TO_COMPLETE_METHOD_HEADER_NAME",
    "INSERT_PAREN_TO_COMPLETE_METHOD_DECLARATION",
    "INSERT_SEMI_TO_COMPLETE_CLASS_MEMBER_DECLARATION",
    "INSERT_SEMI_TO_COMPLETE_CLASS_BODY_DECLARATIONS",
    "INSERT_SEMI_TO_COMPLETE_METHOD_DECLARATION",
    "INSERT_PAREN_TO_COMPLETE_ANNOTATION_METHOD_HEADER",
    "INSERT_SEMI_TO_COMPLETE_ANNOTATION_TYPE_MEMBER_DECLARATION",
    "INSERT_SEMI_TO_COMPLETE_FIELD_DECLARATION",
    "SEALED_INVALID_MODIFIERS_TOKEN",
    "INSERT_SEMI_TO_COMPLETE_IMPLICITLY_DECLARED_CLASS_BODY",
    "MISPLACED_CONSTRUCTS",
    "EXPECTED_AFTER_THIS_TOKEN",
    "DELETE_THIS_TOKEN",
    "INVALID_VARIABLE_INITIALIZER",
    "INSERT_RBRACE_TO_COMPLETE_ARRAY_INITIALIZER",
    "INSERT_TO_COMPLETE",
    "INSERT_CLOSING_SCOPE",
    "INSERT_RPAREN_TO_COMPLETE",
    "ILLEGAL_MODIFIERS_FOR_ELIDED_TYPE",
    "TYPE_ANNOTATIONS_ILLEGAL_HERE",
    "INVALID_TOKEN",
    "EXPECTED_INSTEAD_TOKENS",
    "DELETE_TOKENS",
    "INSERT_PAREN_TO_COMPLETE_CTOR_DECLARATION",
    "INSERT_VAR_DECL_ID_TO_COMPLETE_SINGLE_VAR_DECLARATOR",
    "INSERT_GT_TO_COMPLETE_REFERENCE_TYPE1",
    "INSERT_VAR_DECLARATORS_TO_COMPLETE_LOCAL_VAR_DECL",
    "INSERT_PAREN_TO_COMPLETE_MODIFIERS",
    "PERMITTED_TYPE_OUTSIDE_OF_MODULE",
    "PERMITTED_TYPE_OUTSIDE_OF_PACKAGE",
    "TYPE_NOT_ACCESSIBLE",
    "ILLEGAL_MODIFIER_FOR_ENUM",
    "ILLEGAL_MODIFIER_FOR_MEMBER_ENUM",
    "ILLEGAL_MODIFIER_FOR_LOCAL_ENUM",
    "ILLEGAL_MODIFIER_FOR_RECORD",
    "ILLEGAL_MODIFIER_FOR_INNER_RECORD",
    "ILLEGAL_MODIFIER_FOR_LOCAL_RECORD",
    "ILLEGAL_MODIFIER_FOR_LOCAL_CLASS",
    "ILLEGAL_MODIFIER_FOR_LOCAL_INTERFACE",
    "ILLEGAL_MODIFIER_COMBINATION_FOR_TYPE",
    "SEALED_BEFORE_ANNOTATION_TOKEN",
    "NON_SEALED_BEFORE_ANNOTATION_TOKENS",
    "MISPLACED_PACKAGE_TOKEN",
    "MISSING_TYPE_IN_METHOD",
    "MISSING_TYPE_IN_CONSTRUCTOR",
    "ILLEGAL_TYPE_ANNOTATIONS_IN_STATIC_MEMBER_ACCESS",
    "MISSING_TYPE_IN_LAMBDA",
    "INDIRECTLY_REFERENCED_MISSING_TYPE",
    "ECJ_INDIRECT_CLASS_FILES",
    "LOCAL_TYPE_MAY_NOT_HAVE_SEALED_SUPERTYPE",
    "ANONYMOUS_CLASS_CANNOT_SUBCLASS_SEALED_TYPE",
    "SUPER_TYPE_USING_WILDCARD",
    "ANONYMOUS_CLASS_CANNOT_SUBCLASS_FINAL_TYPE",
    "MISSING_TYPE_FOR_INFERENCE",
    "BOUND_MISMATCH_METHOD",
    "BOUND_MISMATCH_CONSTRUCTOR",
    "BOUND_CANNOT_BE_ARRAY",
    "LAMBDA_PARAMETER_TYPE_MISMATCHED",
    "INCOMPATIBLE_LAMBDA_PARAMETER_TYPE",
    "ILLEGAL_ACCESS_FROM_TYPE_VARIABLE",
    "UNSAFE_RAW_GENERIC_CONSTRUCTOR",
    "UNSAFE_RAW_GENERIC_METHOD",
    "UNSAFE_RAW_FIELD_ASSIGNMENT",
    "PARAMETERIZED_THROWS_TYPE",
    "ABSTRACT_METHODS_IN_CONCRETE_CLASS",
    "ABSTRACT_METHOD_IN_ABSTRACT_CLASS",
    "ILLEGAL_ABSTRACT_MODIFIER_COMBINATION_FOR_METHOD",
    "ILLEGAL_MODIFIER_FOR_METHOD",
    "ILLEGAL_MODIFIER_FOR_CONSTRUCTOR",
    "ILLEGAL_MODIFIER_FOR_ENUM_CONSTRUCTOR",
    "ILLEGAL_VISIBILITY_MODIFIER_COMBINATION_FOR_METHOD",
    "ENUM_CONSTANT_CANNOT_DEFINE_ABSTRACT_METHOD",
    "ABSTRACT_METHOD_IN_ENUM",
    "ENUM_ABSTRACT_METHOD_MUST_BE_IMPLEMENTED",
    "ILLEGAL_STRICTFP_FOR_ABSTRACT_INTERFACE_METHOD",
    "ILLEGAL_MODIFIER_COMBINATION_FOR_INTERFACE_METHOD",
    "ILLEGAL_MODIFIER_COMBINATION_FOR_PRIVATE_INTERFACE_METHOD",
    "ILLEGAL_MODIFIER_FOR_INTERFACE_METHOD",
    "ILLEGAL_MODIFIER_FOR_INTERFACE_METHOD_18",
    "ECJ_SAFE_VARARGS_RECORD_COMPONENT",
    "NATIVE_METHODS_CANNOT_BE_STRICTFP",
    "AMBIGUOUS_TYPE",
    "ECJ_TYPE_ARGUMENTS_NOT_ALLOWED_HERE",
    "ECJ_DESCRIPTOR_NOT_VISIBLE",
];

const PASS_THROUGH: &[&str] = &["HOST_MESSAGE"];

const CATALOGS: &[&str] = &[
    "../merapi-diag/src/messages.rs",
    "../merapi-syntax/src/messages.rs",
    "../merapi-check/src/messages.rs",
    "../merapi-check/src/lint_messages.rs",
];

#[test]
fn every_message_has_a_javac_key_unless_printed_as_text() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut keys = 0;
    let mut problems = Vec::new();
    for catalog in CATALOGS {
        let text = std::fs::read_to_string(root.join(catalog)).unwrap();
        for item in text.split("pub const ").skip(1) {
            let Some((name, rest)) = item.split_once(": MessageKey = MessageKey {") else {
                continue;
            };
            keys += 1;
            let Some(raw) = rest.split_once("raw: \"").map(|(_, r)| r) else {
                problems.push(format!("{name}: no raw template"));
                continue;
            };
            let empty = raw.starts_with('"');
            let text_only = PLAIN_TEXT.contains(&name);
            if empty && !text_only {
                problems.push(format!("{name}: empty raw template"));
            } else if !empty && text_only {
                problems.push(format!(
                    "{name}: listed as plain text but has a raw template"
                ));
            } else if PASS_THROUGH.contains(&name) {
                if !raw.starts_with("{0}\"") {
                    problems.push(format!("{name}: raw template is not passed through"));
                }
            } else if !empty && !raw.starts_with("compiler.") {
                problems.push(format!("{name}: raw template is not a compiler.* key"));
            }
        }
    }
    assert!(keys > 500, "only {keys} message keys found");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
