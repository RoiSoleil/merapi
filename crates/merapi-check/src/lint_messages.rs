use merapi_diag::MessageKey;

pub const REDUNDANT_CAST: MessageKey = MessageKey {
    code: "W4001",
    merapi: "redundant cast to `{0}`",
    javac: "redundant cast to {0}",
    ecj: "Unnecessary cast to type {0}",
    raw: "compiler.warn.redundant.cast: {0}",
};

pub const STATIC_NOT_QUALIFIED_BY_TYPE: MessageKey = MessageKey {
    code: "W4002",
    merapi: "static {0} should be qualified by type name `{1}` instead of by an expression",
    javac: "static {0} should be qualified by type name, {1}, instead of by an expression",
    ecj: "The static {0} should be accessed in a static way",
    raw: "compiler.warn.static.not.qualified.by.type: {0:kind}, {1}",
};

pub const STATIC_NOT_QUALIFIED_BY_TYPE2: MessageKey = MessageKey {
    code: "W4003",
    merapi: "static {0} should not be used as a member of an anonymous class",
    javac: "static {0} should not be used as a member of an anonymous class",
    ecj: "The static {0} should be accessed in a static way",
    raw: "compiler.warn.static.not.qualified.by.type2: {0:kind}",
};

pub const DIV_ZERO: MessageKey = MessageKey {
    code: "W4004",
    merapi: "division by zero",
    javac: "division by zero",
    ecj: "Division by zero",
    raw: "compiler.warn.div.zero",
};

pub const EMPTY_IF: MessageKey = MessageKey {
    code: "W4005",
    merapi: "empty statement after `if`",
    javac: "empty statement after if",
    ecj: "Empty control-flow statement",
    raw: "compiler.warn.empty.if",
};

pub const POSSIBLE_FALL_THROUGH: MessageKey = MessageKey {
    code: "W4006",
    merapi: "possible fall-through into case",
    javac: "possible fall-through into case",
    ecj: "Switch case may be entered by falling through previous case. If intended, add a new comment //$FALL-THROUGH$ on the line above",
    raw: "compiler.warn.possible.fall-through.into.case",
};

pub const FINALLY_CANNOT_COMPLETE: MessageKey = MessageKey {
    code: "W4007",
    merapi: "`finally` clause cannot complete normally",
    javac: "finally clause cannot complete normally",
    ecj: "finally block does not complete normally",
    raw: "compiler.warn.finally.cannot.complete",
};

pub const MISSING_DEPRECATED_ANNOTATION: MessageKey = MessageKey {
    code: "W4008",
    merapi: "deprecated item is not annotated with `@Deprecated`",
    javac: "deprecated item is not annotated with @Deprecated",
    ecj: "The deprecated item should be annotated with @Deprecated",
    raw: "compiler.warn.missing.deprecated.annotation",
};

pub const DEPRECATED_ANNOTATION_HAS_NO_EFFECT: MessageKey = MessageKey {
    code: "W4009",
    merapi: "`@Deprecated` annotation has no effect on this {0} declaration",
    javac: "@Deprecated annotation has no effect on this {0} declaration",
    ecj: "@Deprecated annotation has no effect on this {0} declaration",
    raw: "compiler.warn.deprecated.annotation.has.no.effect: {0:kind}",
};

pub const OVERRIDE_EQUALS_BUT_NOT_HASHCODE: MessageKey = MessageKey {
    code: "W4010",
    merapi: "class `{0}` overrides `equals`, but neither it nor any superclass overrides `hashCode`",
    javac: "Class {0} overrides equals, but neither it nor any superclass overrides hashCode method",
    ecj: "The type {0} should also implement hashCode() since it overrides Object.equals()",
    raw: "compiler.warn.override.equals.but.not.hashcode: {0}",
};

pub const OVERRIDE_VARARGS_MISSING: MessageKey = MessageKey {
    code: "W4011",
    merapi: "{0}; overridden method has no `...`",
    javac: "{0}; overridden method has no '...'",
    ecj: "{0}; overridden method has no '...'",
    raw: "compiler.warn.override.varargs.missing: {0:frag}",
};

pub const OVERRIDE_VARARGS_EXTRA: MessageKey = MessageKey {
    code: "W4012",
    merapi: "{0}; overriding method is missing `...`",
    javac: "{0}; overriding method is missing '...'",
    ecj: "{0}; overriding method is missing '...'",
    raw: "compiler.warn.override.varargs.extra: {0:frag}",
};

pub const MISSING_SVUID: MessageKey = MessageKey {
    code: "W4013",
    merapi: "serializable class `{0}` has no definition of `serialVersionUID`",
    javac: "serializable class {0} has no definition of serialVersionUID",
    ecj: "The serializable class {0} does not declare a static final serialVersionUID field of type long",
    raw: "compiler.warn.missing.SVUID: {0}",
};

pub const CONSTANT_SVUID: MessageKey = MessageKey {
    code: "W4014",
    merapi: "`serialVersionUID` must be constant in class `{0}`",
    javac: "serialVersionUID must be constant in class {0}",
    ecj: "serialVersionUID must be constant in class {0}",
    raw: "compiler.warn.constant.SVUID: {0}",
};

pub const IMPROPER_SVUID: MessageKey = MessageKey {
    code: "W4015",
    merapi: "`serialVersionUID` must be declared `static final` in class `{0}`",
    javac: "serialVersionUID must be declared static final in class {0}",
    ecj: "serialVersionUID must be declared static final in class {0}",
    raw: "compiler.warn.improper.SVUID: {0}",
};

pub const LONG_SVUID: MessageKey = MessageKey {
    code: "W4016",
    merapi: "`serialVersionUID` must be of type `long` in class `{0}`",
    javac: "serialVersionUID must be of type long in class {0}",
    ecj: "serialVersionUID must be of type long in class {0}",
    raw: "compiler.warn.long.SVUID: {0}",
};

pub const VARARGS_UNSAFE_USE_VARARGS_PARAM: MessageKey = MessageKey {
    code: "W4017",
    merapi: "varargs method could cause heap pollution from non-reifiable varargs parameter `{0}`",
    javac: "Varargs method could cause heap pollution from non-reifiable varargs parameter {0}",
    ecj: "Type safety: Potential heap pollution via varargs parameter {0}",
    raw: "compiler.warn.varargs.unsafe.use.varargs.param: {0}",
};

pub const VARARGS_REDUNDANT_TRUSTME_ANNO: MessageKey = MessageKey {
    code: "W4018",
    merapi: "redundant `{0}` annotation: {1}",
    javac: "Redundant {0} annotation. {1}",
    ecj: "Redundant {0} annotation. {1}",
    raw: "compiler.warn.varargs.redundant.trustme.anno: {0}, {1:frag}",
};

pub const TRY_EXPLICIT_CLOSE_CALL: MessageKey = MessageKey {
    code: "W4019",
    merapi: "explicit call to `close()` on an auto-closeable resource",
    javac: "explicit call to close() on an auto-closeable resource",
    ecj: "explicit call to close() on an auto-closeable resource",
    raw: "compiler.warn.try.explicit.close.call",
};

pub const HAS_BEEN_DEPRECATED_MODULE: MessageKey = MessageKey {
    code: "W4990",
    merapi: "module `{0}` has been deprecated",
    javac: "module {0} has been deprecated",
    ecj: "The module {0} is deprecated",
    raw: "compiler.warn.has.been.deprecated.module: {0}",
};

pub const HAS_BEEN_DEPRECATED_FOR_REMOVAL_MODULE: MessageKey = MessageKey {
    code: "W4991",
    merapi: "module `{0}` has been deprecated and marked for removal",
    javac: "module {0} has been deprecated and marked for removal",
    ecj: "The module {0} has been deprecated and marked for removal",
    raw: "compiler.warn.has.been.deprecated.for.removal.module: {0}",
};

pub const TRY_RESOURCE_NOT_REFERENCED: MessageKey = MessageKey {
    code: "W4020",
    merapi: "auto-closeable resource `{0}` is never referenced in the body of its `try` statement",
    javac: "auto-closeable resource {0} is never referenced in body of corresponding try statement",
    ecj: "auto-closeable resource {0} is never referenced in body of corresponding try statement",
    raw: "compiler.warn.try.resource.not.referenced: {0}",
};

pub const TRY_RESOURCE_THROWS_INTERRUPTED_EXC: MessageKey = MessageKey {
    code: "W4021",
    merapi: "auto-closeable resource `{0}` has a member method `close()` that could throw `InterruptedException`",
    javac: "auto-closeable resource {0} has a member method close() that could throw InterruptedException",
    ecj: "auto-closeable resource {0} has a member method close() that could throw InterruptedException",
    raw: "compiler.warn.try.resource.throws.interrupted.exc: {0}",
};

pub const TRY_RESOURCE_CAN_THROW_INTERRUPTED_EXC: MessageKey = MessageKey {
    code: "W4031",
    merapi: "`close()` method can throw `InterruptedException` in auto-closeable class `{0}`",
    javac: "close() method can throw InterruptedException in auto-closeable class {0}",
    ecj: "close() method can throw InterruptedException in auto-closeable class {0}",
    raw: "compiler.warn.try.resource.can.throw.interrupted.exc: {0}",
};

pub const MISSING_EXPLICIT_CTOR: MessageKey = MessageKey {
    code: "W4032",
    merapi: "class `{0}` in exported package `{1}` declares no explicit constructors, thereby exposing a default constructor to clients of module `{2}`",
    javac: "class {0} in exported package {1} declares no explicit constructors, thereby exposing a default constructor to clients of module {2}",
    ecj: "class {0} in exported package {1} declares no explicit constructors, thereby exposing a default constructor to clients of module {2}",
    raw: "compiler.warn.missing-explicit-ctor: {0}, {1}, {2}",
};

pub const POSSIBLE_LOSS_OF_PRECISION: MessageKey = MessageKey {
    code: "W4022",
    merapi: "implicit cast from `{0}` to `{1}` in compound assignment is possibly lossy",
    javac: "implicit cast from {0} to {1} in compound assignment is possibly lossy",
    ecj: "implicit cast from {0} to {1} in compound assignment is possibly lossy",
    raw: "compiler.warn.possible.loss.of.precision: {0}, {1}",
};

pub const BIT_SHIFT_OUT_OF_RANGE: MessageKey = MessageKey {
    code: "W4024",
    merapi: "shifting `{0}` by {1} bits is equivalent to shifting by {2} bit(s)",
    javac: "shifting {0} by {1} bits is equivalent to shifting by {2} bit(s)",
    ecj: "shifting {0} by {1} bits is equivalent to shifting by {2} bit(s)",
    raw: "compiler.warn.bit.shift.out.of.range: {0}, {1}, {2}",
};

pub const EXTERNALIZABLE_MISSING_PUBLIC_NO_ARG_CTOR: MessageKey = MessageKey {
    code: "W4025",
    merapi: "an `Externalizable` class needs a public no-arg constructor",
    javac: "an Externalizable class needs a public no-arg constructor",
    ecj: "an Externalizable class needs a public no-arg constructor",
    raw: "compiler.warn.externalizable.missing.public.no.arg.ctor",
};

pub const SERIALIZABLE_MISSING_ACCESS_NO_ARG_CTOR: MessageKey = MessageKey {
    code: "W4026",
    merapi: "cannot access a no-arg constructor in the first non-serializable superclass `{0}`",
    javac: "cannot access a no-arg constructor in first non-serializable superclass {0}",
    ecj: "cannot access a no-arg constructor in first non-serializable superclass {0}",
    raw: "compiler.warn.serializable.missing.access.no.arg.ctor: {0}",
};

pub const NON_SERIALIZABLE_INSTANCE_FIELD: MessageKey = MessageKey {
    code: "W4027",
    merapi: "non-transient instance field of a serializable class declared with a non-serializable type",
    javac: "non-transient instance field of a serializable class declared with a non-serializable type",
    ecj: "non-transient instance field of a serializable class declared with a non-serializable type",
    raw: "compiler.warn.non.serializable.instance.field",
};

pub const NON_SERIALIZABLE_INSTANCE_FIELD_ARRAY: MessageKey = MessageKey {
    code: "W4028",
    merapi: "non-transient instance field of a serializable class declared with an array having a non-serializable base component type `{0}`",
    javac: "non-transient instance field of a serializable class declared with an array having a non-serializable base component type {0}",
    ecj: "non-transient instance field of a serializable class declared with an array having a non-serializable base component type {0}",
    raw: "compiler.warn.non.serializable.instance.field.array: {0}",
};

pub const IMPROPER_SPF: MessageKey = MessageKey {
    code: "W4029",
    merapi: "`serialPersistentFields` must be declared `private static final` to be effective",
    javac: "serialPersistentFields must be declared private static final to be effective",
    ecj: "serialPersistentFields must be declared private static final to be effective",
    raw: "compiler.warn.improper.SPF",
};

pub const OSF_ARRAY_SPF: MessageKey = MessageKey {
    code: "W4030",
    merapi: "`serialPersistentFields` must be of type `java.io.ObjectStreamField[]` to be effective",
    javac: "serialPersistentFields must be of type java.io.ObjectStreamField[] to be effective",
    ecj: "serialPersistentFields must be of type java.io.ObjectStreamField[] to be effective",
    raw: "compiler.warn.OSF.array.SPF",
};

pub const SUN_PROPRIETARY: MessageKey = MessageKey {
    code: "W4023",
    merapi: "`{0}` is internal proprietary API and may be removed in a future release",
    javac: "{0} is internal proprietary API and may be removed in a future release",
    ecj: "Discouraged access: {0} is internal proprietary API and may be removed in a future release",
    raw: "compiler.warn.sun.proprietary: {0}",
};

pub const DEPRECATED_FILENAME_ADDITIONAL: MessageKey = MessageKey {
    code: "N4001",
    merapi: "{0} has additional uses or overrides of a deprecated API.",
    javac: "{0} has additional uses or overrides of a deprecated API.",
    ecj: "{0} has additional uses or overrides of a deprecated API.",
    raw: "compiler.note.deprecated.filename.additional: {0:file}",
};

pub const DEPRECATED_PLURAL_ADDITIONAL: MessageKey = MessageKey {
    code: "N4002",
    merapi: "Some input files additionally use or override a deprecated API.",
    javac: "Some input files additionally use or override a deprecated API.",
    ecj: "Some input files additionally use or override a deprecated API.",
    raw: "compiler.note.deprecated.plural.additional",
};

pub const REMOVAL_FILENAME: MessageKey = MessageKey {
    code: "N4003",
    merapi: "{0} uses or overrides a deprecated API that is marked for removal.",
    javac: "{0} uses or overrides a deprecated API that is marked for removal.",
    ecj: "{0} uses or overrides a deprecated API that is marked for removal.",
    raw: "compiler.note.removal.filename: {0:file}",
};

pub const REMOVAL_PLURAL: MessageKey = MessageKey {
    code: "N4004",
    merapi: "Some input files use or override a deprecated API that is marked for removal.",
    javac: "Some input files use or override a deprecated API that is marked for removal.",
    ecj: "Some input files use or override a deprecated API that is marked for removal.",
    raw: "compiler.note.removal.plural",
};

pub const REMOVAL_RECOMPILE: MessageKey = MessageKey {
    code: "N4005",
    merapi: "Recompile with -Xlint:removal for details.",
    javac: "Recompile with -Xlint:removal for details.",
    ecj: "Recompile with -Xlint:removal for details.",
    raw: "compiler.note.removal.recompile",
};

pub const REMOVAL_FILENAME_ADDITIONAL: MessageKey = MessageKey {
    code: "N4006",
    merapi: "{0} has additional uses or overrides of a deprecated API that is marked for removal.",
    javac: "{0} has additional uses or overrides of a deprecated API that is marked for removal.",
    ecj: "{0} has additional uses or overrides of a deprecated API that is marked for removal.",
    raw: "compiler.note.removal.filename.additional: {0:file}",
};

pub const REMOVAL_PLURAL_ADDITIONAL: MessageKey = MessageKey {
    code: "N4007",
    merapi: "Some input files additionally use or override a deprecated API that is marked for removal.",
    javac: "Some input files additionally use or override a deprecated API that is marked for removal.",
    ecj: "Some input files additionally use or override a deprecated API that is marked for removal.",
    raw: "compiler.note.removal.plural.additional",
};

pub const UNCHECKED_FILENAME_ADDITIONAL: MessageKey = MessageKey {
    code: "N4008",
    merapi: "{0} has additional unchecked or unsafe operations.",
    javac: "{0} has additional unchecked or unsafe operations.",
    ecj: "{0} has additional unchecked or unsafe operations.",
    raw: "compiler.note.unchecked.filename.additional: {0:file}",
};

pub const UNCHECKED_PLURAL_ADDITIONAL: MessageKey = MessageKey {
    code: "N4009",
    merapi: "Some input files additionally use unchecked or unsafe operations.",
    javac: "Some input files additionally use unchecked or unsafe operations.",
    ecj: "Some input files additionally use unchecked or unsafe operations.",
    raw: "compiler.note.unchecked.plural.additional",
};

pub const OVERRIDE_UNCHECKED_RET: MessageKey = MessageKey {
    code: "W4033",
    merapi: "{0}: return type requires an unchecked conversion from `{1}` to `{2}`",
    javac: "{0}\n  return type requires unchecked conversion from {1} to {2}{7}",
    ecj: "Type safety: The return type {8} for {3}({4}) from the type {5} needs unchecked conversion to conform to {9} from the type {6}",
    raw: "compiler.warn.override.unchecked.ret: {0:frag}, {1}, {2}",
};

pub const POSSIBLE_THIS_ESCAPE: MessageKey = MessageKey {
    code: "W4034",
    merapi: "possible `this` escape before subclass is fully initialized",
    javac: "possible 'this' escape before subclass is fully initialized",
    ecj: "possible 'this' escape before subclass is fully initialized",
    raw: "compiler.warn.possible.this.escape",
};

pub const POSSIBLE_THIS_ESCAPE_LOCATION: MessageKey = MessageKey {
    code: "W4035",
    merapi: "previous possible `this` escape happens here via invocation",
    javac: "previous possible 'this' escape happens here via invocation",
    ecj: "previous possible 'this' escape happens here via invocation",
    raw: "compiler.warn.possible.this.escape.location",
};

pub const POTENTIALLY_AMBIGUOUS_OVERLOAD: MessageKey = MessageKey {
    code: "W4036",
    merapi: "{0} in {1} is potentially ambiguous with {2} in {3}",
    javac: "{0} in {1} is potentially ambiguous with {2} in {3}",
    ecj: "{0} in {1} is potentially ambiguous with {2} in {3}",
    raw: "compiler.warn.potentially.ambiguous.overload: {0}, {1}, {2}, {3}",
};

pub const INCONSISTENT_WHITE_SPACE_INDENTATION: MessageKey = MessageKey {
    code: "W4037",
    merapi: "inconsistent white space indentation",
    javac: "inconsistent white space indentation",
    ecj: "inconsistent white space indentation",
    raw: "compiler.warn.inconsistent.white.space.indentation",
};

pub const TRAILING_WHITE_SPACE_WILL_BE_REMOVED: MessageKey = MessageKey {
    code: "W4038",
    merapi: "trailing white space will be removed",
    javac: "trailing white space will be removed",
    ecj: "trailing white space will be removed",
    raw: "compiler.warn.trailing.white.space.will.be.removed",
};

pub const INCONSISTENT_WHITE_SPACE_INDENTATION_ROOT: MessageKey = MessageKey {
    code: "W4039",
    merapi: "inconsistent white space indentation",
    javac: "inconsistent white space indentation",
    ecj: "inconsistent white space indentation",
    raw: "compiler.warn.inconsistent.white.space.indentation",
};

pub const TRAILING_WHITE_SPACE_WILL_BE_REMOVED_ROOT: MessageKey = MessageKey {
    code: "W4040",
    merapi: "trailing white space will be removed",
    javac: "trailing white space will be removed",
    ecj: "trailing white space will be removed",
    raw: "compiler.warn.trailing.white.space.will.be.removed",
};

pub const AUXILIARY_CLASS_ACCESSED: MessageKey = MessageKey {
    code: "W4041",
    merapi: "auxiliary class `{0}` in {1} should not be accessed from outside its own source file",
    javac: "auxiliary class {0} in {1} should not be accessed from outside its own source file",
    ecj: "auxiliary class {0} in {1} should not be accessed from outside its own source file",
    raw: "compiler.warn.auxiliary.class.accessed.from.outside.of.its.source.file: {0}, {1:file}",
};

pub const OUTPUT_FILE_CLASH: MessageKey = MessageKey {
    code: "W4042",
    merapi: "output file written more than once: {0}",
    javac: "output file written more than once: {0}",
    ecj: "output file written more than once: {0}",
    raw: "compiler.warn.output.file.clash: {0}",
};

pub const POOR_CHOICE_FOR_MODULE_NAME: MessageKey = MessageKey {
    code: "W4900",
    merapi: "module name component `{0}` should avoid terminal digits",
    javac: "module name component {0} should avoid terminal digits",
    ecj: "module name component {0} should avoid terminal digits",
    raw: "compiler.warn.poor.choice.for.module.name: {0}",
};

pub const SERVICE_PROVIDED_BUT_NOT_EXPORTED_OR_USED: MessageKey = MessageKey {
    code: "W4901",
    merapi: "this module provides a service whose package it neither exports nor uses",
    javac: "service interface provided but not exported or used",
    ecj: "service interface provided but not exported or used",
    raw: "compiler.warn.service.provided.but.not.exported.or.used: {0}",
};

pub const REQUIRES_AUTOMATIC: MessageKey = MessageKey {
    code: "W4043",
    merapi: "requires directive for an automatic module",
    javac: "requires directive for an automatic module",
    ecj: "requires directive for an automatic module",
    raw: "compiler.warn.requires.automatic",
};

pub const REQUIRES_TRANSITIVE_AUTOMATIC: MessageKey = MessageKey {
    code: "W4044",
    merapi: "requires transitive directive for an automatic module",
    javac: "requires transitive directive for an automatic module",
    ecj: "requires transitive directive for an automatic module",
    raw: "compiler.warn.requires.transitive.automatic",
};

pub const DANGLING_DOC_COMMENT: MessageKey = MessageKey {
    code: "W4045",
    merapi: "documentation comment is not attached to any declaration",
    javac: "documentation comment is not attached to any declaration",
    ecj: "documentation comment is not attached to any declaration",
    raw: "compiler.warn.dangling.doc.comment",
};

pub const PATH_ELEMENT_NOT_FOUND: MessageKey = MessageKey {
    code: "W4046",
    merapi: "bad path element \"{0}\": no such file or directory",
    javac: "bad path element \"{0}\": no such file or directory",
    ecj: "bad path element \"{0}\": no such file or directory",
    raw: "compiler.warn.path.element.not.found: {0}",
};

pub const INVALID_PATH: MessageKey = MessageKey {
    code: "W4092",
    merapi: "Invalid filename: {0}",
    javac: "Invalid filename: {0}",
    ecj: "Invalid filename: {0}",
    raw: "compiler.warn.invalid.path: {0}",
};

pub const UNEXPECTED_ARCHIVE_FILE: MessageKey = MessageKey {
    code: "W4047",
    merapi: "Unexpected extension for archive file: {0}",
    javac: "Unexpected extension for archive file: {0}",
    ecj: "Unexpected extension for archive file: {0}",
    raw: "compiler.warn.unexpected.archive.file: {0}",
};

pub const INVALID_ARCHIVE_FILE: MessageKey = MessageKey {
    code: "W4048",
    merapi: "Unexpected file on path: {0}",
    javac: "Unexpected file on path: {0}",
    ecj: "Unexpected file on path: {0}",
    raw: "compiler.warn.invalid.archive.file: {0}",
};

pub const ATTEMPT_TO_SYNCHRONIZE_ON_VALUE_BASED: MessageKey = MessageKey {
    code: "W4049",
    merapi: "attempt to synchronize on an instance of a value-based class",
    javac: "attempt to synchronize on an instance of a value-based class",
    ecj: "attempt to synchronize on an instance of a value-based class",
    raw: "compiler.warn.attempt.to.synchronize.on.instance.of.value.based.class",
};

pub const RESTRICTED_METHOD: MessageKey = MessageKey {
    code: "W4050",
    merapi: "`{0}.{1}` is a restricted method",
    javac: "{0}.{1} is a restricted method.\n  (Restricted methods are unsafe and, if used incorrectly, might crash the Java runtime or corrupt memory)",
    ecj: "{0}.{1} is a restricted method.",
    raw: "compiler.warn.restricted.method: {0}, {1}",
};

pub const LEAKS_NOT_ACCESSIBLE: MessageKey = MessageKey {
    code: "W4051",
    merapi: "{0} {1} in module {2} is not accessible to clients that require this module",
    javac: "{0} {1} in module {2} is not accessible to clients that require this module",
    ecj: "{0} {1} in module {2} is not accessible to clients that require this module",
    raw: "compiler.warn.leaks.not.accessible: {0:kind}, {1}, {2}",
};

pub const LEAKS_NOT_ACCESSIBLE_UNEXPORTED: MessageKey = MessageKey {
    code: "W4052",
    merapi: "{0} {1} in module {2} is not exported",
    javac: "{0} {1} in module {2} is not exported",
    ecj: "{0} {1} in module {2} is not exported",
    raw: "compiler.warn.leaks.not.accessible.unexported: {0:kind}, {1}, {2}",
};

pub const LEAKS_NOT_ACCESSIBLE_NOT_REQUIRED_TRANSITIVE: MessageKey = MessageKey {
    code: "W4053",
    merapi: "{0} {1} in module {2} is not indirectly exported using 'requires transitive'",
    javac: "{0} {1} in module {2} is not indirectly exported using 'requires transitive'",
    ecj: "{0} {1} in module {2} is not indirectly exported using 'requires transitive'",
    raw: "compiler.warn.leaks.not.accessible.not.required.transitive: {0:kind}, {1}, {2}",
};

pub const LEAKS_NOT_ACCESSIBLE_UNEXPORTED_QUALIFIED: MessageKey = MessageKey {
    code: "W4054",
    merapi: "{0} {1} in module {2} may not be visible to all clients that require this module",
    javac: "{0} {1} in module {2} may not be visible to all clients that require this module",
    ecj: "{0} {1} in module {2} may not be visible to all clients that require this module",
    raw: "compiler.warn.leaks.not.accessible.unexported.qualified: {0:kind}, {1}, {2}",
};

pub const INEFFECTUAL_SERIAL_FIELD_EXTERNALIZABLE: MessageKey = MessageKey {
    code: "W4055",
    merapi: "serialPersistentFields is not effective in an Externalizable class",
    javac: "serialPersistentFields is not effective in an Externalizable class",
    ecj: "serialPersistentFields is not effective in an Externalizable class",
    raw: "compiler.warn.ineffectual.serial.field.externalizable",
};

pub const SPF_NULL_INIT: MessageKey = MessageKey {
    code: "W4056",
    merapi: "serialPersistentFields ineffective if initialized to null.\n  Initialize to an empty array to indicate no fields",
    javac: "serialPersistentFields ineffective if initialized to null.\n  Initialize to an empty array to indicate no fields",
    ecj: "serialPersistentFields ineffective if initialized to null.\n  Initialize to an empty array to indicate no fields",
    raw: "compiler.warn.SPF.null.init",
};

pub const SERIAL_METHOD_NOT_PRIVATE: MessageKey = MessageKey {
    code: "W4057",
    merapi: "serialization-related method {0} not declared private",
    javac: "serialization-related method {0} not declared private",
    ecj: "serialization-related method {0} not declared private",
    raw: "compiler.warn.serial.method.not.private: {0}",
};

pub const SERIAL_METHOD_STATIC: MessageKey = MessageKey {
    code: "W4058",
    merapi: "serialization-related method {0} declared static; must instead be an instance method to be effective",
    javac: "serialization-related method {0} declared static; must instead be an instance method to be effective",
    ecj: "serialization-related method {0} declared static; must instead be an instance method to be effective",
    raw: "compiler.warn.serial.method.static: {0}",
};

pub const SERIAL_CONCRETE_INSTANCE_METHOD: MessageKey = MessageKey {
    code: "W4059",
    merapi: "serialization-related method {0} must be a concrete instance method to be effective, neither abstract nor static",
    javac: "serialization-related method {0} must be a concrete instance method to be effective, neither abstract nor static",
    ecj: "serialization-related method {0} must be a concrete instance method to be effective, neither abstract nor static",
    raw: "compiler.warn.serial.concrete.instance.method: {0}",
};

pub const SERIAL_METHOD_UNEXPECTED_RETURN_TYPE: MessageKey = MessageKey {
    code: "W4060",
    merapi: "serialization-related method {0} declared with a return type of {1} rather than expected type {2}.\n  As declared, the method will be ineffective for serialization",
    javac: "serialization-related method {0} declared with a return type of {1} rather than expected type {2}.\n  As declared, the method will be ineffective for serialization",
    ecj: "serialization-related method {0} declared with a return type of {1} rather than expected type {2}.\n  As declared, the method will be ineffective for serialization",
    raw: "compiler.warn.serial.method.unexpected.return.type: {0}, {1}, {2}",
};

pub const SERIAL_METHOD_ONE_ARG: MessageKey = MessageKey {
    code: "W4061",
    merapi: "to be effective serialization-related method {0} must have exactly one parameter rather than {1} parameters",
    javac: "to be effective serialization-related method {0} must have exactly one parameter rather than {1} parameters",
    ecj: "to be effective serialization-related method {0} must have exactly one parameter rather than {1} parameters",
    raw: "compiler.warn.serial.method.one.arg: {0}, {1}",
};

pub const SERIAL_METHOD_PARAMETER_TYPE: MessageKey = MessageKey {
    code: "W4062",
    merapi: "sole parameter of serialization-related method {0} must have type {1} to be effective rather than type {2}",
    javac: "sole parameter of serialization-related method {0} must have type {1} to be effective rather than type {2}",
    ecj: "sole parameter of serialization-related method {0} must have type {1} to be effective rather than type {2}",
    raw: "compiler.warn.serial.method.parameter.type: {0}, {1}, {2}",
};

pub const SERIAL_METHOD_NO_ARGS: MessageKey = MessageKey {
    code: "W4063",
    merapi: "to be effective serialization-related method {0} must have no parameters",
    javac: "to be effective serialization-related method {0} must have no parameters",
    ecj: "to be effective serialization-related method {0} must have no parameters",
    raw: "compiler.warn.serial.method.no.args: {0}",
};

pub const SERIAL_METHOD_UNEXPECTED_EXCEPTION: MessageKey = MessageKey {
    code: "W4064",
    merapi: "serialization-related method {0} declared to throw an unexpected type {1}",
    javac: "serialization-related method {0} declared to throw an unexpected type {1}",
    ecj: "serialization-related method {0} declared to throw an unexpected type {1}",
    raw: "compiler.warn.serial.method.unexpected.exception: {0}, {1}",
};

pub const INEFFECTUAL_SERIAL_METHOD_EXTERNALIZABLE: MessageKey = MessageKey {
    code: "W4065",
    merapi: "serialization-related method {0} is not effective in an Externalizable class",
    javac: "serialization-related method {0} is not effective in an Externalizable class",
    ecj: "serialization-related method {0} is not effective in an Externalizable class",
    raw: "compiler.warn.ineffectual.serial.method.externalizable: {0}",
};

pub const ATTEMPT_TO_USE_VALUE_BASED_WHERE_IDENTITY_EXPECTED: MessageKey = MessageKey {
    code: "W4079",
    merapi: "use of a value-based class with an operation that expects reliable identity",
    javac: "use of a value-based class with an operation that expects reliable identity",
    ecj: "use of a value-based class with an operation that expects reliable identity",
    raw: "compiler.warn.attempt.to.use.value.based.where.identity.expected",
};

pub const ATTEMPT_TO_USE_VALUE_BASED_WHERE_IDENTITY_EXPECTED_DECL: MessageKey = MessageKey {
    code: "W4080",
    merapi: "use of a value-based class with an operation that expects reliable identity",
    javac: "use of a value-based class with an operation that expects reliable identity",
    ecj: "use of a value-based class with an operation that expects reliable identity",
    raw: "compiler.warn.attempt.to.use.value.based.where.identity.expected",
};

pub const FUTURE_ATTR: MessageKey = MessageKey {
    code: "W4081",
    merapi: "{0} attribute introduced in version {1}.{2} class files is ignored in version {3}.{4} class files",
    javac: "{0} attribute introduced in version {1}.{2} class files is ignored in version {3}.{4} class files",
    ecj: "{0} attribute introduced in version {1}.{2} class files is ignored in version {3}.{4} class files",
    raw: "compiler.warn.future.attr: {0}, {1}, {2}, {3}, {4}",
};

pub const ANNOTATION_METHOD_NOT_FOUND: MessageKey = MessageKey {
    code: "W4082",
    merapi: "cannot find annotation method `{1}()` in type `{0}`",
    javac: "Cannot find annotation method '{1}()' in type '{0}'",
    ecj: "Cannot find annotation method '{1}()' in type '{0}'",
    raw: "compiler.warn.annotation.method.not.found: {3}, {1}",
};

pub const ANNOTATION_METHOD_NOT_FOUND_REASON: MessageKey = MessageKey {
    code: "W4083",
    merapi: "cannot find annotation method `{1}()` in type `{0}`: {2}",
    javac: "Cannot find annotation method '{1}()' in type '{0}': {2}",
    ecj: "Cannot find annotation method '{1}()' in type '{0}': {2}",
    raw: "compiler.warn.annotation.method.not.found.reason: {3}, {1}, {2:frag}",
};

pub const UNKNOWN_ENUM_CONSTANT: MessageKey = MessageKey {
    code: "W4084",
    merapi: "unknown enum constant `{0}.{1}`",
    javac: "unknown enum constant {0}.{1}",
    ecj: "unknown enum constant {0}.{1}",
    raw: "compiler.warn.unknown.enum.constant: {4:file}, {3}, {1}",
};

pub const UNKNOWN_ENUM_CONSTANT_REASON: MessageKey = MessageKey {
    code: "W4085",
    merapi: "unknown enum constant `{0}.{1}`\n  reason: {2}",
    javac: "unknown enum constant {0}.{1}\n  reason: {2}",
    ecj: "unknown enum constant {0}.{1}\n  reason: {2}",
    raw: "compiler.warn.unknown.enum.constant.reason: {4:file}, {3}, {1}, {2:frag}",
};

pub const INCONSISTENT_INNER_CLASSES: MessageKey = MessageKey {
    code: "W4086",
    merapi: "InnerClasses attribute for `{0}` in {1} inconsistent with source code\n  ({1} may need to be recompiled with `{0}`)",
    javac: "InnerClasses attribute for {0} in {1} inconsistent with source code\n  ({1} may need to be recompiled with {0})",
    ecj: "InnerClasses attribute for {0} in {1} inconsistent with source code\n  ({1} may need to be recompiled with {0})",
    raw: "compiler.warn.inconsistent.inner.classes: {2}, {1:file}",
};

pub const RUNTIME_VISIBLE_INVISIBLE_PARAM_ANNOTATIONS_MISMATCH: MessageKey = MessageKey {
    code: "W4087",
    merapi: "the length of parameters in RuntimeVisibleParameterAnnotations attribute and RuntimeInvisibleParameterAnnotations attribute in: {0} do not match, ignoring both attributes",
    javac: "the length of parameters in RuntimeVisibleParameterAnnotations attribute and RuntimeInvisibleParameterAnnotations attribute in: {0} do not match, ignoring both attributes",
    ecj: "the length of parameters in RuntimeVisibleParameterAnnotations attribute and RuntimeInvisibleParameterAnnotations attribute in: {0} do not match, ignoring both attributes",
    raw: "compiler.warn.runtime.visible.invisible.param.annotations.mismatch: {0:file}",
};

pub const RUNTIME_INVISIBLE_PARAMETER_ANNOTATIONS: MessageKey = MessageKey {
    code: "W4088",
    merapi: "the RuntimeVisibleParameterAnnotations and RuntimeInvisibleParameterAnnotations attributes in: {0} cannot be mapped to the method's parameters",
    javac: "the RuntimeVisibleParameterAnnotations and RuntimeInvisibleParameterAnnotations attributes in: {0} cannot be mapped to the method's parameters",
    ecj: "the RuntimeVisibleParameterAnnotations and RuntimeInvisibleParameterAnnotations attributes in: {0} cannot be mapped to the method's parameters",
    raw: "compiler.warn.runtime.invisible.parameter.annotations: {0:file}",
};

pub const INEFFECTUAL_SERIAL_FIELD_INTERFACE: MessageKey = MessageKey {
    code: "W4070",
    merapi: "serialPersistentFields is not effective in an interface",
    javac: "serialPersistentFields is not effective in an interface",
    ecj: "serialPersistentFields is not effective in an interface",
    raw: "compiler.warn.ineffectual.serial.field.interface",
};

pub const INEFFECTUAL_SERIAL_FIELD_ENUM: MessageKey = MessageKey {
    code: "W4071",
    merapi: "serialization-related field {0} is not effective in an enum class",
    javac: "serialization-related field {0} is not effective in an enum class",
    ecj: "serialization-related field {0} is not effective in an enum class",
    raw: "compiler.warn.ineffectual.serial.field.enum: {0}",
};

pub const INEFFECTUAL_SERIAL_METHOD_ENUM: MessageKey = MessageKey {
    code: "W4072",
    merapi: "serialization-related method {0} is not effective in an enum class",
    javac: "serialization-related method {0} is not effective in an enum class",
    ecj: "serialization-related method {0} is not effective in an enum class",
    raw: "compiler.warn.ineffectual.serial.method.enum: {0}",
};

pub const INEFFECTUAL_EXTERN_METHOD_ENUM: MessageKey = MessageKey {
    code: "W4073",
    merapi: "externalization-related method {0} is not effective in an enum class",
    javac: "externalization-related method {0} is not effective in an enum class",
    ecj: "externalization-related method {0} is not effective in an enum class",
    raw: "compiler.warn.ineffectual.extern.method.enum: {0}",
};

pub const INEFFECTUAL_SERIAL_FIELD_RECORD: MessageKey = MessageKey {
    code: "W4074",
    merapi: "serialPersistentFields is not effective in a record class",
    javac: "serialPersistentFields is not effective in a record class",
    ecj: "serialPersistentFields is not effective in a record class",
    raw: "compiler.warn.ineffectual.serial.field.record",
};

pub const SERIALIZABLE_VALUE_CLASS_WITHOUT_WRITE_REPLACE_1: MessageKey = MessageKey {
    code: "W4086",
    merapi: "serializable value class does not declare, or inherits, a writeReplace method",
    javac: "serializable value class does not declare, or inherits, a writeReplace method",
    ecj: "serializable value class does not declare, or inherits, a writeReplace method",
    raw: "compiler.warn.serializable.value.class.without.write.replace.1",
};

pub const SERIALIZABLE_VALUE_CLASS_WITHOUT_WRITE_REPLACE_2: MessageKey = MessageKey {
    code: "W4087",
    merapi: "serializable class does not declare, or inherits, a writeReplace method",
    javac: "serializable class does not declare, or inherits, a writeReplace method",
    ecj: "serializable class does not declare, or inherits, a writeReplace method",
    raw: "compiler.warn.serializable.value.class.without.write.replace.2",
};

pub const INEFFECTUAL_SERIAL_METHOD_VALUE_CLASS: MessageKey = MessageKey {
    code: "W4088",
    merapi: "serialization-related method `{0}` is not effective in a value class",
    javac: "serialization-related method '{0}' is not effective in a value class",
    ecj: "serialization-related method '{0}' is not effective in a value class",
    raw: "compiler.warn.ineffectual.serial.method.value.class: {0}",
};

pub const INEFFECTUAL_SERIAL_METHOD_RECORD: MessageKey = MessageKey {
    code: "W4075",
    merapi: "serialization-related method {0} is not effective in a record class",
    javac: "serialization-related method {0} is not effective in a record class",
    ecj: "serialization-related method {0} is not effective in a record class",
    raw: "compiler.warn.ineffectual.serial.method.record: {0}",
};

pub const INEFFECTUAL_EXTERNALIZABLE_METHOD_RECORD: MessageKey = MessageKey {
    code: "W4076",
    merapi: "externalization-related method {0} is not effective in a record class",
    javac: "externalization-related method {0} is not effective in a record class",
    ecj: "externalization-related method {0} is not effective in a record class",
    raw: "compiler.warn.ineffectual.externalizable.method.record: {0}",
};

pub const NON_PRIVATE_METHOD_WEAKER_ACCESS: MessageKey = MessageKey {
    code: "W4077",
    merapi: "serialization-related method declared non-private in an interface will prevent\n  classes implementing the interface from declaring the method as private",
    javac: "serialization-related method declared non-private in an interface will prevent\n  classes implementing the interface from declaring the method as private",
    ecj: "serialization-related method declared non-private in an interface will prevent\n  classes implementing the interface from declaring the method as private",
    raw: "compiler.warn.non.private.method.weaker.access",
};

pub const DEFAULT_INEFFECTIVE: MessageKey = MessageKey {
    code: "W4078",
    merapi: "serialization-related default method from an interface will not be run by serialization for an implementing class",
    javac: "serialization-related default method from an interface will not be run by serialization for an implementing class",
    ecj: "serialization-related default method from an interface will not be run by serialization for an implementing class",
    raw: "compiler.warn.default.ineffective",
};

pub const OVERRIDE_UNCHECKED_THROWN: MessageKey = MessageKey {
    code: "W4090",
    merapi: "{0}: the overridden method does not throw `{1}`",
    javac: "{0}\n  overridden method does not throw {1}",
    ecj: "Exception {1} is not compatible with throws clause in {0}",
    raw: "compiler.warn.override.unchecked.thrown: {0:frag}, {1}",
};

pub const ACCESS_TO_MEMBER_FROM_SERIALIZABLE_ELEMENT: MessageKey = MessageKey {
    code: "W4093",
    merapi: "access to member {0} from serializable element can be publicly accessible to untrusted code",
    javac: "access to member {0} from serializable element can be publicly accessible to untrusted code",
    ecj: "access to member {0} from serializable element can be publicly accessible to untrusted code",
    raw: "compiler.warn.access.to.member.from.serializable.element: {0}",
};

pub const ACCESS_TO_MEMBER_FROM_SERIALIZABLE_LAMBDA: MessageKey = MessageKey {
    code: "W4094",
    merapi: "access to member {0} from serializable lambda can be publicly accessible to untrusted code",
    javac: "access to member {0} from serializable lambda can be publicly accessible to untrusted code",
    ecj: "access to member {0} from serializable lambda can be publicly accessible to untrusted code",
    raw: "compiler.warn.access.to.member.from.serializable.lambda: {0}",
};

pub const INEXACT_NON_VARARGS_CALL: MessageKey = MessageKey {
    code: "W4091",
    merapi: "non-varargs call of a varargs method with an inexact argument type for the last parameter; cast to `{0}` for a varargs call, or to `{1}` for a non-varargs call",
    javac: "non-varargs call of varargs method with inexact argument type for last parameter;\n  cast to {0} for a varargs call\n  cast to {1} for a non-varargs call and to suppress this warning",
    ecj: "Type {1} of the last argument to the method should explicitly be cast to {1} for the invocation of a varargs method. It could alternatively be cast to {0} for a varargs invocation",
    raw: "compiler.warn.inexact.non-varargs.call: {0}, {1}",
};
