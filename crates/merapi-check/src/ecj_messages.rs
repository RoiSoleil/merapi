use merapi_diag::MessageKey;

const fn ecj(code: &'static str, text: &'static str) -> MessageKey {
    MessageKey {
        code,
        merapi: text,
        javac: text,
        ecj: text,
        raw: "",
    }
}

pub const UNUSED_PRIVATE_FIELD: MessageKey =
    ecj("W4501", "The value of the field {0}.{1} is not used");
pub const UNUSED_PRIVATE_METHOD: MessageKey = ecj(
    "W4502",
    "The method {1}({2}) from the type {0} is never used locally",
);
pub const UNUSED_PRIVATE_CONSTRUCTOR: MessageKey =
    ecj("W4503", "The constructor {0}({1}) is never used locally");
pub const UNUSED_PRIVATE_TYPE: MessageKey = ecj("W4504", "The type {0} is never used locally");
pub const UNUSED_LOCAL: MessageKey =
    ecj("W4505", "The value of the local variable {0} is not used");
pub const UNUSED_IMPORT: MessageKey = ecj("W4506", "The import {0} is never used");
pub const LOCAL_HIDING_LOCAL: MessageKey = ecj(
    "W4507",
    "The local variable {0} is hiding another local variable defined in an enclosing scope",
);
pub const ARGUMENT_HIDING_LOCAL: MessageKey = ecj(
    "W4508",
    "The parameter {0} is hiding another local variable defined in an enclosing scope",
);
pub const LOCAL_HIDING_FIELD: MessageKey = ecj(
    "W4509",
    "The local variable {0} is hiding a field from type {1}",
);
pub const ARGUMENT_HIDING_FIELD: MessageKey =
    ecj("W4510", "The parameter {0} is hiding a field from type {1}");
pub const FIELD_HIDING_LOCAL: MessageKey = ecj(
    "W4511",
    "The field {0}.{1} is hiding another local variable defined in an enclosing scope",
);
pub const TYPE_PARAMETER_HIDING: MessageKey =
    ecj("W4513", "The type parameter {0} is hiding the type {1}");
pub const FIELD_HIDING_FIELD: MessageKey =
    ecj("W4512", "The field {0}.{1} is hiding a field from type {2}");
pub const UNSAFE_RAW_CONSTRUCTOR: MessageKey = ecj(
    "W4514",
    "Type safety: The constructor {0}({1}) belongs to the raw type {0}. References to generic type {2} should be parameterized",
);
pub const UNSAFE_RAW_METHOD: MessageKey = ecj(
    "W4515",
    "Type safety: The method {0}({1}) belongs to the raw type {2}. References to generic type {3} should be parameterized",
);
pub const DEAD_CODE: MessageKey = ecj("W4516", "Dead code");
