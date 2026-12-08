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
