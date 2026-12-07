use merapi_diag::MessageKey;

pub const REDUNDANT_CAST: MessageKey = MessageKey {
    code: "W4001",
    merapi: "redundant cast to `{0}`",
    javac: "redundant cast to {0}",
    ecj: "Unnecessary cast to type {0}",
};

pub const STATIC_NOT_QUALIFIED_BY_TYPE: MessageKey = MessageKey {
    code: "W4002",
    merapi: "static {0} should be qualified by type name `{1}` instead of by an expression",
    javac: "static {0} should be qualified by type name, {1}, instead of by an expression",
    ecj: "The static {0} should be accessed in a static way",
};

pub const STATIC_NOT_QUALIFIED_BY_TYPE2: MessageKey = MessageKey {
    code: "W4003",
    merapi: "static {0} should not be used as a member of an anonymous class",
    javac: "static {0} should not be used as a member of an anonymous class",
    ecj: "The static {0} should be accessed in a static way",
};

pub const DIV_ZERO: MessageKey = MessageKey {
    code: "W4004",
    merapi: "division by zero",
    javac: "division by zero",
    ecj: "Division by zero",
};

pub const EMPTY_IF: MessageKey = MessageKey {
    code: "W4005",
    merapi: "empty statement after `if`",
    javac: "empty statement after if",
    ecj: "Empty control-flow statement",
};

pub const POSSIBLE_FALL_THROUGH: MessageKey = MessageKey {
    code: "W4006",
    merapi: "possible fall-through into case",
    javac: "possible fall-through into case",
    ecj: "Switch case may be entered by falling through previous case",
};

pub const FINALLY_CANNOT_COMPLETE: MessageKey = MessageKey {
    code: "W4007",
    merapi: "`finally` clause cannot complete normally",
    javac: "finally clause cannot complete normally",
    ecj: "finally block does not complete normally",
};

pub const MISSING_DEPRECATED_ANNOTATION: MessageKey = MessageKey {
    code: "W4008",
    merapi: "deprecated item is not annotated with `@Deprecated`",
    javac: "deprecated item is not annotated with @Deprecated",
    ecj: "The deprecated item should be annotated with @Deprecated",
};

pub const DEPRECATED_ANNOTATION_HAS_NO_EFFECT: MessageKey = MessageKey {
    code: "W4009",
    merapi: "`@Deprecated` annotation has no effect on this {0} declaration",
    javac: "@Deprecated annotation has no effect on this {0} declaration",
    ecj: "@Deprecated annotation has no effect on this {0} declaration",
};

pub const OVERRIDE_EQUALS_BUT_NOT_HASHCODE: MessageKey = MessageKey {
    code: "W4010",
    merapi: "class `{0}` overrides `equals`, but neither it nor any superclass overrides `hashCode`",
    javac: "Class {0} overrides equals, but neither it nor any superclass overrides hashCode method",
    ecj: "The type {0} should also implement hashCode() since it overrides Object.equals()",
};

pub const OVERRIDE_VARARGS_MISSING: MessageKey = MessageKey {
    code: "W4011",
    merapi: "{0}; overridden method has no `...`",
    javac: "{0}; overridden method has no '...'",
    ecj: "{0}; overridden method has no '...'",
};

pub const OVERRIDE_VARARGS_EXTRA: MessageKey = MessageKey {
    code: "W4012",
    merapi: "{0}; overriding method is missing `...`",
    javac: "{0}; overriding method is missing '...'",
    ecj: "{0}; overriding method is missing '...'",
};

pub const MISSING_SVUID: MessageKey = MessageKey {
    code: "W4013",
    merapi: "serializable class `{0}` has no definition of `serialVersionUID`",
    javac: "serializable class {0} has no definition of serialVersionUID",
    ecj: "The serializable class {0} does not declare a static final serialVersionUID field of type long",
};

pub const CONSTANT_SVUID: MessageKey = MessageKey {
    code: "W4014",
    merapi: "`serialVersionUID` must be constant in class `{0}`",
    javac: "serialVersionUID must be constant in class {0}",
    ecj: "serialVersionUID must be constant in class {0}",
};

pub const IMPROPER_SVUID: MessageKey = MessageKey {
    code: "W4015",
    merapi: "`serialVersionUID` must be declared `static final` in class `{0}`",
    javac: "serialVersionUID must be declared static final in class {0}",
    ecj: "serialVersionUID must be declared static final in class {0}",
};

pub const LONG_SVUID: MessageKey = MessageKey {
    code: "W4016",
    merapi: "`serialVersionUID` must be of type `long` in class `{0}`",
    javac: "serialVersionUID must be of type long in class {0}",
    ecj: "serialVersionUID must be of type long in class {0}",
};

pub const VARARGS_UNSAFE_USE_VARARGS_PARAM: MessageKey = MessageKey {
    code: "W4017",
    merapi: "varargs method could cause heap pollution from non-reifiable varargs parameter `{0}`",
    javac: "Varargs method could cause heap pollution from non-reifiable varargs parameter {0}",
    ecj: "Type safety: Potential heap pollution via varargs parameter {0}",
};

pub const VARARGS_REDUNDANT_TRUSTME_ANNO: MessageKey = MessageKey {
    code: "W4018",
    merapi: "redundant `{0}` annotation: {1}",
    javac: "Redundant {0} annotation. {1}",
    ecj: "Redundant {0} annotation. {1}",
};

pub const TRY_EXPLICIT_CLOSE_CALL: MessageKey = MessageKey {
    code: "W4019",
    merapi: "explicit call to `close()` on an auto-closeable resource",
    javac: "explicit call to close() on an auto-closeable resource",
    ecj: "explicit call to close() on an auto-closeable resource",
};

pub const TRY_RESOURCE_NOT_REFERENCED: MessageKey = MessageKey {
    code: "W4020",
    merapi: "auto-closeable resource `{0}` is never referenced in the body of its `try` statement",
    javac: "auto-closeable resource {0} is never referenced in body of corresponding try statement",
    ecj: "auto-closeable resource {0} is never referenced in body of corresponding try statement",
};

pub const TRY_RESOURCE_THROWS_INTERRUPTED_EXC: MessageKey = MessageKey {
    code: "W4021",
    merapi: "auto-closeable resource `{0}` has a member method `close()` that could throw `InterruptedException`",
    javac: "auto-closeable resource {0} has a member method close() that could throw InterruptedException",
    ecj: "auto-closeable resource {0} has a member method close() that could throw InterruptedException",
};

pub const TRY_RESOURCE_CAN_THROW_INTERRUPTED_EXC: MessageKey = MessageKey {
    code: "W4031",
    merapi: "`close()` method can throw `InterruptedException` in auto-closeable class `{0}`",
    javac: "close() method can throw InterruptedException in auto-closeable class {0}",
    ecj: "close() method can throw InterruptedException in auto-closeable class {0}",
};

pub const MISSING_EXPLICIT_CTOR: MessageKey = MessageKey {
    code: "W4032",
    merapi: "class `{0}` in exported package `{1}` declares no explicit constructors, thereby exposing a default constructor to clients of module `{2}`",
    javac: "class {0} in exported package {1} declares no explicit constructors, thereby exposing a default constructor to clients of module {2}",
    ecj: "class {0} in exported package {1} declares no explicit constructors, thereby exposing a default constructor to clients of module {2}",
};

pub const POSSIBLE_LOSS_OF_PRECISION: MessageKey = MessageKey {
    code: "W4022",
    merapi: "implicit cast from `{0}` to `{1}` in compound assignment is possibly lossy",
    javac: "implicit cast from {0} to {1} in compound assignment is possibly lossy",
    ecj: "implicit cast from {0} to {1} in compound assignment is possibly lossy",
};

pub const BIT_SHIFT_OUT_OF_RANGE: MessageKey = MessageKey {
    code: "W4024",
    merapi: "shifting `{0}` by {1} bits is equivalent to shifting by {2} bit(s)",
    javac: "shifting {0} by {1} bits is equivalent to shifting by {2} bit(s)",
    ecj: "shifting {0} by {1} bits is equivalent to shifting by {2} bit(s)",
};

pub const EXTERNALIZABLE_MISSING_PUBLIC_NO_ARG_CTOR: MessageKey = MessageKey {
    code: "W4025",
    merapi: "an `Externalizable` class needs a public no-arg constructor",
    javac: "an Externalizable class needs a public no-arg constructor",
    ecj: "an Externalizable class needs a public no-arg constructor",
};

pub const SERIALIZABLE_MISSING_ACCESS_NO_ARG_CTOR: MessageKey = MessageKey {
    code: "W4026",
    merapi: "cannot access a no-arg constructor in the first non-serializable superclass `{0}`",
    javac: "cannot access a no-arg constructor in first non-serializable superclass {0}",
    ecj: "cannot access a no-arg constructor in first non-serializable superclass {0}",
};

pub const NON_SERIALIZABLE_INSTANCE_FIELD: MessageKey = MessageKey {
    code: "W4027",
    merapi: "non-transient instance field of a serializable class declared with a non-serializable type",
    javac: "non-transient instance field of a serializable class declared with a non-serializable type",
    ecj: "non-transient instance field of a serializable class declared with a non-serializable type",
};

pub const NON_SERIALIZABLE_INSTANCE_FIELD_ARRAY: MessageKey = MessageKey {
    code: "W4028",
    merapi: "non-transient instance field of a serializable class declared with an array having a non-serializable base component type `{0}`",
    javac: "non-transient instance field of a serializable class declared with an array having a non-serializable base component type {0}",
    ecj: "non-transient instance field of a serializable class declared with an array having a non-serializable base component type {0}",
};

pub const IMPROPER_SPF: MessageKey = MessageKey {
    code: "W4029",
    merapi: "`serialPersistentFields` must be declared `private static final` to be effective",
    javac: "serialPersistentFields must be declared private static final to be effective",
    ecj: "serialPersistentFields must be declared private static final to be effective",
};

pub const OSF_ARRAY_SPF: MessageKey = MessageKey {
    code: "W4030",
    merapi: "`serialPersistentFields` must be of type `java.io.ObjectStreamField[]` to be effective",
    javac: "serialPersistentFields must be of type java.io.ObjectStreamField[] to be effective",
    ecj: "serialPersistentFields must be of type java.io.ObjectStreamField[] to be effective",
};

pub const SUN_PROPRIETARY: MessageKey = MessageKey {
    code: "W4023",
    merapi: "`{0}` is internal proprietary API and may be removed in a future release",
    javac: "{0} is internal proprietary API and may be removed in a future release",
    ecj: "Discouraged access: {0} is internal proprietary API and may be removed in a future release",
};

pub const DEPRECATED_FILENAME_ADDITIONAL: MessageKey = MessageKey {
    code: "N4001",
    merapi: "{0} has additional uses or overrides of a deprecated API.",
    javac: "{0} has additional uses or overrides of a deprecated API.",
    ecj: "{0} has additional uses or overrides of a deprecated API.",
};

pub const DEPRECATED_PLURAL_ADDITIONAL: MessageKey = MessageKey {
    code: "N4002",
    merapi: "Some input files additionally use or override a deprecated API.",
    javac: "Some input files additionally use or override a deprecated API.",
    ecj: "Some input files additionally use or override a deprecated API.",
};

pub const REMOVAL_FILENAME: MessageKey = MessageKey {
    code: "N4003",
    merapi: "{0} uses or overrides a deprecated API that is marked for removal.",
    javac: "{0} uses or overrides a deprecated API that is marked for removal.",
    ecj: "{0} uses or overrides a deprecated API that is marked for removal.",
};

pub const REMOVAL_PLURAL: MessageKey = MessageKey {
    code: "N4004",
    merapi: "Some input files use or override a deprecated API that is marked for removal.",
    javac: "Some input files use or override a deprecated API that is marked for removal.",
    ecj: "Some input files use or override a deprecated API that is marked for removal.",
};

pub const REMOVAL_RECOMPILE: MessageKey = MessageKey {
    code: "N4005",
    merapi: "Recompile with -Xlint:removal for details.",
    javac: "Recompile with -Xlint:removal for details.",
    ecj: "Recompile with -Xlint:removal for details.",
};

pub const REMOVAL_FILENAME_ADDITIONAL: MessageKey = MessageKey {
    code: "N4006",
    merapi: "{0} has additional uses or overrides of a deprecated API that is marked for removal.",
    javac: "{0} has additional uses or overrides of a deprecated API that is marked for removal.",
    ecj: "{0} has additional uses or overrides of a deprecated API that is marked for removal.",
};

pub const REMOVAL_PLURAL_ADDITIONAL: MessageKey = MessageKey {
    code: "N4007",
    merapi: "Some input files additionally use or override a deprecated API that is marked for removal.",
    javac: "Some input files additionally use or override a deprecated API that is marked for removal.",
    ecj: "Some input files additionally use or override a deprecated API that is marked for removal.",
};

pub const UNCHECKED_FILENAME_ADDITIONAL: MessageKey = MessageKey {
    code: "N4008",
    merapi: "{0} has additional unchecked or unsafe operations.",
    javac: "{0} has additional unchecked or unsafe operations.",
    ecj: "{0} has additional unchecked or unsafe operations.",
};

pub const UNCHECKED_PLURAL_ADDITIONAL: MessageKey = MessageKey {
    code: "N4009",
    merapi: "Some input files additionally use unchecked or unsafe operations.",
    javac: "Some input files additionally use unchecked or unsafe operations.",
    ecj: "Some input files additionally use unchecked or unsafe operations.",
};

pub const OVERRIDE_UNCHECKED_RET: MessageKey = MessageKey {
    code: "W4033",
    merapi: "{0}: return type requires an unchecked conversion from `{1}` to `{2}`",
    javac: "{0}\n  return type requires unchecked conversion from {1} to {2}{7}",
    ecj: "Type safety: The return type {8} for {3}({4}) from the type {5} needs unchecked conversion to conform to {9} from the type {6}",
};

pub const POSSIBLE_THIS_ESCAPE: MessageKey = MessageKey {
    code: "W4034",
    merapi: "possible `this` escape before subclass is fully initialized",
    javac: "possible 'this' escape before subclass is fully initialized",
    ecj: "possible 'this' escape before subclass is fully initialized",
};

pub const POSSIBLE_THIS_ESCAPE_LOCATION: MessageKey = MessageKey {
    code: "W4035",
    merapi: "previous possible `this` escape happens here via invocation",
    javac: "previous possible 'this' escape happens here via invocation",
    ecj: "previous possible 'this' escape happens here via invocation",
};

pub const POTENTIALLY_AMBIGUOUS_OVERLOAD: MessageKey = MessageKey {
    code: "W4036",
    merapi: "{0} in {1} is potentially ambiguous with {2} in {3}",
    javac: "{0} in {1} is potentially ambiguous with {2} in {3}",
    ecj: "{0} in {1} is potentially ambiguous with {2} in {3}",
};

pub const INCONSISTENT_WHITE_SPACE_INDENTATION: MessageKey = MessageKey {
    code: "W4037",
    merapi: "inconsistent white space indentation",
    javac: "inconsistent white space indentation",
    ecj: "inconsistent white space indentation",
};

pub const TRAILING_WHITE_SPACE_WILL_BE_REMOVED: MessageKey = MessageKey {
    code: "W4038",
    merapi: "trailing white space will be removed",
    javac: "trailing white space will be removed",
    ecj: "trailing white space will be removed",
};

pub const INCONSISTENT_WHITE_SPACE_INDENTATION_ROOT: MessageKey = MessageKey {
    code: "W4039",
    merapi: "inconsistent white space indentation",
    javac: "inconsistent white space indentation",
    ecj: "inconsistent white space indentation",
};

pub const TRAILING_WHITE_SPACE_WILL_BE_REMOVED_ROOT: MessageKey = MessageKey {
    code: "W4040",
    merapi: "trailing white space will be removed",
    javac: "trailing white space will be removed",
    ecj: "trailing white space will be removed",
};

pub const AUXILIARY_CLASS_ACCESSED: MessageKey = MessageKey {
    code: "W4041",
    merapi: "auxiliary class `{0}` in {1} should not be accessed from outside its own source file",
    javac: "auxiliary class {0} in {1} should not be accessed from outside its own source file",
    ecj: "auxiliary class {0} in {1} should not be accessed from outside its own source file",
};

pub const OUTPUT_FILE_CLASH: MessageKey = MessageKey {
    code: "W4042",
    merapi: "output file written more than once: {0}",
    javac: "output file written more than once: {0}",
    ecj: "output file written more than once: {0}",
};

pub const REQUIRES_AUTOMATIC: MessageKey = MessageKey {
    code: "W4043",
    merapi: "requires directive for an automatic module",
    javac: "requires directive for an automatic module",
    ecj: "requires directive for an automatic module",
};

pub const REQUIRES_TRANSITIVE_AUTOMATIC: MessageKey = MessageKey {
    code: "W4044",
    merapi: "requires transitive directive for an automatic module",
    javac: "requires transitive directive for an automatic module",
    ecj: "requires transitive directive for an automatic module",
};

pub const DANGLING_DOC_COMMENT: MessageKey = MessageKey {
    code: "W4045",
    merapi: "documentation comment is not attached to any declaration",
    javac: "documentation comment is not attached to any declaration",
    ecj: "documentation comment is not attached to any declaration",
};

pub const PATH_ELEMENT_NOT_FOUND: MessageKey = MessageKey {
    code: "W4046",
    merapi: "bad path element \"{0}\": no such file or directory",
    javac: "bad path element \"{0}\": no such file or directory",
    ecj: "bad path element \"{0}\": no such file or directory",
};

pub const UNEXPECTED_ARCHIVE_FILE: MessageKey = MessageKey {
    code: "W4047",
    merapi: "Unexpected extension for archive file: {0}",
    javac: "Unexpected extension for archive file: {0}",
    ecj: "Unexpected extension for archive file: {0}",
};

pub const INVALID_ARCHIVE_FILE: MessageKey = MessageKey {
    code: "W4048",
    merapi: "Unexpected file on path: {0}",
    javac: "Unexpected file on path: {0}",
    ecj: "Unexpected file on path: {0}",
};

pub const ATTEMPT_TO_SYNCHRONIZE_ON_VALUE_BASED: MessageKey = MessageKey {
    code: "W4049",
    merapi: "attempt to synchronize on an instance of a value-based class",
    javac: "attempt to synchronize on an instance of a value-based class",
    ecj: "attempt to synchronize on an instance of a value-based class",
};

pub const RESTRICTED_METHOD: MessageKey = MessageKey {
    code: "W4050",
    merapi: "`{0}.{1}` is a restricted method",
    javac: "{0}.{1} is a restricted method.\n  (Restricted methods are unsafe and, if used incorrectly, might crash the Java runtime or corrupt memory)",
    ecj: "{0}.{1} is a restricted method.",
};

pub const LEAKS_NOT_ACCESSIBLE: MessageKey = MessageKey {
    code: "W4051",
    merapi: "{0} {1} in module {2} is not accessible to clients that require this module",
    javac: "{0} {1} in module {2} is not accessible to clients that require this module",
    ecj: "{0} {1} in module {2} is not accessible to clients that require this module",
};

pub const LEAKS_NOT_ACCESSIBLE_UNEXPORTED: MessageKey = MessageKey {
    code: "W4052",
    merapi: "{0} {1} in module {2} is not exported",
    javac: "{0} {1} in module {2} is not exported",
    ecj: "{0} {1} in module {2} is not exported",
};

pub const LEAKS_NOT_ACCESSIBLE_NOT_REQUIRED_TRANSITIVE: MessageKey = MessageKey {
    code: "W4053",
    merapi: "{0} {1} in module {2} is not indirectly exported using 'requires transitive'",
    javac: "{0} {1} in module {2} is not indirectly exported using 'requires transitive'",
    ecj: "{0} {1} in module {2} is not indirectly exported using 'requires transitive'",
};

pub const LEAKS_NOT_ACCESSIBLE_UNEXPORTED_QUALIFIED: MessageKey = MessageKey {
    code: "W4054",
    merapi: "{0} {1} in module {2} may not be visible to all clients that require this module",
    javac: "{0} {1} in module {2} may not be visible to all clients that require this module",
    ecj: "{0} {1} in module {2} may not be visible to all clients that require this module",
};

pub const INEFFECTUAL_SERIAL_FIELD_EXTERNALIZABLE: MessageKey = MessageKey {
    code: "W4055",
    merapi: "serialPersistentFields is not effective in an Externalizable class",
    javac: "serialPersistentFields is not effective in an Externalizable class",
    ecj: "serialPersistentFields is not effective in an Externalizable class",
};

pub const SPF_NULL_INIT: MessageKey = MessageKey {
    code: "W4056",
    merapi: "serialPersistentFields ineffective if initialized to null.\n  Initialize to an empty array to indicate no fields",
    javac: "serialPersistentFields ineffective if initialized to null.\n  Initialize to an empty array to indicate no fields",
    ecj: "serialPersistentFields ineffective if initialized to null.\n  Initialize to an empty array to indicate no fields",
};

pub const SERIAL_METHOD_NOT_PRIVATE: MessageKey = MessageKey {
    code: "W4057",
    merapi: "serialization-related method {0} not declared private",
    javac: "serialization-related method {0} not declared private",
    ecj: "serialization-related method {0} not declared private",
};

pub const SERIAL_METHOD_STATIC: MessageKey = MessageKey {
    code: "W4058",
    merapi: "serialization-related method {0} declared static; must instead be an instance method to be effective",
    javac: "serialization-related method {0} declared static; must instead be an instance method to be effective",
    ecj: "serialization-related method {0} declared static; must instead be an instance method to be effective",
};

pub const SERIAL_CONCRETE_INSTANCE_METHOD: MessageKey = MessageKey {
    code: "W4059",
    merapi: "serialization-related method {0} must be a concrete instance method to be effective, neither abstract nor static",
    javac: "serialization-related method {0} must be a concrete instance method to be effective, neither abstract nor static",
    ecj: "serialization-related method {0} must be a concrete instance method to be effective, neither abstract nor static",
};

pub const SERIAL_METHOD_UNEXPECTED_RETURN_TYPE: MessageKey = MessageKey {
    code: "W4060",
    merapi: "serialization-related method {0} declared with a return type of {1} rather than expected type {2}.\n  As declared, the method will be ineffective for serialization",
    javac: "serialization-related method {0} declared with a return type of {1} rather than expected type {2}.\n  As declared, the method will be ineffective for serialization",
    ecj: "serialization-related method {0} declared with a return type of {1} rather than expected type {2}.\n  As declared, the method will be ineffective for serialization",
};

pub const SERIAL_METHOD_ONE_ARG: MessageKey = MessageKey {
    code: "W4061",
    merapi: "to be effective serialization-related method {0} must have exactly one parameter rather than {1} parameters",
    javac: "to be effective serialization-related method {0} must have exactly one parameter rather than {1} parameters",
    ecj: "to be effective serialization-related method {0} must have exactly one parameter rather than {1} parameters",
};

pub const SERIAL_METHOD_PARAMETER_TYPE: MessageKey = MessageKey {
    code: "W4062",
    merapi: "sole parameter of serialization-related method {0} must have type {1} to be effective rather than type {2}",
    javac: "sole parameter of serialization-related method {0} must have type {1} to be effective rather than type {2}",
    ecj: "sole parameter of serialization-related method {0} must have type {1} to be effective rather than type {2}",
};

pub const SERIAL_METHOD_NO_ARGS: MessageKey = MessageKey {
    code: "W4063",
    merapi: "to be effective serialization-related method {0} must have no parameters",
    javac: "to be effective serialization-related method {0} must have no parameters",
    ecj: "to be effective serialization-related method {0} must have no parameters",
};

pub const SERIAL_METHOD_UNEXPECTED_EXCEPTION: MessageKey = MessageKey {
    code: "W4064",
    merapi: "serialization-related method {0} declared to throw an unexpected type {1}",
    javac: "serialization-related method {0} declared to throw an unexpected type {1}",
    ecj: "serialization-related method {0} declared to throw an unexpected type {1}",
};

pub const INEFFECTUAL_SERIAL_METHOD_EXTERNALIZABLE: MessageKey = MessageKey {
    code: "W4065",
    merapi: "serialization-related method {0} is not effective in an Externalizable class",
    javac: "serialization-related method {0} is not effective in an Externalizable class",
    ecj: "serialization-related method {0} is not effective in an Externalizable class",
};

pub const ATTEMPT_TO_USE_VALUE_BASED_WHERE_IDENTITY_EXPECTED: MessageKey = MessageKey {
    code: "W4079",
    merapi: "use of a value-based class with an operation that expects reliable identity",
    javac: "use of a value-based class with an operation that expects reliable identity",
    ecj: "use of a value-based class with an operation that expects reliable identity",
};

pub const ATTEMPT_TO_USE_VALUE_BASED_WHERE_IDENTITY_EXPECTED_DECL: MessageKey = MessageKey {
    code: "W4080",
    merapi: "use of a value-based class with an operation that expects reliable identity",
    javac: "use of a value-based class with an operation that expects reliable identity",
    ecj: "use of a value-based class with an operation that expects reliable identity",
};

pub const FUTURE_ATTR: MessageKey = MessageKey {
    code: "W4081",
    merapi: "{0} attribute introduced in version {1}.{2} class files is ignored in version {3}.{4} class files",
    javac: "{0} attribute introduced in version {1}.{2} class files is ignored in version {3}.{4} class files",
    ecj: "{0} attribute introduced in version {1}.{2} class files is ignored in version {3}.{4} class files",
};

pub const ANNOTATION_METHOD_NOT_FOUND: MessageKey = MessageKey {
    code: "W4082",
    merapi: "cannot find annotation method `{1}()` in type `{0}`",
    javac: "Cannot find annotation method '{1}()' in type '{0}'",
    ecj: "Cannot find annotation method '{1}()' in type '{0}'",
};

pub const ANNOTATION_METHOD_NOT_FOUND_REASON: MessageKey = MessageKey {
    code: "W4083",
    merapi: "cannot find annotation method `{1}()` in type `{0}`: {2}",
    javac: "Cannot find annotation method '{1}()' in type '{0}': {2}",
    ecj: "Cannot find annotation method '{1}()' in type '{0}': {2}",
};

pub const UNKNOWN_ENUM_CONSTANT: MessageKey = MessageKey {
    code: "W4084",
    merapi: "unknown enum constant `{0}.{1}`",
    javac: "unknown enum constant {0}.{1}",
    ecj: "unknown enum constant {0}.{1}",
};

pub const UNKNOWN_ENUM_CONSTANT_REASON: MessageKey = MessageKey {
    code: "W4085",
    merapi: "unknown enum constant `{0}.{1}`\n  reason: {2}",
    javac: "unknown enum constant {0}.{1}\n  reason: {2}",
    ecj: "unknown enum constant {0}.{1}\n  reason: {2}",
};

pub const INEFFECTUAL_SERIAL_FIELD_INTERFACE: MessageKey = MessageKey {
    code: "W4070",
    merapi: "serialPersistentFields is not effective in an interface",
    javac: "serialPersistentFields is not effective in an interface",
    ecj: "serialPersistentFields is not effective in an interface",
};

pub const INEFFECTUAL_SERIAL_FIELD_ENUM: MessageKey = MessageKey {
    code: "W4071",
    merapi: "serialization-related field {0} is not effective in an enum class",
    javac: "serialization-related field {0} is not effective in an enum class",
    ecj: "serialization-related field {0} is not effective in an enum class",
};

pub const INEFFECTUAL_SERIAL_METHOD_ENUM: MessageKey = MessageKey {
    code: "W4072",
    merapi: "serialization-related method {0} is not effective in an enum class",
    javac: "serialization-related method {0} is not effective in an enum class",
    ecj: "serialization-related method {0} is not effective in an enum class",
};

pub const INEFFECTUAL_EXTERN_METHOD_ENUM: MessageKey = MessageKey {
    code: "W4073",
    merapi: "externalization-related method {0} is not effective in an enum class",
    javac: "externalization-related method {0} is not effective in an enum class",
    ecj: "externalization-related method {0} is not effective in an enum class",
};

pub const INEFFECTUAL_SERIAL_FIELD_RECORD: MessageKey = MessageKey {
    code: "W4074",
    merapi: "serialPersistentFields is not effective in a record class",
    javac: "serialPersistentFields is not effective in a record class",
    ecj: "serialPersistentFields is not effective in a record class",
};

pub const INEFFECTUAL_SERIAL_METHOD_RECORD: MessageKey = MessageKey {
    code: "W4075",
    merapi: "serialization-related method {0} is not effective in a record class",
    javac: "serialization-related method {0} is not effective in a record class",
    ecj: "serialization-related method {0} is not effective in a record class",
};

pub const INEFFECTUAL_EXTERNALIZABLE_METHOD_RECORD: MessageKey = MessageKey {
    code: "W4076",
    merapi: "externalization-related method {0} is not effective in a record class",
    javac: "externalization-related method {0} is not effective in a record class",
    ecj: "externalization-related method {0} is not effective in a record class",
};

pub const NON_PRIVATE_METHOD_WEAKER_ACCESS: MessageKey = MessageKey {
    code: "W4077",
    merapi: "serialization-related method declared non-private in an interface will prevent\n  classes implementing the interface from declaring the method as private",
    javac: "serialization-related method declared non-private in an interface will prevent\n  classes implementing the interface from declaring the method as private",
    ecj: "serialization-related method declared non-private in an interface will prevent\n  classes implementing the interface from declaring the method as private",
};

pub const DEFAULT_INEFFECTIVE: MessageKey = MessageKey {
    code: "W4078",
    merapi: "serialization-related default method from an interface will not be run by serialization for an implementing class",
    javac: "serialization-related default method from an interface will not be run by serialization for an implementing class",
    ecj: "serialization-related default method from an interface will not be run by serialization for an implementing class",
};
