use merapi_diag::MessageKey;

pub const ILLEGAL_CHAR: MessageKey = MessageKey {
    code: "M1001",
    merapi: "illegal character `{0}`",
    javac: "illegal character: '{0}'",
    ecj: "Syntax error on token \"Invalid Character\", delete this token",
    raw: "compiler.err.illegal.char: {0}",
};

pub const UNCLOSED_STR_LIT: MessageKey = MessageKey {
    code: "M1002",
    merapi: "unterminated string literal",
    javac: "unclosed string literal",
    ecj: "String literal is not properly closed by a double-quote",
    raw: "compiler.err.unclosed.str.lit",
};

pub const UNCLOSED_CHAR_LIT: MessageKey = MessageKey {
    code: "M1003",
    merapi: "unterminated character literal",
    javac: "unclosed character literal",
    ecj: "Invalid character constant",
    raw: "compiler.err.unclosed.char.lit",
};

pub const EMPTY_CHAR_LIT: MessageKey = MessageKey {
    code: "M1004",
    merapi: "empty character literal",
    javac: "empty character literal",
    ecj: "Invalid character constant",
    raw: "compiler.err.empty.char.lit",
};

pub const ILLEGAL_LINE_END_IN_CHAR_LIT: MessageKey = MessageKey {
    code: "M1005",
    merapi: "line terminator in character literal",
    javac: "illegal line end in character literal",
    ecj: "Invalid character constant",
    raw: "compiler.err.illegal.line.end.in.char.lit",
};

pub const CHAR_LITERAL_MULTIPLE_SURROGATES: MessageKey = MessageKey {
    code: "M1006",
    merapi: "character literal contains more than one UTF-16 code unit",
    javac: "character literal contains more than one UTF-16 code unit",
    ecj: "Invalid character constant",
    raw: "compiler.err.illegal.char.literal.multiple.surrogates",
};

pub const UNCLOSED_COMMENT: MessageKey = MessageKey {
    code: "M1007",
    merapi: "unterminated block comment",
    javac: "unclosed comment",
    ecj: "Unexpected end of comment",
    raw: "compiler.err.unclosed.comment",
};

pub const UNCLOSED_TEXT_BLOCK: MessageKey = MessageKey {
    code: "M1008",
    merapi: "unterminated text block",
    javac: "unclosed text block",
    ecj: "Text block is not properly closed with the delimiter",
    raw: "compiler.err.unclosed.text.block",
};

pub const ILLEGAL_TEXT_BLOCK_OPEN: MessageKey = MessageKey {
    code: "M1009",
    merapi: "text block opening delimiter must be followed by a line terminator",
    javac: "illegal text block open delimiter sequence, missing line terminator",
    ecj: "Syntax error on token \"\"\"\"\", delete this token",
    raw: "compiler.err.illegal.text.block.open",
};

pub const ILLEGAL_ESC_CHAR: MessageKey = MessageKey {
    code: "M1010",
    merapi: "unknown escape sequence",
    javac: "illegal escape character",
    ecj: "Invalid escape sequence (valid ones are  \\b  \\t  \\n  \\f  \\r  \\\"  \\'  \\\\ )",
    raw: "compiler.err.illegal.esc.char",
};

pub const ILLEGAL_UNICODE_ESC: MessageKey = MessageKey {
    code: "M1011",
    merapi: "invalid unicode escape",
    javac: "illegal unicode escape",
    ecj: "Invalid unicode",
    raw: "compiler.err.illegal.unicode.esc",
};

pub const MALFORMED_FP_LIT: MessageKey = MessageKey {
    code: "M1012",
    merapi: "malformed floating-point literal",
    javac: "malformed floating-point literal",
    ecj: "Invalid float literal number",
    raw: "compiler.err.malformed.fp.lit",
};

pub const INVALID_HEX_NUMBER: MessageKey = MessageKey {
    code: "M1013",
    merapi: "hexadecimal literal has no digits",
    javac: "hexadecimal numbers must contain at least one hexadecimal digit",
    ecj: "Invalid hex literal number",
    raw: "compiler.err.invalid.hex.number",
};

pub const INVALID_BINARY_NUMBER: MessageKey = MessageKey {
    code: "M1014",
    merapi: "binary literal has no digits",
    javac: "binary numbers must contain at least one binary digit",
    ecj: "Invalid binary literal number (only '0' and '1' are expected)",
    raw: "compiler.err.invalid.binary.number",
};

pub const ILLEGAL_UNDERSCORE: MessageKey = MessageKey {
    code: "M1015",
    merapi: "underscores must be placed between digits",
    javac: "illegal underscore",
    ecj: "Underscores have to be located within digits",
    raw: "compiler.err.illegal.underscore",
};

pub const ILLEGAL_NONASCII_DIGIT: MessageKey = MessageKey {
    code: "M1016",
    merapi: "non-ASCII digit in numeric literal",
    javac: "illegal non-ASCII digit",
    ecj: "Invalid digit (valid ones are 0..9)",
    raw: "compiler.err.illegal.nonascii.digit",
};

pub const ILLEGAL_DOT: MessageKey = MessageKey {
    code: "M1017",
    merapi: "unexpected `..`",
    javac: "illegal '.'",
    ecj: "Syntax error on token \".\", delete this token",
    raw: "compiler.err.illegal.dot",
};

pub const INT_NUMBER_TOO_LARGE: MessageKey = MessageKey {
    code: "M1018",
    merapi: "integer literal `{0}` is too large for type `{1}`",
    javac: "integer number too large",
    ecj: "The literal {0} of type {1} is out of range ",
    raw: "compiler.err.int.number.too.large: {0}",
};

pub const FP_NUMBER_TOO_LARGE: MessageKey = MessageKey {
    code: "M1019",
    merapi: "floating-point literal `{0}` is too large for type `{1}`",
    javac: "floating-point number too large",
    ecj: "The literal {0} of type {1} is out of range ",
    raw: "compiler.err.fp.number.too.large",
};

pub const FP_NUMBER_TOO_SMALL: MessageKey = MessageKey {
    code: "M1020",
    merapi: "floating-point literal `{0}` is too small for type `{1}`",
    javac: "floating-point number too small",
    ecj: "The literal {0} of type {1} is out of range ",
    raw: "compiler.err.fp.number.too.small",
};

pub const ILLEGAL_DIGIT_IN_OCTAL_LITERAL: MessageKey = MessageKey {
    code: "M1021",
    merapi: "invalid digit in octal literal",
    javac: "illegal digit in an octal literal",
    ecj: "Invalid octal literal number",
    raw: "compiler.err.illegal.digit.in.octal.literal",
};

pub const ILLEGAL_DIGIT_IN_BINARY_LITERAL: MessageKey = MessageKey {
    code: "M1022",
    merapi: "invalid digit in binary literal",
    javac: "illegal digit in a binary literal",
    ecj: "Invalid binary literal number (only '0' and '1' are expected)",
    raw: "compiler.err.illegal.digit.in.binary.literal",
};

pub const EXPECTED: MessageKey = MessageKey {
    code: "M1100",
    merapi: "expected {0}, found {1}",
    javac: "{0} expected",
    ecj: "Syntax error on token \"{2}\", {3} expected",
    raw: "compiler.err.expected: {0:tok}",
};

pub const EXPECTED_STR: MessageKey = MessageKey {
    code: "M1193",
    merapi: "expected {0}, found {1}",
    javac: "{0} expected",
    ecj: "Syntax error on token \"{2}\", {3} expected",
    raw: "compiler.err.expected.str: {0}",
};

pub const EXPECTED2: MessageKey = MessageKey {
    code: "M1101",
    merapi: "expected {0} or {1}, found {2}",
    javac: "{0} or {1} expected",
    ecj: "Syntax error on token \"{3}\", {4} expected",
    raw: "compiler.err.expected2: {0:tok}, {1:tok}",
};

pub const EXPECTED3: MessageKey = MessageKey {
    code: "M1102",
    merapi: "expected {0}, {1} or {2}, found {3}",
    javac: "{0}, {1}, or {2} expected",
    ecj: "Syntax error on token \"{4}\", {5} expected",
    raw: "compiler.err.expected3: {0:tok}, {1:tok}, {2:tok}",
};

pub const EXPECTED4: MessageKey = MessageKey {
    code: "M1103",
    merapi: "expected {0}, {1}, {2} or {3}, found {4}",
    javac: "{0}, {1}, {2}, or {3} expected",
    ecj: "Syntax error on token \"{5}\", {6} expected",
    raw: "compiler.err.expected4: {0:tok}, {1:tok}, {2:tok}, {3:tok}",
};

pub const PREMATURE_EOF: MessageKey = MessageKey {
    code: "M1104",
    merapi: "unexpected end of file",
    javac: "reached end of file while parsing",
    ecj: "Unexpected end of file",
    raw: "compiler.err.premature.eof",
};

pub const ILLEGAL_START_OF_EXPR: MessageKey = MessageKey {
    code: "M1105",
    merapi: "expected an expression, found {0}",
    javac: "illegal start of expression",
    ecj: "Syntax error on token \"{1}\", delete this token",
    raw: "compiler.err.illegal.start.of.expr",
};

pub const ILLEGAL_START_OF_STMT: MessageKey = MessageKey {
    code: "M1106",
    merapi: "expected a statement, found {0}",
    javac: "illegal start of statement",
    ecj: "Syntax error on token \"{1}\", delete this token",
    raw: "compiler.err.illegal.start.of.stmt",
};

pub const ILLEGAL_START_OF_TYPE: MessageKey = MessageKey {
    code: "M1107",
    merapi: "expected a type, found {0}",
    javac: "illegal start of type",
    ecj: "Syntax error on token \"{1}\", delete this token",
    raw: "compiler.err.illegal.start.of.type",
};

pub const NOT_STMT: MessageKey = MessageKey {
    code: "M1108",
    merapi: "this expression cannot be used as a statement",
    javac: "not a statement",
    ecj: "Syntax error, insert \"AssignmentOperator Expression\" to complete Expression",
    raw: "compiler.err.not.stmt",
};

pub const ECJ_NOT_STATEMENT: MessageKey = MessageKey {
    code: "M1191",
    merapi: "this expression cannot be used as a statement",
    javac: "not a statement",
    ecj: "Invalid expression as statement",
    raw: "",
};

pub const ELSE_WITHOUT_IF: MessageKey = MessageKey {
    code: "M1109",
    merapi: "`else` without a matching `if`",
    javac: "'else' without 'if'",
    ecj: "Syntax error on token \"else\", delete this token",
    raw: "compiler.err.else.without.if",
};

pub const CATCH_WITHOUT_TRY: MessageKey = MessageKey {
    code: "M1110",
    merapi: "`catch` without a matching `try`",
    javac: "'catch' without 'try'",
    ecj: "Syntax error on token \"catch\", delete this token",
    raw: "compiler.err.catch.without.try",
};

pub const FINALLY_WITHOUT_TRY: MessageKey = MessageKey {
    code: "M1111",
    merapi: "`finally` without a matching `try`",
    javac: "'finally' without 'try'",
    ecj: "Syntax error on token \"finally\", delete this token",
    raw: "compiler.err.finally.without.try",
};

pub const TRY_WITHOUT_CATCH_FINALLY_OR_RESOURCES: MessageKey = MessageKey {
    code: "M1112",
    merapi: "`try` needs a `catch`, a `finally` or resources",
    javac: "'try' without 'catch', 'finally' or resource declarations",
    ecj: "Syntax error, insert \"Finally\" to complete TryStatement",
    raw: "compiler.err.try.without.catch.finally.or.resource.decls",
};

pub const ORPHANED: MessageKey = MessageKey {
    code: "M1113",
    merapi: "`{0}` outside of a switch",
    javac: "orphaned {0}",
    ecj: "Syntax error on token \"{0}\", delete this token",
    raw: "compiler.err.orphaned: {0}",
};

pub const CLASS_METHOD_OR_FIELD_EXPECTED: MessageKey = MessageKey {
    code: "M1114",
    merapi: "expected a class, interface, enum, record, method or field declaration, found {0}",
    javac: "class, interface, annotation type, enum, record, method or field expected",
    ecj: "Syntax error on token \"{1}\", delete this token",
    raw: "compiler.err.class.method.or.field.expected",
};

pub const CLASS_OR_INTERFACE_EXPECTED: MessageKey = MessageKey {
    code: "M1115",
    merapi: "expected a class, interface, enum or record declaration, found {0}",
    javac: "class, interface, enum, or record expected",
    ecj: "Syntax error on token \"{1}\", delete this token",
    raw: "compiler.err.expected4: class, interface, enum, record",
};

pub const EXPECTED_MODULE_OR_OPEN: MessageKey = MessageKey {
    code: "M1116",
    merapi: "expected `module` or `open`, found {0}",
    javac: "'module' or 'open' expected",
    ecj: "Syntax error on token \"{1}\", delete this token",
    raw: "compiler.err.expected.module.or.open",
};

pub const EXPECTED_MODULE: MessageKey = MessageKey {
    code: "M1117",
    merapi: "expected `module` after `open`",
    javac: "expected 'module'",
    ecj: "Syntax error on token \"open\", module expected",
    raw: "compiler.err.expected.module",
};

pub const INVALID_MODULE_DIRECTIVE: MessageKey = MessageKey {
    code: "M1118",
    merapi: "expected a module directive or `}}`, found {0}",
    javac: "module directive keyword or '}' expected",
    ecj: "Syntax error on token \"{1}\", delete this token",
    raw: "compiler.err.invalid.module.directive",
};

pub const STATEMENT_NOT_EXPECTED: MessageKey = MessageKey {
    code: "M1119",
    merapi: "statements are only allowed inside methods and initializers",
    javac: "statements not expected outside of methods and initializers",
    ecj: "Syntax error on token \"{0}\", delete this token",
    raw: "compiler.err.statement.not.expected",
};

pub const INVALID_METH_DECL_RET_TYPE_REQ: MessageKey = MessageKey {
    code: "M1120",
    merapi: "missing return type in method declaration",
    javac: "invalid method declaration; return type required",
    ecj: "Return type for the method is missing",
    raw: "compiler.err.invalid.meth.decl.ret.type.req",
};

pub const RECORD_COMPONENT_AND_OLD_ARRAY_SYNTAX: MessageKey = MessageKey {
    code: "M1189",
    merapi: "old-style array dimensions are not allowed on a record component",
    javac: "legacy array notation not allowed on record components",
    ecj: "Extended dimensions are illegal for a record component",
    raw: "compiler.err.record.component.and.old.array.syntax",
};

pub const REPEATED_MODIFIER: MessageKey = MessageKey {
    code: "M1121",
    merapi: "repeated modifier `{0}`",
    javac: "repeated modifier",
    ecj: "Duplicate modifier for the type {0}",
    raw: "compiler.err.repeated.modifier",
};

pub const DOT_CLASS_EXPECTED: MessageKey = MessageKey {
    code: "M1122",
    merapi: "expected `.class` after a primitive or array type",
    javac: "'.class' expected",
    ecj: "Syntax error, insert \". class\" to complete Expression",
    raw: "compiler.err.dot.class.expected",
};

pub const ARRAY_DIMENSION_MISSING: MessageKey = MessageKey {
    code: "M1123",
    merapi: "array creation needs a dimension or an initializer",
    javac: "array dimension missing",
    ecj: "Variable must provide either dimension expressions or an array initializer",
    raw: "compiler.err.array.dimension.missing",
};

pub const ARRAY_CREATION_BOTH_DIMENSION_AND_INITIALIZATION: MessageKey = MessageKey {
    code: "M1124",
    merapi: "array creation cannot have both dimension expressions and an initializer",
    javac: "array creation with both dimension expression and initialization is illegal",
    ecj: "Cannot define dimension expressions when an array initializer is provided",
    raw: "compiler.err.illegal.array.creation.both.dimension.and.initialization",
};

pub const ENUM_CONSTANT_EXPECTED: MessageKey = MessageKey {
    code: "M1125",
    merapi: "expected an enum constant",
    javac: "enum constant expected here",
    ecj: "Syntax error, insert \"enum Identifier\" to complete EnumHeader",
    raw: "compiler.err.enum.constant.expected",
};

pub const ENUM_CONSTANT_NOT_EXPECTED: MessageKey = MessageKey {
    code: "M1126",
    merapi: "enum constants must come before the other members",
    javac: "enum constant not expected here",
    ecj: "Syntax error on token \"{0}\", delete this token",
    raw: "compiler.err.enum.constant.not.expected",
};

pub const VARARGS_MUST_BE_LAST: MessageKey = MessageKey {
    code: "M1127",
    merapi: "the variable-arity parameter must be the last parameter",
    javac: "varargs parameter must be the last parameter",
    ecj: "The variable argument type {0} of the method {1} must be the last parameter",
    raw: "compiler.err.varargs.must.be.last",
};

pub const DEFAULT_LABEL_NOT_ALLOWED: MessageKey = MessageKey {
    code: "M1128",
    merapi: "`default` can only follow `null` in a case label",
    javac: "default label not allowed here",
    ecj: "Syntax error on token \"default\", delete this token",
    raw: "compiler.err.default.label.not.allowed",
};

pub const SWITCH_CASE_UNEXPECTED_STATEMENT: MessageKey = MessageKey {
    code: "M1129",
    merapi: "a switch rule body must be an expression, a block or a throw statement",
    javac: "unexpected statement in case, expected is an expression, a block or a throw statement",
    ecj: "Syntax error on token \"{0}\", delete this token",
    raw: "compiler.err.switch.case.unexpected.statement",
};

pub const GUARD_NOT_ALLOWED: MessageKey = MessageKey {
    code: "M1130",
    merapi: "guards are only allowed on case labels with a pattern",
    javac: "guards are only allowed for case with a pattern",
    ecj: "Syntax error on token \"when\", delete this token",
    raw: "compiler.err.guard.not.allowed",
};

pub const EXTRANEOUS_SEMICOLON: MessageKey = MessageKey {
    code: "M1131",
    merapi: "extra semicolon between import declarations",
    javac: "extraneous semicolon",
    ecj: "Syntax error on token \";\", delete this token",
    raw: "compiler.err.extraneous.semicolon",
};

pub const WARN_EXTRANEOUS_SEMICOLON: MessageKey = MessageKey {
    code: "M1194",
    merapi: "extra semicolon between import declarations",
    javac: "extraneous semicolon",
    ecj: "Syntax error on token \";\", delete this token",
    raw: "compiler.warn.extraneous.semicolon",
};

pub const VARIABLE_NOT_ALLOWED: MessageKey = MessageKey {
    code: "M1132",
    merapi: "variable declaration not allowed here",
    javac: "variable declaration not allowed here",
    ecj: "Syntax error on token \"{0}\", delete this token",
    raw: "compiler.err.variable.not.allowed",
};

pub const CLASS_NOT_ALLOWED: MessageKey = MessageKey {
    code: "M1133",
    merapi: "class, interface or enum declaration not allowed here",
    javac: "class, interface or enum declaration not allowed here",
    ecj: "Syntax error on token \"{0}\", delete this token",
    raw: "compiler.err.class.not.allowed",
};

pub const BAD_INITIALIZER: MessageKey = MessageKey {
    code: "M1134",
    merapi: "the variable of an enhanced for loop must be a declaration",
    javac: "bad initializer for {0}",
    ecj: "Syntax error, insert \"VariableDeclaratorId\" to complete EnhancedForStatementHeaderInit",
    raw: "compiler.err.bad.initializer: {0}",
};

pub const ANNOTATION_MISSING_ELEMENT_VALUE: MessageKey = MessageKey {
    code: "M1135",
    merapi: "missing element value in annotation array",
    javac: "annotation is missing element value",
    ecj: "Syntax error on token \",\", delete this token",
    raw: "compiler.err.annotation.missing.element.value",
};

pub const INVALID_LAMBDA_PARAMETER_DECLARATION: MessageKey = MessageKey {
    code: "M1136",
    merapi: "invalid lambda parameter declaration: {0}",
    javac: "invalid lambda parameter declaration\n  ({0})",
    ecj: "'var' cannot be mixed with non-var parameters",
    raw: "compiler.err.invalid.lambda.parameter.declaration: {0:frag}",
};

pub const NO_ANNOTATIONS_ON_DOT_CLASS: MessageKey = MessageKey {
    code: "M1137",
    merapi: "annotations are not allowed on the type of a class literal",
    javac: "no annotations are allowed in the type of a class literal",
    ecj: "Syntax error, type annotations are illegal here",
    raw: "compiler.err.no.annotations.on.dot.class",
};

pub const ASSERT_AS_IDENTIFIER: MessageKey = MessageKey {
    code: "M1138",
    merapi: "`assert` is a keyword and cannot be used as an identifier",
    javac: "as of release 1.4, 'assert' is a keyword, and may not be used as an identifier",
    ecj: "'assert' should not be used as an identifier, since it is a reserved keyword from source level 1.4 on",
    raw: "compiler.err.assert.as.identifier",
};

pub const ENUM_AS_IDENTIFIER: MessageKey = MessageKey {
    code: "M1139",
    merapi: "`enum` is a keyword and cannot be used as an identifier",
    javac: "as of release 5, 'enum' is a keyword, and may not be used as an identifier",
    ecj: "'enum' should not be used as an identifier, since it is a reserved keyword from source level 1.5 on",
    raw: "compiler.err.enum.as.identifier",
};

pub const THIS_AS_IDENTIFIER: MessageKey = MessageKey {
    code: "M1140",
    merapi: "`this` can only name the receiver parameter, which must be the first parameter of a method",
    javac: "as of release 8, 'this' is allowed as the parameter name for the receiver type only\nwhich has to be the first parameter, and cannot be a lambda parameter",
    ecj: "Syntax error on token \"this\", Identifier expected",
    raw: "compiler.err.this.as.identifier",
};

pub const WRONG_RECEIVER: MessageKey = MessageKey {
    code: "M1141",
    merapi: "the receiver parameter must be named `this` or `Outer.this`",
    javac: "wrong receiver parameter name",
    ecj: "The explicit 'this' parameter is expected to be qualified with {0}",
    raw: "compiler.err.wrong.receiver",
};

pub const VARARGS_AND_RECEIVER: MessageKey = MessageKey {
    code: "M1142",
    merapi: "the receiver parameter cannot be variable-arity",
    javac: "varargs notation not allowed on receiver parameter",
    ecj: "Syntax error on token \"...\", delete this token",
    raw: "compiler.err.varargs.and.receiver",
};

pub const ARRAY_AND_RECEIVER: MessageKey = MessageKey {
    code: "M1143",
    merapi: "array brackets are not allowed after the receiver parameter",
    javac: "legacy array notation not allowed on receiver parameter",
    ecj: "Syntax error on token \"[\", delete this token",
    raw: "compiler.err.array.and.receiver",
};

pub const INITIALIZER_NOT_ALLOWED: MessageKey = MessageKey {
    code: "M1144",
    merapi: "interfaces cannot declare initializers",
    javac: "initializers not allowed in interfaces",
    ecj: "The interface {0} cannot define an initializer",
    raw: "compiler.err.initializer.not.allowed",
};

pub const INSTANCE_INITIALIZER_NOT_ALLOWED_IN_RECORDS: MessageKey = MessageKey {
    code: "M1145",
    merapi: "records cannot declare instance initializers",
    javac: "instance initializers not allowed in records",
    ecj: "Instance Initializer is not allowed in a record declaration",
    raw: "compiler.err.instance.initializer.not.allowed.in.records",
};

pub const RECORD_CANNOT_DECLARE_INSTANCE_FIELDS: MessageKey = MessageKey {
    code: "M1146",
    merapi: "records cannot declare instance fields; use a record component instead",
    javac: "field declaration must be static\n  (consider replacing field with record component)",
    ecj: "Instance fields may not be declared in a record class",
    raw: "compiler.err.record.cannot.declare.instance.fields",
};

pub const ENUM_CANT_BE_GENERIC: MessageKey = MessageKey {
    code: "M1147",
    merapi: "enums cannot have type parameters",
    javac: "enums cannot be generic",
    ecj: "Syntax error, enum declaration cannot have type parameters",
    raw: "compiler.err.enum.cant.be.generic",
};

pub const INVALID_YIELD: MessageKey = MessageKey {
    code: "M1148",
    merapi: "`yield` is a restricted identifier; qualify the method call with a receiver or a type name",
    javac: "invalid use of a restricted identifier 'yield'\n  (to invoke a method called yield, qualify the yield with a receiver or type name)",
    ecj: "restricted identifier yield not allowed here - method calls need to be qualified",
    raw: "compiler.err.invalid.yield",
};

pub const RECORD_CANT_DECLARE_FIELD_MODIFIERS: MessageKey = MessageKey {
    code: "M1149",
    merapi: "record components cannot have modifiers",
    javac: "record components cannot have modifiers",
    ecj: "A record component {0} cannot have modifiers",
    raw: "compiler.err.record.cant.declare.field.modifiers",
};

pub const INVALID_PERMITS_CLAUSE: MessageKey = MessageKey {
    code: "M1150",
    merapi: "a `permits` clause requires the `sealed` modifier",
    javac: "invalid permits clause\n({0})",
    ecj: "A type declaration {1} that has a permits clause should have a sealed modifier",
    raw: "compiler.err.invalid.permits.clause: {0:frag}",
};

pub const RESTRICTED_TYPE_NOT_ALLOWED: MessageKey = MessageKey {
    code: "M1151",
    merapi: "`{0}` is a restricted identifier and cannot name a type",
    javac: "'{0}' not allowed here\n  as of release {1}, '{0}' is a restricted type name and cannot be used for type declarations",
    ecj: "'{0}' is not a valid type name; it is a restricted identifier and not allowed as a type identifier in Java {1}",
    raw: "compiler.err.restricted.type.not.allowed: {0}, {1}",
};

pub const RESTRICTED_TYPE_NOT_ALLOWED_HERE: MessageKey = MessageKey {
    code: "M1152",
    merapi: "`{0}` cannot be used as a type here",
    javac: "'{0}' is not allowed here",
    ecj: "'{0}' is not a valid type name; it is a restricted identifier and not allowed as a type identifier in Java {1}",
    raw: "compiler.err.restricted.type.not.allowed.here: {0}",
};

pub const RESTRICTED_TYPE_NOT_ALLOWED_ARRAY: MessageKey = MessageKey {
    code: "M1153",
    merapi: "`{0}` cannot be the element type of an array",
    javac: "'{0}' is not allowed as an element type of an array",
    ecj: "'var' is not allowed as an element type of an array",
    raw: "compiler.err.restricted.type.not.allowed.array: {0}",
};

pub const RESTRICTED_TYPE_NOT_ALLOWED_COMPOUND: MessageKey = MessageKey {
    code: "M1154",
    merapi: "`{0}` cannot declare several variables at once",
    javac: "'{0}' is not allowed in a compound declaration",
    ecj: "'var' is not allowed in a compound declaration",
    raw: "compiler.err.restricted.type.not.allowed.compound: {0}",
};

pub const STRING_TEMPLATE_NOT_WELL_FORMED: MessageKey = MessageKey {
    code: "M1155",
    merapi: "string template is not well formed",
    javac: "string template is not well formed",
    ecj: "string template is not well formed",
    raw: "compiler.err.string.template.is.not.well.formed",
};

pub const TEXT_BLOCK_TEMPLATE_NOT_WELL_FORMED: MessageKey = MessageKey {
    code: "M1156",
    merapi: "text block template is not well formed",
    javac: "text block template is not well formed",
    ecj: "text block template is not well formed",
    raw: "compiler.err.text.block.template.is.not.well.formed",
};

pub const PROCESSOR_MISSING_FROM_STRING_TEMPLATE: MessageKey = MessageKey {
    code: "M1157",
    merapi: "a string template expression needs a processor",
    javac: "processor missing from string template expression",
    ecj: "processor missing from string template expression",
    raw: "compiler.err.processor.missing.from.string.template.expression",
};

pub const PATTERN_MOD_NOT_ALLOWED_HERE: MessageKey = MessageKey {
    code: "M1158",
    merapi: "modifier `{0}` is not allowed on a pattern",
    javac: "modifier {0} not allowed here",
    ecj: "Illegal modifier {0} for a pattern variable",
    raw: "compiler.err.mod.not.allowed.here: {0}",
};

pub const ILLEGAL_PATTERN_VARIABLE_MODIFIER: MessageKey = MessageKey {
    code: "M1192",
    merapi: "only `final` is allowed on the pattern variable `{0}`",
    javac: "modifier not allowed here",
    ecj: "Illegal modifier for the pattern variable {0}; only final is permitted",
    raw: "",
};

pub const ILLEGAL_MODIFIERS: MessageKey = MessageKey {
    code: "M1190",
    merapi: "modifiers are not allowed here",
    javac: "modifiers not allowed here",
    ecj: "Syntax error, modifiers are not allowed here",
    raw: "",
};

pub const INSERT_SEMI_TO_COMPLETE_COMPILATION_UNIT: MessageKey = MessageKey {
    code: "M1160",
    merapi: "expected ';' to complete the compilation unit",
    javac: "';' expected to complete CompilationUnit",
    ecj: "Syntax error, insert \";\" to complete CompilationUnit",
    raw: "",
};

pub const INSERT_IDENT_TO_COMPLETE_METHOD_HEADER_NAME: MessageKey = MessageKey {
    code: "M1161",
    merapi: "expected an identifier to complete the method header",
    javac: "insert \"Identifier (\" to complete MethodHeaderName",
    ecj: "Syntax error, insert \"Identifier (\" to complete MethodHeaderName",
    raw: "",
};

pub const INSERT_PAREN_TO_COMPLETE_METHOD_DECLARATION: MessageKey = MessageKey {
    code: "M1162",
    merapi: "expected ')' to complete the method declaration",
    javac: "insert \")\" to complete MethodDeclaration",
    ecj: "Syntax error, insert \")\" to complete MethodDeclaration",
    raw: "",
};

pub const INSERT_PAREN_TO_COMPLETE_CTOR_DECLARATION: MessageKey = MessageKey {
    code: "M1177",
    merapi: "expected ')' to complete the constructor declaration",
    javac: "insert \")\" to complete ConstructorDeclaration",
    ecj: "Syntax error, insert \")\" to complete ConstructorDeclaration",
    raw: "",
};

pub const INSERT_VAR_DECL_ID_TO_COMPLETE_SINGLE_VAR_DECLARATOR: MessageKey = MessageKey {
    code: "M1178",
    merapi: "expected a variable declarator id to complete the single variable declarator",
    javac: "insert \"... VariableDeclaratorId\" to complete SingleVariableDeclarator",
    ecj: "Syntax error, insert \"... VariableDeclaratorId\" to complete SingleVariableDeclarator",
    raw: "",
};

pub const INSERT_GT_TO_COMPLETE_REFERENCE_TYPE1: MessageKey = MessageKey {
    code: "M1179",
    merapi: "expected '>' to complete the reference type",
    javac: "insert \">\" to complete ReferenceType1",
    ecj: "Syntax error, insert \">\" to complete ReferenceType1",
    raw: "",
};

pub const INSERT_VAR_DECLARATORS_TO_COMPLETE_LOCAL_VAR_DECL: MessageKey = MessageKey {
    code: "M1180",
    merapi: "expected variable declarators to complete the local variable declaration",
    javac: "insert \"VariableDeclarators\" to complete LocalVariableDeclaration",
    ecj: "Syntax error, insert \"VariableDeclarators\" to complete LocalVariableDeclaration",
    raw: "",
};

pub const INSERT_PAREN_TO_COMPLETE_MODIFIERS: MessageKey = MessageKey {
    code: "M1181",
    merapi: "expected ')' to complete the modifiers",
    javac: "insert \")\" to complete Modifiers",
    ecj: "Syntax error, insert \")\" to complete Modifiers",
    raw: "",
};

pub const INSERT_SEMI_TO_COMPLETE_CLASS_MEMBER_DECLARATION: MessageKey = MessageKey {
    code: "M1163",
    merapi: "expected ';' to complete the class member declaration",
    javac: "insert \";\" to complete ClassMemberDeclaration",
    ecj: "Syntax error, insert \";\" to complete ClassMemberDeclaration",
    raw: "",
};

pub const INSERT_SEMI_TO_COMPLETE_IMPLICITLY_DECLARED_CLASS_BODY: MessageKey = MessageKey {
    code: "M1164",
    merapi: "expected ';' to complete the implicitly declared class body",
    javac: "insert \";\" to complete ImplicitlyDeclaredClassBodyDeclarations",
    ecj: "Syntax error, insert \";\" to complete ImplicitlyDeclaredClassBodyDeclarations",
    raw: "",
};

pub const MISPLACED_CONSTRUCTS: MessageKey = MessageKey {
    code: "M1165",
    merapi: "misplaced construct(s)",
    javac: "misplaced construct(s)",
    ecj: "Syntax error on token(s), misplaced construct(s)",
    raw: "",
};

pub const EXPECTED_AFTER_THIS_TOKEN: MessageKey = MessageKey {
    code: "M1166",
    merapi: "expected {1} after `{0}`",
    javac: "{1} expected after this token",
    ecj: "Syntax error on token \"{0}\", {1} expected after this token",
    raw: "",
};

pub const DELETE_THIS_TOKEN: MessageKey = MessageKey {
    code: "M1167",
    merapi: "delete {0}",
    javac: "delete this token",
    ecj: "Syntax error on token \"{1}\", delete this token",
    raw: "",
};

pub const INVALID_VARIABLE_INITIALIZER: MessageKey = MessageKey {
    code: "M1168",
    merapi: "invalid {0}",
    javac: "invalid {0}",
    ecj: "Syntax error on token \"{1}\", invalid {0}",
    raw: "",
};

pub const INSERT_RBRACE_TO_COMPLETE_ARRAY_INITIALIZER: MessageKey = MessageKey {
    code: "M1169",
    merapi: "expected '}' to complete the array initializer",
    javac: "insert \"}\" to complete ArrayInitializer",
    ecj: "Syntax error, insert \"}\" to complete ArrayInitializer",
    raw: "",
};

pub const INSERT_TO_COMPLETE: MessageKey = MessageKey {
    code: "M1170",
    merapi: "expected {0} to complete {1}",
    javac: "insert \"{0}\" to complete {1}",
    ecj: "Syntax error, insert \"{0}\" to complete {1}",
    raw: "",
};

pub const INSERT_CLOSING_SCOPE: MessageKey = MessageKey {
    code: "M1186",
    merapi: "expected {0} to complete {1}",
    javac: "insert \"{0}\" to complete {1}",
    ecj: "Syntax error, insert \"{0}\" to complete {1}",
    raw: "",
};

pub const INSERT_SEMI_TO_COMPLETE_CLASS_BODY_DECLARATIONS: MessageKey = MessageKey {
    code: "M1171",
    merapi: "expected ';' to complete the class body declarations",
    javac: "insert \";\" to complete ClassBodyDeclarations",
    ecj: "Syntax error, insert \";\" to complete ClassBodyDeclarations",
    raw: "",
};

pub const INSERT_SEMI_TO_COMPLETE_METHOD_DECLARATION: MessageKey = MessageKey {
    code: "M1172",
    merapi: "expected ';' to complete the method declaration",
    javac: "insert \";\" to complete MethodDeclaration",
    ecj: "Syntax error, insert \";\" to complete MethodDeclaration",
    raw: "",
};

pub const INSERT_PAREN_TO_COMPLETE_ANNOTATION_METHOD_HEADER: MessageKey = MessageKey {
    code: "M1173",
    merapi: "expected ')' to complete the annotation method header",
    javac: "insert \")\" to complete AnnotationMethodHeader",
    ecj: "Syntax error, insert \")\" to complete AnnotationMethodHeader",
    raw: "",
};

pub const INSERT_SEMI_TO_COMPLETE_ANNOTATION_TYPE_MEMBER_DECLARATION: MessageKey = MessageKey {
    code: "M1174",
    merapi: "expected ';' to complete the annotation type member declaration",
    javac: "insert \";\" to complete AnnotationTypeMemberDeclaration",
    ecj: "Syntax error, insert \";\" to complete AnnotationTypeMemberDeclaration",
    raw: "",
};

pub const INSERT_SEMI_TO_COMPLETE_FIELD_DECLARATION: MessageKey = MessageKey {
    code: "M1175",
    merapi: "expected ';' to complete the field declaration",
    javac: "insert \";\" to complete FieldDeclaration",
    ecj: "Syntax error, insert \";\" to complete FieldDeclaration",
    raw: "",
};

pub const SEALED_INVALID_MODIFIERS_TOKEN: MessageKey = MessageKey {
    code: "M1176",
    merapi: "invalid Modifiers",
    javac: "invalid Modifiers",
    ecj: "Syntax error on token \"sealed\", invalid Modifiers",
    raw: "",
};

pub const INVALID_TOKEN: MessageKey = MessageKey {
    code: "M1182",
    merapi: "invalid {1} on token `{0}`",
    javac: "invalid {1}",
    ecj: "Syntax error on token \"{0}\", invalid {1}",
    raw: "",
};

pub const DELETE_TOKENS: MessageKey = MessageKey {
    code: "M1183",
    merapi: "delete these tokens",
    javac: "delete these tokens",
    ecj: "Syntax error on tokens, delete these tokens",
    raw: "",
};

pub const ILLEGAL_MODIFIERS_FOR_ELIDED_TYPE: MessageKey = MessageKey {
    code: "M1187",
    merapi: "modifiers and annotations are not allowed for a lambda parameter with an elided type",
    javac: "modifiers and annotations are not allowed for a lambda parameter with an elided type",
    ecj: "Syntax error, modifiers and annotations are not allowed for the lambda parameter {0} as its type is elided",
    raw: "",
};

pub const ECJ_GRAMMAR_CHECK: MessageKey = MessageKey {
    code: "M4205",
    merapi: "Syntax error",
    javac: "Syntax error",
    ecj: "Syntax error",
    raw: "",
};

pub const TYPE_ANNOTATIONS_ILLEGAL_HERE: MessageKey = MessageKey {
    code: "M1188",
    merapi: "type annotations are not allowed here",
    javac: "type annotations are not allowed here",
    ecj: "Syntax error, type annotations are illegal here",
    raw: "",
};

pub const EXPECTED_INSTEAD_TOKENS: MessageKey = MessageKey {
    code: "M1184",
    merapi: "expected {0} instead",
    javac: "{0} expected instead",
    ecj: "Syntax error on tokens, {0} expected instead",
    raw: "",
};

pub const INSERT_RPAREN_TO_COMPLETE: MessageKey = MessageKey {
    code: "M1185",
    merapi: "expected {1} to complete {0}",
    javac: "insert \"{1}\" to complete {0}",
    ecj: "Syntax error, insert \"{1}\" to complete {0}",
    raw: "",
};

pub const RECORD_PATTERNS_ANNOTATIONS_NOT_ALLOWED: MessageKey = MessageKey {
    code: "M1159",
    merapi: "annotations are not allowed on record patterns",
    javac: "annotations not allowed on record patterns",
    ecj: "Annotations are not allowed on record patterns",
    raw: "compiler.err.record.patterns.annotations.not.allowed",
};

pub const TRY_WITH_RESOURCES_EXPR_NEEDS_VAR: MessageKey = MessageKey {
    code: "M4767",
    merapi: "a try-with-resources resource must be a declaration or a variable",
    javac: "the try-with-resources resource must either be a variable declaration or an expression denoting\na reference to a final or effectively final variable",
    ecj: "The resource of a try-with-resources must be a variable declaration or a final or effectively final variable",
    raw: "compiler.err.try.with.resources.expr.needs.var",
};

pub const ALL: &[MessageKey] = &[
    ILLEGAL_CHAR,
    UNCLOSED_STR_LIT,
    UNCLOSED_CHAR_LIT,
    EMPTY_CHAR_LIT,
    ILLEGAL_LINE_END_IN_CHAR_LIT,
    CHAR_LITERAL_MULTIPLE_SURROGATES,
    UNCLOSED_COMMENT,
    UNCLOSED_TEXT_BLOCK,
    ILLEGAL_TEXT_BLOCK_OPEN,
    ILLEGAL_ESC_CHAR,
    ILLEGAL_UNICODE_ESC,
    MALFORMED_FP_LIT,
    INVALID_HEX_NUMBER,
    INVALID_BINARY_NUMBER,
    ILLEGAL_UNDERSCORE,
    ILLEGAL_NONASCII_DIGIT,
    ILLEGAL_DOT,
    INT_NUMBER_TOO_LARGE,
    FP_NUMBER_TOO_LARGE,
    FP_NUMBER_TOO_SMALL,
    ILLEGAL_DIGIT_IN_OCTAL_LITERAL,
    ILLEGAL_DIGIT_IN_BINARY_LITERAL,
    EXPECTED,
    EXPECTED_STR,
    EXPECTED2,
    EXPECTED3,
    EXPECTED4,
    PREMATURE_EOF,
    ILLEGAL_START_OF_EXPR,
    ILLEGAL_START_OF_STMT,
    ILLEGAL_START_OF_TYPE,
    NOT_STMT,
    ECJ_NOT_STATEMENT,
    ELSE_WITHOUT_IF,
    CATCH_WITHOUT_TRY,
    FINALLY_WITHOUT_TRY,
    TRY_WITHOUT_CATCH_FINALLY_OR_RESOURCES,
    ORPHANED,
    CLASS_METHOD_OR_FIELD_EXPECTED,
    CLASS_OR_INTERFACE_EXPECTED,
    EXPECTED_MODULE_OR_OPEN,
    EXPECTED_MODULE,
    INVALID_MODULE_DIRECTIVE,
    STATEMENT_NOT_EXPECTED,
    INVALID_METH_DECL_RET_TYPE_REQ,
    RECORD_COMPONENT_AND_OLD_ARRAY_SYNTAX,
    REPEATED_MODIFIER,
    DOT_CLASS_EXPECTED,
    ARRAY_DIMENSION_MISSING,
    ARRAY_CREATION_BOTH_DIMENSION_AND_INITIALIZATION,
    ENUM_CONSTANT_EXPECTED,
    ENUM_CONSTANT_NOT_EXPECTED,
    VARARGS_MUST_BE_LAST,
    DEFAULT_LABEL_NOT_ALLOWED,
    SWITCH_CASE_UNEXPECTED_STATEMENT,
    GUARD_NOT_ALLOWED,
    EXTRANEOUS_SEMICOLON,
    WARN_EXTRANEOUS_SEMICOLON,
    VARIABLE_NOT_ALLOWED,
    CLASS_NOT_ALLOWED,
    BAD_INITIALIZER,
    ANNOTATION_MISSING_ELEMENT_VALUE,
    INVALID_LAMBDA_PARAMETER_DECLARATION,
    NO_ANNOTATIONS_ON_DOT_CLASS,
    ASSERT_AS_IDENTIFIER,
    ENUM_AS_IDENTIFIER,
    THIS_AS_IDENTIFIER,
    WRONG_RECEIVER,
    VARARGS_AND_RECEIVER,
    ARRAY_AND_RECEIVER,
    INITIALIZER_NOT_ALLOWED,
    INSTANCE_INITIALIZER_NOT_ALLOWED_IN_RECORDS,
    RECORD_CANNOT_DECLARE_INSTANCE_FIELDS,
    ENUM_CANT_BE_GENERIC,
    INVALID_YIELD,
    RECORD_CANT_DECLARE_FIELD_MODIFIERS,
    INVALID_PERMITS_CLAUSE,
    RESTRICTED_TYPE_NOT_ALLOWED,
    RESTRICTED_TYPE_NOT_ALLOWED_HERE,
    RESTRICTED_TYPE_NOT_ALLOWED_ARRAY,
    RESTRICTED_TYPE_NOT_ALLOWED_COMPOUND,
    STRING_TEMPLATE_NOT_WELL_FORMED,
    TEXT_BLOCK_TEMPLATE_NOT_WELL_FORMED,
    PROCESSOR_MISSING_FROM_STRING_TEMPLATE,
    PATTERN_MOD_NOT_ALLOWED_HERE,
    ILLEGAL_MODIFIERS,
    ILLEGAL_PATTERN_VARIABLE_MODIFIER,
    RECORD_PATTERNS_ANNOTATIONS_NOT_ALLOWED,
    INSERT_SEMI_TO_COMPLETE_COMPILATION_UNIT,
    INSERT_IDENT_TO_COMPLETE_METHOD_HEADER_NAME,
    INSERT_PAREN_TO_COMPLETE_METHOD_DECLARATION,
    INSERT_PAREN_TO_COMPLETE_CTOR_DECLARATION,
    INSERT_VAR_DECL_ID_TO_COMPLETE_SINGLE_VAR_DECLARATOR,
    INSERT_GT_TO_COMPLETE_REFERENCE_TYPE1,
    INSERT_VAR_DECLARATORS_TO_COMPLETE_LOCAL_VAR_DECL,
    INSERT_PAREN_TO_COMPLETE_MODIFIERS,
    INSERT_SEMI_TO_COMPLETE_CLASS_MEMBER_DECLARATION,
    INSERT_SEMI_TO_COMPLETE_IMPLICITLY_DECLARED_CLASS_BODY,
    MISPLACED_CONSTRUCTS,
    EXPECTED_AFTER_THIS_TOKEN,
    DELETE_THIS_TOKEN,
    INVALID_VARIABLE_INITIALIZER,
    INSERT_RBRACE_TO_COMPLETE_ARRAY_INITIALIZER,
    INSERT_TO_COMPLETE,
    INSERT_CLOSING_SCOPE,
    INSERT_SEMI_TO_COMPLETE_CLASS_BODY_DECLARATIONS,
    INSERT_SEMI_TO_COMPLETE_METHOD_DECLARATION,
    INSERT_PAREN_TO_COMPLETE_ANNOTATION_METHOD_HEADER,
    INSERT_SEMI_TO_COMPLETE_ANNOTATION_TYPE_MEMBER_DECLARATION,
    INSERT_SEMI_TO_COMPLETE_FIELD_DECLARATION,
    SEALED_INVALID_MODIFIERS_TOKEN,
    INVALID_TOKEN,
    DELETE_TOKENS,
    EXPECTED_INSTEAD_TOKENS,
    INSERT_RPAREN_TO_COMPLETE,
    ILLEGAL_MODIFIERS_FOR_ELIDED_TYPE,
    TYPE_ANNOTATIONS_ILLEGAL_HERE,
    ECJ_GRAMMAR_CHECK,
    TRY_WITH_RESOURCES_EXPR_NEEDS_VAR,
];
