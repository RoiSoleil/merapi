use merapi_diag::{Diagnostic, MessageKey};

pub fn without_empty_location(d: &Diagnostic) -> Option<Diagnostic> {
    let (key, location) = if d.key == CANT_RESOLVE_VAR {
        (CANT_RESOLVE_VAR_NO_LOCATION, 1)
    } else if d.key == CANT_RESOLVE_TYPE {
        (CANT_RESOLVE_TYPE_NO_LOCATION, 1)
    } else if d.key == CANT_RESOLVE_METHOD {
        (CANT_RESOLVE_METHOD_NO_LOCATION, 2)
    } else {
        return None;
    };
    if !d.args.get(location).is_some_and(String::is_empty) {
        return None;
    }
    let mut out = d.clone();
    out.key = key;
    out.args.truncate(location);
    Some(out)
}

pub const CANT_RESOLVE_VAR: MessageKey = MessageKey {
    code: "M2001",
    merapi: "cannot find variable `{0}` in {1}",
    javac: "cannot find symbol\n  symbol:   variable {0}\n  location: {1}",
    ecj: "{0} cannot be resolved to a variable",
    raw: "compiler.err.cant.resolve.location: kindname.variable, {0}, , , {1:loc}",
};

pub const CANT_RESOLVE_VAR_NO_LOCATION: MessageKey = MessageKey {
    code: "M2673",
    merapi: "cannot find variable `{0}`",
    javac: "cannot find symbol\n  symbol: variable {0}",
    ecj: "{0} cannot be resolved or is not a field",
    raw: "compiler.err.cant.resolve: kindname.variable, {0}, , ",
};

pub const UNDEFINED_NAME: MessageKey = MessageKey {
    code: "M2719",
    merapi: "cannot resolve `{0}`",
    javac: "cannot find symbol\n  symbol: variable {0}",
    ecj: "{0} cannot be resolved",
    raw: "compiler.err.cant.resolve: kindname.variable, {0}, , ",
};

pub const CANT_RESOLVE_METHOD_NO_LOCATION: MessageKey = MessageKey {
    code: "M2674",
    merapi: "cannot find method `{0}({1})`",
    javac: "cannot find symbol\n  symbol: method {0}({1})",
    ecj: "The method {0}({1}) is undefined",
    raw: "compiler.err.cant.resolve.args: kindname.method, {0}, , {1}",
};

pub const CANT_RESOLVE_GENERIC_METHOD_NO_LOCATION: MessageKey = MessageKey {
    code: "M2674",
    merapi: "cannot find method `<{2}>{0}({1})`",
    javac: "cannot find symbol\n  symbol: method <{2}>{0}({1})",
    ecj: "The method {0}({1}) is undefined",
    raw: "compiler.err.cant.resolve.args.params: kindname.method, {0}, {2}, {1}",
};

pub const CANT_RESOLVE_TYPE: MessageKey = MessageKey {
    code: "M2002",
    merapi: "cannot find class `{0}` in {1}",
    javac: "cannot find symbol\n  symbol:   class {0}\n  location: {1}",
    ecj: "{0} cannot be resolved to a type",
    raw: "compiler.err.cant.resolve.location: kindname.class, {0}, , , {1:loc}",
};

pub const CANT_RESOLVE_TYPE_NO_LOCATION: MessageKey = MessageKey {
    code: "M4100",
    merapi: "cannot find class `{0}`",
    javac: "cannot find symbol\n  symbol: class {0}",
    ecj: "{0} cannot be resolved to a type",
    raw: "compiler.err.cant.resolve: kindname.class, {0}, , ",
};

pub const CANT_RESOLVE_METHOD: MessageKey = MessageKey {
    code: "M2003",
    merapi: "cannot find method `{0}({1})` in {2}",
    javac: "cannot find symbol\n  symbol:   method {0}({1})\n  location: {2}",
    ecj: "The method {0}({1}) is undefined for the type {3}",
    raw: "compiler.err.cant.resolve.location.args: kindname.method, {0}, , {1}, {2:loc}",
};

pub const CANT_RESOLVE_CONSTRUCTOR: MessageKey = MessageKey {
    code: "M2003",
    merapi: "cannot find constructor `{0}({1})` in {2}",
    javac: "cannot find symbol\n  symbol:   constructor {0}({1})\n  location: {2}",
    ecj: "The constructor {0}({1}) is undefined",
    raw: "compiler.err.cant.resolve.location.args: kindname.constructor, {0}, , {1}, {2:loc}",
};

pub const CANT_RESOLVE_GENERIC_METHOD: MessageKey = MessageKey {
    code: "M2003",
    merapi: "cannot find method `<{4}>{0}({1})` in {2}",
    javac: "cannot find symbol\n  symbol:   method <{4}>{0}({1})\n  location: {2}",
    ecj: "The method {0}({1}) is undefined for the type {3}",
    raw: "compiler.err.cant.resolve.location.args.params: kindname.method, {0}, {4}, {1}, {2:loc}",
};

pub const PACKAGE_DOES_NOT_EXIST: MessageKey = MessageKey {
    code: "M2004",
    merapi: "package `{0}` does not exist",
    javac: "package {0} does not exist",
    ecj: "{0} cannot be resolved",
    raw: "compiler.err.doesnt.exist: {0}",
};

pub const INCOMPATIBLE_TYPES: MessageKey = MessageKey {
    code: "M2005",
    merapi: "mismatched types: `{0}` cannot be converted to `{1}`",
    javac: "incompatible types: {0} cannot be converted to {1}",
    ecj: "Type mismatch: cannot convert from {0} to {1}",
    raw: "compiler.err.prob.found.req: (compiler.misc.inconvertible.types: {0}, {1})",
};

pub const INCOMPATIBLE_TYPES_CONDITIONAL: MessageKey = MessageKey {
    code: "M3146",
    merapi: "mismatched types: `{0}` cannot be converted to `{1}`",
    javac: "incompatible types: {0} cannot be converted to {1}",
    ecj: "Incompatible conditional operand types {0} and {1}",
    raw: "compiler.err.prob.found.req: (compiler.misc.inconvertible.types: {0}, {1})",
};

pub const POSSIBLE_LOSS: MessageKey = MessageKey {
    code: "M2006",
    merapi: "mismatched types: converting `{0}` to `{1}` may lose precision",
    javac: "incompatible types: possible lossy conversion from {0} to {1}",
    ecj: "Type mismatch: cannot convert from {0} to {1}",
    raw: "compiler.err.prob.found.req: (compiler.misc.possible.loss.of.precision: {0}, {1})",
};

pub const INCONVERTIBLE_CAST: MessageKey = MessageKey {
    code: "M2007",
    merapi: "cannot cast `{0}` to `{1}`",
    javac: "incompatible types: {0} cannot be converted to {1}",
    ecj: "Cannot cast from {0} to {1}",
    raw: "compiler.err.prob.found.req: (compiler.misc.inconvertible.types: {0}, {1})",
};

pub const MISSING_RETURN: MessageKey = MessageKey {
    code: "M2008",
    merapi: "missing return statement in a method returning `{0}`",
    javac: "missing return statement",
    ecj: "This method must return a result of type {0}",
    raw: "compiler.err.missing.ret.stmt",
};

pub const MISSING_RETURN_HINT_MISSING_DEFAULT: MessageKey = MessageKey {
    code: "M4763",
    merapi: "missing return statement in a method returning `{0}`",
    javac: "missing return statement",
    ecj: "This method must return a result of type {0}. Note that a problem regarding missing 'default:' on 'switch' has been suppressed, which is perhaps related to this problem",
    raw: "compiler.err.missing.ret.stmt",
};

pub const UNREACHABLE: MessageKey = MessageKey {
    code: "M2009",
    merapi: "unreachable statement",
    javac: "unreachable statement",
    ecj: "Unreachable code",
    raw: "compiler.err.unreachable.stmt",
};

pub const CANT_APPLY_METHOD: MessageKey = MessageKey {
    code: "M2010",
    merapi: "method `{0}` of {2} `{3}` cannot be applied to `({5})`: {6}",
    javac: "method {0} in {2} {3} cannot be applied to given types;\n  required: {4}\n  found:    {5}\n  reason: {6}",
    ecj: "The method {0}({4}) in the type {3} is not applicable for the arguments ({5})",
    raw: "compiler.err.cant.apply.symbol: kindname.method, {0}, {4:args}, {5:args}, {2:kind}, {3}, {6:frag}",
};

pub const CANT_APPLY_CTOR: MessageKey = MessageKey {
    code: "M2011",
    merapi: "constructor `{0}` of {2} `{3}` cannot be applied to `({5})`: {6}",
    javac: "constructor {0} in {2} {3} cannot be applied to given types;\n  required: {4}\n  found:    {5}\n  reason: {6}",
    ecj: "The constructor {0}({5}) is undefined",
    raw: "compiler.err.cant.apply.symbol: kindname.constructor, {0}, {4:args}, {5:args}, {2:kind}, {3}, {6:frag}",
};

pub const CANT_APPLY_SYMBOLS: MessageKey = MessageKey {
    code: "M2012",
    merapi: "no applicable {0} `{1}` for `({2})`{3}",
    javac: "no suitable {0} found for {1}({2}){3}",
    ecj: "The {0} {1}({2}) is undefined for the type {4}",
    raw: "compiler.err.cant.apply.symbols: {0:kind}, {1}, {2:args}{3}",
};

pub const REF_AMBIGUOUS: MessageKey = MessageKey {
    code: "M2013",
    merapi: "call to `{0}` is ambiguous: both {1} in {2} and {3} in {4} match",
    javac: "reference to {0} is ambiguous\n  both {1} in {2} and {3} in {4} match{6}",
    ecj: "The method {0}({5}) is ambiguous for the type {2}",
    raw: "compiler.err.ref.ambiguous: {0}, {1:ks}, {2}, {3:ks}, {4}",
};

pub const BAD_BINARY_OPERANDS: MessageKey = MessageKey {
    code: "M2014",
    merapi: "operator `{0}` cannot be applied to `{1}` and `{2}`",
    javac: "bad operand types for binary operator '{0}'\n  first type:  {1}\n  second type: {2}",
    ecj: "The operator {0} is undefined for the argument type(s) {1}, {2}",
    raw: "compiler.err.operator.cant.be.applied.1: {0}, {1}, {2}",
};

pub const BAD_UNARY_OPERAND: MessageKey = MessageKey {
    code: "M2015",
    merapi: "operator `{0}` cannot be applied to `{1}`",
    javac: "bad operand type {1} for unary operator '{0}'",
    ecj: "The operator {0} is undefined for the argument type(s) {1}",
    raw: "compiler.err.operator.cant.be.applied: {0}, {1}",
};

pub const INCOMPARABLE_TYPES: MessageKey = MessageKey {
    code: "M2016",
    merapi: "`{0}` and `{1}` cannot be compared",
    javac: "incomparable types: {0} and {1}",
    ecj: "Incompatible operand types {0} and {1}",
    raw: "compiler.err.incomparable.types: {0}, {1}",
};

pub const NON_STATIC_VAR: MessageKey = MessageKey {
    code: "M2017",
    merapi: "instance variable `{0}` used in a static context",
    javac: "non-static variable {0} cannot be referenced from a static context",
    ecj: "Cannot make a static reference to the non-static field {0}",
    raw: "compiler.err.non-static.cant.be.ref: kindname.variable, {0}",
};

pub const NON_STATIC_COMPONENT: MessageKey = MessageKey {
    code: "M4104",
    merapi: "record component `{0}` used in a static context",
    javac: "non-static record component {0} cannot be referenced from a static context",
    ecj: "Cannot make a static reference to the non-static field {0}",
    raw: "compiler.err.non-static.cant.be.ref: kindname.record.component, {0}",
};

pub const NON_STATIC_METHOD: MessageKey = MessageKey {
    code: "M2018",
    merapi: "instance method `{0}({1})` used in a static context",
    javac: "non-static method {0}({1}) cannot be referenced from a static context",
    ecj: "Cannot make a static reference to the non-static method {0}({1}) from the type {2}",
    raw: "compiler.err.non-static.cant.be.ref: kindname.method, {0}({1})",
};

pub const ALREADY_DEFINED_LOCAL: MessageKey = MessageKey {
    code: "M2019",
    merapi: "variable `{0}` is already defined in {1} `{2}`",
    javac: "variable {0} is already defined in {1} {2}",
    ecj: "Duplicate local variable {0}",
    raw: "compiler.err.already.defined: kindname.variable, {0}, {1:kind}, {2}",
};

pub const ALREADY_DEFINED_PARAMETER: MessageKey = MessageKey {
    code: "M2019",
    merapi: "variable `{0}` is already defined in {1} `{2}`",
    javac: "variable {0} is already defined in {1} {2}",
    ecj: "Duplicate parameter {0}",
    raw: "compiler.err.already.defined: kindname.variable, {0}, {1:kind}, {2}",
};

pub const LAMBDA_REDECLARES_PARAMETER: MessageKey = MessageKey {
    code: "M2019",
    merapi: "variable `{0}` is already defined in {1} `{2}`",
    javac: "variable {0} is already defined in {1} {2}",
    ecj: "Lambda expression's parameter {0} cannot redeclare another local variable defined in an enclosing scope. ",
    raw: "compiler.err.already.defined: kindname.variable, {0}, {1:kind}, {2}",
};

pub const LAMBDA_REDECLARES_LOCAL: MessageKey = MessageKey {
    code: "M2019",
    merapi: "variable `{0}` is already defined in {1} `{2}`",
    javac: "variable {0} is already defined in {1} {2}",
    ecj: "Lambda expression's local variable {0} cannot redeclare another local variable defined in an enclosing scope. ",
    raw: "compiler.err.already.defined: kindname.variable, {0}, {1:kind}, {2}",
};

pub const ALREADY_DEFINED_FIELD: MessageKey = MessageKey {
    code: "M2020",
    merapi: "field `{0}` is already defined in {1} `{2}`",
    javac: "variable {0} is already defined in {1} {2}",
    ecj: "Duplicate field {2}.{0}",
    raw: "compiler.err.already.defined: kindname.variable, {0}, {1:kind}, {2}",
};

pub const NAME_CLASH_SAME_ERASURE: MessageKey = MessageKey {
    code: "M2643",
    merapi: "name clash: `{0}` and `{1}` have the same erasure",
    javac: "name clash: {0} and {1} have the same erasure{2}",
    ecj: "Erasure of method {1} is the same as another method in this type",
    raw: "compiler.err.name.clash.same.erasure: {0}, {1}",
};

pub const ARRAY_AND_VARARGS: MessageKey = MessageKey {
    code: "M2720",
    merapi: "cannot declare both `{0}` and `{1}` in `{2}`",
    javac: "cannot declare both {0} and {1} in {2}{3}",
    ecj: "Duplicate method {1} in type {2}",
    raw: "compiler.err.array.and.varargs: {0}, {1}, {2}",
};

pub const NAME_CLASH_SAME_ERASURE_NO_OVERRIDE: MessageKey = MessageKey {
    code: "M2644",
    merapi: "name clash: `{0}({1})` in `{2}` and `{3}({4})` in `{5}` have the same erasure, yet neither overrides the other",
    javac: "name clash: {0}({1}) in {2} and {3}({4}) in {5} have the same erasure, yet neither overrides the other{6}",
    ecj: "Name clash: The method {0}({1}) of type {2} has the same erasure as {3}({4}) of type {5} but does not override it",
    raw: "compiler.err.name.clash.same.erasure.no.override: {0}, {1}, {2}, {3}, {4}, {5}",
};

pub const NAME_CLASH_SAME_ERASURE_NO_OVERRIDE_1: MessageKey = MessageKey {
    code: "M2648",
    merapi: "name clash: {0} `{1}` has two methods with the same erasure, yet neither overrides the other: `{2}({3})` in `{4}` and `{5}({6})` in `{7}`",
    javac: "name clash: {0} {1} has two methods with the same erasure, yet neither overrides the other\n  first method:  {2}({3}) in {4}\n  second method: {5}({6}) in {7}{8}",
    ecj: "Name clash: The method {2}({3}) of type {4} has the same erasure as {5}({6}) of type {7} but does not override it",
    raw: "compiler.err.name.clash.same.erasure.no.override.1: {0}, {1}, {2}, {3}, {4}, {5}, {6}, {7}",
};

pub const NAME_CLASH_SAME_ERASURE_NO_HIDE: MessageKey = MessageKey {
    code: "M2649",
    merapi: "name clash: `{0}` in `{1}` and `{2}` in `{3}` have the same erasure, yet neither hides the other",
    javac: "name clash: {0} in {1} and {2} in {3} have the same erasure, yet neither hides the other{4}",
    ecj: "Name clash: The method {0} of type {1} has the same erasure as {2} of type {3} but does not hide it",
    raw: "compiler.err.name.clash.same.erasure.no.hide: {0}, {1}, {2}, {3}",
};

pub const ALREADY_DEFINED_METHOD: MessageKey = MessageKey {
    code: "M2021",
    merapi: "{0} `{1}` is already defined in {2} `{3}`",
    javac: "{0} {1} is already defined in {2} {3}",
    ecj: "Duplicate method {1} in type {3}",
    raw: "compiler.err.already.defined: {0:kind}, {1}, {2:kind}, {3}",
};

pub const DUPLICATE_NESTED_TYPE: MessageKey = MessageKey {
    code: "M2054",
    merapi: "{0} `{1}` is already defined in {2} `{3}`",
    javac: "{0} {1} is already defined in {2} {3}",
    ecj: "Duplicate nested type {1}",
    raw: "compiler.err.already.defined: {0:kind}, {1}, {2:kind}, {3}",
};

pub const DUPLICATE_CLASS: MessageKey = MessageKey {
    code: "M2022",
    merapi: "class `{0}` is defined more than once",
    javac: "duplicate class: {0}",
    ecj: "The type {0} is already defined",
    raw: "compiler.err.duplicate.class: {0}",
};

pub const CLASS_PUBLIC_IN_FILE: MessageKey = MessageKey {
    code: "M2023",
    merapi: "public {0} `{1}` must be declared in a file named `{1}.java`",
    javac: "{0} {1} is public, should be declared in a file named {1}.java",
    ecj: "The public type {1} must be defined in its own file",
    raw: "compiler.err.class.public.should.be.in.file: {0:kind}, {1}",
};

pub const CANT_DEREF: MessageKey = MessageKey {
    code: "M2024",
    merapi: "`{0}` is a primitive type and has no members",
    javac: "{0} cannot be dereferenced",
    ecj: "Cannot invoke {1} on the primitive type {0}",
    raw: "compiler.err.cant.deref: {0}",
};

pub const ARRAY_REQUIRED: MessageKey = MessageKey {
    code: "M2025",
    merapi: "cannot index a value of type `{0}`",
    javac: "array required, but {0} found",
    ecj: "The type of the expression must be an array type but it resolved to {0}",
    raw: "compiler.err.array.req.but.found: {0}",
};

pub const BREAK_OUTSIDE: MessageKey = MessageKey {
    code: "M2026",
    merapi: "`break` outside of a loop or switch",
    javac: "break outside switch or loop",
    ecj: "break cannot be used outside of a loop or a switch",
    raw: "compiler.err.break.outside.switch.loop",
};

pub const CONT_OUTSIDE: MessageKey = MessageKey {
    code: "M2027",
    merapi: "`continue` outside of a loop",
    javac: "continue outside of loop",
    ecj: "continue cannot be used outside of a loop",
    raw: "compiler.err.cont.outside.loop",
};

pub const UNDEF_LABEL: MessageKey = MessageKey {
    code: "M2028",
    merapi: "undefined label `{0}`",
    javac: "undefined label: {0}",
    ecj: "The label {0} is missing",
    raw: "compiler.err.undef.label: {0}",
};

pub const NOT_LOOP_LABEL: MessageKey = MessageKey {
    code: "M2029",
    merapi: "label `{0}` does not label a loop",
    javac: "not a loop label: {0}",
    ecj: "continue cannot be used outside of a loop",
    raw: "compiler.err.not.loop.label: {0}",
};

pub const UNEXPECTED_RETURN_VALUE: MessageKey = MessageKey {
    code: "M2030",
    merapi: "a `void` method cannot return a value",
    javac: "incompatible types: unexpected return value",
    ecj: "Void methods cannot return a value",
    raw: "compiler.err.prob.found.req: (compiler.misc.unexpected.ret.val)",
};

pub const MISSING_RETURN_VALUE: MessageKey = MessageKey {
    code: "M2031",
    merapi: "missing return value in a method returning `{0}`",
    javac: "incompatible types: missing return value",
    ecj: "This method must return a result of type {0}",
    raw: "compiler.err.prob.found.req: (compiler.misc.missing.ret.val: {0})",
};

pub const VOID_NOT_ALLOWED: MessageKey = MessageKey {
    code: "M2032",
    merapi: "a `void` expression cannot be used as a value",
    javac: "'void' type not allowed here",
    ecj: "Type mismatch: cannot convert from void to Object",
    raw: "compiler.err.void.not.allowed.here",
};

pub const ABSTRACT_INSTANTIATION: MessageKey = MessageKey {
    code: "M2033",
    merapi: "`{0}` is abstract and cannot be instantiated",
    javac: "{0} is abstract; cannot be instantiated",
    ecj: "Cannot instantiate the type {0}",
    raw: "compiler.err.abstract.cant.be.instantiated: {0}",
};

pub const CANT_ASSIGN_FINAL: MessageKey = MessageKey {
    code: "M2034",
    merapi: "cannot assign to {0} variable `{1}`",
    javac: "cannot assign a value to {0} variable {1}",
    ecj: "The final local variable {1} cannot be assigned. It must be blank and not using a compound assignment",
    raw: "compiler.err.cant.assign.val.to.var: {0}, {1}",
};

pub const CANT_ASSIGN_FINAL_FIELD: MessageKey = MessageKey {
    code: "M2034",
    merapi: "cannot assign to {0} field `{1}`",
    javac: "cannot assign a value to {0} variable {1}",
    ecj: "The final field {2}.{1} cannot be assigned",
    raw: "compiler.err.cant.assign.val.to.var: {0}, {1}",
};

pub const TRY_RESOURCE_MAY_NOT_BE_ASSIGNED: MessageKey = MessageKey {
    code: "M2100",
    merapi: "cannot assign to try-with-resources variable `{0}`",
    javac: "auto-closeable resource {0} may not be assigned",
    ecj: "The resource {0} of a try-with-resources statement cannot be assigned",
    raw: "compiler.err.try.resource.may.not.be.assigned: {0}",
};

pub const VAR_MIGHT_NOT_HAVE_BEEN_INITIALIZED: MessageKey = MessageKey {
    code: "M2101",
    merapi: "variable `{0}` might not have been initialized",
    javac: "variable {0} might not have been initialized",
    ecj: "The local variable {0} may not have been initialized",
    raw: "compiler.err.var.might.not.have.been.initialized: {0}",
};

pub const FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED: MessageKey = MessageKey {
    code: "M2101",
    merapi: "final field `{0}` might not have been initialized",
    javac: "variable {0} might not have been initialized",
    ecj: "The blank final field {0} may not have been initialized",
    raw: "compiler.err.var.might.not.have.been.initialized: {0}",
};

pub const VAR_MIGHT_NOT_HAVE_BEEN_INITIALIZED_HINT_MISSING_DEFAULT: MessageKey = MessageKey {
    code: "M4764",
    merapi: "variable `{0}` might not have been initialized",
    javac: "variable {0} might not have been initialized",
    ecj: "The local variable {0} may not have been initialized. Note that a problem regarding missing 'default:' on 'switch' has been suppressed, which is perhaps related to this problem",
    raw: "compiler.err.var.might.not.have.been.initialized: {0}",
};

pub const FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED_HINT_MISSING_DEFAULT: MessageKey = MessageKey {
    code: "M4765",
    merapi: "final field `{0}` might not have been initialized",
    javac: "variable {0} might not have been initialized",
    ecj: "The blank final field {0} may not have been initialized. Note that a problem regarding missing 'default:' on 'switch' has been suppressed, which is perhaps related to this problem",
    raw: "compiler.err.var.might.not.have.been.initialized: {0}",
};

pub const VAR_NOT_INITIALIZED_IN_DEFAULT_CTOR: MessageKey = MessageKey {
    code: "M2102",
    merapi: "final field `{0}` is not initialized by the default constructor",
    javac: "variable {0} not initialized in the default constructor",
    ecj: "The blank final field {0} may not have been initialized",
    raw: "compiler.err.var.not.initialized.in.default.constructor: {0}",
};

pub const VAR_MIGHT_ALREADY_BE_ASSIGNED: MessageKey = MessageKey {
    code: "M2103",
    merapi: "final variable `{0}` might already have been assigned",
    javac: "variable {0} might already have been assigned",
    ecj: "The final local variable {0} may already have been assigned",
    raw: "compiler.err.var.might.already.be.assigned: {0}",
};

pub const FIELD_MIGHT_ALREADY_BE_ASSIGNED: MessageKey = MessageKey {
    code: "M2103",
    merapi: "final field `{0}` might already have been assigned",
    javac: "variable {0} might already have been assigned",
    ecj: "The final field {0} may already have been assigned",
    raw: "compiler.err.var.might.already.be.assigned: {0}",
};

pub const VAR_MIGHT_BE_ASSIGNED_IN_LOOP: MessageKey = MessageKey {
    code: "M2104",
    merapi: "final variable `{0}` might be assigned in a loop",
    javac: "variable {0} might be assigned in loop",
    ecj: "The final local variable {0} may already have been assigned",
    raw: "compiler.err.var.might.be.assigned.in.loop: {0}",
};

pub const FIELD_MIGHT_BE_ASSIGNED_IN_LOOP: MessageKey = MessageKey {
    code: "M2104",
    merapi: "final field `{0}` might be assigned in a loop",
    javac: "variable {0} might be assigned in loop",
    ecj: "The final field {0} may already have been assigned",
    raw: "compiler.err.var.might.be.assigned.in.loop: {0}",
};

pub const FINAL_PARAMETER_MAY_NOT_BE_ASSIGNED: MessageKey = MessageKey {
    code: "M2105",
    merapi: "cannot assign to final parameter `{0}`",
    javac: "final parameter {0} may not be assigned",
    ecj: "The final local variable {0} cannot be assigned. It must be blank and not using a compound assignment",
    raw: "compiler.err.final.parameter.may.not.be.assigned: {0}",
};

pub const MULTICATCH_PARAMETER_MAY_NOT_BE_ASSIGNED: MessageKey = MessageKey {
    code: "M2106",
    merapi: "cannot assign to multi-catch parameter `{0}`",
    javac: "multi-catch parameter {0} may not be assigned",
    ecj: "The parameter {0} of a multi-catch block cannot be assigned",
    raw: "compiler.err.multicatch.parameter.may.not.be.assigned: {0}",
};

pub const NOT_A_VARIABLE: MessageKey = MessageKey {
    code: "M2035",
    merapi: "the left-hand side of an assignment must be a variable",
    javac: "unexpected type\n  required: variable\n  found:    value",
    ecj: "The left-hand side of an assignment must be a variable",
    raw: "compiler.err.unexpected.type: kindname.variable, kindname.value",
};

pub const CANT_INFER_NULL: MessageKey = MessageKey {
    code: "M2036",
    merapi: "cannot infer the type of `{0}` from `null`",
    javac: "cannot infer type for local variable {0}\n  (variable initializer is 'null')",
    ecj: "Cannot infer type for local variable initialized to 'null'",
    raw: "compiler.err.cant.infer.local.var.type: {0}, (compiler.misc.local.cant.infer.null)",
};

pub const CANT_INFER_VOID: MessageKey = MessageKey {
    code: "M4106",
    merapi: "cannot infer the type of `{0}` from a `void` expression",
    javac: "cannot infer type for local variable {0}\n  (variable initializer is 'void')",
    ecj: "Variable initializer is 'void' -- cannot infer variable type",
    raw: "compiler.err.cant.infer.local.var.type: {0}, (compiler.misc.local.cant.infer.void)",
};

pub const CANT_INFER_LAMBDA: MessageKey = MessageKey {
    code: "M4108",
    merapi: "cannot infer the type of `{0}` from a lambda expression",
    javac: "cannot infer type for local variable {0}\n  (lambda expression needs an explicit target-type)",
    ecj: "Lambda expression needs an explicit target-type",
    raw: "compiler.err.cant.infer.local.var.type: {0}, (compiler.misc.local.lambda.missing.target)",
};

pub const CANT_INFER_MREF: MessageKey = MessageKey {
    code: "M4109",
    merapi: "cannot infer the type of `{0}` from a method reference",
    javac: "cannot infer type for local variable {0}\n  (method reference needs an explicit target-type)",
    ecj: "Method reference needs an explicit target-type",
    raw: "compiler.err.cant.infer.local.var.type: {0}, (compiler.misc.local.mref.missing.target)",
};

pub const CANT_INFER_ARRAY_INITIALIZER: MessageKey = MessageKey {
    code: "M4107",
    merapi: "cannot infer the type of `{0}` from an array initializer",
    javac: "cannot infer type for local variable {0}\n  (array initializer needs an explicit target-type)",
    ecj: "Array initializer needs an explicit target-type",
    raw: "compiler.err.cant.infer.local.var.type: {0}, (compiler.misc.local.array.missing.target)",
};

pub const CANT_INFER_SELF_REF: MessageKey = MessageKey {
    code: "M3210",
    merapi: "cannot infer the type of `{0}` from itself",
    javac: "cannot infer type for local variable {0}\n  (cannot use 'var' on self-referencing variable)",
    ecj: "Cannot use 'var' on self-referencing variable",
    raw: "compiler.err.cant.infer.local.var.type: {0}, (compiler.misc.local.self.ref)",
};

pub const CANT_INFER_NO_INIT: MessageKey = MessageKey {
    code: "M2037",
    merapi: "`var` requires an initializer for `{0}`",
    javac: "cannot infer type for local variable {0}\n  (cannot use 'var' on variable without initializer)",
    ecj: "Cannot use 'var' on variable without initializer",
    raw: "compiler.err.cant.infer.local.var.type: {0}, (compiler.misc.local.missing.init)",
};

pub const PRIVATE_ACCESS: MessageKey = MessageKey {
    code: "M2038",
    merapi: "`{0}` is private in `{1}`",
    javac: "{0} has private access in {1}",
    ecj: "The member {0} of the type {1} is not visible",
    raw: "compiler.err.report.access: {0}, private, {1}",
};

pub const NOT_PUBLIC_ACCESS: MessageKey = MessageKey {
    code: "M2039",
    merapi: "`{0}` is not public in `{1}` and cannot be accessed from outside its package",
    javac: "{0} is not public in {1}; cannot be accessed from outside package",
    ecj: "The member {0} of the type {1} is not visible",
    raw: "compiler.err.not.def.public.cant.access: {0}, {1}",
};

pub const NON_STATIC_THIS: MessageKey = MessageKey {
    code: "M2040",
    merapi: "`{0}` used in a static context",
    javac: "non-static variable {0} cannot be referenced from a static context",
    ecj: "Cannot use {0} in a static context",
    raw: "compiler.err.non-static.cant.be.ref: kindname.variable, {0}",
};

pub const CALL_MUST_BE_FIRST: MessageKey = MessageKey {
    code: "M2041",
    merapi: "`{0}(...)` must be the first statement of a constructor",
    javac: "explicit constructor invocation may only appear within a constructor body",
    ecj: "Constructor call must be the first statement in a constructor",
    raw: "compiler.err.call.must.only.appear.in.ctor",
};

pub const DOES_NOT_OVERRIDE_ABSTRACT: MessageKey = MessageKey {
    code: "M2042",
    merapi: "`{0}` must implement abstract method `{1}` of `{2}`",
    javac: "{0} is not abstract and does not override abstract method {1} in {2}",
    ecj: "The type {0} must implement the inherited abstract method {2}.{1}",
    raw: "compiler.err.does.not.override.abstract: {0}, {1}, {2}",
};

pub const LABEL_IN_USE: MessageKey = MessageKey {
    code: "M2043",
    merapi: "label `{0}` is already in use",
    javac: "label {0} already in use",
    ecj: "Duplicate label {0}",
    raw: "compiler.err.label.already.in.use: {0}",
};

pub const CANT_RESOLVE_STATIC_IMPORT: MessageKey = MessageKey {
    code: "M3032",
    merapi: "cannot find static member `{0}` in {1}",
    javac: "cannot find symbol\n  symbol:   static {0}\n  location: {1}",
    ecj: "The import {2} cannot be resolved",
    raw: "compiler.err.cant.resolve.location: kindname.static, {0}, null, null, {1:loc}",
};

pub const IMPORT_CANT_RESOLVE: MessageKey = MessageKey {
    code: "M2044",
    merapi: "cannot find class `{0}` in {1}",
    javac: "cannot find symbol\n  symbol:   class {0}\n  location: {1}",
    ecj: "The import {2} cannot be resolved",
    raw: "compiler.err.cant.resolve.location: kindname.class, {0}, , , {1:loc}",
};

pub const ILLEGAL_INITIALIZER: MessageKey = MessageKey {
    code: "M2045",
    merapi: "an array initializer cannot be used for `{0}`",
    javac: "illegal initializer for {0}",
    ecj: "Type mismatch: cannot convert from {0}[] to {0}",
    raw: "compiler.err.illegal.initializer.for.type: {0}",
};

pub const CYCLIC_INHERITANCE: MessageKey = MessageKey {
    code: "M2046",
    merapi: "cyclic inheritance involving `{0}`",
    javac: "cyclic inheritance involving {0}",
    ecj: "Cycle detected: the type {0} cannot extend/implement itself or one of its own member types",
    raw: "compiler.err.cyclic.inheritance: {0}",
};

pub const HIERARCHY_CIRCULARITY_SELF_REFERENCE: MessageKey = MessageKey {
    code: "M3045",
    merapi: "Cycle detected: the type {0} cannot extend/implement itself or one of its own member types",
    javac: "Cycle detected: the type {0} cannot extend/implement itself or one of its own member types",
    ecj: "Cycle detected: the type {0} cannot extend/implement itself or one of its own member types",
    raw: "",
};

pub const HIERARCHY_CIRCULARITY: MessageKey = MessageKey {
    code: "M3046",
    merapi: "Cycle detected: a cycle exists in the type hierarchy between {0} and {1}",
    javac: "Cycle detected: a cycle exists in the type hierarchy between {0} and {1}",
    ecj: "Cycle detected: a cycle exists in the type hierarchy between {0} and {1}",
    raw: "",
};

pub const HIERARCHY_HAS_PROBLEMS: MessageKey = MessageKey {
    code: "M3047",
    merapi: "The hierarchy of the type {0} is inconsistent",
    javac: "The hierarchy of the type {0} is inconsistent",
    ecj: "The hierarchy of the type {0} is inconsistent",
    raw: "",
};

pub const NO_INTERFACE_EXPECTED: MessageKey = MessageKey {
    code: "M2047",
    merapi: "a class cannot extend an interface",
    javac: "no interface expected here",
    ecj: "The type {0} cannot be the superclass of {1}; a superclass must be a class",
    raw: "compiler.err.no.intf.expected.here",
};

pub const INTERFACE_EXPECTED: MessageKey = MessageKey {
    code: "M2048",
    merapi: "only interfaces can be implemented",
    javac: "interface expected here",
    ecj: "The type {0} cannot be a superinterface of {1}; a superinterface must be an interface",
    raw: "compiler.err.intf.expected.here",
};

pub const CANT_INHERIT_FINAL: MessageKey = MessageKey {
    code: "M2049",
    merapi: "cannot extend final class `{0}`",
    javac: "cannot inherit from final {0}",
    ecj: "The type {1} cannot subclass the final class {0}",
    raw: "compiler.err.cant.inherit.from.final: {0}",
};

pub const MISSING_METHOD_BODY: MessageKey = MessageKey {
    code: "M2050",
    merapi: "method `{0}` in `{1}` is missing a body, or should be declared abstract",
    javac: "method {0} in {1} is missing a method body, or should be declared abstract",
    ecj: "This method requires a body instead of a semicolon",
    raw: "compiler.err.missing.meth.body.or.decl.abstract: {0}, {1}",
};

pub const MISSING_METHOD_BODY_LEGACY: MessageKey = MessageKey {
    code: "M2050",
    merapi: "method `{0}` in `{1}` is missing a body, or should be declared abstract",
    javac: "missing method body, or declare abstract",
    ecj: "This method requires a body instead of a semicolon",
    raw: "compiler.err.missing.meth.body.or.decl.abstract",
};

pub const ABSTRACT_METH_CANT_HAVE_BODY: MessageKey = MessageKey {
    code: "M2051",
    merapi: "an abstract method cannot have a body",
    javac: "abstract methods cannot have a body",
    ecj: "Abstract methods do not specify a body",
    raw: "compiler.err.abstract.meth.cant.have.body",
};

pub const INC_NOT_VARIABLE: MessageKey = MessageKey {
    code: "M2052",
    merapi: "the operand of `{0}` must be a variable",
    javac: "unexpected type\n  required: variable\n  found:    value",
    ecj: "Invalid argument to operation ++/--",
    raw: "compiler.err.unexpected.type: kindname.variable, kindname.value",
};

pub const INITIALIZER_MUST_COMPLETE: MessageKey = MessageKey {
    code: "M2053",
    merapi: "this initializer cannot complete normally",
    javac: "initializer must be able to complete normally",
    ecj: "Initializer does not complete normally",
    raw: "compiler.err.initializer.must.be.able.to.complete.normally",
};

pub const UNREPORTED_EXCEPTION: MessageKey = MessageKey {
    code: "M2110",
    merapi: "unreported exception `{0}`: it must be caught or declared to be thrown",
    javac: "unreported exception {0}; must be caught or declared to be thrown",
    ecj: "Unhandled exception type {0}",
    raw: "compiler.err.unreported.exception.need.to.catch.or.throw: {0}",
};

pub const UNREPORTED_EXCEPTION_DEFAULT_CTOR: MessageKey = MessageKey {
    code: "M2111",
    merapi: "unreported exception `{0}` in the default constructor",
    javac: "unreported exception {0} in default constructor",
    ecj: "Default constructor cannot handle exception type {0} thrown by implicit super constructor. Must define an explicit constructor",
    raw: "compiler.err.unreported.exception.default.constructor: {0}",
};

pub const UNREPORTED_EXCEPTION_IMPLICIT_CLOSE: MessageKey = MessageKey {
    code: "M2112",
    merapi: "unreported exception `{0}` thrown by the implicit call to close() on resource `{1}`",
    javac: "unreported exception {0}; must be caught or declared to be thrown\n  exception thrown from implicit call to close() on resource variable '{1}'",
    ecj: "Unhandled exception type {0} thrown by automatic close() invocation on {1}",
    raw: "compiler.err.unreported.exception.implicit.close: {0}, {1}",
};

pub const EMPTY_CONTROL_FLOW_STATEMENT: MessageKey = MessageKey {
    code: "M3070",
    merapi: "empty control-flow statement",
    javac: "empty statement after control flow",
    ecj: "Empty control-flow statement",
    raw: "compiler.warn.empty.control.flow.statement",
};

pub const SUPERFLUOUS_SEMICOLON: MessageKey = MessageKey {
    code: "M3071",
    merapi: "unnecessary semicolon",
    javac: "empty statement",
    ecj: "Unnecessary semicolon",
    raw: "compiler.warn.superfluous.semicolon",
};

pub const UNUSED_LABEL: MessageKey = MessageKey {
    code: "M3072",
    merapi: "label `{0}` is never referenced",
    javac: "label {0} is never used",
    ecj: "The label {0} is never explicitly referenced",
    raw: "compiler.warn.unused.label: {0}",
};

pub const UNUSED_OBJECT_ALLOCATION: MessageKey = MessageKey {
    code: "M3073",
    merapi: "allocated object is never used",
    javac: "creating a new instance without using it",
    ecj: "The allocated object is never used",
    raw: "compiler.warn.unused.object.allocation",
};

pub const INCOMPATIBLE_TYPES_IN_FOREACH: MessageKey = MessageKey {
    code: "M3067",
    merapi: "incompatible types in for-each: cannot convert from element type `{0}` to `{1}`",
    javac: "incompatible types: {0} cannot be converted to {1}",
    ecj: "Type mismatch: cannot convert from element type {0} to {1}",
    raw: "compiler.err.incompatible.types.in.foreach: {0}, {1}",
};

pub const UNSAFE_ELEMENT_TYPE_CONVERSION: MessageKey = MessageKey {
    code: "M3068",
    merapi: "unchecked conversion of for-each element type `{0}` to `{1}`",
    javac: "unchecked conversion: {0} cannot be converted to {1}",
    ecj: "Type safety: Elements of type {0} need unchecked conversion to conform to {1}",
    raw: "compiler.warn.unsafe.element.type.conversion: {0}, {1}",
};

pub const CANNOT_THROW_TYPE: MessageKey = MessageKey {
    code: "M3064",
    merapi: "no exception of type `{0}` can be thrown",
    javac: "incompatible types: {0} cannot be converted to Throwable",
    ecj: "No exception of type {0} can be thrown; an exception type must be a subclass of Throwable",
    raw: "compiler.err.cannot.throw.type: {0}",
};

pub const INVALID_CATCH_BLOCK_SEQUENCE: MessageKey = MessageKey {
    code: "M3065",
    merapi: "unreachable catch block for `{0}`: `{1}` is caught earlier",
    javac: "unreachable catch clause\n  thrown type {0} has already been caught",
    ecj: "Unreachable catch block for {0}. It is already handled by the catch block for {1}",
    raw: "compiler.err.invalid.catch.block.sequence: {0}, {1}",
};

pub const MASKED_CATCH: MessageKey = MessageKey {
    code: "M3066",
    merapi: "unreachable catch block for `{0}`: only more specific exceptions are thrown",
    javac: "unreachable catch clause\n  thrown type {0} has already been caught",
    ecj: "Unreachable catch block for {0}. Only more specific exceptions are thrown and they are handled by previous catch block(s).",
    raw: "compiler.err.masked.catch: {0}",
};

pub const EXCEPT_ALREADY_CAUGHT: MessageKey = MessageKey {
    code: "M2113",
    merapi: "exception `{0}` has already been caught",
    javac: "exception {0} has already been caught",
    ecj: "Unreachable catch block for {0}. It is already handled by the catch block for {0}",
    raw: "compiler.err.except.already.caught: {0}",
};

pub const EXCEPT_NEVER_THROWN: MessageKey = MessageKey {
    code: "M2114",
    merapi: "exception `{0}` is never thrown in the body of the try statement",
    javac: "exception {0} is never thrown in body of corresponding try statement",
    ecj: "Unreachable catch block for {0}. This exception is never thrown from the try statement body",
    raw: "compiler.err.except.never.thrown.in.try: {0}",
};

pub const UNREACHABLE_CATCH: MessageKey = MessageKey {
    code: "M2115",
    merapi: "unreachable catch clause: thrown type `{0}` has already been caught",
    javac: "unreachable catch clause\n  thrown type {0} has already been caught",
    ecj: "Unreachable catch block for {0}. It is already handled by the catch block for {0}",
    raw: "compiler.warn.unreachable.catch: {0}",
};

pub const UNREACHABLE_CATCH1: MessageKey = MessageKey {
    code: "M2115",
    merapi: "unreachable catch clause: thrown types `{0}` have already been caught",
    javac: "unreachable catch clause\n  thrown types {0} have already been caught",
    ecj: "Unreachable catch block for {0}. It is already handled by the catch block for {0}",
    raw: "compiler.warn.unreachable.catch.1: {0}",
};

pub const MULTICATCH_TYPES_MUST_BE_DISJOINT: MessageKey = MessageKey {
    code: "M2116",
    merapi: "alternatives in a multi-catch cannot be related by subclassing: `{0}` is a subclass of `{1}`",
    javac: "Alternatives in a multi-catch statement cannot be related by subclassing\n  Alternative {0} is a subclass of alternative {1}",
    ecj: "The exception {0} is already caught by the alternative {1}",
    raw: "compiler.err.multicatch.types.must.be.disjoint: {0}, {1}",
};

pub const DUPLICATE_CASE_LABEL: MessageKey = MessageKey {
    code: "M2120",
    merapi: "duplicate case label",
    javac: "duplicate case label",
    ecj: "Duplicate case",
    raw: "compiler.err.duplicate.case.label",
};

pub const DUPLICATE_DEFAULT_LABEL: MessageKey = MessageKey {
    code: "M2121",
    merapi: "duplicate default label",
    javac: "duplicate default label",
    ecj: "The default case is already defined",
    raw: "compiler.err.duplicate.default.label",
};

pub const CONST_EXPR_REQ: MessageKey = MessageKey {
    code: "M2122",
    merapi: "case labels must be constant expressions",
    javac: "constant expression required",
    ecj: "case expressions must be constant expressions",
    raw: "compiler.err.const.expr.req",
};

pub const STRING_CONST_REQ: MessageKey = MessageKey {
    code: "M2123",
    merapi: "case labels of a string switch must be constant strings",
    javac: "constant string expression required",
    ecj: "case expressions must be constant expressions",
    raw: "compiler.err.string.const.req",
};

pub const CONSTANT_LABEL_NOT_COMPATIBLE: MessageKey = MessageKey {
    code: "M2124",
    merapi: "constant label of type `{0}` is not compatible with the selector type `{1}`",
    javac: "constant label of type {0} is not compatible with switch selector type {1}",
    ecj: "Case constant of type {0} is incompatible with switch selector type {1}",
    raw: "compiler.err.constant.label.not.compatible: {0}, {1}",
};

pub const TRY_NOT_APPLICABLE: MessageKey = MessageKey {
    code: "M2117",
    merapi: "try-with-resources is not applicable to `{0}`: it does not implement `{1}`",
    javac: "incompatible types: try-with-resources not applicable to variable type\n    ({0} cannot be converted to {1})",
    ecj: "The resource type {0} does not implement java.lang.AutoCloseable",
    raw: "compiler.err.prob.found.req: (compiler.misc.try.not.applicable.to.type: (compiler.misc.inconvertible.types: {0}, {1}))",
};

pub const TRY_WITH_RESOURCES_EXPR_NEEDS_VAR: MessageKey = MessageKey {
    code: "M2118",
    merapi: "a try-with-resources resource must be a declaration or a variable",
    javac: "the try-with-resources resource must either be a variable declaration or an expression denoting\na reference to a final or effectively final variable",
    ecj: "The resource of a try-with-resources must be a variable declaration or a final or effectively final variable",
    raw: "compiler.err.try.with.resources.expr.needs.var",
};

pub const TRY_WITH_RESOURCES_EXPR_EFFECTIVELY_FINAL_VAR: MessageKey = MessageKey {
    code: "M2149",
    merapi: "variable `{0}` used as a try-with-resources resource is neither final nor effectively final",
    javac: "variable {0} used as a try-with-resources resource neither final nor effectively final",
    ecj: "Local variable {0} defined in an enclosing scope must be final or effectively final",
    raw: "compiler.err.try.with.resources.expr.effectively.final.var: {0}",
};

pub const STRICTFP: MessageKey = MessageKey {
    code: "M2150",
    merapi: "`strictfp` has no effect: since release 17 all floating-point expressions are strict",
    javac: "as of release 17, all floating-point expressions are evaluated strictly and 'strictfp' is not required",
    ecj: "Floating-point expressions are always strictly evaluated from source level 17. Keyword 'strictfp' is not required.",
    raw: "compiler.warn.strictfp",
};

pub const TYPE_FOUND_REQ_REFERENCE: MessageKey = MessageKey {
    code: "M2119",
    merapi: "expected a reference type, found `{0}`",
    javac: "unexpected type\n  required: reference\n  found:    {0}",
    ecj: "{0} is not a valid type's argument for the synchronized statement",
    raw: "compiler.err.type.found.req: {0:frag}, (compiler.misc.type.req.ref)",
};

pub const NON_ABSTRACT_VALUE_CLASS_SEALED: MessageKey = MessageKey {
    code: "M2661",
    merapi: "`sealed` and `non-sealed` only apply to abstract value classes",
    javac: "'sealed' or 'non-sealed' modifiers are only applicable to abstract value classes",
    ecj: "A value class can be sealed or non-sealed only if it is abstract",
    raw: "compiler.err.non.abstract.value.class.cant.be.sealed.or.non.sealed",
};

pub const VALUE_TYPE_HAS_IDENTITY_SUPER_TYPE: MessageKey = MessageKey {
    code: "M2662",
    merapi: "the identity class `{1}` cannot be a supertype of the value class `{0}`",
    javac: "The identity type {1} cannot be a supertype of the value type {0}",
    ecj: "The identity class {1} cannot be a supertype of the value class {0}",
    raw: "compiler.err.value.type.has.identity.super.type: {0}, {1}",
};

pub const STRICT_FIELD_NOT_INITIALIZED_BEFORE_SUPER: MessageKey = MessageKey {
    code: "M2664",
    merapi: "strict field `{0}` is not initialized before the superclass constructor is called",
    javac: "strict field {0} is not initialized before the supertype constructor has been called",
    ecj: "The strict field {0} must be initialized before the super constructor call",
    raw: "compiler.err.strict.field.not.have.been.initialized.before.super: {0}",
};

pub const NON_CANONICAL_CONSTRUCTOR_INVOKE_ANOTHER_CONSTRUCTOR: MessageKey = MessageKey {
    code: "M2665",
    merapi: "constructor is not canonical, so it must invoke another constructor of class `{0}`",
    javac: "constructor is not canonical, so it must invoke another constructor of class {0}",
    ecj: "A non-canonical constructor must invoke another constructor of the same class",
    raw: "compiler.err.non.canonical.constructor.invoke.another.constructor: {0}",
};

pub const FIRST_STATEMENT_MUST_BE_CALL_TO_ANOTHER_CONSTRUCTOR: MessageKey = MessageKey {
    code: "M2666",
    merapi: "constructor is not canonical, so its first statement must invoke another constructor of class `{0}`",
    javac: "constructor is not canonical, so its first statement must invoke another constructor of class {0}",
    ecj: "A non-canonical constructor must start with an explicit invocation to a constructor",
    raw: "compiler.err.first.statement.must.be.call.to.another.constructor: {0}",
};

pub const CALL_MUST_BE_FIRST_STMT_IN_CTOR: MessageKey = MessageKey {
    code: "M2667",
    merapi: "call to {0} must be the first statement in a constructor",
    javac: "call to {0} must be first statement in constructor",
    ecj: "Constructor call must be the first statement in a constructor",
    raw: "compiler.err.call.must.be.first.stmt.in.ctor: {0}",
};

pub const VALUE_FINALIZE: MessageKey = MessageKey {
    code: "M2663",
    merapi: "value classes cannot declare a `finalize` method",
    javac: "value classes cannot have finalize methods",
    ecj: "A value class cannot override finalize()",
    raw: "compiler.err.value.finalize",
};

pub const USE_OF_UNDERSCORE_NOT_ALLOWED_NON_VARIABLE: MessageKey = MessageKey {
    code: "M2660",
    merapi: "`_` is not allowed here: it can only name an unused variable",
    javac: "underscore not allowed here",
    ecj: "As of release 22, '_' is only allowed to declare unnamed patterns, local variables, exception parameters or lambda parameters",
    raw: "compiler.err.use.of.underscore.not.allowed.non.variable",
};

pub const USE_OF_UNDERSCORE_NOT_ALLOWED: MessageKey = MessageKey {
    code: "M2670",
    merapi: "`_` is not allowed here: it can only name an unused local variable, exception parameter, lambda parameter or pattern",
    javac: "underscore not allowed here\n  as of release 9, '_' is a keyword, and may not be used as an identifier\n  as of release 22, '_' can be used as a name in the declaration of unnamed patterns, local variables, exception parameters or lambda parameters",
    ecj: "As of release 22, '_' is only allowed to declare unnamed patterns, local variables, exception parameters or lambda parameters",
    raw: "compiler.err.use.of.underscore.not.allowed",
};

pub const USE_OF_UNDERSCORE_NOT_ALLOWED_WITH_BRACKETS: MessageKey = MessageKey {
    code: "M2671",
    merapi: "`_` cannot be followed by brackets",
    javac: "the underscore keyword '_' is not allowed to be followed by brackets",
    ecj: "Syntax error on token \"_\", delete this token",
    raw: "compiler.err.use.of.underscore.not.allowed.with.brackets",
};

pub const UNDERSCORE_AS_IDENTIFIER: MessageKey = MessageKey {
    code: "M2672",
    merapi: "`_` is a keyword since release 9 and cannot be used as an identifier",
    javac: "as of release 9, '_' is a keyword, and may not be used as an identifier",
    ecj: "'_' is a keyword from source level 9 onwards, cannot be used as identifier",
    raw: "compiler.err.underscore.as.identifier",
};

pub const UNDERSCORE_AS_IDENTIFIER_WARNING: MessageKey = MessageKey {
    code: "N2016",
    merapi: "`_` is a keyword since release 9 and should not be used as an identifier",
    javac: "as of release 9, '_' is a keyword, and may not be used as an identifier",
    ecj: "'_' should not be used as an identifier, since it is a reserved keyword from source level 1.8 on",
    raw: "compiler.warn.underscore.as.identifier",
};

pub const ENCLOSING_INSTANCE_NOT_REFERENCE: MessageKey = MessageKey {
    code: "M3156",
    merapi: "expected a reference type, found `{0}`",
    javac: "unexpected type\n  required: reference\n  found:    {0}",
    ecj: "Cannot use an expression of the type {0} as a valid enclosing instance",
    raw: "compiler.err.type.found.req: {0:frag}, (compiler.misc.type.req.ref)",
};

pub const ENCLOSING_INSTANCE_VOID: MessageKey = MessageKey {
    code: "M3157",
    merapi: "an expression of type `void` has no inner classes",
    javac: "illegal start of type",
    ecj: "Cannot use an expression of the type {0} as a valid enclosing instance",
    raw: "compiler.err.illegal.start.of.type",
};

pub const TYPE_FOUND_REQ_IDENTITY: MessageKey = MessageKey {
    code: "M2659",
    merapi: "expected an identity class type, found `{0}`",
    javac: "unexpected type\n  required: identity class\n  found:    {0}",
    ecj: "{0} is not a valid type's argument for the synchronized statement",
    raw: "compiler.err.type.found.req: {0:frag}, (compiler.misc.type.req.identity)",
};

pub const TYPE_FOUND_REQ_CLASS_ARRAY: MessageKey = MessageKey {
    code: "M2656",
    merapi: "expected a class or array type, found `{0}`",
    javac: "unexpected type\n  required: class or array\n  found:    {0}",
    ecj: "Syntax error, insert \"Dimensions\" to complete ReferenceType",
    raw: "compiler.err.type.found.req: {0}, (compiler.misc.type.req.class.array)",
};

pub const SELECTOR_TYPE_NOT_ALLOWED: MessageKey = MessageKey {
    code: "M2657",
    merapi: "selector type `{0}` is not allowed",
    javac: "selector type {0} is not allowed",
    ecj: "Cannot switch on a value of type {0}. Only convertible int values, strings or enum variables are permitted",
    raw: "compiler.err.selector.type.not.allowed: {0}",
};

pub const PATTERN_NOT_APPLICABLE: MessageKey = MessageKey {
    code: "M2658",
    merapi: "mismatched types: a pattern of type `{1}` is not applicable at `{0}`",
    javac: "incompatible types: pattern of type {1} is not applicable at {0}",
    ecj: "Type mismatch: cannot convert from {0} to {1}",
    raw: "compiler.err.prob.found.req: (compiler.misc.not.applicable.types: {0}, {1})",
};

pub const OVERRIDE_STATIC: MessageKey = MessageKey {
    code: "M2130",
    merapi: "{0}: the overriding method is static",
    javac: "{0}\n  overriding method is static",
    ecj: "This static method cannot hide the instance method from the supertype: {0}",
    raw: "compiler.err.override.static: {0:frag}",
};

pub const OVERRIDE_METH: MessageKey = MessageKey {
    code: "M2131",
    merapi: "{0}: the overridden method is {1}",
    javac: "{0}\n  overridden method is {1}",
    ecj: "Cannot override the {1} method: {0}",
    raw: "compiler.err.override.meth: {0:frag}, {1}",
};

pub const OVERRIDE_WEAKER_ACCESS: MessageKey = MessageKey {
    code: "M2132",
    merapi: "{0}: attempting to assign weaker access privileges; was {1}",
    javac: "{0}\n  attempting to assign weaker access privileges; was {1}",
    ecj: "Cannot reduce the visibility of the inherited method: {0}",
    raw: "compiler.err.override.weaker.access: {0:frag}, {1}",
};

pub const OVERRIDE_INCOMPATIBLE_RET: MessageKey = MessageKey {
    code: "M2133",
    merapi: "{0}: return type `{1}` is not compatible with `{2}`",
    javac: "{0}\n  return type {1} is not compatible with {2}",
    ecj: "The return type is incompatible with {2}: {0}",
    raw: "compiler.err.override.incompatible.ret: {0:frag}, {1}, {2}",
};

pub const OVERRIDE_METH_DOESNT_THROW: MessageKey = MessageKey {
    code: "M2134",
    merapi: "{0}: the overridden method does not throw `{1}`",
    javac: "{0}\n  overridden method does not throw {1}",
    ecj: "Exception {1} is not compatible with throws clause in {0}",
    raw: "compiler.err.override.meth.doesnt.throw: {0:frag}, {1}",
};

pub const METHOD_DOES_NOT_OVERRIDE_SUPERCLASS: MessageKey = MessageKey {
    code: "M2135",
    merapi: "method `{0}` is annotated with @Override but does not override or implement a supertype method",
    javac: "{0} in {1} does not override or implement a method from a supertype",
    ecj: "The method {0} must override or implement a supertype method",
    raw: "compiler.err.method.does.not.override.superclass: {0}, {1}",
};

pub const METHOD_DOES_NOT_OVERRIDE_SUPERCLASS_LEGACY: MessageKey = MessageKey {
    code: "M2135",
    merapi: "method `{0}` is annotated with @Override but does not override or implement a supertype method",
    javac: "method does not override or implement a method from a supertype",
    ecj: "The method {0} must override or implement a supertype method",
    raw: "compiler.err.method.does.not.override.superclass",
};

pub const STATIC_METHODS_CANNOT_BE_ANNOTATED_WITH_OVERRIDE: MessageKey = MessageKey {
    code: "M2136",
    merapi: "static method `{0}` in `{1}` cannot be annotated with @Override",
    javac: "static method {0} in {1} cannot be annotated with @Override",
    ecj: "The method must override or implement a supertype method",
    raw: "compiler.err.static.methods.cannot.be.annotated.with.override: {0}, {1}",
};

pub const STATIC_METHODS_CANNOT_BE_ANNOTATED_WITH_OVERRIDE_LEGACY: MessageKey = MessageKey {
    code: "M2136",
    merapi: "static method `{0}` in `{1}` cannot be annotated with @Override",
    javac: "static methods cannot be annotated with @Override",
    ecj: "The method must override or implement a supertype method",
    raw: "compiler.err.static.methods.cannot.be.annotated.with.override",
};

pub const ILLEGAL_PARENTHESIZED_EXPRESSION: MessageKey = MessageKey {
    code: "M4763",
    merapi: "illegal parenthesized expression",
    javac: "illegal parenthesized expression",
    ecj: "Illegal parenthesized expression",
    raw: "compiler.err.illegal.parenthesized.expression",
};

pub const RECURSIVE_CTOR_INVOCATION: MessageKey = MessageKey {
    code: "M2137",
    merapi: "recursive constructor invocation",
    javac: "recursive constructor invocation",
    ecj: "Recursive constructor invocation {0}({1})",
    raw: "compiler.err.recursive.ctor.invocation",
};

pub const PROTECTED_ACCESS: MessageKey = MessageKey {
    code: "M2138",
    merapi: "`{0}` is protected in `{1}`",
    javac: "{0} has protected access in {1}",
    ecj: "The member {0} of the type {1} is not visible",
    raw: "compiler.err.report.access: {0}, protected, {1}",
};

pub const CLASS_NOT_PUBLIC: MessageKey = MessageKey {
    code: "M2139",
    merapi: "`{0}` is not public in `{1}` and cannot be accessed from outside its package",
    javac: "{0} is not public in {1}; cannot be accessed from outside package",
    ecj: "The type {0} is not visible",
    raw: "compiler.err.not.def.public.cant.access: {0}, {1}",
};

pub const ABSTRACT_CANT_BE_ACCESSED_DIRECTLY: MessageKey = MessageKey {
    code: "M2140",
    merapi: "abstract {0} `{1}` in `{2}` cannot be called directly",
    javac: "abstract {0} {1} in {2} cannot be accessed directly",
    ecj: "Cannot directly invoke the abstract method {1} for the type {2}",
    raw: "compiler.err.abstract.cant.be.accessed.directly: {0:kind}, {1}, {2}",
};

pub const NO_ENCL_INSTANCE_IN_SCOPE: MessageKey = MessageKey {
    code: "M2642",
    merapi: "no enclosing instance of type `{0}` is in scope",
    javac: "no enclosing instance of type {0} is in scope",
    ecj: "No enclosing instance of the type {0} is accessible in scope",
    raw: "compiler.err.no.encl.instance.of.type.in.scope: {0}",
};

pub const CANT_REF_BEFORE_CTOR_CALLED: MessageKey = MessageKey {
    code: "M2141",
    merapi: "cannot reference `{0}` before the superclass constructor has been called",
    javac: "reference to {0} may only appear after an explicit constructor invocation",
    ecj: "Cannot refer to an instance field {0} while explicitly invoking a constructor",
    raw: "compiler.err.cant.ref.before.ctor.called: {0}",
};

pub const CANT_REF_BEFORE_CTOR_CALLED_LEGACY: MessageKey = MessageKey {
    code: "M2141",
    merapi: "cannot reference `{0}` before the superclass constructor has been called",
    javac: "cannot reference {0} before supertype constructor has been called",
    ecj: "Cannot refer to an instance field {0} while explicitly invoking a constructor",
    raw: "compiler.err.cant.ref.before.ctor.called: {0}",
};

pub const MOD_NOT_ALLOWED_HERE: MessageKey = MessageKey {
    code: "M2145",
    merapi: "modifier `{0}` is not allowed here",
    javac: "modifier {0} not allowed here",
    ecj: "Illegal modifier {0}; only public, abstract & final are permitted",
    raw: "compiler.err.mod.not.allowed.here: {0}",
};

pub const ILLEGAL_COMBINATION_OF_MODIFIERS: MessageKey = MessageKey {
    code: "M2146",
    merapi: "illegal combination of modifiers `{0}` and `{1}`",
    javac: "illegal combination of modifiers: {0} and {1}",
    ecj: "Illegal combination of modifiers: {0} and {1}",
    raw: "compiler.err.illegal.combination.of.modifiers: {0}, {1}",
};

pub const INTF_METH_CANT_HAVE_BODY: MessageKey = MessageKey {
    code: "M2147",
    merapi: "abstract interface methods cannot have a body",
    javac: "interface abstract methods cannot have body",
    ecj: "Abstract methods do not specify a body",
    raw: "compiler.err.intf.meth.cant.have.body",
};

pub const NATIVE_METH_CANT_HAVE_BODY: MessageKey = MessageKey {
    code: "M2148",
    merapi: "native methods cannot have a body",
    javac: "native methods cannot have a body",
    ecj: "Native methods do not specify a body",
    raw: "compiler.err.native.meth.cant.have.body",
};

pub const NOT_ENCL_CLASS: MessageKey = MessageKey {
    code: "M2142",
    merapi: "`{0}` is not an enclosing class",
    javac: "not an enclosing class: {0}",
    ecj: "No enclosing instance of the type {0} is accessible in scope",
    raw: "compiler.err.not.encl.class: {0}",
};

pub const ILLEGAL_DEFAULT_SUPER_CALL_REDUNDANT: MessageKey = MessageKey {
    code: "M2144",
    merapi: "bad type qualifier `{0}` in a default super call: redundant interface `{0}` is extended by `{1}`",
    javac: "bad type qualifier {0} in default super call\n  redundant interface {0} is extended by {1}",
    ecj: "Illegal reference to super type {0}, cannot bypass the more specific direct super type {1}",
    raw: "compiler.err.illegal.default.super.call: {0}, (compiler.misc.redundant.supertype: {0}, {1})",
};

pub const ILLEGAL_STATIC_INTF_METH_CALL: MessageKey = MessageKey {
    code: "M2143",
    merapi: "static interface method called through an instance: use the type `{0}` instead",
    javac: "illegal static interface method call\n  the receiver expression should be replaced with the type qualifier '{0}'",
    ecj: "This static method of interface {0} can only be accessed as {0}.{1}",
    raw: "compiler.err.illegal.static.intf.meth.call: {0}",
};

pub const DIFFERENT_CASE_KINDS: MessageKey = MessageKey {
    code: "M2125",
    merapi: "different case kinds used in the switch",
    javac: "different case kinds used in the switch",
    ecj: "Mixing of different kinds of case statements '->' and ':' is not allowed within a switch",
    raw: "compiler.err.switch.mixing.case.types",
};

pub const WRONG_NUMBER_TYPE_ARGS: MessageKey = MessageKey {
    code: "M2250",
    merapi: "wrong number of type arguments: {0} required",
    javac: "wrong number of type arguments; required {0}",
    ecj: "Incorrect number of arguments for type {1}; it cannot be parameterized with arguments <{2}>",
    raw: "compiler.err.wrong.number.type.args: {0}",
};

pub const TYPE_DOESNT_TAKE_PARAMS: MessageKey = MessageKey {
    code: "M2251",
    merapi: "type `{0}` does not take type arguments",
    javac: "type {0} does not take parameters",
    ecj: "The type {0} is not generic; it cannot be parameterized with arguments <{1}>",
    raw: "compiler.err.type.doesnt.take.params: {0}",
};

pub const TYPE_FOUND_REQ: MessageKey = MessageKey {
    code: "M2252",
    merapi: "unexpected type: {1} required, found `{0}`",
    javac: "unexpected type\n  required: {1}\n  found:    {0}",
    ecj: "Syntax error, insert \"Dimensions\" to complete ReferenceType",
    raw: "compiler.err.type.found.req: {0:frag}, {1:frag}",
};

pub const EXPECTED_TYPE_OR_PACKAGE: MessageKey = MessageKey {
    code: "M2252",
    merapi: "unexpected type: class or package required, found `{0}`",
    javac: "unexpected type\n  required: class,package\n  found:    {0}",
    ecj: "Syntax error, insert \"Dimensions\" to complete ReferenceType",
    raw: "compiler.err.unexpected.type: kindname.class,kindname.package, kindname.{0}",
};

pub const UNEXPECTED_KIND: MessageKey = MessageKey {
    code: "M2252",
    merapi: "unexpected type: {1} required, found `{0}`",
    javac: "unexpected type\n  required: {1}\n  found:    {0}",
    ecj: "Syntax error, insert \"Dimensions\" to complete ReferenceType",
    raw: "compiler.err.unexpected.type: kindname.{1}, kindname.{0}",
};

pub const NOT_WITHIN_BOUNDS: MessageKey = MessageKey {
    code: "M2253",
    merapi: "type argument `{0}` is not within the bounds of type variable `{1}`",
    javac: "type argument {0} is not within bounds of type-variable {1}",
    ecj: "Bound mismatch: The type {0} is not a valid substitute for the bounded parameter {1}",
    raw: "compiler.err.not.within.bounds: {0}, {1}",
};

pub const GENERIC_ARRAY_CREATION: MessageKey = MessageKey {
    code: "M2254",
    merapi: "cannot create an array of a non-reifiable type",
    javac: "generic array creation",
    ecj: "Cannot create a generic array of {0}",
    raw: "compiler.err.generic.array.creation",
};

pub const NON_STATIC_TYPE_VAR: MessageKey = MessageKey {
    code: "M2255",
    merapi: "type variable `{0}` used in a static context",
    javac: "non-static type variable {0} cannot be referenced from a static context",
    ecj: "Cannot make a static reference to the non-static type {0}",
    raw: "compiler.err.non-static.cant.be.ref: kindname.type.variable, {0}",
};

pub const TYPE_VAR_FOLLOWED_BY_BOUNDS: MessageKey = MessageKey {
    code: "M2256",
    merapi: "a type variable bound cannot be followed by other bounds",
    javac: "a type variable may not be followed by other bounds",
    ecj: "Cannot specify any additional bound {0} when first bound is a type parameter",
    raw: "compiler.err.type.var.may.not.be.followed.by.other.bounds",
};

pub const INSTANCEOF_REIFIABLE_NOT_SAFE: MessageKey = MessageKey {
    code: "M2257",
    merapi: "`{0}` cannot be safely cast to `{1}`",
    javac: "{0} cannot be safely cast to {1}",
    ecj: "Cannot perform instanceof check against parameterized type {1}. Use the form {1} instead since further generic type information will be erased at runtime",
    raw: "compiler.err.instanceof.reifiable.not.safe: {0}, {1}",
};

pub const UNSAFE_CAST: MessageKey = MessageKey {
    code: "M3147",
    merapi: "`{0}` cannot be safely cast to `{1}`",
    javac: "{0} cannot be safely cast to {1}",
    ecj: "Type {0} cannot be safely cast to {1}",
    raw: "",
};

pub const CANT_DEREF_TYPE_VAR: MessageKey = MessageKey {
    code: "M2259",
    merapi: "cannot select from a type variable",
    javac: "cannot select from a type variable",
    ecj: "Illegal qualifier for {0}",
    raw: "compiler.err.type.var.cant.be.deref",
};

pub const EXPLICIT_PARAM_BOUNDS: MessageKey = MessageKey {
    code: "M2260",
    merapi: "explicit type argument `{5}` does not satisfy the bounds `{6}` of {0} `{1}`",
    javac: "{0} {1} in {2} {3} cannot be applied to given types;\n  required: {4}\n  found:    {7}\n  reason: explicit type argument {5} does not conform to declared bound(s) {6}",
    ecj: "Bound mismatch: The generic method {1}({4}) of type {3} is not applicable for the arguments ({7})",
    raw: "compiler.err.cant.apply.symbol: {0:kind}, {1}, {4:args}, {7:args}, {2:kind}, {3}, (compiler.misc.explicit.param.do.not.conform.to.bounds: {5}, {6})",
};

pub const UNCHECKED_ASSIGN: MessageKey = MessageKey {
    code: "W2001",
    merapi: "unchecked conversion from `{0}` to `{1}`",
    javac: "unchecked conversion\n  required: {1}\n  found:    {0}",
    ecj: "Type safety: The expression of type {0} needs unchecked conversion to conform to {1}",
    raw: "compiler.warn.prob.found.req: (compiler.misc.unchecked.assign), {0}, {1}",
};

pub const UNCHECKED_CALL_MBR_OF_RAW_TYPE: MessageKey = MessageKey {
    code: "W2002",
    merapi: "unchecked call to `{0}` as a member of the raw type `{1}`",
    javac: "unchecked call to {0} as a member of the raw type {1}",
    ecj: "Type safety: The method {0} belongs to the raw type {1}. References to generic type {1} should be parameterized",
    raw: "compiler.warn.unchecked.call.mbr.of.raw.type: {0}, {1}",
};

pub const UNCHECKED_ASSIGN_TO_VAR: MessageKey = MessageKey {
    code: "W2003",
    merapi: "unchecked assignment to `{0}` as a member of the raw type `{1}`",
    javac: "unchecked assignment to variable {0} as member of raw type {1}",
    ecj: "Type safety: The field {0} from the raw type {1} is assigned a value. References to generic type {1} should be parameterized",
    raw: "compiler.warn.unchecked.assign.to.var: {0}, {1}",
};

pub const UNCHECKED_CAST_TO_TYPE: MessageKey = MessageKey {
    code: "W2004",
    merapi: "unchecked cast from `{0}` to `{1}`",
    javac: "unchecked cast\n  required: {1}\n  found:    {0}",
    ecj: "Type safety: Unchecked cast from {0} to {1}",
    raw: "compiler.warn.prob.found.req: (compiler.misc.unchecked.cast.to.type), {0}, {1}",
};

pub const UNCHECKED_GENERIC_ARRAY_CREATION: MessageKey = MessageKey {
    code: "W2005",
    merapi: "unchecked generic array creation for a varargs parameter of type `{0}`",
    javac: "unchecked generic array creation for varargs parameter of type {0}",
    ecj: "Type safety: A generic array of {0} is created for a varargs parameter",
    raw: "compiler.warn.unchecked.generic.array.creation: {0}",
};

pub const RAW_CLASS_USE: MessageKey = MessageKey {
    code: "W2007",
    merapi: "raw type `{0}`: missing type arguments for generic class `{1}`",
    javac: "found raw type: {0}\n  missing type arguments for generic class {1}",
    ecj: "{0} is a raw type. References to generic type {1} should be parameterized",
    raw: "compiler.warn.raw.class.use: {0}, {1}",
};

pub const UNCHECKED_FILENAME: MessageKey = MessageKey {
    code: "N2001",
    merapi: "{0} uses unchecked or unsafe operations.",
    javac: "{0} uses unchecked or unsafe operations.",
    ecj: "{0} uses unchecked or unsafe operations.",
    raw: "compiler.note.unchecked.filename: {0:file}",
};

pub const UNCHECKED_PLURAL: MessageKey = MessageKey {
    code: "N2002",
    merapi: "Some input files use unchecked or unsafe operations.",
    javac: "Some input files use unchecked or unsafe operations.",
    ecj: "Some input files use unchecked or unsafe operations.",
    raw: "compiler.note.unchecked.plural",
};

pub const UNCHECKED_RECOMPILE: MessageKey = MessageKey {
    code: "N2003",
    merapi: "Recompile with -Xlint:unchecked for details.",
    javac: "Recompile with -Xlint:unchecked for details.",
    ecj: "Recompile with -Xlint:unchecked for details.",
    raw: "compiler.note.unchecked.recompile",
};

pub const DEPRECATED_FILENAME: MessageKey = MessageKey {
    code: "N2004",
    merapi: "{0} uses or overrides a deprecated API.",
    javac: "{0} uses or overrides a deprecated API.",
    ecj: "{0} uses or overrides a deprecated API.",
    raw: "compiler.note.deprecated.filename: {0:file}",
};

pub const DEPRECATED_PLURAL: MessageKey = MessageKey {
    code: "N2005",
    merapi: "Some input files use or override a deprecated API.",
    javac: "Some input files use or override a deprecated API.",
    ecj: "Some input files use or override a deprecated API.",
    raw: "compiler.note.deprecated.plural",
};

pub const PREVIEW_FILENAME: MessageKey = MessageKey {
    code: "N2010",
    merapi: "{0} uses preview features of Java SE {1}.",
    javac: "{0} uses preview features of Java SE {1}.",
    ecj: "{0} uses preview features of Java SE {1}.",
    raw: "compiler.note.preview.filename: {0:file}, DEFAULT",
};

pub const PREVIEW_PLURAL: MessageKey = MessageKey {
    code: "N2011",
    merapi: "Some input files use preview features of Java SE {1}.",
    javac: "Some input files use preview features of Java SE {1}.",
    ecj: "Some input files use preview features of Java SE {1}.",
    raw: "compiler.note.preview.plural: DEFAULT",
};

pub const PREVIEW_INVALID_RELEASE: MessageKey = MessageKey {
    code: "M2337",
    merapi: "invalid source release {0} with --enable-preview: preview language features are only supported for release {1}",
    javac: "invalid source release {0} with --enable-preview\n  (preview language features are only supported for release {1})",
    ecj: "Preview features enabled at an invalid source release level {0}, preview can be enabled only at source level {1}",
    raw: "compiler.err.preview.not.latest: {0}, {1}",
};

pub const PREVIEW_WITHOUT_SOURCE: MessageKey = MessageKey {
    code: "M2338",
    merapi: "--enable-preview must be used with either -source or --release",
    javac: "--enable-preview must be used with either -source or --release",
    ecj: "--enable-preview must be used with either -source or --release",
    raw: "compiler.err.preview.without.source.or.release",
};

pub const PREVIEW_RECOMPILE: MessageKey = MessageKey {
    code: "N2012",
    merapi: "Recompile with -Xlint:preview for details.",
    javac: "Recompile with -Xlint:preview for details.",
    ecj: "Recompile with -Xlint:preview for details.",
    raw: "compiler.note.preview.recompile",
};

pub const DEPRECATED_RECOMPILE: MessageKey = MessageKey {
    code: "N2006",
    merapi: "Recompile with -Xlint:deprecation for details.",
    javac: "Recompile with -Xlint:deprecation for details.",
    ecj: "Recompile with -Xlint:deprecation for details.",
    raw: "compiler.note.deprecated.recompile",
};

pub const HAS_BEEN_DEPRECATED: MessageKey = MessageKey {
    code: "W2008",
    merapi: "`{0}` in `{1}` has been deprecated",
    javac: "{0} in {1} has been deprecated{2}",
    ecj: "The {0} from the type {1} is deprecated",
    raw: "compiler.warn.has.been.deprecated: {0}, {1}",
};

pub const UNCHECKED_METH_INVOCATION_APPLIED: MessageKey = MessageKey {
    code: "W2006",
    merapi: "unchecked invocation of {0} `{1}` in {2} `{3}`",
    javac: "unchecked method invocation: {0} {6} in {2} {3} is applied to given types\n  required: {4}\n  found:    {5}",
    ecj: "Type safety: Unchecked invocation {1}({5}) of the generic {0} {1}({4}) of type {3}",
    raw: "compiler.warn.unchecked.meth.invocation.applied: {0:kind}, {6}, {4:args}, {5:args}, {2:kind}, {3}",
};

pub const HAS_BEEN_DEPRECATED_FOR_REMOVAL: MessageKey = MessageKey {
    code: "W2009",
    merapi: "`{0}` in `{1}` has been deprecated and marked for removal",
    javac: "{0} in {1} has been deprecated and marked for removal{2}",
    ecj: "The {0} from the type {1} has been deprecated and marked for removal",
    raw: "compiler.warn.has.been.deprecated.for.removal: {0}, {1}",
};

pub const UNCHECKED_VARARGS_NON_REIFIABLE: MessageKey = MessageKey {
    code: "W2010",
    merapi: "possible heap pollution from the parameterized varargs type `{0}`",
    javac: "Possible heap pollution from parameterized vararg type {0}",
    ecj: "Type safety: Potential heap pollution via varargs parameter {1}",
    raw: "compiler.warn.unchecked.varargs.non.reifiable.type: {0}",
};

pub const CANT_APPLY_REASON: MessageKey = MessageKey {
    code: "M2262",
    merapi: "{0} `{1}` of {2} `{3}` cannot be applied: {4}",
    javac: "{0} {1} in {2} {3} cannot be applied to given types;\n  reason: {4}",
    ecj: "The {0} {1} of type {3} is not applicable: {4}",
    raw: "compiler.err.cant.apply.symbol.noargs: {0:kind}, {1}, {2:kind}, {3}, {4:frag}",
};

pub const CANT_APPLY_DIAMOND: MessageKey = MessageKey {
    code: "M2264",
    merapi: "cannot infer the type arguments of `{0}`",
    javac: "cannot infer type arguments for {0}",
    ecj: "Cannot infer type arguments for {0}",
    raw: "compiler.err.cant.apply.diamond: {0:frag}, null",
};

pub const CANT_APPLY_DIAMOND_1: MessageKey = MessageKey {
    code: "M2265",
    merapi: "cannot infer the type arguments of `{0}`: {1}",
    javac: "cannot infer type arguments for {0}\n  reason: {1}",
    ecj: "Cannot infer type arguments for {0}",
    raw: "compiler.err.cant.apply.diamond.1: {0:frag}, {1:frag}",
};

pub const PROB_FOUND_REQ: MessageKey = MessageKey {
    code: "M2263",
    merapi: "mismatched types: {0}",
    javac: "incompatible types: {0}",
    ecj: "Type mismatch: {0}",
    raw: "compiler.err.prob.found.req: {0:frag}",
};

pub const FOREACH_NOT_APPLICABLE: MessageKey = MessageKey {
    code: "M2261",
    merapi: "for-each needs an array or a `java.lang.Iterable`, found `{0}`",
    javac: "for-each not applicable to expression type\n  required: array or java.lang.Iterable\n  found:    {0}",
    ecj: "Can only iterate over an array or an instance of java.lang.Iterable",
    raw: "compiler.err.foreach.not.applicable.to.type: {0}, (compiler.misc.type.req.array.or.iterable)",
};

pub const CANT_SELECT_STATIC_CLASS_FROM_PARAM_TYPE: MessageKey = MessageKey {
    code: "M2266",
    merapi: "cannot select a static class from a parameterized type",
    javac: "cannot select a static class from a parameterized type",
    ecj: "The member type {0} cannot be qualified with a parameterized type, since it is static. Remove arguments from qualifying type {1}",
    raw: "compiler.err.cant.select.static.class.from.param.type",
};

pub const ILLEGAL_FORWARD_REF: MessageKey = MessageKey {
    code: "M2295",
    merapi: "illegal forward reference",
    javac: "illegal forward reference",
    ecj: "Cannot reference a field before it is defined",
    raw: "compiler.err.illegal.forward.ref",
};

pub const ILLEGAL_SELF_REF: MessageKey = MessageKey {
    code: "M2296",
    merapi: "self-reference in initializer",
    javac: "self-reference in initializer",
    ecj: "Cannot reference a field before it is defined",
    raw: "compiler.err.illegal.self.ref",
};

pub const WARN_FORWARD_REF: MessageKey = MessageKey {
    code: "W4071",
    merapi: "reference to variable `{0}` before it has been initialized",
    javac: "reference to variable '{0}' before it has been initialized",
    ecj: "The field {0} may not have been initialized",
    raw: "compiler.warn.forward.ref: {0}",
};

pub const WARN_SELF_REF: MessageKey = MessageKey {
    code: "W4072",
    merapi: "self-reference in initializer of variable `{0}`",
    javac: "self-reference in initializer of variable '{0}'",
    ecj: "The field {0} may not have been initialized",
    raw: "compiler.warn.self.ref: {0}",
};

pub const ILLEGAL_ENUM_STATIC_REF: MessageKey = MessageKey {
    code: "M2297",
    merapi: "illegal reference to static field from initializer",
    javac: "illegal reference to static field from initializer",
    ecj: "Cannot refer to the static enum field {0}.{1} within an initializer",
    raw: "compiler.err.illegal.enum.static.ref",
};

pub const REPEATED_INTERFACE: MessageKey = MessageKey {
    code: "M2298",
    merapi: "repeated interface",
    javac: "repeated interface",
    ecj: "Duplicate interface {0} for the type {1}",
    raw: "compiler.err.repeated.interface",
};

pub const ANONYMOUS_DIAMOND_METHOD_DOES_NOT_OVERRIDE_SUPERCLASS: MessageKey = MessageKey {
    code: "M2511",
    merapi: "method does not override or implement a method from a supertype: {0}",
    javac: "method does not override or implement a method from a supertype\n  {0}",
    ecj: "The method {1} of type {2} must override or implement a supertype method",
    raw: "compiler.err.anonymous.diamond.method.does.not.override.superclass: {0:frag}",
};

pub const ANON_CLASS_IMPL_INTF_NO_ARGS: MessageKey = MessageKey {
    code: "M2267",
    merapi: "an anonymous class implementing an interface cannot have constructor arguments",
    javac: "anonymous class implements interface; cannot have arguments",
    ecj: "Anonymous class implements an interface; it cannot have arguments",
    raw: "compiler.err.anon.class.impl.intf.no.args",
};

pub const ANON_CLASS_IMPL_INTF_NO_QUAL: MessageKey = MessageKey {
    code: "M2270",
    merapi: "an anonymous class implementing an interface cannot have a qualifier for new",
    javac: "anonymous class implements interface; cannot have qualifier for new",
    ecj: "Anonymous class implements an interface; it cannot have qualifier for new",
    raw: "compiler.err.anon.class.impl.intf.no.qual.for.new",
};

pub const NO_SUPERCLASS: MessageKey = MessageKey {
    code: "M2642",
    merapi: "{0} has no superclass",
    javac: "{0} has no superclass.",
    ecj: "{0} has no superclass",
    raw: "compiler.err.no.superclass: {0}",
};

pub const ENCL_CLASS_REQUIRED: MessageKey = MessageKey {
    code: "M2268",
    merapi: "an enclosing instance that contains `{0}` is required",
    javac: "an enclosing instance that contains {0} is required",
    ecj: "No enclosing instance of type {0} is accessible. Must qualify the allocation with an enclosing instance of type {0} (e.g. x.new A() where x is an instance of {0}).",
    raw: "compiler.err.encl.class.required: {0}",
};

pub const QUALIFIED_NEW_OF_STATIC_CLASS: MessageKey = MessageKey {
    code: "M2269",
    merapi: "qualified `new` of a static class",
    javac: "qualified new of static class",
    ecj: "Illegal enclosing instance specification for type {0}",
    raw: "compiler.err.qualified.new.of.static.class: {0}",
};

pub const ILLEGAL_QUALIFIER_NOT_INNER: MessageKey = MessageKey {
    code: "M3158",
    merapi: "illegal qualifier; `{0}` is not an inner class",
    javac: "illegal qualifier; {0} is not an inner class",
    ecj: "Illegal enclosing instance specification for type {0}",
    raw: "compiler.err.illegal.qual.not.icls: {0}",
};

pub const SUPER_IN_INTERFACE: MessageKey = MessageKey {
    code: "M3160",
    merapi: "`super` cannot be used in an interface",
    javac: "non-static variable {0} cannot be referenced from a static context",
    ecj: "super reference is illegal in interface context",
    raw: "compiler.err.non-static.cant.be.ref: kindname.variable, {0}",
};

pub const ECJ_PARAMETER_MODIFIER: MessageKey = MessageKey {
    code: "M3161",
    merapi: "only `final` is allowed on parameter `{0}`",
    javac: "modifier not allowed here",
    ecj: "Illegal modifier for parameter {0}; only final is permitted",
    raw: "compiler.err.mod.not.allowed.here: {0}",
};

pub const ECJ_VOID_PARAMETER: MessageKey = MessageKey {
    code: "M3162",
    merapi: "parameter `{0}` cannot have type `void`",
    javac: "'void' type not allowed here",
    ecj: "Cannot bind message for problem (id: 364) \"void is an invalid type for the parameter {1} of a method\" with arguments: {{0}}",
    raw: "compiler.err.void.not.allowed.here",
};

pub const ECJ_COMPONENT_DIMENSIONS: MessageKey = MessageKey {
    code: "M3163",
    merapi: "old-style array dimensions are not allowed on a record component",
    javac: "legacy array notation not allowed on record components",
    ecj: "Extended dimensions are illegal for a record component",
    raw: "compiler.err.record.component.and.old.array.syntax",
};

pub const ANON_CLASS_IMPL_INTF_NO_TYPEARGS: MessageKey = MessageKey {
    code: "M3164",
    merapi: "an anonymous class implementing an interface cannot have constructor type arguments",
    javac: "anonymous class implements interface; cannot have type arguments",
    ecj: "Anonymous class implements an interface; it cannot have type arguments",
    raw: "compiler.err.anon.class.impl.intf.no.typeargs",
};

pub const ECJ_INTERFACE_ARGUMENTS: MessageKey = MessageKey {
    code: "M3165",
    merapi: "an anonymous class implementing an interface cannot have constructor arguments",
    javac: "anonymous class implements interface; cannot have arguments",
    ecj: "The constructor {0}({1}) is undefined",
    raw: "compiler.err.anon.class.impl.intf.no.args",
};

pub const LOCAL_EXTENDS_SEALED: MessageKey = MessageKey {
    code: "M4203",
    merapi: "a local class cannot extend a sealed class",
    javac: "local classes must not extend sealed classes",
    ecj: "A local class cannot extend a sealed class",
    raw: "compiler.err.local.classes.cant.extend.sealed: (compiler.misc.local)",
};

pub const ANONYMOUS_EXTENDS_SEALED: MessageKey = MessageKey {
    code: "M3166",
    merapi: "an anonymous class cannot extend a sealed class",
    javac: "anonymous classes must not extend sealed classes",
    ecj: "An anonymous class cannot extend a sealed class",
    raw: "compiler.err.local.classes.cant.extend.sealed: (compiler.misc.anonymous)",
};

pub const ALREADY_DEFINED_IN_INITIALIZER: MessageKey = MessageKey {
    code: "M3167",
    merapi: "{0} `{1}` is already defined in {2} of {3} `{4}`",
    javac: "{0} {1} is already defined in {2} of {3} {4}",
    ecj: "The nested type {1} cannot hide an enclosing type",
    raw: "compiler.err.already.defined.in.clinit: {0:kind}, {1}, kindname.{5}.init, {3:kind}, {4}",
};

pub const ECJ_PRIMITIVE_BOUND: MessageKey = MessageKey {
    code: "M3168",
    merapi: "a type variable bound cannot be a primitive type",
    javac: "unexpected type\n  required: class\n  found:    {0}",
    ecj: "Syntax error, insert \"Dimensions\" to complete ArrayType",
    raw: "compiler.err.type.found.req: {0}, (compiler.misc.type.req.class)",
};

pub const ECJ_WILDCARD_ARGUMENT: MessageKey = MessageKey {
    code: "M3169",
    merapi: "a wildcard is not allowed here",
    javac: "illegal start of type",
    ecj: "Wildcard is not allowed at this location",
    raw: "compiler.err.illegal.start.of.type",
};

pub const TYPE_VARIABLE_AS_SUPERTYPE: MessageKey = MessageKey {
    code: "M3159",
    merapi: "a type parameter cannot be a supertype",
    javac: "unexpected type\n  required: class\n  found:    type parameter {0}",
    ecj: "Cannot refer to the type parameter {0} as a supertype",
    raw: "compiler.err.type.found.req: (compiler.misc.type.parameter: {0}), (compiler.misc.type.req.class)",
};

pub const UNEXPECTED_LAMBDA: MessageKey = MessageKey {
    code: "M2501",
    merapi: "lambda expression not expected here: it needs a functional interface target",
    javac: "lambda expression not expected here",
    ecj: "The target type of this expression must be a functional interface",
    raw: "compiler.err.unexpected.lambda",
};

pub const UNEXPECTED_MREF: MessageKey = MessageKey {
    code: "M2502",
    merapi: "method reference not expected here: it needs a functional interface target",
    javac: "method reference not expected here",
    ecj: "The target type of this expression must be a functional interface",
    raw: "compiler.err.unexpected.mref",
};

pub const FUNCTIONAL_PROB: MessageKey = MessageKey {
    code: "M2503",
    merapi: "mismatched types: {0}",
    javac: "incompatible types: {0}",
    ecj: "{1}",
    raw: "compiler.err.prob.found.req: {0:frag}",
};

pub const CANT_REF_NON_EFFECTIVELY_FINAL_VAR: MessageKey = MessageKey {
    code: "M2504",
    merapi: "local variable `{0}` is referenced from {1}, so it must be final or effectively final",
    javac: "local variables referenced from {1} must be final or effectively final",
    ecj: "Local variable {0} defined in an enclosing scope must be final or effectively final",
    raw: "compiler.err.cant.ref.non.effectively.final.var: {0}, {1:frag}",
};

pub const LOCAL_MUST_BE_EFFECTIVELY_FINAL: MessageKey = MessageKey {
    code: "M2512",
    merapi: "local variable `{0}` must be final or effectively final based on its usage",
    javac: "local variable {0} must be final or effectively final based on its usage",
    ecj: "Local variable {0} is required to be final or effectively final based on its usage",
    raw: "compiler.err.local.must.be.effectively.final: {0}",
};

pub const RESOURCE_LOCAL_MUST_BE_EFFECTIVELY_FINAL: MessageKey = MessageKey {
    code: "M2513",
    merapi: "local variable `{0}` used as a resource in a try with resources statement must be final or effectively final based on its usage",
    javac: "local variable {0} used as a resource in a try with resources statement must be final or effectively final based on its usage",
    ecj: "Local variable {0} used as a resource in a try with resources statement is required to be final or effectively final",
    raw: "compiler.err.resource.local.must.be.effectively.final: {0}",
};

pub const FIELD_MUST_BE_FINAL_FOR_RESOURCE: MessageKey = MessageKey {
    code: "M4766",
    merapi: "field `{0}` used as a resource in a try with resources statement must be declared final",
    javac: "field {0} used as a resource in a try with resources statement must be declared final",
    ecj: "Field {0} used as a resource in a try with resources statement must be declared final",
    raw: "compiler.err.field.must.be.final: {0}",
};

pub const FINAL_OUTER_LOCAL_ASSIGNMENT: MessageKey = MessageKey {
    code: "M2514",
    merapi: "cannot assign to final variable `{0}` defined in an enclosing scope",
    javac: "cannot assign a value to final variable {0}",
    ecj: "The final local variable {0} cannot be assigned, since it is defined in an enclosing type",
    raw: "compiler.err.final.outer.local.assignment: {0}",
};

pub const BAD_FUNCTIONAL_INTF_ANNO: MessageKey = MessageKey {
    code: "M2505",
    merapi: "unexpected @FunctionalInterface annotation: {0}",
    javac: "Unexpected @FunctionalInterface annotation\n  {0}",
    ecj: "Invalid '@FunctionalInterface' annotation; {1} is not a functional interface",
    raw: "compiler.err.bad.functional.intf.anno.1: {0:frag}",
};

pub const NOT_DEF_ACCESS_CLASS_INTF: MessageKey = MessageKey {
    code: "M2645",
    merapi: "`{1}.{0}` is defined in an inaccessible class or interface",
    javac: "{1}.{0} is defined in an inaccessible class or interface",
    ecj: "The type {1} is not visible",
    raw: "compiler.err.not.def.access.class.intf.cant.access: {0}, {1}",
};

pub const INVALID_MREF: MessageKey = MessageKey {
    code: "M2506",
    merapi: "invalid {0} reference: {1}",
    javac: "invalid {0} reference\n  {1}",
    ecj: "{2}",
    raw: "compiler.err.invalid.mref: {0:kind}, {1:frag}",
};

pub const LAMBDA_BODY_NEITHER_VALUE_NOR_VOID: MessageKey = MessageKey {
    code: "M2507",
    merapi: "lambda body is neither value nor void compatible",
    javac: "lambda body is neither value nor void compatible",
    ecj: "Lambda expression's signature does not match the signature of the functional interface method",
    raw: "compiler.err.lambda.body.neither.value.nor.void.compatible",
};

pub const INCOMPATIBLE_THROWN_MREF: MessageKey = MessageKey {
    code: "M2508",
    merapi: "incompatible thrown types {0} in functional expression",
    javac: "incompatible thrown types {0} in functional expression",
    ecj: "Unhandled exception type {0}",
    raw: "compiler.err.incompatible.thrown.types.in.mref: {0}",
};

pub const COMPRESSED_PROB: MessageKey = MessageKey {
    code: "M2509",
    merapi: "mismatched types: {0}",
    javac: "incompatible types: {0}",
    ecj: "{1}",
    raw: "compiler.err.prob.found.req: {0:frag}",
};

pub const COMPRESSED_DIAGS: MessageKey = MessageKey {
    code: "M2510",
    merapi: "Some messages have been simplified; recompile with -Xdiags:verbose to get full output",
    javac: "Some messages have been simplified; recompile with -Xdiags:verbose to get full output",
    ecj: "Some messages have been simplified; recompile with -Xdiags:verbose to get full output",
    raw: "compiler.note.compressed.diags",
};

pub const ENUM_CANT_BE_INSTANTIATED: MessageKey = MessageKey {
    code: "M2271",
    merapi: "enum classes may not be instantiated",
    javac: "enum classes may not be instantiated",
    ecj: "Cannot instantiate the type {0}",
    raw: "compiler.err.enum.cant.be.instantiated",
};

pub const CALL_TO_SUPER_NOT_ALLOWED_IN_ENUM_CTOR: MessageKey = MessageKey {
    code: "M2272",
    merapi: "call to `super` not allowed in an enum constructor",
    javac: "call to super not allowed in enum constructor",
    ecj: "Cannot invoke super constructor from enum constructor {0}",
    raw: "compiler.err.call.to.super.not.allowed.in.enum.ctor",
};

pub const ENUM_NO_SUBCLASSING: MessageKey = MessageKey {
    code: "M2273",
    merapi: "classes cannot directly extend `java.lang.Enum`",
    javac: "classes cannot directly extend java.lang.Enum",
    ecj: "The type {0} may not subclass Enum explicitly",
    raw: "compiler.err.enum.no.subclassing",
};

pub const ENUM_NO_FINALIZE: MessageKey = MessageKey {
    code: "M4772",
    merapi: "enums cannot declare a `finalize` method",
    javac: "enums cannot have finalize methods",
    ecj: "Enums cannot have a finalize() method",
    raw: "compiler.err.enum.no.finalize",
};

pub const SAME_BINARY_NAME: MessageKey = MessageKey {
    code: "M4773",
    merapi: "classes `{0}` and `{1}` have the same binary name",
    javac: "classes: {0} and {1} have the same binary name",
    ecj: "The nested type {1} cannot hide an enclosing type",
    raw: "compiler.err.same.binary.name: {0}, {1}",
};

pub const ALREADY_ANNOTATED: MessageKey = MessageKey {
    code: "M4774",
    merapi: "{0} `{1}` has already been annotated",
    javac: "{0} {1} has already been annotated",
    ecj: "The package {1} is already annotated",
    raw: "compiler.err.already.annotated: {0:kind}, {1}",
};

pub const WARN_PKG_INFO_ALREADY_SEEN: MessageKey = MessageKey {
    code: "M4775",
    merapi: "a `package-info.java` file has already been seen for package `{0}`",
    javac: "a package-info.java file has already been seen for package {0}",
    ecj: "The package-info.java file has already been found for package {0}",
    raw: "compiler.warn.pkg-info.already.seen: {0}",
};

pub const INVALID_SUPERTYPE_RECORD: MessageKey = MessageKey {
    code: "M4150",
    merapi: "classes cannot directly extend `{0}`",
    javac: "classes cannot directly extend {0}",
    ecj: "The type {1} may not subclass {0} explicitly",
    raw: "compiler.err.invalid.supertype.record: {0}",
};

pub const ECJ_CANNOT_EXTEND: MessageKey = MessageKey {
    code: "M4151",
    merapi: "The type {1} may not subclass {0} explicitly",
    javac: "The type {1} may not subclass {0} explicitly",
    ecj: "The type {1} may not subclass {0} explicitly",
    raw: "",
};

pub const ENUM_TYPES_NOT_EXTENSIBLE: MessageKey = MessageKey {
    code: "M2274",
    merapi: "enum classes are not extensible",
    javac: "enum classes are not extensible",
    ecj: "The type {1} cannot subclass the final class {0}",
    raw: "compiler.err.enum.types.not.extensible",
};

pub const ENUM_LABEL_MUST_BE_ENUM_CONSTANT: MessageKey = MessageKey {
    code: "M2275",
    merapi: "an enum switch constant case label must be an enumeration constant",
    javac: "an enum switch constant case label must be an enumeration constant",
    ecj: "The qualified case label must be replaced with the unqualified enum constant",
    raw: "compiler.err.enum.label.must.be.enum.constant",
};

pub const INVALID_CANONICAL_CONSTRUCTOR_IN_RECORD: MessageKey = MessageKey {
    code: "M2276",
    merapi: "invalid {0} constructor in record `{1}`: {2}",
    javac: "invalid {0} constructor in record {1}\n  ({2})",
    ecj: "Invalid {0} constructor in record {1}: {2}",
    raw: "compiler.err.invalid.canonical.constructor.in.record: {0:frag}, {1}, {2:frag}",
};

pub const INVALID_ACCESSOR_METHOD_IN_RECORD: MessageKey = MessageKey {
    code: "M2277",
    merapi: "invalid accessor method in record `{0}`: {1}",
    javac: "invalid accessor method in record {0}\n  ({1})",
    ecj: "Invalid accessor method in record {0}: {1}",
    raw: "compiler.err.invalid.accessor.method.in.record: {0}, {1:frag}",
};

pub const SEALED_CLASS_MUST_HAVE_SUBCLASSES: MessageKey = MessageKey {
    code: "M2278",
    merapi: "sealed class must have subclasses",
    javac: "sealed class must have subclasses",
    ecj: "Sealed type {0} lacks a permits clause and no type from the same compilation unit declares {0} as its direct supertype",
    raw: "compiler.err.sealed.class.must.have.subclasses",
};

pub const CANT_INHERIT_FROM_SEALED: MessageKey = MessageKey {
    code: "M2279",
    merapi: "class is not allowed to extend sealed class `{0}` (as it is not listed in its `permits` clause)",
    javac: "class is not allowed to extend sealed class: {0} (as it is not listed in its 'permits' clause)",
    ecj: "The class {1} cannot extend the class {2} as it is not a permitted subtype of {2}",
    raw: "compiler.err.cant.inherit.from.sealed: {0}",
};

pub const CANT_INHERIT_FROM_SEALED_INTERFACE: MessageKey = MessageKey {
    code: "M2279",
    merapi: "class is not allowed to extend sealed class `{0}` (as it is not listed in its `permits` clause)",
    javac: "class is not allowed to extend sealed class: {0} (as it is not listed in its 'permits' clause)",
    ecj: "The type {1} that {3} the sealed interface {2} should be a permitted subtype of {2}",
    raw: "compiler.err.cant.inherit.from.sealed: {0}",
};

pub const NON_SEALED_SEALED_OR_FINAL_EXPECTED: MessageKey = MessageKey {
    code: "M2280",
    merapi: "sealed, non-sealed or final modifiers expected",
    javac: "sealed, non-sealed or final modifiers expected",
    ecj: "The class {1} with a sealed direct supertype {0} should be declared either final, sealed, or non-sealed",
    raw: "compiler.err.non.sealed.sealed.or.final.expected",
};

pub const NON_SEALED_SEALED_OR_FINAL_EXPECTED_INTERFACE: MessageKey = MessageKey {
    code: "M2280",
    merapi: "sealed, non-sealed or final modifiers expected",
    javac: "sealed, non-sealed or final modifiers expected",
    ecj: "The interface {1} with a sealed direct superinterface {0} should be declared either sealed or non-sealed",
    raw: "compiler.err.non.sealed.sealed.or.final.expected",
};

pub const NON_SEALED_WITH_NO_SEALED_SUPERTYPE: MessageKey = MessageKey {
    code: "M2281",
    merapi: "non-sealed modifier not allowed here: class `{0}` does not have any sealed supertypes",
    javac: "non-sealed modifier not allowed here\n  (class {0} does not have any sealed supertypes)",
    ecj: "The non-sealed class {1} must have a sealed direct supertype",
    raw: "compiler.err.non.sealed.with.no.sealed.supertype: {0}",
};

pub const NON_SEALED_WITH_NO_SEALED_SUPERTYPE_INTERFACE: MessageKey = MessageKey {
    code: "M2281",
    merapi: "non-sealed modifier not allowed here: class `{0}` does not have any sealed supertypes",
    javac: "non-sealed modifier not allowed here\n  (class {0} does not have any sealed supertypes)",
    ecj: "The non-sealed interface {1} must have a sealed direct superinterface",
    raw: "compiler.err.non.sealed.with.no.sealed.supertype: {0}",
};

pub const INVALID_PERMITS_CLAUSE: MessageKey = MessageKey {
    code: "M2282",
    merapi: "invalid permits clause: {0}",
    javac: "invalid permits clause\n  ({0})",
    ecj: "Permitted type {1} does not declare {2} as a direct supertype",
    raw: "compiler.err.invalid.permits.clause: {0:frag}",
};

pub const INVALID_PERMITS_CLAUSE_INTERFACE: MessageKey = MessageKey {
    code: "M2282",
    merapi: "invalid permits clause: {0}",
    javac: "invalid permits clause\n  ({0})",
    ecj: "Permitted type {1} does not declare {2} as direct super interface ",
    raw: "compiler.err.invalid.permits.clause: {0:frag}",
};

pub const PERMITTED_TYPE_OUTSIDE_OF_MODULE: MessageKey = MessageKey {
    code: "M2283",
    merapi: "Permitted type {0} in a named module {1} should be declared in the same module {1} of declaring type {2}",
    javac: "Permitted type {0} in a named module {1} should be declared in the same module {1} of declaring type {2}",
    ecj: "Permitted type {0} in a named module {1} should be declared in the same module {1} of declaring type {2}",
    raw: "",
};

pub const PERMITTED_TYPE_OUTSIDE_OF_PACKAGE: MessageKey = MessageKey {
    code: "M2284",
    merapi: "Permitted type {0} in an unnamed module should be declared in the same package {1} of declaring type {2}",
    javac: "Permitted type {0} in an unnamed module should be declared in the same package {1} of declaring type {2}",
    ecj: "Permitted type {0} in an unnamed module should be declared in the same package {1} of declaring type {2}",
    raw: "",
};

pub const PERMITTED_IN_DIFFERENT_PACKAGE: MessageKey = MessageKey {
    code: "M4102",
    merapi: "class `{0}` in the unnamed module cannot permit a subclass in a different package",
    javac: "class {0} in unnamed module cannot extend a sealed class in a different package",
    ecj: "",
    raw: "compiler.err.class.in.unnamed.module.cant.extend.sealed.in.diff.package: {0}",
};

pub const PERMITTED_IN_DIFFERENT_MODULE: MessageKey = MessageKey {
    code: "M4103",
    merapi: "class `{0}` in module `{1}` cannot permit a subclass in a different module",
    javac: "class {0} in module {1} cannot extend a sealed class in a different module",
    ecj: "",
    raw: "compiler.err.class.in.module.cant.extend.sealed.in.diff.module: {0}, {1}",
};

pub const DUPLICATE_PERMITTED_TYPE: MessageKey = MessageKey {
    code: "M2285",
    merapi: "invalid permits clause: {0}",
    javac: "invalid permits clause\n  ({0})",
    ecj: "Duplicate permitted type {1}",
    raw: "compiler.err.invalid.permits.clause: {0:frag}",
};

pub const ILLEGAL_MODIFIER_FOR_ENUM: MessageKey = MessageKey {
    code: "M2343",
    merapi: "illegal modifier for the enum {0}",
    javac: "illegal modifier for the enum {0}",
    ecj: "Illegal modifier for the enum {0}; only public is permitted",
    raw: "",
};

pub const ILLEGAL_MODIFIER_FOR_MEMBER_ENUM: MessageKey = MessageKey {
    code: "M2344",
    merapi: "illegal modifier for the member enum {0}",
    javac: "illegal modifier for the member enum {0}",
    ecj: "Illegal modifier for the member enum {0}; only public, protected, private & static are permitted",
    raw: "",
};

pub const ILLEGAL_MODIFIER_FOR_LOCAL_ENUM: MessageKey = MessageKey {
    code: "M2345",
    merapi: "illegal modifier for local enum {0}",
    javac: "illegal modifier for local enum {0}",
    ecj: "Illegal modifier for local enum {0}; no explicit modifier is permitted",
    raw: "",
};

pub const ILLEGAL_MODIFIER_FOR_RECORD: MessageKey = MessageKey {
    code: "M2346",
    merapi: "illegal modifier for the record {0}",
    javac: "illegal modifier for the record {0}",
    ecj: "Illegal modifier for the record {0}; only public, final and strictfp are permitted",
    raw: "",
};

pub const ILLEGAL_MODIFIER_FOR_INNER_RECORD: MessageKey = MessageKey {
    code: "M2347",
    merapi: "illegal modifier for the record {0}",
    javac: "illegal modifier for the record {0}",
    ecj: "Illegal modifier for the record {0}; only public, private, protected, static, final and strictfp are permitted",
    raw: "",
};

pub const ILLEGAL_MODIFIER_FOR_LOCAL_RECORD: MessageKey = MessageKey {
    code: "M2348",
    merapi: "illegal modifier for the local record {0}",
    javac: "illegal modifier for the local record {0}",
    ecj: "Illegal modifier for the local record {0}; only final and strictfp are permitted",
    raw: "",
};

pub const ILLEGAL_MODIFIER_FOR_LOCAL_CLASS: MessageKey = MessageKey {
    code: "M2349",
    merapi: "illegal modifier for the local class {0}",
    javac: "illegal modifier for the local class {0}",
    ecj: "Illegal modifier for the local class {0}; only abstract or final is permitted",
    raw: "",
};

pub const ILLEGAL_MODIFIER_FOR_LOCAL_INTERFACE: MessageKey = MessageKey {
    code: "M2350",
    merapi: "illegal modifier for the local interface {0}",
    javac: "illegal modifier for the local interface {0}",
    ecj: "Illegal modifier for the local interface {0}; abstract and strictfp are the only modifiers allowed explicitly ",
    raw: "",
};

pub const ILLEGAL_MODIFIER_COMBINATION_FOR_TYPE: MessageKey = MessageKey {
    code: "M2351",
    merapi: "the type {0} may have only one modifier out of sealed, non-sealed, and final",
    javac: "the type {0} may have only one modifier out of sealed, non-sealed, and final",
    ecj: "The type {0} may have only one modifier out of sealed, non-sealed, and final",
    raw: "",
};

pub const SEALED_BEFORE_ANNOTATION_TOKEN: MessageKey = MessageKey {
    code: "M2352",
    merapi: "Syntax error on token \"sealed\", static expected",
    javac: "Syntax error on token \"sealed\", static expected",
    ecj: "Syntax error on token \"sealed\", static expected",
    raw: "",
};

pub const NON_SEALED_BEFORE_ANNOTATION_TOKENS: MessageKey = MessageKey {
    code: "M2353",
    merapi: "Syntax error on tokens, delete these tokens",
    javac: "Syntax error on tokens, delete these tokens",
    ecj: "Syntax error on tokens, delete these tokens",
    raw: "",
};

pub const MISPLACED_PACKAGE_TOKEN: MessageKey = MessageKey {
    code: "M2354",
    merapi: "Syntax error on token(s), misplaced construct(s)",
    javac: "Syntax error on token(s), misplaced construct(s)",
    ecj: "Syntax error on token(s), misplaced construct(s)",
    raw: "",
};

pub const LOCAL_TYPE_MAY_NOT_HAVE_SEALED_SUPERTYPE: MessageKey = MessageKey {
    code: "M2355",
    merapi: "The local type {0} may not have a sealed supertype {1}",
    javac: "The local type {0} may not have a sealed supertype {1}",
    ecj: "The local type {0} may not have a sealed supertype {1}",
    raw: "",
};

pub const ANONYMOUS_CLASS_CANNOT_SUBCLASS_SEALED_TYPE: MessageKey = MessageKey {
    code: "M2356",
    merapi: "An anonymous class cannot subclass a sealed type {0}",
    javac: "An anonymous class cannot subclass a sealed type {0}",
    ecj: "An anonymous class cannot subclass a sealed type {0}",
    raw: "",
};

pub const ANNOTATION_DECL_NOT_ALLOWED_HERE: MessageKey = MessageKey {
    code: "M2600",
    merapi: "annotation interface declaration not allowed here",
    javac: "annotation interface declaration not allowed here",
    ecj: "The member annotation {0} can only be defined inside a top-level class or interface",
    raw: "compiler.err.annotation.decl.not.allowed.here",
};

pub const NOT_ANNOTATION_TYPE: MessageKey = MessageKey {
    code: "M2601",
    merapi: "`{0}` is not an annotation interface",
    javac: "{0} is not an annotation interface",
    ecj: "{0} is not an annotation type",
    raw: "compiler.err.not.annotation.type: {0}",
};

pub const ANNOTATION_VALUE_MUST_BE_NAME_VALUE: MessageKey = MessageKey {
    code: "M2602",
    merapi: "annotation values must be of the form `name=value`",
    javac: "annotation values must be of the form 'name=value'",
    ecj: "annotation values must be of the form 'name=value'",
    raw: "compiler.err.annotation.value.must.be.name.value",
};

pub const NO_ANNOTATION_MEMBER: MessageKey = MessageKey {
    code: "M2603",
    merapi: "no annotation member `{0}` in `{1}`",
    javac: "no annotation member {0} in {1}",
    ecj: "The attribute {0} is undefined for the annotation type {1}",
    raw: "compiler.err.no.annotation.member: {0}, {1}",
};

pub const ANNOTATION_VALUE_NOT_ALLOWABLE_TYPE: MessageKey = MessageKey {
    code: "M2604",
    merapi: "annotation value not of an allowable type",
    javac: "annotation value not of an allowable type",
    ecj: "The value for annotation attribute {0}.{1} must be a constant expression",
    raw: "compiler.err.annotation.value.not.allowable.type",
};

pub const ANNOTATION_VALUE_MUST_BE_ARRAY_INITIALIZER: MessageKey = MessageKey {
    code: "M3295",
    merapi: "annotation value must be an array initializer",
    javac: "annotation value must be an array initializer",
    ecj: "The value for annotation attribute {0}.{1} must be an array initializer",
    raw: "compiler.err.annotation.value.must.be.array.initializer",
};

pub const NEW_NOT_ALLOWED_IN_ANNOTATION: MessageKey = MessageKey {
    code: "M2605",
    merapi: "`new` not allowed in an annotation",
    javac: "'new' not allowed in an annotation",
    ecj: "The value for annotation attribute {0}.{1} must be a constant expression",
    raw: "compiler.err.new.not.allowed.in.annotation",
};

pub const ANNOTATION_VALUE_MUST_BE_ANNOTATION: MessageKey = MessageKey {
    code: "M2606",
    merapi: "annotation value must be an annotation",
    javac: "annotation value must be an annotation",
    ecj: "The value for annotation attribute {0}.{1} must be some @{2} annotation ",
    raw: "compiler.err.annotation.value.must.be.annotation",
};

pub const ANNOTATION_NOT_VALID_FOR_TYPE: MessageKey = MessageKey {
    code: "M2607",
    merapi: "annotation not valid for an element of type `{0}`",
    javac: "annotation not valid for an element of type {0}",
    ecj: "Type mismatch: cannot convert to {0}",
    raw: "compiler.err.annotation.not.valid.for.type: {0}",
};

pub const EXPRESSION_NOT_ALLOWABLE_AS_ANNOTATION_VALUE: MessageKey = MessageKey {
    code: "M2608",
    merapi: "expression not allowed as annotation value",
    javac: "expression not allowed as annotation value",
    ecj: "The value for annotation attribute {0}.{1} must be a constant expression",
    raw: "compiler.err.expression.not.allowable.as.annotation.value",
};

pub const ATTRIBUTE_VALUE_MUST_BE_CONSTANT: MessageKey = MessageKey {
    code: "M2609",
    merapi: "element value must be a constant expression",
    javac: "element value must be a constant expression",
    ecj: "The value for annotation attribute {0}.{1} must be a constant expression",
    raw: "compiler.err.attribute.value.must.be.constant",
};

pub const ANNOTATION_VALUE_MUST_BE_CLASS_LITERAL: MessageKey = MessageKey {
    code: "M2610",
    merapi: "annotation value must be a class literal",
    javac: "annotation value must be a class literal",
    ecj: "The value for annotation attribute {0}.{1} must be a class literal",
    raw: "compiler.err.annotation.value.must.be.class.literal",
};

pub const ENUM_ANNOTATION_MUST_BE_ENUM_CONSTANT: MessageKey = MessageKey {
    code: "M2611",
    merapi: "an enum annotation value must be an enum constant",
    javac: "an enum annotation value must be an enum constant",
    ecj: "The value for annotation attribute {0}.{1} must be an enum constant expression",
    raw: "compiler.err.enum.annotation.must.be.enum.constant",
};

pub const DUPLICATE_ANNOTATION_MEMBER_VALUE: MessageKey = MessageKey {
    code: "M2612",
    merapi: "duplicate element `{0}` in annotation @{1}",
    javac: "duplicate element '{0}' in annotation @{1}.",
    ecj: "Duplicate attribute {0} in annotation @{1}",
    raw: "compiler.err.duplicate.annotation.member.value: {0}, {1}",
};

pub const ANNOTATION_MISSING_DEFAULT_VALUE: MessageKey = MessageKey {
    code: "M2613",
    merapi: "annotation @{0} is missing a default value for the element `{1}`",
    javac: "annotation @{0} is missing a default value for the element '{1}'",
    ecj: "The annotation @{0} must define the attribute {1}",
    raw: "compiler.err.annotation.missing.default.value: {0}, {1}",
};

pub const ANNOTATION_MISSING_DEFAULT_VALUE_1: MessageKey = MessageKey {
    code: "M2614",
    merapi: "annotation @{0} is missing default values for elements {1}",
    javac: "annotation @{0} is missing default values for elements {1}",
    ecj: "The annotation @{0} must define the attributes {1}",
    raw: "compiler.err.annotation.missing.default.value.1: {0}, {1}",
};

pub const UNKNOWN_ANNOTATION_TARGET: MessageKey = MessageKey {
    code: "M2268",
    merapi: "annotation @{0} has an unknown attribute named '{1}'",
    javac: "annotation @{0} has an unknown attribute named '{1}'",
    ecj: "annotation @{0} has an unknown attribute named '{1}'",
    raw: "compiler.err.annotation.unrecognized.attribute.name: {0}, {1}",
};

pub const ANNOTATION_TYPE_NOT_APPLICABLE: MessageKey = MessageKey {
    code: "M2615",
    merapi: "annotation interface not applicable to this kind of declaration",
    javac: "annotation interface not applicable to this kind of declaration",
    ecj: "The annotation @{0} is disallowed for this location",
    raw: "compiler.err.annotation.type.not.applicable",
};

pub const ANNOTATION_TYPE_NOT_APPLICABLE_TO_TYPE: MessageKey = MessageKey {
    code: "M2616",
    merapi: "annotation @{0} not applicable in this type context",
    javac: "annotation @{0} not applicable in this type context",
    ecj: "The annotation @{0} is disallowed for this location",
    raw: "compiler.err.annotation.type.not.applicable.to.type: {0}",
};

pub const EXPLICIT_ANNOTATION_TARGET_REQUIRED: MessageKey = MessageKey {
    code: "M3074",
    merapi: "annotation @{0} not applicable in this type context",
    javac: "annotation @{0} not applicable in this type context",
    ecj: "Annotation types that do not specify explicit target element types cannot be applied here",
    raw: "compiler.err.annotation.type.not.applicable.to.type: {0}",
};

pub const PARAMETERIZED_THROWS_TYPE: MessageKey = MessageKey {
    code: "M3075",
    merapi: "cannot use the parameterized type {0} either in catch block or throws clause",
    javac: "cannot use the parameterized type {0} either in catch block or throws clause",
    ecj: "Cannot use the parameterized type {0} either in catch block or throws clause",
    raw: "",
};

pub const INVALID_TYPE_VAR_CATCH: MessageKey = MessageKey {
    code: "M3154",
    merapi: "cannot use type parameter {0} in a catch block",
    javac: "unexpected type\n  required: class\n  found:    type parameter {0}",
    ecj: "Cannot use the type parameter {0} in a catch block",
    raw: "compiler.err.type.found.req: {0}, (compiler.misc.type.req.class)",
};

pub const DUPLICATE_ANNOTATION_MISSING_CONTAINER: MessageKey = MessageKey {
    code: "M2617",
    merapi: "`{0}` is not a repeatable annotation interface",
    javac: "{0} is not a repeatable annotation interface",
    ecj: "Duplicate annotation of non-repeatable type @{0}. Only annotation types marked @Repeatable can be used multiple times at one target.",
    raw: "compiler.err.duplicate.annotation.missing.container: {0}",
};

pub const INVALID_REPEATABLE_ANNOTATION: MessageKey = MessageKey {
    code: "M2618",
    merapi: "duplicate annotation: `{0}` is annotated with an invalid @Repeatable annotation",
    javac: "duplicate annotation: {0} is annotated with an invalid @Repeatable annotation",
    ecj: "Duplicate annotation: {0} is annotated with an invalid @Repeatable annotation",
    raw: "compiler.err.invalid.repeatable.annotation: {0}",
};

pub const INVALID_REPEATABLE_ANNOTATION_NO_VALUE: MessageKey = MessageKey {
    code: "M2619",
    merapi: "`{0}` is not a valid @Repeatable, no value element method declared",
    javac: "{0} is not a valid @Repeatable, no value element method declared",
    ecj: "The container annotation type @{0} must declare a member value()",
    raw: "compiler.err.invalid.repeatable.annotation.no.value: {0}",
};

pub const INVALID_REPEATABLE_ANNOTATION_VALUE_RETURN: MessageKey = MessageKey {
    code: "M2620",
    merapi: "containing annotation interface `{0}` must declare an element named `value` of type `{2}`",
    javac: "containing annotation interface ({0}) must declare an element named 'value' of type {2}",
    ecj: "The value method in the container annotation type @{0} must be of type {2} but is {1}",
    raw: "compiler.err.invalid.repeatable.annotation.value.return: {0}, {1}, {2}",
};

pub const INVALID_REPEATABLE_ANNOTATION_ELEM_NONDEFAULT: MessageKey = MessageKey {
    code: "M2621",
    merapi: "containing annotation interface `{0}` does not have a default value for element `{1}`",
    javac: "containing annotation interface ({0}) does not have a default value for element {1}",
    ecj: "The container annotation type @{0} must declare a default value for the annotation attribute '{1}'",
    raw: "compiler.err.invalid.repeatable.annotation.elem.nondefault: {0}, {1}",
};

pub const INVALID_REPEATABLE_ANNOTATION_RETENTION: MessageKey = MessageKey {
    code: "M2622",
    merapi: "retention of containing annotation interface `{0}` is shorter than the retention of repeatable annotation interface `{2}`",
    javac: "retention of containing annotation interface ({0}) is shorter than the retention of repeatable annotation interface ({2})",
    ecj: "Retention '{1}' of @{0} is longer than the retention of its container annotation type @{2}, which is '{3}'",
    raw: "compiler.err.invalid.repeatable.annotation.retention: {0}, , {2}",
};

pub const INVALID_REPEATABLE_ANNOTATION_NOT_DOCUMENTED: MessageKey = MessageKey {
    code: "M2623",
    merapi: "repeatable annotation interface `{1}` is @Documented while containing annotation interface `{0}` is not",
    javac: "repeatable annotation interface ({1}) is @Documented while containing annotation interface ({0}) is not",
    ecj: "The repeatable annotation type @{0} is marked @Documented, but its container annotation type @{1} is not",
    raw: "compiler.err.invalid.repeatable.annotation.not.documented: {0}, {1}",
};

pub const INVALID_REPEATABLE_ANNOTATION_NOT_INHERITED: MessageKey = MessageKey {
    code: "M2624",
    merapi: "repeatable annotation interface `{1}` is @Inherited while containing annotation interface `{0}` is not",
    javac: "repeatable annotation interface ({1}) is @Inherited while containing annotation interface ({0}) is not",
    ecj: "The repeatable annotation type @{0} is marked @Inherited, but its container annotation type @{1} is not",
    raw: "compiler.err.invalid.repeatable.annotation.not.inherited: {0}, {1}",
};

pub const INVALID_REPEATABLE_ANNOTATION_INCOMPATIBLE_TARGET: MessageKey = MessageKey {
    code: "M2625",
    merapi: "containing annotation interface `{0}` is applicable to more targets than repeatable annotation interface `{1}`",
    javac: "containing annotation interface ({0}) is applicable to more targets than repeatable annotation interface ({1})",
    ecj: "The container annotation type @{0} is allowed at targets where the repeatable annotation type @{1} is not",
    raw: "compiler.err.invalid.repeatable.annotation.incompatible.target: {0}, {1}",
};

pub const INVALID_REPEATABLE_ANNOTATION_REPEATED_AND_CONTAINER_PRESENT: MessageKey = MessageKey {
    code: "M2626",
    merapi: "container `{0}` must not be present at the same time as the element it contains",
    javac: "container {0} must not be present at the same time as the element it contains",
    ecj: "The repeatable annotation @{0} may not be repeated where its container annotation type @{1} is also used directly",
    raw: "compiler.err.invalid.repeatable.annotation.repeated.and.container.present: {0}",
};

pub const INVALID_REPEATABLE_ANNOTATION_NOT_APPLICABLE: MessageKey = MessageKey {
    code: "M2627",
    merapi: "container `{0}` is not applicable to element `{1}`",
    javac: "container {0} is not applicable to element {1}",
    ecj: "The annotation @{0} cannot be repeated at this location since its container annotation type @{1} is disallowed at this location",
    raw: "compiler.err.invalid.repeatable.annotation.not.applicable: {0}, {1}",
};

pub const DUPLICATE_ANNOTATION_INVALID_REPEATED: MessageKey = MessageKey {
    code: "M2628",
    merapi: "annotation `{0}` is not a valid repeatable annotation",
    javac: "annotation {0} is not a valid repeatable annotation",
    ecj: "Duplicate annotation @{0}",
    raw: "compiler.err.duplicate.annotation.invalid.repeated: {0}",
};

pub const REPEATED_ANNOTATION_TARGET: MessageKey = MessageKey {
    code: "M2629",
    merapi: "repeated annotation target",
    javac: "repeated annotation target",
    ecj: "Duplicate element {0} specified in annotation @Target",
    raw: "compiler.err.repeated.annotation.target",
};

pub const CANT_EXTEND_INTF_ANNOTATION: MessageKey = MessageKey {
    code: "M2630",
    merapi: "`extends` not allowed for @interfaces",
    javac: "'extends' not allowed for @interfaces",
    ecj: "Annotation type declaration cannot have an explicit superclass",
    raw: "compiler.err.cant.extend.intf.annotation",
};

pub const INTF_ANNOTATION_CANT_HAVE_TYPE_PARAMS: MessageKey = MessageKey {
    code: "M2631",
    merapi: "annotation interface `{0}` cannot be generic",
    javac: "annotation interface {0} cannot be generic",
    ecj: "Syntax error, annotation declaration cannot have type parameters",
    raw: "compiler.err.intf.annotation.cant.have.type.params: {0}",
};

pub const INTF_ANNOTATION_MEMBERS_CANT_HAVE_PARAMS: MessageKey = MessageKey {
    code: "M2632",
    merapi: "elements in annotation interface declarations cannot declare formal parameters",
    javac: "elements in annotation interface declarations cannot declare formal parameters",
    ecj: "Annotation attributes cannot have parameters",
    raw: "compiler.err.intf.annotation.members.cant.have.params",
};

pub const INTF_ANNOTATION_MEMBERS_CANT_HAVE_TYPE_PARAMS: MessageKey = MessageKey {
    code: "M2633",
    merapi: "elements in annotation interface declarations cannot be generic methods",
    javac: "elements in annotation interface declarations cannot be generic methods",
    ecj: "Annotation attributes cannot be generic",
    raw: "compiler.err.intf.annotation.members.cant.have.type.params",
};

pub const THROWS_NOT_ALLOWED_IN_INTF_ANNOTATION: MessageKey = MessageKey {
    code: "M2634",
    merapi: "throws clause not allowed in @interface members",
    javac: "throws clause not allowed in @interface members",
    ecj: "Annotation attributes cannot have a throws clause",
    raw: "compiler.err.throws.not.allowed.in.intf.annotation",
};

pub const INTF_ANNOTATION_MEMBER_CLASH: MessageKey = MessageKey {
    code: "M2635",
    merapi: "annotation interface `{1}` declares an element with the same name as method `{0}`",
    javac: "annotation interface {1} declares an element with the same name as method {0}",
    ecj: "The annotation type {1} cannot override the method {0}",
    raw: "compiler.err.intf.annotation.member.clash: {0}, {1}",
};

pub const INVALID_ANNOTATION_MEMBER_TYPE: MessageKey = MessageKey {
    code: "M2636",
    merapi: "invalid type for annotation interface element",
    javac: "invalid type for annotation interface element",
    ecj: "Invalid type {0} for the annotation attribute {2}.{1}; only primitive type, String, Class, annotation, enumeration are permitted or 1-dimensional arrays thereof",
    raw: "compiler.err.invalid.annotation.member.type",
};

pub const CYCLIC_ANNOTATION_ELEMENT: MessageKey = MessageKey {
    code: "M2637",
    merapi: "type of element `{0}` is cyclic",
    javac: "type of element {0} is cyclic",
    ecj: "Cycle detected: the annotation type {0} cannot contain attributes of the annotation type itself",
    raw: "compiler.err.cyclic.annotation.element: {0}",
};

pub const DEFAULT_ALLOWED_IN_INTF_ANNOTATION_MEMBER: MessageKey = MessageKey {
    code: "M2638",
    merapi: "default value only allowed in an annotation interface declaration",
    javac: "default value only allowed in an annotation interface declaration",
    ecj: "Syntax error on token \"default\"",
    raw: "compiler.err.default.allowed.in.intf.annotation.member",
};

pub const BAD_FUNCTIONAL_INTF_ANNO_NOT_TYPE: MessageKey = MessageKey {
    code: "M2639",
    merapi: "unexpected @FunctionalInterface annotation",
    javac: "Unexpected @FunctionalInterface annotation",
    ecj: "The annotation @FunctionalInterface is disallowed for this location",
    raw: "compiler.err.bad.functional.intf.anno",
};

pub const TYPE_ANNOTATION_INADMISSIBLE: MessageKey = MessageKey {
    code: "M2640",
    merapi: "{0} not expected here (to annotate a qualified type, write `{1}.{2}`)",
    javac: "{0} not expected here\n  (to annotate a qualified type, write {1}.{2})",
    ecj: "Illegally placed annotation: type annotations must directly precede the simple name of the type they are meant to affect (or the [] for arrays)",
    raw: "compiler.err.type.annotation.inadmissible: {0:frag}, {1}, {2}",
};

pub const PKG_ANNOTATIONS_SB_IN_PACKAGE_INFO_JAVA: MessageKey = MessageKey {
    code: "M2641",
    merapi: "package annotations should be in file package-info.java",
    javac: "package annotations should be in file package-info.java",
    ecj: "Package annotations must be in file package-info.java",
    raw: "compiler.err.pkg.annotations.sb.in.package-info.java",
};

pub const RULE_COMPLETES_NORMALLY: MessageKey = MessageKey {
    code: "M2300",
    merapi: "switch rule completes without providing a value: switch rules in switch expressions must either provide a value or throw",
    javac: "switch rule completes without providing a value\n  (switch rules in switch expressions must either provide a value or throw)",
    ecj: "A switch labeled block in a switch expression must yield a value or throw an an exception",
    raw: "compiler.err.rule.completes.normally",
};

pub const SWITCH_EXPRESSION_COMPLETES_NORMALLY: MessageKey = MessageKey {
    code: "M2301",
    merapi: "switch expression completes without providing a value: switch expressions must either provide a value or throw for all possible input values",
    javac: "switch expression completes without providing a value\n  (switch expressions must either provide a value or throw for all possible input values)",
    ecj: "A switch labeled block in a switch expression must yield a value or throw an an exception",
    raw: "compiler.err.switch.expression.completes.normally",
};

pub const NOT_EXHAUSTIVE: MessageKey = MessageKey {
    code: "M2302",
    merapi: "the switch expression does not cover all possible input values",
    javac: "the switch expression does not cover all possible input values",
    ecj: "A Switch expression should cover all possible values",
    raw: "compiler.err.not.exhaustive",
};

pub const NOT_EXHAUSTIVE_STATEMENT: MessageKey = MessageKey {
    code: "M2303",
    merapi: "the switch statement does not cover all possible input values",
    javac: "the switch statement does not cover all possible input values",
    ecj: "An enhanced switch statement should be exhaustive; a default label expected",
    raw: "compiler.err.not.exhaustive.statement",
};

pub const NOT_EXHAUSTIVE_DETAILS: MessageKey = MessageKey {
    code: "M2304",
    merapi: "the switch expression does not cover all possible input values: missing {0}",
    javac: "the switch expression does not cover all possible input values\n  {2}\n{1}",
    ecj: "A Switch expression should cover all possible values",
    raw: "compiler.err.not.exhaustive.details,{{3}}",
};

pub const NOT_EXHAUSTIVE_LEGACY_DETAILS: MessageKey = MessageKey {
    code: "M2304",
    merapi: "the switch expression does not cover all possible input values: missing {0}",
    javac: "the switch expression does not cover all possible input values",
    ecj: "A Switch expression should cover all possible values",
    raw: "compiler.err.not.exhaustive",
};

pub const NOT_EXHAUSTIVE_STATEMENT_LEGACY_DETAILS: MessageKey = MessageKey {
    code: "M2305",
    merapi: "the switch statement does not cover all possible input values: missing {0}",
    javac: "the switch statement does not cover all possible input values",
    ecj: "An enhanced switch statement should be exhaustive; a default label expected",
    raw: "compiler.err.not.exhaustive.statement",
};

pub const NOT_EXHAUSTIVE_CASES: MessageKey = MessageKey {
    code: "M2668",
    merapi: "the switch expression does not cover all possible input values: missing {0}",
    javac: "the switch expression does not cover all possible input values\n  {2}\n{1}",
    ecj: "A Switch expression should cover all possible values",
    raw: "compiler.err.not.exhaustive.details: {3}",
};

pub const NOT_EXHAUSTIVE_STATEMENT_CASES: MessageKey = MessageKey {
    code: "M2669",
    merapi: "the switch statement does not cover all possible input values: missing {0}",
    javac: "the switch statement does not cover all possible input values\n  {2}\n{1}",
    ecj: "An enhanced switch statement should be exhaustive; a default label expected",
    raw: "compiler.err.not.exhaustive.statement.details: {3}",
};

pub const NOT_EXHAUSTIVE_STATEMENT_DETAILS: MessageKey = MessageKey {
    code: "M2305",
    merapi: "the switch statement does not cover all possible input values: missing {0}",
    javac: "the switch statement does not cover all possible input values\n  {2}\n{1}",
    ecj: "An enhanced switch statement should be exhaustive; a default label expected",
    raw: "compiler.err.not.exhaustive.statement.details,{{3}}",
};

pub const SWITCH_EXPRESSION_EMPTY: MessageKey = MessageKey {
    code: "M2306",
    merapi: "switch expression does not have any case clauses",
    javac: "switch expression does not have any case clauses",
    ecj: "A switch expression should have at least one result expression",
    raw: "compiler.err.switch.expression.empty",
};

pub const SWITCH_EXPRESSION_NO_RESULT_EXPRESSIONS: MessageKey = MessageKey {
    code: "M2307",
    merapi: "switch expression does not have any result expressions",
    javac: "switch expression does not have any result expressions",
    ecj: "A switch expression should have at least one result expression",
    raw: "compiler.err.switch.expression.no.result.expressions",
};

pub const NO_SWITCH_EXPRESSION: MessageKey = MessageKey {
    code: "M2308",
    merapi: "`yield` outside of a switch expression",
    javac: "yield outside of switch expression",
    ecj: "yield outside of switch expression",
    raw: "compiler.err.no.switch.expression",
};

pub const NO_SWITCH_EXPRESSION_QUALIFY: MessageKey = MessageKey {
    code: "M2309",
    merapi: "`yield` outside of a switch expression: to invoke a method called yield, qualify the yield with a receiver or type name",
    javac: "yield outside of switch expression\n  (to invoke a method called yield, qualify the yield with a receiver or type name)",
    ecj: "yield outside of switch expression",
    raw: "compiler.err.no.switch.expression.qualify",
};

pub const BREAK_OUTSIDE_SWITCH_EXPRESSION: MessageKey = MessageKey {
    code: "M2310",
    merapi: "attempt to break out of a switch expression",
    javac: "attempt to break out of a switch expression",
    ecj: "Breaking out of switch expressions not permitted",
    raw: "compiler.err.break.outside.switch.expression",
};

pub const CONTINUE_OUTSIDE_SWITCH_EXPRESSION: MessageKey = MessageKey {
    code: "M2311",
    merapi: "attempt to continue out of a switch expression",
    javac: "attempt to continue out of a switch expression",
    ecj: "Continue out of switch expressions not permitted",
    raw: "compiler.err.continue.outside.switch.expression",
};

pub const RETURN_OUTSIDE_METHOD: MessageKey = MessageKey {
    code: "M2722",
    merapi: "return outside method",
    javac: "return outside method",
    ecj: "Cannot return from within an initializer",
    raw: "compiler.err.ret.outside.meth",
};

pub const RETURN_OUTSIDE_SWITCH_EXPRESSION: MessageKey = MessageKey {
    code: "M2312",
    merapi: "attempt to return out of a switch expression",
    javac: "attempt to return out of a switch expression",
    ecj: "Return within switch expressions not permitted",
    raw: "compiler.err.return.outside.switch.expression",
};

pub const INCOMPATIBLE_IN_SWITCH_EXPRESSION: MessageKey = MessageKey {
    code: "M2313",
    merapi: "mismatched types in switch expression: `{0}` cannot be converted to `{1}`",
    javac: "incompatible types: bad type in switch expression\n    {0} cannot be converted to {1}",
    ecj: "Type mismatch: cannot convert from {0} to {1}",
    raw: "compiler.err.prob.found.req: (compiler.misc.incompatible.type.in.switch.expression: (compiler.misc.inconvertible.types: {0}, {1}))",
};

pub const INCOMPATIBLE_IN_CONDITIONAL: MessageKey = MessageKey {
    code: "M2646",
    merapi: "mismatched types in conditional expression: `{0}` cannot be converted to `{1}`",
    javac: "incompatible types: bad type in conditional expression\n    {0} cannot be converted to {1}",
    ecj: "Type mismatch: cannot convert from {0} to {1}",
    raw: "compiler.err.prob.found.req: (compiler.misc.incompatible.type.in.conditional: (compiler.misc.inconvertible.types: {0}, {1}))",
};

pub const POSSIBLE_LOSS_IN_CONDITIONAL: MessageKey = MessageKey {
    code: "M2647",
    merapi: "mismatched types in conditional expression: converting `{0}` to `{1}` may lose precision",
    javac: "incompatible types: bad type in conditional expression\n    possible lossy conversion from {0} to {1}",
    ecj: "Type mismatch: cannot convert from {0} to {1}",
    raw: "compiler.err.prob.found.req: (compiler.misc.incompatible.type.in.conditional: (compiler.misc.possible.loss.of.precision: {0}, {1}))",
};

pub const MATCH_BINDING_EXISTS: MessageKey = MessageKey {
    code: "M2315",
    merapi: "illegal attempt to redefine an existing match binding",
    javac: "illegal attempt to redefine an existing match binding",
    ecj: "A pattern variable with the same name is already defined in the statement",
    raw: "compiler.err.match.binding.exists",
};

pub const PREVIEW_FEATURE_DISABLED_PLURAL: MessageKey = MessageKey {
    code: "M2316",
    merapi: "{0} are a preview feature and are disabled by default (use --enable-preview to enable {0})",
    javac: "{0} are a preview feature and are disabled by default.\n  (use --enable-preview to enable {0})",
    ecj: "{0} is a preview feature and disabled by default. Use --enable-preview to enable",
    raw: "compiler.err.preview.feature.disabled.plural: {0:frag}",
};

pub const PREVIEW_FEATURE_DISABLED: MessageKey = MessageKey {
    code: "M2650",
    merapi: "{0} is a preview feature and is disabled by default (use --enable-preview to enable {0})",
    javac: "{0} is a preview feature and is disabled by default.\n  (use --enable-preview to enable {0})",
    ecj: "{0} is a preview feature and disabled by default. Use --enable-preview to enable",
    raw: "compiler.err.preview.feature.disabled: {0:frag}",
};

pub const PREVIEW_FEATURE_USE: MessageKey = MessageKey {
    code: "W4066",
    merapi: "{0} is a preview feature and may be removed in a future release",
    javac: "{0} is a preview feature and may be removed in a future release.",
    ecj: "You are using a preview language feature that may or may not be supported in a future release",
    raw: "compiler.warn.preview.feature.use: {0:frag}",
};

pub const PREVIEW_FEATURE_USE_PLURAL: MessageKey = MessageKey {
    code: "W4067",
    merapi: "{0} are a preview feature and may be removed in a future release",
    javac: "{0} are a preview feature and may be removed in a future release.",
    ecj: "You are using a preview language feature that may or may not be supported in a future release",
    raw: "compiler.warn.preview.feature.use.plural: {0:frag}",
};

pub const PREVIEW_FILENAME_ADDITIONAL: MessageKey = MessageKey {
    code: "N4010",
    merapi: "{0} has additional uses of preview features of Java SE {1}.",
    javac: "{0} has additional uses of preview features of Java SE {1}.",
    ecj: "{0} has additional uses of preview features of Java SE {1}.",
    raw: "compiler.note.preview.filename.additional: {0:file}, DEFAULT",
};

pub const PREVIEW_PLURAL_ADDITIONAL: MessageKey = MessageKey {
    code: "N4011",
    merapi: "Some input files additionally use preview features of Java SE {1}.",
    javac: "Some input files additionally use preview features of Java SE {1}.",
    ecj: "Some input files additionally use preview features of Java SE {1}.",
    raw: "compiler.note.preview.plural.additional: DEFAULT",
};

pub const NOT_A_PROCESSOR_TYPE: MessageKey = MessageKey {
    code: "M2651",
    merapi: "not a processor type: `{0}`",
    javac: "not a processor type: {0}",
    ecj: "not a processor type: {0}",
    raw: "compiler.err.not.a.processor.type: {0}",
};

pub const PROC_USE_IMPLICIT: MessageKey = MessageKey {
    code: "W1290",
    merapi: "implicitly compiled files were not subject to annotation processing\n  use -implicit to specify a policy for implicit compilation",
    javac: "Implicitly compiled files were not subject to annotation processing.\n  Use -implicit to specify a policy for implicit compilation.",
    ecj: "",
    raw: "compiler.warn.proc.use.implicit",
};
pub const PROC_USE_PROC_OR_IMPLICIT: MessageKey = MessageKey {
    code: "W1291",
    merapi: "implicitly compiled files were not subject to annotation processing\n  use -proc:none to disable annotation processing or -implicit to specify a policy for implicit compilation",
    javac: "Implicitly compiled files were not subject to annotation processing.\n  Use -proc:none to disable annotation processing or -implicit to specify a policy for implicit compilation.",
    ecj: "",
    raw: "compiler.warn.proc.use.proc.or.implicit",
};
pub const PROCESSOR_TYPE_CANNOT_BE_A_RAW_TYPE: MessageKey = MessageKey {
    code: "M2652",
    merapi: "processor type cannot be a raw type: `{0}`",
    javac: "processor type cannot be a raw type: {0}",
    ecj: "processor type cannot be a raw type: {0}",
    raw: "compiler.err.processor.type.cannot.be.a.raw.type: {0}",
};

pub const VAR_NOT_ALLOWED_HERE: MessageKey = MessageKey {
    code: "M2317",
    merapi: "`var` is not allowed here",
    javac: "'var' is not allowed here",
    ecj: "'var' is not allowed here",
    raw: "compiler.err.restricted.type.not.allowed.here: var",
};

pub const DECONSTRUCTION_PATTERN_VAR_NOT_ALLOWED: MessageKey = MessageKey {
    code: "M2318",
    merapi: "deconstruction patterns can only be applied to records, `var` is not allowed",
    javac: "deconstruction patterns can only be applied to records, var is not allowed",
    ecj: "Only record types are permitted in a record pattern",
    raw: "compiler.err.deconstruction.pattern.var.not.allowed",
};

pub const PATTERN_TYPE_CANNOT_INFER: MessageKey = MessageKey {
    code: "M2319",
    merapi: "cannot infer pattern type",
    javac: "cannot infer pattern type",
    ecj: "Cannot infer record pattern types for {0}",
    raw: "compiler.err.pattern.type.cannot.infer",
};

pub const DECONSTRUCTION_PATTERN_ONLY_RECORDS: MessageKey = MessageKey {
    code: "M2320",
    merapi: "deconstruction patterns can only be applied to records, `{0}` is not a record",
    javac: "deconstruction patterns can only be applied to records, {0} is not a record",
    ecj: "Only record types are permitted in a record pattern",
    raw: "compiler.err.deconstruction.pattern.only.records: {0}",
};

pub const INCORRECT_NUMBER_OF_NESTED_PATTERNS: MessageKey = MessageKey {
    code: "M2321",
    merapi: "incorrect number of nested patterns: required `{0}`, found `{1}`",
    javac: "incorrect number of nested patterns\n  required: {0}\n  found: {1}",
    ecj: "Record pattern should match the signature of the record declaration",
    raw: "compiler.err.incorrect.number.of.nested.patterns: {0}, {1}",
};

pub const PATTERN_DOMINATED: MessageKey = MessageKey {
    code: "M2322",
    merapi: "this case label is dominated by a preceding case label",
    javac: "this case label is dominated by a preceding case label",
    ecj: "This case label is dominated by one of the preceding case labels",
    raw: "compiler.err.pattern.dominated",
};

pub const DUPLICATE_UNCONDITIONAL_PATTERN: MessageKey = MessageKey {
    code: "M2323",
    merapi: "duplicate unconditional pattern",
    javac: "duplicate unconditional pattern",
    ecj: "Duplicate unconditional pattern",
    raw: "compiler.err.duplicate.unconditional.pattern",
};

pub const UNCONDITIONAL_PATTERN_AND_BOTH_BOOLEAN_VALUES: MessageKey = MessageKey {
    code: "M3290",
    merapi: "switch has both boolean values and an unconditional pattern",
    javac: "switch has both boolean values and an unconditional pattern",
    ecj: "Switch case cannot have both boolean values and unconditional pattern",
    raw: "compiler.err.unconditional.pattern.and.both.boolean.values",
};

pub const DEFAULT_AND_BOTH_BOOLEAN_VALUES: MessageKey = MessageKey {
    code: "M3291",
    merapi: "switch has both boolean values and a default label",
    javac: "switch has both boolean values and a default label",
    ecj: "Switch cannot have both boolean values and a default label",
    raw: "compiler.err.default.and.both.boolean.values",
};

pub const UNCONDITIONAL_PATTERN_AND_DEFAULT: MessageKey = MessageKey {
    code: "M2324",
    merapi: "switch has both an unconditional pattern and a default label",
    javac: "switch has both an unconditional pattern and a default label",
    ecj: "Switch case cannot have both unconditional pattern and default label",
    raw: "compiler.err.unconditional.pattern.and.default",
};

pub const GUARD_HAS_CONSTANT_EXPRESSION_FALSE: MessageKey = MessageKey {
    code: "M2325",
    merapi: "this case label has a guard that is a constant expression with value `false`",
    javac: "this case label has a guard that is a constant expression with value 'false'",
    ecj: "A case label guard cannot have a constant expression with value as 'false'",
    raw: "compiler.err.guard.has.constant.expression.false",
};

pub const FLOWS_THROUGH_TO_PATTERN: MessageKey = MessageKey {
    code: "M2327",
    merapi: "illegal fall-through to a pattern: the previous case label is missing a break",
    javac: "illegal fall-through to a pattern\n  (the previous case label is missing a break)",
    ecj: "Illegal fall-through to a pattern",
    raw: "compiler.err.flows.through.to.pattern",
};

pub const FLOWS_THROUGH_FROM_PATTERN: MessageKey = MessageKey {
    code: "M2328",
    merapi: "illegal fall-through from a pattern: the current case label is missing a break",
    javac: "illegal fall-through from a pattern\n  (the current case label is missing a break)",
    ecj: "Illegal fall-through from a case label pattern",
    raw: "compiler.err.flows.through.from.pattern",
};

pub const INVALID_CASE_LABEL_COMBINATION: MessageKey = MessageKey {
    code: "M2329",
    merapi: "invalid case label combination",
    javac: "invalid case label combination",
    ecj: "Cannot mix pattern with other case labels",
    raw: "compiler.err.invalid.case.label.combination",
};

pub const PATTERN_OR_ENUM_REQ: MessageKey = MessageKey {
    code: "M2330",
    merapi: "a pattern or enum constant is required",
    javac: "pattern or enum constant required",
    ecj: "case expressions must be constant expressions",
    raw: "compiler.err.pattern.or.enum.req",
};

pub const PATTERN_EXPECTED: MessageKey = MessageKey {
    code: "M2331",
    merapi: "type pattern expected",
    javac: "type pattern expected",
    ecj: "Cannot mix pattern with other case labels",
    raw: "compiler.err.pattern.expected",
};

pub const CANNOT_ASSIGN_NOT_DECLARED_GUARD: MessageKey = MessageKey {
    code: "M2332",
    merapi: "cannot assign to `{0}`, as it was not declared inside the guard",
    javac: "cannot assign to {0}, as it was not declared inside the guard",
    ecj: "Local variable {0} referenced from a guard must be final or effectively final",
    raw: "compiler.err.cannot.assign.not.declared.guard: {0}",
};

pub const CANT_ASSIGN_INITIALIZED_BEFORE_CTOR_CALLED: MessageKey = MessageKey {
    code: "M2333",
    merapi: "assignment to initialized field `{0}` may only appear after an explicit constructor invocation",
    javac: "assignment to initialized field '{0}' may only appear after an explicit constructor invocation",
    ecj: "Cannot assign field '{0}' in an early construction context, because it has an initializer",
    raw: "compiler.err.cant.assign.initialized.before.ctor.called: {0}",
};

pub const CANT_ASSIGN_INITIALIZED_BEFORE_CTOR_CALLED_LEGACY: MessageKey = MessageKey {
    code: "M2333",
    merapi: "assignment to initialized field `{0}` may only appear after an explicit constructor invocation",
    javac: "cannot assign initialized field '{0}' before supertype constructor has been called",
    ecj: "Cannot assign field '{0}' in an early construction context, because it has an initializer",
    raw: "compiler.err.cant.assign.initialized.before.ctor.called: {0}",
};

pub const IS_PREVIEW: MessageKey = MessageKey {
    code: "M2655",
    merapi: "`{0}` is a preview API and is disabled by default (use --enable-preview to enable preview APIs)",
    javac: "{0} is a preview API and is disabled by default.\n  (use --enable-preview to enable preview APIs)",
    ecj: "{0} is a preview API and disabled by default. Use --enable-preview to enable",
    raw: "compiler.err.is.preview: {0}",
};

pub const DECLARED_USING_PREVIEW: MessageKey = MessageKey {
    code: "W4070",
    merapi: "{0} `{1}` is declared using a preview feature, which may be removed in a future release",
    javac: "{0} {1} is declared using a preview feature, which may be removed in a future release.",
    ecj: "You are using an API that is part of a preview feature and may be removed in future",
    raw: "compiler.warn.declared.using.preview: {0:kind}, {1}",
};

pub const IS_PREVIEW_WARN: MessageKey = MessageKey {
    code: "W4068",
    merapi: "`{0}` is a preview API and may be removed in a future release",
    javac: "{0} is a preview API and may be removed in a future release.",
    ecj: "You are using an API that is part of a preview feature and may be removed in future",
    raw: "compiler.warn.is.preview: {0}",
};

pub const IS_PREVIEW_REFLECTIVE: MessageKey = MessageKey {
    code: "W4069",
    merapi: "`{0}` is a reflective preview API and may be removed in a future release",
    javac: "{0} is a reflective preview API and may be removed in a future release.",
    ecj: "You are using an API that is part of a preview feature and may be removed in future",
    raw: "compiler.warn.is.preview.reflective: {0}",
};

pub const UNNAMED_CLASS_PACKAGE: MessageKey = MessageKey {
    code: "M2653",
    merapi: "an unnamed class must not have a package declaration",
    javac: "unnamed class should not have package declaration",
    ecj: "Implicitly declared class must not have a package declaration",
    raw: "compiler.err.unnamed.class.should.not.have.package.declaration",
};

pub const UNNAMED_CLASS_NO_MAIN: MessageKey = MessageKey {
    code: "M2654",
    merapi: "an unnamed class must declare a `void main()` or `void main(String[] args)` method",
    javac: "unnamed class does not have main method in the form of void main() or void main(String[] args)",
    ecj: "Implicitly declared class must have a candidate main method",
    raw: "compiler.err.unnamed.class.does.not.have.main.method",
};

pub const IMPLICIT_CLASS_PACKAGE: MessageKey = MessageKey {
    code: "M2335",
    merapi: "a compact source file must not have a package declaration",
    javac: "compact source file should not have package declaration",
    ecj: "Implicitly declared class must not have a package declaration",
    raw: "compiler.err.implicit.class.should.not.have.package.declaration",
};

pub const IMPLICIT_CLASS_NO_MAIN: MessageKey = MessageKey {
    code: "M2336",
    merapi: "a compact source file must declare a `void main()` or `void main(String[] args)` method",
    javac: "compact source file does not have main method in the form of void main() or void main(String[] args)",
    ecj: "Implicitly declared class must have a candidate main method",
    raw: "compiler.err.implicit.class.does.not.have.main.method",
};

pub const BAD_FILE_NAME: MessageKey = MessageKey {
    code: "M4760",
    merapi: "`{0}` is not a valid class name, so {0}.java cannot be a compact source file",
    javac: "bad file name: {0}",
    ecj: "bad file name: {0}",
    raw: "compiler.err.bad.file.name: {0}",
};

pub const IMPORT_MODULE_NOT_READ: MessageKey = MessageKey {
    code: "M4761",
    merapi: "module `{0}` does not read module `{1}`",
    javac: "module {0} does not read: {1}",
    ecj: "Module {0} does not read module {1}",
    raw: "compiler.err.import.module.does.not.read: {0}, {1}",
};

pub const IMPORT_MODULE_NOT_READ_BY_UNNAMED: MessageKey = MessageKey {
    code: "M4762",
    merapi: "the unnamed module does not read module `{0}`",
    javac: "unnamed module does not read: {0}",
    ecj: "Module <unnamed> does not read module {0}",
    raw: "compiler.err.import.module.does.not.read.unnamed: {0}",
};

pub const IMPORTED_MODULE_NOT_FOUND: MessageKey = MessageKey {
    code: "M2334",
    merapi: "module `{0}` not found",
    javac: "imported module not found: {0}",
    ecj: "The import {0} cannot be resolved",
    raw: "compiler.err.import.module.not.found: {0}",
};

pub const POSSIBLE_LOSS_IN_SWITCH_EXPRESSION: MessageKey = MessageKey {
    code: "M2314",
    merapi: "mismatched types in switch expression: converting `{0}` to `{1}` may lose precision",
    javac: "incompatible types: bad type in switch expression\n    possible lossy conversion from {0} to {1}",
    ecj: "Type mismatch: cannot convert from {0} to {1}",
    raw: "compiler.err.prob.found.req: (compiler.misc.incompatible.type.in.switch.expression: (compiler.misc.possible.loss.of.precision: {0}, {1}))",
};

pub const ENUM_LABEL_MUST_BE_UNQUALIFIED_ENUM: MessageKey = MessageKey {
    code: "M2678",
    merapi: "an enum switch case label must be the unqualified name of an enumeration constant",
    javac: "an enum switch case label must be the unqualified name of an enumeration constant",
    ecj: "The qualified case label must be replaced with the unqualified enum constant",
    raw: "compiler.err.enum.label.must.be.unqualified.enum",
};

pub const ILLEGAL_REF_TO_RESTRICTED_TYPE: MessageKey = MessageKey {
    code: "M2679",
    merapi: "`{0}` is a restricted type name and cannot be referenced",
    javac: "illegal reference to restricted type '{0}'",
    ecj: "'{0}' is not a valid type name",
    raw: "compiler.err.illegal.ref.to.restricted.type: {0}",
};

pub const ILLEGAL_REF_TO_RESTRICTED_TYPE_WARN: MessageKey = MessageKey {
    code: "N2017",
    merapi: "`{0}` is a restricted type name as of release 14",
    javac: "illegal reference to restricted type '{0}'",
    ecj: "'{0}' is not a valid type name",
    raw: "compiler.warn.illegal.ref.to.restricted.type: {0}",
};

pub const CANT_ASSIGN_VAL_TO_THIS: MessageKey = MessageKey {
    code: "M2680",
    merapi: "cannot assign to `this`",
    javac: "cannot assign to 'this'",
    ecj: "The left-hand side of an assignment must be a variable",
    raw: "compiler.err.cant.assign.val.to.this",
};

pub const DEFAULT_OVERRIDES_OBJECT_MEMBER: MessageKey = MessageKey {
    code: "M2719",
    merapi: "default method `{0}` in interface `{1}` overrides a member of `java.lang.Object`",
    javac: "default method {0} in interface {1} overrides a member of java.lang.Object",
    ecj: "A default method cannot override a method from java.lang.Object ",
    raw: "compiler.err.default.overrides.object.member: {0}, kindname.interface, {1}",
};

pub const VARARGS_INVALID_TRUSTME_ANNO: MessageKey = MessageKey {
    code: "M2720",
    merapi: "invalid `{0}` annotation: {1}",
    javac: "Invalid {0} annotation. {1}",
    ecj: "Invalid {0} annotation. {1}",
    raw: "compiler.err.varargs.invalid.trustme.anno: {0}, {1:frag}",
};

pub const LOCAL_CANT_BE_INST_STATIC: MessageKey = MessageKey {
    code: "M2677",
    merapi: "local class `{0}` cannot be instantiated from a static context",
    javac: "local class {0} cannot be instantiated from a static context",
    ecj: "Cannot instantiate local class '{0}' in a static context",
    raw: "compiler.err.local.cant.be.inst.static: kindname.class, {0}",
};

pub const CTOR_CALLS_NOT_ALLOWED_HERE: MessageKey = MessageKey {
    code: "M2675",
    merapi: "an explicit constructor invocation must be a top-level statement of the constructor",
    javac: "explicit constructor invocation not allowed here",
    ecj: "Constructor call must be the first statement in a constructor",
    raw: "compiler.err.ctor.calls.not.allowed.here",
};

pub const REDUNDANT_SUPERCLASS_INIT: MessageKey = MessageKey {
    code: "M2676",
    merapi: "a constructor can invoke another constructor only once",
    javac: "redundant explicit constructor invocation",
    ecj: "Constructor call must be the first statement in a constructor",
    raw: "compiler.err.redundant.superclass.init",
};

pub const RETURN_BEFORE_SUPERCLASS_INITIALIZED: MessageKey = MessageKey {
    code: "M2339",
    merapi: "`return` not allowed before an explicit constructor invocation",
    javac: "'return' not allowed before explicit constructor invocation",
    ecj: "return statement not allowed in an early construction context",
    raw: "compiler.err.return.before.superclass.initialized",
};

pub const FEATURE_NOT_SUPPORTED_IN_SOURCE: MessageKey = MessageKey {
    code: "M2340",
    merapi: "{0} is not supported in -source {1} (use -source {2} or higher to enable {0})",
    javac: "{0} is not supported in -source {1}\n  (use -source {2} or higher to enable {0})",
    ecj: "{0} is only available with source level {2} and above",
    raw: "compiler.err.feature.not.supported.in.source: {0:frag}, {1}, {2}",
};

pub const FEATURE_NOT_SUPPORTED_IN_SOURCE_PLURAL: MessageKey = MessageKey {
    code: "M2341",
    merapi: "{0} are not supported in -source {1} (use -source {2} or higher to enable {0})",
    javac: "{0} are not supported in -source {1}\n  (use -source {2} or higher to enable {0})",
    ecj: "{0} are only available with source level {2} and above",
    raw: "compiler.err.feature.not.supported.in.source.plural: {0:frag}, {1}, {2}",
};

pub const RESTRICTED_TYPE_NOT_ALLOWED_LATER: MessageKey = MessageKey {
    code: "N2015",
    merapi: "`{0}` is a restricted type name as of release {1}",
    javac: "as of release {1}, '{0}' is a restricted type name and cannot be used for type declarations or as the element type of an array",
    ecj: "'{0}' is not a valid type name",
    raw: "compiler.warn.restricted.type.not.allowed: {0}, {1}",
};

pub const RESTRICTED_TYPE_NOT_ALLOWED_PREVIEW: MessageKey = MessageKey {
    code: "N2013",
    merapi: "`{0}` may become a restricted type name in a future release",
    javac: "'{0}' may become a restricted type name in a future release and may be unusable for type declarations or as the element type of an array",
    ecj: "'{0}' is not a valid type name",
    raw: "compiler.warn.restricted.type.not.allowed.preview: {0}, {1}",
};

pub const INVALID_YIELD_FUTURE: MessageKey = MessageKey {
    code: "N2014",
    merapi: "`yield` may become a restricted identifier in a future release; qualify the method call with a receiver or a type name",
    javac: "'yield' may become a restricted identifier in a future release\n  (to invoke a method called yield, qualify the yield with a receiver or type name)",
    ecj: "restricted identifier yield not allowed here - method calls need to be qualified",
    raw: "compiler.warn.invalid.yield",
};

pub const CANT_APPLY_DIAMOND_SOURCE: MessageKey = MessageKey {
    code: "M2342",
    merapi: "cannot infer the type arguments of `{0}`: {1}",
    javac: "cannot infer type arguments for {0}\n  reason: {1}",
    ecj: "'<>' cannot be used with anonymous classes",
    raw: "compiler.err.cant.apply.diamond.1: {0:frag}, {1:frag}",
};

pub const PACKAGE_NOT_VISIBLE_DOES_NOT_READ: MessageKey = MessageKey {
    code: "M3001",
    merapi: "package `{0}` is not visible: it is declared in module `{1}`, but module `{2}` does not read it",
    javac: "package {0} is not visible\n  (package {0} is declared in module {1}, but module {2} does not read it)",
    ecj: "The package {0} is not accessible",
    raw: "compiler.err.package.not.visible: {0}, (compiler.misc.not.def.access.does.not.read: {2}, {0}, {1})",
};

pub const PACKAGE_NOT_VISIBLE_NOT_IN_GRAPH: MessageKey = MessageKey {
    code: "M3002",
    merapi: "package `{0}` is not visible: it is declared in module `{1}`, which is not in the module graph",
    javac: "package {0} is not visible\n  (package {0} is declared in module {1}, which is not in the module graph)",
    ecj: "The package {0} is not accessible",
    raw: "compiler.err.package.not.visible: {0}, (compiler.misc.not.def.access.does.not.read.from.unnamed: {0}, {1})",
};

pub const PACKAGE_NOT_VISIBLE_UNNAMED: MessageKey = MessageKey {
    code: "M3003",
    merapi: "package `{0}` is not visible: it is declared in the unnamed module, but module `{1}` does not read it",
    javac: "package {0} is not visible\n  (package {0} is declared in the unnamed module, but module {1} does not read it)",
    ecj: "The package {0} is not accessible",
    raw: "compiler.err.package.not.visible: {0}, (compiler.misc.not.def.access.does.not.read.unnamed: {0}, {1})",
};

pub const PACKAGE_NOT_VISIBLE_NOT_EXPORTED: MessageKey = MessageKey {
    code: "M3004",
    merapi: "package `{0}` is not visible: it is declared in module `{1}`, which does not export it",
    javac: "package {0} is not visible\n  (package {0} is declared in module {1}, which does not export it)",
    ecj: "The package {0} is not accessible",
    raw: "compiler.err.package.not.visible: {0}, (compiler.misc.not.def.access.not.exported: {0}, {1})",
};

pub const PACKAGE_NOT_VISIBLE_NOT_EXPORTED_TO: MessageKey = MessageKey {
    code: "M3005",
    merapi: "package `{0}` is not visible: it is declared in module `{1}`, which does not export it to module `{2}`",
    javac: "package {0} is not visible\n  (package {0} is declared in module {1}, which does not export it to module {2})",
    ecj: "The package {0} is not accessible",
    raw: "compiler.err.package.not.visible: {0}, (compiler.misc.not.def.access.not.exported.to.module: {0}, {1}, {2})",
};

pub const PACKAGE_NOT_VISIBLE_NOT_EXPORTED_TO_UNNAMED: MessageKey = MessageKey {
    code: "M3006",
    merapi: "package `{0}` is not visible: it is declared in module `{1}`, which does not export it to the unnamed module",
    javac: "package {0} is not visible\n  (package {0} is declared in module {1}, which does not export it to the unnamed module)",
    ecj: "The package {0} is not accessible",
    raw: "compiler.err.package.not.visible: {0}, (compiler.misc.not.def.access.not.exported.to.module.from.unnamed: {0}, {1})",
};

pub const TYPE_NOT_ACCESSIBLE: MessageKey = MessageKey {
    code: "M3049",
    merapi: "type `{0}` is not accessible here",
    javac: "{0} is not accessible here",
    ecj: "The type {0} is not accessible",
    raw: "",
};

pub const REQUIRED_MODULE_NOT_FOUND: MessageKey = MessageKey {
    code: "M3007",
    merapi: "module `{0}` not found",
    javac: "module not found: {0}",
    ecj: "{0} cannot be resolved to a module",
    raw: "compiler.err.module.not.found: {0}",
};

pub const TARGET_MODULE_NOT_FOUND: MessageKey = MessageKey {
    code: "M3008",
    merapi: "module `{0}` not found",
    javac: "module not found: {0}",
    ecj: "{0} cannot be resolved to a module",
    raw: "compiler.warn.module.not.found: {0}",
};

pub const DUPLICATE_REQUIRES: MessageKey = MessageKey {
    code: "M3009",
    merapi: "duplicate `requires {0}`",
    javac: "duplicate requires: {0}",
    ecj: "Duplicate requires entry: {0}",
    raw: "compiler.err.duplicate.requires: {0}",
};

pub const CONFLICTING_EXPORTS: MessageKey = MessageKey {
    code: "M3010",
    merapi: "duplicate or conflicting `exports {0}`",
    javac: "duplicate or conflicting exports: {0}",
    ecj: "Duplicate exports entry: {0}",
    raw: "compiler.err.conflicting.exports: {0}",
};

pub const CONFLICTING_OPENS: MessageKey = MessageKey {
    code: "M3011",
    merapi: "duplicate or conflicting `opens {0}`",
    javac: "duplicate or conflicting opens: {0}",
    ecj: "Duplicate opens entry: {0}",
    raw: "compiler.err.conflicting.opens: {0}",
};

pub const CONFLICTING_EXPORTS_TO_MODULE: MessageKey = MessageKey {
    code: "M3012",
    merapi: "duplicate or conflicting exports to module `{0}`",
    javac: "duplicate or conflicting exports to module: {0}",
    ecj: "Duplicate module {0}",
    raw: "compiler.err.conflicting.exports.to.module: {0}",
};

pub const CONFLICTING_OPENS_TO_MODULE: MessageKey = MessageKey {
    code: "M3013",
    merapi: "duplicate or conflicting opens to module `{0}`",
    javac: "duplicate or conflicting opens to module: {0}",
    ecj: "Duplicate module {0}",
    raw: "compiler.err.conflicting.opens.to.module: {0}",
};

pub const NO_OPENS_UNLESS_STRONG: MessageKey = MessageKey {
    code: "M3014",
    merapi: "`opens` is only allowed in modules that are not `open`",
    javac: "'opens' only allowed in strong modules",
    ecj: "opens statement is not allowed, as module {0} is declared open",
    raw: "compiler.err.no.opens.unless.strong",
};

pub const DUPLICATE_USES: MessageKey = MessageKey {
    code: "M3015",
    merapi: "duplicate `uses {0}`",
    javac: "duplicate uses: {0}",
    ecj: "Duplicate uses entry: {0}",
    raw: "compiler.err.duplicate.uses: {0}",
};

pub const DUPLICATE_PROVIDES: MessageKey = MessageKey {
    code: "M3016",
    merapi: "duplicate `provides {0} with {1}`",
    javac: "duplicate provides: service {0}, implementation {1}",
    ecj: "Duplicate service entry: {1}",
    raw: "compiler.err.duplicate.provides: {0}, {1}",
};

pub const NOT_DEF_PUBLIC: MessageKey = MessageKey {
    code: "M4600",
    merapi: "class `{0}` is not public in `{1}`",
    javac: "{0} is not public in {1}",
    ecj: "The type {0} is not visible",
    raw: "compiler.err.not.def.public: {0}, {1}",
};

pub const SERVICE_DEFINITION_IS_ENUM: MessageKey = MessageKey {
    code: "M4601",
    merapi: "the service definition `{0}` is an enum",
    javac: "the service definition is an enum: {0}",
    ecj: "Invalid service interface {0}, must be a class, interface or annotation type",
    raw: "compiler.err.service.definition.is.enum: {0}",
};

pub const REPEATED_PROVIDES_FOR_SERVICE: MessageKey = MessageKey {
    code: "M4602",
    merapi: "multiple `provides` directives for service `{0}`",
    javac: "multiple 'provides' for service {0}",
    ecj: "Duplicate service entry: {0}",
    raw: "compiler.err.repeated.provides.for.service: {0}",
};

pub const SERVICE_PROVIDER_RETURN_NOT_SUBTYPE: MessageKey = MessageKey {
    code: "M4603",
    merapi: "the return type of the `provider` method must be a subtype of the service",
    javac: "the \"provider\" method return type must be a subtype of the service interface type",
    ecj: "Type mismatch: cannot convert from {0} to {1}",
    raw: "compiler.err.service.implementation.provider.return.must.be.subtype.of.service.interface",
};

pub const NO_PKG_IN_MODULE_INFO: MessageKey = MessageKey {
    code: "M4604",
    merapi: "package declarations are not allowed in `module-info.java`",
    javac: "package declarations not allowed in file module-info.java",
    ecj: "Syntax error on token \"module\", class expected",
    raw: "compiler.err.no.pkg.in.module-info.java",
};

pub const PACKAGE_IN_OTHER_MODULE: MessageKey = MessageKey {
    code: "M4605",
    merapi: "this package already exists in module `{0}`",
    javac: "package exists in another module: {0}",
    ecj: "The package {1} conflicts with a package accessible from another module: {0}",
    raw: "compiler.err.package.in.other.module: {0}",
};

pub const PACKAGE_CLASH_FROM_REQUIRES: MessageKey = MessageKey {
    code: "M3043",
    merapi: "module `{0}` reads package `{1}` from both `{2}` and `{3}`",
    javac: "module {0} reads package {1} from both {2} and {3}",
    ecj: "module `{0}` reads package `{1}` from both `{2}` and `{3}`",
    raw: "compiler.err.package.clash.from.requires: {0}, {1}, {2}, {3}",
};

pub const PACKAGE_CLASH_FROM_REQUIRES_IN_UNNAMED: MessageKey = MessageKey {
    code: "M3044",
    merapi: "the unnamed module reads package `{0}` from both `{1}` and `{2}`",
    javac: "the unnamed module reads package {0} from both {1} and {2}",
    ecj: "the unnamed module reads package `{0}` from both `{1}` and `{2}`",
    raw: "compiler.err.package.clash.from.requires.in.unnamed: {0}, {1}, {2}",
};

pub const ADD_MODS_ALL_MODULE_PATH_INVALID: MessageKey = MessageKey {
    code: "M3048",
    merapi: "--add-modules ALL-MODULE-PATH can only be used when compiling the unnamed module or when compiling in the context of an automatic module",
    javac: "--add-modules ALL-MODULE-PATH can only be used when compiling the unnamed module or when compiling in the context of an automatic module",
    ecj: "--add-modules ALL-MODULE-PATH can only be used when compiling the unnamed module or when compiling in the context of an automatic module",
    raw: "compiler.err.addmods.all.module.path.invalid",
};

pub const SERVICE_IMPLEMENTATION_IS_ABSTRACT: MessageKey = MessageKey {
    code: "M3017",
    merapi: "the service implementation `{0}` is abstract",
    javac: "the service implementation is an abstract class: {0}",
    ecj: "Invalid service implementation {0}, the type must be a public, top-level, non-abstract class",
    raw: "compiler.err.service.implementation.is.abstract: {0}",
};

pub const SERVICE_IMPLEMENTATION_NOT_SUBTYPE: MessageKey = MessageKey {
    code: "M3018",
    merapi: "the service implementation must be a subtype of the service, or have a public static no-args `provider` method returning it",
    javac: "the service implementation type must be a subtype of the service interface type, or have a public static no-args method named \"provider\" returning the service implementation",
    ecj: "Type mismatch: cannot convert from {0} to {1}",
    raw: "compiler.err.service.implementation.must.be.subtype.of.service.interface",
};

pub const SERVICE_IMPLEMENTATION_IS_INNER: MessageKey = MessageKey {
    code: "M3019",
    merapi: "the service implementation `{0}` is an inner class",
    javac: "the service implementation is an inner class: {0}",
    ecj: "Invalid service implementation {0}, the type must be a public, top-level, non-abstract class",
    raw: "compiler.err.service.implementation.is.inner: {0}",
};

pub const SERVICE_IMPLEMENTATION_NO_DEFAULT_CTOR: MessageKey = MessageKey {
    code: "M3020",
    merapi: "the service implementation `{0}` does not have a default constructor",
    javac: "the service implementation does not have a default constructor: {0}",
    ecj: "The service implementation {0} must define a public static provider method or a no-arg constructor",
    raw: "compiler.err.service.implementation.doesnt.have.a.no.args.constructor: {0}",
};

pub const SERVICE_IMPLEMENTATION_CTOR_NOT_PUBLIC: MessageKey = MessageKey {
    code: "M3021",
    merapi: "the no-args constructor of the service implementation `{0}` is not public",
    javac: "the no arguments constructor of the service implementation is not public: {0}",
    ecj: "The service implementation {0} must define a public static provider method or a no-arg constructor",
    raw: "compiler.err.service.implementation.no.args.constructor.not.public: {0}",
};

pub const SERVICE_IMPLEMENTATION_NOT_IN_MODULE: MessageKey = MessageKey {
    code: "M3022",
    merapi: "the service implementation must be defined in the same module as the `provides` directive",
    javac: "service implementation must be defined in the same module as the provides directive",
    ecj: "Service implementation {0} is not defined in the module with the provides directive",
    raw: "compiler.err.service.implementation.not.in.right.module: {0}",
};

pub const PACKAGE_EMPTY_OR_NOT_FOUND: MessageKey = MessageKey {
    code: "M3023",
    merapi: "package `{0}` is empty or does not exist",
    javac: "package is empty or does not exist: {0}",
    ecj: "The package {0} does not exist or is empty",
    raw: "compiler.err.package.empty.or.not.found: {0}",
};

pub const WARN_PACKAGE_EMPTY_OR_NOT_FOUND: MessageKey = MessageKey {
    code: "M3051",
    merapi: "package `{0}` is empty or does not exist",
    javac: "package is empty or does not exist: {0}",
    ecj: "The package {0} does not exist or is empty",
    raw: "compiler.warn.package.empty.or.not.found: {0}",
};

pub const CYCLIC_REQUIRES: MessageKey = MessageKey {
    code: "M3024",
    merapi: "cyclic dependence involving `{0}`",
    javac: "cyclic dependence involving {0}",
    ecj: "Cycle exists in module dependencies, Module {0} requires itself via {0}",
    raw: "compiler.err.cyclic.requires: {0}",
};

pub const MODULE_DECL_SB_IN_MODULE_INFO: MessageKey = MessageKey {
    code: "M3025",
    merapi: "module declarations must be in a file named `module-info.java`",
    javac: "module declarations should be in a file named module-info.java",
    ecj: "Module declarations must be in a file named module-info.java",
    raw: "compiler.err.module.decl.sb.in.module-info.java",
};

pub const FILE_SB_ON_SOURCE_OR_PATCH_PATH_FOR_MODULE: MessageKey = MessageKey {
    code: "M3033",
    merapi: "this file is not on the source path or on a patch path of its module",
    javac: "file should be on source path, or on patch path for module",
    ecj: "file should be on source path, or on patch path for module",
    raw: "compiler.err.file.sb.on.source.or.patch.path.for.module",
};

pub const FILE_PATCHED_AND_MSP: MessageKey = MessageKey {
    code: "M3034",
    merapi: "this file is patched into module `{0}` but is on the module source path of module `{1}`",
    javac: "file accessible from both --patch-module and --module-source-path, but belongs to a different module on each path: {0}, {1}",
    ecj: "file accessible from both --patch-module and --module-source-path, but belongs to a different module on each path: {0}, {1}",
    raw: "compiler.err.file.patched.and.msp: {0}, {1}",
};

pub const SUPER_FIELD_ASSIGN_IN_EARLY_CONTEXT: MessageKey = MessageKey {
    code: "M3035",
    merapi: "cannot assign field `{0}` of class `{1}` before the superclass constructor has been called",
    javac: "reference to {0} may only appear after an explicit constructor invocation",
    ecj: "Cannot assign field '{0}' from class '{1}' in an early construction context",
    raw: "compiler.err.cant.ref.before.ctor.called: {0}",
};

pub const ECJ_PREVIEW_NOT_ALLOWED: MessageKey = ecj_only(
    "M3353",
    "Preview features enabled at an invalid source release level {0}, preview can be enabled only at source level {1}",
);

pub const ECJ_INSTANCEOF_PARAMETERIZED: MessageKey = ecj_only(
    "M3354",
    "Cannot perform instanceof check against parameterized type {0}. Use the form {1} instead since further generic type information will be erased at runtime",
);
pub const ECJ_INSTANCEOF_TYPE_PARAMETER: MessageKey = ecj_only(
    "M3355",
    "Cannot perform instanceof check against type parameter {0}. Use its erasure {1} instead since further generic type information will be erased at runtime",
);

pub const ECJ_TYPE_PARAMETER_AS_SUPERTYPE: MessageKey = ecj_only(
    "M3356",
    "Cannot refer to the type parameter {0} as a supertype",
);

const fn ecj_only(code: &'static str, text: &'static str) -> MessageKey {
    MessageKey {
        code,
        merapi: text,
        javac: text,
        ecj: text,
        raw: "",
    }
}

pub const JAVA_FEATURE_NOT_SUPPORTED: MessageKey = MessageKey {
    code: "M3036",
    merapi: "{0} is not supported in -source {2} (use -source {1} or higher to enable {0})",
    javac: "{0} is not supported in -source {2}\n  (use -source {1} or higher to enable {0})",
    ecj: "The Java feature '{0}' is only available with source level {1} and above",
    raw: "compiler.err.feature.not.supported.in.source: {0}, {2}, {1}",
};

pub const RECEIVER_QUALIFIED_IN_METHOD: MessageKey = MessageKey {
    code: "M3037",
    merapi: "the receiver parameter of a method cannot have a qualifying name",
    javac: "the receiver parameter of a method cannot have a qualifying name",
    ecj: "The explicit 'this' parameter for a method cannot have a qualifying name",
    raw: "compiler.err.incorrect.receiver.name",
};

pub const ECJ_TYPE_NOT_VISIBLE: MessageKey = MessageKey {
    code: "M3038",
    merapi: "class `{0}` is not accessible here",
    javac: "{0} is not public in its enclosing class; cannot be accessed from outside package",
    ecj: "The type {0} is not visible",
    raw: "compiler.err.not.def.public.cant.access: {0}",
};

pub const ECJ_INDIRECT_CLASS_FILES: MessageKey = MessageKey {
    code: "M3092",
    merapi: "The type {0} cannot be resolved. It is indirectly referenced from required .class files",
    javac: "The type {0} cannot be resolved. It is indirectly referenced from required .class files",
    ecj: "The type {0} cannot be resolved. It is indirectly referenced from required .class files",
    raw: "",
};

pub const ECJ_INTERNAL_TYPE_NAME: MessageKey = MessageKey {
    code: "M3040",
    merapi: "nested type `{0}` cannot be referenced using its binary name",
    javac: "nested type {0} cannot be referenced using its binary name",
    ecj: "The nested type {0} cannot be referenced using its binary name",
    raw: "compiler.err.cant.resolve: {0}",
};

pub const CANNOT_GENERATE_CLASS_SYNTHETIC_CONFLICT: MessageKey = MessageKey {
    code: "M3039",
    merapi: "cannot generate class `{0}`: `{1}` conflicts with a compiler-synthesized symbol in `{0}`",
    javac: "error while generating class {0}\n  (the symbol {1} conflicts with a compiler-synthesized symbol in {0})",
    ecj: "error while generating class {0}\n  (the symbol {1} conflicts with a compiler-synthesized symbol in {0})",
    raw: "compiler.err.cannot.generate.class: {0}, (compiler.misc.synthetic.name.conflict: {1}, {0})",
};

pub const NOT_IN_MODULE_ON_MODULE_SOURCE_PATH: MessageKey = MessageKey {
    code: "M3026",
    merapi: "this file is not in a module on the module source path",
    javac: "not in a module on the module source path",
    ecj: "not in a module on the module source path",
    raw: "compiler.err.not.in.module.on.module.source.path",
};

pub const MODIFIER_NOT_ALLOWED_HERE_REQUIRES: MessageKey = MessageKey {
    code: "M3027",
    merapi: "modifier `{0}` is not allowed here",
    javac: "modifier {0} not allowed here",
    ecj: "Illegal modifier for the requires statement; only transitive and static are permitted",
    raw: "compiler.err.modifier.not.allowed.here: {0}",
};

pub const TOO_MANY_MODULES: MessageKey = MessageKey {
    code: "M3028",
    merapi: "too many module declarations found",
    javac: "too many module declarations found",
    ecj: "too many module declarations found",
    raw: "compiler.err.too.many.modules",
};

pub const TOO_MANY_PATCHED_MODULES: MessageKey = MessageKey {
    code: "M3050",
    merapi: "too many patched modules ({0}), use --module-source-path",
    javac: "too many patched modules ({0}), use --module-source-path",
    ecj: "too many patched modules ({0}), use --module-source-path",
    raw: "compiler.err.too.many.patched.modules: {0}",
};

pub const MODULE_NOT_FOUND_ON_MODULE_SOURCE_PATH: MessageKey = MessageKey {
    code: "M3029",
    merapi: "module not found on the module source path",
    javac: "module not found on module source path",
    ecj: "module not found on module source path",
    raw: "compiler.err.module.not.found.on.module.source.path",
};

pub const DUPLICATE_MODULE: MessageKey = MessageKey {
    code: "M3052",
    merapi: "duplicate module `{0}`",
    javac: "duplicate module: {0}",
    ecj: "duplicate module: {0}",
    raw: "compiler.err.duplicate.module: {0}",
};

pub const MODULE_NAME_MISMATCH: MessageKey = MessageKey {
    code: "M3030",
    merapi: "module name `{0}` does not match the expected name `{1}`",
    javac: "module name {0} does not match expected name {1}",
    ecj: "module name {0} does not match expected name {1}",
    raw: "compiler.err.module.name.mismatch: {0}, {1}",
};

pub const INCUBATING_MODULES: MessageKey = MessageKey {
    code: "M3031",
    merapi: "using incubating module(s): {0}",
    javac: "using incubating module(s): {0}",
    ecj: "using incubating module(s): {0}",
    raw: "compiler.warn.incubating.modules: {0}",
};

pub const CANT_ACCESS_BAD_SOURCE_FILE: MessageKey = MessageKey {
    code: "M3100",
    merapi: "cannot access `{0}`: bad source file `{1}`: {2}",
    javac: "cannot access {0}\n  bad source file: {1}\n    {2}\n    Please remove or make sure it appears in the correct subdirectory of the sourcepath.",
    ecj: "cannot access {0}\n  bad source file: {1}\n    {2}",
    raw: "compiler.err.cant.access: {3}, (compiler.misc.bad.source.file.header: {1:file}, {4})",
};

pub const CANT_ACCESS_BAD_CLASS_FILE: MessageKey = MessageKey {
    code: "M2664",
    merapi: "cannot access `{0}`: bad class file `{1}`: {2}",
    javac: "cannot access {0}\n  bad class file: {1}\n    {2}\n    Please remove or make sure it appears in the correct subdirectory of the classpath.",
    ecj: "cannot access {0}\n  bad class file: {1}\n    {2}",
    raw: "compiler.err.cant.access: {3}, (compiler.misc.bad.class.file.header: {1:file}, {4})",
};

pub const CANT_ACCESS_COMPLETION_FAILURE: MessageKey = MessageKey {
    code: "M3042",
    merapi: "cannot access {0}: {2}",
    javac: "cannot access {0}\n  {2}",
    ecj: "cannot access {0}\n  {2}",
    raw: "compiler.err.cant.access: {3}, {4}",
};

pub const CANT_ACCESS_MISSING_OUTER: MessageKey = MessageKey {
    code: "M3043",
    merapi: "cannot access {0}: {2}",
    javac: "cannot access {0}\n  {2}",
    ecj: "cannot access {0}\n  {2}",
    raw: "compiler.err.cant.access: {3}, {4}",
};

pub const STATIC_IMPORT_ONLY_CLASSES: MessageKey = MessageKey {
    code: "M2665",
    merapi: "static import only from classes and interfaces",
    javac: "static import only from classes and interfaces",
    ecj: "static import only from classes and interfaces",
    raw: "compiler.err.static.imp.only.classes.and.interfaces",
};

pub const ICLS_CANT_HAVE_STATIC_DECL: MessageKey = MessageKey {
    code: "M2686",
    merapi: "inner class `{0}` cannot declare static members other than constants",
    javac: "Illegal static declaration in inner class {0}\n  modifier 'static' is only allowed in constant variable declarations",
    ecj: "The member {0} cannot be declared static; static declarations are only permitted in static or top level types",
    raw: "compiler.err.icls.cant.have.static.decl: {0}",
};

pub const STATIC_DECLARATION_NOT_ALLOWED_IN_INNER_CLASSES: MessageKey = MessageKey {
    code: "M2687",
    merapi: "static declarations are not allowed in inner classes",
    javac: "static declarations not allowed in inner classes",
    ecj: "The member enum or record cannot be declared in an inner class",
    raw: "compiler.err.static.declaration.not.allowed.in.inner.classes",
};

pub const CANT_INHERIT_DIFF_ARG: MessageKey = MessageKey {
    code: "M2688",
    merapi: "{0} cannot be inherited with different arguments: <{1}> and <{2}>",
    javac: "{0} cannot be inherited with different arguments: <{1}> and <{2}>",
    ecj: "The interface {0} cannot be implemented more than once with different arguments: {0}<{1}> and {0}<{2}>",
    raw: "compiler.err.cant.inherit.diff.arg: {0}, {1}, {2}",
};

pub const INVALID_REPEATABLE_ANNOTATION_NOT_APPLICABLE_IN_CONTEXT: MessageKey = MessageKey {
    code: "M2689",
    merapi: "container `{0}` is not applicable in this type context",
    javac: "container {0} is not applicable in this type context",
    ecj: "The annotation @{0} cannot be repeated at this location since its container annotation type @{1} is disallowed at this location",
    raw: "compiler.err.invalid.repeatable.annotation.not.applicable.in.context: {0}",
};

pub const CONCRETE_INHERITANCE_CONFLICT: MessageKey = MessageKey {
    code: "M3041",
    merapi: "methods `{0}` from `{1}` and `{2}` from `{3}` are inherited with the same signature",
    javac: "methods {0} from {1} and {2} from {3} are inherited with the same signature",
    ecj: "Duplicate methods named {5} with the parameters ({6}) and ({7}) are inherited from the types {1} and {3}",
    raw: "compiler.err.concrete.inheritance.conflict: {0}, {1}, {2}, {3}, {4}",
};

pub const TYPES_INCOMPATIBLE: MessageKey = MessageKey {
    code: "M2690",
    merapi: "types `{0}` and `{1}` are incompatible: {2}",
    javac: "types {0} and {1} are incompatible;\n  {2}",
    ecj: "Duplicate methods named {2} are inherited from the types {0} and {1}",
    raw: "compiler.err.types.incompatible: {0}, {1}, {2:frag}",
};

pub const INCOMPATIBLE_DIFF_RET_SAME_TYPE: MessageKey = MessageKey {
    code: "M2691",
    merapi: "type `{0}` defines {1}({2}) more than once with unrelated return types",
    javac: "type {0} defines {1}({2}) more than once with unrelated return types",
    ecj: "The return types are incompatible for the inherited methods {1}({2})",
    raw: "compiler.err.incompatible.diff.ret.same.type: {0}, {1}, {2}",
};

pub const LOCAL_ENUM: MessageKey = MessageKey {
    code: "M2692",
    merapi: "enum classes must not be local",
    javac: "enum classes must not be local",
    ecj: "The member enum {0} can only be defined inside a top-level class or interface or in a static context",
    raw: "compiler.err.local.enum",
};

pub const VARARGS_AND_OLD_ARRAY_SYNTAX: MessageKey = MessageKey {
    code: "M2693",
    merapi: "legacy array notation not allowed on variable-arity parameter",
    javac: "legacy array notation not allowed on variable-arity parameter",
    ecj: "Extended dimensions are illegal for a variable argument",
    raw: "compiler.err.varargs.and.old.array.syntax",
};

pub const INCORRECT_RECEIVER_TYPE: MessageKey = MessageKey {
    code: "M2695",
    merapi: "the receiver type `{1}` does not match the enclosing class type `{0}`",
    javac: "the receiver type does not match the enclosing class type\n  required: {0}\n  found:    {1}",
    ecj: "The declared type of the explicit 'this' parameter is expected to be {0}",
    raw: "compiler.err.incorrect.receiver.type: {0}, {1}",
};

pub const INCORRECT_CONSTRUCTOR_RECEIVER_NAME: MessageKey = MessageKey {
    code: "M2711",
    merapi: "the receiver name `{1}` does not match the enclosing outer class type `{0}`",
    javac: "the receiver name does not match the enclosing outer class type\n  required: {0}\n  found:    {1}",
    ecj: "The explicit 'this' parameter is expected to be qualified with {0}",
    raw: "compiler.err.incorrect.constructor.receiver.name: {0}, {1}",
};

pub const INCORRECT_RECEIVER_NAME: MessageKey = MessageKey {
    code: "M2712",
    merapi: "the receiver name `{1}` does not match the enclosing class type `{0}`",
    javac: "the receiver name does not match the enclosing class type\n  required: {0}\n  found:    {1}",
    ecj: "The explicit 'this' parameter is expected to be qualified with {0}",
    raw: "compiler.err.incorrect.receiver.name: {0}, {1}",
};

pub const INCORRECT_CONSTRUCTOR_RECEIVER_TYPE: MessageKey = MessageKey {
    code: "M2696",
    merapi: "the receiver type `{1}` does not match the enclosing outer class type `{0}`",
    javac: "the receiver type does not match the enclosing outer class type\n  required: {0}\n  found:    {1}",
    ecj: "The declared type of the explicit 'this' parameter is expected to be {0}",
    raw: "compiler.err.incorrect.constructor.receiver.type: {0}, {1}",
};

pub const RECEIVER_PARAMETER_NOT_APPLICABLE_CONSTRUCTOR_TOPLEVEL_CLASS: MessageKey = MessageKey {
    code: "M2697",
    merapi: "a constructor of a top-level class cannot declare a receiver parameter",
    javac: "receiver parameter not applicable for constructor of top-level class",
    ecj: "Explicit 'this' parameter is allowed only in instance methods of non-anonymous classes and inner class constructors",
    raw: "compiler.err.receiver.parameter.not.applicable.constructor.toplevel.class",
};

pub const RECORD_PATTERNS_ANNOTATIONS_NOT_ALLOWED: MessageKey = MessageKey {
    code: "M2698",
    merapi: "annotations are not allowed on record patterns",
    javac: "annotations not allowed on record patterns",
    ecj: "Annotations are not allowed on record patterns",
    raw: "compiler.err.record.patterns.annotations.not.allowed",
};

pub const LIMIT_PARAMETERS: MessageKey = MessageKey {
    code: "M4152",
    merapi: "too many parameters (the limit is 255 words, `this` included)",
    javac: "too many parameters",
    ecj: "Too many parameters, parameter {0} is exceeding the limit of 255 words eligible for method parameters",
    raw: "compiler.err.limit.parameters",
};

pub const ECJ_LIMIT_SYNTHETIC_PARAMETERS: MessageKey = MessageKey {
    code: "M4153",
    merapi: "Too many synthetic parameters, emulated parameter {0} is exceeding the limit of 255 words eligible for method parameters",
    javac: "Too many synthetic parameters, emulated parameter {0} is exceeding the limit of 255 words eligible for method parameters",
    ecj: "Too many synthetic parameters, emulated parameter {0} is exceeding the limit of 255 words eligible for method parameters",
    raw: "",
};

pub const LIMIT_CODE: MessageKey = MessageKey {
    code: "M4154",
    merapi: "code too large (the limit is 65535 bytes)",
    javac: "code too large",
    ecj: "code too large",
    raw: "compiler.err.limit.code",
};

pub const LIMIT_LOCALS: MessageKey = MessageKey {
    code: "M4155",
    merapi: "too many local variables (the limit is 65535 words)",
    javac: "too many local variables",
    ecj: "too many local variables",
    raw: "compiler.err.limit.locals",
};

pub const LIMIT_STACK: MessageKey = MessageKey {
    code: "M4156",
    merapi: "code requires too much stack (the limit is 65535 words)",
    javac: "code requires too much stack",
    ecj: "code requires too much stack",
    raw: "compiler.err.limit.stack",
};

pub const LIMIT_POOL: MessageKey = MessageKey {
    code: "M4157",
    merapi: "too many constants (the limit is 65535)",
    javac: "too many constants",
    ecj: "too many constants",
    raw: "compiler.err.limit.pool",
};

pub const LIMIT_STRING: MessageKey = MessageKey {
    code: "M4158",
    merapi: "constant string too long (the limit is 65534 characters)",
    javac: "constant string too long",
    ecj: "constant string too long",
    raw: "compiler.err.limit.string",
};

pub const LIMIT_STRING_OVERFLOW: MessageKey = MessageKey {
    code: "M4159",
    merapi: "the string \"{0}...\" needs more than 65535 bytes in the constant pool",
    javac: "UTF8 representation for string \"{0}...\" is too long for the constant pool",
    ecj: "UTF8 representation for string \"{0}...\" is too long for the constant pool",
    raw: "compiler.err.limit.string.overflow: {0}",
};

pub const LIMIT_DIMENSIONS: MessageKey = MessageKey {
    code: "M2699",
    merapi: "array type has too many dimensions (the limit is 255)",
    javac: "array type has too many dimensions",
    ecj: "The array type has too many dimensions",
    raw: "compiler.err.limit.dimensions",
};

pub const ALREADY_DEFINED_SINGLE_IMPORT: MessageKey = MessageKey {
    code: "M2700",
    merapi: "a type with the same simple name is already imported: `{0}`",
    javac: "a type with the same simple name is already defined by the single-type-import of {0}",
    ecj: "The import {0} collides with another import statement",
    raw: "compiler.err.already.defined.single.import: {0}",
};

pub const ALREADY_DEFINED_STATIC_SINGLE_IMPORT: MessageKey = MessageKey {
    code: "M2701",
    merapi: "a type with the same simple name is already statically imported: `{0}`",
    javac: "a type with the same simple name is already defined by the static single-type-import of {0}",
    ecj: "The import {0} collides with another import statement",
    raw: "compiler.err.already.defined.static.single.import: {0}",
};

pub const ALREADY_DEFINED_THIS_UNIT: MessageKey = MessageKey {
    code: "M2702",
    merapi: "`{0}` is already defined in this compilation unit",
    javac: "{0} is already defined in this compilation unit",
    ecj: "The import {0} conflicts with a type defined in the same file",
    raw: "compiler.err.already.defined.this.unit: {0}",
};

pub const IMPORT_REQUIRES_CANONICAL: MessageKey = MessageKey {
    code: "M2703",
    merapi: "import requires the canonical name `{0}`",
    javac: "import requires canonical name for {0}",
    ecj: "The import {0} cannot be resolved",
    raw: "compiler.err.import.requires.canonical: {0}",
};

pub const PKG_CLASHES_WITH_CLASS_OF_SAME_NAME: MessageKey = MessageKey {
    code: "M2704",
    merapi: "package `{0}` clashes with a class of the same name",
    javac: "package {0} clashes with class of same name",
    ecj: "The package {0} collides with a type",
    raw: "compiler.err.pkg.clashes.with.class.of.same.name: {0}",
};

pub const IMPROPERLY_FORMED_TYPE_PARAM_MISSING: MessageKey = MessageKey {
    code: "M2705",
    merapi: "improperly formed type: the member type needs type arguments when its outer type has some",
    javac: "improperly formed type, some parameters are missing",
    ecj: "The member type {0} must be parameterized, since it is qualified with a parameterized type",
    raw: "compiler.err.improperly.formed.type.param.missing",
};

pub const IMPROPERLY_FORMED_TYPE_INNER_RAW_PARAM: MessageKey = MessageKey {
    code: "M2706",
    merapi: "improperly formed type: type arguments are given on a member of a raw type",
    javac: "improperly formed type, type arguments given on a raw type",
    ecj: "The member type {0} must be qualified with a parameterized type, since it is not static",
    raw: "compiler.err.improperly.formed.type.inner.raw.param",
};

pub const GENERIC_THROWABLE: MessageKey = MessageKey {
    code: "M2707",
    merapi: "a generic class may not extend `java.lang.Throwable`",
    javac: "a generic class may not extend java.lang.Throwable",
    ecj: "The generic class {0} may not subclass java.lang.Throwable",
    raw: "compiler.err.generic.throwable",
};

pub const ENCLOSING_CLASS_TYPE_NON_DENOTABLE: MessageKey = MessageKey {
    code: "M2708",
    merapi: "the enclosing class type `{0}` of an anonymous class is not denotable",
    javac: "enclosing class type: {0}\nis non-denotable, try casting to a denotable type",
    ecj: "The enclosing type {0} of the anonymous class is not denotable",
    raw: "compiler.err.enclosing.class.type.non.denotable: {0}",
};

pub const NON_STATIC_CLASS: MessageKey = MessageKey {
    code: "M2709",
    merapi: "inner class `{0}` of a generic class cannot be named from a static context",
    javac: "non-static class {0} cannot be referenced from a static context",
    ecj: "Cannot make a static reference to the non-static type {0}",
    raw: "compiler.err.non-static.cant.be.ref: kindname.class, {0}",
};

pub const ILLEGAL_DEFAULT_SUPER_CALL_OVERRIDDEN: MessageKey = MessageKey {
    code: "M2710",
    merapi: "bad type qualifier `{0}` in a default super call: method `{1}` is overridden in `{2}`",
    javac: "bad type qualifier {0} in default super call\n  method {1} is overridden in {2}",
    ecj: "Illegal reference to super method {1} from type {0}, cannot bypass the more specific override from type {2}",
    raw: "compiler.err.illegal.default.super.call: {0}, (compiler.misc.overridden.default: {1}, {2})",
};

pub const CLASH_WITH_PKG_OF_SAME_NAME: MessageKey = MessageKey {
    code: "M2681",
    merapi: "{0} `{1}` clashes with a package of the same name",
    javac: "{0} {1} clashes with package of same name",
    ecj: "The type {1} collides with a package",
    raw: "compiler.err.clash.with.pkg.of.same.name: {0:kind}, {1}",
};

pub const TYPE_FOUND_REQ_EXACT: MessageKey = MessageKey {
    code: "M2682",
    merapi: "unexpected type: class or interface without bounds required, found `{0}`",
    javac: "unexpected type\n  required: class or interface without bounds\n  found:    {0}",
    ecj: "Cannot instantiate the type {0}",
    raw: "compiler.err.type.found.req: {0}, (compiler.misc.type.req.exact)",
};

pub const CANNOT_CREATE_ARRAY_WITH_DIAMOND: MessageKey = MessageKey {
    code: "M2721",
    merapi: "cannot create an array with `<>`",
    javac: "cannot create array with '<>'",
    ecj: "Cannot create a generic array",
    raw: "compiler.err.cannot.create.array.with.diamond",
};

pub const CANNOT_CREATE_ARRAY_WITH_TYPE_ARGUMENTS: MessageKey = MessageKey {
    code: "M2683",
    merapi: "cannot create an array with type arguments",
    javac: "cannot create array with type arguments",
    ecj: "Syntax error on token \"<\", delete this token",
    raw: "compiler.err.cannot.create.array.with.type.arguments",
};

pub const INACCESSIBLE_VARARGS_TYPE: MessageKey = MessageKey {
    code: "M2684",
    merapi: "incompatible types: the varargs element type `{0}` is not accessible from class `{1}`",
    javac: "incompatible types: formal varargs element type {0} is not accessible from class {1}",
    ecj: "The method cannot be invoked: its varargs element type {0} is not visible",
    raw: "compiler.err.prob.found.req: (compiler.misc.inaccessible.varargs.type: {0}, kindname.class, {1})",
};

pub const ECJ_INTERFACE_MEMBER_TYPE_VISIBILITY: MessageKey = MessageKey {
    code: "M3114",
    merapi: "the interface member type `{0}` can only be public",
    javac: "illegal combination of modifiers: public and {1}",
    ecj: "The interface member type {0} can only be public",
    raw: "compiler.err.mod.not.allowed.here: {1}",
};

pub const ECJ_MEMBER_TYPE_VISIBILITY_COMBINATION: MessageKey = MessageKey {
    code: "M3115",
    merapi: "the member type `{0}` can only set one of public, protected or private",
    javac: "illegal combination of modifiers: {1} and {2}",
    ecj: "The member type {0} can only set one of public / protected / private",
    raw: "compiler.err.illegal.combination.of.modifiers: {1}, {2}",
};

pub const ECJ_ILLEGAL_MODIFIER_FOR_CLASS: MessageKey = MessageKey {
    code: "M3120",
    merapi: "Illegal modifier for the class {0}; only public, abstract & final are permitted",
    javac: "Illegal modifier for the class {0}; only public, abstract & final are permitted",
    ecj: "Illegal modifier for the class {0}; only public, abstract & final are permitted",
    raw: "",
};

pub const ECJ_ILLEGAL_MODIFIER_FOR_INTERFACE: MessageKey = MessageKey {
    code: "M3121",
    merapi: "Illegal modifier for the interface {0}; only public & abstract are permitted",
    javac: "Illegal modifier for the interface {0}; only public & abstract are permitted",
    ecj: "Illegal modifier for the interface {0}; only public & abstract are permitted",
    raw: "",
};

pub const ECJ_INTERFACE_IN_INNER_TYPE: MessageKey = MessageKey {
    code: "M3127",
    merapi: "The member interface {0} can only be defined inside a top-level class or interface or in a static context",
    javac: "The member interface {0} can only be defined inside a top-level class or interface or in a static context",
    ecj: "The member interface {0} can only be defined inside a top-level class or interface or in a static context",
    raw: "",
};

pub const ECJ_ANNOTATION_IN_INNER_TYPE: MessageKey = MessageKey {
    code: "M3128",
    merapi: "The member annotation {0} can only be defined inside a top-level class or interface or in a static context",
    javac: "The member annotation {0} can only be defined inside a top-level class or interface or in a static context",
    ecj: "The member annotation {0} can only be defined inside a top-level class or interface or in a static context",
    raw: "",
};

pub const ECJ_ILLEGAL_STATIC_MEMBER_TYPE: MessageKey = MessageKey {
    code: "M3126",
    merapi: "The member type {0} cannot be declared static; static types can only be declared in static or top level types",
    javac: "The member type {0} cannot be declared static; static types can only be declared in static or top level types",
    ecj: "The member type {0} cannot be declared static; static types can only be declared in static or top level types",
    raw: "",
};

pub const ECJ_ILLEGAL_MODIFIER_FOR_MEMBER_CLASS: MessageKey = MessageKey {
    code: "M3122",
    merapi: "Illegal modifier for the member class {0}; only public, protected, private, abstract, static & final are permitted",
    javac: "Illegal modifier for the member class {0}; only public, protected, private, abstract, static & final are permitted",
    ecj: "Illegal modifier for the member class {0}; only public, protected, private, abstract, static & final are permitted",
    raw: "",
};

pub const ECJ_ILLEGAL_MODIFIER_FOR_MEMBER_INTERFACE: MessageKey = MessageKey {
    code: "M3123",
    merapi: "Illegal modifier for the member interface {0}; only public, protected, private, abstract & static are permitted",
    javac: "Illegal modifier for the member interface {0}; only public, protected, private, abstract & static are permitted",
    ecj: "Illegal modifier for the member interface {0}; only public, protected, private, abstract & static are permitted",
    raw: "",
};

pub const ECJ_ILLEGAL_MODIFIER_FOR_ANNOTATION_TYPE: MessageKey = MessageKey {
    code: "M3124",
    merapi: "Illegal modifier for the annotation type {0}; only public & abstract are permitted",
    javac: "Illegal modifier for the annotation type {0}; only public & abstract are permitted",
    ecj: "Illegal modifier for the annotation type {0}; only public & abstract are permitted",
    raw: "",
};

pub const ECJ_ILLEGAL_MODIFIER_FOR_MEMBER_ANNOTATION_TYPE: MessageKey = MessageKey {
    code: "M3125",
    merapi: "Illegal modifier for the member annotation type {0}; only public, protected, private, abstract & static are permitted",
    javac: "Illegal modifier for the member annotation type {0}; only public, protected, private, abstract & static are permitted",
    ecj: "Illegal modifier for the member annotation type {0}; only public, protected, private, abstract & static are permitted",
    raw: "",
};

pub const ECJ_FINAL_ABSTRACT_CLASS: MessageKey = MessageKey {
    code: "M3119",
    merapi: "the class `{0}` can be either abstract or final, not both",
    javac: "illegal combination of modifiers: abstract and final",
    ecj: "The class {0} can be either abstract or final, not both",
    raw: "compiler.err.illegal.combination.of.modifiers: abstract, final",
};

pub const ECJ_VARARGS_ELEMENT_NOT_VISIBLE: MessageKey = MessageKey {
    code: "M3112",
    merapi: "`{0}({1})` of `{2}` cannot be applied: its varargs element type `{3}` is not accessible here",
    javac: "incompatible types: formal varargs element type {3} is not accessible",
    ecj: "The method {0}({1}) of type {2} is not applicable as the formal varargs element type {3} is not accessible here",
    raw: "compiler.err.prob.found.req: (compiler.misc.inaccessible.varargs.type: {3})",
};

pub const ECJ_VARARGS_ELEMENT_NOT_VISIBLE_CTOR: MessageKey = MessageKey {
    code: "M3113",
    merapi: "constructor `{0}({1})` of `{2}` cannot be applied: its varargs element type `{3}` is not accessible here",
    javac: "incompatible types: formal varargs element type {3} is not accessible",
    ecj: "The constructor {0}({1}) of type {2} is not applicable as the formal varargs element type {3} is not accessible here",
    raw: "compiler.err.prob.found.req: (compiler.misc.inaccessible.varargs.type: {3})",
};

pub const INTF_NOT_ALLOWED_HERE: MessageKey = MessageKey {
    code: "M2685",
    merapi: "an interface cannot be declared here",
    javac: "interface not allowed here",
    ecj: "The member interface can only be defined inside a top-level class or interface or in a static context",
    raw: "compiler.err.intf.not.allowed.here",
};

pub const DIAMOND_REDUNDANT_ARGS: MessageKey = MessageKey {
    code: "M2713",
    merapi: "redundant type arguments in new expression (use diamond operator instead)",
    javac: "Redundant type arguments in new expression (use diamond operator instead).",
    ecj: "Redundant type arguments in new expression (use diamond operator instead).",
    raw: "compiler.warn.diamond.redundant.args",
};

pub const POTENTIAL_LAMBDA_FOUND: MessageKey = MessageKey {
    code: "M2714",
    merapi: "this anonymous inner class creation can be turned into a lambda expression",
    javac: "This anonymous inner class creation can be turned into a lambda expression.",
    ecj: "This anonymous inner class creation can be turned into a lambda expression.",
    raw: "compiler.warn.potential.lambda.found",
};

pub const METHOD_REDUNDANT_TYPEARGS: MessageKey = MessageKey {
    code: "M2715",
    merapi: "redundant type arguments in method call",
    javac: "Redundant type arguments in method call.",
    ecj: "Redundant type arguments in method call.",
    raw: "compiler.warn.method.redundant.typeargs",
};

pub const LOCAL_REDUNDANT_TYPE: MessageKey = MessageKey {
    code: "M2716",
    merapi: "redundant type for local variable (replace explicit type with `var`)",
    javac: "Redundant type for local variable (replace explicit type with 'var').",
    ecj: "Redundant type for local variable (replace explicit type with 'var').",
    raw: "compiler.warn.local.redundant.type",
};

pub const VOID_VARIABLE_TYPE: MessageKey = MessageKey {
    code: "M2717",
    merapi: "`void` cannot be used as the type of variable `{0}`",
    javac: "'void' type not allowed here",
    ecj: "void is an invalid type for the variable {0}",
    raw: "compiler.err.void.not.allowed.here",
};

pub const VOID_ARRAY_TYPE: MessageKey = MessageKey {
    code: "M2718",
    merapi: "`void[]` cannot be used as a type",
    javac: "'void' type not allowed here",
    ecj: "void[] is an invalid type",
    raw: "compiler.err.void.not.allowed.here",
};

pub const MISSING_TYPE_IN_METHOD: MessageKey = MessageKey {
    code: "M3053",
    merapi: "The method {1}({2}) from the type {0} refers to the missing type {3}",
    javac: "The method {1}({2}) from the type {0} refers to the missing type {3}",
    ecj: "The method {1}({2}) from the type {0} refers to the missing type {3}",
    raw: "",
};

pub const MISSING_TYPE_IN_CONSTRUCTOR: MessageKey = MessageKey {
    code: "M3054",
    merapi: "The constructor {0}({1}) refers to the missing type {2}",
    javac: "The constructor {0}({1}) refers to the missing type {2}",
    ecj: "The constructor {0}({1}) refers to the missing type {2}",
    raw: "",
};

pub const ILLEGAL_TYPE_ANNOTATIONS_IN_STATIC_MEMBER_ACCESS: MessageKey = MessageKey {
    code: "M3056",
    merapi: "Type annotations are not allowed on type names used to access static members",
    javac: "Type annotations are not allowed on type names used to access static members",
    ecj: "Type annotations are not allowed on type names used to access static members",
    raw: "",
};

pub const MISSING_TYPE_IN_LAMBDA: MessageKey = MessageKey {
    code: "M3055",
    merapi: "This lambda expression refers to the missing type {0}",
    javac: "This lambda expression refers to the missing type {0}",
    ecj: "This lambda expression refers to the missing type {0}",
    raw: "",
};

pub const SUPER_TYPE_USING_WILDCARD: MessageKey = MessageKey {
    code: "M3060",
    merapi: "The type {1} cannot extend or implement {0}; a supertype may not specify any wildcard",
    javac: "a supertype may not specify a wildcard type",
    ecj: "The type {1} cannot extend or implement {0}. A supertype may not specify any wildcard",
    raw: "",
};

pub const ANONYMOUS_CLASS_CANNOT_SUBCLASS_FINAL_TYPE: MessageKey = MessageKey {
    code: "M3061",
    merapi: "An anonymous class cannot subclass the final class {0}",
    javac: "cannot inherit from final {0}",
    ecj: "An anonymous class cannot subclass the final class {0}",
    raw: "",
};

pub const INDIRECTLY_REFERENCED_MISSING_TYPE: MessageKey = MessageKey {
    code: "M3062",
    merapi: "The type {0} cannot be resolved. It is indirectly referenced from required type {1}",
    javac: "The type {0} cannot be resolved. It is indirectly referenced from required type {1}",
    ecj: "The type {0} cannot be resolved. It is indirectly referenced from required type {1}",
    raw: "",
};

pub const MISSING_TYPE_FOR_INFERENCE: MessageKey = MessageKey {
    code: "M3063",
    merapi: "Inference for this invocation of method {1}({2}) from the type {0} refers to the missing type {3}",
    javac: "Inference for this invocation of method {1}({2}) from the type {0} refers to the missing type {3}",
    ecj: "Inference for this invocation of method {1}({2}) from the type {0} refers to the missing type {3}",
    raw: "",
};

pub const LAMBDA_PARAMETER_TYPE_MISMATCHED: MessageKey = MessageKey {
    code: "M3064",
    merapi: "Lambda expression's parameter {0} is expected to be of type {1}",
    javac: "Lambda expression's parameter {0} is expected to be of type {1}",
    ecj: "Lambda expression's parameter {0} is expected to be of type {1}",
    raw: "",
};

pub const INCOMPATIBLE_LAMBDA_PARAMETER_TYPE: MessageKey = MessageKey {
    code: "M3065",
    merapi: "Incompatible type specified for lambda expression's parameter {0}",
    javac: "Incompatible type specified for lambda expression's parameter {0}",
    ecj: "Incompatible type specified for lambda expression's parameter {0}",
    raw: "",
};

pub const BOUND_MISMATCH_METHOD: MessageKey = MessageKey {
    code: "M3057",
    merapi: "Bound mismatch: The generic method {0}({1}) of type {2} is not applicable for the arguments ({3}). The inferred type {4} is not a valid substitute for the bounded parameter <{5} extends {6}>",
    javac: "Bound mismatch: The generic method {0}({1}) of type {2} is not applicable for the arguments ({3}). The inferred type {4} is not a valid substitute for the bounded parameter <{5} extends {6}>",
    ecj: "Bound mismatch: The generic method {0}({1}) of type {2} is not applicable for the arguments ({3}). The inferred type {4} is not a valid substitute for the bounded parameter <{5} extends {6}>",
    raw: "",
};

pub const BOUND_MISMATCH_CONSTRUCTOR: MessageKey = MessageKey {
    code: "M3058",
    merapi: "Bound mismatch: The generic constructor {0}({1}) of type {2} is not applicable for the arguments ({3}). The inferred type {4} is not a valid substitute for the bounded parameter <{5} extends {6}>",
    javac: "Bound mismatch: The generic constructor {0}({1}) of type {2} is not applicable for the arguments ({3}). The inferred type {4} is not a valid substitute for the bounded parameter <{5} extends {6}>",
    ecj: "Bound mismatch: The generic constructor {0}({1}) of type {2} is not applicable for the arguments ({3}). The inferred type {4} is not a valid substitute for the bounded parameter <{5} extends {6}>",
    raw: "",
};

pub const BOUND_CANNOT_BE_ARRAY: MessageKey = MessageKey {
    code: "M3059",
    merapi: "The array type {0} cannot be used as a type parameter bound",
    javac: "The array type {0} cannot be used as a type parameter bound",
    ecj: "The array type {0} cannot be used as a type parameter bound",
    raw: "",
};

pub const ILLEGAL_ACCESS_FROM_TYPE_VARIABLE: MessageKey = MessageKey {
    code: "M3066",
    merapi: "illegal qualified access from the type parameter {0}",
    javac: "cannot select from a type variable",
    ecj: "Illegal qualified access from the type parameter {0}",
    raw: "",
};

pub const ABSTRACT_METHODS_IN_CONCRETE_CLASS: MessageKey = MessageKey {
    code: "M3076",
    merapi: "The type {0} must be an abstract class to define abstract methods",
    javac: "The type {0} must be an abstract class to define abstract methods",
    ecj: "The type {0} must be an abstract class to define abstract methods",
    raw: "",
};

pub const ABSTRACT_METHOD_IN_ABSTRACT_CLASS: MessageKey = MessageKey {
    code: "M3077",
    merapi: "The abstract method {1} in type {0} can only be defined by an abstract class",
    javac: "The abstract method {1} in type {0} can only be defined by an abstract class",
    ecj: "The abstract method {1} in type {0} can only be defined by an abstract class",
    raw: "",
};

pub const ILLEGAL_ABSTRACT_MODIFIER_COMBINATION_FOR_METHOD: MessageKey = MessageKey {
    code: "M3078",
    merapi: "The abstract method {1} in type {0} can only set a visibility modifier, one of public or protected",
    javac: "The abstract method {1} in type {0} can only set a visibility modifier, one of public or protected",
    ecj: "The abstract method {1} in type {0} can only set a visibility modifier, one of public or protected",
    raw: "",
};

pub const ILLEGAL_MODIFIER_FOR_METHOD: MessageKey = MessageKey {
    code: "M3079",
    merapi: "Illegal modifier for the method {0}; only public, protected, private, abstract, static, final, synchronized, native & strictfp are permitted",
    javac: "Illegal modifier for the method {0}; only public, protected, private, abstract, static, final, synchronized, native & strictfp are permitted",
    ecj: "Illegal modifier for the method {0}; only public, protected, private, abstract, static, final, synchronized, native & strictfp are permitted",
    raw: "",
};

pub const ILLEGAL_MODIFIER_FOR_CONSTRUCTOR: MessageKey = MessageKey {
    code: "M3080",
    merapi: "Illegal modifier for the constructor in type {0}; only public, protected & private are permitted",
    javac: "Illegal modifier for the constructor in type {0}; only public, protected & private are permitted",
    ecj: "Illegal modifier for the constructor in type {0}; only public, protected & private are permitted",
    raw: "",
};

pub const ILLEGAL_MODIFIER_FOR_ENUM_CONSTRUCTOR: MessageKey = MessageKey {
    code: "M3081",
    merapi: "Illegal modifier for the enum constructor; only private is permitted.",
    javac: "Illegal modifier for the enum constructor; only private is permitted.",
    ecj: "Illegal modifier for the enum constructor; only private is permitted.",
    raw: "",
};

pub const ILLEGAL_VISIBILITY_MODIFIER_COMBINATION_FOR_METHOD: MessageKey = MessageKey {
    code: "M3082",
    merapi: "The method {1} in type {0} can only set one of public / protected / private",
    javac: "The method {1} in type {0} can only set one of public / protected / private",
    ecj: "The method {1} in type {0} can only set one of public / protected / private",
    raw: "",
};

pub const ENUM_CONSTANT_CANNOT_DEFINE_ABSTRACT_METHOD: MessageKey = MessageKey {
    code: "M3083",
    merapi: "The enum constant {0} cannot define abstract methods",
    javac: "The enum constant {0} cannot define abstract methods",
    ecj: "The enum constant {0} cannot define abstract methods",
    raw: "",
};

pub const ABSTRACT_METHOD_IN_ENUM: MessageKey = MessageKey {
    code: "M3084",
    merapi: "The method {1} cannot be abstract in the enum constant {0}",
    javac: "The method {1} cannot be abstract in the enum constant {0}",
    ecj: "The method {1} cannot be abstract in the enum constant {0}",
    raw: "",
};

pub const ENUM_ABSTRACT_METHOD_MUST_BE_IMPLEMENTED: MessageKey = MessageKey {
    code: "M3085",
    merapi: "The enum {2} can only define the abstract method {0}({1}) if it also defines enum constants with corresponding implementations",
    javac: "The enum {2} can only define the abstract method {0}({1}) if it also defines enum constants with corresponding implementations",
    ecj: "The enum {2} can only define the abstract method {0}({1}) if it also defines enum constants with corresponding implementations",
    raw: "",
};

pub const ILLEGAL_STRICTFP_FOR_ABSTRACT_INTERFACE_METHOD: MessageKey = MessageKey {
    code: "M3086",
    merapi: "strictfp is not permitted for abstract interface method {0}",
    javac: "strictfp is not permitted for abstract interface method {0}",
    ecj: "strictfp is not permitted for abstract interface method {0}",
    raw: "",
};

pub const ILLEGAL_MODIFIER_COMBINATION_FOR_INTERFACE_METHOD: MessageKey = MessageKey {
    code: "M3087",
    merapi: "Illegal combination of modifiers for the interface method {0}; only one of abstract, default, or static permitted",
    javac: "Illegal combination of modifiers for the interface method {0}; only one of abstract, default, or static permitted",
    ecj: "Illegal combination of modifiers for the interface method {0}; only one of abstract, default, or static permitted",
    raw: "",
};

pub const ILLEGAL_MODIFIER_COMBINATION_FOR_PRIVATE_INTERFACE_METHOD: MessageKey = MessageKey {
    code: "M3088",
    merapi: "Illegal combination of modifiers for the private interface method {0}; additionally only one of static and strictfp is permitted",
    javac: "Illegal combination of modifiers for the private interface method {0}; additionally only one of static and strictfp is permitted",
    ecj: "Illegal combination of modifiers for the private interface method {0}; additionally only one of static and strictfp is permitted",
    raw: "",
};

pub const ILLEGAL_RECORD_COMPONENT_NAME: MessageKey = MessageKey {
    code: "M3118",
    merapi: "illegal record component name `{0}`",
    javac: "illegal record component name {0}",
    ecj: "Illegal component name {0} in record {1};",
    raw: "compiler.err.illegal.record.component.name: {0}",
};

pub const ECJ_SAFE_VARARGS_RECORD_COMPONENT: MessageKey = MessageKey {
    code: "M3117",
    merapi: "@SafeVarargs cannot be applied to record component `{0}` without an explicit accessor method",
    javac: "@SafeVarargs annotation cannot be applied to record component without explicit accessor method {0}",
    ecj: "@SafeVarargs annotation cannot be applied to record component without explicit accessor method {0}",
    raw: "",
};

pub const ILLEGAL_MODIFIER_FOR_INTERFACE_METHOD_18: MessageKey = MessageKey {
    code: "M3116",
    merapi: "Illegal modifier for the interface method {0}; only public, abstract, default, static and strictfp are permitted",
    javac: "Illegal modifier for the interface method {0}; only public, abstract, default, static and strictfp are permitted",
    ecj: "Illegal modifier for the interface method {0}; only public, abstract, default, static and strictfp are permitted",
    raw: "",
};

pub const ILLEGAL_MODIFIER_FOR_INTERFACE_METHOD: MessageKey = MessageKey {
    code: "M3089",
    merapi: "Illegal modifier for the interface method {0}; only public, private, abstract, default, static and strictfp are permitted",
    javac: "Illegal modifier for the interface method {0}; only public, private, abstract, default, static and strictfp are permitted",
    ecj: "Illegal modifier for the interface method {0}; only public, private, abstract, default, static and strictfp are permitted",
    raw: "",
};

pub const NATIVE_METHODS_CANNOT_BE_STRICTFP: MessageKey = MessageKey {
    code: "M3090",
    merapi: "The native method {1} cannot also be declared strictfp",
    javac: "The native method {1} cannot also be declared strictfp",
    ecj: "The native method {1} cannot also be declared strictfp",
    raw: "",
};

pub const AMBIGUOUS_TYPE: MessageKey = MessageKey {
    code: "M3091",
    merapi: "type `{0}` is ambiguous",
    javac: "reference to {0} is ambiguous",
    ecj: "The type {0} is ambiguous",
    raw: "",
};

pub const ECJ_THIS_SUPER_IN_CTOR_CALL: MessageKey = MessageKey {
    code: "M3093",
    merapi: "cannot reference `this` or `super` while explicitly invoking a constructor",
    javac: "cannot reference this before supertype constructor has been called",
    ecj: "Cannot refer to 'this' nor 'super' while explicitly invoking a constructor",
    raw: "compiler.err.cant.ref.before.ctor.called: this",
};

pub const ECJ_INSTANCE_METHOD_IN_CTOR_CALL: MessageKey = MessageKey {
    code: "M3094",
    merapi: "cannot reference an instance method while explicitly invoking a constructor",
    javac: "cannot reference an instance method before supertype constructor has been called",
    ecj: "Cannot refer to an instance method while explicitly invoking a constructor",
    raw: "compiler.err.cant.ref.before.ctor.called",
};

pub const ECJ_EARLY_CONSTRUCTION_EXPR: MessageKey = MessageKey {
    code: "M3095",
    merapi: "`{0}` cannot be used in an early construction context",
    javac: "cannot reference {0} before supertype constructor has been called",
    ecj: "Cannot use '{0}' in an early construction context",
    raw: "compiler.err.cant.ref.before.ctor.called: {0}",
};

pub const ECJ_EARLY_FIELD_READ: MessageKey = MessageKey {
    code: "M3142",
    merapi: "cannot read field `{0}` in an early construction context",
    javac: "cannot read field {0} before supertype constructor has been called",
    ecj: "Cannot read field {0} in an early construction context",
    raw: "compiler.err.cant.ref.before.ctor.called: {0}",
};

pub const ECJ_METHOD_NOT_VISIBLE: MessageKey = MessageKey {
    code: "M3096",
    merapi: "method `{1}({2})` of `{0}` is not visible",
    javac: "{1}({2}) is not visible in {0}",
    ecj: "The method {1}({2}) from the type {0} is not visible",
    raw: "compiler.err.report.access: {1}({2}), private, {0}",
};

pub const ECJ_FIELD_NOT_VISIBLE: MessageKey = MessageKey {
    code: "M3097",
    merapi: "field `{0}.{1}` is not visible",
    javac: "{1} is not visible in {0}",
    ecj: "The field {0}.{1} is not visible",
    raw: "compiler.err.report.access: {1}, private, {0}",
};

pub const ECJ_CONSTRUCTOR_NOT_VISIBLE: MessageKey = MessageKey {
    code: "M3098",
    merapi: "constructor `{0}({1})` is not visible",
    javac: "{0}({1}) is not visible",
    ecj: "The constructor {0}({1}) is not visible",
    raw: "compiler.err.report.access: {0}({1}), private, {0}",
};

pub const ECJ_AMBIGUOUS_CONSTRUCTOR: MessageKey = MessageKey {
    code: "M3099",
    merapi: "call to constructor `{0}({1})` is ambiguous",
    javac: "reference to {0} is ambiguous",
    ecj: "The constructor {0}({1}) is ambiguous",
    raw: "compiler.err.ref.ambiguous: {0}",
};

pub const ECJ_TYPE_ARGUMENTS_NOT_ALLOWED_HERE: MessageKey = MessageKey {
    code: "M3140",
    merapi: "type arguments are not allowed here",
    javac: "Type arguments are not allowed here",
    ecj: "Type arguments are not allowed here",
    raw: "",
};

pub const ECJ_DESCRIPTOR_NOT_VISIBLE: MessageKey = MessageKey {
    code: "M3141",
    merapi: "the type `{0}` from the descriptor computed for the target context is not visible here",
    javac: "The type {0} from the descriptor computed for the target context is not visible here.  ",
    ecj: "The type {0} from the descriptor computed for the target context is not visible here.  ",
    raw: "",
};

pub const ECJ_CANONICAL_CONSTRUCTOR_VISIBILITY_REDUCED: MessageKey = MessageKey {
    code: "M3100",
    merapi: "the canonical constructor `{0}` is less visible than its record",
    javac: "invalid canonical constructor in record {0}\n  (attempting to assign stronger access privileges)",
    ecj: "Cannot reduce the visibility of a canonical constructor {0} from that of the record",
    raw: "compiler.err.invalid.canonical.constructor.in.record: {0}",
};

pub const ECJ_CANONICAL_CONSTRUCTOR_CALL: MessageKey = MessageKey {
    code: "M3101",
    merapi: "a canonical constructor cannot call another constructor",
    javac: "invalid canonical constructor in record\n  (canonical constructor must not contain explicit constructor invocation)",
    ecj: "The body of a canonical constructor must not contain an explicit constructor call",
    raw: "compiler.err.invalid.canonical.constructor.in.record",
};

pub const ECJ_COMPACT_CONSTRUCTOR_CALL: MessageKey = MessageKey {
    code: "M3102",
    merapi: "a compact constructor cannot call another constructor",
    javac: "invalid compact constructor in record\n  (canonical constructor must not contain explicit constructor invocation)",
    ecj: "The body of a compact constructor must not contain an explicit constructor call",
    raw: "compiler.err.invalid.canonical.constructor.in.record",
};

pub const ECJ_COMPACT_FINAL_FIELD_ASSIGNMENT: MessageKey = MessageKey {
    code: "M3103",
    merapi: "a compact constructor cannot assign the final field `{0}`",
    javac: "cannot assign a value to final variable {0}",
    ecj: "Illegal explicit assignment of a final field {0} in compact constructor",
    raw: "compiler.err.cant.assign.val.to.var: final, {0}",
};

pub const ECJ_CANONICAL_CONSTRUCTOR_ERASURE: MessageKey = MessageKey {
    code: "M3104",
    merapi: "parameter type `{0}` of the canonical constructor does not match its record component",
    javac: "invalid canonical constructor in record\n  (type and arity must match that of the corresponding record component)",
    ecj: "Type or arity incompatibility in argument {0} of canonical constructor in record class",
    raw: "compiler.err.invalid.canonical.constructor.in.record",
};

pub const ECJ_CANNOT_EXTEND_RECORD: MessageKey = MessageKey {
    code: "M4204",
    merapi: "The record {0} cannot be the superclass of {1}; a record is final and cannot be extended",
    javac: "The record {0} cannot be the superclass of {1}; a record is final and cannot be extended",
    ecj: "The record {0} cannot be the superclass of {1}; a record is final and cannot be extended",
    raw: "",
};

pub const ECJ_CANONICAL_CONSTRUCTOR_GENERIC: MessageKey = MessageKey {
    code: "M4200",
    merapi: "Canonical constructor {0} of a record declaration should not be generic",
    javac: "Canonical constructor {0} of a record declaration should not be generic",
    ecj: "Canonical constructor {0} of a record declaration should not be generic",
    raw: "",
};

pub const ECJ_NATIVE_METHOD_IN_RECORD: MessageKey = MessageKey {
    code: "M4201",
    merapi: "Illegal modifier native for method {0}; native methods are not allowed in record",
    javac: "Illegal modifier native for method {0}; native methods are not allowed in record",
    ecj: "Illegal modifier native for method {0}; native methods are not allowed in record",
    raw: "",
};

pub const DUPLICATE_RECORD_COMPONENT: MessageKey = MessageKey {
    code: "M4202",
    merapi: "record component {0} is already defined in record {1}",
    javac: "record component {0} is already defined in record {1}",
    ecj: "Duplicate component {0} in record",
    raw: "compiler.err.already.defined: kindname.record.component, {0}, kindname.record, {1}",
};

pub const ECJ_CANONICAL_CONSTRUCTOR_THROWS: MessageKey = MessageKey {
    code: "M3105",
    merapi: "the canonical constructor of `{0}` cannot declare a throws clause",
    javac: "invalid canonical constructor in record {0}\n  (throws clause not allowed for canonical constructor)",
    ecj: "Throws clause not allowed for canonical constructor {0}",
    raw: "compiler.err.invalid.canonical.constructor.in.record",
};

pub const ECJ_COMPACT_CONSTRUCTOR_RETURN: MessageKey = MessageKey {
    code: "M3106",
    merapi: "a compact constructor cannot contain a return statement",
    javac: "invalid compact constructor in record\n  (compact constructor must not have return statements)",
    ecj: "The body of a compact constructor must not contain a return statement",
    raw: "compiler.err.invalid.canonical.constructor.in.record",
};

pub const ECJ_ACCESSOR_RETURN_TYPE: MessageKey = MessageKey {
    code: "M3107",
    merapi: "the accessor return type must be `{0}`",
    javac: "invalid accessor method in record\n  (return type of accessor method must match the type of record component)",
    ecj: "Illegal return type of accessor; should be the same as the declared type {0} of the record component",
    raw: "compiler.err.invalid.accessor.method.in.record",
};

pub const ECJ_ACCESSOR_GENERIC: MessageKey = MessageKey {
    code: "M3108",
    merapi: "an accessor method cannot be generic",
    javac: "invalid accessor method in record\n  (accessor method must not be generic)",
    ecj: "The accessor method must not be generic",
    raw: "compiler.err.invalid.accessor.method.in.record",
};

pub const ECJ_ACCESSOR_NOT_PUBLIC: MessageKey = MessageKey {
    code: "M3109",
    merapi: "an accessor method must be public",
    javac: "invalid accessor method in record\n  (accessor method must be public)",
    ecj: "The accessor method must be declared public",
    raw: "compiler.err.invalid.accessor.method.in.record",
};

pub const ECJ_ACCESSOR_STATIC: MessageKey = MessageKey {
    code: "M3110",
    merapi: "an accessor method cannot be static",
    javac: "invalid accessor method in record\n  (accessor method must not be static)",
    ecj: "The accessor method must not be static",
    raw: "compiler.err.invalid.accessor.method.in.record",
};

pub const ECJ_ACCESSOR_THROWS: MessageKey = MessageKey {
    code: "M3111",
    merapi: "an accessor method cannot declare a throws clause",
    javac: "invalid accessor method in record\n  (throws clause not allowed for accessor method)",
    ecj: "Throws clause not allowed for explicitly declared accessor method",
    raw: "compiler.err.invalid.accessor.method.in.record",
};

pub const VERBOSE_L2M_DEDUPLICATE: MessageKey = MessageKey {
    code: "M4770",
    merapi: "deduplicating lambda implementation method {0}",
    javac: "deduplicating lambda implementation method {0}",
    ecj: "deduplicating lambda implementation method {0}",
    raw: "compiler.note.verbose.l2m.deduplicate: {0}",
};

pub const LAMBDA_DESERIALIZATION_STAT: MessageKey = MessageKey {
    code: "M4771",
    merapi: "Generating lambda deserialization\n  functionalInterfaceClass: {0}\n  functionalInterfaceMethodName: {1}\n  functionalInterfaceMethodSignature:{2}\n  implMethodKind: {3}\n  implClass: {4}\n  implMethodName: {5}\n  implMethodSignature: {6}\n  instantiatedMethodType: {7}",
    javac: "Generating lambda deserialization\n  functionalInterfaceClass: {0}\n  functionalInterfaceMethodName: {1}\n  functionalInterfaceMethodSignature:{2}\n  implMethodKind: {3}\n  implClass: {4}\n  implMethodName: {5}\n  implMethodSignature: {6}\n  instantiatedMethodType: {7}",
    ecj: "Generating lambda deserialization\n  functionalInterfaceClass: {0}\n  functionalInterfaceMethodName: {1}\n  functionalInterfaceMethodSignature:{2}\n  implMethodKind: {3}\n  implClass: {4}\n  implMethodName: {5}\n  implMethodSignature: {6}\n  instantiatedMethodType: {7}",
    raw: "compiler.note.lambda.deserialization.stat: {0}, {1}, {2}, {3}, {4}, {5}, {6}, {7}",
};
