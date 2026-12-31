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
pub const PREVIEW_FEATURE_USED: MessageKey = ecj(
    "W4700",
    "You are using a preview language feature that may or may not be supported in a future release",
);
pub const DUPLICATE_RESOURCE: MessageKey = ecj("W4699", "Duplicate resource reference {0}");
pub const UNUSED_LAMBDA_PARAMETER: MessageKey =
    ecj("W4669", "The value of the lambda parameter {0} is not used");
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
pub const TYPE_HIDING_TYPE: MessageKey = ecj("W4575", "The type {0} is hiding the type {1}");
pub const TYPE_HIDING_TYPE_PARAMETER_FROM_TYPE: MessageKey = ecj(
    "W4576",
    "The nested type {0} is hiding the type parameter {1} of type {2}",
);
pub const TYPE_HIDING_TYPE_PARAMETER_FROM_METHOD: MessageKey = ecj(
    "W4577",
    "The nested type {0} is hiding the type parameter {1} of the generic method {2}({3}) of type {4}",
);
pub const HIDING_ENCLOSING_TYPE: MessageKey =
    ecj("W4578", "The nested type {0} cannot hide an enclosing type");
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
pub const NULL_LOCAL: MessageKey = ecj(
    "W4517",
    "Null pointer access: The variable {0} can only be null at this location",
);
pub const POTENTIAL_NULL_LOCAL: MessageKey = ecj(
    "W4518",
    "Potential null pointer access: The variable {0} may be null at this location",
);
pub const REDUNDANT_CHECK_ON_NULL: MessageKey = ecj(
    "W4519",
    "Redundant null check: The variable {0} can only be null at this location",
);
pub const NULL_COMPARED_TO_NON_NULL: MessageKey = ecj(
    "W4520",
    "Null comparison always yields false: The variable {0} can only be null at this location",
);
pub const REDUNDANT_NULL_ASSIGNMENT: MessageKey = ecj(
    "W4521",
    "Redundant assignment: The variable {0} can only be null at this location",
);
pub const NULL_INSTANCEOF: MessageKey = ecj(
    "W4522",
    "instanceof always yields false: The variable {0} can only be null at this location",
);
pub const REDUNDANT_CHECK_ON_NON_NULL: MessageKey = ecj(
    "W4523",
    "Redundant null check: The variable {0} cannot be null at this location",
);
pub const NON_NULL_COMPARED_TO_NULL: MessageKey = ecj(
    "W4524",
    "Null comparison always yields false: The variable {0} cannot be null at this location",
);
pub const POTENTIAL_NULL_UNBOXING: MessageKey = ecj(
    "W4525",
    "Potential null pointer access: This expression of type {0} may be null but requires auto-unboxing",
);
pub const NULL_UNBOXING: MessageKey = ecj(
    "W4526",
    "Null pointer access: This expression of type {0} is null but requires auto-unboxing",
);
pub const NON_NULL_EXPRESSION_COMPARISON: MessageKey = ecj(
    "W4527",
    "Null comparison always yields false: this expression cannot be null",
);
pub const REDUNDANT_CHECK_ON_NON_NULL_EXPRESSION: MessageKey = ecj(
    "W4528",
    "Redundant null check: this expression cannot be null",
);
pub const NULL_EXPRESSION_REFERENCE: MessageKey = ecj(
    "W4529",
    "Null pointer access: This expression can only be null",
);
pub const POTENTIAL_NULL_EXPRESSION_REFERENCE: MessageKey = ecj(
    "W4530",
    "Potential null pointer access: This expression may be null",
);
pub const REDUNDANT_CHECK_ON_CONST_NON_NULL_FIELD: MessageKey = ecj(
    "W4531",
    "Redundant null check: The field {0} is a nonnull constant",
);
pub const CONST_NON_NULL_FIELD_COMPARISON: MessageKey = ecj(
    "W4532",
    "Null comparison always yields false: The field {0} is a nonnull constant",
);
pub const ASSIGNMENT_NO_EFFECT: MessageKey =
    ecj("W4697", "The assignment to variable {0} has no effect");
pub const COMPARING_IDENTICAL: MessageKey = ecj("W4533", "Comparing identical expressions");
pub const NON_STATIC_ACCESS_TO_STATIC_FIELD: MessageKey = ecj(
    "W4534",
    "The static field {0}.{1} should be accessed in a static way",
);
pub const NON_STATIC_ACCESS_TO_STATIC_METHOD: MessageKey = ecj(
    "W4535",
    "The static method {1}({2}) from the type {0} should be accessed in a static way",
);
pub const INDIRECT_ACCESS_TO_STATIC_FIELD: MessageKey = ecj(
    "W4536",
    "The static field {0}.{1} should be accessed directly",
);
pub const INDIRECT_ACCESS_TO_STATIC_METHOD: MessageKey = ecj(
    "W4537",
    "The static method {1}({2}) from the type {0} should be accessed directly ",
);
pub const VAR_IS_RESERVED: MessageKey = ecj("W4538", "'var' is not a valid type name");
pub const VAR_IS_RESERVED_IN_FUTURE: MessageKey = ecj(
    "W4539",
    "'var' should not be used as an type name, since it is a reserved word from source level 10 on",
);
pub const UNNECESSARY_CAST: MessageKey = ecj("W4540", "Unnecessary cast from {0} to {1}");

pub const UNCLOSED: MessageKey = ecj("W4541", "Resource leak: '{0}' is never closed");

pub const UNCLOSED_AT_EXIT: MessageKey = ecj(
    "W4542",
    "Resource leak: '{0}' is not closed at this location",
);

pub const POTENTIALLY_UNCLOSED: MessageKey =
    ecj("W4543", "Potential resource leak: '{0}' may not be closed");

pub const POTENTIALLY_UNCLOSED_AT_EXIT: MessageKey = ecj(
    "W4544",
    "Potential resource leak: '{0}' may not be closed at this location",
);

pub const MANDATORY_CLOSE_NOT_SHOWN: MessageKey = ecj(
    "W4545",
    "Mandatory close of resource '{0}' has not been shown",
);

pub const MANDATORY_CLOSE_NOT_SHOWN_AT_EXIT: MessageKey = ecj(
    "W4546",
    "Mandatory close of resource '{0}' has not been shown at this location",
);

pub const SHOULD_MARK_METHOD_AS_OWNING: MessageKey = ecj(
    "W4548",
    "Enclosing method should be tagged as '@{0}' to pass the responsibility for the returned resource to the caller",
);

pub const ENUM_CONSTANT_MUST_IMPLEMENT_ABSTRACT: MessageKey = ecj(
    "W4552",
    "The enum constant {0} must implement the abstract method {1}",
);

pub const INCOMPATIBLE_RETURN_TYPE: MessageKey =
    ecj("W4553", "The return type is incompatible with {0}");
pub const INCOMPATIBLE_RETURN_TYPE_NON_INHERITED: MessageKey = ecj(
    "W4660",
    "The return type is incompatible with {0}, thus this interface cannot be implemented",
);
pub const FUNCTIONAL_INTERFACE_NOT_SEALED: MessageKey =
    ecj("W4661", "A functional interface may not be declared sealed");

pub const BOUND_MUST_BE_AN_INTERFACE: MessageKey = ecj(
    "W4665",
    "The type {0} is not an interface; it cannot be specified as a bounded parameter",
);
pub const BASE_TYPE_IN_INTERSECTION_CAST: MessageKey = ecj(
    "W4666",
    "Base types are not allowed in intersection cast operator",
);
pub const ARRAY_IN_INTERSECTION_CAST: MessageKey = ecj(
    "W4667",
    "Arrays are not allowed in intersection cast operator",
);
pub const DUPLICATE_IN_INTERSECTION_CAST: MessageKey =
    ecj("W4668", "Duplicate type in intersection cast operator");
pub const SUPERINTERFACES_COLLIDE: MessageKey = ecj(
    "W4584",
    "The interface {2} cannot be implemented more than once with different arguments: {0} and {1}",
);
pub const MISSING_ENCLOSING_INSTANCE: MessageKey = ecj(
    "W4585",
    "No enclosing instance of type {0} is accessible. Must qualify the allocation with an enclosing instance of type {0} (e.g. x.new A() where x is an instance of {0}).",
);
pub const MISSING_ENCLOSING_INSTANCE_FOR_SUPER: MessageKey = ecj(
    "W5044",
    "No enclosing instance of type {0} is accessible to invoke the super constructor. Must define a constructor and explicitly qualify its super constructor invocation with an instance of {0} (e.g. x.super() where x is an instance of {0}).",
);
pub const ENCLOSING_INSTANCE_IN_CTOR_CALL: MessageKey = ecj(
    "W5046",
    "No enclosing instance of type {0} is available due to some intermediate constructor invocation",
);
pub const AMBIGUOUS_FIELD: MessageKey = ecj("W5045", "The field {0} is ambiguous");
pub const ILLEGAL_QUALIFIED_PARAMETERIZED_ALLOCATION: MessageKey = ecj(
    "W4586",
    "Cannot allocate the member type {0} using a parameterized compound name; use its simple name and an enclosing instance of type {1}",
);
pub const INCOMPATIBLE_EXCEPTION_IN_THROWS_CLAUSE: MessageKey = ecj(
    "W4587",
    "Exception {0} is not compatible with throws clause in {1}",
);
pub const FINAL_METHOD_CANNOT_BE_OVERRIDDEN: MessageKey =
    ecj("W4588", "Cannot override the final method from {0}");
pub const METHOD_REDUCES_VISIBILITY: MessageKey = ecj(
    "W4589",
    "Cannot reduce the visibility of the inherited method from {0}",
);
pub const FINAL_BOUND_FOR_TYPE_VARIABLE: MessageKey = ecj(
    "W4592",
    "The type parameter {0} should not be bounded by the final type {1}. Final types cannot be further extended",
);
pub const MISSING_SYNCHRONIZED_ON_INHERITED: MessageKey = ecj(
    "W4594",
    "The method {0}.{1}({2}) is overriding a synchronized method without being synchronized",
);
pub const MISSING_OVERRIDE_ANNOTATION: MessageKey = ecj(
    "W4595",
    "The method {0}({1}) of type {2} should be tagged with @Override since it actually overrides a superclass method",
);
pub const MISSING_OVERRIDE_ANNOTATION_INTERFACE: MessageKey = ecj(
    "W4596",
    "The method {0}({1}) of type {2} should be tagged with @Override since it actually overrides a superinterface method",
);
pub const METHOD_MUST_OVERRIDE_OR_IMPLEMENT: MessageKey = ecj(
    "W4598",
    "The method {0}({1}) of type {2} must override or implement a supertype method",
);
pub const OVERRIDING_WITHOUT_SUPER_INVOCATION: MessageKey = ecj(
    "W4599",
    "The method {0} is overriding a method without making a super invocation",
);
pub const RECORD_ACCESSOR_MISSING_OVERRIDE: MessageKey = ecj(
    "W4597",
    "The component accessor method {0}({1}) of record class {2} should be tagged with @Override",
);
pub const ENUM_SPECIAL_METHOD: MessageKey = ecj(
    "W4593",
    "The enum {2} already defines the method {0}({1}) implicitly",
);
pub const DUPLICATE_TYPE_PARAMETER: MessageKey = ecj("W4696", "Duplicate type parameter {1}");
pub const DUPLICATE_METHOD: MessageKey = ecj("W4590", "Duplicate method {0}({1}) in type {2}");
pub const DUPLICATE_METHOD_ERASURE: MessageKey = ecj(
    "W4591",
    "Erasure of method {0}({1}) is the same as another method in type {2}",
);
pub const INHERITED_INCOMPATIBLE_RETURN_TYPE: MessageKey = ecj(
    "W4549",
    "The return types are incompatible for the inherited methods {0}",
);

pub const DUPLICATE_INHERITED_DEFAULT_METHODS: MessageKey = ecj(
    "W4550",
    "Duplicate default methods named {0} with the parameters ({1}) and ({2}) are inherited from the types {3} and {4}",
);

pub const INHERITED_DEFAULT_CONFLICTS_WITH_OTHER: MessageKey = ecj(
    "W4551",
    "The default method {0} inherited from {1} conflicts with another method inherited from {2}",
);

pub const EXPLICITLY_CLOSED_AUTOCLOSEABLE: MessageKey = ecj(
    "W4547",
    "Resource '{0}' should be managed by try-with-resource",
);

pub const NOT_OWNING_RESOURCE_FIELD: MessageKey = ecj(
    "W4564",
    "It is recommended to mark resource fields as '@{0}' to ensure proper closing",
);

pub const OWNING_FIELD_IN_NON_RESOURCE_CLASS: MessageKey = ecj(
    "W4565",
    "Class with resource fields tagged as '@{0}' should implement AutoCloseable",
);

pub const OWNING_FIELD_SHOULD_IMPLEMENT_CLOSE: MessageKey = ecj(
    "W4566",
    "Class with resource fields tagged as '@{0}' should implement 'close()'",
);

pub const STATIC_RESOURCE_FIELD: MessageKey = ecj(
    "W4567",
    "It is not recommended to hold a resource in a static field",
);

pub const UNNECESSARY_ELSE: MessageKey = ecj(
    "W4568",
    "Statement unnecessarily nested within else clause. The corresponding then clause does not complete normally",
);

pub const DEPRECATED_TYPE: MessageKey = ecj("W4671", "The type {0} is deprecated");
pub const DEPRECATED_TYPE_SINCE: MessageKey =
    ecj("W4672", "The type {0} is deprecated since version {1}");
pub const REMOVED_TYPE: MessageKey = ecj(
    "W4673",
    "The type {0} has been deprecated and marked for removal",
);
pub const REMOVED_TYPE_SINCE: MessageKey = ecj(
    "W4674",
    "The type {0} has been deprecated since version {1} and marked for removal",
);
pub const DEPRECATED_FIELD: MessageKey = ecj("W4675", "The field {0}.{1} is deprecated");
pub const DEPRECATED_FIELD_SINCE: MessageKey =
    ecj("W4676", "The field {0}.{1} is deprecated since version {2}");
pub const REMOVED_FIELD: MessageKey = ecj(
    "W4677",
    "The field {0}.{1} has been deprecated and marked for removal",
);
pub const REMOVED_FIELD_SINCE: MessageKey = ecj(
    "W4678",
    "The field {0}.{1} has been deprecated since version {2} and marked for removal",
);
pub const DEPRECATED_METHOD: MessageKey = ecj(
    "W4679",
    "The method {1}({2}) from the type {0} is deprecated",
);
pub const DEPRECATED_METHOD_SINCE: MessageKey = ecj(
    "W4680",
    "The method {1}({2}) from the type {0} is deprecated since version {3}",
);
pub const REMOVED_METHOD: MessageKey = ecj(
    "W4681",
    "The method {1}({2}) from the type {0} has been deprecated and marked for removal",
);
pub const REMOVED_METHOD_SINCE: MessageKey = ecj(
    "W4682",
    "The method {1}({2}) from the type {0} has been deprecated since version {3} and marked for removal",
);
pub const DEPRECATED_CONSTRUCTOR: MessageKey =
    ecj("W4683", "The constructor {0}({1}) is deprecated");
pub const DEPRECATED_CONSTRUCTOR_SINCE: MessageKey = ecj(
    "W4684",
    "The constructor {0}({1}) is deprecated since version {2}",
);
pub const REMOVED_CONSTRUCTOR: MessageKey = ecj(
    "W4685",
    "The constructor {0}({1}) has been deprecated and marked for removal",
);
pub const REMOVED_CONSTRUCTOR_SINCE: MessageKey = ecj(
    "W4686",
    "The constructor {0}({1}) has been deprecated since version {2} and marked for removal",
);
pub const MEMBER_OF_DEPRECATED_TYPE: MessageKey = ecj(
    "W4687",
    "The enclosing type {0} is deprecated, perhaps this member should be marked as deprecated, too?",
);
pub const UNLIKELY_EQUALS_ARGUMENT: MessageKey = ecj(
    "W4688",
    "Unlikely argument type for equals(): {0} seems to be unrelated to {2}",
);
pub const UNLIKELY_COLLECTION_ARGUMENT: MessageKey =
    ecj("W4689", "Unlikely argument type {0} for {1} on a {2}");
pub const UNUSED_METHOD_TYPE_ARGUMENTS: MessageKey = ecj(
    "W4690",
    "Unused type arguments for the non generic method {0}({1}) of type {2}; it should not be parameterized with arguments <{3}>",
);
pub const UNUSED_CONSTRUCTOR_TYPE_ARGUMENTS: MessageKey = ecj(
    "W4691",
    "Unused type arguments for the non generic constructor {0}({1}) of type {2}; it should not be parameterized with arguments <{3}>",
);
pub const DUPLICATE_FIELD_MODIFIER: MessageKey =
    ecj("W4692", "Duplicate modifier for the field {0}");
pub const DUPLICATE_METHOD_MODIFIER: MessageKey =
    ecj("W4693", "Duplicate modifier for the method {1} in type {0}");
pub const DUPLICATE_PARAMETER_MODIFIER: MessageKey =
    ecj("W4694", "Duplicate modifier for parameter {0}");
pub const DUPLICATE_VARIABLE_MODIFIER: MessageKey =
    ecj("W4695", "Duplicate modifier for the variable {0}");
pub const UNHANDLED_WARNING_TOKEN: MessageKey =
    ecj("W4670", "Unsupported @SuppressWarnings(\"{0}\")");
pub const UNUSED_WARNING_TOKEN: MessageKey = ecj("W4569", "Unnecessary @SuppressWarnings(\"{0}\")");

pub const PROBLEM_NOT_ANALYSED: MessageKey = ecj(
    "W4570",
    "At least one of the problems in category '{0}' is not analysed due to a compiler option being ignored",
);

pub const OVERRIDE_REDUCING_PARAM_OWNING: MessageKey = ecj(
    "W4571",
    "Unsafe redefinition, super method tagged this parameter as '@{0}'",
);

pub const OVERRIDE_ADDING_RETURN_OWNING: MessageKey = ecj(
    "W4572",
    "Unsafe redefinition, super method is not tagged as '@{0}'",
);

pub const MUST_IMPLEMENT_OVER_CONCRETE: MessageKey = ecj(
    "W4554",
    "The type {0} must implement the inherited abstract method {1} to override {2}",
);

pub const DUPLICATE_INHERITED_METHODS: MessageKey = ecj(
    "W4555",
    "Duplicate methods named {0} with the parameters ({1}) and ({2}) are inherited from the types {3} and {4}",
);

pub const DUPLICATE_PARAMETERIZED_METHODS: MessageKey = ecj(
    "W4556",
    "Duplicate methods named {0} with the parameters ({2}) and ({3}) are defined by the type {1}",
);

pub const STATIC_INHERITED_METHOD_CONFLICTS: MessageKey = ecj(
    "W4557",
    "The static method {0} conflicts with the abstract method in {1}",
);

pub const INHERITED_METHOD_REDUCES_VISIBILITY: MessageKey = ecj(
    "W4558",
    "The inherited method {0} cannot reduce the visibility of the public abstract method in {1}",
);

pub const INHERITED_EXCEPTION_INCOMPATIBLE: MessageKey = ecj(
    "W4559",
    "Exception {0} in throws clause of {1} is not compatible with {2}",
);

pub const VARARGS_CONFLICT: MessageKey = ecj(
    "W4560",
    "Varargs methods should only override or be overridden by other varargs methods unlike {2}.{0}({1}) and {4}.{0}({3})",
);

pub const INHERITED_NAME_CLASH: MessageKey = ecj(
    "W4561",
    "Name clash: The method {0}({1}) of type {2} has the same erasure as {0}({3}) of type {4} but does not override it",
);

pub const ABSTRACT_METHOD_CANNOT_BE_OVERRIDDEN: MessageKey = ecj(
    "W4562",
    "This class must implement the inherited abstract method {1}, but cannot override it since it is not visible from {0}. Either make the type abstract or make the inherited method visible",
);

pub const OVERRIDING_PACKAGE_DEFAULT_METHOD: MessageKey = ecj(
    "W4563",
    "The method {0} does not override the inherited method from {1} since it is private to a different package",
);

pub const CONFLICTING_PACKAGE_FROM_MODULES: MessageKey = ecj(
    "W4573",
    "The package {0} is accessible from more than one module: {1}",
);

pub const CONFLICTING_PACKAGE_FROM_OTHER_MODULES: MessageKey = ecj(
    "W4574",
    "The package {0} conflicts with a package accessible from another module: {1}",
);

pub const UNSAFE_RAW_GENERIC_CONSTRUCTOR: MessageKey = ecj(
    "W4579",
    "Type safety: Unchecked invocation {0}({3}) of the generic constructor {0}({1}) of type {2}",
);

pub const UNSAFE_RAW_GENERIC_METHOD: MessageKey = ecj(
    "W4580",
    "Type safety: Unchecked invocation {0}({3}) of the generic method {0}({1}) of type {2}",
);

pub const UNSAFE_RAW_FIELD_ASSIGNMENT: MessageKey = ecj(
    "W4581",
    "Type safety: The field {1} from the raw type {2} is assigned a value of type {0}. References to generic type {3} should be parameterized",
);

pub const CANNOT_OVERRIDE_STATIC_WITH_INSTANCE: MessageKey = ecj(
    "W4582",
    "This instance method cannot override the static method from {0}",
);

pub const CANNOT_HIDE_INSTANCE_WITH_STATIC: MessageKey = ecj(
    "W4583",
    "This static method cannot hide the instance method from {0}",
);

pub const NULLITY_IS_NULL: MessageKey = ecj(
    "W4601",
    "Null type mismatch: required '{0}' but the provided value is null",
);
pub const NULLITY_POTENTIALLY_NULL: MessageKey = ecj(
    "W4602",
    "Null type mismatch: required '{0}' but the provided value is inferred as @{1}",
);
pub const NULLITY_IS_UNKNOWN: MessageKey = ecj(
    "W4603",
    "Null type safety: The expression of type '{0}' needs unchecked conversion to conform to '{1}'",
);
pub const NULLITY_SPECD_NULLABLE: MessageKey = ecj(
    "W4604",
    "Null type mismatch: required '{0}' but the provided value is specified as @{1}",
);
pub const NULLITY_TYPE_MISMATCH: MessageKey = ecj(
    "W4605",
    "Null type mismatch (type annotations): required '{0}' but this expression has type '{1}'",
);
pub const NULLITY_TYPE_MISMATCH_SUPER: MessageKey = ecj(
    "W4606",
    "Null type mismatch (type annotations): required '{0}' but this expression has type '{1}', corresponding supertype is '{2}'",
);
pub const NULLITY_UNCHECKED: MessageKey = ecj(
    "W4607",
    "Null type safety (type annotations): The expression of type '{1}' needs unchecked conversion to conform to '{0}'",
);
pub const NULLITY_UNCHECKED_SUPER: MessageKey = ecj(
    "W4608",
    "Null type safety (type annotations): The expression of type '{1}' needs unchecked conversion to conform to '{0}', corresponding supertype is '{2}'",
);
pub const NULLITY_TO_UNANNOTATED: MessageKey = ecj(
    "W4609",
    "Unsafe null type conversion (type annotations): The value of type '{1}' is made accessible using the less-annotated type '{0}'",
);
pub const NULLITY_TO_UNANNOTATED_SUPER: MessageKey = ecj(
    "W4648",
    "Unsafe null type conversion (type annotations): The value of type '{1}' is made accessible using the less-annotated type '{0}', corresponding supertype is '{2}'",
);
pub const CONTRADICTORY_NULL_ANNOTATIONS: MessageKey = ecj(
    "W4698",
    "Contradictory null specification; only one of @{0} and @{1} can be specified at any location",
);
pub const CONTRADICTORY_NULL_ANNOTATIONS_ON_BOUND: MessageKey = ecj(
    "W4649",
    "This nullness annotation conflicts with a '@{0}' annotation which is effective on the same type parameter ",
);
pub const NULL_ANNOTATION_UNSUPPORTED_LOCATION: MessageKey = ecj(
    "W4650",
    "The nullness annotation '{0}' is not applicable at this location",
);
pub const NULL_ANNOTATION_UNSUPPORTED_LOCATION_AT_TYPE: MessageKey = ecj(
    "W4651",
    "Nullness annotations are not applicable at this location",
);
pub const NULL_ANNOTATION_AT_QUALIFYING_TYPE: MessageKey = ecj(
    "W4652",
    "The nullness annotation '{0}' is not applicable at this location, it must be placed directly before the nested type name.",
);
pub const UNSAFE_NULLNESS_CAST: MessageKey =
    ecj("W4702", "Null type safety: Unchecked cast from {0} to {1}");
pub const NONNULL_ARRAY_CONTENT_NOT_INITIALIZED: MessageKey = ecj(
    "W4701",
    "This array dimension with declared element type {0} will be initialized with 'null' entries",
);
pub const ILLEGAL_ANNOTATION_FOR_BASE_TYPE: MessageKey = ecj(
    "W4663",
    "The nullness annotation @{0} is not applicable for the primitive type {1}",
);
pub const ILLEGAL_USAGE_OF_TYPE_ANNOTATIONS: MessageKey = ecj(
    "W4664",
    "Type annotation is illegal for a method that returns void",
);
pub const CONTRADICTORY_NULL_ANNOTATIONS_INFERRED: MessageKey = ecj(
    "W4653",
    "Contradictory null annotations: method was inferred as '{2} {3}({4})', but only one of '@{0}' and '@{1}' can be effective at any location",
);
pub const CONTRADICTORY_NULL_ANNOTATIONS_INFERRED_FUNCTION_TYPE: MessageKey = ecj(
    "W4654",
    "Contradictory null annotations: function type was inferred as '{2} ({4})', but only one of '@{0}' and '@{1}' can be effective at any location",
);
pub const REFERENCE_EXPRESSION_PARAMETER_NULLITY_MISMATCH: MessageKey = ecj(
    "W4655",
    "Null type mismatch at parameter {0}: required '{1}' but provided '{2}' via method descriptor {3}",
);
pub const REFERENCE_EXPRESSION_PARAMETER_NULLITY_UNCHECKED: MessageKey = ecj(
    "W4656",
    "Null type safety: parameter {0} provided via method descriptor {3} needs unchecked conversion to conform to '{1}'",
);
pub const REFERENCE_EXPRESSION_RETURN_NULL_REDEF: MessageKey = ecj(
    "W4657",
    "Null type mismatch at method return type: Method descriptor {0} promises '{1}' but referenced method provides '{2}'",
);
pub const REFERENCE_EXPRESSION_RETURN_NULL_REDEF_UNCHECKED: MessageKey = ecj(
    "W4658",
    "Null type safety at method return type: Method descriptor {0} promises '{1}' but referenced method provides '{2}'",
);
pub const ILLEGAL_REDEFINITION_OF_TYPE_VARIABLE: MessageKey = ecj(
    "W4659",
    "Cannot redefine null constraints of type variable '{0}' declared in '{1}'",
);
pub const NULLITY_NULL_TO_FREE_TYPE_VARIABLE: MessageKey = ecj(
    "W4610",
    "Null type mismatch (type annotations): 'null' is not compatible to the free type variable '{0}'",
);
pub const NULLITY_AGAINST_FREE_TYPE_VARIABLE: MessageKey = ecj(
    "W4611",
    "Null type mismatch (type annotations): required '{0}' but this expression has type '{1}', where '{0}' is a free type variable",
);
pub const NULLITY_PROVIDED_FREE_TYPE_VARIABLE: MessageKey = ecj(
    "W4612",
    "Null type safety: required '@{0}' but this expression has type '{1}', a free type variable that may represent a '@{2}' type",
);
pub const DEREFERENCING_NULLABLE: MessageKey = ecj(
    "W4613",
    "Potential null pointer access: this expression has a '@{0}' type",
);
pub const POTENTIAL_NULL_MESSAGE_SEND: MessageKey = ecj(
    "W4614",
    "Potential null pointer access: The method {0} may return null",
);
pub const NULLABLE_FIELD_REFERENCE: MessageKey = ecj(
    "W4615",
    "Potential null pointer access: The field {0} is specified as @{1}",
);
pub const REDUNDANT_CHECK_ON_SPECD_NON_NULL_LOCAL: MessageKey = ecj(
    "W4616",
    "Redundant null check: The variable {0} is specified as @{1}",
);
pub const SPECD_NON_NULL_LOCAL_COMPARISON: MessageKey = ecj(
    "W4617",
    "Null comparison always yields false: The variable {0} is specified as @{1}",
);
pub const REDUNDANT_CHECK_AGAINST_NON_NULL_TYPE: MessageKey = ecj(
    "W4618",
    "Redundant null check: comparing '{0}' against null",
);
pub const REDUNDANT_CHECK_ON_NON_NULL_MESSAGE_SEND: MessageKey = ecj(
    "W4619",
    "Redundant null check: The method {0} cannot return null",
);
pub const NON_NULL_MESSAGE_SEND_COMPARISON: MessageKey = ecj(
    "W4620",
    "Null comparison always yields false: The method {0} cannot return null",
);
pub const REDUNDANT_CHECK_ON_SPECD_NON_NULL_FIELD: MessageKey = ecj(
    "W4621",
    "Redundant null check: The field {0} is specified as @{1}",
);
pub const SPECD_NON_NULL_FIELD_COMPARISON: MessageKey = ecj(
    "W4622",
    "Null comparison always yields false: The field {0} is specified as @{1}",
);
pub const NONNULL_TYPE_VARIABLE_FROM_LEGACY: MessageKey = ecj(
    "W4623",
    "Unsafe interpretation of method return type as '@{0}' based on the receiver type '{1}'. Type '{2}' doesn't seem to be designed with null type annotations in mind",
);
pub const FREE_TYPE_VARIABLE_REFERENCE: MessageKey = ecj(
    "W4625",
    "Potential null pointer access: this expression has type '{0}', a free type variable that may represent a '@{1}' type",
);
pub const ARRAY_REFERENCE_POTENTIAL_NULL: MessageKey = ecj(
    "W4624",
    "Potential null pointer access: array element may be null",
);

pub const NULLITY_MISMATCH_TYPE_ARGUMENT: MessageKey = ecj(
    "W4626",
    "Null constraint mismatch: The type '{1}' is not a valid substitute for the type parameter '{0}'",
);

pub const ILLEGAL_RETURN_NULLITY_REDEFINITION: MessageKey = ecj(
    "W4627",
    "The return type is incompatible with '{1}' returned from {0} (mismatching null constraints)",
);

pub const ILLEGAL_RETURN_NULLITY_REDEFINITION_FREE_TYPE_VARIABLE: MessageKey = ecj(
    "W4628",
    "The return type is incompatible with the free type variable '{1}' returned from {0} (mismatching null constraints)",
);

pub const ILLEGAL_REDEFINITION_TO_NON_NULL_PARAMETER: MessageKey = ecj(
    "W4629",
    "Illegal redefinition of parameter {0}, inherited method from {1} declares this parameter as @{2}",
);

pub const ILLEGAL_DEFINITION_TO_NON_NULL_PARAMETER: MessageKey = ecj(
    "W4630",
    "Illegal redefinition of parameter {0}, inherited method from {1} does not constrain this parameter",
);

pub const PARAMETER_LACKING_NON_NULL_ANNOTATION: MessageKey = ecj(
    "W4631",
    "Missing non-null annotation: inherited method from {0} specifies this parameter as @{1}",
);

pub const PARAMETER_LACKING_NULLABLE_ANNOTATION: MessageKey = ecj(
    "W4632",
    "Missing nullable annotation: inherited method from {0} specifies this parameter as @{1}",
);

pub const ILLEGAL_PARAMETER_NULLITY_REDEFINITION: MessageKey = ecj(
    "W4633",
    "Illegal redefinition of parameter {0}, inherited method from {1} declares this parameter as '{2}' (mismatching null constraints)",
);

pub const CANNOT_IMPLEMENT_INCOMPATIBLE_NULLNESS: MessageKey = ecj(
    "W4634",
    "The method {0}{1}({2}) from {3} cannot implement the corresponding method from {4} due to incompatible nullness constraints",
);

pub const INHERITED_PARAMETER_LACKING_NON_NULL_ANNOTATION: MessageKey = ecj(
    "W4635",
    "Parameter {0} of method {1} lacks a @{3} annotation as specified in type {2}",
);

pub const CONFLICTING_NULL_ANNOTATIONS: MessageKey = ecj(
    "W4636",
    "The default '@{0}' conflicts with the inherited '@{1}' annotation in the overridden method from {2}",
);

pub const CONFLICTING_INHERITED_NULL_ANNOTATIONS: MessageKey = ecj(
    "W4637",
    "Conflict between inherited null annotations '@{0}' declared in {1} versus '@{2}' declared in {3} ",
);

pub const UNINITIALIZED_NON_NULL_FIELD: MessageKey =
    ecj("W4638", "The @{0} field {1} may not have been initialized");

pub const UNINITIALIZED_NON_NULL_FIELD_HINT_MISSING_DEFAULT: MessageKey = ecj(
    "W4639",
    "The @{0} field {1} may not have been initialized. Note that a problem regarding missing 'default:' on 'switch' has been suppressed, which is perhaps related to this problem",
);

pub const UNINITIALIZED_FREE_TYPE_VARIABLE_FIELD: MessageKey = ecj(
    "W4640",
    "The field {0} may not have been initialized, whereas its type '{1}' is a free type variable that may represent a '@{2}' type",
);

pub const UNINITIALIZED_FREE_TYPE_VARIABLE_FIELD_HINT_MISSING_DEFAULT: MessageKey = ecj(
    "W4641",
    "The field {0} may not have been initialized, whereas its type '{1}' is a free type variable that may represent a '@{2}' type. Note that a problem regarding missing 'default:' on 'switch' has been suppressed, which is perhaps related to this problem",
);

pub const REDUNDANT_NULL_DEFAULT_ANNOTATION_PACKAGE: MessageKey = ecj(
    "W4642",
    "Nullness default is redundant with a default specified for the enclosing package {0}",
);

pub const REDUNDANT_NULL_DEFAULT_ANNOTATION_TYPE: MessageKey = ecj(
    "W4643",
    "Nullness default is redundant with a default specified for the enclosing type {0}",
);

pub const REDUNDANT_NULL_DEFAULT_ANNOTATION_METHOD: MessageKey = ecj(
    "W4644",
    "Nullness default is redundant with a default specified for the enclosing method {0}",
);

pub const REDUNDANT_NULL_DEFAULT_ANNOTATION_LOCAL: MessageKey = ecj(
    "W4645",
    "Nullness default is redundant with a default specified for the variable {0}",
);

pub const REDUNDANT_NULL_DEFAULT_ANNOTATION_FIELD: MessageKey = ecj(
    "W4646",
    "Nullness default is redundant with a default specified for the field {0}",
);

pub const REDUNDANT_NULL_ANNOTATION: MessageKey = ecj(
    "W4647",
    "The nullness annotation is redundant with a default that applies to this location",
);
pub const ENUM_SWITCH_CANNOT_TARGET_FIELD: MessageKey = ecj(
    "M3200",
    "The field {0}.{1} cannot be referenced from an enum case label; only enum constants can be used in enum switch",
);
pub const ENUM_CONSTANT_IN_PARENTHESES: MessageKey = ecj(
    "M3201",
    "Enum constants cannot be surrounded by parenthesis",
);
pub const STATIC_REFERENCE_TO_OUTER_LOCAL: MessageKey = ecj(
    "M3202",
    "Cannot make a static reference to the non-static variable {0}",
);
pub const CANNOT_INFER_INVOCATION_TYPE: MessageKey =
    ecj("M4594", "Cannot infer type argument(s) for <{0}> {1}");
pub const UNDEFINED_SUPER_IN_DEFAULT_CONSTRUCTOR: MessageKey = ecj(
    "M4596",
    "Implicit super constructor {0}() is undefined for default constructor. Must define an explicit constructor",
);
pub const UNDEFINED_IMPLICIT_SUPER: MessageKey = ecj(
    "M4597",
    "Implicit super constructor {0}() is undefined. Must explicitly invoke another constructor",
);
pub const MISSING_ENUM_CONSTANT_CASE: MessageKey = ecj(
    "W4662",
    "The enum constant {1} needs a corresponding case label in this enum switch on {0}",
);
pub const SWITCH_EXPRESSION_LACKS_DEFAULT: MessageKey =
    ecj("M4591", "A switch expression should have a default case");
pub const SWITCH_EXPRESSION_LACKS_PATTERNS: MessageKey = ecj(
    "M4592",
    "A switch expression should have a default case, or add the missing case patterns: {0}",
);
pub const ENHANCED_SWITCH_LACKS_PATTERNS: MessageKey = ecj(
    "M4593",
    "An enhanced switch statement should be exhaustive; a default label expected, or add the missing case patterns: {0}",
);
pub const NULL_CASE_ONLY_OR_FIRST: MessageKey = ecj(
    "M3203",
    "A null case label has to be either the only expression in a case label or the first expression followed only by a default",
);
pub const RECORD_COMPONENT_MISMATCH: MessageKey = ecj(
    "M3292",
    "Record component with type {0} is not compatible with type {1}",
);
pub const UNEXPECTED_SWITCH_PATTERN_TYPE: MessageKey =
    ecj("M3293", "Unexpected type {0}, expected class or array type");
pub const CASE_DEFAULT_ONLY_AS_SECOND: MessageKey = ecj(
    "M3204",
    "A 'default' can occur after 'case' only as a second case label expression and that too only if 'null' precedes  in 'case null, default' ",
);
pub const SAFE_VARARGS_ON_FIXED_ARITY: MessageKey = ecj(
    "M3205",
    "@SafeVarargs annotation cannot be applied to fixed arity method {0}",
);
pub const SAFE_VARARGS_ON_NON_FINAL_INSTANCE: MessageKey = ecj(
    "M3206",
    "@SafeVarargs annotation cannot be applied to non-final instance method {0}",
);
pub const REPEATABLE_TARGET_MISMATCH: MessageKey = ecj(
    "M3207",
    "The container annotation type @{0} is allowed at targets where the repeatable annotation type @{1} is not: {2}",
);
pub const ILLEGAL_MODIFIER_FOR_VARIABLE: MessageKey = ecj(
    "M3208",
    "Illegal modifier for the variable {0}; only final is permitted",
);
pub const STATIC_LOCAL_RECORD: MessageKey = ecj(
    "M3209",
    "A local class or interface {0} is implicitly static; cannot have explicit static declaration",
);
pub const INCOMPATIBLE_CASE_TYPE: MessageKey = ecj(
    "M3199",
    "Case constant of type {0} is incompatible with switch selector type {1}",
);
pub const REPEATABLE_WITH_REPEATING_CONTAINER: MessageKey = ecj(
    "W4703",
    "The repeatable annotation @{0} may not be present where its container annotation type @{1} is repeated",
);
pub const ILLEGAL_CLASS_LITERAL_TYPE_VAR: MessageKey =
    ecj("M3298", "Illegal class literal for the type parameter {0}");
pub const ILLEGAL_MODIFIER_FOR_ANNOTATION_FIELD: MessageKey = ecj(
    "M3296",
    "Illegal modifier for the annotation field {0}.{1}; only public, static & final are permitted",
);
pub const ILLEGAL_MODIFIER_FOR_ANNOTATION_METHOD: MessageKey = ecj(
    "M3297",
    "Illegal modifier for the annotation attribute {0}.{1}; only public & abstract are permitted",
);
pub const ANNOTATION_CIRCULARITY: MessageKey = ecj(
    "M3294",
    "Cycle detected: a cycle exists between annotation attributes of {0} and {1}",
);
pub const ILLEGAL_TYPE_ANNOTATION_FOR_VOID_METHOD: MessageKey = ecj(
    "M3147",
    "Type annotation is illegal for a method that returns void",
);
pub const METHOD_WITH_CONSTRUCTOR_NAME: MessageKey =
    ecj("W4721", "This method has a constructor name");
pub const ANNOTATION_AS_SUPERINTERFACE: MessageKey = ecj(
    "W4722",
    "The annotation type {0} should not be used as a superinterface for {1}",
);
pub const ACCIDENTAL_BOOLEAN_ASSIGNMENT: MessageKey = ecj(
    "W4723",
    "Possible accidental assignment in place of a comparison. A condition expression should not be reduced to an assignment",
);
pub const METHOD_VARARGS_NEED_CAST: MessageKey = ecj(
    "W4724",
    "Type {0} of the last argument to method {2}({3}) doesn't exactly match the vararg parameter type. Cast to {1} to confirm the non-varargs invocation, or pass individual arguments of type {5} for a varargs invocation.",
);
pub const CONSTRUCTOR_VARARGS_NEED_CAST: MessageKey = ecj(
    "W4725",
    "Type {0} of the last argument to constructor {2}({3}) doesn't exactly match the vararg parameter type. Cast to {1} to confirm the non-varargs invocation, or pass individual arguments of type {4} for a varargs invocation.",
);
pub const UNNECESSARY_INSTANCEOF: MessageKey = ecj(
    "W4726",
    "The expression of type {0} is already an instance of type {1}",
);
pub const CHAR_ARRAY_IN_CONCATENATION: MessageKey =
    ecj("W4727", "Must explicitly convert the char[] to a String");
pub const INCOMPATIBLE_EXCEPTION_NON_INHERITED: MessageKey = ecj(
    "W4728",
    "Exception {0} is not compatible with throws clause in {1}, thus this interface cannot be implemented",
);
pub const UNDOCUMENTED_EMPTY_BLOCK: MessageKey = ecj("W4720", "Empty block should be documented");
pub const PARAMETER_ASSIGNMENT: MessageKey =
    ecj("W4960", "The parameter {0} should not be assigned");
pub const UNQUALIFIED_FIELD_ACCESS: MessageKey =
    ecj("W4961", "Unqualified access to the field {0}.{1} ");
pub const BOXING_CONVERSION: MessageKey =
    ecj("W4962", "The expression of type {0} is boxed into {1}");
pub const UNBOXING_CONVERSION: MessageKey =
    ecj("W4963", "The expression of type {0} is unboxed into {1}");
pub const REDUNDANT_SUPERINTERFACE: MessageKey = ecj(
    "W4964",
    "Redundant superinterface {0} for the type {1}, already defined by {2}",
);
pub const MISSING_DEFAULT_CASE: MessageKey =
    ecj("W4965", "The switch statement should have a default case");
pub const MISSING_ENUM_DEFAULT_CASE: MessageKey = ecj(
    "W4966",
    "The switch over the enum type {0} should have a default case",
);
pub const MISSING_ENUM_CONSTANT_CASE_DESPITE_DEFAULT: MessageKey = ecj(
    "W4967",
    "The enum constant {1} should have a corresponding case label in this enum switch on {0}. To suppress this problem, add a comment //$CASES-OMITTED$ on the line above the 'default:'",
);
pub const NON_EXTERNALIZED_STRING_LITERAL: MessageKey = ecj(
    "W4968",
    "Non-externalized string literal; it should be followed by //$NON-NLS-<n>$",
);
pub const UNNECESSARY_NLS_TAG: MessageKey = ecj("W4969", "Unnecessary $NON-NLS$ tag");
pub const TASK: MessageKey = ecj("W4970", "{0}{1}");
pub const REDUNDANT_TYPE_ARGUMENTS: MessageKey =
    ecj("W4971", "Redundant specification of type arguments <{0}>");
pub const UNUSED_PARAMETER: MessageKey = ecj("W4972", "The value of the parameter {0} is not used");
pub const UNUSED_EXCEPTION_PARAMETER: MessageKey = ecj(
    "W4973",
    "The value of the exception parameter {0} is not used",
);
pub const UNUSED_TYPE_PARAMETER: MessageKey = ecj("W4974", "Unused type parameter {0}");
pub const UNUSED_METHOD_THROWN_EXCEPTION: MessageKey = ecj(
    "W4975",
    "The declared exception {3} is not actually thrown by the method {1}({2}) from type {0}",
);
pub const FIELD_MISSING_DEPRECATED: MessageKey = ecj(
    "W4977",
    "The deprecated field {0}.{1} should be annotated with @Deprecated",
);
pub const METHOD_MISSING_DEPRECATED: MessageKey = ecj(
    "W4978",
    "The deprecated method {0}({1}) of type {2} should be annotated with @Deprecated",
);
pub const TYPE_MISSING_DEPRECATED: MessageKey = ecj(
    "W4979",
    "The deprecated type {0} should be annotated with @Deprecated",
);
pub const METHOD_CAN_BE_STATIC: MessageKey = ecj(
    "W4980",
    "The method {1}({2}) from the type {0} can be declared as static",
);
pub const METHOD_CAN_POTENTIALLY_BE_STATIC: MessageKey = ecj(
    "W4981",
    "The method {1}({2}) from the type {0} can potentially be declared as static",
);
pub const EMULATED_FIELD_READ: MessageKey = ecj(
    "W4982",
    "Read access to enclosing field {0}.{1} is emulated by a synthetic accessor method",
);
pub const EMULATED_FIELD_WRITE: MessageKey = ecj(
    "W4983",
    "Write access to enclosing field {0}.{1} is emulated by a synthetic accessor method",
);
pub const EMULATED_METHOD_ACCESS: MessageKey = ecj(
    "W4984",
    "Access to enclosing method {1}({2}) from the type {0} is emulated by a synthetic accessor method",
);
pub const EMULATED_CONSTRUCTOR_ACCESS: MessageKey = ecj(
    "W4985",
    "Access to enclosing constructor {0}({1}) is emulated by a synthetic accessor method",
);
pub const MISSING_NULL_DEFAULT_ON_PACKAGE: MessageKey = ecj(
    "W4991",
    "A default nullness annotation has not been specified for the package {0}",
);
pub const MISSING_NULL_DEFAULT_ON_TYPE: MessageKey = ecj(
    "W4992",
    "A default nullness annotation has not been specified for the type {0}",
);
pub const JAVADOC_MISSING: MessageKey =
    ecj("W4993", "Javadoc: Missing comment for {0} declaration");
pub const JAVADOC_MISSING_PARAM: MessageKey =
    ecj("W4994", "Javadoc: Missing tag for parameter {0}");
pub const JAVADOC_MISSING_RETURN: MessageKey = ecj("W4995", "Javadoc: Missing tag for return type");
pub const JAVADOC_MISSING_THROWS: MessageKey =
    ecj("W4996", "Javadoc: Missing tag for declared exception {0}");
pub const JAVADOC_MISSING_USES: MessageKey = ecj("W4997", "Javadoc: Missing uses tag");
pub const JAVADOC_MISSING_PROVIDES: MessageKey = ecj("W4998", "Javadoc: Missing provides tag");
pub const JAVADOC_INVALID_TAG: MessageKey = ecj("W5001", "Javadoc: Invalid tag");
pub const JAVADOC_UNEXPECTED_TAG: MessageKey = ecj("W5002", "Javadoc: Unexpected tag");
pub const JAVADOC_UNTERMINATED_TAG: MessageKey =
    ecj("W5003", "Javadoc: Missing closing brace for inline tag");
pub const JAVADOC_MISSING_DESCRIPTION: MessageKey = ecj(
    "W5004",
    "Javadoc: Description expected after this reference",
);
pub const JAVADOC_EMPTY_TAG: MessageKey = ecj("W5005", "Javadoc: Description expected after @{0}");
pub const JAVADOC_DUPLICATE_RETURN: MessageKey =
    ecj("W5006", "Javadoc: Duplicate tag for return type");
pub const JAVADOC_MISSING_PARAM_NAME: MessageKey = ecj("W5007", "Javadoc: Missing parameter name");
pub const JAVADOC_INVALID_PARAM_NAME: MessageKey = ecj("W5008", "Javadoc: Invalid param tag name");
pub const JAVADOC_INVALID_TYPE_PARAM: MessageKey =
    ecj("W5009", "Javadoc: Invalid param tag type parameter name");
pub const JAVADOC_MISSING_THROWS_NAME: MessageKey = ecj("W5010", "Javadoc: Missing class name");
pub const JAVADOC_INVALID_THROWS_CLASS: MessageKey = ecj("W5011", "Javadoc: Invalid class name");
pub const JAVADOC_MISSING_USES_NAME: MessageKey = ecj("W5012", "Javadoc: Missing uses class name");
pub const JAVADOC_INVALID_USES: MessageKey = ecj("W5013", "Javadoc: Invalid uses class");
pub const JAVADOC_MISSING_PROVIDES_NAME: MessageKey =
    ecj("W5014", "Javadoc: Missing provides class name");
pub const JAVADOC_INVALID_PROVIDES: MessageKey = ecj("W5015", "Javadoc: Invalid provides class");
pub const JAVADOC_MISSING_REFERENCE: MessageKey = ecj("W5016", "Javadoc: Missing reference");
pub const JAVADOC_INVALID_REFERENCE: MessageKey = ecj("W5017", "Javadoc: Invalid reference");
pub const JAVADOC_INVALID_URL: MessageKey = ecj(
    "W5018",
    "Javadoc: Invalid URL reference. Double quote the reference or use the href syntax",
);
pub const JAVADOC_INVALID_HREF: MessageKey = ecj("W5019", "Javadoc: Malformed link reference");
pub const JAVADOC_INVALID_ARGUMENTS: MessageKey =
    ecj("W5020", "Javadoc: Invalid parameters declaration");
pub const JAVADOC_MALFORMED_REFERENCE: MessageKey = ecj(
    "W5021",
    "Javadoc: Malformed reference (missing end space separator)",
);
pub const JAVADOC_MISSING_HASH: MessageKey = ecj("W5022", "Javadoc: Missing #: \"{0}\"");
pub const JAVADOC_UNEXPECTED_TEXT: MessageKey = ecj("W5023", "Javadoc: Unexpected text");
pub const JAVADOC_INVALID_VALUE: MessageKey = ecj(
    "W5024",
    "Javadoc: Only static field reference is allowed for @value tag",
);
pub const JAVADOC_MEMBER_QUALIFICATION: MessageKey =
    ecj("W5025", "Javadoc: Invalid member type qualification");
pub const JAVADOC_INVALID_SNIPPET: MessageKey =
    ecj("W5026", "Javadoc: Space required after snippet tag");
pub const JAVADOC_UNDECLARED_PARAM: MessageKey =
    ecj("W5027", "Javadoc: Parameter {0} is not declared");
pub const JAVADOC_DUPLICATE_PARAM: MessageKey =
    ecj("W5028", "Javadoc: Duplicate tag for parameter");
pub const JAVADOC_UNDECLARED_EXCEPTION: MessageKey =
    ecj("W5029", "Javadoc: Exception {0} is not declared");
pub const JAVADOC_UNDEFINED_TYPE: MessageKey =
    ecj("W5030", "Javadoc: {0} cannot be resolved to a type");
pub const JAVADOC_HIDDEN_TYPE: MessageKey = ecj("W5031", "Javadoc: The type {0} is not visible");
pub const JAVADOC_DEPRECATED_TYPE: MessageKey = ecj("W5032", "Javadoc: The type {0} is deprecated");
pub const JAVADOC_HIDDEN_REFERENCE: MessageKey = ecj(
    "W5033",
    "Javadoc: '{0}' visibility for malformed doc comments hides this '{1}' reference",
);
pub const JAVADOC_UNDEFINED_FIELD: MessageKey =
    ecj("W5034", "Javadoc: {0} cannot be resolved or is not a field");
pub const JAVADOC_HIDDEN_FIELD: MessageKey = ecj("W5035", "Javadoc: The field {0} is not visible");
pub const JAVADOC_DEPRECATED_FIELD: MessageKey =
    ecj("W5036", "Javadoc: The field {0}.{1} is deprecated");
pub const JAVADOC_UNDEFINED_METHOD: MessageKey = ecj(
    "W5037",
    "Javadoc: The method {1}({2}) is undefined for the type {0}",
);
pub const JAVADOC_HIDDEN_METHOD: MessageKey = ecj(
    "W5038",
    "Javadoc: The method {1}({2}) from the type {0} is not visible",
);
pub const JAVADOC_MISMATCHED_METHOD: MessageKey = ecj(
    "W5039",
    "Javadoc: The method {1}({2}) in the type {0} is not applicable for the arguments ({3})",
);
pub const JAVADOC_DEPRECATED_METHOD: MessageKey = ecj(
    "W5040",
    "Javadoc: The method {1}({2}) from the type {0} is deprecated",
);
pub const JAVADOC_UNDEFINED_CONSTRUCTOR: MessageKey =
    ecj("W5041", "Javadoc: The constructor {0}({1}) is undefined");
pub const JAVADOC_HIDDEN_CONSTRUCTOR: MessageKey =
    ecj("W5042", "Javadoc: The constructor {0}({1}) is not visible");
pub const JAVADOC_DEPRECATED_CONSTRUCTOR: MessageKey =
    ecj("W5043", "Javadoc: The constructor {0}({1}) is deprecated");
pub const EMULATED_REFERENCE: MessageKey = ecj(
    "W4990",
    "Access to {1}({2}) from the type {0} is emulated by a synthetic accessor method",
);
pub const OVERRIDES_DEPRECATED: MessageKey = ecj(
    "W4986",
    "The method {0} overrides a deprecated method from {1}",
);
pub const OVERRIDES_DEPRECATED_SINCE: MessageKey = ecj(
    "W4987",
    "The method {0} overrides a method from {1} that is deprecated since version {2}",
);
pub const OVERRIDES_REMOVED: MessageKey = ecj(
    "W4988",
    "The method {0} overrides a method from {1} that has been deprecated and marked for removal",
);
pub const OVERRIDES_REMOVED_SINCE: MessageKey = ecj(
    "W4989",
    "The method {0} overrides a method from {1} that has been deprecated since version {2} and marked for removal",
);
pub const UNUSED_CONSTRUCTOR_THROWN_EXCEPTION: MessageKey = ecj(
    "W4976",
    "The declared exception {2} is not actually thrown by the constructor {0}({1})",
);
pub const UNSTABLE_AUTOMATIC_MODULE: MessageKey = ecj(
    "W4850",
    "Name of automatic module '{0}' is unstable, it is derived from the module's file name.",
);
pub const DEPRECATED_MODULE: MessageKey = ecj("W4851", "The module {0} is deprecated");
pub const DEPRECATED_MODULE_SINCE: MessageKey =
    ecj("W4852", "The module {0} is deprecated since version {1}");
pub const REMOVED_MODULE: MessageKey = ecj(
    "W4853",
    "The module {0} has been deprecated and marked for removal",
);
pub const REMOVED_MODULE_SINCE: MessageKey = ecj(
    "W4854",
    "The module {0} has been deprecated since version {1} and marked for removal",
);
pub const TYPE_NOT_PUBLIC_IN_API: MessageKey = ecj(
    "W4855",
    "The type {0} is not accessible to clients that require this module",
);
pub const TYPE_NOT_EXPORTED_IN_API: MessageKey =
    ecj("W4856", "The type {0} is not exported from this module");
pub const TYPE_NOT_REQUIRED_IN_API: MessageKey = ecj(
    "W4857",
    "The type {0} from module {1} may not be accessible to clients due to missing 'requires transitive'",
);
pub const PREVIEW_API_USED: MessageKey = ecj(
    "W4858",
    "You are using an API that is part of the preview feature '{0}' and may be removed in future",
);
pub const PREVIEW_API_DISABLED: MessageKey = ecj(
    "M4500",
    "This API is part of the preview feature '{0}' which is disabled by default. Use --enable-preview to enable",
);

pub const UNNAMED_PACKAGE_IN_NAMED_MODULE: MessageKey = ecj(
    "M4751",
    "Must declare a named package because this compilation unit is associated to the named module '{0}'",
);

pub const ILLEGAL_MODIFIER_FOR_MODULE: MessageKey = ecj(
    "M4610",
    "Illegal modifier for module {0}; only open is permitted",
);

pub const MODIFIER_ON_REQUIRES_JAVA_BASE: MessageKey = ecj(
    "M4611",
    "Modifiers are not allowed for dependence on module 'java.base'",
);

pub const MODIFIER_TRANSITIVE_ON_REQUIRES_JAVA_BASE_BELOW_25: MessageKey = ecj(
    "M4612",
    "Modifiers are not allowed for dependence on module 'java.base' for source level below 25",
);

pub const CYCLIC_MODULE_DEPENDENCY: MessageKey = ecj(
    "M4613",
    "Cycle exists in module dependencies, Module {0} requires itself via {1}",
);

pub const INVALID_SERVICE_IMPL_TYPE: MessageKey = ecj(
    "M4614",
    "Invalid service implementation {0}, must be a public class or interface type",
);

pub const ABSTRACT_SERVICE_IMPLEMENTATION: MessageKey = ecj(
    "M4615",
    "Invalid service implementation, the type {0} is abstract",
);

pub const NESTED_SERVICE_IMPL: MessageKey = ecj(
    "M4616",
    "Invalid service implementation, the type {0} is an inner class",
);

pub const SERVICE_IMPL_DEFAULT_CONSTRUCTOR_NOT_PUBLIC: MessageKey = ecj(
    "M4617",
    "The no-arg constructor of service implementation {0} is not public",
);

pub const DISCOURAGED_REFERENCE: MessageKey = ecj("W4950", "Discouraged access: {0}");
pub const FORBIDDEN_REFERENCE: MessageKey = ecj("W4951", "Access restriction: {0}");

pub const CANONICAL_PARAMETER_NAME: MessageKey = ecj(
    "W5304",
    "Illegal parameter name {0} in canonical constructor, expected {1}, the corresponding component name",
);
pub const RECORD_ILLEGAL_VARARG: MessageKey = ecj(
    "W5305",
    "The variable argument type {0} of the record {1} must be the last parameter",
);
pub const RECORD_PATTERN_DIMENSIONS: MessageKey =
    ecj("W5307", "A record pattern may not specify dimensions");
pub const MIXED_CASE_KINDS: MessageKey = ecj(
    "W5302",
    "Mixing of '->' and ':' case statement styles is not allowed within a switch",
);
pub const PATTERN_VARIABLE_REASSIGNED: MessageKey = ecj(
    "W5303",
    "The pattern variable {0} is final and cannot be assigned again",
);
pub const NAMED_PATTERN_VARIABLES: MessageKey =
    ecj("W5301", "Named pattern variables are not allowed here");
pub const MULTI_CONSTANT_CASE_LABELS: MessageKey = ecj(
    "W5246",
    "Multi-constant case labels supported from Java 14 onwards only",
);
pub const ARROW_IN_CASE_STATEMENT: MessageKey = ecj(
    "W5247",
    "Arrow in case statement supported from Java 14 onwards only",
);
pub const SWITCH_EXPRESSIONS_NOT_SUPPORTED: MessageKey = ecj(
    "W5248",
    "Switch Expressions are supported from Java 14 onwards only",
);

pub const OVERRIDDEN_BY_INAPPLICABLE: MessageKey = ecj(
    "W4750",
    "The method {0}({1}) of type {2} cannot be invoked as it is overridden by an inapplicable method",
);

pub const VOID_EXPRESSION: MessageKey = ecj("W4751", "This expression yields no value");
pub const VOID_RESULT: MessageKey = ecj("W4752", "Cannot return a void result");

pub const DIAMOND_WITH_TYPE_ARGUMENTS: MessageKey = ecj(
    "W4753",
    "Explicit type arguments cannot be used with '<>' in an allocation expression",
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecj_message_codes_are_unique() {
        let source = include_str!("ecj_messages.rs");
        let before_tests = source.split("#[cfg(test)]").next().unwrap_or(source);
        let mut codes = std::collections::HashSet::new();
        let mut rest = before_tests;
        while let Some(pos) = rest.find("\"W") {
            rest = &rest[pos + 1..];
            let Some(end) = rest.find('"') else {
                break;
            };
            let code = &rest[..end];
            if code.len() == 5 && code[1..].bytes().all(|b| b.is_ascii_digit()) {
                assert!(codes.insert(code.to_string()), "duplicate ECJ code {code}");
            }
            rest = &rest[end + 1..];
        }
        assert!(codes.contains("W4648"));
        assert!(codes.contains("W4660"));
        assert!(codes.contains("W4661"));
        assert!(codes.contains("W4668"));
    }

    #[test]
    fn local_type_hiding_codes() {
        assert_eq!(TYPE_HIDING_TYPE.code, "W4575");
        assert_eq!(TYPE_HIDING_TYPE_PARAMETER_FROM_TYPE.code, "W4576");
        assert_eq!(TYPE_HIDING_TYPE_PARAMETER_FROM_METHOD.code, "W4577");
        assert_eq!(HIDING_ENCLOSING_TYPE.code, "W4578");
        assert_eq!(UNSAFE_RAW_GENERIC_CONSTRUCTOR.code, "W4579");
        assert_eq!(UNSAFE_RAW_GENERIC_METHOD.code, "W4580");
        assert_eq!(UNSAFE_RAW_FIELD_ASSIGNMENT.code, "W4581");
        assert_eq!(CANNOT_OVERRIDE_STATIC_WITH_INSTANCE.code, "W4582");
        assert_eq!(CANNOT_HIDE_INSTANCE_WITH_STATIC.code, "W4583");
    }
}
